//! 工具副作用账本运维 RPC：`tools.ledger.list` / `tools.ledger.resolve`。
//!
//! 只做运维可见性与显式核验；不改变业务开关。DB 不可用时返回 `ok:false`，
//! 与 doctor 的 `tool_ledger` 项同源（都读 `config_dir()/tool-ledger.db`）。

use serde_json::{json, Value};

use crate::tools::reliability::{open_ledger_for_ops, LedgerFilter, LedgerResolution};

fn param_str<'a>(params: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|key| {
        params
            .get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
    })
}

/// `tools.ledger.list`：按 session/turn/state 过滤，返回不含结果原文的条目视图。
pub fn ledger_list(params: &Value) -> Value {
    let filter = LedgerFilter {
        session: param_str(params, &["session", "sessionKey", "session_key"]).map(str::to_string),
        turn: param_str(params, &["turn", "turnId", "turn_id"]).map(str::to_string),
        state: param_str(params, &["state"]).map(str::to_string),
    };
    let limit = params
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(DEFAULT_LEDGER_LIMIT)
        .clamp(MIN_LEDGER_LIMIT, MAX_LEDGER_LIMIT) as usize;
    // 参数校验先于打开 DB：非法 state 不应因本机 DB 损坏而报成 LEDGER_UNAVAILABLE。
    let invalid_state = filter
        .state
        .as_deref()
        .filter(|state| !matches!(*state, "started" | "unknown" | "completed"));
    if let Some(state) = invalid_state {
        return json!({
            "ok": false,
            "code": "LEDGER_LIST_FAILED",
            "error": format!("非法 state: {state}（只允许 started / unknown / completed）"),
            "items": [],
            "total": 0,
        });
    }
    let reliability = match open_ledger_for_ops() {
        Ok(reliability) => reliability,
        Err(error) => {
            return json!({
                "ok": false,
                "code": "LEDGER_UNAVAILABLE",
                "error": error,
                "items": [],
                "total": 0,
            })
        }
    };
    match reliability.list_ledger_entries(&filter, limit) {
        Ok(items) => {
            let total = items.len();
            json!({ "ok": true, "items": items, "total": total, "limit": limit })
        }
        Err(error) => json!({
            "ok": false,
            "code": "LEDGER_LIST_FAILED",
            "error": error,
            "items": [],
            "total": 0,
        }),
    }
}

/// `tools.ledger.resolve`：显式核验一条 Started/Unknown；`reason` 必填。
pub fn ledger_resolve(params: &Value) -> Value {
    let Some(idem_key) = param_str(params, &["idem_key", "idemKey", "key"]) else {
        return json!({
            "ok": false,
            "code": "INVALID_PARAMS",
            "error": "缺少 idem_key",
        });
    };
    let resolution = match param_str(params, &["resolution"]) {
        Some("verified_completed") => LedgerResolution::VerifiedCompleted,
        Some("verified_not_started") => LedgerResolution::VerifiedNotStarted,
        Some("abandoned") => LedgerResolution::Abandoned,
        Some(other) => {
            return json!({
                "ok": false,
                "code": "INVALID_PARAMS",
                "error": format!(
                    "非法 resolution: {other}（只允许 verified_completed / verified_not_started / abandoned）"
                ),
            })
        }
        None => {
            return json!({
                "ok": false,
                "code": "INVALID_PARAMS",
                "error": "缺少 resolution",
            })
        }
    };
    let Some(reason) = param_str(params, &["reason"]) else {
        return json!({
            "ok": false,
            "code": "INVALID_PARAMS",
            "error": "resolve 必须提供非空 reason",
        });
    };
    let reliability = match open_ledger_for_ops() {
        Ok(reliability) => reliability,
        Err(error) => {
            return json!({
                "ok": false,
                "code": "LEDGER_UNAVAILABLE",
                "error": error,
            })
        }
    };
    match reliability.resolve_ledger_entry(idem_key, resolution, reason) {
        Ok(()) => json!({
            "ok": true,
            "idem_key": idem_key,
            "resolution": resolution.as_str(),
            "reason": reason,
        }),
        Err(error) => json!({
            "ok": false,
            "code": "LEDGER_RESOLVE_FAILED",
            "error": error,
        }),
    }
}


// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 账本默认返回条数。
const DEFAULT_LEDGER_LIMIT: u64 = 100;

/// 账本列表条数上下界。
const MIN_LEDGER_LIMIT: u64 = 1;
const MAX_LEDGER_LIMIT: u64 = 500;

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_config_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "marguerite-ledger-rpc-{}-{}-{tag}",
            std::process::id(),
            crate::cache::now_ms()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("创建临时配置目录");
        dir
    }

    fn cleanup_config_dir(dir: &std::path::Path) {
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 真实 SQLite：写入 unknown → RPC list 可见 → RPC resolve 后 DB 清空。
    #[tokio::test]
    async fn list_and_resolve_round_trip_through_real_db() {
        let dir = temp_config_dir("roundtrip");
        crate::persistence::config::Config::set_config_dir_override(dir.clone());
        let path = crate::tools::reliability::ledger_db_path();
        let cfg = crate::tools::reliability::ReliabilityConfig {
            enabled: true,
            ledger_path: Some(path.clone()),
            ..Default::default()
        };
        let rel = crate::tools::reliability::ToolReliability::new(cfg);
        let scope = crate::tools::reliability::ToolExecutionScope {
            session: Some("s-rpc".to_string()),
            turn: Some("turn-rpc".to_string()),
        };
        let mut args = std::collections::HashMap::new();
        args.insert("command".to_string(), "deploy".to_string());
        let result = rel
            .execute_with_policy("shell_exec", &args, &scope, || async {
                Ok(crate::agent::tool_cycle::ToolResult::Error {
                    code: "BOOM".to_string(),
                    message: "boom".to_string(),
                })
            })
            .await
            .expect("策略执行不应返回基础设施错误");
        assert!(!result.is_success(), "失败的写必须落成 unknown");
        drop(rel);

        let listed = ledger_list(&serde_json::json!({
            "session": "s-rpc",
            "state": "unknown",
        }));
        assert_eq!(listed["ok"], Value::Bool(true), "{listed}");
        assert_eq!(listed["total"], 1, "{listed}");
        let item = &listed["items"][0];
        assert_eq!(item["tool"], "shell_exec");
        assert_eq!(item["state"], "unknown");
        assert_eq!(item["turn"], "turn-rpc");
        assert_eq!(item["attempts"], 1);
        let idem_key = item["idem_key"].as_str().expect("idem_key").to_string();

        let resolved = ledger_resolve(&serde_json::json!({
            "idem_key": idem_key,
            "resolution": "verified_not_started",
            "reason": "人工核验：命令未执行",
        }));
        assert_eq!(resolved["ok"], Value::Bool(true), "{resolved}");
        assert_eq!(resolved["resolution"], "verified_not_started");

        let after = crate::tools::reliability::probe_ledger_db(&path).expect("探针可读");
        assert_eq!(after.unknown, 0, "resolve 后不得残留 unknown: {after:?}");
        let remaining = ledger_list(&serde_json::json!({"state": "unknown"}));
        assert_eq!(remaining["total"], 0, "{remaining}");
        cleanup_config_dir(&dir);
    }

    #[test]
    fn list_rejects_bad_state_before_touching_db() {
        // 状态非法时由 list_ledger_entries 拒绝；这里验证 RPC 把错误转成 ok:false。
        let value = ledger_list(&json!({"state": "bogus"}));
        assert_eq!(value["ok"], Value::Bool(false));
        assert_eq!(value["code"], "LEDGER_LIST_FAILED");
    }

    #[test]
    fn resolve_requires_key_resolution_and_reason() {
        assert_eq!(ledger_resolve(&json!({}))["code"], "INVALID_PARAMS");
        assert_eq!(
            ledger_resolve(&json!({"idem_key": "k", "resolution": "bogus", "reason": "r"}))["code"],
            "INVALID_PARAMS"
        );
        assert_eq!(
            ledger_resolve(&json!({"idem_key": "k", "resolution": "abandoned"}))["code"],
            "INVALID_PARAMS"
        );
    }
}
