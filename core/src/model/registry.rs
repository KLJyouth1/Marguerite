//! 模型注册表（Phase H）— 多命名模型档案 + 自定义 API 接入点
//!
//! 解决「没有模型选择及自定义接入」痛点：
//! - 多命名档案（ModelProfile），支持云 / 本地 / 自定义三类接入点
//! - 本地模型仅作为 custom 接入点，不预内置（用户 2026-08-05 决议 D-03）
//! - 选区：active（主模型）+ copilot（Bloom 副模型）
//! - 持久化到 `models.json`（与 `config.yaml` 同目录）

use std::collections::HashMap;
use std::path::Path;

use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};

use crate::model::llm::LLMConfig;
use crate::model::tier::{ModelTier, TierCaps};

/// 档案类别
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ProfileKind {
    /// 云端 API（OpenAI / DeepSeek 等）
    #[default]
    Cloud,
    /// 本地模型（llama.cpp / Ollama 等），仅经 custom 接入点
    Local,
    /// 用户自定义（任意 OpenAI 兼容端点）
    Custom,
}

fn default_temperature() -> f32 {
    0.7
}
fn default_max_tokens() -> u32 {
    4096
}

/// 模型的多模态能力声明。
///
/// # 为什么需要它（2026-10-23）
///
/// 此前系统只区分「能不能聊天」。生图 / 生视频 / 生语音 / 音频理解全靠各工具
/// 自己猜端点，`models.json` 里没有任何位置让用户说明「我这个自定义端点支持出图」。
/// 结果：接入一个支持出图的模型后，主智能体既不知道可以调生图工具，工具也不知道
/// 该打哪个端点——能力存在但永远用不上。
///
/// # 判定优先级（高 → 低）
///
/// 1. `declared == true`：用户勾选/填写的内容**逐字采信**（没勾就是明确不支持，
///    不再用名字去猜）。这一点很关键：用户手动取消勾选「图像输出」时，
///    自动识别不得把它"猜回来"。
/// 2. 未声明：按 `provider` + `model` 名做**保守**识别（[`recognize`]）。
/// 3. 都判不出：全 false。宁可判"不支持"，也不假装会——假能力比没能力更糟。
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct ModelCapabilities {
    /// 文本对话
    #[serde(default)]
    pub text: bool,
    /// 图像理解（把图片作为输入）
    #[serde(default)]
    pub image_input: bool,
    /// 图像生成（文本→图片 / 图片→图片）
    #[serde(default)]
    pub image_output: bool,
    /// 视频生成
    #[serde(default)]
    pub video_output: bool,
    /// 视频生成是否支持**尾帧**（start + end frame 双端锚定）。
    ///
    /// 为什么单独一个位：i2v 只锁首帧时，段内运镜完全由上游默认策略决定
    /// （实测同一素材段内推近 +221.5% / +304.6%）。UI 与工具据此区分
    /// 「能锁两端」与「只能锁开头」，而不是笼统写「图生视频」。
    #[serde(default)]
    pub video_end_frame: bool,
    /// 视频生成是否支持**主体参考**（角色一致性 / reference subject）。
    ///
    /// 不支持的档案做多镜时，人物身份必然漂移（实测同片三镜「脸是两个人」）。
    #[serde(default)]
    pub video_reference_subject: bool,
    /// 音频理解（ASR：音频→文本）
    #[serde(default)]
    pub audio_input: bool,
    /// 语音合成（TTS：文本→音频）
    #[serde(default)]
    pub audio_output: bool,
    /// 用户是否**显式声明**过本结构（true 时不做任何自动识别）
    #[serde(default)]
    pub declared: bool,
    /// 图像端点覆盖（缺省 = 供应商默认路径，如 `/v1/images/generations`）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_endpoint: Option<String>,
    /// 视频端点覆盖
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_endpoint: Option<String>,
    /// 音频端点覆盖（ASR/TTS 共用，缺省按 action 选默认路径）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_endpoint: Option<String>,
    /// 生图的额外输入/输出参数（如 `{"size":"1024x1024","n":1}`）。
    ///
    /// 存原始 JSON 而不是强类型字段：不同服务商的图像接口参数差异极大
    /// （OpenAI 的 `quality` / Stability 的 `aspect_ratio` / 火山 `seed`），
    /// 固定 schema 一定会漏。留空 = 用工具内置的保守默认值。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image_params: Option<serde_json::Value>,
    /// 视频生成参数（`{"duration":5,"aspect_ratio":"16:9"}` 等）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_params: Option<serde_json::Value>,
    /// 音频参数（`{"voice":"alloy","format":"mp3"}` / `{"language":"zh"}`）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audio_params: Option<serde_json::Value>,
}

impl ModelCapabilities {
    /// 纯文本对话档案的便捷构造（测试与内置种子用）。
    pub fn text_only() -> Self {
        Self {
            text: true,
            ..Default::default()
        }
    }

    /// 用户已声明的能力集合（用于 UI 回填与工具侧判定）。
    ///
    /// 声明态下 `text` 恒为 true：本系统所有档案都以对话为入口，允许用户
    /// 把「文本」也取消勾选只会造出一个连消息都发不出去的档案。
    pub fn sanitized(&self) -> Self {
        let mut c = self.clone();
        if c.declared {
            c.text = true;
        }
        c
    }

    /// 从 RPC 参数里的 `capabilities` 对象解析。
    ///
    /// 约定：
    /// - 键名同时接受 camelCase 与 snake_case（前端习惯 camelCase，配置文件习惯 snake_case）。
    /// - 只要出现本对象就视为「用户声明」（`declared = true`），除非显式 `declared: false`。
    ///   这是关键语义：声明态下不再按模型名猜，用户取消勾选才不会被"猜回来"。
    /// - 空字符串 / null 的端点 → `None`（走供应商默认路径），不存空串。
    /// - 非法类型直接忽略该键，不整单失败（表单可能只提交了部分字段）。
    pub fn from_json(v: &serde_json::Value) -> Self {
        let mut c = ModelCapabilities {
            declared: true,
            ..Default::default()
        };
        let Some(obj) = v.as_object() else {
            return c;
        };
        // 取布尔：同名两种拼写都认。
        let flag = |camel: &str, snake: &str| -> Option<bool> {
            obj.get(camel)
                .or_else(|| obj.get(snake))
                .and_then(serde_json::Value::as_bool)
        };
        if let Some(b) = flag("text", "text") {
            c.text = b;
        }
        if let Some(b) = flag("imageInput", "image_input") {
            c.image_input = b;
        }
        if let Some(b) = flag("imageOutput", "image_output") {
            c.image_output = b;
        }
        if let Some(b) = flag("videoOutput", "video_output") {
            c.video_output = b;
        }
        if let Some(b) = flag("videoEndFrame", "video_end_frame") {
            c.video_end_frame = b;
        }
        if let Some(b) = flag("videoReferenceSubject", "video_reference_subject") {
            c.video_reference_subject = b;
        }
        if let Some(b) = flag("audioInput", "audio_input") {
            c.audio_input = b;
        }
        if let Some(b) = flag("audioOutput", "audio_output") {
            c.audio_output = b;
        }
        // 显式 declared=false 允许调用方只要端点、不要声明语义。
        if let Some(b) = obj.get("declared").and_then(serde_json::Value::as_bool) {
            c.declared = b;
        }
        let endpoint = |camel: &str, snake: &str| -> Option<String> {
            obj.get(camel)
                .or_else(|| obj.get(snake))
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        };
        c.image_endpoint = endpoint("imageEndpoint", "image_endpoint");
        c.video_endpoint = endpoint("videoEndpoint", "video_endpoint");
        c.audio_endpoint = endpoint("audioEndpoint", "audio_endpoint");
        let params = |camel: &str, snake: &str| -> Option<serde_json::Value> {
            match obj.get(camel).or_else(|| obj.get(snake)) {
                // 空对象等同未填：留空 = 用工具内置保守默认值。
                Some(serde_json::Value::Object(m)) if !m.is_empty() => {
                    Some(serde_json::Value::Object(m.clone()))
                }
                _ => None,
            }
        };
        c.image_params = params("imageParams", "image_params");
        c.video_params = params("videoParams", "video_params");
        c.audio_params = params("audioParams", "audio_params");
        c.sanitized()
    }
}

impl ModelProfile {
    /// 该档案**实际生效**的多模态能力。
    ///
    /// 声明优先、否则自动识别；两者都不成立时只保留文本（对话是唯一保底）。
    pub fn effective_capabilities(&self) -> ModelCapabilities {
        let access = crate::model::access::record_for(&self.id);
        let mut effective = if self.capabilities.declared {
            self.capabilities.sanitized()
        } else if access.is_some() {
            // 新接入走声明/实测契约；名字识别只保留给没有接入元数据的旧档案。
            ModelCapabilities {
                text: true,
                ..Default::default()
            }
        } else {
            ModelCapabilities {
                declared: false,
                ..recognize(&self.provider, &self.model)
            }
        };
        if let Some(access) = access {
            access.apply_observed_modalities(self, &mut effective, crate::model::access::now_ms());
        }
        effective
    }
}

/// 按 供应商 + 模型名 做**保守**能力识别。
///
/// 设计原则：只认「名字里明确带模态特征」的型号，不靠猜测。
/// 判错的代价是工具被调用后拿到 404/400；判漏的代价是用户手动勾一下。
/// 因此这里宁可漏判（少给能力），也不误判（多给能力）。
pub fn recognize(provider: &str, model: &str) -> ModelCapabilities {
    let p = provider.to_ascii_lowercase();
    let m = model.to_ascii_lowercase();
    let has = |needle: &str| m.contains(needle);

    let mut c = ModelCapabilities {
        text: true,
        ..Default::default()
    };

    // ── 图像理解（多模态输入）──
    // 明确支持视觉输入的家族：gpt-4o/4.1/5 系列、claude 3+、gemini、qwen-vl、
    // llava、minicpm-v、internvl。
    //
    // `vision` 是**实测补入**的（2026-10-23）：用户档案里有一个
    // `deepseek-v4-flash-vision-exp`，名字直接带 vision，却被判成纯文本 ——
    // 这类「厂商用 vision 当后缀」的命名很常见，漏判会让工具误拒。
    // 仍保持保守：只认单词级特征，不猜 "pro"/"max" 这类与模态无关的后缀。
    if has("gpt-4o")
        || has("gpt-4.1")
        || has("gpt-5")
        || has("claude-3")
        || has("claude-sonnet")
        || has("claude-opus")
        || has("gemini")
        || has("vision")
        || has("-vl")
        || has("_vl")
        || has("llava")
        || has("minicpm-v")
        || has("internvl")
    {
        c.image_input = true;
    }

    // ── 图像生成 ──
    // 只认专用出图型号：gpt-image-1 / dall-e / imagen / flux / sd3 / stable-diffusion。
    if has("gpt-image")
        || has("dall-e")
        || has("imagen")
        || has("flux")
        || has("stable-diffusion")
        || has("sd3")
    {
        c.image_output = true;
        // 出图模型通常不能对话，但保留 text 作为"可被路由"的标记；
        // 真正的对话能力由 profile 的其它字段决定，这里不改写。
    }

    // ── 视频生成 ──
    if has("sora") || has("veo") || has("kling") || has("seedance") || has("runway") {
        c.video_output = true;
    }

    // ── 音频 ──
    if has("whisper") || has("transcribe") || has("sensevoice") || has("paraformer") {
        c.audio_input = true;
    }
    if has("tts") || has("speech") || has("cosyvoice") || has("sambert") {
        c.audio_output = true;
    }

    // DeepSeek 的常规型号只有文本；但**名字里明确写了 vision 的实验型号**要保留
    // 读图能力（实测档案 `deepseek-v4-flash-vision-exp` 就属于这类）。
    // 此前这里是「provider=deepseek 一律清空」，会把用户真实接入的视觉型号判成纯文本。
    if p == "deepseek" {
        return ModelCapabilities {
            text: true,
            image_input: c.image_input,
            ..Default::default()
        };
    }

    c
}

/// 官方下线标注（只读）。
///
/// # 为什么需要它（2026-11-09）
///
/// 种子里挂着若干已被供应商正式下线的模型（`deepseek-chat` 于 2026-07-24 停用、
/// Kimi K2 系列 2026-05-25 下线、Gemini 2.5 系列 2026-10-20 停用）。用户填了密钥后
/// 这些档案会出现在模型选择器里，选中即「激活成功」，直到发第一条消息才 404 ——
/// 错误被推迟、归因错位。此标注只做两件事：**如实告知**与**阻止激活**；
/// 它**绝不自动把模型名换成新模型**（换线意味着供应商/协议/能力全变，属于接入决策）。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModelDeprecation {
    /// 官方下线日期（`YYYY-MM-DD`）。只有家族级证据、没有该变体单独日期时为 `None`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    /// 依据说明：必须能追溯到官方公告或家族级下线声明，不得虚构精确日期。
    pub note: String,
}

/// 模型档案（一个命名的接入点）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelProfile {
    /// 唯一 ID（如 "deepseek-chat" / "my-local-llama"）
    pub id: String,
    /// 展示名
    pub label: String,
    /// 提供商标识（openai / deepseek / custom / ollama ...）
    pub provider: String,
    /// API 基址（custom / 本地必填）
    pub base_url: String,
    /// API 密钥（BYOK；本地可空；serde 序列化跳过 —— 密钥绝不落 models.json）
    #[serde(default, skip_serializing)]
    pub api_key: String,
    /// 用户指定的密钥环境变量名（如 `OPENAI_API_KEY`）。
    ///
    /// 只存**变量名**、不存密钥本身，可安全序列化。设置页「使用环境变量」选项写这里；
    /// 运行期由 [`crate::model::byok::resolve_api_key`] 按该名字从进程环境变量 / `.env`
    /// 读取。旧 `models.json` 无此字段时 serde default 为空串，零漂移加载。
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub api_key_env: String,
    /// 实际模型名
    pub model: String,
    /// 类别
    #[serde(default)]
    pub kind: ProfileKind,
    /// 是否内置便利模板（不可被误删至空）
    #[serde(default)]
    pub builtin: bool,
    /// 采样温度
    #[serde(default = "default_temperature")]
    pub temperature: f32,
    /// 最大生成 token
    #[serde(default = "default_max_tokens")]
    pub max_tokens: u32,
    /// 所属模型档位（三档帕累托分层，5c）。serde default=Balanced，
    /// 旧 models.json 与内置种子零漂移加载（未标注档的档案落到均衡档）。
    #[serde(default)]
    pub tier: ModelTier,
    /// 实测能力向量（custom 端点可自填；种子档缺省=按所属档准入线）。
    /// serde default 保证旧文件无损加载。
    #[serde(default)]
    pub tier_caps: TierCaps,
    /// `tier_caps` 是否**由作者显式声明**（而非 serde 缺省填充）。
    ///
    /// 这个布尔字段是必需的，不能靠「caps == TierCaps::default()」反推：
    /// 一个恰好把能力填成均衡档数值的档案，与"从未填写"在数值上完全无法区分。
    /// 路由端的档位准入（`tier.rs::filter_chain`）必须据此区分两种情况——
    /// false → 信任其档位声明但标记为"未验证"；true → 用 caps 严格卡准入线。
    /// 若不分这两种情况，当前种子数据（只标 tier、未写 caps）会让旗舰档候选链变空。
    #[serde(default)]
    pub tier_caps_declared: bool,
    /// 请求协议：`chat`（默认）或 `responses`。与 Codex 的 `wire_api` 同义。
    ///
    /// 档案级声明（而非全局）：同一个人可能既有只支持 chat 的本地端点，也有
    /// 只支持 Responses 的云端服务商，两者共存于同一份 `models.json`。
    /// `#[serde(default)]` → 旧档案缺字段即 `chat`，零迁移。
    #[serde(default)]
    pub wire_api: crate::model::wire::WireApi,
    /// 多模态能力声明（2026-10-23）。缺省 = 未声明 = 走自动识别。
    #[serde(default)]
    pub capabilities: ModelCapabilities,
    /// 思考、上下文与缓存的协议级能力声明；缺省 = 未声明，不按模型名猜测。
    #[serde(default)]
    pub capability: crate::model::capability_contract::ModelCapabilityContract,
    /// 官方下线标注（只读：仅种子写入，用户新增/编辑档案恒为 `None`）。
    ///
    /// `#[serde(default)]` → 旧 `models.json` 无该字段时零漂移加载；
    /// 迁移期由 [`backfill_seed_deprecation`] 把种子的标注补进已存在的内置档案
    /// （`merge_seeds` 只补缺失 id，不补已知 id 的新字段，这是必须单独处理的原因）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deprecated: Option<ModelDeprecation>,
}

impl ModelProfile {
    /// 转 LLMConfig（供 LLMClient 使用）
    pub fn to_llm_config(&self) -> LLMConfig {
        // provider id → 协议走唯一事实源：此前这里只认字面量 "anthropic"，
        // 于是 `custom_anthropic` 与整族 `*_anthropic` 服务商全部落进 Custom，
        // 请求打到 /v1/chat/completions 且带错鉴权头（见 provider_protocol 模块）。
        let provider =
            crate::model::provider_protocol::provider_for_id(&self.provider, &self.base_url);
        // 上下文窗口必须来自档案自己的声明：此前后端硬编码 64K，
        // 让 1M 窗口的旗舰模型在 ~109K 就被判定「该压缩」，
        // 长任务的关键中间结论被摘要掉 → 越聊越差。
        let context_window = if self.capability.context.default_tokens > 0 {
            self.capability.context.default_tokens
        } else if self.tier_caps_declared && self.tier_caps.context_window > 0 {
            self.tier_caps.context_window
        } else {
            self.tier.caps().context_window
        };
        // 自定义服务商的超时存在 `custom_providers.json`：LLMConfig 本身不带
        // provider id，按 Base URL 取回（保存时已强制同一 Base URL 唯一）。
        let timeout_secs = crate::gateway::custom_providers::transport_for_base_url(&self.base_url)
            .map_or(60, |transport| transport.timeout_secs.clamp(5, 600));
        LLMConfig {
            provider,
            model: self.model.clone(),
            api_key: self.api_key.clone(),
            base_url: self.base_url.clone(),
            max_tokens: self.max_tokens,
            temperature: self.temperature,
            timeout_secs,
            thinking: crate::model::thinking::ThinkingEffort::Off,
            context_window,
            // 档案自己声明的协议：这是 models.json → LLMClient 的**唯一**传递点，
            // 漏了它就会"配置写了 responses、请求仍打 chat/completions"。
            wire_api: self.wire_api,
            capability: crate::model::access::record_for(&self.id)
                .map(|access| {
                    access.runtime_contract(self, &self.capability, crate::model::access::now_ms())
                })
                .unwrap_or_else(|| self.capability.clone()),
        }
    }
}

impl ModelRegistry {
    /// 解析某档位的可用候选链（M2：把档位准入真正接进选路）。
    ///
    /// 链序来自内嵌 `tier_rules.json`（数据驱动：改数据文件即可调整档内候选顺序）。
    /// 每个 id 经 [`crate::model::tier::filter_chain`] 得到四类判定之一：
    /// 准入 / 拒绝（附逐项原因，供控制中心回显）/ 能力未声明（信任档位声明但标记未验证）
    /// / 档案缺失（数据漂移，不得当作可用）。
    ///
    /// 调用方（路由器、控制中心、doctor）应据 `rejected` 与 `missing` 给出可解释的
    /// "为何没选到它"，对齐设计稿 §3.1 的 `RouteDecision.why` 可观测要求。
    pub fn tier_chain(&self, tier: ModelTier) -> crate::model::tier::TierChain {
        let rules = crate::model::tier::TierRules::from_embedded();
        crate::model::tier::filter_chain(rules.chain_for(tier), tier, |id| {
            self.profiles
                .get(id)
                .map(|p| (p.tier_caps, p.tier_caps_declared))
        })
    }

    /// 档位能力声明的审计结果（供 doctor / 启动自检 / 控制中心使用）。
    ///
    /// 为什么需要它：档位准入（`tier.rs::filter_chain`）只在档案**显式声明**了
    /// `tier_caps` 时才真正过滤；未声明的档案按"信任档位声明"放行。
    /// 于是"有多少档案其实是未经校验的"就成了必须**可见**的运维事实——
    /// 否则用户以为自己在用经过能力校验的旗舰档，实际全是未声明的空壳。
    ///
    /// 另外，`tier_caps` 里的单价会用于预算预扣（设计稿 §6），
    /// 所以"声明了但与档位不符"（例如标旗舰却只支持 Off 推理）必须被指出，
    /// 而不是等到账单或降级行为异常时才发现。
    pub fn audit_tier_caps(&self) -> TierCapsAudit {
        let mut ids: Vec<&String> = self.profiles.keys().collect();
        ids.sort(); // 确定性输出，便于 diff 与测试
        let mut out = TierCapsAudit::default();
        for id in ids {
            let Some(p) = self.profiles.get(id) else {
                continue;
            };
            if !p.tier_caps_declared {
                out.unverified.push(id.clone());
                continue;
            }
            let reasons = p.tier_caps.reject_reasons(p.tier);
            if reasons.is_empty() {
                out.ok.push(id.clone());
            } else {
                out.mismatched.push((id.clone(), p.tier, reasons));
            }
        }
        out
    }
}

/// 档位能力声明审计结果。
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TierCapsAudit {
    /// 已声明且与所属档位一致
    pub ok: Vec<String>,
    /// **未声明能力**（按档位声明放行，但未经校验）—— 需要补数据的清单
    pub unverified: Vec<String>,
    /// 已声明但与所属档位矛盾（含逐项原因），必须修正
    pub mismatched: Vec<(String, ModelTier, Vec<String>)>,
}

impl TierCapsAudit {
    /// 是否存在需要人工处理的问题（未声明与声明矛盾都算）。
    pub fn has_issues(&self) -> bool {
        !self.unverified.is_empty() || !self.mismatched.is_empty()
    }

    /// 一行摘要，供 doctor 直接打印。
    pub fn summary(&self) -> String {
        format!(
            "档位能力声明：已校验 {} / 未声明 {} / 声明矛盾 {}",
            self.ok.len(),
            self.unverified.len(),
            self.mismatched.len()
        )
    }
}

/// 模型注册表
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ModelRegistry {
    /// 命名档案表
    #[serde(default)]
    pub profiles: HashMap<String, ModelProfile>,
    /// 当前主模型 ID
    #[serde(default)]
    pub active: String,
    /// 当前 Bloom 副模型 ID（可选）
    #[serde(default)]
    pub copilot: Option<String>,
    /// 内置种子版本；load 据此把旧版 models.json 增量补齐缺失的内置模板
    /// （不复活用户已删除的档案：补齐后版本号立即升到当前值）。
    #[serde(default)]
    pub seed_revision: u32,
}

/// 当前内置种子版本。每次新增/变更内置云端模板时 +1，旧文件自动迁移。
/// v4：+1 → 腾讯混元 Hunyuan（Hy3 Preview / 2.0 Instruct）静态档案
/// v5：+1 → 三档模型分层（5c）：给全部种子标注 tier（旗舰/均衡/极速），
///        ModelProfile 增加 tier/tier_caps（serde default，旧文件无损加载）。
/// v6：+1 → deepseek-v4-flash 补 `reasoning_effort` 四档；迁移逻辑从
///        「只补缺失 ID」改为「同时补未声明的能力」（见 [`backfill_seed_capability`]）。
/// v7：+1 → 给 5 个已下线模型打 `deprecated` 标注（`deepseek-chat` / `moonshot-kimi-k2`
///        / `moonshot-kimi-vision` / `gemini-2-5-flash` / `gemini-2-5-pro`），
///        并把标注补进已存在的内置档案（见 [`backfill_seed_deprecation`]）。
/// v8：+1 → 给 DeepSeek V4 Flash 家族补 `capability.context`（128k→1M）；迁移时按
///        **model 名**把声明补进存量档案（含自建档案），见 [`backfill_context_by_model`]。
///        此前只有 pro 声明了 1M，flash 家族 context 全 0 → UI 判定 undeclared，
///        「1M 一键激活」按钮不渲染，窗口卡在档位回落值而爆表。
const SEED_REVISION: u32 = 8;

/// 内嵌种子模型数据（数据驱动，不再硬编码版本号到 Rust 源码）。
///
/// 由 `seed_models.json` 经 `include_str!` 在编译期嵌入；新增/换代模型家族只需
/// 改该数据文件（或运行时经 `models.seed.json` 覆盖层热更新，见
/// [`ModelSelector::reload_seeds`](crate::model::selector::ModelSelector::reload_seeds)）。
const SEED_MODELS_JSON: &str = include_str!("seed_models.json");

/// 旧文件迁移：把种子里**新声明**的能力补进已存在的内置档案。
///
/// 为什么必须单独做：`merge_seeds` 用 `entry().or_insert()`，只补缺失的 ID，
/// 绝不覆盖已有档案——这是为了不抹掉用户编辑。代价是**种子里的新能力永远到不了老档案**：
/// 实测 2026-11-08，用户 `~/.marguerite/models.json` 里 43 个档案全是
/// `thinking.protocol = disabled` + `efforts = {}`，而 `seed_models.json` 里
/// `deepseek-v4-pro` 早就声明了 `reasoning_effort` 四档。结果推理等级滑杆五档全灰，
/// 用户看到的是「功能好像没做」。
///
/// 边界（宁可少补，不可误伤）：
/// - 只在 `protocol = Disabled` **且** `efforts` 为空时补 —— 即「从未声明过」；
/// - 用户一旦手动声明（哪怕只勾一档），这里就完全不再触碰；
/// - 只补 `thinking`，不碰上下文窗口、价格、tier 这些可能被用户改过的字段。
fn backfill_seed_capability(existing: &mut ModelProfile, seed: &ModelProfile) {
    use crate::model::capability_contract::ThinkingProtocol;
    let unconfigured = existing.capability.thinking.protocol == ThinkingProtocol::Disabled
        && existing.capability.thinking.efforts.is_empty();
    let seed_declares = seed.capability.thinking.protocol != ThinkingProtocol::Disabled
        && !seed.capability.thinking.efforts.is_empty();
    if unconfigured && seed_declares {
        existing.capability.thinking = seed.capability.thinking.clone();
    }
}

/// 旧文件迁移：把种子的「官方下线标注」补进已存在的内置档案。
///
/// 为什么不能指望 `merge_seeds`：它用 `entry().or_insert()` 只补**缺失 id**，
/// 而这 5 个档案在用户 `models.json` 里早已存在（seed_revision=6 时就被写入了）。
/// 只升版本号而不补字段，等于「标注写在种子里、运行时永远看不到」——
/// 用户仍能选中死模型，本次修复就落空了。
///
/// 边界：只在档案**尚无标注**时补；不删除档案、不改 model 名、不动用户编辑过的其他字段。
fn backfill_seed_deprecation(existing: &mut ModelProfile, seed: &ModelProfile) {
    if existing.deprecated.is_none() {
        existing.deprecated = seed.deprecated.clone();
    }
}

/// 存量档案的上下文声明回填（2026-11-19，seed v8）。
///
/// 为什么按 **model 名** 而不是档案 id：用户的活跃档案 `deepseek-primary` 是自建档案
/// （builtin=false），id 不在种子表里，`merge_seeds`/`backfill_seed_capability` 按 id
/// 匹配永远碰不到它；但它 `model = deepseek-v4-flash`，与种子 flash 家族指向同一底层
/// 模型。真实现场就是它 context 全 0 → 前端 `contextState=undeclared` → 不渲染 1M
/// 按钮 → 窗口按 tier 回落（64k/128k）而爆表。
///
/// 边界（宁可少补，不可覆盖用户选择）：
/// - 只在 `capability.context` **从未声明过**（default/max/max_output 全 0）时补；
/// - 用户一旦手填过任何窗口值（哪怕 32k），这里完全不触碰；
/// - 只补 `context`，不碰 thinking / 价格 / tier / model 名。
fn backfill_context_by_model(reg: &mut ModelRegistry, seeds: &ModelRegistry) {
    use std::collections::HashMap;
    // 种子侧索引：底层 model 名 → 已声明的 context（只收支持 1M 扩展的）。
    let mut by_model: HashMap<String, crate::model::capability_contract::ContextCapability> =
        HashMap::new();
    for seed in seeds.profiles.values() {
        let ctx = &seed.capability.context;
        if !ctx.supports_expansion() {
            continue;
        }
        // 同时以 id 和 model 建索引：种子档案的 id 可能是别名（如
        // `deepseek-v4-flash`），而用户自建档案的 model 字段恰好填这个别名，
        // 与种子的 `model`（`deepseek-flash`）不同 —— 两个键都要能命中。
        for key in [&seed.id, &seed.model] {
            if !key.is_empty() {
                by_model.entry(key.clone()).or_insert_with(|| ctx.clone());
            }
        }
    }
    if by_model.is_empty() {
        return;
    }
    for profile in reg.profiles.values_mut() {
        let ctx = &profile.capability.context;
        let undeclared =
            ctx.default_tokens == 0 && ctx.max_tokens == 0 && ctx.max_output_tokens == 0;
        if undeclared {
            let matched = by_model
                .get(&profile.model)
                .or_else(|| by_model.get(&profile.id));
            if let Some(seed_ctx) = matched {
                profile.capability.context = seed_ctx.clone();
                tracing::info!(
                    profile_id = %profile.id,
                    model = %profile.model,
                    max_tokens = seed_ctx.max_tokens,
                    "seed v8: 按 model 名回填上下文声明"
                );
            }
        }
    }
}

impl ModelRegistry {
    /// 种子：仅云端便利模板，不内置任何本地模型（D-03 决议）。
    ///
    /// 种子档案已外置为 `seed_models.json`（编译期经 `include_str!` 内嵌），
    /// 不再把具体模型版本号硬编码进 Rust 源码——新增/换代模型家族（如 DeepSeek V4 /
    /// Qwen3.8 / GLM-5.x / GPT-5.6）只需更新数据文件，或运行时经 `models.seed.json`
    /// 覆盖层热更新（见 [`ModelSelector::reload_seeds`]），无需重编译。
    pub fn with_seeds() -> Self {
        serde_json::from_str(SEED_MODELS_JSON)
            .expect("内嵌种子模型 JSON 损坏，无法启动（请检查 core/src/model/seed_models.json）")
    }

    /// 合并另一注册表的「内置种子」档案。
    ///
    /// 语义（与 `load` 的版本迁移一致）：
    /// - 仅补齐当前缺失的 ID（`entry().or_insert`，绝不覆盖用户已编辑/自定义的档案）；
    /// - 不改动用户的 `active` / `copilot` 选区；
    /// - `seed_revision` 取两者较大值（用于运行时热更新升级版本号）。
    ///
    /// 用于旧版 `models.json` 增量迁移（`load`）与运行时覆盖层热更新（`reload_seeds`）。
    pub fn merge_seeds(&mut self, other: &ModelRegistry) {
        for (id, profile) in &other.profiles {
            match self.profiles.get_mut(id) {
                // 已存在：只补「动态标注」（下线标注），绝不覆盖用户编辑。
                Some(existing) => backfill_seed_deprecation(existing, profile),
                None => {
                    self.profiles.insert(id.clone(), profile.clone());
                }
            }
        }
        if self.seed_revision < other.seed_revision {
            self.seed_revision = other.seed_revision;
        }
    }

    /// 从文件加载；文件缺失或为空则返回种子默认值。
    ///
    /// 旧版 models.json（无 seed_revision 或版本更低）会增量补齐缺失的内置模板，
    /// 并把版本升到当前值；用户已删除的档案不会被复活（补齐后一旦保存，下次不再合并）。
    pub fn load(path: &Path) -> Result<Self> {
        if path.exists() {
            let s = std::fs::read_to_string(path)?;
            // BOM 容错：`models.json` 可能被带 BOM 的编辑器改写；不剥离会让整份
            // 档案库解析失败，进而静默回退 config.yaml（用户「切了模型却没生效」）。
            let mut reg: ModelRegistry =
                serde_json::from_str(crate::persistence::config::strip_bom(&s))?;
            if reg.profiles.is_empty() {
                return Ok(Self::with_seeds());
            }
            if reg.seed_revision < SEED_REVISION {
                let seeds = Self::with_seeds();
                for (id, profile) in &seeds.profiles {
                    match reg.profiles.get_mut(id) {
                        // 老档案：只补「从未声明过」的能力与「官方下线标注」，不动用户已声明的
                        Some(existing) => {
                            backfill_seed_capability(existing, profile);
                            backfill_seed_deprecation(existing, profile);
                        }
                        None => {
                            reg.profiles.insert(id.clone(), profile.clone());
                        }
                    }
                }
                // seed v8：按 model 名把上下文声明补进存量档案（含自建档案）。
                backfill_context_by_model(&mut reg, &seeds);
                reg.seed_revision = SEED_REVISION;
                // 防旧文件 active 指向已删档案：迁移后回退到第一个存在档案
                if !reg.profiles.contains_key(&reg.active) {
                    reg.active = reg.profiles.keys().next().cloned().unwrap_or_default();
                }
            }
            reg.normalize_local_costs();
            Ok(reg)
        } else {
            Ok(Self::with_seeds())
        }
    }

    /// 本地/回环档案的单价归零（读侧归一化，**不改用户文件**）。
    ///
    /// # 为什么必须做（2026-10-23 实测）
    ///
    /// 未声明 `tier_caps` 的档案会从档位表中继承一份"准入线"作为展示单价：
    /// 实测 `models.json` 里 11 个 Ollama 档案都是
    /// `tier: balanced` + `cost_per_m_in: 3.5` + `cost_per_m_out: 16.0`
    /// （`tier_caps_declared: false`）。但那 3.5/16 是**云端均衡档的价格上限**，
    /// 不是本地推理的真实成本（本地为 0）。后果有三：
    ///   ① 用量页把本地 Tokens 折算成真金白银；
    ///   ② 按成本做准入/预算的路由会把本地模型误判为"贵"，反而选云端；
    ///   ③ 用户看到"本地模型也在花钱"，与事实相反。
    ///
    /// 判定复用执行侧同一条 `byok::is_keyless_endpoint`（Ollama/LM Studio/回环），
    /// 与「是否需要密钥」单源 —— 不需要密钥的端点，成本就该是 0。
    /// 只在**未显式声明**时归一化：用户手填的价格永不被覆盖。
    fn normalize_local_costs(&mut self) {
        for p in self.profiles.values_mut() {
            if p.tier_caps_declared {
                continue;
            }
            if crate::model::byok::is_keyless_endpoint(&p.provider, &p.base_url) {
                p.tier_caps.cost_per_m_in = 0.0;
                p.tier_caps.cost_per_m_out = 0.0;
            }
        }
    }

    /// 保存到文件（确保父目录存在）
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p)?;
        }
        crate::persistence::write_json_atomic(path, &serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    /// 取档案
    pub fn get(&self, id: &str) -> Option<&ModelProfile> {
        self.profiles.get(id)
    }

    /// 列表（按 ID 排序）
    pub fn list(&self) -> Vec<&ModelProfile> {
        let mut v: Vec<&ModelProfile> = self.profiles.values().collect();
        v.sort_by(|a, b| a.id.cmp(&b.id));
        v
    }

    /// 新增档案（ID 不可重复）
    pub fn add(&mut self, p: ModelProfile) -> Result<()> {
        if self.profiles.contains_key(&p.id) {
            return Err(anyhow!("档案已存在: {}", p.id));
        }
        self.profiles.insert(p.id.clone(), p);
        Ok(())
    }

    /// 新增或覆盖档案
    pub fn upsert(&mut self, p: ModelProfile) {
        self.profiles.insert(p.id.clone(), p);
    }

    /// 删除档案（至少保留一个；active 不可删空）
    pub fn remove(&mut self, id: &str) -> Result<ModelProfile> {
        if !self.profiles.contains_key(id) {
            return Err(anyhow!("档案不存在: {}", id));
        }
        if self.profiles.len() <= 1 {
            return Err(anyhow!("至少保留一个模型档案"));
        }
        let removed = self.profiles.remove(id).unwrap();
        if id == self.active {
            self.active = self.deterministic_active_fallback();
        }
        if self.copilot.as_deref() == Some(id) {
            self.copilot = None;
        }
        Ok(removed)
    }

    /// 删除当前生效档案后的**确定性**兜底：优先内置档案，其次 id 最小。
    ///
    /// 旧实现用 `HashMap::keys().next()`：顺序随哈希种子变化，同一份档案库
    /// 在不同进程里可能落到不同模型。用户看到的现象就是「删掉/重配一个自定义
    /// 服务商后，主模型自己漂移到别的模型」——这类漂移无法复现、无法排查，
    /// 必须从根上改成可预测的选择。
    fn deterministic_active_fallback(&self) -> String {
        let mut builtin: Vec<&String> = self
            .profiles
            .iter()
            .filter(|(_, p)| p.builtin)
            .map(|(id, _)| id)
            .collect();
        builtin.sort();
        if let Some(id) = builtin.first() {
            return (*id).clone();
        }
        let mut ids: Vec<&String> = self.profiles.keys().collect();
        ids.sort();
        ids.first().map(|id| (*id).clone()).unwrap_or_default()
    }

    /// 设置主模型
    pub fn set_active(&mut self, id: &str) -> Result<()> {
        if !self.profiles.contains_key(id) {
            return Err(anyhow!("档案不存在: {}", id));
        }
        self.active = id.to_string();
        Ok(())
    }

    /// 设置 Bloom 副模型（None 表示关闭双模型）
    pub fn set_copilot(&mut self, id: Option<String>) -> Result<()> {
        if let Some(i) = &id {
            if !self.profiles.contains_key(i) {
                return Err(anyhow!("档案不存在: {}", i));
            }
        }
        self.copilot = id;
        Ok(())
    }

    /// 当前主模型档案
    pub fn active_profile(&self) -> Option<&ModelProfile> {
        self.profiles.get(&self.active)
    }

    /// 当前 Bloom 副模型档案
    pub fn copilot_profile(&self) -> Option<&ModelProfile> {
        self.copilot.as_ref().and_then(|i| self.profiles.get(i))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::llm::LLMProvider;

    /// 名字识别：保守但覆盖真实厂商命名习惯。
    ///
    /// 每条断言都对应一个**实测存在**的档案名，防止把回归写成「想当然」。
    #[test]
    fn recognize_is_conservative_but_covers_real_names() {
        // 视觉家族
        for m in [
            "claude-opus-4",
            "claude-sonnet-4-6",
            "gemini-2-5-pro",
            "qwen-vl-max",
            "gpt-4o",
            "llava-13b",
            "deepseek-v4-flash-vision-exp", // 实测档案：名字带 vision
        ] {
            assert!(recognize("openai", m).image_input, "{m} 应判为可读图");
        }
        // 出图 / 视频 / 音频
        assert!(recognize("openai", "gpt-image-1").image_output);
        assert!(recognize("openai", "dall-e-3").image_output);
        assert!(
            !recognize("openai", "gpt-image-1").image_input,
            "出图不等于读图"
        );
        assert!(recognize("x", "sora-2").video_output);
        assert!(recognize("x", "seedance-1.0").video_output);
        assert!(recognize("x", "whisper-1").audio_input);
        assert!(recognize("x", "cosyvoice-v2").audio_output);
        // 不该误判的：纯文本型号
        for m in ["deepseek-chat", "qwen-max", "llama3", "gpt-3.5-turbo"] {
            let c = recognize("deepseek", m);
            assert!(
                !c.image_input && !c.image_output && !c.audio_output,
                "{m} 不该被判多模态"
            );
        }
    }

    /// DeepSeek 的视觉实验型号不能被 provider 短路清空（实测缺陷）。
    #[test]
    fn deepseek_vision_variant_keeps_image_input() {
        let c = recognize("deepseek", "deepseek-v4-flash-vision-exp");
        assert!(c.image_input, "名字带 vision 的 deepseek 型号应保留读图");
        assert!(
            !c.image_output && !c.video_output && !c.audio_input,
            "其余模态仍应清空"
        );
    }

    /// 声明优先：用户勾掉后，自动识别不得把它「猜回来」。
    #[test]
    fn declared_capabilities_win_over_recognition() {
        let mut p = custom_profile("x", "https://api.openai.com/v1");
        p.model = "gpt-image-1".into();
        assert!(
            p.effective_capabilities().image_output,
            "未声明时应识别出图"
        );
        p.capabilities = ModelCapabilities {
            declared: true,
            text: true,
            ..Default::default()
        };
        let eff = p.effective_capabilities();
        assert!(!eff.image_output, "用户声明后不得回填识别结果");
        assert!(eff.text, "声明态下 text 恒为 true");
    }

    #[test]
    fn access_record_disables_name_based_modality_inference() {
        let dir = std::env::temp_dir().join(format!("mgt-access-no-name-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        crate::persistence::config::Config::set_config_dir_override(dir.clone());
        let mut profile = custom_profile("gpt-image-access", "https://api.example.com/v1");
        profile.model = "gpt-image-1".into();
        profile.capabilities = ModelCapabilities::default();
        let access = crate::model::access::ModelAccessRecord {
            revision: "provider:2026-11-08".into(),
            quantization: "provider-managed".into(),
            ..Default::default()
        };
        let store = crate::model::access::ModelAccessStore {
            profiles: std::collections::BTreeMap::from([(profile.id.clone(), access)]),
        };
        store.save_to(&crate::model::access::store_path()).unwrap();
        assert!(
            !profile.effective_capabilities().image_output,
            "有接入契约时不得再按模型名猜出图能力"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 端点与参数：空串/null 视为未填，空对象视为未填。
    #[test]
    fn capabilities_from_json_normalizes_empty_values() {
        let c = ModelCapabilities::from_json(&serde_json::json!({
            "imageOutput": true,
            "imageEndpoint": "  ",
            "audio_endpoint": "/custom/asr",
            "imageParams": {},
            "audioParams": {"voice": "nova"},
            "declared": true
        }));
        assert!(c.declared);
        assert!(c.text, "声明态恒有文本");
        assert!(c.image_output);
        assert_eq!(c.image_endpoint, None, "空白端点应归 None");
        assert_eq!(c.audio_endpoint.as_deref(), Some("/custom/asr"));
        assert!(c.image_params.is_none(), "空对象等同未填");
        assert_eq!(
            c.audio_params
                .as_ref()
                .and_then(|v| v.get("voice"))
                .and_then(|v| v.as_str()),
            Some("nova")
        );
    }

    fn custom_profile(id: &str, base: &str) -> ModelProfile {
        ModelProfile {
            id: id.into(),
            label: id.into(),
            provider: "custom".into(),
            base_url: base.into(),
            api_key: "k".into(),
            api_key_env: String::new(),
            model: "m".into(),
            kind: ProfileKind::Local,
            builtin: false,
            temperature: 0.5,
            max_tokens: 2048,
            tier: ModelTier::Balanced,
            tier_caps: TierCaps::default(),
            tier_caps_declared: false,
            wire_api: crate::model::wire::WireApi::Chat,
            capabilities: Default::default(),
            capability: Default::default(),
            deprecated: None,
        }
    }

    /// 本地/回环档案的展示单价必须为 0（回归：曾继承云端均衡档 3.5/16.0）。
    #[test]
    fn test_local_profiles_cost_zeroed_on_load() {
        let dir = std::env::temp_dir().join(format!("mq-reg-cost-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("models.json");
        let mut reg = ModelRegistry::with_seeds();
        let mut local = custom_profile("ollama-local", "http://localhost:11434");
        local.provider = "ollama".into();
        local.tier = ModelTier::Balanced;
        local.tier_caps = ModelTier::Balanced.caps();
        local.tier_caps_declared = false;
        local.tier_caps.cost_per_m_in = 3.5;
        local.tier_caps.cost_per_m_out = 16.0;
        reg.add(local).unwrap();
        // 显式声明价格的云档案不得被改写
        let mut cloud = custom_profile("cloud-declared", "https://api.example.com");
        cloud.provider = "openai".into();
        cloud.tier_caps.cost_per_m_in = 2.0;
        cloud.tier_caps.cost_per_m_out = 8.0;
        cloud.tier_caps_declared = true;
        reg.add(cloud).unwrap();
        reg.save(&path).unwrap();

        let loaded = ModelRegistry::load(&path).unwrap();
        let local = loaded.profiles.get("ollama-local").unwrap();
        assert_eq!(local.tier_caps.cost_per_m_in, 0.0);
        assert_eq!(local.tier_caps.cost_per_m_out, 0.0);
        let cloud = loaded.profiles.get("cloud-declared").unwrap();
        assert_eq!(cloud.tier_caps.cost_per_m_in, 2.0);
        assert_eq!(cloud.tier_caps.cost_per_m_out, 8.0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_seeds_only_cloud_no_local() {
        let reg = ModelRegistry::with_seeds();
        assert!(reg.profiles.contains_key("deepseek-v4-pro"));
        assert!(reg.profiles.contains_key("openai-compatible"));
        assert!(reg.active_profile().is_some());
        // 无任何 kind==Local 的内置档案
        assert!(!reg
            .list()
            .iter()
            .any(|p| p.kind == ProfileKind::Local && p.builtin));
    }

    #[test]
    fn test_add_and_set_active() {
        let mut reg = ModelRegistry::with_seeds();
        reg.add(custom_profile("local-llama", "http://localhost:11434/v1"))
            .unwrap();
        assert!(reg.get("local-llama").is_some());
        reg.set_active("local-llama").unwrap();
        assert_eq!(reg.active, "local-llama");
        assert_eq!(
            reg.active_profile().unwrap().base_url,
            "http://localhost:11434/v1"
        );
    }

    #[test]
    fn test_add_duplicate_fails() {
        let mut reg = ModelRegistry::with_seeds();
        let p = reg.get("deepseek-v4-pro").unwrap().clone();
        assert!(reg.add(p).is_err());
    }

    /// 删除当前生效档案后的兜底必须**确定**：优先内置，其次 id 最小。
    ///
    /// 旧实现取 `HashMap::keys().next()`，顺序随哈希随机 —— 删掉一个自定义
    /// 服务商后主模型可能自己换一个，用户无法复现也无从解释。
    #[test]
    fn remove_active_profile_falls_back_deterministically() {
        let mut reg = ModelRegistry::with_seeds();
        // 造两份自定义档案，其中一份设为 active；id 刻意让哈希顺序无关紧要。
        let mut zeta = custom_profile("zzz-custom", "http://localhost:11434/v1");
        zeta.builtin = false;
        reg.add(zeta).unwrap();
        let mut alpha = custom_profile("aaa-custom", "http://localhost:11434/v1");
        alpha.builtin = false;
        reg.add(alpha).unwrap();
        reg.set_active("zzz-custom").unwrap();

        reg.remove("zzz-custom").unwrap();

        // 有内置档案时一定回到内置（不落到 aaa-custom 这种任意自定义）。
        let fallback = reg.active_profile().expect("必须仍有生效档案");
        assert!(fallback.builtin, "兜底必须先选内置档案：{}", fallback.id);

        // 再删到只剩自定义：兜底取 id 最小者，而不是哈希顺序。
        let mut reg2 = ModelRegistry::with_seeds();
        for id in ["beta-custom", "alpha-custom"] {
            let mut p = custom_profile(id, "http://localhost:11434/v1");
            p.builtin = false;
            reg2.add(p).unwrap();
        }
        // 先把内置全部删掉，只留两份自定义。
        let builtin_ids: Vec<String> = reg2
            .list()
            .iter()
            .filter(|p| p.builtin)
            .map(|p| p.id.clone())
            .collect();
        for id in builtin_ids {
            if reg2.profiles.len() > 2 {
                let _ = reg2.remove(&id);
            }
        }
        if reg2.profiles.len() == 2 {
            reg2.set_active("beta-custom").unwrap();
            reg2.remove("beta-custom").unwrap();
            assert_eq!(reg2.active, "alpha-custom", "必须取 id 最小的自定义档案");
        }
    }

    #[test]
    fn test_copilot_set_and_clear() {
        let mut reg = ModelRegistry::with_seeds();
        reg.set_copilot(Some("openai-compatible".into())).unwrap();
        assert!(reg.copilot_profile().is_some());
        reg.set_copilot(None).unwrap();
        assert!(reg.copilot_profile().is_none());
    }

    #[test]
    fn test_remove_protects_minimum() {
        let mut reg = ModelRegistry::with_seeds();
        // 删到只剩一个应失败（种子已扩至多云家族：deepseek + openai + custom/openrouter）
        let all: Vec<String> = reg.profiles.keys().cloned().collect();
        for id in all {
            if id != "deepseek-v4-pro" {
                reg.remove(&id).unwrap();
            }
        }
        assert!(reg.remove("deepseek-v4-pro").is_err());
        // active 不会被误删；删除其余种子后主模型仍为 pro
        assert_eq!(reg.active, "deepseek-v4-pro");
    }

    #[test]
    fn test_seeds_include_deepseek_family() {
        let reg = ModelRegistry::with_seeds();
        for id in [
            "deepseek-v4-pro",
            "deepseek-v4-flash",
            "deepseek-v4-flash-vision-exp",
        ] {
            let p = reg.get(id).expect(id);
            assert_eq!(p.kind, ProfileKind::Cloud);
            assert!(p.builtin, "{id} 应为内置便利模板");
            assert_eq!(p.provider, "deepseek");
        }
        assert!(reg.get("openai-compatible").is_some());
    }

    #[test]
    fn test_seeds_include_multi_provider() {
        let reg = ModelRegistry::with_seeds();
        // DeepSeek 家族
        for id in [
            "deepseek-v4-pro",
            "deepseek-v4-flash",
            "deepseek-v4-flash-vision-exp",
            "deepseek-chat",
        ] {
            let p = reg.get(id).expect(id);
            assert_eq!(p.provider, "deepseek");
            assert!(p.builtin, "{id} 应为内置便利模板");
        }
        // OpenAI 官方
        for id in ["openai-gpt-5-5", "openai-gpt-4o-mini"] {
            let p = reg.get(id).expect(id);
            assert_eq!(p.provider, "openai");
            assert_eq!(p.base_url, "https://api.openai.com/v1");
            assert!(p.builtin, "{id} 应为内置便利模板");
        }
        // Anthropic 原生
        for id in ["anthropic-claude-sonnet-4-6", "anthropic-claude-opus-4-7"] {
            let p = reg.get(id).expect(id);
            assert_eq!(p.provider, "anthropic");
            assert!(p.builtin, "{id} 应为内置便利模板");
        }
        // 聚合/自定义入口
        assert!(reg.get("openrouter").is_some());
        assert!(reg.get("openai-compatible").is_some());
        // Hunyuan static profiles are discoverable in the same registry.
        assert!(reg.get("hunyuan-hy3-preview").is_some());
        assert!(reg.get("hunyuan-2-0-instruct").is_some());
        // provider 面应覆盖 deepseek + openai + anthropic + custom
        let providers: std::collections::BTreeSet<&str> =
            reg.list().iter().map(|p| p.provider.as_str()).collect();
        assert!(providers.contains("deepseek"));
        assert!(providers.contains("openai"));
        assert!(providers.contains("anthropic"));
        assert!(providers.contains("custom"));
    }

    #[test]
    fn test_load_merges_missing_builtin_seed_profiles() {
        let base =
            std::env::temp_dir().join(format!("marguerite_reg_migrate_{}", std::process::id()));
        let path = base.join("models.json");
        // 模拟旧版文件：少了新增内置模板、seed_revision=0（旧文件无该字段）
        let mut old = ModelRegistry::with_seeds();
        old.seed_revision = 0;
        old.profiles.remove("openai-gpt-5-5").unwrap();
        old.profiles.remove("deepseek-chat").unwrap();
        old.profiles.remove("openrouter").unwrap();
        old.save(&path).unwrap();

        let loaded = ModelRegistry::load(&path).unwrap();
        assert!(
            loaded.get("openai-gpt-5-5").is_some(),
            "旧文件应补齐新增 OpenAI 种子"
        );
        assert!(
            loaded.get("deepseek-chat").is_some(),
            "旧文件应补齐 DeepSeek Chat"
        );
        assert!(
            loaded.get("openrouter").is_some(),
            "旧文件应补齐 OpenRouter 聚合入口"
        );
        assert_eq!(loaded.seed_revision, SEED_REVISION);
        // 用户已有档案保留
        assert!(loaded.profiles.contains_key("deepseek-v4-pro"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn test_load_does_not_resurrect_removed_builtins_after_revision() {
        let base =
            std::env::temp_dir().join(format!("marguerite_reg_removed_{}", std::process::id()));
        let path = base.join("models.json");
        let mut reg = ModelRegistry::with_seeds();
        // 当前版本下用户主动删除内置模板 → 保存后不应再被 load 复活
        reg.seed_revision = SEED_REVISION;
        reg.profiles.remove("openai-gpt-5-5").unwrap();
        reg.save(&path).unwrap();

        let loaded = ModelRegistry::load(&path).unwrap();
        assert!(
            loaded.get("openai-gpt-5-5").is_none(),
            "当前版本删除的内置档案不应被复活"
        );
        assert_eq!(loaded.seed_revision, SEED_REVISION);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn test_remove_clears_copilot() {
        let mut reg = ModelRegistry::with_seeds();
        reg.add(custom_profile("x", "http://x/v1")).unwrap();
        reg.set_copilot(Some("x".into())).unwrap();
        reg.remove("x").unwrap();
        assert!(reg.copilot_profile().is_none());
    }

    /// 回归（2026-11-19）：DeepSeek V4 Flash 家族种子档案漏声明 `capability.context`，
    /// 只有 pro 声明了 128k→1M。用户用 flash 时窗口卡在档位回落值（64k/128k），
    /// 且「1M 一键激活」按钮判定为 undeclared 直接不渲染 —— 界面上看不到也点不到。
    /// 修法：种子补齐声明 + 迁移按 model 名把声明补进存量档案（含自建档案）。
    #[test]
    fn test_deepseek_flash_family_declares_1m_context() {
        let reg = ModelRegistry::with_seeds();
        for id in [
            "deepseek-v4-flash",
            "deepseek-flash",
            "deepseek-v4-flash-vision-exp",
        ] {
            let p = reg.get(id).unwrap_or_else(|| panic!("种子缺 {id}"));
            let ctx = &p.capability.context;
            assert_eq!(ctx.default_tokens, 128_000, "{id} 默认窗口应为 128k");
            assert_eq!(ctx.max_tokens, 1_000_000, "{id} 必须声明 1M 上限");
            assert!(ctx.supports_expansion(), "{id} 应可一键扩到 1M");
        }
    }

    /// 存量自建档案（id 不在种子里，但 model 指向 flash）迁移后应按 model 名拿到声明。
    /// 这正是用户现场：`deepseek-primary` / model=`deepseek-v4-flash` / context 全 0。
    #[test]
    fn test_context_backfill_by_model_name_for_existing_profile() {
        let dir = std::env::temp_dir().join(format!("mq-reg-ctx-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("models.json");

        // 构造一份「旧 revision + context 全 0」的用户档案库，含一个自建档案。
        let mut reg = ModelRegistry::with_seeds();
        reg.seed_revision = 7;
        let mut primary = custom_profile("deepseek-primary", "https://api.deepseek.com");
        primary.provider = "deepseek".into();
        primary.model = "deepseek-v4-flash".into();
        // context 保持 Default（全 0）—— 用户从未声明过。
        reg.add(primary).unwrap();
        reg.save(&path).unwrap();

        let loaded = ModelRegistry::load(&path).unwrap();
        let ctx = &loaded.get("deepseek-primary").unwrap().capability.context;
        assert_eq!(
            ctx.default_tokens, 128_000,
            "自建档案应按 model 名补 128k 默认窗口"
        );
        assert_eq!(ctx.max_tokens, 1_000_000, "自建档案应补 1M 上限");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 用户已手填的 context 声明绝不能被迁移覆盖（边界：只补「从未声明过」）。
    #[test]
    fn test_context_backfill_never_overrides_user_declaration() {
        let dir = std::env::temp_dir().join(format!("mq-reg-ctx-user-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("models.json");
        let mut reg = ModelRegistry::with_seeds();
        reg.seed_revision = 7;
        let mut custom = custom_profile("my-flash", "https://api.deepseek.com");
        custom.provider = "deepseek".into();
        custom.model = "deepseek-v4-flash".into();
        custom.capability.context.default_tokens = 32_000;
        custom.capability.context.max_tokens = 64_000;
        reg.add(custom).unwrap();
        reg.save(&path).unwrap();

        let loaded = ModelRegistry::load(&path).unwrap();
        let ctx = &loaded.get("my-flash").unwrap().capability.context;
        assert_eq!(ctx.default_tokens, 32_000, "用户手填默认窗口不得被覆盖");
        assert_eq!(ctx.max_tokens, 64_000, "用户手填上限不得被覆盖");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_to_llm_config_mapping() {
        let reg = ModelRegistry::with_seeds();
        let ds = reg.get("deepseek-v4-pro").unwrap();
        let cfg = ds.to_llm_config();
        assert!(matches!(cfg.provider, LLMProvider::DeepSeek));
        // 默认只使用档案声明的常规窗口；达到 auto 阈值后才扩到声明的 1M。
        assert_eq!(cfg.context_window, ds.capability.context.default_tokens);
        assert!(!cfg.capability.context.expanded);
        assert_eq!(ds.capability.context.max_tokens, 1_000_000);
        let expanded = crate::model::LLMClient::new(cfg).with_context_expansion(true);
        assert_eq!(expanded.config.context_window, 1_000_000);
        assert!(expanded.config.capability.context.expanded);
        let oc = reg.get("openai-compatible").unwrap();
        let cfg2 = oc.to_llm_config();
        assert!(matches!(cfg2.provider, LLMProvider::Custom { .. }));
        let an = reg.get("anthropic-claude-sonnet-4-6").unwrap();
        let cfg3 = an.to_llm_config();
        assert!(matches!(cfg3.provider, LLMProvider::Anthropic));
        assert_eq!(cfg3.base_url, "https://api.anthropic.com");
    }

    #[test]
    fn test_save_and_load_roundtrip() {
        let tmp = std::env::temp_dir().join("marguerite_reg_test/models.json");
        let mut reg = ModelRegistry::with_seeds();
        reg.add(custom_profile("ll", "http://ll/v1")).unwrap();
        reg.set_copilot(Some("ll".into())).unwrap();
        reg.save(&tmp).unwrap();
        reg.save(&tmp).unwrap();
        let loaded = ModelRegistry::load(&tmp).unwrap();
        assert_eq!(loaded.profiles.len(), reg.profiles.len());
        assert_eq!(loaded.copilot.as_deref(), Some("ll"));
        assert!(loaded.get("ll").is_some());
        let _ = std::fs::remove_dir_all(tmp.parent().unwrap());
    }

    #[test]
    fn test_load_missing_returns_seeds() {
        let missing = std::env::temp_dir().join("marguerite_reg_missing/models.json");
        let reg = ModelRegistry::load(&missing).unwrap();
        assert!(reg.profiles.contains_key("deepseek-v4-pro"));
    }

    /// 回归：种子新声明的推理能力必须能到达**已存在**的老档案。
    ///
    /// 旧实现 `entry().or_insert()` 只补缺失 ID，老档案永远停在 `protocol=disabled`，
    /// 表现为推理等级滑杆五档全灰（2026-11-08 真机）。
    #[test]
    fn seed_upgrade_backfills_thinking_for_existing_profiles() {
        let dir = std::env::temp_dir().join(format!("mg-reg-backfill-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("models.json");

        let mut legacy = ModelRegistry::with_seeds();
        // 模拟老文件：能力被清空、种子版本落后
        {
            let p = legacy
                .profiles
                .get_mut("deepseek-v4-flash")
                .expect("种子档案存在");
            p.capability.thinking = Default::default();
        }
        legacy.seed_revision = 0;
        legacy.save(&path).unwrap();

        let loaded = ModelRegistry::load(&path).unwrap();
        let think = &loaded
            .profiles
            .get("deepseek-v4-flash")
            .expect("档案仍在")
            .capability
            .thinking;
        assert_eq!(
            think.protocol,
            crate::model::capability_contract::ThinkingProtocol::ReasoningEffort,
            "老档案必须补上种子里已声明的协议"
        );
        for key in ["off", "normal", "deep", "max"] {
            assert!(
                think.efforts.contains_key(key),
                "缺档位 {key}: {:?}",
                think.efforts.keys().collect::<Vec<_>>()
            );
        }
        assert_eq!(loaded.seed_revision, SEED_REVISION);

        // 反向：用户手动声明过的档位不得被种子覆盖
        let mut edited = ModelRegistry::with_seeds();
        {
            let p = edited.profiles.get_mut("deepseek-v4-flash").unwrap();
            p.capability.thinking.efforts.clear();
            p.capability.thinking.protocol =
                crate::model::capability_contract::ThinkingProtocol::ReasoningEffort;
            p.capability.thinking.efforts.insert(
                "normal".into(),
                crate::model::capability_contract::ThinkingEffortMapping {
                    effort: Some("low".into()),
                    budget_tokens: None,
                },
            );
        }
        edited.seed_revision = 0;
        edited.save(&path).unwrap();
        let reloaded = ModelRegistry::load(&path).unwrap();
        let kept = &reloaded
            .profiles
            .get("deepseek-v4-flash")
            .unwrap()
            .capability
            .thinking;
        assert_eq!(
            kept.efforts.len(),
            1,
            "用户只声明一档时必须原样保留，不得被种子补成四档：{:?}",
            kept.efforts.keys().collect::<Vec<_>>()
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_merge_seeds_keeps_user_profile_and_active() {
        // 用户自定义档案 + 自定义主模型，merge 内置种子后：
        // - 用户档案不被覆盖；- active 不被改动；- seed_revision 升到内置版本。
        let mut reg = ModelRegistry::default();
        reg.profiles.insert(
            "my-custom".to_string(),
            ModelProfile {
                id: "my-custom".into(),
                label: "My Custom".into(),
                provider: "custom".into(),
                base_url: "http://localhost:11434/v1".into(),
                api_key: String::new(),
                api_key_env: String::new(),
                model: "llama3".into(),
                kind: ProfileKind::Local,
                builtin: false,
                temperature: 0.5,
                max_tokens: 2048,
                tier: ModelTier::Balanced,
                tier_caps: TierCaps::default(),
                tier_caps_declared: false,
                wire_api: crate::model::wire::WireApi::Chat,
                capabilities: Default::default(),
                capability: Default::default(),
                deprecated: None,
            },
        );
        reg.active = "my-custom".into();
        reg.seed_revision = 0;

        reg.merge_seeds(&ModelRegistry::with_seeds());

        // 用户档案保留
        assert!(reg.get("my-custom").is_some());
        // active 不变
        assert_eq!(reg.active, "my-custom");
        // 内置种子补齐
        assert!(reg.get("deepseek-v4-pro").is_some());
        assert!(reg.get("openai-gpt-5-5").is_some());
        // 版本号升到内置
        assert_eq!(reg.seed_revision, SEED_REVISION);
    }

    #[test]
    fn test_seeds_include_hunyuan_profile() {
        let reg = ModelRegistry::with_seeds();
        let profile = reg
            .get("hunyuan-2-0-instruct")
            .expect("Hunyuan seed profile should be discoverable");
        assert_eq!(profile.provider, "hunyuan");
        assert_eq!(profile.model, "hunyuan-2.0-instruct-20251111");
        assert!(profile.builtin);
    }

    #[test]
    fn test_with_seeds_loads_from_embedded_json() {
        // 种子模型已从 Rust 字面量外置为 seed_models.json：解析可得全部内置档案，
        // 且 active 默认指向 deepseek-v4-pro。
        let reg = ModelRegistry::with_seeds();
        assert!(reg.get("deepseek-v4-pro").is_some());
        assert!(reg.get("anthropic-claude-opus-4-7").is_some());
        assert!(reg.get("gemini-2-5-pro").is_some());
        assert_eq!(reg.active, "deepseek-v4-pro");
        assert_eq!(reg.seed_revision, SEED_REVISION);
        // 任何种子都不含本地模型（D-03 决议）
        assert!(!reg
            .list()
            .iter()
            .any(|p| p.kind == ProfileKind::Local && p.builtin));
    }

    #[test]
    fn test_seed_profiles_carry_tier_labels() {
        // M1 门禁：22 个内置档全部标了档位；旗舰/极速示例与设计稿一致。
        use crate::model::tier::ModelTier;
        let reg = ModelRegistry::with_seeds();
        assert_eq!(
            reg.seed_revision, SEED_REVISION,
            "seed_revision 必须升到当前种子版本"
        );
        // 旗舰示例
        for id in [
            "deepseek-v4-pro",
            "anthropic-claude-opus-4-7",
            "gemini-2-5-pro",
        ] {
            assert_eq!(
                reg.get(id).unwrap().tier,
                ModelTier::Flagship,
                "{id} 应为旗舰档"
            );
        }
        // 极速示例
        for id in ["anthropic-claude-haiku-4-5", "openai-gpt-4o-mini"] {
            assert_eq!(
                reg.get(id).unwrap().tier,
                ModelTier::Turbo,
                "{id} 应为极速档"
            );
        }
        // 均衡示例
        for id in [
            "anthropic-claude-sonnet-4-6",
            "zhipu-glm-5-3",
            "dashscope-qwen-max",
        ] {
            assert_eq!(
                reg.get(id).unwrap().tier,
                ModelTier::Balanced,
                "{id} 应为均衡档"
            );
        }
        // 每个档都有 tier_caps（default 即均衡准入线），不panic
        for p in reg.list() {
            let _ = p.tier_caps.context_window;
        }
    }

    #[test]
    fn test_seed_profiles_mark_official_deprecations() {
        // 5 个已下线模型必须带只读标注；未下线的档案不得被误标。
        // `moonshot-kimi-vision` 只有家族级证据，`since` 必须为空而不是编一个日期。
        let reg = ModelRegistry::with_seeds();
        for id in [
            "deepseek-chat",
            "moonshot-kimi-k2",
            "moonshot-kimi-vision",
            "gemini-2-5-flash",
            "gemini-2-5-pro",
        ] {
            let profile = reg.get(id).unwrap_or_else(|| panic!("{id} 应存在于种子"));
            let deprecation = profile
                .deprecated
                .as_ref()
                .unwrap_or_else(|| panic!("{id} 应带下线标注"));
            assert!(
                !deprecation.note.trim().is_empty(),
                "{id} 的下线依据不能为空"
            );
        }
        assert!(
            reg.get("moonshot-kimi-vision")
                .unwrap()
                .deprecated
                .as_ref()
                .unwrap()
                .since
                .is_none(),
            "该变体无单独下线日期，不得伪装成精确日期"
        );
        assert!(
            reg.get("deepseek-v4-pro").unwrap().deprecated.is_none(),
            "未下线模型不得被误标"
        );
    }

    #[test]
    fn test_old_models_json_without_tier_field_loads_losslessly() {
        // M1 门禁：没有 tier/tier_caps 字段的旧 models.json 必须零漂移加载
        // （serde default 落到 Balanced），且不丢原有 profiles。
        let base =
            std::env::temp_dir().join(format!("marguerite_reg_oldtier_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let path = base.join("models.json");
        // 旧格式：完全没有 tier/tier_caps/seed_revision 字段
        let old = r#"{
  "profiles": {
    "custom-legacy": {
      "id": "custom-legacy",
      "label": "Legacy",
      "provider": "custom",
      "base_url": "http://localhost:11434/v1",
      "model": "llama3",
      "kind": "custom",
      "builtin": false,
      "temperature": 0.5,
      "max_tokens": 2048
    }
  },
  "active": "custom-legacy",
  "copilot": null
}"#;
        std::fs::write(&path, old).unwrap();
        let loaded = ModelRegistry::load(&path).unwrap();
        let p = loaded.get("custom-legacy").expect("旧档案必须保留");
        assert_eq!(p.tier, ModelTier::Balanced, "缺省档应落到均衡档");
        assert_eq!(p.model, "llama3", "原有字段不得丢失");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn audit_tier_caps_splits_three_buckets() {
        // 审计器是"档位准入是否真的生效"的可见出口：未声明能力必须与
        // 「已声明且达标」「已声明但矛盾」分开报，否则用户无从知道自己的
        // 旗舰档到底有没有经过能力校验（design §3.1 的可解释要求）。
        fn prof(id: &str, tier: ModelTier, caps: TierCaps, declared: bool) -> ModelProfile {
            ModelProfile {
                id: id.into(),
                label: id.into(),
                provider: "custom".into(),
                base_url: "https://example.invalid".into(),
                api_key: String::new(),
                api_key_env: String::new(),
                model: id.into(),
                kind: ProfileKind::Custom,
                builtin: false,
                temperature: 0.7,
                max_tokens: 4096,
                tier,
                tier_caps: caps,
                tier_caps_declared: declared,
                wire_api: crate::model::wire::WireApi::Chat,
                capabilities: Default::default(),
                capability: Default::default(),
                deprecated: None,
            }
        }
        let mut reg = ModelRegistry::default();
        reg.profiles.insert(
            "good".into(),
            prof(
                "good",
                ModelTier::Flagship,
                ModelTier::Flagship.caps(),
                true,
            ),
        );
        reg.profiles.insert(
            "bad".into(),
            prof(
                "bad",
                ModelTier::Flagship,
                TierCaps {
                    context_window: 16_384,
                    ..ModelTier::Flagship.caps()
                },
                true,
            ),
        );
        reg.profiles.insert(
            "unknown".into(),
            prof("unknown", ModelTier::Balanced, TierCaps::default(), false),
        );

        let audit = reg.audit_tier_caps();
        assert_eq!(audit.ok, vec!["good".to_string()]);
        assert_eq!(audit.unverified, vec!["unknown".to_string()]);
        assert_eq!(audit.mismatched.len(), 1);
        assert_eq!(audit.mismatched[0].0, "bad");
        assert!(
            audit.mismatched[0].2.iter().any(|r| r.contains("上下文")),
            "矛盾原因须逐项可读：{:?}",
            audit.mismatched[0].2
        );
        assert!(audit.has_issues());
        assert!(audit.summary().contains("已校验 1"), "{}", audit.summary());
    }
}
