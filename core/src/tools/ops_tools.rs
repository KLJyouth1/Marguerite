//! 只读运维巡检工具（`ops_*`）：把网关已有的只读执行器接到主智能体工具面。
//!
//! ## 为什么是薄包装
//!
//! `gateway/ops_dispatch.rs` 已经有完整的只读契约：动作白名单、路径校验
//! （拒绝绝对路径与 `..`）、写操作拒绝、`credential_ref` 脱敏、SSH 命令拼接。
//! 这里不重新实现任何一条，只把同一批处理函数包成模型可调用的原子工具——
//! 否则「巡检」只有 WebUI 能点，主智能体在长任务里看不到主机状态。
//!
//! ## 诚实边界
//!
//! - 只暴露 `list_hosts / status / tail_logs / inspect_process` 四个只读动作；
//!   网关层对 `delete_file / write_file / execute / restart / shutdown` 一律
//!   回 `OPS_FORBIDDEN_WRITE`，本模块不提供任何写入口。
//! - 主机必须来自 `config.ops.hosts`；未配置/未登记一律结构化报错，
//!   不猜默认主机、不回落到 localhost。
//! - 日志路径是**相对路径**（执行器 `ReadOnlyRequest::validate` 的既有约束）。

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::Result;
use serde_json::{json, Value};

use crate::agent::tool_cycle::ToolResult;
use crate::mcp::registry::ToolRegistry;
use crate::persistence::config::Config;

fn ok(data: String) -> Result<ToolResult> {
    Ok(ToolResult::Success {
        data,
        metadata: HashMap::new(),
    })
}

fn err(message: String, code: &str) -> Result<ToolResult> {
    Ok(ToolResult::Error {
        message,
        code: code.to_string(),
    })
}

/// 工具入参（全字符串）→ ops RPC 入参。只放行白名单键，数值键转成数字，
/// 避免把模型随手塞的字段带进 `ReadOnlyRequest`。
fn local_args(args: &HashMap<String, String>) -> Value {
    let mut map = serde_json::Map::new();
    for (key, value) in args {
        match key.as_str() {
            "host" | "path" | "process" => {
                map.insert(key.clone(), Value::String(value.clone()));
            }
            "maxLines" | "maxBytes" => {
                if let Ok(n) = value.trim().parse::<u64>() {
                    map.insert(key.clone(), Value::from(n));
                }
            }
            _ => {}
        }
    }
    Value::Object(map)
}

/// 走与 WebUI 完全相同的 `dispatch_with_config`（含配置主机解析、只读校验、
/// 脱敏与真实 SSH 传输）。SSH 是阻塞 IO，放到 blocking 线程池，别卡住工具回路。
async fn run(config: Arc<Config>, method: &'static str, params: Value) -> Result<ToolResult> {
    let joined = tokio::task::spawn_blocking(move || {
        crate::gateway::ops_dispatch::dispatch_with_config(method, &params, &config)
    })
    .await;
    match joined {
        Ok(Some(Ok(value))) => {
            ok(serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string()))
        }
        Ok(Some(Err(error))) => err(format!("{}：{}", error.code, error.message), &error.code),
        Ok(None) => err(
            "ops 动作未被网关识别（内部接线错误）".to_string(),
            "OPS_UNSUPPORTED",
        ),
        Err(error) => err(format!("ops 执行线程失败：{error}"), "OPS_JOIN_FAILED"),
    }
}

fn register(
    registry: &mut ToolRegistry,
    config: Arc<Config>,
    name: &'static str,
    description: &'static str,
    schema: Value,
    method: &'static str,
) {
    registry.register_local(crate::tools::make_local_tool(
        name,
        description,
        schema,
        Arc::new(move |args| {
            let config = config.clone();
            let params = local_args(args);
            Box::pin(async move { run(config, method, params).await })
        }),
    ));
}

/// 注册四个只读巡检工具。`config` 来自编排器同一份主配置（`config.ops.hosts`
/// 是唯一主机来源）。
pub fn register_ops_tools(registry: &mut ToolRegistry, config: Config) {
    let config = Arc::new(config);

    register(
        registry,
        config.clone(),
        "ops_list_hosts",
        "列出配置里的只读运维主机（id / address；不含凭据引用）。巡检前先用它拿 host。\
         空表表示还没在配置里登记运维主机——这时不要猜主机名。无参数。",
        json!({"type":"object","properties":{}}),
        "ops.list_hosts",
    );

    register(
        registry,
        config.clone(),
        "ops_status",
        "对配置的运维主机做只读状态巡检（uname -a && id && whoami）。\
         参数: host(必填，见 ops_list_hosts)。连不上时返回 online=false 与脱敏原因，\
         而不是把网络失败伪装成主机离线以外的错误。",
        json!({"type":"object","properties":{
            "host":{"type":"string","description":"配置里的主机 id 或 address（见 ops_list_hosts）"}
        },"required":["host"]}),
        "ops.status",
    );

    register(
        registry,
        config.clone(),
        "ops_tail_logs",
        "只读查看远端日志尾部（tail -n N）。\
         参数: host(必填), path(必填，相对路径；绝对路径与 `..` 会被拒绝), \
         maxLines(可选，默认 200)。不写文件、不执行任意命令。",
        json!({"type":"object","properties":{
            "host":{"type":"string","description":"配置里的主机 id 或 address（见 ops_list_hosts）"},
            "path":{"type":"string","description":"相对日志路径，如 app/logs/error.log；禁止绝对路径与 .."},
            "maxLines":{"type":"integer","description":"尾部行数，默认 200"}
        },"required":["host","path"]}),
        "ops.tail_logs",
    );

    register(
        registry,
        config,
        "ops_inspect_process",
        "只读查询远端进程（pgrep -af）。\
         参数: host(必填), process(必填，进程名或匹配串；含 shell 元字符会被拒绝)。\
         返回匹配到的进程行；没有匹配时如实返回空，不伪造 PID。",
        json!({"type":"object","properties":{
            "host":{"type":"string","description":"配置里的主机 id 或 address（见 ops_list_hosts）"},
            "process":{"type":"string","description":"进程名或匹配串，如 nginx"}
        },"required":["host","process"]}),
        "ops.inspect_process",
    );
}
