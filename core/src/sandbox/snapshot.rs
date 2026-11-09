//! 工作区快照：tar + zstd 导出 / 导入，逐文件 sha256 校验。
//!
//! # 为什么不是直接 `tar czf`
//!
//! - 只用仓库已有依赖（`tar` + `ruzstd`），不引外部 `zstd` 可执行文件；
//! - 清单里记录**逐文件 sha256** 与归档 sha256，恢复后能给出「每个文件是否一致」
//!   的证据，而不是一句「恢复成功」；
//! - 排除 `target*` / `node_modules` / `.git` 等大目录，避免把构建缓存当用户数据备份。

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::Instant;

use anyhow::{anyhow, Context, Result};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tar::{Archive, Builder, Header};
use uuid::Uuid;

use super::SnapshotInfo;

/// 清单 schema 版本
const MANIFEST_SCHEMA: u32 = 1;
/// 读文件时的块大小
const CHUNK: usize = 64 * 1024;

/// 单个文件条目
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotFile {
    /// 相对工作区路径，统一 `/`
    pub path: String,
    pub size: u64,
    pub sha256: String,
}

/// 快照清单（`<id>.manifest.json`）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotManifest {
    pub schema: u32,
    pub id: String,
    pub created_at: String,
    pub archive_file: String,
    pub archive_sha256: String,
    pub archive_bytes: u64,
    pub total_bytes: u64,
    pub files: Vec<SnapshotFile>,
    /// 逐文件哈希聚合（`path\0sha256\n` 按 path 排序）
    pub content_hash: String,
    pub excluded: Vec<String>,
    pub skipped_symlinks: u64,
    /// 清单自身哈希（计算时该字段为空）
    pub manifest_sha256: String,
}

/// 目录名是否命中排除规则。
///
/// `target` 额外匹配 `target-*` 与 `target.*`：本仓库并发会话会派生
/// `target-verify-orch` / `target-packs` 等同族构建目录，只排 `target` 会漏。
pub fn is_excluded_dir(name: &str, excludes: &[String]) -> bool {
    let lower = name.to_ascii_lowercase();
    excludes.iter().any(|e| {
        let e = e.to_ascii_lowercase();
        lower == e
            || (e == "target" && (lower.starts_with("target-") || lower.starts_with("target.")))
    })
}

/// 导出快照。
///
/// 步骤：扫描（含排除 + 逐文件哈希）→ 写临时 tar → zstd 压缩（同时算归档哈希）
/// → 写清单（含清单哈希）→ 删除临时 tar。
pub fn create_snapshot(
    workspace: &Path,
    options: &super::SnapshotOptions,
    backend: &str,
) -> Result<SnapshotInfo> {
    let started = Instant::now();
    let root = std::fs::canonicalize(workspace)
        .with_context(|| format!("工作区不可访问：{}", workspace.display()))?;
    if !root.is_dir() {
        return Err(anyhow!("工作区不是目录：{}", root.display()));
    }
    let dest_dir = if options.dest_dir.as_os_str().is_empty() {
        root.join(".marguerite-sandbox").join("snapshots")
    } else {
        options.dest_dir.clone()
    };
    std::fs::create_dir_all(&dest_dir)
        .with_context(|| format!("创建快照目录失败：{}", dest_dir.display()))?;

    let mut files = Vec::new();
    let mut skipped_symlinks = 0u64;
    let mut total_bytes = 0u64;
    scan_dir(
        &root,
        &root,
        &options.excludes,
        options.max_total_bytes,
        &mut files,
        &mut skipped_symlinks,
        &mut total_bytes,
    )?;
    files.sort_by(|a, b| a.path.cmp(&b.path));

    let id = Uuid::new_v4().to_string();
    let created_at = Utc::now().to_rfc3339();
    let archive_file = format!("{id}.tar.zst");
    let archive_path = dest_dir.join(&archive_file);
    let manifest_path = dest_dir.join(format!("{id}.manifest.json"));
    let temp_tar = dest_dir.join(format!("{id}.tar.tmp"));

    // 1) 写未压缩 tar（流式，单文件内存峰值 = 一个块）。
    {
        let out = File::create(&temp_tar)
            .with_context(|| format!("创建临时 tar 失败：{}", temp_tar.display()))?;
        let mut builder = Builder::new(std::io::BufWriter::new(out));
        for entry in &files {
            let abs = root.join(entry.path.replace('/', std::path::MAIN_SEPARATOR_STR));
            let mut header = Header::new_gnu();
            header.set_size(entry.size);
            header.set_mode(0o644);
            header.set_mtime(0);
            header.set_cksum();
            let mut src = File::open(&abs)
                .with_context(|| format!("读取快照源文件失败：{}", abs.display()))?;
            builder
                .append_data(&mut header, &entry.path, &mut src)
                .with_context(|| format!("写入 tar 条目失败：{}", entry.path))?;
        }
        builder
            .into_inner()
            .context("完成 tar 写入失败")?
            .flush()
            .context("刷新 tar 失败")?;
    }

    // 2) zstd 压缩 + 归档 sha256（一次写入同时计算）。
    let (archive_sha256, archive_bytes) = {
        let source = File::open(&temp_tar).context("打开临时 tar 失败")?;
        let target = File::create(&archive_path)
            .with_context(|| format!("创建归档失败：{}", archive_path.display()))?;
        let mut writer = HashWriter::new(target);
        ruzstd::encoding::compress(
            source,
            &mut writer,
            ruzstd::encoding::CompressionLevel::Fastest,
        );
        writer.finish().context("完成 zstd 压缩失败")?
    };
    let _ = std::fs::remove_file(&temp_tar);

    let content_hash = aggregate_content_hash(&files);

    // 3) 清单哈希：先把 manifest_sha256 置空，序列化后取 sha256。
    let mut manifest = SnapshotManifest {
        schema: MANIFEST_SCHEMA,
        id: id.clone(),
        created_at: created_at.clone(),
        archive_file,
        archive_sha256: archive_sha256.clone(),
        archive_bytes,
        total_bytes,
        files,
        content_hash: content_hash.clone(),
        excluded: options.excludes.clone(),
        skipped_symlinks,
        manifest_sha256: String::new(),
    };
    manifest.manifest_sha256 = manifest_hash(&manifest)?;
    let json = serde_json::to_vec_pretty(&manifest).context("序列化快照清单失败")?;
    std::fs::write(&manifest_path, json)
        .with_context(|| format!("写快照清单失败：{}", manifest_path.display()))?;

    Ok(SnapshotInfo {
        id,
        backend: backend.to_string(),
        archive_path: archive_path.display().to_string(),
        manifest_path: manifest_path.display().to_string(),
        archive_bytes,
        total_bytes,
        files: manifest.files.len() as u64,
        archive_sha256,
        content_hash,
        created_at,
        duration_ms: started.elapsed().as_millis() as u64,
        excluded: options.excludes.clone(),
    })
}

/// 从快照恢复并逐文件校验。
///
/// 顺序：读清单 → 校验清单哈希 → 校验归档 sha256 → 解压（拒绝 `..`/绝对/链接条目）
/// → 逐文件重算 sha256 与清单比对 → 返回报告。
pub fn restore_snapshot(workspace: &Path, source: &Path) -> Result<super::RestoreReport> {
    let started = Instant::now();
    let root = std::fs::canonicalize(workspace)
        .with_context(|| format!("工作区不可访问：{}", workspace.display()))?;

    let (archive_path, manifest_path) = resolve_paths(source)?;
    let manifest_bytes = std::fs::read(&manifest_path)
        .with_context(|| format!("读取清单失败：{}", manifest_path.display()))?;
    let manifest: SnapshotManifest = serde_json::from_slice(&manifest_bytes)
        .with_context(|| format!("解析清单失败：{}", manifest_path.display()))?;

    // 清单自身哈希：检测清单被手改。
    let expected_manifest_hash = manifest.manifest_sha256.clone();
    let actual_manifest_hash = manifest_hash(&manifest)?;
    if expected_manifest_hash != actual_manifest_hash {
        return Err(anyhow!(
            "快照清单哈希不一致（清单可能被修改）：expected={expected_manifest_hash} actual={actual_manifest_hash}"
        ));
    }
    // 归档完整性：恢复前先校验，避免解压到一半才发现坏包。
    let actual_archive_hash = hash_file(&archive_path)?;
    if actual_archive_hash != manifest.archive_sha256 {
        return Err(anyhow!(
            "归档 sha256 不一致：expected={} actual={actual_archive_hash}",
            manifest.archive_sha256
        ));
    }

    let archive = File::open(&archive_path)
        .with_context(|| format!("打开归档失败：{}", archive_path.display()))?;
    let decoder = ruzstd::decoding::StreamingDecoder::new(BufReader::new(archive))
        .context("初始化 zstd 解码器失败")?;
    let mut tar = Archive::new(decoder);

    let mut files_restored = 0u64;
    let mut bytes_restored = 0u64;
    for entry in tar.entries().context("读取 tar 条目失败")? {
        let mut entry = entry.context("读取 tar 条目失败")?;
        let entry_type = entry.header().entry_type();
        if !entry_type.is_file() && !entry_type.is_dir() {
            return Err(anyhow!(
                "拒绝非普通文件/目录的归档条目（symlink/hardlink 等）：type={entry_type:?}"
            ));
        }
        let raw_path = entry.path().context("读取条目路径失败")?.into_owned();
        let rel = safe_rel_path(&raw_path).ok_or_else(|| {
            anyhow!(
                "拒绝越界归档条目：{}（只允许工作区内的普通相对路径）",
                raw_path.display()
            )
        })?;
        // 目标文件通常尚不存在，但它的祖先可能已是链接。解析最长已存在祖先，
        // 防止 `root/link -> outside` 把看似合法的相对条目写到工作区外。
        let target = crate::sandbox::path_guard::canonicalize_best_effort(&root.join(&rel));
        if !crate::sandbox::policy::path_is_within(&target, &root) {
            return Err(anyhow!("拒绝越界归档条目：{}", target.display()));
        }
        let size = entry.header().size().unwrap_or(0);
        entry
            .unpack_in(&root)
            .with_context(|| format!("解压条目失败：{}", rel.display()))?;
        if entry_type.is_file() {
            files_restored += 1;
            bytes_restored += size;
        }
    }

    // 逐文件校验：恢复出来的每个文件都必须与清单 sha256 一致。
    let mut mismatches = Vec::new();
    let mut verified_files = 0u64;
    for entry in &manifest.files {
        let path = root.join(entry.path.replace('/', std::path::MAIN_SEPARATOR_STR));
        match hash_file(&path) {
            Ok(actual) if actual == entry.sha256 => verified_files += 1,
            Ok(actual) => mismatches.push(format!(
                "{}: expected={} actual={}",
                entry.path, entry.sha256, actual
            )),
            Err(e) => mismatches.push(format!("{}: 读取失败（{e}）", entry.path)),
        }
    }

    // 聚合哈希复核：清单内部一致性。
    if manifest.content_hash != aggregate_content_hash(&manifest.files) {
        mismatches.push("content_hash 与清单文件列表不一致".to_string());
    }

    Ok(super::RestoreReport {
        files_restored,
        bytes_restored,
        verified_files,
        mismatches,
        archive_sha256_verified: true,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

/// 解析快照源：支持传 `.tar.zst` 或 `.manifest.json`。
fn resolve_paths(source: &Path) -> Result<(PathBuf, PathBuf)> {
    let name = source.to_string_lossy();
    if name.ends_with(".tar.zst") {
        let stem = name.trim_end_matches(".tar.zst");
        return Ok((
            source.to_path_buf(),
            PathBuf::from(format!("{stem}.manifest.json")),
        ));
    }
    if name.ends_with(".manifest.json") {
        let stem = name.trim_end_matches(".manifest.json");
        return Ok((
            PathBuf::from(format!("{stem}.tar.zst")),
            source.to_path_buf(),
        ));
    }
    Err(anyhow!(
        "无法识别的快照源：{}（需要 .tar.zst 或 .manifest.json）",
        source.display()
    ))
}

/// 只允许普通相对路径：拒绝 `..`、绝对路径、盘符前缀。
fn safe_rel_path(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

fn scan_dir(
    root: &Path,
    dir: &Path,
    excludes: &[String],
    max_total_bytes: u64,
    files: &mut Vec<SnapshotFile>,
    skipped_symlinks: &mut u64,
    total_bytes: &mut u64,
) -> Result<()> {
    let mut children: Vec<_> = std::fs::read_dir(dir)
        .with_context(|| format!("读取目录失败：{}", dir.display()))?
        .map(|entry| entry.with_context(|| format!("读取目录项失败：{}", dir.display())))
        .collect::<Result<Vec<_>>>()?;
    children.sort_by_key(|e| e.file_name());

    for child in children {
        let path = child.path();
        let file_type = child
            .file_type()
            .with_context(|| format!("读取文件类型失败：{}", path.display()))?;
        if file_type.is_symlink() {
            // 不跟随链接：链接可能指向工作区外，打包它就等于把外部数据带进快照。
            *skipped_symlinks += 1;
            continue;
        }
        if file_type.is_dir() {
            let name = child.file_name().to_string_lossy().into_owned();
            if is_excluded_dir(&name, excludes) {
                continue;
            }
            scan_dir(
                root,
                &path,
                excludes,
                max_total_bytes,
                files,
                skipped_symlinks,
                total_bytes,
            )?;
            continue;
        }
        if !file_type.is_file() {
            continue;
        }
        let size = child
            .metadata()
            .with_context(|| format!("读取元数据失败：{}", path.display()))?
            .len();
        *total_bytes = total_bytes.saturating_add(size);
        if *total_bytes > max_total_bytes {
            return Err(anyhow!(
                "工作区文件总量超过快照上限（{} > {} 字节）；未生成不完整快照",
                total_bytes,
                max_total_bytes
            ));
        }
        let sha256 = hash_file(&path)?;
        let rel = relative_slash_path(root, &path)?;
        files.push(SnapshotFile {
            path: rel,
            size,
            sha256,
        });
    }
    Ok(())
}

/// 相对路径统一用 `/`，并确保没有 `.` / `..` / 绝对前缀。
fn relative_slash_path(root: &Path, path: &Path) -> Result<String> {
    let rel = path
        .strip_prefix(root)
        .map_err(|_| anyhow!("路径不在工作区内：{}", path.display()))?;
    let mut parts = Vec::new();
    for comp in rel.components() {
        match comp {
            Component::Normal(part) => parts.push(part.to_string_lossy().into_owned()),
            _ => return Err(anyhow!("拒绝非法相对路径：{}", rel.display())),
        }
    }
    Ok(parts.join("/"))
}

/// 聚合内容哈希（确定性：按 path 排序，`path\0sha256\n`）。
pub fn aggregate_content_hash(files: &[SnapshotFile]) -> String {
    let mut sorted: BTreeMap<&str, &str> = BTreeMap::new();
    for f in files {
        sorted.insert(f.path.as_str(), f.sha256.as_str());
    }
    let mut hasher = Sha256::new();
    for (path, sha) in sorted {
        hasher.update(path.as_bytes());
        hasher.update([0u8]);
        hasher.update(sha.as_bytes());
        hasher.update(b"\n");
    }
    format!("{:x}", hasher.finalize())
}

fn manifest_hash(manifest: &SnapshotManifest) -> Result<String> {
    let mut clone = manifest.clone();
    clone.manifest_sha256 = String::new();
    let bytes = serde_json::to_vec(&clone)?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    Ok(format!("{:x}", hasher.finalize()))
}

/// 流式计算文件 sha256（1GB 级文件也不会一次性读进内存）。
pub fn hash_file(path: &Path) -> Result<String> {
    let file = File::open(path).with_context(|| format!("打开文件失败：{}", path.display()))?;
    let mut reader = BufReader::with_capacity(CHUNK, file);
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; CHUNK];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// 写文件同时计算 sha256 与字节数（zstd 压缩目标）。
struct HashWriter {
    inner: File,
    hasher: Sha256,
    bytes: u64,
}

impl HashWriter {
    fn new(inner: File) -> Self {
        Self {
            inner,
            hasher: Sha256::new(),
            bytes: 0,
        }
    }

    fn finish(mut self) -> Result<(String, u64)> {
        self.inner.flush().context("刷新归档文件失败")?;
        let hash = format!("{:x}", self.hasher.finalize());
        Ok((hash, self.bytes))
    }
}

impl Write for HashWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.hasher.update(&buf[..n]);
        self.bytes += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.inner.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sandbox::SnapshotOptions;

    fn temp_ws(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("mgt-snap-{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&p).unwrap();
        std::fs::canonicalize(p).unwrap()
    }

    fn write(path: &Path, content: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    #[test]
    fn exclusion_matches_target_family_and_friends() {
        let excludes = crate::sandbox::DEFAULT_SNAPSHOT_EXCLUDES
            .iter()
            .map(|s| s.to_string())
            .collect::<Vec<_>>();
        for name in [
            "node_modules",
            "target",
            "target-verify-orch",
            "target-ours",
            "target.packs",
            ".git",
            ".marguerite-sandbox",
        ] {
            assert!(is_excluded_dir(name, &excludes), "{name} 应被排除");
        }
        for name in ["src", "tests", "docs", "targeted"] {
            assert!(!is_excluded_dir(name, &excludes), "{name} 不应被排除");
        }
    }

    /// 排除规则必须真实生效：大目录不进入快照。
    #[test]
    fn snapshot_skips_excluded_directories() {
        let ws = temp_ws("excl");
        write(&ws.join("src/main.txt"), "keep-me");
        write(&ws.join("node_modules/a.js"), "no");
        write(&ws.join("target/build.bin"), "no");
        write(&ws.join(".git/HEAD"), "no");
        let opts = SnapshotOptions {
            dest_dir: ws.join(".marguerite-sandbox/snapshots"),
            ..Default::default()
        };
        let info = create_snapshot(&ws, &opts, "local-process").unwrap();
        let manifest: SnapshotManifest =
            serde_json::from_slice(&std::fs::read(&info.manifest_path).unwrap()).unwrap();
        let paths: Vec<&str> = manifest.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, vec!["src/main.txt"]);
        assert!(info.total_bytes > 0);
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// 验收核心：导出 → 删除工作区 → 恢复 → 逐文件 sha256 一致。
    #[test]
    fn roundtrip_restore_verifies_every_sha256() {
        let ws = temp_ws("roundtrip");
        let rels = [
            "a.txt",
            "sub/b.txt",
            "deep/nested/c.bin",
            "unicode/中文.txt",
        ];
        for (i, rel) in rels.iter().enumerate() {
            write(&ws.join(rel), &format!("content-{i}-{}", "x".repeat(256)));
        }
        let before: BTreeMap<String, String> = rels
            .iter()
            .map(|r| {
                (
                    r.to_string(),
                    hash_file(&ws.join(r.replace('/', std::path::MAIN_SEPARATOR_STR))).unwrap(),
                )
            })
            .collect();

        let opts = SnapshotOptions {
            dest_dir: ws.join(".marguerite-sandbox/snapshots"),
            ..Default::default()
        };
        let info = create_snapshot(&ws, &opts, "local-process").unwrap();
        assert!(Path::new(&info.archive_path).exists());
        assert!(!info.archive_sha256.is_empty());

        // 删除工作区（保留快照目录，否则归档也没了——真实用法里快照应在工作区外；
        // 这里为了自包含，把快照先搬到临时外部目录）。
        let external = temp_ws("roundtrip-snap");
        let archive = external.join("snap.tar.zst");
        let manifest = external.join("snap.manifest.json");
        std::fs::copy(&info.archive_path, &archive).unwrap();
        std::fs::copy(&info.manifest_path, &manifest).unwrap();
        std::fs::remove_dir_all(&ws).unwrap();

        // 恢复：工作区重建。
        std::fs::create_dir_all(&ws).unwrap();
        let report = restore_snapshot(&ws, &archive).unwrap();
        assert!(report.archive_sha256_verified);
        assert_eq!(report.files_restored, rels.len() as u64);
        assert_eq!(report.verified_files, rels.len() as u64, "{report:?}");
        assert!(report.mismatches.is_empty(), "{report:?}");

        // 独立复核：逐文件与删除前的哈希一致。
        for (rel, expected) in &before {
            let actual =
                hash_file(&ws.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR))).unwrap();
            assert_eq!(&actual, expected, "{rel} 恢复后哈希不一致");
        }

        let _ = std::fs::remove_dir_all(&external);
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// 快照后改坏普通文件，恢复必须逐字节回到快照时的内容。
    #[test]
    fn restore_reverts_corrupted_files_to_original_bytes() {
        let ws = temp_ws("corrupted");
        let snapshots = temp_ws("corrupted-snap");
        let nested = ws.join("nested");
        std::fs::create_dir_all(&nested).unwrap();
        let original_a = b"original-a\0\xff";
        let original_b = b"original-b-with-a-different-length";
        std::fs::write(ws.join("a.bin"), original_a).unwrap();
        std::fs::write(nested.join("b.bin"), original_b).unwrap();

        let info = create_snapshot(
            &ws,
            &SnapshotOptions {
                dest_dir: snapshots.clone(),
                ..Default::default()
            },
            "local-process",
        )
        .unwrap();

        std::fs::write(ws.join("a.bin"), b"corrupted").unwrap();
        std::fs::write(nested.join("b.bin"), b"x").unwrap();
        assert_ne!(std::fs::read(ws.join("a.bin")).unwrap(), original_a);
        assert_ne!(std::fs::read(nested.join("b.bin")).unwrap(), original_b);

        let report = restore_snapshot(&ws, Path::new(&info.archive_path)).unwrap();
        assert!(report.archive_sha256_verified);
        assert_eq!(report.verified_files, 2, "{report:?}");
        assert!(report.mismatches.is_empty(), "{report:?}");
        assert_eq!(std::fs::read(ws.join("a.bin")).unwrap(), original_a);
        assert_eq!(std::fs::read(nested.join("b.bin")).unwrap(), original_b);

        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_dir_all(&snapshots);
    }

    /// 恢复必须拒绝被篡改的归档（sha256 不匹配）。
    #[test]
    fn restore_rejects_tampered_archive() {
        let ws = temp_ws("tamper");
        write(&ws.join("a.txt"), "original");
        let opts = SnapshotOptions {
            dest_dir: ws.join(".marguerite-sandbox/snapshots"),
            ..Default::default()
        };
        let info = create_snapshot(&ws, &opts, "local-process").unwrap();
        // 篡改 1 字节（追加垃圾即改变归档哈希）。
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&info.archive_path)
            .unwrap();
        f.write_all(b"tampered").unwrap();
        drop(f);
        let err = restore_snapshot(&ws, Path::new(&info.archive_path)).unwrap_err();
        assert!(err.to_string().contains("sha256"), "{err}");
        let _ = std::fs::remove_dir_all(&ws);
    }

    /// 越界归档条目（`../evil`、绝对路径）必须在解压前被拒绝。
    #[test]
    fn safe_rel_path_rejects_escapes() {
        assert_eq!(
            safe_rel_path(Path::new("a/b.txt")),
            Some(PathBuf::from("a/b.txt"))
        );
        for bad in ["../evil.txt", "a/../../evil.txt", "/etc/passwd"] {
            assert!(safe_rel_path(Path::new(bad)).is_none(), "{bad} 必须被拒绝");
        }
        // 盘符路径只在 Windows 上是 Prefix；Unix 上 `C:\x` 是合法文件名。
        #[cfg(windows)]
        assert!(safe_rel_path(Path::new("C:\\x")).is_none());
    }

    #[test]
    fn restore_rejects_preexisting_directory_link_escape() {
        let source = temp_ws("link-source");
        let restore_root = temp_ws("link-restore");
        let outside = temp_ws("link-outside");
        let snapshots = temp_ws("link-snapshots");
        write(&source.join("linked/escape.txt"), "must stay inside");
        let info = create_snapshot(
            &source,
            &SnapshotOptions {
                dest_dir: snapshots.clone(),
                ..Default::default()
            },
            "local-process",
        )
        .unwrap();

        let link = restore_root.join("linked");
        #[cfg(windows)]
        {
            use crate::proc::SilentCommand;
            let status = std::process::Command::new("cmd")
                .silent()
                .args(["/C", "mklink", "/J"])
                .arg(&link)
                .arg(&outside)
                .status()
                .expect("应能启动 mklink /J");
            assert!(status.success(), "无法创建目录联接，测试前提不成立");
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, &link).unwrap();

        let err = restore_snapshot(&restore_root, Path::new(&info.archive_path))
            .expect_err("预存目录链接不得把恢复条目带出工作区");
        assert!(err.to_string().contains("越界"), "{err}");
        assert!(
            !outside.join("escape.txt").exists(),
            "拒绝前不得已经写出越界文件"
        );

        let _ = std::fs::remove_dir_all(&source);
        let _ = std::fs::remove_dir_all(&restore_root);
        let _ = std::fs::remove_dir_all(&outside);
        let _ = std::fs::remove_dir_all(&snapshots);
    }

    /// 1GB 级实测（显式运行）：
    /// `cargo test -p marguerite-core sandbox::snapshot::tests::bench_1gb_snapshot_restore -- --ignored --nocapture`
    ///
    /// 数据落盘位置默认为系统临时目录下的 `mgt-snap-bench-<uuid>`，
    /// 可用 `MGT_SNAP_BENCH_DIR` 覆盖。输出含源体积、归档体积、导出耗时、恢复耗时。
    #[test]
    #[ignore = "1GB 快照恢复基准（显式 --ignored 运行）"]
    fn bench_1gb_snapshot_restore() {
        // 16 × 64MiB = 1GiB。刻意用「少而大」的文件：1024 × 1MiB 的实测在
        // Windows Defender + 并发构建磁盘争用下，每文件打开/扫描开销会把
        // 1GB 基准拖到 20 分钟以上（不是快照算法慢，是环境慢）。
        const FILES: usize = 16;
        const FILE_BYTES: usize = 64 * 1024 * 1024;
        let base = std::env::var("MGT_SNAP_BENCH_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir().join("mgt-snap-bench"))
            .join(uuid::Uuid::new_v4().to_string());
        let ws = base.join("workspace");
        let snap_external = base.join("snapshot");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&snap_external).unwrap();

        // 伪随机（不可压缩）数据：xorshift64，避免 zeros 让 zstd 速度失真。
        let mut x: u64 = 0x1234_5678_9abc_def0;
        let mut buf = vec![0u8; FILE_BYTES];
        for i in 0..FILES {
            for b in buf.iter_mut() {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                *b = (x & 0xff) as u8;
            }
            std::fs::write(ws.join(format!("f{i:04}.bin")), &buf).unwrap();
        }

        let t0 = Instant::now();
        let info = create_snapshot(
            &ws,
            &SnapshotOptions {
                dest_dir: snap_external.clone(),
                ..Default::default()
            },
            "local-process",
        )
        .unwrap();
        let export_ms = t0.elapsed().as_millis();

        // 删除工作区，只留归档，再恢复。
        std::fs::remove_dir_all(&ws).unwrap();
        std::fs::create_dir_all(&ws).unwrap();
        let t1 = Instant::now();
        let report = restore_snapshot(&ws, Path::new(&info.archive_path)).unwrap();
        let restore_ms = t1.elapsed().as_millis();

        println!(
            "BENCH_1GB files={} source_bytes={} archive_bytes={} export_ms={} restore_ms={} verified={} mismatches={}",
            info.files,
            info.total_bytes,
            info.archive_bytes,
            export_ms,
            restore_ms,
            report.verified_files,
            report.mismatches.len()
        );
        assert_eq!(report.verified_files, FILES as u64);
        assert!(report.mismatches.is_empty(), "{report:?}");
        assert!(info.total_bytes >= 1024 * 1024 * 1024);

        let _ = std::fs::remove_dir_all(&base);
    }
}
