//! M2：五段提示契约（角色 / 约束 / 上下文切片 / 输出契约 / 验收条件）。
//!
//! WIRING_STATE: wired
//!
//! # 解决什么
//!
//! 现有注入链把记忆、人设、项目文档、工具指引等片段各自拼进系统提示，**没有统一的
//! 预算权威**，也没有「哪些字节必须跨轮稳定」的显式契约。本模块把提示装配收成一个
//! 纯函数：
//!
//! 1. **逻辑五段**：Role / Constraints / ContextSlices / OutputContract / Acceptance；
//! 2. **物理两区**：四个静态段构成 **稳定前缀**，动态切片与用户输入只挂在 **尾部**；
//! 3. **切片仲裁器**：检索 / 记忆 / 工具结果 / 文件片段在同一预算池竞争，
//!    高优先级可挤掉低优先级，并输出 `evictions` 记录「谁挤掉了谁」；
//! 4. **可解释记录**：每次装配产出 [`AssemblyReport`]（各段 token 占比、被裁剪项、
//!    预算余量、前缀操作），可直接序列化给前端/诊断页；
//! 5. **前后对照**：`render_legacy()` 按逻辑顺序把切片放在中段（旧行为），
//!    `diff()` 复用 [`prompt_cache_audit`] 给出首个差异段、是否尾部追加、稳定前缀损失量。
//!
//! # 前缀稳定纪律
//!
//! - 稳定前缀只包含**声明式静态内容**（角色、约束、输出契约、验收条件）；
//! - 检索结果 / 记忆 / 工具输出 / 文件片段 / 用户输入**只能进尾部**；
//! - 任何会改变前缀的装配动作都会写入 [`AssemblyReport::prefix_operations`]
//!   （例如把切片从中段移到尾部、某段被关闭或为空而省略）。
//! - 本模块不读时钟、不读随机数、不读环境（除显式 flag 查询外），
//!   同一输入必然得到逐字节相同的输出。
//!
//! # 边界
//!
//! - 只做**纯渲染与纯审计**：不发请求、不写磁盘、不接 `gateway`/`agent`。
//! - token 数是 [`crate::context::session::estimate_tokens`] 的**估算**，
//!   不是精确分词；预算按段求和，段间分隔符不计入预算（保守说明见各字段文档）。
//! - **接线状态（2026-11-06 复核更正）**：此前「尚未接线 / 不提供开关」的自述与同文件
//!   `FEATURE_ENV` 常量、`gateway/chat.rs::prompt_contract_enabled()` 的真实读取相冲突。
//!   准确表述：本模块只做纯渲染与纯审计，`render()` / `render_legacy()` / `diff()` 不读环境；
//!   **是否进入运行时装配由调用方的灰度开关决定**，不属于本模块自身行为。
//!   `FEATURE_ENV` 由 `gateway/chat.rs` 读取，默认 `unwrap_or(false)`（关闭时 plan=Disabled、
//!   逐字节走 legacy）；开启后按 `gateway::prompt_experiment::plan` 稳定分桶走新组装。
//!   **有调用关系不等于默认运行时生效**：本轮未实测开关开启率与分桶命中，见
//!   `docs/audit/2026-11-06-measurement-gap-register.md` G8 与增量设计 §10。
//!   接线声明由 `scripts/check_wiring_claims.py` 对账，勿再写回「尚未接线」。

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::context::session::estimate_tokens;
use crate::model::prompt_cache_audit::{audit, is_cache_stable, CacheVerdict, SegmentSnapshot};
use crate::model::prompt_layout::{fingerprint, PromptSegmentKind};

/// 灰度开关：由 `gateway/chat.rs` 真实读取。
///
/// flag 关闭时走 legacy 组装（与改前逐字节相同）；开启后由
/// `gateway::prompt_experiment` 按 `hash(session_id)` 稳定分桶。
pub const FEATURE_ENV: &str = "MARGUERITE_FEATURE_PROMPT_CONTRACT";

/// 默认装配预算（估算 token）。仅在本模块内使用，接线时可由调用方覆盖。
pub const DEFAULT_TOKEN_BUDGET: u64 = 4096;

/// 五段之一。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SectionKind {
    Role,
    Constraints,
    ContextSlices,
    OutputContract,
    Acceptance,
}

impl SectionKind {
    /// 逻辑顺序（也是 `Ord` 的声明顺序）。
    pub const ALL: [Self; 5] = [
        Self::Role,
        Self::Constraints,
        Self::ContextSlices,
        Self::OutputContract,
        Self::Acceptance,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Role => "role",
            Self::Constraints => "constraints",
            Self::ContextSlices => "context_slices",
            Self::OutputContract => "output_contract",
            Self::Acceptance => "acceptance",
        }
    }

    /// 段标题（逐字节常量；改它等于改前缀，必须显式标注）。
    pub const fn header(self) -> &'static str {
        match self {
            Self::Role => "## 角色",
            Self::Constraints => "## 约束",
            Self::ContextSlices => "## 上下文切片",
            Self::OutputContract => "## 输出契约",
            Self::Acceptance => "## 验收条件",
        }
    }

    /// 是否属于**稳定前缀**（只有静态声明段是）。
    pub const fn is_stable(self) -> bool {
        !matches!(self, Self::ContextSlices)
    }
}

/// 用户输入块的标题（不占五段名额，但属于动态尾部）。
pub const USER_INPUT_HEADER: &str = "## 当前输入";

/// 段开关：每段可单独关掉（关闭会改变前缀，因此写入 `prefix_operations`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SectionToggles {
    pub role: bool,
    pub constraints: bool,
    pub context_slices: bool,
    pub output_contract: bool,
    pub acceptance: bool,
}

impl Default for SectionToggles {
    fn default() -> Self {
        Self {
            role: true,
            constraints: true,
            context_slices: true,
            output_contract: true,
            acceptance: true,
        }
    }
}

impl SectionToggles {
    pub fn is_enabled(self, kind: SectionKind) -> bool {
        match kind {
            SectionKind::Role => self.role,
            SectionKind::Constraints => self.constraints,
            SectionKind::ContextSlices => self.context_slices,
            SectionKind::OutputContract => self.output_contract,
            SectionKind::Acceptance => self.acceptance,
        }
    }

    /// 只关闭某一段的便捷构造（测试与灰度用）。
    pub fn without(kind: SectionKind) -> Self {
        let mut toggles = Self::default();
        match kind {
            SectionKind::Role => toggles.role = false,
            SectionKind::Constraints => toggles.constraints = false,
            SectionKind::ContextSlices => toggles.context_slices = false,
            SectionKind::OutputContract => toggles.output_contract = false,
            SectionKind::Acceptance => toggles.acceptance = false,
        }
        toggles
    }
}

/// 切片来源（只用于排序与可解释记录，不参与内容生成）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SliceSource {
    Retrieval,
    Memory,
    ToolResult,
    FileSnippet,
    Other,
}

impl SliceSource {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Retrieval => "retrieval",
            Self::Memory => "memory",
            Self::ToolResult => "tool_result",
            Self::FileSnippet => "file_snippet",
            Self::Other => "other",
        }
    }
}

/// 切片优先级（声明顺序即强度：`Low < Normal < High < Required`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SlicePriority {
    Low,
    Normal,
    High,
    Required,
}

impl SlicePriority {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Normal => "normal",
            Self::High => "high",
            Self::Required => "required",
        }
    }

    /// `Required` 不可被任何切片挤掉。
    pub const fn is_required(self) -> bool {
        matches!(self, Self::Required)
    }
}

/// 一个待注入的上下文切片。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextSlice {
    /// 稳定标识（同一批次内唯一；重复 id 会被确定性拒绝）。
    pub id: String,
    pub source: SliceSource,
    pub priority: SlicePriority,
    pub content: String,
}

impl ContextSlice {
    pub fn new(
        id: impl Into<String>,
        source: SliceSource,
        priority: SlicePriority,
        content: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            source,
            priority,
            content: content.into(),
        }
    }
}

/// 会改变稳定前缀的装配动作（必须显式可见）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "op")]
pub enum PrefixOperation {
    /// 新布局把上下文切片从逻辑中段移到尾部（相对 legacy 的前缀改变）。
    ContextSlicesMovedToTail,
    /// 用户输入被移到尾部。
    UserInputMovedToTail,
    /// 某个静态段被开关关闭，前缀少了这一段。
    StableSectionDisabled { kind: SectionKind },
    /// 某个静态段内容为空，被省略（前缀少了这一段）。
    StableSectionEmpty { kind: SectionKind },
    /// 上下文切片段被开关关闭。
    VolatileSectionDisabled { kind: SectionKind },
}

impl PrefixOperation {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ContextSlicesMovedToTail => "context_slices_moved_to_tail",
            Self::UserInputMovedToTail => "user_input_moved_to_tail",
            Self::StableSectionDisabled { .. } => "stable_section_disabled",
            Self::StableSectionEmpty { .. } => "stable_section_empty",
            Self::VolatileSectionDisabled { .. } => "volatile_section_disabled",
        }
    }
}

/// 段被省略的原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SectionOmission {
    Disabled,
    Empty,
}

/// 单段的 token 占比与省略状态。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SectionUsage {
    pub kind: SectionKind,
    pub enabled: bool,
    pub tokens: u64,
    pub chars: usize,
    /// 占本次已用 token 的比例（`used_tokens = 0` 时为 0）。
    pub share_ratio: f64,
    pub omission: Option<SectionOmission>,
}

/// 切片准入/拒绝原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdmissionReason {
    /// 直接放进预算。
    Admitted,
    /// 挤掉低优先级切片后才放进预算。
    FitsAfterEviction,
    /// 剩余预算放不下，且没有更低优先级可挤（或同等优先级）。
    ExceedsRemainingBudget,
    /// 已被更高优先级切片挤掉。
    EvictedByHigherPriority,
    /// 同一批次出现重复 id。
    DuplicateId,
    /// 内容为空（不注入空片段）。
    EmptyContent,
    /// `Required` 切片本身超过预算，无法准入。
    RequiredOverBudget,
    /// 上下文切片段被开关关闭。
    SectionDisabled,
    /// 预算为 0（不限预算模式）时直接准入。
    UnlimitedBudget,
}

impl AdmissionReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Admitted => "admitted",
            Self::FitsAfterEviction => "fits_after_eviction",
            Self::ExceedsRemainingBudget => "exceeds_remaining_budget",
            Self::EvictedByHigherPriority => "evicted_by_higher_priority",
            Self::DuplicateId => "duplicate_id",
            Self::EmptyContent => "empty_content",
            Self::RequiredOverBudget => "required_over_budget",
            Self::SectionDisabled => "section_disabled",
            Self::UnlimitedBudget => "unlimited_budget",
        }
    }
}

/// 一个切片的最终准入结论。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SliceAdmission {
    pub id: String,
    pub source: SliceSource,
    pub priority: SlicePriority,
    pub tokens: u64,
    pub admitted: bool,
    pub reason: AdmissionReason,
}

/// 「谁挤掉了谁」的完整记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvictionRecord {
    pub evicted_id: String,
    pub evicted_source: SliceSource,
    pub evicted_priority: SlicePriority,
    pub evicted_tokens: u64,
    pub by_id: String,
    pub by_source: SliceSource,
    pub by_priority: SlicePriority,
}

/// 预算报告。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BudgetReport {
    /// 声明预算；`0` = 不限预算。
    pub token_budget: u64,
    pub budget_unlimited: bool,
    /// 四个静态段的 token 合计（不含切片）。
    pub stable_section_tokens: u64,
    /// 实际可被前缀缓存复用的部分（legacy 含切片，新布局不含切片）。
    pub cacheable_prefix_tokens: u64,
    /// 用户输入预留 token。
    pub user_input_tokens: u64,
    /// 切片可用预算（`budget_unlimited = true` 时为 0，语义见 `budget_unlimited`）。
    pub slice_budget_tokens: u64,
    /// 实际准入切片的 token 合计。
    pub slice_used_tokens: u64,
    /// 分段求和后的已用 token。
    pub used_tokens: u64,
    /// 剩余预算（不限预算时为 0）。
    pub remaining_tokens: u64,
    /// 整段文本的估算 token（含段间分隔符；仅观测用，不参与预算裁决）。
    pub estimated_total_tokens: u64,
    /// 静态段 + 用户输入已超出总预算，或 `Required` 切片无法准入。
    pub over_budget: bool,
}

/// 段级审计快照（供 `diff` 与诊断；内容不属于五段的用户输入单独标记）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SegmentScope {
    Section(SectionKind),
    UserInput,
}

impl SegmentScope {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Section(kind) => kind.as_str(),
            Self::UserInput => "user_input",
        }
    }
}

/// 每次装配的结构化记录（可直接序列化给前端 / 诊断页）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssemblyReport {
    pub mode: RenderMode,
    pub budget: BudgetReport,
    pub sections: Vec<SectionUsage>,
    pub slices: Vec<SliceAdmission>,
    pub evictions: Vec<EvictionRecord>,
    pub prefix_operations: Vec<PrefixOperation>,
    pub stable_fingerprint: String,
    pub volatile_fingerprint: String,
}

/// 渲染模式：legacy 是「按逻辑顺序把切片放中段」的旧装配，用于前后对照。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RenderMode {
    /// 逻辑顺序（切片夹在约束与输出契约之间）——旧行为。
    LegacyLogicalOrder,
    /// 稳定前缀优先（四个静态段在前，切片与输入在尾部）——新模板。
    StablePrefix,
}

impl RenderMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LegacyLogicalOrder => "legacy_logical_order",
            Self::StablePrefix => "stable_prefix",
        }
    }
}

/// 缓存影响判定。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CacheImpact {
    /// 稳定前缀完全可复用（含尾部追加）。
    Positive,
    /// 完全一致，无变化。
    Neutral,
    /// 稳定前缀被打掉（会丢失可复用 token）。
    Negative,
}

/// 两次装配的差异审计。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CacheDiffReport {
    pub mode: RenderMode,
    /// `prompt_cache_audit` 的判定标签（`identical` / `append_only` /
    /// `stable_prefix_reusable` / `cache_invalidated`）。
    pub audit_verdict: String,
    pub prefix_reusable: bool,
    pub appended_only: bool,
    /// `prompt_cache_audit` 给出的首个差异段（缓存语义层面的段名）。
    pub audit_first_divergence: Option<String>,
    /// 本模块的段级首个差异（五段之一或 `user_input`）。
    pub first_divergence_scope: Option<SegmentScope>,
    /// 旧装配中「缓存语义上稳定」的 token 总数。
    pub stable_prefix_tokens: u64,
    /// 仍然可复用的稳定 token 数。
    pub reusable_stable_tokens: u64,
    /// 因首个差异而失效的稳定 token 数。
    pub lost_stable_tokens: u64,
    pub cache_impact: CacheImpact,
}

/// 五段提示契约（纯数据 + 纯渲染）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromptContract {
    pub role: String,
    pub constraints: String,
    pub output_contract: String,
    pub acceptance: String,
    pub slices: Vec<ContextSlice>,
    pub user_input: String,
    pub toggles: SectionToggles,
    /// 总预算；`0` = 不限预算（全部切片按优先级准入）。
    pub token_budget: u64,
}

impl Default for PromptContract {
    fn default() -> Self {
        Self {
            role: String::new(),
            constraints: String::new(),
            output_contract: String::new(),
            acceptance: String::new(),
            slices: Vec::new(),
            user_input: String::new(),
            toggles: SectionToggles::default(),
            token_budget: DEFAULT_TOKEN_BUDGET,
        }
    }
}

impl PromptContract {
    /// 以默认预算构造空契约。
    pub fn new() -> Self {
        Self::default()
    }

    /// 新模板渲染：稳定前缀在前，切片与用户输入在尾部。
    pub fn render(&self) -> PromptAssembly {
        self.render_with(RenderMode::StablePrefix)
    }

    /// 旧布局渲染：按逻辑顺序把上下文切片夹在约束与输出契约之间。
    ///
    /// 只用于前后对照与审计，不作为生产默认。
    pub fn render_legacy(&self) -> PromptAssembly {
        self.render_with(RenderMode::LegacyLogicalOrder)
    }

    fn render_with(&self, mode: RenderMode) -> PromptAssembly {
        let mut prefix_operations = Vec::new();
        let mut sections = Vec::with_capacity(SectionKind::ALL.len());

        // 1) 四个静态段：内容、token、开关、省略原因。
        let mut stable_blocks: Vec<(SectionKind, String)> = Vec::new();
        for kind in SectionKind::ALL {
            if !kind.is_stable() {
                continue;
            }
            let enabled = self.toggles.is_enabled(kind);
            let content = self.section_content(kind).trim();
            // 关闭的段不渲染、不计 token：它在物理前缀里不存在。
            let rendered =
                (enabled && !content.is_empty()).then(|| format!("{}\n{}", kind.header(), content));
            let tokens = rendered.as_deref().map(estimate_non_empty).unwrap_or(0);
            let omission = if !enabled {
                prefix_operations.push(PrefixOperation::StableSectionDisabled { kind });
                Some(SectionOmission::Disabled)
            } else if content.is_empty() {
                prefix_operations.push(PrefixOperation::StableSectionEmpty { kind });
                Some(SectionOmission::Empty)
            } else {
                None
            };
            sections.push(SectionUsage {
                kind,
                enabled,
                tokens,
                chars: rendered.as_deref().map(|s| s.chars().count()).unwrap_or(0),
                share_ratio: 0.0,
                omission,
            });
            if let Some(text) = rendered {
                stable_blocks.push((kind, text));
            }
        }

        let stable_section_tokens: u64 = sections
            .iter()
            .filter(|s| s.kind.is_stable())
            .map(|s| s.tokens)
            .sum();

        // 2) 用户输入：永远在最后，且先于切片预算预留。
        let user_input = self.user_input.trim();
        let user_input_tokens = if user_input.is_empty() {
            0
        } else {
            estimate_tokens(user_input)
        };
        let unlimited = self.token_budget == 0;
        let slice_budget = if unlimited {
            0
        } else {
            self.token_budget
                .saturating_sub(stable_section_tokens)
                .saturating_sub(user_input_tokens)
        };

        // 3) 切片仲裁。
        if !self.toggles.is_enabled(SectionKind::ContextSlices) {
            prefix_operations.push(PrefixOperation::VolatileSectionDisabled {
                kind: SectionKind::ContextSlices,
            });
        }
        let arbitration = arbitrate_slices(&self.slices, &self.toggles, slice_budget, unlimited);
        let slice_used_tokens = arbitration.used_tokens;
        let slice_block = render_slice_block(&arbitration.admitted_lines);

        // 4) 按模式组装物理顺序与审计段。
        let mut segments: Vec<SegmentRecord> = Vec::new();
        let mut stable_prefix_parts: Vec<String> = Vec::new();
        let mut volatile_parts: Vec<String> = Vec::new();

        let stable_map = |target: SectionKind| -> Option<&String> {
            stable_blocks
                .iter()
                .find(|(kind, _)| *kind == target)
                .map(|(_, text)| text)
        };

        match mode {
            RenderMode::LegacyLogicalOrder => {
                // 逻辑顺序：Role → Constraints → Slices → OutputContract → Acceptance。
                for kind in [SectionKind::Role, SectionKind::Constraints] {
                    if let Some(text) = stable_map(kind) {
                        segments.push(SegmentRecord::stable(
                            kind,
                            text.clone(),
                            estimate_non_empty(text),
                        ));
                        stable_prefix_parts.push(text.clone());
                    }
                }
                if self.toggles.is_enabled(SectionKind::ContextSlices)
                    && !arbitration.admitted_lines.is_empty()
                {
                    stable_prefix_parts.push(slice_block.clone());
                }
                append_slice_segments(&mut segments, &arbitration.admitted, mode);
                for kind in [SectionKind::OutputContract, SectionKind::Acceptance] {
                    if let Some(text) = stable_map(kind) {
                        segments.push(SegmentRecord::stable(
                            kind,
                            text.clone(),
                            estimate_non_empty(text),
                        ));
                        stable_prefix_parts.push(text.clone());
                    }
                }
            }
            RenderMode::StablePrefix => {
                // 稳定四段在前。
                for kind in [
                    SectionKind::Role,
                    SectionKind::Constraints,
                    SectionKind::OutputContract,
                    SectionKind::Acceptance,
                ] {
                    if let Some(text) = stable_map(kind) {
                        segments.push(SegmentRecord::stable(
                            kind,
                            text.clone(),
                            estimate_non_empty(text),
                        ));
                        stable_prefix_parts.push(text.clone());
                    }
                }
                append_slice_segments(&mut segments, &arbitration.admitted, mode);
                if !slice_block.is_empty() {
                    volatile_parts.push(slice_block.clone());
                    prefix_operations.push(PrefixOperation::ContextSlicesMovedToTail);
                }
            }
        }

        // 用户输入块：永远最后（它是独立消息，不参与模板前缀审计）。
        let user_input_block = if user_input.is_empty() {
            String::new()
        } else {
            let text = format!("{USER_INPUT_HEADER}\n{user_input}");
            volatile_parts.push(text.clone());
            if mode == RenderMode::StablePrefix {
                prefix_operations.push(PrefixOperation::UserInputMovedToTail);
            }
            text
        };

        let stable_prefix = join_non_empty(stable_prefix_parts);
        let volatile_tail = join_non_empty(volatile_parts);
        let text = join_non_empty(vec![stable_prefix.clone(), volatile_tail.clone()]);

        // 缓存语义上的「可复用前缀」只按审计段求和；用户输入是独立消息，不计入。
        let cacheable_prefix_tokens = match mode {
            RenderMode::LegacyLogicalOrder => {
                stable_section_tokens.saturating_add(slice_used_tokens)
            }
            RenderMode::StablePrefix => stable_section_tokens,
        };
        let used_tokens = stable_section_tokens
            .saturating_add(slice_used_tokens)
            .saturating_add(user_input_tokens);
        let remaining_tokens = if unlimited {
            0
        } else {
            self.token_budget.saturating_sub(used_tokens)
        };
        let over_budget =
            (!unlimited && used_tokens > self.token_budget) || arbitration.required_rejected;
        let estimated_total_tokens = if text.is_empty() {
            0
        } else {
            estimate_tokens(&text)
        };

        // 5) 段占比（分母为已用 token；不限预算且全空时为 0）。
        for section in &mut sections {
            if section.kind == SectionKind::ContextSlices {
                section.tokens = slice_used_tokens;
                section.chars = slice_block.chars().count();
                section.enabled = self.toggles.is_enabled(SectionKind::ContextSlices);
                section.omission = if !section.enabled {
                    Some(SectionOmission::Disabled)
                } else if slice_used_tokens == 0 {
                    Some(SectionOmission::Empty)
                } else {
                    None
                };
            }
            section.share_ratio = ratio(section.tokens, used_tokens);
        }

        let budget = BudgetReport {
            token_budget: self.token_budget,
            budget_unlimited: unlimited,
            stable_section_tokens,
            cacheable_prefix_tokens,
            user_input_tokens,
            slice_budget_tokens: slice_budget,
            slice_used_tokens,
            used_tokens,
            remaining_tokens,
            estimated_total_tokens,
            over_budget,
        };

        let stable_fingerprint = fingerprint(&stable_prefix);
        let volatile_fingerprint = fingerprint(&volatile_tail);

        PromptAssembly {
            mode,
            text,
            stable_prefix,
            volatile_tail,
            stable_fingerprint: stable_fingerprint.clone(),
            volatile_fingerprint: volatile_fingerprint.clone(),
            user_input_block,
            report: AssemblyReport {
                mode,
                budget,
                sections,
                slices: arbitration.admissions,
                evictions: arbitration.evictions,
                prefix_operations,
                stable_fingerprint,
                volatile_fingerprint,
            },
            segments,
        }
    }

    fn section_content(&self, kind: SectionKind) -> &str {
        match kind {
            SectionKind::Role => &self.role,
            SectionKind::Constraints => &self.constraints,
            SectionKind::ContextSlices => "",
            SectionKind::OutputContract => &self.output_contract,
            SectionKind::Acceptance => &self.acceptance,
        }
    }
}

/// 一次装配的结果（含供审计用的段快照）。
#[derive(Debug, Clone, PartialEq)]
pub struct PromptAssembly {
    pub mode: RenderMode,
    pub text: String,
    pub stable_prefix: String,
    pub volatile_tail: String,
    pub stable_fingerprint: String,
    pub volatile_fingerprint: String,
    /// 用户输入块（独立消息；不参与模板前缀审计）。
    pub user_input_block: String,
    pub report: AssemblyReport,
    segments: Vec<SegmentRecord>,
}

impl PromptAssembly {
    /// 供 `prompt_cache_audit` 使用的段快照（不含被省略的空段）。
    pub fn snapshots(&self) -> Vec<SegmentSnapshot<'_>> {
        self.segments
            .iter()
            .map(|segment| SegmentSnapshot::new(segment.cache_kind, segment.content.as_str()))
            .collect()
    }

    /// 与另一次装配做差异审计（只应与同模式装配比较）。
    pub fn diff(&self, next: &Self) -> CacheDiffReport {
        let previous_snapshots = self.snapshots();
        let next_snapshots = next.snapshots();
        let audit = audit(&previous_snapshots, &next_snapshots);

        let first_diff = first_diff_index(&self.segments, &next.segments);
        let user_input_changed = self.user_input_block != next.user_input_block;
        let first_divergence_scope = first_diff
            .map(|i| divergence_scope(&self.segments, &next.segments, i))
            .or(if user_input_changed {
                Some(SegmentScope::UserInput)
            } else {
                None
            });
        let lost_stable_tokens = match first_diff {
            Some(index) => self
                .segments
                .iter()
                .skip(index)
                .filter(|segment| is_cache_stable(segment.cache_kind))
                .map(|segment| segment.tokens)
                .sum(),
            None => 0,
        };
        let stable_prefix_tokens = self.report.budget.cacheable_prefix_tokens;
        let reusable_stable_tokens = stable_prefix_tokens.saturating_sub(lost_stable_tokens);
        let cache_impact = if matches!(audit.verdict, CacheVerdict::Identical) {
            CacheImpact::Neutral
        } else if audit.prefix_reusable && lost_stable_tokens == 0 {
            CacheImpact::Positive
        } else {
            CacheImpact::Negative
        };

        CacheDiffReport {
            mode: self.mode,
            audit_verdict: audit.verdict.as_str().to_string(),
            prefix_reusable: audit.prefix_reusable,
            appended_only: audit.appended_only,
            audit_first_divergence: audit.first_divergence.map(cache_kind_label),
            first_divergence_scope,
            stable_prefix_tokens,
            reusable_stable_tokens,
            lost_stable_tokens,
            cache_impact,
        }
    }
}

impl AssemblyReport {
    /// 序列化为 JSON（供 RPC / 诊断页；结构体本身已实现 `Serialize`）。
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SegmentRecord {
    scope: SegmentScope,
    cache_kind: PromptSegmentKind,
    content: String,
    tokens: u64,
}

impl SegmentRecord {
    fn stable(kind: SectionKind, content: String, tokens: u64) -> Self {
        Self {
            scope: SegmentScope::Section(kind),
            cache_kind: PromptSegmentKind::StableSystem,
            content,
            tokens,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct AdmittedSlice {
    slice: ContextSlice,
    tokens: u64,
}

#[derive(Debug, Default)]
struct Arbitration {
    admissions: Vec<SliceAdmission>,
    evictions: Vec<EvictionRecord>,
    admitted: Vec<AdmittedSlice>,
    admitted_lines: Vec<String>,
    used_tokens: u64,
    required_rejected: bool,
}

fn arbitrate_slices(
    slices: &[ContextSlice],
    toggles: &SectionToggles,
    budget: u64,
    unlimited: bool,
) -> Arbitration {
    let mut out = Arbitration::default();
    if !toggles.is_enabled(SectionKind::ContextSlices) {
        for slice in slices {
            out.admissions.push(SliceAdmission {
                id: slice.id.clone(),
                source: slice.source,
                priority: slice.priority,
                tokens: 0,
                admitted: false,
                reason: AdmissionReason::SectionDisabled,
            });
        }
        return out;
    }

    // 仲裁顺序 = 调用方给定的注入顺序（确定性）；优先级只决定准入与驱逐。
    // 不在这里按 priority 排序：否则高优先级永远先到，`evictions` 永远不会发生，
    // 「谁挤掉了谁」就成了装饰。顺序由调用方固定（检索/记忆/工具/文件各源的稳定顺序）。
    let mut seen_ids: HashSet<&str> = HashSet::new();
    for slice in slices {
        if !seen_ids.insert(slice.id.as_str()) {
            out.admissions.push(SliceAdmission {
                id: slice.id.clone(),
                source: slice.source,
                priority: slice.priority,
                tokens: 0,
                admitted: false,
                reason: AdmissionReason::DuplicateId,
            });
            continue;
        }
        let content = slice.content.trim();
        if content.is_empty() {
            out.admissions.push(SliceAdmission {
                id: slice.id.clone(),
                source: slice.source,
                priority: slice.priority,
                tokens: 0,
                admitted: false,
                reason: AdmissionReason::EmptyContent,
            });
            continue;
        }
        let line = slice_line(slice, content);
        let tokens = estimate_tokens(&line);
        if unlimited {
            out.admitted.push(AdmittedSlice {
                slice: slice.clone(),
                tokens,
            });
            out.admitted_lines.push(line);
            out.used_tokens = out.used_tokens.saturating_add(tokens);
            out.admissions.push(SliceAdmission {
                id: slice.id.clone(),
                source: slice.source,
                priority: slice.priority,
                tokens,
                admitted: true,
                reason: AdmissionReason::UnlimitedBudget,
            });
            continue;
        }

        let remaining = budget.saturating_sub(out.used_tokens);
        if tokens <= remaining {
            out.admitted.push(AdmittedSlice {
                slice: slice.clone(),
                tokens,
            });
            out.admitted_lines.push(line);
            out.used_tokens = out.used_tokens.saturating_add(tokens);
            out.admissions.push(SliceAdmission {
                id: slice.id.clone(),
                source: slice.source,
                priority: slice.priority,
                tokens,
                admitted: true,
                reason: AdmissionReason::Admitted,
            });
            continue;
        }

        // 高优先级可以挤掉低优先级（Required 永不被挤）。
        let evictable: u64 = out
            .admitted
            .iter()
            .filter(|a| a.slice.priority < slice.priority && !a.slice.priority.is_required())
            .map(|a| a.tokens)
            .sum();
        if tokens <= remaining.saturating_add(evictable) {
            while tokens > budget.saturating_sub(out.used_tokens) {
                let Some(index) = lowest_evictable(&out.admitted, slice.priority) else {
                    break;
                };
                let victim = out.admitted.remove(index);
                out.admitted_lines.remove(index);
                out.used_tokens = out.used_tokens.saturating_sub(victim.tokens);
                out.evictions.push(EvictionRecord {
                    evicted_id: victim.slice.id.clone(),
                    evicted_source: victim.slice.source,
                    evicted_priority: victim.slice.priority,
                    evicted_tokens: victim.tokens,
                    by_id: slice.id.clone(),
                    by_source: slice.source,
                    by_priority: slice.priority,
                });
                if let Some(admission) = out.admissions.iter_mut().find(|a| a.id == victim.slice.id)
                {
                    admission.admitted = false;
                    admission.reason = AdmissionReason::EvictedByHigherPriority;
                }
            }
            // 挤掉后仍放不下：预检查保证不会走到这里；保守拒绝并保留 `exceeds` 语义。
            if tokens <= budget.saturating_sub(out.used_tokens) {
                out.admitted.push(AdmittedSlice {
                    slice: slice.clone(),
                    tokens,
                });
                out.admitted_lines.push(line);
                out.used_tokens = out.used_tokens.saturating_add(tokens);
                out.admissions.push(SliceAdmission {
                    id: slice.id.clone(),
                    source: slice.source,
                    priority: slice.priority,
                    tokens,
                    admitted: true,
                    reason: AdmissionReason::FitsAfterEviction,
                });
            } else {
                out.admissions.push(SliceAdmission {
                    id: slice.id.clone(),
                    source: slice.source,
                    priority: slice.priority,
                    tokens,
                    admitted: false,
                    reason: AdmissionReason::ExceedsRemainingBudget,
                });
            }
            continue;
        }

        let reason = if slice.priority.is_required() {
            out.required_rejected = true;
            AdmissionReason::RequiredOverBudget
        } else {
            AdmissionReason::ExceedsRemainingBudget
        };
        out.admissions.push(SliceAdmission {
            id: slice.id.clone(),
            source: slice.source,
            priority: slice.priority,
            tokens,
            admitted: false,
            reason,
        });
    }
    out
}

fn lowest_evictable(admitted: &[AdmittedSlice], upper: SlicePriority) -> Option<usize> {
    admitted
        .iter()
        .enumerate()
        .filter(|(_, a)| a.slice.priority < upper && !a.slice.priority.is_required())
        .min_by(|(_, a), (_, b)| {
            a.slice
                .priority
                .cmp(&b.slice.priority)
                .then_with(|| a.slice.id.cmp(&b.slice.id))
        })
        .map(|(index, _)| index)
}

fn append_slice_segments(
    segments: &mut Vec<SegmentRecord>,
    admitted: &[AdmittedSlice],
    mode: RenderMode,
) {
    let cache_kind = match mode {
        RenderMode::LegacyLogicalOrder => PromptSegmentKind::Experience,
        RenderMode::StablePrefix => PromptSegmentKind::Volatile,
    };
    for slice in admitted {
        let line = slice_line(&slice.slice, slice.slice.content.trim());
        segments.push(SegmentRecord {
            scope: SegmentScope::Section(SectionKind::ContextSlices),
            cache_kind,
            content: line,
            tokens: slice.tokens,
        });
    }
}

fn render_slice_block(lines: &[String]) -> String {
    if lines.is_empty() {
        return String::new();
    }
    format!(
        "{}\n{}",
        SectionKind::ContextSlices.header(),
        lines.join("\n")
    )
}

fn slice_line(slice: &ContextSlice, content: &str) -> String {
    format!("- [{}] {}", slice.source.as_str(), content)
}

fn first_diff_index(a: &[SegmentRecord], b: &[SegmentRecord]) -> Option<usize> {
    let first = a.iter().zip(b.iter()).position(|(left, right)| {
        left.cache_kind != right.cache_kind || left.content != right.content
    });
    if first.is_none() && a.len() != b.len() {
        Some(a.len().min(b.len()))
    } else {
        first
    }
}

/// 首个差异的「语义归属」：若两侧段类型不同，优先归到动态段（切片），
/// 因为位移（如 legacy 追加切片顶掉输出契约）的根因是切片变化，不是契约段变了。
fn divergence_scope(a: &[SegmentRecord], b: &[SegmentRecord], index: usize) -> SegmentScope {
    let slice_scope = SegmentScope::Section(SectionKind::ContextSlices);
    if a.get(index).is_some_and(|s| s.scope == slice_scope)
        || b.get(index).is_some_and(|s| s.scope == slice_scope)
    {
        return slice_scope;
    }
    a.get(index)
        .or_else(|| b.get(index))
        .map(|s| s.scope)
        .unwrap_or(SegmentScope::UserInput)
}

fn cache_kind_label(kind: PromptSegmentKind) -> String {
    match kind {
        PromptSegmentKind::StableSystem => "stable_system",
        PromptSegmentKind::ToolSchema => "tool_schema",
        PromptSegmentKind::DirectoryTree => "directory_tree",
        PromptSegmentKind::Experience => "experience",
        PromptSegmentKind::Conversation => "conversation",
        PromptSegmentKind::Volatile => "volatile",
    }
    .to_string()
}

fn ratio(tokens: u64, total: u64) -> f64 {
    if total == 0 {
        0.0
    } else {
        tokens as f64 / total as f64
    }
}

fn estimate_non_empty(text: &str) -> u64 {
    if text.trim().is_empty() {
        0
    } else {
        estimate_tokens(text)
    }
}

fn join_non_empty(parts: Vec<String>) -> String {
    parts
        .into_iter()
        .filter(|part| !part.trim().is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contract() -> PromptContract {
        PromptContract {
            role: "你是 Marguerite 的执行智能体，负责把用户目标拆成可验证的步骤。".repeat(3),
            constraints: "不得伪造执行结果；遇到策略拒绝只能改写合规子任务或如实上报；不得自行放宽验收条件。".repeat(3),
            output_contract: "先给结论，再列改动与证据；关键结论必须附命令输出或文件位置；未核验项标 unverified。".repeat(2),
            acceptance: "每条验收点必须有证据；命令输出带退出码；测试结果带通过数与失败数。".repeat(2),
            slices: vec![
                ContextSlice::new("retrieval-1", SliceSource::Retrieval, SlicePriority::High, "检索到：项目使用 Rust workspace，核心库在 core/。".repeat(6)),
                ContextSlice::new("memory-1", SliceSource::Memory, SlicePriority::Normal, "记忆：上一轮已确认不要修改 agent/team/orchestration。".repeat(4)),
                ContextSlice::new("tool-1", SliceSource::ToolResult, SlicePriority::Low, "工具输出：cargo check 通过，exit 0。".repeat(3)),
            ],
            user_input: "请继续实现 M2 的切片仲裁器。".to_string(),
            toggles: SectionToggles::default(),
            token_budget: 3000,
        }
    }

    fn changed_slices(mut c: PromptContract) -> PromptContract {
        c.slices[0].content = "检索到：这次命中了完全不同的检索结果，前缀不应受影响。".repeat(6);
        c.user_input = "这是另一轮的用户输入。".to_string();
        c
    }

    fn appended_slices(mut c: PromptContract) -> PromptContract {
        c.slices.push(ContextSlice::new(
            "file-1",
            SliceSource::FileSnippet,
            SlicePriority::Normal,
            "文件片段：prompt_contract.rs 的仲裁器源码。".repeat(5),
        ));
        c
    }

    #[test]
    fn same_input_same_output_is_byte_stable() {
        let c = contract();
        let a = c.render();
        let b = c.render();
        assert_eq!(a.text, b.text);
        assert_eq!(a.stable_prefix, b.stable_prefix);
        assert_eq!(a.stable_fingerprint, b.stable_fingerprint);
        assert_eq!(a.volatile_fingerprint, b.volatile_fingerprint);
        assert_eq!(a.report, b.report, "同输入的观测记录必须完全一致");
    }

    #[test]
    fn dynamic_content_never_enters_stable_prefix() {
        let a = contract().render();
        let b = changed_slices(contract()).render();
        assert_eq!(
            a.stable_prefix, b.stable_prefix,
            "切片/用户输入变化不得改动前缀"
        );
        assert_eq!(a.stable_fingerprint, b.stable_fingerprint);
        assert_ne!(a.volatile_tail, b.volatile_tail);
        assert_ne!(a.text, b.text);
        assert!(a.stable_prefix.contains("## 角色"));
        assert!(a.stable_prefix.contains("## 输出契约"));
        assert!(
            !a.stable_prefix.contains("检索到："),
            "切片不得出现在稳定前缀"
        );
        assert!(a.volatile_tail.contains("检索到："));
    }

    #[test]
    fn user_input_tail_does_not_break_stable_prefix() {
        let mut a = contract();
        a.user_input.clear();
        let b = contract();
        let ra = a.render();
        let rb = b.render();
        assert_eq!(ra.stable_prefix, rb.stable_prefix);
        assert_eq!(ra.stable_fingerprint, rb.stable_fingerprint);
        let diff = ra.diff(&rb);
        assert_eq!(
            diff.first_divergence_scope,
            Some(SegmentScope::UserInput),
            "只改用户输入时，首个差异应落在 user_input"
        );
        assert_eq!(diff.lost_stable_tokens, 0);
        assert_eq!(
            diff.cache_impact,
            CacheImpact::Neutral,
            "模板段完全一致、只换用户输入：稳定前缀无损，判定中性"
        );
    }

    #[test]
    fn budget_clip_order_evicts_lowest_priority_first() {
        let mut c = PromptContract::new();
        c.role = "角色".repeat(20);
        c.slices = vec![
            ContextSlice::new(
                "low",
                SliceSource::Other,
                SlicePriority::Low,
                "低".repeat(60),
            ),
            ContextSlice::new(
                "high",
                SliceSource::Other,
                SlicePriority::High,
                "高".repeat(60),
            ),
            ContextSlice::new(
                "normal",
                SliceSource::Other,
                SlicePriority::Normal,
                "普".repeat(60),
            ),
        ];
        let slice_tokens = estimate_tokens(&slice_line(&c.slices[0], &c.slices[0].content));
        let stable = PromptContract {
            slices: vec![],
            ..c.clone()
        }
        .render()
        .report
        .budget
        .stable_section_tokens;
        // 预算正好放两份切片：low 先入，high 再入，normal 放不下时挤掉优先级最低的 low。
        c.token_budget = stable.saturating_add(slice_tokens.saturating_mul(2));
        let r = c.render();
        let high = r.report.slices.iter().find(|s| s.id == "high").unwrap();
        let normal = r.report.slices.iter().find(|s| s.id == "normal").unwrap();
        let low = r.report.slices.iter().find(|s| s.id == "low").unwrap();
        assert!(high.admitted);
        assert!(normal.admitted);
        assert_eq!(normal.reason, AdmissionReason::FitsAfterEviction);
        assert!(!low.admitted);
        assert_eq!(low.reason, AdmissionReason::EvictedByHigherPriority);
        assert!(
            !r.text.contains(&"低".repeat(60)),
            "被驱逐切片不得继续残留在最终正文里"
        );
        assert!(!r.report.budget.over_budget);

        // 「谁挤掉了谁」必须两侧都点名，且带优先级与 token。
        let eviction = r
            .report
            .evictions
            .iter()
            .find(|e| e.evicted_id == "low" && e.by_id == "normal")
            .expect("必须记录 low 被 normal 挤掉");
        assert_eq!(eviction.evicted_priority, SlicePriority::Low);
        assert_eq!(eviction.by_priority, SlicePriority::Normal);
        assert_eq!(eviction.evicted_tokens, slice_tokens);
        assert_eq!(
            r.report.budget.slice_used_tokens,
            slice_tokens.saturating_mul(2)
        );
    }

    #[test]
    fn higher_priority_too_large_does_not_evict_lower_slice() {
        let mut c = PromptContract::new();
        c.slices = vec![
            ContextSlice::new(
                "low-small",
                SliceSource::Retrieval,
                SlicePriority::Low,
                "低".repeat(20),
            ),
            ContextSlice::new(
                "high-huge",
                SliceSource::ToolResult,
                SlicePriority::High,
                "高".repeat(200),
            ),
        ];
        let low_tokens = estimate_tokens(&slice_line(&c.slices[0], &c.slices[0].content));
        let stable = PromptContract {
            slices: vec![],
            ..c.clone()
        }
        .render()
        .report
        .budget
        .stable_section_tokens;
        c.token_budget = stable.saturating_add(low_tokens);
        let r = c.render();
        let high = r
            .report
            .slices
            .iter()
            .find(|s| s.id == "high-huge")
            .unwrap();
        assert!(!high.admitted);
        assert_eq!(high.reason, AdmissionReason::ExceedsRemainingBudget);
        assert!(
            r.report.evictions.is_empty(),
            "挤掉低优先级也放不下时，不得先驱逐再拒绝"
        );
        assert!(r
            .report
            .slices
            .iter()
            .any(|s| s.id == "low-small" && s.admitted));
    }

    #[test]
    fn required_over_budget_is_reported_and_marks_over_budget() {
        let mut c = PromptContract::new();
        c.slices = vec![ContextSlice::new(
            "required-huge",
            SliceSource::Memory,
            SlicePriority::Required,
            "必选记忆".repeat(200),
        )];
        c.token_budget = c.render().report.budget.stable_section_tokens + 10;
        let r = c.render();
        let required = r
            .report
            .slices
            .iter()
            .find(|s| s.id == "required-huge")
            .unwrap();
        assert!(!required.admitted);
        assert_eq!(required.reason, AdmissionReason::RequiredOverBudget);
        assert!(r.report.budget.over_budget);
    }

    #[test]
    fn duplicate_id_is_rejected_deterministically() {
        let mut c = PromptContract::new();
        c.slices = vec![
            ContextSlice::new(
                "dup",
                SliceSource::Other,
                SlicePriority::High,
                "第一份".to_string(),
            ),
            ContextSlice::new(
                "dup",
                SliceSource::Memory,
                SlicePriority::Low,
                "第二份".to_string(),
            ),
        ];
        let r = c.render();
        let first = r.report.slices.iter().find(|s| s.id == "dup").unwrap();
        // 同 id 按注入顺序先到先得；重复的那份被确定性拒绝。
        assert!(first.admitted);
        assert!(r
            .report
            .slices
            .iter()
            .filter(|s| s.id == "dup")
            .any(|s| !s.admitted && s.reason == AdmissionReason::DuplicateId));
    }

    #[test]
    fn section_toggles_disable_individual_segments() {
        let toggles = SectionToggles::without(SectionKind::OutputContract);
        let c = PromptContract {
            toggles,
            ..contract()
        };
        let r = c.render();
        assert!(!r.stable_prefix.contains("## 输出契约"));
        assert!(r
            .report
            .prefix_operations
            .iter()
            .any(|op| matches!(op, PrefixOperation::StableSectionDisabled { kind } if *kind == SectionKind::OutputContract)));
        let usage = r
            .report
            .sections
            .iter()
            .find(|s| s.kind == SectionKind::OutputContract)
            .unwrap();
        assert!(!usage.enabled);
        assert_eq!(usage.omission, Some(SectionOmission::Disabled));
        assert_eq!(usage.tokens, 0);
    }

    #[test]
    fn empty_section_is_omitted_without_header() {
        let c = PromptContract {
            acceptance: String::new(),
            ..contract()
        };
        let r = c.render();
        assert!(!r.stable_prefix.contains("## 验收条件"));
        assert!(r.report.prefix_operations.iter().any(|op| {
            matches!(op, PrefixOperation::StableSectionEmpty { kind } if *kind == SectionKind::Acceptance)
        }));
    }

    #[test]
    fn prefix_operations_are_explicit() {
        let r = contract().render();
        assert!(r
            .report
            .prefix_operations
            .contains(&PrefixOperation::ContextSlicesMovedToTail));
        assert!(r
            .report
            .prefix_operations
            .contains(&PrefixOperation::UserInputMovedToTail));
        assert!(!r.stable_prefix.contains("检索到："));
    }

    #[test]
    fn unlimited_budget_admits_all_without_evictions() {
        let mut c = contract();
        c.token_budget = 0;
        let r = c.render();
        assert!(r.report.budget.budget_unlimited);
        assert!(r.report.slices.iter().all(|s| s.admitted));
        assert!(r
            .report
            .slices
            .iter()
            .any(|s| s.reason == AdmissionReason::UnlimitedBudget));
        assert!(r.report.evictions.is_empty());
        assert_eq!(r.report.budget.remaining_tokens, 0);
    }

    #[test]
    fn cache_audit_legacy_vs_new_on_slice_content_change() {
        let legacy_a = contract().render_legacy();
        let legacy_b = changed_slices(contract()).render_legacy();
        let legacy = legacy_a.diff(&legacy_b);
        assert_eq!(legacy.audit_verdict, "cache_invalidated");
        assert!(!legacy.prefix_reusable);
        assert!(legacy.lost_stable_tokens > 0);
        assert_eq!(
            legacy.first_divergence_scope,
            Some(SegmentScope::Section(SectionKind::ContextSlices))
        );

        let new_a = contract().render();
        let new_b = changed_slices(contract()).render();
        let new = new_a.diff(&new_b);
        assert_eq!(new.audit_verdict, "stable_prefix_reusable");
        assert!(new.prefix_reusable);
        assert_eq!(new.lost_stable_tokens, 0);
        assert_eq!(new.cache_impact, CacheImpact::Positive);
        assert_eq!(
            new.first_divergence_scope,
            Some(SegmentScope::Section(SectionKind::ContextSlices))
        );
        assert!(!new.appended_only, "内容替换不是尾部追加");
    }

    #[test]
    fn cache_audit_legacy_vs_new_on_slice_append() {
        let legacy_a = contract().render_legacy();
        let legacy_b = appended_slices(contract()).render_legacy();
        let legacy = legacy_a.diff(&legacy_b);
        assert_eq!(legacy.audit_verdict, "cache_invalidated");
        assert!(legacy.lost_stable_tokens > 0);
        assert_eq!(
            legacy.first_divergence_scope,
            Some(SegmentScope::Section(SectionKind::ContextSlices)),
            "追加切片会顶掉旧布局里的输出契约/验收条件"
        );

        let new_a = contract().render();
        let new_b = appended_slices(contract()).render();
        let new = new_a.diff(&new_b);
        assert_eq!(new.audit_verdict, "append_only");
        assert!(new.appended_only);
        assert!(new.prefix_reusable);
        assert_eq!(new.lost_stable_tokens, 0);
        assert_eq!(new.cache_impact, CacheImpact::Positive);
    }

    #[test]
    fn cache_impact_numbers_are_negative_for_legacy_and_positive_for_new() {
        let legacy_a = contract().render_legacy();
        let legacy_b = changed_slices(contract()).render_legacy();
        let legacy = legacy_a.diff(&legacy_b);
        let new_a = contract().render();
        let new_b = changed_slices(contract()).render();
        let new = new_a.diff(&new_b);

        let delta = new
            .reusable_stable_tokens
            .saturating_sub(legacy.reusable_stable_tokens);
        assert!(delta > 0, "新模板必须保住更多稳定前缀 token");
        assert_eq!(new.lost_stable_tokens, 0);
        assert!(legacy.lost_stable_tokens > 0);
        assert!(
            new.stable_prefix_tokens < legacy.stable_prefix_tokens,
            "新布局不再把切片算进前缀"
        );

        // 输出一份可供人工/前端核对的结构化审计（`--nocapture` 时可见）。
        let report = serde_json::json!({
            "scenario": "slice_content_changed",
            "legacy": legacy,
            "new": new,
            "delta_reusable_stable_tokens": delta,
        });
        println!(
            "M2-AUDIT {}",
            serde_json::to_string_pretty(&report).unwrap()
        );
    }
}
