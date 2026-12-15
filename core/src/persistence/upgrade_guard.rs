//! 升级前一致性备份与失败关闭的写闸门。

use rusqlite::OptionalExtension;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
#[cfg(not(test))]
use std::sync::atomic::AtomicU8;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

pub const PREFLIGHT_FAILED: &str = "UPGRADE_PREFLIGHT_FAILED";
pub const READ_ONLY: &str = "UPGRADE_GUARD_READ_ONLY";
const MANIFEST_VERSION: u32 = 2;
const BACKUP_SCHEMA_VERSION: u32 = 2;
const COLD_BACKUP_REASON: &str =
    "冷备不是 SQLite Online Backup API；外部持续写入会导致预检失败关闭";
const READY: u8 = 0;
const BLOCKED: u8 = 1;
#[cfg(not(test))]
const UNVERIFIED: u8 = 2;
static BACKUP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[cfg(not(test))]
static PROCESS_MODE: AtomicU8 = AtomicU8::new(UNVERIFIED);
#[cfg(test)]
thread_local! {
    static TEST_MODE: std::cell::Cell<u8> = const { std::cell::Cell::new(READY) };
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuardMode {
    Ready,
    ReadOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum RepairStep {
    L1,
    L2,
    L3,
}

impl std::fmt::Display for RepairStep {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepairStatus {
    #[default]
    NotAttempted,
    Skipped,
    AttemptedFailed,
    AttemptedSucceeded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PreflightStage {
    Collect,
    Fingerprint,
    ColdBackup,
    VerifyBackup,
    SqliteCheck,
    SourceValidation,
    RepairL1,
    RepairL2,
    RepairL3,
    ReusedBackup,
    Complete,
}

#[derive(Debug, Clone, Serialize)]
pub struct PreflightProgress {
    pub stage: PreflightStage,
    pub completed_files: usize,
    pub total_files: usize,
    pub completed_bytes: u64,
    pub total_bytes: u64,
    pub elapsed_ms: u64,
}

pub type ProgressCallback<'a> = &'a mut dyn FnMut(PreflightProgress);

fn emit_progress(
    callback: &mut Option<ProgressCallback<'_>>,
    stage: PreflightStage,
    completed_files: usize,
    total_files: usize,
    completed_bytes: u64,
    total_bytes: u64,
    started: std::time::Instant,
) {
    if let Some(callback) = callback.as_deref_mut() {
        callback(PreflightProgress {
            stage,
            completed_files,
            total_files,
            completed_bytes,
            total_bytes,
            elapsed_ms: started.elapsed().as_millis() as u64,
        });
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepairOutcome {
    pub attempted: Vec<RepairStep>,
    pub succeeded_step: Option<RepairStep>,
    pub rows_before: u64,
    pub rows_after: u64,
    pub verified: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecoveryInfo {
    pub backup_dir: Option<PathBuf>,
    pub manifest_path: Option<PathBuf>,
    pub backup_complete: bool,
    pub backup_verified: bool,
    /// 源文件本身是否通过校验（与「备份副本与源字节一致」是两件事）。
    ///
    /// `backup_verified` 只说明副本逐字节等于当时的源；源本身可能是坏 JSON，
    /// 此时副本虽然是「已验证」，但还原它只会回到同一页。页面文案必须据此
    /// 区分「可用于恢复」与「与损坏原件一致、恢复无帮助」。
    pub source_valid: bool,
    pub repair: Option<RepairOutcome>,
    pub repair_status: RepairStatus,
    pub repair_reason: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RepairClass {
    NonSqlite,
    Sqlite,
    SkipRepair,
}

#[derive(Debug)]
pub struct GuardError {
    code: &'static str,
    message: String,
    recovery: Box<RecoveryInfo>,
    repair_class: RepairClass,
    /// 是否属于「另一个进程正在写数据目录」导致的瞬时失败。
    ///
    /// 这类失败不是数据损坏：文件在预检期间被并发创建/删除，重扫即可。
    /// 调用方（GUI）据此走「可重试的占用提示」，而不是只读恢复页。
    contended: bool,
    /// 该失败是不是「活进程用字节区间锁占着文件」。
    ///
    /// 原生错误码 33（ERROR_LOCK_VIOLATION）：open 成功、read 第 1 个字节就失败。
    /// 处置**不是**把整类文件从快照里摘掉，而是跳过这一个文件、在 manifest 里
    /// 显式记成「备份不完整」（`backup_complete=false`），由调用方提示用户。
    locked: bool,
}

impl GuardError {
    fn preflight(message: impl Into<String>) -> Self {
        Self::with_class(message, RepairClass::NonSqlite)
    }

    fn sqlite(message: impl Into<String>) -> Self {
        Self::with_class(message, RepairClass::Sqlite)
    }

    fn skipped(message: impl Into<String>) -> Self {
        Self::with_class(message, RepairClass::SkipRepair)
    }

    fn with_class(message: impl Into<String>, repair_class: RepairClass) -> Self {
        Self {
            code: PREFLIGHT_FAILED,
            message: message.into(),
            recovery: Box::new(RecoveryInfo::default()),
            repair_class,
            contended: false,
            locked: false,
        }
    }

    /// 「活进程用字节锁占着文件」：原生 os error 33。
    fn locked(message: impl Into<String>) -> Self {
        Self {
            code: PREFLIGHT_FAILED,
            message: message.into(),
            recovery: Box::new(RecoveryInfo::default()),
            repair_class: RepairClass::SkipRepair,
            contended: false,
            locked: true,
        }
    }

    /// 原生 os error 33（ERROR_LOCK_VIOLATION）判定。
    fn is_file_lock_violation(error: &std::io::Error) -> bool {
        error.raw_os_error() == Some(33)
    }

    /// 「另一个进程正在写数据目录」：文件在预检期间消失/变化，重扫即可。
    ///
    /// 与损坏类错误共用 `PREFLIGHT_FAILED` 码，靠 `is_contended()` 分流；
    /// 不进入自动修复，也不被视为「数据坏了」。
    fn contended(message: impl Into<String>) -> Self {
        Self {
            code: PREFLIGHT_FAILED,
            message: message.into(),
            recovery: Box::new(RecoveryInfo::default()),
            repair_class: RepairClass::SkipRepair,
            contended: true,
            locked: false,
        }
    }

    pub fn is_contended(&self) -> bool {
        self.contended
    }

    /// 活进程字节锁（os error 33）；处置是跳过单个文件并标记备份不完整。
    pub fn is_lock_violation(&self) -> bool {
        self.locked
    }

    pub fn code(&self) -> &'static str {
        self.code
    }

    pub fn recovery(&self) -> &RecoveryInfo {
        &self.recovery
    }
}

impl std::fmt::Display for GuardError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for GuardError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceRoot {
    pub name: String,
    pub path: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreflightPaths {
    pub sources: Vec<SourceRoot>,
    pub backup_root: PathBuf,
}

impl PreflightPaths {
    pub fn new(config_dir: PathBuf, data_dir: PathBuf, backup_root: PathBuf) -> Self {
        Self {
            sources: vec![
                SourceRoot {
                    name: "config".into(),
                    path: config_dir,
                },
                SourceRoot {
                    name: "data".into(),
                    path: data_dir,
                },
            ],
            backup_root,
        }
    }

    pub fn with_source(mut self, name: impl Into<String>, path: PathBuf) -> Self {
        self.sources.push(SourceRoot {
            name: name.into(),
            path,
        });
        self
    }
}

#[derive(Debug, Default)]
pub struct PreflightReport {
    pub backup_dir: PathBuf,
    pub manifest_path: PathBuf,
    pub file_count: usize,
    pub repair: Option<RepairOutcome>,
    /// 本次启动顺带执行的保留策略读数（未清理任何东西时也是 Some(全 0)）。
    pub pruned: Option<PruneReport>,
    /// 因活进程字节锁（os error 33）被跳过的文件；非空即表示这次备份不完整。
    pub skipped_locked: Vec<String>,
}

pub struct WritePermit;

fn raw_mode() -> u8 {
    #[cfg(not(test))]
    {
        PROCESS_MODE.load(Ordering::Acquire)
    }
    #[cfg(test)]
    {
        TEST_MODE.with(|mode| mode.get())
    }
}

fn set_raw_mode(value: u8) {
    #[cfg(not(test))]
    {
        PROCESS_MODE.store(value, Ordering::Release);
    }
    #[cfg(test)]
    {
        TEST_MODE.with(|mode| mode.set(value));
    }
}

pub fn mode() -> GuardMode {
    if raw_mode() == READY {
        GuardMode::Ready
    } else {
        GuardMode::ReadOnly
    }
}

pub fn write_permit() -> Result<WritePermit, GuardError> {
    if mode() == GuardMode::Ready {
        Ok(WritePermit)
    } else {
        Err(GuardError {
            code: READ_ONLY,
            message: "升级预检未通过，进程只读；migrate/seed/save 写句柄拒绝发放".into(),
            recovery: Box::new(RecoveryInfo::default()),
            repair_class: RepairClass::NonSqlite,
            contended: false,
            locked: false,
        })
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Manifest {
    version: u32,
    created_at_ms: i64,
    #[serde(default)]
    engine_version: String,
    #[serde(default)]
    backup_schema_version: u32,
    files: Vec<ManifestEntry>,
    #[serde(default)]
    excluded: Vec<ExcludedGroup>,
    #[serde(default)]
    backup_complete: bool,
    #[serde(default)]
    backup_verified: bool,
    #[serde(default)]
    repair_attempted: bool,
    #[serde(default)]
    repair_step: Option<RepairStep>,
    #[serde(default)]
    repair_rows_before: Option<u64>,
    #[serde(default)]
    repair_rows_after: Option<u64>,
    #[serde(default)]
    repair_verified: bool,
    #[serde(default)]
    repair_status: RepairStatus,
    #[serde(default)]
    repair_reason: Option<String>,
    #[serde(default)]
    reason: Option<String>,
    /// 因活进程字节锁（os error 33）被跳过的文件清单。
    ///
    /// 与 `backup_complete=false` 配对：单看布尔值只知道「不完整」，这里给出「少了谁」。
    #[serde(default)]
    locked_skipped: Vec<String>,
    #[serde(default)]
    source_state_sha256: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct ExcludedGroup {
    rule: String,
    reason: String,
    file_count: usize,
    bytes: u64,
    examples: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct ManifestEntry {
    root: String,
    relative: String,
    kind: String,
    source_size: u64,
    source_sha256: String,
    backup_size: u64,
    backup_sha256: String,
}

#[derive(Debug)]
struct CollectedFile {
    root: String,
    source: PathBuf,
    relative: PathBuf,
    size: u64,
}

#[derive(Debug, Default)]
struct CollectedSources {
    files: Vec<CollectedFile>,
    excluded: Vec<ExcludedGroup>,
}

impl CollectedSources {
    fn total_bytes(&self) -> u64 {
        self.files.iter().map(|file| file.size).sum()
    }

    fn exclude(&mut self, rule: &str, reason: &str, relative: String, bytes: u64) {
        if let Some(group) = self.excluded.iter_mut().find(|group| group.rule == rule) {
            group.file_count += 1;
            group.bytes += bytes;
            if group.examples.len() < 8 {
                group.examples.push(relative);
            }
            return;
        }
        self.excluded.push(ExcludedGroup {
            rule: rule.into(),
            reason: reason.into(),
            file_count: 1,
            bytes,
            examples: vec![relative],
        });
    }
}

fn absolute(path: &Path) -> Result<PathBuf, GuardError> {
    if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        Ok(std::env::current_dir()
            .map_err(|e| GuardError::preflight(format!("解析当前目录失败: {e}")))?
            .join(path))
    }
}

fn valid_root_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

fn exclusion_rule(root: &str, relative: &Path) -> Option<(&'static str, &'static str)> {
    let normalized = relative.to_string_lossy().replace('\\', "/");
    let lower = normalized.to_ascii_lowercase();
    let parts: Vec<&str> = lower.split('/').collect();
    let has = |name: &str| parts.contains(&name);
    if has(".sandbox-upgrade-snapshot") {
        return Some(("sandbox-upgrade-snapshot", "升级沙箱快照可由原库重新生成"));
    }
    if has("webui") {
        return Some(("webui-artifacts", "WebUI 构建产物可由源码重新构建"));
    }
    if has("node_modules") || has("__pycache__") || has("pycache") || has("target") {
        return Some(("dependency-artifacts", "依赖、编译缓存和中间产物可重建"));
    }
    if has("logs") || has("log") || lower.ends_with(".log") {
        return Some(("logs", "运行日志不属于不可再生数据"));
    }
    if has("cache") || has("caches") || has(".cache") || has("tmp") || has("temp") {
        return Some(("cache-temporary", "缓存和临时产物可重建"));
    }
    if root == "data" && parts.first() == Some(&"python") {
        return Some(("python-runtime", "Python 运行时与第三方包可重新部署"));
    }
    if root == "data" && parts.first() == Some(&"resources") && parts.get(1) == Some(&"pyengine") {
        return Some(("pyengine-runtime", "打包侧车运行时可重新部署"));
    }
    if lower.ends_with(".pyc") || lower.ends_with(".pyo") || lower.ends_with(".tmp") {
        return Some(("transient-files", "解释器缓存和临时文件可重建"));
    }
    // 运行时 PID / 锁文件由活进程持有（例如网关正在跑时 `state/gateway.pid.lock`）。
    // 它们不是不可再生数据，纳入快照只会让预检在“另一个实例还活着”时误报读取失败。
    if lower.ends_with(".pid") || lower.ends_with(".pid.lock") {
        return Some((
            "runtime-lock",
            "运行时 PID/锁文件是瞬时状态，不属于不可再生数据",
        ));
    }
    // 实测（2026-11-15，网关在跑时）：`state/gateway.pid.lock` 可以 open，但读到第 1 个
    // 字节就返回 ERROR_LOCK_VIOLATION（原生 os error 33）——活进程用字节区间锁占着它。
    // 同类还有 `.config.toml.lock`、`*.jsonl.lock`、`session.lock` 等互斥锁。
    // 依赖锁文件（Cargo.lock / poetry.lock …）是有语义的数据，必须留在快照里。
    let file_name = parts.last().copied().unwrap_or("");
    if file_name.ends_with(".lock") && !is_dependency_lockfile(file_name) {
        return Some((
            "runtime-lock",
            "运行时互斥锁会被活进程字节锁占用，读它必然报锁冲突",
        ));
    }
    // Unix 域套接字是 IPC 端点而非普通文件：既无法快照，收集阶段还会被判成「非常规文件」。
    // Windows 的命名管道不在文件系统里，本就不会被枚举。
    if file_name.ends_with(".sock") || file_name.ends_with(".socket") {
        return Some(("runtime-ipc-endpoint", "运行时 IPC 端点不是可备份数据"));
    }
    // SQLite 共享内存索引（`<db>-shm`）由 WAL 重建，不含独有数据；活进程持有时同样可能锁冲突。
    // 注意：`<db>-wal` / `<db>-journal` **故意不排除**——它们可能含已提交未检查点的数据，
    // 是否排除属于数据安全取舍，需 owner 拍板（见 artifacts/agent-layer/runtime-lock-audit.md）。
    if file_name.ends_with("-shm") {
        return Some(("sqlite-runtime-index", "SQLite 共享内存索引可由 WAL 重建"));
    }
    None
}

/// 依赖锁文件保留在快照里：它们是「装出同一套依赖」的依据，不是运行时互斥锁。
fn is_dependency_lockfile(file_name: &str) -> bool {
    const KEEP: [&str; 15] = [
        "cargo.lock",
        "yarn.lock",
        "poetry.lock",
        "pipfile.lock",
        "composer.lock",
        "gemfile.lock",
        "flake.lock",
        "bun.lock",
        "bun.lockb",
        "uv.lock",
        "mix.lock",
        "pubspec.lock",
        "deno.lock",
        "podfile.lock",
        "stack.yaml.lock",
    ];
    KEEP.contains(&file_name)
}

#[cfg(test)]
mod lock_violation_tests {
    use super::GuardError;

    #[test]
    fn os_error_33_is_a_lock_violation_not_corruption_and_not_contention() {
        // 实测：`state/gateway.pid.lock` 能 open、读到第 1 字节即 os error 33。
        let violation = std::io::Error::from_raw_os_error(33);
        assert!(GuardError::is_file_lock_violation(&violation));
        assert!(!GuardError::is_file_lock_violation(&std::io::Error::from(
            std::io::ErrorKind::NotFound
        )));
        let error = GuardError::locked("x");
        assert!(error.is_lock_violation());
        // 锁冲突不是「另一个进程正在写目录」，不该触发 GUI 的 15×2s 重试。
        assert!(!error.is_contended());
    }
}

#[cfg(test)]
mod exclusion_tests {
    use super::exclusion_rule;
    use std::path::Path;

    #[test]
    fn pycache_is_regenerable_and_excluded_from_startup_snapshot() {
        // 实测：%LOCALAPPDATA%\\Marguerite\\pycache = 239.7 MB / 11914 文件；
        // 旧规则只认 `__pycache__`，于是它全量进了升级前快照，把启动拖到 40s 量级。
        assert_eq!(
            exclusion_rule("data", Path::new("pycache/foo.pyc")).map(|r| r.0),
            Some("dependency-artifacts")
        );
        assert!(exclusion_rule("data", Path::new("pycache")).is_some());
        // 真实台账不能被同规则误杀
        assert!(exclusion_rule("data", Path::new("sessions.db")).is_none());
        assert!(exclusion_rule("data", Path::new("memory/marguerite_ltm_gw.db")).is_none());
    }

    #[test]
    fn runtime_pid_lock_is_excluded_from_startup_snapshot() {
        // 实测：网关运行时 `~/.opensquilla/state/gateway.pid.lock` 被活进程持有，
        // 旧规则把它当用户数据，预检读取时报 os error 33，启动直接进恢复窗。
        assert_eq!(
            exclusion_rule("state", Path::new("state/gateway.pid.lock")).map(|r| r.0),
            Some("runtime-lock")
        );
        assert!(exclusion_rule("state", Path::new("gateway.pid")).is_some());
        // 普通数据文件不受影响
        assert!(exclusion_rule("state", Path::new("state/sessions.json")).is_none());
    }

    #[test]
    fn runtime_lock_files_are_excluded_but_dependency_lockfiles_survive() {
        // 实测：`~/.opensquilla/state/gateway.pid.lock` open 成功、read 第 1 字节即 os error 33；
        // `~/.opensquilla/.config.toml.lock` 同样是互斥锁（空闲时可读，写入中被字节锁占住）。
        for path in [
            ".config.toml.lock",
            "state/gateway.pid.lock",
            "state/session.lock",
            "buffer.jsonl.lock",
            "state/.memory.lock",
        ] {
            assert_eq!(
                exclusion_rule("config", Path::new(path)).map(|r| r.0),
                Some("runtime-lock"),
                "{path} 应被判定为运行时锁"
            );
        }
        // 依赖锁文件是数据，不能被同规则误杀（大小写不敏感）
        for path in ["Cargo.lock", "yarn.lock", "poetry.lock", "Pipfile.lock"] {
            assert!(
                exclusion_rule("data", Path::new(path)).is_none(),
                "{path} 应保留在快照里"
            );
        }
    }

    #[test]
    fn sqlite_shared_memory_index_is_excluded_but_wal_stays_for_now() {
        // `-shm` 只是 WAL 的内存投影，删除后 SQLite 会自动重建。
        assert_eq!(
            exclusion_rule("state", Path::new("state/sessions.db-shm")).map(|r| r.0),
            Some("sqlite-runtime-index")
        );
        assert_eq!(
            exclusion_rule("state", Path::new("scheduler.db-shm")).map(|r| r.0),
            Some("sqlite-runtime-index")
        );
        // `-wal` / `-journal` 可能含已提交未检查点数据：本轮**不**排除，等 owner 拍板。
        // 这条断言把当前决定钉住，避免有人顺手放宽。
        assert!(exclusion_rule("state", Path::new("state/sessions.db-wal")).is_none());
        assert!(exclusion_rule("state", Path::new("sessions.db")).is_none());
    }

    #[test]
    fn ipc_socket_endpoints_are_excluded() {
        // Unix 域套接字不是普通文件，收集阶段会把「非常规文件」判成预检失败。
        for path in ["state/hooks.sock", "state/tmux.socket"] {
            assert_eq!(
                exclusion_rule("data", Path::new(path)).map(|r| r.0),
                Some("runtime-ipc-endpoint")
            );
        }
    }
}

fn collect_dir(root: &SourceRoot, files: &mut CollectedSources) -> Result<(), GuardError> {
    if !root.path.exists() {
        return Ok(());
    }
    let metadata = std::fs::symlink_metadata(&root.path).map_err(|e| {
        GuardError::preflight(format!("读取存储根目录失败 {}: {e}", root.path.display()))
    })?;
    if !metadata.is_dir() {
        return Err(GuardError::preflight(format!(
            "存储根路径不是目录: {}",
            root.path.display()
        )));
    }
    collect_dir_at(root, &root.path, files)
}

fn collect_dir_at(
    root: &SourceRoot,
    directory: &Path,
    files: &mut CollectedSources,
) -> Result<(), GuardError> {
    let entries = std::fs::read_dir(directory).map_err(|e| {
        let message = format!("读取目录失败 {}: {e}", directory.display());
        // 存储根本身消失 = 用户动了数据目录，属于真问题（进恢复页）；
        // 子目录在遍历中消失 = 典型并发清理，可重扫。
        if e.kind() == std::io::ErrorKind::NotFound && directory != root.path.as_path() {
            GuardError::contended(message)
        } else {
            GuardError::preflight(message)
        }
    })?;
    for entry in entries {
        let entry = entry.map_err(|e| {
            GuardError::preflight(format!("枚举目录失败 {}: {e}", directory.display()))
        })?;
        let path = entry.path();
        let file_type = entry.file_type().map_err(|e| {
            let message = format!("读取文件类型失败 {}: {e}", path.display());
            if e.kind() == std::io::ErrorKind::NotFound {
                GuardError::contended(message)
            } else {
                GuardError::preflight(message)
            }
        })?;
        if file_type.is_symlink() {
            // 【2026-11-19 修】原实现在这里直接 `return Err(...)`，即**一个符号链接
            // 就让整个升级预检失败** → GUI 永远进不了主界面（卡在「数据恢复」页，
            // 网关不启动、18790 不监听）。
            //
            // 真实现场：`AppData\Local\Marguerite\_blender_link`（前序任务为方便调用
            // Blender 建的链接）→ 用户桌面端完全无法启动，而 `marguerite doctor`
            // 10/10 全绿（doctor 跳过启动快照），两边结论完全矛盾。
            //
            // 安全目标（不越界递归、不复制链接指向的数据）仍然保留：**跳过**该链接，
            // 不递归进去、不复制内容，并记入 manifest 的 excluded 留痕可审计。
            // 这与既有的 `exclusion_rule` 排除机制同构。
            let relative = path
                .strip_prefix(&root.path)
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| path.display().to_string());
            let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
            files.exclude(
                "symlink",
                "符号链接/联接不参与备份（避免越界递归）；其指向的数据不受影响",
                format!("{}/{}", root.name, relative),
                size,
            );
            eprintln!(
                "[upgrade-guard] 跳过符号链接（不递归、不复制）: {}",
                path.display()
            );
            continue;
        }
        if file_type.is_dir() {
            collect_dir_at(root, &path, files)?;
        } else if file_type.is_file() {
            let relative = path
                .strip_prefix(&root.path)
                .map_err(|e| {
                    GuardError::preflight(format!("计算相对路径失败 {}: {e}", path.display()))
                })?
                .to_path_buf();
            let size = entry
                .metadata()
                .map_err(|e| {
                    let message = format!("读取文件大小失败 {}: {e}", path.display());
                    if e.kind() == std::io::ErrorKind::NotFound {
                        GuardError::contended(message)
                    } else {
                        GuardError::preflight(message)
                    }
                })?
                .len();
            if let Some((rule, reason)) = exclusion_rule(&root.name, &relative) {
                files.exclude(
                    rule,
                    reason,
                    format!(
                        "{}/{}",
                        root.name,
                        relative.to_string_lossy().replace('\\', "/")
                    ),
                    size,
                );
                continue;
            }
            // 冷备份阶段不得打开 SQLite：DB、WAL、SHM 都先按原始字节收集。
            files.files.push(CollectedFile {
                root: root.name.clone(),
                relative,
                source: path,
                size,
            });
        } else {
            return Err(GuardError::preflight(format!(
                "备份源含非常规文件: {}",
                path.display()
            )));
        }
    }
    Ok(())
}

fn hash_file_if_present(path: &Path) -> Result<Option<(u64, String)>, GuardError> {
    let mut file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) if GuardError::is_file_lock_violation(&error) => {
            return Err(GuardError::locked(format!(
                "读取文件失败（活进程字节锁，os error 33）{}: {error}",
                path.display()
            )))
        }
        Err(error) => {
            return Err(GuardError::preflight(format!(
                "读取文件失败 {}: {error}",
                path.display()
            )))
        }
    };
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    let mut size = 0u64;
    loop {
        let read = file.read(&mut buffer).map_err(|e| {
            if GuardError::is_file_lock_violation(&e) {
                GuardError::locked(format!(
                    "读取文件失败（活进程字节锁，os error 33）{}: {e}",
                    path.display()
                ))
            } else {
                GuardError::preflight(format!("读取文件失败 {}: {e}", path.display()))
            }
        })?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
        size += read as u64;
    }
    Ok(Some((size, hex(&hasher.finalize()))))
}

fn hash_file(path: &Path) -> Result<(u64, String), GuardError> {
    hash_file_if_present(path)?.ok_or_else(|| {
        GuardError::preflight(format!("读取文件失败 {}: 文件不存在", path.display()))
    })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn is_sqlite(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| {
            matches!(
                extension.to_ascii_lowercase().as_str(),
                "db" | "sqlite" | "sqlite3"
            )
        })
        .unwrap_or(false)
}

fn open_sqlite_read_only(path: &Path) -> Result<rusqlite::Connection, GuardError> {
    rusqlite::Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| GuardError::sqlite(format!("SQLite 只读打开失败 {}: {e}", path.display())))
}

#[derive(Debug, Clone)]
struct FtsTable {
    name: String,
    content: Option<String>,
}

fn quote_identifier(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

fn fts_content_table(sql: &str) -> Option<String> {
    let lower = sql.to_ascii_lowercase();
    for (index, _) in lower.match_indices("content") {
        let before = index
            .checked_sub(1)
            .and_then(|i| lower.as_bytes().get(i))
            .copied();
        let after = lower.as_bytes().get(index + "content".len()).copied();
        if before.is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_')
            || after.is_some_and(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            continue;
        }
        let mut rest = lower[index + "content".len()..].trim_start();
        let Some(after_equals) = rest.strip_prefix('=') else {
            continue;
        };
        rest = after_equals.trim_start();
        let Some(quote) = rest.chars().next().filter(|c| matches!(c, '\'' | '"')) else {
            continue;
        };
        let source = &sql[sql.len() - rest.len()..];
        let mut value = String::new();
        let mut chars = source[1..].chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == quote {
                if chars.peek() == Some(&quote) {
                    value.push(quote);
                    chars.next();
                } else {
                    return Some(value);
                }
            } else {
                value.push(ch);
            }
        }
    }
    None
}

fn fts_tables(db: &rusqlite::Connection) -> Result<Vec<FtsTable>, String> {
    let mut statement = db
        .prepare("SELECT name, sql FROM sqlite_master WHERE type='table' AND sql IS NOT NULL ORDER BY name")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|error| error.to_string())?;
    let mut tables = Vec::new();
    for row in rows {
        let (name, sql) = row.map_err(|error| error.to_string())?;
        let normalized = sql
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_ascii_lowercase();
        if normalized.contains("using fts5") {
            let content = fts_content_table(&sql).filter(|name| !name.is_empty());
            tables.push(FtsTable { name, content });
        }
    }
    Ok(tables)
}

fn table_row_count(db: &rusqlite::Connection, table: &str) -> Result<u64, String> {
    let sql = format!("SELECT count(*) FROM {}", quote_identifier(table));
    db.query_row(&sql, [], |row| row.get::<_, i64>(0))
        .map(|count| count.max(0) as u64)
        .map_err(|error| error.to_string())
}

fn row_snapshot(db: &rusqlite::Connection) -> Result<u64, String> {
    let mut total = 0u64;
    for table in fts_tables(db)? {
        let rows = match table.content {
            Some(content) => table_row_count(db, &content)?,
            None => table_row_count(db, &table.name)?,
        };
        total = total.saturating_add(rows);
    }
    Ok(total)
}

fn verify_row_counts(db: &rusqlite::Connection) -> Result<u64, String> {
    let mut total = 0u64;
    for table in fts_tables(db)? {
        if let Some(content) = table.content {
            let main_rows = table_row_count(db, &content)?;
            let fts_rows = table_row_count(db, &table.name)?;
            if main_rows != fts_rows {
                return Err(format!(
                    "行数不一致 {}: main={main_rows} fts={fts_rows}",
                    table.name
                ));
            }
            total = total.saturating_add(main_rows);
        }
    }
    Ok(total)
}

fn verify_sqlite_connection(db: &rusqlite::Connection) -> Result<u64, String> {
    let mut statement = db
        .prepare("PRAGMA integrity_check")
        .map_err(|error| error.to_string())?;
    let rows = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| error.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    if rows.len() != 1 || rows[0] != "ok" {
        return Err(format!("integrity_check={}", rows.join("; ")));
    }
    for table in fts_tables(db)? {
        let quoted = quote_identifier(&table.name);
        db.execute(
            &format!("INSERT INTO {quoted}({quoted}) VALUES('integrity-check')"),
            [],
        )
        .map_err(|error| format!("{} integrity-check: {error}", table.name))?;
    }
    verify_row_counts(db)
}

fn verify_sqlite(path: &Path) -> Result<(), GuardError> {
    let db = rusqlite::Connection::open(path).map_err(|error| {
        GuardError::sqlite(format!("SQLite 校验打开失败 {}: {error}", path.display()))
    })?;
    verify_sqlite_connection(&db).map(|_| ()).map_err(|error| {
        GuardError::sqlite(format!(
            "SQLite 完整性检查未通过 {}: {error}",
            path.display()
        ))
    })
}

fn path_with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut value = path.as_os_str().to_os_string();
    value.push(suffix);
    PathBuf::from(value)
}

fn restore_cold_copy(source: &Path, cold: &Path) -> Result<(), GuardError> {
    for suffix in ["", "-wal", "-shm"] {
        let source_path = path_with_suffix(source, suffix);
        let cold_path = path_with_suffix(cold, suffix);
        if cold_path.is_file() {
            std::fs::copy(&cold_path, &source_path).map_err(|error| {
                GuardError::preflight(format!(
                    "回退冷备份失败 {} → {}: {error}",
                    cold_path.display(),
                    source_path.display()
                ))
            })?;
        } else if source_path.exists() {
            std::fs::remove_file(&source_path).map_err(|error| {
                GuardError::preflight(format!("回退清理失败 {}: {error}", source_path.display()))
            })?;
        }
    }
    Ok(())
}

fn remove_file_if_exists(path: &Path) -> Result<(), GuardError> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(GuardError::preflight(format!(
            "清理修复临时文件失败 {}: {error}",
            path.display()
        ))),
    }
}

fn check_repair_step(
    db: &rusqlite::Connection,
    outcome: &mut RepairOutcome,
    step: RepairStep,
    last_error: &mut String,
) -> Result<bool, GuardError> {
    let after = row_snapshot(db)
        .map_err(|error| GuardError::preflight(format!("修复后行数快照失败: {error}")))?;
    outcome.rows_after = after;
    if after < outcome.rows_before {
        return Err(GuardError::preflight(format!(
            "修复导致行数下降: before={} after={after}",
            outcome.rows_before
        )));
    }
    match verify_sqlite_connection(db) {
        Ok(_) => {
            outcome.succeeded_step = Some(step);
            outcome.verified = true;
            Ok(true)
        }
        Err(error) => {
            *last_error = error;
            Ok(false)
        }
    }
}

fn repair_temp_path(source: &Path) -> PathBuf {
    let sequence = BACKUP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let name = source
        .file_name()
        .map(|name| name.to_string_lossy())
        .unwrap_or_else(|| "repair.db".into());
    source.with_file_name(format!(".{name}.l3-{}-{sequence}", std::process::id()))
}

fn repair_sqlite_inner(
    source: &Path,
    outcome: &mut RepairOutcome,
    hook: &mut dyn FnMut(&rusqlite::Connection, RepairStep) -> Result<(), GuardError>,
) -> Result<(), GuardError> {
    outcome.attempted.push(RepairStep::L1);
    let db = rusqlite::Connection::open(source).map_err(|error| {
        GuardError::preflight(format!("修复打开失败 {}: {error}", source.display()))
    })?;
    let tables = fts_tables(&db).map_err(|error| {
        GuardError::preflight(format!("修复前 FTS 枚举失败 {}: {error}", source.display()))
    })?;
    outcome.rows_before = row_snapshot(&db).map_err(|error| {
        GuardError::preflight(format!("修复前行数快照失败 {}: {error}", source.display()))
    })?;
    outcome.rows_after = outcome.rows_before;
    let mut last_error = String::new();

    let checkpoint = db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, i64>(2)?,
        ))
    });
    match checkpoint {
        Ok((0, _, _)) => {
            hook(&db, RepairStep::L1)?;
            if check_repair_step(&db, outcome, RepairStep::L1, &mut last_error)? {
                return Ok(());
            }
        }
        Ok((busy, _, _)) => {
            last_error = format!("L1 checkpoint 被其他连接阻塞: busy={busy}");
        }
        Err(error) => {
            last_error = format!("L1 checkpoint 失败: {error}");
        }
    }
    drop(db);

    if !tables.is_empty() {
        outcome.attempted.push(RepairStep::L2);
        let db = rusqlite::Connection::open(source).map_err(|error| {
            GuardError::preflight(format!("L2 打开失败 {}: {error}", source.display()))
        })?;
        let mut rebuilt = true;
        for table in &tables {
            let quoted = quote_identifier(&table.name);
            if let Err(error) = db.execute(
                &format!("INSERT INTO {quoted}({quoted}) VALUES('rebuild')"),
                [],
            ) {
                last_error = format!("L2 rebuild {} 失败: {error}", table.name);
                rebuilt = false;
                break;
            }
        }
        if rebuilt {
            hook(&db, RepairStep::L2)?;
            if check_repair_step(&db, outcome, RepairStep::L2, &mut last_error)? {
                return Ok(());
            }
        }
        drop(db);
    }

    outcome.attempted.push(RepairStep::L3);
    let temp = repair_temp_path(source);
    let result = (|| -> Result<(), GuardError> {
        let temp_text = temp.to_string_lossy().to_string();
        rusqlite::Connection::open(source)
            .and_then(|db| db.execute("VACUUM INTO ?1", rusqlite::params![temp_text]))
            .map_err(|error| GuardError::preflight(format!("L3 VACUUM INTO 失败: {error}")))?;
        let db = rusqlite::Connection::open(&temp).map_err(|error| {
            GuardError::preflight(format!("L3 新库打开失败 {}: {error}", temp.display()))
        })?;
        hook(&db, RepairStep::L3)?;
        let verified = check_repair_step(&db, outcome, RepairStep::L3, &mut last_error)?;
        drop(db);
        if !verified {
            return Err(GuardError::preflight(format!(
                "L1/L2/L3 均未通过完整复验: {last_error}"
            )));
        }
        outcome.verified = false;
        std::fs::rename(&temp, source).map_err(|error| {
            GuardError::preflight(format!(
                "L3 原子替换失败 {} → {}: {error}",
                temp.display(),
                source.display()
            ))
        })?;
        for suffix in ["-wal", "-shm"] {
            remove_file_if_exists(&path_with_suffix(source, suffix))?;
        }
        let db = rusqlite::Connection::open(source).map_err(|error| {
            GuardError::preflight(format!("L3 替换后打开失败 {}: {error}", source.display()))
        })?;
        if check_repair_step(&db, outcome, RepairStep::L3, &mut last_error)? {
            return Ok(());
        }
        Err(GuardError::preflight(format!(
            "L3 替换后完整复验失败: {last_error}"
        )))
    })();
    if result.is_err() {
        remove_file_if_exists(&temp)?;
    }
    result
}

fn repair_work_path(source: &Path, kind: &str) -> PathBuf {
    let sequence = BACKUP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let name = source
        .file_name()
        .map(|name| name.to_string_lossy())
        .unwrap_or_else(|| "repair.db".into());
    source.with_file_name(format!(".{name}.{kind}-{}-{sequence}", std::process::id()))
}

fn copy_repair_working_set(cold: &Path, work: &Path) -> Result<(), GuardError> {
    for suffix in ["", "-wal", "-shm"] {
        let from = path_with_suffix(cold, suffix);
        let to = path_with_suffix(work, suffix);
        if from.is_file() {
            std::fs::copy(&from, &to).map_err(|error| {
                GuardError::preflight(format!(
                    "修复工作副本创建失败 {} → {}: {error}",
                    from.display(),
                    to.display()
                ))
            })?;
        } else if suffix.is_empty() {
            return Err(GuardError::preflight(format!(
                "冷备份缺少 SQLite 本体: {}",
                from.display()
            )));
        }
    }
    Ok(())
}

fn remove_repair_working_set(work: &Path) -> Result<(), GuardError> {
    for suffix in ["", "-wal", "-shm"] {
        remove_file_if_exists(&path_with_suffix(work, suffix))?;
    }
    Ok(())
}

fn repair_sqlite_with_hook(
    source: &Path,
    cold: &Path,
    hook: &mut dyn FnMut(&rusqlite::Connection, RepairStep) -> Result<(), GuardError>,
) -> (RepairOutcome, Option<GuardError>) {
    let mut outcome = RepairOutcome::default();
    let work = repair_work_path(source, "work");
    let replacement = repair_work_path(source, "replace");
    let result = (|| -> Result<(), GuardError> {
        copy_repair_working_set(cold, &work)?;
        repair_sqlite_inner(&work, &mut outcome, hook)?;
        let repaired = rusqlite::Connection::open(&work).map_err(|error| {
            GuardError::preflight(format!(
                "修复工作副本复核打开失败 {}: {error}",
                work.display()
            ))
        })?;
        let after = row_snapshot(&repaired)
            .map_err(|error| GuardError::preflight(format!("修复工作副本行数复核失败: {error}")))?;
        if after < outcome.rows_before {
            return Err(GuardError::preflight(format!(
                "修复工作副本行数下降: before={} after={after}",
                outcome.rows_before
            )));
        }
        verify_sqlite_connection(&repaired)
            .map_err(|error| GuardError::preflight(format!("修复工作副本复验失败: {error}")))?;
        drop(repaired);
        std::fs::copy(&work, &replacement).map_err(|error| {
            GuardError::preflight(format!(
                "修复替换副本创建失败 {} → {}: {error}",
                work.display(),
                replacement.display()
            ))
        })?;
        verify_sqlite(&replacement)?;
        std::fs::rename(&replacement, source).map_err(|error| {
            GuardError::preflight(format!(
                "修复原子替换失败 {} → {}: {error}",
                replacement.display(),
                source.display()
            ))
        })?;
        for suffix in ["-wal", "-shm"] {
            remove_file_if_exists(&path_with_suffix(source, suffix))?;
        }
        verify_sqlite(source)?;
        Ok(())
    })();
    let cleanup = remove_repair_working_set(&work);
    if result.is_err() {
        let _ = remove_file_if_exists(&replacement);
    }
    match (result, cleanup) {
        (Ok(()), Ok(())) => {
            outcome.verified = true;
            (outcome, None)
        }
        (Ok(()), Err(cleanup_error)) => {
            outcome.verified = false;
            let mut error = cleanup_error;
            if let Err(rollback) = restore_cold_copy(source, cold) {
                error = GuardError::preflight(format!("{error}; {rollback}"));
            }
            (outcome, Some(error))
        }
        (Err(mut error), cleanup) => {
            outcome.verified = false;
            if let Err(cleanup_error) = cleanup {
                error = GuardError::preflight(format!("{error}; {cleanup_error}"));
            }
            if let Err(rollback) = restore_cold_copy(source, cold) {
                error = GuardError::preflight(format!("{error}; {rollback}"));
            }
            (outcome, Some(error))
        }
    }
}

fn repair_sqlite_with_progress(
    source: &Path,
    cold: &Path,
    file_size: u64,
    callback: &mut Option<ProgressCallback<'_>>,
    started: std::time::Instant,
) -> (RepairOutcome, Option<GuardError>) {
    repair_sqlite_with_hook(source, cold, &mut |_, step| {
        let stage = match step {
            RepairStep::L1 => PreflightStage::RepairL1,
            RepairStep::L2 => PreflightStage::RepairL2,
            RepairStep::L3 => PreflightStage::RepairL3,
        };
        emit_progress(callback, stage, 1, 1, file_size, file_size, started);
        Ok(())
    })
}

fn manifest_relative(path: &Path) -> Result<String, GuardError> {
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_string_lossy().to_string()),
            _ => {
                return Err(GuardError::preflight(format!(
                    "备份相对路径越界: {}",
                    path.display()
                )))
            }
        }
    }
    if parts.is_empty() {
        return Err(GuardError::preflight("备份相对路径为空"));
    }
    Ok(parts.join("/"))
}

/// 单个文件的冷备结果。
///
/// `SkippedLocked` 不是「静默跳过」：调用方必须把它记进 manifest 并把整次备份
/// 标成 `backup_complete=false`（备份不完整），让用户知道这份快照少了哪些文件。
enum BackupOutcome {
    Written(Option<ManifestEntry>),
    SkippedLocked(String),
}

fn backup_file(file: &CollectedFile, backup_dir: &Path) -> Result<BackupOutcome, GuardError> {
    let relative = manifest_relative(&file.relative)?;
    let destination = backup_dir.join(&file.root).join(&file.relative);
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            GuardError::preflight(format!("创建备份目录失败 {}: {e}", parent.display()))
        })?;
    }
    let described = format!(
        "{}/{}",
        file.root,
        file.relative.to_string_lossy().replace('\\', "/")
    );
    let source_hash = match hash_file_if_present(&file.source) {
        Ok(value) => value,
        Err(error) if error.is_lock_violation() => {
            return Ok(BackupOutcome::SkippedLocked(described))
        }
        Err(error) => return Err(error),
    };
    let Some((source_size, source_sha256)) = source_hash else {
        if is_sqlite_sidecar(&file.source) {
            return Ok(BackupOutcome::Written(None));
        }
        return Err(GuardError::contended(format!(
            "读取已有存储失败 {}: 文件不存在",
            file.source.display()
        )));
    };
    let kind = if is_sqlite(&file.source) {
        "sqlite"
    } else {
        "file"
    };
    // 任何 SQL 校验/修复之前，所有文件（含 DB/WAL/SHM）先做冷字节复制。
    if let Err(error) = std::fs::copy(&file.source, &destination) {
        if is_sqlite_sidecar(&file.source) && error.kind() == std::io::ErrorKind::NotFound {
            return Ok(BackupOutcome::Written(None));
        }
        // 活进程字节锁：跳过这一个文件，但由调用方把整次备份标成「不完整」。
        if GuardError::is_file_lock_violation(&error) {
            return Ok(BackupOutcome::SkippedLocked(described));
        }
        let message = format!(
            "冷字节备份失败 {} → {}: {error}",
            file.source.display(),
            destination.display()
        );
        // 源文件在拷贝瞬间消失 = 并发写入，不是损坏。
        return Err(if error.kind() == std::io::ErrorKind::NotFound {
            GuardError::contended(message)
        } else {
            GuardError::preflight(message)
        });
    }
    let after_hash = match hash_file_if_present(&file.source) {
        Ok(value) => value,
        Err(error) if error.is_lock_violation() => {
            return Ok(BackupOutcome::SkippedLocked(described))
        }
        Err(error) => return Err(error),
    };
    if let Some((after_size, after_sha256)) = after_hash {
        if (source_size, &source_sha256) != (after_size, &after_sha256) {
            return Err(GuardError::contended(format!(
                "备份期间源文件发生变化，整批预检失败: {}",
                file.source.display()
            )));
        }
    } else if !is_sqlite_sidecar(&file.source) {
        return Err(GuardError::contended(format!(
            "备份期间 SQLite 本体消失: {}",
            file.source.display()
        )));
    }
    let (backup_size, backup_sha256) = hash_file(&destination)?;
    if source_size != backup_size || source_sha256 != backup_sha256 {
        return Err(GuardError::preflight(format!(
            "冷备份逐字节校验失败: {}",
            file.source.display()
        )));
    }
    Ok(BackupOutcome::Written(Some(ManifestEntry {
        root: file.root.clone(),
        relative,
        kind: kind.into(),
        source_size,
        source_sha256,
        backup_size,
        backup_sha256,
    })))
}

fn with_cold_backup_reason(reason: Option<String>) -> String {
    match reason {
        Some(reason) if reason.contains(COLD_BACKUP_REASON) => reason,
        Some(reason) if !reason.trim().is_empty() => {
            format!("{reason}; {COLD_BACKUP_REASON}")
        }
        _ => COLD_BACKUP_REASON.into(),
    }
}

fn write_manifest(backup_dir: &Path, manifest: &Manifest) -> Result<PathBuf, GuardError> {
    let path = backup_dir.join("manifest.json");
    let tmp = backup_dir.join("manifest.json.tmp");
    let mut value = serde_json::to_value(manifest)
        .map_err(|e| GuardError::preflight(format!("序列化备份清单失败: {e}")))?;
    value["reason"] = serde_json::Value::String(with_cold_backup_reason(manifest.reason.clone()));
    let bytes = serde_json::to_vec_pretty(&value)
        .map_err(|e| GuardError::preflight(format!("序列化备份清单失败: {e}")))?;
    // 故障演练点：清单写入前失败，不得留下半截 manifest.json（读取侧会判版本/解析失败）。
    crate::persistence::fault_inject::check(
        crate::persistence::fault_inject::FaultPoint::SchemaManifestWrite,
    )
    .map_err(|e| GuardError::preflight(format!("写入备份清单失败（磁盘满）: {e}")))?;
    std::fs::write(&tmp, bytes)
        .map_err(|e| GuardError::preflight(format!("写入备份清单失败 {}: {e}", tmp.display())))?;
    std::fs::rename(&tmp, &path)
        .map_err(|e| GuardError::preflight(format!("落盘备份清单失败 {}: {e}", path.display())))?;
    Ok(path)
}

fn read_manifest(backup_dir: &Path) -> Result<Manifest, GuardError> {
    let path = backup_dir.join("manifest.json");
    let bytes = std::fs::read(&path)
        .map_err(|e| GuardError::preflight(format!("备份清单不可读 {}: {e}", path.display())))?;
    let manifest: Manifest = serde_json::from_slice(&bytes)
        .map_err(|e| GuardError::preflight(format!("备份清单不可解析 {}: {e}", path.display())))?;
    if manifest.version != MANIFEST_VERSION {
        return Err(GuardError::preflight(format!(
            "备份清单版本不兼容: {}",
            manifest.version
        )));
    }
    Ok(manifest)
}

fn safe_entry_path(root: &Path, entry: &ManifestEntry) -> Result<PathBuf, GuardError> {
    if !valid_root_name(&entry.root) {
        return Err(GuardError::preflight(format!(
            "备份清单根名非法: {}",
            entry.root
        )));
    }
    let mut path = root.join(&entry.root);
    for part in entry.relative.split('/') {
        if part.is_empty() || matches!(part, "." | "..") || part.contains(['\\', ':']) {
            return Err(GuardError::preflight(format!(
                "备份清单相对路径非法: {}",
                entry.relative
            )));
        }
        path.push(part);
    }
    Ok(path)
}

fn is_sqlite_shm(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(|name| {
            let name = name.to_ascii_lowercase();
            ["db-shm", "sqlite-shm", "sqlite3-shm"]
                .iter()
                .any(|suffix| name.ends_with(suffix))
        })
        .unwrap_or(false)
}

fn is_sqlite_wal(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(|name| {
            let name = name.to_ascii_lowercase();
            ["db-wal", "sqlite-wal", "sqlite3-wal"]
                .iter()
                .any(|suffix| name.ends_with(suffix))
        })
        .unwrap_or(false)
}

fn is_sqlite_sidecar(path: &Path) -> bool {
    is_sqlite_shm(path) || is_sqlite_wal(path)
}

pub fn verify_backup(backup_dir: &Path) -> Result<usize, GuardError> {
    let manifest = read_manifest(backup_dir)?;
    for entry in &manifest.files {
        let path = safe_entry_path(backup_dir, entry)?;
        if is_sqlite_shm(&path) {
            // SHM 是可重建的共享内存，不是必须保留的独立存储。
            continue;
        }
        let (size, digest) = hash_file(&path)?;
        if size != entry.backup_size || digest != entry.backup_sha256 {
            return Err(GuardError::preflight(format!(
                "备份文件大小或摘要不一致: {}",
                path.display()
            )));
        }
        if !matches!(entry.kind.as_str(), "sqlite" | "file") {
            return Err(GuardError::preflight(format!(
                "未知备份文件类型: {}",
                entry.kind
            )));
        }
    }
    Ok(manifest.files.len())
}

fn copy_new(source: &Path, destination: &Path) -> Result<(), GuardError> {
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            GuardError::preflight(format!("创建还原目录失败 {}: {e}", parent.display()))
        })?;
    }
    let mut input = std::fs::File::open(source)
        .map_err(|e| GuardError::preflight(format!("读取备份失败 {}: {e}", source.display())))?;
    let mut output = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)
        .map_err(|e| {
            GuardError::preflight(format!(
                "还原目标已存在或不可写 {}: {e}",
                destination.display()
            ))
        })?;
    std::io::copy(&mut input, &mut output).map_err(|e| {
        GuardError::preflight(format!("还原复制失败 {}: {e}", destination.display()))
    })?;
    output.sync_all().map_err(|e| {
        GuardError::preflight(format!("还原落盘失败 {}: {e}", destination.display()))
    })?;
    Ok(())
}

pub fn restore_backup(backup_dir: &Path, destination: &Path) -> Result<usize, GuardError> {
    let count = verify_backup(backup_dir)?;
    let manifest = read_manifest(backup_dir)?;
    if !manifest.backup_complete || !manifest.backup_verified {
        return Err(GuardError::preflight(
            "备份未完成或未通过源库完整性验证，禁止自动还原",
        ));
    }
    for entry in &manifest.files {
        let source = safe_entry_path(backup_dir, entry)?;
        if is_sqlite_shm(&source) && !source.is_file() {
            continue;
        }
        let target = safe_entry_path(destination, entry)?;
        copy_new(&source, &target)?;
        let (_, restored_digest) = hash_file(&target)?;
        let expected_digest = if is_sqlite_shm(&source) {
            let (_, current_backup_digest) = hash_file(&source)?;
            current_backup_digest
        } else {
            entry.backup_sha256.clone()
        };
        if restored_digest != expected_digest {
            return Err(GuardError::preflight(format!(
                "还原后摘要不一致: {}",
                target.display()
            )));
        }
    }
    Ok(count)
}

fn parse_json<T: DeserializeOwned>(bytes: &[u8], path: &Path) -> Result<T, GuardError> {
    serde_json::from_slice(bytes).map_err(|e| {
        GuardError::preflight(format!(
            "已有文件存在但结构无效，禁止默认初始化 {}: {e}",
            path.display()
        ))
    })
}

#[derive(Deserialize)]
struct PlanFile {
    #[serde(default)]
    revisions: Vec<crate::plan::PlanRevision>,
    #[serde(default)]
    runs: Vec<crate::plan::PlanRun>,
}

#[derive(Deserialize)]
struct PagesFile {
    next_id: u64,
    pages: std::collections::HashMap<String, crate::memory::pages::KnowledgePage>,
}

#[derive(Deserialize)]
struct SynapseFile {
    #[serde(default)]
    edges: Vec<(String, String, f64)>,
    #[serde(default)]
    reinforced: u64,
    #[serde(default)]
    decayed: u64,
    #[serde(default)]
    activations: u64,
    #[serde(default)]
    last_decay_ms: u64,
}

#[derive(Deserialize)]
struct TeamMember {
    role: String,
    brief: String,
}

#[derive(Deserialize)]
struct TeamComposition {
    id: String,
    name: String,
    goal: String,
    members: Vec<TeamMember>,
}

#[derive(Deserialize)]
struct PinsFile {
    #[serde(default)]
    items: Vec<crate::assistant::brief::PinnedItem>,
}

fn validate_jsonl<T: DeserializeOwned>(bytes: &[u8], path: &Path) -> Result<(), GuardError> {
    let text = std::str::from_utf8(bytes).map_err(|e| {
        GuardError::preflight(format!("JSONL 不是有效 UTF-8 {}: {e}", path.display()))
    })?;
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        serde_json::from_str::<T>(line).map_err(|e| {
            GuardError::preflight(format!(
                "JSONL 第 {} 行无效，禁止跳行后全量覆写 {}: {e}",
                index + 1,
                path.display()
            ))
        })?;
    }
    Ok(())
}

fn validate_python_memory(path: &Path) -> Result<(), GuardError> {
    let db = open_sqlite_read_only(path)?;
    let has_meta: i64 = db
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='meta'",
            [],
            |row| row.get(0),
        )
        .map_err(|e| {
            GuardError::sqlite(format!(
                "读取 Python 记忆元数据失败 {}: {e}",
                path.display()
            ))
        })?;
    if has_meta == 0 {
        return Ok(());
    }
    let stored: Option<String> = db
        .query_row(
            "SELECT value FROM meta WHERE key='memory_index_meta_v1'",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|e| {
            GuardError::sqlite(format!("读取 Python 记忆版本失败 {}: {e}", path.display()))
        })?;
    if stored.as_deref().is_some_and(|version| version != "v2") {
        return Err(GuardError::skipped(format!(
            "Python 记忆索引版本 {:?} 与当前 v2 不同；禁止破坏性 DROP 重建: {}",
            stored,
            path.display()
        )));
    }
    Ok(())
}

fn validate_source(root: &str, relative: &str, path: &Path) -> Result<(), GuardError> {
    if is_sqlite_sidecar(path) {
        return Ok(());
    }
    if root == "python"
        && (relative == "memory.db"
            || (relative.starts_with("agents/") && relative.ends_with("/memory.db")))
    {
        return validate_python_memory(path);
    }
    if root == "workbench" && relative == "kb.jsonl" {
        return validate_jsonl::<serde_json::Value>(
            &std::fs::read(path).map_err(|e| {
                GuardError::preflight(format!("读取 workbench KB 失败 {}: {e}", path.display()))
            })?,
            path,
        );
    }
    if root == "config" && relative == "config.yaml" {
        let bytes = std::fs::read(path)
            .map_err(|e| GuardError::preflight(format!("读取配置失败 {}: {e}", path.display())))?;
        serde_yaml::from_slice::<crate::persistence::config::Config>(&bytes)
            .map_err(|e| GuardError::preflight(format!("配置结构无效 {}: {e}", path.display())))?;
        return Ok(());
    }
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) => {
            let error = if is_sqlite(path) {
                GuardError::sqlite(format!("读取已有 SQLite 存储失败 {}: {e}", path.display()))
            } else {
                GuardError::preflight(format!("读取已有存储失败 {}: {e}", path.display()))
            };
            return Err(error);
        }
    };
    match (root, relative) {
        ("data", "agents.json") => {
            parse_json::<crate::agent::store::AgentStore>(&bytes, path)?;
        }
        ("data", "plans.json") => {
            let value = parse_json::<PlanFile>(&bytes, path)?;
            let _ = (value.revisions.len(), value.runs.len());
        }
        ("data", "knowledge-pages.json") => {
            let value = parse_json::<PagesFile>(&bytes, path)?;
            let _ = (value.next_id, value.pages.len());
        }
        ("config", "memory/cross_project_facts.jsonl") => {
            validate_jsonl::<crate::memory::writeback::FactRecord>(&bytes, path)?;
        }
        ("data", "memory/synapse.json") => {
            let value = parse_json::<SynapseFile>(&bytes, path)?;
            let _ = (
                value.edges.len(),
                value.reinforced,
                value.decayed,
                value.activations,
                value.last_decay_ms,
            );
        }
        ("data", "workspaces.json") => {
            parse_json::<Vec<crate::gateway::workspaces::WorkspaceEntry>>(&bytes, path)?;
        }
        ("data", "team_compositions.json") => {
            for value in parse_json::<Vec<TeamComposition>>(&bytes, path)? {
                let _ = (value.id, value.name, value.goal);
                for member in value.members {
                    let _ = (member.role, member.brief);
                }
            }
        }
        ("config", "local_models.json") => {
            parse_json::<crate::gateway::local_models::LocalModelStore>(&bytes, path)?;
        }
        ("config", "assistant_pins.json") => {
            let value = parse_json::<PinsFile>(&bytes, path)?;
            let _ = value.items.len();
        }
        ("data", "pet_state.json") => {
            parse_json::<crate::workbench::pet::PetStore>(&bytes, path)?;
        }
        _ => {
            if root == "data" && relative.starts_with("plans/") && relative.ends_with(".json") {
                let value = parse_json::<PlanFile>(&bytes, path)?;
                let _ = (value.revisions.len(), value.runs.len());
            }
        }
    }
    Ok(())
}

fn collect_sources(paths: &PreflightPaths) -> Result<CollectedSources, GuardError> {
    let mut collected = CollectedSources::default();
    for source in &paths.sources {
        collect_dir(source, &mut collected)?;
    }
    collected
        .files
        .sort_by(|a, b| (&a.root, &a.relative).cmp(&(&b.root, &b.relative)));
    collected.excluded.sort_by(|a, b| a.rule.cmp(&b.rule));
    Ok(collected)
}

fn source_fingerprint(files: &[CollectedFile]) -> Result<String, GuardError> {
    let mut hasher = Sha256::new();
    for file in files {
        let relative = manifest_relative(&file.relative)?;
        let Some((size, digest)) = hash_file_if_present(&file.source)? else {
            if is_sqlite_sidecar(&file.source) {
                continue;
            }
            // 收集与哈希之间文件消失：典型是另一个进程在写同一数据目录。
            // 这不是数据损坏，交给调用方重扫/重试，而不是判只读。
            return Err(GuardError::contended(format!(
                "读取已有 SQLite 存储失败 {}: 文件不存在",
                file.source.display()
            )));
        };
        hasher.update(file.root.as_bytes());
        hasher.update([0]);
        hasher.update(relative.as_bytes());
        hasher.update(size.to_le_bytes());
        hasher.update(digest.as_bytes());
    }
    Ok(hex(&hasher.finalize()))
}

fn merge_repair(total: &mut Option<RepairOutcome>, item: RepairOutcome) {
    if let Some(existing) = total.as_mut() {
        existing.attempted.extend(item.attempted);
        existing.succeeded_step = match (existing.succeeded_step, item.succeeded_step) {
            (Some(left), Some(right)) => Some(left.max(right)),
            (None, Some(right)) => Some(right),
            (left, None) => left,
        };
        existing.rows_before = existing.rows_before.saturating_add(item.rows_before);
        existing.rows_after = existing.rows_after.saturating_add(item.rows_after);
        existing.verified &= item.verified;
    } else {
        *total = Some(item);
    }
}

fn apply_repair_manifest(manifest: &mut Manifest, repair: Option<&RepairOutcome>) {
    if let Some(repair) = repair {
        manifest.repair_attempted = !repair.attempted.is_empty();
        manifest.repair_step = repair.succeeded_step;
        manifest.repair_rows_before = Some(repair.rows_before);
        manifest.repair_rows_after = Some(repair.rows_after);
        manifest.repair_verified = repair.verified;
    }
}

fn reusable_backup(backup_root: &Path, fingerprint: &str) -> Option<(PathBuf, PathBuf, Manifest)> {
    let mut best: Option<(PathBuf, Manifest)> = None;
    for entry in std::fs::read_dir(backup_root).ok()?.filter_map(Result::ok) {
        if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        let directory = entry.path();
        let Ok(manifest) = read_manifest(&directory) else {
            continue;
        };
        if !manifest.backup_complete
            || manifest.backup_schema_version != BACKUP_SCHEMA_VERSION
            || manifest.engine_version != env!("CARGO_PKG_VERSION")
            || !(manifest.backup_verified || manifest.repair_verified)
            || manifest.source_state_sha256.as_deref() != Some(fingerprint)
            || verify_backup(&directory).is_err()
        {
            continue;
        }
        if best
            .as_ref()
            .is_none_or(|(_, current)| manifest.created_at_ms >= current.created_at_ms)
        {
            best = Some((directory, manifest));
        }
    }
    best.map(|(directory, manifest)| {
        let manifest_path = directory.join("manifest.json");
        (directory, manifest_path, manifest)
    })
}

/// 保留策略：份数上限、总量上限、天数上限三者取组合，另加一条「最少保留」。
///
/// 默认值按「普通用户一年也不会塞满盘」定：每次启动最多新增一份，
/// 份数上限 10 已足够回滚；总量 6 GiB 兜住「单份特别大」的场景；
/// 30 天兜住「很久不用但偶尔启动」的场景。
const RETAIN_MAX_BACKUPS: usize = 10;
const RETAIN_MAX_BYTES: u64 = 6 * 1024 * 1024 * 1024;
const RETAIN_MAX_AGE_MS: i64 = 30 * 24 * 60 * 60 * 1000;
/// 无论超限多严重，最新的这几份永远不删（至少给用户留一条回滚路）。
const RETAIN_MIN_KEEP: usize = 3;
/// 无 manifest 的残片目录至少活过这段时间才清，避免误删另一个进程正在写的备份。
const ORPHAN_MIN_AGE_SECS: u64 = 24 * 60 * 60;
/// 备份根基所在卷可用空间低于此值时，转为「最旧优先」清理。
const RETAIN_LOW_SPACE_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// 单次启动最多删几份：防止「攒了几十份后一次启动全清」。
const RETAIN_MAX_REMOVALS_PER_RUN: usize = 20;

/// 保留策略的可注入形态。
///
/// 存在的唯一理由是让「份数上限」能在不改默认行为的前提下被覆盖：
/// 不设任何环境变量时，[`RetentionPolicy::default`] 与上面 5 个常量逐项相等，
/// `prune_backups` 的删除集合与改造前一致。
///
/// `max_backups == 0` 是**关闭清理**（连 24 小时残片也不动），不是「立刻全删」。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetentionPolicy {
    pub max_backups: usize,
    pub max_bytes: u64,
    pub max_age_ms: i64,
    pub min_keep: usize,
    pub low_space_bytes: u64,
    /// 单次启动最多删几份。默认 20：正常一次只删 1–2 份，这个上限只在
    /// 「很久没启动、攒了几十份」时生效，避免一次启动删掉几十份。
    pub max_removals_per_run: usize,
    /// 只写计划日志、一个字节都不删。
    pub dry_run: bool,
}

impl Default for RetentionPolicy {
    fn default() -> Self {
        Self {
            max_backups: RETAIN_MAX_BACKUPS,
            max_bytes: RETAIN_MAX_BYTES,
            max_age_ms: RETAIN_MAX_AGE_MS,
            min_keep: RETAIN_MIN_KEEP,
            low_space_bytes: RETAIN_LOW_SPACE_BYTES,
            max_removals_per_run: RETAIN_MAX_REMOVALS_PER_RUN,
            dry_run: false,
        }
    }
}

impl RetentionPolicy {
    /// 从 `MARGUERITE_UPGRADE_BACKUP_KEEP` 读份数上限。
    ///
    /// 取值约定：
    /// - 未设置 → 用默认 10（不打日志）；
    /// - `0` → 关闭清理（一个字节都不删，也不写 `retention.log`）；
    /// - 正整数 → 覆盖份数上限；
    /// - 空串 / 负数 / 小数 / 乱码 → **回退默认值并打一条 stderr**，
    ///   不静默失败、也不把「写错的变量」解释成关闭清理。
    pub fn from_env() -> Self {
        let raw = std::env::var("MARGUERITE_UPGRADE_BACKUP_KEEP").ok();
        let mut policy = Self::from_keep(raw.as_deref());
        if let Ok(raw) = std::env::var("MARGUERITE_UPGRADE_BACKUP_DRY_RUN") {
            match parse_dry_run(&raw) {
                Some(value) => policy.dry_run = value,
                // 写错一律按「不 dry-run」处理：这里不能因为一个拼错的变量
                // 让清理永久停摆、把盘慢慢写满；发现异常靠这条日志。
                None => eprintln!(
                    "[upgrade-guard] retention_env_invalid name=MARGUERITE_UPGRADE_BACKUP_DRY_RUN value=\"{raw}\" fallback=off"
                ),
            }
        }
        policy
    }

    fn from_keep(raw: Option<&str>) -> Self {
        let mut policy = Self::default();
        match parse_keep(raw) {
            KeepOverride::Unset => {}
            KeepOverride::Keep(value) => policy.max_backups = value,
            KeepOverride::Invalid => eprintln!(
                "[upgrade-guard] retention_env_invalid name=MARGUERITE_UPGRADE_BACKUP_KEEP value=\"{}\" fallback={}",
                raw.unwrap_or_default(),
                RETAIN_MAX_BACKUPS
            ),
        }
        policy
    }

    fn disabled(&self) -> bool {
        self.max_backups == 0
    }

    /// 真正生效的「最少保留」：用户把份数上限调到 3 以下时，最少保留跟着降，
    /// 否则 `KEEP=1` 会变成「实际保留 3 份」，与设置不符。
    fn effective_min_keep(&self) -> usize {
        self.min_keep.min(self.max_backups)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeepOverride {
    Unset,
    Keep(usize),
    Invalid,
}

fn parse_keep(raw: Option<&str>) -> KeepOverride {
    let Some(raw) = raw else {
        return KeepOverride::Unset;
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return KeepOverride::Invalid;
    }
    match trimmed.parse::<usize>() {
        Ok(value) => KeepOverride::Keep(value),
        Err(_) => KeepOverride::Invalid,
    }
}

/// `MARGUERITE_UPGRADE_BACKUP_DRY_RUN` 的取值解析：`None` = 无法识别（调用方打日志后按关闭处理）。
fn parse_dry_run(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Some(true),
        "0" | "false" | "no" | "off" => Some(false),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PruneReport {
    pub removed_backups: usize,
    pub removed_orphans: usize,
    /// 删除失败的条数（权限/占用/半删），不计入 removed，必须让人看见。
    pub failed_removals: usize,
    pub freed_bytes: u64,
    pub kept_backups: usize,
    /// dry-run 时「计划删除但没删」的条数；正常执行为 0。
    pub planned_backups: usize,
    /// 命中单次上限、被推迟到下次启动的条数。
    pub skipped_by_cap: usize,
}

// 备份根所在卷的可用字节数；拿不到时返回 None（策略退化为按份数/天数/总量）。
#[cfg(windows)]
#[link(name = "kernel32")]
extern "system" {
    fn GetDiskFreeSpaceExW(
        directory: *const u16,
        free_to_caller: *mut u64,
        total: *mut u64,
        free_total: *mut u64,
    ) -> i32;
}

#[cfg(windows)]
fn free_space_bytes(path: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut free = 0u64;
    // SAFETY: 传入以 NUL 结尾的宽字符路径与有效输出指针。
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    (ok != 0).then_some(free)
}

#[cfg(not(windows))]
fn free_space_bytes(_path: &Path) -> Option<u64> {
    None
}

fn dir_size(dir: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0u64;
    for entry in entries.filter_map(Result::ok) {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            total = total.saturating_add(dir_size(&entry.path()));
        } else if let Ok(meta) = entry.metadata() {
            total = total.saturating_add(meta.len());
        }
    }
    total
}

fn dir_age(dir: &Path) -> Option<std::time::Duration> {
    let modified = std::fs::metadata(dir)
        .and_then(|meta| meta.modified())
        .ok()?;
    std::time::SystemTime::now().duration_since(modified).ok()
}

/// 只数「有 manifest 的完整备份」，不读内容、不算大小：供关闭清理时汇报存量。
fn count_complete_backups(backup_root: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(backup_root) else {
        return 0;
    };
    entries
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.starts_with("upgrade-"))
        })
        .filter(|entry| read_manifest(&entry.path()).is_ok())
        .count()
}

/// 把 dry-run 的删除计划追加到 `retention.plan.log`，不创建、不删除任何目录。
fn write_retention_plan(
    backup_root: &Path,
    complete: usize,
    removals: &[(PathBuf, u64, &'static str)],
) {
    let log_path = backup_root.join("retention.plan.log");
    let mut log = String::new();
    log.push_str(&format!(
        "# {} 保留策略预览（dry-run，未删除任何文件）：完整备份 {} 份，计划删除 {} 份\n",
        chrono::Utc::now().to_rfc3339(),
        complete,
        removals.len()
    ));
    for (dir, bytes, reason) in removals {
        log.push_str(&format!(
            "remove path=\"{}\" bytes={} reason={}\n",
            dir.display(),
            bytes,
            reason
        ));
    }
    match std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
    {
        Ok(mut file) => {
            if let Err(error) = file.write_all(log.as_bytes()) {
                eprintln!(
                    "[upgrade-guard] retention_plan_write_failed path=\"{}\" error={error}",
                    log_path.display()
                );
            }
        }
        Err(error) => eprintln!(
            "[upgrade-guard] retention_plan_open_failed path=\"{}\" error={error}",
            log_path.display()
        ),
    }
}

/// 执行保留策略，并**先把清单写进 `retention.log` 再删**，删了什么可事后审计。
///
/// 清理不削弱任何校验：它只删除「已超过保留上限」的完整备份和超过 24 小时的
/// 无 manifest 残片；最新的 [`RETAIN_MIN_KEEP`] 份永不触碰。
pub fn prune_backups(backup_root: &Path) -> PruneReport {
    prune_backups_with(backup_root, &RetentionPolicy::from_env())
}

/// [`prune_backups`] 的可注入版本：`policy` 决定份数/总量/天数上限，以及是否关闭清理。
///
/// 不设 `MARGUERITE_UPGRADE_BACKUP_KEEP` 时 `policy` 等于历史常量，
/// 删除集合与改造前逐条一致。
pub fn prune_backups_with(backup_root: &Path, policy: &RetentionPolicy) -> PruneReport {
    let mut report = PruneReport::default();
    if policy.disabled() {
        eprintln!(
            "[upgrade-guard] retention_disabled by MARGUERITE_UPGRADE_BACKUP_KEEP=0（本次不删除任何备份或残片）"
        );
        report.kept_backups = count_complete_backups(backup_root);
        return report;
    }
    let min_keep = policy.effective_min_keep();
    let Ok(entries) = std::fs::read_dir(backup_root) else {
        return report;
    };

    let mut complete: Vec<(PathBuf, i64, u64)> = Vec::new();
    let mut orphans: Vec<(PathBuf, u64)> = Vec::new();
    for entry in entries.filter_map(Result::ok) {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_dir() {
            continue;
        }
        let dir = entry.path();
        // 只处理守卫自己命名的目录：备份根可被环境变量指向任意位置，
        // 不能把用户放在同层的其它目录当成残片删掉。
        if !dir
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with("upgrade-"))
        {
            continue;
        }
        match read_manifest(&dir) {
            Ok(manifest) => {
                let bytes = dir_size(&dir);
                complete.push((dir, manifest.created_at_ms, bytes));
            }
            Err(_) => {
                if dir_age(&dir).is_some_and(|age| age.as_secs() >= ORPHAN_MIN_AGE_SECS) {
                    let bytes = dir_size(&dir);
                    orphans.push((dir, bytes));
                }
            }
        }
    }
    complete.sort_by_key(|row| std::cmp::Reverse(row.1));

    let now_ms = chrono::Utc::now().timestamp_millis();
    let mut total_bytes: u64 = complete.iter().map(|(_, _, bytes)| *bytes).sum();
    let mut removals: Vec<(PathBuf, u64, &'static str)> = Vec::new();
    let mut planned: HashSet<usize> = HashSet::new();

    // 盘快满时不能「因为没超过份数/天数就跳过清理」：先按最旧优先删到阈值以上。
    if let Some(free) = free_space_bytes(backup_root) {
        if free < policy.low_space_bytes {
            let mut projected = free;
            for index in (min_keep..complete.len()).rev() {
                if projected >= policy.low_space_bytes {
                    break;
                }
                let (dir, _, bytes) = &complete[index];
                removals.push((dir.clone(), *bytes, "可用空间不足，优先清理最旧备份"));
                planned.insert(index);
                projected = projected.saturating_add(*bytes);
                total_bytes = total_bytes.saturating_sub(*bytes);
            }
        }
    }

    for (index, (dir, created_at_ms, bytes)) in complete.iter().enumerate() {
        if index < min_keep || planned.contains(&index) {
            continue;
        }
        let too_many = index >= policy.max_backups;
        let too_old = now_ms.saturating_sub(*created_at_ms) > policy.max_age_ms;
        let too_large = total_bytes > policy.max_bytes;
        if !(too_many || too_old || too_large) {
            continue;
        }
        let reason = if too_old {
            "超过保留天数"
        } else if too_many {
            "超出保留份数"
        } else {
            "超过总量上限"
        };
        removals.push((dir.clone(), *bytes, reason));
        planned.insert(index);
        total_bytes = total_bytes.saturating_sub(*bytes);
    }

    for (dir, bytes) in &orphans {
        removals.push((dir.clone(), *bytes, "孤立残片（无 manifest，超过 24 小时）"));
    }

    if removals.is_empty() {
        report.kept_backups = complete.len();
        return report;
    }

    // 单次上限：`removals` 里低空间条目排在最前，所以截断时优先保留「为腾空间」
    // 的删除，把份数/天数/残片造成的删除推到下一次启动。
    // 理由：磁盘写满会让本次冷备直接失败并进恢复页（阻断启动），而多留几份旧备份
    // 只是多占盘；两者代价不对称，所以低空间优先。
    if policy.max_removals_per_run > 0 && removals.len() > policy.max_removals_per_run {
        report.skipped_by_cap = removals.len() - policy.max_removals_per_run;
        removals.truncate(policy.max_removals_per_run);
        eprintln!(
            "[upgrade-guard] retention_cap planned={} executing={} deferred={}",
            removals.len() + report.skipped_by_cap,
            removals.len(),
            report.skipped_by_cap
        );
    }

    // dry-run：只写计划，一个字节都不删。计划写到独立的 `retention.plan.log`，
    // 这样 `retention.log` 仍然只记录「真的删了」。
    if policy.dry_run {
        write_retention_plan(backup_root, complete.len(), &removals);
        report.planned_backups = removals.len();
        report.kept_backups = complete.len();
        eprintln!(
            "[upgrade-guard] retention_dry_run planned={}（未删除任何目录）",
            removals.len()
        );
        return report;
    }

    // 先落盘清单，再删。清单写失败不阻断清理，但必须把原因打到 stderr。
    let log_path = backup_root.join("retention.log");
    let mut log = String::new();
    log.push_str(&format!(
        "# {} 保留策略执行：完整备份 {} 份，计划删除 {} 份\n",
        chrono::Utc::now().to_rfc3339(),
        complete.len(),
        removals.len()
    ));
    for (dir, bytes, reason) in &removals {
        log.push_str(&format!(
            "remove path=\"{}\" bytes={} reason={}\n",
            dir.display(),
            bytes,
            reason
        ));
    }
    match std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&log_path)
    {
        Ok(mut file) => {
            if let Err(error) = file.write_all(log.as_bytes()) {
                eprintln!(
                    "[upgrade-guard] retention_log_write_failed path=\"{}\" error={error}；清理继续",
                    log_path.display()
                );
            }
        }
        Err(error) => eprintln!(
            "[upgrade-guard] retention_log_open_failed path=\"{}\" error={error}；清理继续",
            log_path.display()
        ),
    }
    eprintln!(
        "[upgrade-guard] retention_plan 完整备份={} 计划删除={} 清单={}",
        complete.len(),
        removals.len(),
        log_path.display()
    );

    // 逐条删除：单条失败只记账，不阻断后续。
    for (dir, bytes, reason) in removals {
        match std::fs::remove_dir_all(&dir) {
            Ok(()) => {
                eprintln!(
                    "[upgrade-guard] retention_remove path=\"{}\" bytes={} reason={}",
                    dir.display(),
                    bytes,
                    reason
                );
                report.freed_bytes = report.freed_bytes.saturating_add(bytes);
                if reason.starts_with("孤立残片") {
                    report.removed_orphans += 1;
                } else {
                    report.removed_backups += 1;
                }
            }
            Err(error) => {
                report.failed_removals += 1;
                eprintln!(
                    "[upgrade-guard] retention_remove_failed path=\"{}\" reason={} error={error}",
                    dir.display(),
                    reason
                );
            }
        }
    }
    report.kept_backups = complete.len().saturating_sub(report.removed_backups);
    eprintln!(
        "[upgrade-guard] retention kept={} removed={} failed={} orphans={} freed_bytes={}",
        report.kept_backups,
        report.removed_backups,
        report.failed_removals,
        report.removed_orphans,
        report.freed_bytes
    );
    report
}

fn set_repair_state(
    manifest: &mut Manifest,
    recovery: &mut RecoveryInfo,
    status: RepairStatus,
    reason: Option<String>,
) {
    manifest.repair_status = status;
    manifest.repair_reason = reason.clone();
    recovery.repair_status = status;
    recovery.repair_reason = reason;
}

/// 预检里的保留策略：默认只出计划，删除必须由操作者显式 opt-in
/// （`MARGUERITE_UPGRADE_BACKUP_APPLY=1`）。
///
/// 这是数据安全边界，不是性能开关：2026-11-17 两次实测，仅启动网关就永久删除用户的
/// 升级备份（`std::fs::remove_dir_all`，不进回收站、无确认）。把不可逆动作交回操作者。
fn preflight_retention_policy(
    apply_explicitly: bool,
    mut policy: RetentionPolicy,
) -> RetentionPolicy {
    if !apply_explicitly {
        policy.dry_run = true;
    }
    policy
}

fn preflight_inner(
    paths: &PreflightPaths,
    recovery: &mut RecoveryInfo,
    callback: &mut Option<ProgressCallback<'_>>,
) -> Result<PreflightReport, GuardError> {
    let started = std::time::Instant::now();
    let backup_root = absolute(&paths.backup_root)?;
    let mut names = HashSet::new();
    for source in &paths.sources {
        if !valid_root_name(&source.name) || !names.insert(source.name.clone()) {
            return Err(GuardError::preflight(format!(
                "备份根名非法或重复: {}",
                source.name
            )));
        }
        let source_path = absolute(&source.path)?;
        if backup_root.starts_with(&source_path) || source_path.starts_with(&backup_root) {
            return Err(GuardError::preflight(format!(
                "备份目录与被备份范围重叠，拒绝递归自吞: {} ↔ {}",
                backup_root.display(),
                source_path.display()
            )));
        }
    }

    emit_progress(callback, PreflightStage::Collect, 0, 0, 0, 0, started);
    // 保留策略先于冷备执行：盘满时先腾出旧备份，而不是直接「创建备份根失败」进恢复页。
    //
    // ⚠️ 默认只出计划、不删除：2026-11-17 两次实测，**仅启动网关**（`gateway` /
    // `gateway --health` 尚未就绪）就把 `~/.marguerite-upgrade-backups` 里的历史备份
    // 永久删除（`std::fs::remove_dir_all`，不进回收站），用户没有任何确认机会。
    // 真正的清理必须由操作者显式设置 `MARGUERITE_UPGRADE_BACKUP_APPLY=1`。
    let policy = preflight_retention_policy(
        std::env::var("MARGUERITE_UPGRADE_BACKUP_APPLY")
            .ok()
            .as_deref()
            == Some("1"),
        RetentionPolicy::from_env(),
    );
    let pruned = prune_backups_with(&backup_root, &policy);
    let collected = collect_sources(paths)?;
    let total_files = collected.files.len();
    let total_bytes = collected.total_bytes();
    emit_progress(
        callback,
        PreflightStage::Collect,
        total_files,
        total_files,
        total_bytes,
        total_bytes,
        started,
    );
    emit_progress(
        callback,
        PreflightStage::Fingerprint,
        0,
        total_files,
        0,
        total_bytes,
        started,
    );
    let fingerprint = source_fingerprint(&collected.files)?;
    emit_progress(
        callback,
        PreflightStage::Fingerprint,
        total_files,
        total_files,
        total_bytes,
        total_bytes,
        started,
    );

    if let Some((backup_dir, manifest_path, manifest)) = reusable_backup(&backup_root, &fingerprint)
    {
        let mut healthy = true;
        let mut checked_bytes = 0u64;
        for (index, file) in collected.files.iter().enumerate() {
            if !is_sqlite(&file.source) {
                continue;
            }
            checked_bytes = checked_bytes.saturating_add(file.size);
            emit_progress(
                callback,
                PreflightStage::SqliteCheck,
                index,
                total_files,
                checked_bytes,
                total_bytes,
                started,
            );
            if verify_sqlite(&file.source).is_err() {
                healthy = false;
                break;
            }
        }
        if healthy {
            recovery.backup_dir = Some(backup_dir.clone());
            recovery.manifest_path = Some(manifest_path.clone());
            recovery.backup_complete = true;
            recovery.backup_verified = manifest.backup_verified;
            // 指纹未变 = 复用当年通过校验的快照，源本身按定义是当时验证过的。
            recovery.source_valid = true;
            recovery.repair_status = RepairStatus::NotAttempted;
            recovery.repair_reason = None;
            emit_progress(
                callback,
                PreflightStage::ReusedBackup,
                total_files,
                total_files,
                total_bytes,
                total_bytes,
                started,
            );
            emit_progress(
                callback,
                PreflightStage::Complete,
                total_files,
                total_files,
                total_bytes,
                total_bytes,
                started,
            );
            return Ok(PreflightReport {
                backup_dir,
                manifest_path,
                file_count: manifest.files.len(),
                repair: None,
                pruned: Some(pruned),
                skipped_locked: manifest.locked_skipped.clone(),
            });
        }
    }

    let sequence = BACKUP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let stamp = chrono::Utc::now();
    let backup_dir = backup_root.join(format!(
        "upgrade-{}-{}-{sequence}",
        stamp.format("%Y%m%dT%H%M%S%.3fZ"),
        std::process::id()
    ));
    recovery.backup_dir = Some(backup_dir.clone());
    std::fs::create_dir_all(&backup_dir).map_err(|e| {
        GuardError::preflight(format!("创建备份根失败 {}: {e}", backup_dir.display()))
    })?;

    let mut entries = Vec::with_capacity(total_files);
    let mut skipped_locked: Vec<String> = Vec::new();
    let mut copied_bytes = 0u64;
    for (index, file) in collected.files.iter().enumerate() {
        if is_sqlite_sidecar(&file.source) && !file.source.is_file() {
            continue;
        }
        match backup_file(file, &backup_dir)? {
            BackupOutcome::Written(Some(entry)) => entries.push(entry),
            BackupOutcome::Written(None) => {}
            BackupOutcome::SkippedLocked(described) => {
                // 不静默：日志 + manifest 双记录。
                eprintln!(
                    "[upgrade-guard] 跳过被活进程锁定的文件（os error 33）：{described}；本次备份将标记为不完整"
                );
                skipped_locked.push(described);
            }
        }
        copied_bytes = copied_bytes.saturating_add(file.size);
        emit_progress(
            callback,
            PreflightStage::ColdBackup,
            index + 1,
            total_files,
            copied_bytes,
            total_bytes,
            started,
        );
    }
    let after_backup_fingerprint = source_fingerprint(&collected.files)?;
    if after_backup_fingerprint != fingerprint {
        return Err(GuardError::contended(
            "备份期间源数据集合发生变化，拒绝形成不一致的 DB/WAL 快照（可能有另一个进程同时写入）",
        ));
    }
    let mut manifest = Manifest {
        version: MANIFEST_VERSION,
        created_at_ms: stamp.timestamp_millis(),
        engine_version: env!("CARGO_PKG_VERSION").into(),
        backup_schema_version: BACKUP_SCHEMA_VERSION,
        files: entries,
        excluded: collected.excluded.clone(),
        backup_complete: skipped_locked.is_empty(),
        backup_verified: false,
        repair_attempted: false,
        repair_step: None,
        repair_rows_before: None,
        repair_rows_after: None,
        repair_verified: false,
        repair_status: RepairStatus::NotAttempted,
        repair_reason: None,
        reason: Some(if skipped_locked.is_empty() {
            "verification_pending".into()
        } else {
            format!(
                "backup_incomplete_locked_files: {} 个文件被活进程字节锁占用，已跳过（os error 33）: {}",
                skipped_locked.len(),
                skipped_locked.join(", ")
            )
        }),
        source_state_sha256: None,
        locked_skipped: skipped_locked.clone(),
    };
    let manifest_path = write_manifest(&backup_dir, &manifest)?;
    recovery.manifest_path = Some(manifest_path.clone());
    recovery.backup_complete = skipped_locked.is_empty();
    emit_progress(
        callback,
        PreflightStage::VerifyBackup,
        0,
        manifest.files.len(),
        0,
        total_bytes,
        started,
    );
    verify_backup(&backup_dir)?;
    emit_progress(
        callback,
        PreflightStage::VerifyBackup,
        manifest.files.len(),
        manifest.files.len(),
        total_bytes,
        total_bytes,
        started,
    );

    let mut repair_total: Option<RepairOutcome> = None;
    let mut repair_reason: Option<String> = None;
    let mut backup_verified = true;
    let mut checked_bytes = 0u64;
    for (index, file) in collected.files.iter().enumerate() {
        if !is_sqlite(&file.source) {
            continue;
        }
        checked_bytes = checked_bytes.saturating_add(file.size);
        emit_progress(
            callback,
            PreflightStage::SqliteCheck,
            index,
            total_files,
            checked_bytes,
            total_bytes,
            started,
        );
        if let Err(initial_error) = verify_sqlite(&file.source) {
            backup_verified = false;
            let reason = format!("integrity_check_failed: {initial_error}");
            repair_reason.get_or_insert(reason);
            let cold = backup_dir.join(&file.root).join(&file.relative);
            let (outcome, repair_error) =
                repair_sqlite_with_progress(&file.source, &cold, file.size, callback, started);
            merge_repair(&mut repair_total, outcome);
            if let Some(error) = repair_error {
                apply_repair_manifest(&mut manifest, repair_total.as_ref());
                manifest.reason = Some(format!("integrity_check_failed: {error}"));
                set_repair_state(
                    &mut manifest,
                    recovery,
                    RepairStatus::AttemptedFailed,
                    Some(error.to_string()),
                );
                write_manifest(&backup_dir, &manifest)?;
                recovery.repair = repair_total.clone();
                return Err(error);
            }
        }
    }

    manifest.backup_verified = backup_verified;
    manifest.reason = repair_reason;
    apply_repair_manifest(&mut manifest, repair_total.as_ref());
    let initial_status = if repair_total.is_some() {
        RepairStatus::AttemptedSucceeded
    } else {
        RepairStatus::NotAttempted
    };
    set_repair_state(&mut manifest, recovery, initial_status, None);
    write_manifest(&backup_dir, &manifest)?;
    recovery.backup_verified = backup_verified;
    recovery.repair = repair_total.clone();

    let mut validated_bytes = 0u64;
    for (index, file) in collected.files.iter().enumerate() {
        let relative = manifest_relative(&file.relative)?;
        if let Err(error) = validate_source(&file.root, &relative, &file.source) {
            match error.repair_class {
                RepairClass::Sqlite => {
                    manifest.backup_verified = false;
                    let cold = backup_dir.join(&file.root).join(&file.relative);
                    let (outcome, repair_error) = repair_sqlite_with_progress(
                        &file.source,
                        &cold,
                        file.size,
                        callback,
                        started,
                    );
                    merge_repair(&mut repair_total, outcome);
                    apply_repair_manifest(&mut manifest, repair_total.as_ref());
                    recovery.repair = repair_total.clone();
                    if let Some(repair_error) = repair_error {
                        manifest.reason = Some(format!("source_validation_failed: {repair_error}"));
                        set_repair_state(
                            &mut manifest,
                            recovery,
                            RepairStatus::AttemptedFailed,
                            Some(repair_error.to_string()),
                        );
                        write_manifest(&backup_dir, &manifest)?;
                        return Err(repair_error);
                    }
                    set_repair_state(
                        &mut manifest,
                        recovery,
                        RepairStatus::AttemptedSucceeded,
                        None,
                    );
                    if let Err(second_error) = validate_source(&file.root, &relative, &file.source)
                    {
                        manifest.reason = Some(format!("source_validation_failed: {second_error}"));
                        set_repair_state(
                            &mut manifest,
                            recovery,
                            RepairStatus::AttemptedFailed,
                            Some(second_error.to_string()),
                        );
                        write_manifest(&backup_dir, &manifest)?;
                        return Err(second_error);
                    }
                }
                RepairClass::SkipRepair => {
                    manifest.reason = Some(format!("source_validation_failed: {error}"));
                    set_repair_state(
                        &mut manifest,
                        recovery,
                        RepairStatus::Skipped,
                        Some(error.to_string()),
                    );
                    write_manifest(&backup_dir, &manifest)?;
                    return Err(error);
                }
                RepairClass::NonSqlite => {
                    manifest.reason = Some(format!("source_validation_failed: {error}"));
                    set_repair_state(
                        &mut manifest,
                        recovery,
                        RepairStatus::NotAttempted,
                        Some("非 SQLite 配置/JSON 错误，不适用修复".into()),
                    );
                    write_manifest(&backup_dir, &manifest)?;
                    return Err(error);
                }
            }
        }
        validated_bytes = validated_bytes.saturating_add(file.size);
        emit_progress(
            callback,
            PreflightStage::SourceValidation,
            index + 1,
            total_files,
            validated_bytes,
            total_bytes,
            started,
        );
    }
    let current = collect_sources(paths)?;
    manifest.source_state_sha256 = Some(source_fingerprint(&current.files)?);
    write_manifest(&backup_dir, &manifest)?;
    // 走到这里意味着所有源文件都通过了校验；只有此时备份才真正「可用于恢复」。
    recovery.source_valid = true;
    emit_progress(
        callback,
        PreflightStage::Complete,
        total_files,
        total_files,
        total_bytes,
        total_bytes,
        started,
    );
    Ok(PreflightReport {
        backup_dir,
        manifest_path,
        file_count: manifest.files.len(),
        repair: repair_total,
        pruned: Some(pruned),
        skipped_locked,
    })
}

pub fn preflight(paths: &PreflightPaths) -> Result<PreflightReport, GuardError> {
    let mut recovery = RecoveryInfo::default();
    let mut callback = None;
    match preflight_inner(paths, &mut recovery, &mut callback) {
        Ok(report) => {
            set_raw_mode(READY);
            Ok(report)
        }
        Err(mut error) => {
            if recovery.repair_reason.is_none() {
                recovery.repair_reason = Some(match error.repair_class {
                    RepairClass::Sqlite => "SQLite 预检失败，未形成可提交的修复结果".into(),
                    RepairClass::SkipRepair => "已评估但跳过修复".into(),
                    RepairClass::NonSqlite => "非 SQLite 预检失败，不适用修复".into(),
                });
            }
            recovery.repair_reason = Some(with_cold_backup_reason(recovery.repair_reason.take()));
            error.recovery = Box::new(recovery);
            set_raw_mode(BLOCKED);
            Err(error)
        }
    }
}

pub fn preflight_with_progress(
    paths: &PreflightPaths,
    callback: ProgressCallback<'_>,
) -> Result<PreflightReport, GuardError> {
    let mut recovery = RecoveryInfo::default();
    let mut callback = Some(callback);
    match preflight_inner(paths, &mut recovery, &mut callback) {
        Ok(report) => {
            set_raw_mode(READY);
            Ok(report)
        }
        Err(mut error) => {
            if recovery.repair_reason.is_none() {
                recovery.repair_reason = Some("预检未完成，未形成修复结果".into());
            }
            recovery.repair_reason = Some(with_cold_backup_reason(recovery.repair_reason.take()));
            error.recovery = Box::new(recovery);
            set_raw_mode(BLOCKED);
            Err(error)
        }
    }
}

/// 半隔离判定：覆盖了 Marguerite 自己的目录，却没有覆盖 Python 侧车的定位。
///
/// `default_paths()` 的 `python` 源在既没设 `OPENSQUILLA_STATE_DIR` 也没设 `OPENSQUILLA_HOME`
/// 时**默认就是真实的** `~/.opensquilla/state`。只设 `MARGUERITE_DATA_DIR` /
/// `MARGUERITE_CONFIG_DIR` 的人会以为「已经隔离」，实际仍会读取（并复制）真实 state，
/// 所以必须显式告警。两个侧车变量任设其一都算覆盖：定位函数认哪个，告警就认哪个。
fn half_isolation_missing_state_dir(
    data_override: bool,
    config_override: bool,
    state_override: bool,
    home_override: bool,
) -> bool {
    (data_override || config_override) && !(state_override || home_override)
}

static HALF_ISOLATION_WARNED: AtomicBool = AtomicBool::new(false);

/// 半隔离告警：**普通启动也要打**，不只升级预检。
///
/// 2026-11-15 审计（P8）：这条判定原本只挂在 `default_paths()` 里，而它只在
/// 升级预检 / 设置页读备份时被调用。于是日常启动「只设了 MARGUERITE_DATA_DIR」
/// 的环境从头到尾没有一句提示，用户以为已经隔离，实际仍在读写真实 state。
pub fn warn_half_isolation_once() {
    let half = half_isolation_missing_state_dir(
        std::env::var_os("MARGUERITE_DATA_DIR").is_some(),
        std::env::var_os("MARGUERITE_CONFIG_DIR").is_some(),
        std::env::var_os("OPENSQUILLA_STATE_DIR").is_some(),
        std::env::var_os("OPENSQUILLA_HOME").is_some(),
    );
    if half && !HALF_ISOLATION_WARNED.swap(true, Ordering::Relaxed) {
        eprintln!(
            "[upgrade-guard] 警告：检测到半隔离环境——已覆盖 MARGUERITE_DATA_DIR/MARGUERITE_CONFIG_DIR，\
但未设置 OPENSQUILLA_STATE_DIR 或 OPENSQUILLA_HOME。Python 侧车状态仍会指向真实 ~/.opensquilla/state，\
本进程后续仍会读写真实 state。要完全隔离请同时设置 OPENSQUILLA_STATE_DIR（侧车的主目录，状态在其下的 state/）。"
        );
    }
}

#[cfg(test)]
mod half_isolation_tests {
    use super::half_isolation_missing_state_dir;

    #[test]
    fn only_warns_when_state_dir_is_left_pointing_at_the_real_home() {
        // 完全隔离：Marguerite 的两个目录与侧车定位都覆盖 → 不告警
        assert!(!half_isolation_missing_state_dir(true, true, true, false));
        // 侧车定位也可以由 OPENSQUILLA_HOME 覆盖：定位函数认它，告警同样认它
        assert!(!half_isolation_missing_state_dir(true, true, false, true));
        // 半隔离：覆盖了数据/配置，侧车定位一个都没给 → 告警
        assert!(half_isolation_missing_state_dir(true, false, false, false));
        assert!(half_isolation_missing_state_dir(false, true, false, false));
        // 正常启动（一个都没覆盖）→ 不告警，避免每次启动刷日志
        assert!(!half_isolation_missing_state_dir(
            false, false, false, false
        ));
        // 只覆盖侧车定位不是半隔离
        assert!(!half_isolation_missing_state_dir(false, false, true, false));
        assert!(!half_isolation_missing_state_dir(false, false, false, true));
    }
}

/// 预检的 Python 状态源：三种定位方式都落在「状态目录」上。
///
/// `OPENSQUILLA_STATE_DIR` 与 `OPENSQUILLA_HOME` 一样是 **OpenSquilla 主目录**：Python 侧
/// `opensquilla.paths.default_opensquilla_home` 把它当 home，状态在其下的 `state/`；
/// `sandbox::runtime::marker_candidates` 也按主目录取 `sandbox/setup_marker.json`。
/// 直接把它当状态目录会与 Python 差一层，按 Python 语义设的值在这里就对不上。
fn python_state_root(
    state_dir: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
    profile: Option<String>,
    real_home: Option<PathBuf>,
) -> Result<PathBuf, GuardError> {
    if let Some(dir) = state_dir {
        return Ok(PathBuf::from(dir).join("state"));
    }
    if let Some(home) = home {
        let profile = profile
            .filter(|profile| !profile.trim().is_empty())
            .unwrap_or_else(|| "default".into());
        return Ok(PathBuf::from(home).join(profile).join("state"));
    }
    real_home
        .map(|home| home.join(".opensquilla").join("state"))
        .ok_or_else(|| GuardError::preflight("无法定位 Python 侧车状态目录"))
}

#[cfg(test)]
mod python_state_root_tests {
    use super::python_state_root;
    use std::ffi::OsString;
    use std::path::{Path, PathBuf};

    fn os(value: &str) -> Option<OsString> {
        Some(OsString::from(value))
    }

    #[test]
    fn state_dir_is_a_home_so_its_state_lives_one_level_below() {
        // 与 Python 的 opensquilla.paths 一致：OPENSQUILLA_STATE_DIR 是主目录，
        // 三种定位方式里它的优先级最高。
        let root = python_state_root(
            os("/tmp/e2e-home"),
            os("/tmp/ignored-profiles"),
            Some("night".into()),
            Some(PathBuf::from("/tmp/ignored-real")),
        )
        .expect("显式主目录总是可定位");
        assert_eq!(root, Path::new("/tmp/e2e-home").join("state"));
    }

    #[test]
    fn home_with_profile_resolves_to_that_profiles_state_directory() {
        let root = python_state_root(
            None,
            os("/tmp/profiles"),
            Some("night".into()),
            Some(PathBuf::from("/tmp/ignored-real")),
        )
        .expect("配置了 OPENSQUILLA_HOME 时可定位");
        assert_eq!(root, Path::new("/tmp/profiles").join("night").join("state"));
    }

    #[test]
    fn blank_profile_falls_back_to_the_default_profile() {
        let root = python_state_root(None, os("/tmp/profiles"), Some("  ".into()), None)
            .expect("空白 profile 回退到 default");
        assert_eq!(
            root,
            Path::new("/tmp/profiles").join("default").join("state")
        );
    }

    #[test]
    fn without_overrides_the_real_homes_state_directory_is_used() {
        let root = python_state_root(None, None, None, Some(PathBuf::from("/tmp/real")))
            .expect("有真实主目录时可定位");
        assert_eq!(
            root,
            Path::new("/tmp/real").join(".opensquilla").join("state")
        );
    }

    #[test]
    fn without_any_location_it_is_a_preflight_error() {
        assert!(python_state_root(None, None, None, None).is_err());
    }
}

pub fn default_paths() -> Result<PreflightPaths, GuardError> {
    warn_half_isolation_once();
    let config = crate::persistence::config::Config::config_dir();
    let data = crate::persistence::config::Config::data_dir();
    let backup_root = std::env::var_os("MARGUERITE_UPGRADE_BACKUP_ROOT")
        .map(PathBuf::from)
        .or_else(|| {
            config
                .parent()
                .map(|parent| parent.join(".marguerite-upgrade-backups"))
        })
        .ok_or_else(|| GuardError::preflight("无法确定独立升级备份目录"))?;
    let python = python_state_root(
        std::env::var_os("OPENSQUILLA_STATE_DIR"),
        std::env::var_os("OPENSQUILLA_HOME"),
        std::env::var("OPENSQUILLA_PROFILE").ok(),
        dirs::home_dir(),
    )?;
    let mut paths = PreflightPaths::new(config, data, backup_root).with_source("python", python);
    if let Some(dir) = std::env::var_os("MARGERITE_DATA_DIR") {
        paths = paths.with_source("workbench", PathBuf::from(dir));
    } else if let Ok(cwd) = std::env::current_dir() {
        let development_data = cwd.join("workbench/backend/marguerite_workbench/data");
        if development_data.exists() {
            paths = paths.with_source("workbench", development_data);
        }
    }
    Ok(paths)
}

/// 只读/桌面类命令跳过启动快照：它们不迁移 schema、不写台账。
///
/// 实测（2026-11-15）：`mouse overlay --seconds 1` 因全量快照要 **47.0s**（274MB / 6639 文件），
/// 而 `--version` 只 0.8s。把“点一下鼠标”拖成 47s 不可接受；
/// 数据保护仍由 config / migrate / serve 等会写台账的命令承担。
///
/// 白名单故意写得窄：只放**确证只读**的命令/动作。要扩必须先改下面那条单测。
///
/// 判定标准只有一条：该命令在这次调用里**不迁移 schema、不写台账、不改用户数据**。
/// 反例（因此**不**纳入）：`session list` / `ledger list` / `cache ratio` 会打开
/// SQLite 并执行建表/幂等迁移，属于写操作，仍必须走完整预检。
pub fn command_skips_preflight(args: &[String]) -> bool {
    let mut skip_next = false;
    let mut positional: Vec<&str> = Vec::new();
    let mut has_health = false;
    for arg in args {
        if skip_next {
            skip_next = false;
            continue;
        }
        if arg.starts_with('-') {
            // `--health` 是只读探测开关：`gateway --health` / `serve --health` 只报状态，
            // 绝不迁移数据。它不在跳过名单里时，预检里的保留策略会**真删**升级备份
            // （2026-11-17 实测：一次健康检查永久删除 5 个目录 / ~1.33GB）。
            if arg == "--health" {
                has_health = true;
            }
            // `-p <指令>` 的值不是子命令，别把它误判成资源名
            skip_next = arg == "-p";
            continue;
        }
        // argv[0] 是 exe 路径（如 `E:\\cargo-target\\debug\\marguerite-core.exe`），
        // 它不是子命令；不排除它会让本函数永远返回 false。
        if arg.ends_with(".exe") || arg.contains('\\') || arg.contains('/') {
            continue;
        }
        positional.push(arg);
    }
    let Some(command) = positional.first().copied() else {
        return false;
    };
    if command == "mouse" {
        return true;
    }
    // 只读健康探测：不迁移 schema、不写台账，更不允许触发备份保留删除。
    if has_health && (command == "gateway" || command == "serve") {
        return true;
    }
    // 只读查询命令：按「命令 + 动作」精确匹配，避免把同名的写动作一起放宽。
    read_only_query(command, positional.get(1).copied().unwrap_or(""))
}

/// 只读查询判定：这些命令/动作只读配置、清单、缓存 JSON 或目录内容，
/// 不建表、不迁移、不写台账、不改用户数据。
///
/// `doctor` 纳入的依据：它只做只读探测，唯一的写动作是 `data_dir` 可写性探针
/// （独立临时子目录，写完立即删除），不触碰用户数据，也不做 schema 迁移。
fn read_only_query(command: &str, action: &str) -> bool {
    match command {
        "doctor" | "capabilities" => true,
        // `cache stats|status` 只读 llm-prefix-cache.json；`ratio` 会打开 sessions.db 并建表。
        "cache" => matches!(action, "" | "stats" | "status"),
        "games" => matches!(action, "" | "list" | "ls"),
        "mcp" => matches!(action, "" | "list"),
        "model" => matches!(action, "" | "list" | "current" | "path"),
        "skills" => matches!(action, "" | "list" | "ranks"),
        _ => false,
    }
}

#[cfg(test)]
mod skip_preflight_tests {
    use super::command_skips_preflight;

    fn args(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn only_desktop_only_commands_skip_the_startup_snapshot() {
        assert!(command_skips_preflight(&args(&["mouse", "overlay"])));
        assert!(command_skips_preflight(&args(&[
            "--safe", "mouse", "click"
        ])));
        // 会写台账/迁移的命令必须继续跑快照
        assert!(!command_skips_preflight(&args(&["config", "set"])));
        assert!(!command_skips_preflight(&args(&["migrate"])));
        assert!(!command_skips_preflight(&args(&["serve"])));
        // 空参数（走 TUI）同样受保护
        assert!(!command_skips_preflight(&args(&[])));
        // `-p` 的值不是子命令
        assert!(!command_skips_preflight(&args(&["-p", "mouse"])));
        // argv[0] 是 exe 路径时必须被跳过，否则判断永远为假（实测踩过）
        assert!(command_skips_preflight(&args(&[
            "E:\\cargo-target\\debug\\marguerite-core.exe",
            "mouse",
            "overlay"
        ])));
    }

    /// 回归：只读健康探测绝不能再触发启动预检（预检里的保留策略会真删备份）。
    /// 事故：2026-11-17 `gateway --health` 永久删除 5 个升级备份目录（约 1.33GB）。
    #[test]
    fn read_only_health_probes_skip_the_startup_snapshot() {
        assert!(command_skips_preflight(&args(&["gateway", "--health"])));
        assert!(command_skips_preflight(&args(&["serve", "--health"])));
        assert!(command_skips_preflight(&args(&[
            "D:\\Downloads\\Marguerite\\target\\debug\\marguerite-core.exe",
            "gateway",
            "--health"
        ])));
        // 只读探测以外的网关命令仍要走预检（它们会迁移/写台账）
        assert!(!command_skips_preflight(&args(&["gateway"])));
        assert!(!command_skips_preflight(&args(&[
            "gateway", "--port", "18790"
        ])));
        // `--health` 只有挂在 gateway/serve 上才是只读探测
        assert!(!command_skips_preflight(&args(&["chat", "--health"])));
    }

    /// 回归：只读查询命令曾被完整预检拖到 47–98s（274MB / 6639 文件全量快照）。
    /// 这里钉住「只读查询跳过、写动作照跑」两侧，防止后续把写命令误放进白名单。
    #[test]
    fn read_only_queries_skip_but_writes_keep_the_startup_snapshot() {
        for argv in [
            vec!["doctor"],
            vec!["doctor", "--json"],
            vec!["capabilities"],
            vec!["capabilities", "tooling", "--json"],
            vec!["cache", "stats"],
            vec!["cache", "status"],
            vec!["games", "list"],
            vec!["mcp", "list"],
            vec!["model", "list"],
            vec!["model", "current"],
            vec!["skills", "list"],
            vec!["skills", "ranks"],
        ] {
            assert!(
                command_skips_preflight(&args(&argv)),
                "只读查询应跳过预检: {argv:?}"
            );
        }

        // 写动作一个都不能跳：会迁移 schema / 建表 / 写台账 / 改配置。
        for argv in [
            vec!["config", "set"],
            vec!["migrate"],
            vec!["serve"],
            vec!["gateway"],
            vec!["model", "use", "deepseek-v4-flash"],
            vec!["model", "add"],
            vec!["skills", "install", "https://example.com/a.yaml"],
            // 这两个名字看着只读，实际会打开 SQLite 并执行建表/幂等迁移。
            vec!["session", "list"],
            vec!["ledger", "list"],
            vec!["cache", "ratio"],
        ] {
            assert!(
                !command_skips_preflight(&args(&argv)),
                "写操作必须继续跑完整预检: {argv:?}"
            );
        }
    }
}

#[cfg(test)]
mod preflight_retention_policy_tests {
    use super::{preflight_retention_policy, RetentionPolicy};

    /// 回归：启动预检默认**只出计划**，绝不删备份（2026-11-17 两次真实数据丢失）。
    #[test]
    fn preflight_retention_defaults_to_plan_only() {
        let plan = preflight_retention_policy(false, RetentionPolicy::from_keep(Some("10")));
        assert!(plan.dry_run, "预检默认必须是 dry-run");
        let apply = preflight_retention_policy(true, RetentionPolicy::from_keep(Some("10")));
        assert!(!apply.dry_run, "显式 APPLY 才允许真删");
    }
}

pub fn startup_preflight() -> Result<PreflightReport, GuardError> {
    let paths = default_paths()?;
    let mut first = preflight(&paths)?;
    if first.repair.is_some() {
        let repair = first.repair.take();
        let mut second = preflight(&paths)?;
        second.repair = repair;
        Ok(second)
    } else {
        Ok(first)
    }
}

pub fn startup_preflight_with_progress(
    callback: ProgressCallback<'_>,
) -> Result<PreflightReport, GuardError> {
    let paths = default_paths()?;
    let started = std::time::Instant::now();
    let mut last = None;
    let report = {
        let mut forward = |progress: PreflightProgress| {
            last = Some(progress.clone());
            if progress.stage != PreflightStage::Complete {
                callback(progress);
            }
        };
        let mut first = preflight_with_progress(&paths, &mut forward)?;
        if first.repair.is_some() {
            let repair = first.repair.take();
            let mut second = preflight_with_progress(&paths, &mut forward)?;
            second.repair = repair;
            second
        } else {
            first
        }
    };
    let mut complete = last.unwrap_or(PreflightProgress {
        stage: PreflightStage::Complete,
        completed_files: 0,
        total_files: 0,
        completed_bytes: 0,
        total_bytes: 0,
        elapsed_ms: started.elapsed().as_millis() as u64,
    });
    complete.stage = PreflightStage::Complete;
    callback(complete);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    struct Fixture {
        root: PathBuf,
        config: PathBuf,
        data: PathBuf,
        python: PathBuf,
        workbench: PathBuf,
        backups: PathBuf,
    }

    impl Fixture {
        fn new(tag: &str) -> Self {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "marguerite-upgrade-guard-{tag}-{}-{id}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&root);
            let fixture = Self {
                config: root.join("config"),
                data: root.join("data"),
                python: root.join("python-state"),
                workbench: root.join("workbench-data"),
                backups: root.join("backups"),
                root,
            };
            for dir in [
                &fixture.config,
                &fixture.data,
                &fixture.python,
                &fixture.workbench,
            ] {
                std::fs::create_dir_all(dir).unwrap();
            }
            fixture
        }

        fn paths(&self) -> PreflightPaths {
            PreflightPaths::new(self.config.clone(), self.data.clone(), self.backups.clone())
                .with_source("python", self.python.clone())
                .with_source("workbench", self.workbench.clone())
        }

        fn agents(&self) -> PathBuf {
            self.data.join("agents.json")
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn sha256(path: &Path) -> String {
        hex(&Sha256::digest(std::fs::read(path).unwrap()))
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn assert_invalid_agents_never_overwritten(tag: &str, bytes: &[u8]) {
        let fixture = Fixture::new(tag);
        let agents = fixture.agents();
        std::fs::write(&agents, bytes).unwrap();
        let before = sha256(&agents);

        let result = preflight(&fixture.paths());
        let write = crate::persistence::write_json_atomic(
            &agents,
            r#"{"agents":[{"id":"main","name":"seed"}]}"#,
        );
        let after = sha256(&agents);
        eprintln!(
            "case={tag} before_sha256={before} after_sha256={after} preflight={:?} write={:?}",
            result.as_ref().map(|_| ()).map_err(|e| e.to_string()),
            write.as_ref().map(|_| ()).map_err(|e| e.to_string())
        );

        assert_eq!(before, after, "{tag}: 用户原文件字节被改写");
        let error = result.expect_err("损坏文件必须让预检失败");
        assert_eq!(error.code(), PREFLIGHT_FAILED);
        assert_eq!(mode(), GuardMode::ReadOnly);
        let write = write.expect_err("只读态不得把内置 seed 写回原文件");
        assert_eq!(write.kind(), std::io::ErrorKind::PermissionDenied);
        assert!(write.to_string().contains(READ_ONLY));
    }

    #[test]
    fn empty_agents_enters_read_only_without_seed_overwrite() {
        assert_invalid_agents_never_overwritten("empty", b"");
    }

    #[test]
    fn truncated_agents_enters_read_only_without_seed_overwrite() {
        assert_invalid_agents_never_overwritten("truncated", br#"{"agents":["#);
    }

    #[test]
    fn wrong_field_type_agents_enters_read_only_without_seed_overwrite() {
        assert_invalid_agents_never_overwritten("wrong-type", br#"{"agents":"not-an-array"}"#);
    }

    #[test]
    fn old_schema_missing_required_agents_field_never_seeds() {
        assert_invalid_agents_never_overwritten(
            "old-schema-missing-id",
            br#"{"schema_version":0,"agents":[{"name":"legacy-custom"}]}"#,
        );
    }

    #[test]
    fn unreadable_agents_enters_read_only_without_seed_overwrite() {
        let fixture = Fixture::new("unreadable");
        let agents = fixture.agents();
        let original = br#"{"agents":[{"id":"custom","name":"keep me"}]}"#;
        std::fs::write(&agents, original).unwrap();
        let before = sha256(&agents);

        #[cfg(windows)]
        let lock = {
            use std::os::windows::fs::OpenOptionsExt;
            std::fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(&agents)
                .unwrap()
        };
        #[cfg(unix)]
        let original_permissions = {
            use std::os::unix::fs::PermissionsExt;
            let permissions = std::fs::metadata(&agents).unwrap().permissions();
            std::fs::set_permissions(&agents, std::fs::Permissions::from_mode(0)).unwrap();
            permissions
        };

        let result = preflight(&fixture.paths());

        #[cfg(windows)]
        drop(lock);
        #[cfg(unix)]
        std::fs::set_permissions(&agents, original_permissions).unwrap();

        let write = crate::persistence::write_json_atomic(
            &agents,
            r#"{"agents":[{"id":"main","name":"seed"}]}"#,
        );
        let after = sha256(&agents);
        eprintln!(
            "case=unreadable before_sha256={before} after_sha256={after} preflight={:?} write={:?}",
            result.as_ref().map(|_| ()).map_err(|e| e.to_string()),
            write.as_ref().map(|_| ()).map_err(|e| e.to_string())
        );

        assert_eq!(before, after, "读取失败后不得覆盖原文件");
        assert_eq!(
            result.expect_err("读取失败必须预检失败").code(),
            PREFLIGHT_FAILED
        );
        assert_eq!(mode(), GuardMode::ReadOnly);
        let write = write.expect_err("只读恢复态必须拒绝 seed/save");
        assert_eq!(write.kind(), std::io::ErrorKind::PermissionDenied);
        assert!(write.to_string().contains(READ_ONLY));
    }

    #[test]
    fn fresh_install_gets_verified_empty_backup_and_can_initialize() {
        let fixture = Fixture::new("fresh");
        let report = preflight(&fixture.paths()).expect("全新安装必须允许初始化");
        assert_eq!(report.file_count, 0);
        assert!(report.manifest_path.is_file());
        assert_eq!(verify_backup(&report.backup_dir).unwrap(), 0);
        assert_eq!(mode(), GuardMode::Ready);

        crate::persistence::write_json_atomic(&fixture.agents(), r#"{"agents":[]}"#)
            .expect("预检成功后必须能正常写盘");
        assert!(fixture.agents().is_file());
    }

    #[test]
    fn healthy_legacy_agents_can_backup_and_continue_writing() {
        let fixture = Fixture::new("healthy-legacy");
        let original =
            r#"{"agents":[{"id":"legacy-custom","name":"保留自定义智能体"}]}"#.as_bytes();
        std::fs::write(fixture.agents(), original).unwrap();
        let before = sha256(&fixture.agents());

        let report = preflight(&fixture.paths()).expect("健康旧数据必须放行升级");
        assert!(report.file_count >= 1);
        assert_eq!(
            verify_backup(&report.backup_dir).unwrap(),
            report.file_count
        );
        assert_eq!(mode(), GuardMode::Ready);

        crate::persistence::write_json_atomic(
            &fixture.data.join("migration-output.json"),
            r#"{"migrated":true}"#,
        )
        .expect("健康旧数据的迁移写盘不得被误伤");
        assert_eq!(sha256(&fixture.agents()), before);
    }

    #[test]
    fn backup_manifest_detects_tampering() {
        let fixture = Fixture::new("tamper");
        std::fs::write(fixture.config.join("config.yaml"), "model: {}\n").unwrap();
        let report = preflight(&fixture.paths()).unwrap();
        let backup_file = report.backup_dir.join("config/config.yaml");
        std::fs::write(&backup_file, "tampered").unwrap();

        assert_eq!(
            verify_backup(&report.backup_dir).unwrap_err().code(),
            PREFLIGHT_FAILED
        );
    }

    #[test]
    fn backup_restores_every_file_byte_for_byte_and_sqlite_opens() {
        let fixture = Fixture::new("restore");
        std::fs::write(fixture.agents(), br#"{"agents":[{"id":"custom"}]}"#).unwrap();
        std::fs::create_dir_all(fixture.data.join("workspaces/bot-a")).unwrap();
        std::fs::write(
            fixture.data.join("workspaces/bot-a/sentinel.txt"),
            b"bot workspace sentinel\n",
        )
        .unwrap();
        std::fs::write(fixture.workbench.join("memory.jsonl"), br#"{"id":"m1"}"#).unwrap();
        std::fs::write(
            fixture.workbench.join("kb.jsonl"),
            br#"{"id":"chunk_0","text":"keep"}"#,
        )
        .unwrap();

        let db_path = fixture.python.join("agents/main/memory.db");
        std::fs::create_dir_all(db_path.parent().unwrap()).unwrap();
        let db = rusqlite::Connection::open(&db_path).unwrap();
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
             INSERT INTO meta VALUES('schema_version', 'v2');",
        )
        .unwrap();

        let report = preflight(&fixture.paths()).expect("备份含 WAL 的 SQLite 必须成功");
        assert!(
            report.file_count >= 6,
            "DB、WAL/SHM、bot 与 workbench 都要纳入"
        );
        assert_eq!(
            verify_backup(&report.backup_dir).unwrap(),
            report.file_count
        );
        let backup_db = report.backup_dir.join("python/agents/main/memory.db");
        let check = rusqlite::Connection::open_with_flags(
            &backup_db,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
        )
        .unwrap();
        let integrity: String = check
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .unwrap();
        assert_eq!(integrity, "ok");

        let restored = fixture.root.join("restored");
        assert_eq!(
            restore_backup(&report.backup_dir, &restored).unwrap(),
            report.file_count
        );
        assert_eq!(
            std::fs::read(restored.join("data/agents.json")).unwrap(),
            std::fs::read(fixture.agents()).unwrap()
        );
        assert_eq!(
            std::fs::read(restored.join("data/workspaces/bot-a/sentinel.txt")).unwrap(),
            b"bot workspace sentinel\n"
        );
        let restored_db = restored.join("python/agents/main/memory.db");
        assert_eq!(
            sha256(&restored_db),
            sha256(&backup_db),
            "SQLite 还原件必须与验证过的一致性备份逐字节相同"
        );
        verify_sqlite(&restored_db).expect("DB 与 WAL 一并还原后仍必须可打开且一致");
        drop(db);
    }

    #[test]
    fn invalid_plan_snapshot_preserves_source_and_writes_no_marker() {
        let fixture = Fixture::new("invalid-plan");
        let path = fixture.data.join("plans.json");
        std::fs::write(&path, br#"{"revisions":"not-an-array","runs":[]}"#).unwrap();
        let before = sha256(&path);

        let error = preflight(&fixture.paths()).expect_err("坏计划快照必须阻断迁移");
        assert_eq!(error.code(), PREFLIGHT_FAILED);
        assert_eq!(mode(), GuardMode::ReadOnly);
        assert_eq!(sha256(&path), before);
        assert!(!fixture.data.join(".plans-legacy-migrated").exists());
        assert!(!fixture.data.join("plans/legacy.json").exists());
    }

    #[test]
    fn p0_default_overwrite_family_all_fail_closed() {
        let cases: Vec<(&str, &str, &str, &[u8])> = vec![
            (
                "pages",
                "data",
                "knowledge-pages.json",
                br#"{"next_id":0,"pages":[]}"#,
            ),
            (
                "facts",
                "config",
                "memory/cross_project_facts.jsonl",
                br#"{"id":1}"#,
            ),
            (
                "synapse",
                "data",
                "memory/synapse.json",
                br#"{"edges":"bad"}"#,
            ),
            ("workspaces", "data", "workspaces.json", br#"{}"#),
            ("teams", "data", "team_compositions.json", br#"{}"#),
            (
                "local-models",
                "config",
                "local_models.json",
                br#"{"managed":[]}"#,
            ),
            ("pins", "config", "assistant_pins.json", br#"{"items":{}}"#),
            ("pet", "data", "pet_state.json", br#"{"mood":"idle"}"#),
            (
                "workbench-kb",
                "workbench",
                "kb.jsonl",
                b"{\"id\":1}\nnot-json\n",
            ),
        ];
        for (tag, root, relative, bytes) in cases {
            let fixture = Fixture::new(tag);
            let base = match root {
                "config" => &fixture.config,
                "data" => &fixture.data,
                "workbench" => &fixture.workbench,
                _ => panic!("未知测试根"),
            };
            let path = base.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, bytes).unwrap();
            let before = sha256(&path);
            let error = preflight(&fixture.paths()).expect_err(tag);
            assert_eq!(error.code(), PREFLIGHT_FAILED, "{tag}");
            assert_eq!(mode(), GuardMode::ReadOnly, "{tag}");
            assert_eq!(sha256(&path), before, "{tag}: 原文件被改写");
        }
    }

    /// 磁盘满（备份清单写入阶段）必须显式失败，且不得留下半截 manifest.json。
    #[test]
    fn enospc_during_manifest_write_fails_and_leaves_no_partial_manifest() {
        let fixture = Fixture::new("enospc-manifest");
        std::fs::create_dir_all(&fixture.data).unwrap();
        std::fs::write(fixture.data.join("notes.json"), br#"{"ok":true}"#).unwrap();

        {
            let _guard = crate::persistence::fault_inject::arm(
                crate::persistence::fault_inject::FaultPoint::SchemaManifestWrite,
            );
            let error = preflight(&fixture.paths()).expect_err("磁盘满不得静默成功");
            assert_eq!(error.code(), PREFLIGHT_FAILED);
            assert!(error.to_string().contains("ENOSPC"), "{error}");
        }

        let mut manifests = Vec::new();
        collect_named(&fixture.backups, "manifest.json", &mut manifests);
        assert!(
            manifests.is_empty(),
            "失败后不得留下任何 manifest.json: {manifests:?}"
        );

        // 解除注入后重试必须成功，并写出可被 verify_backup 读回的完整清单。
        let report = preflight(&fixture.paths()).expect("解除注入后备份应成功");
        assert!(report.manifest_path.exists(), "重试必须真正落盘清单");
        let files = verify_backup(&report.backup_dir).expect("清单必须可校验");
        assert!(files > 0);
    }

    fn collect_named(dir: &Path, name: &str, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            if path.file_name().is_some_and(|value| value == name) {
                out.push(path);
            } else if path.is_dir() {
                collect_named(&path, name, out);
            }
        }
    }

    #[test]
    fn python_memory_old_index_version_never_drops_original_tables() {
        let fixture = Fixture::new("python-old-memory");
        let path = fixture.python.join("agents/main/memory.db");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute_batch(
            "CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE chunks(id TEXT PRIMARY KEY, text TEXT);
             INSERT INTO meta VALUES('memory_index_meta_v1', 'v1');
             INSERT INTO chunks VALUES('c1', 'keep');",
        )
        .unwrap();
        drop(db);
        let before = sha256(&path);

        let error = preflight(&fixture.paths()).expect_err("旧索引版本必须阻止破坏性重建");
        assert_eq!(error.code(), PREFLIGHT_FAILED);
        assert_eq!(mode(), GuardMode::ReadOnly);
        assert_eq!(sha256(&path), before, "预检不得改变原始 memory.db 字节");
        let db = open_sqlite_read_only(&path).unwrap();
        let chunks: i64 = db
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='chunks'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(chunks, 1, "chunks 表不得被 DROP");
        let version: String = db
            .query_row(
                "SELECT value FROM meta WHERE key='memory_index_meta_v1'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(version, "v1");
    }

    #[test]
    fn preflight_error_exposes_verified_recovery_paths() {
        let fixture = Fixture::new("recovery-info");
        std::fs::write(fixture.agents(), b"").unwrap();
        let error = preflight(&fixture.paths()).expect_err("坏数据必须进入恢复态");
        let recovery = error.recovery();
        assert!(recovery.backup_verified);
        let backup_dir = recovery.backup_dir.as_ref().expect("实际备份目录");
        let manifest = recovery.manifest_path.as_ref().expect("实际清单路径");
        assert!(backup_dir.is_dir());
        assert!(manifest.is_file());
        assert_eq!(manifest.parent(), Some(backup_dir.as_path()));
        assert_eq!(mode(), GuardMode::ReadOnly);
    }

    fn create_fts_db(path: &Path, drift: bool) {
        let db = rusqlite::Connection::open(path).unwrap();
        db.execute_batch(
            "CREATE TABLE docs(id INTEGER PRIMARY KEY, text TEXT NOT NULL);
             CREATE VIRTUAL TABLE docs_fts USING fts5(text, content='docs', content_rowid='id');
             INSERT INTO docs VALUES(1,'alpha'),(2,'beta'),(3,'gamma');
             INSERT INTO docs_fts(docs_fts) VALUES('rebuild');",
        )
        .unwrap();
        if drift {
            db.execute(
                "DELETE FROM docs_fts_data WHERE id=(SELECT max(id) FROM docs_fts_data)",
                [],
            )
            .unwrap();
        }
    }

    fn manifest_json(path: &Path) -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    fn backup_directory_count(root: &Path) -> usize {
        std::fs::read_dir(root)
            .map(|entries| {
                entries
                    .filter_map(Result::ok)
                    .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
                    .count()
            })
            .unwrap_or(0)
    }

    #[test]
    fn fts_drift_is_cold_backed_up_rebuilt_and_preserves_rows() {
        let fixture = Fixture::new("fts-drift-repair");
        let path = fixture.data.join("drift.db");
        create_fts_db(&path, true);
        let corrupted = std::fs::read(&path).unwrap();

        let report = preflight(&fixture.paths()).expect("FTS 漂移应在冷备份后自动修复");
        let cold = report.backup_dir.join("data/drift.db");
        assert_eq!(
            std::fs::read(cold).unwrap(),
            corrupted,
            "必须保留损坏库原始字节"
        );
        let manifest = manifest_json(&report.manifest_path);
        assert_eq!(manifest["backup_complete"], true);
        assert_eq!(manifest["backup_verified"], false);
        assert_eq!(manifest["repair_attempted"], true);
        assert_eq!(manifest["repair_step"], "L2");
        assert_eq!(manifest["repair_rows_before"], 3);
        assert_eq!(manifest["repair_rows_after"], 3);
        assert!(manifest["reason"]
            .as_str()
            .unwrap()
            .contains("integrity_check_failed"));

        let db = rusqlite::Connection::open(&path).unwrap();
        let integrity: String = db
            .query_row("PRAGMA integrity_check", [], |row| row.get(0))
            .unwrap();
        assert_eq!(integrity, "ok");
        db.execute(
            "INSERT INTO docs_fts(docs_fts) VALUES('integrity-check')",
            [],
        )
        .unwrap();
        assert_eq!(
            db.query_row("SELECT count(*) FROM docs", [], |row| row.get::<_, i64>(0))
                .unwrap(),
            3
        );
        assert_eq!(
            db.query_row("SELECT count(*) FROM docs_fts", [], |row| row
                .get::<_, i64>(0))
                .unwrap(),
            3
        );
    }

    #[test]
    fn healthy_external_content_fts_is_not_blocked_by_read_only_false_positive() {
        let fixture = Fixture::new("healthy-fts");
        create_fts_db(&fixture.data.join("healthy.db"), false);

        let report = preflight(&fixture.paths()).expect("健康 FTS 不得因只读检查误拦");
        let manifest = manifest_json(&report.manifest_path);
        assert_eq!(manifest["backup_complete"], true);
        assert_eq!(manifest["backup_verified"], true);
        assert_eq!(manifest["repair_attempted"], false);
    }

    #[test]
    fn unrepairable_sqlite_keeps_cold_backup_and_fails_closed() {
        let fixture = Fixture::new("unrepairable-sqlite");
        let path = fixture.data.join("broken.db");
        let original = b"not a sqlite database";
        std::fs::write(&path, original).unwrap();

        let error = preflight(&fixture.paths()).expect_err("不可修复库必须保持只读");
        let recovery = error.recovery();
        let backup_dir = recovery.backup_dir.as_ref().unwrap();
        let manifest_path = recovery.manifest_path.as_ref().unwrap();
        assert_eq!(
            std::fs::read(backup_dir.join("data/broken.db")).unwrap(),
            original
        );
        let manifest = manifest_json(manifest_path);
        assert_eq!(manifest["backup_complete"], true);
        assert_eq!(manifest["backup_verified"], false);
        assert!(manifest["reason"].as_str().is_some());
        assert_eq!(mode(), GuardMode::ReadOnly);
        assert_eq!(std::fs::read(&path).unwrap(), original);
    }

    #[test]
    fn repaired_preflight_is_idempotent_and_reuses_cold_backup() {
        let fixture = Fixture::new("repair-idempotent");
        let path = fixture.data.join("drift.db");
        create_fts_db(&path, true);

        let first = preflight(&fixture.paths()).expect("第一次应修复");
        let repaired_hash = sha256(&path);
        assert_eq!(backup_directory_count(&fixture.backups), 1);
        let second = preflight(&fixture.paths()).expect("第二次应复用已验证状态");

        assert_eq!(second.backup_dir, first.backup_dir);
        assert_eq!(backup_directory_count(&fixture.backups), 1);
        assert_eq!(sha256(&path), repaired_hash, "第二次不得重复 rebuild");
    }

    #[test]
    fn repair_row_decrease_is_rejected_and_cold_bytes_are_restored() {
        let fixture = Fixture::new("repair-row-decrease");
        let path = fixture.data.join("rows.db");
        create_fts_db(&path, false);
        let cold = fixture.root.join("cold.db");
        std::fs::copy(&path, &cold).unwrap();
        let original = std::fs::read(&path).unwrap();
        let mut hook = |db: &rusqlite::Connection, step: RepairStep| {
            if step == RepairStep::L1 {
                db.execute("DELETE FROM docs WHERE id=3", [])
                    .map_err(|error| GuardError::preflight(error.to_string()))?;
            }
            Ok(())
        };

        let (outcome, error) = repair_sqlite_with_hook(&path, &cold, &mut hook);
        assert!(error.is_some(), "行数下降必须判失败");
        assert!(!outcome.verified);
        assert_eq!(outcome.rows_before, 3);
        assert_eq!(outcome.rows_after, 2);
        assert_eq!(
            std::fs::read(&path).unwrap(),
            original,
            "必须回退到冷字节备份"
        );
    }

    #[test]
    fn backup_directory_cannot_live_inside_a_source_root() {
        let fixture = Fixture::new("recursive");
        let paths = PreflightPaths::new(
            fixture.config.clone(),
            fixture.data.clone(),
            fixture.config.join("backups"),
        );
        let error = preflight(&paths).expect_err("备份目录落入源目录必须拒绝，防止递归自吞");
        assert_eq!(error.code(), PREFLIGHT_FAILED);
        assert_eq!(mode(), GuardMode::ReadOnly);
    }

    #[test]
    fn sidecars_may_disappear_after_sqlite_validation() {
        let fixture = Fixture::new("sidecar-lifecycle");
        let path = fixture.config.join("sessions.db");
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute_batch(
            "PRAGMA journal_mode=WAL;
             CREATE TABLE sessions(id INTEGER PRIMARY KEY, value TEXT NOT NULL);
             INSERT INTO sessions(value) VALUES('keep');",
        )
        .unwrap();
        let wal = path_with_suffix(&path, "-wal");
        let shm = path_with_suffix(&path, "-shm");
        assert!(wal.is_file() && shm.is_file());
        let saved_wal = fixture.root.join("saved.wal");
        let saved_shm = fixture.root.join("saved.shm");
        std::fs::copy(&wal, &saved_wal).unwrap();
        std::fs::copy(&shm, &saved_shm).unwrap();
        drop(db);
        std::fs::copy(&saved_wal, &wal).unwrap();
        std::fs::copy(&saved_shm, &shm).unwrap();

        let report =
            preflight(&fixture.paths()).expect("SQLite 校验删除 WAL/SHM 后，后置源校验仍必须成功");
        assert!(report.manifest_path.is_file());
    }

    #[test]
    fn backup_excludes_rebuildable_paths_and_records_stats() {
        let fixture = Fixture::new("backup-scope");
        for (relative, bytes) in [
            ("webui/dist/assets/app.js", b"rebuildable".as_slice()),
            ("logs/startup.log", b"log".as_slice()),
            (
                ".sandbox-upgrade-snapshot/state/note.txt",
                b"snapshot".as_slice(),
            ),
            ("memory/keep.json", br#"{"keep":true}"#.as_slice()),
            ("user/keep.txt", b"user data".as_slice()),
        ] {
            let path = fixture.data.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }

        let report = preflight(&fixture.paths()).expect("排除可重建文件后仍应允许启动");
        assert!(!report
            .backup_dir
            .join("data/webui/dist/assets/app.js")
            .exists());
        assert!(!report.backup_dir.join("data/logs/startup.log").exists());
        assert!(!report
            .backup_dir
            .join("data/.sandbox-upgrade-snapshot/state/note.txt")
            .exists());
        assert!(report.backup_dir.join("data/memory/keep.json").is_file());
        assert!(report.backup_dir.join("data/user/keep.txt").is_file());
        let manifest = manifest_json(&report.manifest_path);
        assert_eq!(manifest["version"], 2);
        assert_eq!(manifest["engine_version"], env!("CARGO_PKG_VERSION"));
        let excluded = manifest["excluded"].as_array().unwrap();
        assert!(excluded
            .iter()
            .any(|item| item["rule"] == "webui-artifacts"));
        assert!(excluded.iter().any(|item| item["rule"] == "logs"));
        assert!(excluded
            .iter()
            .any(|item| item["rule"] == "sandbox-upgrade-snapshot"));
        assert!(excluded
            .iter()
            .all(|item| item["file_count"].as_u64().unwrap_or(0) > 0));
    }

    #[test]
    fn wal_entry_missing_from_backup_is_rejected() {
        let fixture = Fixture::new("missing-wal-backup");
        let path = fixture.config.join("sessions.db");
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute_batch("CREATE TABLE sessions(id INTEGER PRIMARY KEY);")
            .unwrap();
        drop(db);
        let report = preflight(&fixture.paths()).unwrap();
        let mut manifest = manifest_json(&report.manifest_path);
        let entry = manifest["files"][0].clone();
        let mut wal = entry;
        wal["relative"] = "sessions.db-wal".into();
        wal["kind"] = "file".into();
        wal["source_size"] = 0.into();
        wal["backup_size"] = 0.into();
        wal["source_sha256"] = hex(&Sha256::digest([])).into();
        wal["backup_sha256"] = hex(&Sha256::digest([])).into();
        manifest["files"].as_array_mut().unwrap().push(wal);
        std::fs::write(
            &report.manifest_path,
            serde_json::to_vec_pretty(&manifest).unwrap(),
        )
        .unwrap();

        assert!(verify_backup(&report.backup_dir).is_err());
    }

    #[test]
    fn failed_sqlite_repair_is_explicitly_marked() {
        let fixture = Fixture::new("repair-status");
        let path = fixture.data.join("broken.db");
        std::fs::write(&path, b"not a sqlite database").unwrap();

        let error = preflight(&fixture.paths()).expect_err("坏库必须失败关闭");
        let manifest = manifest_json(error.recovery().manifest_path.as_ref().unwrap());
        assert_eq!(manifest["repair_status"], "attempted_failed");
    }

    #[test]
    fn manifest_reason_explains_cold_backup_writer_policy() {
        let fixture = Fixture::new("manifest-cold-reason");
        let report = preflight(&fixture.paths()).expect("健康空目录应生成清单");
        let manifest = manifest_json(&report.manifest_path);
        let reason = manifest["reason"].as_str().unwrap();
        assert!(reason.contains("SQLite Online Backup API"));
        assert!(reason.contains("外部持续写入"));
    }

    // ---- 保留策略：可注入形态 + 默认行为对照 ----

    fn write_backup(root: &Path, name: &str, created_at_ms: i64, bytes: usize) {
        let dir = root.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("payload.bin"), vec![0u8; bytes]).unwrap();
        std::fs::write(
            dir.join("manifest.json"),
            format!(r#"{{"version":2,"created_at_ms":{created_at_ms},"files":[]}}"#),
        )
        .unwrap();
    }

    fn backup_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "marguerite-retention-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn remaining(root: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(root)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.file_type().map(|kind| kind.is_dir()).unwrap_or(false))
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// 改造前算法的逐字复刻（常量写死、不看环境），用来做「同一夹具的删除集合对比」。
    fn legacy_removal_set(complete: &[(String, i64, u64)], free: u64) -> Vec<String> {
        let mut total_bytes: u64 = complete.iter().map(|(_, _, bytes)| *bytes).sum();
        let mut removals: Vec<String> = Vec::new();
        let mut planned: HashSet<usize> = HashSet::new();
        if free < RETAIN_LOW_SPACE_BYTES {
            let mut projected = free;
            for index in (RETAIN_MIN_KEEP..complete.len()).rev() {
                if projected >= RETAIN_LOW_SPACE_BYTES {
                    break;
                }
                removals.push(complete[index].0.clone());
                planned.insert(index);
                projected = projected.saturating_add(complete[index].2);
                total_bytes = total_bytes.saturating_sub(complete[index].2);
            }
        }
        let now_ms = chrono::Utc::now().timestamp_millis();
        for (index, (name, created_at_ms, bytes)) in complete.iter().enumerate() {
            if index < RETAIN_MIN_KEEP || planned.contains(&index) {
                continue;
            }
            let too_many = index >= RETAIN_MAX_BACKUPS;
            let too_old = now_ms.saturating_sub(*created_at_ms) > RETAIN_MAX_AGE_MS;
            let too_large = total_bytes > RETAIN_MAX_BYTES;
            if too_many || too_old || too_large {
                removals.push(name.clone());
                total_bytes = total_bytes.saturating_sub(*bytes);
            }
        }
        removals.sort();
        removals
    }

    fn fixture_backups(count: usize, tag: &str) -> (PathBuf, Vec<(String, i64, u64)>) {
        let root = backup_root(tag);
        let now_ms = chrono::Utc::now().timestamp_millis();
        let mut rows = Vec::new();
        for index in 0..count {
            let name = format!("upgrade-{index:02}-0");
            // index 0 最新，序号越大越旧；间距 1 分钟，全部落在 30 天内。
            let created = now_ms - (index as i64) * 60_000;
            write_backup(&root, &name, created, 16);
            rows.push((name, created, 16));
        }
        // complete 必须按 created_at_ms 倒序，与 prune 内部的排序一致。
        rows.sort_by_key(|row| std::cmp::Reverse(row.1));
        (root, rows)
    }

    #[test]
    fn keep_env_values_are_parsed_explicitly() {
        assert_eq!(parse_keep(None), KeepOverride::Unset);
        assert_eq!(parse_keep(Some("")), KeepOverride::Invalid);
        assert_eq!(parse_keep(Some("  ")), KeepOverride::Invalid);
        assert_eq!(parse_keep(Some("0")), KeepOverride::Keep(0));
        assert_eq!(parse_keep(Some(" 7 ")), KeepOverride::Keep(7));
        assert_eq!(parse_keep(Some("-1")), KeepOverride::Invalid);
        assert_eq!(parse_keep(Some("2.5")), KeepOverride::Invalid);
        assert_eq!(parse_keep(Some("ten")), KeepOverride::Invalid);
        // 非法值回退默认，不解释成「关闭清理」。
        assert_eq!(
            RetentionPolicy::from_keep(Some("ten")).max_backups,
            RETAIN_MAX_BACKUPS
        );
        assert_eq!(RetentionPolicy::from_keep(Some("4")).max_backups, 4);
        assert_eq!(RetentionPolicy::from_keep(None), RetentionPolicy::default());
    }

    #[test]
    fn default_policy_removal_set_matches_legacy_algorithm() {
        let (root, rows) = fixture_backups(11, "default-11");
        // 不读宿主剩余空间：低于 2 GiB 时低空间分支会多删，测试会随磁盘状态飘。
        // low_space_bytes=0 关掉该分支，legacy 对照按“无压力”建模。
        let free = u64::MAX;
        let policy = RetentionPolicy {
            low_space_bytes: 0,
            ..Default::default()
        };

        let report = prune_backups_with(&root, &policy);
        let actual = remaining(&root);
        let legacy = legacy_removal_set(&rows, free);
        let expected: Vec<String> = rows
            .iter()
            .map(|row| row.0.clone())
            .filter(|name| !legacy.contains(name))
            .collect();

        assert_eq!(legacy, vec!["upgrade-10-0".to_string()]);
        assert_eq!(actual, expected);
        assert_eq!(report.removed_backups, legacy.len());
        assert_eq!(report.kept_backups, 10);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn keep_override_limits_how_many_survive() {
        let (root, _rows) = fixture_backups(5, "keep-2");
        let policy = RetentionPolicy::from_keep(Some("2"));
        let report = prune_backups_with(&root, &policy);
        assert_eq!(
            remaining(&root),
            vec!["upgrade-00-0".to_string(), "upgrade-01-0".to_string()]
        );
        assert_eq!(report.removed_backups, 3);
        assert_eq!(report.kept_backups, 2);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn keep_zero_disables_pruning_instead_of_deleting_everything() {
        let (root, rows) = fixture_backups(11, "keep-0");
        // 再放一份「满 24 小时的无 manifest 残片」，确认关闭时连残片也不动。
        let orphan = root.join("upgrade-orphan-0");
        std::fs::create_dir_all(&orphan).unwrap();
        std::fs::write(orphan.join("payload.bin"), vec![0u8; 8]).unwrap();
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(25 * 60 * 60);
        std::fs::File::options()
            .write(true)
            .open(orphan.join("payload.bin"))
            .unwrap()
            .set_modified(old)
            .unwrap();

        let report = prune_backups_with(&root, &RetentionPolicy::from_keep(Some("0")));
        assert_eq!(
            remaining(&root).len(),
            rows.len() + 1,
            "关闭清理时一个目录都不该少"
        );
        assert_eq!(report.removed_backups, 0);
        assert_eq!(report.removed_orphans, 0);
        assert_eq!(report.freed_bytes, 0);
        assert_eq!(report.kept_backups, rows.len());
        assert!(!root.join("retention.log").exists(), "关闭时不该写删除清单");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn dry_run_env_values_are_parsed_explicitly() {
        assert_eq!(parse_dry_run("1"), Some(true));
        assert_eq!(parse_dry_run(" TRUE "), Some(true));
        assert_eq!(parse_dry_run("on"), Some(true));
        assert_eq!(parse_dry_run("0"), Some(false));
        assert_eq!(parse_dry_run("off"), Some(false));
        assert_eq!(parse_dry_run(""), None);
        assert_eq!(parse_dry_run("ture"), None);
        assert!(!RetentionPolicy::default().dry_run);
        assert_eq!(
            RetentionPolicy::default().max_removals_per_run,
            RETAIN_MAX_REMOVALS_PER_RUN
        );
    }

    #[test]
    fn dry_run_writes_plan_and_deletes_nothing() {
        let (root, rows) = fixture_backups(11, "dry-run");
        let policy = RetentionPolicy {
            dry_run: true,
            // 磁盘低压时分支会“删到阈值以上”，与 dry-run 的「只计划 1 份」断言无关，关掉。
            low_space_bytes: 0,
            ..Default::default()
        };

        let report = prune_backups_with(&root, &policy);

        assert_eq!(
            remaining(&root).len(),
            rows.len(),
            "dry-run 必须一个目录都不少"
        );
        assert_eq!(report.planned_backups, 1);
        assert_eq!(report.removed_backups, 0);
        assert_eq!(report.removed_orphans, 0);
        assert_eq!(report.freed_bytes, 0);
        assert_eq!(report.kept_backups, rows.len());
        assert!(
            !root.join("retention.log").exists(),
            "dry-run 不能写「已执行」清单"
        );

        let plan = std::fs::read_to_string(root.join("retention.plan.log")).unwrap();
        let lines: Vec<&str> = plan
            .lines()
            .filter(|line| line.starts_with("remove path="))
            .collect();
        assert_eq!(lines.len(), 1);
        assert!(lines[0].contains("upgrade-10-0"), "计划里应是那份最旧备份");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn removal_cap_defers_excess_to_next_launch() {
        let (root, _rows) = fixture_backups(35, "cap-20");
        // 同上：避免磁盘剩余空间把计划集从 25 份推到 32 份，令单次上限断言失真。
        let policy = RetentionPolicy {
            low_space_bytes: 0,
            ..Default::default()
        };
        let report = prune_backups_with(&root, &policy);

        assert_eq!(report.removed_backups, 20);
        assert_eq!(report.skipped_by_cap, 5);
        assert_eq!(report.kept_backups, 15);

        let mut expected: Vec<String> = (0..10)
            .map(|index| format!("upgrade-{index:02}-0"))
            .collect();
        expected.extend((30..35).map(|index| format!("upgrade-{index:02}-0")));
        expected.sort();
        assert_eq!(
            remaining(&root),
            expected,
            "先删最旧的 20 份，最新 5 份超限项留到下次"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn low_space_deletions_survive_the_cap() {
        let (root, _rows) = fixture_backups(25, "cap-low-space");
        // 把阈值抬到 u64::MAX，强制走「低空间优先」分支（本机不可能真有这么多空闲）。
        let policy = RetentionPolicy {
            low_space_bytes: u64::MAX,
            max_removals_per_run: 5,
            dry_run: true,
            ..Default::default()
        };

        let report = prune_backups_with(&root, &policy);

        assert_eq!(report.planned_backups, 5);
        assert_eq!(remaining(&root).len(), 25, "dry-run 不删任何目录");
        let plan = std::fs::read_to_string(root.join("retention.plan.log")).unwrap();
        let planned: Vec<&str> = plan
            .lines()
            .filter(|line| line.starts_with("remove path="))
            .collect();
        assert_eq!(planned.len(), 5);
        assert!(
            planned.iter().all(|line| line.contains("可用空间不足")),
            "上限截断后留下的应全是「腾空间」条目"
        );
        for index in 20..25 {
            let name = format!("upgrade-{index:02}-0");
            assert!(
                planned.iter().any(|line| line.contains(&name)),
                "应优先计划删除最旧的 {name}"
            );
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// 回归（2026-11-19）：数据目录里存在**符号链接**时，升级预检必须仍然成功。
    ///
    /// 原实现在 `collect_dir_at` 里对符号链接直接 `return Err(...)`，后果是
    /// **一个无关的链接就让整个桌面端无法启动**——GUI 卡在「数据恢复」页、
    /// 内嵌网关不启动、18790 不监听，而 `marguerite doctor` 却 10/10 全绿
    /// （doctor 明确跳过启动快照），两边结论矛盾、用户完全无法自查。
    ///
    /// 真实现场：`AppData\Local\Marguerite\_blender_link`（前序任务建的 Blender 链接）。
    ///
    /// 修复后的语义：**跳过**符号链接（不递归进去、不复制其内容，安全目标不变），
    /// 并记入 manifest 的 excluded 留痕，备份与启动都继续。
    #[test]
    fn symlink_in_data_dir_does_not_block_preflight() {
        let fixture = Fixture::new("symlink-skip");
        std::fs::write(
            fixture.data.join("agents.json"),
            b"{\"agents\":[],\"version\":1}",
        )
        .unwrap();

        // 建一个指向目录的符号链接（Windows 需开发者模式或管理员；无权限则跳过该用例）。
        let target = fixture.root.join("blender-target");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("big.bin"), vec![7u8; 1024]).unwrap();
        let link = fixture.data.join("tool_link");
        let created = std::os::windows::fs::symlink_dir(&target, &link)
            .or_else(|_| std::os::windows::fs::symlink_file(target.join("big.bin"), &link));
        if created.is_err() {
            eprintln!("跳过：当前环境无创建符号链接权限（Windows 开发者模式/管理员）");
            return;
        }

        let report = preflight_with_progress(&fixture.paths(), &mut |_| {});

        assert!(
            report.is_ok(),
            "符号链接不得阻断预检：{:?}",
            report.err().map(|e| e.to_string())
        );
        // 链接指向的内容不得被复制进备份（安全目标：不越界递归）。
        let backup_dir = report.expect("预检应成功").backup_dir;
        let copied = collect_backup_relatives(&backup_dir);
        assert!(
            !copied.iter().any(|p| p.contains("tool_link")),
            "符号链接及其目标不得进入备份，实际备份了：{copied:?}"
        );
    }

    /// 收集备份目录下的全部相对路径（用于断言「某项没被复制」）。
    fn collect_backup_relatives(root: &Path) -> Vec<String> {
        fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) {
            let Ok(entries) = std::fs::read_dir(dir) else {
                return;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    walk(&path, base, out);
                } else if let Ok(rel) = path.strip_prefix(base) {
                    out.push(rel.to_string_lossy().replace('\\', "/"));
                }
            }
        }
        let mut out = Vec::new();
        walk(root, root, &mut out);
        out
    }
}
