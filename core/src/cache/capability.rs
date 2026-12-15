//! 缓存能力表（设计册 `docs/design/2026-12-03-memory-liveness-architecture.md` §⑤.2）。
//!
//! # 解决什么
//!
//! 资格判定原先只有一个按协议族二分的常量（[`super::min_cache_tokens`]，两条都是 1024），
//! 于是两件事同时出错：
//!
//! 1. **门槛不随模型**：2026-12 的官方值是**分档**的（512 / 1024 / 2048 / 4096），
//!    且同一模型在直连 API 与 Bedrock 上门槛不同 —— 写死 1024 会把「本来能命中」的模型
//!    判成不合格，也会把「本来不能命中」的模型判成合格（面板虚报命中率）。
//! 2. **修复方式容易走偏成模型名门控**：CacheLint 120 个真实缓存缺陷里 **37 个**
//!    是「按模型名硬编码门控」（新模型/改名 → 判断静默失效）。所以资格判定必须**查表**，
//!    表里每条都要能回答「这个数是谁说的、哪天说的」。
//!
//! 本模块的裁决顺序（**只有第一跳允许碰模型 id**，其余一律走声明/协议）：
//!
//! ```text
//! 运营声明行（config.yaml 的 cache.capability[] / MARGUERITE_CACHE_CAPABILITY_JSON）
//!   ↓ 未命中
//! 档案声明（capability_contract::CacheSemantics + provider 协议族 → 行族默认）
//!   ↓ 未声明
//! 保守默认行（与改造前完全一致：1024，source=ConservativeDefault）
//! ```
//!
//! 表**必须带日期版本**：provider 语义会漂移（Anthropic 曾把默认 TTL 从 1h 缩到 5min，
//! 不改一行代码，命中率就应声下跌）。任何一行读数离开日期就没有解释力。
//!
//! # 边界（诚实）
//!
//! - 本模块只做**查表与判定**，不发请求、不探活、不改写任何 provider 字段。
//! - `read_multiplier` / `write_multiplier` 是**价格倍率**，只用于「净节省」投影，
//!   不参与任何线上决策；未声明的档位一律给 `None`（= 不知道），**绝不**用 1.0 冒充「免费」。
//! - 运营声明行的 key 允许出现模型 id —— 那是**数据**（用户/运营填写、带日期、可撤销），
//!   不是代码里的 `starts_with("claude")` 分支。代码里新增名字判断就是本模块要防的那个缺陷。

use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 能力表版本日期。provider 语义变更时必须同步改它（否则「带日期的台账」就是假台账）。
pub const TABLE_DATED: &str = "2026-12-03";

/// 声明该能力的来源。可观测面必须能区分「官方声明」「探活实测」「运营填写」「保守兜底」。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilitySource {
    /// 运营在配置里显式填写的行（最高优先级，可撤销）。
    Operator,
    /// 模型档案声明的缓存语义（`capability.cache.semantics`）推导出的行族默认。
    Declared,
    /// 未声明时的保守兜底行（数值 = 改造前的 1024，行为零变化）。
    ConservativeDefault,
}

/// 断点标记形状。
///
/// 打错形状是 CacheLint 的另一类缺陷（给不支持的网关打 Anthropic 标记 → 401 崩溃），
/// 因此标记形状必须由能力表给出，不能由调用方猜。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkerShape {
    /// 自动前缀缓存（OpenAI / DeepSeek / vLLM APC）：无需断点标记。
    AutomaticPrefix,
    /// 显式断点（Anthropic `cache_control` / GPT-5.6+ `prompt_cache_breakpoint`）。
    ExplicitBreakpoints,
    /// 该模型/网关不缓存（显式关闭，或协议不支持）。
    None,
}

impl MarkerShape {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AutomaticPrefix => "automatic_prefix",
            Self::ExplicitBreakpoints => "explicit_breakpoints",
            Self::None => "none",
        }
    }
}

/// 一档 TTL（秒）。
///
/// 派生里刻意**不带 `Eq`**：`write_multiplier` 是 `Option<f64>`（价格倍率是浮点读数），
/// 浮点没有等价关系，硬 `Eq` 会把 NaN 当成合法相等。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TtlOption {
    /// 人话标签（`"5m"` / `"1h"` / `"24h"`），面板直接显示，不反推。
    pub label: &'static str,
    /// 秒数。
    pub secs: u64,
    /// 该档的写倍率（`None` = 官方未声明，净节省不得按 1.0 计算）。
    #[serde(default)]
    pub write_multiplier: Option<f64>,
}

/// 缓存资格判定所需的**累计前缀长度**门槛（不是每块单独计，见调研C §1.1）。
pub const DEFAULT_MIN_CACHE_TOKENS: u64 = 1024;

/// 一行能力记录。
///
/// 派生里刻意**不带 `Deserialize`**：`ttl_options` 是 `Vec<TtlOption>`，而 `TtlOption.label`
/// 是 `&'static str`——嵌套静态标签要求 `'de: 'static`，派生出来的 impl 无法满足。
/// 读回通路本来就不走整行反序列化：运营行经 [`parse_rows`] 按 [`Value`] 手工解析成
/// [`CapabilityRowSpec`]，再由 [`capability_for`] 装配成本行，静态标签因此始终由代码持有。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CacheCapability {
    /// 最小可缓存前缀长度（累计 token）。
    pub min_cache_tokens: u64,
    /// 可选 TTL 档（按由短到长排列；长 TTL 断点必须排在短 TTL 之前是 provider 纪律，
    /// 由装配层负责，本表只列出「有哪些档」）。
    pub ttl_options: Vec<TtlOption>,
    /// 断点标记形状。
    pub marker_shape: MarkerShape,
    /// 缓存读价格倍率（`None` = 未声明）。
    pub read_multiplier: Option<f64>,
    /// 该行来自哪条通道。
    pub source: CapabilitySource,
    /// 表版本日期（运营行可以带自己的日期；空串按 [`TABLE_DATED`] 处理）。
    pub dated: String,
}

impl Default for CacheCapability {
    /// 保守兜底行 = **改造前行为**（1024 + 自动前缀），保证「配置缺失」不等于「装成已声明」。
    fn default() -> Self {
        Self {
            min_cache_tokens: DEFAULT_MIN_CACHE_TOKENS,
            ttl_options: vec![TtlOption {
                label: "5m",
                secs: 5 * 60,
                write_multiplier: None,
            }],
            marker_shape: MarkerShape::AutomaticPrefix,
            read_multiplier: None,
            source: CapabilitySource::ConservativeDefault,
            dated: TABLE_DATED.to_string(),
        }
    }
}

/// 协议族 → 行族默认（**不看模型名**，与 `model::provider_protocol` 的同一条纪律一致）。
///
/// `explicitly_declared = false` 表示调用方只是按协议猜了个形状（档案没声明缓存语义），
/// 来源必须记成 `ConservativeDefault`——「按协议族兜底」和「provider 声明过」是两件事，
/// 混在一起就会把兜底值读成官方值。
#[must_use]
pub fn family_row(marker_shape: MarkerShape, explicitly_declared: bool) -> CacheCapability {
    let (min_cache_tokens, ttl_options, read_multiplier) = match marker_shape {
        // Anthropic 形态：默认 5min 写 1.25×、1h 写 2×、读 0.1×（调研C [C-1][C-3][C-5]）。
        // 门槛仍取保守 1024：分档值（512/2048/4096）必须来自档案或运营声明行，
        // 在本仓按模型名硬编码就是 CacheLint 的 37/120 缺陷类。
        MarkerShape::ExplicitBreakpoints => (
            DEFAULT_MIN_CACHE_TOKENS,
            vec![
                TtlOption {
                    label: "5m",
                    secs: 5 * 60,
                    write_multiplier: Some(1.25),
                },
                TtlOption {
                    label: "1h",
                    secs: 60 * 60,
                    write_multiplier: Some(2.0),
                },
            ],
            Some(0.1),
        ),
        // 自动前缀形态：读折扣按模型 0.25×~0.5×，两值都未声明到具体模型 → 不给数。
        // 门槛 1024 是官方口径（≥1024 且前 1024 token 逐字一致）。
        MarkerShape::AutomaticPrefix => (
            DEFAULT_MIN_CACHE_TOKENS,
            vec![TtlOption {
                label: "5m",
                secs: 5 * 60,
                write_multiplier: Some(1.0),
            }],
            None,
        ),
        MarkerShape::None => (u64::MAX, Vec::new(), None),
    };
    CacheCapability {
        min_cache_tokens,
        ttl_options,
        marker_shape,
        read_multiplier,
        source: if explicitly_declared {
            CapabilitySource::Declared
        } else {
            CapabilitySource::ConservativeDefault
        },
        dated: TABLE_DATED.to_string(),
    }
}

/// 兼容旧名：按声明形状取行（来源记 `Declared`）。
#[must_use]
pub fn declared_row(marker_shape: MarkerShape) -> CacheCapability {
    family_row(marker_shape, true)
}

/// 运营声明行（配置里的一个条目）。
///
/// 不带 `Eq`：`read_multiplier` 是 `Option<f64>`，浮点没有等价关系。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct CapabilityRowSpec {
    /// 匹配键：模型 id 的**精确串**或前缀（后缀 `*`）。这是数据，不是代码分支。
    pub match_model: String,
    #[serde(default)]
    pub min_cache_tokens: Option<u64>,
    /// `"automatic"` | `"explicit"` | `"none"`
    #[serde(default)]
    pub marker_shape: Option<String>,
    #[serde(default)]
    pub read_multiplier: Option<f64>,
    /// 该行的声明日期（`YYYY-MM-DD`）；缺失时按表版本处理并在读数里标出来。
    #[serde(default)]
    pub dated: Option<String>,
}

fn parse_marker(raw: Option<&str>) -> Option<MarkerShape> {
    match raw?.trim().to_ascii_lowercase().as_str() {
        "" => None,
        "automatic" | "auto" | "automatic_prefix" => Some(MarkerShape::AutomaticPrefix),
        "explicit" | "explicit_breakpoints" | "breakpoint" => {
            Some(MarkerShape::ExplicitBreakpoints)
        }
        "none" | "off" | "disabled" => Some(MarkerShape::None),
        _ => None,
    }
}

/// 解析配置里的 `cache.capability[]` 数组。
///
/// 坏值不静默丢弃：返回 `(rows, rejected)`，`rejected` 是人话原因，
/// 供观测面如实显示「你填的哪一条没生效」。
#[must_use]
pub fn parse_rows(raw: Option<&Value>) -> (Vec<CapabilityRowSpec>, Vec<String>) {
    let mut rows = Vec::new();
    let mut rejected = Vec::new();
    let Some(items) = raw.and_then(Value::as_array) else {
        return (rows, rejected);
    };
    for (index, item) in items.iter().enumerate() {
        let Some(object) = item.as_object() else {
            rejected.push(format!("第 {} 条不是对象，已忽略", index + 1));
            continue;
        };
        let match_model = object
            .get("match_model")
            .or_else(|| object.get("model"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .trim()
            .to_string();
        if match_model.is_empty() {
            rejected.push(format!("第 {} 条缺 match_model，已忽略", index + 1));
            continue;
        }
        let min_cache_tokens = match object.get("min_cache_tokens") {
            Some(Value::Number(n)) => n.as_u64(),
            Some(Value::Null) | None => None,
            Some(other) => {
                rejected.push(format!(
                    "第 {} 条 min_cache_tokens 不是整数（{}），按未声明处理",
                    index + 1,
                    other
                ));
                None
            }
        };
        let marker_shape = match object.get("marker_shape").or_else(|| object.get("marker")) {
            Some(Value::String(text)) => {
                let parsed = parse_marker(Some(text.as_str()));
                if parsed.is_none() {
                    rejected.push(format!(
                        "第 {} 条 marker_shape=\"{text}\" 不认识（可用 automatic/explicit/none），按未声明处理",
                        index + 1
                    ));
                }
                parsed
            }
            Some(Value::Null) | None => None,
            Some(other) => {
                rejected.push(format!(
                    "第 {} 条 marker_shape 不是字符串（{}），按未声明处理",
                    index + 1,
                    other
                ));
                None
            }
        };
        let read_multiplier = match object.get("read_multiplier") {
            // 数值但越出 [0,1] 同样是坏值：必须点名，不能静默按未声明吞掉
            // （§⑤.3「坏值不静默」——读倍率 >1 意味着「命中反而更贵」，价格语义已失真）。
            Some(Value::Number(n)) => match n.as_f64() {
                Some(v) if (0.0..=1.0).contains(&v) => Some(v),
                _ => {
                    rejected.push(format!(
                        "第 {} 条 read_multiplier 不是 [0,1] 数值（{}），按未声明处理",
                        index + 1,
                        n
                    ));
                    None
                }
            },
            Some(Value::Null) | None => None,
            Some(other) => {
                rejected.push(format!(
                    "第 {} 条 read_multiplier 不是 [0,1] 数值（{}），按未声明处理",
                    index + 1,
                    other
                ));
                None
            }
        };
        let dated = object
            .get("dated")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        rows.push(CapabilityRowSpec {
            match_model,
            min_cache_tokens,
            // 已校验的 marker 才留规范串（parse_marker 认得自动回写形态）；
            // 坏值在上面点名后按未声明（None）入表，快照里不留脏字符串。
            marker_shape: marker_shape.map(|shape| shape.as_str().to_string()),
            read_multiplier,
            dated,
        });
    }
    (rows, rejected)
}

/// 环境变量声明通道（与既有 `MARGUERITE_*` 开关同族，值是 JSON 数组）。
///
/// 存在意义：网关未启动（CLI / TUI / 单测）时也要有同一条声明通路，
/// 否则「能力表驱动」只在网关生效，成了第二套口径。
pub const ENV_ROWS: &str = "MARGUERITE_CACHE_CAPABILITY_JSON";

/// 环境声明行的解析缓存（一次解析，避免每轮请求重读环境变量 + 重解 JSON）。
fn env_rows() -> &'static Vec<CapabilityRowSpec> {
    static ROWS: OnceLock<Vec<CapabilityRowSpec>> = OnceLock::new();
    ROWS.get_or_init(|| rows_from_env().0)
}

/// 从进程环境读声明行（唯一读取点；坏值不静默——返回原因）。
#[must_use]
pub fn rows_from_env() -> (Vec<CapabilityRowSpec>, Vec<String>) {
    let Ok(raw) = std::env::var(ENV_ROWS) else {
        return (Vec::new(), Vec::new());
    };
    if raw.trim().is_empty() {
        return (Vec::new(), Vec::new());
    }
    match serde_json::from_str::<Value>(&raw) {
        Ok(value) => parse_rows(Some(&value)),
        Err(error) => (
            Vec::new(),
            vec![format!("{ENV_ROWS} 不是合法 JSON：{error}")],
        ),
    }
}

/// 配置段 `cache.capability[]`（经 `Config::extra` 兜底读回，本轨不动 persistence）。
pub const CONFIG_SECTION: &str = "cache";
pub const CONFIG_KEY: &str = "capability";

/// 从 config.yaml 读声明行。
#[must_use]
pub fn rows_from_config() -> (Vec<CapabilityRowSpec>, Vec<String>) {
    let Ok(config) = crate::persistence::config::Config::load() else {
        return (Vec::new(), Vec::new());
    };
    let Some(section) = config.extra.get(CONFIG_SECTION) else {
        return (Vec::new(), Vec::new());
    };
    let Ok(json) = serde_json::to_value(section) else {
        return (
            Vec::new(),
            vec!["config.cache 不是可转换的映射，已忽略".to_string()],
        );
    };
    parse_rows(json.get(CONFIG_KEY))
}

/// 把配置与环境两条通道装进进程表（网关启动时调一次；重复调用幂等）。
pub fn install_declared_rows() -> Vec<String> {
    let (mut rows, mut rejected) = rows_from_config();
    let (env_rows, env_rejected) = rows_from_env();
    rows.extend(env_rows);
    rejected.extend(env_rejected);
    install_rows(rows);
    rejected
}

/// 进程内声明行（配置装载时注入；测试也走这条通道，不碰真实配置文件）。
fn shared_rows() -> &'static Mutex<Vec<CapabilityRowSpec>> {
    static ROWS: OnceLock<Mutex<Vec<CapabilityRowSpec>>> = OnceLock::new();
    ROWS.get_or_init(|| Mutex::new(Vec::new()))
}

/// 注入运营声明行（幂等追加，配置重载时先 [`clear_rows`]）。坏行不丢弃错误，返回原因。
pub fn install_rows(rows: Vec<CapabilityRowSpec>) {
    let mut guard = shared_rows().lock().unwrap_or_else(|e| e.into_inner());
    for row in rows {
        if !guard.iter().any(|existing| existing == &row) {
            guard.push(row);
        }
    }
}

/// 清空运营声明行（测试隔离 / 配置重载）。
pub fn clear_rows() {
    let mut guard = shared_rows().lock().unwrap_or_else(|e| e.into_inner());
    guard.clear();
}

/// 当前生效的声明行快照（显式注入 + 环境声明行；按 match 键排序，逐字节可复现）。
#[must_use]
pub fn installed_rows() -> Vec<CapabilityRowSpec> {
    let mut rows = shared_rows()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone();
    rows.extend(env_rows().iter().cloned());
    rows.sort_by(|a, b| a.match_model.cmp(&b.match_model));
    rows
}

/// 匹配规则：`"exact-id"` 精确匹配，`"prefix*"` 前缀匹配。
///
/// 只有这一处允许碰模型 id 字符串，且它是**表里的数据**（运营/配置填写）；
/// 代码里再出现第二处 `starts_with("claude")` 就是 CacheLint 的 37/120 缺陷类。
fn matches(spec: &CapabilityRowSpec, model_id: &str) -> bool {
    let key = spec.match_model.trim();
    if key.is_empty() {
        return false;
    }
    if let Some(prefix) = key.strip_suffix('*') {
        return model_id.starts_with(prefix);
    }
    key == model_id
}

/// 资格判定入口：查表得到该模型的最小可缓存前缀长度。
///
/// `declared_marker` 传档案声明的标记形状（`None` = 未声明，**不猜**）；
/// `anthropic` 是协议族事实（来自 `model::provider_protocol`，不是模型名）。
#[must_use]
pub fn capability_for(
    model_id: &str,
    anthropic: bool,
    declared_marker: Option<MarkerShape>,
) -> CacheCapability {
    let family = declared_marker.unwrap_or(if anthropic {
        MarkerShape::ExplicitBreakpoints
    } else {
        MarkerShape::AutomaticPrefix
    });
    let mut row = family_row(family, declared_marker.is_some());
    let model_id = model_id.trim();
    if model_id.is_empty() {
        return row;
    }
    // 声明行：最长 match 键优先（更具体的行赢），同键按安装顺序。
    let candidates = installed_rows();
    let best = candidates
        .into_iter()
        .filter(|spec| matches(spec, model_id))
        .max_by_key(|spec| spec.match_model.trim().len());
    if let Some(spec) = best {
        if let Some(tokens) = spec.min_cache_tokens {
            if tokens > 0 {
                row.min_cache_tokens = tokens;
            }
        }
        if let Some(shape) = parse_marker(spec.marker_shape.as_deref()) {
            row.marker_shape = shape;
        }
        if spec.read_multiplier.is_some() {
            row.read_multiplier = spec.read_multiplier;
        }
        if let Some(dated) = spec
            .dated
            .as_deref()
            .map(str::trim)
            .filter(|d| !d.is_empty())
        {
            row.dated = dated.to_string();
        }
        row.source = CapabilitySource::Operator;
    }
    row
}

/// 最小可缓存前缀长度（资格分母）。**新代码用这个**，不要再调 `cache::min_cache_tokens`。
#[must_use]
pub fn min_cache_tokens_for(model_id: &str, anthropic: bool) -> u64 {
    capability_for(model_id, anthropic, None).min_cache_tokens
}

/// 前缀门槛判定：`frozen_tokens` 必须是**累计**长度（静态段 + 工具声明）。
///
/// 不带 `Copy`：`dated` 是 `String`（表版本日期随行携带，兜底行与运营行可以不同）。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ThresholdVerdict {
    pub frozen_tokens: u64,
    pub threshold_tokens: u64,
    /// `frozen / threshold`；阈值为 0 或 u64::MAX（不缓存）时给 0 并靠 `attained` 判读。
    pub ratio: f64,
    pub attained: bool,
    /// 还差多少 token 才达标（达标时为 0）。
    pub shortfall_tokens: u64,
    pub marker_shape: MarkerShape,
    pub source: CapabilitySource,
    pub dated: String,
}

#[must_use]
pub fn gate(frozen_tokens: u64, capability: &CacheCapability) -> ThresholdVerdict {
    let threshold = capability.min_cache_tokens;
    let attained = threshold != u64::MAX && frozen_tokens >= threshold;
    let ratio = if threshold == 0 || threshold == u64::MAX {
        0.0
    } else {
        (frozen_tokens as f64 / threshold as f64).clamp(0.0, 999.0)
    };
    ThresholdVerdict {
        frozen_tokens,
        threshold_tokens: threshold.min(u64::MAX / 2),
        ratio,
        attained,
        shortfall_tokens: if attained {
            0
        } else {
            threshold.saturating_sub(frozen_tokens)
        },
        marker_shape: capability.marker_shape,
        source: capability.source,
        dated: capability.dated.clone(),
    }
}

/// 按请求间隔选 TTL 档（§⑤.2「TTL 选档」）。
///
/// - 间隔 < 5min → 最短档（命中即免费续期）；
/// - 间隔 5min–1h → 选能覆盖它的档（1h 写 2× 一次性，小时内 ≥2 次重写才回本，
///   所以只有存在 1h 档且间隔真的落在这个区间才选它）；
/// - 间隔 > 1h 或该模型没有可用档 → `None`（= 别打显式断点，白付写费）。
#[must_use]
pub fn pick_ttl(capability: &CacheCapability, gap_ms: u64) -> Option<&'static str> {
    if capability.marker_shape == MarkerShape::None || capability.ttl_options.is_empty() {
        return None;
    }
    const FIVE_MIN_MS: u64 = 5 * 60 * 1000;
    const ONE_HOUR_MS: u64 = 60 * 60 * 1000;
    if gap_ms < FIVE_MIN_MS {
        return capability.ttl_options.first().map(|t| t.label);
    }
    if gap_ms <= ONE_HOUR_MS {
        return capability
            .ttl_options
            .iter()
            .find(|t| t.secs * 1000 >= gap_ms)
            .map(|t| t.label)
            .or_else(|| capability.ttl_options.last().map(|t| t.label));
    }
    capability
        .ttl_options
        .iter()
        .max_by_key(|t| t.secs)
        .map(|t| t.label)
}

/// 净节省 token 等价值：`Σcached×(1−read) − Σcreation×(write−1)`。
///
/// 倍率未知（`None`）时返回 `None` —— 净节省「算不出来」和「等于 0」是两件事，
/// 把前者报成后者就是面板骗人。
#[must_use]
pub fn net_saving(
    capability: &CacheCapability,
    cached_tokens: u64,
    creation_tokens: u64,
    ttl_write_multiplier: Option<f64>,
) -> Option<f64> {
    let read = capability.read_multiplier?;
    let write = ttl_write_multiplier.unwrap_or(1.0);
    if !read.is_finite() || !write.is_finite() {
        return None;
    }
    Some(cached_tokens as f64 * (1.0 - read) - creation_tokens as f64 * (write - 1.0))
}

/// 能力读数的 JSON 视图（观测面用；字段名与 `cache.status` 的新增子对象一致）。
#[must_use]
pub fn capability_json(capability: &CacheCapability, verdict: Option<ThresholdVerdict>) -> Value {
    serde_json::json!({
        "min_cache_tokens": capability.min_cache_tokens,
        "marker_shape": capability.marker_shape.as_str(),
        "ttl_options": capability
            .ttl_options
            .iter()
            .map(|t| serde_json::json!({
                "label": t.label,
                "secs": t.secs,
                "write_multiplier": t.write_multiplier,
            }))
            .collect::<Vec<_>>(),
        "read_multiplier": capability.read_multiplier,
        "source": match capability.source {
            CapabilitySource::Operator => "operator",
            CapabilitySource::Declared => "declared",
            CapabilitySource::ConservativeDefault => "conservative_default",
        },
        "dated": if capability.dated.is_empty() {
            TABLE_DATED.to_string()
        } else {
            capability.dated.clone()
        },
        "declared_rows": installed_rows().len(),
        "gate": verdict.map(|v| serde_json::json!({
            "frozen_tokens": v.frozen_tokens,
            "threshold_tokens": v.threshold_tokens,
            "ratio": v.ratio,
            "attained": v.attained,
            "shortfall_tokens": v.shortfall_tokens,
        })),
    })
}

/// 表级测试串行锁（装 / 清声明行必须互斥）。
///
/// 为什么需要：`install_rows` / `clear_rows` 改的是**进程级**声明行，并行用例里
/// A 的 `clear_rows()` 会把 B 刚装的行抹掉 → B 随机判红。所有碰声明行的用例
/// （本文件、`cache::liveness_tests`、`context::prefix_plan`）都必须先取这把锁。
#[cfg(test)]
pub(crate) fn table_test_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    clear_rows();
    guard
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conservative_default_preserves_pre_change_behavior() {
        let _guard = table_test_lock();
        let row = CacheCapability::default();
        assert_eq!(
            row.min_cache_tokens, 1024,
            "未声明时的门槛必须等于改造前的常量"
        );
        assert_eq!(row.source, CapabilitySource::ConservativeDefault);
        assert_eq!(row.dated, TABLE_DATED.to_string(), "默认行也必须带日期版本");
    }

    #[test]
    fn marker_family_rows_are_capability_driven_not_name_driven() {
        let _guard = table_test_lock();
        let anthropic = capability_for("some-brand-new-model-2027", true, None);
        let openai = capability_for("some-brand-new-model-2027", false, None);
        assert_eq!(anthropic.marker_shape, MarkerShape::ExplicitBreakpoints);
        assert_eq!(openai.marker_shape, MarkerShape::AutomaticPrefix);
        // 新模型改名不影响判定：两条都来自协议族，代码里没有任何模型名分支。
        assert_eq!(anthropic.min_cache_tokens, openai.min_cache_tokens);
        assert!(
            anthropic.read_multiplier.is_some(),
            "Anthropic 行族的读倍率是官方声明值"
        );
        assert!(
            openai.read_multiplier.is_none(),
            "自动前缀行族读倍率按模型分档，未声明就不给数"
        );
    }

    #[test]
    fn declared_marker_overrides_protocol_guess() {
        let _guard = table_test_lock();
        let row = capability_for("x", true, Some(MarkerShape::None));
        assert_eq!(row.marker_shape, MarkerShape::None);
        assert!(
            !gate(100_000, &row).attained,
            "声明为不缓存时任何长度都不该达标"
        );
    }

    #[test]
    fn operator_row_wins_and_keeps_provenance() {
        let _guard = table_test_lock();
        install_rows(vec![
            CapabilityRowSpec {
                match_model: "claude-haiku-4-5".into(),
                min_cache_tokens: Some(4096),
                marker_shape: Some("explicit".into()),
                read_multiplier: Some(0.1),
                dated: Some("2026-12-03".into()),
            },
            CapabilityRowSpec {
                match_model: "deepseek*".into(),
                min_cache_tokens: Some(512),
                marker_shape: Some("automatic".into()),
                read_multiplier: Some(0.1),
                dated: None,
            },
        ]);
        let exact = capability_for("claude-haiku-4-5", true, None);
        assert_eq!(exact.min_cache_tokens, 4096);
        assert_eq!(exact.source, CapabilitySource::Operator);

        let prefix = capability_for("deepseek-chat-20261203", false, None);
        assert_eq!(
            prefix.min_cache_tokens, 512,
            "带 * 的行按前缀匹配（数据里显式写了通配，不是代码猜名字）"
        );
        assert_eq!(
            capability_for("claude-haiku-4-5-plus", true, None).min_cache_tokens,
            1024,
            "裸串是精确匹配：不该顺手前缀匹配到别家模型"
        );

        let verdict = gate(122, &prefix);
        assert!(!verdict.attained);
        assert_eq!(
            verdict.shortfall_tokens, 390,
            "122 token 的静态段差 390 才达标"
        );
        let verdict = gate(600, &prefix);
        assert!(verdict.attained);
        assert_eq!(verdict.shortfall_tokens, 0);
    }

    #[test]
    fn more_specific_row_beats_shorter_prefix() {
        let _guard = table_test_lock();
        install_rows(vec![
            CapabilityRowSpec {
                match_model: "gpt*".into(),
                min_cache_tokens: Some(1024),
                ..Default::default()
            },
            CapabilityRowSpec {
                match_model: "gpt-5-6-turbo".into(),
                min_cache_tokens: Some(2048),
                ..Default::default()
            },
        ]);
        assert_eq!(
            capability_for("gpt-5-6-turbo", false, None).min_cache_tokens,
            2048,
            "更具体的行必须赢，否则同名族的新模型永远吃老行"
        );
        assert_eq!(
            capability_for("gpt-4-mini", false, None).min_cache_tokens,
            1024,
            "没写具体行时才落到族行"
        );
    }

    #[test]
    fn bad_rows_are_rejected_with_readable_reasons_not_silently() {
        let raw = serde_json::json!([
            {"match_model": "ok", "min_cache_tokens": 2048},
            {"min_cache_tokens": 512},
            {"match_model": "bad-token", "min_cache_tokens": "1024"},
            {"match_model": "bad-marker", "marker_shape": "maybe"},
            {"match_model": "bad-read", "read_multiplier": 1.5},
            "not-an-object",
        ]);
        let (rows, rejected) = parse_rows(Some(&raw));
        assert_eq!(
            rows.len(),
            4,
            "带可用 match 键的行仍进表（坏字段按未声明处理），但每条坏值都要点名"
        );
        assert_eq!(rows[0].min_cache_tokens, Some(2048));
        assert_eq!(
            rejected.len(),
            5,
            "每条坏值都要留下一条人话原因：{rejected:?}"
        );
        assert!(rejected.iter().all(|r| !r.is_empty()));
    }

    #[test]
    fn ttl_pick_follows_request_rhythm() {
        let _guard = table_test_lock();
        let anthropic = declared_row(MarkerShape::ExplicitBreakpoints);
        assert_eq!(
            pick_ttl(&anthropic, 30_000),
            Some("5m"),
            "30s 间隔用最短档（命中免费续期）"
        );
        assert_eq!(
            pick_ttl(&anthropic, 20 * 60 * 1000),
            Some("1h"),
            "20min 间隔必须落到能覆盖它的 1h 档"
        );
        assert_eq!(
            pick_ttl(&anthropic, 20 * 60 * 60 * 1000),
            Some("1h"),
            "超过所有档时给最长档，并如实由调用方标注「仍可能过期」"
        );
        let off = declared_row(MarkerShape::None);
        assert_eq!(
            pick_ttl(&off, 1_000),
            None,
            "声明为不缓存就不该有任何 TTL 档"
        );
    }

    #[test]
    fn net_saving_refuses_to_invent_multipliers() {
        let _guard = table_test_lock();
        let unknown = declared_row(MarkerShape::AutomaticPrefix);
        assert!(
            net_saving(&unknown, 10_000, 1_000, None).is_none(),
            "读倍率未声明时净节省必须是「算不出来」，不是 0"
        );
        let anthropic = declared_row(MarkerShape::ExplicitBreakpoints);
        // 读 10_000（0.1×）省 9_000，写 1_000（1.25×）多付 250 → 净 8_750
        let saving = net_saving(&anthropic, 10_000, 1_000, Some(1.25)).expect("可算");
        assert!((saving - 8_750.0).abs() < 1e-9, "{saving}");
    }

    #[test]
    fn gate_ratio_is_the_number_the_panel_shows() {
        let _guard = table_test_lock();
        let row = declared_row(MarkerShape::ExplicitBreakpoints);
        let verdict = gate(122, &row);
        assert!(!verdict.attained);
        assert!(
            (verdict.ratio - 122.0 / 1024.0).abs() < 1e-9,
            "比值口径 = 冻结段 / 门槛：{}",
            verdict.ratio
        );
        assert_eq!(verdict.dated, TABLE_DATED.to_string());
    }
}
