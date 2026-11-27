//! 插件市场**真实安装链路**（P1-05）。
//!
//! 历史缺口：`market.install` 只把已在清单目录里的 `<name>.plugin.json` 读出来解析一遍，
//! 既不下载、也不写盘、也不写插件注册表 —— 却回「已收录」。前端据此显示成功，用户以为装上了。
//!
//! 本模块把这条臂换成可核对的文件链路：
//!
//! 1. **来源**：只从已登记的索引（`plugins.registry_url` / `MARGUERITE_PLUGIN_REGISTRY`）
//!    解析条目；不再接受"用户给个任意 URL 就拉"（`market.install_url` 也必须命中索引）。
//! 2. **校验**：强制 `sha256`（索引条目缺哈希 = `DIGEST_MISSING`，绝不跳过）。签名尚未实现，
//!    因此**不把签名当通过**：只有哈希是生效判据。
//! 3. **落盘**：工件大小/类型白名单 → 解包（`manifest` 单文件或未压缩 `tar`）→
//!    暂存目录 → 原子 rename 到 `<plugins_root>/managed/<name>/`。
//! 4. **注册 + 启用**：写 `registry.json`（`source="market"`, `enabled=true`）并重跑 DI。
//! 5. **不执行插件里的任何脚本**：本模块只做文件落盘与注册，不 spawn、不 eval、不 source。
//!
//! 错误码逐项可分辨（见 [`InstallError::code`]），安装幂等：同名同版本再次安装返回
//! `ALREADY_INSTALLED` 且不重写文件、不改动已有启停状态。
//!
//! ## 本地源开关
//!
//! 默认只允许公网 http(s)（`SsrfGuard` 拦截回环/内网/元数据地址）。自建离线镜像或测试需要
//! 回环地址 / `file://` 时，显式设置 `MARGUERITE_PLUGIN_ALLOW_LOCAL_SOURCE=1` —— 该开关
//! 只放宽"已登记索引里的源"，不会让任意 URL 变成可拉取对象。

use std::collections::BTreeSet;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures_util::StreamExt;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::gateway::market::safe_plugin_name;
use crate::gateway::market_remote;
use crate::gateway::plugins_runtime::{self, PluginRuntime};
use crate::plugins::di::{PluginRegistryEntry, PluginRegistryFile};
use crate::plugins::manifest::PluginManifest;

/// 索引响应体上限：索引是元数据，不该是大文件。
const MAX_INDEX_BYTES: u64 = 512 * 1024;
/// HTTP 超时（索引与工件共用；工件另有体积上限兜底）。
const HTTP_TIMEOUT_SECS: u64 = 30;
/// 索引条目里声明体积超过上限时直接拒（不下载）。
const DEFAULT_MAX_MANIFEST_BYTES: u64 = 512 * 1024;
const DEFAULT_MAX_TAR_BYTES: u64 = 8 * 1024 * 1024;
const DEFAULT_MAX_UNPACKED_BYTES: u64 = 32 * 1024 * 1024;
const DEFAULT_MAX_TAR_FILES: usize = 128;
/// 单次批量安装的最大项数；超限必须拒绝，不能静默截断请求。
const MAX_BATCH_ITEMS: usize = 64;

/// 工件格式白名单（不做"猜协议"）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ArtifactFormat {
    /// 单文件 JSON 清单（仅声明式插件可装；声明 `entry` 的清单没有随包文件，会被拒）。
    Manifest,
    /// 未压缩 tar 包（清单 + 随包文件；不支持 gzip/zip）。
    Tar,
}

impl ArtifactFormat {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Manifest => "manifest",
            Self::Tar => "tar",
        }
    }
}

/// 体积/数量上限（测试可注入更小的值，生产用默认值）。
#[derive(Debug, Clone)]
pub(crate) struct InstallLimits {
    pub max_manifest_bytes: u64,
    pub max_tar_bytes: u64,
    pub max_unpacked_bytes: u64,
    pub max_tar_files: usize,
}

impl Default for InstallLimits {
    fn default() -> Self {
        Self {
            max_manifest_bytes: DEFAULT_MAX_MANIFEST_BYTES,
            max_tar_bytes: DEFAULT_MAX_TAR_BYTES,
            max_unpacked_bytes: DEFAULT_MAX_UNPACKED_BYTES,
            max_tar_files: DEFAULT_MAX_TAR_FILES,
        }
    }
}

impl InstallLimits {
    fn for_format(&self, format: ArtifactFormat) -> u64 {
        match format {
            ArtifactFormat::Manifest => self.max_manifest_bytes,
            ArtifactFormat::Tar => self.max_tar_bytes,
        }
    }
}

/// 安装目标：全部路径与来源由调用方注入（测试不读进程 env / 不写用户目录）。
#[derive(Debug, Clone)]
pub(crate) struct InstallTarget {
    /// `<plugins_root>`：managed/ 与 registry.json 的父目录（用户可写）。
    pub plugins_root: PathBuf,
    /// 持久注册表路径（通常 `<plugins_root>/registry.json`）。
    pub registry_path: PathBuf,
    /// 随应用内置的清单目录（只读资源；用于识别"已经内置、无需下载"）。
    pub manifest_dir: Option<PathBuf>,
    /// 已登记的索引地址（http(s) / file:// / 绝对路径）。
    pub registry_url: String,
    /// 索引配置读取失败原因；存在时安装必须失败，不能按“未配置”处理。
    pub registry_error: Option<String>,
    /// 是否允许回环 HTTP 与 `file://` 源（离线镜像/测试开关）。
    pub allow_local_source: bool,
    pub limits: InstallLimits,
}

impl InstallTarget {
    /// 网关默认目标：用户的插件根目录 + 配置里的索引地址。
    pub(crate) fn from_defaults() -> Self {
        let (registry_url, registry_error) = match market_remote::registry_url() {
            Ok(url) => (url, None),
            Err(e) => (String::new(), Some(e)),
        };
        Self {
            plugins_root: plugins_runtime::plugins_root(),
            registry_path: plugins_runtime::registry_path(),
            manifest_dir: crate::gateway::market::plugin_manifest_dir(),
            registry_url,
            registry_error,
            allow_local_source: env_truthy("MARGUERITE_PLUGIN_ALLOW_LOCAL_SOURCE"),
            limits: InstallLimits::default(),
        }
    }

    fn managed_dir(&self) -> PathBuf {
        self.plugins_root.join("managed")
    }

    fn final_dir(&self, name: &str) -> PathBuf {
        self.managed_dir().join(name)
    }
}

fn env_truthy(key: &str) -> bool {
    std::env::var(key)
        .map(|v| {
            matches!(
                v.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
        .unwrap_or(false)
}

/// 可分辨的安装失败（每个变体独立错误码，绝不统一成 `unknown`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum InstallError {
    InvalidRequest(String),
    RegistryNotConfigured,
    RegistryLoadFailed(String),
    IndexInvalid(String),
    SourceDisallowed(String),
    SourceUnreachable(String),
    SourceNotRegistered(String),
    DigestMissing(String),
    DigestInvalid(String),
    DigestMismatch {
        expected: String,
        actual: String,
    },
    TooLarge {
        limit: u64,
        actual: Option<u64>,
    },
    TypeRejected(String),
    ArtifactInvalid(String),
    RedlineBlocked(String),
    VersionConflict {
        name: String,
        installed: String,
        incoming: String,
    },
    DependencyMissing {
        name: String,
        missing: Vec<String>,
    },
    DiskFailed(String),
    RegistryFailed(String),
}

impl InstallError {
    pub(crate) fn code(&self) -> &'static str {
        match self {
            Self::InvalidRequest(_) => "INVALID_REQUEST",
            Self::RegistryNotConfigured => "REGISTRY_NOT_CONFIGURED",
            Self::RegistryLoadFailed(_) => "REGISTRY_LOAD_FAILED",
            Self::IndexInvalid(_) => "INDEX_INVALID",
            Self::SourceDisallowed(_) => "SOURCE_DISALLOWED",
            Self::SourceUnreachable(_) => "SOURCE_UNREACHABLE",
            Self::SourceNotRegistered(_) => "SOURCE_NOT_REGISTERED",
            Self::DigestMissing(_) => "DIGEST_MISSING",
            Self::DigestInvalid(_) => "DIGEST_INVALID",
            Self::DigestMismatch { .. } => "DIGEST_MISMATCH",
            Self::TooLarge { .. } => "ARTIFACT_TOO_LARGE",
            Self::TypeRejected(_) => "ARTIFACT_TYPE_REJECTED",
            Self::ArtifactInvalid(_) => "ARTIFACT_INVALID",
            Self::RedlineBlocked(_) => "PLUGIN_REDLINE_BLOCKED",
            Self::VersionConflict { .. } => "VERSION_CONFLICT",
            Self::DependencyMissing { .. } => "DEPENDENCY_MISSING",
            Self::DiskFailed(_) => "DISK_FAILED",
            Self::RegistryFailed(_) => "REGISTRY_FAILED",
        }
    }

    pub(crate) fn message(&self) -> String {
        match self {
            Self::InvalidRequest(m) => m.clone(),
            Self::RegistryNotConfigured => {
                "尚未配置插件索引来源（config.yaml plugins.registry_url 或环境变量 MARGUERITE_PLUGIN_REGISTRY）"
                    .to_string()
            }
            Self::RegistryLoadFailed(m) => m.clone(),
            Self::IndexInvalid(m) => format!("索引不可用：{m}"),
            Self::SourceDisallowed(m) => m.clone(),
            Self::SourceUnreachable(m) => format!("来源不可达：{m}"),
            Self::SourceNotRegistered(m) => format!("来源未登记：{m}"),
            Self::DigestMissing(m) => format!("索引条目缺少 sha256（安装拒绝跳过校验）：{m}"),
            Self::DigestInvalid(m) => format!("索引条目的 sha256 不是 64 位十六进制：{m}"),
            Self::DigestMismatch { expected, actual } => {
                format!("sha256 不匹配（期望 {expected}，实际 {actual}），已拒绝落盘")
            }
            Self::TooLarge { limit, actual } => match actual {
                Some(n) => format!("工件 {n} 字节超过 {limit} 字节上限，已拒绝"),
                None => format!("下载过程中超过 {limit} 字节上限，已中止"),
            },
            Self::TypeRejected(m) => format!("工件类型不被允许：{m}"),
            Self::ArtifactInvalid(m) => format!("工件无效：{m}"),
            Self::RedlineBlocked(name) => format!(
                "插件 '{name}' 声明了 system_prompt/full_context（上下文重注入红线），拒绝安装"
            ),
            Self::VersionConflict {
                name,
                installed,
                incoming,
            } => format!(
                "版本冲突：'{name}' 已安装 {installed}，索引给出 {incoming}；请走升级流程或先移除旧版本"
            ),
            Self::DependencyMissing { name, missing } => format!(
                "插件 '{name}' 依赖不可用（未注册或已停用）：{}（请先安装并启用依赖）",
                missing.join(", ")
            ),
            Self::DiskFailed(m) => format!("磁盘写入失败：{m}"),
            Self::RegistryFailed(m) => format!("插件注册/重载失败：{m}"),
        }
    }

    fn details(&self) -> Value {
        match self {
            Self::DigestMismatch { expected, actual } => {
                json!({ "expected": expected, "actual": actual })
            }
            Self::TooLarge { limit, actual } => {
                json!({ "limitBytes": limit, "actualBytes": actual })
            }
            Self::VersionConflict {
                name,
                installed,
                incoming,
            } => json!({ "name": name, "installed": installed, "incoming": incoming }),
            Self::DependencyMissing { name, missing } => {
                json!({ "name": name, "missing": missing })
            }
            _ => Value::Null,
        }
    }

    pub(crate) fn to_json(&self) -> Value {
        json!({
            "success": false,
            "code": self.code(),
            "message": self.message(),
            "details": self.details(),
        })
    }
}

/// 索引条目（把不同 registry 的字段口味归一成一条）。
#[derive(Debug, Clone)]
struct IndexEntry {
    name: String,
    version: String,
    artifact_url: String,
    sha256: Option<String>,
    declared_size: Option<u64>,
    declared_format: Option<String>,
}

fn value_str<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .find_map(|k| v.get(*k).and_then(Value::as_str))
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn value_u64(v: &Value, keys: &[&str]) -> Option<u64> {
    keys.iter().find_map(|k| match v.get(*k) {
        Some(Value::Number(n)) => n.as_u64(),
        Some(Value::String(s)) => s.trim().parse().ok(),
        _ => None,
    })
}

fn normalize_digest(raw: &str) -> String {
    let s = raw.trim().to_ascii_lowercase();
    let s = s
        .strip_prefix("sha256:")
        .or_else(|| s.strip_prefix("sha256="))
        .unwrap_or(&s);
    s.to_string()
}

/// `market_remote::index_entries` 兼容 `plugins` / `items` / `entries` / 裸数组。
fn parse_index_entry(v: &Value) -> Option<IndexEntry> {
    let name = value_str(v, &["name", "id"])?.to_string();
    let artifact = v.get("artifact").filter(|a| a.is_object());
    let artifact_url = artifact
        .and_then(|a| value_str(a, &["url", "artifact_url", "package_url"]))
        .or_else(|| value_str(v, &["artifact_url", "package_url", "manifest_url"]))?
        .to_string();
    let sha256 = artifact
        .and_then(|a| value_str(a, &["sha256", "sha256_hex", "digest"]))
        .or_else(|| value_str(v, &["sha256", "sha256_hex", "digest"]))
        .map(normalize_digest);
    let declared_size = artifact
        .and_then(|a| value_u64(a, &["size", "size_bytes"]))
        .or_else(|| value_u64(v, &["size", "size_bytes"]));
    let declared_format = artifact
        .and_then(|a| value_str(a, &["format", "kind"]))
        .or_else(|| value_str(v, &["format", "artifact_format"]))
        .map(|s| s.to_ascii_lowercase())
        .or_else(|| value_str(v, &["manifest_url"]).map(|_| "manifest".to_string()));
    let version = value_str(v, &["version"]).unwrap_or_default().to_string();
    Some(IndexEntry {
        name,
        version,
        artifact_url,
        sha256,
        declared_size,
        declared_format,
    })
}

/// 读取已登记索引（http(s) 或本地源；本地源需显式开关）。
async fn load_index(target: &InstallTarget) -> Result<Vec<IndexEntry>, InstallError> {
    if let Some(e) = &target.registry_error {
        return Err(InstallError::RegistryLoadFailed(e.clone()));
    }
    if target.registry_url.trim().is_empty() {
        return Err(InstallError::RegistryNotConfigured);
    }
    let text = fetch_bytes(&target.registry_url, MAX_INDEX_BYTES, target).await?;
    let parsed: Value = serde_json::from_slice(&text.bytes)
        .map_err(|e| InstallError::IndexInvalid(format!("不是合法 JSON: {e}")))?;
    let entries = market_remote::index_entries(&parsed);
    if entries.is_empty() {
        return Err(InstallError::IndexInvalid(
            "索引里没有 plugins/items/entries 数组（或裸数组）".to_string(),
        ));
    }
    Ok(entries.iter().filter_map(parse_index_entry).collect())
}

fn pick_entry(entries: &[IndexEntry], name: &str, version: Option<&str>) -> Option<IndexEntry> {
    let mut matched: Vec<&IndexEntry> = entries.iter().filter(|e| e.name == name).collect();
    if let Some(v) = version {
        return matched
            .iter()
            .find(|e| version_eq(&e.version, v))
            .map(|e| (*e).clone());
    }
    matched.sort_by(|a, b| {
        if version_eq(&a.version, &b.version) {
            std::cmp::Ordering::Equal
        } else if crate::gateway::market::semver_gt(&a.version, &b.version) {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Less
        }
    });
    matched.last().map(|e| (*e).clone())
}

/// 版本比较（`1.0.0` ≡ `1.0`；带预发布后缀时要求逐字相等，避免 `0.1.0-dsh` 被当成 `0.1.0`）。
fn version_eq(a: &str, b: &str) -> bool {
    let na = a.trim().trim_start_matches('v');
    let nb = b.trim().trim_start_matches('v');
    if na == nb {
        return true;
    }
    match (numeric_version(na), numeric_version(nb)) {
        (Some(x), Some(y)) => {
            let n = x.len().max(y.len());
            (0..n).all(|i| x.get(i).copied().unwrap_or(0) == y.get(i).copied().unwrap_or(0))
        }
        _ => false,
    }
}

fn numeric_version(v: &str) -> Option<Vec<u64>> {
    if v.is_empty() {
        return None;
    }
    let mut out = Vec::new();
    for seg in v.split('.') {
        out.push(seg.parse::<u64>().ok()?);
    }
    Some(out)
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

enum SourceRef {
    Http(String),
    File(PathBuf),
}

fn classify_source(raw: &str) -> Result<SourceRef, InstallError> {
    let s = raw.trim();
    if s.is_empty() {
        return Err(InstallError::SourceNotRegistered(
            "来源地址为空".to_string(),
        ));
    }
    let lower = s.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Ok(SourceRef::Http(s.to_string()));
    }
    if lower.starts_with("file://") {
        let url = reqwest::Url::parse(s)
            .map_err(|e| InstallError::TypeRejected(format!("file URL 解析失败: {e}")))?;
        let path = url
            .to_file_path()
            .map_err(|_| InstallError::TypeRejected(format!("file URL 不是本地绝对路径: {s}")))?;
        return Ok(SourceRef::File(path));
    }
    if lower.contains("://") {
        return Err(InstallError::TypeRejected(format!(
            "不支持的来源协议（仅 http/https/file）: {s}"
        )));
    }
    let path = Path::new(s);
    if path.is_absolute() {
        return Ok(SourceRef::File(path.to_path_buf()));
    }
    Err(InstallError::TypeRejected(format!(
        "来源必须是 http/https URL 或绝对路径，收到: {s}"
    )))
}

fn is_loopback_host(host: &str) -> bool {
    let h = host
        .trim_matches(|c| c == '[' || c == ']')
        .to_ascii_lowercase();
    h == "localhost"
        || h.parse::<std::net::IpAddr>()
            .map(|ip| ip.is_loopback())
            .unwrap_or(false)
}

/// 出站地址校验：默认走 `SsrfGuard`；显式本地源开关只对回环主机放宽。
fn check_http_allowed(url: &str, allow_local: bool) -> Result<(), InstallError> {
    if allow_local {
        if let Ok(parsed) = reqwest::Url::parse(url) {
            if let Some(host) = parsed.host_str() {
                if is_loopback_host(host) {
                    return Ok(());
                }
            }
        }
    }
    crate::security::SsrfGuard::new()
        .check(url)
        .map_err(|e| InstallError::SourceUnreachable(format!("地址被安全策略拒绝: {e}")))
}

fn http_client(allow_local: bool, bypass_proxy: bool) -> Result<reqwest::Client, InstallError> {
    let policy = reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= MAX_BACKTRACK_DEPTH {
            return attempt.stop();
        }
        if check_http_allowed(attempt.url().as_str(), allow_local).is_ok() {
            attempt.follow()
        } else {
            attempt.stop()
        }
    });
    let mut builder = reqwest::Client::builder()
        .timeout(Duration::from_secs(HTTP_TIMEOUT_SECS))
        .user_agent("Marguerite/plugin-market")
        .redirect(policy);
    // 回环地址必须绕开系统代理：否则 `HTTP_PROXY` 会把 127.0.0.1 也劫持出去，
    // 本地镜像/测试会变成「代理不可达」而非真实结果（本仓已知坑）。
    if bypass_proxy {
        builder = builder.no_proxy();
    }
    builder
        .build()
        .map_err(|e| InstallError::SourceUnreachable(format!("构造 HTTP 客户端失败: {e}")))
}

fn url_is_loopback(url: &str) -> bool {
    reqwest::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(is_loopback_host))
        .unwrap_or(false)
}

struct Fetched {
    bytes: Vec<u8>,
    content_type: Option<String>,
}

async fn fetch_bytes(
    url: &str,
    max_bytes: u64,
    target: &InstallTarget,
) -> Result<Fetched, InstallError> {
    match classify_source(url)? {
        SourceRef::File(path) => {
            if !target.allow_local_source {
                return Err(InstallError::SourceDisallowed(format!(
                    "本地源默认禁用（{url}）；离线镜像请设置 MARGUERITE_PLUGIN_ALLOW_LOCAL_SOURCE=1"
                )));
            }
            let meta = std::fs::metadata(&path).map_err(|e| {
                InstallError::SourceUnreachable(format!("读取 {} 失败: {e}", path.display()))
            })?;
            if !meta.is_file() {
                return Err(InstallError::SourceUnreachable(format!(
                    "{} 不是普通文件",
                    path.display()
                )));
            }
            if meta.len() > max_bytes {
                return Err(InstallError::TooLarge {
                    limit: max_bytes,
                    actual: Some(meta.len()),
                });
            }
            let bytes = std::fs::read(&path).map_err(|e| {
                InstallError::SourceUnreachable(format!("读取 {} 失败: {e}", path.display()))
            })?;
            if bytes.len() as u64 > max_bytes {
                return Err(InstallError::TooLarge {
                    limit: max_bytes,
                    actual: Some(bytes.len() as u64),
                });
            }
            Ok(Fetched {
                bytes,
                content_type: None,
            })
        }
        SourceRef::Http(url) => {
            check_http_allowed(&url, target.allow_local_source)?;
            let client = http_client(target.allow_local_source, url_is_loopback(&url))?;
            let resp =
                client.get(&url).send().await.map_err(|e| {
                    InstallError::SourceUnreachable(format!("请求 {url} 失败: {e}"))
                })?;
            let status = resp.status();
            if !status.is_success() {
                return Err(InstallError::SourceUnreachable(format!(
                    "上游返回 HTTP {}（{url}）",
                    status.as_u16()
                )));
            }
            let content_type = resp
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.to_ascii_lowercase());
            if let Some(len) = resp.content_length() {
                if len > max_bytes {
                    return Err(InstallError::TooLarge {
                        limit: max_bytes,
                        actual: Some(len),
                    });
                }
            }
            let mut out: Vec<u8> = Vec::new();
            let mut stream = resp.bytes_stream();
            while let Some(chunk) = stream.next().await {
                let chunk = chunk
                    .map_err(|e| InstallError::SourceUnreachable(format!("读取响应失败: {e}")))?;
                let next = out.len() as u64 + chunk.len() as u64;
                if next > max_bytes {
                    return Err(InstallError::TooLarge {
                        limit: max_bytes,
                        actual: None,
                    });
                }
                out.extend_from_slice(&chunk);
            }
            Ok(Fetched {
                bytes: out,
                content_type,
            })
        }
    }
}

fn detect_format(
    url: &str,
    declared: Option<&str>,
    content_type: Option<&str>,
) -> Result<ArtifactFormat, InstallError> {
    let format = if let Some(explicit) = declared {
        match explicit {
            "manifest" | "json" | "plugin-json" => ArtifactFormat::Manifest,
            "tar" => ArtifactFormat::Tar,
            other => {
                return Err(InstallError::TypeRejected(format!(
                    "索引声明的格式 `{other}` 不在白名单（manifest / tar）"
                )))
            }
        }
    } else {
        let path = url
            .split(['?', '#'])
            .next()
            .unwrap_or(url)
            .to_ascii_lowercase();
        if path.ends_with(".plugin.json") || path.ends_with(".json") {
            ArtifactFormat::Manifest
        } else if path.ends_with(".tar") {
            ArtifactFormat::Tar
        } else {
            return Err(InstallError::TypeRejected(format!(
                "工件类型不在白名单（.plugin.json / .json / .tar）: {url}"
            )));
        }
    };
    if let Some(ct) = content_type {
        let main = ct.split(';').next().unwrap_or("").trim();
        let allowed = match format {
            ArtifactFormat::Manifest => matches!(
                main,
                "application/json" | "text/json" | "text/plain" | "application/octet-stream"
            ),
            ArtifactFormat::Tar => {
                matches!(main, "application/x-tar" | "application/octet-stream" | "")
            }
        };
        if !allowed {
            return Err(InstallError::TypeRejected(format!(
                "响应类型 `{main}` 与工件格式 {} 不匹配",
                format.as_str()
            )));
        }
    }
    Ok(format)
}

/// tar 内路径收敛：拒绝绝对路径、盘符、`..`、空段与 NUL。
fn safe_artifact_path(raw: &str) -> Result<PathBuf, InstallError> {
    let s = raw.trim();
    if s.is_empty() {
        return Err(InstallError::ArtifactInvalid(
            "tar 条目路径为空".to_string(),
        ));
    }
    if s.starts_with('/') || s.starts_with('\\') || s.contains(':') || s.contains('\0') {
        return Err(InstallError::ArtifactInvalid(format!(
            "tar 条目路径不安全（绝对/盘符/NUL）: {raw}"
        )));
    }
    let mut out = PathBuf::new();
    for seg in s.split(['/', '\\']) {
        match seg {
            "" | "." => continue,
            ".." => {
                return Err(InstallError::ArtifactInvalid(format!(
                    "tar 条目路径含 `..`: {raw}"
                )))
            }
            _ => out.push(seg),
        }
    }
    if out.as_os_str().is_empty() {
        return Err(InstallError::ArtifactInvalid(
            "tar 条目路径收敛后为空".to_string(),
        ));
    }
    Ok(out)
}

fn extract_tar(bytes: &[u8], staging: &Path, limits: &InstallLimits) -> Result<(), InstallError> {
    let mut archive = tar::Archive::new(Cursor::new(bytes.to_vec()));
    let entries = archive
        .entries()
        .map_err(|e| InstallError::ArtifactInvalid(format!("tar 解析失败: {e}")))?;
    let mut seen: BTreeSet<PathBuf> = BTreeSet::new();
    let mut total: u64 = 0;
    let mut files = 0usize;
    for entry in entries {
        let mut entry =
            entry.map_err(|e| InstallError::ArtifactInvalid(format!("tar 条目读取失败: {e}")))?;
        let raw_path = entry
            .path()
            .map_err(|e| InstallError::ArtifactInvalid(format!("tar 条目路径读取失败: {e}")))?
            .to_string_lossy()
            .to_string();
        let entry_type = entry.header().entry_type();
        if entry_type.is_gnu_longname() || entry_type.is_gnu_longlink() {
            continue;
        }
        let rel = safe_artifact_path(&raw_path)?;
        if entry_type.is_dir() {
            std::fs::create_dir_all(staging.join(&rel)).map_err(|e| {
                InstallError::DiskFailed(format!("创建目录 {} 失败: {e}", rel.display()))
            })?;
            continue;
        }
        if !entry_type.is_file() {
            return Err(InstallError::ArtifactInvalid(format!(
                "tar 含非普通文件条目（符号链接/硬链接/设备等）: {raw_path}"
            )));
        }
        if !seen.insert(rel.clone()) {
            return Err(InstallError::ArtifactInvalid(format!(
                "tar 含重复条目: {raw_path}"
            )));
        }
        files += 1;
        if files > limits.max_tar_files {
            return Err(InstallError::TooLarge {
                limit: limits.max_tar_files as u64,
                actual: Some(files as u64),
            });
        }
        let size = entry.size();
        if total.saturating_add(size) > limits.max_unpacked_bytes {
            return Err(InstallError::TooLarge {
                limit: limits.max_unpacked_bytes,
                actual: Some(total.saturating_add(size)),
            });
        }
        let dest = staging.join(&rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| {
                InstallError::DiskFailed(format!("创建目录 {} 失败: {e}", parent.display()))
            })?;
        }
        let mut out = std::fs::File::create(&dest).map_err(|e| {
            InstallError::DiskFailed(format!("创建文件 {} 失败: {e}", dest.display()))
        })?;
        let written = std::io::copy(&mut entry, &mut out).map_err(|e| {
            InstallError::DiskFailed(format!("写入文件 {} 失败: {e}", dest.display()))
        })?;
        if written != size {
            return Err(InstallError::ArtifactInvalid(format!(
                "tar 条目 {raw_path} 声明 {size} 字节但实际写出 {written} 字节"
            )));
        }
        total = total.saturating_add(written);
    }
    Ok(())
}

fn manifest_from_staging(
    staging: &Path,
    name: &str,
    version: &str,
) -> Result<(PluginManifest, String), InstallError> {
    let candidates: Vec<PathBuf> = vec![
        staging.join("plugin.json"),
        staging.join(format!("{name}.plugin.json")),
    ];
    for candidate in candidates.iter() {
        if candidate.is_file() {
            let text = std::fs::read_to_string(candidate).map_err(|e| {
                InstallError::ArtifactInvalid(format!("读取 {} 失败: {e}", candidate.display()))
            })?;
            return validate_manifest(&text, name, version);
        }
    }
    let rd = std::fs::read_dir(staging).map_err(|e| {
        InstallError::DiskFailed(format!("读取暂存目录 {} 失败: {e}", staging.display()))
    })?;
    let mut found: Vec<PathBuf> = Vec::new();
    for entry in rd {
        let path = entry
            .map_err(|e| InstallError::ArtifactInvalid(format!("tar 条目读取失败: {e}")))?
            .path();
        if path.is_file()
            && path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.ends_with(".plugin.json"))
                .unwrap_or(false)
        {
            found.push(path);
        }
    }
    if found.len() != 1 {
        return Err(InstallError::ArtifactInvalid(format!(
            "工件根目录必须恰有一份清单（plugin.json 或 <name>.plugin.json），实际 {} 份",
            found.len()
        )));
    }
    let text = std::fs::read_to_string(&found[0]).map_err(|e| {
        InstallError::ArtifactInvalid(format!("读取 {} 失败: {e}", found[0].display()))
    })?;
    validate_manifest(&text, name, version)
}

fn validate_manifest(
    text: &str,
    expected_name: &str,
    expected_version: &str,
) -> Result<(PluginManifest, String), InstallError> {
    let trimmed = text.trim_start_matches('\u{feff}').trim_start();
    if !trimmed.starts_with('{') {
        return Err(InstallError::ArtifactInvalid(
            "工件响应不是 JSON 对象（可能是 HTML 错误页）".to_string(),
        ));
    }
    let manifest = PluginManifest::from_json(text)
        .map_err(|e| InstallError::ArtifactInvalid(format!("清单解析失败: {e}")))?;
    if manifest.name != expected_name {
        return Err(InstallError::ArtifactInvalid(format!(
            "清单 name `{}` 与索引条目 `{expected_name}` 不一致",
            manifest.name
        )));
    }
    if !safe_plugin_name(&manifest.name) {
        return Err(InstallError::ArtifactInvalid(format!(
            "插件名含非法路径字符: {}",
            manifest.name
        )));
    }
    if !expected_version.is_empty() && !version_eq(&manifest.version, expected_version) {
        return Err(InstallError::ArtifactInvalid(format!(
            "清单 version `{}` 与索引声明 `{expected_version}` 不一致",
            manifest.version
        )));
    }
    let raw: Value = serde_json::from_str(text)
        .map_err(|e| InstallError::ArtifactInvalid(format!("清单 JSON 解析失败: {e}")))?;
    if raw.get("system_prompt").is_some() || raw.get("full_context").is_some() {
        return Err(InstallError::RedlineBlocked(manifest.name.clone()));
    }
    market_remote::entry_is_contained(&raw)
        .map_err(|e| InstallError::ArtifactInvalid(format!("清单 entry 不安全: {e}")))?;
    Ok((manifest, text.to_string()))
}

fn load_registry(target: &InstallTarget) -> Result<PluginRegistryFile, InstallError> {
    PluginRegistryFile::load(&target.registry_path).map_err(|e| {
        InstallError::RegistryFailed(format!("读取 {} 失败: {e}", target.registry_path.display()))
    })
}

/// 实际存在的旧安装（同一版本 → 幂等 noop；不同版本 → 版本冲突）。
struct ExistingInstall {
    version: String,
    dir: PathBuf,
    enabled: Option<bool>,
}

fn existing_install(
    name: &str,
    target: &InstallTarget,
    registry: &PluginRegistryFile,
) -> Option<ExistingInstall> {
    let managed = target.final_dir(name);
    let managed_manifest = managed.join("plugin.json");
    if managed.exists() {
        if managed_manifest.is_file() {
            if let Ok(text) = std::fs::read_to_string(&managed_manifest) {
                if let Ok(m) = PluginManifest::from_json(&text) {
                    return Some(ExistingInstall {
                        version: m.version,
                        dir: managed,
                        enabled: registry.entries.get(name).map(|e| e.enabled),
                    });
                }
            }
        }
        // managed 目录存在但清单缺失/不可读/不可解析时，不能退回注册表记录冒充完整安装。
        return None;
    }
    if let Some(entry) = registry.entries.get(name) {
        if entry.entry.exists() {
            return Some(ExistingInstall {
                version: entry.version.clone(),
                dir: entry.entry.clone(),
                enabled: Some(entry.enabled),
            });
        }
    }
    None
}

fn bundled_manifest(name: &str, target: &InstallTarget) -> Option<(PathBuf, PluginManifest)> {
    let dir = target.manifest_dir.as_ref()?;
    let path = dir.join(format!("{name}.plugin.json"));
    let text = std::fs::read_to_string(&path).ok()?;
    let m = PluginManifest::from_json(&text).ok()?;
    Some((path, m))
}

/// 下载前先按索引声明的版本做幂等/冲突判断：
/// 同版本 → ALREADY_INSTALLED noop（不重复下载、不重写、不改启停状态）；
/// 不同版本 → VERSION_CONFLICT（不浪费一次下载）。
fn precheck_existing(
    entry: &IndexEntry,
    target: &InstallTarget,
) -> Result<Option<PrepareOutcome>, InstallError> {
    if entry.version.is_empty() {
        return Ok(None);
    }
    let registry = load_registry(target)?;
    let Some(existing) = existing_install(&entry.name, target, &registry) else {
        return Ok(None);
    };
    if version_eq(&existing.version, &entry.version) {
        if existing.enabled.is_none() {
            return Err(InstallError::RegistryFailed(format!(
                "插件 '{}' 的同版本文件已存在于 {}，但注册表没有对应条目；这不是可用的已安装状态，请移除残留目录或修复注册表后重试",
                entry.name,
                existing.dir.display()
            )));
        }
        return Ok(Some(PrepareOutcome::Noop(NoopInstall {
            name: entry.name.clone(),
            version: existing.version.clone(),
            installed_dir: Some(existing.dir.clone()),
            enabled: existing.enabled,
            reason: "already-installed",
            message: format!(
                "插件 {} v{} 已安装，未重复写入（保留当前启停状态）",
                entry.name, existing.version
            ),
        })));
    }
    Err(InstallError::VersionConflict {
        name: entry.name.clone(),
        installed: existing.version,
        incoming: entry.version.clone(),
    })
}

fn check_dependencies(
    manifest: &PluginManifest,
    target: &InstallTarget,
    registry: &PluginRegistryFile,
) -> Result<(), InstallError> {
    if manifest.dependencies.is_empty() {
        return Ok(());
    }
    let mut known: BTreeSet<String> = registry
        .entries
        .values()
        .filter(|e| e.enabled)
        .map(|e| e.name.clone())
        .collect();
    known.insert(manifest.name.clone());
    if let Some(dir) = target.manifest_dir.as_ref() {
        if let Ok(rd) = std::fs::read_dir(dir) {
            for entry in rd.flatten() {
                let path = entry.path();
                if path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(|n| n.ends_with(".plugin.json"))
                    .unwrap_or(false)
                {
                    if let Ok(text) = std::fs::read_to_string(&path) {
                        if let Ok(m) = PluginManifest::from_json(&text) {
                            let enabled = registry
                                .entries
                                .get(&m.name)
                                .map(|entry| entry.enabled)
                                .unwrap_or(true);
                            if enabled {
                                known.insert(m.name);
                            }
                        }
                    }
                }
            }
        }
    }
    let missing: Vec<String> = manifest
        .dependencies
        .iter()
        .filter(|d| !known.contains(d.as_str()))
        .cloned()
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(InstallError::DependencyMissing {
            name: manifest.name.clone(),
            missing,
        })
    }
}

/// 幂等 noop（已内置 / 同版本已安装）：成功但不写盘、不改启停状态。
#[derive(Debug)]
pub(crate) struct NoopInstall {
    pub name: String,
    pub version: String,
    pub installed_dir: Option<PathBuf>,
    pub enabled: Option<bool>,
    pub reason: &'static str,
    pub message: String,
}

impl NoopInstall {
    fn to_json(&self) -> Value {
        json!({
            "success": true,
            "code": "ALREADY_INSTALLED",
            "dryRun": false,
            "noop": true,
            "name": self.name,
            "version": self.version,
            "installedDir": self.installed_dir.as_ref().map(|p| p.display().to_string()),
            "enabled": self.enabled,
            "reason": self.reason,
            "message": self.message,
        })
    }
}

/// 已完成校验、暂存就绪的安装（commit 时只需原子 rename + 写注册表）。
#[derive(Debug)]
pub(crate) struct PreparedInstall {
    pub name: String,
    pub version: String,
    pub source: String,
    pub sha256: String,
    pub bytes: u64,
    pub format: ArtifactFormat,
    pub staging: PathBuf,
    pub final_dir: PathBuf,
    pub registry_entry: PluginRegistryEntry,
}

impl Drop for PreparedInstall {
    fn drop(&mut self) {
        // 未 commit（或 commit 失败）时清掉暂存，绝不留半份安装。
        if self.staging.exists() {
            let _ = std::fs::remove_dir_all(&self.staging);
        }
    }
}

#[derive(Debug)]
pub(crate) enum PrepareOutcome {
    Noop(NoopInstall),
    Staged(PreparedInstall),
}

pub(crate) struct InstallPlan {
    pub name: String,
    pub version: String,
    pub artifact_url: String,
    pub sha256: String,
    pub size_bytes: Option<u64>,
    pub size_source: &'static str,
    pub format: ArtifactFormat,
    pub install_dir: PathBuf,
    pub manifest_path: PathBuf,
    pub registry_path: PathBuf,
}

pub(crate) enum PlanOutcome {
    Noop(NoopInstall),
    Planned(InstallPlan),
}

fn temp_staging(target: &InstallTarget, name: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    target
        .managed_dir()
        .join(format!(".{name}.staging-{}-{nanos}", std::process::id()))
}

fn staging_dir(target: &InstallTarget, name: &str) -> Result<PathBuf, InstallError> {
    let dir = temp_staging(target, name);
    std::fs::create_dir_all(&dir).map_err(|e| {
        InstallError::DiskFailed(format!("创建暂存目录 {} 失败: {e}", dir.display()))
    })?;
    Ok(dir)
}

fn required_digest(entry: &IndexEntry) -> Result<String, InstallError> {
    let Some(raw) = entry.sha256.as_deref() else {
        return Err(InstallError::DigestMissing(format!(
            "{} v{}（{}）",
            entry.name, entry.version, entry.artifact_url
        )));
    };
    if raw.len() != 64 || !raw.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(InstallError::DigestInvalid(format!(
            "条目 {} 的 digest = `{raw}`",
            entry.name
        )));
    }
    Ok(raw.to_string())
}

async fn prepare_entry(
    entry: &IndexEntry,
    target: &InstallTarget,
) -> Result<PrepareOutcome, InstallError> {
    let expected = required_digest(entry)?;
    let format = detect_format(&entry.artifact_url, entry.declared_format.as_deref(), None)?;
    let max_bytes = target.limits.for_format(format);
    if let Some(size) = entry.declared_size {
        if size > max_bytes {
            return Err(InstallError::TooLarge {
                limit: max_bytes,
                actual: Some(size),
            });
        }
    }

    let staging = staging_dir(target, &entry.name)?;
    let fetched = match fetch_bytes(&entry.artifact_url, max_bytes, target).await {
        Ok(f) => f,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(e);
        }
    };
    if let Err(e) = detect_format(
        &entry.artifact_url,
        entry.declared_format.as_deref(),
        fetched.content_type.as_deref(),
    ) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }

    let actual = sha256_hex(&fetched.bytes);
    if actual != expected {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(InstallError::DigestMismatch { expected, actual });
    }

    let extraction = match format {
        ArtifactFormat::Manifest => {
            let text = String::from_utf8(fetched.bytes.clone())
                .map_err(|e| InstallError::ArtifactInvalid(format!("清单不是 UTF-8: {e}")));
            match text {
                Ok(text) => {
                    let path = staging.join(format!("{}.plugin.json", entry.name));
                    if let Err(e) = std::fs::write(&path, &text) {
                        Err(InstallError::DiskFailed(format!(
                            "写入 {} 失败: {e}",
                            path.display()
                        )))
                    } else {
                        Ok(())
                    }
                }
                Err(e) => Err(e),
            }
        }
        ArtifactFormat::Tar => extract_tar(&fetched.bytes, &staging, &target.limits),
    };
    if let Err(e) = extraction {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }

    let manifest_result = manifest_from_staging(&staging, &entry.name, &entry.version);
    let (manifest, raw_text) = match manifest_result {
        Ok(v) => v,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(e);
        }
    };
    if let Some(entry_rel) = manifest.entry.as_deref() {
        if !staging.join(entry_rel).exists() {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(InstallError::ArtifactInvalid(format!(
                "清单 entry `{entry_rel}` 在工件里不存在（不执行插件脚本，但入口文件必须随包）"
            )));
        }
    }

    let registry = match load_registry(target) {
        Ok(r) => r,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(e);
        }
    };
    if let Err(e) = check_dependencies(&manifest, target, &registry) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }

    if let Some(existing) = existing_install(&entry.name, target, &registry) {
        let _ = std::fs::remove_dir_all(&staging);
        if version_eq(&existing.version, &manifest.version) {
            if existing.enabled.is_none() {
                return Err(InstallError::RegistryFailed(format!(
                    "插件 '{}' 的同版本文件已存在于 {}，但注册表没有对应条目；未将残留文件冒充已注册插件",
                    manifest.name,
                    existing.dir.display()
                )));
            }
            return Ok(PrepareOutcome::Noop(NoopInstall {
                name: manifest.name.clone(),
                version: existing.version.clone(),
                installed_dir: Some(existing.dir.clone()),
                enabled: existing.enabled,
                reason: "already-installed",
                message: format!(
                    "插件 {} v{} 已安装，未重复写入（保留当前启停状态）",
                    manifest.name, existing.version
                ),
            }));
        }
        return Err(InstallError::VersionConflict {
            name: manifest.name.clone(),
            installed: existing.version,
            incoming: manifest.version,
        });
    }

    // 为 `PluginLoader::discover` 补 `depends_on`（它读的是这个名字），同时保留原始字段
    // （含 system_prompt 等红线字段——虽然已在上面拒绝，但保真写入便于审计）。
    let augmented = {
        let mut v: Value = serde_json::from_str(&raw_text)
            .map_err(|e| InstallError::ArtifactInvalid(format!("清单 JSON 重新解析失败: {e}")))?;
        if let Some(obj) = v.as_object_mut() {
            obj.insert("depends_on".to_string(), json!(manifest.dependencies));
        }
        serde_json::to_string_pretty(&v)
            .map_err(|e| InstallError::ArtifactInvalid(format!("清单序列化失败: {e}")))?
    };
    let plugin_json = staging.join("plugin.json");
    if let Err(e) = std::fs::write(&plugin_json, augmented) {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(InstallError::DiskFailed(format!(
            "写入 {} 失败: {e}",
            plugin_json.display()
        )));
    }
    let name_manifest = staging.join(format!("{}.plugin.json", manifest.name));
    if !name_manifest.exists() {
        if let Err(e) = std::fs::write(&name_manifest, &raw_text) {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(InstallError::DiskFailed(format!(
                "写入 {} 失败: {e}",
                name_manifest.display()
            )));
        }
    }

    let final_dir = target.final_dir(&manifest.name);
    let registry_entry = PluginRegistryEntry {
        name: manifest.name.clone(),
        version: manifest.version.clone(),
        entry: final_dir.clone(),
        enabled: true,
        depends_on: manifest.dependencies,
        source: "market".to_string(),
        declarative: manifest.entry.is_none(),
    };
    Ok(PrepareOutcome::Staged(PreparedInstall {
        name: manifest.name,
        version: manifest.version,
        source: entry.artifact_url.clone(),
        sha256: actual,
        bytes: fetched.bytes.len() as u64,
        format,
        staging,
        final_dir,
        registry_entry,
    }))
}

/// 解析并按名准备安装（不 commit）。
pub(crate) async fn prepare_install(
    name: &str,
    version: Option<&str>,
    target: &InstallTarget,
) -> Result<PrepareOutcome, InstallError> {
    if !safe_plugin_name(name) {
        return Err(InstallError::InvalidRequest(format!(
            "插件名含非法字符: {name}"
        )));
    }
    if let Some((path, manifest)) = bundled_manifest(name, target) {
        return Ok(PrepareOutcome::Noop(NoopInstall {
            name: manifest.name.clone(),
            version: manifest.version.clone(),
            installed_dir: Some(path),
            enabled: None,
            reason: "bundled-manifest",
            message: format!(
                "插件 {name} 已随应用内置（{}），无需下载；启停请用 plugins.setEnabled",
                target
                    .manifest_dir
                    .as_ref()
                    .map(|d| d.display().to_string())
                    .unwrap_or_default()
            ),
        }));
    }
    let entries = load_index(target).await?;
    let entry = pick_entry(&entries, name, version)
        .ok_or_else(|| InstallError::SourceNotRegistered(format!("索引里没有插件 `{name}`")))?;
    if let Some(noop) = precheck_existing(&entry, target)? {
        return Ok(noop);
    }
    prepare_entry(&entry, target).await
}

/// 按**索引里登记的 URL** 准备安装。任意 URL 直拉一律拒绝（`SOURCE_NOT_REGISTERED`）。
pub(crate) async fn prepare_install_from_url(
    url: &str,
    target: &InstallTarget,
) -> Result<PrepareOutcome, InstallError> {
    let entries = load_index(target).await?;
    let entry = entries
        .iter()
        .find(|e| e.artifact_url == url)
        .ok_or_else(|| {
            InstallError::SourceNotRegistered(format!(
                "URL 不在已登记索引中（不允许任意 URL 直拉）: {url}"
            ))
        })?;
    if let Some(noop) = precheck_existing(entry, target)? {
        return Ok(noop);
    }
    prepare_entry(entry, target).await
}

/// dry-run：只解析索引并探测体积，不写盘、不下载工件体。
pub(crate) async fn plan_install(
    name: &str,
    version: Option<&str>,
    target: &InstallTarget,
) -> Result<PlanOutcome, InstallError> {
    if !safe_plugin_name(name) {
        return Err(InstallError::InvalidRequest(format!(
            "插件名含非法字符: {name}"
        )));
    }
    if let Some((path, manifest)) = bundled_manifest(name, target) {
        return Ok(PlanOutcome::Noop(NoopInstall {
            name: manifest.name.clone(),
            version: manifest.version.clone(),
            installed_dir: Some(path),
            enabled: None,
            reason: "bundled-manifest",
            message: format!("插件 {name} 已随应用内置，无需下载"),
        }));
    }
    let entries = load_index(target).await?;
    let entry = pick_entry(&entries, name, version)
        .ok_or_else(|| InstallError::SourceNotRegistered(format!("索引里没有插件 `{name}`")))?;
    if let Some(PrepareOutcome::Noop(n)) = precheck_existing(&entry, target)? {
        return Ok(PlanOutcome::Noop(n));
    }
    let sha256 = required_digest(&entry)?;
    let format = detect_format(&entry.artifact_url, entry.declared_format.as_deref(), None)?;
    let (size_bytes, size_source) = probe_size(&entry, target).await;
    Ok(PlanOutcome::Planned(InstallPlan {
        name: entry.name.clone(),
        version: entry.version.clone(),
        artifact_url: entry.artifact_url.clone(),
        sha256,
        size_bytes,
        size_source,
        format,
        install_dir: target.final_dir(&entry.name),
        manifest_path: target.final_dir(&entry.name).join("plugin.json"),
        registry_path: target.registry_path.clone(),
    }))
}

async fn probe_size(entry: &IndexEntry, target: &InstallTarget) -> (Option<u64>, &'static str) {
    match classify_source(&entry.artifact_url) {
        Ok(SourceRef::File(path)) if target.allow_local_source => {
            if let Ok(meta) = std::fs::metadata(&path) {
                return (Some(meta.len()), "fs");
            }
        }
        Ok(SourceRef::Http(url)) => {
            if let Ok(client) = http_client(target.allow_local_source, url_is_loopback(&url)) {
                if let Ok(resp) = client.head(&url).send().await {
                    if resp.status().is_success() {
                        // HEAD 的 `content_length()` 是"响应体长度"（恒为 0），
                        // 真实体积在 `Content-Length` 头里，必须读头。
                        if let Some(len) = resp
                            .headers()
                            .get(reqwest::header::CONTENT_LENGTH)
                            .and_then(|v| v.to_str().ok())
                            .and_then(|s| s.trim().parse::<u64>().ok())
                        {
                            return (Some(len), "head");
                        }
                    }
                }
            }
        }
        _ => {}
    }
    (
        entry.declared_size,
        if entry.declared_size.is_some() {
            "index"
        } else {
            "unknown"
        },
    )
}

/// commit：原子落盘 + 写注册表 + 重跑 DI。失败回滚（不留下半装状态）。
pub(crate) fn commit_install(
    prepared: PreparedInstall,
    rt: &mut PluginRuntime,
    target: &InstallTarget,
) -> Result<PreparedInstallOutcome, InstallError> {
    let registry = load_registry(target)?;
    if let Some(existing) = existing_install(&prepared.name, target, &registry) {
        if version_eq(&existing.version, &prepared.version) {
            if existing.enabled.is_none() {
                return Err(InstallError::RegistryFailed(format!(
                    "插件 '{}' 的同版本文件已存在于 {}，但注册表没有对应条目；未将残留文件冒充已注册插件",
                    prepared.name,
                    existing.dir.display()
                )));
            }
            return Ok(PreparedInstallOutcome {
                noop: true,
                enabled: existing.enabled,
                installed_dir: existing.dir,
                prepared: None,
            });
        }
        return Err(InstallError::VersionConflict {
            name: prepared.name.clone(),
            installed: existing.version,
            incoming: prepared.version.clone(),
        });
    }
    if prepared.final_dir.exists() {
        if prepared
            .final_dir
            .read_dir()
            .map(|mut i| i.next().is_none())
            .unwrap_or(false)
        {
            std::fs::remove_dir(&prepared.final_dir).map_err(|e| {
                InstallError::DiskFailed(format!(
                    "清理空目录 {} 失败: {e}",
                    prepared.final_dir.display()
                ))
            })?;
        } else {
            return Err(InstallError::DiskFailed(format!(
                "目标目录已存在但无法识别版本（不覆盖用户文件）: {}",
                prepared.final_dir.display()
            )));
        }
    }
    if let Some(parent) = prepared.final_dir.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            InstallError::DiskFailed(format!("创建 {} 失败: {e}", parent.display()))
        })?;
    }
    if let Err(e) = std::fs::rename(&prepared.staging, &prepared.final_dir) {
        return Err(InstallError::DiskFailed(format!(
            "原子落盘 {} → {} 失败: {e}",
            prepared.staging.display(),
            prepared.final_dir.display()
        )));
    }
    // rename 已成功：暂存路径已不存在，Drop 不再删任何东西。
    let entry = prepared.registry_entry.clone();
    match rt.register_installed(entry) {
        Ok(_order) => Ok(PreparedInstallOutcome {
            noop: false,
            enabled: Some(true),
            installed_dir: prepared.final_dir.clone(),
            prepared: Some(prepared),
        }),
        Err(e) => match std::fs::remove_dir_all(&prepared.final_dir) {
            Ok(()) => Err(InstallError::RegistryFailed(e)),
            Err(rollback) => Err(InstallError::RegistryFailed(format!(
                "{e}；回滚删除 {} 也失败：{rollback}。该目录可能仍有未注册文件，请检查后重试",
                prepared.final_dir.display()
            ))),
        },
    }
}

pub(crate) struct PreparedInstallOutcome {
    pub noop: bool,
    pub enabled: Option<bool>,
    pub installed_dir: PathBuf,
    /// 成功时可取出来回报 sha/bytes/source；noop 时为 None。
    pub prepared: Option<PreparedInstall>,
}

impl PreparedInstallOutcome {
    fn to_json(&self, target: &InstallTarget) -> Value {
        let manifest_path = self.installed_dir.join("plugin.json");
        match &self.prepared {
            Some(p) => json!({
                "success": true,
                "code": if self.noop { "ALREADY_INSTALLED" } else { "INSTALLED" },
                "dryRun": false,
                "noop": self.noop,
                "name": p.name,
                "version": p.version,
                "format": p.format.as_str(),
                "source": p.source,
                "sha256": p.sha256,
                "bytes": p.bytes,
                "installedDir": self.installed_dir.display().to_string(),
                "manifestPath": manifest_path.display().to_string(),
                "registryPath": target.registry_path.display().to_string(),
                "registered": true,
                "enabled": self.enabled,
                "assemblyRefresh": "restart",
                "message": format!(
                    "插件 {} v{} 已从登记索引安装并启用（下载 {} 字节、sha256 校验通过、落盘并注册；未执行任何插件脚本）",
                    p.name, p.version, p.bytes
                ),
            }),
            None => json!({
                "success": true,
                "code": "ALREADY_INSTALLED",
                "dryRun": false,
                "noop": true,
                "installedDir": self.installed_dir.display().to_string(),
                "enabled": self.enabled,
                "registered": true,
                "assemblyRefresh": "restart",
                "message": "同名同版本已安装，未重复写入（保留当前启停状态）",
            }),
        }
    }
}

// ── RPC 入口 ────────────────────────────────────────────────────────────

fn rpc_lock() -> &'static tokio::sync::Mutex<()> {
    static LOCK: std::sync::OnceLock<tokio::sync::Mutex<()>> = std::sync::OnceLock::new();
    LOCK.get_or_init(|| tokio::sync::Mutex::new(()))
}

fn param_name(params: &Value) -> Result<String, InstallError> {
    params
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| InstallError::InvalidRequest("market.install 需要 name".to_string()))
}

fn param_version(params: &Value) -> Option<String> {
    params
        .get("version")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn param_flag(params: &Value, key: &str) -> bool {
    params.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn commit_with_global(outcome: PrepareOutcome, target: &InstallTarget) -> Value {
    match outcome {
        PrepareOutcome::Noop(n) => n.to_json(),
        PrepareOutcome::Staged(p) => {
            let mut rt = plugins_runtime::global()
                .lock()
                .unwrap_or_else(|e| e.into_inner());
            match commit_install(p, &mut rt, target) {
                Ok(o) => o.to_json(target),
                Err(e) => e.to_json(),
            }
        }
    }
}

/// `market.install <name>`（async）：真实下载安装；`dryRun` 只给计划。
pub(crate) async fn install_by_name(params: &Value, target: &InstallTarget) -> Value {
    let name = match param_name(params) {
        Ok(n) => n,
        Err(e) => return e.to_json(),
    };
    let version = param_version(params);
    let dry_run = param_flag(params, "dryRun") || param_flag(params, "dry_run");
    let _guard = rpc_lock().lock().await;
    if dry_run {
        return match plan_install(&name, version.as_deref(), target).await {
            Ok(PlanOutcome::Noop(n)) => n.to_json(),
            Ok(PlanOutcome::Planned(p)) => json!({
                "success": true,
                "code": "DRY_RUN",
                "dryRun": true,
                "name": p.name,
                "version": p.version,
                "source": p.artifact_url,
                "sha256": p.sha256,
                "sizeBytes": p.size_bytes,
                "sizeSource": p.size_source,
                "format": p.format.as_str(),
                "installedDir": p.install_dir.display().to_string(),
                "manifestPath": p.manifest_path.display().to_string(),
                "registryPath": p.registry_path.display().to_string(),
                "message": format!(
                    "将下载 {}（{}，强制 sha256 校验）并安装到 {}；本次未写盘",
                    p.artifact_url,
                    p.size_bytes
                        .map(|n| format!("{n} 字节"))
                        .unwrap_or_else(|| "体积未知".to_string()),
                    p.install_dir.display()
                ),
            }),
            Err(e) => e.to_json(),
        };
    }
    match prepare_install(&name, version.as_deref(), target).await {
        Ok(outcome) => commit_with_global(outcome, target),
        Err(e) => e.to_json(),
    }
}

/// `market.install_url <url>`：URL 必须出现在已登记索引里。
pub(crate) async fn install_by_url(params: &Value, target: &InstallTarget) -> Value {
    let url = params
        .get("url")
        .or_else(|| params.get("manifestUrl"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let Some(url) = url else {
        return InstallError::InvalidRequest("market.install_url 需要 url".to_string()).to_json();
    };
    let _guard = rpc_lock().lock().await;
    match prepare_install_from_url(&url, target).await {
        Ok(outcome) => commit_with_global(outcome, target),
        Err(e) => e.to_json(),
    }
}

/// `market.install.batch <names>`：逐项走同一条链路（≤64 项）。
pub(crate) async fn install_batch(params: &Value, target: &InstallTarget) -> Value {
    let Some(names) = params.get("names").and_then(Value::as_array) else {
        return InstallError::InvalidRequest("market.install.batch 需要 names 数组".to_string())
            .to_json();
    };
    if names.len() > MAX_BATCH_ITEMS {
        return InstallError::InvalidRequest(format!(
            "market.install.batch 最多接受 {MAX_BATCH_ITEMS} 项，收到 {} 项；未执行任何安装",
            names.len()
        ))
        .to_json();
    }
    let mut results: Vec<Value> = Vec::new();
    let mut ok_all = true;
    for item in names {
        let parsed = match item {
            Value::String(s) => {
                let name = s.trim().to_string();
                if name.is_empty() {
                    Err((name, "插件名不能为空".to_string()))
                } else {
                    Ok((name, None))
                }
            }
            Value::Object(o) => {
                let name = o
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if name.is_empty() {
                    Err((name, "对象项需要非空 name".to_string()))
                } else {
                    Ok((
                        name,
                        o.get("version").and_then(Value::as_str).map(str::to_string),
                    ))
                }
            }
            _ => Err((
                String::new(),
                "每项必须是插件名字符串或含 name 的对象".to_string(),
            )),
        };
        let (name, version) = match parsed {
            Ok(parsed) => parsed,
            Err((name, message)) => {
                ok_all = false;
                results.push(json!({
                    "name": name,
                    "success": false,
                    "code": "INVALID_REQUEST",
                    "message": message,
                }));
                continue;
            }
        };
        let v = install_by_name(&json!({ "name": name, "version": version }), target).await;
        let success = v["success"].as_bool().unwrap_or(false);
        ok_all = ok_all && success;
        results.push(json!({
            "name": name,
            "success": success,
            "code": v["code"],
            "message": v["message"],
        }));
    }
    json!({ "ok": ok_all, "results": results, "total": results.len() })
}

#[cfg(test)]
mod tests;

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 依赖解析的最大回溯层数。
const MAX_BACKTRACK_DEPTH: usize = 5;
