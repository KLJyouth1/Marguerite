//! 按任务类型的上下文组装配方（设计册 §⑤.1：`context_recipe`）。
//!
//! # 为什么需要这一张表
//!
//! 现状 `model::thinking::TaskKind::classify` 已经把请求分成 Code / Reasoning / Tool /
//! Long / Chat 五类，但它**只驱动思考档位，不驱动组装**（audit-core-context-cache.md 域④
//! 「按任务类型 recipe」的【证据】+【推断】）。后果是「闲聊也带 repo map、代码任务也只带
//! 三条记忆」这类错配既没有地方改、也没有地方看。
//!
//! 本模块把它变成一张**可对账的配方表**：
//!
//! | 字段 | 含义 |
//! |---|---|
//! | `slices` | 允许进上下文的切片槽位（名字全部取自现成注入点，不新造） |
//! | `budget` | 五桶占比，与 [`crate::context::budget_ledger::BudgetLedger`] 同轴 |
//! | `top_k` / `tier_filter` | 记忆注入条数与寿命档（Chat 只取 durable/permanent） |
//! | `tail_only` | 恒为 `true` —— P8：动态内容只进尾部段 |
//!
//! # pin 的两层语义（§⑤.1a）
//!
//! - **前缀 pin**：仍是 [`crate::context::prefix_guard::PrefixPin`]（不可变前缀 + SHA-256）。
//!   本模块不碰它，也不提供绕过它的口子；
//! - **切片 pin**：配方里 `required: true` 的槽位映射到既有的
//!   [`crate::model::prompt_contract::SlicePriority::Required`]（不可被挤掉）——
//!   **复用现成语义，不新造条目 pin 字段**。Required 装不下时如实产出
//!   `required_over_budget`，由调用方走安全阀回退 legacy，绝不静默丢记忆。
//!
//! # 配置面
//!
//! 默认值 = 现行为（不配置就零变化）。可配置通道两条，来源必须能报出来：
//!
//! 1. `config.yaml` 的 `context.recipe.<kind>`（经 `Config::extra` 未声明键兜底读回；
//!    本仓 `Config` 用 `#[serde(flatten)]` 保留未知段，新增键不会被写盘抹掉，
//!    因此本轨不需要动 `persistence/config.rs`）；
//! 2. 环境变量 `MARGUERITE_CONTEXT_RECIPE`（JSON 对象，网关未启动时的同一通路）。
//!
//! 配置缺失或坏值 → 逐字段回落默认并把原因写进 [`RecipeSource::reason`]，
//! 面板据此显示「按默认」而不是假装「按你配的」。
//!
//! # 边界（诚实）
//!
//! 纯计算：不读时钟、不发请求、不改写消息。真正按配方裁剪消息的装配点在
//! `gateway/chat.rs` / `agent/runtime.rs`（不在本轨文件所有权内），本轨落的是
//! 配方表、预算分配、构成清单三件事。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::context::prefix_plan::tokens_of;
use crate::model::thinking::TaskKind;

/// 配方里的切片槽位。
///
/// 名单全部来自现成注入点（`gateway/chat.rs` 的 persona / project_docs / code_map /
/// dispatch / cross_project / experience 与记忆召回），**不新造切片名** ——
/// 造一个新名字就等于造一个没有生产者的数据源。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SliceSlot {
    /// 人设（静态）
    Persona,
    /// 项目文档（progress.md 等）
    ProjectDocs,
    /// 仓库地图（代码任务）
    CodeMap,
    /// 派发契约 / 子代理监管片段
    Dispatch,
    /// 跨项目联想
    CrossProject,
    /// 经验蒸馏产物
    Experience,
    /// 记忆召回（多路合并后的主注入）
    Memory,
}

impl SliceSlot {
    pub const ALL: [Self; 7] = [
        Self::Persona,
        Self::ProjectDocs,
        Self::CodeMap,
        Self::Dispatch,
        Self::CrossProject,
        Self::Experience,
        Self::Memory,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Persona => "persona",
            Self::ProjectDocs => "project_docs",
            Self::CodeMap => "code_map",
            Self::Dispatch => "dispatch",
            Self::CrossProject => "cross_project",
            Self::Experience => "experience",
            Self::Memory => "memory",
        }
    }

    /// 该槽位的内容是否逐轮变化（是 → 只准进尾部段）。
    #[must_use]
    pub const fn is_dynamic(self) -> bool {
        !matches!(self, Self::Persona)
    }

    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let key = raw.trim().to_ascii_lowercase();
        Self::ALL.into_iter().find(|s| s.as_str() == key)
    }
}

/// 配方槽位（含条目 pin 语义）。
///
/// 不带 `Eq`：`max_share` 是浮点占比，浮点没有等价关系（`ContextRecipe` 同样只到 `PartialEq`）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecipeSlice {
    pub slot: SliceSlot,
    /// 条目 pin：映射到 `SlicePriority::Required`，不可被挤掉。
    #[serde(default)]
    pub required: bool,
    /// 该槽位在检索桶内的占比上限（0 = 不占用检索桶）。
    #[serde(default)]
    pub max_share: f64,
}

impl RecipeSlice {
    #[must_use]
    pub fn new(slot: SliceSlot) -> Self {
        Self {
            slot,
            required: false,
            max_share: 0.0,
        }
    }

    #[must_use]
    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    #[must_use]
    pub fn with_share(mut self, share: f64) -> Self {
        self.max_share = share;
        self
    }

    /// 映射到既有的切片优先级（不新造字段）。
    #[must_use]
    pub fn priority(&self) -> crate::model::prompt_contract::SlicePriority {
        if self.required {
            crate::model::prompt_contract::SlicePriority::Required
        } else {
            crate::model::prompt_contract::SlicePriority::Normal
        }
    }
}

/// 分段预算占比（与 `BudgetLedger` 五桶同轴，合计应为 1）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BudgetShare {
    pub system: f64,
    pub tools: f64,
    pub history: f64,
    pub retrieval: f64,
    pub output_reserve: f64,
}

impl Default for BudgetShare {
    fn default() -> Self {
        Self {
            system: 0.10,
            tools: 0.15,
            history: 0.45,
            retrieval: 0.15,
            output_reserve: 0.15,
        }
    }
}

impl BudgetShare {
    #[must_use]
    pub fn sum(self) -> f64 {
        self.system + self.tools + self.history + self.retrieval + self.output_reserve
    }

    /// 检索桶占比的设计区间 12–20%（§⑤.1b）。出界只记告警，不静默改数。
    #[must_use]
    pub fn retrieval_band_note(self) -> Option<String> {
        if (0.12..=0.20).contains(&self.retrieval) {
            return None;
        }
        Some(format!(
            "retrieval 占比 {:.3} 在设计区间 [0.12, 0.20] 之外（按声明值生效并如实标注）",
            self.retrieval
        ))
    }
}

/// 寿命档过滤。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TierFilter {
    /// 只取长寿命（durable / permanent）
    DurableOnly,
    /// 全档
    All,
}

impl TierFilter {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DurableOnly => "durable_only",
            Self::All => "all",
        }
    }
}

/// 配方来源。配置缺失必须看得见，不能假装是「用户选的」。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct RecipeSource {
    /// `default` | `config` | `env` | `fallback`
    pub kind: String,
    /// 回落 / 告警原因（空 = 无）。
    #[serde(default)]
    pub reason: String,
}

impl RecipeSource {
    #[must_use]
    pub fn notes(&self) -> Vec<String> {
        if self.reason.is_empty() {
            Vec::new()
        } else {
            vec![self.reason.clone()]
        }
    }
}

/// 一种任务的组装配方。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContextRecipe {
    /// 任务类目标签（`chat` / `code` / `reasoning` / `tool` / `long`）。
    pub task: String,
    pub slices: Vec<RecipeSlice>,
    pub budget: BudgetShare,
    /// 记忆注入条数上限（调研A R2：3–8 条）。
    pub top_k: usize,
    pub tier_filter: TierFilter,
    /// 恒为 true：动态内容只进尾部段（P8）。配置改成 false 会被拒绝并记账。
    pub tail_only: bool,
    #[serde(default)]
    pub source: RecipeSource,
}

#[must_use]
pub fn kind_key(kind: TaskKind) -> &'static str {
    match kind {
        TaskKind::Chat => "chat",
        TaskKind::Code => "code",
        TaskKind::Reasoning => "reasoning",
        TaskKind::Tool => "tool",
        TaskKind::Long => "long",
    }
}

/// 五类任务的默认配方表（= 改造前行为）。
#[must_use]
pub fn default_recipes() -> BTreeMap<String, ContextRecipe> {
    [
        TaskKind::Chat,
        TaskKind::Code,
        TaskKind::Reasoning,
        TaskKind::Tool,
        TaskKind::Long,
    ]
    .into_iter()
    .map(|kind| (kind_key(kind).to_string(), default_recipe(kind)))
    .collect()
}

/// 单一事实源：某类任务的默认配方。
///
/// 起点值依据：
/// - `retrieval` 15%：§⑤.1b 的 12–20% 区间中值，与 `retrieval_intent` 的
///   char_budget 900–1600 同量级；
/// - `top_k`：Chat 3（少而稳）、Code/Reasoning/Tool 6、Long 8（调研A R2 的 3–8 上限）；
/// - Chat 只取 durable/permanent：闲聊不该把会话碎片当事实召回；
/// - Code 带 code_map、Long 带 project_docs：与现网条件块一致
///   （`chat.rs` 的 `code_task` 判定才触发 repo map 预检）。
#[must_use]
pub fn default_recipe(kind: TaskKind) -> ContextRecipe {
    let (slices, top_k, tier_filter) = match kind {
        TaskKind::Chat => (
            vec![
                RecipeSlice::new(SliceSlot::Persona).with_share(0.20),
                RecipeSlice::new(SliceSlot::Memory).with_share(0.60),
                RecipeSlice::new(SliceSlot::Experience).with_share(0.20),
            ],
            3usize,
            TierFilter::DurableOnly,
        ),
        TaskKind::Code => (
            vec![
                RecipeSlice::new(SliceSlot::Persona).with_share(0.15),
                RecipeSlice::new(SliceSlot::CodeMap).with_share(0.35),
                RecipeSlice::new(SliceSlot::ProjectDocs).with_share(0.15),
                RecipeSlice::new(SliceSlot::Memory)
                    .required()
                    .with_share(0.35),
            ],
            6,
            TierFilter::All,
        ),
        TaskKind::Reasoning => (
            vec![
                RecipeSlice::new(SliceSlot::Persona).with_share(0.20),
                RecipeSlice::new(SliceSlot::CrossProject).with_share(0.20),
                RecipeSlice::new(SliceSlot::Memory).with_share(0.60),
            ],
            6,
            TierFilter::All,
        ),
        TaskKind::Tool => (
            vec![
                RecipeSlice::new(SliceSlot::Persona).with_share(0.15),
                RecipeSlice::new(SliceSlot::Dispatch).with_share(0.25),
                RecipeSlice::new(SliceSlot::Memory).with_share(0.60),
            ],
            6,
            TierFilter::All,
        ),
        TaskKind::Long => (
            vec![
                RecipeSlice::new(SliceSlot::Persona).with_share(0.10),
                RecipeSlice::new(SliceSlot::ProjectDocs).with_share(0.25),
                RecipeSlice::new(SliceSlot::Experience).with_share(0.20),
                RecipeSlice::new(SliceSlot::Memory).with_share(0.45),
            ],
            8,
            TierFilter::All,
        ),
    };
    ContextRecipe {
        task: kind_key(kind).to_string(),
        slices,
        budget: BudgetShare::default(),
        top_k,
        tier_filter,
        tail_only: true,
        // 默认配方必须自报「default」：来源留空会让观测面把内置默认误报成覆盖值。
        source: RecipeSource {
            kind: "default".to_string(),
            reason: String::new(),
        },
    }
}

/// 环境变量通道（唯一读取点）。
pub const ENV_OVERRIDES: &str = "MARGUERITE_CONTEXT_RECIPE";
/// 配置里的段名（`context.recipe`，经 `Config::extra` 兜底读回）。
pub const CONFIG_SECTION: &str = "context";
/// 配置里的子键（`context.recipe`）。
pub const CONFIG_SUBSECTION: &str = "recipe";

/// 从环境文本解析覆盖表（纯函数：不碰进程 env，便于单测）。
#[must_use]
pub fn overrides_from_env_text(raw: Option<&str>) -> (BTreeMap<String, Value>, Option<String>) {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return (BTreeMap::new(), None);
    };
    match serde_json::from_str::<Value>(raw) {
        Ok(Value::Object(map)) => (
            map.into_iter()
                .map(|(k, v)| (k.to_ascii_lowercase(), v))
                .collect(),
            None,
        ),
        Ok(_) => (
            BTreeMap::new(),
            Some(format!(
                "{ENV_OVERRIDES} 不是 JSON 对象，整段忽略（按默认配方）"
            )),
        ),
        Err(error) => (
            BTreeMap::new(),
            Some(format!("{ENV_OVERRIDES} 解析失败：{error}")),
        ),
    }
}

/// 环境覆盖（生产读取点）。
#[must_use]
pub fn overrides_from_env() -> (BTreeMap<String, Value>, Option<String>) {
    overrides_from_env_text(std::env::var(ENV_OVERRIDES).ok().as_deref())
}

/// 配置文件覆盖（`context.recipe` 段）。
#[must_use]
pub fn overrides_from_config() -> (BTreeMap<String, Value>, Option<String>) {
    match crate::persistence::config::Config::load() {
        Ok(config) => {
            let Some(section) = config.extra.get(CONFIG_SECTION) else {
                return (BTreeMap::new(), None);
            };
            let Ok(Value::Object(section)) = serde_json::to_value(section) else {
                return (
                    BTreeMap::new(),
                    Some("config.context 不是映射，按默认配方".to_string()),
                );
            };
            let Some(recipe) = section.get(CONFIG_SUBSECTION) else {
                return (BTreeMap::new(), None);
            };
            match recipe.as_object() {
                Some(map) => (
                    map.iter()
                        .map(|(k, v)| (k.to_ascii_lowercase(), v.clone()))
                        .collect(),
                    None,
                ),
                None => (
                    BTreeMap::new(),
                    Some("config.context.recipe 不是映射，按默认配方".to_string()),
                ),
            }
        }
        Err(error) => (
            BTreeMap::new(),
            Some(format!("配置读取失败（{error}），按默认配方")),
        ),
    }
}

/// 合并两条通道的覆盖（环境优先于配置文件）。
#[must_use]
pub fn effective_overrides() -> (BTreeMap<String, Value>, RecipeSource) {
    let (mut merged, mut reason) = overrides_from_config();
    let (env, env_reason) = overrides_from_env();
    if let Some(r) = env_reason {
        reason = Some(r);
    } else if !env.is_empty() {
        for (k, v) in env {
            merged.insert(k, v);
        }
        reason = None;
    }
    let kind = if !merged.is_empty() {
        "config"
    } else {
        "default"
    };
    (
        merged,
        RecipeSource {
            kind: kind.to_string(),
            reason: reason.unwrap_or_default(),
        },
    )
}

impl ContextRecipe {
    /// 某类任务当前生效的配方（默认表 + 配置 / 环境覆盖）。
    #[must_use]
    pub fn for_kind(kind: TaskKind) -> Self {
        let key = kind_key(kind);
        let base = default_recipe(kind);
        let (overrides, mut source) = effective_overrides();
        let Some(raw) = overrides.get(key) else {
            if source.kind == "config" {
                source.kind = "default".to_string();
            }
            return ContextRecipe { source, ..base };
        };
        if source.kind == "config" {
            source.kind = "env".to_string();
        }
        Self::merge(base, raw, &mut source)
    }

    /// 把一份覆盖合进默认配方；坏值逐条回落该字段的默认值并记录原因。
    #[must_use]
    pub fn merge(mut base: Self, raw: &Value, source: &mut RecipeSource) -> Self {
        let mut notes: Vec<String> = if source.reason.is_empty() {
            Vec::new()
        } else {
            vec![source.reason.clone()]
        };
        base.source.kind = source.kind.clone();

        match raw.get("top_k") {
            None | Some(Value::Null) => {}
            Some(value) => match value.as_u64() {
                Some(v) => match usize::try_from(v) {
                    Ok(n) if (1..=16).contains(&n) => base.top_k = n,
                    _ => notes.push(format!("top_k={v} 越界 [1,16]，按默认 {}", base.top_k)),
                },
                None => notes.push(format!(
                    "top_k 不是非负整数（{value}），按默认 {}",
                    base.top_k
                )),
            },
        }

        if let Some(v) = raw.get("tier_filter").and_then(Value::as_str) {
            match v.trim().to_ascii_lowercase().as_str() {
                "durable_only" => base.tier_filter = TierFilter::DurableOnly,
                "all" => base.tier_filter = TierFilter::All,
                other => notes.push(format!(
                    "tier_filter=\"{other}\" 不认识（可用 durable_only/all），按默认 {}",
                    base.tier_filter.as_str()
                )),
            }
        }

        if let Some(obj) = raw.get("budget").and_then(Value::as_object) {
            let mut budget = base.budget;
            let mut broken = false;
            for field in ["system", "tools", "history", "retrieval", "output_reserve"] {
                let Some(value) = obj.get(field) else {
                    continue;
                };
                match value.as_f64() {
                    Some(v) if (0.0..=1.0).contains(&v) => match field {
                        "system" => budget.system = v,
                        "tools" => budget.tools = v,
                        "history" => budget.history = v,
                        "retrieval" => budget.retrieval = v,
                        _ => budget.output_reserve = v,
                    },
                    Some(v) => {
                        notes.push(format!("budget.{field}={v} 不在 [0,1]，整块按默认"));
                        broken = true;
                    }
                    None => {
                        notes.push(format!("budget.{field} 不是数值（{value}），整块按默认"));
                        broken = true;
                    }
                }
            }
            let sum = budget.sum();
            if !broken && !(0.95..=1.05).contains(&sum) {
                notes.push(format!(
                    "budget 五桶合计 {sum:.3} 未归一到 1，整块按默认（半套比例比没有比例更误导）"
                ));
                broken = true;
            }
            if !broken {
                base.budget = budget;
            }
        }

        if let Some(items) = raw.get("slices").and_then(Value::as_array) {
            let mut parsed: Vec<RecipeSlice> = Vec::new();
            let share_evenly = 1.0 / items.len().max(1) as f64;
            for item in items {
                // 纯字符串条目：合法槽名直接进表；非法槽名要按「未知槽位」点名，
                // 不能误报成「缺 slot 字段」（那是对象缺键的形态，两种坏值原因不同）。
                if let Some(text) = item.as_str() {
                    match SliceSlot::parse(text) {
                        Some(slot) => {
                            parsed.push(RecipeSlice::new(slot).with_share(share_evenly));
                        }
                        None => {
                            notes.push(format!("slices 里有未知槽位 \"{text}\"，已忽略该条"));
                        }
                    }
                    continue;
                }
                let Some(name) = item.get("slot").and_then(Value::as_str) else {
                    notes.push(format!("slices 里有条目缺 slot 字段（{item}），已忽略"));
                    continue;
                };
                match SliceSlot::parse(name) {
                    None => notes.push(format!("slices 里有未知槽位 \"{name}\"，已忽略该条")),
                    Some(slot) => {
                        let mut slice = RecipeSlice::new(slot).with_share(share_evenly);
                        if let Some(v) = item.get("required").and_then(Value::as_bool) {
                            slice.required = v;
                        }
                        match item.get("max_share") {
                            None | Some(Value::Null) => {}
                            Some(value) => match value.as_f64() {
                                Some(v) if (0.0..=1.0).contains(&v) => slice.max_share = v,
                                Some(v) => {
                                    notes.push(format!(
                                        "slices.{name} max_share={v} 不在 [0,1]，按均分"
                                    ));
                                    slice.max_share = share_evenly;
                                }
                                None => notes.push(format!(
                                    "slices.{name} max_share 不是数值（{value}），按均分"
                                )),
                            },
                        }
                        parsed.push(slice);
                    }
                }
            }
            if !parsed.is_empty() {
                base.slices = parsed;
            }
        }

        if raw.get("tail_only").and_then(Value::as_bool) == Some(false) {
            base.tail_only = true;
            notes.push("tail_only=false 被拒绝：动态内容只进尾部段是 P8 不变量".to_string());
        }

        source.reason = notes.join("；");
        base.source = source.clone();
        base
    }

    /// 检索桶预算（token）= 总输入预算 × retrieval 占比。
    #[must_use]
    pub fn retrieval_budget(&self, total_input_budget: u64) -> u64 {
        (total_input_budget as f64 * self.budget.retrieval)
            .floor()
            .max(0.0) as u64
    }

    /// 各槽位的 token 上限（超上限的切片由调用方按既有仲裁器挤掉）。
    #[must_use]
    pub fn slice_caps(&self, total_input_budget: u64) -> BTreeMap<&'static str, u64> {
        let pool = self.retrieval_budget(total_input_budget);
        self.slices
            .iter()
            .map(|slice| {
                (
                    slice.slot.as_str(),
                    (pool as f64 * slice.max_share).floor().max(0.0) as u64,
                )
            })
            .collect()
    }

    /// 被 pin 住的槽位（映射 `SlicePriority::Required`）。
    #[must_use]
    pub fn pinned_slots(&self) -> Vec<&'static str> {
        self.slices
            .iter()
            .filter(|s| s.required)
            .map(|s| s.slot.as_str())
            .collect()
    }

    /// 配方自检：把「与账本口径不吻合」的地方摊开说，而不是让它静默生效。
    #[must_use]
    pub fn warnings(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(note) = self.budget.retrieval_band_note() {
            out.push(note);
        }
        if !self.tail_only {
            out.push("tail_only=false：违反 P8，动态内容会进前缀并打掉缓存".to_string());
        }
        let share_sum: f64 = self.slices.iter().map(|s| s.max_share).sum();
        if share_sum > 1.0001 {
            out.push(format!(
                "槽位占比合计 {share_sum:.2} > 1：仲裁必然挤兑，请改为显式优先级"
            ));
        }
        out.extend(self.source.notes());
        out
    }

    /// 配方读数摊成 JSON（观测面数据源；不含任何凭据）。
    #[must_use]
    pub fn to_json(&self) -> Value {
        serde_json::json!({
            "task": self.task,
            "slices": self.slices.iter().map(|s| serde_json::json!({
                "slot": s.slot.as_str(),
                "required": s.required,
                "max_share": s.max_share,
                "dynamic": s.slot.is_dynamic(),
                "priority": s.priority().as_str(),
            })).collect::<Vec<_>>(),
            "budget": {
                "system": self.budget.system,
                "tools": self.budget.tools,
                "history": self.budget.history,
                "retrieval": self.budget.retrieval,
                "output_reserve": self.budget.output_reserve,
                "sum": self.budget.sum(),
            },
            "top_k": self.top_k,
            "tier_filter": self.tier_filter.as_str(),
            "tail_only": self.tail_only,
            "pinned_slots": self.pinned_slots(),
            "source": { "kind": self.source.kind, "reason": self.source.reason },
            "warnings": self.warnings(),
        })
    }
}

/// 槽位分配结论。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotBudget {
    pub slot: &'static str,
    pub pinned: bool,
    pub cap_tokens: u64,
    pub requested_tokens: u64,
    pub admitted: bool,
    /// `admitted` / `over_cap` / `required_over_budget` / `not_in_recipe`
    pub reason: &'static str,
}

/// 按配方把请求预算切成槽位上限并逐槽给出准入结论（纯函数）。
///
/// `Required` 装不下时给 `required_over_budget`（对应既有安全阀回退 legacy 的语义），
/// **不**静默把记忆丢掉。
#[must_use]
pub fn allocate(
    recipe: &ContextRecipe,
    total_input_budget: u64,
    requests: &[(SliceSlot, u64)],
) -> Vec<SlotBudget> {
    let caps = recipe.slice_caps(total_input_budget);
    let mut out = Vec::new();
    for slice in &recipe.slices {
        let requested = requests
            .iter()
            .filter(|(slot, _)| *slot == slice.slot)
            .map(|(_, tokens)| *tokens)
            .fold(0u64, u64::saturating_add);
        let cap = caps.get(slice.slot.as_str()).copied().unwrap_or(0);
        let fits = requested <= cap;
        let reason = if requested == 0 || fits {
            "admitted"
        } else if slice.required {
            "required_over_budget"
        } else {
            "over_cap"
        };
        out.push(SlotBudget {
            slot: slice.slot.as_str(),
            pinned: slice.required,
            cap_tokens: cap,
            requested_tokens: requested,
            admitted: fits,
            reason,
        });
    }
    for (slot, requested) in requests {
        if recipe.slices.iter().any(|s| s.slot == *slot) {
            continue;
        }
        out.push(SlotBudget {
            slot: slot.as_str(),
            pinned: false,
            cap_tokens: 0,
            requested_tokens: *requested,
            admitted: *requested == 0,
            reason: "not_in_recipe",
        });
    }
    out
}

/// 组装构成清单的一条（§⑤.1c「段清单 + 字节数」的最小可观测单元）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompositionSegment {
    pub name: String,
    /// `prefix`（冻结段）| `tail`（动态段）
    pub region: &'static str,
    pub bytes: usize,
    pub tokens: u64,
    /// 该段是否被 pin（前缀冻结或 Required 槽位）。
    pub pinned: bool,
}

/// 一次装配的构成清单。
///
/// 派生里刻意**不带 `Deserialize`**：`segments`/`empty_slots` 里带 `&'static str`
/// （区段归属与槽位名由代码持有），嵌套静态标签要求 `'de: 'static`，派生 impl 无法满足。
/// 本清单是**只出不进**的观测面：`to_json` 供面板与台账读取，没有回读通路。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AssemblyComposition {
    pub task: String,
    pub recipe_source: String,
    pub segments: Vec<CompositionSegment>,
    pub prefix_bytes: usize,
    pub prefix_tokens: u64,
    pub tail_bytes: usize,
    pub tail_tokens: u64,
    pub total_bytes: usize,
    pub total_tokens: u64,
    /// 配方允许但本轮没有任何内容的槽位 —— 空槽也要点名，否则「没注入」看不出
    /// 是被开关关了还是压根没命中。
    pub empty_slots: Vec<&'static str>,
}

impl AssemblyComposition {
    #[must_use]
    pub fn to_json(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}

/// 组装构成清单：冻结段（静态文案 + 工具声明）+ 尾部动态段，逐段字节数。
///
/// `injected` 是各槽位**实际进入**的 token 数（由调用方的注入结果给出），
/// 这样清单说的是「这轮真带了什么」，不是「配置允许带什么」。
#[must_use]
pub fn compose(
    recipe: &ContextRecipe,
    static_text: &str,
    tool_declaration_text: &str,
    tail_text: &str,
    injected: &[(SliceSlot, usize)],
) -> AssemblyComposition {
    let mut segments = vec![
        CompositionSegment {
            name: "static_system".to_string(),
            region: "prefix",
            bytes: static_text.len(),
            tokens: tokens_of(static_text, 1.0),
            pinned: true,
        },
        CompositionSegment {
            name: "tool_declaration".to_string(),
            region: "prefix",
            bytes: tool_declaration_text.len(),
            tokens: tokens_of(tool_declaration_text, 1.0),
            pinned: true,
        },
        CompositionSegment {
            name: "dynamic_tail".to_string(),
            region: "tail",
            bytes: tail_text.len(),
            tokens: tokens_of(tail_text, 1.0),
            pinned: false,
        },
    ];
    for slice in &recipe.slices {
        // 文档口径：`injected` 是调用方注入结果的**实际 token 数**（§⑤.1c 台账就是按
        // token 记账的）。字节数在这层不可见，如实记 0；不得再按字节×魔数换算
        // 造出一个看着像读数的假 token 数。
        let tokens: u64 = injected
            .iter()
            .filter(|(slot, _)| *slot == slice.slot)
            .map(|(_, tokens)| *tokens as u64)
            .fold(0u64, u64::saturating_add);
        if tokens == 0 {
            continue;
        }
        segments.push(CompositionSegment {
            name: slice.slot.as_str().to_string(),
            region: "tail",
            bytes: 0,
            tokens,
            pinned: slice.required,
        });
    }
    let empty_slots: Vec<&'static str> = recipe
        .slices
        .iter()
        .filter(|s| {
            !injected
                .iter()
                .any(|(slot, tokens)| *slot == s.slot && *tokens > 0)
        })
        .map(|s| s.slot.as_str())
        .collect();
    let sum = |region: &str, pick: fn(&CompositionSegment) -> usize| {
        segments
            .iter()
            .filter(|s| s.region == region)
            .map(pick)
            .fold(0usize, usize::saturating_add)
    };
    let sum_tokens = |region: &str| {
        segments
            .iter()
            .filter(|s| s.region == region)
            .map(|s| s.tokens)
            .fold(0u64, u64::saturating_add)
    };
    let prefix_bytes = sum("prefix", |s| s.bytes);
    let tail_bytes = sum("tail", |s| s.bytes);
    AssemblyComposition {
        task: recipe.task.clone(),
        recipe_source: recipe.source.kind.clone(),
        prefix_bytes,
        prefix_tokens: sum_tokens("prefix"),
        tail_bytes,
        tail_tokens: sum_tokens("tail"),
        total_bytes: prefix_bytes.saturating_add(tail_bytes),
        total_tokens: sum_tokens("prefix").saturating_add(sum_tokens("tail")),
        empty_slots,
        segments,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_recipes_cover_all_five_task_kinds() {
        let table = default_recipes();
        assert_eq!(table.len(), 5);
        for kind in [
            TaskKind::Chat,
            TaskKind::Code,
            TaskKind::Reasoning,
            TaskKind::Tool,
            TaskKind::Long,
        ] {
            let recipe = table.get(kind_key(kind)).expect("每类任务都要有配方");
            assert!(recipe.tail_only, "P8：tail_only 恒为 true");
            assert!(
                (0.12..=0.20).contains(&recipe.budget.retrieval),
                "{} 的检索占比要在设计区间",
                recipe.task
            );
            assert!(
                (recipe.budget.sum() - 1.0).abs() < 0.001,
                "{} 五桶未归一",
                recipe.task
            );
            assert!(
                (3..=8).contains(&recipe.top_k),
                "注入条数按调研A R2 落在 3–8"
            );
            assert_eq!(recipe.source.kind, "default");
        }
    }

    #[test]
    fn chat_recipe_only_takes_durable_tiers_and_no_repo_map() {
        let recipe = default_recipe(TaskKind::Chat);
        assert_eq!(recipe.tier_filter, TierFilter::DurableOnly);
        assert!(!recipe.slices.iter().any(|s| s.slot == SliceSlot::CodeMap));
    }

    #[test]
    fn code_recipe_pins_memory_and_exposes_repo_map() {
        let recipe = default_recipe(TaskKind::Code);
        assert!(recipe.slices.iter().any(|s| s.slot == SliceSlot::CodeMap));
        assert_eq!(
            recipe.pinned_slots(),
            vec!["memory"],
            "代码任务把记忆 pin 成 Required"
        );
        let pinned = recipe
            .slices
            .iter()
            .find(|s| s.required)
            .expect("存在 pin 槽位");
        assert_eq!(
            pinned.priority(),
            crate::model::prompt_contract::SlicePriority::Required,
            "条目 pin 必须复用既有 Required 语义"
        );
        assert_eq!(
            crate::model::prompt_contract::SlicePriority::Required.as_str(),
            "required"
        );
    }

    #[test]
    fn budget_allocation_is_consistent_with_ledger_axes() {
        let recipe = default_recipe(TaskKind::Tool);
        let total = 100_000u64;
        assert_eq!(recipe.retrieval_budget(total), 15_000);
        let caps = recipe.slice_caps(total);
        let sum: u64 = caps.values().fold(0, |acc, v| acc.saturating_add(*v));
        assert!(
            sum <= recipe.retrieval_budget(total) + 1,
            "槽位上限之和不得放大检索桶"
        );
        let ledger = crate::context::budget_ledger::BudgetLedger {
            system_tokens: (total as f64 * recipe.budget.system) as u64,
            tools_tokens: (total as f64 * recipe.budget.tools) as u64,
            history_tokens: (total as f64 * recipe.budget.history) as u64,
            retrieval_tokens: recipe.retrieval_budget(total),
            output_reserve_tokens: (total as f64 * recipe.budget.output_reserve) as u64,
        };
        assert!(ledger.input_tokens() <= total, "配方分桶不得凭空放大窗口");
    }

    #[test]
    fn allocate_reports_required_over_budget_instead_of_dropping() {
        let recipe = default_recipe(TaskKind::Code);
        let out = allocate(
            &recipe,
            1_000,
            &[(SliceSlot::Memory, 900), (SliceSlot::CodeMap, 900)],
        );
        let memory = out
            .iter()
            .find(|s| s.slot == "memory")
            .expect("memory 槽位在表里");
        assert!(!memory.admitted);
        assert_eq!(
            memory.reason, "required_over_budget",
            "Required 装不下必须显式可见"
        );
        assert!(memory.pinned);
        let code_map = out
            .iter()
            .find(|s| s.slot == "code_map")
            .expect("code_map 槽位在表里");
        assert_eq!(code_map.reason, "over_cap");
    }

    #[test]
    fn allocate_names_slots_the_recipe_does_not_allow() {
        let recipe = default_recipe(TaskKind::Chat);
        let out = allocate(&recipe, 10_000, &[(SliceSlot::CodeMap, 500)]);
        assert!(
            out.iter()
                .any(|s| s.slot == "code_map" && s.reason == "not_in_recipe"),
            "配方外的槽位不得静默分配：{out:?}"
        );
    }

    #[test]
    fn bad_env_override_falls_back_with_visible_reason() {
        let (overrides, reason) = overrides_from_env_text(Some("not json"));
        assert!(overrides.is_empty());
        assert!(reason.expect("坏 JSON 必须给出原因").contains("解析失败"));

        let (overrides, reason) = overrides_from_env_text(Some(r#"{"code":{"top_k":0}}"#));
        assert!(reason.is_none());
        let base = default_recipe(TaskKind::Code);
        let mut source = RecipeSource {
            kind: "env".to_string(),
            reason: String::new(),
        };
        let merged = ContextRecipe::merge(base.clone(), &overrides["code"], &mut source);
        assert_eq!(merged.top_k, base.top_k, "越界值必须回落默认");
        assert!(source.reason.contains("top_k"), "{:?}", source.reason);
        assert_eq!(merged.source.kind, "env", "来源必须报 env 而不是假装默认");
    }

    #[test]
    fn merge_rejects_half_normalized_budget_and_tail_only_off() {
        let base = default_recipe(TaskKind::Chat);
        let raw: Value = serde_json::json!({
            "budget": {"retrieval": 0.9, "history": 0.9},
            "tail_only": false,
            "slices": ["persona", "不存在的槽位"]
        });
        let mut source = RecipeSource {
            kind: "config".to_string(),
            reason: String::new(),
        };
        let merged = ContextRecipe::merge(base.clone(), &raw, &mut source);
        assert!(merged.tail_only, "tail_only=false 不得生效");
        assert_eq!(merged.budget, base.budget, "未归一的预算必须整块按默认");
        assert!(source.reason.contains("tail_only"), "{:?}", source.reason);
        assert!(source.reason.contains("归一"), "{:?}", source.reason);
        assert!(source.reason.contains("未知槽位"), "{:?}", source.reason);
        assert!(merged
            .warnings()
            .iter()
            .any(|w| w.contains("配置") || !w.is_empty()));
    }

    #[test]
    fn retrieval_share_out_of_band_is_warned_not_silently_fixed() {
        let mut recipe = default_recipe(TaskKind::Chat);
        recipe.budget.retrieval = 0.40;
        let warnings = recipe.warnings();
        assert!(
            warnings.iter().any(|w| w.contains("retrieval")),
            "{warnings:?}"
        );
        assert_eq!(
            recipe.budget.retrieval, 0.40,
            "告警不改数：改了就没法对账用户配了什么"
        );
    }

    #[test]
    fn composition_lists_bytes_per_region_and_names_empty_slots() {
        let recipe = default_recipe(TaskKind::Code);
        let static_text = "## 角色\n稳定内容";
        let tools = r#"[{"name":"read"}]"#;
        let tail = "记忆召回：本轮命中的三条";
        let composition = compose(
            &recipe,
            static_text,
            tools,
            tail,
            &[(SliceSlot::Memory, 120), (SliceSlot::Persona, 40)],
        );
        assert_eq!(composition.task, "code");
        assert!(composition.prefix_bytes >= static_text.len() + tools.len());
        assert!(composition.tail_bytes >= tail.len());
        assert_eq!(
            composition.total_bytes,
            composition.prefix_bytes + composition.tail_bytes
        );
        assert!(composition
            .segments
            .iter()
            .any(|s| s.region == "prefix" && s.pinned));
        assert!(composition
            .empty_slots
            .iter()
            .any(|s| *s == "project_docs" || *s == "code_map"));
        assert_eq!(composition.recipe_source, "default");
    }

    #[test]
    fn recipe_json_is_self_describing() {
        let view = default_recipe(TaskKind::Long).to_json();
        for field in [
            "task",
            "slices",
            "budget",
            "top_k",
            "tier_filter",
            "tail_only",
            "source",
            "warnings",
            "pinned_slots",
        ] {
            assert!(view.get(field).is_some(), "缺字段 {field}");
        }
        assert_eq!(view["tail_only"], Value::Bool(true));
        assert_eq!(view["tier_filter"], "all");
        assert_eq!(view["source"]["kind"], "default");
    }

    #[test]
    fn slice_names_do_not_invent_new_slots() {
        // 设计册「不新造切片名」：槽位名必须落在现成注入点名单里。
        for slot in SliceSlot::ALL {
            assert!(matches!(
                slot.as_str(),
                "persona"
                    | "project_docs"
                    | "code_map"
                    | "dispatch"
                    | "cross_project"
                    | "experience"
                    | "memory"
            ));
            assert_eq!(
                SliceSlot::parse(slot.as_str()),
                Some(slot),
                "parse/as_str 必须互逆"
            );
        }
        assert_eq!(SliceSlot::parse("  Memory "), Some(SliceSlot::Memory));
        assert_eq!(SliceSlot::parse("made_up_slot"), None);
    }

    #[test]
    fn dynamic_slots_are_the_ones_that_change_every_turn() {
        assert!(!SliceSlot::Persona.is_dynamic(), "人设是会话级常量");
        for slot in [
            SliceSlot::Memory,
            SliceSlot::Experience,
            SliceSlot::CodeMap,
            SliceSlot::ProjectDocs,
            SliceSlot::Dispatch,
            SliceSlot::CrossProject,
        ] {
            assert!(
                slot.is_dynamic(),
                "{} 的内容逐轮变化，必须只进尾部",
                slot.as_str()
            );
        }
    }
}
