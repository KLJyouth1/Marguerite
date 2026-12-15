//! 两层助理 + 会话分支/恢复/回放的网关接线层。
//!
//! 这里**只做**「入参解析 → 调既有库函数 → 兑成线上形状」：
//! - 助理作用域 / 简报 / 钉住与偏好：`crate::assistant::{scope, brief, profile}`
//! - 会话分支 / 恢复 / 回放：`crate::session::fork`
//!
//! 失败一律给机器可判定的 `code`（前端据此分支），绝不返回空结果冒充成功。

use std::path::PathBuf;

use serde_json::{json, Value};

use crate::assistant::brief::{self, PinnedItem};
use crate::assistant::proactive::{self, NewItem};
use crate::assistant::profile::UserProfile;
use crate::assistant::scope::{self, AssistantScope};
use crate::gateway::methods::GatewayContext;
use crate::persistence::config::Config;
use crate::persistence::session::SessionManager;
use crate::session::fork::{self, SessionError};

/// `assistant.scope.get`：`{scope, workspace, since}`（缺失/损坏状态文件回落 `global`）。
pub fn scope_get(_ctx: &GatewayContext, _params: &Value) -> Value {
    scope::load_state().as_rpc_value()
}

/// `assistant.scope.set`：入参 `{scope, workspace?}`，成功返回与 `scope.get` 同形状。
///
/// `project` 缺 workspace 是硬约束拒绝（`ASSISTANT_SCOPE_NO_WORKSPACE`），
/// 不静默降级成 `global` —— 那会让用户在「项目模式」里看到全局答案却毫无提示。
pub fn scope_set(_ctx: &GatewayContext, params: &Value) -> Value {
    let kind = params
        .get("scope")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let workspace = params
        .get("workspace")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty());

    let target = match kind {
        "global" => AssistantScope::Global,
        "project" => match workspace {
            Some(path) => AssistantScope::Project {
                workspace: PathBuf::from(path),
            },
            None => {
                return json!({
                    "success": false,
                    "code": "ASSISTANT_SCOPE_NO_WORKSPACE",
                    "message": "切到 project 作用域必须带 workspace（例如 D:\\proj\\demo）",
                })
            }
        },
        other => {
            return json!({
                "success": false,
                "code": "ASSISTANT_SCOPE_INVALID",
                "message": format!("scope='{other}' 非法；合法值 global|project"),
            })
        }
    };

    match scope::save_scope(&target) {
        Ok(state) => state.as_rpc_value(),
        Err(message) => json!({
            "success": false,
            "code": "ASSISTANT_SCOPE_SAVE_FAILED",
            "message": format!("保存作用域失败: {message}"),
        }),
    }
}

/// `assistant.brief.get`：入参 `{query?, max_chars?}`，按**当前**作用域合成结构化简报。
pub fn brief_get(_ctx: &GatewayContext, params: &Value) -> Value {
    let query = params.get("query").and_then(Value::as_str).unwrap_or("");
    let max_chars = params
        .get("max_chars")
        .and_then(Value::as_u64)
        .map(|chars| chars as usize);
    let state = scope::load_state();
    brief::build_brief(&state.scope(), query, max_chars)
}

/// `assistant.prefs.list`：`{pinned:[{text,source,at}], preferences:[{key,value,confidence,evidence}]}`
pub fn prefs_list(_ctx: &GatewayContext, _params: &Value) -> Value {
    json!({
        "pinned": brief::load_pins(),
        "preferences": UserProfile::load().to_preferences(),
    })
}

/// `assistant.prefs.pin`：钉住一条用户偏好；空文本拒绝（`ASSISTANT_PIN_EMPTY`）。
///
/// 返回的 `pinned` 是**落盘后的真实列表**（`save_pins` 按 text 去重），不是本次入参的臆测。
pub fn prefs_pin(_ctx: &GatewayContext, params: &Value) -> Value {
    let text = params
        .get("text")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if text.is_empty() {
        return json!({
            "success": false,
            "code": "ASSISTANT_PIN_EMPTY",
            "message": "pin 的 text 不能为空",
        });
    }
    let mut items: Vec<PinnedItem> = brief::load_pins();
    items.push(PinnedItem {
        text: text.to_string(),
        source: "user".to_string(),
        at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
    });
    if let Err(message) = brief::save_pins(&items) {
        return json!({
            "success": false,
            "code": "ASSISTANT_PIN_SAVE_FAILED",
            "message": format!("保存钉住条目失败: {message}"),
        });
    }
    json!({ "success": true, "pinned": brief::load_pins() })
}

/// `assistant.prefs.unpin`：按 text 精确移除一条钉住条目，返回落盘后的列表。
pub fn prefs_unpin(_ctx: &GatewayContext, params: &Value) -> Value {
    let text = params
        .get("text")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let remaining: Vec<PinnedItem> = brief::load_pins()
        .into_iter()
        .filter(|item| item.text != text)
        .collect();
    if let Err(message) = brief::save_pins(&remaining) {
        return json!({
            "success": false,
            "code": "ASSISTANT_PIN_SAVE_FAILED",
            "message": format!("保存钉住条目失败: {message}"),
        });
    }
    json!({ "success": true, "pinned": brief::load_pins() })
}

/// `assistant.facts.delete`：让用户**真的忘掉**一条写回事实（R-02 可撤销性最后一环）。
///
/// 入参 `{ "id": "fact:<记录 id>" }`（也接受裸数字 / 纯数字串，便于脚本调用）。
/// `id` 的形状由 `assistant.brief.get` 的 `facts[].id` 决定 —— 前端只回传它拿到的字符串，
/// 不需要自己拼。
///
/// **只删本引擎写回层的事实**（`cross_project_facts.jsonl`）。外部 AI 工具写的
/// Markdown 记忆不在本应用的写权限内：删别人的文件是越权，所以那里既不发 id
/// 也不提供删除入口 —— 前端不会显示按钮，直接调用会在这里被明确拒绝。
///
/// 幂等：同一个 id 删两次，第二次返回 `deleted: false` 而不是报错。
pub fn facts_delete(_ctx: &GatewayContext, params: &Value) -> Value {
    let raw = params
        .get("id")
        .or_else(|| params.get("factId"))
        .or_else(|| params.get("memoryId"));
    // 接受 `fact:12` / `"12"` / 数字 12 三种写法（前端用第一种，脚本常用后两种）。
    let parsed = match raw {
        Some(Value::Number(n)) => n.as_u64(),
        Some(Value::String(s)) => s
            .trim()
            .strip_prefix("fact:")
            .unwrap_or(s.trim())
            .parse::<u64>()
            .ok(),
        _ => None,
    };
    let Some(id) = parsed else {
        return json!({
            "success": false,
            "code": "ASSISTANT_FACT_ID_INVALID",
            "message": "facts.delete 需要 id（形如 \"fact:12\"）",
        });
    };
    match crate::memory::writeback::forget_fact(id) {
        Ok(deleted) => json!({
            "success": true,
            "deleted": deleted,
            "id": format!("fact:{id}"),
        }),
        Err(message) => json!({
            "success": false,
            "code": "ASSISTANT_FACT_DELETE_FAILED",
            "message": format!("删除事实失败: {message}"),
        }),
    }
}

// ───────────────────────── 本地主动关注（Linger 借鉴） ─────────────────────────
//
// 这一组 RPC 只读写 `assistant_proactive.json`，不新增页面、不主动弹窗。
// 决策与送达分离：`decide` 只回答“现在该不该说”，`settle` 才记“真的送达”。

/// `assistant.proactive.status`：策略、计数、规则、线索与落盘路径。
pub fn proactive_status(_ctx: &GatewayContext, _params: &Value) -> Value {
    proactive::status_value(proactive::now_ms())
}

/// `assistant.proactive.inbox`：入参 `{state?}`（new/deferred/delivered/silent/expired/all）。
pub fn proactive_inbox(_ctx: &GatewayContext, params: &Value) -> Value {
    let filter = params.get("state").and_then(Value::as_str);
    proactive::inbox_value(&proactive::load_state(), filter)
}

/// `assistant.proactive.enqueue`：把一条有出处的事件放进本地收件箱。
///
/// 入参：`{source, kind, title, summary?, facts?, next_step?, occurred_at_ms?,
/// due_at_ms?, dedupe_key?}`。时间既接受毫秒数，也接受 RFC3339 字符串。
pub fn proactive_enqueue(_ctx: &GatewayContext, params: &Value) -> Value {
    let facts = params
        .get("facts")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let occurred = match parse_time_ms(params.get("occurred_at_ms")) {
        Ok(v) => v,
        Err(message) => return rpc_error("PROACTIVE_TIME_INVALID", &message),
    };
    let due = match parse_time_ms(params.get("due_at_ms")) {
        Ok(v) => v,
        Err(message) => return rpc_error("PROACTIVE_TIME_INVALID", &message),
    };
    let req = NewItem {
        source: params
            .get("source")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        kind: params
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        title: params
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        summary: params
            .get("summary")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        facts,
        next_step: params
            .get("next_step")
            .and_then(Value::as_str)
            .map(str::to_string),
        occurred_at_ms: occurred,
        due_at_ms: due,
        dedupe_key: params
            .get("dedupe_key")
            .and_then(Value::as_str)
            .map(str::to_string),
    };
    match proactive::enqueue(req) {
        Ok((item, created)) => json!({
            "success": true,
            "created": created,
            "item": item,
        }),
        Err(message) => rpc_error("PROACTIVE_ENQUEUE_REJECTED", &message),
    }
}

/// `assistant.proactive.decide`：入参 `{id, now_ms?}`，只判断不落账。
pub fn proactive_decide(_ctx: &GatewayContext, params: &Value) -> Value {
    let id = match required_id(params) {
        Ok(id) => id,
        Err(value) => return value,
    };
    let now = params
        .get("now_ms")
        .and_then(Value::as_i64)
        .unwrap_or_else(proactive::now_ms);
    match proactive::decide_item(&id, now) {
        Ok(decision) => json!({"success": true, "decision": decision}),
        Err(message) => rpc_error("PROACTIVE_ITEM_NOT_FOUND", &message),
    }
}

/// `assistant.proactive.settle`：入参 `{id, delivered, defer_minutes?}`，投递后落账。
pub fn proactive_settle(_ctx: &GatewayContext, params: &Value) -> Value {
    let id = match required_id(params) {
        Ok(id) => id,
        Err(value) => return value,
    };
    let delivered = match params.get("delivered") {
        Some(Value::Bool(v)) => *v,
        None => false,
        Some(_) => return rpc_error("PROACTIVE_DELIVERED_INVALID", "delivered 必须是布尔值"),
    };
    let defer = params.get("defer_minutes").and_then(Value::as_i64);
    let now = params
        .get("now_ms")
        .and_then(Value::as_i64)
        .unwrap_or_else(proactive::now_ms);
    match proactive::settle(&id, delivered, defer, now) {
        Ok(item) => json!({"success": true, "item": item}),
        Err(message) => rpc_error("PROACTIVE_ITEM_NOT_FOUND", &message),
    }
}

/// `assistant.proactive.reply`：入参 `{id, reply}`，把“以后直接说 / 太晚了 / 别提醒”学成规则。
pub fn proactive_reply(_ctx: &GatewayContext, params: &Value) -> Value {
    let id = match required_id(params) {
        Ok(id) => id,
        Err(value) => return value,
    };
    let reply = params
        .get("reply")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    if reply.is_empty() {
        return rpc_error("PROACTIVE_REPLY_EMPTY", "reply 不能为空");
    }
    match proactive::learn_from_reply(&id, reply, proactive::now_ms()) {
        Ok(Some(learning)) => json!({"success": true, "learning": learning}),
        Ok(None) => json!({
            "success": true,
            "learning": Value::Null,
            "note": "这句话不是“怎么提醒我”的信号，未写入任何线索",
        }),
        Err(message) => rpc_error("PROACTIVE_ITEM_NOT_FOUND", &message),
    }
}

/// `assistant.proactive.review`：每日复盘（规则合并 + 计数，不做模型总结）。
pub fn proactive_review(_ctx: &GatewayContext, _params: &Value) -> Value {
    let mut value = proactive::review(proactive::now_ms());
    if let Some(obj) = value.as_object_mut() {
        obj.insert("success".to_string(), Value::Bool(true));
    }
    value
}

/// `assistant.proactive.policy.set`：只更新显式给出的字段，非法值拒绝。
pub fn proactive_policy_set(_ctx: &GatewayContext, params: &Value) -> Value {
    match proactive::update_policy(params) {
        Ok(policy) => json!({"success": true, "policy": policy}),
        Err(message) => rpc_error("PROACTIVE_POLICY_INVALID", &message),
    }
}

fn required_id(params: &Value) -> Result<String, Value> {
    params
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| {
            rpc_error(
                "PROACTIVE_ID_REQUIRED",
                "需要 id（assistant.proactive.inbox 返回的 item.id）",
            )
        })
}

fn rpc_error(code: &str, message: &str) -> Value {
    json!({"success": false, "code": code, "message": message})
}

/// 时间参数：毫秒数或 RFC3339；`null`/缺省 = `None`。
fn parse_time_ms(value: Option<&Value>) -> Result<Option<i64>, String> {
    match value {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => n
            .as_i64()
            .map(Some)
            .ok_or_else(|| "时间戳必须是整数毫秒".to_string()),
        Some(Value::String(s)) => {
            let raw = s.trim();
            if raw.is_empty() {
                return Ok(None);
            }
            if let Ok(ms) = raw.parse::<i64>() {
                return Ok(Some(ms));
            }
            chrono::DateTime::parse_from_rfc3339(raw)
                .map(|dt| Some(dt.timestamp_millis()))
                .map_err(|e| format!("时间既不是毫秒数也不是 RFC3339: {e}"))
        }
        Some(_) => Err("时间必须是毫秒数或 RFC3339 字符串".to_string()),
    }
}

/// `sessions.fork`：入参 `{key, forkPoint?, title?}`，父会话只读、子会话返回新 key。
pub fn sessions_fork(_ctx: &GatewayContext, params: &Value) -> Value {
    let mut manager = match open_manager() {
        Ok(manager) => manager,
        Err(err) => return err,
    };
    let key = session_key(params);
    let point = match fork_point(params) {
        Ok(point) => point,
        Err(err) => return err,
    };
    let title = params
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty());
    match fork::fork_session(&mut manager, &key, point, title) {
        Ok(result) => serde_json::to_value(&result).unwrap_or_else(|err| {
            json!({
                "success": false,
                "code": "INTERNAL_ERROR",
                "message": format!("序列化分支结果失败: {err}"),
            })
        }),
        Err(err) => session_error_value(&err),
    }
}

/// `sessions.forkThroughTurn`：入参 `{key, throughTurnId, title?}`
/// （兼容 `turnId` 别名），按某一轮的末端分支，返回 `forkMode=through_turn` +
/// `throughTurnId`（前端 `validatedForkChildKey` 会逐字校验这两个字段）。
pub fn sessions_fork_through_turn(_ctx: &GatewayContext, params: &Value) -> Value {
    let mut manager = match open_manager() {
        Ok(manager) => manager,
        Err(err) => return err,
    };
    let key = session_key(params);
    // ⚠️ 两边的命名不同名：前端 `forkTransition.ts` 发的是 `throughTurnId`，
    // 契约文档写的是 `turnId` —— 两个都收，绝不因别名缺失而降级成全量分支。
    let turn_id = params
        .get("throughTurnId")
        .or_else(|| params.get("turnId"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let title = params
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty());
    match fork::fork_through_turn(&mut manager, &key, turn_id, title) {
        Ok(result) => serde_json::to_value(&result).unwrap_or_else(|err| {
            json!({
                "success": false,
                "code": "INTERNAL_ERROR",
                "message": format!("序列化分支结果失败: {err}"),
            })
        }),
        Err(err) => session_error_value(&err),
    }
}

/// `sessions.resume`：入参 `{key, checkpoint?}`，恢复可继续状态（含消息帧与压缩交接）。
pub fn sessions_resume(_ctx: &GatewayContext, params: &Value) -> Value {
    let manager = match open_manager() {
        Ok(manager) => manager,
        Err(err) => return err,
    };
    let key = session_key(params);
    let checkpoint = params
        .get("checkpoint")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty());
    match fork::resume_session(&manager, &key, checkpoint) {
        Ok(result) => serde_json::to_value(&result).unwrap_or_else(|err| {
            json!({
                "success": false,
                "code": "INTERNAL_ERROR",
                "message": format!("序列化恢复结果失败: {err}"),
            })
        }),
        Err(err) => session_error_value(&err),
    }
}

/// `sessions.replay`：入参 `{key}`，只读、按落库行序返回消息帧。
pub fn sessions_replay(_ctx: &GatewayContext, params: &Value) -> Value {
    let manager = match open_manager() {
        Ok(manager) => manager,
        Err(err) => return err,
    };
    let key = session_key(params);
    match fork::replay_session(&manager, &key) {
        Ok(result) => serde_json::to_value(&result).unwrap_or_else(|err| {
            json!({
                "success": false,
                "code": "INTERNAL_ERROR",
                "message": format!("序列化回放结果失败: {err}"),
            })
        }),
        Err(err) => session_error_value(&err),
    }
}

/// 打开 `sessions.db`（与 `sessions.list` 同一路径口径）；失败即 `SESSION_STORE_ERROR`。
fn open_manager() -> Result<SessionManager, Value> {
    let db_path = Config::config_dir().join("sessions.db");
    let mut manager = SessionManager::new(&db_path);
    manager.init().map_err(|err| {
        json!({
            "success": false,
            "code": "SESSION_STORE_ERROR",
            "message": format!("会话存储初始化失败: {err}"),
        })
    })?;
    Ok(manager)
}

fn session_key(params: &Value) -> String {
    params
        .get("key")
        .or_else(|| params.get("sessionKey"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default()
        .to_string()
}

/// `forkPoint`：缺省 = 全量分支；出现但不是正整数 → `FORK_POINT_INVALID`
/// （不能静默当成「没传」而全量分支，那会把用户的意图解码成另一件事）。
fn fork_point(params: &Value) -> Result<Option<usize>, Value> {
    match params.get("forkPoint") {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value.as_u64().map(|n| Some(n as usize)).ok_or_else(|| {
            json!({
                "success": false,
                "code": "FORK_POINT_INVALID",
                "message": "forkPoint 必须是正整数（= 要复制进子会话的消息条数）",
            })
        }),
    }
}

fn session_error_value(err: &SessionError) -> Value {
    json!({
        "success": false,
        "code": err.code(),
        "message": err.to_string(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 每个用例独占配置目录：`sessions.db` / `assistant_scope.json` / `assistant_pins.json`
    /// 都落在注入的临时目录里，绝不读写真实用户的 `~/.marguerite`。
    fn isolated_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "marguerite-gateway-assistant-{tag}-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).expect("创建临时配置目录");
        Config::set_config_dir_override(dir.clone());
        dir
    }

    fn test_ctx() -> GatewayContext {
        GatewayContext {
            config: Config::default(),
            token: "t".into(),
            started_at: std::time::Instant::now(),
            bus: std::sync::Arc::new(crate::events::EventBus::default()),
        }
    }

    #[test]
    fn scope_get_defaults_to_global() {
        let dir = isolated_dir("scope-default");
        let value = scope_get(&test_ctx(), &json!({}));
        assert_eq!(value["scope"], "global", "没有状态文件时必须回落 global");
        assert_eq!(value["workspace"], Value::Null, "global 不带 workspace");
        assert!(
            !value["since"].as_str().unwrap_or("").is_empty(),
            "since 必须给出进入当前作用域的时间"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn scope_set_rejects_project_without_workspace() {
        let dir = isolated_dir("scope-no-ws");
        let value = scope_set(&test_ctx(), &json!({ "scope": "project" }));
        assert_eq!(value["success"], false);
        assert_eq!(value["code"], "ASSISTANT_SCOPE_NO_WORKSPACE");
        assert!(
            value["message"]
                .as_str()
                .unwrap_or("")
                .contains("workspace"),
            "错误信息应点明缺 workspace: {value:?}"
        );
        assert_eq!(
            scope_get(&test_ctx(), &json!({}))["scope"],
            "global",
            "被拒的切换不得留下任何状态"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn scope_set_project_persists_and_get_reflects_it() {
        let dir = isolated_dir("scope-roundtrip");
        let ws = dir.join("proj");
        std::fs::create_dir_all(&ws).expect("创建项目目录");
        let ws_text = ws.to_string_lossy().to_string();

        let set = scope_set(
            &test_ctx(),
            &json!({ "scope": "project", "workspace": ws_text }),
        );
        assert_eq!(set["scope"], "project");
        assert_eq!(
            set["workspace"],
            json!(ws_text),
            "成功回包应与 scope.get 同形状"
        );
        assert!(!set["since"].as_str().unwrap_or("").is_empty());

        let got = scope_get(&test_ctx(), &json!({}));
        assert_eq!(got["scope"], "project");
        assert_eq!(got["workspace"], json!(ws_text));

        // 切回 global：workspace 必须清空（不能留上一轮的项目路径）
        let back = scope_set(&test_ctx(), &json!({ "scope": "global" }));
        assert_eq!(back["scope"], "global");
        assert_eq!(back["workspace"], Value::Null);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn brief_get_returns_structural_brief_and_honours_max_chars() {
        let dir = isolated_dir("brief");
        let value = brief_get(&test_ctx(), &json!({ "query": "", "max_chars": 42 }));
        assert_eq!(value["scope"], "global");
        assert_eq!(value["budget"]["max_chars"], 42, "max_chars 必须生效");
        assert_eq!(value["budget"]["used"], 0, "无任何状态时用量为零");
        assert_eq!(value["truncated"], false);
        for field in ["pinned", "preferences", "facts", "open_loops"] {
            assert!(
                value[field].is_array(),
                "简报必须给出结构化分区 {field}: {value:?}"
            );
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn prefs_list_is_empty_on_fresh_state() {
        let dir = isolated_dir("prefs-empty");
        let value = prefs_list(&test_ctx(), &json!({}));
        assert_eq!(value["pinned"].as_array().map(Vec::len), Some(0));
        assert_eq!(value["preferences"].as_array().map(Vec::len), Some(0));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn pin_then_list_shows_the_pinned_item() {
        let dir = isolated_dir("pin-list");
        let ctx = test_ctx();
        let pinned = prefs_pin(&ctx, &json!({ "text": "所有文档用中文" }));
        assert_eq!(pinned["success"], true);
        let items = pinned["pinned"].as_array().cloned().unwrap_or_default();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["text"], "所有文档用中文");
        assert_eq!(items[0]["source"], "user", "钉住来源必须是 user");
        assert!(
            !items[0]["at"].as_str().unwrap_or("").is_empty(),
            "钉住时间必须落成 RFC3339: {items:?}"
        );

        let listed = prefs_list(&ctx, &json!({}));
        let listed_items = listed["pinned"].as_array().cloned().unwrap_or_default();
        assert_eq!(
            listed_items.len(),
            1,
            "pin 之后 list 必须能看到：{listed:?}"
        );
        assert_eq!(listed_items[0]["text"], "所有文档用中文");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn pin_empty_text_is_rejected() {
        let dir = isolated_dir("pin-empty");
        let ctx = test_ctx();
        for text in [json!(""), json!("   "), json!(null)] {
            let value = prefs_pin(&ctx, &json!({ "text": text }));
            assert_eq!(value["success"], false, "空文本必须被拒：{value:?}");
            assert_eq!(value["code"], "ASSISTANT_PIN_EMPTY");
        }
        assert_eq!(
            prefs_list(&ctx, &json!({}))["pinned"]
                .as_array()
                .map(Vec::len),
            Some(0),
            "被拒的 pin 不得落盘"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn pin_is_deduplicated_by_text() {
        let dir = isolated_dir("pin-dedup");
        let ctx = test_ctx();
        prefs_pin(&ctx, &json!({ "text": "不要 git commit" }));
        let again = prefs_pin(&ctx, &json!({ "text": "不要 git commit" }));
        assert_eq!(again["success"], true);
        assert_eq!(
            again["pinned"].as_array().map(Vec::len),
            Some(1),
            "同一句钉两次只能留一条"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unpin_removes_the_pinned_item() {
        let dir = isolated_dir("unpin");
        let ctx = test_ctx();
        prefs_pin(&ctx, &json!({ "text": "先读架构文档" }));
        let value = prefs_unpin(&ctx, &json!({ "text": "先读架构文档" }));
        assert_eq!(value["success"], true);
        assert_eq!(value["pinned"].as_array().map(Vec::len), Some(0));
        assert_eq!(
            prefs_list(&ctx, &json!({}))["pinned"]
                .as_array()
                .map(Vec::len),
            Some(0),
            "unpin 必须真的落盘"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn fork_unknown_key_returns_session_not_found() {
        let dir = isolated_dir("fork-missing");
        let ctx = test_ctx();
        let missing = "agent:main:webchat:missing";

        let forked = sessions_fork(&ctx, &json!({ "key": missing }));
        assert_eq!(forked["success"], false, "未知 key 不得伪成功：{forked:?}");
        assert_eq!(forked["code"], "SESSION_NOT_FOUND");
        assert_eq!(forked["key"], Value::Null, "失败时不得给出子会话 key");

        let resumed = sessions_resume(&ctx, &json!({ "key": missing }));
        assert_eq!(resumed["success"], false);
        assert_eq!(resumed["code"], "SESSION_NOT_FOUND");

        let replayed = sessions_replay(&ctx, &json!({ "key": missing }));
        assert_eq!(replayed["success"], false);
        assert_eq!(replayed["code"], "SESSION_NOT_FOUND");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn fork_point_must_be_a_positive_integer() {
        let dir = isolated_dir("fork-point-type");
        let value = sessions_fork(
            &test_ctx(),
            &json!({ "key": "agent:main:webchat:x", "forkPoint": "2" }),
        );
        assert_eq!(value["success"], false);
        assert_eq!(
            value["code"], "FORK_POINT_INVALID",
            "forkPoint 写错类型不得静默当成全量分支"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// `sessions.forkThroughTurn`：线上形状必须带 `forkMode=through_turn` +
    /// 与入参逐字相同的 `throughTurnId`（前端 `validatedForkChildKey` 据此判定），
    /// 未知 turn 必须 `TURN_NOT_FOUND` 而不是静默全量分支。
    #[test]
    fn fork_through_turn_confirms_turn_boundary_and_rejects_unknown_turn() {
        let dir = isolated_dir("fork-through-turn");
        let ctx = test_ctx();
        let parent = format!("agent:main:webchat:parent-{}", uuid::Uuid::new_v4());
        let mut manager = SessionManager::new(&dir.join("sessions.db"));
        manager.init().expect("init");
        manager
            .save_snapshot(
                &parent,
                "idle",
                &[
                    crate::types::Message::User {
                        content: "第一问".into(),
                        timestamp: chrono::Utc::now(),
                    },
                    crate::types::Message::Assistant {
                        content: "第一答".into(),
                        timestamp: chrono::Utc::now(),
                        thinking: None,
                    },
                    crate::types::Message::User {
                        content: "第二问".into(),
                        timestamp: chrono::Utc::now(),
                    },
                    crate::types::Message::Assistant {
                        content: "第二答".into(),
                        timestamp: chrono::Utc::now(),
                        thinking: None,
                    },
                ],
                0,
            )
            .expect("写入父会话");
        drop(manager);

        // 前端实际发的键名是 throughTurnId
        let forked =
            sessions_fork_through_turn(&ctx, &json!({ "key": parent, "throughTurnId": "turn-0" }));
        assert_eq!(forked["forkMode"], "through_turn", "回包形状：{forked:?}");
        assert_eq!(forked["throughTurnId"], "turn-0");
        assert_eq!(forked["forkPoint"], 2, "第一轮边界应止于第一答");
        let child = forked["key"]
            .as_str()
            .unwrap_or_else(|| panic!("必须返回子会话 key：{forked:?}"))
            .to_string();
        assert_ne!(child, parent);

        let resumed = sessions_resume(&ctx, &json!({ "key": child }));
        assert_eq!(resumed["frameCount"], 2, "分支点之后的消息不得进入新会话");
        assert_eq!(resumed["frames"][1]["text"], "第一答");

        let missing =
            sessions_fork_through_turn(&ctx, &json!({ "key": child, "throughTurnId": "turn-9" }));
        assert_eq!(
            missing["code"], "TURN_NOT_FOUND",
            "未知 turn 不得伪成功：{missing:?}"
        );
        assert_eq!(missing["key"], Value::Null);

        // 契约里的 turnId 别名同样收
        let alias = sessions_fork_through_turn(&ctx, &json!({ "key": parent, "turnId": "turn-1" }));
        assert_eq!(alias["forkMode"], "through_turn");
        assert_eq!(alias["throughTurnId"], "turn-1");
        assert_eq!(alias["forkPoint"], 4);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn fork_copies_parent_then_resume_and_replay_read_the_child() {
        let dir = isolated_dir("fork-roundtrip");
        let ctx = test_ctx();
        let parent = format!("agent:main:webchat:parent-{}", uuid::Uuid::new_v4());

        let mut manager = SessionManager::new(&dir.join("sessions.db"));
        manager.init().expect("init");
        manager
            .save_snapshot(
                &parent,
                "idle",
                &[
                    crate::types::Message::User {
                        content: "第一问".into(),
                        timestamp: chrono::Utc::now(),
                    },
                    crate::types::Message::Assistant {
                        content: "第一答".into(),
                        timestamp: chrono::Utc::now(),
                        thinking: None,
                    },
                ],
                0,
            )
            .expect("写入父会话");
        drop(manager);

        let forked = sessions_fork(
            &ctx,
            &json!({ "key": parent, "forkPoint": 1, "title": "分支标题" }),
        );
        assert_eq!(
            forked["success"],
            Value::Null,
            "成功分支不应带 success:false"
        );
        assert_eq!(forked["forkPoint"], 1);
        assert_eq!(forked["forkMode"], "prefix");
        assert_eq!(forked["title"], "分支标题");
        assert_eq!(forked["parentKey"], json!(parent));
        let child = forked["key"]
            .as_str()
            .unwrap_or_else(|| panic!("必须返回子会话 key：{forked:?}"))
            .to_string();
        assert_ne!(child, parent, "分支必须产生新会话键");

        let resumed = sessions_resume(&ctx, &json!({ "key": child }));
        assert_eq!(resumed["session"], json!(child));
        assert_eq!(resumed["checkpoint"], "latest");
        assert_eq!(resumed["frameCount"], 1);
        assert_eq!(resumed["frames"][0]["text"], "第一问");

        let replayed = sessions_replay(&ctx, &json!({ "key": child }));
        assert_eq!(replayed["readOnly"], true, "回放必须只读");
        assert_eq!(replayed["frameCount"], 1);
        assert_eq!(replayed["frames"][0]["role"], "user");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// R-02：`assistant.facts.delete` 端到端 —— 写入 → 简报可见 → 删除 → 简报不可见。
    #[test]
    fn facts_delete_removes_fact_end_to_end() {
        let dir = isolated_dir("facts-delete");
        let text = "记住：不要在提交里写 emoji";
        let outcome =
            crate::memory::writeback::remember_fact("app", text, "test", 1_700_000_000_000);
        assert!(outcome.written, "前置：事实必须写进去：{outcome:?}");
        let id = crate::memory::writeback::active_records()
            .into_iter()
            .find(|r| r.text == text)
            .expect("事实应可读回")
            .id;

        // 非法 id 必须被拒，且给出稳定错误码（前端据此本地化）。
        let bad = facts_delete(&test_ctx(), &json!({}));
        assert_eq!(bad["success"], false);
        assert_eq!(bad["code"], "ASSISTANT_FACT_ID_INVALID");

        // 正常删除：接受前端回传的 `fact:<id>` 字符串。
        let ok = facts_delete(&test_ctx(), &json!({ "id": format!("fact:{id}") }));
        assert_eq!(ok["success"], true, "{ok:?}");
        assert_eq!(ok["deleted"], true);
        assert_eq!(ok["id"], format!("fact:{id}"));

        // 幂等：再删一次是 false，不是错误。
        let again = facts_delete(&test_ctx(), &json!({ "id": format!("fact:{id}") }));
        assert_eq!(again["success"], true);
        assert_eq!(again["deleted"], false);
        assert!(
            crate::memory::writeback::active_records()
                .iter()
                .all(|r| r.id != id),
            "删除后不得仍可读回"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 主动关注 RPC 往返：开启 → 入箱 → 判断 → 送达记账 → 回复学习。
    /// 全部使用显式 `now_ms`，不依赖测试运行时的本地钟点。
    #[test]
    fn proactive_rpc_roundtrip() {
        let dir = isolated_dir("proactive-roundtrip");
        let ctx = test_ctx();
        // `deliveredToday` 按**运行当天**的本地日期统计；固定写 2026-11-21 会在
        // 第二天起稳定失败。这里只固定当天 10:00，避免依赖测试运行的钟点。
        let today = chrono::Local::now().date_naive();
        let now = today
            .and_hms_opt(10, 0, 0)
            .expect("合法钟点")
            .and_local_timezone(chrono::Local)
            .single()
            .expect("合法本地时间")
            .timestamp_millis();

        let on = proactive_policy_set(&ctx, &json!({"enabled": true}));
        assert_eq!(on["success"], true, "{on:?}");
        assert_eq!(on["policy"]["enabled"], true);

        let enq = proactive_enqueue(
            &ctx,
            &json!({
                "source": "task",
                "kind": "task_done",
                "title": "导出完成",
                "summary": "24 秒先导片已落盘",
                "facts": ["产物：deliverables/media-1116/drama/teaser.mp4"],
                "next_step": "检查首帧",
                "due_at_ms": now - 1000,
                "dedupe_key": "task:teaser:done"
            }),
        );
        assert_eq!(enq["success"], true, "{enq:?}");
        assert_eq!(enq["created"], true);
        let id = enq["item"]["id"].as_str().expect("item.id").to_string();

        // 下一次对话的简报必须能看到待关注事项（不新增页面也能“主动”提一句）。
        let brief = brief_get(&ctx, &json!({"max_chars": 500}));
        let loops = brief["open_loops"].as_array().cloned().unwrap_or_default();
        assert!(
            loops
                .iter()
                .any(|v| v.as_str().unwrap_or("").contains("导出完成")),
            "brief.open_loops 应包含刚入箱的事件：{brief:?}"
        );

        let decision = proactive_decide(&ctx, &json!({"id": id, "now_ms": now}));
        assert_eq!(decision["success"], true, "{decision:?}");
        assert_eq!(decision["decision"]["action"], "tell_now");
        assert!(decision["decision"]["message"]
            .as_str()
            .unwrap_or("")
            .contains("导出完成"));

        let settled = proactive_settle(&ctx, &json!({"id": id, "delivered": true, "now_ms": now}));
        assert_eq!(settled["success"], true, "{settled:?}");
        assert_eq!(settled["item"]["state"], "delivered");
        assert_eq!(
            proactive_status(&ctx, &json!({}))["counts"]["deliveredToday"],
            1
        );

        let learned = proactive_reply(&ctx, &json!({"id": id, "reply": "以后这类直接告诉我"}));
        assert_eq!(learned["success"], true, "{learned:?}");
        assert_eq!(learned["learning"]["signal"], "tell_now");
        assert_eq!(learned["learning"]["rule_added"], true);

        let _ = std::fs::remove_dir_all(dir);
    }

    /// 脚本调用形状：裸数字 / 纯数字串都能删（前端之外的调用方不必拼 `fact:`）。
    #[test]
    fn facts_delete_accepts_bare_numeric_id() {
        let dir = isolated_dir("facts-delete-num");
        crate::memory::writeback::remember_fact(
            "app",
            "记住：数字 id 的事实",
            "test",
            1_700_000_000_000,
        );
        let id = crate::memory::writeback::active_records()[0].id;
        for raw in [json!(id), json!(id.to_string())] {
            let out = facts_delete(&test_ctx(), &json!({ "id": raw }));
            assert_eq!(out["success"], true, "{out:?}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
