//! MCP 服务器管理方法族
//!
//! 提供 MCP 服务器的增删查改与探测能力，配置持久化到 config.yaml。

use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use anyhow::Result;
use serde_json::{json, Value};

use crate::credentials::CredentialKey;
use crate::gateway::_helpers::param_str;
use crate::gateway::protocol::RpcError;
use crate::mcp::client::McpClient;
use crate::persistence::config::Config;

/// 单服务器探测超时。
///
/// MCP 服务器（尤其 stdio 子进程）可能永不响应；没有这层上限，一次探测就能挂住
/// 整个 RPC，前端「探测」按钮永远转圈。串行 runner 的步骤预算、并行子步骤的
/// 单步预算都是同一类保护，这里补齐。
use crate::timeouts::MCP_PROBE_TIMEOUT_SECS;

/// 工具清单缓存 TTL。
///
/// `mcp.tools.list` 会被聊天渲染路径读取（工具来源徽标），绝不能每次渲染都去连
/// 一遍服务器；60s 内复用上一次结果，过期后由下一次调用刷新。
const MCP_TOOLS_TTL_SECS: u64 = 60;

/// `mcp.servers.list`：列出已配置的 MCP 服务器，并附带可安装目录。
///
/// `catalog` 是「用户能看到的数字列」的唯一来源：`toolsCount` 只在条目真的跑过
/// `tools/list` 时才出现（序列化时 `None` 整个字段消失），未实测条目只有
/// `countBasis = unmeasured`，前端不得自行填数。
pub fn mcp_servers_list() -> Value {
    match Config::load() {
        Ok(cfg) => {
            let credentials = super::chat::gateway_credentials();
            json!({
                "ok": true,
                "servers": cfg.mcp.servers.iter().map(|srv| {
                    server_list_row_with_credentials(srv, Some(&credentials))
                }).collect::<Vec<_>>(),
                "catalog": catalog_json(),
            })
        }
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
}

/// 该 server 对应的 catalog 条目（按配置名，其次按命令行里的包名匹配）。
fn catalog_entry_for(
    srv: &crate::persistence::config::McpServerConfig,
) -> Option<&'static crate::mcp::catalog::CatalogEntry> {
    crate::mcp::catalog::match_configured(&srv.name, srv.command.trim(), &srv.args)
}

/// 是否需要 DSN：唯一依据是 catalog 的 `needsTarget == database_unreachable`。
fn dsn_required(srv: &crate::persistence::config::McpServerConfig) -> bool {
    catalog_entry_for(srv)
        .map(|e| e.needs_target == Some(crate::mcp::catalog::NeedsTarget::DatabaseUnreachable))
        .unwrap_or(false)
}

/// 是否已配置 DSN：唯一依据是配置里的 `dsn` 字段非空（不是「env 有没有键」）。
fn dsn_configured(srv: &crate::persistence::config::McpServerConfig) -> bool {
    srv.dsn
        .as_deref()
        .map(str::trim)
        .is_some_and(|d| !d.is_empty())
}

/// 一套 server 的静态配置行（不读取凭证台账，因此只报告引用，不报告是否存在）。
pub fn server_list_row(srv: &crate::persistence::config::McpServerConfig) -> Value {
    server_list_row_with_credentials(srv, None)
}

/// 带凭证存在性的列表行；任何分支都不返回 Token 明文。
pub fn server_list_row_with_credentials(
    srv: &crate::persistence::config::McpServerConfig,
    credentials: Option<&crate::credentials::CredentialsStore>,
) -> Value {
    let bearer_token_configured = if srv.bearer_token_env.is_some() {
        srv.bearer_token_env
            .as_deref()
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .and_then(|name| std::env::var(name).ok())
            .is_some_and(|token| !token.trim().is_empty())
    } else if srv.bearer_token_ref.is_some() {
        McpClient::resolve_bearer_token(srv, credentials).is_ok()
    } else {
        false
    };
    json!({
        "name": srv.name,
        "command": srv.command,
        "args": srv.args,
        "env": srv.env.keys().collect::<Vec<_>>(),
        "url": srv.url,
        "enabled": srv.enabled,
        "dsnRequired": dsn_required(srv),
        "dsnConfigured": dsn_configured(srv),
        "secretEnv": srv.secret_env,
        "bearerTokenConfigured": bearer_token_configured,
        "bearerTokenEnv": srv.bearer_token_env,
        "bearerTokenRef": srv.bearer_token_ref,
    })
}

/// `mcp.servers.status`：每台已配置 server 的**宿主运行态**（只读，不拉起进程）。
///
/// 与 `mcp.servers.list`（静态配置）互补：这里回答「这台现在到底在不在跑、握手后
/// 有没有真的调通过」。状态全部来自进程级 [`HostManager`]，没有另存一份副本，
/// 避免「界面一套数、宿主一套数」。
pub fn mcp_servers_status() -> Value {
    let statuses = crate::mcp::host::HostManager::global().statuses();
    match Config::load() {
        Ok(cfg) => json!({
            "ok": true,
            "servers": cfg
                .mcp
                .servers
                .iter()
                .map(|srv| server_status_row(srv, &statuses))
                .collect::<Vec<_>>(),
            // 调用验证是需要真实 `tools/call` 证据的产品决策，当前一律未验证。
            "callVerified": false,
            "note": "本接口不发起工具调用；callVerified=false 表示「未验证调用」，不代表可用",
        }),
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
}

/// 一台 server 在配置里的端点身份（与运行时同一口径；无法构造时返回 `None`）。
///
/// 必须走与真实客户端相同的构造：stdio 带配置名（`new_stdio_scoped`），HTTP 归一
/// 末尾斜杠。否则这里算出的端点永远匹配不上宿主里的进程条目。
fn endpoint_of(srv: &crate::persistence::config::McpServerConfig) -> Option<String> {
    let url = srv.url.as_deref().unwrap_or_default().trim();
    if !url.is_empty() {
        return Some(crate::mcp::client::McpClient::new(url).endpoint_identity());
    }
    let command = srv.command.trim();
    if command.is_empty() {
        return None;
    }
    Some(
        crate::mcp::client::McpClient::new_stdio_scoped(
            &srv.name,
            command,
            &srv.args,
            srv.env.clone(),
        )
        .endpoint_identity(),
    )
}

/// 纯函数：把「配置 + 宿主状态」映射成一台 server 的状态行。
///
/// 读不到宿主条目时显式标 `running=false` + 「未启动」文案 —— 绝不留空对象，
/// 让界面把「没跑」误读成「一切正常」。
pub fn server_status_row(
    srv: &crate::persistence::config::McpServerConfig,
    statuses: &[crate::mcp::host::HostStatus],
) -> Value {
    let endpoint = endpoint_of(srv);
    let host = endpoint
        .as_deref()
        .and_then(|ep| statuses.iter().find(|s| s.endpoint == ep));

    let Some(host) = host else {
        let configured = endpoint.is_some();
        return json!({
            "name": srv.name,
            "endpoint": endpoint,
            "enabled": srv.enabled,
            "running": false,
            "ready": false,
            "pid": Value::Null,
            "initializeCount": Value::Null,
            "generation": Value::Null,
            "idleSecs": Value::Null,
            "lastError": Value::Null,
            "tools": Vec::<String>::new(),
            "callVerified": false,
            "status": "not_started",
            "statusText": if configured {
                "未启动（本轮未激活，或已空闲回收）"
            } else {
                "未配置 url 或 command"
            },
        });
    };

    let status_text = match (host.ready, host.last_error.as_deref()) {
        (true, _) => "已启动：握手与工具列表通过，未验证调用",
        (false, Some(err)) => {
            return json!({
                "name": srv.name,
                "endpoint": endpoint,
                "enabled": srv.enabled,
                "running": true,
                "ready": false,
                "pid": host.pid,
                "initializeCount": host.initialize_count,
                "generation": host.generation,
                "idleSecs": host.idle_secs,
                "lastError": err,
                "tools": host.tools,
                "callVerified": false,
                "status": "failed",
                "statusText": format!("已启动，但调用失败：{err}"),
            });
        }
        (false, None) => "已启动，未就绪（无错误详情）",
    };

    json!({
        "name": srv.name,
        "endpoint": endpoint,
        "enabled": srv.enabled,
        "running": true,
        "ready": host.ready,
        "pid": host.pid,
        "initializeCount": host.initialize_count,
        "generation": host.generation,
        "idleSecs": host.idle_secs,
        "lastError": host.last_error,
        "tools": host.tools,
        "callVerified": false,
        "status": if host.ready { "ready" } else { "not_ready" },
        "statusText": status_text,
    })
}
/// 序列化 catalog；单条失败不拖垮整个列表，但失败项必须显式标出来（不静默给空数字）。
fn catalog_json() -> Value {
    Value::Array(
        crate::mcp::catalog::catalog()
            .iter()
            .map(|entry| {
                serde_json::to_value(entry).unwrap_or_else(
                    |err| json!({ "id": entry.id, "serializeError": err.to_string() }),
                )
            })
            .collect(),
    )
}

/// 读取可选字符串参数：键缺省时返回 `None`（用于区分「不修改」与「清空」）。
fn optional_str<'a>(params: &'a Value, camel: &str, snake: &str) -> Option<&'a str> {
    params
        .get(camel)
        .or_else(|| params.get(snake))
        .and_then(Value::as_str)
}

/// 解析 `args`：必须是字符串数组；键缺省返回 `None`（表示不修改）。
fn read_args(params: &Value) -> std::result::Result<Option<Vec<String>>, String> {
    match params.get("args") {
        None => Ok(None),
        Some(Value::Array(items)) => items
            .iter()
            .map(|v| {
                v.as_str()
                    .map(str::to_string)
                    .ok_or_else(|| "args 必须是字符串数组".to_string())
            })
            .collect::<std::result::Result<Vec<_>, _>>()
            .map(Some),
        Some(_) => Err("args 必须是字符串数组".to_string()),
    }
}

/// 解析 `env`：必须是「字符串 → 字符串」对象；键缺省返回 `None`（表示不修改）。
fn read_env(
    params: &Value,
) -> std::result::Result<Option<std::collections::HashMap<String, String>>, String> {
    match params.get("env") {
        None => Ok(None),
        Some(Value::Object(map)) => map
            .iter()
            .map(|(k, v)| {
                v.as_str()
                    .map(|s| (k.clone(), s.to_string()))
                    .ok_or_else(|| format!("env.{k} 必须是字符串"))
            })
            .collect::<std::result::Result<std::collections::HashMap<_, _>, _>>()
            .map(Some),
        Some(_) => Err("env 必须是键值对象".to_string()),
    }
}

/// 解析字符串数组参数（camel/snake 两种键名）：键缺省返回 `None`（表示不修改）。
///
/// 值与 `read_args` 同规则：必须是字符串数组，否则整条请求报错（不静默丢项）。
fn read_string_list(
    params: &Value,
    camel: &str,
    snake: &str,
) -> std::result::Result<Option<Vec<String>>, String> {
    let Some(value) = params.get(camel).or_else(|| params.get(snake)) else {
        return Ok(None);
    };
    let items = value
        .as_array()
        .ok_or_else(|| format!("{camel} 必须是字符串数组"))?;
    items
        .iter()
        .map(|v| {
            v.as_str()
                .map(str::to_string)
                .ok_or_else(|| format!("{camel} 必须是字符串数组"))
        })
        .collect::<std::result::Result<Vec<_>, _>>()
        .map(Some)
}

/// 写入服务器配置的共用实现（add / update 同一路径，避免两处逻辑漂移）。
///
/// - `must_exist = true`（update）：name 必须已存在，否则返回 `MCP_SERVER_NOT_FOUND`；
/// - `args` / `env` 一旦提供就**全量替换**该服务器的配置（不是合并）；
/// - `url` / `command` 缺省表示保留原值，提供则覆盖。
fn save_server(params: &Value, must_exist: bool) -> Value {
    let name = param_str(params, "name", "name", "").trim().to_string();
    if name.is_empty() {
        return json!({ "ok": false, "error": "缺少 name" });
    }
    let args = match read_args(params) {
        Ok(v) => v,
        Err(e) => return json!({ "ok": false, "error": e }),
    };
    let env = match read_env(params) {
        Ok(v) => v,
        Err(e) => return json!({ "ok": false, "error": e }),
    };
    let mut cfg = match Config::load() {
        Ok(c) => c,
        Err(e) => return json!({ "ok": false, "error": e.to_string() }),
    };
    let idx = cfg.mcp.servers.iter().position(|s| s.name == name);
    if must_exist && idx.is_none() {
        return json!({
            "ok": false,
            "error": format!("MCP 服务器不存在: {name}"),
            "code": "MCP_SERVER_NOT_FOUND",
        });
    }
    let mut srv = match idx {
        Some(i) => cfg.mcp.servers[i].clone(),
        None => crate::persistence::config::McpServerConfig {
            name: name.clone(),
            command: String::new(),
            args: Vec::new(),
            env: std::collections::HashMap::new(),
            url: None,
            enabled: true,
            dsn: None,
            secret_env: Vec::new(),
            bearer_token_env: None,
            bearer_token_ref: None,
        },
    };
    srv.name = name.clone();
    if let Some(dsn) = optional_str(params, "dsn", "dsn") {
        let dsn = dsn.trim();
        // 空串 = 清除；值只落盘，任何 RPC 都不回显。
        srv.dsn = if dsn.is_empty() {
            None
        } else {
            Some(dsn.to_string())
        };
    }
    let secret_env = match read_string_list(params, "secretEnv", "secret_env") {
        Ok(v) => v,
        Err(e) => return json!({ "ok": false, "error": e }),
    };
    if let Some(list) = secret_env {
        srv.secret_env = list;
    }
    if let Some(enabled) = params.get("enabled").and_then(Value::as_bool) {
        srv.enabled = enabled;
    }
    if let Some(url) = optional_str(params, "url", "url") {
        let url = url.trim();
        srv.url = if url.is_empty() {
            None
        } else {
            Some(url.to_string())
        };
    }
    if let Some(command) = optional_str(params, "command", "command") {
        srv.command = command.trim().to_string();
    }
    if let Some(args) = args {
        srv.args = args;
    }
    if let Some(env) = env {
        srv.env = env;
    }

    let credentials = super::chat::gateway_credentials();
    let credential_key = crate::credentials::CredentialKey::new("mcp", &name);
    let bearer_token = match optional_str(params, "bearerToken", "bearer_token") {
        Some(token) if !token.trim().is_empty() => Some(token.trim().to_string()),
        Some(_) => None,
        None => None,
    };
    let clear_bearer = params
        .get("clearBearerToken")
        .or_else(|| params.get("clear_bearer_token"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
        || matches!(optional_str(params, "bearerToken", "bearer_token"), Some(value) if value.trim().is_empty());

    if let Some(token) = bearer_token {
        if let Err(error) = credentials.set_record(
            &credential_key,
            crate::credentials::CredentialRecord::api_key(token),
        ) {
            return json!({ "ok": false, "error": format!("Bearer Token 保存失败: {error}") });
        }
        srv.bearer_token_ref = Some(credential_key.to_string());
        // 显式台账引用优先于旧环境变量名，避免两个来源互相覆盖。
        srv.bearer_token_env = None;
    } else if clear_bearer {
        if let Err(error) = credentials.delete_record(&credential_key) {
            return json!({ "ok": false, "error": format!("Bearer Token 清除失败: {error}") });
        }
        srv.bearer_token_ref = None;
        srv.bearer_token_env = None;
    }

    // 可选环境变量名：只接受变量名，不接受 Token 值。
    if let Some(value) = optional_str(params, "bearerTokenEnv", "bearer_token_env") {
        let name = value.trim();
        srv.bearer_token_env = if name.is_empty() {
            None
        } else {
            Some(name.to_string())
        };
    }
    if let Some(value) = optional_str(params, "bearerTokenRef", "bearer_token_ref") {
        let reference = value.trim();
        srv.bearer_token_ref = if reference.is_empty() {
            None
        } else {
            Some(reference.to_string())
        };
    }

    let has_url = srv
        .url
        .as_deref()
        .map(str::trim)
        .map(|u| !u.is_empty())
        .unwrap_or(false);
    if !has_url && srv.command.is_empty() {
        return json!({ "ok": false, "error": "url 与 command 至少提供一项" });
    }
    match idx {
        Some(i) => cfg.mcp.servers[i] = srv,
        None => cfg.mcp.servers.push(srv),
    }
    match cfg.save() {
        Ok(()) => mcp_servers_list(),
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
}

/// `mcp.servers.add`：新增/替换 MCP 服务器配置（name 唯一；url 或 command 至少一项）。
///
/// 同时支持 `args`（字符串数组）与 `env`（键值对象），与 `mcp.servers.update` 共用写入路径。
pub fn mcp_servers_add(params: &Value) -> Value {
    save_server(params, false)
}

/// `mcp.servers.update`：修改已存在的 MCP 服务器配置。
///
/// 入参 `{name, url?, command?, args?, env?}`；name 必须已存在。
/// `args` / `env` 提供时全量替换；返回同 `mcp.servers.list`。
pub fn mcp_servers_update(params: &Value) -> Value {
    save_server(params, true)
}

/// `mcp.servers.remove`：删除 MCP 服务器配置。
pub fn mcp_servers_remove(params: &Value) -> Value {
    let name = param_str(params, "name", "name", "").trim();
    if name.is_empty() {
        return json!({ "ok": false, "error": "缺少 name" });
    }
    let mut cfg = match Config::load() {
        Ok(cfg) => cfg,
        Err(e) => return json!({ "ok": false, "error": e.to_string() }),
    };
    if !cfg.mcp.servers.iter().any(|s| s.name == name) {
        return json!({
            "ok": false,
            "error": format!("MCP 服务器不存在: {name}"),
            "code": "MCP_SERVER_NOT_FOUND",
        });
    }
    cfg.mcp.servers.retain(|s| s.name != name);
    let credentials = super::chat::gateway_credentials();
    if let Err(error) = credentials.delete_record(&CredentialKey::new("mcp", name)) {
        return json!({ "ok": false, "error": format!("Bearer Token 删除失败: {error}") });
    }
    match cfg.save() {
        Ok(()) => mcp_servers_list(),
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
}

/// 连接一个已配置的 MCP 服务器并拉取工具名（带超时）。
///
/// 抽出共用实现，避免 `mcp.servers.probe` 与 `mcp.tools.list` 各写一遍连接逻辑
/// 而慢慢漂移（本项目已多次被「同一件事两处实现」咬到）。
async fn connect_and_list_tools(
    srv: &crate::persistence::config::McpServerConfig,
) -> std::result::Result<
    (
        crate::mcp::client::McpClient,
        Vec<crate::mcp::client::McpTool>,
        String,
    ),
    String,
> {
    let credentials = super::chat::gateway_credentials();
    let client = crate::mcp::client_from_config(srv, Some(&credentials))
        .map_err(|error| error.to_string())?;
    let endpoint = client.endpoint_identity();
    let budget = Duration::from_secs(MCP_PROBE_TIMEOUT_SECS);
    let fut = async {
        client.connect().await.map_err(|e| e.to_string())?;
        client.list_tools().await.map_err(|e| e.to_string())
    };
    match tokio::time::timeout(budget, fut).await {
        Ok(Ok(tools)) => Ok((client, tools, endpoint)),
        Ok(Err(e)) => Err(e),
        Err(_) => Err(format!(
            "探测超时（{}s 内未响应，疑似服务器无响应）",
            MCP_PROBE_TIMEOUT_SECS
        )),
    }
}

/// 探活工具名白名单：只调用语义上「只读、无副作用、无需业务参数」的 liveness 工具。
///
/// 严格限制是刻意的：探测动作不能为了拿证据去调用用户的业务工具（可能是写库、
/// 发消息、删数据）。没有候选时宁可如实报 `handshake_only`，也不乱调。
fn is_liveness_probe_name(name: &str) -> bool {
    let n = name.trim().to_ascii_lowercase();
    const EXACT: &[&str] = &[
        "ping",
        "health",
        "healthz",
        "health_check",
        "healthcheck",
        "version",
        "status",
        "list_tools",
    ];
    if EXACT.contains(&n.as_str()) {
        return true;
    }
    // 兼容 `fake_ping` / `mcp.health` 这类带前缀的命名。
    EXACT.iter().any(|s| {
        let under = format!("_{s}");
        let dotted = format!(".{s}");
        n.ends_with(under.as_str()) || n.ends_with(dotted.as_str())
    })
}

/// 该工具的 schema 是否声明了必填参数；声明了就绝不拿空参去调用。
fn has_required_params(tool: &crate::mcp::client::McpTool) -> bool {
    tool.input_schema
        .get("required")
        .and_then(Value::as_array)
        .map(|required| required.iter().any(Value::is_string))
        .unwrap_or(false)
}

/// 从探测到的工具里挑一个可安全调用的探活候选。
fn pick_liveness_probe_tool(
    tools: &[crate::mcp::client::McpTool],
) -> Option<&crate::mcp::client::McpTool> {
    let mut candidates: Vec<&crate::mcp::client::McpTool> = tools
        .iter()
        .filter(|tool| is_liveness_probe_name(&tool.name) && !has_required_params(tool))
        .collect();
    // 确定性：名字排序后取第一个，避免同一配置每次探测命中不同工具。
    candidates.sort_by(|a, b| a.name.cmp(&b.name));
    candidates.into_iter().next()
}

fn probe_output_preview(result: &crate::mcp::client::McpToolResult) -> String {
    let text = result
        .content
        .iter()
        .filter_map(|content| match content {
            crate::mcp::client::McpContent::Text { text } => Some(text.as_str()),
            crate::mcp::client::McpContent::Resource { text, .. } => Some(text.as_str()),
            crate::mcp::client::McpContent::Image { .. } => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    let text = text.trim();
    if text.chars().count() <= 300 {
        text.to_string()
    } else {
        let mut truncated: String = text.chars().take(300).collect();
        truncated.push('…');
        truncated
    }
}

/// 对探测到的服务器发一次真实 `tools/call`（仅限白名单探活工具 + 空参）。
///
/// 返回值同时携带成功/失败、原始错误原文与被调工具名，供 UI 显示「验证到哪一步」。
async fn verify_with_tools_call(
    client: &crate::mcp::client::McpClient,
    tool: &crate::mcp::client::McpTool,
) -> Value {
    let args = std::collections::HashMap::new();
    let budget = Duration::from_secs(MCP_PROBE_TIMEOUT_SECS);
    match tokio::time::timeout(budget, client.call_tool(&tool.name, &args)).await {
        Ok(Ok(result)) => json!({
            "tool": tool.name,
            "ok": !result.is_error,
            "isError": result.is_error,
            "output": probe_output_preview(&result),
        }),
        Ok(Err(e)) => json!({
            "tool": tool.name,
            "ok": false,
            "isError": true,
            "error": e.to_string(),
        }),
        Err(_) => json!({
            "tool": tool.name,
            "ok": false,
            "isError": true,
            "error": format!("tools/call 超时（{MCP_PROBE_TIMEOUT_SECS}s 内未返回）"),
        }),
    }
}

/// 由探针结果推导「验证到哪一步」的三元组（可验证性 + 契约字段 + 人读文案）。
fn probe_verification(call_probe: Option<&Value>) -> (bool, &'static str, &'static str) {
    let call_verified = call_probe
        .and_then(|probe| probe.get("ok"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if call_verified {
        (
            true,
            "tools_call_ok",
            "握手、工具列表与一次只读探活调用均通过",
        )
    } else if call_probe.is_some() {
        (
            false,
            "tools_call_failed",
            "握手与工具列表通过，但探活调用失败（原始错误见 callProbe.error）",
        )
    } else {
        (
            false,
            "handshake_only",
            "握手与工具列表通过；没有可安全探活的只读工具，未验证调用",
        )
    }
}

/// `mcp.servers.setEnabled`：启用/停用一个已配置的 MCP 服务器。
///
/// 停用不只写 `enabled=false`：同步停掉同名插件进程、关闭已建立的 stdio 宿主，
/// 再把真实运行期结果写进响应。此前只落盘就回 `ok:true`，用户点「停用」后
/// 进程仍在跑、工具仍可调用，是典型的「回了成功但没做事」。
///
/// 启用不立即建立连接（连接在下一轮按配置懒建立），响应里用
/// `runtimeEffect = "next_turn"` 如实说明；停用则用 `"stopped_now"`。
pub async fn mcp_servers_set_enabled(params: &Value) -> Value {
    let name = param_str(params, "name", "name", "").trim();
    if name.is_empty() {
        return json!({ "ok": false, "error": "缺少 name" });
    }
    let Some(enabled) = params.get("enabled").and_then(Value::as_bool) else {
        return json!({ "ok": false, "error": "enabled 必须是布尔值", "code": "INVALID_REQUEST" });
    };
    let mut cfg = match Config::load() {
        Ok(c) => c,
        Err(e) => return json!({ "ok": false, "error": e.to_string() }),
    };
    let Some(srv) = cfg.mcp.servers.iter_mut().find(|s| s.name == name) else {
        return json!({
            "ok": false,
            "error": format!("MCP 服务器不存在: {name}"),
            "code": "MCP_SERVER_NOT_FOUND",
        });
    };
    let command = srv.command.trim().to_string();
    let args = srv.args.clone();
    let env = srv.env.clone();
    srv.enabled = enabled;
    if let Err(e) = cfg.save() {
        return json!({ "ok": false, "error": e.to_string() });
    }

    let mut out = mcp_servers_list();
    let Some(obj) = out.as_object_mut() else {
        return out;
    };
    if enabled {
        // 连接按轮次懒建立，本调用无法替下一轮握手；如实标注而不是假装已生效。
        obj.insert("runtimeEffect".to_string(), json!("next_turn"));
        return out;
    }

    // 停用：把「已经存在的运行体」真正收掉。
    let (plugin_was_running, host_closed) = stop_runtime_for(name, &command, &args, env).await;
    obj.insert(
        "runtimeEffect".to_string(),
        json!(if plugin_was_running || host_closed {
            "stopped_now"
        } else {
            "no_persistent_session"
        }),
    );
    obj.insert("stoppedPlugin".to_string(), json!(plugin_was_running));
    obj.insert("closedStdioHost".to_string(), json!(host_closed));
    out
}

/// 停掉一个服务器可能存在的运行期载体，返回 `(插件进程是否真的在跑, stdio 宿主是否关闭)`。
///
/// 存在的载体有两类：`plugins.mcp.start` 起的子进程，以及 stdio 配置在
/// `HostManager` 里的共享进程。两者都按同一个 `name`/命令推导，不能只写配置。
async fn stop_runtime_for(
    name: &str,
    command: &str,
    args: &[String],
    env: std::collections::HashMap<String, String>,
) -> (bool, bool) {
    let plugin_stopped = crate::plugins::mcp_launch::stop(name).await;
    let plugin_was_running = plugin_stopped
        .get("stopped")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let host_closed = if command.is_empty() {
        false
    } else {
        let endpoint = crate::mcp::client::McpClient::new_stdio_scoped(name, command, args, env)
            .endpoint_identity();
        crate::mcp::host::HostManager::global().shutdown(&endpoint)
    };
    (plugin_was_running, host_closed)
}

/// `mcp.servers.probe`：连接 MCP 服务器并拉取工具目录。
pub async fn mcp_servers_probe(params: &Value) -> Result<Value, RpcError> {
    let name = param_str(params, "name", "name", "");
    let cfg = Config::load().map_err(|e| RpcError::new("CONFIG_LOAD_FAILED", e.to_string()))?;
    let srv = cfg
        .mcp
        .servers
        .iter()
        .find(|s| s.name == name)
        .ok_or_else(|| {
            RpcError::new("MCP_SERVER_NOT_FOUND", format!("MCP 服务器不存在: {name}"))
        })?;
    probe_dsn_precheck(srv)?;
    let (client, tools, endpoint) = connect_and_list_tools(srv)
        .await
        .map_err(|e| RpcError::new("MCP_PROBE_FAILED", format!("探测 {name} 失败：{e}")))?;
    // 握手 + tools/list 只证明「服务器能回话」，不证明「工具能调用」。
    // 对白名单里的只读探活工具补一次真实 tools/call，把伪就绪暴露出来。
    let call_probe = match pick_liveness_probe_tool(&tools) {
        Some(tool) => Some(verify_with_tools_call(&client, tool).await),
        None => None,
    };
    let (call_verified, verification, note) = probe_verification(call_probe.as_ref());
    // 宿主里可能已有真实调用留下的失败原因（isError / 熔断）：一并透出。
    let host = crate::mcp::host::HostManager::global().status(&endpoint);
    let last_error = host.as_ref().and_then(|s| s.last_error.clone());
    let pid = host.as_ref().and_then(|s| s.pid);
    let initialize_count = host.as_ref().map(|s| s.initialize_count);
    let trim = trim_tools_for_display(&tools);
    Ok(json!({
        "ok": true,
        "server": name,
        "url": srv.url.clone().unwrap_or_default(),
        "command": srv.command.trim(),
        "endpoint": endpoint,
        "pid": pid,
        "initializeCount": initialize_count,
        "tools": trim.shown_tools.iter().map(|t| json!({
            "name": t.name,
            "description": t.description,
        })).collect::<Vec<_>>(),
        // 服务端裁剪必须可见：total 是探测到的总数，shown 是实际下发的数量，
        // trimmedTools 是**被裁掉的工具名**（不是只给数量）。
        "shown": trim.shown,
        "total": trim.total,
        "truncated": trim.truncated,
        "budget": trim.budget,
        "trimmedTools": trim.trimmed_tools,
        // 只有真实 `tools/call` 成功才允许标「验证可用」。
        "callVerified": call_verified,
        "verification": verification,
        "callProbe": call_probe,
        "lastError": last_error,
        "note": note,
    }))
}

/// 探测前的 DSN 预检：需要 DSN 但未配置 → 直接回 `MCP_DSN_REQUIRED`，不去连。
///
/// 这不是「猜」：`dsnRequired` 来自 catalog 的 `needsTarget`，`dsnConfigured` 来自
/// 配置里的 `dsn` 字段。没有 DSN 的库连也连不上，先拦住能省一次超时等待。
fn probe_dsn_precheck(
    srv: &crate::persistence::config::McpServerConfig,
) -> std::result::Result<(), RpcError> {
    if dsn_required(srv) && !dsn_configured(srv) {
        return Err(RpcError::new(
            "MCP_DSN_REQUIRED",
            format!(
                "{} 需要先配置 DSN（catalog needsTarget=database_unreachable）；密钥只写不回显",
                srv.name
            ),
        ));
    }
    Ok(())
}

/// 服务端展示预算裁剪的结果（探测响应与界面共用同一套数字）。
pub struct TrimmedTools<'a> {
    /// 实际下发的工具（前 `budget` 个）。
    pub shown_tools: Vec<&'a crate::mcp::client::McpTool>,
    pub shown: usize,
    pub total: usize,
    pub truncated: bool,
    pub budget: usize,
    /// 被裁掉的工具名（逐个给出，不只给数量）。
    pub trimmed_tools: Vec<String>,
}

/// 按单台展示预算裁剪，并把「裁掉了谁」如实记账。
pub fn trim_tools_for_display(tools: &[crate::mcp::client::McpTool]) -> TrimmedTools<'_> {
    let budget = crate::mcp::activation::MAX_TOOLS_PER_SERVER;
    let total = tools.len();
    let shown_tools: Vec<_> = tools.iter().take(budget).collect();
    let trimmed_tools: Vec<String> = tools.iter().skip(budget).map(|t| t.name.clone()).collect();
    TrimmedTools {
        shown: shown_tools.len(),
        shown_tools,
        total,
        truncated: total > budget,
        budget,
        trimmed_tools,
    }
}

/// 单个服务器的探测结果（失败被隔离：一个服务器连不上不影响其它服务器）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerToolProbe {
    pub server: String,
    pub tools: Vec<String>,
    pub error: Option<String>,
}

/// 纯函数：把各服务器探测结果聚合成 RPC 载荷。
///
/// - `tools` 去重（同名工具可能被多个服务器提供）并按名排序，供前端做来源徽标；
/// - `servers` 逐服务器如实报告成功/失败与计数——**失败不隐藏**，也不把失败
///   服务器的 `count` 填成 0 冒充「没有工具」；
/// - 无服务器时 `ok: true`（配置为空是正常状态，不是错误）。
pub fn aggregate_tool_list(results: &[ServerToolProbe], age_ms: u64, cached: bool) -> Value {
    // BTreeMap 一次给出「去重 + 按名排序 + 首次出现的来源胜出」，
    // 输出顺序与服务器配置顺序无关（前端渲染稳定，不随配置抖动）。
    let mut by_name: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    for r in results {
        if r.error.is_some() {
            continue;
        }
        for t in &r.tools {
            by_name.entry(t.clone()).or_insert_with(|| r.server.clone());
        }
    }
    let tools: Vec<Value> = by_name
        .iter()
        .map(|(name, server)| json!({ "name": name, "server": server }))
        .collect();
    let total = by_name.len();
    let servers: Vec<Value> = results
        .iter()
        .map(|r| {
            json!({
                "name": r.server,
                "ok": r.error.is_none(),
                "count": if r.error.is_none() { Some(r.tools.len()) } else { None },
                "error": r.error,
            })
        })
        .collect();
    let all_ok = results.iter().all(|r| r.error.is_none());
    json!({
        "ok": all_ok,
        "tools": tools,
        "servers": servers,
        "total": total,
        "cached": cached,
        "ageMs": age_ms,
    })
}

/// 工具清单缓存（进程级；`at` 为空表示从未探测过）。
#[derive(Default)]
struct ToolsCache {
    at: Option<Instant>,
    value: Option<Value>,
}

impl ToolsCache {
    /// 取缓存值；超过 `ttl` 视为过期（返回 None）。
    fn get_at(&self, now: Instant, ttl: Duration) -> Option<Value> {
        let at = self.at?;
        if now.duration_since(at) >= ttl {
            return None;
        }
        self.value.clone()
    }
    fn put_at(&mut self, now: Instant, value: Value) {
        self.at = Some(now);
        self.value = Some(value);
    }
}

fn tools_cache() -> &'static Mutex<ToolsCache> {
    static C: OnceLock<Mutex<ToolsCache>> = OnceLock::new();
    C.get_or_init(|| Mutex::new(ToolsCache::default()))
}

/// 只读模式（`cachedOnly`）的响应构造（纯函数，便于确定性测试）。
///
/// 有陈旧缓存就给缓存并标注 `stale: true`；从未探测过则给空清单 + 说明，
/// **绝不**因为「没数据」就悄悄去探测（渲染路径不该有网络副作用）。
fn stale_view(stale: Option<Value>) -> Value {
    match stale {
        Some(mut v) => {
            if let Some(obj) = v.as_object_mut() {
                obj.insert("cached".to_string(), json!(true));
                obj.insert("stale".to_string(), json!(true));
                obj.insert("ageMs".to_string(), Value::Null);
            }
            v
        }
        None => json!({
            "ok": true,
            "tools": [],
            "servers": [],
            "total": 0,
            "cached": false,
            "stale": true,
            "ageMs": Value::Null,
            "note": "尚未探测过 MCP 工具；显式调用 mcp.tools.list（不带 cachedOnly）触发探测",
        }),
    }
}

/// `mcp.tools.list`：列出所有已配置 MCP 服务器提供的工具（带 TTL 缓存）。
///
/// 存在意义：`tools.catalog` 只覆盖**本地**工具，前端因此无法判断某个工具是否
/// 来自 MCP 服务器（聊天工具卡片的来源徽标恒不显示）。本方法补上这份清单。
///
/// 探测本身是网络/子进程 IO，故：① 逐服务器 8s 超时，绝不挂住 RPC；
/// ② 结果缓存 60s，重复调用直接复用（响应里 `cached`/`ageMs` 如实标注）。
///
/// `cached_only = true` 时**只读缓存、绝不探测**（无论是否过期）：聊天渲染路径
/// 用它做来源查询，渲染过程中不该产生网络/子进程副作用；缓存为空则如实返回
/// `stale: true` 的空清单，由显式探测（`cached_only = false`）去填。
pub async fn mcp_tools_list(cached_only: bool) -> Result<Value, RpcError> {
    let ttl = Duration::from_secs(MCP_TOOLS_TTL_SECS);
    let now = Instant::now();
    let cached = {
        let g = tools_cache().lock().unwrap_or_else(|e| e.into_inner());
        g.get_at(now, ttl).map(|v| {
            let age =
                g.at.map(|at| now.duration_since(at).as_millis() as u64)
                    .unwrap_or(0);
            (v, age)
        })
    };
    if let Some((mut hit, age_ms)) = cached {
        if let Some(obj) = hit.as_object_mut() {
            obj.insert("cached".to_string(), json!(true));
            obj.insert("ageMs".to_string(), json!(age_ms));
        }
        return Ok(hit);
    }
    if cached_only {
        // 只读模式：给出陈旧缓存（若有）或空清单，绝不触发探测。
        let stale = tools_cache()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .value
            .clone();
        return Ok(stale_view(stale));
    }

    let cfg = Config::load().map_err(|e| RpcError::new("CONFIG_LOAD_FAILED", e.to_string()))?;
    let mut results: Vec<ServerToolProbe> = Vec::with_capacity(cfg.mcp.servers.len());
    let mut disabled: Vec<String> = Vec::new();
    for srv in &cfg.mcp.servers {
        // 停用的服务器不参与批量探测：它们不在运行期工具面里，
        // 连接失败也不该把整体 `ok` 拉黑。
        if !srv.enabled {
            disabled.push(srv.name.clone());
            continue;
        }
        if let Err(e) = probe_dsn_precheck(srv) {
            results.push(ServerToolProbe {
                server: srv.name.clone(),
                tools: Vec::new(),
                error: Some(format!("MCP_DSN_REQUIRED: {}", e.message)),
            });
            continue;
        }
        match connect_and_list_tools(srv).await {
            Ok((_client, tools, _endpoint)) => results.push(ServerToolProbe {
                server: srv.name.clone(),
                tools: tools.into_iter().map(|t| t.name).collect(),
                error: None,
            }),
            Err(e) => results.push(ServerToolProbe {
                server: srv.name.clone(),
                tools: Vec::new(),
                error: Some(e),
            }),
        }
    }
    let mut value = aggregate_tool_list(&results, 0, false);
    if let Some(obj) = value.as_object_mut() {
        obj.insert("disabled".to_string(), json!(disabled));
    }
    tools_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .put_at(now, value.clone());
    Ok(value)
}

/// 清空工具清单缓存（单测隔离用）。
#[cfg(test)]
pub fn reset_tools_cache_for_test() {
    *tools_cache().lock().unwrap_or_else(|e| e.into_inner()) = ToolsCache::default();
}

#[cfg(test)]
mod server_write_tests {
    use super::*;

    #[test]
    fn read_args_rejects_non_string_entries() {
        assert_eq!(read_args(&json!({})).unwrap(), None);
        assert_eq!(
            read_args(&json!({ "args": ["--port", "8080"] })).unwrap(),
            Some(vec!["--port".to_string(), "8080".to_string()])
        );
        assert!(read_args(&json!({ "args": ["ok", 1] })).is_err());
        assert!(read_args(&json!({ "args": "--port 8080" })).is_err());
    }

    #[test]
    fn read_env_rejects_non_object_and_non_string_values() {
        assert_eq!(read_env(&json!({})).unwrap(), None);
        let env = read_env(&json!({ "env": { "API_KEY": "secret" } }))
            .unwrap()
            .unwrap();
        assert_eq!(env.get("API_KEY").map(String::as_str), Some("secret"));
        assert!(read_env(&json!({ "env": ["API_KEY=secret"] })).is_err());
        assert!(read_env(&json!({ "env": { "PORT": 8080 } })).is_err());
    }
}

#[cfg(test)]
mod status_tests {
    use super::*;
    use crate::mcp::client::McpClient;
    use crate::mcp::host::HostManager;
    use crate::persistence::config::McpServerConfig;
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};

    fn python() -> String {
        for candidate in ["python", "python3", "py"] {
            let ok = Command::new(candidate)
                .arg("--version")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if ok {
                return candidate.to_string();
            }
        }
        panic!("找不到 python：状态接口用例需要一个能跑 stdio MCP 的解释器");
    }

    /// 负控夹具：握手/列表都通、`tools/call` 恒返回 `isError`（不是本测试自造的一段假 JSON）。
    fn fake_ready_fixture() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../scripts/mcp-honesty-fixtures/fake_ready_server.py")
    }

    fn srv(name: &str, args: Vec<String>) -> McpServerConfig {
        McpServerConfig {
            name: name.to_string(),
            command: python(),
            args,
            env: HashMap::new(),
            url: None,
            enabled: true,
            dsn: None,
            secret_env: Vec::new(),
            bearer_token_env: None,
            bearer_token_ref: None,
        }
    }

    /// ① 握手与工具列表都通过、真实 `tools/call` 恒失败 → 状态行必须 `ready=false` 且 `lastError` 非空。
    #[tokio::test]
    async fn status_reflects_ready_but_failing_tool_call() {
        let args = vec![fake_ready_fixture().to_string_lossy().to_string()];
        let client = McpClient::new_stdio_scoped("status-fake", &python(), &args, HashMap::new());
        let endpoint = client.endpoint_identity();

        client.connect().await.expect("握手应通过");
        let tools = client.list_tools().await.expect("tools/list 应通过");
        assert_eq!(tools.len(), 3, "夹具声明 3 个工具");
        let call = client
            .call_tool("fake_ping", &HashMap::new())
            .await
            .expect("夹具会正常回包（isError=true），不是传输错误");
        assert!(call.is_error, "夹具的 tools/call 必须是 isError");

        let statuses = HostManager::global().statuses();
        let row = server_status_row(&srv("status-fake", args), &statuses);
        assert_eq!(row["running"], true, "进程确实在跑");
        assert_eq!(row["ready"], false, "调用失败后不得再报就绪");
        assert!(
            row["lastError"].as_str().is_some_and(|e| !e.is_empty()),
            "必须带出真实失败原因: {row}"
        );
        assert_eq!(row["callVerified"], false, "没有成功调用证据");
        assert!(
            row["statusText"]
                .as_str()
                .is_some_and(|t| t.contains("失败")),
            "人读文案要说明失败: {row}"
        );

        HostManager::global().shutdown(&endpoint);
    }

    /// ② 宿主里没有条目的服务必须显式「未启动」，不得回空对象或看起来正常的零值。
    #[test]
    fn status_marks_unstarted_server_instead_of_empty_object() {
        let row = server_status_row(&srv("never-started", vec!["x.py".into()]), &[]);
        assert_eq!(row["running"], false);
        assert_eq!(row["ready"], false);
        assert_eq!(row["pid"], Value::Null);
        assert_eq!(row["initializeCount"], Value::Null);
        assert_eq!(row["callVerified"], false);
        assert_eq!(row["status"], "not_started");
        assert!(
            row["statusText"]
                .as_str()
                .is_some_and(|t| t.contains("未启动")),
            "必须标明未启动: {row}"
        );
        assert!(row["tools"].as_array().is_some_and(|t| t.is_empty()));
    }

    /// ③ 同命令行、不同配置名 → 状态里各自一行，pid 不同、各自只 initialize 一次。
    #[tokio::test]
    async fn status_lists_two_instances_of_same_command_line() {
        let args = vec![fake_ready_fixture().to_string_lossy().to_string()];
        let a = McpClient::new_stdio_scoped("instance-a", &python(), &args, HashMap::new());
        let b = McpClient::new_stdio_scoped("instance-b", &python(), &args, HashMap::new());
        a.connect().await.expect("A 握手");
        b.connect().await.expect("B 握手");
        assert!(
            a.endpoint_identity() != b.endpoint_identity(),
            "不同配置名必须是不同端点"
        );

        let statuses = HostManager::global().statuses();
        let rows = [
            server_status_row(&srv("instance-a", args.clone()), &statuses),
            server_status_row(&srv("instance-b", args), &statuses),
        ];
        for row in &rows {
            assert_eq!(row["running"], true, "两台都应在跑: {row}");
            assert_eq!(row["initializeCount"], 1);
            assert_ne!(row["pid"], Value::Null);
        }
        assert_ne!(rows[0]["pid"], rows[1]["pid"], "两台不得共用子进程");
        assert_ne!(rows[0]["endpoint"], rows[1]["endpoint"]);

        HostManager::global().shutdown(a.endpoint_identity().as_str());
        HostManager::global().shutdown(b.endpoint_identity().as_str());
    }

    /// 真调用证据：握手/列表都通但 `tools/call` 恒失败的服务，探测必须报
    /// `tools_call_failed` + 原始错误，而不是继续显示「正常」。
    #[tokio::test]
    async fn probe_verification_detects_fake_ready_server() {
        let srv = srv(
            "probe-fake",
            vec![fake_ready_fixture().to_string_lossy().to_string()],
        );
        let (client, tools, endpoint) = connect_and_list_tools(&srv)
            .await
            .expect("握手与 tools/list 应通过");
        assert_eq!(tools.len(), 3, "夹具声明 3 个工具");
        let picked = pick_liveness_probe_tool(&tools).expect("fake_ping 应被选中");
        assert_eq!(picked.name, "fake_ping");
        let probe = verify_with_tools_call(&client, picked).await;
        assert_eq!(probe["ok"], false, "夹具的 tools/call 必须判失败: {probe}");
        assert_eq!(probe["isError"], true);
        let (verified, verification, note) = probe_verification(Some(&probe));
        assert!(!verified);
        assert_eq!(verification, "tools_call_failed");
        assert!(note.contains("失败"), "{note}");
        HostManager::global().shutdown(&endpoint);
    }
}

#[cfg(test)]
mod contract_tests {
    use super::*;
    use crate::mcp::client::McpTool;
    use crate::persistence::config::McpServerConfig;
    use std::collections::HashMap;

    fn cfg(name: &str) -> McpServerConfig {
        McpServerConfig {
            name: name.to_string(),
            command: "uvx".to_string(),
            args: Vec::new(),
            env: HashMap::new(),
            url: None,
            enabled: true,
            dsn: None,
            secret_env: Vec::new(),
            bearer_token_env: None,
            bearer_token_ref: None,
        }
    }

    fn tool(name: &str) -> McpTool {
        McpTool {
            name: name.to_string(),
            description: String::new(),
            input_schema: serde_json::json!({}),
        }
    }

    /// `mcp.servers.list` 的两个 DSN 字段：必需来自 catalog，已配置来自 config.dsn。
    /// 特别钉死「env 有键 ≠ 已配置 DSN」——那正是界面原先的推断。
    #[test]
    fn list_dsn_flags_come_from_facts_not_env() {
        let mut srv = cfg("mysql");
        srv.env.insert("SOME_KEY".to_string(), "v".to_string());
        let row = server_list_row(&srv);
        assert_eq!(row["dsnRequired"], true, "catalog needsTarget 决定必需");
        assert_eq!(
            row["dsnConfigured"], false,
            "env 有键不等于配置了 DSN（禁止推断）"
        );

        srv.dsn = Some("mysql://user:pass@127.0.0.1/db".to_string());
        let row = server_list_row(&srv);
        assert_eq!(row["dsnConfigured"], true, "dsn 字段非空才算已配置");
        assert!(
            !row.to_string().contains("mysql://user:pass"),
            "DSN 值绝不允许回显: {row}"
        );

        // 非数据库 server：不要求 DSN。
        let row = server_list_row(&cfg("fetch"));
        assert_eq!(row["dsnRequired"], false);
        assert_eq!(row["dsnConfigured"], false);
    }

    /// `mcp.servers.probe` 的工具裁剪字段：total 是探测总数，shown 是下发数，
    /// trimmedTools 必须是被裁掉的具体工具名。
    #[test]
    fn probe_trimming_reports_dropped_tool_names() {
        let tools: Vec<McpTool> = (0..10).map(|i| tool(&format!("tool_{i}"))).collect();
        let trim = trim_tools_for_display(&tools);
        assert_eq!(trim.total, 10);
        assert_eq!(trim.shown, crate::mcp::activation::MAX_TOOLS_PER_SERVER);
        assert_eq!(trim.budget, crate::mcp::activation::MAX_TOOLS_PER_SERVER);
        assert!(trim.truncated);
        assert_eq!(trim.trimmed_tools, vec!["tool_8", "tool_9"]);

        // 未超预算：不裁、不误报 truncated。
        let small: Vec<McpTool> = (0..3).map(|i| tool(&format!("t{i}"))).collect();
        let trim = trim_tools_for_display(&small);
        assert_eq!(trim.shown, 3);
        assert!(!trim.truncated);
        assert!(trim.trimmed_tools.is_empty());
    }

    /// 探测真实调用只能落在「白名单 + 无必填参数」的只读探活工具上。
    ///
    /// 宁可返回 `handshake_only`，也不能为了拿证据去调业务工具（可能写库/发消息）。
    #[test]
    fn liveness_probe_picks_only_safe_no_arg_tools() {
        assert!(is_liveness_probe_name("ping"));
        assert!(is_liveness_probe_name("fake_ping"));
        assert!(is_liveness_probe_name("mcp.health"));
        assert!(is_liveness_probe_name("healthz"));
        assert!(!is_liveness_probe_name("run_query"));
        assert!(!is_liveness_probe_name("delete_user"));

        let mut ping = tool("fake_ping");
        ping.input_schema = json!({"type": "object", "properties": {}});
        let mut required_ping = tool("ping");
        required_ping.input_schema = json!({
            "type": "object",
            "properties": {"host": {"type": "string"}},
            "required": ["host"]
        });
        assert!(has_required_params(&required_ping));

        // 业务工具 + 有必填参数的探活名 + 合法候选：只能选合法候选。
        let mut z_ping = tool("z_ping");
        z_ping.input_schema = json!({"type": "object"});
        let tools = vec![tool("query"), required_ping, ping, z_ping];
        let picked = pick_liveness_probe_tool(&tools).expect("应选中 fake_ping");
        assert_eq!(picked.name, "fake_ping");

        // 没有安全候选时必须返回 None（不得退化成乱调）。
        let only_business = vec![tool("query")];
        assert!(pick_liveness_probe_tool(&only_business).is_none());
    }

    /// 没有安全探活候选时必须回「仅握手、未验证调用」，不得假装已验证。
    #[test]
    fn probe_without_safe_candidate_reports_handshake_only() {
        let (verified, verification, note) = probe_verification(None);
        assert!(!verified, "没有 tools/call 证据不得标已验证");
        assert_eq!(verification, "handshake_only");
        assert!(note.contains("未验证调用"), "{note}");

        let failed = json!({"ok": false, "error": "boom"});
        let (verified, verification, note) = probe_verification(Some(&failed));
        assert!(!verified);
        assert_eq!(verification, "tools_call_failed");
        assert!(note.contains("失败"), "{note}");

        let ok = json!({"ok": true});
        assert!(probe_verification(Some(&ok)).0);
    }

    /// 探测前 DSN 预检：需要但未配置 → `MCP_DSN_REQUIRED`；配置后放行。
    #[test]
    fn probe_precheck_reports_mcp_dsn_required() {
        let mut srv = cfg("mysql");
        let err = probe_dsn_precheck(&srv).unwrap_err();
        assert_eq!(err.code, "MCP_DSN_REQUIRED");
        assert!(err.message.contains("DSN"));

        srv.dsn = Some("mysql://127.0.0.1/db".to_string());
        assert!(probe_dsn_precheck(&srv).is_ok(), "配置后应放行");

        let other = cfg("fetch");
        assert!(
            probe_dsn_precheck(&other).is_ok(),
            "非数据库 server 不受影响"
        );
    }
}

#[cfg(test)]
mod tool_list_tests {
    use super::*;

    fn probe(server: &str, tools: &[&str]) -> ServerToolProbe {
        ServerToolProbe {
            server: server.to_string(),
            tools: tools.iter().map(|t| t.to_string()).collect(),
            error: None,
        }
    }

    #[test]
    fn aggregate_dedupes_and_sorts_tools_across_servers() {
        let v = aggregate_tool_list(
            &[
                probe("baota", &["baota_system_info", "shared_tool"]),
                probe("other", &["alpha", "shared_tool"]),
            ],
            0,
            false,
        );
        assert_eq!(v["ok"], true);
        assert_eq!(v["total"], 3, "同名工具只应出现一次");
        let names: Vec<&str> = v["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, vec!["alpha", "baota_system_info", "shared_tool"]);
        // 来源必须带上：前端靠它显示 MCP 徽标
        let shared = v["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == "shared_tool")
            .unwrap();
        assert_eq!(shared["server"], "baota");
    }

    /// 一个服务器失败不得污染其它服务器的结果，也不得把失败伪装成「零工具」。
    #[test]
    fn aggregate_isolates_failures_and_never_fakes_zero_tools() {
        let v = aggregate_tool_list(
            &[
                probe("ok-server", &["t1"]),
                ServerToolProbe {
                    server: "dead-server".to_string(),
                    tools: Vec::new(),
                    error: Some("连接被拒绝".to_string()),
                },
            ],
            0,
            false,
        );
        assert_eq!(v["ok"], false, "存在失败服务器时整体不得报 ok");
        assert_eq!(v["total"], 1, "失败服务器的工具不得计入");
        let servers = v["servers"].as_array().unwrap();
        let dead = servers.iter().find(|s| s["name"] == "dead-server").unwrap();
        assert_eq!(dead["ok"], false);
        assert_eq!(dead["error"], "连接被拒绝");
        assert!(
            dead["count"].is_null(),
            "失败服务器的 count 必须为 null，不得填 0 冒充「没有工具」"
        );
        let alive = servers.iter().find(|s| s["name"] == "ok-server").unwrap();
        assert_eq!(alive["count"], 1);
    }

    #[test]
    fn aggregate_with_no_servers_is_ok_not_an_error() {
        let v = aggregate_tool_list(&[], 0, false);
        assert_eq!(v["ok"], true, "未配置服务器是正常状态");
        assert_eq!(v["total"], 0);
        assert_eq!(v["servers"].as_array().map(Vec::len), Some(0));
    }

    #[test]
    fn cache_honours_ttl_and_reports_age() {
        let mut c = ToolsCache::default();
        let t0 = Instant::now();
        assert!(
            c.get_at(t0, Duration::from_secs(60)).is_none(),
            "未探测过应无缓存"
        );

        c.put_at(t0, json!({ "total": 2 }));
        assert_eq!(c.get_at(t0, Duration::from_secs(60)).unwrap()["total"], 2);
        // TTL 边界：恰好到期即视为过期（避免用过期数据冒充新鲜）
        assert!(c
            .get_at(t0 + Duration::from_secs(60), Duration::from_secs(60))
            .is_none());
        assert!(c
            .get_at(t0 + Duration::from_secs(59), Duration::from_secs(60))
            .is_some());
    }

    #[test]
    fn reset_clears_cache() {
        let t0 = Instant::now();
        tools_cache()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .put_at(t0, json!({ "total": 1 }));
        assert!(tools_cache()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_at(t0, Duration::from_secs(60))
            .is_some());
        reset_tools_cache_for_test();
        assert!(tools_cache()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get_at(Instant::now(), Duration::from_secs(60))
            .is_none());
    }

    /// 只读模式：从未探测过时必须给**空清单 + 说明**（而不是偷偷去探测），
    /// 否则聊天渲染就会产生网络/子进程副作用。
    #[test]
    fn stale_view_without_cache_is_empty_and_explains_why() {
        let v = stale_view(None);
        assert_eq!(v["ok"], true, "没探测过不是错误");
        assert_eq!(v["total"], 0);
        assert_eq!(v["cached"], false);
        assert_eq!(v["stale"], true);
        assert!(
            v["note"].as_str().is_some_and(|n| n.contains("cachedOnly")),
            "须说明如何触发真实探测"
        );
    }

    #[test]
    fn stale_view_returns_stale_cache_marked_stale() {
        let v = stale_view(Some(
            json!({ "total": 3, "tools": [{ "name": "x", "server": "s" }] }),
        ));
        assert_eq!(v["total"], 3, "陈旧缓存仍然有用，不该丢弃");
        assert_eq!(v["stale"], true, "须如实标注是陈旧数据");
        assert!(v["ageMs"].is_null(), "陈旧数据不得报一个假的年龄");
    }
}

#[cfg(test)]
mod set_enabled_tests {
    use super::*;

    /// 回归：停用必须真的收掉运行中的插件进程。
    ///
    /// 修复前 `setEnabled` 只写 `enabled=false` 就回 `ok:true`；这里登记一个真实
    /// 存活进程后走 `stop_runtime_for`，进程必须被停掉，否则本测试红。
    #[tokio::test]
    async fn disable_stops_running_plugin_instead_of_only_writing_config() {
        let name = "test-setenabled-plugin";
        crate::plugins::mcp_launch::debug_insert_running_proc(name).await;
        assert!(
            crate::plugins::mcp_launch::is_running(name),
            "前置：夹具进程必须在跑"
        );

        let (plugin_was_running, host_closed) =
            stop_runtime_for(name, "", &[], std::collections::HashMap::new()).await;

        assert!(plugin_was_running, "停用必须真的停掉运行中的插件进程");
        assert!(!host_closed, "无命令的插件条目不应误报关闭 stdio 宿主");
        assert!(
            !crate::plugins::mcp_launch::is_running(name),
            "停用后运行态必须为 false"
        );
    }
}
