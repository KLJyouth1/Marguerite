//! 仅 lib 测试使用：进程级单例的统一串行闸。
//!
//! 审批注册表、全局事件总线、tiered 记忆/配置覆盖会跨测试共享状态。
//! 这些测试可以并行调度，但不能并行执行临界区；生产代码与生产锁不受影响。

use std::sync::{Mutex as StdMutex, OnceLock};

static PROCESS_SINGLETON_TEST_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
static LAST_OWNER: OnceLock<StdMutex<Option<&'static std::panic::Location<'static>>>> =
    OnceLock::new();

fn process_lock() -> &'static tokio::sync::Mutex<()> {
    PROCESS_SINGLETON_TEST_LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

/// 进入时只读审计共享状态；发现脏状态时点名上一个持闸者与当前调用点，绝不清库。
fn audit_acquire(caller: &'static std::panic::Location<'static>) {
    let previous = *LAST_OWNER
        .get_or_init(|| StdMutex::new(None))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let pending = crate::guard::approval_registry::global_registry().pending_ids();
    let tiers = crate::memory::inject::tier_counts();
    let tier_total: usize = [tiers.0, tiers.1, tiers.2, tiers.3].iter().sum();
    if !pending.is_empty() || tier_total > 0 {
        eprintln!(
            "SINGLETON_DIRTY_ON_ACQUIRE previous={previous:?} current={caller:?} pending={pending:?} tiers={tiers:?} bus_present={}",
            crate::events::global_bus().is_some()
        );
    }
    assert!(
        pending.is_empty() && tier_total == 0,
        "进入串行闸时共享状态必须干净：previous={previous:?} current={caller:?} pending={pending:?} tiers={tiers:?}"
    );
    *LAST_OWNER
        .get_or_init(|| StdMutex::new(None))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(caller);
}

/// 异步测试持闸：锁可安全跨 `.await`，guard 仍覆盖完整测试临界区。
#[track_caller]
pub(crate) fn lock() -> impl std::future::Future<Output = tokio::sync::MutexGuard<'static, ()>> {
    let caller = std::panic::Location::caller();
    async move {
        let guard = process_lock().lock().await;
        audit_acquire(caller);
        guard
    }
}

/// 同步测试与异步测试共用同一把锁；本入口只能用于 Tokio runtime 之外。
#[track_caller]
pub(crate) fn lock_blocking() -> tokio::sync::MutexGuard<'static, ()> {
    let caller = std::panic::Location::caller();
    let guard = process_lock().blocking_lock();
    audit_acquire(caller);
    guard
}
