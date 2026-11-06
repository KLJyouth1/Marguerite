//! 升级前一致性备份与失败关闭的写闸门。

use rusqlite::OptionalExtension;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
#[cfg(not(test))]
use std::sync::atomic::AtomicU8;
use std::sync::atomic::{AtomicU64, Ordering};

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
        }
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
    if has("node_modules") || has("__pycache__") || has("target") {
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
    None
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
    let entries = std::fs::read_dir(directory)
        .map_err(|e| GuardError::preflight(format!("读取目录失败 {}: {e}", directory.display())))?;
    for entry in entries {
        let entry = entry.map_err(|e| {
            GuardError::preflight(format!("枚举目录失败 {}: {e}", directory.display()))
        })?;
        let path = entry.path();
        let file_type = entry.file_type().map_err(|e| {
            GuardError::preflight(format!("读取文件类型失败 {}: {e}", path.display()))
        })?;
        if file_type.is_symlink() {
            return Err(GuardError::preflight(format!(
                "备份源含符号链接/联接，拒绝越界递归: {}",
                path.display()
            )));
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
                    GuardError::preflight(format!("读取文件大小失败 {}: {e}", path.display()))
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
        let read = file
            .read(&mut buffer)
            .map_err(|e| GuardError::preflight(format!("读取文件失败 {}: {e}", path.display())))?;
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

fn backup_file(
    file: &CollectedFile,
    backup_dir: &Path,
) -> Result<Option<ManifestEntry>, GuardError> {
    let relative = manifest_relative(&file.relative)?;
    let destination = backup_dir.join(&file.root).join(&file.relative);
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            GuardError::preflight(format!("创建备份目录失败 {}: {e}", parent.display()))
        })?;
    }
    let Some((source_size, source_sha256)) = hash_file_if_present(&file.source)? else {
        if is_sqlite_sidecar(&file.source) {
            return Ok(None);
        }
        return Err(if is_sqlite(&file.source) {
            GuardError::sqlite(format!(
                "读取已有 SQLite 存储失败 {}: 文件不存在",
                file.source.display()
            ))
        } else {
            GuardError::preflight(format!(
                "读取已有存储失败 {}: 文件不存在",
                file.source.display()
            ))
        });
    };
    let kind = if is_sqlite(&file.source) {
        "sqlite"
    } else {
        "file"
    };
    // 任何 SQL 校验/修复之前，所有文件（含 DB/WAL/SHM）先做冷字节复制。
    if let Err(error) = std::fs::copy(&file.source, &destination) {
        if is_sqlite_sidecar(&file.source) && error.kind() == std::io::ErrorKind::NotFound {
            return Ok(None);
        }
        return Err(GuardError::preflight(format!(
            "冷字节备份失败 {} → {}: {error}",
            file.source.display(),
            destination.display()
        )));
    }
    if let Some((after_size, after_sha256)) = hash_file_if_present(&file.source)? {
        if (source_size, &source_sha256) != (after_size, &after_sha256) {
            return Err(GuardError::preflight(format!(
                "备份期间源文件发生变化，整批预检失败: {}",
                file.source.display()
            )));
        }
    } else if !is_sqlite_sidecar(&file.source) {
        return Err(GuardError::sqlite(format!(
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
    Ok(Some(ManifestEntry {
        root: file.root.clone(),
        relative,
        kind: kind.into(),
        source_size,
        source_sha256,
        backup_size,
        backup_sha256,
    }))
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
            return Err(GuardError::sqlite(format!(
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
    let mut copied_bytes = 0u64;
    for (index, file) in collected.files.iter().enumerate() {
        if is_sqlite_sidecar(&file.source) && !file.source.is_file() {
            continue;
        }
        if let Some(entry) = backup_file(file, &backup_dir)? {
            entries.push(entry);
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
        return Err(GuardError::preflight(
            "备份期间源数据集合发生变化，拒绝形成不一致的 DB/WAL 快照",
        ));
    }
    let mut manifest = Manifest {
        version: MANIFEST_VERSION,
        created_at_ms: stamp.timestamp_millis(),
        engine_version: env!("CARGO_PKG_VERSION").into(),
        backup_schema_version: BACKUP_SCHEMA_VERSION,
        files: entries,
        excluded: collected.excluded.clone(),
        backup_complete: true,
        backup_verified: false,
        repair_attempted: false,
        repair_step: None,
        repair_rows_before: None,
        repair_rows_after: None,
        repair_verified: false,
        repair_status: RepairStatus::NotAttempted,
        repair_reason: None,
        reason: Some("verification_pending".into()),
        source_state_sha256: None,
    };
    let manifest_path = write_manifest(&backup_dir, &manifest)?;
    recovery.manifest_path = Some(manifest_path.clone());
    recovery.backup_complete = true;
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

pub fn default_paths() -> Result<PreflightPaths, GuardError> {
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
    let python = if let Some(dir) = std::env::var_os("OPENSQUILLA_STATE_DIR") {
        PathBuf::from(dir)
    } else if let Some(home) = std::env::var_os("OPENSQUILLA_HOME") {
        PathBuf::from(home)
            .join(
                std::env::var("OPENSQUILLA_PROFILE")
                    .ok()
                    .filter(|profile| !profile.trim().is_empty())
                    .unwrap_or_else(|| "default".into()),
            )
            .join("state")
    } else {
        dirs::home_dir()
            .ok_or_else(|| GuardError::preflight("无法定位 Python 侧车状态目录"))?
            .join(".opensquilla/state")
    };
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
}
