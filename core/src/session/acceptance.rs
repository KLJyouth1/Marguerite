//! 会话终态：人工「接受（未验证）」的落盘（Q2）。
//!
//! 为什么单独一个模块而不是塞进 `sessions.db`：
//! 1. 它是**人工裁决**，不是会话运行状态 —— 不能与 `sessions.state` 混用，
//!    否则机器判据一刷新就会把人的决定冲掉；
//! 2. 判定必须**永不等于完成**：`accepted_unverified` 只是「人已知情并接受」，
//!    回执的 `verification.status` / `delivery.status` 一个都不改，统计里单列；
//! 3. 旧会话没有这个文件时 `load` 返回空表，前端按原样降级（不推断、不回填）。
//!
//! 落点与 `session::thinking_prefs` 同口径：`data_dir/acceptance/<session>.json`，
//! 每个会话一个文件，写入走 tmp + rename，避免半截 JSON。

use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// 唯一合法状态：接受但未验证。不提供「接受即完成」这种取值。
pub const STATUS_ACCEPTED_UNVERIFIED: &str = "accepted_unverified";

/// 一条人工接受记录（按回合键存）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AcceptanceRecord {
    /// 恒为 `accepted_unverified`；保留字段便于未来显式扩展而不改语义。
    pub status: String,
    pub session_key: String,
    /// 回合键：`<since>|<until>`（RFC3339，缺失侧为空串）。
    pub turn_key: String,
    /// 谁接受的（`gateway:session.acceptance.set` 默认值也照写，便于审计）。
    pub accepted_by: String,
    /// 接受时间（RFC3339）。
    pub accepted_at: String,
    /// 接受时仍然缺失 / 未通过的证据（原样留存，便于日后复查）。
    #[serde(default)]
    pub missing: Vec<String>,
    /// 验证档位快照（如 `fast` / `full`）；拿不到就是 None，不猜。
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Store {
    #[serde(default = "default_version")]
    version: u32,
    #[serde(default)]
    records: BTreeMap<String, AcceptanceRecord>,
}

impl Default for Store {
    fn default() -> Self {
        Self {
            version: default_version(),
            records: BTreeMap::new(),
        }
    }
}

fn default_version() -> u32 {
    1
}

/// 回合键。两侧都做同样的归一化，读与写才能对上。
pub fn turn_key(since: &str, until: &str) -> String {
    format!("{}|{}", since.trim(), until.trim())
}

/// 数据目录覆盖（测试注入用；生产恒为 None → 走 `Config::data_dir()`）。
static DIR_OVERRIDE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

fn acceptance_dir() -> PathBuf {
    if let Some(dir) = DIR_OVERRIDE.get() {
        return dir.clone();
    }
    crate::persistence::config::Config::data_dir().join("acceptance")
}

/// session key → 安全文件名（与 `thinking_prefs` 同口径）。
fn safe_key(session: &str) -> String {
    let cleaned: String = session
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned == session {
        return cleaned;
    }
    let digest = crate::context::prefix_guard::sha256_hex(session);
    format!("{}-{}", cleaned, &digest[..16])
}

fn path_for(session: &str) -> PathBuf {
    acceptance_dir().join(format!("{}.json", safe_key(session)))
}

fn read_store(session: &str) -> Store {
    let path = path_for(session);
    match std::fs::read_to_string(&path) {
        Ok(raw) => match serde_json::from_str::<Store>(&raw) {
            Ok(store) => store,
            Err(error) => {
                // 损坏只降级为「没有接受记录」——绝不影响会话本身。
                tracing::warn!(
                    "acceptance store parse failed ({}): {} —— 按无接受记录降级",
                    path.display(),
                    error
                );
                Store::default()
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Store::default(),
        Err(error) => {
            tracing::warn!(
                "acceptance store read failed ({}): {}",
                path.display(),
                error
            );
            Store::default()
        }
    }
}

fn write_store(session: &str, store: &Store) -> Result<()> {
    let dir = acceptance_dir();
    std::fs::create_dir_all(&dir).with_context(|| format!("create {}", dir.display()))?;
    let raw = serde_json::to_vec_pretty(store)?;
    let path = path_for(session);
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, &raw).with_context(|| format!("write {}", tmp.display()))?;
    std::fs::rename(&tmp, &path).with_context(|| format!("commit acceptance for {session}"))?;
    Ok(())
}

/// 读取某回合的人工接受记录；没有就是 None（旧会话按原样降级）。
pub fn get(session: &str, turn: &str) -> Option<AcceptanceRecord> {
    read_store(session).records.get(turn).cloned()
}

/// 写入 / 覆盖某回合的人工接受记录。
pub fn set(record: AcceptanceRecord) -> Result<AcceptanceRecord> {
    let mut store = read_store(&record.session_key);
    store
        .records
        .insert(record.turn_key.clone(), record.clone());
    write_store(&record.session_key, &store)?;
    Ok(record)
}

/// 撤销某回合的人工接受（接受不是单向不可逆，但撤销只回到「未验证」）。
pub fn clear(session: &str, turn: &str) -> Result<bool> {
    let mut store = read_store(session);
    let removed = store.records.remove(turn).is_some();
    if removed {
        write_store(session, &store)?;
    }
    Ok(removed)
}

/// 全量统计：只数「接受未验证」的回合。供健康页单列展示，**不计入完成率**。
///
/// 目录不存在 / 单个文件损坏都只少算不报错 —— 统计口径宁可少，不可虚。
pub fn count_all() -> usize {
    let dir = acceptance_dir();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return 0;
    };
    let mut total = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(store) = serde_json::from_str::<Store>(&raw) else {
            continue;
        };
        total += store
            .records
            .values()
            .filter(|r| r.status == STATUS_ACCEPTED_UNVERIFIED)
            .count();
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    fn isolated_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "marguerite-acceptance-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = DIR_OVERRIDE.set(dir.clone());
        dir
    }

    fn record(session: &str) -> AcceptanceRecord {
        AcceptanceRecord {
            status: STATUS_ACCEPTED_UNVERIFIED.to_string(),
            session_key: session.to_string(),
            turn_key: turn_key("2026-11-09T10:00:00+00:00", "2026-11-09T10:05:00+00:00"),
            accepted_by: "test".into(),
            accepted_at: "2026-11-09T10:06:00+00:00".into(),
            missing: vec!["verification.status=partial".into()],
            mode: Some("fast".into()),
            note: None,
        }
    }

    #[test]
    fn absent_store_degrades_to_none() {
        isolated_dir();
        assert!(get("never-written", "a|b").is_none());
    }

    #[test]
    fn set_then_get_roundtrip() {
        isolated_dir();
        let rec = record("session-a");
        set(rec.clone()).expect("set");
        assert_eq!(get("session-a", &rec.turn_key), Some(rec.clone()));
        // 另一个回合不受影响。
        assert!(get("session-a", "x|y").is_none());
    }

    #[test]
    fn clear_returns_to_unverified() {
        isolated_dir();
        let rec = record("session-b");
        set(rec.clone()).expect("set");
        assert!(clear("session-b", &rec.turn_key).expect("clear"));
        assert!(get("session-b", &rec.turn_key).is_none());
        // 再清一次不是错误，只是 false。
        assert!(!clear("session-b", &rec.turn_key).expect("clear again"));
    }
}
