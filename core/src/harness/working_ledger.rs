//! WIRING_STATE: wired
//!
//! 工作账本（Working Ledger）：把「任务此刻已核验到哪」投影成五槽状态。
//!
//! 生产引用点：`orchestration/mod.rs::record_working_ledger`（回合收口时写入）、
//! `agent/stream_loop.rs`（loop 档每批工具收口后经 [`tier_of`] + [`reanchor`] 重投影；
//! 回合边界经 [`context_block`] 把账本放进模型上下文）、
//! `orchestration/mod.rs::run_solo_tool_loop` 与
//! `gateway/harness_rpc.rs`（`harness.working_ledger` 只读 + `harness.profile` 机制档位）。
//! 「已接线」只指这些引用点存在。注入开关见 [`CONTEXT_INJECTION_ENV`]（别名
//! [`CONTEXT_INJECTION_ENV_ALIAS`]），**默认关闭**（理由见该常量文档）。
//!
//! 设计提案：`docs/design/2026-11-25-cognitive-control-plane.md` §3.0–3.1。
//!
//! # 它是什么
//! [`WorkingLedger`] 是 [`crate::governance::task_contract`] 的评估结果与
//! [`crate::governance::completion_gate`] 的裁决的**只读投影**，固定五槽：
//! `Goal`（目标）/ `Core`（硬约束）/ `Verified`（已核验，带验证者）/ `Open`（未解）/
//! `Next`（下一步）。界面读它来显示「已核验进度」；是否注入模型上下文由
//! [`CONTEXT_INJECTION_ENV`] 决定（[`context_block`] 只产出文本块，装配与插入位置由
//! `agent/stream_loop.rs` 在回合边界做一次）。
//!
//! # 它不是什么（改这里之前先读）
//! - 不是新的事实源：没有任何入口可以让调用方「声明」某项已验证，`verified` 只收录
//!   来自完成门禁或任务契约评估的条目。
//! - 完成门禁放行 ≠ 已核验：门禁拦的是幻觉与空产出；没有产物证据时状态是
//!   [`LedgerProgress::GatePassed`]，不是 `Verified`。
//! - 不改变发给模型的任何字节，也不落盘（进程内、按会话、只留最近一个回合）。

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};

use crate::agent::budget_policy::TaskScale;
use crate::governance::completion_gate::{BlockReason, CompletionVerdict};
use crate::governance::settlement::TerminalSettlement;
use crate::governance::task_contract::{Gap, TaskStatus};

// MAGIC-NUMBERS: 账本各槽的硬上限。定长是设计的一部分（注意力预算），不是随手值。
/// 目标槽最多保留的字符数。
const GOAL_CHARS: usize = 160;
/// 单条约束 / 已核验 / 未解条目最多保留的字符数。
const ITEM_CHARS: usize = 120;
/// 约束槽条目上限。
const CORE_ITEMS: usize = 6;
/// 已核验槽条目上限。
const VERIFIED_ITEMS: usize = 8;
/// 未解槽条目上限。
const OPEN_ITEMS: usize = 8;
/// 渲染文本的字符上限（将来注入上下文时的注意力预算量级）。
const RENDER_CHARS: usize = 1200;
/// 进程内最多跟踪的会话数（超出丢最旧回合）。
const TRACKED_SESSIONS: usize = 32;
/// 回合序号自增步长。
const TURN_SEQ_STEP: u64 = 1;
/// 截断标记。
const ELLIPSIS: &str = "…";
/// 渲染被截断时的结尾标记。
const RENDER_TRUNCATED: &str = "…（已截断）\n";
/// 未提供目标文本时的占位。
const UNTITLED_GOAL: &str = "（无目标文本）";
/// 完成门禁作为验证者的名字。
const COMPLETION_GATE_CHECKER: &str = "completion_gate";
/// 任务契约评估作为验证者的名字。
const TASK_CONTRACT_CHECKER: &str = "task_contract";
/// 主循环回合的硬约束：完成声明须有可核验证据。
const CORE_INVARIANT: &str = "完成声明须有可核验证据：产物非空、必需产物落盘、无敷衍话术";
/// 单批工具失败最多带进未解槽的条数（与别的槽共用注意力预算，不是全量日志）。
const REANCHOR_MAX_FAILURES: usize = 3;
/// 账本注入模型上下文的开关名（`=1` 才算开）。
///
/// **默认关闭**的理由（P1 设计主张二）：账本位于动态区，一旦拼进消息序列就会改变
/// 发给模型的字节；在「稳定前缀哈希不变」被独立验证之前，默认开启会伤 KV 缓存命中率，
/// 也会让同一任务在开关两侧不可比。A/B 通过它逐次切换，不靠改代码。
pub const CONTEXT_INJECTION_ENV: &str = "MARGUERITE_HARNESS_LEDGER_CONTEXT";
/// 注入开关的第二个名字（功能开关命名法）。
///
/// 两个名字**任一**为 `1` 即打开。保留旧名是因为设计文档 §3.1 与已做的 A/B 记录
/// 都按旧名引用；新部署脚本按功能开关的命名法写这个名字。
pub const CONTEXT_INJECTION_ENV_ALIAS: &str = "MARGUERITE_FEATURE_LEDGER_IN_CONTEXT";
/// 注入块的头部：明确这是只读投影，防止模型把它当成新指令或完成证据。
/// 公开是因为 `agent/stream_loop.rs` 用它在回合边界判重（同一回合只插一次）。
pub const CONTEXT_BLOCK_HEADER: &str =
    "【工作账本（回合边界的只读投影；不是新指令，也不构成完成证据）】\n";

/// 机制档位：决定这一回合加载多少认知控制机制。
///
/// `fast` 不加载额外机制（简单问答的账本只有噪声）；`full` 建工作账本；
/// `loop` 在 `full` 之上另加检查点与回退（未实现，先占位）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PassTier {
    Fast,
    Full,
    Loop,
}

impl PassTier {
    /// 由既有的任务规模档位推导，不另造一套分类器。
    pub fn from_scale(scale: TaskScale) -> Self {
        match scale {
            TaskScale::Simple => Self::Fast,
            TaskScale::Standard => Self::Full,
            TaskScale::Complex | TaskScale::Deep => Self::Loop,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Fast => "fast",
            Self::Full => "full",
            Self::Loop => "loop",
        }
    }

    /// fast 档不建账本。
    pub fn keeps_ledger(self) -> bool {
        !matches!(self, Self::Fast)
    }
}

/// 本回合实际开着哪些认知控制机制（A/B 对照的标签，随账本一起留痕）。
///
/// 只登记**已实现**的机制；设计里仍属 `[plan]` 的独立复核 / 工具预览不入表，
/// 避免把「打算做」写成「已开启」。`verification` 指既有的完成门禁——它在所有档位
/// 都生效，不是本提案新增的东西，但列出来才能回答「这一轮的完成判定靠什么」。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MechanismProfile {
    /// 机制档位（fast / full / loop）。
    pub tier: PassTier,
    /// 工作账本（回合收口投影 / loop 档回合内建账本）。
    pub ledger: bool,
    /// 每批工具后重投影账本（仅 loop 档）。
    pub reanchor: bool,
    /// 完成门禁（既有能力，所有档位都在）。
    pub verification: bool,
    /// 账本是否被放进模型上下文（开关默认关闭，见 [`CONTEXT_INJECTION_ENV`]）。
    pub context_injection: bool,
}

impl MechanismProfile {
    /// 按档位与环境开关解析。`fast` 档不加载任何额外机制，也不注入上下文。
    pub fn resolve(tier: PassTier) -> Self {
        Self::resolve_with(tier, context_injection_switch())
    }

    /// 纯函数版本（测试与 A/B 用）：不读环境变量。
    pub fn resolve_with(tier: PassTier, context_injection: bool) -> Self {
        match tier {
            PassTier::Fast => Self {
                tier,
                ledger: false,
                reanchor: false,
                verification: true,
                context_injection: false,
            },
            PassTier::Full => Self {
                tier,
                ledger: true,
                reanchor: false,
                verification: true,
                context_injection,
            },
            PassTier::Loop => Self {
                tier,
                ledger: true,
                reanchor: true,
                verification: true,
                context_injection,
            },
        }
    }

    /// 稳定标签集合（顺序固定，只列**实际开着**的机制）。A/B 的分组键用它。
    pub fn tags(&self) -> Vec<&'static str> {
        let mut tags = vec![self.tier.as_str()];
        if self.ledger {
            tags.push("ledger");
        }
        if self.reanchor {
            tags.push("reanchor");
        }
        if self.verification {
            tags.push("verification");
        }
        if self.context_injection {
            tags.push("context_injection");
        }
        tags
    }
}

/// 账本注入开关是否打开（[`CONTEXT_INJECTION_ENV`] 或
/// [`CONTEXT_INJECTION_ENV_ALIAS`] 任一为 `1` 才算开）。
fn context_injection_switch() -> bool {
    [CONTEXT_INJECTION_ENV, CONTEXT_INJECTION_ENV_ALIAS]
        .iter()
        .any(|name| std::env::var(name).is_ok_and(|value| switch_is_on(&value)))
}

/// 开关取值的唯一判定（纯函数，便于单测；不做 trim 之外的猜测）。
fn switch_is_on(raw: &str) -> bool {
    raw.trim() == "1"
}

/// 账本状态。注意 `GatePassed` 与 `Verified` 是两件事：前者只是没被拦，后者有证据。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LedgerProgress {
    /// 必需验收点全部有已核验证据。
    Verified,
    /// 部分必需验收点有已核验证据，仍有明确缺口。
    Partial,
    /// 已收口，但验收点只有自述、没有已核验证据。
    Unverified,
    /// 完成门禁放行，但本回合没有可核验的产物证据。
    GatePassed,
    /// 被完成门禁或证据门拦下。
    Blocked,
}

impl LedgerProgress {
    pub fn from_task(status: TaskStatus) -> Self {
        match status {
            TaskStatus::DoneVerified => Self::Verified,
            TaskStatus::DoneUnverified => Self::Unverified,
            TaskStatus::Blocked => Self::Blocked,
            TaskStatus::Partial => Self::Partial,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Verified => "verified",
            Self::Partial => "partial",
            Self::Unverified => "unverified",
            Self::GatePassed => "gate_passed",
            Self::Blocked => "blocked",
        }
    }
}

/// 必需验收点的覆盖：有已核验证据的 / 全部必需的。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Coverage {
    pub verified: usize,
    pub required: usize,
}

/// 一条已核验条目：谁验的、验出了什么、覆盖到哪里。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VerifiedEntry {
    pub checker: String,
    pub summary: String,
    pub coverage: String,
}

impl VerifiedEntry {
    fn new(checker: &str, summary: impl Into<String>, coverage: &str) -> Self {
        Self {
            checker: checker.to_string(),
            summary: clip(&summary.into(), ITEM_CHARS),
            coverage: coverage.to_string(),
        }
    }
}

/// 五槽工作账本。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkingLedger {
    pub pass_tier: PassTier,
    pub status: LedgerProgress,
    pub goal: String,
    pub core: Vec<String>,
    pub verified: Vec<VerifiedEntry>,
    pub open: Vec<String>,
    pub next: Option<String>,
    pub coverage: Option<Coverage>,
    /// 本回合开着的机制（A/B 标签；随快照一起暴露给 `harness.profile` / 界面）。
    pub profile: MechanismProfile,
}

impl WorkingLedger {
    /// 从完成门禁裁决投影。这是主循环回合的默认路径，不依赖任何灰度开关。
    ///
    /// 只投影门禁**实际数过**的东西：`allowed` 且契约声明了必需产物，说明
    /// `CompletionGate::evaluate` 已逐个核验落盘与非空；`allowed` 但没有这些证据时，
    /// 状态落在 `GatePassed`，`verified` 为空。
    pub fn from_verdict(goal: &str, tier: PassTier, verdict: &CompletionVerdict) -> Self {
        let count = |key: &str| {
            verdict
                .evidence
                .get(key)
                .and_then(|value| value.parse::<usize>().ok())
                .unwrap_or(0)
        };
        let flag = |key: &str| verdict.evidence.get(key).map(String::as_str) == Some("true");

        let mut verified = Vec::new();
        if verdict.allowed {
            let required = count("artifacts_count");
            let passed = count("verification_passed_count");
            if required > 0 {
                verified.push(VerifiedEntry::new(
                    COMPLETION_GATE_CHECKER,
                    format!("契约声明的 {required} 个必需产物已落盘、非空且容器格式合法"),
                    "必需产物",
                ));
            }
            if passed > 0 {
                verified.push(VerifiedEntry::new(
                    COMPLETION_GATE_CHECKER,
                    format!("回复中声称的 {passed} 项产物核验通过"),
                    "声称产物",
                ));
            }
            if flag("has_substance") {
                verified.push(VerifiedEntry::new(
                    COMPLETION_GATE_CHECKER,
                    "最终回复含实质内容，未检出敷衍话术",
                    "最终回复",
                ));
            }
        }

        let open = verdict
            .blocked_by
            .iter()
            .map(|reason| reason.as_str().to_string())
            .chain(verdict.warnings.iter().cloned());

        Self {
            pass_tier: tier,
            status: if verdict.allowed {
                LedgerProgress::GatePassed
            } else {
                LedgerProgress::Blocked
            },
            goal: head_line(goal),
            core: vec![CORE_INVARIANT.to_string()],
            verified,
            open: clamp_items(open, OPEN_ITEMS),
            next: next_step(&verdict.blocked_by, None),
            coverage: None,
            profile: MechanismProfile::resolve(tier),
        }
    }

    /// 回合内起点：只有目标与硬约束，没有任何已核验项（loop 档专用）。
    ///
    /// 为什么需要它：重锚要有一个可被覆盖的基座。没有起点时，回合内每批工具后都
    /// 无从投影；有了起点，`after_tool_batch` 只追加**真实发生**的工具失败，
    /// 绝不补写 `verified`。
    pub fn seed(goal: &str, tier: PassTier) -> Self {
        Self {
            pass_tier: tier,
            status: LedgerProgress::Unverified,
            goal: head_line(goal),
            core: vec![CORE_INVARIANT.to_string()],
            verified: Vec::new(),
            open: Vec::new(),
            next: None,
            coverage: None,
            profile: MechanismProfile::resolve(tier),
        }
    }

    /// 一批工具结束后的重投影：把**真实工具失败**追加进未解槽，并给出带诊断的下一步。
    ///
    /// 只改 `open` / `next` 两槽：`verified` 仍然只由验证器写入，`status` 不因一批工具
    /// 而改判（完成与否仍由回合收口的门禁/结算决定）。非 loop 档原样返回。
    pub fn after_tool_batch(&self, failures: &[String]) -> Self {
        if !self.profile.reanchor || failures.is_empty() {
            return self.clone();
        }
        let mut next = self.clone();
        let existing = next.open.iter().cloned();
        let appended = failures
            .iter()
            .take(REANCHOR_MAX_FAILURES)
            .map(|failure| format!("工具批次失败：{failure}"));
        next.open = clamp_items(existing.chain(appended), OPEN_ITEMS);
        next.next = Some("对失败工具带诊断重试；不要原样重发".to_string());
        next
    }

    /// 从回合终态结算投影（编队内核 / 可靠性引擎开启时的路径）。
    /// `verified` 只收 `satisfied` 的验收点 —— 契约评估里的 `satisfied` 已经要求
    /// 证据来自异体复核者，执行器自证进不来。
    pub fn from_settlement(goal: &str, tier: PassTier, settlement: &TerminalSettlement) -> Self {
        let assessment = &settlement.assessment;
        let required: Vec<_> = assessment
            .criteria
            .iter()
            .filter(|criterion| criterion.required)
            .collect();
        let verified_required = required
            .iter()
            .filter(|criterion| criterion.satisfied)
            .count();
        let verified = assessment
            .criteria
            .iter()
            .filter(|criterion| criterion.satisfied)
            .take(VERIFIED_ITEMS)
            .map(|criterion| {
                VerifiedEntry::new(
                    TASK_CONTRACT_CHECKER,
                    criterion.description.clone(),
                    &format!("已核验证据 {} 份", criterion.evidence_count),
                )
            })
            .collect();
        let open = assessment
            .gaps
            .iter()
            .map(|gap| format!("{}：{}", gap.description, gap.reason));

        Self {
            pass_tier: tier,
            status: LedgerProgress::from_task(settlement.status),
            goal: head_line(goal),
            core: clamp_items(
                required
                    .iter()
                    .map(|criterion| criterion.description.clone()),
                CORE_ITEMS,
            ),
            verified,
            open: clamp_items(open, OPEN_ITEMS),
            next: next_step(&[], assessment.gaps.first()),
            coverage: (!required.is_empty()).then_some(Coverage {
                verified: verified_required,
                required: required.len(),
            }),
            profile: MechanismProfile::resolve(tier),
        }
    }

    /// 定长、确定性的文本投影：同一份账本永远渲染出同一串字节，不含时间戳。
    pub fn render(&self) -> String {
        let coverage = self.coverage.map_or_else(String::new, |c| {
            format!("｜覆盖 {}/{}", c.verified, c.required)
        });
        let mut out = format!(
            "工作账本｜档位 {}｜状态 {}{coverage}\n目标：{}\n",
            self.pass_tier.as_str(),
            self.status.as_str(),
            self.goal
        );
        out.push_str("约束：\n");
        push_list(&mut out, self.core.iter().map(String::as_str));
        out.push_str("已核验：\n");
        let verified: Vec<String> = self
            .verified
            .iter()
            .map(|entry| {
                format!(
                    "[{}] {}（{}）",
                    entry.checker, entry.summary, entry.coverage
                )
            })
            .collect();
        push_list(&mut out, verified.iter().map(String::as_str));
        out.push_str("未解：\n");
        push_list(&mut out, self.open.iter().map(String::as_str));
        let next = self.next.as_deref().unwrap_or("无");
        out.push_str("下一步：");
        out.push_str(next);
        out.push('\n');
        clip_render(&out)
    }
}

/// 按第一条拦截理由或第一个缺口给出下一步；两者都没有时返回 `None`。
fn next_step(blocked: &[BlockReason], first_gap: Option<&Gap>) -> Option<String> {
    if let Some(reason) = blocked.first() {
        return Some(suggest_for(reason).to_string());
    }
    first_gap.map(|gap| clip(&format!("补齐证据：{}", gap.reason), ITEM_CHARS))
}

fn suggest_for(reason: &BlockReason) -> &'static str {
    match reason {
        BlockReason::VerificationFailed => "修正未通过核验的产物，重跑同一条核验命令",
        BlockReason::VerificationMissing => "为声称的产物补一条可复现的核验（命令输出或哈希）",
        BlockReason::TimePressure => "复核产出是否完整；不完整就重跑",
        BlockReason::PlacationDetected => "要求给出具体改动与验证结果，而不是口头保证",
        BlockReason::EmptyResult | BlockReason::MissingArtifact => "补齐并落盘本回合的必需产物",
    }
}

fn push_list<'a>(out: &mut String, items: impl Iterator<Item = &'a str>) {
    let mut any = false;
    for item in items {
        out.push_str("- ");
        out.push_str(item);
        out.push('\n');
        any = true;
    }
    if !any {
        out.push_str("- 无\n");
    }
}

fn clip(text: &str, max_chars: usize) -> String {
    let trimmed = text.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    let mut out: String = trimmed.chars().take(max_chars).collect();
    out.push_str(ELLIPSIS);
    out
}

fn clip_render(text: &str) -> String {
    if text.chars().count() <= RENDER_CHARS {
        return text.to_string();
    }
    let mut out: String = text.chars().take(RENDER_CHARS).collect();
    out.push_str(RENDER_TRUNCATED);
    out
}

fn clamp_items(items: impl IntoIterator<Item = String>, max_items: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in items {
        let item = clip(&item, ITEM_CHARS);
        if item.is_empty() || out.contains(&item) {
            continue;
        }
        if out.len() >= max_items {
            break;
        }
        out.push(item);
    }
    out
}

/// 取第一条非空行当目标，并跳过开头被一对同名标签包裹的注入上下文。
///
/// 计划子步骤的任务文本是一层写给模型看的包装（`【计划子步骤 …｜标题】\n整体目标：…`），
/// 这类回合的目标取**步骤标题**，解析由拥有该格式的 `plan::runner` 提供。
fn head_line(text: &str) -> String {
    if let Some(title) = crate::plan::runner::substep_title(text.trim()) {
        return clip(title, GOAL_CHARS);
    }
    strip_leading_wrapped_tag(text.trim())
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .map_or_else(|| UNTITLED_GOAL.to_string(), |line| clip(line, GOAL_CHARS))
}

fn strip_leading_wrapped_tag(text: &str) -> &str {
    let Some(rest) = text.strip_prefix('<') else {
        return text;
    };
    let Some(open_end) = rest.find('>') else {
        return text;
    };
    let tag = &rest[..open_end];
    if tag.is_empty() || tag.starts_with('/') || tag.contains(char::is_whitespace) {
        return text;
    }
    let close = format!("</{tag}>");
    match text.find(close.as_str()) {
        Some(at) => &text[at + close.len()..],
        None => text,
    }
}

/// 某会话最近一个回合的账本快照。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LedgerSnapshot {
    pub session: String,
    pub turn_seq: u64,
    pub at_ms: i64,
    pub ledger: WorkingLedger,
}

static STORE: OnceLock<Mutex<HashMap<String, LedgerSnapshot>>> = OnceLock::new();
static TURN_SEQ: AtomicU64 = AtomicU64::new(0);

fn store() -> &'static Mutex<HashMap<String, LedgerSnapshot>> {
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 记下某会话本回合的账本（覆盖该会话上一回合），返回这份快照。
pub fn record(session: &str, ledger: WorkingLedger) -> LedgerSnapshot {
    let snapshot = LedgerSnapshot {
        session: session.to_string(),
        turn_seq: TURN_SEQ.fetch_add(TURN_SEQ_STEP, Ordering::SeqCst),
        at_ms: chrono::Utc::now().timestamp_millis(),
        ledger,
    };
    let mut guard = store()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    guard.insert(session.to_string(), snapshot.clone());
    evict_oldest(&mut guard);
    snapshot
}

/// 超出跟踪上限时丢掉回合序号最旧的会话。对任意 map 可测，不依赖进程级存储。
fn evict_oldest(store: &mut HashMap<String, LedgerSnapshot>) {
    while store.len() > TRACKED_SESSIONS {
        let oldest = store
            .values()
            .min_by_key(|entry| entry.turn_seq)
            .map(|entry| entry.session.clone());
        match oldest {
            Some(session) => {
                store.remove(&session);
            }
            None => break,
        }
    }
}

/// 读某会话最近一个回合的账本；没有记录时返回 `None`，不编造。
pub fn latest(session: &str) -> Option<LedgerSnapshot> {
    store()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .get(session)
        .cloned()
}

/// 只读访问器：某会话**当前账本**所属的档位，没有账本时返回 `None`。
///
/// 给回环自己判定「这一批工具要不要重投影」用（`agent/stream_loop.rs`）。
/// 不建账本、不改快照、不做投影 —— 投影逻辑仍只有 [`WorkingLedger::after_tool_batch`]
/// 一处，调用方不得复制一份。
pub fn tier_of(session: &str) -> Option<PassTier> {
    latest(session).map(|snapshot| snapshot.ledger.pass_tier)
}

/// loop 档的一批工具跑完后，把失败重投影进账本并覆盖该会话快照。
///
/// 没有快照（不是 loop 档 / 还没建账本）时返回 `None` —— 不凭空造一个账本。
pub fn reanchor(session: &str, failures: &[String]) -> Option<LedgerSnapshot> {
    let current = latest(session)?;
    if !current.ledger.profile.reanchor {
        return None;
    }
    Some(record(session, current.ledger.after_tool_batch(failures)))
}

/// 账本进模型上下文的文本块（回合边界读一次，回合内冻结）。
///
/// 开关关闭、没有快照、或该回合不注入时返回 `None`。渲染是确定性的
/// （[`WorkingLedger::render`] 不含时间戳），同一快照永远得到同一串字节。
pub fn context_block(session: &str) -> Option<String> {
    context_block_with(session, context_injection_switch())
}

/// 纯函数版本（测试与 A/B 用）：`enabled` 由调用方给出，不读环境变量。
///
/// 判定只看**当前开关**与快照档位（fast 不加载机制，也就不注入），不看快照里
/// 历史那次解析的 `context_injection` —— 否则在两次回合之间打开开关会静默失效一轮。
pub fn context_block_with(session: &str, enabled: bool) -> Option<String> {
    if !enabled {
        return None;
    }
    let snapshot = latest(session)?;
    if !snapshot.ledger.pass_tier.keeps_ledger() {
        return None;
    }
    let mut out = String::from(CONTEXT_BLOCK_HEADER);
    out.push_str(&snapshot.ledger.render());
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::governance::completion_gate::VerificationStatus;
    use crate::governance::settlement::{settle_turn, TURN_ARTIFACT_CRITERION};
    use crate::governance::task_contract::{EvidenceOrigin, EvidenceRecord};
    use crate::governance::CostMetrics;

    /// 淘汰测试额外塞入的会话数。
    const SPILL_SESSIONS: usize = 2;
    /// 目标超出上限的字符数。
    const OVERFLOW_CHARS: usize = 40;

    fn allowed_with(pairs: &[(&str, &str)]) -> CompletionVerdict {
        let mut verdict = CompletionVerdict::allowed();
        for (key, value) in pairs {
            verdict
                .evidence
                .insert((*key).to_string(), (*value).to_string());
        }
        verdict
    }

    #[test]
    fn pass_tier_maps_task_scale() {
        assert_eq!(PassTier::from_scale(TaskScale::Simple), PassTier::Fast);
        assert_eq!(PassTier::from_scale(TaskScale::Standard), PassTier::Full);
        assert_eq!(PassTier::from_scale(TaskScale::Complex), PassTier::Loop);
        assert_eq!(PassTier::from_scale(TaskScale::Deep), PassTier::Loop);
        assert_eq!(PassTier::Loop.as_str(), "loop");
    }

    #[test]
    fn fast_tier_does_not_keep_a_ledger() {
        assert!(!PassTier::Fast.keeps_ledger());
        assert!(PassTier::Full.keeps_ledger());
        assert!(PassTier::Loop.keeps_ledger());
    }

    /// 门禁放行但没有产物证据：不得写成「已核验」。
    #[test]
    fn gate_pass_without_evidence_is_not_verified() {
        let ledger = WorkingLedger::from_verdict(
            "把 README 的安装步骤补全\n顺便检查链接",
            PassTier::Full,
            &CompletionVerdict::allowed(),
        );
        assert_eq!(ledger.status, LedgerProgress::GatePassed);
        assert!(ledger.verified.is_empty());
        assert!(ledger.open.is_empty());
        assert!(ledger.next.is_none());
        assert!(ledger.coverage.is_none());
        assert_eq!(ledger.goal, "把 README 的安装步骤补全");
        assert_eq!(ledger.core, vec![CORE_INVARIANT.to_string()]);
    }

    #[test]
    fn allowed_verdict_projects_only_what_the_gate_counted() {
        let verdict = allowed_with(&[
            ("artifacts_count", "2"),
            ("verification_passed_count", "1"),
            ("has_substance", "true"),
        ]);
        let ledger = WorkingLedger::from_verdict("出一份周报", PassTier::Full, &verdict);
        assert_eq!(ledger.status, LedgerProgress::GatePassed);
        assert_eq!(ledger.verified.len(), 3);
        assert!(ledger
            .verified
            .iter()
            .all(|entry| entry.checker == COMPLETION_GATE_CHECKER));
        assert!(ledger.verified[0].summary.contains("2 个必需产物"));
        assert!(ledger.verified[1].summary.contains("1 项产物"));

        // `has_substance` 为 false 时不收录那条，也不把放行改判为阻断。
        let no_substance = allowed_with(&[("has_substance", "false")]);
        let ledger = WorkingLedger::from_verdict("出一份周报", PassTier::Full, &no_substance);
        assert_eq!(ledger.status, LedgerProgress::GatePassed);
        assert!(ledger.verified.is_empty());
    }

    #[test]
    fn blocked_verdict_lists_reasons_once_and_gives_a_next_step() {
        let mut verdict = allowed_with(&[("artifacts_count", "1")]);
        verdict.allowed = false;
        verdict.blocked_by.push(BlockReason::VerificationFailed);
        verdict
            .warnings
            .push("反幻觉验证未通过: 哈希不匹配".to_string());
        verdict
            .warnings
            .push("反幻觉验证未通过: 哈希不匹配".to_string());
        let ledger = WorkingLedger::from_verdict("出一份周报", PassTier::Loop, &verdict);
        assert_eq!(ledger.status, LedgerProgress::Blocked);
        // 被拦时即使证据表里有计数，也不得进已核验槽。
        assert!(ledger.verified.is_empty());
        assert_eq!(
            ledger.open,
            vec!["声称的产物未通过核验", "反幻觉验证未通过: 哈希不匹配"]
        );
        assert_eq!(
            ledger.next.as_deref(),
            Some(suggest_for(&BlockReason::VerificationFailed))
        );
    }

    #[test]
    fn goal_skips_wrapped_context_and_is_clipped() {
        let ledger = WorkingLedger::from_verdict(
            "<file_context>\npath: src/lib.rs\n</file_context>\n\n修复 src/lib.rs 的空指针\n细节略",
            PassTier::Full,
            &CompletionVerdict::allowed(),
        );
        assert_eq!(ledger.goal, "修复 src/lib.rs 的空指针");

        let long = "长".repeat(GOAL_CHARS + OVERFLOW_CHARS);
        let ledger =
            WorkingLedger::from_verdict(&long, PassTier::Full, &CompletionVerdict::allowed());
        assert_eq!(
            ledger.goal.chars().count(),
            GOAL_CHARS + ELLIPSIS.chars().count()
        );
        assert!(ledger.goal.ends_with(ELLIPSIS));

        let ledger =
            WorkingLedger::from_verdict("   \n  ", PassTier::Full, &CompletionVerdict::allowed());
        assert_eq!(ledger.goal, UNTITLED_GOAL);
    }

    /// 计划子步骤的回合：目标槽是步骤标题，不是写给模型看的整段包装
    /// （2026-11-25 实机回合暴露：目标槽混进了「【计划子步骤 …】」）。
    /// 任务文本用执行器自己的头部部件拼出——格式变了，这里与解析一起变。
    #[test]
    fn goal_of_a_plan_substep_is_the_step_title_not_the_wrapper() {
        use crate::plan::runner::{SUBSTEP_HEAD, SUBSTEP_HEAD_END, SUBSTEP_TITLE_SEP};
        let task = format!(
            "{SUBSTEP_HEAD}step-2{SUBSTEP_TITLE_SEP}[文档] 写一份报告】标题里也有右括号{SUBSTEP_HEAD_END}用户的原始请求\n\n请完成上述子步骤。"
        );
        let ledger =
            WorkingLedger::from_verdict(&task, PassTier::Full, &CompletionVerdict::allowed());
        assert_eq!(ledger.goal, "[文档] 写一份报告】标题里也有右括号");

        // 不是这个格式的文本不受影响；头部残缺时不猜，回退到原规则。
        assert_eq!(crate::plan::runner::substep_title("普通请求\n第二行"), None);
        let broken = format!("{SUBSTEP_HEAD}step-1{SUBSTEP_HEAD_END}目标");
        assert!(crate::plan::runner::substep_title(&broken).is_none());
    }

    fn verified_hash_evidence(origin: EvidenceOrigin) -> EvidenceRecord {
        EvidenceRecord::hash(TURN_ARTIFACT_CRITERION, "sha256", "9f2c4a7e1b3d5f60", None)
            .with_verification(VerificationStatus::Passed)
            .with_origin(origin)
    }

    #[test]
    fn settlement_without_evidence_is_blocked_with_zero_coverage() {
        let settlement = settle_turn("t", &[], 0, 0, 0, CostMetrics::default())
            .expect("无证据也能结算，只是落阻断");
        assert_eq!(settlement.status, TaskStatus::Blocked);
        let ledger = WorkingLedger::from_settlement("修掉登录超时", PassTier::Loop, &settlement);
        assert_eq!(ledger.status, LedgerProgress::Blocked);
        assert_eq!(
            ledger.coverage,
            Some(Coverage {
                verified: 0,
                required: 1
            })
        );
        assert!(ledger.verified.is_empty());
        assert_eq!(ledger.open.len(), 1);
        assert!(ledger
            .next
            .as_deref()
            .is_some_and(|next| next.starts_with("补齐证据：")));
    }

    #[test]
    fn settlement_with_independent_evidence_is_verified() {
        let record = verified_hash_evidence(EvidenceOrigin::independent_replay(
            "gate-verifier",
            "main-agent",
            "sha256sum",
        ));
        let settlement = settle_turn(
            "t",
            std::slice::from_ref(&record),
            0,
            0,
            0,
            CostMetrics::default(),
        )
        .expect("异体复核证据可结算");
        assert_eq!(settlement.status, TaskStatus::DoneVerified);
        let ledger = WorkingLedger::from_settlement("修掉登录超时", PassTier::Loop, &settlement);
        assert_eq!(ledger.status, LedgerProgress::Verified);
        assert_eq!(
            ledger.coverage,
            Some(Coverage {
                verified: 1,
                required: 1
            })
        );
        assert_eq!(ledger.verified.len(), 1);
        assert_eq!(ledger.verified[0].checker, TASK_CONTRACT_CHECKER);
        assert!(ledger.open.is_empty());
        assert!(ledger.next.is_none());
        assert_eq!(ledger.core.len(), 1);
    }

    /// 执行器自证的 `Passed` 永远到不了已核验槽（不许自证）。
    #[test]
    fn executor_self_passed_evidence_never_reaches_verified() {
        let record = verified_hash_evidence(EvidenceOrigin::executor_self_check(
            "main-agent",
            "sha256sum",
        ));
        let settlement = settle_turn(
            "t",
            std::slice::from_ref(&record),
            0,
            0,
            0,
            CostMetrics::default(),
        )
        .expect("自证证据不构成终态矛盾");
        let ledger = WorkingLedger::from_settlement("修掉登录超时", PassTier::Loop, &settlement);
        assert_ne!(ledger.status, LedgerProgress::Verified);
        assert!(ledger.verified.is_empty());
        assert_eq!(
            ledger.coverage,
            Some(Coverage {
                verified: 0,
                required: 1
            })
        );
    }

    #[test]
    fn render_is_deterministic_and_capped() {
        let verdict = allowed_with(&[("artifacts_count", "1")]);
        let ledger = WorkingLedger::from_verdict("出一份周报", PassTier::Loop, &verdict);
        assert_eq!(ledger.render(), ledger.clone().render());
        let rendered = ledger.render();
        assert!(rendered.starts_with("工作账本｜档位 loop｜状态 gate_passed\n目标：出一份周报"));
        assert!(rendered.contains("[completion_gate]"));

        let mut huge = ledger;
        huge.goal = "长".repeat(RENDER_CHARS * 2);
        let rendered = huge.render();
        assert!(rendered.chars().count() <= RENDER_CHARS + RENDER_TRUNCATED.chars().count());
        assert!(rendered.ends_with(RENDER_TRUNCATED));

        let blocked = WorkingLedger::from_settlement(
            "x",
            PassTier::Loop,
            &settle_turn("t", &[], 0, 0, 0, CostMetrics::default()).expect("结算"),
        );
        assert!(blocked.render().contains("覆盖 0/1"));
    }

    /// 进程级存储只验「按会话保留最新一条」；淘汰逻辑见下面的纯函数测试 ——
    /// 往全局存储灌满数据会连带淘汰其他并行测试的条目。
    #[test]
    fn store_keeps_the_latest_snapshot_per_session() {
        static RUN: AtomicU64 = AtomicU64::new(0);
        let run = RUN.fetch_add(TURN_SEQ_STEP, Ordering::SeqCst);
        let session = format!("wl-store-{run}");
        let ledger = |goal: &str| {
            WorkingLedger::from_verdict(goal, PassTier::Full, &CompletionVerdict::allowed())
        };

        record(&session, ledger("a"));
        let first = latest(&session).expect("首条快照");
        record(&session, ledger("b"));
        let second = latest(&session).expect("覆盖后的快照");
        assert!(second.turn_seq > first.turn_seq);
        assert_eq!(second.ledger.goal, "b");
        assert_eq!(second.session, session);
        assert!(latest("wl-store-never-recorded").is_none());
    }

    /// 机制档位：fast 不加载任何额外机制；full 只有账本；loop 另加重锚。
    #[test]
    fn mechanism_profile_maps_tiers_and_tags_only_enabled_ones() {
        let fast = MechanismProfile::resolve_with(PassTier::Fast, true);
        assert!(!fast.ledger && !fast.reanchor && !fast.context_injection);
        assert_eq!(fast.tags(), vec!["fast", "verification"]);

        let full = MechanismProfile::resolve_with(PassTier::Full, false);
        assert!(full.ledger && !full.reanchor && !full.context_injection);
        assert_eq!(full.tags(), vec!["full", "ledger", "verification"]);

        let looping = MechanismProfile::resolve_with(PassTier::Loop, true);
        assert!(looping.ledger && looping.reanchor && looping.context_injection);
        assert_eq!(
            looping.tags(),
            vec![
                "loop",
                "ledger",
                "reanchor",
                "verification",
                "context_injection"
            ]
        );
    }

    /// 重锚：只追加真实工具失败，不动已核验槽与状态；非 loop 档原样返回。
    #[test]
    fn reanchor_appends_only_real_tool_failures() {
        let seeded = WorkingLedger::seed("跑一遍端到端", PassTier::Loop);
        assert_eq!(seeded.status, LedgerProgress::Unverified);
        assert!(seeded.verified.is_empty());
        assert!(seeded.open.is_empty());

        let failures = vec!["cargo_test：error[E0308]".to_string()];
        let after = seeded.after_tool_batch(&failures);
        assert_eq!(after.status, LedgerProgress::Unverified);
        assert!(after.verified.is_empty());
        assert_eq!(after.open.len(), 1);
        assert!(after.open[0].contains("cargo_test"));
        assert_eq!(
            after.next.as_deref(),
            Some("对失败工具带诊断重试；不要原样重发")
        );

        // full 档不重锚：批次失败不改变投影。
        let full = WorkingLedger::seed("跑一遍端到端", PassTier::Full);
        let untouched = full.after_tool_batch(&failures);
        assert!(untouched.open.is_empty());
        assert!(untouched.next.is_none());

        // 空批次是无操作，不制造「有失败」的假象。
        assert_eq!(seeded.after_tool_batch(&[]), seeded);
    }

    /// 注入开关：关闭 / 无快照 / 该档不注入时都返回 None，不编造上下文。
    #[test]
    fn context_block_requires_switch_snapshot_and_injecting_tier() {
        static RUN: AtomicU64 = AtomicU64::new(0);
        let session = format!("wl-ctx-{}", RUN.fetch_add(TURN_SEQ_STEP, Ordering::SeqCst));
        assert!(context_block_with(&session, true).is_none(), "无快照不注入");

        let ledger = WorkingLedger::seed("补全安装文档", PassTier::Loop);
        record(&session, ledger);
        assert!(
            context_block_with(&session, false).is_none(),
            "开关关闭不注入"
        );
        let block = context_block_with(&session, true).expect("开关打开且有快照时应注入");
        assert!(block.starts_with(CONTEXT_BLOCK_HEADER));
        assert!(block.contains("补全安装文档"));
        assert!(block.contains("工作账本｜档位 loop"));

        // fast 档不加载额外机制：即使调用方要求注入也不得注入。
        let fast_session = format!("{session}-fast");
        record(
            &fast_session,
            WorkingLedger::seed("补全安装文档", PassTier::Fast),
        );
        assert!(context_block_with(&fast_session, true).is_none());
    }

    /// 只读档位访问器：没有快照就是 `None`，三个档位如实回报（不猜、不建账本）。
    #[test]
    fn tier_of_reports_the_recorded_tier_only() {
        static RUN: AtomicU64 = AtomicU64::new(0);
        let session = format!("wl-tier-{}", RUN.fetch_add(TURN_SEQ_STEP, Ordering::SeqCst));
        assert_eq!(tier_of(&session), None, "无快照不得凭空给档位");

        record(
            &session,
            WorkingLedger::seed("跑一遍端到端", PassTier::Loop),
        );
        assert_eq!(tier_of(&session), Some(PassTier::Loop));

        record(
            &session,
            WorkingLedger::seed("跑一遍端到端", PassTier::Full),
        );
        assert_eq!(tier_of(&session), Some(PassTier::Full));
    }

    /// 注入开关的两个名字都认，取值只认 `1`（`0` / 空 / 其它文本都不开）。
    #[test]
    fn context_injection_switch_accepts_both_names_and_only_one_opens_it() {
        assert_ne!(CONTEXT_INJECTION_ENV, CONTEXT_INJECTION_ENV_ALIAS);
        assert!(switch_is_on("1"));
        assert!(switch_is_on(" 1 "));
        assert!(!switch_is_on("0"));
        assert!(!switch_is_on(""));
        assert!(!switch_is_on("true"));
        assert!(!switch_is_on("11"));
    }

    /// 进程级重锚：没有快照、或快照不是 loop 档时不得凭空造账本。
    #[test]
    fn reanchor_needs_a_loop_snapshot() {
        static RUN: AtomicU64 = AtomicU64::new(0);
        let session = format!(
            "wl-reanchor-{}",
            RUN.fetch_add(TURN_SEQ_STEP, Ordering::SeqCst)
        );
        assert!(reanchor(&session, &["没有快照".to_string()]).is_none());

        record(
            &session,
            WorkingLedger::seed("跑一遍端到端", PassTier::Full),
        );
        assert!(reanchor(&session, &["full 档不重锚".to_string()]).is_none());

        record(
            &session,
            WorkingLedger::seed("跑一遍端到端", PassTier::Loop),
        );
        let snapshot = reanchor(&session, &["cargo_test：error".to_string()]).expect("loop 应重锚");
        assert!(snapshot
            .ledger
            .open
            .iter()
            .any(|item| item.contains("cargo_test")));
        assert!(latest(&session)
            .expect("快照仍在")
            .ledger
            .open
            .iter()
            .any(|item| item.contains("cargo_test")));
    }

    #[test]
    fn eviction_drops_the_oldest_turns_once_the_cap_is_exceeded() {
        let mut local: HashMap<String, LedgerSnapshot> = HashMap::new();
        let total = TRACKED_SESSIONS + SPILL_SESSIONS;
        let ledger =
            WorkingLedger::from_verdict("x", PassTier::Full, &CompletionVerdict::allowed());
        for seq in 0..total {
            local.insert(
                format!("s{seq}"),
                LedgerSnapshot {
                    session: format!("s{seq}"),
                    turn_seq: seq as u64,
                    at_ms: 0,
                    ledger: ledger.clone(),
                },
            );
        }
        assert_eq!(local.len(), total);

        evict_oldest(&mut local);
        assert_eq!(local.len(), TRACKED_SESSIONS);
        assert!(!local.contains_key("s0"), "最旧的回合应被淘汰");
        assert!(
            !local.contains_key(&format!("s{}", SPILL_SESSIONS - 1)),
            "超出上限的那几条都应被淘汰"
        );
        assert!(
            local.contains_key(&format!("s{}", total - 1)),
            "最新的回合必须保留"
        );

        // 不超限时不得动任何条目。
        evict_oldest(&mut local);
        assert_eq!(local.len(), TRACKED_SESSIONS);
    }
}
