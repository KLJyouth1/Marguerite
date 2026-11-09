use std::fs;
use std::io::{BufReader, BufWriter, Write};
use std::path::Path;
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::graph::ImpactIndex;

const CACHE_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct FileMetadata {
    pub mtime_ns: u64,
    pub size: u64,
    pub sha256: String,
}

impl FileMetadata {
    pub fn from_path(path: &Path) -> Result<Self, String> {
        let metadata = fs::metadata(path)
            .map_err(|error| format!("读取文件元数据失败 {}: {error}", path.display()))?;
        let mtime_ns = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |duration| {
                duration.as_nanos().min(u128::from(u64::MAX)) as u64
            });
        Ok(Self {
            mtime_ns,
            size: metadata.len(),
            sha256: String::new(),
        })
    }

    pub fn same_location(&self, other: &Self) -> bool {
        self.mtime_ns == other.mtime_ns && self.size == other.size
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CachedFailure {
    pub metadata: FileMetadata,
    pub error: String,
}

#[derive(Deserialize)]
struct DiskCache {
    version: u32,
    root: String,
    index: ImpactIndex,
}

#[derive(Serialize)]
struct DiskCacheRef<'a> {
    version: u32,
    root: String,
    index: &'a ImpactIndex,
}

pub(crate) fn load(cache_path: &Path, root: &Path) -> Result<Option<ImpactIndex>, String> {
    if !cache_path.exists() {
        return Ok(None);
    }
    let file = fs::File::open(cache_path)
        .map_err(|error| format!("打开索引缓存失败 {}: {error}", cache_path.display()))?;
    let cache: DiskCache = serde_json::from_reader(BufReader::new(file))
        .map_err(|error| format!("解析索引缓存失败 {}: {error}", cache_path.display()))?;
    if cache.version != CACHE_VERSION {
        return Err(format!(
            "索引缓存版本不兼容: {}，当前支持 {CACHE_VERSION}",
            cache.version
        ));
    }
    let expected_root = root.to_string_lossy();
    if cache.root != expected_root {
        return Err("索引缓存属于另一个仓库根目录".to_string());
    }
    Ok(Some(cache.index))
}

pub(crate) fn save(cache_path: &Path, root: &Path, index: &ImpactIndex) -> Result<(), String> {
    let parent = cache_path
        .parent()
        .ok_or_else(|| format!("缓存路径没有父目录: {}", cache_path.display()))?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("创建缓存目录失败 {}: {error}", parent.display()))?;
    let temporary = cache_path.with_extension(format!("tmp-{}", std::process::id()));
    let file = fs::File::create(&temporary)
        .map_err(|error| format!("创建缓存临时文件失败 {}: {error}", temporary.display()))?;
    let mut writer = BufWriter::new(file);
    serde_json::to_writer(
        &mut writer,
        &DiskCacheRef {
            version: CACHE_VERSION,
            root: root.to_string_lossy().into_owned(),
            index,
        },
    )
    .map_err(|error| format!("写入索引缓存失败 {}: {error}", temporary.display()))?;
    writer
        .flush()
        .map_err(|error| format!("刷新索引缓存失败 {}: {error}", temporary.display()))?;
    if cache_path.exists() {
        fs::remove_file(cache_path)
            .map_err(|error| format!("替换旧缓存失败 {}: {error}", cache_path.display()))?;
    }
    fs::rename(&temporary, cache_path)
        .map_err(|error| format!("落盘索引缓存失败 {}: {error}", cache_path.display()))?;
    Ok(())
}

pub(crate) fn content_hash(source: &str) -> String {
    let digest = Sha256::digest(source.as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}
