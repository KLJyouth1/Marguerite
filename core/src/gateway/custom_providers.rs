//! 自定义服务商（多实例）存储与 RPC。
//!
//! # 为什么需要独立存储
//!
//! 内置目录的 `custom` / `custom_anthropic` 是**单实例**语义：`llm_profiles`
//! 以 provider 为 key，同一个 id 只能存在一份档案。用户需要「多家自建网关并存」
//! （不同 Base URL / 密钥 / 协议），因此这里维护一份 `custom_providers.json`，
//! 每条记录有稳定 id，并把每个模型 ID 物化成 `models.json` 里的一条模型档案：
//!
//! - provider id = `customcp_<slug>`（Anthropic 协议以 `_anthropic` 结尾，
//!   走 `model::provider_protocol` 的既有协议判定）；
//! - 每条档案的 `api_key_env` 指向该自定义服务商的分槽
//!   `MARGUERITE_API_KEY_CUSTOMCP_<SLUG>`，**明文密钥只落 `.env`**（沿用既有分槽机制）；
//! - 请求头 / 代理 / 超时存 `custom_providers.json`（不含密钥），运行时按
//!   `base_url` 查回（见 `transport_for_base_url`）。
//!
//! # 生效链
//!
//! 保存 → 写 `custom_providers.json` → 物化 `models.json` → 广播 `models.changed`
//! →（可选）`llm_profile::activate_profile_by_id` 写 `config.yaml` + 发布进程级
//! 生效快照。最后一步复用既有「激活即生效」路径，因此无需重启网关。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::sync::Notify;

use crate::gateway::_helpers::DEFAULT_HTTP_TIMEOUT_SECS;
use crate::gateway::protocol::RpcError;
use crate::persistence::config::Config;

const STORE_VERSION: u32 = 1;
/// 自定义服务商 provider id 前缀（前端据此把这类档案从通用服务商列表里排除）。
pub(crate) const PROVIDER_ID_PREFIX: &str = "customcp_";
const MIN_TIMEOUT_SECS: u64 = 5;
const MAX_TIMEOUT_SECS: u64 = 600;
const MAX_DETAIL_CHARS: usize = 240;

/// 一条自定义服务商（持久化形态）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomProvider {
    pub id: String,
    #[serde(default)]
    pub label: String,
    /// `openai` / `anthropic` / `custom`
    #[serde(default = "default_protocol")]
    pub protocol: String,
    #[serde(default)]
    pub base_url: String,
    #[serde(default)]
    pub models: Vec<String>,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default)]
    pub proxy: String,
    #[serde(default = "default_timeout_secs")]
    pub timeout_secs: u64,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub updated_at: String,
}

fn default_protocol() -> String {
    "openai".to_string()
}

fn default_timeout_secs() -> u64 {
    DEFAULT_HTTP_TIMEOUT_SECS
}

fn default_enabled() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CustomProviderStore {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub providers: Vec<CustomProvider>,
}

impl CustomProvider {
    fn provider_id(&self) -> String {
        provider_id_for(&self.id, &self.protocol)
    }

    fn env_slot(&self) -> String {
        Config::env_slot_name(&self.provider_id())
    }

    fn api_key_configured(&self) -> bool {
        Config::read_env_vars()
            .get(&self.env_slot())
            .is_some_and(|value| !value.trim().is_empty())
    }

    fn effective_timeout(&self) -> u64 {
        self.timeout_secs.clamp(MIN_TIMEOUT_SECS, MAX_TIMEOUT_SECS)
    }
}

/// 进程内可查的自定义传输参数（密钥不在其中）。
#[derive(Debug, Clone, Default)]
pub(crate) struct CustomTransport {
    pub headers: BTreeMap<String, String>,
    pub proxy: String,
    pub timeout_secs: u64,
}

pub(crate) fn store_path() -> PathBuf {
    Config::config_dir().join("custom_providers.json")
}

pub(crate) fn models_path() -> PathBuf {
    crate::model::selector::models_path()
}

fn load_store_from(path: &Path) -> Result<CustomProviderStore, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(CustomProviderStore {
                version: STORE_VERSION,
                providers: Vec::new(),
            });
        }
        Err(error) => return Err(format!("自定义服务商配置读取失败: {error}")),
    };
    if text.trim().is_empty() {
        return Ok(CustomProviderStore {
            version: STORE_VERSION,
            providers: Vec::new(),
        });
    }
    let mut store: CustomProviderStore =
        serde_json::from_str(&text).map_err(|e| format!("自定义服务商配置解析失败: {e}"))?;
    if store.version == 0 {
        store.version = STORE_VERSION;
    }
    Ok(store)
}

/// 原子写（tmp + rename），避免半截 JSON 被下一次读取当成合法状态。
fn save_store_to(path: &Path, store: &CustomProviderStore) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("配置目录创建失败: {e}"))?;
    }
    let payload =
        serde_json::to_string_pretty(store).map_err(|e| format!("自定义服务商序列化失败: {e}"))?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, payload).map_err(|e| format!("自定义服务商写入失败: {e}"))?;
    let backup = path.with_extension("json.bak");
    if path.exists() {
        if backup.exists() {
            std::fs::remove_file(&backup)
                .map_err(|e| format!("自定义服务商旧备份清理失败: {e}"))?;
        }
        std::fs::rename(path, &backup).map_err(|e| format!("自定义服务商原文件备份失败: {e}"))?;
    }
    if let Err(error) = std::fs::rename(&tmp, path) {
        let rollback = if backup.exists() {
            std::fs::rename(&backup, path).err()
        } else {
            None
        };
        return Err(match rollback {
            Some(rollback) => {
                format!("自定义服务商替换失败: {error}；恢复原文件也失败: {rollback}")
            }
            None => format!("自定义服务商替换失败: {error}"),
        });
    }
    if backup.exists() {
        if let Err(error) = std::fs::remove_file(&backup) {
            tracing::warn!(%error, "自定义服务商备份清理失败");
        }
    }
    crate::persistence::harden_private_file(path)
        .map_err(|e| format!("自定义服务商文件权限收紧失败: {e}"))?;
    Ok(())
}

pub(crate) fn load_store() -> Result<CustomProviderStore, String> {
    load_store_from(&store_path())
}

/// 规范化 Base URL：去空白 / 末尾斜杠，必须是 http(s)。
fn normalize_base_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().trim_end_matches('/').to_string();
    if trimmed.is_empty() {
        return Err("Base URL 不能为空".to_string());
    }
    let parsed = reqwest::Url::parse(&trimmed).map_err(|_| "Base URL 不是合法 URL".to_string())?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err("Base URL 必须是 http(s) 地址".to_string());
    }
    Ok(trimmed)
}

fn slugify(raw: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
        if out.len() >= 40 {
            break;
        }
    }
    out.trim_matches('-').to_string()
}

fn provider_id_for(id: &str, protocol: &str) -> String {
    let base = format!("{PROVIDER_ID_PREFIX}{}", slugify(id));
    if protocol.trim().eq_ignore_ascii_case("anthropic") {
        format!("{base}_anthropic")
    } else {
        base
    }
}

/// 把「自定义服务商」的原始 id 收敛到 `customcp_*` 命名空间。
///
/// # 为什么必须收敛（真机缺陷）
///
/// 有两条路会创建自定义档案：设置页的 `providers.upsert`（已加前缀）与
/// 输入框模型选择器的 `onboarding.llmProfile.upsert`（此前直接把 slug 当
/// provider id）。后者写 `providerId="deepseek"` 时，就在**内置服务商**的
/// 键下塞了一份自定义档案：同名模型出现两行、`llm_profiles` 映射互相覆盖、
/// 激活后列表显示的却是另一份 —— 用户看到的就是「模型自己漂移了」。
///
/// 收敛规则：已带前缀的原样返回（不重排既有 id），否则 `customcp_` + slug。
pub(crate) fn canonical_custom_provider_id(raw: &str) -> String {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.starts_with(PROVIDER_ID_PREFIX) {
        return trimmed;
    }
    let slug = slugify(&trimmed);
    if slug.is_empty() {
        format!("{PROVIDER_ID_PREFIX}custom")
    } else {
        format!("{PROVIDER_ID_PREFIX}{slug}")
    }
}

fn normalize_protocol(raw: &str) -> Result<String, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "openai" | "openai_compatible" | "openai-compatible" => Ok("openai".to_string()),
        "anthropic" | "anthropic_compatible" | "anthropic-compatible" => {
            Ok("anthropic".to_string())
        }
        "custom" => Ok("custom".to_string()),
        other => Err(format!(
            "未知协议类型: {other}（可选：openai / anthropic / custom）"
        )),
    }
}

fn parse_models(value: Option<&Value>) -> Result<Vec<String>, String> {
    let Some(value) = value else {
        return Err("模型 ID 不能为空".to_string());
    };
    let mut raw: Vec<String> = match value {
        Value::Array(items) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect(),
        Value::String(text) => text
            .split([',', '\n', '\r', ';'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect(),
        _ => return Err("模型 ID 必须是数组或逗号/换行分隔的文本".to_string()),
    };
    let mut seen = HashSet::new();
    raw.retain(|model| seen.insert(model.clone()));
    if raw.is_empty() {
        return Err("模型 ID 不能为空".to_string());
    }
    Ok(raw)
}

fn valid_header_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~".contains(ch))
}

fn parse_headers(value: Option<&Value>) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    let Some(value) = value else {
        return Ok(out);
    };
    match value {
        Value::Null => return Ok(out),
        Value::Object(map) => {
            for (name, raw) in map {
                let value = raw.as_str().unwrap_or_default().trim().to_string();
                if value.is_empty() {
                    continue;
                }
                let name = name.trim().to_string();
                if !valid_header_name(&name) {
                    return Err(format!("请求头名称非法: {name}"));
                }
                if value.contains('\r') || value.contains('\n') {
                    return Err(format!("请求头 {name} 的值不能包含换行"));
                }
                out.insert(name, value);
            }
        }
        Value::String(text) => {
            for line in text.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let Some((name, value)) = line.split_once(':') else {
                    return Err(format!("请求头行格式应为 Name: Value：{line}"));
                };
                let name = name.trim();
                let value = value.trim();
                if !valid_header_name(name) {
                    return Err(format!("请求头名称非法: {name}"));
                }
                if value.is_empty() {
                    continue;
                }
                if value.contains('\r') {
                    return Err(format!("请求头 {name} 的值不能包含换行"));
                }
                out.insert(name.to_string(), value.to_string());
            }
        }
        _ => return Err("请求头必须是对象或按行写的文本".to_string()),
    }
    Ok(out)
}

fn parse_timeout(params: &Value) -> Result<u64, String> {
    let raw = params
        .get("timeoutSecs")
        .or_else(|| params.get("timeout_secs"))
        .or_else(|| params.get("timeout"));
    let Some(raw) = raw else {
        return Ok(DEFAULT_HTTP_TIMEOUT_SECS);
    };
    let seconds = match raw {
        Value::Number(n) => n.as_u64().unwrap_or_default(),
        Value::String(s) => s.trim().parse::<u64>().unwrap_or_default(),
        _ => 0,
    };
    if seconds == 0 {
        return Err("超时必须是正整数秒".to_string());
    }
    if !(MIN_TIMEOUT_SECS..=MAX_TIMEOUT_SECS).contains(&seconds) {
        return Err(format!(
            "超时必须在 {MIN_TIMEOUT_SECS}–{MAX_TIMEOUT_SECS} 秒之间"
        ));
    }
    Ok(seconds)
}

/// 生成稳定且不重复的存储 id。
fn allocate_id(store: &CustomProviderStore, requested: &str, label: &str) -> String {
    let base = {
        let requested = slugify(requested);
        if requested.is_empty() {
            slugify(label)
        } else {
            requested
        }
    };
    let base = if base.is_empty() {
        format!("custom-{}", uuid::Uuid::new_v4().simple())
    } else {
        base
    };
    let mut candidate = base.clone();
    let mut index = 2;
    while store
        .providers
        .iter()
        .any(|provider| provider.id.eq_ignore_ascii_case(&candidate))
    {
        candidate = format!("{base}-{index}");
        index += 1;
    }
    candidate
}

fn unique_profile_id(
    reg: &crate::model::registry::ModelRegistry,
    prefix: &str,
    model: &str,
    index: usize,
) -> String {
    let model_slug = slugify(model);
    let model_slug = if model_slug.is_empty() {
        format!("model-{}", index + 1)
    } else {
        model_slug
    };
    let mut candidate = format!("{prefix}-{model_slug}");
    let mut suffix = 2;
    while reg.profiles.contains_key(&candidate) {
        candidate = format!("{prefix}-{model_slug}-{suffix}");
        suffix += 1;
    }
    candidate
}

// 预留的 apiKey/api_key 兼容读取口；当前生产路径由 onboarding 档案合并统一处理。
#[allow(dead_code)]
fn api_key_param(params: &Value) -> Option<String> {
    params
        .get("apiKey")
        .or_else(|| params.get("api_key"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn is_redacted_key(value: &str) -> bool {
    let v = value.trim();
    v.is_empty() || v.contains('•') || v == "***" || v.eq_ignore_ascii_case("[redacted]")
}

/// 物化：把一条自定义服务商的所有模型 ID 写成 models.json 档案。
///
/// 先移除该 provider 的旧档案，再按当前模型清单重建；活动档案若属于它，
/// 由调用方负责重新激活，避免「编辑后主模型指向不存在的档案」。
fn materialize_profiles(provider: &CustomProvider) -> Result<Vec<String>, String> {
    use crate::model::registry::{ModelCapabilities, ModelProfile, ProfileKind};
    use crate::model::selector::ModelSelector;

    let mut selector = ModelSelector::load().map_err(|e| format!("模型档案加载失败: {e}"))?;
    let provider_id = provider.provider_id();
    // 重建会先删旧档案：若当前生效档案正属于这家服务商，删完必须**原地接回**
    // （同一模型名优先），否则用户只是改了个模型清单，主模型就漂到别的服务商。
    let previous_active = selector.registry().active.clone();
    let previous_active_model = selector
        .registry()
        .get(&previous_active)
        .map(|p| p.model.clone());
    let active_belongs_here = selector
        .registry()
        .get(&previous_active)
        .map(|p| p.provider.eq_ignore_ascii_case(&provider_id) && !p.builtin)
        .unwrap_or(false);
    let stale: Vec<String> = selector
        .registry()
        .list()
        .iter()
        .filter(|p| p.provider.eq_ignore_ascii_case(&provider_id) && !p.builtin)
        .map(|p| p.id.clone())
        .collect();
    let mut deferred_last_stale = None;
    for id in stale {
        if selector.registry().profiles.len() == 1 {
            deferred_last_stale = Some(id);
            break;
        }
        selector
            .registry_mut()
            .remove(&id)
            .map_err(|e| format!("旧模型档案删除失败: {e}"))?;
    }

    let api_key_env = provider.env_slot();
    let prefix = provider_id.clone();
    let mut ids = Vec::new();
    for (index, model) in provider.models.iter().enumerate() {
        let id = unique_profile_id(selector.registry(), &prefix, model, index);
        let profile = ModelProfile {
            id: id.clone(),
            label: format!("{} · {}", provider.label, model),
            provider: provider_id.clone(),
            base_url: provider.base_url.clone(),
            api_key: String::new(),
            api_key_env: api_key_env.clone(),
            model: model.clone(),
            kind: ProfileKind::Custom,
            builtin: false,
            temperature: 0.7,
            max_tokens: 4096,
            tier: crate::model::tier::ModelTier::Balanced,
            tier_caps: crate::model::tier::TierCaps::default(),
            tier_caps_declared: false,
            // 自定义 OpenAI 兼容端点默认 Chat；Anthropic 协议同样只能 chat。
            wire_api: crate::model::wire::WireApi::Chat,
            capabilities: ModelCapabilities::default(),
            capability: Default::default(),
            deprecated: None,
        };
        selector.registry_mut().upsert(profile);
        ids.push(id);
    }
    if let Some(id) = deferred_last_stale {
        selector
            .registry_mut()
            .remove(&id)
            .map_err(|e| format!("最后一条旧模型档案删除失败: {e}"))?;
    }
    // 生效档案若在重建中被删掉：优先接回同名模型，其次内置档案。
    if active_belongs_here && !selector.registry().profiles.contains_key(&previous_active) {
        let same_model = ids
            .iter()
            .find(|id| {
                selector
                    .registry()
                    .get(id)
                    .map(|p| Some(&p.model) == previous_active_model.as_ref())
                    .unwrap_or(false)
            })
            .cloned();
        let replacement = same_model.or_else(|| {
            selector
                .registry()
                .list()
                .iter()
                .find(|p| p.builtin)
                .map(|p| p.id.clone())
        });
        if let Some(id) = replacement {
            // 接不回同名模型时退回内置档案：**绝不**留给 remove() 的通用兜底，
            // 否则「改模型清单」会把主模型换成任意一份自定义档案。
            let _ = selector.registry_mut().set_active(&id);
        }
    }
    selector
        .save()
        .map_err(|e| format!("模型档案写入失败: {e}"))?;
    Ok(ids)
}

fn remove_profiles(provider_id: &str) -> Result<Vec<String>, String> {
    use crate::model::selector::ModelSelector;
    let mut selector = ModelSelector::load().map_err(|e| format!("模型档案加载失败: {e}"))?;
    let stale: Vec<String> = selector
        .registry()
        .list()
        .iter()
        .filter(|p| p.provider.eq_ignore_ascii_case(provider_id) && !p.builtin)
        .map(|p| p.id.clone())
        .collect();
    for id in &stale {
        selector
            .registry_mut()
            .remove(id)
            .map_err(|e| format!("模型档案删除失败: {e}"))?;
    }
    selector
        .save()
        .map_err(|e| format!("模型档案写入失败: {e}"))?;
    Ok(stale)
}

/// 当活动档案属于即将停用/删除的自定义服务商时，回退到内置档案。
fn fallback_active_profile(
    ctx: &crate::gateway::methods::GatewayContext,
) -> Result<String, String> {
    use crate::model::selector::ModelSelector;
    let mut selector = ModelSelector::load().map_err(|e| format!("模型档案加载失败: {e}"))?;
    let candidate = selector
        .registry()
        .list()
        .iter()
        .find(|p| p.builtin && !p.id.starts_with(PROVIDER_ID_PREFIX))
        .map(|p| p.id.clone())
        .ok_or_else(|| "没有可回退的内置模型档案".to_string())?;
    selector
        .use_active(&candidate)
        .map_err(|e| format!("回退主模型失败: {e}"))?;
    // `activate_profile_by_id` 现在只返回 `Result<(), String>`（激活/镜像/发布
    // 生效快照的职责已内聚）；本函数的契约仍是「返回回退到的档案 id」。
    crate::gateway::llm_profile::activate_profile_by_id(ctx, &candidate)?;
    Ok(candidate)
}

fn active_profile_id() -> String {
    crate::model::selector::ModelSelector::load()
        .ok()
        .map(|selector| selector.registry().active.clone())
        .unwrap_or_default()
}

fn profile_ids_for(provider_id: &str) -> Vec<String> {
    use crate::model::selector::ModelSelector;
    ModelSelector::load()
        .map(|selector| {
            selector
                .registry()
                .list()
                .iter()
                .filter(|p| p.provider.eq_ignore_ascii_case(provider_id) && !p.builtin)
                .map(|p| p.id.clone())
                .collect()
        })
        .unwrap_or_default()
}

fn provider_row(provider: &CustomProvider) -> Value {
    let provider_id = provider.provider_id();
    let profile_ids = profile_ids_for(&provider_id);
    let active_profile = active_profile_id();
    let active = !active_profile.is_empty() && profile_ids.iter().any(|id| id == &active_profile);
    json!({
        "id": provider.id,
        "label": provider.label,
        "protocol": provider.protocol,
        "providerId": provider_id,
        "baseUrl": provider.base_url,
        "models": provider.models,
        "headers": provider.headers,
        "proxy": provider.proxy,
        "timeoutSecs": provider.effective_timeout(),
        "enabled": provider.enabled,
        "apiKeyEnv": provider.env_slot(),
        "apiKeyConfigured": provider.api_key_configured(),
        "profileIds": profile_ids,
        "active": active,
        "activeProfileId": if active { active_profile } else { String::new() },
        "createdAt": provider.created_at,
        "updatedAt": provider.updated_at,
    })
}

/// `providers.custom.list`：列出全部自定义服务商（含落盘位置，便于核对）。
pub(crate) fn custom_list() -> Value {
    match load_store() {
        Ok(store) => json!({
            "ok": true,
            "providers": store.providers.iter().map(provider_row).collect::<Vec<_>>(),
            "count": store.providers.len(),
            "storePath": store_path().display().to_string(),
            "modelsPath": models_path().display().to_string(),
            "envPath": Config::config_dir().join(".env").display().to_string(),
        }),
        Err(error) => json!({ "ok": false, "error": error, "providers": [] }),
    }
}

type UpsertPayload = (
    String,
    Option<String>,
    String,
    String,
    Vec<String>,
    BTreeMap<String, String>,
    String,
    u64,
    bool,
);

fn validate_upsert_payload(params: &Value) -> Result<UpsertPayload, RpcError> {
    let protocol_raw = params
        .get("protocol")
        .and_then(Value::as_str)
        .unwrap_or("openai");
    let protocol = normalize_protocol(protocol_raw).map_err(|e| {
        RpcError::new("CUSTOM_PROVIDER_INVALID", e)
            .with_details(json!({ "field": "protocol", "layer": "validation" }))
    })?;
    let base_url = normalize_base_url(
        params
            .get("baseUrl")
            .or_else(|| params.get("base_url"))
            .and_then(Value::as_str)
            .unwrap_or(""),
    )
    .map_err(|e| {
        RpcError::new("CUSTOM_PROVIDER_INVALID", e)
            .with_details(json!({ "field": "baseUrl", "layer": "validation" }))
    })?;
    let models = parse_models(params.get("models")).map_err(|e| {
        RpcError::new("CUSTOM_PROVIDER_INVALID", e)
            .with_details(json!({ "field": "models", "layer": "validation" }))
    })?;
    let headers = parse_headers(params.get("headers")).map_err(|e| {
        RpcError::new("CUSTOM_PROVIDER_INVALID", e)
            .with_details(json!({ "field": "headers", "layer": "validation" }))
    })?;
    let proxy = params
        .get("proxy")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if !proxy.is_empty() {
        let parsed = reqwest::Url::parse(&proxy).map_err(|_| {
            RpcError::new("CUSTOM_PROVIDER_INVALID", "代理不是合法 URL")
                .with_details(json!({ "field": "proxy", "layer": "validation" }))
        })?;
        // reqwest 未启用 socks feature：只声明真正可用的 http(s) 代理，
        // 免得「保存成功、运行时建连失败」。
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(
                RpcError::new("CUSTOM_PROVIDER_INVALID", "代理必须是 http(s) 地址")
                    .with_details(json!({ "field": "proxy", "layer": "validation" })),
            );
        }
    }
    let timeout_secs = parse_timeout(params).map_err(|e| {
        RpcError::new("CUSTOM_PROVIDER_INVALID", e)
            .with_details(json!({ "field": "timeoutSecs", "layer": "validation" }))
    })?;
    let requested_id = params
        .get("id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let label = params
        .get("label")
        .or_else(|| params.get("displayName"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let enabled = params
        .get("enabled")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    Ok((
        protocol,
        if requested_id.is_empty() {
            None
        } else {
            Some(requested_id)
        },
        base_url,
        label,
        models,
        headers,
        proxy,
        timeout_secs,
        enabled,
    ))
}

/// `providers.custom.upsert`：新增 / 编辑一条自定义服务商。
pub(crate) fn custom_upsert(
    ctx: &crate::gateway::methods::GatewayContext,
    params: &Value,
) -> Result<Value, RpcError> {
    let (protocol, requested_id, base_url, label, models, headers, proxy, timeout_secs, enabled) =
        validate_upsert_payload(params)?;

    let mut store = load_store().map_err(|e| {
        RpcError::new("CUSTOM_STORE_LOAD_FAILED", e).with_details(json!({ "layer": "store" }))
    })?;
    let editing = requested_id.as_ref().and_then(|id| {
        store
            .providers
            .iter()
            .position(|p| p.id.eq_ignore_ascii_case(id))
    });
    let previous_provider = editing.map(|index| store.providers[index].clone());
    let id = match (requested_id.as_ref(), editing) {
        (Some(_), Some(index)) => store.providers[index].id.clone(),
        (Some(_), None) => {
            return Err(RpcError::new(
                "CUSTOM_PROVIDER_NOT_FOUND",
                "要编辑的自定义服务商不存在，请刷新列表后重试",
            )
            .with_details(json!({ "layer": "validation" })))
        }
        (None, _) => allocate_id(&store, "", if label.is_empty() { "custom" } else { &label }),
    };
    let effective_label = match (label.is_empty(), editing) {
        (true, Some(index)) => store.providers[index].label.clone(),
        // 用户没填显示名时用稳定 id，而不是写死某一种语言的自定义文案。
        (true, None) => id.clone(),
        (false, _) => label,
    };

    // 同一 Base URL 只允许一条启用的自定义服务商：运行时按 base_url 查回头/代理，
    // 重复会让「另一家的请求头」被错误套用。
    if enabled {
        if let Some(conflict) = store.providers.iter().find(|p| {
            p.enabled
                && !p.id.eq_ignore_ascii_case(&id)
                && normalize_base_url(&p.base_url)
                    .map(|url| url.eq_ignore_ascii_case(&base_url))
                    .unwrap_or(false)
        }) {
            return Err(RpcError::new(
                "CUSTOM_PROVIDER_DUPLICATE_ENDPOINT",
                format!("Base URL 已被自定义服务商「{}」使用", conflict.label),
            )
            .with_details(json!({ "field": "baseUrl", "layer": "validation" })));
        }
    }

    // 凭据：显式密钥写 .env 分槽（仅变量名入库）；空值 + clearApiKey 删除；
    // 未提供则保持现状。redaction mask 一律视为「保持不变」。
    let provider_stub = CustomProvider {
        id: id.clone(),
        label: effective_label.clone(),
        protocol: protocol.clone(),
        base_url: base_url.clone(),
        models: models.clone(),
        headers: headers.clone(),
        proxy: proxy.clone(),
        timeout_secs,
        enabled,
        created_at: String::new(),
        updated_at: String::new(),
    };
    let slot_owner = provider_stub.provider_id();
    let key_param = params
        .get("apiKey")
        .or_else(|| params.get("api_key"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let clear_api_key = params
        .get("clearApiKey")
        .or_else(|| params.get("clear_api_key"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if !key_param.is_empty() && !is_redacted_key(key_param) {
        if key_param.contains('\n') || key_param.contains('\r') {
            return Err(
                RpcError::new("CUSTOM_PROVIDER_INVALID", "API Key 不能包含换行")
                    .with_details(json!({ "field": "apiKey", "layer": "validation" })),
            );
        }
        Config::write_env_key_slot(&slot_owner, key_param).ok_or_else(|| {
            RpcError::new("CUSTOM_KEY_WRITE_FAILED", "API Key 写入 .env 失败")
                .with_details(json!({ "layer": "store" }))
        })?;
    } else if clear_api_key {
        let slot = Config::env_slot_name(&slot_owner);
        let exists = Config::read_env_vars()
            .get(&slot)
            .is_some_and(|value| !value.is_empty());
        if exists && !Config::remove_env_key_slot(&slot_owner) {
            return Err(RpcError::new(
                "CUSTOM_KEY_REMOVE_FAILED",
                "API Key 从 .env 删除失败，服务商配置未保存",
            ));
        }
    }
    // 协议切换会改变 provider id（Anthropic 家族靠 `_anthropic` 后缀判定），
    // 分槽名也随之变化。未重新输入密钥时必须把旧槽迁到新槽，否则「只改协议」
    // 会让原本可用的服务商突然变成无密钥。
    if let Some(previous) = &previous_provider {
        if !previous.provider_id().eq_ignore_ascii_case(&slot_owner) {
            let previous_slot = previous.env_slot();
            let previous_value = Config::read_env_vars()
                .get(&previous_slot)
                .cloned()
                .filter(|value| !value.trim().is_empty());
            if (key_param.is_empty() || is_redacted_key(key_param)) && !clear_api_key {
                if let Some(value) = &previous_value {
                    Config::write_env_key_slot(&slot_owner, value).ok_or_else(|| {
                        RpcError::new(
                            "CUSTOM_KEY_WRITE_FAILED",
                            "协议切换时 API Key 迁移失败，旧密钥已保留",
                        )
                        .with_details(json!({ "layer": "store" }))
                    })?;
                }
            }
            if previous_value.is_some() && !Config::remove_env_key_slot(&previous.provider_id()) {
                return Err(RpcError::new(
                    "CUSTOM_KEY_REMOVE_FAILED",
                    "协议切换时旧 API Key 分槽删除失败，服务商配置未保存",
                ));
            }
        }
    }

    let now = chrono::Utc::now().to_rfc3339();
    let provider = CustomProvider {
        id: id.clone(),
        label: effective_label,
        protocol,
        base_url,
        models,
        headers,
        proxy,
        timeout_secs,
        enabled,
        created_at: editing
            .map(|index| store.providers[index].created_at.clone())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| now.clone()),
        updated_at: now,
    };

    if let Some(index) = editing {
        store.providers[index] = provider.clone();
    } else {
        store.providers.push(provider.clone());
    }
    store.version = STORE_VERSION;
    save_store_to(&store_path(), &store).map_err(|e| {
        RpcError::new("CUSTOM_STORE_SAVE_FAILED", e).with_details(json!({ "layer": "store" }))
    })?;

    // 停用：移除该 provider 的档案；若它是当前主模型，先回退内置档案再删。
    // 活动判定必须在删除旧档案**之前**做，否则协议切换后查不到旧档案。
    let active_profile = active_profile_id();
    let was_active = previous_provider.as_ref().is_some_and(|previous| {
        profile_ids_for(&previous.provider_id())
            .iter()
            .any(|id| id == &active_profile)
    }) || profile_ids_for(&provider.provider_id())
        .iter()
        .any(|id| id == &active_profile);

    // 协议切换后旧 provider id 的档案必须一并删除，否则 models.json 会留下
    // 一批永远无法再被本面板管理的孤儿档案。
    if let Some(previous) = &previous_provider {
        if !previous
            .provider_id()
            .eq_ignore_ascii_case(&provider.provider_id())
        {
            remove_profiles(&previous.provider_id()).map_err(|e| {
                RpcError::new("CUSTOM_PROFILES_SAVE_FAILED", e)
                    .with_details(json!({ "layer": "profiles" }))
            })?;
        }
    }
    if !provider.enabled {
        if was_active {
            fallback_active_profile(ctx).map_err(|e| {
                RpcError::new("CUSTOM_PROVIDER_FALLBACK_FAILED", e)
                    .with_details(json!({ "layer": "activation" }))
            })?;
        }
        remove_profiles(&provider.provider_id()).map_err(|e| {
            RpcError::new("CUSTOM_PROFILES_SAVE_FAILED", e)
                .with_details(json!({ "layer": "profiles" }))
        })?;
    } else {
        materialize_profiles(&provider).map_err(|e| {
            RpcError::new("CUSTOM_PROFILES_SAVE_FAILED", e)
                .with_details(json!({ "layer": "profiles" }))
        })?;
        let activate = params
            .get("activate")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let mut activated = false;
        let mut activation_error = String::new();
        if activate || was_active {
            let target = profile_ids_for(&provider.provider_id()).into_iter().next();
            if let Some(profile_id) = target {
                match crate::gateway::llm_profile::activate_profile_by_id(ctx, &profile_id) {
                    Ok(()) => activated = true,
                    Err(error) => activation_error = error,
                }
            } else {
                activation_error = "服务商已保存，但没有可激活的模型档案".to_string();
            }
        }
        crate::events::product::emit(
            "models.changed",
            "",
            json!({ "reason": "custom_provider_upsert", "provider_id": provider.provider_id() }),
        );
        let activation_required = activate || was_active;
        return Ok(json!({
            "ok": !activation_required || activated,
            "saved": true,
            "activated": activated,
            "error": if activation_required && !activated {
                format!("服务商已保存，但主模型激活失败: {activation_error}")
            } else {
                String::new()
            },
            "activationError": activation_error,
            "provider": provider_row(&provider),
            "storePath": store_path().display().to_string(),
            "modelsPath": models_path().display().to_string(),
            "restartRequired": false,
        }));
    }
    crate::events::product::emit(
        "models.changed",
        "",
        json!({ "reason": "custom_provider_upsert", "provider_id": provider.provider_id() }),
    );
    Ok(json!({
        "ok": true,
        "saved": true,
        "activated": false,
        "provider": provider_row(&provider),
        "storePath": store_path().display().to_string(),
        "modelsPath": models_path().display().to_string(),
        "restartRequired": false,
    }))
}

fn affected_for(provider: &CustomProvider) -> Value {
    let profile_ids = profile_ids_for(&provider.provider_id());
    let routing = crate::persistence::config::Config::load()
        .map(|cfg| {
            cfg.model_routing
                .candidate_models
                .iter()
                .filter(|id| profile_ids.iter().any(|p| p == *id))
                .cloned()
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let active_profile = active_profile_id();
    let active = !active_profile.is_empty() && profile_ids.iter().any(|id| id == &active_profile);
    json!({
        "active": active,
        "activeProfileId": if active { active_profile } else { String::new() },
        "profileIds": profile_ids,
        "routingCandidates": routing,
        "envSlot": provider.env_slot(),
        "sessionImpact": if active { "all_sessions" } else { "none" },
    })
}

/// `providers.custom.remove`：`dryRun=true` 只回传影响面，真正删除需二次确认。
pub(crate) fn custom_remove(
    ctx: &crate::gateway::methods::GatewayContext,
    params: &Value,
) -> Result<Value, RpcError> {
    let id = params
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| RpcError::new("CUSTOM_PROVIDER_INVALID", "缺少 id"))?;
    let dry_run = params
        .get("dryRun")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let force = params
        .get("force")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut store = load_store().map_err(|e| RpcError::new("CUSTOM_STORE_LOAD_FAILED", e))?;
    let Some(index) = store
        .providers
        .iter()
        .position(|p| p.id.eq_ignore_ascii_case(id))
    else {
        return Err(RpcError::new(
            "CUSTOM_PROVIDER_NOT_FOUND",
            "自定义服务商不存在，请刷新列表",
        ));
    };
    let provider = store.providers[index].clone();
    if dry_run {
        return Ok(json!({
            "ok": true,
            "dryRun": true,
            "provider": provider_row(&provider),
            "affected": affected_for(&provider),
        }));
    }
    let affected = affected_for(&provider);
    if affected["active"].as_bool().unwrap_or(false) && !force {
        return Err(RpcError::new(
            "CUSTOM_PROVIDER_ACTIVE",
            "该自定义服务商正作为当前主模型使用，删除会切换所有会话的模型；请先切换模型或确认强制删除",
        )
        .with_details(json!({ "affected": affected, "layer": "validation" })));
    }
    if affected["active"].as_bool().unwrap_or(false) {
        fallback_active_profile(ctx).map_err(|e| {
            RpcError::new("CUSTOM_PROVIDER_FALLBACK_FAILED", e)
                .with_details(json!({ "layer": "activation" }))
        })?;
    }
    store.providers.remove(index);
    store.version = STORE_VERSION;
    save_store_to(&store_path(), &store).map_err(|e| {
        RpcError::new("CUSTOM_STORE_SAVE_FAILED", e).with_details(json!({ "layer": "store" }))
    })?;
    let removed_profiles = remove_profiles(&provider.provider_id()).map_err(|e| {
        RpcError::new("CUSTOM_PROFILES_SAVE_FAILED", e).with_details(json!({ "layer": "profiles" }))
    })?;
    let slot = provider.env_slot();
    let key_existed = Config::read_env_vars()
        .get(&slot)
        .is_some_and(|value| !value.is_empty());
    let key_removed = Config::remove_env_key_slot(&provider.provider_id());
    if key_existed && !key_removed {
        return Err(RpcError::new(
            "CUSTOM_KEY_REMOVE_FAILED",
            "服务商与模型档案已删除，但 API Key 从 .env 删除失败",
        ));
    }
    crate::events::product::emit(
        "models.changed",
        "",
        json!({ "reason": "custom_provider_remove", "provider_id": provider.provider_id() }),
    );
    Ok(json!({
        "ok": true,
        "removed": true,
        "affected": affected,
        "removedProfiles": removed_profiles,
        "storePath": store_path().display().to_string(),
    }))
}

/// `providers.custom.setEnabled`：启用 = 重建档案；停用 = 删除档案（活动项需 force）。
pub(crate) fn custom_set_enabled(
    ctx: &crate::gateway::methods::GatewayContext,
    params: &Value,
) -> Result<Value, RpcError> {
    let id = params
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| RpcError::new("CUSTOM_PROVIDER_INVALID", "缺少 id"))?;
    let enabled = params
        .get("enabled")
        .and_then(Value::as_bool)
        .ok_or_else(|| RpcError::new("CUSTOM_PROVIDER_INVALID", "缺少 enabled"))?;
    let force = params
        .get("force")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let mut store = load_store().map_err(|e| RpcError::new("CUSTOM_STORE_LOAD_FAILED", e))?;
    let Some(index) = store
        .providers
        .iter()
        .position(|p| p.id.eq_ignore_ascii_case(id))
    else {
        return Err(RpcError::new(
            "CUSTOM_PROVIDER_NOT_FOUND",
            "自定义服务商不存在，请刷新列表",
        ));
    };
    let mut provider = store.providers[index].clone();
    let affected = affected_for(&provider);
    if !enabled && affected["active"].as_bool().unwrap_or(false) && !force {
        return Err(RpcError::new(
            "CUSTOM_PROVIDER_ACTIVE",
            "该自定义服务商正作为当前主模型使用，停用会切换所有会话的模型；请先切换模型或确认强制停用",
        )
        .with_details(json!({ "affected": affected, "layer": "validation" })));
    }
    if !enabled && affected["active"].as_bool().unwrap_or(false) {
        fallback_active_profile(ctx).map_err(|e| {
            RpcError::new("CUSTOM_PROVIDER_FALLBACK_FAILED", e)
                .with_details(json!({ "layer": "activation" }))
        })?;
    }
    provider.enabled = enabled;
    provider.updated_at = chrono::Utc::now().to_rfc3339();
    store.providers[index] = provider.clone();
    save_store_to(&store_path(), &store).map_err(|e| {
        RpcError::new("CUSTOM_STORE_SAVE_FAILED", e).with_details(json!({ "layer": "store" }))
    })?;
    if enabled {
        materialize_profiles(&provider).map_err(|e| {
            RpcError::new("CUSTOM_PROFILES_SAVE_FAILED", e)
                .with_details(json!({ "layer": "profiles" }))
        })?;
    } else {
        remove_profiles(&provider.provider_id()).map_err(|e| {
            RpcError::new("CUSTOM_PROFILES_SAVE_FAILED", e)
                .with_details(json!({ "layer": "profiles" }))
        })?;
    }
    crate::events::product::emit(
        "models.changed",
        "",
        json!({ "reason": "custom_provider_toggle", "provider_id": provider.provider_id() }),
    );
    Ok(json!({
        "ok": true,
        "provider": provider_row(&provider),
        "affected": affected,
        "restartRequired": false,
    }))
}

// ---------------------------------------------------------------------------
// 运行时传输参数查询
// ---------------------------------------------------------------------------

fn normalized_for_lookup(raw: &str) -> String {
    raw.trim().trim_end_matches('/').to_ascii_lowercase()
}

/// 按 Base URL 查回自定义传输参数（请求头 / 代理 / 超时）。
///
/// 运行时拿到的是 `LLMConfig`，它不带 provider id；而自定义服务商的 Base URL
/// 在保存时已强制唯一，因此 base_url 就是稳定的传输身份。
pub(crate) fn transport_for_base_url(base_url: &str) -> Option<CustomTransport> {
    let store = load_store().ok()?;
    let needle = normalized_for_lookup(base_url);
    store
        .providers
        .iter()
        .filter(|p| p.enabled)
        .find(|p| normalized_for_lookup(&p.base_url) == needle)
        .map(|p| CustomTransport {
            headers: p.headers.clone(),
            proxy: p.proxy.clone(),
            timeout_secs: p.effective_timeout(),
        })
}

// ---------------------------------------------------------------------------
// 验证取消：`providers.validate` 的后端任务级取消
// ---------------------------------------------------------------------------
//
// 前端 abort 只能丢弃本地 pending，**不会**通知后端；若不额外登记取消信号，
// 点「取消验证」后 HTTP 请求仍会在后台跑到超时。这里按 requestId 登记一次性
// 取消信号，验证任务的所有网络 await 都 `select!` 等它，命中即 drop 掉
// reqwest future（连接随之中止），并立刻返回 `cancelled:true`。

#[derive(Debug, Default)]
struct ValidateCancelSignal {
    cancelled: AtomicBool,
    notify: Notify,
}

impl ValidateCancelSignal {
    fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        self.notify.notify_waiters();
    }

    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    async fn cancelled(&self) {
        loop {
            let notified = self.notify.notified();
            if self.is_cancelled() {
                return;
            }
            notified.await;
        }
    }
}

type ValidateRegistry = Mutex<HashMap<String, Arc<ValidateCancelSignal>>>;

fn validate_registry() -> &'static ValidateRegistry {
    static REGISTRY: OnceLock<ValidateRegistry> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

struct ValidateCancelGuard {
    request_id: String,
    signal: Arc<ValidateCancelSignal>,
}

impl Drop for ValidateCancelGuard {
    fn drop(&mut self) {
        let mut registry = validate_registry()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        // 只注销自己的信号，避免同 id 的新一轮验证被旧 guard 误删。
        if registry
            .get(&self.request_id)
            .is_some_and(|existing| Arc::ptr_eq(existing, &self.signal))
        {
            registry.remove(&self.request_id);
        }
    }
}

fn register_validate_cancel(request_id: &str) -> (Arc<ValidateCancelSignal>, ValidateCancelGuard) {
    let signal = Arc::new(ValidateCancelSignal::default());
    validate_registry()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(request_id.to_string(), Arc::clone(&signal));
    (
        signal.clone(),
        ValidateCancelGuard {
            request_id: request_id.to_string(),
            signal,
        },
    )
}

/// `providers.validate.cancel`：命中并唤醒指定的在途验证。
pub(crate) fn cancel_validate(request_id: &str) -> bool {
    if request_id.trim().is_empty() {
        return false;
    }
    let signal = validate_registry()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(request_id.trim())
        .cloned();
    match signal {
        Some(signal) => {
            signal.cancel();
            true
        }
        None => false,
    }
}

fn cancelled_validation(
    request_id: &str,
    attempts: &[Value],
    models_count: usize,
    model: &str,
) -> Value {
    json!({
        "ok": true,
        "valid": false,
        "cancelled": true,
        "requestId": request_id,
        "via": Value::Null,
        "category": "cancelled",
        "advice": "",
        "httpStatus": Value::Null,
        "latencyMs": 0,
        "modelsCount": models_count,
        "hitModel": model,
        "detail": "Validation cancelled by the user",
        "attempts": attempts,
    })
}

// ---------------------------------------------------------------------------
// providers.validate：真实连接验证
// ---------------------------------------------------------------------------

fn models_url(base_url: &str) -> String {
    let base = base_url.trim().trim_end_matches('/');
    if base.ends_with("/v1") {
        format!("{base}/models")
    } else {
        format!("{base}/v1/models")
    }
}

fn truncate_chars(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_string();
    }
    let mut out: String = text.chars().take(limit).collect();
    out.push('…');
    out
}

fn redact_secret(text: &str, secret: &str) -> String {
    if secret.is_empty() {
        return text.to_string();
    }
    text.replace(secret, "<redacted>")
}

fn classify_status(status: u16, body: &str) -> (&'static str, &'static str) {
    let lower = body.to_ascii_lowercase();
    match status {
        401 => ("auth_invalid", "check_api_key"),
        402 => ("rate_limited_or_quota", "check_quota"),
        403 => {
            if lower.contains("quota")
                || lower.contains("billing")
                || lower.contains("insufficient")
            {
                ("rate_limited_or_quota", "check_quota")
            } else {
                ("refused_by_policy", "check_policy")
            }
        }
        404 => {
            if lower.contains("model") {
                ("model_not_found", "check_model")
            } else {
                ("unknown", "check_base_url")
            }
        }
        408 | 504 => ("timeout", "retry_later"),
        429 => ("rate_limited_or_quota", "check_quota"),
        400 if lower.contains("model")
            && (lower.contains("not found") || lower.contains("does not exist")) =>
        {
            ("model_not_found", "check_model")
        }
        400 => ("unknown", "check_fields"),
        451 => ("refused_by_policy", "check_policy"),
        s if (500..600).contains(&s) => ("provider_unreachable", "retry_later"),
        _ => ("unknown", "check_fields"),
    }
}

fn transport_error_category(error: &reqwest::Error) -> (&'static str, &'static str) {
    if error.is_timeout() {
        ("timeout", "retry_later")
    } else {
        ("provider_unreachable", "check_proxy_or_tls")
    }
}

fn parse_model_ids(value: &Value) -> Vec<String> {
    let array = value
        .get("data")
        .and_then(Value::as_array)
        .or_else(|| value.get("models").and_then(Value::as_array));
    let Some(array) = array else {
        return Vec::new();
    };
    array
        .iter()
        .filter_map(|row| {
            row.get("id")
                .or_else(|| row.get("name"))
                .or_else(|| row.get("model"))
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .collect()
}

fn build_validate_headers(
    protocol: &str,
    api_key: &str,
    headers: &BTreeMap<String, String>,
) -> Result<reqwest::header::HeaderMap, String> {
    use reqwest::header::{HeaderMap, HeaderName, HeaderValue, AUTHORIZATION, CONTENT_TYPE};

    let mut out = HeaderMap::new();
    out.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    let has_auth = headers.keys().any(|name| {
        name.eq_ignore_ascii_case("authorization") || name.eq_ignore_ascii_case("x-api-key")
    });
    if !api_key.trim().is_empty() && !has_auth {
        if protocol == "anthropic" {
            // 与运行时 `customcp_*_anthropic` 的协议判定保持一致：
            // AnthropicCompatible → Authorization: Bearer。
            out.insert(
                AUTHORIZATION,
                HeaderValue::from_str(&format!("Bearer {}", api_key.trim()))
                    .map_err(|_| "API Key 含非法字符".to_string())?,
            );
            out.insert("anthropic-version", HeaderValue::from_static("2023-06-01"));
        } else {
            out.insert(
                AUTHORIZATION,
                HeaderValue::from_str(&format!("Bearer {}", api_key.trim()))
                    .map_err(|_| "API Key 含非法字符".to_string())?,
            );
        }
    } else if protocol == "anthropic" {
        out.insert("anthropic-version", HeaderValue::from_static("2023-06-01"));
    }
    for (name, value) in headers {
        let name = HeaderName::from_bytes(name.as_bytes())
            .map_err(|_| format!("请求头名称非法: {name}"))?;
        let value = HeaderValue::from_str(value).map_err(|_| format!("请求头 {name} 的值非法"))?;
        out.insert(name, value);
    }
    Ok(out)
}

fn validation_client(proxy: &str, timeout_secs: u64) -> Result<reqwest::Client, String> {
    let mut builder = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(PROBE_CONNECT_SECS))
        .timeout(Duration::from_secs(timeout_secs));
    if !proxy.trim().is_empty() {
        builder = builder
            .proxy(reqwest::Proxy::all(proxy.trim()).map_err(|e| format!("代理配置无效: {e}"))?);
    }
    builder
        .build()
        .map_err(|e| format!("HTTP 客户端创建失败: {e}"))
}

/// `providers.validate`：优先 `GET {base}/models`，失败再退到一次最小
/// `chat/completions`（`max_tokens=1`），并给出分类原因、状态码与耗时。
pub(crate) async fn custom_validate(params: &Value) -> Value {
    let request_id = params
        .get("requestId")
        .or_else(|| params.get("request_id"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("validate-{}", uuid::Uuid::new_v4().simple()));
    let (cancel_signal, _cancel_guard) = register_validate_cancel(&request_id);
    if cancel_signal.is_cancelled() {
        return cancelled_validation(&request_id, &[], 0, "");
    }
    let protocol = match normalize_protocol(
        params
            .get("protocol")
            .and_then(Value::as_str)
            .unwrap_or("openai"),
    ) {
        Ok(protocol) => protocol,
        Err(error) => {
            return json!({ "ok": true, "valid": false, "category": "unknown", "advice": "check_fields", "detail": error, "attempts": [] })
        }
    };
    let base_url = match normalize_base_url(
        params
            .get("baseUrl")
            .or_else(|| params.get("base_url"))
            .and_then(Value::as_str)
            .unwrap_or(""),
    ) {
        Ok(url) => url,
        Err(error) => {
            return json!({ "ok": true, "valid": false, "category": "unknown", "advice": "check_base_url", "detail": error, "attempts": [] })
        }
    };
    let model = params
        .get("model")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let model = match model {
        Some(model) => model,
        None => {
            return json!({ "ok": true, "valid": false, "category": "model_not_found", "advice": "check_model", "detail": "验证需要至少一个模型 ID", "attempts": [] })
        }
    };
    let headers = match parse_headers(params.get("headers")) {
        Ok(headers) => headers,
        Err(error) => {
            return json!({ "ok": true, "valid": false, "category": "unknown", "advice": "check_fields", "detail": error, "attempts": [] })
        }
    };
    let timeout_secs = parse_timeout(params).unwrap_or(DEFAULT_HTTP_TIMEOUT_SECS);
    let proxy = params
        .get("proxy")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    let explicit_key = params
        .get("apiKey")
        .or_else(|| params.get("api_key"))
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("");
    let mut api_key = explicit_key.to_string();
    if api_key.is_empty() || is_redacted_key(&api_key) {
        api_key.clear();
        // 编辑已有服务商时，未重新输入的密钥要按存储分槽解析（验证必须是真请求）。
        if let Some(provider_id) = params
            .get("providerId")
            .or_else(|| params.get("provider_id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let store = match load_store() {
                Ok(store) => store,
                Err(error) => {
                    return json!({
                        "ok": false,
                        "valid": false,
                        "code": "CUSTOM_STORE_LOAD_FAILED",
                        "error": error,
                        "category": "store_unavailable",
                        "advice": "check_fields",
                        "attempts": [],
                    })
                }
            };
            let Some(provider) = store
                .providers
                .iter()
                .find(|p| p.provider_id().eq_ignore_ascii_case(provider_id))
            else {
                return json!({
                    "ok": true,
                    "valid": false,
                    "category": "unknown",
                    "advice": "check_fields",
                    "detail": "找不到用于读取已存密钥的自定义服务商，请刷新后重试",
                    "attempts": [],
                });
            };
            api_key = crate::model::byok::resolve_api_key(
                &provider.provider_id(),
                &provider.provider_id(),
                &provider.base_url,
                "",
                &provider.env_slot(),
                None,
            );
        }
    }
    if let Err(blocked) = crate::sandbox::policy_store::egress_guard::check() {
        return json!({
            "ok": false,
            "valid": false,
            "code": blocked.code(),
            "error": blocked.message(),
            "category": "policy_blocked",
            "advice": "change_sandbox_network_policy",
            "detail": blocked.to_string(),
            "attempts": [],
        });
    }
    let client = match validation_client(&proxy, timeout_secs) {
        Ok(client) => client,
        Err(error) => {
            return json!({ "ok": true, "valid": false, "category": "provider_unreachable", "advice": "check_proxy_or_tls", "detail": error, "attempts": [] })
        }
    };
    let headers = match build_validate_headers(&protocol, &api_key, &headers) {
        Ok(headers) => headers,
        Err(error) => {
            return json!({ "ok": true, "valid": false, "category": "unknown", "advice": "check_fields", "detail": error, "attempts": [] })
        }
    };

    let mut attempts: Vec<Value> = Vec::new();
    let models_url_value = models_url(&base_url);
    let started = Instant::now();
    // 取消信号与真实请求做 `select!`：命中取消就 drop 掉 reqwest future，
    // 连接不会被留在后台继续跑到超时。
    let models_outcome = tokio::select! {
        biased;
        _ = cancel_signal.cancelled() => {
            return cancelled_validation(&request_id, &attempts, NO_ATTEMPT, &model);
        }
        outcome = tokio::time::timeout(
            Duration::from_secs(timeout_secs),
            client.get(&models_url_value).headers(headers.clone()).send(),
        ) => outcome,
    };
    let mut models_count = 0usize;
    match models_outcome {
        Err(_) => {
            attempts.push(json!({
                "step": "models",
                "url": models_url_value,
                "status": Value::Null,
                "durationMs": started.elapsed().as_millis() as u64,
                "error": "timeout",
            }));
        }
        Ok(Err(error)) => {
            let (category, _advice) = transport_error_category(&error);
            let detail = redact_secret(&error.to_string(), &api_key);
            attempts.push(json!({
                "step": "models",
                "url": models_url_value,
                "status": Value::Null,
                "durationMs": started.elapsed().as_millis() as u64,
                "error": category,
                "detail": truncate_chars(&detail, MAX_DETAIL_CHARS),
            }));
        }
        Ok(Ok(response)) => {
            let status = response.status().as_u16();
            let duration = started.elapsed().as_millis() as u64;
            if response.status().is_success() {
                let body = tokio::select! {
                    biased;
                    _ = cancel_signal.cancelled() => {
                        return cancelled_validation(&request_id, &attempts, models_count, &model);
                    }
                    body = response.text() => body.unwrap_or_default(),
                };
                let value: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
                let ids = parse_model_ids(&value);
                models_count = ids.len();
                let model_listed = ids.iter().any(|id| id == &model);
                attempts.push(json!({
                    "step": "models",
                    "url": models_url_value,
                    "status": status,
                    "durationMs": duration,
                    "error": Value::Null,
                    "modelsCount": models_count,
                    "modelListed": model_listed,
                }));
                // 列表能拿到且**明确没有**目标模型时，不能凭「网络可达」判成功：
                // 继续做一次最小 chat，把「模型名写错」与「端点正常」区分开。
                if model_listed {
                    return json!({
                        "ok": true,
                        "valid": true,
                        "via": "models",
                        "category": "",
                        "advice": "",
                        "httpStatus": status,
                        "latencyMs": duration,
                        "modelsCount": models_count,
                        "hitModel": model,
                        "modelListed": model_listed,
                        "detail": "",
                        "attempts": attempts,
                    });
                }
            } else {
                let body = tokio::select! {
                    biased;
                    _ = cancel_signal.cancelled() => {
                        return cancelled_validation(&request_id, &attempts, models_count, &model);
                    }
                    body = response.text() => body.unwrap_or_default(),
                };
                let (category, _advice) = classify_status(status, &body);
                let detail = truncate_chars(&redact_secret(&body, &api_key), MAX_DETAIL_CHARS);
                attempts.push(json!({
                    "step": "models",
                    "url": models_url_value,
                    "status": status,
                    "durationMs": duration,
                    "error": category,
                    "detail": detail,
                }));
            }
        }
    }

    // 两个步骤之间也要检查取消，否则 GET /models 刚失败、用户正好点取消时
    // 还会多发一次 chat 请求。
    if cancel_signal.is_cancelled() {
        return cancelled_validation(&request_id, &attempts, models_count, &model);
    }
    // 退到一次最小 chat：先按运行时的同款 URL/鉴权规则构造目标。
    let provider_id = if protocol == "anthropic" {
        "custom_anthropic"
    } else {
        "custom"
    };
    let target = match crate::gateway::onboarding::probe_target(
        provider_id,
        &base_url,
        &api_key,
        &model,
        Some("chat"),
    ) {
        Ok(target) => target,
        Err(error) => {
            return json!({
                "ok": true,
                "valid": false,
                "category": "unknown",
                "advice": "check_fields",
                "detail": error,
                "latencyMs": attempts.first().and_then(|a| a.get("durationMs")).and_then(Value::as_u64).unwrap_or(NO_DURATION_MS),
                "modelsCount": models_count,
                "hitModel": model,
                "attempts": attempts,
            })
        }
    };
    // 复用 `probe_target` 的请求体（Anthropic 的 max_tokens 是必填，且端点/鉴权
    // 规则必须与运行时一致）；只把生成上限压到 1，做最小可用性判断。
    let mut chat_body = target.body.clone();
    if let Some(object) = chat_body.as_object_mut() {
        object.insert("model".to_string(), json!(model));
        object.insert("max_tokens".to_string(), json!(1));
        object.insert("stream".to_string(), json!(false));
    }
    let chat_started = Instant::now();
    let chat_outcome = tokio::select! {
        biased;
        _ = cancel_signal.cancelled() => {
            return cancelled_validation(&request_id, &attempts, models_count, &model);
        }
        outcome = tokio::time::timeout(
            Duration::from_secs(timeout_secs),
            client
                .post(&target.url)
                .headers(headers)
                .json(&chat_body)
                .send(),
        ) => outcome,
    };
    let latency_ms = chat_started.elapsed().as_millis() as u64;
    match chat_outcome {
        Err(_) => {
            attempts.push(json!({
                "step": "chat",
                "url": target.url,
                "status": Value::Null,
                "durationMs": latency_ms,
                "error": "timeout",
            }));
            json!({
                "ok": true,
                "valid": false,
                "category": "timeout",
                "advice": "retry_later",
                "httpStatus": Value::Null,
                "latencyMs": latency_ms,
                "modelsCount": models_count,
                "hitModel": model,
                "detail": "最小 chat 请求超时",
                "attempts": attempts,
            })
        }
        Ok(Err(error)) => {
            let (category, advice) = transport_error_category(&error);
            let detail = truncate_chars(
                &redact_secret(&error.to_string(), &api_key),
                MAX_DETAIL_CHARS,
            );
            attempts.push(json!({
                "step": "chat",
                "url": target.url,
                "status": Value::Null,
                "durationMs": latency_ms,
                "error": category,
                "detail": detail,
            }));
            json!({
                "ok": true,
                "valid": false,
                "category": category,
                "advice": advice,
                "httpStatus": Value::Null,
                "latencyMs": latency_ms,
                "modelsCount": models_count,
                "hitModel": model,
                "detail": detail,
                "attempts": attempts,
            })
        }
        Ok(Ok(response)) => {
            let status = response.status().as_u16();
            if response.status().is_success() {
                let body = tokio::select! {
                    biased;
                    _ = cancel_signal.cancelled() => {
                        return cancelled_validation(&request_id, &attempts, models_count, &model);
                    }
                    body = response.text() => body.unwrap_or_default(),
                };
                let payload = serde_json::from_str::<Value>(&body).unwrap_or(Value::Null);
                if !crate::gateway::onboarding::probe_response_has_model_payload(&payload) {
                    attempts.push(json!({
                        "step": "chat",
                        "url": target.url,
                        "status": status,
                        "durationMs": latency_ms,
                        "error": "invalid_response",
                    }));
                    return json!({
                        "ok": true,
                        "valid": false,
                        "category": "unknown",
                        "advice": "check_fields",
                        "httpStatus": status,
                        "latencyMs": latency_ms,
                        "modelsCount": models_count,
                        "hitModel": model,
                        "detail": "服务商返回 HTTP 2xx，但响应不是可识别的模型结果",
                        "attempts": attempts,
                    });
                }
                attempts.push(json!({
                    "step": "chat",
                    "url": target.url,
                    "status": status,
                    "durationMs": latency_ms,
                    "error": Value::Null,
                }));
                return json!({
                    "ok": true,
                    "valid": true,
                    "via": "chat",
                    "category": "",
                    "advice": "",
                    "httpStatus": status,
                    "latencyMs": latency_ms,
                    "modelsCount": models_count,
                    "hitModel": model,
                    "modelListed": false,
                    "detail": "",
                    "attempts": attempts
                });
            }
            let body = tokio::select! {
                biased;
                _ = cancel_signal.cancelled() => {
                    return cancelled_validation(&request_id, &attempts, models_count, &model);
                }
                body = response.text() => body.unwrap_or_default(),
            };
            let (category, advice) = classify_status(status, &body);
            let detail = truncate_chars(&redact_secret(&body, &api_key), MAX_DETAIL_CHARS);
            attempts.push(json!({
                "step": "chat",
                "url": target.url,
                "status": status,
                "durationMs": latency_ms,
                "error": category,
                "detail": detail,
            }));
            // Models 步骤若已给出更具体的鉴权/额度分类且 chat 也失败，仍以 chat 为准：
            // 它验证的是「真实对话能否发出」，比列表接口更接近运行时。
            json!({
                "ok": true,
                "valid": false,
                "category": category,
                "advice": advice,
                "httpStatus": status,
                "latencyMs": latency_ms,
                "modelsCount": models_count,
                "hitModel": model,
                "detail": detail,
                "attempts": attempts,
            })
        }
    }
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 供应商探测的连接超时（秒）。
const PROBE_CONNECT_SECS: u64 = 10;
/// 未产生任何尝试时的耗时占位。
const NO_ATTEMPT: usize = 0;
const NO_DURATION_MS: u64 = 0;

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "current_thread")]
    async fn egress_provider_validate_real_http_418_200_and_zero_when_blocked() {
        use crate::tests::mock_http::{CountingHttpServer, EgressPolicyGuard};

        let policy = EgressPolicyGuard::new(false);
        let server = CountingHttpServer::start(418, "outbound-proof", "text/plain").await;
        let params = json!({
            "baseUrl": server.url(""),
            "model": "m",
            "apiKey": "k",
            "timeoutSecs": 2,
        });
        let before = custom_validate(&params).await;
        println!(
            "EGRESS_PROVIDER BEFORE hits={} requests={:?} result={}",
            server.hits(),
            server.request_lines(),
            before
        );
        assert!(server.hits() > 0, "修前 provider 探测必须真实发请求");
        assert!(before.to_string().contains("outbound-proof"), "{before}");

        server.set_response(200, r#"{"data":[{"id":"m"}]}"#, "application/json");
        let before_ok = server.hits();
        let off = custom_validate(&params).await;
        assert_eq!(off["valid"], true, "{off}");
        assert!(server.hits() > before_ok);
        println!(
            "EGRESS_PROVIDER OFF_OK hits={} requests={:?} result={}",
            server.hits(),
            server.request_lines(),
            off
        );

        policy.set(true);
        server.set_response(418, "outbound-proof", "text/plain");
        let before_blocked = server.hits();
        let blocked = custom_validate(&params).await;
        println!(
            "EGRESS_PROVIDER BLOCKED hits_before={} hits_after={} requests={:?} result={}",
            before_blocked,
            server.hits(),
            server.request_lines(),
            blocked
        );
        assert_eq!(blocked["code"], "SANDBOX_NETWORK_BLOCKED");
        assert_eq!(
            server.hits(),
            before_blocked,
            "开启后 provider 探测不得发请求"
        );
    }

    #[tokio::test(flavor = "current_thread")]
    async fn empty_model_list_and_non_model_200_are_not_false_success() {
        use crate::tests::mock_http::{CountingHttpServer, EgressPolicyGuard};

        let _policy = EgressPolicyGuard::new(false);
        let server = CountingHttpServer::start(200, r#"{"data":[]}"#, "application/json").await;
        let result = custom_validate(&json!({
            "baseUrl": server.url(""),
            "model": "missing-model",
            "timeoutSecs": 2,
        }))
        .await;
        assert_eq!(result["valid"], false, "{result}");
        assert!(server.hits() >= 2, "空列表必须继续真实 chat 探测: {result}");
        assert_eq!(result["attempts"][1]["error"], "invalid_response");
    }

    #[test]
    fn slug_and_provider_id_are_stable_and_protocol_aware() {
        assert_eq!(slugify("My Endpoint!!"), "my-endpoint");
        assert_eq!(
            provider_id_for("my-endpoint", "openai"),
            "customcp_my-endpoint"
        );
        assert_eq!(
            provider_id_for("my-endpoint", "anthropic"),
            "customcp_my-endpoint_anthropic"
        );
        assert!(crate::model::provider_protocol::is_anthropic_family(
            "customcp_my-endpoint_anthropic"
        ));
    }

    /// 自定义入口写进来的裸 provider id 必须收敛到 `customcp_*`。
    ///
    /// 真机缺陷：输入框「添加自定义模型」曾把 slug 直接当 provider id，
    /// 用户填「deepseek」就占用内置服务商的键 —— 与内置同名模型并存时
    /// 列表/激活互相覆盖，表现为模型自己漂移。
    #[test]
    fn canonical_custom_provider_id_never_shadows_builtin_namespace() {
        assert_eq!(
            canonical_custom_provider_id("deepseek"),
            "customcp_deepseek",
            "裸内置名必须被收进自定义命名空间"
        );
        assert_eq!(
            canonical_custom_provider_id("My Endpoint!!"),
            "customcp_my-endpoint"
        );
        // 已经带前缀的原样返回：不重排既有档案 id。
        assert_eq!(
            canonical_custom_provider_id("customcp_my-endpoint"),
            "customcp_my-endpoint"
        );
        assert_eq!(
            canonical_custom_provider_id("CUSTOMCP_UPPER"),
            "customcp_upper",
            "统一小写，避免大小写造成两份 id"
        );
        assert_eq!(
            canonical_custom_provider_id("中文"),
            "customcp_custom",
            "无法 slug 化时也要落到合法命名空间"
        );
    }

    #[test]
    fn models_accept_comma_newline_and_dedupe() {
        let models = parse_models(Some(&json!("a, b\nc; a"))).expect("应解析");
        assert_eq!(models, vec!["a", "b", "c"]);
        assert!(parse_models(Some(&json!("  "))).is_err());
    }

    #[test]
    fn headers_parse_object_and_lines_and_reject_injection() {
        let map = parse_headers(Some(&json!({ "X-Org": "team-a" }))).expect("对象");
        assert_eq!(map.get("X-Org").map(String::as_str), Some("team-a"));
        let map = parse_headers(Some(&json!("X-Org: team-a\n# comment"))).expect("文本");
        assert_eq!(map.get("X-Org").map(String::as_str), Some("team-a"));
        assert!(parse_headers(Some(&json!({ "Bad Name": "v" }))).is_err());
        assert!(parse_headers(Some(&json!({ "X-Org": "a\r\nb" }))).is_err());
    }

    #[test]
    fn base_url_normalization_rejects_non_http() {
        assert_eq!(
            normalize_base_url("https://example.com/v1/").unwrap(),
            "https://example.com/v1"
        );
        assert!(normalize_base_url("ftp://example.com").is_err());
        assert!(normalize_base_url("").is_err());
    }

    #[test]
    fn status_classification_matches_required_categories() {
        assert_eq!(classify_status(401, "unauthorized").0, "auth_invalid");
        assert_eq!(classify_status(429, "too many").0, "rate_limited_or_quota");
        assert_eq!(
            classify_status(402, "payment required").0,
            "rate_limited_or_quota"
        );
        assert_eq!(
            classify_status(403, "quota exceeded").0,
            "rate_limited_or_quota"
        );
        assert_eq!(
            classify_status(403, "blocked by policy").0,
            "refused_by_policy"
        );
        assert_eq!(
            classify_status(404, "model gpt-x does not exist").0,
            "model_not_found"
        );
        assert_eq!(classify_status(504, "timeout").0, "timeout");
        assert_eq!(classify_status(503, "upstream").0, "provider_unreachable");
    }

    #[test]
    fn store_roundtrip_is_explicit_path_and_never_persists_secret() {
        let dir = std::env::temp_dir().join(format!("custom-providers-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("custom_providers.json");
        let store = CustomProviderStore {
            version: STORE_VERSION,
            providers: vec![CustomProvider {
                id: "demo".into(),
                label: "Demo".into(),
                protocol: "openai".into(),
                base_url: "https://example.com/v1".into(),
                models: vec!["gpt-4o-mini".into()],
                headers: BTreeMap::from([("X-Org".into(), "team-a".into())]),
                proxy: String::new(),
                timeout_secs: 15,
                enabled: true,
                created_at: String::new(),
                updated_at: String::new(),
            }],
        };
        save_store_to(&path, &store).unwrap();
        save_store_to(&path, &store).unwrap();
        let raw = std::fs::read_to_string(&path).unwrap();
        assert!(!raw.contains("apiKey"));
        let loaded = load_store_from(&path).unwrap();
        assert_eq!(loaded.providers[0].models, vec!["gpt-4o-mini"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn store_read_errors_are_not_treated_as_an_empty_store() {
        let dir = std::env::temp_dir().join(format!(
            "custom-providers-read-error-{}",
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let error = load_store_from(&dir).expect_err("目录不是可读配置文件，必须报错");
        assert!(error.contains("读取失败"), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn api_key_mask_never_counts_as_a_new_secret() {
        assert!(is_redacted_key("sk-••••1234"));
        assert!(is_redacted_key("[redacted]"));
        assert!(!is_redacted_key("sk-real-key"));
    }
}
