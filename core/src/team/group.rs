//! 多 Agent 群聊域模型与调度：星型拓扑 + 中心 manager。
//!
//! # 为什么是星型而不是全连接
//!
//! 全连接群聊（人人看得到完整 transcript）实测代价是 token 2.1–3.4×、附和率 85.5%、
//! 准确率反降。本模块因此只实现**星型**：manager 是唯一枢纽，worker 只拿自己那一段；
//! 交接只传结构化四件（目标 / 输出格式 / 工具边界 / 预算），**不传原始 transcript**，
//! 单条交接硬上限 [`HARD_MAX_HANDOFF_TOKENS`] token。
//!
//! # 六条硬约束（都在代码里判定，不靠提示词自觉）
//!
//! 1. **角色异质**：同一群里不得出现「模型族 + prompt + 有效工具集」三者全同的两个角色
//!    （[`GroupSession::validate_heterogeneity`]）。
//! 2. **verifier 异族**：verifier 的模型族必须与每个 actor 都不同（自偏好偏差）。
//! 3. **硬预算**：群聊总轮次 ≤ [`HARD_MAX_GROUP_TURNS`]、单 agent ≤ [`HARD_MAX_AGENT_TURNS`]、
//!    单任务 token 上限由 [`GroupLimits::max_task_tokens`] 给出；超限即终止。
//! 4. **无新证据即终止**：连续 [`HARD_MAX_NO_NEW_EVIDENCE`] 轮没有新证据 id ⇒ 终止。
//! 5. **强制换人**：同一 agent 连续发言 [`HARD_MAX_CONSECUTIVE_SPEAKS`] 次后必须换人。
//! 6. **验证前移**：确定性检查（编译 / 测试 / lint / 产物存在）全绿才允许**一次**异质
//!    verifier，且 verifier token ≤ actor 侧 token 的
//!    [`HARD_MAX_VERIFIER_RATIO_BP`]；群聊路径**永不**自动 bypass
//!    （见 [`GroupSession::judge_reuse`]）。
//!
//! # 诚实边界
//!
//! - `model_family` 是**声明式**不变量：它在本模块的建群与派发判定里被真实执行
//!   （异质拒绝、verifier 异族），但真实模型选择仍走 `ModelRouter`（按 intent /
//!   complexity 选档），本模块**不能**把声明的族钉到实际调用的模型上。
//! - 确定性检查由调用方上报（`DeterministicChecks.source` 记录来源），本模块不代跑
//!   编译 / 测试，也不伪造「已通过」。
//! - token 估算是**确定性近似**（[`estimate_tokens`]），不是 provider 精确计数；
//!   交接上限按估算判定。
//! - 本模块不发任何 `EventType::Status` 事件（避免新增 status kind 漂移前端消费者），
//!   全部状态经快照 / RPC 响应返回。

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::isolation::tools_for_domains;
use crate::harness::quality_gate::{
    auto_reuse_enabled, evaluate_with_calibration, net_saved, CalibrationState, Policy,
    QualityEvidence, ReuseVerdict,
};

/// 群聊总轮次硬上限。
pub const HARD_MAX_GROUP_TURNS: u32 = 12;
/// 单 agent 轮次硬上限。
pub const HARD_MAX_AGENT_TURNS: u32 = 6;
/// 单条交接硬上限（token，估算口径）。
pub const HARD_MAX_HANDOFF_TOKENS: u32 = 600;
/// 连续无新证据轮数硬上限。
pub const HARD_MAX_NO_NEW_EVIDENCE: u32 = 2;
/// 同一 agent 连续发言次数硬上限（达到后强制换人）。
pub const HARD_MAX_CONSECUTIVE_SPEAKS: u32 = 2;
/// verifier token 相对 actor 侧 token 的比例上限（万分比，3000 = 30%）。
pub const HARD_MAX_VERIFIER_RATIO_BP: u32 = 3_000;
/// 群成员数硬上限（防误配，不是产品规则）。
pub const HARD_MAX_MEMBERS: usize = 8;
/// 单任务 token 默认上限。
pub const DEFAULT_MAX_TASK_TOKENS: u64 = 60_000;

/// 群内角色种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GroupRoleKind {
    /// 中心枢纽：只做派活、收敛与裁决，不直接产出业务结论。
    Manager,
    /// 执行者：只拿自己那一段交接，在自己的工具域里产出。
    Actor,
    /// 异质验收者：确定性检查全绿后才允许出场，且只出场一次。
    Verifier,
}

impl GroupRoleKind {
    /// 稳定线格式。
    pub fn as_str(self) -> &'static str {
        match self {
            GroupRoleKind::Manager => "manager",
            GroupRoleKind::Actor => "actor",
            GroupRoleKind::Verifier => "verifier",
        }
    }
}

/// 群内的一个角色。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupRole {
    /// 稳定角色 id。
    pub id: String,
    /// 展示名。
    pub name: String,
    /// 角色种类。
    pub kind: GroupRoleKind,
    /// 声明的模型族（见模块文档「诚实边界」）。
    pub model_family: String,
    /// 冻结的 system prompt（会话内不变，见缓存纪律）。
    pub system_prompt: String,
    /// 工具域；实际白名单由 [`tools_for_domains`] 决定。
    pub tool_domains: Vec<String>,
}

impl GroupRole {
    /// 构造角色。
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        kind: GroupRoleKind,
        model_family: impl Into<String>,
        system_prompt: impl Into<String>,
        tool_domains: Vec<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            kind,
            model_family: model_family.into(),
            system_prompt: system_prompt.into(),
            tool_domains,
        }
    }

    /// 规范化后的模型族（去空白 + 小写），用于异质比较。
    fn family_key(&self) -> String {
        self.model_family.trim().to_ascii_lowercase()
    }

    /// 规范化后的 prompt（折叠空白），用于异质比较。
    fn prompt_key(&self) -> String {
        self.system_prompt
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// 有效工具白名单（与编队隔离同源，未知域 → 空集）。
    pub fn effective_tools(&self) -> BTreeSet<String> {
        tools_for_domains(&self.tool_domains)
    }

    /// 异质指纹：模型族 + prompt + 有效工具集。
    fn fingerprint(&self) -> (String, String, BTreeSet<String>) {
        (self.family_key(), self.prompt_key(), self.effective_tools())
    }
}

/// 群聊硬预算与退出条件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupLimits {
    /// 群聊总轮次上限。
    pub max_group_turns: u32,
    /// 单 agent 轮次上限。
    pub max_agent_turns: u32,
    /// 单任务 token 上限。
    pub max_task_tokens: u64,
    /// 单条交接 token 上限。
    pub max_handoff_tokens: u32,
    /// 连续无新证据轮数上限。
    pub no_new_evidence_limit: u32,
    /// 同一 agent 连续发言上限。
    pub max_consecutive_speaks: u32,
    /// verifier token 比例上限（万分比）。
    pub verifier_ratio_bp: u32,
}

impl Default for GroupLimits {
    fn default() -> Self {
        Self {
            max_group_turns: HARD_MAX_GROUP_TURNS,
            max_agent_turns: HARD_MAX_AGENT_TURNS,
            max_task_tokens: DEFAULT_MAX_TASK_TOKENS,
            max_handoff_tokens: HARD_MAX_HANDOFF_TOKENS,
            no_new_evidence_limit: HARD_MAX_NO_NEW_EVIDENCE,
            max_consecutive_speaks: HARD_MAX_CONSECUTIVE_SPEAKS,
            verifier_ratio_bp: HARD_MAX_VERIFIER_RATIO_BP,
        }
    }
}

impl GroupLimits {
    /// 把超硬上限的取值钳回硬上限，并逐条返回可审计的理由（不静默降级）。
    pub fn clamped(&self) -> (Self, Vec<String>) {
        let mut notes = Vec::new();
        let mut next = self.clone();
        if next.max_group_turns > HARD_MAX_GROUP_TURNS || next.max_group_turns == 0 {
            notes.push(format!(
                "maxGroupTurns {} → {}（硬上限）",
                next.max_group_turns, HARD_MAX_GROUP_TURNS
            ));
            next.max_group_turns = HARD_MAX_GROUP_TURNS;
        }
        if next.max_agent_turns > HARD_MAX_AGENT_TURNS || next.max_agent_turns == 0 {
            notes.push(format!(
                "maxAgentTurns {} → {}（硬上限）",
                next.max_agent_turns, HARD_MAX_AGENT_TURNS
            ));
            next.max_agent_turns = HARD_MAX_AGENT_TURNS;
        }
        if next.max_handoff_tokens > HARD_MAX_HANDOFF_TOKENS || next.max_handoff_tokens == 0 {
            notes.push(format!(
                "maxHandoffTokens {} → {}（硬上限）",
                next.max_handoff_tokens, HARD_MAX_HANDOFF_TOKENS
            ));
            next.max_handoff_tokens = HARD_MAX_HANDOFF_TOKENS;
        }
        if next.no_new_evidence_limit > HARD_MAX_NO_NEW_EVIDENCE || next.no_new_evidence_limit == 0
        {
            notes.push(format!(
                "noNewEvidenceLimit {} → {}（硬上限）",
                next.no_new_evidence_limit, HARD_MAX_NO_NEW_EVIDENCE
            ));
            next.no_new_evidence_limit = HARD_MAX_NO_NEW_EVIDENCE;
        }
        if next.max_consecutive_speaks > HARD_MAX_CONSECUTIVE_SPEAKS
            || next.max_consecutive_speaks == 0
        {
            notes.push(format!(
                "maxConsecutiveSpeaks {} → {}（硬上限）",
                next.max_consecutive_speaks, HARD_MAX_CONSECUTIVE_SPEAKS
            ));
            next.max_consecutive_speaks = HARD_MAX_CONSECUTIVE_SPEAKS;
        }
        if next.verifier_ratio_bp > HARD_MAX_VERIFIER_RATIO_BP || next.verifier_ratio_bp == 0 {
            notes.push(format!(
                "verifierRatioBp {} → {}（硬上限）",
                next.verifier_ratio_bp, HARD_MAX_VERIFIER_RATIO_BP
            ));
            next.verifier_ratio_bp = HARD_MAX_VERIFIER_RATIO_BP;
        }
        if next.max_task_tokens == 0 {
            notes.push(format!(
                "maxTaskTokens 0 → {}（0 不是「无上限」）",
                DEFAULT_MAX_TASK_TOKENS
            ));
            next.max_task_tokens = DEFAULT_MAX_TASK_TOKENS;
        }
        (next, notes)
    }
}

/// 结构化交接四件：目标 / 输出格式 / 工具边界 / 预算。**不含原始 transcript**。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Handoff {
    /// 目标（本轮要回答什么）。
    pub goal: String,
    /// 输出格式契约。
    pub output_format: String,
    /// 工具边界（工具域，不是工具名全集）。
    pub tool_boundary: Vec<String>,
    /// 本轮 token 预算。
    pub budget_tokens: u64,
}

impl Handoff {
    /// 构造并校验交接体积；超过 `limit` 直接拒绝（不截断、不静默压缩）。
    pub fn new(
        goal: impl Into<String>,
        output_format: impl Into<String>,
        tool_boundary: Vec<String>,
        budget_tokens: u64,
        limit: u32,
    ) -> Result<Self, GroupError> {
        let handoff = Self {
            goal: goal.into(),
            output_format: output_format.into(),
            tool_boundary,
            budget_tokens,
        };
        let tokens = handoff.token_estimate();
        if tokens > limit {
            return Err(GroupError::HandoffTooLarge { tokens, limit });
        }
        Ok(handoff)
    }

    /// 渲染成给模型的结构化文本（只有四件，没有历史对话）。
    pub fn render(&self) -> String {
        let boundary = if self.tool_boundary.is_empty() {
            "（无工具）".to_string()
        } else {
            self.tool_boundary.join("、")
        };
        format!(
            "【目标】{}\n【输出格式】{}\n【工具边界】{}\n【预算】{} tokens",
            self.goal.trim(),
            self.output_format.trim(),
            boundary,
            self.budget_tokens
        )
    }

    /// 交接体积（确定性估算口径，见 [`estimate_tokens`]）。
    pub fn token_estimate(&self) -> u32 {
        estimate_tokens(&self.render())
    }
}

/// 确定性 token 估算：ASCII 按 4 字符 1 token，非 ASCII 按 1 字符 1 token。
///
/// 这是**近似**口径（不是 provider 精确计数），只用于把交接体积钉在硬上限内。
pub fn estimate_tokens(text: &str) -> u32 {
    let mut ascii = 0u32;
    let mut wide = 0u32;
    for ch in text.chars() {
        if ch.is_ascii() {
            ascii = ascii.saturating_add(1);
        } else {
            wide = wide.saturating_add(1);
        }
    }
    ascii.saturating_add(3) / 4 + wide
}

/// 确定性检查（验证前移的第一道闸）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeterministicChecks {
    /// 编译是否通过。
    pub compile: bool,
    /// 测试是否通过。
    pub test: bool,
    /// lint 是否通过。
    pub lint: bool,
    /// 产物是否存在。
    pub artifacts_present: bool,
    /// 检查来源（谁跑的）；本模块不代跑、不伪造。
    pub source: String,
}

impl DeterministicChecks {
    /// 四项是否全绿。
    pub fn all_green(&self) -> bool {
        self.compile && self.test && self.lint && self.artifacts_present
    }
}

/// verifier 准入结论。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum VerifierAdmission {
    /// 允许一次异质 verifier，token 上限为 `token_cap`。
    Admitted {
        /// verifier 角色 id。
        verifier: String,
        /// verifier token 上限（actor 侧 token × 比例）。
        token_cap: u64,
    },
    /// 拒绝；`code` 为稳定理由码。
    Denied {
        /// 稳定理由码。
        code: String,
        /// 可读理由。
        reason: String,
    },
}

/// 群聊终止原因。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GroupExit {
    /// 群聊总轮次到上限。
    TurnBudgetExhausted,
    /// 某角色达到单 agent 轮次上限且无人可换。
    AgentTurnCapReached {
        /// 触顶角色 id。
        role: String,
    },
    /// 单任务 token 上限耗尽。
    TokenBudgetExhausted,
    /// 连续无新证据。
    NoNewEvidence,
    /// 强制换人后无人可换。
    RotationBlocked,
    /// 调用方显式关闭。
    Closed,
}

impl GroupExit {
    /// 稳定线格式。
    pub fn as_str(&self) -> &'static str {
        match self {
            GroupExit::TurnBudgetExhausted => "turn_budget_exhausted",
            GroupExit::AgentTurnCapReached { .. } => "agent_turn_cap_reached",
            GroupExit::TokenBudgetExhausted => "token_budget_exhausted",
            GroupExit::NoNewEvidence => "no_new_evidence",
            GroupExit::RotationBlocked => "rotation_blocked",
            GroupExit::Closed => "closed",
        }
    }
}

/// 群聊错误。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GroupError {
    /// 目标为空。
    #[error("群聊目标不能为空")]
    EmptyGoal,
    /// 缺少中心 manager。
    #[error("群聊必须有中心 manager：星型拓扑的枢纽不能缺")]
    ManagerRequired,
    /// 没有执行者（只有 manager 就是单 agent，不是群）。
    #[error("群聊至少需要一个 actor：只有 manager 属于单 agent，不许硬凑群")]
    ActorRequired,
    /// 成员数超过硬上限。
    #[error("群成员 {count} 超过硬上限 {limit}")]
    TooManyMembers {
        /// 实际成员数。
        count: usize,
        /// 硬上限。
        limit: usize,
    },
    /// 角色 id 重复。
    #[error("角色 id 重复：{0}")]
    DuplicateRole(String),
    /// 两个角色「模型族 + prompt + 工具集」三者全同。
    #[error("角色 {a} 与 {b} 的模型族 / prompt / 工具集三者全同：同质角色不得进同一群")]
    HomogeneousRoles {
        /// 角色 a。
        a: String,
        /// 角色 b。
        b: String,
    },
    /// verifier 与 actor 同模型族。
    #[error("verifier {verifier} 与 actor {actor} 同模型族（{family}）：自偏好偏差不可接受")]
    VerifierSharesModelFamily {
        /// verifier id。
        verifier: String,
        /// actor id。
        actor: String,
        /// 共享的模型族。
        family: String,
    },
    /// 交接超过硬上限。
    #[error("交接 {tokens} token 超过上限 {limit}：不截断、不静默压缩")]
    HandoffTooLarge {
        /// 估算 token。
        tokens: u32,
        /// 上限。
        limit: u32,
    },
    /// 未知角色。
    #[error("未知角色：{0}")]
    UnknownRole(String),
    /// 群已终止。
    #[error("群已终止（{0}），不再派发或记录")]
    Exited(String),
    /// 群聊总轮次到上限。
    #[error("群聊总轮次已达上限 {0}")]
    TurnBudgetExhausted(u32),
    /// 单 agent 轮次到上限。
    #[error("角色 {role} 已达单 agent 轮次上限 {limit}")]
    AgentTurnCapReached {
        /// 角色 id。
        role: String,
        /// 上限。
        limit: u32,
    },
    /// 必须换人。
    #[error("角色 {speaker} 已连续发言 {run} 次，必须换人")]
    RotationRequired {
        /// 角色 id。
        speaker: String,
        /// 当前连续次数。
        run: u32,
    },
    /// 单任务 token 上限耗尽。
    #[error("单任务 token 上限 {limit} 不足：本轮要 {requested}，已用 {used}")]
    TokenBudgetExhausted {
        /// 本轮请求。
        requested: u64,
        /// 已用。
        used: u64,
        /// 上限。
        limit: u64,
    },
    /// verifier 超出 30% 预算。
    #[error(
        "verifier {verifier} 本轮 {requested} token 超过上限 {cap}（actor 侧 {actor} × {ratio}bp）"
    )]
    VerifierOverBudget {
        /// verifier id。
        verifier: String,
        /// 本轮请求。
        requested: u64,
        /// 上限。
        cap: u64,
        /// actor 侧 token。
        actor: u64,
        /// 比例（万分比）。
        ratio: u32,
    },
    /// verifier 尚未被准入。
    #[error("verifier {0} 尚未准入：确定性检查未全绿或预算为 0")]
    VerifierNotAdmitted(String),
}

/// 一轮派发授权（含交接与理由）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnGrant {
    /// 本轮序号（从 0 起）。
    pub turn_index: u32,
    /// 发言人 id。
    pub speaker: String,
    /// 发言人角色种类。
    pub kind: GroupRoleKind,
    /// 结构化交接。
    pub handoff: Handoff,
    /// 交接体积（估算 token）。
    pub handoff_tokens: u32,
    /// 派发理由码。
    pub reason_code: String,
    /// 可读理由。
    pub reason: String,
    /// 剩余群轮次。
    pub remaining_group_turns: u32,
    /// 剩余 token 预算。
    pub remaining_tokens: u64,
}

/// 一轮回报（由执行方提交）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnReport {
    /// 发言人 id。
    pub speaker: String,
    /// 结构化摘要（不是 transcript）。
    pub summary: String,
    /// 本轮证据 id 列表。
    pub evidence: Vec<String>,
    /// 本轮 token 消耗。
    pub tokens: u64,
    /// 本轮工具调用次数。
    pub tool_calls: u32,
}

/// 一轮记录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnRecord {
    /// 轮次序号。
    pub index: u32,
    /// 发言人 id。
    pub speaker: String,
    /// 角色种类。
    pub kind: GroupRoleKind,
    /// 交接体积。
    pub handoff_tokens: u32,
    /// 本轮 token。
    pub tokens: u64,
    /// 本轮新证据条数。
    pub new_evidence: u32,
    /// 工具调用次数。
    pub tool_calls: u32,
    /// 结构化摘要。
    pub summary: String,
}

/// 记录一轮后的结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TurnOutcome {
    /// 轮次序号。
    pub turn_index: u32,
    /// 本轮新证据条数。
    pub new_evidence: u32,
    /// 累计 token。
    pub tokens_used: u64,
    /// 记录后是否终止。
    pub exit: Option<GroupExit>,
}

/// 群聊快照（RPC / UI 契约）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupSnapshot {
    /// 群 id。
    pub id: String,
    /// 目标。
    pub goal: String,
    /// 成员。
    pub roles: Vec<GroupRole>,
    /// 生效的硬预算。
    pub limits: GroupLimits,
    /// 已记录轮次。
    pub turns: Vec<TurnRecord>,
    /// 累计 token。
    pub tokens_used: u64,
    /// actor 侧（manager + actor）token。
    pub actor_tokens: u64,
    /// verifier token。
    pub verifier_tokens: u64,
    /// 已见证据条数。
    pub evidence_count: usize,
    /// 当前连续无新证据轮数。
    pub no_new_evidence_streak: u32,
    /// 确定性检查（未提交为 `None`）。
    pub deterministic_checks: Option<DeterministicChecks>,
    /// verifier 准入码（未提交检查为 `None`）。
    pub verifier_admission: Option<String>,
    /// 终止原因。
    pub exit: Option<GroupExit>,
    /// 编译 / 钳制说明。
    pub notes: Vec<String>,
}

/// 群聊会话：星型调度状态机（纯状态，无 IO、无模型调用）。
#[derive(Debug, Clone)]
pub struct GroupSession {
    id: String,
    goal: String,
    roles: Vec<GroupRole>,
    limits: GroupLimits,
    turns: Vec<TurnRecord>,
    evidence_seen: BTreeSet<String>,
    no_new_evidence_streak: u32,
    tokens_used: u64,
    actor_tokens: u64,
    verifier_tokens: u64,
    verifier_turns: u32,
    deterministic_checks: Option<DeterministicChecks>,
    verifier_admission: Option<String>,
    exit: Option<GroupExit>,
    notes: Vec<String>,
}

impl GroupSession {
    /// 建群：校验目标、成员、异质性与 verifier 异族，钳制硬预算。
    pub fn create(
        id: impl Into<String>,
        goal: impl Into<String>,
        roles: Vec<GroupRole>,
        limits: GroupLimits,
    ) -> Result<Self, GroupError> {
        let id = id.into();
        let goal = goal.into();
        if goal.trim().is_empty() {
            return Err(GroupError::EmptyGoal);
        }
        if roles.len() > HARD_MAX_MEMBERS {
            return Err(GroupError::TooManyMembers {
                count: roles.len(),
                limit: HARD_MAX_MEMBERS,
            });
        }
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        for role in &roles {
            if !seen.insert(role.id.as_str()) {
                return Err(GroupError::DuplicateRole(role.id.clone()));
            }
        }
        if !roles.iter().any(|role| role.kind == GroupRoleKind::Manager) {
            return Err(GroupError::ManagerRequired);
        }
        if !roles.iter().any(|role| role.kind == GroupRoleKind::Actor) {
            return Err(GroupError::ActorRequired);
        }
        validate_heterogeneity(&roles)?;
        let (limits, clamp_notes) = limits.clamped();
        let mut notes = vec![format!(
            "星型拓扑：manager 枢纽 1 个，成员 {} 个；交接只传结构化四件，上限 {} token",
            roles.len(),
            limits.max_handoff_tokens
        )];
        notes.extend(clamp_notes);
        Ok(Self {
            id,
            goal,
            roles,
            limits,
            turns: Vec::new(),
            evidence_seen: BTreeSet::new(),
            no_new_evidence_streak: 0,
            tokens_used: 0,
            actor_tokens: 0,
            verifier_tokens: 0,
            verifier_turns: 0,
            deterministic_checks: None,
            verifier_admission: None,
            exit: None,
            notes,
        })
    }

    /// 群 id。
    pub fn id(&self) -> &str {
        &self.id
    }

    /// 群目标。
    pub fn goal(&self) -> &str {
        &self.goal
    }

    /// 成员。
    pub fn roles(&self) -> &[GroupRole] {
        &self.roles
    }

    /// 生效硬预算。
    pub fn limits(&self) -> &GroupLimits {
        &self.limits
    }

    /// 已记录轮次。
    pub fn turns(&self) -> &[TurnRecord] {
        &self.turns
    }

    /// 累计 token。
    pub fn tokens_used(&self) -> u64 {
        self.tokens_used
    }

    /// actor 侧 token（manager + actor）。
    pub fn actor_tokens(&self) -> u64 {
        self.actor_tokens
    }

    /// verifier token。
    pub fn verifier_tokens(&self) -> u64 {
        self.verifier_tokens
    }

    /// 是否已终止。
    pub fn exit(&self) -> Option<&GroupExit> {
        self.exit.as_ref()
    }

    /// 取角色。
    pub fn role(&self, id: &str) -> Option<&GroupRole> {
        self.roles.iter().find(|role| role.id == id)
    }

    /// 某角色已发言轮数。
    pub fn agent_turn_count(&self, id: &str) -> u32 {
        self.turns.iter().filter(|turn| turn.speaker == id).count() as u32
    }

    /// 某角色当前连续发言次数。
    pub fn consecutive_run(&self, id: &str) -> u32 {
        let mut run = 0u32;
        for turn in self.turns.iter().rev() {
            if turn.speaker == id {
                run = run.saturating_add(1);
            } else {
                break;
            }
        }
        run
    }

    /// verifier token 上限（actor 侧 token × 比例）。
    pub fn verifier_token_cap(&self) -> u64 {
        (u128::from(self.actor_tokens) * u128::from(self.limits.verifier_ratio_bp) / 10_000) as u64
    }

    /// 净节省（actor 侧 token − verifier token）；≤0 时不得据此放宽任何判定。
    pub fn net_savings(&self) -> i64 {
        net_saved(self.actor_tokens, self.verifier_tokens)
    }

    /// 群聊路径的标定状态：**恒为** [`CalibrationState::Uncalibrated`]。
    ///
    /// 没有实测标定报告就没有 `Calibrated` 的构造路径，因此
    /// [`auto_reuse_enabled`] 恒为 false，自动 bypass 在结构上不可达。
    pub fn calibration_state(&self) -> CalibrationState {
        CalibrationState::Uncalibrated
    }

    /// 是否允许自动 bypass（恒 false）。
    pub fn auto_bypass_allowed(&self) -> bool {
        auto_reuse_enabled(&self.calibration_state())
    }

    /// 用调用方提供的证据做复用裁决；未标定 ⇒ 恒为「仅推荐」。
    pub fn judge_reuse(&self, evidence: &QualityEvidence) -> ReuseVerdict {
        evaluate_with_calibration(&self.calibration_state(), evidence, &Policy::default())
    }

    /// 提交确定性检查并判定 verifier 准入。
    pub fn submit_deterministic_checks(
        &mut self,
        checks: DeterministicChecks,
    ) -> VerifierAdmission {
        let admission = self.compute_verifier_admission(&checks);
        self.verifier_admission = Some(match &admission {
            VerifierAdmission::Admitted { .. } => "admitted".to_string(),
            VerifierAdmission::Denied { code, .. } => code.clone(),
        });
        self.deterministic_checks = Some(checks);
        admission
    }

    fn compute_verifier_admission(&self, checks: &DeterministicChecks) -> VerifierAdmission {
        if !checks.all_green() {
            return VerifierAdmission::Denied {
                code: "deterministic_checks_failed".to_string(),
                reason: "编译 / 测试 / lint / 产物存在未全绿：不进入异质 verifier".to_string(),
            };
        }
        let Some(verifier) = self
            .roles
            .iter()
            .find(|role| role.kind == GroupRoleKind::Verifier)
        else {
            return VerifierAdmission::Denied {
                code: "no_verifier".to_string(),
                reason: "群里没有 verifier 角色".to_string(),
            };
        };
        if self.verifier_turns >= 1 {
            return VerifierAdmission::Denied {
                code: "verifier_already_used".to_string(),
                reason: "异质 verifier 只允许出场一次".to_string(),
            };
        }
        let cap = self.verifier_token_cap();
        if cap == 0 {
            return VerifierAdmission::Denied {
                code: "verifier_budget_zero".to_string(),
                reason: format!(
                    "actor 侧 token 为 {}，按 {}bp 折算的 verifier 上限为 0",
                    self.actor_tokens, self.limits.verifier_ratio_bp
                ),
            };
        }
        VerifierAdmission::Admitted {
            verifier: verifier.id.clone(),
            token_cap: cap,
        }
    }

    /// 选下一位发言人（确定性）并生成结构化交接。
    pub fn next_speaker(&mut self) -> Result<TurnGrant, GroupError> {
        if let Some(exit) = self.exit.clone() {
            return Err(GroupError::Exited(exit.as_str().to_string()));
        }
        if self.turns.len() as u32 >= self.limits.max_group_turns {
            self.exit = Some(GroupExit::TurnBudgetExhausted);
            return Err(GroupError::TurnBudgetExhausted(self.limits.max_group_turns));
        }
        if self.tokens_used >= self.limits.max_task_tokens {
            self.exit = Some(GroupExit::TokenBudgetExhausted);
            return Err(GroupError::TokenBudgetExhausted {
                requested: 0,
                used: self.tokens_used,
                limit: self.limits.max_task_tokens,
            });
        }
        let (speaker, reason_code, reason) = self.pick_speaker()?;
        let role = self
            .role(&speaker)
            .ok_or_else(|| GroupError::UnknownRole(speaker.clone()))?
            .clone();
        let handoff = self.build_handoff(&role)?;
        let handoff_tokens = handoff.token_estimate();
        Ok(TurnGrant {
            turn_index: self.turns.len() as u32,
            speaker,
            kind: role.kind,
            handoff,
            handoff_tokens,
            reason_code,
            reason,
            remaining_group_turns: self
                .limits
                .max_group_turns
                .saturating_sub(self.turns.len() as u32),
            remaining_tokens: self.limits.max_task_tokens.saturating_sub(self.tokens_used),
        })
    }

    fn eligible(&self, role: &GroupRole) -> Result<(), GroupError> {
        if self.agent_turn_count(&role.id) >= self.limits.max_agent_turns {
            return Err(GroupError::AgentTurnCapReached {
                role: role.id.clone(),
                limit: self.limits.max_agent_turns,
            });
        }
        let run = self.consecutive_run(&role.id);
        if run >= self.limits.max_consecutive_speaks {
            return Err(GroupError::RotationRequired {
                speaker: role.id.clone(),
                run,
            });
        }
        Ok(())
    }

    fn pick_speaker(&mut self) -> Result<(String, String, String), GroupError> {
        let manager = self
            .roles
            .iter()
            .find(|role| role.kind == GroupRoleKind::Manager)
            .ok_or(GroupError::ManagerRequired)?
            .clone();

        // 首轮必须由 manager 开场派活（星型枢纽）。
        if self.turns.is_empty() {
            self.eligible(&manager)?;
            return Ok((
                manager.id.clone(),
                "manager_opens".to_string(),
                "首轮由中心 manager 拆解目标并派活".to_string(),
            ));
        }

        // 验证前移：确定性检查全绿后，异质 verifier 优先出场一次。
        if self.verifier_admission.as_deref() == Some("admitted") && self.verifier_turns == 0 {
            if let Some(verifier) = self
                .roles
                .iter()
                .find(|role| role.kind == GroupRoleKind::Verifier)
                .cloned()
            {
                if self.eligible(&verifier).is_ok() {
                    return Ok((
                        verifier.id.clone(),
                        "verifier_admitted".to_string(),
                        "确定性检查全绿，异质 verifier 出场一次".to_string(),
                    ));
                }
            }
        }

        // actor 轮转：从上一位 actor 之后开始，按声明顺序取第一个合格者。
        let actor_ids: Vec<String> = self
            .roles
            .iter()
            .filter(|role| role.kind == GroupRoleKind::Actor)
            .map(|role| role.id.clone())
            .collect();
        let last_actor = self
            .turns
            .iter()
            .rev()
            .find(|turn| actor_ids.contains(&turn.speaker))
            .map(|turn| turn.speaker.clone());
        let start = last_actor
            .and_then(|id| actor_ids.iter().position(|item| *item == id))
            .map(|index| index + 1)
            .unwrap_or(0);
        let mut rotation_blocked = false;
        for offset in 0..actor_ids.len() {
            let id = &actor_ids[(start + offset) % actor_ids.len()];
            let Some(role) = self.role(id).cloned() else {
                continue;
            };
            match self.eligible(&role) {
                Ok(()) => {
                    return Ok((
                        role.id.clone(),
                        "actor_rotation".to_string(),
                        format!("actor 轮转：轮到 {id}"),
                    ))
                }
                Err(GroupError::RotationRequired { .. }) => rotation_blocked = true,
                Err(_) => {}
            }
        }

        // actor 全部不可用时回到 manager 收敛。
        match self.eligible(&manager) {
            Ok(()) => Ok((
                manager.id.clone(),
                "manager_converges".to_string(),
                "actor 全部不可用，由 manager 收敛裁决".to_string(),
            )),
            Err(GroupError::RotationRequired { .. })
            | Err(GroupError::AgentTurnCapReached { .. })
                if rotation_blocked =>
            {
                self.exit = Some(GroupExit::RotationBlocked);
                Err(GroupError::RotationRequired {
                    speaker: manager.id.clone(),
                    run: self.consecutive_run(&manager.id),
                })
            }
            Err(err) => {
                let role = match &err {
                    GroupError::AgentTurnCapReached { role, .. } => role.clone(),
                    _ => manager.id.clone(),
                };
                self.exit = Some(GroupExit::AgentTurnCapReached { role: role.clone() });
                Err(err)
            }
        }
    }

    fn build_handoff(&self, role: &GroupRole) -> Result<Handoff, GroupError> {
        let remaining_turns = self
            .limits
            .max_group_turns
            .saturating_sub(self.turns.len() as u32)
            .max(1);
        let remaining_tokens = self.limits.max_task_tokens.saturating_sub(self.tokens_used);
        let budget_tokens = remaining_tokens / u64::from(remaining_turns);
        let goal = format!("{}（群目标；本轮由 {} 承担）", self.goal.trim(), role.name);
        let output_format = match role.kind {
            GroupRoleKind::Manager => "给出本轮派活指令与收敛判据；逐条列出未收敛项".to_string(),
            GroupRoleKind::Actor => "给出结论 + 可核验证据 id + 未覆盖边界；不写散文".to_string(),
            GroupRoleKind::Verifier => "只输出通过 / 驳回与理由；不得复述 actor 结论".to_string(),
        };
        Handoff::new(
            goal,
            output_format,
            role.tool_domains.clone(),
            budget_tokens,
            self.limits.max_handoff_tokens,
        )
    }

    /// 记录一轮回报：校验轮次 / 换人 / token / verifier 预算，并更新终止条件。
    pub fn record_turn(&mut self, report: TurnReport) -> Result<TurnOutcome, GroupError> {
        if let Some(exit) = self.exit.clone() {
            return Err(GroupError::Exited(exit.as_str().to_string()));
        }
        let role = self
            .role(&report.speaker)
            .cloned()
            .ok_or_else(|| GroupError::UnknownRole(report.speaker.clone()))?;
        if self.turns.len() as u32 >= self.limits.max_group_turns {
            self.exit = Some(GroupExit::TurnBudgetExhausted);
            return Err(GroupError::TurnBudgetExhausted(self.limits.max_group_turns));
        }
        self.eligible(&role)?;

        if role.kind == GroupRoleKind::Verifier {
            if self.verifier_admission.as_deref() != Some("admitted") {
                return Err(GroupError::VerifierNotAdmitted(role.id.clone()));
            }
            let cap = self.verifier_token_cap();
            if report.tokens > cap {
                return Err(GroupError::VerifierOverBudget {
                    verifier: role.id.clone(),
                    requested: report.tokens,
                    cap,
                    actor: self.actor_tokens,
                    ratio: self.limits.verifier_ratio_bp,
                });
            }
        }

        let next_total = self.tokens_used.saturating_add(report.tokens);
        if next_total > self.limits.max_task_tokens {
            self.exit = Some(GroupExit::TokenBudgetExhausted);
            return Err(GroupError::TokenBudgetExhausted {
                requested: report.tokens,
                used: self.tokens_used,
                limit: self.limits.max_task_tokens,
            });
        }

        let mut new_evidence = 0u32;
        for id in &report.evidence {
            let trimmed = id.trim();
            if trimmed.is_empty() {
                continue;
            }
            if self.evidence_seen.insert(trimmed.to_string()) {
                new_evidence = new_evidence.saturating_add(1);
            }
        }
        if new_evidence == 0 {
            self.no_new_evidence_streak = self.no_new_evidence_streak.saturating_add(1);
        } else {
            self.no_new_evidence_streak = 0;
        }

        let index = self.turns.len() as u32;
        self.tokens_used = next_total;
        if role.kind == GroupRoleKind::Verifier {
            self.verifier_tokens = self.verifier_tokens.saturating_add(report.tokens);
            self.verifier_turns = self.verifier_turns.saturating_add(1);
        } else {
            self.actor_tokens = self.actor_tokens.saturating_add(report.tokens);
        }
        self.turns.push(TurnRecord {
            index,
            speaker: role.id.clone(),
            kind: role.kind,
            handoff_tokens: 0,
            tokens: report.tokens,
            new_evidence,
            tool_calls: report.tool_calls,
            summary: report.summary.clone(),
        });

        if self.no_new_evidence_streak >= self.limits.no_new_evidence_limit {
            self.exit = Some(GroupExit::NoNewEvidence);
        } else if self.tokens_used >= self.limits.max_task_tokens {
            self.exit = Some(GroupExit::TokenBudgetExhausted);
        } else if self.turns.len() as u32 >= self.limits.max_group_turns {
            self.exit = Some(GroupExit::TurnBudgetExhausted);
        }

        Ok(TurnOutcome {
            turn_index: index,
            new_evidence,
            tokens_used: self.tokens_used,
            exit: self.exit.clone(),
        })
    }

    /// 显式关闭群聊。
    pub fn close(&mut self) {
        self.exit = Some(GroupExit::Closed);
    }

    /// 快照（确定性：成员与轮次按记录顺序，证据为计数）。
    pub fn snapshot(&self) -> GroupSnapshot {
        GroupSnapshot {
            id: self.id.clone(),
            goal: self.goal.clone(),
            roles: self.roles.clone(),
            limits: self.limits.clone(),
            turns: self.turns.clone(),
            tokens_used: self.tokens_used,
            actor_tokens: self.actor_tokens,
            verifier_tokens: self.verifier_tokens,
            evidence_count: self.evidence_seen.len(),
            no_new_evidence_streak: self.no_new_evidence_streak,
            deterministic_checks: self.deterministic_checks.clone(),
            verifier_admission: self.verifier_admission.clone(),
            exit: self.exit.clone(),
            notes: self.notes.clone(),
        }
    }
}

/// 异质性校验：三者全同的角色不得共存；verifier 必须与每个 actor 异族。
pub fn validate_heterogeneity(roles: &[GroupRole]) -> Result<(), GroupError> {
    let mut seen: BTreeMap<(String, String, BTreeSet<String>), String> = BTreeMap::new();
    for role in roles {
        let key = role.fingerprint();
        if let Some(other) = seen.get(&key) {
            return Err(GroupError::HomogeneousRoles {
                a: other.clone(),
                b: role.id.clone(),
            });
        }
        seen.insert(key, role.id.clone());
    }
    let actors: Vec<&GroupRole> = roles
        .iter()
        .filter(|role| role.kind == GroupRoleKind::Actor)
        .collect();
    for verifier in roles
        .iter()
        .filter(|role| role.kind == GroupRoleKind::Verifier)
    {
        for actor in &actors {
            if verifier.family_key() == actor.family_key() {
                return Err(GroupError::VerifierSharesModelFamily {
                    verifier: verifier.id.clone(),
                    actor: actor.id.clone(),
                    family: verifier.family_key(),
                });
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::quality_gate::RejectReason;

    fn manager() -> GroupRole {
        GroupRole::new(
            "manager",
            "调度",
            GroupRoleKind::Manager,
            "anthropic",
            "你是中心 manager：只做派活与收敛。",
            vec!["plan".to_string(), "verdict".to_string()],
        )
    }

    fn actor(id: &str, family: &str, prompt: &str, domains: &[&str]) -> GroupRole {
        GroupRole::new(
            id,
            id,
            GroupRoleKind::Actor,
            family,
            prompt,
            domains.iter().map(|d| d.to_string()).collect(),
        )
    }

    fn verifier() -> GroupRole {
        GroupRole::new(
            "verifier",
            "验收",
            GroupRoleKind::Verifier,
            "google",
            "你是异质 verifier：只输出通过或驳回。",
            vec!["read".to_string(), "review".to_string()],
        )
    }

    fn session(roles: Vec<GroupRole>) -> GroupSession {
        GroupSession::create(
            "g1",
            "把登录页拆成可核验的三步",
            roles,
            GroupLimits::default(),
        )
        .expect("测试群应可建")
    }

    fn base_roles() -> Vec<GroupRole> {
        vec![
            manager(),
            actor(
                "coder",
                "anthropic",
                "你在自己的领地里写代码。",
                &["workspace"],
            ),
            actor(
                "researcher",
                "openai",
                "你只做检索与事实核对。",
                &["read", "web"],
            ),
            verifier(),
        ]
    }

    fn report(speaker: &str, evidence: &[&str], tokens: u64) -> TurnReport {
        TurnReport {
            speaker: speaker.to_string(),
            summary: format!("{speaker} 的结构化摘要"),
            evidence: evidence.iter().map(|e| e.to_string()).collect(),
            tokens,
            tool_calls: 1,
        }
    }

    #[test]
    fn identical_model_prompt_and_tools_are_rejected() {
        let twin_a = actor("a", "anthropic", "同一段 prompt", &["read"]);
        let twin_b = actor("b", "anthropic", "同一段 prompt", &["read"]);
        let err = GroupSession::create(
            "g",
            "目标",
            vec![manager(), twin_a, twin_b],
            GroupLimits::default(),
        )
        .expect_err("三者全同必须拒绝");
        assert_eq!(
            err,
            GroupError::HomogeneousRoles {
                a: "a".to_string(),
                b: "b".to_string()
            }
        );
    }

    #[test]
    fn same_prompt_but_different_tool_domain_is_heterogeneous() {
        let a = actor("a", "anthropic", "同一段 prompt", &["read"]);
        let b = actor("b", "anthropic", "同一段 prompt", &["workspace"]);
        GroupSession::create("g", "目标", vec![manager(), a, b], GroupLimits::default())
            .expect("工具集不同即可共存");
    }

    #[test]
    fn verifier_sharing_actor_model_family_is_rejected() {
        let bad = GroupRole::new(
            "verifier",
            "验收",
            GroupRoleKind::Verifier,
            "anthropic",
            "你是 verifier。",
            vec!["review".to_string()],
        );
        let err = GroupSession::create(
            "g",
            "目标",
            vec![
                manager(),
                actor("coder", "anthropic", "写代码。", &["workspace"]),
                bad,
            ],
            GroupLimits::default(),
        )
        .expect_err("verifier 与 actor 同族必须拒绝");
        assert!(matches!(err, GroupError::VerifierSharesModelFamily { .. }));
    }

    #[test]
    fn manager_only_formation_is_rejected_as_not_a_group() {
        let err = GroupSession::create("g", "目标", vec![manager()], GroupLimits::default())
            .expect_err("只有 manager 属于单 agent");
        assert_eq!(err, GroupError::ActorRequired);
    }

    #[test]
    fn missing_manager_is_rejected() {
        let err = GroupSession::create(
            "g",
            "目标",
            vec![actor("a", "anthropic", "p", &["read"])],
            GroupLimits::default(),
        )
        .expect_err("星型拓扑必须有枢纽");
        assert_eq!(err, GroupError::ManagerRequired);
    }

    #[test]
    fn handoff_over_hard_cap_is_rejected_not_truncated() {
        let long_goal = "目标".repeat(400);
        let err = Handoff::new(
            long_goal,
            "输出格式",
            vec!["read".to_string()],
            1000,
            HARD_MAX_HANDOFF_TOKENS,
        )
        .expect_err("超上限必须拒绝");
        assert!(matches!(err, GroupError::HandoffTooLarge { .. }));
    }

    #[test]
    fn handoff_carries_only_the_four_structured_parts() {
        let mut group = session(base_roles());
        let grant = group.next_speaker().expect("首轮可派发");
        let rendered = grant.handoff.render();
        assert!(rendered.contains("【目标】"));
        assert!(rendered.contains("【输出格式】"));
        assert!(rendered.contains("【工具边界】"));
        assert!(rendered.contains("【预算】"));
        group
            .record_turn(report(&grant.speaker, &["e1"], 100))
            .expect("可记录");
        let next = group.next_speaker().expect("第二轮可派发");
        assert!(
            !next.handoff.render().contains("结构化摘要"),
            "交接不得夹带上一轮原始产出"
        );
        assert!(next.handoff_tokens <= HARD_MAX_HANDOFF_TOKENS);
    }

    #[test]
    fn manager_opens_then_actors_rotate() {
        let mut group = session(base_roles());
        let first = group.next_speaker().expect("首轮");
        assert_eq!(first.speaker, "manager");
        assert_eq!(first.reason_code, "manager_opens");
        group.record_turn(report("manager", &["e0"], 10)).unwrap();
        let second = group.next_speaker().expect("第二轮");
        assert_eq!(second.speaker, "coder");
        group.record_turn(report("coder", &["e1"], 10)).unwrap();
        let third = group.next_speaker().expect("第三轮");
        assert_eq!(third.speaker, "researcher", "actor 按声明顺序轮转");
    }

    #[test]
    fn group_turn_cap_of_twelve_terminates() {
        let mut group = session(base_roles());
        let mut turns = 0u32;
        while let Ok(grant) = group.next_speaker() {
            group
                .record_turn(report(&grant.speaker, &[&format!("ev-{turns}")], 10))
                .expect("记录应成功");
            turns += 1;
            assert!(turns <= HARD_MAX_GROUP_TURNS, "总轮次不得超过硬上限");
        }
        assert_eq!(turns, HARD_MAX_GROUP_TURNS);
        assert_eq!(group.exit(), Some(&GroupExit::TurnBudgetExhausted));
    }

    #[test]
    fn per_agent_cap_of_six_is_enforced() {
        let mut group = session(base_roles());
        // manager 开场后 actor 按声明顺序轮转（见 `manager_opens_then_actors_rotate`），
        // 12 轮内任何角色都不得超过 6 轮；第 13 次派发必须终止。
        for index in 0..HARD_MAX_GROUP_TURNS {
            let grant = group.next_speaker().expect("轮次未超限");
            group
                .record_turn(report(&grant.speaker, &[&format!("e{index}")], 10))
                .expect("记录应成功");
        }
        assert!(group.agent_turn_count("coder") <= HARD_MAX_AGENT_TURNS);
        assert!(group.agent_turn_count("researcher") <= HARD_MAX_AGENT_TURNS);
        assert!(group.agent_turn_count("manager") <= HARD_MAX_AGENT_TURNS);
        let err = group.next_speaker().expect_err("群轮次到上限后必须终止");
        // 第 12 轮入账时群已终止（exit 已写），因此这里既可能是预算错误，也可能是 Exited。
        assert!(
            matches!(
                err,
                GroupError::TurnBudgetExhausted(_)
                    | GroupError::AgentTurnCapReached { .. }
                    | GroupError::Exited(_)
            ),
            "第 13 次派发必须终止，实际：{err:?}"
        );
        assert_eq!(group.exit(), Some(&GroupExit::TurnBudgetExhausted));
    }

    #[test]
    fn two_consecutive_turns_without_new_evidence_terminate() {
        let mut group = session(base_roles());
        let first = group.next_speaker().unwrap();
        group
            .record_turn(report(&first.speaker, &["e1"], 10))
            .unwrap();
        let second = group.next_speaker().unwrap();
        let outcome = group
            .record_turn(report(&second.speaker, &["e1"], 10))
            .unwrap();
        assert_eq!(outcome.new_evidence, 0, "重复证据 id 不算新证据");
        assert_eq!(outcome.exit, None);
        let third = group.next_speaker().unwrap();
        let outcome = group
            .record_turn(report(&third.speaker, &[], 10))
            .expect("第二轮无新证据仍可记录");
        assert_eq!(outcome.exit, Some(GroupExit::NoNewEvidence));
        assert!(matches!(group.next_speaker(), Err(GroupError::Exited(_))));
    }

    #[test]
    fn same_agent_cannot_speak_three_times_in_a_row() {
        let mut group = session(vec![
            manager(),
            actor("coder", "anthropic", "写代码。", &["workspace"]),
        ]);
        // 同一 agent 连续 2 次是允许的上限，第 3 次必须强制换人。
        group.record_turn(report("manager", &["e0"], 1)).unwrap();
        group.record_turn(report("manager", &["e1"], 1)).unwrap();
        let err = group
            .record_turn(report("manager", &["e2"], 1))
            .expect_err("第三次连续发言必须被拒");
        assert!(matches!(err, GroupError::RotationRequired { .. }));
    }

    #[test]
    fn token_budget_exhaustion_terminates_and_refuses_the_turn() {
        let limits = GroupLimits {
            max_task_tokens: 100,
            ..GroupLimits::default()
        };
        let mut group = GroupSession::create("g", "目标", base_roles(), limits).expect("可建群");
        group.record_turn(report("manager", &["e0"], 60)).unwrap();
        let err = group
            .record_turn(report("coder", &["e1"], 60))
            .expect_err("超 token 上限必须拒绝");
        assert!(matches!(err, GroupError::TokenBudgetExhausted { .. }));
        assert_eq!(group.exit(), Some(&GroupExit::TokenBudgetExhausted));
        assert_eq!(group.turns().len(), 1, "被拒的轮次不得入账");
    }

    #[test]
    fn verifier_requires_green_deterministic_checks() {
        let mut group = session(base_roles());
        group
            .record_turn(report("manager", &["e0"], 1_000))
            .unwrap();
        let denied = group.submit_deterministic_checks(DeterministicChecks {
            compile: true,
            test: false,
            lint: true,
            artifacts_present: true,
            source: "caller".to_string(),
        });
        assert!(matches!(denied, VerifierAdmission::Denied { .. }));
        let err = group
            .record_turn(report("verifier", &["v1"], 10))
            .expect_err("未准入的 verifier 不得出场");
        assert_eq!(err, GroupError::VerifierNotAdmitted("verifier".to_string()));
    }

    #[test]
    fn verifier_budget_is_thirty_percent_of_actor_tokens() {
        let mut group = session(base_roles());
        group
            .record_turn(report("manager", &["e0"], 1_000))
            .unwrap();
        let admission = group.submit_deterministic_checks(DeterministicChecks {
            compile: true,
            test: true,
            lint: true,
            artifacts_present: true,
            source: "caller".to_string(),
        });
        assert_eq!(
            admission,
            VerifierAdmission::Admitted {
                verifier: "verifier".to_string(),
                token_cap: 300
            }
        );
        let grant = group.next_speaker().expect("verifier 优先出场");
        assert_eq!(grant.speaker, "verifier");
        let err = group
            .record_turn(report("verifier", &["v1"], 301))
            .expect_err("超过 30% 必须拒绝");
        assert!(matches!(err, GroupError::VerifierOverBudget { .. }));
        group
            .record_turn(report("verifier", &["v1"], 300))
            .expect("等于上限可记录");
        assert_eq!(group.verifier_tokens(), 300);
    }

    #[test]
    fn verifier_budget_zero_when_actor_side_has_no_tokens() {
        let mut group = session(base_roles());
        let admission = group.submit_deterministic_checks(DeterministicChecks {
            compile: true,
            test: true,
            lint: true,
            artifacts_present: true,
            source: "caller".to_string(),
        });
        assert!(matches!(
            admission,
            VerifierAdmission::Denied { code, .. } if code == "verifier_budget_zero"
        ));
    }

    #[test]
    fn verifier_may_only_speak_once() {
        let mut group = session(base_roles());
        group
            .record_turn(report("manager", &["e0"], 1_000))
            .unwrap();
        group.submit_deterministic_checks(DeterministicChecks {
            compile: true,
            test: true,
            lint: true,
            artifacts_present: true,
            source: "caller".to_string(),
        });
        group.record_turn(report("verifier", &["v1"], 100)).unwrap();
        let second = group.submit_deterministic_checks(DeterministicChecks {
            compile: true,
            test: true,
            lint: true,
            artifacts_present: true,
            source: "caller".to_string(),
        });
        assert!(matches!(
            second,
            VerifierAdmission::Denied { code, .. } if code == "verifier_already_used"
        ));
    }

    #[test]
    fn group_never_auto_bypasses_and_stays_uncalibrated() {
        let mut group = session(base_roles());
        group
            .record_turn(report("manager", &["e0"], 1_000))
            .unwrap();
        assert!(!group.auto_bypass_allowed());
        assert_eq!(group.calibration_state(), CalibrationState::Uncalibrated);
        let mut evidence = QualityEvidence::healthy();
        evidence.saved_tokens = 1_000_000;
        evidence.reuse_q_bp = 10_000;
        let verdict = group.judge_reuse(&evidence);
        assert!(matches!(verdict, ReuseVerdict::RecommendOnly { .. }));
        assert_eq!(
            group.judge_reuse(&evidence),
            ReuseVerdict::RecommendOnly {
                reason: RejectReason::CalibrationPending
            }
        );
    }

    #[test]
    fn net_savings_is_reported_and_never_flips_calibration() {
        let mut group = session(base_roles());
        group.record_turn(report("manager", &["e0"], 100)).unwrap();
        group.submit_deterministic_checks(DeterministicChecks {
            compile: true,
            test: true,
            lint: true,
            artifacts_present: true,
            source: "caller".to_string(),
        });
        group.record_turn(report("verifier", &["v1"], 30)).unwrap();
        assert_eq!(group.net_savings(), 70);
        assert!(!group.auto_bypass_allowed());
        assert_eq!(group.calibration_state(), CalibrationState::Uncalibrated);
    }

    #[test]
    fn limits_above_hard_caps_are_clamped_with_notes() {
        let (limits, notes) = GroupLimits {
            max_group_turns: 99,
            max_agent_turns: 99,
            max_task_tokens: 0,
            max_handoff_tokens: 9_999,
            no_new_evidence_limit: 9,
            max_consecutive_speaks: 9,
            verifier_ratio_bp: 10_000,
        }
        .clamped();
        assert_eq!(limits.max_group_turns, HARD_MAX_GROUP_TURNS);
        assert_eq!(limits.max_agent_turns, HARD_MAX_AGENT_TURNS);
        assert_eq!(limits.max_handoff_tokens, HARD_MAX_HANDOFF_TOKENS);
        assert_eq!(limits.no_new_evidence_limit, HARD_MAX_NO_NEW_EVIDENCE);
        assert_eq!(limits.max_consecutive_speaks, HARD_MAX_CONSECUTIVE_SPEAKS);
        assert_eq!(limits.verifier_ratio_bp, HARD_MAX_VERIFIER_RATIO_BP);
        assert_eq!(limits.max_task_tokens, DEFAULT_MAX_TASK_TOKENS);
        assert_eq!(notes.len(), 7, "每一处钳制都要留理由");
    }

    #[test]
    fn duplicate_role_ids_are_rejected() {
        let err = GroupSession::create(
            "g",
            "目标",
            vec![
                manager(),
                actor("coder", "anthropic", "p1", &["read"]),
                actor("coder", "openai", "p2", &["web"]),
            ],
            GroupLimits::default(),
        )
        .expect_err("重复 id 必须拒绝");
        assert_eq!(err, GroupError::DuplicateRole("coder".to_string()));
    }

    #[test]
    fn snapshot_is_stable_for_the_same_state() {
        let mut group = session(base_roles());
        group.record_turn(report("manager", &["e0"], 10)).unwrap();
        let a = serde_json::to_string(&group.snapshot()).unwrap();
        let b = serde_json::to_string(&group.snapshot()).unwrap();
        assert_eq!(a, b, "同一状态快照必须逐字节一致");
    }

    #[test]
    fn closing_a_group_stops_further_dispatch() {
        let mut group = session(base_roles());
        group.close();
        assert_eq!(group.exit(), Some(&GroupExit::Closed));
        assert!(matches!(group.next_speaker(), Err(GroupError::Exited(_))));
        assert!(matches!(
            group.record_turn(report("manager", &["e0"], 1)),
            Err(GroupError::Exited(_))
        ));
    }

    #[test]
    fn unknown_speaker_is_an_error_not_a_silent_noop() {
        let mut group = session(base_roles());
        assert_eq!(
            group.record_turn(report("ghost", &["e0"], 1)),
            Err(GroupError::UnknownRole("ghost".to_string()))
        );
    }

    #[test]
    fn token_estimate_is_deterministic() {
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(estimate_tokens("abcd"), 1);
        assert_eq!(estimate_tokens("abcde"), 2);
        assert_eq!(estimate_tokens("中文"), 2);
        assert_eq!(estimate_tokens("中文abcd"), 3);
    }
}
