//! MCP 客户端
//!
//! 实现 Model Context Protocol 客户端，用于连接 MCP Server 发现和调用工具。
//! 支持 HTTP JSON-RPC 与 stdio（子进程 JSON-RPC over stdin/stdout）两种传输。

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};

use crate::mcp::host::HostManager;

/// stdio MCP 单次读取的超时。一个挂死的 MCP server 不得让握手 / tools/list /
/// tools/call 无限阻塞（HTTP 路径早已有超时，stdio 此前没有）。
pub const STDIO_READ_TIMEOUT: Duration = Duration::from_secs(30);

/// 一次重连前的退避时长（毫秒）。
///
/// 刚失败的端点立刻重试往往同样失败（server 还在重启 / 连接池未回收）。
/// 可用 `MARGUERITE_MCP_RECONNECT_BACKOFF_MS` 覆盖；`0` = 不退避（测试场景）。
const RECONNECT_BACKOFF_MS: u64 = 250;

/// 重连前退避一次（**有界**：只睡一次，不做指数退避——重连本身只允许一次）。
async fn reconnect_backoff() {
    let ms = std::env::var("MARGUERITE_MCP_RECONNECT_BACKOFF_MS")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or(RECONNECT_BACKOFF_MS);
    if ms > 0 {
        tokio::time::sleep(Duration::from_millis(ms)).await;
    }
}

/// MCP 控制面（健康探测 / `initialize`）的 HTTP 超时。
///
/// 与工具超时走**同一条**优先级链（env > 配置 > 静态默认 + 硬上限钳制），
/// 不再在调用点写死字面量。覆盖变量：`MARGUERITE_TOOL_TIMEOUT_SECS_MCP_CONNECT`。
fn control_plane_timeout() -> Duration {
    let base = Duration::from_secs(10);
    crate::agent::timeout_resolver::resolve_with_static_default(
        base,
        &crate::agent::timeout_resolver::TimeoutOverrides::from_env("mcp_connect"),
    )
    .timeout
}

/// `tools/list` 的 HTTP 超时。
///
/// 覆盖变量：`MARGUERITE_TOOL_TIMEOUT_SECS_MCP_LIST_TOOLS`。
fn list_tools_timeout() -> Duration {
    let base = Duration::from_secs(30);
    crate::agent::timeout_resolver::resolve_with_static_default(
        base,
        &crate::agent::timeout_resolver::TimeoutOverrides::from_env("mcp_list_tools"),
    )
    .timeout
}

/// `tools/call` 的 HTTP 超时。
///
/// 覆盖变量：`MARGUERITE_TOOL_TIMEOUT_SECS_MCP_CALL_TOOL`。
fn call_tool_http_timeout() -> Duration {
    let base = Duration::from_secs(60);
    crate::agent::timeout_resolver::resolve_with_static_default(
        base,
        &crate::agent::timeout_resolver::TimeoutOverrides::from_env("mcp_call_tool"),
    )
    .timeout
}

/// `tools/call` 的读超时。
///
/// 控制面（握手 / `tools/list`）30s 合理，但 `tools/call` 可能是一次真实长任务
/// （浏览器自动化、抓取、构建、媒体处理）——30s 会把正常调用误判成超时。
/// 默认取自适应预算的 Standard 档单步超时；`MARGUERITE_MCP_TOOL_TIMEOUT_SECS`
/// 可覆盖，仍钳制在 30s..30 分钟。
fn tool_call_read_timeout() -> Duration {
    let secs = std::env::var("MARGUERITE_MCP_TOOL_TIMEOUT_SECS")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .filter(|secs| *secs > 0)
        .unwrap_or_else(|| {
            crate::agent::budget_policy::resolve("[[budget:standard]]", 1, 0)
                .step_timeout
                .as_secs()
        });
    Duration::from_secs(secs.clamp(
        STDIO_READ_TIMEOUT.as_secs(),
        crate::agent::budget_policy::MAX_STEP_SECS,
    ))
}

/// 把 MCP 工具名清洗为 LLM function-calling 允许的字符集（字母数字 / `_` / `-`）。
///
/// ⚠️ 这是**单一事实源**：`describe_mcp_tools`（对外广告的名字）与
/// `McpClient::get_tool`（派发时的查名）必须用同一个函数。历史缺陷：前者清洗、
/// 后者按原始名查 —— 任何含 `.` `/` 的 MCP 工具（如 `fs.read`）会被广告成
/// `fs_read` 却永远派发失败（静默 "Tool not found"）。
pub fn sanitize_mcp_tool_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// MCP 工具描述
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct McpTool {
    /// 工具名称
    pub name: String,
    /// 工具描述
    pub description: String,
    /// 输入参数 Schema (JSON Schema)
    ///
    /// MCP 规范字段名是 `inputSchema`（camelCase）；历史实现只认 `input_schema`，
    /// 任何规范实现（含 `scripts/mcp-honesty-fixtures/fake_ready_server.py`）都会被
    /// 判成「missing field input_schema」。两者都收，序列化仍沿用历史名。
    #[serde(alias = "inputSchema")]
    pub input_schema: serde_json::Value,
}

/// MCP 工具调用结果
#[derive(Debug, Clone)]
pub struct McpToolResult {
    /// 结果内容列表
    pub content: Vec<McpContent>,
    /// 是否错误
    pub is_error: bool,
}

/// MCP 内容类型
#[derive(Debug, Clone)]
pub enum McpContent {
    /// 文本内容
    Text { text: String },
    /// 图片内容
    Image { data: String, mime_type: String },
    /// 资源内容
    Resource { uri: String, text: String },
}

/// stdio 型 MCP 服务器规格（子进程命令 + 参数 + 环境）。
#[derive(Debug, Clone)]
pub struct McpStdioSpec {
    pub command: String,
    pub args: Vec<String>,
    pub env: HashMap<String, String>,
    /// 配置键（配置里的 server 名 / catalog id）。
    ///
    /// 只按 `command + args` 认进程会让「两条配置命令行相同、id 不同」的两个实例
    /// 被当成同一台：第二台 acquire 时直接复用了第一台的子进程，两边工具面互相覆盖。
    /// 带上配置键后：
    /// - 同名同配置 → 同一 endpoint，跨轮/跨回合复用同一个宿主进程；
    /// - 同名不同命令行、或不同名 → 不同 endpoint，各自独立进程、各自 `initialize`。
    ///
    /// `None` = 未标注的旧构造路径（保留原 `stdio:<command> <args>` 身份，行为不变）。
    pub instance_key: Option<String>,
}

/// 单次 MCP 调用失败的分类：决定是否值得「重连一次」。
///
/// - `Transport`：连接 / 发送 / 接收 / 响应体读取失败，或 HTTP 非 2xx——
///   服务器可能只是死了，重连一次有意义。
/// - `Protocol`：服务器正常应答但内容不合法（JSON-RPC `error` 对象、畸形 result）——
///   重连无益，直接上报（D2/D4）。
#[derive(Debug)]
enum McpCallError {
    Transport(anyhow::Error),
    Protocol(anyhow::Error),
}

impl McpCallError {
    fn is_transport(&self) -> bool {
        matches!(self, McpCallError::Transport(_))
    }

    fn into_error(self) -> anyhow::Error {
        match self {
            McpCallError::Transport(e) | McpCallError::Protocol(e) => e,
        }
    }
}

/// MCP 客户端
///
/// 通过 HTTP JSON-RPC 或 stdio（子进程）与 MCP Server 通信，支持工具列表缓存。
///
/// stdio 模式下客户端**不再持有子进程**：子进程归进程级 [`HostManager`] 所有，
/// 这里的工具缓存用 `RwLock` 做内部可变，允许 `Arc<McpClient>` 在回合中途
/// 按需连接并写入 `tools/list` 结果（懒激活）。
///
/// Bearer Token 使用单独的脱敏包装，避免进入 Debug / tracing。
#[derive(Clone, Default)]
struct BearerToken(String);

impl std::fmt::Debug for BearerToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BearerToken")
            .field("configured", &!self.0.is_empty())
            .finish()
    }
}

#[derive(Debug)]
pub struct McpClient {
    /// MCP Server URL（HTTP 模式）
    server_url: String,
    /// HTTP 客户端
    client: reqwest::Client,
    /// 可选 Bearer Token；空值与旧配置一致，不发送 Authorization。
    bearer_token: Option<BearerToken>,
    /// stdio 模式规格（Some = 子进程传输）
    pub(crate) stdio: Option<McpStdioSpec>,
    /// 工具列表缓存
    tools_cache: RwLock<Vec<McpTool>>,
    /// 缓存 TTL
    cache_ttl: Duration,
    /// 上次缓存时间
    last_cache_time: Mutex<Instant>,
    /// 连接状态（`Arc<AtomicBool>` 允许 `&self` 调用路径在传输失败后如实更新状态）
    connected: Arc<AtomicBool>,
}

impl Clone for McpClient {
    fn clone(&self) -> Self {
        Self {
            server_url: self.server_url.clone(),
            client: self.client.clone(),
            bearer_token: self.bearer_token.clone(),
            stdio: self.stdio.clone(),
            tools_cache: RwLock::new(self.cached_tools()),
            cache_ttl: self.cache_ttl,
            last_cache_time: Mutex::new(
                *self
                    .last_cache_time
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()),
            ),
            connected: self.connected.clone(),
        }
    }
}

impl McpClient {
    /// 创建不带认证的 HTTP MCP 客户端（旧配置行为）。
    pub fn new(server_url: &str) -> Self {
        Self::new_with_bearer(server_url, None)
    }

    /// 创建可选 Bearer 认证的 HTTP MCP 客户端。
    ///
    /// `None` / 空白字符串均不发送 Authorization；Token 只驻留内存，不进入 Debug。
    pub fn new_with_bearer(server_url: &str, bearer_token: Option<&str>) -> Self {
        let bearer_token = bearer_token
            .map(str::trim)
            .filter(|token| !token.is_empty())
            .map(|token| BearerToken(token.to_string()));
        Self {
            server_url: server_url.trim_end_matches('/').to_string(),
            client: reqwest::Client::new(),
            bearer_token,
            stdio: None,
            tools_cache: RwLock::new(Vec::new()),
            cache_ttl: Duration::from_secs(300), // 5 分钟
            last_cache_time: Mutex::new(Instant::now()),
            connected: Arc::new(AtomicBool::new(false)),
        }
    }

    /// 从服务器配置解析 HTTP Bearer Token。
    ///
    /// 优先级：进程环境变量 `bearer_token_env` > 加密台账 `bearer_token_ref` > 无认证。
    /// 一旦显式配置了引用但密钥缺失/损坏，返回错误而不是匿名重试。
    pub fn resolve_bearer_token(
        config: &crate::persistence::config::McpServerConfig,
        credentials: Option<&crate::credentials::CredentialsStore>,
    ) -> Result<Option<String>> {
        if let Some(name) = config.bearer_token_env.as_deref().map(str::trim) {
            if name.is_empty() {
                return Err(anyhow!("MCP bearer_token_env 不能为空"));
            }
            let token = std::env::var(name)
                .map_err(|_| anyhow!("MCP Bearer 环境变量 {name} 未设置或不可读取"))?;
            if token.trim().is_empty() {
                return Err(anyhow!("MCP Bearer 环境变量 {name} 为空"));
            }
            return Ok(Some(token));
        }

        let Some(reference) = config.bearer_token_ref.as_deref().map(str::trim) else {
            return Ok(None);
        };
        if reference.is_empty() {
            return Err(anyhow!("MCP bearer_token_ref 不能为空"));
        }
        let key = crate::credentials::CredentialKey::parse(reference)
            .ok_or_else(|| anyhow!("MCP bearer_token_ref 必须是 <scope>/<id> 形式"))?;

        let default_store;
        let store = match credentials {
            Some(store) => store,
            None => {
                default_store = crate::credentials::CredentialsStore::open_default();
                &default_store
            }
        };
        match store.get_record(&key) {
            Some(crate::credentials::CredentialRecord::ApiKey {
                key: Some(token), ..
            }) if !token.trim().is_empty() => Ok(Some(token)),
            Some(crate::credentials::CredentialRecord::ApiKey { .. }) => {
                Err(anyhow!("MCP 凭证 {reference} 未包含 Bearer Token"))
            }
            Some(crate::credentials::CredentialRecord::Grant { .. }) => {
                Err(anyhow!("MCP 凭证 {reference} 不是 API Key 记录"))
            }
            None => Err(anyhow!("MCP Bearer 凭证 {reference} 不存在，请重新输入")),
        }
    }

    /// 创建 stdio MCP 客户端（子进程 JSON-RPC over stdin/stdout）
    pub fn new_stdio(command: &str, args: &[String], env: HashMap<String, String>) -> Self {
        Self::new_stdio_inner(None, command, args, env)
    }

    /// 创建**带配置键**的 stdio 客户端：端点身份 = 配置键 + 命令行。
    ///
    /// 配置里的每台 server 都应该走这个构造（键用配置名）。只有真同名的两条配置
    /// 才会复用同一个宿主进程；不同 id 的实例哪怕命令行一字不差也各自独立。
    pub fn new_stdio_scoped(
        instance_key: &str,
        command: &str,
        args: &[String],
        env: HashMap<String, String>,
    ) -> Self {
        Self::new_stdio_inner(Some(instance_key.to_string()), command, args, env)
    }

    fn new_stdio_inner(
        instance_key: Option<String>,
        command: &str,
        args: &[String],
        env: HashMap<String, String>,
    ) -> Self {
        Self {
            server_url: format!("stdio:{}", command),
            client: reqwest::Client::new(),
            bearer_token: None,
            stdio: Some(McpStdioSpec {
                command: command.to_string(),
                args: args.to_vec(),
                env,
                instance_key,
            }),
            tools_cache: RwLock::new(Vec::new()),
            cache_ttl: Duration::from_secs(300),
            last_cache_time: Mutex::new(Instant::now()),
            connected: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn is_stdio(&self) -> bool {
        self.stdio.is_some()
    }

    /// 统一构造 HTTP 请求：所有 GET / JSON-RPC POST 都经过这里注入认证。
    ///
    /// 头值非法时 fail-closed，绝不退化成无 Authorization 请求。
    fn http_request(&self, method: reqwest::Method) -> Result<reqwest::RequestBuilder> {
        let mut builder = self.client.request(method, &self.server_url);
        if let Some(token) = &self.bearer_token {
            let value = reqwest::header::HeaderValue::from_str(&format!("Bearer {}", token.0))
                .map_err(|_| anyhow!("MCP Bearer Token 含非法 HTTP 头字符"))?;
            builder = builder.header(reqwest::header::AUTHORIZATION, value);
        }
        Ok(builder)
    }

    /// 连接端点标识（#72 单调性守卫的**去重依据**，与展示用 [`label`] 刻意不同）。
    ///
    /// `label` 会为面板归一（`…/mcp` → "mcp"），不能拿来判重；判重必须用**全量端点**：
    /// - stdio 带配置键时：`stdio:<key>|<command> <args>` —— 同名同配置复用同一进程，
    ///   不同 id 的同命令行实例各自独立（不再互相冒充）；
    /// - stdio 未带配置键时：`stdio:<command> <args>`（旧身份，行为不变）；
    /// - HTTP：完整 URL（不同端口/路径 = 不同服务器）。
    pub fn endpoint_identity(&self) -> String {
        match &self.stdio {
            Some(spec) => match spec.instance_key.as_deref() {
                Some(key) => format!("stdio:{key}|{} {}", spec.command, spec.args.join(" ")),
                None => format!("stdio:{} {}", spec.command, spec.args.join(" ")),
            },
            None => format!("http:{}", self.server_url),
        }
    }

    /// 服务器展示名（供工具目录标注 MCP 来源）。
    ///
    /// 优先取 URL 最后一段路径（如 `…/mcp` → "mcp"）；纯 host:port 形式则
    /// 原样返回（如 "127.0.0.1:8888"），保证同一面板的多个工具归一到同一标签。
    pub fn label(&self) -> String {
        let url = self.server_url.trim_end_matches('/');
        match url.rsplit('/').next() {
            Some(last) if !last.is_empty() && !last.contains('.') && !last.contains(':') => {
                last.to_string()
            }
            _ => url
                .trim_start_matches("http://")
                .trim_start_matches("https://")
                .to_string(),
        }
    }

    /// stdio 传输的统一入口：把阻塞的宿主操作挪进 `spawn_blocking`，
    /// 不占 tokio worker（宿主内部按 endpoint 串行化，天然一次只有一条请求在飞）。
    async fn with_host<T, F>(&self, op: F) -> Result<T>
    where
        F: FnOnce(&HostManager, &str, &McpStdioSpec) -> Result<T> + Send + 'static,
        T: Send + 'static,
    {
        let spec = self
            .stdio
            .clone()
            .ok_or_else(|| anyhow!("非 stdio 客户端"))?;
        let endpoint = self.endpoint_identity();
        tokio::task::spawn_blocking(move || {
            let host = HostManager::global();
            op(host, &endpoint, &spec)
        })
        .await
        .map_err(|e| anyhow!("MCP 宿主任务失败: {e}"))?
    }

    /// 连接 MCP Server（= `open_session`，建立真正的 MCP 会话）。
    ///
    /// 旧实现把「HTTP 根路径 200/5xx」当成已连接：一个 nginx 首页就能骗过
    /// `is_connected()`。现在可达性与会话建立分开：`probe()` 只证明主机活着，
    /// `connect()` 必须完成 `initialize` 才置连接位。
    pub async fn connect(&self) -> Result<()> {
        self.open_session().await
    }

    /// 传输层可达性探测：HTTP 只 GET 根路径（2xx/5xx 视为主机可达）；stdio 恒 Ok。
    ///
    /// **不置 connected**：可达 ≠ MCP 会话可用。反向代理 502、静态首页 200
    /// 都会让本函数成功，但 `open_session()` 仍会失败 —— 这正是要区分的两种情况。
    pub async fn probe(&self) -> Result<()> {
        if self.is_stdio() {
            return Ok(());
        }
        let resp = self
            .http_request(reqwest::Method::GET)?
            .timeout(control_plane_timeout())
            .send()
            .await
            .map_err(|e| anyhow!("无法连接 MCP 服务器 {}: {e}", self.server_url))?;
        if resp.status().is_success() || resp.status().is_server_error() {
            Ok(())
        } else {
            Err(anyhow!(
                "MCP server returned unexpected status: {}",
                resp.status()
            ))
        }
    }

    /// 建立 MCP 会话：HTTP 发 `initialize` 并校验 JSON-RPC `result`；stdio 走宿主 ensure。
    ///
    /// HTTP 分支不再接受「根路径可达」作为连接成功；`{"result":{...}}` 之外的响应
    /// （HTML、空对象、纯文本、只有 `error`）一律报错并保持 `connected=false`。
    pub async fn open_session(&self) -> Result<()> {
        if self.is_stdio() {
            // 宿主级复用：进程已在跑就只刷新 last_used，绝不再 initialize。
            let result = self
                .with_host(|host, endpoint, spec| host.ensure(endpoint, spec))
                .await;
            if result.is_ok() {
                self.connected.store(true, Ordering::SeqCst);
            }
            return result;
        }

        let request = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "initialize",
            "id": 1,
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": {
                    "name": "marguerite",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }
        });
        let resp = self
            .http_request(reqwest::Method::POST)?
            .json(&request)
            .timeout(control_plane_timeout())
            .send()
            .await
            .map_err(|e| anyhow!("连接 MCP 服务器 {} 失败: {e}", self.server_url))?;
        let status = resp.status();
        if !status.is_success() {
            return Err(anyhow!("MCP server returned unexpected status: {status}"));
        }
        let json: serde_json::Value = resp.json().await.map_err(|e| {
            anyhow!("端点可达但不是 MCP 服务：initialize 未返回 JSON-RPC 响应（{e}）")
        })?;
        if let Some(error) = json.get("error") {
            return Err(anyhow!(
                "MCP initialize 返回错误（{}）：{}",
                error["code"].as_i64().unwrap_or(0),
                error["message"].as_str().unwrap_or("unknown")
            ));
        }
        match json.get("result") {
            Some(result) if result.is_object() => {
                self.connected.store(true, Ordering::SeqCst);
                Ok(())
            }
            _ => Err(anyhow!(
                "端点可达但不是 MCP 服务：initialize 未返回 result 对象"
            )),
        }
    }

    /// 断开连接：清除连接状态与工具缓存。
    ///
    /// 生产调用者：`list_tools` 在「传输失败 → 一次重连后仍失败」时调用本方法，
    /// 使对外报告的连接状态与真实状态一致（D2）。`call_tool` 走 `&self`，
    /// 只能清连接标志（见 `mark_disconnected`）。
    pub fn disconnect(&mut self) {
        self.mark_disconnected();
        self.replace_cached_tools(Vec::new());
    }

    /// 当前缓存的工具（克隆）。
    pub(crate) fn cached_tools(&self) -> Vec<McpTool> {
        self.tools_cache
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// 覆写工具缓存（`list_tools` 与测试共用）。
    pub(crate) fn replace_cached_tools(&self, tools: Vec<McpTool>) {
        *self.tools_cache.write().unwrap_or_else(|e| e.into_inner()) = tools;
        *self
            .last_cache_time
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Instant::now();
    }

    fn cache_is_fresh(&self) -> bool {
        !self.cached_tools().is_empty()
            && self
                .last_cache_time
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .elapsed()
                < self.cache_ttl
    }

    /// 仅清除连接状态（不动工具缓存，可在 `&self` 重连路径中调用）。
    fn mark_disconnected(&self) {
        self.connected.store(false, Ordering::SeqCst);
    }

    /// 获取工具列表（带缓存）
    ///
    /// 缓存有效期内直接返回缓存，否则重新请求服务器。
    /// 传输层失败且当前为「已连接」时，清连接状态并**重连一次**再重试（有界）。
    pub async fn list_tools(&self) -> Result<Vec<McpTool>> {
        // 检查缓存是否有效
        if self.cache_is_fresh() {
            return Ok(self.cached_tools());
        }

        match self.fetch_tools().await {
            Ok(tools) => {
                self.replace_cached_tools(tools.clone());
                Ok(tools)
            }
            Err(first) if first.is_transport() && self.is_connected() => {
                tracing::warn!(error = ?first, "MCP list_tools 传输失败，退避后尝试一次重连");
                // 清连接状态 + 缓存（`list_tools` 为 `&self`，用内部可变状态）。
                self.mark_disconnected();
                self.replace_cached_tools(Vec::new());
                reconnect_backoff().await;
                match self.open_session().await {
                    Ok(()) => match self.fetch_tools().await {
                        Ok(tools) => {
                            self.replace_cached_tools(tools.clone());
                            Ok(tools)
                        }
                        Err(second) => {
                            // 重连后仍失败 → 状态置为未连接（真话）。
                            self.mark_disconnected();
                            self.replace_cached_tools(Vec::new());
                            Err(second.into_error())
                        }
                    },
                    Err(re) => {
                        self.mark_disconnected();
                        self.replace_cached_tools(Vec::new());
                        Err(anyhow!(
                            "MCP list_tools 重连失败: {re}; 原始错误: {}",
                            first.into_error()
                        ))
                    }
                }
            }
            Err(e) => Err(e.into_error()),
        }
    }

    /// 从服务器获取工具列表（HTTP=post JSON-RPC / stdio=宿主进程 JSON-RPC，单次无重连）
    async fn fetch_tools(&self) -> Result<Vec<McpTool>, McpCallError> {
        if self.is_stdio() {
            return self
                .with_host(|host, endpoint, spec| host.list_tools(endpoint, spec))
                .await
                .map_err(McpCallError::Transport);
        }

        let request = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "tools/list",
            "params": {},
            "id": 1
        });

        let resp = self
            .http_request(reqwest::Method::POST)
            .map_err(McpCallError::Transport)?
            .json(&request)
            .timeout(list_tools_timeout())
            .send()
            .await
            .map_err(|e| McpCallError::Transport(anyhow!("Failed to list tools: {}", e)))?;

        if !resp.status().is_success() {
            return Err(McpCallError::Transport(anyhow!(
                "MCP server error: {}",
                resp.status()
            )));
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| McpCallError::Transport(anyhow!("Failed to parse MCP response: {}", e)))?;

        // 检查 JSON-RPC 错误
        if let Some(error) = json.get("error") {
            return Err(McpCallError::Protocol(anyhow!(
                "MCP error ({}): {}",
                error["code"].as_i64().unwrap_or(0),
                error["message"].as_str().unwrap_or("unknown")
            )));
        }

        let tools: Vec<McpTool> = serde_json::from_value(json["result"]["tools"].clone())
            .map_err(|e| McpCallError::Protocol(anyhow!("Failed to parse tools list: {}", e)))?;

        Ok(tools)
    }

    /// 调用工具（HTTP=post JSON-RPC / stdio=子进程 JSON-RPC）
    ///
    /// 传输层失败且当前为「已连接」时，清连接状态并**重连一次**再重试（有界，绝不无限重试）。
    pub async fn call_tool(
        &self,
        name: &str,
        args: &HashMap<String, String>,
    ) -> Result<McpToolResult> {
        match self.call_tool_once(name, args).await {
            Ok(r) => Ok(r),
            Err(first) if first.is_transport() && self.is_connected() => {
                tracing::warn!(
                    tool = name,
                    error = ?first,
                    "MCP 工具调用传输失败，退避后尝试一次重连"
                );
                // 清连接状态 + 一次重握手。
                self.mark_disconnected();
                reconnect_backoff().await;
                match self.open_session().await {
                    Ok(()) => match self.call_tool_once(name, args).await {
                        Ok(r) => Ok(r),
                        Err(second) => {
                            // 重连后仍失败 → 连接状态不可信，标记为未连接（真话）。
                            self.mark_disconnected();
                            Err(second.into_error())
                        }
                    },
                    Err(re) => {
                        self.mark_disconnected();
                        Err(anyhow!(
                            "MCP 工具 '{}' 重连失败: {re}; 原始错误: {}",
                            name,
                            first.into_error()
                        ))
                    }
                }
            }
            Err(e) => Err(e.into_error()),
        }
    }

    /// 单次工具调用（无重连）。
    async fn call_tool_once(
        &self,
        name: &str,
        args: &HashMap<String, String>,
    ) -> Result<McpToolResult, McpCallError> {
        if self.is_stdio() {
            let owned_args = args.clone();
            let owned_name = name.to_string();
            let json = self
                .with_host(move |host, endpoint, spec| {
                    host.call_tool(
                        endpoint,
                        spec,
                        &owned_name,
                        &owned_args,
                        tool_call_read_timeout(),
                    )
                })
                .await
                .map_err(McpCallError::Transport)?;
            return Self::parse_mcp_result(&json);
        }

        let request = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "tools/call",
            "params": {
                "name": name,
                "arguments": args
            },
            "id": 1
        });

        let resp = self
            .http_request(reqwest::Method::POST)
            .map_err(McpCallError::Transport)?
            .json(&request)
            .timeout(call_tool_http_timeout())
            .send()
            .await
            .map_err(|e| {
                McpCallError::Transport(anyhow!("Failed to call tool '{}': {}", name, e))
            })?;

        if !resp.status().is_success() {
            return Err(McpCallError::Transport(anyhow!(
                "MCP server error when calling '{}': {}",
                name,
                resp.status()
            )));
        }

        let json: serde_json::Value = resp.json().await.map_err(|e| {
            McpCallError::Transport(anyhow!("Failed to parse tool call response: {}", e))
        })?;

        // 检查 JSON-RPC 错误
        if let Some(error) = json.get("error") {
            return Err(McpCallError::Protocol(anyhow!(
                "MCP error calling '{}' ({}): {}",
                name,
                error["code"].as_i64().unwrap_or(0),
                error["message"].as_str().unwrap_or("unknown")
            )));
        }

        Self::parse_mcp_result(&json["result"])
    }

    /// 解析 MCP tools/call 结果内容（HTTP/stdio 共用）。
    ///
    /// D4：缺失 / 畸形的 `result` 必须报错，而不是静默当成「空成功」。
    /// `content` 字段必须存在且为数组；合法的空数组 `[]` 仍是有效空结果。
    fn parse_mcp_result(result: &serde_json::Value) -> Result<McpToolResult, McpCallError> {
        if result.is_null() {
            return Err(McpCallError::Protocol(anyhow!(
                "MCP 结果缺失 result 对象（畸形响应）"
            )));
        }
        let content_arr = result
            .get("content")
            .and_then(|c| c.as_array())
            .ok_or_else(|| {
                McpCallError::Protocol(anyhow!("MCP 结果缺少 'content' 数组（畸形响应）"))
            })?;
        let is_error = result["isError"].as_bool().unwrap_or(false);
        let content: Vec<McpContent> = content_arr
            .iter()
            .map(|c| {
                let type_str = c["type"].as_str().unwrap_or("text");
                match type_str {
                    "image" => McpContent::Image {
                        data: c["data"].as_str().unwrap_or_default().to_string(),
                        mime_type: c["mimeType"].as_str().unwrap_or_default().to_string(),
                    },
                    "resource" => McpContent::Resource {
                        uri: c["uri"].as_str().unwrap_or_default().to_string(),
                        text: c["text"].as_str().unwrap_or_default().to_string(),
                    },
                    _ => McpContent::Text {
                        text: c["text"].as_str().unwrap_or_default().to_string(),
                    },
                }
            })
            .collect();
        Ok(McpToolResult { content, is_error })
    }

    /// 获取特定工具信息（从缓存中查找）
    pub fn get_tool(&self, name: &str) -> Option<McpTool> {
        // 先按原始名精确匹配；再按**清洗后的名**匹配 —— LLM 看到的是清洗名
        // （见 `describe_mcp_tools`），只按原始名查会让含 `.` `/` 的工具
        // 「被广告却无法派发」。两种都支持，覆盖两种调用来源。
        let tools = self.cached_tools();
        if let Some(t) = tools.iter().find(|t| t.name == name) {
            return Some(t.clone());
        }
        tools
            .iter()
            .find(|t| sanitize_mcp_tool_name(&t.name) == name)
            .cloned()
    }

    /// 清除缓存
    pub fn clear_cache(&mut self) {
        self.replace_cached_tools(Vec::new());
    }

    /// 检查是否已连接
    pub fn is_connected(&self) -> bool {
        self.connected.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mcp_client_new() {
        let client = McpClient::new("http://localhost:8080");
        assert_eq!(client.server_url, "http://localhost:8080");
        assert!(!client.is_connected());
        assert!(client.cached_tools().is_empty());
    }

    #[test]
    fn test_stdio_client_ctor() {
        let client = McpClient::new_stdio(
            "npx",
            &["-y".to_string(), "mcp-server".to_string()],
            HashMap::new(),
        );
        assert!(client.is_stdio());
        assert!(client.server_url.starts_with("stdio:"));
        assert!(client.stdio.is_some());
    }

    /// 身份口径：配置键进端点，命令行相同的两个实例不得再被当成同一台。
    #[test]
    fn endpoint_identity_includes_instance_key() {
        let args = vec!["server.py".to_string()];
        let a = McpClient::new_stdio_scoped("excel-a", "python", &args, HashMap::new());
        let b = McpClient::new_stdio_scoped("excel-b", "python", &args, HashMap::new());
        let same = McpClient::new_stdio_scoped("excel-a", "python", &args, HashMap::new());

        assert_ne!(
            a.endpoint_identity(),
            b.endpoint_identity(),
            "不同配置键 + 相同命令行必须是两个端点"
        );
        assert_eq!(
            a.endpoint_identity(),
            same.endpoint_identity(),
            "同名同配置必须归一为同一个端点（跨轮复用）"
        );
        assert_eq!(a.endpoint_identity(), "stdio:excel-a|python server.py");

        // 未标注配置键的旧构造保持原身份串（网关等旧路径行为不变）。
        let legacy = McpClient::new_stdio("python", &args, HashMap::new());
        assert_eq!(legacy.endpoint_identity(), "stdio:python server.py");
    }

    /// 回归守卫：对外广告的名字（清洗名）与派发时的查名必须一致。
    /// 历史缺陷：`describe_mcp_tools` 清洗、`get_tool` 按原始名查 → 含 `.` 的
    /// MCP 工具（如 `fs.read`）被广告成 `fs_read` 却永远派发失败。
    #[test]
    fn sanitized_name_is_dispatchable() {
        assert_eq!(sanitize_mcp_tool_name("fs.read"), "fs_read");
        assert_eq!(sanitize_mcp_tool_name("a/b-c_1"), "a_b-c_1");

        let client = McpClient::new("http://localhost:8080");
        client.replace_cached_tools(vec![McpTool {
            name: "fs.read".to_string(),
            description: "read a file".to_string(),
            input_schema: serde_json::json!({}),
        }]);
        assert!(client.get_tool("fs.read").is_some(), "原始名仍应可命中");
        assert!(
            client.get_tool("fs_read").is_some(),
            "清洗名必须可命中（否则被广告却无法派发）"
        );
        assert!(client.get_tool("nope").is_none());
    }

    #[test]
    fn test_parse_mcp_result_text_and_error() {
        let v = serde_json::json!({
            "content": [{"type": "text", "text": "hello"}],
            "isError": false,
        });
        let r = McpClient::parse_mcp_result(&v).unwrap();
        assert_eq!(r.content.len(), 1);
        assert!(!r.is_error);
        let e = serde_json::json!({ "content": [], "isError": true });
        let r2 = McpClient::parse_mcp_result(&e).unwrap();
        assert!(r2.is_error);
    }

    /// D4：缺失 `content` 字段必须报错，而不是静默的空成功。
    #[test]
    fn test_parse_mcp_result_missing_content_is_error() {
        let v = serde_json::json!({ "isError": false });
        assert!(
            McpClient::parse_mcp_result(&v).is_err(),
            "缺少 content 字段应报错"
        );
    }

    /// D4：`result` 整体缺失时传入的是 `Value::Null`，也必须报错。
    #[test]
    fn test_parse_mcp_result_null_is_error() {
        assert!(McpClient::parse_mcp_result(&serde_json::Value::Null).is_err());
    }

    /// D4：合法的空 `content` 数组仍是有效空结果（不得误判为错误）。
    #[test]
    fn test_parse_mcp_result_empty_content_is_valid() {
        let v = serde_json::json!({ "content": [], "isError": false });
        let r = McpClient::parse_mcp_result(&v).unwrap();
        assert!(r.content.is_empty());
        assert!(!r.is_error);
    }

    #[test]
    fn test_mcp_client_new_trailing_slash() {
        let client = McpClient::new("http://localhost:8080/");
        assert_eq!(client.server_url, "http://localhost:8080");
    }

    #[test]
    fn test_mcp_client_get_tool_not_found() {
        let client = McpClient::new("http://localhost:8080");
        assert!(client.get_tool("nonexistent").is_none());
    }

    #[test]
    fn test_mcp_client_clear_cache() {
        let mut client = McpClient::new("http://localhost:8080");
        client.replace_cached_tools(vec![McpTool {
            name: "test".to_string(),
            description: "test tool".to_string(),
            input_schema: serde_json::Value::Null,
        }]);
        assert!(!client.cached_tools().is_empty());
        client.clear_cache();
        assert!(client.cached_tools().is_empty());
    }

    #[test]
    fn test_mcp_content_types() {
        let text = McpContent::Text {
            text: "hello".to_string(),
        };
        let image = McpContent::Image {
            data: "base64data".to_string(),
            mime_type: "image/png".to_string(),
        };
        let resource = McpContent::Resource {
            uri: "file:///test".to_string(),
            text: "content".to_string(),
        };

        match text {
            McpContent::Text { ref text } => assert_eq!(text, "hello"),
            _ => panic!("Expected Text"),
        }
        match image {
            McpContent::Image {
                ref data,
                ref mime_type,
            } => {
                assert_eq!(data, "base64data");
                assert_eq!(mime_type, "image/png");
            }
            _ => panic!("Expected Image"),
        }
        match resource {
            McpContent::Resource { ref uri, ref text } => {
                assert_eq!(uri, "file:///test");
                assert_eq!(text, "content");
            }
            _ => panic!("Expected Resource"),
        }
    }

    #[test]
    fn test_mcp_tool_serde() {
        let tool = McpTool {
            name: "test_tool".to_string(),
            description: "A test tool".to_string(),
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "arg1": {"type": "string"}
                }
            }),
        };

        let json = serde_json::to_value(&tool).unwrap();
        assert_eq!(json["name"], "test_tool");
        assert_eq!(json["description"], "A test tool");
        assert_eq!(json["input_schema"]["properties"]["arg1"]["type"], "string");

        let deserialized: McpTool = serde_json::from_value(json).unwrap();
        assert_eq!(deserialized.name, "test_tool");
    }

    #[tokio::test]
    async fn test_mcp_client_connect_invalid_host() {
        // 用「本机监听器回 404」构造确定性的连接失败场景：connect() 只接受
        // 完成 initialize 的 2xx MCP 响应，404 必须报错。不用「关闭端口必被拒」——
        // 宿主若开系统代理（如 Clash），任意 loopback 端口都可能被代答 502 而误判可达。
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                if let Ok((mut socket, _)) = listener.accept().await {
                    let _ = crate::tests::mock_http::read_request_full(&mut socket).await;
                    use tokio::io::AsyncWriteExt;
                    let body = "not found";
                    let header = format!(
                        "HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = socket.write_all(header.as_bytes()).await;
                    let _ = socket.write_all(body.as_bytes()).await;
                    let _ = socket.flush().await;
                }
            }
        });

        let client = McpClient::new(&format!("http://{addr}"));
        let result = client.connect().await;
        assert!(result.is_err(), "非 2xx/5xx 状态应确定性失败: {:?}", result);
        assert!(!client.is_connected());
    }

    #[test]
    fn test_mcp_client_disconnect() {
        let mut client = McpClient::new("http://localhost:8080");
        client.connected.store(true, Ordering::SeqCst);
        client.replace_cached_tools(vec![McpTool {
            name: "test".to_string(),
            description: "".to_string(),
            input_schema: serde_json::Value::Null,
        }]);

        client.disconnect();
        assert!(!client.is_connected());
        assert!(client.cached_tools().is_empty());
    }

    #[test]
    fn test_mcp_tool_result() {
        let result = McpToolResult {
            content: vec![McpContent::Text {
                text: "result".to_string(),
            }],
            is_error: false,
        };
        assert!(!result.is_error);
        assert_eq!(result.content.len(), 1);

        let error_result = McpToolResult {
            content: vec![],
            is_error: true,
        };
        assert!(error_result.is_error);
    }

    /// 合法 MCP `initialize` 响应（connect/open_session 的新判据）。
    const INIT_OK: &str = r#"{"jsonrpc":"2.0","result":{"protocolVersion":"2024-11-05","capabilities":{},"serverInfo":{"name":"mock","version":"1"}},"id":1}"#;

    /// 简易 mock HTTP 服务器：依次返回给定响应
    async fn mock_server(responses: Vec<(u16, String)>) -> String {
        use tokio::io::AsyncWriteExt;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            let last = responses.last().cloned();
            for (status, body) in responses {
                if let Ok((mut socket, _)) = listener.accept().await {
                    let _ = crate::tests::mock_http::read_request_full(&mut socket).await;
                    let reason = if status >= 500 { "Server Error" } else { "OK" };
                    let header = format!(
                        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = socket.write_all(header.as_bytes()).await;
                    let _ = socket.write_all(body.as_bytes()).await;
                    let _ = socket.flush().await;
                }
            }
            if let Some((status, body)) = last {
                loop {
                    if let Ok((mut socket, _)) = listener.accept().await {
                        let _ = crate::tests::mock_http::read_request_full(&mut socket).await;
                        let reason = if status >= 500 { "Server Error" } else { "OK" };
                        let header = format!(
                            "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        );
                        let _ = socket.write_all(header.as_bytes()).await;
                        let _ = socket.write_all(body.as_bytes()).await;
                        let _ = socket.flush().await;
                    }
                }
            }
        });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn test_mcp_connect_success() {
        let url = mock_server(vec![(200, INIT_OK.to_string())]).await;
        let client = McpClient::new(&url);
        client.connect().await.unwrap();
        assert!(client.is_connected());
    }

    /// 连通性负控：主机活着（根路径 200）但不是 MCP 端点时，
    /// `probe()` 成功、`open_session()` / `connect()` 必须失败，且不得置 connected。
    /// 修复前 `connect()` 只看 2xx/5xx，这里会假成功（nginx 首页即可骗过）。
    #[tokio::test]
    async fn test_mcp_probe_ok_but_non_mcp_endpoint_is_not_connected() {
        let url = mock_server(vec![(200, "<html>nginx</html>".to_string())]).await;
        let client = McpClient::new(&url);
        assert!(client.probe().await.is_ok(), "根路径 200 应判定主机可达");
        let err = client.open_session().await.unwrap_err();
        assert!(
            err.to_string().contains("不是 MCP"),
            "必须区分「主机可达」与「MCP 会话可用」: {err}"
        );
        assert!(!client.is_connected(), "非 MCP 端点不得标记已连接");
        assert!(
            client.connect().await.is_err(),
            "connect() 不得接受非 MCP 端点"
        );
        assert!(!client.is_connected());
    }

    #[tokio::test]
    async fn test_mcp_connect_unexpected_status() {
        let url = mock_server(vec![(404, "{}".to_string())]).await;
        let client = McpClient::new(&url);
        assert!(client.connect().await.is_err());
        assert!(!client.is_connected());
    }

    #[tokio::test]
    async fn test_mcp_list_tools_and_cache() {
        let body = r#"{"jsonrpc":"2.0","result":{"tools":[{"name":"echo","description":"Echo","input_schema":{"type":"object"}}]},"id":1}"#;
        let url = mock_server(vec![(200, body.to_string())]).await;
        let client = McpClient::new(&url);
        let tools = client.list_tools().await.unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].name, "echo");
        assert_eq!(client.get_tool("echo").unwrap().description, "Echo");

        // 缓存命中：再次调用不发起新请求
        let tools2 = client.list_tools().await.unwrap();
        assert_eq!(tools2.len(), 1);
    }

    #[tokio::test]
    async fn test_mcp_list_tools_error_response() {
        let body = r#"{"jsonrpc":"2.0","error":{"code":-32001,"message":"server error"},"id":1}"#;
        let url = mock_server(vec![(200, body.to_string())]).await;
        let client = McpClient::new(&url);
        let err = client.list_tools().await.unwrap_err();
        assert!(err.to_string().contains("server error"));
    }

    #[tokio::test]
    async fn test_mcp_list_tools_http_error() {
        let url = mock_server(vec![(500, "{}".to_string())]).await;
        let client = McpClient::new(&url);
        assert!(client.list_tools().await.is_err());
    }

    #[tokio::test]
    async fn test_mcp_call_tool_text() {
        let body = r#"{"jsonrpc":"2.0","result":{"content":[{"type":"text","text":"hello"}],"isError":false},"id":1}"#;
        let url = mock_server(vec![(200, body.to_string())]).await;
        let client = McpClient::new(&url);
        let result = client
            .call_tool(
                "echo",
                &HashMap::from([("msg".to_string(), "hi".to_string())]),
            )
            .await
            .unwrap();
        assert!(!result.is_error);
        match &result.content[0] {
            McpContent::Text { text } => assert_eq!(text, "hello"),
            _ => panic!("Expected Text"),
        }
    }

    #[tokio::test]
    async fn test_mcp_call_tool_all_content_types() {
        let body = r#"{"jsonrpc":"2.0","result":{"content":[
            {"type":"text","text":"t"},
            {"type":"image","data":"base64","mimeType":"image/png"},
            {"type":"resource","uri":"file:///x","text":"r"}
        ],"isError":true},"id":1}"#;
        let url = mock_server(vec![(200, body.to_string())]).await;
        let client = McpClient::new(&url);
        let result = client.call_tool("multi", &HashMap::new()).await.unwrap();
        assert!(result.is_error);
        assert_eq!(result.content.len(), 3);
        assert!(matches!(result.content[1], McpContent::Image { .. }));
        assert!(matches!(result.content[2], McpContent::Resource { .. }));
    }

    #[tokio::test]
    async fn test_mcp_call_tool_rpc_error() {
        let body =
            r#"{"jsonrpc":"2.0","error":{"code":-32601,"message":"method not found"},"id":1}"#;
        let url = mock_server(vec![(200, body.to_string())]).await;
        let client = McpClient::new(&url);
        let err = client.call_tool("nope", &HashMap::new()).await.unwrap_err();
        assert!(err.to_string().contains("method not found"));
    }

    #[tokio::test]
    async fn test_mcp_clear_cache_after_list() {
        let body = r#"{"jsonrpc":"2.0","result":{"tools":[{"name":"a","description":"A","input_schema":{}}]},"id":1}"#;
        let url = mock_server(vec![(200, body.to_string())]).await;
        let mut client = McpClient::new(&url);
        let _ = client.list_tools().await.unwrap();
        assert!(!client.cached_tools().is_empty());
        client.clear_cache();
        assert!(client.cached_tools().is_empty());
        assert!(client.get_tool("a").is_none());
    }

    /// D4：HTTP 200 但 result 缺少 `content` → 必须报错，而不是「空成功」。
    #[tokio::test]
    async fn test_mcp_call_tool_malformed_result_is_error() {
        let body = r#"{"jsonrpc":"2.0","result":{"isError":false},"id":1}"#;
        let url = mock_server(vec![(200, body.to_string())]).await;
        let client = McpClient::new(&url);
        let err = client.call_tool("echo", &HashMap::new()).await.unwrap_err();
        assert!(
            err.to_string().contains("content"),
            "畸形结果应报错并提及 content: {err}"
        );
    }

    /// D2：首次 tools/call 传输失败、第二次成功 → 客户端重连一次并恢复。
    #[tokio::test]
    async fn test_call_tool_reconnects_once_and_recovers() {
        let result_body = r#"{"jsonrpc":"2.0","result":{"content":[{"type":"text","text":"recovered"}],"isError":false},"id":1}"#;
        // 顺序：connect initialize(200) → 首次 call_tool(500) → 重连 initialize(200) → 重试 call_tool(200 结果)
        let url = mock_server(vec![
            (200, INIT_OK.to_string()),
            (500, "{}".to_string()),
            (200, INIT_OK.to_string()),
            (200, result_body.to_string()),
        ])
        .await;
        let client = McpClient::new(&url);
        client.connect().await.unwrap();
        assert!(client.is_connected());

        let result = client.call_tool("echo", &HashMap::new()).await.unwrap();
        match &result.content[0] {
            McpContent::Text { text } => assert_eq!(text, "recovered"),
            _ => panic!("Expected Text"),
        }
        assert!(client.is_connected(), "重连成功后应保持已连接");
    }

    /// D2：服务器持续失败 → 只重试一次即放弃，并报告「未连接」。
    #[tokio::test]
    async fn test_call_tool_gives_up_after_one_retry_when_dead() {
        // connect initialize 成功；此后所有 tools/call 均 500。
        let url = mock_server(vec![(200, INIT_OK.to_string()), (500, "{}".to_string())]).await;
        let client = McpClient::new(&url);
        client.connect().await.unwrap();
        assert!(client.is_connected());

        let err = client.call_tool("echo", &HashMap::new()).await.unwrap_err();
        assert!(err.to_string().contains("MCP server error"), "err: {err}");
        assert!(!client.is_connected(), "放弃后必须报告未连接（状态要真话）");
    }

    /// D2：`list_tools` 同样有一次重连（并借此为 `disconnect()` 提供生产调用者）。
    #[tokio::test]
    async fn test_list_tools_reconnects_once_and_recovers() {
        let tools_body = r#"{"jsonrpc":"2.0","result":{"tools":[{"name":"echo","description":"Echo","input_schema":{}}]},"id":1}"#;
        let url = mock_server(vec![
            (200, INIT_OK.to_string()),    // connect initialize
            (500, "{}".to_string()),       // 首次 list_tools 失败
            (200, INIT_OK.to_string()),    // 重连 initialize
            (200, tools_body.to_string()), // 重试 list_tools 成功
        ])
        .await;
        let client = McpClient::new(&url);
        client.connect().await.unwrap();

        let tools = client.list_tools().await.unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0].name, "echo");
        assert!(client.is_connected());
    }

    /// 记录请求头、并按 Authorization 判定放行/拒绝的回环 MCP 服务器。
    ///
    /// `expected` 为 `Some("Bearer xxx")` 时只有带该头才回 200 `initialize`；
    /// 为 `None` 时只接受**完全不带** Authorization 的请求（守住旧无认证行为）。
    async fn auth_probe_server(
        expected: Option<&'static str>,
    ) -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
        use tokio::io::AsyncWriteExt;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let sink = seen.clone();
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    break;
                };
                let raw = crate::tests::mock_http::read_request_full(&mut socket).await;
                let text = String::from_utf8_lossy(&raw).to_string();
                let headers = text.split("\r\n\r\n").next().unwrap_or("").to_string();
                let auth_line = headers
                    .lines()
                    .find(|line| line.to_ascii_lowercase().starts_with("authorization:"))
                    .map(str::to_string);
                let authorized = match expected {
                    Some(token) => auth_line
                        .as_deref()
                        .map(|line| {
                            line.to_ascii_lowercase()
                                .contains(&token.to_ascii_lowercase())
                        })
                        .unwrap_or(false),
                    None => auth_line.is_none(),
                };
                sink.lock().unwrap().push(headers);
                let (status, reason, body) = if authorized {
                    (200, "OK", INIT_OK.to_string())
                } else {
                    (
                        401,
                        "Unauthorized",
                        r#"{"error":"unauthorized"}"#.to_string(),
                    )
                };
                let header = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = socket.write_all(header.as_bytes()).await;
                let _ = socket.write_all(body.as_bytes()).await;
                let _ = socket.flush().await;
            }
        });
        (format!("http://{addr}"), seen)
    }

    #[tokio::test]
    async fn bearer_token_is_sent_and_accepted() {
        let (url, seen) = auth_probe_server(Some("Bearer mgmcp_demo_secret")).await;
        let client = McpClient::new_with_bearer(&url, Some("mgmcp_demo_secret"));
        client
            .connect()
            .await
            .expect("带正确 Bearer 应完成 initialize");
        assert!(client.is_connected());
        let headers = seen.lock().unwrap().clone();
        assert!(!headers.is_empty(), "服务端应收到请求");
        assert!(
            headers[0]
                .to_ascii_lowercase()
                .contains("authorization: bearer mgmcp_demo_secret"),
            "首个请求必须带 Authorization: {headers:?}"
        );
    }

    #[tokio::test]
    async fn wrong_bearer_fails_closed_without_anonymous_retry() {
        let (url, seen) = auth_probe_server(Some("Bearer correct-token")).await;
        let client = McpClient::new_with_bearer(&url, Some("wrong-token"));
        assert!(client.connect().await.is_err(), "错误 Token 必须失败");
        assert!(!client.is_connected(), "失败后必须报告未连接");
        let headers = seen.lock().unwrap().clone();
        assert!(!headers.is_empty(), "服务端应至少收到一次请求");
        assert!(
            headers
                .iter()
                .all(|h| h.to_ascii_lowercase().contains("authorization:")),
            "任何一次重试都不得退化成匿名请求: {headers:?}"
        );
    }

    #[tokio::test]
    async fn legacy_client_sends_no_authorization() {
        let (url, seen) = auth_probe_server(None).await;
        let client = McpClient::new(&url);
        client.connect().await.expect("旧无认证行为必须保持不变");
        let headers = seen.lock().unwrap().clone();
        assert!(!headers.is_empty(), "服务端应收到请求");
        assert!(
            headers
                .iter()
                .all(|h| !h.to_ascii_lowercase().contains("authorization:")),
            "未配置 Token 时不得发送 Authorization: {headers:?}"
        );
    }

    #[test]
    fn bearer_token_never_leaks_into_debug() {
        let client = McpClient::new_with_bearer("http://127.0.0.1:1", Some("super-secret-token"));
        let rendered = format!("{client:?}");
        assert!(
            !rendered.contains("super-secret-token"),
            "Debug 泄露 Token: {rendered}"
        );
        assert!(rendered.contains("BearerToken"));
    }

    fn bearer_config(
        url: Option<&str>,
        env_name: Option<&str>,
        reference: Option<&str>,
    ) -> crate::persistence::config::McpServerConfig {
        serde_json::from_value(serde_json::json!({
            "name": "official",
            "url": url,
            "bearer_token_env": env_name,
            "bearer_token_ref": reference,
        }))
        .expect("MCP 配置应可反序列化")
    }

    #[tokio::test]
    async fn client_from_config_resolves_env_bearer() {
        let (url, seen) = auth_probe_server(Some("Bearer env-token")).await;
        std::env::set_var("MARGUERITE_TEST_MCP_BEARER_ENV", "env-token");
        let config = bearer_config(Some(&url), Some("MARGUERITE_TEST_MCP_BEARER_ENV"), None);
        let client = crate::mcp::client_from_config(&config, None).expect("env Bearer 应可解析");
        client
            .connect()
            .await
            .expect("带 env Bearer 应完成 initialize");
        std::env::remove_var("MARGUERITE_TEST_MCP_BEARER_ENV");
        let headers = seen.lock().unwrap().clone();
        assert!(!headers.is_empty(), "服务端应收到请求");
        assert!(
            headers[0]
                .to_ascii_lowercase()
                .contains("authorization: bearer env-token"),
            "配置声明的 env Token 必须真的发出: {headers:?}"
        );
    }

    #[test]
    fn client_from_config_fails_closed_when_env_missing() {
        let config = bearer_config(
            Some("http://127.0.0.1:1"),
            Some("MARGUERITE_TEST_MCP_BEARER_ABSENT"),
            None,
        );
        assert!(
            crate::mcp::client_from_config(&config, None).is_err(),
            "环境变量缺失必须报错，而不是退化成匿名请求"
        );
    }

    #[test]
    fn client_from_config_fails_closed_when_credential_ref_missing() {
        let path = std::env::temp_dir().join(format!(
            "marguerite_mcp_bearer_empty_{}.json",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let store = crate::credentials::CredentialsStore::try_load(&path).expect("空台账应可加载");
        let config = bearer_config(Some("http://127.0.0.1:1"), None, Some("mcp/official"));
        assert!(
            crate::mcp::client_from_config(&config, Some(&store)).is_err(),
            "凭证引用缺失必须报错，而不是退化成匿名请求"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn client_from_config_rejects_config_without_transport() {
        let config = bearer_config(None, None, None);
        assert!(
            crate::mcp::client_from_config(&config, None).is_err(),
            "既无 url 又无 command 必须报错"
        );
    }
}
