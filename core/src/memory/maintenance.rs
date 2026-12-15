//! memory.db 生命周期后台巡检（审计 CST-02 的生产接线）。
//!
//! 审计发现 [`crate::memory::curve::sweep`] / [`crate::memory::curve::enforce_capacity`]
//! 只有单测调用：`memory` 主表与 append-only 的 `memory_ledger` 在生产里没有上限，
//! `set_capacity` 写进去的容量是个没人读的数字。本模块给出唯一的低频生产入口：
//! 网关启动后延迟跑一轮，此后按固定间隔巡检；结果落 `lifecycle.capacity` /
//! `lifecycle.sweep` 台账（由 curve 两个函数各自写入）。
//!
//! **库不存在就跳过**：维护任务不得成为「凭空建出一个空记忆库」的副作用；
//! 首次建库 / 迁移 / M2 影子导入由 [`crate::memory::memstore::MemoryStore::open`] 负责。

use std::path::Path;
use std::time::Duration;

use crate::memory::memstore::{self, MaintenanceReport, MemoryStore};

/// 巡检间隔：清理是低频动作，密度高了只是白扫全表。
pub const MAINTENANCE_INTERVAL: Duration = Duration::from_secs(6 * 3600);

/// 启动后首轮延迟：避开启动高峰（迁移 / 影子导入可能正在跑）。
pub const FIRST_RUN_DELAY: Duration = Duration::from_secs(300);

/// 对指定路径的库跑一轮维护；库不存在返回 `Ok(None)`（**不创建**）。
pub fn run_once(path: &Path) -> Result<Option<MaintenanceReport>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let store = MemoryStore::open(path)?;
    let now = crate::cache::now_ms() as i64;
    let report = store.maintain(now)?;
    if report.capacity.tombstoned > 0 || report.sweep.tombstoned > 0 {
        tracing::info!(
            capacity_tombstoned = report.capacity.tombstoned,
            sweep_tombstoned = report.sweep.tombstoned,
            scanned = report.sweep.scanned,
            "memory.db 生命周期维护完成（容量闸门 + 时间闸门）"
        );
    }
    Ok(Some(report))
}

/// 网关常驻巡检任务：立即返回，任务本身不 panic、失败只告警。
pub fn spawn_periodic() {
    tokio::spawn(async move {
        tokio::time::sleep(FIRST_RUN_DELAY).await;
        loop {
            let path = memstore::default_db_path();
            match tokio::task::spawn_blocking(move || run_once(&path)).await {
                Ok(Ok(_)) => {}
                Ok(Err(e)) => tracing::warn!(err = %e, "memory.db 生命周期维护失败（本轮跳过）"),
                Err(e) => tracing::warn!(err = %e, "memory.db 维护任务异常（本轮跳过）"),
            }
            tokio::time::sleep(MAINTENANCE_INTERVAL).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 库不存在时维护直接跳过，且**不创建**文件或目录。
    #[test]
    fn run_once_skips_missing_db_without_creating_it() {
        let dir = std::env::temp_dir().join(format!("marguerite_maint_{}", uuid::Uuid::new_v4()));
        let path = dir.join("memory.db");
        assert!(run_once(&path).expect("跳过不是错误").is_none());
        assert!(!path.exists(), "维护不得凭空创建 memory.db");
        assert!(!dir.exists(), "连目录都不该创建");
    }

    /// `maintain` 真的把超出容量闸门的活跃行 tombstone 掉并落台账 ——
    /// 审计 CST-02 的核心是「两个闸门只有单测调用」，本用例锁住生产入口的行为。
    #[test]
    fn maintain_enforces_capacity_and_writes_ledger() {
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        crate::memory::tune_connection(&conn).unwrap();
        let store = MemoryStore::from_connection(conn).unwrap();
        let now = crate::cache::now_ms() as i64;
        for i in 0..3 {
            store
                .conn()
                .execute(
                    "INSERT INTO memory (kind, tier, text, created_at, last_accessed_at, access_count, strength)
                     VALUES ('session','session',?1,?2,?2,0,1.0)",
                    rusqlite::params![format!("会话片段 {i}"), now],
                )
                .unwrap();
        }
        store.set_capacity(1, now).unwrap();

        let report = store.maintain(now).unwrap();
        assert_eq!(report.capacity.max_active, 1);
        assert_eq!(
            report.capacity.tombstoned, 2,
            "3 条活跃行、容量 1 → 应淘 2 条"
        );
        let active: i64 = store
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM memory WHERE deleted_at IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(active, 1, "容量闸门后活跃行必须回到上限内");
        let ledger: i64 = store
            .conn()
            .query_row(
                "SELECT COUNT(*) FROM memory_ledger WHERE op = 'lifecycle.capacity'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(ledger > 0, "容量闸门必须留下 lifecycle.capacity 台账");
    }
}
