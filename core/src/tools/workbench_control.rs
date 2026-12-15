//! 工作台**控制面**聚合工具（第一批 W-1 / W-2 / W-3 / W-4 / W-5 / W-6）。
//!
//! ## 边界（不可越过）
//!
//! 1. 一个工具一个 `action` 枚举，**不**按 RPC 一域拆十个工具，避免工具面爆炸。
//! 2. 每个 action 只 `dispatch` 既有方法名（`gateway::methods::dispatch`），
//!    不新增后端契约、不在工具里重写业务逻辑。
//! 3. 写类 action 一律走 `ApprovalGate`/既有方法自身的审批与权限判定；工具侧
//!    额外做 Plan 模式拒绝（与 `tools::workbench` 同口径）。
//! 4. **诚实回执**：写类动作成功后必须**回读**目标状态再报结果；回读不到期望
//!    状态就返回 `ToolResult::Error`，绝不把"调用成功"当成"事情办成"。
//!    这是针对 `process_manage` 恒回 killed、`window_manage` 恒回 OK 那类假回执
//!    的正面约束。
//!
//! ## 为什么要有这组工具
//!
//! 工作台有 93 个 RPC 族、523 个方法、53 个视图，但模型此前**一个控制面工具都没有**：
//! 会话、任务队列、定时、目标、插件、MCP 生命周期、审批、项目全得人去点 UI。
//! 模型只是"电脑操作员"，不是"工作台主管"。这组工具把"主管"这一层补上。

use std::collections::HashMap;

use anyhow::Result;
use serde_json::{json, Value};

use crate::agent::tool_cycle::ToolResult;

// ---------------------------------------------------------------------------
// 通用：参数 / 错误 / 回执
// ---------------------------------------------------------------------------

fn arg(args: &HashMap<String, String>, key: &str) -> String {
    args.get(key)
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

fn arg_u64(args: &HashMap<String, String>, key: &str) -> Option<u64> {
    arg(args, key).parse::<u64>().ok()
}

/// 所有控制面工具共用的动作名规范化。
fn action_of(args: &HashMap<String, String>) -> String {
    arg(args, "action").to_ascii_lowercase()
}

/// Plan（只读探索）模式拒绝有副作用的动作，与 `tools::workbench::plan_mode_denial` 同语义。
fn plan_denial(action: &str) -> Option<ToolResult> {
    if crate::mode::runtime_mode() == crate::mode::ModeKind::Plan {
        return Some(ToolResult::Error {
            message: format!(
                "Plan 模式（只读探索）禁止执行有副作用的动作：{action}（切到 Agent 模式再执行）"
            ),
            code: "MODE_DENIED".to_string(),
        });
    }
    None
}

/// 转调既有 RPC 处理函数。只走 `gateway::methods::dispatch`，不绕过它。
async fn rpc(method: &str, params: Value) -> std::result::Result<Value, (String, String)> {
    let ctx = crate::gateway::methods::current_ctx().ok_or_else(|| {
        (
            "NO_GATEWAY_CONTEXT".to_string(),
            "当前进程没有安装网关上下文（工具不在网关进程内执行，或网关尚未完成握手）".to_string(),
        )
    })?;
    crate::gateway::methods::dispatch(&ctx, method, params)
        .await
        .map_err(|e| (e.code, e.message))
}

/// 识别网关的三种失败形状，统一成 `(code, message)`：
/// - `{code: 非0, message}`
/// - `{ok:false, code?, error|message}`
/// - `{error: "..."}`（`workspaces.*` 等裸错误）
fn gateway_failure(v: &Value) -> Option<(String, String)> {
    if let Some(code) = v.get("code").and_then(Value::as_u64) {
        if code != 0 {
            let message = v
                .get("message")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("网关未给出原因");
            return Some((format!("GATEWAY_E{code}"), message.to_string()));
        }
    }
    if v.get("ok").and_then(Value::as_bool) == Some(false) {
        // 错误体可能是字符串，也可能是对象（cron.* 用 `{code,message}`）。
        if let Some(obj) = v.get("error").and_then(Value::as_object) {
            let code = obj
                .get("code")
                .and_then(Value::as_str)
                .unwrap_or("GATEWAY_REJECTED")
                .to_string();
            let message = obj
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("网关未给出原因")
                .to_string();
            return Some((code, message));
        }
        let code = v
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or("GATEWAY_REJECTED")
            .to_string();
        let message = v
            .get("error")
            .and_then(Value::as_str)
            .or_else(|| v.get("message").and_then(Value::as_str))
            .unwrap_or("网关未给出原因")
            .to_string();
        return Some((code, message));
    }
    // `{ok:false, error:{code,message}}`（cron.* 等）——错误体是对象，不是字符串。
    if let Some(err) = v.get("error") {
        if let Some(obj) = err.as_object() {
            let code = obj
                .get("code")
                .and_then(Value::as_str)
                .unwrap_or("GATEWAY_REJECTED")
                .to_string();
            let message = obj
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("网关未给出原因")
                .to_string();
            return Some((code, message));
        }
    }
    if let Some(e) = v.get("error").and_then(Value::as_str) {
        if !e.trim().is_empty() {
            return Some(("GATEWAY_REJECTED".to_string(), e.to_string()));
        }
    }
    None
}

fn compact_json(v: &Value, limit: usize) -> String {
    let s = serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string());
    if s.chars().count() <= limit {
        s
    } else {
        let mut out: String = s.chars().take(limit).collect();
        out.push_str("\n…（已截断，完整内容请按 key 再查一次）");
        out
    }
}

/// 回读判据：从列表载荷里找指定 key 的条目。
fn find_by_key<'a>(v: &'a Value, field: &str, path: &str, expected: &str) -> Option<&'a Value> {
    v.get(path)?.as_array()?.iter().find(|item| {
        item.get(field)
            .and_then(Value::as_str)
            .map(|s| s == expected)
            .unwrap_or(false)
    })
}

// ---------------------------------------------------------------------------
// W-1 workbench_session：会话控制面
// ---------------------------------------------------------------------------

/// `workbench_session` 支持的动作。全部对应既有 `sessions.*` 方法或同一份
/// 审批注册表（`/api/approvals` 读的也是它）。
pub const SESSION_TOOL_ACTIONS: &[&str] = &[
    "list",
    "get",
    "resume",
    "fork",
    "rename",
    "delete",
    "pending_approvals",
];

pub fn workbench_session_tool() -> Box<dyn crate::mcp::registry::ToolExecutor> {
    let run: crate::tools::builtin::ToolFn =
        std::sync::Arc::new(|args: &HashMap<String, String>| {
            let args = args.clone();
            Box::pin(async move { run_session_tool(args).await })
        });
    crate::tools::builtin::make_local_tool(
        "workbench_session",
        "会话控制面：动作 action=list|get|resume|fork|rename|delete|pending_approvals。\
         这是**工作台自身**的会话，不是你所在对话的消息历史。\
         list 列出会话（key/标题/消息数/运行态/终态）；get 取单个会话详情；\
         resume 恢复落库的消息帧与压缩交接（**不会**重启正在跑的回合）；\
         fork 从某会话分叉（方法不可用时如实报错，不会假报成功）；\
         rename 改标题；delete 删除会话（有副作用，Plan 模式拒绝）；\
         pending_approvals 列出当前挂起的审批（id/工具/风险/会话/命中规则）。\
         写类动作成功后都会回读核对：回读不到期望状态就报错，不会假报成功。",
        json!({
            "type": "object",
            "properties": {
                "action": {"type": "string", "enum": SESSION_TOOL_ACTIONS, "description": "要做的会话动作"},
                "key": {"type": "string", "description": "会话 key（get/resume/fork/rename/delete 必填；缺省取当前会话）"},
                "title": {"type": "string", "description": "rename 必填：新标题"},
                "checkpoint": {"type": "string", "description": "resume 可选：指定检查点"},
                "limit": {"type": "integer", "description": "list 可选：返回条数上限，默认 20，最大 200"}
            },
            "required": ["action"]
        }),
        run,
    )
}

async fn run_session_tool(args: HashMap<String, String>) -> Result<ToolResult> {
    use crate::tools::builtin::{err, ok};

    let action = action_of(&args);
    if action.is_empty() {
        return err(
            format!(
                "workbench_session 需要 action（{}）",
                SESSION_TOOL_ACTIONS.join("|")
            ),
            "INVALID_PARAMS",
        );
    }

    // 缺省会话：模型通常不需要知道 key，但必须允许显式覆盖。
    let session = {
        let given = arg(&args, "key");
        if given.is_empty() {
            crate::tools::builtin::current_session()
        } else {
            given
        }
    };

    match action.as_str() {
        "list" => {
            let limit = arg_u64(&args, "limit")
                .unwrap_or(DEFAULT_QUERY_LIMIT)
                .min(MAX_QUERY_LIMIT);
            let v = match rpc("sessions.list", json!({ "limit": limit })).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("sessions list 未执行：{msg}"), &code),
            };
            // 降级但仍有台账兜底数据时，继续渲染并**明确标注降级**；否则如实报失败。
            if let Some((code, msg)) = gateway_failure(&v) {
                let has_fallback = v["sessions"]
                    .as_array()
                    .map(|a| !a.is_empty())
                    .unwrap_or(false)
                    && v["degraded"].as_bool() == Some(true);
                if !has_fallback {
                    return err(format!("sessions list 未执行：{msg}"), &code);
                }
            }
            let items = v["sessions"].as_array().cloned().unwrap_or_default();
            let mut out = format!("会话 {} 条（请求上限 {limit}）", items.len());
            if v["degraded"].as_bool() == Some(true) {
                out.push_str(&format!(
                    "；数据库降级：{}",
                    v["error"].as_str().unwrap_or("未知原因")
                ));
            }
            for s in &items {
                out.push_str(&format!(
                    "\n- key={} | 标题={} | 消息={} | 运行态={} | 终态={}",
                    s["key"].as_str().unwrap_or("?"),
                    s["title"].as_str().unwrap_or(""),
                    s["messageCount"].as_u64().unwrap_or(0),
                    s["status"].as_str().unwrap_or("unknown"),
                    s["terminalStatus"].as_str().unwrap_or("无")
                ));
            }
            out.push_str("\n以上字段逐条取自 sessions.list 返回；未返回的字段没有补写。");
            ok(out)
        }
        "get" => {
            if session.is_empty() {
                return err(
                    "workbench_session get 需要 key（或当前会话上下文）".to_string(),
                    "INVALID_PARAMS",
                );
            }
            let v = match rpc("sessions.get", json!({ "key": session.clone() })).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("sessions get 未执行：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("sessions get 未执行：{msg}"), &code);
            }
            ok(format!("会话 {session} 详情：\n{}", compact_json(&v, 6000)))
        }
        "resume" => {
            if session.is_empty() {
                return err(
                    "workbench_session resume 需要 key（或当前会话上下文）".to_string(),
                    "INVALID_PARAMS",
                );
            }
            let mut params = json!({ "key": session.clone() });
            let checkpoint = arg(&args, "checkpoint");
            if !checkpoint.is_empty() {
                params["checkpoint"] = json!(checkpoint);
            }
            let v = match rpc("sessions.resume", params).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("sessions resume 未执行：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("sessions resume 未执行：{msg}"), &code);
            }
            // 回读：恢复动作必须能在 sessions.get 里看到同一会话，否则不算恢复。
            let probe = match rpc("sessions.get", json!({ "key": session.clone() })).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("resume 后回读会话失败：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&probe) {
                return err(format!("resume 后回读会话失败：{msg}"), &code);
            }
            ok(format!(
                "已恢复会话 {session} 的落库状态（回读确认会话存在）。\n\
                 恢复内容：{}。\n\
                 诚实边界：这是消息帧与压缩交接的恢复，**不是**执行现场恢复——\
                 工具不会重启正在跑的回合，也不会替你续跑。",
                compact_json(&v, 3000)
            ))
        }
        "fork" => {
            if let Some(denied) = plan_denial("fork") {
                return Ok(denied);
            }
            if session.is_empty() {
                return err(
                    "workbench_session fork 需要 key（或当前会话上下文）".to_string(),
                    "INVALID_PARAMS",
                );
            }
            let v = match rpc("sessions.fork", json!({ "key": session.clone() })).await {
                Ok(v) => v,
                Err((code, msg)) => {
                    if code == "METHOD_NOT_FOUND" {
                        return err(
                            format!(
                                "sessions.fork 未执行：当前部署不可用（Rust 实现与侧车都没挂上，{msg}）"
                            ),
                            "FORK_UNAVAILABLE",
                        );
                    }
                    return err(format!("sessions fork 未执行：{msg}"), &code);
                }
            };
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("sessions fork 未执行：{msg}"), &code);
            }
            let child = v["childKey"]
                .as_str()
                .or_else(|| v["key"].as_str())
                .or_else(|| v["sessionKey"].as_str())
                .unwrap_or("");
            if child.is_empty() {
                return err(
                    "sessions fork 回了成功但没有子会话 key，无法确认分叉结果".to_string(),
                    "FORK_NOT_CONFIRMED",
                );
            }
            match rpc("sessions.get", json!({ "key": child })).await {
                Ok(probe) if gateway_failure(&probe).is_none() => ok(format!(
                    "已分叉：父会话 {session} → 子会话 {child}（回读确认子会话存在）"
                )),
                Ok(probe) => {
                    let (c, m) = gateway_failure(&probe)
                        .unwrap_or(("FORK_NOT_CONFIRMED".to_string(), "子会话不可读".to_string()));
                    err(format!("分叉后回读子会话 {child} 失败：{m}"), &c)
                }
                Err((c, m)) => err(format!("分叉后回读子会话 {child} 失败：{m}"), &c),
            }
        }
        "rename" => {
            if let Some(denied) = plan_denial("rename") {
                return Ok(denied);
            }
            let title = arg(&args, "title");
            if session.is_empty() || title.is_empty() {
                return err(
                    "workbench_session rename 需要 key 与 title".to_string(),
                    "INVALID_PARAMS",
                );
            }
            let v = match rpc(
                "sessions.patch",
                json!({ "key": session.clone(), "title": title.clone() }),
            )
            .await
            {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("sessions rename 未执行：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("sessions rename 未执行：{msg}"), &code);
            }
            // 回读：标题必须真的变成新值，否则如实报未生效。
            let probe = match rpc("sessions.get", json!({ "key": session.clone() })).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("改名后回读失败：{msg}"), &code),
            };
            let actual = probe["title"]
                .as_str()
                .or_else(|| probe["summary"].as_str())
                .or_else(|| probe["data"]["title"].as_str())
                .or_else(|| probe["session"]["title"].as_str())
                .or_else(|| probe["session"]["summary"].as_str())
                .unwrap_or("");
            if actual == title {
                ok(format!("已改名：{session} → 「{title}」（回读一致）"))
            } else {
                err(
                    format!(
                        "改名未生效：目标「{title}」，回读实际「{actual}」。网关回了成功，但状态没变。"
                    ),
                    "RENAME_NOT_APPLIED",
                )
            }
        }
        "delete" => {
            if let Some(denied) = plan_denial("delete") {
                return Ok(denied);
            }
            if session.is_empty() {
                return err(
                    "workbench_session delete 需要 key（或当前会话上下文）".to_string(),
                    "INVALID_PARAMS",
                );
            }
            // 安全边界：不允许删掉自己正在说话的会话（会把本轮上下文连根拔掉）。
            if session == crate::tools::builtin::current_session() {
                return err(
                    format!(
                        "拒绝删除当前会话 {session}：这是你正在执行的会话，删掉会连根拔掉本轮上下文。要删请显式指定另一个 key。"
                    ),
                    "SESSION_IS_CURRENT",
                );
            }
            let v = match rpc("sessions.delete", json!({ "key": session.clone() })).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("sessions delete 未执行：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("sessions delete 未执行：{msg}"), &code);
            }
            // 回读：删掉的会话不应再读得到。
            match rpc("sessions.get", json!({ "key": session.clone() })).await {
                Ok(probe) if gateway_failure(&probe).is_some() => {
                    ok(format!("已删除会话 {session}（回读已不可见）"))
                }
                Ok(_) => err(
                    format!("删除未确认：网关回了成功，但会话 {session} 仍可读到"),
                    "DELETE_NOT_APPLIED",
                ),
                Err((code, msg)) => {
                    if code == "SESSION_NOT_FOUND" || code == "NOT_FOUND" {
                        ok(format!("已删除会话 {session}（回读返回 {code}）"))
                    } else {
                        err(format!("删除后回读失败：{msg}"), &code)
                    }
                }
            }
        }
        "pending_approvals" => {
            // 与 `/api/approvals` 读同一份全局注册表，不另建数据源。
            let pending = crate::guard::approval_registry::global_registry().pending_snapshots();
            if pending.is_empty() {
                return ok("当前没有挂起的审批。".to_string());
            }
            let mut out = format!("挂起审批 {} 条：", pending.len());
            for p in &pending {
                out.push_str(&format!(
                    "\n- id={} | 工具={} | 风险={:?} | 会话={} | 规则={} | 可裁决={}",
                    p.id,
                    p.tool,
                    p.risk,
                    p.session.as_deref().unwrap_or("未标注"),
                    p.policy_rule.as_deref().unwrap_or("未命中具名规则"),
                    p.interactive
                ));
            }
            out.push_str("\n裁决只能由人来做（UI 顶栏或对话内卡片）；工具不提供批准动作。");
            ok(out)
        }
        other => err(
            format!(
                "workbench_session 不支持 action={other}；支持：{}",
                SESSION_TOOL_ACTIONS.join("|")
            ),
            "UNSUPPORTED_ACTION",
        ),
    }
}

// ---------------------------------------------------------------------------
// W-2 workbench_project：项目 / 工作区控制面
// ---------------------------------------------------------------------------

pub const PROJECT_TOOL_ACTIONS: &[&str] = &["list", "open", "files", "roots"];

pub fn workbench_project_tool() -> Box<dyn crate::mcp::registry::ToolExecutor> {
    let run: crate::tools::builtin::ToolFn =
        std::sync::Arc::new(|args: &HashMap<String, String>| {
            let args = args.clone();
            Box::pin(async move { run_project_tool(args).await })
        });
    crate::tools::builtin::make_local_tool(
        "workbench_project",
        "项目/工作区控制面：动作 action=list|open|files|roots。\
         list 列出工作台登记过的项目工作区（含最近打开时间）；\
         open 把一个本地目录登记为项目工作区（幂等，会刷新最近打开时间；Plan 模式拒绝）；\
         files 列某个目录下的条目（只列一层，不递归）；\
         roots 返回当前会话登记的项目根（文件工具实际可写范围以权限段为准）。\
         写类动作成功后回读核对，回读不到就报错。",
        json!({
            "type": "object",
            "properties": {
                "action": {"type": "string", "enum": PROJECT_TOOL_ACTIONS, "description": "要做的项目动作"},
                "path": {"type": "string", "description": "open/files 必填：目录绝对路径"},
                "key": {"type": "string", "description": "roots 可选：会话 key，缺省用当前会话"}
            },
            "required": ["action"]
        }),
        run,
    )
}

async fn run_project_tool(args: HashMap<String, String>) -> Result<ToolResult> {
    use crate::tools::builtin::{err, ok};

    let action = action_of(&args);
    if action.is_empty() {
        return err(
            format!(
                "workbench_project 需要 action（{}）",
                PROJECT_TOOL_ACTIONS.join("|")
            ),
            "INVALID_PARAMS",
        );
    }

    match action.as_str() {
        "list" => {
            let v = match rpc("workspaces.list", json!({})).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("workspaces list 未执行：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("workspaces list 未执行：{msg}"), &code);
            }
            let items = v["workspaces"].as_array().cloned().unwrap_or_default();
            let mut out = format!("项目工作区 {} 个：", items.len());
            for w in &items {
                out.push_str(&format!(
                    "\n- id={} | 名称={} | 路径={} | 最近打开={} | 固定={}",
                    w["id"].as_str().unwrap_or("?"),
                    w["name"].as_str().unwrap_or(""),
                    w["path"].as_str().unwrap_or(""),
                    w["last_opened_at"].as_str().unwrap_or("无记录"),
                    w["pinned"].as_bool().unwrap_or(false)
                ));
            }
            ok(out)
        }
        "open" => {
            if let Some(denied) = plan_denial("open") {
                return Ok(denied);
            }
            let path = arg(&args, "path");
            if path.is_empty() {
                return err(
                    "workbench_project open 需要 path（已存在的本地目录）".to_string(),
                    "INVALID_PARAMS",
                );
            }
            let v = match rpc("workspaces.open", json!({ "path": path.clone() })).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("workspaces open 未执行：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("workspaces open 未执行：{msg}"), &code);
            }
            let id = v["workspace"]["id"].as_str().unwrap_or("");
            let opened_at = v["workspace"]["last_opened_at"].as_str().unwrap_or("");
            if id.is_empty() {
                return err(
                    format!("workspaces open 回了成功但没有 workspace.id（路径：{path}）"),
                    "OPEN_NOT_CONFIRMED",
                );
            }
            // 回读：必须能在 workspaces.list 里找到同一 id 且最近打开时间一致。
            let probe = match rpc("workspaces.list", json!({})).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("打开后回读失败：{msg}"), &code),
            };
            match find_by_key(&probe, "id", "workspaces", id) {
                Some(w) if !opened_at.is_empty() => {
                    let actual = w["last_opened_at"].as_str().unwrap_or("");
                    if actual == opened_at {
                        ok(format!(
                            "已登记/刷新项目工作区：id={id} 路径={path}（回读一致）"
                        ))
                    } else {
                        err(
                            format!(
                                "打开未确认：网关回 last_opened_at={opened_at}，回读实际={actual}"
                            ),
                            "OPEN_NOT_APPLIED",
                        )
                    }
                }
                Some(_) => ok(format!(
                    "已登记项目工作区：id={id} 路径={path}（回读确认存在；网关未回打开时间，未核对时间）"
                )),
                None => err(
                    format!("打开未确认：workspaces.list 回读不到 id={id}"),
                    "OPEN_NOT_APPLIED",
                ),
            }
        }
        "files" => {
            let path = arg(&args, "path");
            if path.is_empty() {
                return err(
                    "workbench_project files 需要 path（目录绝对路径）".to_string(),
                    "INVALID_PARAMS",
                );
            }
            let v = match rpc("sandbox.path.list", json!({ "path": path.clone() })).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("sandbox.path.list 未执行：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("sandbox.path.list 未执行：{msg}"), &code);
            }
            ok(format!(
                "目录 {path} 一层条目：\n{}\n（只列一层，不递归；要看更多请对该路径再调一次）",
                compact_json(&v, 6000)
            ))
        }
        "roots" => {
            let key = {
                let given = arg(&args, "key");
                if given.is_empty() {
                    crate::tools::builtin::current_session()
                } else {
                    given
                }
            };
            if key.is_empty() {
                return err(
                    "workbench_project roots 需要会话 key：当前执行上下文没有会话（请在智能体回合内调用，或显式传 key）"
                        .to_string(),
                    "NO_SESSION_CONTEXT",
                );
            }
            let paths = crate::gateway::sessions::session_project_paths(&key);
            if paths.is_empty() {
                return ok(format!(
                    "会话 {key} 没有登记项目路径。文件工具会退回默认工作区；\
                     要固定项目根请让用户在界面打开目录（或用 action=open 登记后再查）。"
                ));
            }
            let mut out = format!("会话 {key} 的项目根 {} 个：", paths.len());
            for p in &paths {
                let exists = std::path::Path::new(p).is_dir();
                out.push_str(&format!("\n- {p}（目录存在={exists}）"));
            }
            out.push_str("\n这是会话登记的项目根；实际可写范围以权限段里的可写根为准。");
            ok(out)
        }
        other => err(
            format!(
                "workbench_project 不支持 action={other}；支持：{}",
                PROJECT_TOOL_ACTIONS.join("|")
            ),
            "UNSUPPORTED_ACTION",
        ),
    }
}

// ---------------------------------------------------------------------------
// W-3 workbench_task：任务队列 / 长任务
// ---------------------------------------------------------------------------

pub const TASK_TOOL_ACTIONS: &[&str] = &[
    "queue_list",
    "queue_enqueue",
    "queue_start",
    "queue_pause",
    "queue_resume",
    "queue_cancel",
    "queue_move",
    "long_running_list",
    "long_running_pause",
    "long_running_resume",
    "long_running_checkpoint",
];

fn arg_bool(args: &HashMap<String, String>, key: &str) -> Option<bool> {
    match arg(args, key).to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" => Some(true),
        "false" | "0" | "no" => Some(false),
        _ => None,
    }
}

/// 工具参数是扁平字符串；对象型参数（trigger/state）按 JSON 字符串解析。
fn json_arg(args: &HashMap<String, String>, key: &str) -> Option<Value> {
    let raw = arg(args, key);
    if raw.is_empty() {
        return None;
    }
    serde_json::from_str::<Value>(&raw).ok()
}

fn find_task<'a>(tasks: &'a [Value], id: &str) -> Option<&'a Value> {
    tasks.iter().find(|t| {
        ["id", "taskId", "task_id"].iter().any(|k| {
            t.get(*k)
                .and_then(Value::as_str)
                .map(|s| s == id)
                .unwrap_or(false)
        })
    })
}

/// 读队列（`queue.list` 成功体是 `{ok:true,items,total}`）。
async fn queue_items() -> std::result::Result<Vec<Value>, (String, String)> {
    let v = rpc("queue.list", json!({})).await?;
    if let Some((code, msg)) = gateway_failure(&v) {
        return Err((code, msg));
    }
    Ok(v["items"].as_array().cloned().unwrap_or_default())
}

pub fn workbench_task_tool() -> Box<dyn crate::mcp::registry::ToolExecutor> {
    let run: crate::tools::builtin::ToolFn =
        std::sync::Arc::new(|args: &HashMap<String, String>| {
            let args = args.clone();
            Box::pin(async move { run_task_tool(args).await })
        });
    crate::tools::builtin::make_local_tool(
        "workbench_task",
        "任务控制面：动作 action=queue_list|queue_enqueue|queue_start|queue_pause|queue_resume|\
         queue_cancel|queue_move|long_running_list|long_running_pause|long_running_resume|\
         long_running_checkpoint。\
         队列是工作台的持久 Backlog（跨会话）；长任务台账是自动化调度器产生的任务。\
         **重要事实**：`queue_start` 在当前进程会如实失败 QUEUE_NO_EXECUTOR——本进程没有队列执行器，\
         标记 running 只是记账、任务不会真的开始；要真执行请在会话里直接发起该目标。\
         写类动作成功后回读队列核对状态，回读不一致就报错。\
         待办事项不在本工具：用 todo_write。",
        json!({
            "type": "object",
            "properties": {
                "action": {"type": "string", "enum": TASK_TOOL_ACTIONS, "description": "要做的任务动作"},
                "id": {"type": "string", "description": "队列任务 id（queue_* 操作必填）"},
                "title": {"type": "string", "description": "queue_enqueue 必填：任务标题"},
                "goal": {"type": "string", "description": "queue_enqueue 可选：任务目标（缺省=标题）"},
                "mode": {"type": "string", "description": "queue_enqueue 可选：执行模式，默认 agent"},
                "session": {"type": "string", "description": "queue_enqueue 可选：归属会话，默认 default"},
                "priority": {"type": "integer", "description": "queue_enqueue 可选：优先级 0-9，默认 5"},
                "direction": {"type": "string", "enum": ["up", "down"], "description": "queue_move 必填"},
                "taskId": {"type": "string", "description": "长任务 id（long_running_* 必填）"},
                "stage": {"type": "string", "enum": ["analyze", "plan", "execute", "aggregate", "refine"], "description": "long_running_checkpoint 可选，默认 execute"},
                "state": {"type": "string", "description": "long_running_checkpoint 可选：检查点状态，JSON 字符串，默认 {}"}
            },
            "required": ["action"]
        }),
        run,
    )
}

async fn run_task_tool(args: HashMap<String, String>) -> Result<ToolResult> {
    use crate::tools::builtin::{err, ok};

    let action = action_of(&args);
    if action.is_empty() {
        return err(
            format!(
                "workbench_task 需要 action（{}）",
                TASK_TOOL_ACTIONS.join("|")
            ),
            "INVALID_PARAMS",
        );
    }

    let id = arg(&args, "id");
    let task_id = arg(&args, "taskId");

    match action.as_str() {
        "queue_list" => {
            let items = match queue_items().await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("queue.list 未执行：{msg}"), &code),
            };
            let mut out = format!("队列 {} 条：", items.len());
            for i in &items {
                out.push_str(&format!(
                    "\n- id={} | 标题={} | 状态={} | 优先级={} | 会话={}",
                    i["id"].as_str().unwrap_or("?"),
                    i["title"].as_str().unwrap_or(""),
                    i["status"].as_str().unwrap_or("?"),
                    i["priority"].as_i64().unwrap_or(0),
                    i["session"].as_str().unwrap_or("")
                ));
            }
            out.push_str("\n注：队列有持久 Backlog，但本进程没有执行器；排队不等于会执行。");
            ok(out)
        }
        "queue_enqueue" => {
            if let Some(denied) = plan_denial("queue_enqueue") {
                return Ok(denied);
            }
            let title = arg(&args, "title");
            if title.is_empty() {
                return err(
                    "workbench_task queue_enqueue 需要 title".to_string(),
                    "INVALID_PARAMS",
                );
            }
            let mut params = json!({ "title": title });
            for (key, field) in [("goal", "goal"), ("mode", "mode"), ("session", "session")] {
                let v = arg(&args, key);
                if !v.is_empty() {
                    params[field] = json!(v);
                }
            }
            if let Some(p) = arg_u64(&args, "priority") {
                params["priority"] = json!(p);
            }
            let v = match rpc("queue.enqueue", params).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("queue.enqueue 未执行：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("queue.enqueue 未执行：{msg}"), &code);
            }
            let new_id = v["id"].as_str().unwrap_or("");
            if new_id.is_empty() {
                return err(
                    "queue.enqueue 回了成功但没有任务 id，无法确认入队结果".to_string(),
                    "QUEUE_ENQUEUE_NOT_CONFIRMED",
                );
            }
            // 回读：队列里必须真能找到这条任务。
            let items = match queue_items().await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("入队后回读失败：{msg}"), &code),
            };
            let Some(item) = find_task(&items, new_id) else {
                return err(
                    format!("入队未确认：queue.list 回读不到 id={new_id}"),
                    "QUEUE_ENQUEUE_NOT_APPLIED",
                );
            };
            let persisted = v["persisted"].as_bool().unwrap_or(false);
            let persist_note = if persisted {
                "已落盘"
            } else {
                "**未落盘**：网关明确回报 persisted=false，重启会丢"
            };
            ok(format!(
                "已入队：id={new_id} 标题={} 状态={}（回读确认存在；{persist_note}）",
                item["title"].as_str().unwrap_or(""),
                item["status"].as_str().unwrap_or("?")
            ))
        }
        "queue_start" | "queue_pause" | "queue_resume" | "queue_cancel" | "queue_move" => {
            if let Some(denied) = plan_denial(&action) {
                return Ok(denied);
            }
            if id.is_empty() {
                return err(format!("workbench_task {action} 需要 id"), "INVALID_PARAMS");
            }
            let method = format!("queue.{}", action.trim_start_matches("queue_"));
            let mut params = json!({ "id": id.clone() });
            if action == "queue_move" {
                let direction = arg(&args, "direction");
                if direction != "up" && direction != "down" {
                    return err(
                        "queue_move 需要 direction=up|down".to_string(),
                        "INVALID_PARAMS",
                    );
                }
                params["direction"] = json!(direction);
            }
            let v = match rpc(&method, params).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("{method} 未执行：{msg}"), &code),
            };
            // `queue.start` 在没有执行器时会明确失败；这里原样转达，不美化。
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("{method} 未执行：{msg}"), &code);
            }
            let reported = v["item"]["status"].as_str().unwrap_or("");
            if action == "queue_start" {
                return ok(format!(
                    "queue.start 回了成功（状态={reported}）。注意：本进程若无执行器此处本应失败；\
                     若你看到成功，说明部署挂了执行器，请以任务是否真跑为准。"
                ));
            }
            // 回读：状态必须与网关回报一致，否则如实报未生效。
            let items = match queue_items().await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("{method} 后回读失败：{msg}"), &code),
            };
            let Some(item) = find_task(&items, &id) else {
                return err(
                    format!("{method} 未确认：queue.list 回读不到 id={id}"),
                    "QUEUE_STATE_NOT_APPLIED",
                );
            };
            let actual = item["status"].as_str().unwrap_or("");
            if !reported.is_empty() && actual != reported {
                return err(
                    format!("{method} 未生效：网关回报状态={reported}，回读状态={actual}"),
                    "QUEUE_STATE_NOT_APPLIED",
                );
            }
            ok(format!(
                "{method} 已生效：id={id} 当前状态={actual}（回读一致）"
            ))
        }
        "long_running_list" => {
            let v = match rpc("long_running.list", json!({})).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("long_running.list 未执行：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("long_running.list 未执行：{msg}"), &code);
            }
            let tasks = v["tasks"].as_array().cloned().unwrap_or_default();
            let mut out = format!("长任务 {} 条：", tasks.len());
            for t in &tasks {
                out.push_str(&format!(
                    "\n- id={} | 标题={} | 状态={} | 阶段={}",
                    t["id"]
                        .as_str()
                        .or_else(|| t["taskId"].as_str())
                        .unwrap_or("?"),
                    t["title"].as_str().unwrap_or(""),
                    t["status"].as_str().unwrap_or("?"),
                    t["stage"].as_str().unwrap_or("?")
                ));
            }
            out.push_str("\n注：长任务由自动化调度器产生，本工具不能创建新长任务。");
            ok(out)
        }
        "long_running_pause" | "long_running_resume" | "long_running_checkpoint" => {
            if let Some(denied) = plan_denial(&action) {
                return Ok(denied);
            }
            if task_id.is_empty() {
                return err(
                    format!("workbench_task {action} 需要 taskId"),
                    "INVALID_PARAMS",
                );
            }
            let method = format!(
                "long_running.{}",
                action.trim_start_matches("long_running_")
            );
            let mut params = json!({ "taskId": task_id.clone() });
            if action == "long_running_checkpoint" {
                let stage = arg(&args, "stage");
                if !stage.is_empty() {
                    params["stage"] = json!(stage);
                }
                params["state"] = json_arg(&args, "state").unwrap_or_else(|| json!({}));
            }
            let v = match rpc(&method, params).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("{method} 未执行：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("{method} 未执行：{msg}"), &code);
            }
            let reported = v["task"]["status"].as_str().unwrap_or("");
            let re_read = match rpc("long_running.list", json!({})).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("{method} 后回读失败：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&re_read) {
                return err(format!("{method} 后回读失败：{msg}"), &code);
            }
            let tasks = re_read["tasks"].as_array().cloned().unwrap_or_default();
            let Some(task) = find_task(&tasks, &task_id) else {
                return err(
                    format!("{method} 未确认：long_running.list 回读不到 taskId={task_id}"),
                    "LONG_RUNNING_NOT_APPLIED",
                );
            };
            let actual = task["status"].as_str().unwrap_or("");
            if !reported.is_empty() && actual != reported {
                return err(
                    format!("{method} 未生效：网关回报状态={reported}，回读状态={actual}"),
                    "LONG_RUNNING_NOT_APPLIED",
                );
            }
            ok(format!(
                "{method} 已生效：taskId={task_id} 状态={actual}（回读一致）"
            ))
        }
        other => err(
            format!(
                "workbench_task 不支持 action={other}；支持：{}",
                TASK_TOOL_ACTIONS.join("|")
            ),
            "UNSUPPORTED_ACTION",
        ),
    }
}

// ---------------------------------------------------------------------------
// W-4 workbench_schedule：定时任务 / 目标
// ---------------------------------------------------------------------------

pub const SCHEDULE_TOOL_ACTIONS: &[&str] = &[
    "cron_list",
    "cron_create",
    "cron_update",
    "cron_remove",
    "cron_run",
    "goal_get",
    "goal_create",
    "goal_edit",
    "goal_pause",
    "goal_resume",
    "goal_complete",
    "goal_blocked",
];

/// `cron.list` 成功体是**裸数组**，失败体是 `{ok:false,error:{code,message}}`。
fn cron_items(v: &Value) -> std::result::Result<Vec<Value>, (String, String)> {
    if let Some(arr) = v.as_array() {
        return Ok(arr.clone());
    }
    if let Some((code, msg)) = gateway_failure(v) {
        return Err((code, msg));
    }
    Err((
        "CRON_BAD_PAYLOAD".to_string(),
        "cron.list 返回既不是数组也不是错误体".to_string(),
    ))
}

async fn cron_fetch() -> std::result::Result<Vec<Value>, (String, String)> {
    let v = rpc("cron.list", json!({})).await?;
    cron_items(&v)
}

/// 组装 trigger：优先解析 `trigger` JSON 字符串，其次用扁平字段拼。
fn build_trigger(args: &HashMap<String, String>) -> std::result::Result<Value, String> {
    if let Some(v) = json_arg(args, "trigger") {
        return Ok(v);
    }
    let kind = arg(args, "kind");
    match kind.as_str() {
        "after" => {
            let seconds = arg_u64(args, "seconds").ok_or("after 触发器需要 seconds")?;
            Ok(json!({ "kind": "after", "seconds": seconds }))
        }
        "at" => {
            let ts_ms = arg(args, "ts_ms")
                .parse::<i64>()
                .map_err(|_| "at 触发器需要 ts_ms（毫秒时间戳）".to_string())?;
            Ok(json!({ "kind": "at", "ts_ms": ts_ms }))
        }
        "every" => {
            let interval_seconds =
                arg_u64(args, "interval_seconds").ok_or("every 触发器需要 interval_seconds")?;
            Ok(json!({ "kind": "every", "interval_seconds": interval_seconds }))
        }
        "" => Err("缺少 trigger：请传 trigger JSON 或 kind=after|at|every".to_string()),
        other => Err(format!(
            "kind='{other}' 非法；合法值 after|at|every（或用 trigger JSON）"
        )),
    }
}

pub fn workbench_schedule_tool() -> Box<dyn crate::mcp::registry::ToolExecutor> {
    let run: crate::tools::builtin::ToolFn =
        std::sync::Arc::new(|args: &HashMap<String, String>| {
            let args = args.clone();
            Box::pin(async move { run_schedule_tool(args).await })
        });
    crate::tools::builtin::make_local_tool(
        "workbench_schedule",
        "定时与目标控制面：动作 action=cron_list|cron_create|cron_update|cron_remove|cron_run|\
         goal_get|goal_create|goal_edit|goal_pause|goal_resume|goal_complete|goal_blocked。\
         定时任务落 `schedule::Reminder`（真持久化，有 next_run/启动补跑语义）；\
         cron_run 是**真投递一次**并返回 runId，不是只回 ok。\
         目标是工作台的长程目标台账（带 revision，可用 expectedRevision 防并发覆盖）。\
         写类动作成功后回读核对；回读不一致就报错，不会假报成功。",
        json!({
            "type": "object",
            "properties": {
                "action": {"type": "string", "enum": SCHEDULE_TOOL_ACTIONS, "description": "要做的动作"},
                "id": {"type": "string", "description": "定时任务 id（cron_update/remove/run 必填）"},
                "message": {"type": "string", "description": "cron_create/update 必填：提醒内容"},
                "session": {"type": "string", "description": "cron 可选：归属会话，默认 default"},
                "kind": {"type": "string", "enum": ["after", "at", "every"], "description": "cron 触发器类型"},
                "seconds": {"type": "integer", "description": "kind=after：多少秒后"},
                "ts_ms": {"type": "integer", "description": "kind=at：绝对毫秒时间戳"},
                "interval_seconds": {"type": "integer", "description": "kind=every：间隔秒数"},
                "trigger": {"type": "string", "description": "cron 可选：直接给 trigger JSON，如 {\"kind\":\"every\",\"interval_seconds\":3600}"},
                "enabled": {"type": "boolean", "description": "cron_update 可选：只做暂停/恢复"},
                "goalId": {"type": "string", "description": "目标 id（goal_get/edit/pause/resume/complete/blocked 必填）"},
                "objective": {"type": "string", "description": "goal_create/edit 必填：目标描述"},
                "maxGoalRounds": {"type": "integer", "description": "goal_create 可选：最大轮数"},
                "reason": {"type": "string", "description": "goal_blocked 必填：阻塞原因"},
                "expectedRevision": {"type": "integer", "description": "可选：期望修订号，防并发覆盖"}
            },
            "required": ["action"]
        }),
        run,
    )
}

async fn run_schedule_tool(args: HashMap<String, String>) -> Result<ToolResult> {
    use crate::tools::builtin::{err, ok};

    let action = action_of(&args);
    if action.is_empty() {
        return err(
            format!(
                "workbench_schedule 需要 action（{}）",
                SCHEDULE_TOOL_ACTIONS.join("|")
            ),
            "INVALID_PARAMS",
        );
    }

    let id = arg(&args, "id");
    let goal_id = arg(&args, "goalId");

    match action.as_str() {
        "cron_list" => {
            let items = match cron_fetch().await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("cron.list 未执行：{msg}"), &code),
            };
            let mut out = format!("定时任务 {} 条：", items.len());
            for it in &items {
                out.push_str(&format!(
                    "\n- id={} | 内容={} | 启用={} | 下次={} | 触发器={}",
                    it["id"].as_str().unwrap_or("?"),
                    it["message"].as_str().unwrap_or(""),
                    it["enabled"].as_bool().unwrap_or(false),
                    it["next_run_local"].as_str().unwrap_or("无"),
                    it["trigger"]["kind"].as_str().unwrap_or("?")
                ));
            }
            ok(out)
        }
        "cron_create" => {
            if let Some(denied) = plan_denial("cron_create") {
                return Ok(denied);
            }
            let message = arg(&args, "message");
            if message.is_empty() {
                return err("cron_create 需要 message".to_string(), "INVALID_PARAMS");
            }
            let trigger = match build_trigger(&args) {
                Ok(t) => t,
                Err(e) => return err(e, "INVALID_PARAMS"),
            };
            let mut params = json!({ "message": message, "trigger": trigger });
            let session = arg(&args, "session");
            if !session.is_empty() {
                params["session"] = json!(session);
            }
            let v = match rpc("cron.create", params).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("cron.create 未执行：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("cron.create 未执行：{msg}"), &code);
            }
            let new_id = v["item"]["id"].as_str().unwrap_or("");
            if new_id.is_empty() {
                return err(
                    "cron.create 回了成功但没有 id，无法确认创建结果".to_string(),
                    "CRON_CREATE_NOT_CONFIRMED",
                );
            }
            let items = match cron_fetch().await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("创建后回读失败：{msg}"), &code),
            };
            let Some(created) = find_task(&items, new_id) else {
                return err(
                    format!("创建未确认：cron.list 回读不到 id={new_id}"),
                    "CRON_CREATE_NOT_APPLIED",
                );
            };
            ok(format!(
                "已创建定时任务：id={new_id} 下次触发={}（回读确认存在）",
                created["next_run_local"].as_str().unwrap_or("未给出")
            ))
        }
        "cron_update" => {
            if let Some(denied) = plan_denial("cron_update") {
                return Ok(denied);
            }
            if id.is_empty() {
                return err("cron_update 需要 id".to_string(), "INVALID_PARAMS");
            }
            let mut params = json!({ "id": id.clone() });
            if let Some(enabled) = arg_bool(&args, "enabled") {
                params["enabled"] = json!(enabled);
            } else {
                let message = arg(&args, "message");
                if message.is_empty() {
                    return err(
                        "cron_update 需要 message+trigger，或只给 enabled 做暂停/恢复".to_string(),
                        "INVALID_PARAMS",
                    );
                }
                let trigger = match build_trigger(&args) {
                    Ok(t) => t,
                    Err(e) => return err(e, "INVALID_PARAMS"),
                };
                params["message"] = json!(message);
                params["trigger"] = trigger;
            }
            let v = match rpc("cron.update", params).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("cron.update 未执行：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("cron.update 未执行：{msg}"), &code);
            }
            let items = match cron_fetch().await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("更新后回读失败：{msg}"), &code),
            };
            let Some(item) = find_task(&items, &id) else {
                return err(
                    format!("更新未确认：cron.list 回读不到 id={id}"),
                    "CRON_UPDATE_NOT_APPLIED",
                );
            };
            if let Some(expected) = arg_bool(&args, "enabled") {
                let actual = item["enabled"].as_bool().unwrap_or(false);
                if actual != expected {
                    return err(
                        format!("更新未生效：目标 enabled={expected}，回读 enabled={actual}"),
                        "CRON_UPDATE_NOT_APPLIED",
                    );
                }
                return ok(format!("已更新定时任务 {id}：enabled={actual}（回读一致）"));
            }
            ok(format!(
                "已更新定时任务 {id}：内容={} 下次={}（回读确认存在）",
                item["message"].as_str().unwrap_or(""),
                item["next_run_local"].as_str().unwrap_or("未给出")
            ))
        }
        "cron_remove" => {
            if let Some(denied) = plan_denial("cron_remove") {
                return Ok(denied);
            }
            if id.is_empty() {
                return err("cron_remove 需要 id".to_string(), "INVALID_PARAMS");
            }
            let v = match rpc("cron.remove", json!({ "id": id.clone() })).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("cron.remove 未执行：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("cron.remove 未执行：{msg}"), &code);
            }
            let items = match cron_fetch().await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("删除后回读失败：{msg}"), &code),
            };
            if find_task(&items, &id).is_some() {
                return err(
                    format!("删除未生效：网关回了成功，但 cron.list 里仍有 id={id}"),
                    "CRON_REMOVE_NOT_APPLIED",
                );
            }
            ok(format!("已删除定时任务 {id}（回读已不可见）"))
        }
        "cron_run" => {
            if let Some(denied) = plan_denial("cron_run") {
                return Ok(denied);
            }
            if id.is_empty() {
                return err("cron_run 需要 id".to_string(), "INVALID_PARAMS");
            }
            let v = match rpc("cron.run", json!({ "id": id.clone() })).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("cron.run 未执行：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("cron.run 未执行：{msg}"), &code);
            }
            let run_id = v["runId"]
                .as_str()
                .or_else(|| v["run_id"].as_str())
                .or_else(|| v["delivery"]["runId"].as_str())
                .unwrap_or("");
            if run_id.is_empty() {
                return err(
                    "cron.run 回了成功但没有 runId，无法确认是否真投递（该接口按设计应返回真实 runId）"
                        .to_string(),
                    "CRON_RUN_NOT_CONFIRMED",
                );
            }
            ok(format!(
                "已手动触发定时任务 {id} 一次：runId={run_id}（网关回报为真投递）"
            ))
        }
        "goal_get" => {
            if goal_id.is_empty() {
                return err("goal_get 需要 goalId".to_string(), "INVALID_PARAMS");
            }
            let v = match rpc("goal.get", json!({ "goalId": goal_id.clone() })).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("goal.get 未执行：{msg}"), &code),
            };
            ok(format!("目标 {goal_id}：\n{}", compact_json(&v, 4000)))
        }
        "goal_create" => {
            if let Some(denied) = plan_denial("goal_create") {
                return Ok(denied);
            }
            let objective = arg(&args, "objective");
            if objective.is_empty() {
                return err("goal_create 需要 objective".to_string(), "INVALID_PARAMS");
            }
            let mut params = json!({ "objective": objective });
            if let Some(max) = arg_u64(&args, "maxGoalRounds") {
                params["maxGoalRounds"] = json!(max);
            }
            let v = match rpc("goal.create", params).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("goal.create 未执行：{msg}"), &code),
            };
            let new_id = v["id"].as_str().unwrap_or("");
            if new_id.is_empty() {
                return err(
                    "goal.create 回了成功但没有目标 id，无法确认创建结果".to_string(),
                    "GOAL_CREATE_NOT_CONFIRMED",
                );
            }
            let phase = match rpc("goal.get", json!({ "goalId": new_id })).await {
                Ok(probe) => probe["phase"].as_str().unwrap_or("").to_string(),
                Err((code, msg)) => return err(format!("创建后回读失败：{msg}"), &code),
            };
            if phase.is_empty() {
                return err(
                    format!("创建后回读不到目标 {new_id} 的 phase"),
                    "GOAL_CREATE_NOT_APPLIED",
                );
            }
            ok(format!(
                "已创建目标 {new_id}（回读 phase={phase}；objective={}）",
                v["objective"].as_str().unwrap_or("")
            ))
        }
        "goal_edit" | "goal_pause" | "goal_resume" | "goal_complete" | "goal_blocked" => {
            if let Some(denied) = plan_denial(&action) {
                return Ok(denied);
            }
            if goal_id.is_empty() {
                return err(format!("{action} 需要 goalId"), "INVALID_PARAMS");
            }
            let method = format!("goal.{}", action.trim_start_matches("goal_"));
            let mut params = json!({ "goalId": goal_id.clone() });
            if action == "goal_edit" {
                let objective = arg(&args, "objective");
                if objective.is_empty() {
                    return err("goal_edit 需要 objective".to_string(), "INVALID_PARAMS");
                }
                params["objective"] = json!(objective);
            }
            if action == "goal_blocked" {
                let reason = arg(&args, "reason");
                if reason.is_empty() {
                    return err("goal_blocked 需要 reason".to_string(), "INVALID_PARAMS");
                }
                params["reason"] = json!(reason);
            }
            if let Some(rev) = arg_u64(&args, "expectedRevision") {
                params["expectedRevision"] = json!(rev);
            }
            let v = match rpc(&method, params).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("{method} 未执行：{msg}"), &code),
            };
            // 回读：phase 必须落到期望值。
            let expected = match action.as_str() {
                "goal_pause" => "paused",
                "goal_resume" => "active",
                "goal_complete" => "complete",
                "goal_blocked" => "blocked",
                _ => "",
            };
            if expected.is_empty() {
                return ok(format!("{method} 已执行：\n{}", compact_json(&v, 3000)));
            }
            let phase = match rpc("goal.get", json!({ "goalId": goal_id.clone() })).await {
                Ok(probe) => probe["phase"].as_str().unwrap_or("").to_string(),
                Err((code, msg)) => return err(format!("{method} 后回读失败：{msg}"), &code),
            };
            if phase != expected {
                return err(
                    format!("{method} 未生效：期望 phase={expected}，回读 phase={phase}"),
                    "GOAL_STATE_NOT_APPLIED",
                );
            }
            ok(format!(
                "{method} 已生效：目标 {goal_id} phase={phase}（回读一致）"
            ))
        }
        other => err(
            format!(
                "workbench_schedule 不支持 action={other}；支持：{}",
                SCHEDULE_TOOL_ACTIONS.join("|")
            ),
            "UNSUPPORTED_ACTION",
        ),
    }
}

// ---------------------------------------------------------------------------
// W-5 workbench_registry：插件 / MCP / 工具注册表
// ---------------------------------------------------------------------------

pub const REGISTRY_TOOL_ACTIONS: &[&str] = &[
    "plugin_list",
    "plugin_enable",
    "plugin_disable",
    "plugin_reload",
    "mcp_list",
    "mcp_tools",
    "mcp_probe",
    "mcp_enable",
    "mcp_disable",
    "tool_catalog",
    "tool_patch_get",
    "tool_enable",
    "tool_disable",
];

/// 读插件装配状态（`plugins.status`，真实运行面，不是能力目录）。
async fn plugin_status_payload() -> std::result::Result<Value, (String, String)> {
    let v = rpc("plugins.status", json!({})).await?;
    if let Some((code, msg)) = gateway_failure(&v) {
        return Err((code, msg));
    }
    Ok(v)
}

fn plugin_execution_note(status: &Value) -> String {
    let enabled = status["execution"]["enabled"].as_bool().unwrap_or(false);
    if enabled {
        return "插件执行入口：已启用。".to_string();
    }
    format!(
        "插件执行入口：**未启用**（{}）——启停只改注册表与槽位装配，不等于插件真被调用。",
        status["execution"]["status"]
            .as_str()
            .unwrap_or("not_enabled")
    )
}

pub fn workbench_registry_tool() -> Box<dyn crate::mcp::registry::ToolExecutor> {
    let run: crate::tools::builtin::ToolFn =
        std::sync::Arc::new(|args: &HashMap<String, String>| {
            let args = args.clone();
            Box::pin(async move { run_registry_tool(args).await })
        });
    crate::tools::builtin::make_local_tool(
        "workbench_registry",
        "注册表控制面：动作 action=plugin_list|plugin_enable|plugin_disable|plugin_reload|\
         mcp_list|mcp_tools|mcp_probe|mcp_enable|mcp_disable|tool_catalog|tool_patch_get|\
         tool_enable|tool_disable。\
         插件启停改的是注册表与槽位装配；当前 `plugins.status.execution.enabled` 可能为 false，\
         工具会原样告知，不会把「注册表改了」说成「插件能跑了」。\
         MCP 启停会真停/收敛进程：enable 只保证下一轮握手生效（runtimeEffect=next_turn），\
         这是后端如实口径，工具照抄。\
         工具启停写 tools patch，appliesTo=next_turn（不影响正在执行的轮次）。",
        json!({
            "type": "object",
            "properties": {
                "action": {"type": "string", "enum": REGISTRY_TOOL_ACTIONS, "description": "要做的注册表动作"},
                "name": {"type": "string", "description": "plugin_*/mcp_* 必填：插件或 MCP 服务器名；tool_enable/disable 必填：工具名"},
                "cachedOnly": {"type": "boolean", "description": "mcp_tools 可选，默认 true：只读缓存不触发网络探测"},
                "limit": {"type": "integer", "description": "tool_catalog 可选：只显示前 N 条"}
            },
            "required": ["action"]
        }),
        run,
    )
}

async fn run_registry_tool(args: HashMap<String, String>) -> Result<ToolResult> {
    use crate::tools::builtin::{err, ok};

    let action = action_of(&args);
    if action.is_empty() {
        return err(
            format!(
                "workbench_registry 需要 action（{}）",
                REGISTRY_TOOL_ACTIONS.join("|")
            ),
            "INVALID_PARAMS",
        );
    }
    let name = arg(&args, "name");

    match action.as_str() {
        "plugin_list" => {
            let v = match plugin_status_payload().await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("plugins.status 未执行：{msg}"), &code),
            };
            let manifests = v["manifests"].as_array().cloned().unwrap_or_default();
            let mut out = format!("插件 {} 个：", manifests.len());
            for m in &manifests {
                out.push_str(&format!(
                    "\n- {} | 版本={} | 装配={} | 启用={}",
                    m["name"].as_str().unwrap_or("?"),
                    m["version"].as_str().unwrap_or("?"),
                    m["assembled"].as_bool().unwrap_or(false),
                    m["enabled"]
                        .as_bool()
                        .map(|b| b.to_string())
                        .unwrap_or_else(|| "未知".to_string())
                ));
            }
            out.push('\n');
            out.push_str(&plugin_execution_note(&v));
            out.push_str(&format!(
                "\n槽位 {} 个，装配错误 {} 个，停用 {} 个。",
                v["slots"].as_array().map(|a| a.len()).unwrap_or(0),
                v["report"]["errors"].as_u64().unwrap_or(0),
                v["summary"]["disabled_plugins"]
                    .as_u64()
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "未知".to_string())
            ));
            ok(out)
        }
        "plugin_enable" | "plugin_disable" => {
            if let Some(denied) = plan_denial(&action) {
                return Ok(denied);
            }
            if name.is_empty() {
                return err(format!("{action} 需要 name"), "INVALID_PARAMS");
            }
            let enabled = action == "plugin_enable";
            let v = match rpc(
                "plugins.setEnabled",
                json!({ "name": name.clone(), "enabled": enabled }),
            )
            .await
            {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("plugins.setEnabled 未执行：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("plugins.setEnabled 未执行：{msg}"), &code);
            }
            // 回读：manifest.enabled 必须真的等于目标值。
            let status = match plugin_status_payload().await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("启停后回读失败：{msg}"), &code),
            };
            let manifests = status["manifests"].as_array().cloned().unwrap_or_default();
            let Some(m) = manifests.iter().find(|m| {
                m["name"]
                    .as_str()
                    .map(|n| n == name.as_str())
                    .unwrap_or(false)
            }) else {
                return err(
                    format!("启停未确认：plugins.status 回读不到插件 {name}"),
                    "PLUGIN_STATE_NOT_APPLIED",
                );
            };
            let actual = m["enabled"].as_bool();
            if actual != Some(enabled) {
                return err(
                    format!("启停未生效：目标 enabled={enabled}，回读 enabled={actual:?}"),
                    "PLUGIN_STATE_NOT_APPLIED",
                );
            }
            ok(format!(
                "插件 {name} 已{}（回读 enabled={enabled}）。\n{}",
                if enabled { "启用" } else { "停用" },
                plugin_execution_note(&status)
            ))
        }
        "plugin_reload" => {
            if let Some(denied) = plan_denial("plugin_reload") {
                return Ok(denied);
            }
            if name.is_empty() {
                return err("plugin_reload 需要 name".to_string(), "INVALID_PARAMS");
            }
            let v = match rpc("plugins.reload", json!({ "name": name.clone() })).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("plugins.reload 未执行：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("plugins.reload 未执行：{msg}"), &code);
            }
            let status = match plugin_status_payload().await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("重载后回读失败：{msg}"), &code),
            };
            let exists = status["manifests"]
                .as_array()
                .map(|a| {
                    a.iter().any(|m| {
                        m["name"]
                            .as_str()
                            .map(|n| n == name.as_str())
                            .unwrap_or(false)
                    })
                })
                .unwrap_or(false);
            ok(format!(
                "已请求重载插件 {name}（回读装配表{}）。\n\
                 诚实边界：RPC 不回版本差异，我无法证明重载真的换了代码，只能证明它仍在装配表里。\n{}",
                if exists { "仍包含该插件" } else { "已不含该插件" },
                plugin_execution_note(&status)
            ))
        }
        "mcp_list" => {
            let v = match rpc("mcp.servers.list", json!({})).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("mcp.servers.list 未执行：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("mcp.servers.list 未执行：{msg}"), &code);
            }
            let servers = v["servers"].as_array().cloned().unwrap_or_default();
            let mut out = format!("MCP 服务器 {} 台：", servers.len());
            for s in &servers {
                out.push_str(&format!(
                    "\n- {} | 启用={} | 命令={} | DSN 必需={} 已配={}",
                    s["name"].as_str().unwrap_or("?"),
                    s["enabled"].as_bool().unwrap_or(false),
                    s["command"].as_str().unwrap_or(""),
                    s["dsnRequired"].as_bool().unwrap_or(false),
                    s["dsnConfigured"].as_bool().unwrap_or(false)
                ));
            }
            ok(out)
        }
        "mcp_tools" => {
            let cached_only = arg_bool(&args, "cachedOnly").unwrap_or(true);
            let v = match rpc("mcp.tools.list", json!({ "cachedOnly": cached_only })).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("mcp.tools.list 未执行：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("mcp.tools.list 未执行：{msg}"), &code);
            }
            ok(format!(
                "MCP 工具清单（cachedOnly={cached_only}）：\n{}",
                compact_json(&v, 6000)
            ))
        }
        "mcp_probe" => {
            if let Some(denied) = plan_denial("mcp_probe") {
                return Ok(denied);
            }
            if name.is_empty() {
                return err(
                    "mcp_probe 需要 name（探测单台服务器；该方法按 name 精确定位）".to_string(),
                    "INVALID_PARAMS",
                );
            }
            let v = match rpc("mcp.servers.probe", json!({ "name": name.clone() })).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("mcp.servers.probe 未执行：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("mcp.servers.probe 未执行：{msg}"), &code);
            }
            ok(format!("MCP 探测结果：\n{}", compact_json(&v, 6000)))
        }
        "mcp_enable" | "mcp_disable" => {
            if let Some(denied) = plan_denial(&action) {
                return Ok(denied);
            }
            if name.is_empty() {
                return err(format!("{action} 需要 name"), "INVALID_PARAMS");
            }
            let enabled = action == "mcp_enable";
            let v = match rpc(
                "mcp.servers.setEnabled",
                json!({ "name": name.clone(), "enabled": enabled }),
            )
            .await
            {
                Ok(v) => v,
                Err((code, msg)) => {
                    return err(format!("mcp.servers.setEnabled 未执行：{msg}"), &code)
                }
            };
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("mcp.servers.setEnabled 未执行：{msg}"), &code);
            }
            // 回读静态配置：enabled 必须等于目标值。
            let probe = match rpc("mcp.servers.list", json!({})).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("启停后回读失败：{msg}"), &code),
            };
            let row = find_by_key(&probe, "name", "servers", &name);
            let actual = row.and_then(|r| r["enabled"].as_bool());
            if actual != Some(enabled) {
                return err(
                    format!("MCP 启停未生效：目标 enabled={enabled}，回读 enabled={actual:?}"),
                    "MCP_STATE_NOT_APPLIED",
                );
            }
            let effect = v["runtimeEffect"].as_str().unwrap_or("未给出");
            let effect_note = match effect {
                "next_turn" => "下一轮握手才生效（本轮不会替你连）",
                "stopped_now" => "运行体已在本次调用中真正收掉",
                "no_persistent_session" => "本来就没有常驻会话，无需收进程",
                other => other,
            };
            ok(format!(
                "MCP 服务器 {name} 已{}（回读 enabled={enabled}）；runtimeEffect={effect} → {effect_note}",
                if enabled { "启用" } else { "停用" }
            ))
        }
        "tool_catalog" => {
            let v = match rpc("tools.catalog", json!({})).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("tools.catalog 未执行：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("tools.catalog 未执行：{msg}"), &code);
            }
            let items = v["items"].as_array().cloned().unwrap_or_default();
            let limit = arg_u64(&args, "limit").unwrap_or(DEFAULT_LIST_LIMIT) as usize;
            let mut out = format!(
                "工具 {} 个（显示前 {}）：",
                items.len(),
                limit.min(items.len())
            );
            for t in items.iter().take(limit) {
                out.push_str(&format!(
                    "\n- {} | 启用={} | 来源={}",
                    t["name"].as_str().unwrap_or("?"),
                    t["enabled"].as_bool().unwrap_or(true),
                    t["source"].as_str().unwrap_or("builtin")
                ));
            }
            ok(out)
        }
        "tool_patch_get" => {
            let v = match rpc("tools.patch.get", json!({})).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("tools.patch.get 未执行：{msg}"), &code),
            };
            ok(format!(
                "工具面补丁（appliesTo={}）：\n{}",
                v["appliesTo"].as_str().unwrap_or("next_turn"),
                compact_json(&v, 4000)
            ))
        }
        "tool_enable" | "tool_disable" => {
            if let Some(denied) = plan_denial(&action) {
                return Ok(denied);
            }
            if name.is_empty() {
                return err(format!("{action} 需要 name（工具名）"), "INVALID_PARAMS");
            }
            // 先读当前 disabled 列表，再增删这一项，最后整体写回（不覆盖其他项）。
            let current = match rpc("tools.patch.get", json!({})).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("读工具面补丁失败：{msg}"), &code),
            };
            let mut disabled: Vec<String> = current["disabled"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let is_disabled = disabled.iter().any(|n| n == &name);
            let want_disabled = action == "tool_disable";
            if want_disabled && !is_disabled {
                disabled.push(name.clone());
            } else if !want_disabled {
                disabled.retain(|n| n != &name);
            }
            let v = match rpc("tools.patch.set", json!({ "disabled": disabled })).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("tools.patch.set 未执行：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("tools.patch.set 未执行：{msg}"), &code);
            }
            // 回读：补丁里该工具的状态必须与目标一致。
            let probe = match rpc("tools.patch.get", json!({})).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("写入后回读失败：{msg}"), &code),
            };
            let now_disabled = probe["disabled"]
                .as_array()
                .map(|a| a.iter().any(|x| x.as_str() == Some(name.as_str())))
                .unwrap_or(false);
            if now_disabled != want_disabled {
                return err(
                    format!("工具启停未生效：目标 disabled={want_disabled}，回读 disabled={now_disabled}"),
                    "TOOL_PATCH_NOT_APPLIED",
                );
            }
            let inactive = probe["inactive"]
                .as_array()
                .map(|a| a.iter().any(|x| x.as_str() == Some(name.as_str())))
                .unwrap_or(false);
            let mut receipt = format!(
                "工具 {name} 已{}（回读 disabled={now_disabled}）。生效范围：appliesTo={}；本轮正在执行的回合不受影响。",
                if want_disabled { "禁用" } else { "启用" },
                probe["appliesTo"].as_str().unwrap_or("next_turn")
            );
            if inactive {
                receipt.push_str(
                    "\n注意：该名字当前匹配不到任何已注册工具（inactive），补丁不会对实际工具面产生作用。",
                );
            }
            ok(receipt)
        }
        other => err(
            format!(
                "workbench_registry 不支持 action={other}；支持：{}",
                REGISTRY_TOOL_ACTIONS.join("|")
            ),
            "UNSUPPORTED_ACTION",
        ),
    }
}

// ---------------------------------------------------------------------------
// W-6 workbench_govern：审批 / 权限矩阵 / 台账 / 模式拒绝
// ---------------------------------------------------------------------------

pub const GOVERN_TOOL_ACTIONS: &[&str] = &[
    "approval_policy",
    "approvals_pending",
    "permission_matrix",
    "ledger_list",
    "ledger_resolve",
    "harness_status",
    "mode_denies",
];

pub fn workbench_govern_tool() -> Box<dyn crate::mcp::registry::ToolExecutor> {
    let run: crate::tools::builtin::ToolFn =
        std::sync::Arc::new(|args: &HashMap<String, String>| {
            let args = args.clone();
            Box::pin(async move { run_govern_tool(args).await })
        });
    crate::tools::builtin::make_local_tool(
        "workbench_govern",
        "治理控制面：动作 action=approval_policy|approvals_pending|permission_matrix|\
         ledger_list|ledger_resolve|harness_status|mode_denies。\
         approval_policy 可带 tool/args 让审批策略**实际评估**一次（返回 allow/ask/deny 与命中规则），\
         是只读判断，不会挂审批。\
         approvals_pending 只列出挂起审批，裁决仍归人。\
         ledger_list/ledger_resolve 是工具执行台账的核验与收尾；resolve 必须给 resolution 与 reason。\
         mode_denies 返回当前模式禁用了哪些工具（Plan 模式下 terminal/computer_use 等会被拒）。",
        json!({
            "type": "object",
            "properties": {
                "action": {"type": "string", "enum": GOVERN_TOOL_ACTIONS, "description": "要做的治理动作"},
                "tool": {"type": "string", "description": "approval_policy 可选：要评估的工具名"},
                "args": {"type": "string", "description": "approval_policy 可选：工具参数 JSON 字符串"},
                "unattended": {"type": "boolean", "description": "approval_policy 可选：是否按无人值守评估"},
                "workspace": {"type": "string", "description": "approval_policy 可选：工作区路径（判断跨领地）"},
                "idemKey": {"type": "string", "description": "ledger_resolve 必填：幂等键"},
                "resolution": {"type": "string", "enum": ["verified_completed", "verified_not_started", "abandoned"], "description": "ledger_resolve 必填"},
                "reason": {"type": "string", "description": "ledger_resolve 必填：核验理由"},
                "limit": {"type": "integer", "description": "ledger_list 可选：条数上限"}
            },
            "required": ["action"]
        }),
        run,
    )
}

async fn run_govern_tool(args: HashMap<String, String>) -> Result<ToolResult> {
    use crate::tools::builtin::{err, ok};

    let action = action_of(&args);
    if action.is_empty() {
        return err(
            format!(
                "workbench_govern 需要 action（{}）",
                GOVERN_TOOL_ACTIONS.join("|")
            ),
            "INVALID_PARAMS",
        );
    }

    match action.as_str() {
        "approval_policy" => {
            let mut params = json!({});
            let tool = arg(&args, "tool");
            if !tool.is_empty() {
                params["tool"] = json!(tool);
            }
            if let Some(v) = json_arg(&args, "args") {
                params["args"] = v;
            }
            if let Some(u) = arg_bool(&args, "unattended") {
                params["unattended"] = json!(u);
            }
            let workspace = arg(&args, "workspace");
            if !workspace.is_empty() {
                params["workspace"] = json!(workspace);
            }
            let v = match rpc("guard.approval.policy", params).await {
                Ok(v) => v,
                Err((code, msg)) => {
                    return err(format!("guard.approval.policy 未执行：{msg}"), &code)
                }
            };
            ok(format!(
                "审批策略（只读评估，不挂审批）：\n{}",
                compact_json(&v, 5000)
            ))
        }
        "approvals_pending" => {
            let pending = crate::guard::approval_registry::global_registry().pending_snapshots();
            if pending.is_empty() {
                return ok("当前没有挂起的审批。".to_string());
            }
            let mut out = format!("挂起审批 {} 条：", pending.len());
            for p in &pending {
                out.push_str(&format!(
                    "\n- id={} | 工具={} | 风险={:?} | 会话={} | 可裁决={}",
                    p.id,
                    p.tool,
                    p.risk,
                    p.session.as_deref().unwrap_or("未标注"),
                    p.interactive
                ));
            }
            out.push_str("\n裁决只能由人来做；工具不提供批准动作。");
            ok(out)
        }
        "permission_matrix" => {
            let v = match rpc("guard.permission_matrix.status", json!({})).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("permission_matrix 未执行：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("permission_matrix 未执行：{msg}"), &code);
            }
            ok(format!("权限矩阵：\n{}", compact_json(&v, 5000)))
        }
        "ledger_list" => {
            let mut params = json!({});
            if let Some(l) = arg_u64(&args, "limit") {
                params["limit"] = json!(l);
            }
            let v = match rpc("tools.ledger.list", params).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("tools.ledger.list 未执行：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("tools.ledger.list 未执行：{msg}"), &code);
            }
            ok(format!("工具执行台账：\n{}", compact_json(&v, 6000)))
        }
        "ledger_resolve" => {
            if let Some(denied) = plan_denial("ledger_resolve") {
                return Ok(denied);
            }
            let idem = arg(&args, "idemKey");
            let resolution = arg(&args, "resolution");
            let reason = arg(&args, "reason");
            if idem.is_empty() || resolution.is_empty() || reason.is_empty() {
                return err(
                    "ledger_resolve 需要 idemKey + resolution + reason".to_string(),
                    "INVALID_PARAMS",
                );
            }
            if !matches!(
                resolution.as_str(),
                "verified_completed" | "verified_not_started" | "abandoned"
            ) {
                return err(
                    format!(
                        "resolution='{resolution}' 非法；只允许 verified_completed|verified_not_started|abandoned"
                    ),
                    "INVALID_PARAMS",
                );
            }
            let v = match rpc(
                "tools.ledger.resolve",
                json!({ "idem_key": idem.clone(), "resolution": resolution.clone(), "reason": reason }),
            )
            .await
            {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("tools.ledger.resolve 未执行：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("tools.ledger.resolve 未执行：{msg}"), &code);
            }
            // 回读：核验后该幂等键不应再留在 `state=unknown` 集合里。
            let probe = match rpc("tools.ledger.list", json!({ "state": "unknown" })).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("核验后回读失败：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&probe) {
                return err(format!("核验后回读失败：{msg}"), &code);
            }
            let still_unknown = probe["items"]
                .as_array()
                .map(|a| {
                    a.iter().any(|i| {
                        i["idem_key"]
                            .as_str()
                            .or_else(|| i["idemKey"].as_str())
                            .map(|k| k == idem.as_str())
                            .unwrap_or(false)
                    })
                })
                .unwrap_or(false);
            if still_unknown {
                return err(
                    format!("核验未生效：{idem} 仍留在 state=unknown 集合里"),
                    "LEDGER_RESOLVE_NOT_APPLIED",
                );
            }
            ok(format!(
                "已核验台账 {idem} → {resolution}（回读：该键已不在 unknown 集合）"
            ))
        }
        "harness_status" => {
            let v = match rpc("harness.ledger.status", json!({})).await {
                Ok(v) => v,
                Err((code, msg)) => {
                    return err(format!("harness.ledger.status 未执行：{msg}"), &code)
                }
            };
            if let Some((code, msg)) = gateway_failure(&v) {
                return err(format!("harness.ledger.status 未执行：{msg}"), &code);
            }
            ok(format!("运行台账状态：\n{}", compact_json(&v, 5000)))
        }
        "mode_denies" => {
            let mode = crate::mode::runtime_mode();
            let catalog = match rpc("tools.catalog", json!({})).await {
                Ok(v) => v,
                Err((code, msg)) => return err(format!("读工具目录失败：{msg}"), &code),
            };
            if let Some((code, msg)) = gateway_failure(&catalog) {
                return err(format!("读工具目录失败：{msg}"), &code);
            }
            let names: Vec<String> = catalog["items"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|t| t["name"].as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let denied: Vec<&String> = names
                .iter()
                .filter(|n| crate::mode::mode_denies_tool(mode, n.as_str()))
                .collect();
            let mut out = format!(
                "当前模式：{:?}；工具 {} 个，被模式拒绝 {} 个。",
                mode,
                names.len(),
                denied.len()
            );
            for n in denied {
                out.push_str(&format!("\n- 拒绝：{n}"));
            }
            if out.ends_with("0 个。") {
                out.push_str("\n没有任何工具被当前模式拒绝。");
            }
            out.push_str("\n这是执行侧的真实判据（mode::mode_denies_tool），不是记忆。");
            ok(out)
        }
        other => err(
            format!(
                "workbench_govern 不支持 action={other}；支持：{}",
                GOVERN_TOOL_ACTIONS.join("|")
            ),
            "UNSUPPORTED_ACTION",
        ),
    }
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 工作台查询的默认条数与上限。
const DEFAULT_QUERY_LIMIT: u64 = 20;
const MAX_QUERY_LIMIT: u64 = 200;
const DEFAULT_LIST_LIMIT: u64 = 200;
