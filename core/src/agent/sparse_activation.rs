//! 稀疏激活式能力路由（Sparse Activation Router）。
//!
//! # 为什么需要
//!
//! 本机实测（2026-11-03，`~/.marguerite/sessions.db` + DeepSeek 词表精确计数）：
//! 技能目录 258 个，提示里截断列 60 个（1895 token），全量索引 8751 token
//! （96 字摘要口径；完整正文 20453 token）；但 368 个真实会话里 `use_skill`
//! 调用 **0 次**。工具侧同样长尾：8768 条消息里只有 224 条工具调用、15 种工具
//! （其中 14 种是真实注册工具，另 1 种是内部发现器），`shell_exec` 占 126 条。
//! 也就是说，绝大多数能力说明每轮都在付 token，却从未被唤醒。
//!
//! # 分层
//!
//! - **常驻核心（always-on）**：安全/审批/可靠性/身份约束，以及执行回路必需的
//!   基础工具（读、写、补丁、命令、技能检索/加载）。这些**永远**进入提示，不接受
//!   top-k 竞争，也不能被预算守卫挤掉。
//! - **按需专家（top-k）**：其余技能、工具、MCP 描述。按任务相关性、历史使用、
//!   命中率与探索加分排序，只取前 k 个。
//!
//! # 稳定性取舍（关键约束）
//!
//! 路由**不逐轮重算**。同一会话内，任务类别与候选集合不变时复用上一次决策
//! （`frozen = true`），因此多轮工具回路、连续追问都不会让技能说明换一批。
//! 只有三个真实的阶段边界才允许重选：
//!
//! 1. **开场**：会话第一次路由；
//! 2. **任务类型切换**：粗粒度任务类别变化（代码/调研/办公/数据/桌面/媒体…）；
//! 3. **失败后重规划**：熔断/需要重规划时显式 `request_replan`。
//!
//! 这个取舍是刻意的：DeepSeek 的前缀缓存按 128 token 块对齐，技能说明换一批
//! 会让稳定前缀从该段起整段失效；用“每轮更精准”换“每轮缓存归零”是亏的。
//!
//! # 反坍缩
//!
//! 每个能力记录 `calls / successes / selections / day_calls`。选择分：
//!
//! ```text
//! score = 3.0 * relevance
//!       + 0.5 * usage(calls)
//!       + 0.8 * hit_rate
//!       + 0.6 * UCB(selections)      // 只影响“选谁”，不进入提示文本
//! ```
//!
//! `UCB = sqrt(ln(total_selections + 2) / (selections + 1))`。长期不被选中的
//! 能力探索分更高，但**只有相关性过阈值的候选**才有资格被探索选中；探索分
//! 不会写进提示，也不影响被选中能力在提示里的顺序/权重（渲染按名称排序）。
//!
//! # 可解释
//!
//! 每次决策记录：选中项及四项分数、排除项及原因（`low_relevance` / `top_k_cut`）、
//! 候选数、选中/省略 token。RPC `capability.router.report` 按会话查询，
//! `capability.router.usage` 给出 30 天使用分布与零调用清单。

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// 技能 top-k 默认上限。257 个技能里只唤醒最相关的 10 个。
pub const TOP_K_SKILLS: usize = 10;
/// 工具 top-k 默认上限。常驻核心工具不计入这个数。
pub const TOP_K_TOOLS: usize = 6;

const RELEVANCE_WEIGHT: f64 = 3.0;
const USAGE_WEIGHT: f64 = 0.5;
const HIT_RATE_WEIGHT: f64 = 0.8;
const EXPLORATION_WEIGHT: f64 = 0.6;
/// 相关性低于此值的候选没有资格进入 top-k（探索分不能把完全无关的能力塞进来）。
const MIN_RELEVANCE: f64 = 0.12;
/// 每个会话保留的决策历史条数。
const SESSION_HISTORY_LIMIT: usize = 8;
/// 统计文件保留的天数（略大于 30，给 30 天窗口留余量）。
const STATS_RETENTION_DAYS: i64 = 35;

/// 开关名：默认开启；`0/false/off` 是显式逃生阀，不是灰度默认关闭。
pub const FEATURE_ENV: &str = "MARGUERITE_FEATURE_SPARSE_ACTIVATION";

/// 安全/审批/可靠性/身份约束的常驻引用。
///
/// 这些正文由既有静态提示段（M2 五段契约 / 工具规则 / 人设）承载，本路由器
/// 不改写它们的正文，只在决策里显式记账「它们不会被 top-k 挤掉」。
pub const ALWAYS_ON_CONSTRAINTS: &[&str] = &[
    "constraint.security",
    "constraint.approval",
    "constraint.reliability",
    "constraint.identity",
];

/// 执行回路必需的基础工具：常驻，不参与 top-k 竞争。
///
/// 读写编辑、目录感知、命令执行，技能三件套（枚举/检索/加载），以及
/// **对外伸手执行**的三条主干：终端会话、SSH 远端执行、桌面键鼠/屏幕。
///
/// 后三条曾只走 top-k：任务描述没命中「终端/SSH/桌面」这类词时，模型看得到
/// 目录里的名字却调不动（`TOOL_SCHEMA_NOT_LOADED`），必须自己先「发现」一步。
/// 这与「主智能体全局掌控、对外伸手」的目标直接冲突——能力不该靠模型先想到
/// 去发现才存在，所以提升为常驻。
///
/// `apply_patch`/`grep`/`code_exec`/`reuse_search`/`browser` 仍按真实调用与
/// 失败代价降级为 top-k（见 `docs/design/2026-11-03-sparse-routing.md`）。
///
/// 常驻面 15 + top-6 = 21，正好顶到 `MAX_INITIAL_TOOLS`（21）但不超
/// （发现器是轻量附加项，按既有口径不计入该上限；legacy 固定面同样是 21 条真实
/// 工具 + 1 个发现器）。首轮 token 实测见
/// `tool_schema::tests::first_round_face_with_ocr_screen_is_within_budget`。
/// 三条对外执行主干（terminal/ssh_exec/computer_use）schema 源码字面量合计
/// 5,287 字符，按 `estimate_tool_schema_tokens` 口径约 2,499 token（含 Rust 语法
/// 噪声，实际序列化只会更低）；默认 64k 上下文的 1/4 预算是 16,384 token。
pub const CORE_TOOL_NAMES: &[&str] = &[
    "read_file",
    "write_file",
    // 大文件分段写入的唯一追加入口：模型一次 write_file 只能稳定产出约 8k 字符，
    // 超过就会被上游截断。它若被 top-k 漏掉，HTML/CSS/长文档只能写出半截。
    "append_file",
    "str_replace_editor",
    "list_dir",
    "shell_exec",
    "terminal",
    "ssh_exec",
    "computer_use",
    "list_skills",
    "search_skills",
    "use_skill",
    // 工作台控制面（2026-11-13）：会话 / 任务队列 / 治理。
    //
    // 这三条与上面「文件、终端、桌面、技能」同性质：不是某类任务才用得上的领域
    // 工具，而是**每一轮都可能被要求**的入口。放进 top-k 靠语义相似度碰运气，
    // 真实后果是「用户说停掉那个跑飞的任务」，模型答「我没有这个能力」。
    //
    // 只常驻这三条而非全部六个控制面工具：项目/定时/注册表属于专项动作，
    // 由 top-k 与发现器按需给出，否则常驻面会从 11 涨到 17，把首轮 schema 预算
    // 挤掉真正按任务需要的工具。
    "workbench_session",
    "workbench_task",
    "workbench_govern",
];

/// 是否为常驻核心工具。
pub fn is_core_tool(name: &str) -> bool {
    CORE_TOOL_NAMES.contains(&name)
}

/// 是否为常驻核心技能：安全/审批/可靠性/合规类技能永远保留。
///
/// 判据用名字与描述里的稳定关键词，不猜“重要不重要”；不命中就进 top-k。
pub fn is_core_skill(name: &str, description: &str) -> bool {
    let name = name.to_lowercase();
    let desc = description.to_lowercase();
    const NAME_CUES: &[&str] = &[
        "security", "safety", "guard", "approval", "policy", "reliab", "verify", "scanner",
    ];
    const NAME_AUX: &[&str] = &["audit", "check", "scan", "review"];
    const DESC_CUES: &[&str] = &["安全", "审批", "可靠性", "合规", "护栏"];
    let name_signal = NAME_CUES.iter().any(|cue| name.contains(cue));
    // 描述里的“安全”太泛（云存储也常提数据安全），必须叠加名字里的审查类词根，
    // 否则会把 tencentcloud-cos 这类普通技能误列常驻。
    let desc_signal = DESC_CUES.iter().any(|cue| desc.contains(cue))
        && NAME_AUX.iter().any(|cue| name.contains(cue));
    name_signal || desc_signal
}

/// 开关读取点（`scripts/setting-readpoints.json` 的 wired 证据）。
pub fn enabled() -> bool {
    std::env::var(FEATURE_ENV)
        .map(|raw| !matches!(raw.trim(), "0" | "false" | "off" | "no"))
        .unwrap_or(true)
}

/// 能力类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityKind {
    Skill,
    Tool,
    Mcp,
    Expert,
}

impl CapabilityKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Skill => "skill",
            Self::Tool => "tool",
            Self::Mcp => "mcp",
            Self::Expert => "expert",
        }
    }
}

/// 路由候选：技能/工具/MCP/专家的统一视图。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Candidate {
    /// 全局唯一 id：`skill:name` / `tool:name` / `mcp:name` / `expert:role`。
    pub id: String,
    pub kind: CapabilityKind,
    /// 展示名（技能名/工具名）。
    pub title: String,
    pub description: String,
    /// 常驻核心：永远选中。
    pub always_on: bool,
    /// 进入提示的估算 token（只用于预算/报告，不参与打分）。
    pub estimated_tokens: usize,
    /// 检索标签（意图词、工具分类词、描述分词）。
    pub tags: Vec<String>,
}

impl Candidate {
    /// 技能候选：核心判定由 [`is_core_skill`] 决定。
    pub fn skill(name: &str, description: &str) -> Self {
        let mut tags = tokenize(name);
        tags.extend(tokenize(description));
        Self {
            id: format!("skill:{name}"),
            kind: CapabilityKind::Skill,
            title: name.to_string(),
            description: description.to_string(),
            always_on: is_core_skill(name, description),
            estimated_tokens: estimated_tokens(&format!("- `{name}` — {description}\n")),
            tags,
        }
    }

    /// 工具候选：核心工具由 [`is_core_tool`] 强制常驻；其余按 top-k。
    pub fn tool(name: &str, description: &str) -> Self {
        let mut tags = tokenize(name);
        tags.extend(tool_tags(name));
        tags.extend(tokenize(description));
        Self {
            id: format!("tool:{name}"),
            kind: CapabilityKind::Tool,
            title: name.to_string(),
            description: description.to_string(),
            always_on: is_core_tool(name),
            estimated_tokens: estimated_tokens(&format!("{name} {description}")),
            tags,
        }
    }
}

/// 单个候选的打分明细（可解释记录用）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScoredCapability {
    pub id: String,
    pub kind: CapabilityKind,
    pub score: f64,
    pub relevance: f64,
    pub usage: f64,
    pub hit_rate: f64,
    pub exploration: f64,
    /// 人类可读理由：命中词、核心原因、探索状态等。
    pub reason: String,
}

/// 被排除的候选及原因。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExcludedCapability {
    pub id: String,
    pub kind: CapabilityKind,
    pub score: f64,
    pub relevance: f64,
    /// `low_relevance` / `top_k_cut`。
    pub reason: String,
}

/// 一次路由决策（会话内稳定）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RouteDecision {
    pub session: String,
    /// `opening` / `task_switch` / `replan` / `catalog_changed`。
    pub phase: String,
    /// 本次是复用上一次决策（没有重算）。
    pub frozen: bool,
    pub revision: u64,
    pub task_class: String,
    /// 兼容字段：单列表路由时等于 `top_k_tools`。
    pub top_k: usize,
    pub top_k_tools: usize,
    pub top_k_skills: usize,
    pub candidate_count: usize,
    /// 常驻核心：4 条约束引用 + 核心候选 id。
    pub always_on: Vec<String>,
    pub selected: Vec<ScoredCapability>,
    pub excluded: Vec<ExcludedCapability>,
    pub selected_tokens: usize,
    pub available_tokens: usize,
    pub omitted_tokens: usize,
    pub decided_at_ms: u64,
}

/// 单次混合决策的消费视图：同一次 `route_mixed` 同时给出工具与技能。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ActivationDecision {
    pub decision: RouteDecision,
    /// 选中工具名（去掉 `tool:` 前缀），按决策顺序。
    pub selected_tools: Vec<String>,
    /// 选中技能名（去掉 `skill:` 前缀），按决策顺序。
    pub selected_skills: Vec<String>,
}

impl ActivationDecision {
    fn from_decision(decision: RouteDecision) -> Self {
        let selected_tools = decision
            .selected
            .iter()
            .filter_map(|item| item.id.strip_prefix("tool:").map(str::to_string))
            .collect();
        let selected_skills = decision
            .selected
            .iter()
            .filter_map(|item| item.id.strip_prefix("skill:").map(str::to_string))
            .collect();
        Self {
            decision,
            selected_tools,
            selected_skills,
        }
    }
}

/// 选择预算：单列表路由（技能或工具）或混合路由（每种 kind 各自的 top-k）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SelectionBudget {
    Uniform(usize),
    PerKind { tools: usize, skills: usize },
}

impl SelectionBudget {
    fn tool_limit(self) -> usize {
        match self {
            Self::Uniform(k) | Self::PerKind { tools: k, .. } => k,
        }
    }

    fn skill_limit(self) -> usize {
        match self {
            Self::Uniform(k) | Self::PerKind { skills: k, .. } => k,
        }
    }

    fn is_mixed(self) -> bool {
        matches!(self, Self::PerKind { .. })
    }
}

impl RouteDecision {
    /// 选中项 id（核心在前、其余按分数；渲染时应再按名称排序）。
    pub fn selected_ids(&self) -> Vec<String> {
        self.selected.iter().map(|item| item.id.clone()).collect()
    }

    /// 某个候选是否被选中。
    pub fn contains(&self, id: &str) -> bool {
        self.selected.iter().any(|item| item.id == id)
    }
}

/// 决策历史摘要（避免为每个会话保留 N 份完整 257 项排除表）。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DecisionSummary {
    pub revision: u64,
    pub phase: String,
    pub task_class: String,
    pub selected: Vec<String>,
    pub candidate_count: usize,
    pub selected_tokens: usize,
    pub excluded_counts: BTreeMap<String, usize>,
    pub decided_at_ms: u64,
}

impl From<&RouteDecision> for DecisionSummary {
    fn from(decision: &RouteDecision) -> Self {
        let mut excluded_counts: BTreeMap<String, usize> = BTreeMap::new();
        for item in &decision.excluded {
            *excluded_counts.entry(item.reason.clone()).or_default() += 1;
        }
        Self {
            revision: decision.revision,
            phase: decision.phase.clone(),
            task_class: decision.task_class.clone(),
            selected: decision.selected_ids(),
            candidate_count: decision.candidate_count,
            selected_tokens: decision.selected_tokens,
            excluded_counts,
            decided_at_ms: decision.decided_at_ms,
        }
    }
}

/// 单个能力的持久统计。
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct CapabilityStat {
    calls: u64,
    successes: u64,
    selections: u64,
    last_used_ms: Option<u64>,
    last_selected_ms: Option<u64>,
    /// UTC 日期（`YYYY-MM-DD`）→ 调用次数。
    day_calls: BTreeMap<String, u64>,
    /// UTC 日期 → 成功次数。
    day_successes: BTreeMap<String, u64>,
}

/// 统计文件。
#[derive(Clone, Debug, Serialize, Deserialize)]
struct StatsFile {
    schema: u32,
    stats: BTreeMap<String, CapabilityStat>,
}

impl Default for StatsFile {
    fn default() -> Self {
        Self {
            schema: 1,
            stats: BTreeMap::new(),
        }
    }
}

/// 会话级冻结状态。
#[derive(Debug)]
struct SessionRoute {
    task_class: String,
    budget: SelectionBudget,
    candidate_fingerprint: u64,
    revision: u64,
    replan_pending: bool,
    decision: RouteDecision,
    history: VecDeque<DecisionSummary>,
    /// 这份决策被多少轮复用（含首次），以及最后一轮是否命中冻结。
    served_count: u64,
    last_served_ms: u64,
    last_served_frozen: bool,
    /// 是否由混合路由产生；只有混合决策才能被技能目录直接读取。
    mixed: bool,
}

/// 路由器内部可变状态。
#[derive(Debug)]
struct RouterInner {
    stats: StatsFile,
    total_selections: u64,
    sessions: BTreeMap<String, SessionRoute>,
}

/// 进程级路由器（也可用 [`CapabilityRouter::new`] 建隔离实例做测试）。
#[derive(Debug)]
pub struct CapabilityRouter {
    stats_path: PathBuf,
    inner: Mutex<RouterInner>,
}

impl CapabilityRouter {
    /// 创建路由器：启动时读一次统计文件；文件损坏时如实降级为空统计（不 panic）。
    pub fn new(stats_path: PathBuf) -> Self {
        let stats = load_stats(&stats_path).unwrap_or_default();
        Self {
            stats_path,
            inner: Mutex::new(RouterInner {
                stats,
                total_selections: 0,
                sessions: BTreeMap::new(),
            }),
        }
    }

    /// 进程级实例：统计落 `config_dir/capability_router_stats.json`。
    pub fn global() -> &'static Self {
        static GLOBAL: OnceLock<CapabilityRouter> = OnceLock::new();
        GLOBAL.get_or_init(|| {
            #[cfg(test)]
            let path = std::env::temp_dir().join(format!(
                "marguerite-capability-router-test-{}.json",
                std::process::id()
            ));
            #[cfg(not(test))]
            let path = crate::persistence::config::Config::config_dir()
                .join("capability_router_stats.json");
            Self::new(path)
        })
    }

    /// 对一组候选做会话级路由（单列表；保留给旧调用与守卫测试）。
    ///
    /// 同一 `session` + 同一任务类别 + 同一候选指纹 + 同一预算 → 返回冻结决策，
    /// **不重算、不改变 revision**。阶段边界才重算。
    pub fn route(
        &self,
        session: &str,
        task_text: &str,
        candidates: &[Candidate],
        top_k: usize,
    ) -> RouteDecision {
        self.route_impl(
            session,
            task_text,
            candidates,
            SelectionBudget::Uniform(top_k.min(64)),
        )
    }

    /// 单次混合决策：同一 `route` 调用同时产出工具与技能，不再跑 `session#tools` 第二次路由。
    pub fn route_mixed(
        &self,
        session: &str,
        task_text: &str,
        tools: &[Candidate],
        skills: &[Candidate],
        top_k_tools: usize,
        top_k_skills: usize,
    ) -> ActivationDecision {
        let budget = SelectionBudget::PerKind {
            tools: top_k_tools.min(64),
            skills: top_k_skills.min(64),
        };
        let mut combined = Vec::with_capacity(tools.len() + skills.len());
        combined.extend_from_slice(tools);
        combined.extend_from_slice(skills);
        let decision = self.route_impl(session, task_text, &combined, budget);
        ActivationDecision::from_decision(decision)
    }

    /// 读取当前阶段已冻结的混合决策（技能目录用；不再重算、不增加 served_count）。
    ///
    /// 只有 `route_mixed` 产生的决策可被读取；旧 `route` 或阶段已变化时返回 None，
    /// 调用方应回退到一次 `route_mixed`。
    pub fn activation(&self, session: &str, task_text: &str) -> Option<ActivationDecision> {
        let task_class = TaskClass::classify(task_text);
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let route = inner.sessions.get(session)?;
        if !route.mixed
            || route.replan_pending
            || route.task_class != task_class.as_str()
        {
            return None;
        }
        Some(ActivationDecision::from_decision(route.decision.clone()))
    }

    fn route_impl(
        &self,
        session: &str,
        task_text: &str,
        candidates: &[Candidate],
        budget: SelectionBudget,
    ) -> RouteDecision {
        let task_class = TaskClass::classify(task_text);
        let fingerprint = candidate_fingerprint(candidates);
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());

        if let Some(existing) = inner.sessions.get(session) {
            let same_phase = existing.task_class == task_class.as_str()
                && existing.budget == budget
                && existing.candidate_fingerprint == fingerprint
                && !existing.replan_pending;
            if same_phase {
                let mut decision = existing.decision.clone();
                decision.frozen = true;
                let now = now_ms();
                if let Some(route) = inner.sessions.get_mut(session) {
                    route.served_count = route.served_count.saturating_add(1);
                    route.last_served_ms = now;
                    route.last_served_frozen = true;
                }
                return decision;
            }
        }

        let previous_class = inner
            .sessions
            .get(session)
            .map(|route| route.task_class.clone());
        let phase = if previous_class.is_none() {
            "opening"
        } else if inner
            .sessions
            .get(session)
            .is_some_and(|route| route.replan_pending)
        {
            "replan"
        } else if previous_class.as_deref() == Some(task_class.as_str()) {
            "catalog_changed"
        } else {
            "task_switch"
        };
        let revision = inner
            .sessions
            .get(session)
            .map_or(1, |route| route.revision.saturating_add(1));

        let mut decision = compute_decision(
            &inner,
            session,
            phase,
            revision,
            task_class,
            task_text,
            budget,
            candidates,
        );
        record_selection(&mut inner, &mut decision);

        let summary = DecisionSummary::from(&decision);
        match inner.sessions.get_mut(session) {
            Some(route) => {
                route.task_class = task_class.as_str().to_string();
                route.budget = budget;
                route.candidate_fingerprint = fingerprint;
                route.revision = revision;
                route.replan_pending = false;
                route.decision = decision.clone();
                if route.history.len() >= SESSION_HISTORY_LIMIT {
                    route.history.pop_front();
                }
                route.history.push_back(summary);
                route.served_count = 1;
                route.last_served_ms = decision.decided_at_ms;
                route.last_served_frozen = false;
                route.mixed = budget.is_mixed();
            }
            None => {
                let mut history = VecDeque::new();
                history.push_back(summary);
                let last_served_ms = decision.decided_at_ms;
                inner.sessions.insert(
                    session.to_string(),
                    SessionRoute {
                        task_class: task_class.as_str().to_string(),
                        budget,
                        candidate_fingerprint: fingerprint,
                        revision,
                        replan_pending: false,
                        decision: decision.clone(),
                        history,
                        served_count: 1,
                        last_served_ms,
                        last_served_frozen: false,
                        mixed: budget.is_mixed(),
                    },
                );
            }
        }
        flush_stats(&self.stats_path, &inner.stats);
        decision
    }

    /// 标记“失败后重规划”：下一次 `route` 跳过冻结、重算一次。
    pub fn request_replan(&self, session: &str) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(route) = inner.sessions.get_mut(session) {
            route.replan_pending = true;
        }
    }

    /// 记录一次真实调用（工具执行后调用；`use_skill` 会额外记到对应技能）。
    pub fn record_tool_result(
        &self,
        session: Option<&str>,
        tool_name: &str,
        success: bool,
        arguments: &str,
    ) {
        if tool_name.trim().is_empty() {
            return;
        }
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        record_call(&mut inner.stats, &format!("tool:{tool_name}"), success);
        if tool_name == "use_skill" {
            if let Ok(args) = serde_json::from_str::<Value>(arguments) {
                if let Some(name) = args.get("name").and_then(Value::as_str) {
                    if !name.trim().is_empty() {
                        record_call(&mut inner.stats, &format!("skill:{name}"), success);
                    }
                }
            }
        }
        tracing::debug!(
            session = session.unwrap_or(""),
            tool = tool_name,
            success,
            "能力路由：记录工具调用"
        );
        flush_stats(&self.stats_path, &inner.stats);
    }

    /// 按会话查询决策（最新完整决策 + 最近历史摘要）。
    pub fn report(&self, session: &str, limit: usize) -> Value {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        match inner.sessions.get(session) {
            Some(route) => {
                let limit = limit.clamp(1, SESSION_HISTORY_LIMIT);
                let history: Vec<&DecisionSummary> = route
                    .history
                    .iter()
                    .rev()
                    .take(limit)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect();
                json!({
                    "ok": true,
                    "session": session,
                    "decision": route.decision,
                    "history": history,
                    "servedCount": route.served_count,
                    "lastServedAtMs": route.last_served_ms,
                    "lastServedFrozen": route.last_served_frozen,
                    "note": "decision 为最新一次重算结果；lastServedFrozen=true 表示最近一轮复用了它（没有重算）。",
                })
            }
            None => json!({
                "ok": true,
                "session": session,
                "decision": Value::Null,
                "history": [],
                "note": "该会话尚未发生能力路由（还没有进入工具回路）。",
            }),
        }
    }

    /// 30 天使用分布：每个能力的调用、成功率、被选次数、零调用清单。
    ///
    /// 历史工具调用优先读真实 `sessions.db`；路由器账本只覆盖本功能启用后的
    /// 调用。两者来源在返回值里显式标注，不混成一个“看起来完整”的数字。
    pub fn usage_report(&self, days: u64, known: &[Candidate]) -> Value {
        let days = days.clamp(1, 365);
        let cutoff = day_key(
            now_ms().saturating_sub((days as i64 + 1).saturating_mul(24 * 60 * 60 * 1000) as u64),
        );
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let historical = historical_usage(days);
        let mut rows: Vec<Value> = Vec::new();
        let mut zero_call = Vec::new();
        let mut seen: BTreeSet<String> = BTreeSet::new();

        for candidate in known {
            seen.insert(candidate.id.clone());
            let stat = inner.stats.stats.get(&candidate.id);
            let (calls, successes, source) =
                usage_window(&candidate.id, stat, historical.as_ref(), &cutoff);
            let hit_rate = if calls > 0 {
                Some(successes as f64 / calls as f64)
            } else {
                None
            };
            if calls == 0 {
                zero_call.push(candidate.id.clone());
            }
            rows.push(json!({
                "id": candidate.id,
                "kind": candidate.kind.as_str(),
                "title": candidate.title,
                "alwaysOn": candidate.always_on,
                "calls30d": calls,
                "successes30d": successes,
                "hitRate30d": hit_rate,
                "selectionsTotal": stat.map_or(0, |s| s.selections),
                "lastUsedMs": stat.and_then(|s| s.last_used_ms),
                "lastSelectedMs": stat.and_then(|s| s.last_selected_ms),
                "source": source,
            }));
        }

        // 账本里出现、但本次 known 列表没覆盖的能力也要如实列出（避免“看不见的调用”）。
        for (id, stat) in &inner.stats.stats {
            if seen.contains(id) {
                continue;
            }
            let (calls, successes, source) =
                usage_window(id, Some(stat), historical.as_ref(), &cutoff);
            if calls == 0 && stat.selections == 0 {
                continue;
            }
            if calls == 0 {
                zero_call.push(id.clone());
            }
            rows.push(json!({
                "id": id,
                "kind": id.split(':').next().unwrap_or("unknown"),
                "title": id.split_once(':').map(|(_, name)| name).unwrap_or(id),
                "alwaysOn": false,
                "calls30d": calls,
                "successes30d": successes,
                "hitRate30d": if calls > 0 { Some(successes as f64 / calls as f64) } else { None },
                "selectionsTotal": stat.selections,
                "lastUsedMs": stat.last_used_ms,
                "lastSelectedMs": stat.last_selected_ms,
                "source": source,
            }));
        }

        let historical_source = historical
            .as_ref()
            .map(|h| h.source.as_str())
            .unwrap_or("unavailable");
        let historical_calls = historical.as_ref().map_or(0, |h| h.calls);
        json!({
            "ok": true,
            "windowDays": days,
            "generatedAtMs": now_ms(),
            "capabilities": rows,
            "zeroCall30d": zero_call,
            "zeroCall30dCount": zero_call.len(),
            "historical": {
                "source": historical_source,
                "toolCalls": historical_calls,
                "sessions": historical.as_ref().map_or(0, |h| h.sessions),
            },
            "note": "calls30d 优先取真实 sessions.db（工具/技能调用）；取不到时退回本功能启用后的路由账本。zeroCall30d 包含本机已安装但 30 天零调用的能力。",
        })
    }

    /// 仅供测试：预置统计（模拟“热门能力”）。
    #[cfg(test)]
    fn seed_stat(&self, id: &str, calls: u64, successes: u64, selections: u64) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let stat = inner.stats.stats.entry(id.to_string()).or_default();
        stat.calls += calls;
        stat.successes += successes;
        stat.selections += selections;
        inner.total_selections += selections;
    }
}

#[allow(clippy::too_many_arguments)]
fn compute_decision(
    inner: &RouterInner,
    session: &str,
    phase: &str,
    revision: u64,
    task_class: TaskClass,
    task_text: &str,
    budget: SelectionBudget,
    candidates: &[Candidate],
) -> RouteDecision {
    let mut scored: Vec<(ScoredCapability, bool)> = Vec::with_capacity(candidates.len());
    for candidate in candidates {
        let (relevance, matched) = relevance_score(task_text, candidate);
        let stat = inner.stats.stats.get(&candidate.id);
        let calls = stat.map_or(0, |s| s.calls);
        let selections = stat.map_or(0, |s| s.selections);
        let successes = stat.map_or(0, |s| s.successes);
        let usage = 1.0 - (-(calls as f64) / 10.0).exp();
        let hit_rate = if calls > 0 {
            successes as f64 / calls as f64
        } else {
            0.5
        };
        let exploration = if candidate.always_on {
            0.0
        } else {
            ((inner.total_selections as f64 + 2.0).ln() / (selections as f64 + 1.0))
                .max(0.0)
                .sqrt()
        };
        let score = RELEVANCE_WEIGHT * relevance
            + USAGE_WEIGHT * usage
            + HIT_RATE_WEIGHT * hit_rate
            + EXPLORATION_WEIGHT * exploration;
        let reason = if candidate.always_on {
            "always_on:安全/审批/可靠性/身份约束或执行回路必需".to_string()
        } else if matched.is_empty() {
            format!("relevance={relevance:.2}（未命中任务词）；exploration={exploration:.2}（历史选中 {selections} 次）")
        } else {
            format!(
                "relevance={relevance:.2}（命中: {}）；usage={usage:.2}；hit={hit_rate:.2}；exploration={exploration:.2}（历史选中 {selections} 次）",
                matched.join("、")
            )
        };
        scored.push((
            ScoredCapability {
                id: candidate.id.clone(),
                kind: candidate.kind,
                score,
                relevance,
                usage,
                hit_rate,
                exploration,
                reason,
            },
            candidate.always_on,
        ));
    }

    // 核心先选中；其余只允许相关性过阈值者竞争 top-k。
    let mut selected: Vec<ScoredCapability> = Vec::new();
    let mut optional: Vec<ScoredCapability> = Vec::new();
    for (item, always_on) in scored {
        if always_on {
            selected.push(item);
        } else {
            optional.push(item);
        }
    }
    let mut excluded: Vec<ExcludedCapability> = Vec::new();
    if budget.is_mixed() {
        // 混合决策：工具与技能各自按自己的 top-k 截断，一次打分同时服务两个消费点。
        let mut tools: Vec<ScoredCapability> = Vec::new();
        let mut skills: Vec<ScoredCapability> = Vec::new();
        let mut other: Vec<ScoredCapability> = Vec::new();
        for item in optional {
            match item.kind {
                CapabilityKind::Skill => skills.push(item),
                CapabilityKind::Tool | CapabilityKind::Mcp => tools.push(item),
                CapabilityKind::Expert => other.push(item),
            }
        }
        sort_by_score(&mut tools);
        sort_by_score(&mut skills);
        sort_by_score(&mut other);
        take_optional(
            tools,
            budget.tool_limit(),
            &mut selected,
            &mut excluded,
        );
        take_optional(
            skills,
            budget.skill_limit(),
            &mut selected,
            &mut excluded,
        );
        // 专家/MCP 归到工具预算，避免出现第三套上限。
        take_optional(
            other,
            budget.tool_limit(),
            &mut selected,
            &mut excluded,
        );
    } else {
        sort_by_score(&mut optional);
        take_optional(
            optional,
            budget.tool_limit(),
            &mut selected,
            &mut excluded,
        );
    }

    let selected_tokens = candidates
        .iter()
        .filter(|candidate| selected.iter().any(|item| item.id == candidate.id))
        .map(|candidate| candidate.estimated_tokens)
        .sum();
    let available_tokens = candidates.iter().map(|c| c.estimated_tokens).sum();

    let mut always_on: Vec<String> = ALWAYS_ON_CONSTRAINTS
        .iter()
        .map(|id| id.to_string())
        .collect();
    always_on.extend(
        candidates
            .iter()
            .filter(|candidate| candidate.always_on)
            .map(|candidate| candidate.id.clone()),
    );

    RouteDecision {
        session: session.to_string(),
        phase: phase.to_string(),
        frozen: false,
        revision,
        task_class: task_class.as_str().to_string(),
        top_k: budget.tool_limit(),
        top_k_tools: budget.tool_limit(),
        top_k_skills: budget.skill_limit(),
        candidate_count: candidates.len(),
        always_on,
        selected,
        excluded,
        selected_tokens,
        available_tokens,
        omitted_tokens: available_tokens.saturating_sub(selected_tokens),
        decided_at_ms: now_ms(),
    }
}

fn sort_by_score(items: &mut [ScoredCapability]) {
    items.sort_by(|a, b| b.score.total_cmp(&a.score).then_with(|| a.id.cmp(&b.id)));
}

fn take_optional(
    items: Vec<ScoredCapability>,
    limit: usize,
    selected: &mut Vec<ScoredCapability>,
    excluded: &mut Vec<ExcludedCapability>,
) {
    let mut taken = 0usize;
    for item in items {
        let reason = if item.relevance < MIN_RELEVANCE {
            Some("low_relevance")
        } else if taken < limit {
            None
        } else {
            Some("top_k_cut")
        };
        match reason {
            None => {
                taken += 1;
                selected.push(item);
            }
            Some(reason) => excluded.push(ExcludedCapability {
                id: item.id,
                kind: item.kind,
                score: item.score,
                relevance: item.relevance,
                reason: reason.to_string(),
            }),
        }
    }
}

/// 记录一次选择：只增加 `selections`，不改输出权重。
fn record_selection(inner: &mut RouterInner, decision: &mut RouteDecision) {
    let now = now_ms();
    for item in &decision.selected {
        let stat = inner.stats.stats.entry(item.id.clone()).or_default();
        stat.selections = stat.selections.saturating_add(1);
        stat.last_selected_ms = Some(now);
    }
    inner.total_selections = inner.total_selections.saturating_add(1);
}

fn record_call(stats: &mut StatsFile, id: &str, success: bool) {
    let now = now_ms();
    let day = day_key(now);
    let stat = stats.stats.entry(id.to_string()).or_default();
    stat.calls = stat.calls.saturating_add(1);
    if success {
        stat.successes = stat.successes.saturating_add(1);
        *stat.day_successes.entry(day.clone()).or_default() += 1;
    }
    stat.last_used_ms = Some(now);
    *stat.day_calls.entry(day).or_default() += 1;
    prune_days(stat);
}

fn prune_days(stat: &mut CapabilityStat) {
    let cutoff =
        day_key(now_ms().saturating_sub((STATS_RETENTION_DAYS as u64) * 24 * 60 * 60 * 1000));
    stat.day_calls.retain(|day, _| day >= &cutoff);
    stat.day_successes.retain(|day, _| day >= &cutoff);
}

fn usage_window(
    id: &str,
    stat: Option<&CapabilityStat>,
    historical: Option<&HistoricalUsage>,
    cutoff: &str,
) -> (u64, u64, &'static str) {
    if let Some(hit) = historical.and_then(|h| h.by_id.get(id)) {
        return (hit.calls, hit.successes, "sessions_db");
    }
    let Some(stat) = stat else {
        return (0, 0, "router_ledger");
    };
    let calls = stat
        .day_calls
        .iter()
        .filter(|(day, _)| day.as_str() >= cutoff)
        .map(|(_, count)| *count)
        .sum();
    let successes = stat
        .day_successes
        .iter()
        .filter(|(day, _)| day.as_str() >= cutoff)
        .map(|(_, count)| *count)
        .sum();
    (calls, successes, "router_ledger")
}

struct HistoricalUsage {
    by_id: BTreeMap<String, UsageCount>,
    calls: u64,
    sessions: u64,
    source: String,
}

struct UsageCount {
    calls: u64,
    successes: u64,
}

/// 从真实 `sessions.db` 读 30 天工具/技能调用。DB 不可读时返回 None，
/// 不伪造数据。
fn historical_usage(days: u64) -> Option<HistoricalUsage> {
    use rusqlite::{Connection, OpenFlags};

    let path = crate::persistence::config::Config::config_dir().join("sessions.db");
    if !path.is_file() {
        return None;
    }
    let conn = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).ok()?;
    let offset = format!("-{} days", days.clamp(1, 365));
    let mut by_id: BTreeMap<String, UsageCount> = BTreeMap::new();
    let mut calls = 0u64;

    let mut stmt = conn
        .prepare(
            "SELECT tool_name, COUNT(*), COALESCE(SUM(tool_ok), 0)
             FROM session_messages
             WHERE role = 'tool' AND tool_name IS NOT NULL AND tool_name <> ''
               AND substr(timestamp, 1, 10) >= date('now', ?1)
             GROUP BY tool_name",
        )
        .ok()?;
    let rows = stmt
        .query_map(rusqlite::params![&offset], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })
        .ok()?;
    for row in rows.flatten() {
        let (tool, count, successes) = row;
        let count = count.max(0) as u64;
        calls = calls.saturating_add(count);
        by_id.insert(
            format!("tool:{tool}"),
            UsageCount {
                calls: count,
                successes: successes.max(0) as u64,
            },
        );
    }

    // `use_skill` 的 tool_input 里带技能名：按技能单独记账。
    let mut stmt = conn
        .prepare(
            "SELECT tool_input, COALESCE(tool_ok, 0) FROM session_messages
             WHERE role = 'tool' AND tool_name = 'use_skill'
               AND tool_input IS NOT NULL
               AND substr(timestamp, 1, 10) >= date('now', ?1)",
        )
        .ok()?;
    let rows = stmt
        .query_map(rusqlite::params![&offset], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })
        .ok()?;
    for row in rows.flatten() {
        let (input, tool_ok) = row;
        if let Ok(value) = serde_json::from_str::<Value>(&input) {
            if let Some(name) = value.get("name").and_then(Value::as_str) {
                let entry = by_id.entry(format!("skill:{name}")).or_insert(UsageCount {
                    calls: 0,
                    successes: 0,
                });
                entry.calls = entry.calls.saturating_add(1);
                if tool_ok > 0 {
                    entry.successes = entry.successes.saturating_add(1);
                }
            }
        }
    }

    let sessions = conn
        .query_row(
            "SELECT COUNT(DISTINCT session_id) FROM session_messages
             WHERE role = 'tool' AND substr(timestamp, 1, 10) >= date('now', ?1)",
            rusqlite::params![&offset],
            |row| row.get::<_, i64>(0),
        )
        .unwrap_or(0)
        .max(0) as u64;

    Some(HistoricalUsage {
        by_id,
        calls,
        sessions,
        source: path.display().to_string(),
    })
}

fn load_stats(path: &Path) -> Option<StatsFile> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str::<StatsFile>(&text).ok()
}

fn flush_stats(path: &Path, stats: &StatsFile) {
    if let Some(parent) = path.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            tracing::debug!(path = %parent.display(), error = %e, "稀疏激活统计目录创建失败，本轮跳过落盘");
            return;
        }
    }
    if let Ok(text) = serde_json::to_string_pretty(stats) {
        if let Err(e) = std::fs::write(path, text) {
            tracing::debug!(path = %path.display(), error = %e, "稀疏激活统计写入失败，下次再试");
        }
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_millis() as u64)
        .unwrap_or(0)
}

fn day_key(ms: u64) -> String {
    match chrono::DateTime::<chrono::Utc>::from_timestamp_millis(ms as i64) {
        Some(dt) => dt.format("%Y-%m-%d").to_string(),
        None => "1970-01-01".to_string(),
    }
}

fn candidate_fingerprint(candidates: &[Candidate]) -> u64 {
    fn mix(hash: &mut u64, bytes: &[u8]) {
        for byte in bytes {
            *hash ^= u64::from(*byte);
            *hash = hash.wrapping_mul(1_099_511_628_211);
        }
        *hash ^= 0xff;
        *hash = hash.wrapping_mul(1_099_511_628_211);
    }

    let mut hash = 1_469_598_103_934_665_603u64;
    for candidate in candidates {
        mix(&mut hash, candidate.id.as_bytes());
        mix(&mut hash, candidate.kind.as_str().as_bytes());
        mix(&mut hash, candidate.title.as_bytes());
        mix(&mut hash, candidate.description.as_bytes());
        mix(&mut hash, candidate.always_on.to_string().as_bytes());
        mix(&mut hash, candidate.estimated_tokens.to_string().as_bytes());
        for tag in &candidate.tags {
            mix(&mut hash, tag.as_bytes());
        }
    }
    hash
}

/// 粗粒度任务类别：只用于“是否跨越阶段边界”，不用于精细意图识别。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TaskClass {
    Chat,
    Code,
    Research,
    Office,
    Data,
    Desktop,
    Media,
    Ops,
    Writing,
}

impl TaskClass {
    fn as_str(self) -> &'static str {
        match self {
            Self::Chat => "chat",
            Self::Code => "code",
            Self::Research => "research",
            Self::Office => "office",
            Self::Data => "data",
            Self::Desktop => "desktop",
            Self::Media => "media",
            Self::Ops => "ops",
            Self::Writing => "writing",
        }
    }

    fn tag(self) -> &'static str {
        self.as_str()
    }

    fn classify(text: &str) -> Self {
        let text = text.to_lowercase();
        // 加权关键词而不是“第一个命中的类别获胜”：中文任务经常同时出现
        // “项目/报告/分析/写”等跨类别词，先命中者会系统性误判。
        // 负向/组合修正：
        // - 不再把裸“回归”当 Data；只有“回归分析/回归模型”才是 Data；
        // - “WPS”归 Office，不再把 `使用 WPS 做 PPT` 判成 Desktop；
        // - “日志”从 Ops 移除，`Summarize gateway logs` 归 Writing；
        // - “文件”在 Code 里降权，避免 `创建 Excel 文件` 抢走 Office。
        const CODE: &[(&str, i32)] = &[
            ("代码", 5),
            ("编程", 5),
            ("实现", 3),
            ("修复", 5),
            ("重构", 5),
            ("编译", 5),
            ("单元测试", 5),
            ("回归测试", 5),
            ("测试", 3),
            ("bug", 5),
            ("rust", 5),
            ("python", 5),
            ("javascript", 5),
            ("typescript", 5),
            ("html", 3),
            ("css", 3),
            ("api", 5),
            ("函数", 5),
            ("接口", 3),
            ("模块", 3),
            ("文件", 1),
            ("补丁", 3),
            ("git", 3),
            ("依赖", 3),
            ("报错", 5),
            ("项目", 3),
            ("开发", 3),
            ("规划", 3),
            ("系统", 2),
            ("技术方案", 3),
            ("源码", 3),
            ("游戏", 4),
            ("fps", 5),
            ("game", 5),
            ("shooter", 4),
            ("build", 5),
            ("白名单", 5),
            ("校验", 3),
            ("参数", 3),
            ("page", 3),
            ("limit", KEYWORD_WEIGHT_BASE),
            ("创建", KEYWORD_WEIGHT_BASE),
            ("排查", KEYWORD_WEIGHT_BASE),
            ("refactor", 5),
            ("fix", 4),
            ("compile", 5),
            ("code", 4),
            ("function", 4),
            ("test", 3),
        ];
        const DESKTOP: &[(&str, i32)] = &[
            ("操控我的电脑", 5),
            ("操作电脑", 5),
            ("桌面", 5),
            ("鼠标", 5),
            ("键盘", 5),
            ("窗口", 3),
            ("微信", 4),
            ("钉钉", 4),
            ("qq", 3),
            ("截图", 3),
            ("desktop", 4),
            ("mouse", 4),
            ("keyboard", 4),
        ];
        const OFFICE: &[(&str, i32)] = &[
            ("ppt", 5),
            ("word", 5),
            ("excel", 5),
            ("幻灯", 4),
            ("演示", 3),
            ("表格", 3),
            ("工作簿", 4),
            ("文档", 3),
            ("报告", 3),
            ("汇报", 3),
            ("周报", 3),
            ("月报", 3),
            ("wps", 3),
        ];
        const DATA: &[(&str, i32)] = &[
            ("数据", 4),
            ("统计", 4),
            ("csv", 4),
            ("sql", 4),
            ("图表", 3),
            ("分析", 1),
            ("建模", 3),
            ("指标", 3),
            ("回归分析", 5),
            ("回归模型", 5),
            ("聚类", 3),
            ("data", 3),
            ("statistics", 3),
            ("chart", 3),
            ("analysis", 2),
        ];
        const RESEARCH: &[(&str, i32)] = &[
            ("搜索", 5),
            ("检索", 5),
            ("调研", 4),
            ("资料", 3),
            ("新闻", 4),
            ("网页", 3),
            ("浏览器", 4),
            ("联网", 3),
            ("查一下", 4),
            ("查找", 4),
            ("查询", 4),
            ("官网", 3),
            ("天气", 3),
            ("搜集", 3),
            ("找", 3),
            ("research", 4),
            ("search", 4),
            ("news", 4),
            ("browse", 4),
        ];
        const MEDIA: &[(&str, i32)] = &[
            ("图片", 5),
            ("图像", 4),
            ("视频", 4),
            ("音频", 4),
            ("生图", 5),
            ("生成图", 5),
            ("配音", 5),
            ("语音", 3),
            ("音乐", 3),
            ("剪辑", 4),
            ("动画", 3),
            ("image", 4),
            ("video", 4),
            ("audio", 4),
        ];
        const OPS: &[(&str, i32)] = &[
            ("部署", 5),
            ("运维", 4),
            ("服务器", 4),
            ("docker", 4),
            ("nginx", 4),
            ("监控", 3),
            ("ssh", 4),
            ("端口", 3),
            ("数据库", 3),
            ("deploy", 4),
            ("server", 4),
        ];
        const WRITING: &[(&str, i32)] = &[
            ("文案", 4),
            ("翻译", 5),
            ("润色", 4),
            ("改写", 4),
            ("总结", 3),
            ("摘要", 3),
            ("写一篇", 4),
            ("写一首", 5),
            ("写一封", 5),
            ("写作", 4),
            ("标题", 3),
            ("公众号", 4),
            ("邮件", 3),
            ("通知", 3),
            ("文章", 3),
            ("短文", 3),
            ("summarize", 5),
            ("summary", 4),
            ("translate", 5),
            ("email", 3),
            ("write", 2),
        ];
        // 数组顺序就是同分优先级：Code > Desktop > Office > Data > Research > Media > Ops > Writing。
        let scores = [
            (Self::Code, cue_score(&text, CODE)),
            (Self::Desktop, cue_score(&text, DESKTOP)),
            (Self::Office, cue_score(&text, OFFICE)),
            (Self::Data, cue_score(&text, DATA)),
            (Self::Research, cue_score(&text, RESEARCH)),
            (Self::Media, cue_score(&text, MEDIA)),
            (Self::Ops, cue_score(&text, OPS)),
            (Self::Writing, cue_score(&text, WRITING)),
        ];
        let mut best = (Self::Chat, 0i32);
        for (class, score) in scores {
            if score > best.1 {
                best = (class, score);
            }
        }
        best.0
    }
}

fn cue_score(text: &str, cues: &[(&str, i32)]) -> i32 {
    cues.iter()
        .filter(|(cue, _)| text.contains(*cue))
        .map(|(_, weight)| *weight)
        .sum()
}

/// 文本 → 检索 token（ASCII 词 + CJK 二元组）。确定性、无外部依赖。
fn tokenize(text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    let mut out: BTreeSet<String> = BTreeSet::new();
    let mut ascii = String::new();
    let mut cjk = String::new();
    for ch in lower.chars() {
        if ch.is_ascii_alphanumeric() {
            flush_cjk(&mut cjk, &mut out);
            ascii.push(ch);
        } else if is_cjk(ch) {
            flush_ascii(&mut ascii, &mut out);
            cjk.push(ch);
        } else {
            flush_ascii(&mut ascii, &mut out);
            flush_cjk(&mut cjk, &mut out);
        }
    }
    flush_ascii(&mut ascii, &mut out);
    flush_cjk(&mut cjk, &mut out);
    out.into_iter().collect()
}

fn flush_ascii(run: &mut String, out: &mut BTreeSet<String>) {
    if run.len() >= 2 {
        out.insert(std::mem::take(run));
    } else {
        run.clear();
    }
}

fn flush_cjk(run: &mut String, out: &mut BTreeSet<String>) {
    let chars: Vec<char> = run.chars().collect();
    if chars.len() >= 2 {
        for pair in chars.windows(2) {
            out.insert(pair.iter().collect());
        }
    } else if chars.len() == 1 {
        out.insert(chars[0].to_string());
    }
    run.clear();
}

fn is_cjk(ch: char) -> bool {
    matches!(ch as u32,
        0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0x3040..=0x30FF | 0xAC00..=0xD7AF)
}

/// 工具分类词：让中文自然语言（“帮我做一个 PPT”）能命中英文工具名。
fn tool_tags(name: &str) -> Vec<String> {
    let tags: &[&str] = match name {
        "office_automation" | "wps_ppt" | "wps_word" | "wps_excel" => &[
            "office", "ppt", "word", "excel", "文档", "表格", "演示", "幻灯", "报告",
        ],
        "browser" | "web_search" | "web_fetch" | "web_research" | "http_request" => &[
            "research",
            "web",
            "搜索",
            "网页",
            "浏览器",
            "新闻",
            "资料",
            "联网",
        ],
        "computer_use" | "system_control" | "window_manage" | "desktop_launch"
        | "desktop_attach" | "desktop_action" => &[
            "desktop",
            "桌面",
            "鼠标",
            "键盘",
            "窗口",
            "截图",
            "操作电脑",
        ],
        "image_generate" | "video_generate" | "audio_transcribe" | "audio_speak" | "media"
        | "code_video" | "web_video" | "manim_video" => &[
            "media", "图片", "图像", "视频", "音频", "生成", "剪辑", "动画",
        ],
        "read_file" | "write_file" | "str_replace_editor" | "apply_patch" | "grep" | "list_dir"
        | "shell_exec" | "code_exec" | "git" | "codebase_search" | "find_files"
        | "glob_file_search" => &[
            "code", "文件", "代码", "命令", "执行", "补丁", "git", "项目", "修复",
        ],
        "memory_search" | "memory_save" | "kb_search" | "kb_ingest" => {
            &["memory", "knowledge", "记忆", "知识库", "检索"]
        }
        "list_skills" | "search_skills" | "use_skill" | "reuse_search" | "create_skill" => {
            &["skill", "技能", "复用", "组件", "专业流程"]
        }
        "json_query" | "diff" | "count_lines" | "read_env" | "structured_output" => {
            &["data", "json", "数据", "统计", "分析", "差异"]
        }
        "terminal" => &["code", "终端", "命令", "交互式"],
        _ => &[],
    };
    tags.iter().map(|tag| tag.to_string()).collect()
}

/// 计算相关性：任务 token 覆盖率 + 名称/标签命中 + 任务类别加成。
fn relevance_score(task_text: &str, candidate: &Candidate) -> (f64, Vec<String>) {
    let query = tokenize(task_text);
    if query.is_empty() {
        return (0.0, Vec::new());
    }
    let candidate_text = format!("{} {}", candidate.title, candidate.description);
    let candidate_tokens = tokenize(&candidate_text);
    let query_lower = task_text.to_lowercase();
    let title_lower = candidate.title.to_lowercase();
    let mut matched: BTreeSet<String> = BTreeSet::new();

    for token in &query {
        if candidate_tokens.contains(token)
            || candidate.tags.iter().any(|tag| tag_matches(tag, token))
        {
            matched.insert(token.clone());
        }
    }
    let mut score = matched.len() as f64 / query.len() as f64;
    if !title_lower.is_empty() && query_lower.contains(&title_lower) {
        score += 0.25;
    }
    // 类别词本身算一次弱命中（“PPT 任务”必须让 office 组有能力竞争）。
    if candidate
        .tags
        .iter()
        .any(|tag| tag == task_class_tag(task_text))
    {
        score += 0.15;
    }
    (score.min(1.0), matched.into_iter().collect())
}

fn task_class_tag(task_text: &str) -> &'static str {
    TaskClass::classify(task_text).tag()
}

fn tag_matches(tag: &str, token: &str) -> bool {
    if tag == token {
        return true;
    }
    if tag.chars().count() < 3 || token.chars().count() < 3 {
        return false;
    }
    tag.contains(token) || token.contains(tag)
}

fn estimated_tokens(text: &str) -> usize {
    crate::context::session::estimate_tokens(text) as usize
}

// ── RPC 面 ──────────────────────────────────────────────────────────────────

/// `capability.router.report`：按会话查询最新路由决策与历史摘要。
pub fn rpc_report(params: &Value) -> Value {
    let session = params
        .get("session")
        .or_else(|| params.get("sessionKey"))
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if session.is_empty() {
        return json!({
            "ok": false,
            "code": "INVALID_PARAMS",
            "error": "缺少 session",
            "decision": Value::Null,
            "history": [],
        });
    }
    let limit = params
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(SESSION_HISTORY_LIMIT as u64) as usize;
    CapabilityRouter::global().report(session, limit)
}

/// `capability.router.usage`：30 天使用分布与零调用清单。
pub fn rpc_usage(params: &Value) -> Value {
    let days = params.get("days").and_then(Value::as_u64).unwrap_or(30);
    let mut known: Vec<Candidate> = Vec::new();
    let snap = crate::agent::tool_catalog::global_snapshot();
    let skills = if snap.all_skills.is_empty() {
        &snap.skills
    } else {
        &snap.all_skills
    };
    for (name, desc) in skills {
        known.push(Candidate::skill(name, desc));
    }
    // 工具名单来自真实 selfcheck（30s 缓存），不在这里另造一份硬编码清单。
    let selfcheck = crate::agent::capability::selfcheck(&json!({}));
    if let Some(names) = selfcheck
        .get("tools")
        .and_then(|tools| tools.get("names"))
        .and_then(Value::as_array)
    {
        for name in names.iter().filter_map(Value::as_str) {
            known.push(Candidate::tool(name, ""));
        }
    }
    CapabilityRouter::global().usage_report(days, &known)
}


/// 关键词权重基准档：命中即 +3，强信号 +5/+4 另行标注。
const KEYWORD_WEIGHT_BASE: i32 = 3;

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_router(tag: &str) -> CapabilityRouter {
        let dir = std::env::temp_dir().join(format!(
            "marguerite-sparse-router-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        CapabilityRouter::new(dir.join("stats.json"))
    }

    fn sample_candidates() -> Vec<Candidate> {
        vec![
            Candidate::tool("read_file", "读取工作区文件"),
            Candidate::tool("office_automation", "生成 Excel 工作簿和 Word 文档、幻灯片"),
            Candidate::tool("web_search", "联网搜索实时信息"),
            Candidate::skill("pptx-craft", "制作演示文稿与幻灯片，输出 PPT 结构"),
            Candidate::skill("rust-fix", "定位 Rust 编译错误并修复代码"),
            Candidate::skill("security-audit", "安全审计与合规检查，常驻核心"),
        ]
    }

    #[test]
    fn fingerprint_changes_when_candidate_content_changes() {
        let original = Candidate::skill("demo", "旧描述");
        let mut changed = original.clone();
        changed.description = "新描述".to_string();
        assert_ne!(
            candidate_fingerprint(&[original]),
            candidate_fingerprint(&[changed]),
            "同名候选的描述变化也必须触发 catalog_changed"
        );
    }

    #[test]
    fn exploration_uses_documented_ucb_formula() {
        let router = temp_router("ucb-formula");
        router.seed_stat("skill:demo", 0, 0, 2);
        let decision = router.route(
            "sess-ucb-formula",
            "演示",
            &[Candidate::skill("demo", "演示")],
            1,
        );
        let item = decision
            .selected
            .iter()
            .find(|item| item.id == "skill:demo")
            .expect("demo should be selected");
        let expected = (4.0f64.ln() / 3.0).sqrt();
        assert!((item.exploration - expected).abs() < 1e-12);
    }

    #[test]
    fn same_session_three_rounds_keep_the_same_selection() {
        let router = temp_router("stable");
        let candidates = sample_candidates();
        let first = router.route("sess-stable", "帮我做一个 PPT", &candidates, 2);
        assert!(!first.frozen);
        let second = router.route("sess-stable", "帮我做一个 PPT", &candidates, 2);
        let third = router.route("sess-stable", "帮我做一个 PPT", &candidates, 2);
        assert!(second.frozen, "第二轮必须复用第一轮决策");
        assert!(third.frozen, "第三轮必须复用第一轮决策");
        assert_eq!(second.revision, first.revision, "冻结轮不得改变 revision");
        assert_eq!(second.selected_ids(), first.selected_ids());
        assert_eq!(third.selected_ids(), first.selected_ids());
        assert_eq!(second.decided_at_ms, first.decided_at_ms);
        // 选择稳定不等于内容不变：同一决策里选中项必须逐项一致。
        assert_eq!(second.selected, first.selected);
        let view = router.report("sess-stable", 8);
        assert_eq!(view["servedCount"], 3);
        assert_eq!(view["lastServedFrozen"], true);
    }

    #[test]
    fn task_switch_is_a_real_phase_boundary() {
        let router = temp_router("phase");
        let candidates = sample_candidates();
        let ppt = router.route("sess-phase", "帮我做一个 PPT", &candidates, 2);
        let code = router.route("sess-phase", "帮我修复 Rust 编译错误", &candidates, 2);
        assert_eq!(code.phase, "task_switch");
        assert!(code.revision > ppt.revision);
        assert!(!code.frozen);
        // 再问同一类任务 → 重新冻结，不继续 churn。
        let again = router.route("sess-phase", "帮我修复 Rust 编译错误", &candidates, 2);
        assert!(again.frozen);
        assert_eq!(again.selected_ids(), code.selected_ids());
    }

    #[test]
    fn cold_but_relevant_capability_is_eventually_explored() {
        let router = temp_router("explore");
        let candidates = vec![
            Candidate::tool("read_file", "读取工作区文件"),
            // 热门但同样相关：历史调用高、命中高、被选多。
            Candidate::skill("hot-ppt", "制作演示文稿与幻灯片，输出 PPT 结构"),
            // 冷门但相关：从未被选过。
            Candidate::skill("cold-ppt", "生成演示文稿的讲稿要点与页面大纲"),
            Candidate::tool("web_search", "联网搜索实时信息"),
        ];
        router.seed_stat("skill:hot-ppt", 50, 50, 12);
        let mut selected_cold = false;
        for index in 0..60 {
            let session = format!("sess-explore-{index}");
            let decision = router.route(&session, "帮我做一个 PPT", &candidates, 1);
            if decision.contains("skill:cold-ppt") {
                selected_cold = true;
                break;
            }
        }
        assert!(
            selected_cold,
            "冷门但相关的能力在反复同类请求中必须最终被探索选中"
        );
    }

    #[test]
    fn always_on_core_cannot_be_evicted_by_top_k() {
        let router = temp_router("core");
        let mut candidates = vec![
            Candidate::tool("read_file", "读取工作区文件"),
            Candidate::tool("use_skill", "加载技能正文"),
            Candidate::skill("security-audit", "安全审计与合规检查"),
        ];
        for index in 0..12 {
            candidates.push(Candidate::tool(
                &format!("optional_{index}"),
                "普通可选工具，不应该挤掉核心",
            ));
        }
        let decision = router.route("sess-core", "随便聊聊", &candidates, 1);
        for core in ["tool:read_file", "tool:use_skill", "skill:security-audit"] {
            assert!(
                decision.contains(core),
                "常驻核心 {core} 被 top-k 挤掉了：{:?}",
                decision.selected_ids()
            );
            assert!(
                !decision.excluded.iter().any(|item| item.id == core),
                "常驻核心 {core} 不得出现在排除列表"
            );
        }
        assert!(
            decision
                .always_on
                .iter()
                .any(|id| id.as_str() == "constraint.security"),
            "安全约束引用必须在 always_on 里"
        );

        // top_k = 0 时只允许核心，可选工具一个都不能进。
        let decision = router.route("sess-core-zero", "随便聊聊", &candidates, 0);
        assert!(decision
            .selected
            .iter()
            .all(|item| item.id.starts_with("tool:read_file")
                || item.id.starts_with("tool:use_skill")
                || item.id == "skill:security-audit"));
    }

    fn scoped_tool_candidates() -> Vec<Candidate> {
        [
            ("read_file", "读取工作区文件"),
            ("write_file", "写入文件并保存"),
            ("str_replace_editor", "精确替换文件内容"),
            ("list_dir", "列出目录内容"),
            ("shell_exec", "执行命令"),
            ("list_skills", "列出可用技能"),
            ("search_skills", "按关键词检索技能"),
            ("use_skill", "加载技能正文"),
            ("apply_patch", "应用代码补丁到文件"),
            ("grep", "在代码库中搜索匹配内容并返回文件行"),
            ("code_exec", "运行代码片段"),
            ("reuse_search", "复用检索结果"),
            ("browser", "打开浏览器访问网页"),
            ("web_search", "联网搜索新闻资料"),
            ("office_automation", "生成 Excel/PPT/Word 文档"),
            ("computer_use", "桌面鼠标键盘操作"),
        ]
        .iter()
        .map(|(name, desc)| Candidate::tool(name, desc))
        .collect()
    }

    #[test]
    fn core_keeps_execution_trunk_and_write_search_tools() {
        assert_eq!(
            CORE_TOOL_NAMES.len(),
            15,
            "核心 = 11 个基础（含 terminal/ssh_exec/computer_use 三条对外执行主干）+ \
             3 个工作台控制面入口（会话/任务/治理）+ append_file（大文件分段写入）"
        );
        for trunk in ["terminal", "ssh_exec", "computer_use"] {
            assert!(is_core_tool(trunk), "{trunk} 必须常驻，不能靠 top-k 碰运气");
        }
        assert!(
            is_core_tool("append_file"),
            "append_file 必须常驻：大文件分段写入没有第二个追加入口"
        );
        // 控制面入口：用户在任何一轮都可能要求「停掉那个任务 / 看谁在等审批」，
        // 靠 top-k 命中等于让这类请求随机失败。
        for control in ["workbench_session", "workbench_task", "workbench_govern"] {
            assert!(
                is_core_tool(control),
                "{control} 必须常驻：它是工作台自身的控制入口，不属于领域工具"
            );
        }
        // 另外三个控制面工具**不**常驻（专项动作，按需 top-k）：
        // 常驻面每多一条都从首轮 schema 预算里扣，不能因为「同类」就整族塞进来。
        for on_demand in [
            "workbench_project",
            "workbench_schedule",
            "workbench_registry",
        ] {
            assert!(
                !is_core_tool(on_demand),
                "{on_demand} 应留给 top-k/发现器，不要挤占常驻面"
            );
        }
        for demoted in ["apply_patch", "grep", "code_exec", "reuse_search", "browser"] {
            assert!(!is_core_tool(demoted), "{demoted} 必须移出核心");
        }
        let router = temp_router("core8");
        let candidates = scoped_tool_candidates();

        // 写类任务：write_file / str_replace_editor 是核心，必须仍在可见集里。
        let write = router.route(
            "sess-write",
            "重构登录模块并添加单元测试",
            &candidates,
            TOP_K_TOOLS,
        );
        for required in ["tool:write_file", "tool:str_replace_editor"] {
            assert!(
                write.contains(required),
                "写类任务缺少 {required}：{:?}",
                write.selected_ids()
            );
        }

        // 检索类任务：grep 已移出核心，但必须仍被 top-k 选中。
        let search = router.route(
            "sess-search",
            "在代码库里搜索 TODO 并列出相关文件",
            &candidates,
            TOP_K_TOOLS,
        );
        assert!(
            search.contains("tool:grep"),
            "检索类任务没有把 grep 判给 top-k：{:?}（excluded={:?}）",
            search.selected_ids(),
            search.excluded.iter().map(|e| (&e.id, &e.reason)).collect::<Vec<_>>()
        );
    }

    #[test]
    fn mixed_decision_is_single_and_hash_stable() {
        use sha2::{Digest, Sha256};

        fn hash_names(names: &[String]) -> String {
            let mut sorted = names.to_vec();
            sorted.sort();
            let mut hasher = Sha256::new();
            for name in &sorted {
                hasher.update(name.as_bytes());
                hasher.update(b"\n");
            }
            format!("{:x}", hasher.finalize())
        }

        let router = temp_router("mixed");
        let tools = scoped_tool_candidates();
        let skills = vec![
            Candidate::skill("security-audit", "安全审计与合规检查"),
            Candidate::skill("rust-fix", "定位 Rust 编译错误并修复代码"),
            Candidate::skill("pptx-craft", "制作演示文稿与幻灯片"),
            Candidate::skill("weekly-report", "写周报与汇报文档"),
        ];
        let task = "重构登录模块并添加单元测试";
        let first = router.route_mixed(
            "sess-mixed",
            task,
            &tools,
            &skills,
            TOP_K_TOOLS,
            TOP_K_SKILLS,
        );
        let hash1 = hash_names(&first.selected_tools);
        let served_before = router.report("sess-mixed", 8)["servedCount"].clone();
        let activation = router
            .activation("sess-mixed", task)
            .expect("混合决策必须可被技能目录读取");
        assert_eq!(
            activation.selected_skills, first.selected_skills,
            "技能目录读取的必须是与工具面同一次决策"
        );
        assert_eq!(
            router.report("sess-mixed", 8)["servedCount"],
            served_before,
            "读取 activation 不得再算一轮"
        );

        let second = router.route_mixed(
            "sess-mixed",
            task,
            &tools,
            &skills,
            TOP_K_TOOLS,
            TOP_K_SKILLS,
        );
        assert!(second.decision.frozen, "同阶段必须冻结");
        assert_eq!(second.decision.revision, first.decision.revision);
        assert_eq!(second.selected_tools, first.selected_tools);
        assert_eq!(second.selected_skills, first.selected_skills);
        let hash2 = hash_names(&second.selected_tools);
        assert_eq!(hash1, hash2, "同阶段工具集 hash 不得变化");

        let third = router.route_mixed(
            "sess-mixed",
            task,
            &tools,
            &skills,
            TOP_K_TOOLS,
            TOP_K_SKILLS,
        );
        assert!(third.decision.frozen, "第三轮仍必须冻结");
        assert_eq!(third.selected_tools, first.selected_tools);
        assert_eq!(third.selected_skills, first.selected_skills);
        assert_eq!(hash_names(&third.selected_tools), hash1);
        println!("mixed_tools_hash={hash1}");
    }

    #[test]
    fn large_real_corpus_evaluation_is_reproducible() {
        #[derive(Debug, serde::Deserialize)]
        struct FixtureRecord {
            id: u64,
            message_id: u64,
            session_id: String,
            timestamp: String,
            text: String,
            expected: String,
            rationale: String,
        }

        let raw = include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../docs/audit/sparse-routing-corpus-2026-11-03.jsonl"
        ));
        let mut total = 0usize;
        let mut correct = 0usize;
        let mut confusion: BTreeMap<(String, String), usize> = BTreeMap::new();
        for line in raw.lines() {
            if line.trim().is_empty() || line.contains("\"record_type\":\"metadata\"") {
                continue;
            }
            let record: FixtureRecord = serde_json::from_str(line).expect("夹具 JSONL 必须可解析");
            total += 1;
            let expected = record.expected;
            // 语料标签使用枚举名（Chat/Code/...）；as_str() 是路由用的小写 tag，
            // 不能直接拿来与人工标注比较。
            let actual = format!("{:?}", TaskClass::classify(&record.text));
            if expected == actual {
                correct += 1;
            } else {
                *confusion.entry((expected, actual)).or_default() += 1;
            }
            let _ = (
                record.id,
                record.message_id,
                record.session_id,
                record.timestamp,
                record.rationale,
            );
        }
        // 这里不宣称“分类器已达标”，只把 2026-11-03 的 129 条真实标注
        // 混淆矩阵锁成可复跑基线：修分类器时必须显式更新预期并解释。
        assert_eq!(total, 129);
        assert_eq!(correct, 111, "129 条真实语料的当前复现正确数");
        assert_eq!(confusion.get(&("Chat".into(), "Code".into())), Some(&6));
        assert_eq!(confusion.get(&("Code".into(), "Data".into())), Some(&2));
        assert_eq!(confusion.get(&("Research".into(), "Chat".into())), Some(&2));
        assert_eq!(confusion.get(&("Writing".into(), "Chat".into())), Some(&2));
        assert_eq!(confusion.get(&("Writing".into(), "Code".into())), Some(&2));
        assert_eq!(confusion.values().sum::<usize>(), 18);
        println!(
            "large corpus confusion: total={total} correct={correct} accuracy={:.1}%",
            correct as f64 / total as f64 * 100.0
        );
    }

    #[test]
    fn report_and_usage_are_queryable_views() {
        let router = temp_router("report");
        let candidates = sample_candidates();
        let decision = router.route("sess-report", "帮我做一个 PPT", &candidates, 2);
        assert!(!decision.selected.is_empty());
        let view = router.report("sess-report", 8);
        assert_eq!(view["ok"], true);
        assert_eq!(view["decision"]["session"], "sess-report");
        assert_eq!(view["decision"]["frozen"], false);
        assert!(view["decision"]["selected"].as_array().is_some());
        assert!(view["decision"]["excluded"].as_array().is_some());

        let usage = router.usage_report(30, &candidates);
        assert_eq!(usage["ok"], true);
        assert!(usage["capabilities"].as_array().is_some());
        assert!(usage["zeroCall30dCount"].as_u64().unwrap_or(0) >= 1);
    }

    #[test]
    fn real_task_corpus_classification_accuracy() {
        // 语料来源：~/.marguerite/sessions.db 的真实用户消息（2026-08-11..2026-11-02），
        // 逐条人工标注任务类别。只用于分类器回归，不参与路由候选打分。
        const CORPUS: &[(&str, TaskClass)] = &[
            ("帮我做一个fps射击游戏", TaskClass::Code),
            (
                "搜索今天2026年8月17日的AI新闻，给出3-5条最重要的新闻摘要，标注来源链接",
                TaskClass::Research,
            ),
            (
                "用HTML+JavaScript+Canvas做一个简单的FPS射击游戏，保存为 fps-game.html，包含第一人称视角、敌人、射击、计分功能",
                TaskClass::Code,
            ),
            (
                "请列出当前目录下的文件，然后创建一个名为 hello.txt 的文件，内容为 Hello from Marguerite v22",
                TaskClass::Code,
            ),
            ("帮我总结并做成PPT", TaskClass::Office),
            ("使用我电脑的WPS做一个PPT", TaskClass::Office),
            ("使用浏览器查广西港妙科技", TaskClass::Research),
            (
                "你直接帮我优化你自己，全程联网搜集资料优化，资料收集资料不够就自己优化自己，这个项目文件夹是你的源码",
                TaskClass::Research,
            ),
            ("写一首关于春天的五言绝句", TaskClass::Writing),
            (
                "把这句话翻译成英文：今天天气很好。只输出译文。",
                TaskClass::Writing,
            ),
            (
                "为周三上午10点项目评审会写一封中文会议通知邮件，包含主题/时间/地点/议程四项。",
                TaskClass::Writing,
            ),
            (
                "用 Python 写一个函数判断回文（忽略大小写和空格），附测试。",
                TaskClass::Code,
            ),
            (
                "帮我规划一个完整的个人博客系统：文章发布、评论、标签分类三大功能的技术方案与实施步骤",
                TaskClass::Code,
            ),
            ("搜索一下今天的科技新闻，给我三条摘要", TaskClass::Research),
            (
                "在任务 API 中加入白名单校验，并保持统一错误响应。",
                TaskClass::Code,
            ),
            (
                "实现 page 与 limit 参数，默认 page=1、limit=20，并拒绝超出上限的 limit。",
                TaskClass::Code,
            ),
            (
                "Build me a polished first-person shooter game",
                TaskClass::Code,
            ),
            ("重构登录模块并添加单元测试", TaskClass::Code),
            ("Summarize the latest gateway logs", TaskClass::Writing),
            (
                "写一个单文件 HTML 番茄钟应用并保存为文件 pomodoro.html：包含开始/暂停/重置三个按钮、25 分钟倒计时、深色主题、时间到用 Web Audio 播一声提示。要求可直接双击打开使用。",
                TaskClass::Code,
            ),
            (
                "请创建一个 Excel 文件 ops-budget.xlsx 并保存：两列（科目 / 金额），包含 4 行（人力、差旅、设备、其他）与合计行。",
                TaskClass::Office,
            ),
            (
                "请生成一份 PPT 文件 q4-review.pptx 并保存：共 5 页（封面 / 业绩概览 / 问题与挑战 / 下季度计划 / 结语），每页标题加 3 条要点。",
                TaskClass::Office,
            ),
            (
                "请生成一份 Word 文档 vendor-review.docx 并保存：供应商合规审阅报告，包含标题、审阅结论（一句话）、风险点 3 条（每条含风险等级）、整改建议 2 条。",
                TaskClass::Office,
            ),
            ("帮我查一下明天的天气", TaskClass::Research),
            (
                "请从零构建一个 Rust 命令行编译器项目：先做词法分析、再做语法分析、语义检查、中间代码生成、目标代码优化，最后用基准测试验证正确性并撰写完整文档。",
                TaskClass::Code,
            ),
            (
                "系统性排查这个项目，说一下这个项目有什么问题",
                TaskClass::Code,
            ),
            ("操控我的电脑打开微信", TaskClass::Desktop),
            (
                "操控我的电脑打开WPS做一份蓝桥杯项目SWOT分析，项目你定",
                TaskClass::Desktop,
            ),
            (
                "帮我生成一张玛格丽特公主在雪山之巅的玛格丽特山顶补给站的图片",
                TaskClass::Media,
            ),
            ("帮我做一个自我介绍Word文档", TaskClass::Office),
        ];
        let mut correct = 0usize;
        let mut failures = Vec::new();
        for (text, expected) in CORPUS {
            let actual = TaskClass::classify(text);
            if actual == *expected {
                correct += 1;
            } else {
                failures.push((text, expected, actual));
            }
        }
        let accuracy = correct as f64 / CORPUS.len() as f64;
        eprintln!(
            "classification corpus accuracy: {correct}/{}/ {:.1}%",
            CORPUS.len(),
            accuracy * 100.0
        );
        for (text, expected, actual) in &failures {
            eprintln!(
                "  FAIL expected={} actual={} text={text}",
                expected.as_str(),
                actual.as_str()
            );
        }
        assert!(
            accuracy >= 0.95,
            "分类准确率低于 95%：{correct}/{} ({:.1}%)",
            CORPUS.len(),
            accuracy * 100.0
        );
    }

    #[test]
    fn regression_phrase_is_code_not_data() {
        assert_eq!(
            TaskClass::classify("修复 Rust 编译错误并补回归测试"),
            TaskClass::Code
        );
        assert_eq!(
            TaskClass::classify("对销售数据做回归分析并画图表"),
            TaskClass::Data
        );
    }

    #[test]
    fn wps_ppt_is_office_not_desktop() {
        assert_eq!(TaskClass::classify("使用我电脑的WPS做一个PPT"), TaskClass::Office);
        assert_eq!(
            TaskClass::classify("操控我的电脑打开WPS做一份SWOT分析"),
            TaskClass::Desktop
        );
    }

    #[test]
    fn record_tool_result_updates_hit_rate() {
        let router = temp_router("record");
        router.record_tool_result(Some("sess-record"), "shell_exec", true, "{}");
        router.record_tool_result(Some("sess-record"), "shell_exec", false, "{}");
        router.record_tool_result(
            Some("sess-record"),
            "use_skill",
            true,
            r#"{"name":"pptx-craft"}"#,
        );
        let inner = router.inner.lock().unwrap_or_else(|e| e.into_inner());
        let shell = inner
            .stats
            .stats
            .get("tool:shell_exec")
            .expect("shell stat");
        assert_eq!(shell.calls, 2);
        assert_eq!(shell.successes, 1);
        let skill = inner
            .stats
            .stats
            .get("skill:pptx-craft")
            .expect("skill stat");
        assert_eq!(skill.calls, 1);
        assert_eq!(skill.successes, 1);
    }
}
