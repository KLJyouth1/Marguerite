//! 信任校准 RPC（M2-C5）：grant / revoke / revoke_all / list。
//!
//! 封装 `guard::trust` 全局信任存储，供 WebUI 设置界面查看与撤销信任。

use serde_json::{json, Value};

use crate::events::product;
use crate::guard::trust::{self, TrustLevel};

const TRUST_PERSIST_FAILED: &str = "TRUST_PERSIST_FAILED";

fn open_existing_persistent_store(path: &std::path::Path) -> Result<rusqlite::Connection, String> {
    rusqlite::Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|error| format!("打开信任库失败：{error}"))
}

/// `TrustStore::persist` 是 upsert，不承担删除语义；撤销必须显式删除对应行。
fn delete_persistent_entry(id: &str) -> Result<(), String> {
    let path = trust::sqlite_path();
    if !path.exists() {
        return Ok(());
    }
    let connection = open_existing_persistent_store(&path)?;
    connection
        .execute(
            "DELETE FROM trust_entries WHERE id = ?1",
            rusqlite::params![id],
        )
        .map(|_| ())
        .map_err(|error| format!("删除持久化信任条目失败：{error}"))
}

fn clear_persistent_entries() -> Result<(), String> {
    let path = trust::sqlite_path();
    if !path.exists() {
        return Ok(());
    }
    let connection = open_existing_persistent_store(&path)?;
    connection
        .execute("DELETE FROM trust_entries", [])
        .map(|_| ())
        .map_err(|error| format!("清空持久化信任条目失败：{error}"))
}

/// `trust.list`：列出全部信任条目（设置界面查看）
pub fn trust_list() -> Value {
    let g = trust::global().lock().unwrap_or_else(|e| e.into_inner());
    let entries: Vec<Value> = g.list().iter().map(|e| trust::trust_view(e)).collect();
    json!({ "entries": entries, "total": entries.len() })
}

/// `trust.grant`：授予信任
///
/// params:
/// - `level`: `"low"|"medium"|"high"`
/// - `tool`: `"<tool>|*"`
/// - `mode?`: 限定模式（缺省 = 全局）
/// - `session`: 授予会话（Medium 会话信任据此生效）
/// - `args?`: 参数级绑定 —— 给了就只对**这次参数形态**免确认（存指纹，不存原文）
/// - `ttl_sec?`: 有效期秒数，到期自动失效（0 无意义，直接拒绝）
pub fn trust_grant(params: &Value) -> Value {
    let level = match params
        .get("level")
        .and_then(Value::as_str)
        .and_then(TrustLevel::from_key)
    {
        Some(l) => l,
        None => return json!({ "error": "level 必须是 low/medium/high" }),
    };
    let tool = params.get("tool").and_then(Value::as_str).unwrap_or("");
    if tool.is_empty() {
        return json!({ "error": "tool 不可为空" });
    }
    let mode = params
        .get("mode")
        .and_then(Value::as_str)
        .map(|s| s.to_string());
    let session = params
        .get("session")
        .and_then(Value::as_str)
        .unwrap_or("default");
    let args_fp = params
        .get("args")
        .filter(|v| !v.is_null())
        .map(trust::args_fingerprint);
    let ttl_sec = match params.get("ttl_sec") {
        None | Some(Value::Null) => None,
        Some(v) => match v.as_u64() {
            Some(0) => return json!({ "error": "ttl_sec 必须大于 0（0 等于立即失效）" }),
            Some(n) => Some(n),
            None => return json!({ "error": "ttl_sec 必须是正整数秒" }),
        },
    };
    let mut g = trust::global().lock().unwrap_or_else(|e| e.into_inner());
    let id = g.grant_scoped(level, tool, mode, session, args_fp, ttl_sec);
    // Low/High 立即落盘（Medium 仅内存）。失败时先撤回内存授权，
    // 并尽力清掉可能已写入的本条记录，绝不把半套状态当成功广播。
    if level.persists() {
        if let Err(error) = g.persist() {
            let memory_rolled_back = g.revoke(&id);
            let rollback_error = delete_persistent_entry(&id).err();
            return json!({
                "code": TRUST_PERSIST_FAILED,
                "error": format!("信任授予落盘失败：{error}"),
                "id": id,
                "memory_rolled_back": memory_rolled_back,
                "rollback_error": rollback_error,
            });
        }
    }
    // M3-D1 产品事件：信任档位变更（switch trust level）
    product::emit(
        product::TRUST_CHANGED,
        session,
        json!({ "action": "grant", "id": id, "level": level.as_str(), "tool": tool }),
    );
    let entry = g
        .list()
        .iter()
        .find(|e| e.id == id)
        .map(|e| trust::trust_view(e));
    json!({ "id": id, "entry": entry })
}

/// `trust.revoke`：撤销指定信任
/// params: { id: "tr_1" }
pub fn trust_revoke(params: &Value) -> Value {
    let id = params.get("id").and_then(Value::as_str).unwrap_or("");
    if id.is_empty() {
        return json!({ "error": "id 不可为空" });
    }
    let mut g = trust::global().lock().unwrap_or_else(|e| e.into_inner());
    let persists = g
        .list()
        .into_iter()
        .find(|entry| entry.id == id)
        .map(|entry| entry.level.persists())
        .unwrap_or(false);
    // 先删除持久化行，再改内存：磁盘失败时授权保持原状并显式报错，
    // 不会出现「界面说撤销了，重启却又恢复信任」。
    if persists {
        if let Err(error) = delete_persistent_entry(id) {
            return json!({
                "code": TRUST_PERSIST_FAILED,
                "error": error,
                "id": id,
                "removed": false,
            });
        }
    }
    let removed = g.revoke(id);
    product::emit(
        product::TRUST_CHANGED,
        "default",
        json!({ "action": "revoke", "id": id, "removed": removed }),
    );
    json!({ "removed": removed })
}

/// `trust.revoke_all`：一键撤销全部信任
pub fn trust_revoke_all() -> Value {
    let mut g = trust::global().lock().unwrap_or_else(|e| e.into_inner());
    if let Err(error) = clear_persistent_entries() {
        return json!({
            "code": TRUST_PERSIST_FAILED,
            "error": error,
            "removed": 0,
        });
    }
    let n = g.revoke_all();
    product::emit(
        product::TRUST_CHANGED,
        "default",
        json!({ "action": "revoke_all", "removed": n }),
    );
    json!({ "removed": n })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::test_serialization::{lock_blocking, unique_temp_path, EnvVarGuard};

    fn isolated_store(
        tag: &str,
    ) -> (
        tokio::sync::MutexGuard<'static, ()>,
        std::path::PathBuf,
        EnvVarGuard,
    ) {
        let guard = lock_blocking();
        let dir = unique_temp_path(tag);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("trust.db");
        let env = EnvVarGuard::set("MARGUERITE_TRUST_DB", db.as_os_str());
        trust::global()
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .revoke_all();
        (guard, dir, env)
    }

    fn cleanup(dir: &std::path::Path) {
        trust::global()
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .revoke_all();
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn revoke_deletes_the_persistent_row_before_reporting_success() {
        let (_guard, dir, _env) = isolated_store("gateway-trust-revoke");
        let granted = trust_grant(&json!({
            "level": "high",
            "tool": "shell_exec",
            "session": "s1",
        }));
        assert!(granted.get("error").is_none(), "{granted}");
        let id = granted["id"].as_str().unwrap().to_string();

        let revoked = trust_revoke(&json!({ "id": id }));
        assert_eq!(revoked["removed"], true, "{revoked}");
        let connection = rusqlite::Connection::open(dir.join("trust.db")).unwrap();
        let remaining: i64 = connection
            .query_row("SELECT COUNT(*) FROM trust_entries", [], |row| row.get(0))
            .unwrap();
        assert_eq!(remaining, 0);
        drop(connection);
        let mut restored = trust::TrustStore::new();
        restored.restore().unwrap();
        assert!(restored.is_empty(), "撤销后的信任不得随重启恢复");
        cleanup(&dir);
    }

    #[test]
    fn revoke_all_clears_persistent_and_session_entries() {
        let (_guard, dir, _env) = isolated_store("gateway-trust-revoke-all");
        let persistent = trust_grant(&json!({
            "level": "low",
            "tool": "write_file",
            "session": "s1",
        }));
        assert!(persistent.get("error").is_none(), "{persistent}");
        let session = trust_grant(&json!({
            "level": "medium",
            "tool": "read_file",
            "session": "s1",
        }));
        assert!(session.get("error").is_none(), "{session}");

        let revoked = trust_revoke_all();
        assert_eq!(revoked["removed"], 2, "{revoked}");
        let connection = rusqlite::Connection::open(dir.join("trust.db")).unwrap();
        let remaining: i64 = connection
            .query_row("SELECT COUNT(*) FROM trust_entries", [], |row| row.get(0))
            .unwrap();
        assert_eq!(remaining, 0);
        drop(connection);
        assert_eq!(trust_list()["total"], 0);
        cleanup(&dir);
    }

    #[test]
    fn grant_persist_failure_is_an_error_and_rolls_back_memory() {
        let (_guard, dir, _env) = isolated_store("gateway-trust-grant-failure");
        let _invalid_db = EnvVarGuard::set("MARGUERITE_TRUST_DB", dir.as_os_str());
        let granted = trust_grant(&json!({
            "level": "high",
            "tool": "shell_exec",
            "session": "s1",
        }));
        assert_eq!(granted["code"], TRUST_PERSIST_FAILED, "{granted}");
        assert_eq!(granted["memory_rolled_back"], true, "{granted}");
        assert_eq!(trust_list()["total"], 0, "失败的授权不得留在内存生效");
        cleanup(&dir);
    }
}
