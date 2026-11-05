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
const MANIFEST_VERSION: u32 = 1;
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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RecoveryInfo {
    pub backup_dir: Option<PathBuf>,
    pub manifest_path: Option<PathBuf>,
    pub backup_verified: bool,
}

#[derive(Debug)]
pub struct GuardError {
    code: &'static str,
    message: String,
    recovery: RecoveryInfo,
}

impl GuardError {
    fn preflight(message: impl Into<String>) -> Self {
        Self {
            code: PREFLIGHT_FAILED,
            message: message.into(),
            recovery: RecoveryInfo::default(),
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
            recovery: RecoveryInfo::default(),
        })
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Manifest {
    version: u32,
    created_at_ms: i64,
    files: Vec<ManifestEntry>,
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

fn collect_dir(root: &SourceRoot, files: &mut Vec<CollectedFile>) -> Result<(), GuardError> {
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
    files: &mut Vec<CollectedFile>,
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
            // `-shm` 是 SQLite 的活共享内存索引，打开/校验数据库本身就会改变它；
            // 可恢复数据由一致性 DB 副本 + WAL 承载，不能把瞬态 SHM 当稳定文件校验。
            let is_sqlite_shm = path
                .file_name()
                .and_then(|name| name.to_str())
                .map(|name| {
                    let name = name.to_ascii_lowercase();
                    ["db-shm", "sqlite-shm", "sqlite3-shm"]
                        .iter()
                        .any(|suffix| name.ends_with(suffix))
                })
                .unwrap_or(false);
            if is_sqlite_shm {
                continue;
            }
            files.push(CollectedFile {
                root: root.name.clone(),
                relative: path
                    .strip_prefix(&root.path)
                    .map_err(|e| {
                        GuardError::preflight(format!("计算相对路径失败 {}: {e}", path.display()))
                    })?
                    .to_path_buf(),
                source: path,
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

fn hash_file(path: &Path) -> Result<(u64, String), GuardError> {
    let mut file = std::fs::File::open(path)
        .map_err(|e| GuardError::preflight(format!("读取文件失败 {}: {e}", path.display())))?;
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
    Ok((size, hex(&hasher.finalize())))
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
    .map_err(|e| GuardError::preflight(format!("SQLite 只读打开失败 {}: {e}", path.display())))
}

fn verify_sqlite(path: &Path) -> Result<(), GuardError> {
    let db = open_sqlite_read_only(path)?;
    let integrity: String = db
        .query_row("PRAGMA integrity_check", [], |row| row.get(0))
        .map_err(|e| {
            GuardError::preflight(format!("SQLite 完整性检查失败 {}: {e}", path.display()))
        })?;
    if integrity == "ok" {
        Ok(())
    } else {
        Err(GuardError::preflight(format!(
            "SQLite 完整性检查未通过 {}: {integrity}",
            path.display()
        )))
    }
}

fn sqlite_backup(source: &Path, destination: &Path) -> Result<(), GuardError> {
    verify_sqlite(source)?;
    let db = open_sqlite_read_only(source)?;
    let destination_text = destination.to_string_lossy().to_string();
    db.execute("VACUUM INTO ?1", rusqlite::params![destination_text])
        .map_err(|e| {
            GuardError::preflight(format!("SQLite 一致性备份失败 {}: {e}", source.display()))
        })?;
    verify_sqlite(destination)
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

fn backup_file(file: &CollectedFile, backup_dir: &Path) -> Result<ManifestEntry, GuardError> {
    let relative = manifest_relative(&file.relative)?;
    let destination = backup_dir.join(&file.root).join(&file.relative);
    if let Some(parent) = destination.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            GuardError::preflight(format!("创建备份目录失败 {}: {e}", parent.display()))
        })?;
    }
    let (source_size, source_sha256) = hash_file(&file.source)?;
    let kind = if is_sqlite(&file.source) {
        "sqlite"
    } else {
        "file"
    };
    if kind == "sqlite" {
        sqlite_backup(&file.source, &destination)?;
    } else {
        std::fs::copy(&file.source, &destination).map_err(|e| {
            GuardError::preflight(format!(
                "复制备份失败 {} → {}: {e}",
                file.source.display(),
                destination.display()
            ))
        })?;
    }
    let (after_size, after_sha256) = hash_file(&file.source)?;
    if (source_size, &source_sha256) != (after_size, &after_sha256) {
        return Err(GuardError::preflight(format!(
            "备份期间源文件发生变化，整批预检失败: {}",
            file.source.display()
        )));
    }
    let (backup_size, backup_sha256) = hash_file(&destination)?;
    if kind == "file" && (source_size != backup_size || source_sha256 != backup_sha256) {
        return Err(GuardError::preflight(format!(
            "备份逐文件校验失败: {}",
            file.source.display()
        )));
    }
    Ok(ManifestEntry {
        root: file.root.clone(),
        relative,
        kind: kind.into(),
        source_size,
        source_sha256,
        backup_size,
        backup_sha256,
    })
}

fn write_manifest(backup_dir: &Path, manifest: &Manifest) -> Result<PathBuf, GuardError> {
    let path = backup_dir.join("manifest.json");
    let tmp = backup_dir.join("manifest.json.tmp");
    let bytes = serde_json::to_vec_pretty(manifest)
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

pub fn verify_backup(backup_dir: &Path) -> Result<usize, GuardError> {
    let manifest = read_manifest(backup_dir)?;
    for entry in &manifest.files {
        let path = safe_entry_path(backup_dir, entry)?;
        let (size, digest) = hash_file(&path)?;
        if size != entry.backup_size || digest != entry.backup_sha256 {
            return Err(GuardError::preflight(format!(
                "备份文件大小或摘要不一致: {}",
                path.display()
            )));
        }
        if entry.kind == "sqlite" {
            verify_sqlite(&path)?;
        } else if entry.kind != "file" {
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
    for entry in &manifest.files {
        let source = safe_entry_path(backup_dir, entry)?;
        let target = safe_entry_path(destination, entry)?;
        copy_new(&source, &target)?;
        let (_, restored_digest) = hash_file(&target)?;
        if restored_digest != entry.backup_sha256 {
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
            GuardError::preflight(format!(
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
            GuardError::preflight(format!("读取 Python 记忆版本失败 {}: {e}", path.display()))
        })?;
    if stored.as_deref().is_some_and(|version| version != "v2") {
        return Err(GuardError::preflight(format!(
            "Python 记忆索引版本 {:?} 与当前 v2 不同；禁止破坏性 DROP 重建: {}",
            stored,
            path.display()
        )));
    }
    Ok(())
}

fn validate_source(root: &str, relative: &str, path: &Path) -> Result<(), GuardError> {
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
            return Err(GuardError::preflight(format!(
                "读取已有存储失败 {}: {e}",
                path.display()
            )))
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

fn preflight_inner(
    paths: &PreflightPaths,
    recovery: &mut RecoveryInfo,
) -> Result<PreflightReport, GuardError> {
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

    let mut collected = Vec::new();
    for source in &paths.sources {
        collect_dir(source, &mut collected)?;
    }
    collected.sort_by(|a, b| (&a.root, &a.relative).cmp(&(&b.root, &b.relative)));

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

    let mut entries = Vec::with_capacity(collected.len());
    for file in &collected {
        entries.push(backup_file(file, &backup_dir)?);
    }
    let manifest = Manifest {
        version: MANIFEST_VERSION,
        created_at_ms: stamp.timestamp_millis(),
        files: entries,
    };
    let manifest_path = write_manifest(&backup_dir, &manifest)?;
    recovery.manifest_path = Some(manifest_path.clone());
    verify_backup(&backup_dir)?;
    recovery.backup_verified = true;

    for file in &collected {
        let relative = manifest_relative(&file.relative)?;
        validate_source(&file.root, &relative, &file.source)?;
    }
    Ok(PreflightReport {
        backup_dir,
        manifest_path,
        file_count: manifest.files.len(),
    })
}

pub fn preflight(paths: &PreflightPaths) -> Result<PreflightReport, GuardError> {
    let mut recovery = RecoveryInfo::default();
    match preflight_inner(paths, &mut recovery) {
        Ok(report) => {
            set_raw_mode(READY);
            Ok(report)
        }
        Err(mut error) => {
            error.recovery = recovery;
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
    preflight(&default_paths()?)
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
}
