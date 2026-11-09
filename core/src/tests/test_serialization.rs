//! 仅 lib 测试使用：进程级单例的统一串行闸。
//!
//! 审批注册表、全局事件总线、tiered 记忆/配置覆盖会跨测试共享状态。
//! 这些测试可以并行调度，但不能并行执行临界区；生产代码与生产锁不受影响。

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex as StdMutex, OnceLock};

static PROCESS_SINGLETON_TEST_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();
static TEMP_PATH_SEQUENCE: AtomicU64 = AtomicU64::new(0);
static LAST_OWNER: OnceLock<StdMutex<Option<&'static std::panic::Location<'static>>>> =
    OnceLock::new();

fn process_lock() -> &'static tokio::sync::Mutex<()> {
    PROCESS_SINGLETON_TEST_LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

/// 发现脏状态时先复位再继续；原始断言失败仍由失败用例自身承担，不再连坐。
/// 清理结束时只补一条 offender 诊断，不把脏状态本身当作另一个失败依据。
fn audit_acquire(caller: &'static std::panic::Location<'static>) {
    let previous = *LAST_OWNER
        .get_or_init(|| StdMutex::new(None))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let pending = crate::guard::approval_registry::global_registry().pending_ids();
    let tiers = crate::memory::inject::tier_counts();
    let tier_total: usize = [tiers.0, tiers.1, tiers.2, tiers.3].iter().sum();
    if !pending.is_empty() || tier_total > 0 {
        for id in &pending {
            let _ = crate::guard::approval_registry::global_registry()
                .resolve_with(id, crate::guard::gateway::ApprovalOutcome::Denied);
        }
        crate::memory::inject::reset_after_test();
        eprintln!(
            "SINGLETON_DIRTY_ON_ACQUIRE offender={previous:?} pending={pending:?} tiers={tiers:?} action=reset"
        );
    }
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

/// 每个调用都返回独立路径：pid + 纳秒 + 进程内原子序号，绝不复用固定测试文件。
pub(crate) fn unique_temp_path(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("system clock must be after Unix epoch")
        .as_nanos();
    let sequence = TEMP_PATH_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "marguerite-test-{tag}-{}-{nanos}-{sequence}",
        std::process::id()
    ))
}

/// 单个进程环境变量的 RAII 恢复 guard；持闸测试 panic 时也恢复进入前的值。
pub(crate) struct EnvVarGuard {
    key: &'static str,
    previous: Option<OsString>,
}

impl EnvVarGuard {
    pub(crate) fn set(key: &'static str, value: impl AsRef<OsStr>) -> Self {
        let previous = std::env::var_os(key);
        std::env::set_var(key, value);
        Self { key, previous }
    }

    pub(crate) fn remove(key: &'static str) -> Self {
        let previous = std::env::var_os(key);
        std::env::remove_var(key);
        Self { key, previous }
    }
}

impl Drop for EnvVarGuard {
    fn drop(&mut self) {
        if let Some(previous) = &self.previous {
            std::env::set_var(self.key, previous);
        } else {
            std::env::remove_var(self.key);
        }
    }
}

/// 测试中的嵌套 git 只由 `current_dir` 选择仓库，不继承外层 hook 的仓库覆盖。
pub(crate) fn sanitize_git_command(command: &mut std::process::Command) {
    for key in [
        "GIT_DIR",
        "GIT_INDEX_FILE",
        "GIT_WORK_TREE",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_PREFIX",
    ] {
        command.env_remove(key);
    }
}
