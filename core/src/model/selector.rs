//! 模型选择器（Phase H2）— 注册表 + 配置目录路径 + 即时切换 + 密钥回退
//!
//! 三形态（CLI / TUI / GUI）共用同一份 `models.json`（与 `config.yaml` 同目录）。
//! 选择器负责加载、切换、持久化，并在解析最终 LLMConfig 时套用 BYOK 回退链。

use std::path::PathBuf;

use anyhow::{anyhow, Result};

use crate::model::byok;
use crate::model::capability_contract::{ModelCapabilityContract, ThinkingProtocol};
use crate::model::llm::LLMConfig;
use crate::model::registry::{ModelProfile, ModelRegistry, ProfileKind};
use crate::model::tier::{ModelTier, TierCaps};
use crate::persistence::config::{Config, SecondaryModelConfig};

/// `models.json` 路径（`~/.marguerite/models.json`）
pub fn models_path() -> PathBuf {
    Config::config_dir().join("models.json")
}

/// **生效模型三要素**（provider / model_name / base_url）：以 `models.json` 的 active 档案为准。
///
/// # 为什么以 models.json 为准（实测缺陷）
///
/// 执行侧只认 `config.yaml`：`ModelRouter` 通篇读 `config.model.*`，从不看 `models.json`
/// （`ModelSelector::active_config()` 甚至零调用点）。而 `model use` / 控制台激活
/// （`llmProfile.activate`）只写 `models.json` —— 于是「切换了模型，回答与报错仍来自旧
/// provider」是必然结果：两个真相源，执行只认其一。
///
/// # 为什么是「读侧覆盖」而不是「写回 config.yaml」
///
/// 写回会在**每次切换**时把用户手写的 YAML 整份重排（丢注释、字段顺序变化、文件抖动），
/// 且一旦某处调用方传错路径就会误改真实配置。读侧覆盖只影响「用哪个模型」这一件事，
/// 一行解析、零副作用，且 `config.yaml` 继续承载其余全部配置。
///
/// 档案缺失 / `models.json` 损坏时**回退 config.yaml**（不假装切换成功，也不清空模型）。
pub fn effective_model_fields(cfg: &Config) -> (String, String, String) {
    effective_model_fields_at(cfg, &models_path())
}

/// 路径可注入的 [`effective_model_fields`]（单测用，绝不触碰真实 `~/.marguerite`）。
pub fn effective_model_fields_at(
    cfg: &Config,
    models_path: &std::path::Path,
) -> (String, String, String) {
    let fallback = || {
        (
            cfg.model.provider.clone(),
            cfg.model.model_name.clone(),
            cfg.model.base_url.clone(),
        )
    };
    // `models.json` **不存在**时必须回退 config.yaml：`ModelRegistry::load` 在文件缺失时
    // 返回**种子默认值**（active = 某个内置档案），若拿它当生效值，就等于把「用户从没在
    // 档案库里选过模型」的机器强行切到种子默认模型 —— 那正是「静默改用户模型」。
    if !models_path.exists() {
        return fallback();
    }
    // `ModelRegistry::load` 的旧文件迁移（`seed_revision` 落后时）会把"悬空 active"
    // 悄悄改写成第一个种子档案（见 registry.rs 的迁移分支）。执行侧的"读侧覆盖"
    // 必须在 load **之前**看原始档案表：active 在原始 profiles 里不存在，说明是
    // 用户手改坏或残留的指针，此时必须回退 config.yaml，绝不能让迁移把用户
    // 静默切到种子模型（那正是"从没选过模型却换了 provider"的缺陷）。
    if let Ok(raw) = std::fs::read_to_string(models_path) {
        if let Ok(value) =
            serde_json::from_str::<serde_json::Value>(crate::persistence::config::strip_bom(&raw))
        {
            let active_dangling = value
                .get("active")
                .and_then(|a| a.as_str())
                .map(|a| value.get("profiles").and_then(|p| p.get(a)).is_none())
                .unwrap_or(true);
            if active_dangling {
                return fallback();
            }
        }
    }
    let Ok(reg) = ModelRegistry::load(models_path) else {
        return fallback();
    };
    match reg.profiles.get(&reg.active) {
        Some(p) => (p.provider.clone(), p.model.clone(), p.base_url.clone()),
        None => fallback(),
    }
}

/// 按 `provider + model + base_url` 解析**有效声明契约**（前端与请求体共用的唯一口径）。
///
/// 同一三要素可能命中多份档案。本机实测形态：用户自建的 `deepseek-primary` 与内置
/// `deepseek-v4-flash` 指向同一端点、同一模型名，前者 `capability` 是 `protocol:"disabled"`。
/// `ModelRegistry::list()` 按 id 排序，`deepseek-primary` 排在种子前，所以旧实现
/// （`list().into_iter().find(...)`）会取到那份未声明的档案 —— 前端 `llm.profiles` 又各自
/// 读档案自身的 `capability`，两边都表现为「模型没声明思考协议」，滑块被禁用。
///
/// 解析规则（与 `ModelRegistry::backfill_seed_capability` 对「未声明」的定义一致）：
/// 1. 优先返回**显式声明过思考协议**（`protocol != Disabled` 或 `efforts` 非空）的匹配档案；
/// 2. 都没有声明时返回首个匹配档案的契约（通常是全 disabled，前端据此禁用并说明原因）；
/// 3. 完全不匹配返回 `None`。
///
/// # 两级匹配（P0：思考档位透传断裂）
///
/// 旧实现要求 `provider && model && base_url` **逐字节**相等；用户手填端点与档案只差
/// 一个尾部 `/`、host 大小写或省略了 `https://`，解析就整体退化成 `None`，
/// `LLMConfig::from_model_config` 再 `unwrap_or_default()` 落成 `Disabled`，
/// `apply_declared_thinking` 因此判 unsupported —— **请求体一个思考字段都不写**
/// （真机表现：UI 选了档位，模型完全没收到，还提示「模型不在后端支持名单」）。
///
/// 现在的顺序：① `provider + model + 归一化 base_url` 全等；
/// ② 端点失配时按 `provider + model` 兜底（能力只由「哪一家的哪个模型」决定，
/// 与端点字符串的书写形式无关）。每一级内部仍按上面的 1/2 规则挑档案。
pub fn resolve_declared_capability(
    provider: &str,
    model: &str,
    base_url: &str,
) -> Option<ModelCapabilityContract> {
    let selector = ModelSelector::load().ok()?;
    resolve_declared_capability_in(selector.registry(), provider, model, base_url)
}

/// 注册表可注入的 [`resolve_declared_capability`]（单测用，绝不触碰真实 `~/.marguerite`）。
pub fn resolve_declared_capability_in(
    registry: &ModelRegistry,
    provider: &str,
    model: &str,
    base_url: &str,
) -> Option<ModelCapabilityContract> {
    let want = normalize_base_url(base_url);
    let exact = prefer_declared(
        registry
            .list()
            .into_iter()
            .filter(|p| same_provider(&p.provider, provider) && same_model(&p.model, model))
            .filter(|p| normalize_base_url(&p.base_url) == want),
    );
    if exact.is_some() {
        return exact;
    }
    resolve_capability_by_provider_model_in(registry, provider, model)
}

/// 只按 `provider + model` 解析档案契约（忽略端点差异）。
///
/// 端点被用户改写（自建中转、末尾多一个 `/`、host 大小写不同）时的兜底：
/// 宁可返回该模型档案的契约，也不要静默把能力降级成 `Disabled`。
pub fn resolve_capability_by_provider_model(
    provider: &str,
    model: &str,
) -> Option<ModelCapabilityContract> {
    let selector = ModelSelector::load().ok()?;
    resolve_capability_by_provider_model_in(selector.registry(), provider, model)
}

/// 注册表可注入的 [`resolve_capability_by_provider_model`]（单测用）。
pub fn resolve_capability_by_provider_model_in(
    registry: &ModelRegistry,
    provider: &str,
    model: &str,
) -> Option<ModelCapabilityContract> {
    prefer_declared(
        registry
            .list()
            .into_iter()
            .filter(|p| same_provider(&p.provider, provider) && same_model(&p.model, model)),
    )
}

/// 在候选档案里挑契约：优先**显式声明过思考协议**的那份，都未声明则取首个。
fn prefer_declared<'a>(
    profiles: impl Iterator<Item = &'a ModelProfile>,
) -> Option<ModelCapabilityContract> {
    let mut fallback = None;
    for profile in profiles {
        if fallback.is_none() {
            fallback = Some(profile.capability.clone());
        }
        let thinking = &profile.capability.thinking;
        if thinking.protocol != ThinkingProtocol::Disabled || !thinking.efforts.is_empty() {
            return Some(profile.capability.clone());
        }
    }
    fallback
}

fn same_provider(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

fn same_model(a: &str, b: &str) -> bool {
    a.trim() == b.trim()
}

/// 缺 scheme 时补的默认协议（与 `://` 分开拼装：`https` 单独是协议名，不是端点）。
const DEFAULT_SCHEME: &str = "https";

/// `base_url` 归一化：只做**确定性**的等价化，不猜测 `/v1` 之类语义差异。
///
/// 规则：去首尾空白 → 缺 scheme 补 `https://` → scheme 与 host 小写 → 去尾部 `/`。
/// **不做**的：不把 `/v1` 与无 `/v1` 当成同一端点（那是语义猜测，猜错会把请求打到
/// 错误路径上）。
fn normalize_base_url(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let with_scheme;
    let s = if trimmed.contains("://") {
        trimmed
    } else {
        with_scheme = format!("{DEFAULT_SCHEME}://{trimmed}");
        with_scheme.as_str()
    };
    let Some((scheme, rest)) = s.split_once("://") else {
        return s.to_ascii_lowercase();
    };
    let (authority, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, ""),
    };
    format!(
        "{}://{}{}",
        scheme.to_ascii_lowercase(),
        authority.to_ascii_lowercase(),
        path.trim_end_matches('/')
    )
}

/// 供**会话入口**调用：返回把「用户选择的模型」叠加进 `model` 段之后的配置。
///
/// 叠加来源是 `models.json` 的 active 档案（`model use` / 控制台 `llmProfile.activate`
/// 写的就是它）。三要素与配置一致时**返回原配置的克隆前先比较**、不一致才克隆 —— 未选过
/// 档案的机器（`models.json` 缺失）原样返回，行为与旧版完全一致。
///
/// 调用点应是「用户会话」的边界（网关 chat / CLI run / TUI 工作台），**不是**通用构造器：
/// 让通用构造器读全局 `models.json` 会让单测依赖开发者本机的档案库。
pub fn apply_effective_model(cfg: &Config) -> Config {
    apply_effective_model_at(cfg, &models_path())
}

/// 路径可注入的 [`apply_effective_model`]。
pub fn apply_effective_model_at(cfg: &Config, models_path: &std::path::Path) -> Config {
    let (provider, model, base_url) = effective_model_fields_at(cfg, models_path);
    let provider_changed = cfg.model.provider.trim() != provider.trim();
    let mut overlaid = cfg.clone();
    let mut changed = provider_changed;
    if cfg.model.provider != provider {
        overlaid.model.provider = provider;
        changed = true;
    }
    if cfg.model.model_name != model {
        overlaid.model.model_name = model;
        changed = true;
    }
    if cfg.model.base_url != base_url {
        overlaid.model.base_url = base_url;
        changed = true;
    }
    // 密钥必须**跟随档案身份（id + provider + base_url）**，不是 provider 标签：
    //
    // - provider / **端点**（base_url）任一变化：必须重新解析密钥，**允许结果为空**。
    //   沿用旧 key 有两个后果：① 必然 401；② 更糟的是把 A 家的密钥发给了 B 家的端点。
    //   （历史缺陷：旧实现只看 provider 标签，只换 base_url 时会把旧 key 带过去。）
    // - 三要素完全相同：若解析链为空（密钥只存在于被叠加前的 `cfg.model.api_key` 里，
    //   例如启动期注入），保留原值；解析出非空则用解析值。
    if changed || cfg.model.api_key.trim().is_empty() {
        if let Ok(reg) = ModelRegistry::load(models_path) {
            if let Some(p) = reg.profiles.get(&reg.active) {
                let resolution = byok::resolve_api_key_checked(
                    &p.id,
                    &p.provider,
                    &p.base_url,
                    &p.api_key,
                    &p.api_key_env,
                    None,
                );
                // 身份只由 provider + **端点**构成：只换模型不该丢掉同端点可用的密钥；
                // 端点变了则必须重解析（不能把旧端点的 key 带过去）。
                let same_identity = p
                    .provider
                    .trim()
                    .eq_ignore_ascii_case(cfg.model.provider.trim())
                    && p.base_url
                        .trim()
                        .eq_ignore_ascii_case(cfg.model.base_url.trim());
                overlaid.model.api_key = if !same_identity || !resolution.key.trim().is_empty() {
                    resolution.key
                } else {
                    cfg.model.api_key.clone()
                };
            }
        }
    }
    if let Some(cop) = effective_copilot_at(&overlaid, models_path) {
        overlaid.model.copilot_model = Some(cop);
    }
    overlaid
}

/// 把 `models.json` 里被标成 copilot 的档案翻成请求链认识的 `[model.copilot]` 段。
///
/// # 为什么需要（实测缺陷）
///
/// 副模型的**执行侧**只认一处：`LLMConfig::copilot_from_config` 读
/// `config.model.copilot_model`（YAML 手写的 `[model.copilot]`），生产调用点是
/// `orchestration` 的 `run_dual_model_tools` 与 Bloom 的 `with_copilot`。而
/// `model copilot <id>` / 控制台 `llmProfile.setCopilot` 写的是**另一处**
/// （`models.json.copilot`，一个档案 id）。两边不打通时，顶栏「副 xxx」亮着、
/// CLI 的钻石标记打着，一次真实请求照旧走 YAML —— 开关按下去不改变任何事。
///
/// # 缺省规则（与主模型那条同构）
///
/// 没标档案 / `models.json` 缺失或损坏 / 档案模型名为空 ⇒ 返回 `None`，**保持 YAML 原值**
/// （不假装切换成功，也不清空用户手写的副模型段）。
///
/// 密钥：**跨 provider 时绝不沿用主模型那把**（那等于把 A 家的钥匙发给 B 家的端点），
/// 换成档案解析出的那把、允许为空让请求以「未配置密钥」失败；同 provider 时仅在解析出
/// 非空密钥才覆盖，否则留 `None` 由 `copilot_from_config` 继承主模型。
pub fn effective_copilot_at(
    cfg: &Config,
    models_path: &std::path::Path,
) -> Option<SecondaryModelConfig> {
    if !models_path.exists() {
        return None;
    }
    let reg = ModelRegistry::load(models_path).ok()?;
    let p = reg.copilot_profile()?;
    if p.model.trim().is_empty() {
        return None;
    }
    let key = byok::resolve_api_key(
        &p.id,
        &p.provider,
        &p.base_url,
        &p.api_key,
        &p.api_key_env,
        None,
    );
    // 端点不同即视为“别家”：必须换成档案解析出的 key（允许为空）；
    // 只有 provider 与 base_url 都相同才允许留 None，由 `copilot_from_config` 继承主模型。
    let same_endpoint = p
        .provider
        .trim()
        .eq_ignore_ascii_case(cfg.model.provider.trim())
        && p.base_url
            .trim()
            .eq_ignore_ascii_case(cfg.model.base_url.trim());
    let api_key = if !same_endpoint || !key.trim().is_empty() {
        Some(key)
    } else {
        None
    };
    Some(SecondaryModelConfig {
        provider: Some(p.provider.clone()),
        model_name: p.model.clone(),
        api_key,
        base_url: Some(p.base_url.clone()),
    })
}

/// 模型选择器：包裹 `ModelRegistry` + 持久化路径
pub struct ModelSelector {
    registry: ModelRegistry,
    path: PathBuf,
}

impl ModelSelector {
    /// 从默认路径加载（缺失则种子默认值）
    pub fn load() -> Result<Self> {
        let path = models_path();
        let registry = ModelRegistry::load(&path)?;
        Ok(Self { registry, path })
    }

    /// 从指定路径加载（测试用）
    pub fn with_path(path: PathBuf) -> Result<Self> {
        let registry = ModelRegistry::load(&path)?;
        Ok(Self { registry, path })
    }

    /// 用种子默认值重建，但**保留原路径**（「现有文件损坏 → 备份后重建」专用）。
    ///
    /// 不读写磁盘：调用方必须先把损坏内容备份出去，再调用 [`Self::save`] 落盘。
    /// 历史缺陷：GUI 启动时对 `models.json` 损坏只做了 `.expect()`，用户侧表现为
    /// 双击闪退且没有任何提示（`models.json` 是用户可手改文件，损坏概率不低）。
    pub fn recovered_at(path: PathBuf) -> Self {
        Self {
            registry: ModelRegistry::with_seeds(),
            path,
        }
    }

    /// 持久化（写后收紧 0600）
    pub fn save(&self) -> Result<()> {
        self.registry.save(&self.path)?;
        byok::chmod_0600(&self.path)?;
        Ok(())
    }

    pub fn registry(&self) -> &ModelRegistry {
        &self.registry
    }

    /// 可变注册表访问（配合 [`Self::save`] 持久化）
    pub fn registry_mut(&mut self) -> &mut ModelRegistry {
        &mut self.registry
    }

    /// 切换主模型并保存
    pub fn use_active(&mut self, id: &str) -> Result<()> {
        self.registry.set_active(id)?;
        self.save()
    }

    /// 设置 / 关闭 Bloom 副模型并保存
    pub fn use_copilot(&mut self, id: Option<String>) -> Result<()> {
        self.registry.set_copilot(id)?;
        self.save()
    }

    /// 新增档案并保存
    pub fn add(&mut self, p: ModelProfile) -> Result<()> {
        self.registry.add(p)?;
        self.save()
    }

    /// 删除档案并保存
    pub fn remove(&mut self, id: &str) -> Result<ModelProfile> {
        let removed = self.registry.remove(id)?;
        self.save()?;
        Ok(removed)
    }

    /// 恢复一个被删掉的**内置种子档案**（`model remove` 的逆操作）。
    ///
    /// 为什么需要：`ModelRegistry::load` 只在 `seed_revision` 落后时补齐种子，
    /// 补齐后版本号持平 → 删掉的内置档案**永远不会自己回来**（用户「删了就再也找不到」）。
    /// 这里显式从内嵌种子取回该档案：已存在则报错（不覆盖用户可能已改过的版本），
    /// 不是内置 id 则报错（绝不凭空造档案）。
    pub fn restore_builtin(&mut self, id: &str) -> Result<ModelProfile> {
        if self.registry.profiles.contains_key(id) {
            return Err(anyhow!(
                "档案已存在，无需恢复: {id}（若要覆盖请先 model remove 再 restore）"
            ));
        }
        let seed = ModelRegistry::with_seeds();
        let Some(p) = seed.profiles.get(id).cloned() else {
            return Err(anyhow!(
                "没有名为 {id} 的内置档案可恢复（只支持恢复内置种子档案）"
            ));
        };
        self.registry.profiles.insert(id.to_string(), p.clone());
        self.save()?;
        Ok(p)
    }

    /// 恢复**全部**缺失的内置种子档案，返回恢复的 id 列表。
    pub fn restore_all_builtin(&mut self) -> Result<Vec<String>> {
        let seed = ModelRegistry::with_seeds();
        let mut restored: Vec<String> = Vec::new();
        for (id, p) in seed.profiles {
            if !self.registry.profiles.contains_key(&id) {
                self.registry.profiles.insert(id.clone(), p);
                restored.push(id);
            }
        }
        restored.sort();
        if !restored.is_empty() {
            self.save()?;
        }
        Ok(restored)
    }

    /// 运行时热更新内置种子模型（无需重编译）。
    ///
    /// 读取 `models.json` 同目录下的 `models.seed.json` 覆盖层，把其中缺失的档案
    /// 合并进当前注册表（**不覆盖**用户已编辑/自定义的档案，也不改动 active/copilot），
    /// 写回 `models.json` 后返回新补充的档案数。
    ///
    /// 用于「模型家族持续换代」场景：发布新模型家族时，只需随更新下发一个
    /// `models.seed.json`（含新档案 + 更高的 `seed_revision`），运行本命令即可生效，
    /// 无需重新编译二进制——彻底杜绝「硬编码旧版模型」问题。
    ///
    /// 覆盖层不存在时返回 `Ok(0)`（无操作）。
    pub fn reload_seeds(&mut self) -> Result<usize> {
        let overlay = self.path.with_file_name("models.seed.json");
        if !overlay.exists() {
            return Ok(0);
        }
        let s = std::fs::read_to_string(&overlay)?;
        let extra: ModelRegistry = serde_json::from_str(&s)
            .map_err(|e| anyhow::anyhow!("models.seed.json 解析失败: {e}"))?;
        let before = self.registry.profiles.len();
        self.registry.merge_seeds(&extra);
        let added = self.registry.profiles.len() - before;
        self.save()?;
        Ok(added)
    }

    /// 解析主模型的最终 LLMConfig（api_key 经 BYOK 回退链）
    pub fn active_config(&self) -> Option<LLMConfig> {
        self.registry.active_profile().map(|p| {
            let mut cfg = p.to_llm_config();
            cfg.api_key = byok::resolve_api_key(
                &p.id,
                &p.provider,
                &p.base_url,
                &p.api_key,
                &p.api_key_env,
                None,
            );
            cfg
        })
    }
}

/// 由命令行 flag 构造档案（供 `model add` 使用）
pub fn profile_from_flags(
    flags: &std::collections::HashMap<String, String>,
) -> Result<ModelProfile> {
    let id = flags
        .get("id")
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("缺少 --id"))?;
    let base_url = flags
        .get("base-url")
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("缺少 --base-url"))?;
    let model = flags
        .get("model")
        .cloned()
        .ok_or_else(|| anyhow::anyhow!("缺少 --model"))?;
    let provider = flags
        .get("provider")
        .cloned()
        .unwrap_or_else(|| "custom".into());
    let label = flags.get("label").cloned().unwrap_or_else(|| id.clone());
    let api_key = flags.get("api-key").cloned().unwrap_or_default();
    let wire_api = match flags.get("wire-api") {
        Some(raw) => crate::model::wire::WireApi::from_key(raw)
            .ok_or_else(|| anyhow!("未知 wire-api: {raw}（可选 chat / responses）"))?,
        None => crate::model::wire::WireApi::default(),
    };
    let kind = match flags.get("kind").map(String::as_str) {
        Some("local") => ProfileKind::Local,
        Some("custom") => ProfileKind::Custom,
        _ => ProfileKind::Cloud,
    };
    Ok(ModelProfile {
        id,
        label,
        provider,
        base_url,
        api_key,
        api_key_env: String::new(),
        model,
        kind,
        builtin: false,
        temperature: 0.7,
        max_tokens: 4096,
        tier: ModelTier::Balanced,
        tier_caps: TierCaps::default(),
        tier_caps_declared: false,
        // CLI `--wire-api` 可显式声明；缺省 chat，非法值已在上方响亮拒绝。
        wire_api,
        // 未声明 → 按 provider/model 名保守识别（见 registry::recognize）。
        capabilities: Default::default(),
        capability: Default::default(),
        deprecated: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("marguerite_sel_{name}"))
    }

    #[test]
    fn test_selector_switch_and_persist() {
        let p = tmp_path("switch/models.json");
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
        let mut sel = ModelSelector::with_path(p.clone()).unwrap();
        let prof = ModelProfile {
            id: "local-llama".into(),
            label: "Local Llama".into(),
            provider: "ollama".into(),
            base_url: "http://localhost:11434/v1".into(),
            api_key: String::new(),
            api_key_env: String::new(),
            model: "llama3".into(),
            kind: ProfileKind::Local,
            builtin: false,
            temperature: 0.7,
            max_tokens: 4096,
            tier: ModelTier::Balanced,
            tier_caps: TierCaps::default(),
            tier_caps_declared: false,
            wire_api: crate::model::wire::WireApi::Chat,
            capabilities: Default::default(),
            capability: Default::default(),
            deprecated: None,
        };
        sel.add(prof).unwrap();
        sel.use_active("local-llama").unwrap();
        // 重新加载确认持久化
        let reloaded = ModelSelector::with_path(p).unwrap();
        assert_eq!(reloaded.registry().active, "local-llama");
        assert!(reloaded.registry().get("local-llama").is_some());
    }

    #[test]
    fn test_selector_copilot_cycle() {
        let p = tmp_path("copilot/models.json");
        let _ = std::fs::remove_dir_all(p.parent().unwrap());
        let mut sel = ModelSelector::with_path(p).unwrap();
        sel.add(ModelProfile {
            id: "cop".into(),
            label: "Cop".into(),
            provider: "custom".into(),
            base_url: "https://x/v1".into(),
            api_key: String::new(),
            api_key_env: String::new(),
            model: "m".into(),
            kind: ProfileKind::Custom,
            builtin: false,
            temperature: 0.7,
            max_tokens: 4096,
            tier: ModelTier::Balanced,
            tier_caps: TierCaps::default(),
            tier_caps_declared: false,
            wire_api: crate::model::wire::WireApi::Chat,
            capabilities: Default::default(),
            capability: Default::default(),
            deprecated: None,
        })
        .unwrap();
        sel.use_copilot(Some("cop".into())).unwrap();
        assert_eq!(sel.registry().copilot.as_deref(), Some("cop"));
        sel.use_copilot(None).unwrap();
        assert!(sel.registry().copilot.is_none());
    }

    #[test]
    fn test_profile_from_flags_missing_id() {
        let flags = std::collections::HashMap::new();
        assert!(profile_from_flags(&flags).is_err());
    }

    #[test]
    fn test_profile_from_flags_ok() {
        let mut flags = std::collections::HashMap::new();
        flags.insert("id".into(), "my-openai".into());
        flags.insert("base-url".into(), "https://api.openai.com/v1".into());
        flags.insert("model".into(), "gpt-4o".into());
        flags.insert("provider".into(), "openai".into());
        flags.insert("kind".into(), "cloud".into());
        let p = profile_from_flags(&flags).unwrap();
        assert_eq!(p.id, "my-openai");
        assert_eq!(p.kind, ProfileKind::Cloud);
        assert_eq!(p.api_key, "");
    }

    #[test]
    fn test_profile_from_flags_rejects_invalid_wire_api() {
        let mut flags = std::collections::HashMap::new();
        flags.insert("id".into(), "broken-wire".into());
        flags.insert("base-url".into(), "https://api.openai.com/v1".into());
        flags.insert("model".into(), "gpt-4o".into());
        flags.insert("wire-api".into(), "respones".into());
        let err = profile_from_flags(&flags).unwrap_err();
        assert!(err.to_string().contains("wire-api"), "{err}");
    }

    /// **生效模型以 models.json 为准**：这是「切换了模型却不生效」的根因修复守卫。
    #[test]
    fn effective_model_fields_prefer_models_json_active() {
        let base = std::env::temp_dir().join(format!("marguerite_sel_eff_{}", std::process::id()));
        let path = base.join("models.json");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();

        let mut cfg = Config::default();
        cfg.model.provider = "config-provider".into();
        cfg.model.model_name = "config-model".into();
        cfg.model.base_url = "https://config.example".into();

        // 1) models.json 不存在 → 必须回退 config（不得假装切换、不得清空模型）
        assert_eq!(
            effective_model_fields_at(&cfg, &path),
            (
                "config-provider".to_string(),
                "config-model".to_string(),
                "https://config.example".to_string()
            ),
            "无档案时必须回退 config.yaml"
        );

        // 2) 有 models.json 且 active 指向某档案 → 执行侧取该档案（否则 `model use` 永不生效）
        let mut sel = ModelSelector::with_path(path.clone()).unwrap();
        let mut mine = sel
            .registry()
            .profiles
            .values()
            .next()
            .cloned()
            .expect("种子应有档案");
        mine.id = "preferred".into();
        mine.provider = "profile-provider".into();
        mine.model = "profile-model".into();
        mine.base_url = "https://profile.example".into();
        sel.add(mine).unwrap();
        sel.use_active("preferred").unwrap();

        assert_eq!(
            effective_model_fields_at(&cfg, &path),
            (
                "profile-provider".to_string(),
                "profile-model".to_string(),
                "https://profile.example".to_string()
            ),
            "models.json 的 active 必须是执行侧生效值"
        );

        // 3) active 指向不存在的档案（文件被手改坏）→ 回退 config，而不是给出空模型
        let raw = std::fs::read_to_string(&path).unwrap();
        let mut j: serde_json::Value = serde_json::from_str(&raw).unwrap();
        j["active"] = serde_json::Value::String("ghost".into());
        std::fs::write(&path, j.to_string()).unwrap();
        assert_eq!(
            effective_model_fields_at(&cfg, &path),
            (
                "config-provider".to_string(),
                "config-model".to_string(),
                "https://config.example".to_string()
            ),
            "active 悬空时必须回退 config，绝不能给出空模型"
        );
    }

    /// `apply_effective_model`：会话入口把用户选择叠加进 config，且**密钥跟随 provider**。
    #[test]
    fn apply_effective_model_overlays_model_and_key() {
        let base =
            std::env::temp_dir().join(format!("marguerite_sel_apply_{}", std::process::id()));
        let path = base.join("models.json");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();

        let mut cfg = Config::default();
        cfg.model.provider = "cfg-provider".into();
        cfg.model.model_name = "cfg-model".into();
        cfg.model.base_url = "https://cfg.example".into();
        cfg.model.api_key = "sk-cfg".into();

        // 1) 无 models.json → 原样返回（未选过档案的机器行为不变）
        let same = apply_effective_model_at(&cfg, &path);
        assert_eq!(same.model.provider, "cfg-provider");
        assert_eq!(same.model.model_name, "cfg-model");
        assert_eq!(same.model.api_key, "sk-cfg");

        // 2) 有 active 档案 → 三要素覆盖为该档案，且密钥不再沿用旧 provider 的密钥
        let mut sel = ModelSelector::with_path(path.clone()).unwrap();
        let mut mine = sel.registry().profiles.values().next().cloned().unwrap();
        mine.id = "preferred".into();
        mine.provider = "prof-provider".into();
        mine.model = "prof-model".into();
        mine.base_url = "https://prof.example".into();
        mine.api_key = "sk-prof".into();
        sel.add(mine).unwrap();
        sel.use_active("preferred").unwrap();

        let out = apply_effective_model_at(&cfg, &path);
        assert_eq!(out.model.provider, "prof-provider");
        assert_eq!(out.model.model_name, "prof-model");
        assert_eq!(out.model.base_url, "https://prof.example");
        assert_ne!(
            out.model.api_key, "sk-cfg",
            "切换 provider 后不得继续沿用旧 provider 的密钥（否则必然 401 + 跨域泄露）"
        );
        // 注意：`ModelProfile.api_key` 带 `skip_serializing`，档案里那把 key 本来就
        // **不会落盘**（密钥只走 `.env`/环境变量），所以重新加载后解析结果是空。
        // 「解析不出就得留空」正是本函数的安全规则（宁可明确报未配置，也不留上一家的
        // 钥匙）；要验证「解析得出时必须带上」，需要给进程注入 `MARGUERITE_API_KEY[_<ID>]`
        // —— 那是全局可变量，会让并行用例互相污染，故不在这里做，改由
        // `provider_switch_never_keeps_the_previous_provider_key` 覆盖同家密钥不被清空。
    }

    /// 临时档案库目录（**绝不碰真实 `~/.marguerite`**）+ 一个与 YAML 同 provider 的主模型档案。
    fn copilot_fixture(tag: &str) -> (std::path::PathBuf, Config, ModelSelector) {
        let base = std::env::temp_dir().join(format!(
            "marguerite_sel_copilot_{tag}_{}",
            std::process::id()
        ));
        let path = base.join("models.json");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        // 隔离本机 `.env`：`byok::resolve_api_key` 的全局槽（`MARGUERITE_API_KEY`）
        // 在归属标记为空时对任意 provider 生效；若读真实配置目录，开发机上的密钥
        // 会漏进这两个「不得借用主模型密钥」的断言（实测 left=sk-… / right=""）。
        // 覆盖后 `.env` 查找落在空的临时目录，测试才真正只测本段逻辑。
        crate::persistence::config::Config::set_config_dir_override(base.clone());

        let mut cfg = Config::default();
        cfg.model.provider = "main-vendor".into();
        cfg.model.model_name = "cfg-main".into();
        cfg.model.base_url = "https://main.example".into();
        cfg.model.api_key = "sk-main".into();
        cfg.model.copilot_model = Some(SecondaryModelConfig {
            provider: None,
            model_name: "yaml-review".into(),
            api_key: None,
            base_url: None,
        });

        let mut sel = ModelSelector::with_path(path.clone()).unwrap();
        let seed = sel.registry().profiles.values().next().cloned().unwrap();
        let mut captain = seed.clone();
        captain.id = "captain".into();
        captain.provider = "main-vendor".into();
        captain.model = "profile-main".into();
        captain.base_url = "https://main.example".into();
        sel.add(captain).unwrap();
        sel.use_active("captain").unwrap();
        (path, cfg, sel)
    }

    /// **`model copilot <id>` 必须真的改变一次请求**。
    ///
    /// 副模型的执行侧只认 `config.model.copilot_model`（YAML），而档案选择器写的是
    /// `models.json.copilot`；两处不打通时，顶栏「副 xxx」亮着、请求照旧走 YAML。
    /// 断言因此落在编排器实际消费的那一步（`LLMConfig::copilot_from_config`），
    /// 而不是「字段有没有被写」。
    #[test]
    fn copilot_profile_selection_reaches_the_request_chain() {
        let (path, cfg, mut sel) = copilot_fixture("req");
        let seed = sel.registry().profiles.values().next().cloned().unwrap();
        let mut reviewer = seed;
        reviewer.id = "reviewer".into();
        reviewer.provider = "main-vendor".into();
        reviewer.model = "profile-review".into();
        reviewer.base_url = "https://review.example".into();
        sel.add(reviewer).unwrap();
        sel.use_copilot(Some("reviewer".into())).unwrap();

        let out = apply_effective_model_at(&cfg, &path);
        let client =
            LLMConfig::copilot_from_config(&out).expect("标注的副模型必须解析出客户端配置");
        assert_eq!(
            client.model, "profile-review",
            "副模型必须是档案标注的那个，而不是 YAML 里的 yaml-review"
        );
        assert_eq!(client.base_url, "https://review.example");
        assert_eq!(
            out.model
                .copilot_model
                .as_ref()
                .and_then(|c| c.provider.as_deref()),
            Some("main-vendor"),
            "副模型的 provider 必须取档案的，而不是 YAML 缺省继承的那家"
        );
        // 档案声明了**不同端点**（review.example ≠ main.example）：即使 provider 标签相同，
        // 也不能把主模型的 key 借给它（那等于把 A 家密钥发到 B 家端点），宁可空密钥明确报错。
        assert_eq!(client.api_key, "", "端点不同即视为别家：不得沿用主模型密钥");
    }

    /// 没标注副模型档案时**保持 YAML 原值**：不假装切换成功，也不清空用户手写的段。
    #[test]
    fn copilot_overlay_keeps_yaml_when_nothing_marked() {
        let (path, cfg, _sel) = copilot_fixture("keep");
        let out = apply_effective_model_at(&cfg, &path);
        let client = LLMConfig::copilot_from_config(&out).expect("YAML 副模型段应仍然有效");
        assert_eq!(client.model, "yaml-review");
        assert_eq!(
            client.base_url, "https://main.example",
            "缺省字段继承主模型"
        );
    }

    /// `models.json` 不存在（未用过档案库的机器）→ 配置原样，副模型也不被凭空启用。
    #[test]
    fn copilot_overlay_is_untouched_without_models_json() {
        let base = std::env::temp_dir().join(format!(
            "marguerite_sel_copilot_absent_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let path = base.join("models.json");
        assert!(!path.exists());

        let mut cfg = Config::default();
        cfg.model.provider = "main-vendor".into();
        cfg.model.model_name = "cfg-main".into();
        cfg.model.api_key = "sk-main".into();
        let out = apply_effective_model_at(&cfg, &path);
        assert!(
            out.model.copilot_model.is_none(),
            "没有档案库也不 YAML 副模型段时，绝不能凭空配对"
        );
        assert_eq!(out.model.model_name, "cfg-main");
    }

    /// **跨 provider 的副模型绝不借用主模型密钥**：那等于把 A 家的钥匙发给 B 家的端点。
    /// 与主模型那条同构规则一样，一旦被改成「解析不出来就保留原样」，泄漏会静默复活。
    #[test]
    fn copilot_overlay_never_borrows_the_main_key_across_providers() {
        let (path, cfg, mut sel) = copilot_fixture("leak");
        let seed = sel.registry().profiles.values().next().cloned().unwrap();
        let mut foreign = seed;
        foreign.id = "foreign".into();
        foreign.provider = "other-vendor".into();
        foreign.model = "other-review".into();
        foreign.base_url = "https://other.example".into();
        sel.add(foreign).unwrap();
        sel.use_copilot(Some("foreign".into())).unwrap();

        let out = apply_effective_model_at(&cfg, &path);
        let client =
            LLMConfig::copilot_from_config(&out).expect("标注的副模型必须解析出客户端配置");
        assert_eq!(client.model, "other-review");
        assert_eq!(
            client.api_key, "",
            "跨 provider 时宁可空密钥明确报未配置，也不得沿用主模型的 sk-main"
        );
    }

    /// **切换 provider 时绝不能沿用旧 provider 的密钥**：那既是必然 401，更是把
    /// A 家的密钥发给了 B 家的端点（跨域泄漏）。这条规则一旦被改成「解析不出来就
    /// 保留原样」，泄漏会静默复活且没有任何测试会红——故在此单独钉死。
    #[test]
    fn provider_switch_never_keeps_the_previous_provider_key() {
        let base =
            std::env::temp_dir().join(format!("marguerite_sel_keyswitch_{}", std::process::id()));
        let path = base.join("models.json");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();

        // cfg 是「deepseek + 有一把 deepseek 的钥匙」
        let mut cfg = Config::default();
        cfg.model.provider = "deepseek".into();
        cfg.model.model_name = "deepseek-v4-flash".into();
        cfg.model.base_url = "https://api.deepseek.com".into();
        cfg.model.api_key = "sk-cfg".into();

        let mut sel = ModelSelector::with_path(path.clone()).unwrap();
        // 1) 同 provider 只换模型（deepseek-v4-flash → 种子 deepseek-v4-pro）：
        //    `.env` 的单槽密钥本就属于这一家，不得被清空。
        sel.use_active("deepseek-v4-pro").unwrap();
        let same_provider = apply_effective_model_at(&cfg, &path);
        assert_eq!(same_provider.model.provider, "deepseek");
        assert_eq!(same_provider.model.model_name, "deepseek-v4-pro");
        assert!(
            !same_provider.model.api_key.trim().is_empty(),
            "同 provider 换模型不得把 `.env` 单槽密钥清空（旧实现会直接不可用）"
        );

        // 2) 换成另一个 provider 的档案（该档案解析不出密钥）：
        //    必须**丢掉** deepseek 的钥匙，宁可留空走「未配置密钥」失败。
        let mut other = sel.registry().profiles.values().next().cloned().unwrap();
        other.id = "other-provider-primary".into();
        other.provider = "other-provider".into();
        other.model = "other-model".into();
        other.base_url = "https://other.example".into();
        other.api_key = String::new();
        sel.add(other).unwrap();
        sel.use_active("other-provider-primary").unwrap();

        let switched = apply_effective_model_at(&cfg, &path);
        assert_eq!(switched.model.provider, "other-provider");
        assert_eq!(switched.model.model_name, "other-model");
        assert_ne!(
            switched.model.api_key, "sk-cfg",
            "provider 变了还带着上一家的钥匙＝跨域泄露（绝不能回退成「保留原密钥」）"
        );
    }

    /// 删掉的内置档案必须能**恢复**（它在 `load` 里永远不会自己回来）。
    #[test]
    fn restore_builtin_revives_a_removed_seed() {
        let base =
            std::env::temp_dir().join(format!("marguerite_sel_restore_{}", std::process::id()));
        let path = base.join("models.json");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let mut sel = ModelSelector::with_path(path.clone()).unwrap();

        let victim = "openai-gpt-4o-mini".to_string();
        assert!(
            sel.registry().profiles.contains_key(&victim),
            "前置条件：种子里应有该档案"
        );
        sel.remove(&victim).unwrap();
        assert!(
            !sel.registry().profiles.contains_key(&victim),
            "删除后应消失"
        );

        let restored = sel.restore_builtin(&victim).unwrap();
        assert_eq!(restored.id, victim);
        assert!(
            sel.registry().profiles.contains_key(&victim),
            "恢复后应重新在位"
        );
        // 落盘也要真的恢复（不能只改内存）
        let reloaded = ModelSelector::with_path(path).unwrap();
        assert!(
            reloaded.registry().profiles.contains_key(&victim),
            "恢复必须已持久化"
        );

        // 幂等语义：已存在 → 明确报错，而不是静默覆盖用户可能改过的版本
        let err = sel.restore_builtin(&victim).unwrap_err();
        assert!(err.to_string().contains("已存在"), "错误必须可诊断: {err}");
    }

    /// 恢复只覆盖内置档案，且提供 `--all` 的批量口径。
    #[test]
    fn restore_refuses_unknown_and_supports_restore_all() {
        let base =
            std::env::temp_dir().join(format!("marguerite_sel_restore2_{}", std::process::id()));
        let path = base.join("models.json");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let mut sel = ModelSelector::with_path(path).unwrap();

        let err = sel.restore_builtin("no-such-builtin-xyz").unwrap_err();
        assert!(
            err.to_string().contains("内置档案"),
            "未知 id 必须明确拒绝（不得凭空造档案）: {err}"
        );

        // 删两个内置档案 → `--all` 恰好恢复这两个
        for id in ["openai-gpt-4o-mini", "deepseek-v4-flash"] {
            if sel.registry().profiles.contains_key(id) {
                sel.remove(id).unwrap();
            }
        }
        let restored = sel.restore_all_builtin().unwrap();
        assert_eq!(restored.len(), 2, "只应恢复缺失的两个: {restored:?}");
        let mut sorted = restored.clone();
        sorted.sort();
        assert_eq!(restored, sorted, "输出必须确定性排序");
        for id in restored {
            assert!(sel.registry().profiles.contains_key(&id));
        }
        assert!(
            sel.restore_all_builtin().unwrap().is_empty(),
            "全部在位时不得谎报恢复"
        );
    }

    #[test]
    fn test_reload_seeds_adds_overlay_without_clobber() {
        // reload_seeds 应只补充缺失档案、不覆盖用户自定义档案、不改主模型、升级版本号。
        let base =
            std::env::temp_dir().join(format!("marguerite_sel_reload_{}", std::process::id()));
        let path = base.join("models.json");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let mut sel = ModelSelector::with_path(path.clone()).unwrap();
        sel.add(ModelProfile {
            id: "mine".into(),
            label: "Mine".into(),
            provider: "ollama".into(),
            base_url: "http://localhost:11434/v1".into(),
            api_key: String::new(),
            api_key_env: String::new(),
            model: "llama3".into(),
            kind: ProfileKind::Local,
            builtin: false,
            temperature: 0.7,
            max_tokens: 4096,
            tier: ModelTier::Balanced,
            tier_caps: TierCaps::default(),
            tier_caps_declared: false,
            wire_api: crate::model::wire::WireApi::Chat,
            capabilities: Default::default(),
            capability: Default::default(),
            deprecated: None,
        })
        .unwrap();
        sel.use_active("mine").unwrap();

        // 覆盖层：一个新模型家族 + 更高 seed_revision
        let overlay = base.join("models.seed.json");
        let overlay_json = r#"{
  "profiles": {
    "glm-5-pro": {
      "id": "glm-5-pro",
      "label": "智谱 GLM-5-Pro（热更新）",
      "provider": "custom",
      "base_url": "https://open.bigmodel.cn/api/paas/v4",
      "model": "glm-5-pro",
      "kind": "cloud",
      "builtin": true,
      "temperature": 0.7,
      "max_tokens": 8192
    }
  },
  "active": "deepseek-v4-pro",
  "copilot": null,
  "seed_revision": 9
}"#;
        std::fs::write(&overlay, overlay_json).unwrap();

        let added = sel.reload_seeds().unwrap();
        assert_eq!(added, 1, "应仅补充 1 个新家族");
        // 新家族已出现
        assert!(sel.registry().get("glm-5-pro").is_some());
        // 用户档案保留、主模型不变
        assert!(sel.registry().get("mine").is_some());
        assert_eq!(sel.registry().active, "mine");
        // 版本号升到覆盖层版本
        assert_eq!(sel.registry().seed_revision, 9);

        // 重新加载确认持久化
        let reloaded = ModelSelector::with_path(path).unwrap();
        assert!(reloaded.registry().get("glm-5-pro").is_some());
        assert_eq!(reloaded.registry().active, "mine");

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn test_reload_seeds_no_overlay_is_noop() {
        // 无覆盖层时安全返回 0（不报错、不改变注册表）。
        let base =
            std::env::temp_dir().join(format!("marguerite_sel_reload_noop_{}", std::process::id()));
        let path = base.join("models.json");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let mut sel = ModelSelector::with_path(path).unwrap();
        let before = sel.registry().profiles.len();
        let added = sel.reload_seeds().unwrap();
        assert_eq!(added, 0);
        assert_eq!(sel.registry().profiles.len(), before);
        let _ = std::fs::remove_dir_all(&base);
    }

    fn capability_profile(id: &str, capability: ModelCapabilityContract) -> ModelProfile {
        ModelProfile {
            id: id.into(),
            label: id.into(),
            provider: "deepseek".into(),
            base_url: "https://api.deepseek.com".into(),
            api_key: String::new(),
            api_key_env: String::new(),
            model: "deepseek-v4-flash".into(),
            kind: ProfileKind::Cloud,
            builtin: false,
            temperature: 0.7,
            max_tokens: 4096,
            tier: ModelTier::Balanced,
            tier_caps: TierCaps::default(),
            tier_caps_declared: false,
            wire_api: crate::model::wire::WireApi::Chat,
            capabilities: Default::default(),
            capability,
            deprecated: None,
        }
    }

    fn declared_effort_contract() -> ModelCapabilityContract {
        use crate::model::capability_contract::{ThinkingCapability, ThinkingEffortMapping};
        let mut efforts = std::collections::BTreeMap::new();
        efforts.insert(
            "normal".to_string(),
            ThinkingEffortMapping {
                effort: Some("low".into()),
                budget_tokens: None,
            },
        );
        efforts.insert(
            "deep".to_string(),
            ThinkingEffortMapping {
                effort: Some("medium".into()),
                budget_tokens: None,
            },
        );
        ModelCapabilityContract {
            thinking: ThinkingCapability {
                protocol: ThinkingProtocol::ReasoningEffort,
                efforts,
                ..Default::default()
            },
            ..Default::default()
        }
    }

    /// 本机形态复现：自建 `deepseek-primary` 与种子 `deepseek-v4-flash` 三要素相同，
    /// 前者未声明、且 `list()` 按 id 排在前面。解析必须取到**已声明**的那份，
    /// 否则前端禁用滑块、后端也不发 effort —— 正是「滑杆是玩具」的根因。
    #[test]
    fn resolve_declared_capability_prefers_declared_over_earlier_disabled() {
        let mut reg = ModelRegistry::default();
        reg.upsert(capability_profile(
            "deepseek-primary",
            ModelCapabilityContract::default(),
        ));
        let declared = declared_effort_contract();
        reg.upsert(capability_profile("deepseek-v4-flash", declared.clone()));

        let got = resolve_declared_capability_in(
            &reg,
            "deepseek",
            "deepseek-v4-flash",
            "https://api.deepseek.com",
        )
        .expect("同三要素必须命中档案");
        assert_eq!(
            got, declared,
            "必须返回已声明契约，而不是排序更靠前的 protocol=disabled 档案"
        );
        assert!(got
            .thinking
            .supports(crate::model::thinking::ThinkingEffort::Deep));
    }

    /// 都未声明时仍返回首个匹配档案的契约（前端据此禁用并解释原因）。
    ///
    /// 端点差异**不再**让解析整体失败：`provider + model` 命中时必须返回档案契约，
    /// 否则用户端点多写一个 `/` 就让思考档位彻底失效（P0 透传断裂）。
    #[test]
    fn resolve_declared_capability_falls_back_to_disabled_and_none_when_unmatched() {
        let mut reg = ModelRegistry::default();
        reg.upsert(capability_profile(
            "aaa-custom",
            ModelCapabilityContract::default(),
        ));
        reg.upsert(capability_profile(
            "bbb-custom",
            ModelCapabilityContract::default(),
        ));

        let got = resolve_declared_capability_in(
            &reg,
            "deepseek",
            "deepseek-v4-flash",
            "https://api.deepseek.com",
        )
        .expect("都未声明时仍应返回档案契约以供前端说明原因");
        assert_eq!(got.thinking.protocol, ThinkingProtocol::Disabled);
        assert!(got.thinking.efforts.is_empty());

        let same_model_other_endpoint = resolve_declared_capability_in(
            &reg,
            "deepseek",
            "deepseek-v4-flash",
            "https://other.example",
        )
        .expect("provider+model 命中时必须返回档案契约（端点差异不丢能力）");
        assert_eq!(
            same_model_other_endpoint.thinking.protocol,
            ThinkingProtocol::Disabled
        );

        assert!(
            resolve_declared_capability_in(
                &reg,
                "openai",
                "deepseek-v4-flash",
                "https://api.deepseek.com",
            )
            .is_none(),
            "provider 不同不得误命中"
        );
    }

    /// `base_url` 归一化：尾部 `/`、缺省 scheme、host 大小写都不得让能力解析失配。
    #[test]
    fn base_url_slash_scheme_and_host_case_are_equivalent() {
        let mut reg = ModelRegistry::default();
        let declared = declared_effort_contract();
        reg.upsert(capability_profile("deepseek-v4-flash", declared.clone()));

        for base_url in [
            "https://api.deepseek.com",
            "https://api.deepseek.com/",
            "https://api.deepseek.com///",
            "  https://api.deepseek.com  ",
            "https://API.DeepSeek.com",
            "api.deepseek.com",
        ] {
            let got =
                resolve_declared_capability_in(&reg, "deepseek", "deepseek-v4-flash", base_url)
                    .unwrap_or_else(|| panic!("归一化后应命中：{base_url}"));
            assert_eq!(got, declared, "归一化后必须取到已声明契约：{base_url}");
        }
    }

    /// 档案 `base_url` 为空（用户只填了 provider+model）时，按 `provider + model` 兜底。
    #[test]
    fn empty_profile_base_url_still_matches_by_provider_and_model() {
        let mut reg = ModelRegistry::default();
        let declared = declared_effort_contract();
        let mut profile = capability_profile("deepseek-v4-flash", declared.clone());
        profile.base_url = String::new();
        reg.upsert(profile);

        let got = resolve_declared_capability_in(
            &reg,
            "deepseek",
            "deepseek-v4-flash",
            "https://api.deepseek.com",
        )
        .expect("档案端点为空、模型唯一时必须命中");
        assert_eq!(got, declared);
    }

    /// 端点全等的档案优先于「仅 provider+model 相同」的已声明档案。
    #[test]
    fn exact_endpoint_match_outranks_provider_model_only_match() {
        let mut reg = ModelRegistry::default();
        reg.upsert(capability_profile(
            "a-exact-disabled",
            ModelCapabilityContract::default(),
        ));
        let mut relay = capability_profile("b-relay-declared", declared_effort_contract());
        relay.base_url = "https://relay.example.com/v1".into();
        reg.upsert(relay);

        let got = resolve_declared_capability_in(
            &reg,
            "deepseek",
            "deepseek-v4-flash",
            "https://api.deepseek.com/",
        )
        .expect("端点全等档案必须命中");
        assert_eq!(
            got.thinking.protocol,
            ThinkingProtocol::Disabled,
            "① 归一化端点全等优先，不得被其它端点的已声明档案抢走"
        );
    }

    /// 仅 `provider+model` 可匹配且有多份档案时，仍优先已声明的那份。
    #[test]
    fn provider_model_only_fallback_prefers_declared_contract() {
        let mut reg = ModelRegistry::default();
        reg.upsert(capability_profile(
            "a-disabled",
            ModelCapabilityContract::default(),
        ));
        let declared = declared_effort_contract();
        reg.upsert(capability_profile("b-declared", declared.clone()));

        let got = resolve_capability_by_provider_model_in(&reg, "deepseek", "deepseek-v4-flash")
            .expect("provider+model 命中必须返回契约");
        assert_eq!(got, declared);
    }
}
