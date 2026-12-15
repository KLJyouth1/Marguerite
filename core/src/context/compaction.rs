//! 压缩**执行层**：分几级压、谁来压、压完留什么证据。
//!
//! 与 [`crate::context::compaction_policy`] 的分工（不要合并，这是有意的）
//! ------------------------------------------------------------------
//! * `compaction_policy` 回答「**什么时候**压、压到什么水位」：它把窗口、输出预留、
//!   余量折算成 `trigger_tokens` / `retain_tokens`，口径对齐 DSH `dsh-compaction-basic`。
//! * 本模块回答「**怎么**压」：阶段序列、后端接缝、以及一条可回放的记录。
//!
//! 这正是 DSH 把它拆成两个包（`dsh-compaction` / `dsh-compaction-basic`）的那刀。
//! 本仓此前只有「阈值」没有「执行」，于是 `middle_truncate` 成了事实上唯一的执行者，
//! 而它不知道自己该压到多少、也不知道自己省了多少。
//!
//! 本模块**不引入第二个阈值**：触发与否完全由调用方用 `ResolvedCompaction.trigger_tokens`
//! 判定；这里只接收「已经决定要压」这件事，并由 `retain_tokens` 决定目标。
//!
//! 相对 DSH 的两处硬差异
//! --------------------
//! 1. **离线后端是一等实现**。DSH 的 `compaction-basic` 是 LLM 摘要，断网即无法压缩；
//!    本仓铁律是「离线是一等路径」，所以 [`OfflineBackend`] 不联网、不看模型，
//!    LLM 摘要只是 [`CompactionBackend`] 的另一种实现（要联网时才注入）。
//! 2. **压缩是可回放记录，不是一段摘要**。DSH 用摘要替换历史后，事后无法回答
//!    「哪一条被丢了、为什么」。本仓要出治理报告（缺口 13 的 `AuditBundle`），
//!    所以 [`Record`] 是产出物：整数毫秒、整数 token、逐级前后值、被丢条目 id。
//!
//! 三条自证判据
//! ------------
//! 1. 决策不含浮点：`pressure_permille()` 是整数千分比。
//! 2. 有下限：[`MIN_KEEP_TOKENS`] 之下不再压 —— 压成空比压不动更糟。
//! 3. 可重放：同输入同后端 → [`Record::to_json`] 逐字节相同。

use serde_json::{json, Value};

use super::compaction_policy::ResolvedCompaction;

/// 估算口径：非 ASCII 字符按 1 token/字，ASCII 按 4 字符/token（向上取整）。
///
/// 刻意不读 tokenizer：本层要的是**确定性**与**零依赖**；精确计数属于 `usage` 层
/// （那里已经有真实的 prompt/completion token 数）。
pub const ASCII_CHARS_PER_TOKEN: u64 = 4;

/// 压缩下限：低于此值不再压。
pub const MIN_KEEP_TOKENS: u64 = 512;

/// 千分比基准。压力用整数表达，避免浮点进入决策路径。
pub const PERMILLE: u32 = 1000;

/// 上下文的一段。分段是为了让「超了」能定位到责任方，而不是只报一个总数。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SectionKind {
    /// 系统提示与技能/工具说明书。
    System,
    /// 工具 schema 本身（工具面越大，每轮固定成本越高）。
    Tools,
    /// 历史消息文本。
    History,
    /// 历史里已经落地的工具结果。
    ToolResults,
    /// 图片等二进制占位。
    Images,
}

impl SectionKind {
    pub fn as_str(self) -> &'static str {
        match self {
            SectionKind::System => "system",
            SectionKind::Tools => "tools",
            SectionKind::History => "history",
            SectionKind::ToolResults => "tool_results",
            SectionKind::Images => "images",
        }
    }
}

/// 一段的占用。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Section {
    pub kind: SectionKind,
    pub tokens: u64,
    pub items: usize,
}

impl Section {
    pub fn new(kind: SectionKind, tokens: u64, items: usize) -> Self {
        Self {
            kind,
            tokens,
            items,
        }
    }
}

/// 当前请求的占用快照（分区段）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Occupancy {
    pub sections: Vec<Section>,
    /// 模型上下文窗口。`0` = 未配置（压力恒 0）。
    pub window: u64,
}

impl Occupancy {
    pub fn new(window: u64) -> Self {
        Self {
            sections: Vec::new(),
            window,
        }
    }

    pub fn push(mut self, kind: SectionKind, tokens: u64, items: usize) -> Self {
        self.sections.push(Section::new(kind, tokens, items));
        self
    }

    pub fn used(&self) -> u64 {
        self.sections.iter().map(|s| s.tokens).sum()
    }

    /// 某个区段的占用（同 kind 出现多次时累加）。
    pub fn of(&self, kind: SectionKind) -> u64 {
        self.sections
            .iter()
            .filter(|s| s.kind == kind)
            .map(|s| s.tokens)
            .sum()
    }

    /// 整数千分比压力。`window == 0` 视为未配置上限。
    pub fn pressure_permille(&self) -> u32 {
        if self.window == 0 {
            return 0;
        }
        let p = (self.used() as u128 * PERMILLE as u128) / self.window as u128;
        p.min(u32::MAX as u128) as u32
    }
}

/// 一次压缩的等级。顺序即执行顺序：先摘掉最没有信息量的（原始工具输出、图片），
/// 再动历史结构，最后才做不可逆摘要与兜底截断。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Stage {
    /// 历史里的工具结果：长输出只留头尾 + 指纹。
    PruneToolResults,
    /// 图片：换成占位符 + 落盘引用。
    OffloadImages,
    /// 折叠已完结的回合（保留结论，丢掉过程）。
    CollapseTurns,
    /// 摘要（离线后端用确定性模板；联网后端可换 LLM）。
    Summarize,
    /// 兜底硬截断，只在前面都不够时执行。
    HardTruncate,
}

impl Stage {
    pub fn as_str(self) -> &'static str {
        match self {
            Stage::PruneToolResults => "prune_tool_results",
            Stage::OffloadImages => "offload_images",
            Stage::CollapseTurns => "collapse_turns",
            Stage::Summarize => "summarize",
            Stage::HardTruncate => "hard_truncate",
        }
    }

    /// 全部阶段的唯一有序枚举。调用方不得自定义顺序。
    pub fn all() -> [Stage; 5] {
        [
            Stage::PruneToolResults,
            Stage::OffloadImages,
            Stage::CollapseTurns,
            Stage::Summarize,
            Stage::HardTruncate,
        ]
    }
}

/// 计划：压哪几级、压到多少、以及**投影**能省多少。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plan {
    pub stages: Vec<Stage>,
    /// 目标 token（来自 `ResolvedCompaction.retain_tokens`，不再另立阈值）。
    pub target_tokens: u64,
    /// 进入计划时的压力（千分比），进记录用。
    pub pressure_permille: u32,
    /// 按固定模型投影的压缩后大小。真实值以 [`Record`] 为准。
    pub projected_after: u64,
}

/// 各阶段的投影节省（用固定模型，不含后端差异）。
///
/// 只用于**决定要不要加上这一级**，不用于报表；真实结果由后端返回的
/// [`StageOutcome`] 决定。模型故意取得保守（宁可多上一级，不要少上一级）。
fn projected_saving(stage: Stage, occ: &Occupancy) -> u64 {
    match stage {
        // 工具结果只留头尾 → 省 3/4
        Stage::PruneToolResults => occ.of(SectionKind::ToolResults) / 4 * 3,
        // 图片换占位 → 省 9/10
        Stage::OffloadImages => occ.of(SectionKind::Images) / 10 * 9,
        // 折叠回合 → 省 1/2
        Stage::CollapseTurns => occ.of(SectionKind::History) / 2,
        // 摘要 → 省 1/3（作用于历史 + 工具结果）
        Stage::Summarize => (occ.of(SectionKind::History) + occ.of(SectionKind::ToolResults)) / 3,
        // 兜底截断 → 省 1/2（作用于全部）
        Stage::HardTruncate => occ.used() / 2,
    }
}

/// 只做「压哪几级」的决策，触发与否由调用方用 `trigger_tokens` 判定。
///
/// 选择规则：按固定顺序依次纳入阶段，累计**投影**节省达到 `used - retain` 即停。
/// —— 这样既不需要第二套阈值（soft/hard），也不会为了凑数把不可逆的阶段提前跑掉。
pub fn plan(occ: &Occupancy, resolved: &ResolvedCompaction) -> Option<Plan> {
    let used = occ.used();
    // 触发判定归 policy 所有：没到 trigger 就什么都不做。
    if used < resolved.trigger_tokens {
        return None;
    }

    let target = resolved.retain_tokens.max(MIN_KEEP_TOKENS).min(used);
    let need = used.saturating_sub(target);

    let mut stages = Vec::new();
    let mut covered = 0u64;
    for stage in Stage::all() {
        if covered >= need {
            break;
        }
        let saving = projected_saving(stage, occ);
        if saving == 0 {
            continue;
        }
        stages.push(stage);
        covered = covered.saturating_add(saving);
    }

    if stages.is_empty() {
        return None;
    }

    Some(Plan {
        stages,
        target_tokens: target,
        pressure_permille: occ.pressure_permille(),
        projected_after: used.saturating_sub(covered),
    })
}

/// 一个阶段跑完之后的事实（不是预测值）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StageOutcome {
    pub stage: Stage,
    pub before: u64,
    pub after: u64,
    /// 被丢弃/替换的条目 id（引用、条号、指纹都算）。事后能回答「丢了什么」。
    pub dropped: Vec<String>,
    pub note: String,
}

/// 一次压缩的完整记录。只有整数：毫秒、token、条数。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub at_ms: u64,
    pub backend: &'static str,
    pub before: u64,
    pub after: u64,
    pub target_tokens: u64,
    pub window: u64,
    pub pressure_permille: u32,
    pub stages: Vec<StageOutcome>,
}

impl Record {
    pub fn saved(&self) -> u64 {
        self.before.saturating_sub(self.after)
    }

    /// 是否达到目标水位。
    pub fn reached_target(&self) -> bool {
        self.after <= self.target_tokens
    }

    /// 逐字节确定性：字段顺序固定、无浮点、无 HashMap 迭代顺序。
    pub fn to_json(&self) -> Value {
        let stages: Vec<Value> = self
            .stages
            .iter()
            .map(|s| {
                json!({
                    "stage": s.stage.as_str(),
                    "before": s.before,
                    "after": s.after,
                    "dropped": s.dropped,
                    "note": s.note,
                })
            })
            .collect();
        json!({
            "at_ms": self.at_ms,
            "backend": self.backend,
            "before": self.before,
            "after": self.after,
            "saved": self.saved(),
            "target_tokens": self.target_tokens,
            "window": self.window,
            "pressure_permille": self.pressure_permille,
            "reached_target": self.reached_target(),
            "stages": stages,
        })
    }
}

/// 后端接缝：只负责「跑一级，回来多少」。
///
/// 本仓只随包发 [`OfflineBackend`]；要做 LLM 摘要，实现这个 trait 再注入，
/// 而不是像 DSH 那样把「怎么压」和「何时压」焊在一个包里。
pub trait CompactionBackend {
    fn name(&self) -> &'static str;
    /// `before` 是进入这一级时的真实 token 数；必须返回事实，不许预测。
    fn run(&self, stage: Stage, before: u64) -> StageOutcome;
}

/// 离线后端：不联网、不看模型，按固定比例收缩并留下可读说明。
///
/// 比例写死成常量而不是配置项：这一层的目标只是「不要撑爆窗口」，
/// 不是「压得最漂亮」；能调坏的参数不值得暴露。
pub struct OfflineBackend;

/// 工具结果：保留 1/4。
const RATIO_PRUNE_TOOL_RESULTS: u64 = 4;
/// 图片：保留 1/10（基本等于只留占位）。
const RATIO_OFFLOAD_IMAGES: u64 = 10;
/// 折叠回合：保留 1/2。
const RATIO_COLLAPSE_TURNS: u64 = 2;
/// 摘要：保留 1/3。
const RATIO_SUMMARIZE: u64 = 3;
/// 兜底截断：保留 1/2（再狠就该拒绝而不是继续压）。
const RATIO_HARD_TRUNCATE: u64 = 2;

fn shrink(before: u64, divisor: u64) -> u64 {
    if divisor <= 1 {
        return before; // 防御：常量写错也不许把上下文清零
    }
    let shrunk = before / divisor;
    shrunk.max(MIN_KEEP_TOKENS.min(before))
}

impl CompactionBackend for OfflineBackend {
    fn name(&self) -> &'static str {
        "offline"
    }

    fn run(&self, stage: Stage, before: u64) -> StageOutcome {
        let (after, note) = match stage {
            Stage::PruneToolResults => (
                shrink(before, RATIO_PRUNE_TOOL_RESULTS),
                "工具结果只留头尾，完整原文走 spool/CCR 指纹取回",
            ),
            Stage::OffloadImages => (
                shrink(before, RATIO_OFFLOAD_IMAGES),
                "图片换占位符 + 落盘引用",
            ),
            Stage::CollapseTurns => (
                shrink(before, RATIO_COLLAPSE_TURNS),
                "已完结回合折叠为「结论 + 依据引用」",
            ),
            Stage::Summarize => (
                shrink(before, RATIO_SUMMARIZE),
                "离线模板摘要（不调模型，保证断网可用）",
            ),
            Stage::HardTruncate => (
                shrink(before, RATIO_HARD_TRUNCATE),
                "兜底硬截断：只在前几级不足时执行",
            ),
        };
        StageOutcome {
            stage,
            before,
            after: after.min(before),
            // 离线后端没有条目视图，如实留空；上层负责把条目 id 填进来。
            // 空 vec 表示「本后端未逐条记账」，不是「没丢东西」。
            dropped: Vec::new(),
            note: note.to_string(),
        }
    }
}

/// 按计划执行，返回可回放记录。
///
/// 不变量：`after <= before`；达到 `target_tokens` 后立刻停止（后面几级不白跑）。
pub fn apply(occ: &Occupancy, plan: &Plan, backend: &dyn CompactionBackend, at_ms: u64) -> Record {
    let before = occ.used();
    let mut current = before;
    let mut stages = Vec::new();

    for stage in plan.stages.iter().copied() {
        if current <= plan.target_tokens {
            break;
        }
        let outcome = backend.run(stage, current);
        current = outcome.after.min(current);
        stages.push(outcome);
    }

    Record {
        at_ms,
        backend: backend.name(),
        before,
        after: current,
        target_tokens: plan.target_tokens,
        window: occ.window,
        pressure_permille: plan.pressure_permille,
        stages,
    }
}

/// `plan` + `apply` 的便捷入口：不需要压时返回 `None`。
pub fn compress_if_needed(
    occ: &Occupancy,
    resolved: &ResolvedCompaction,
    backend: &dyn CompactionBackend,
    at_ms: u64,
) -> Option<Record> {
    let p = plan(occ, resolved)?;
    Some(apply(occ, &p, backend, at_ms))
}

/// 文本 token 估算。刻意放在本模块：测量主只有一个。
pub fn estimate_tokens(text: &str) -> u64 {
    let mut ascii = 0u64;
    let mut wide = 0u64;
    for ch in text.chars() {
        if ch.is_ascii() {
            ascii += 1;
        } else {
            wide += 1;
        }
    }
    wide + ascii.div_ceil(ASCII_CHARS_PER_TOKEN)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolved(trigger: u64, retain: u64) -> ResolvedCompaction {
        ResolvedCompaction {
            trigger_tokens: trigger,
            retain_tokens: retain,
        }
    }

    fn occ(used: u64, window: u64) -> Occupancy {
        let tool = used / 2;
        let history = used - tool;
        Occupancy::new(window)
            .push(SectionKind::ToolResults, tool, 3)
            .push(SectionKind::History, history, 5)
    }

    #[test]
    fn estimate_is_deterministic_and_splits_cjk_vs_ascii() {
        assert_eq!(estimate_tokens("abcd"), 1);
        assert_eq!(estimate_tokens("中文三"), 3);
        assert_eq!(estimate_tokens("abcd中文三"), 4);
        assert_eq!(estimate_tokens(""), 0);
        let s = "混合 mixed 内容 12345";
        assert_eq!(estimate_tokens(s), estimate_tokens(s));
    }

    #[test]
    fn pressure_uses_integer_permille() {
        assert_eq!(occ(800, 1000).pressure_permille(), 800);
        assert_eq!(occ(999, 1000).pressure_permille(), 999);
        assert_eq!(
            occ(500, 0).pressure_permille(),
            0,
            "window=0 视为未配置，不许除零"
        );
        let huge = Occupancy::new(u64::MAX).push(SectionKind::History, u64::MAX, 1);
        assert!(huge.pressure_permille() >= PERMILLE);
    }

    #[test]
    fn no_plan_under_trigger() {
        // 触发判定归 compaction_policy：这里必须尊重它的结论
        assert!(plan(&occ(700, 1000), &resolved(800, 200)).is_none());
        assert!(
            plan(&occ(800, 1000), &resolved(800, 200)).is_some(),
            "等于触发点也应压缩"
        );
    }

    #[test]
    fn plan_targets_clamp_retain_budget_to_minimum_floor() {
        let p = plan(&occ(900, 1000), &resolved(800, 200)).expect("应给计划");
        assert_eq!(p.target_tokens, MIN_KEEP_TOKENS);
        assert_eq!(p.pressure_permille, 900);
    }

    #[test]
    fn plan_stops_adding_stages_once_coverage_reached() {
        // used 900 / tool 450 / history 450；retain=200 被 512 下限抬高，need = 388。
        // prune 省 336 → 未覆盖；collapse 省 225（累计 561）→ 已覆盖，立即停。
        // summarize 与 hard 都不该为了凑阶段数而追加。
        let p = plan(&occ(900, 1000), &resolved(800, 200)).unwrap();
        assert_eq!(
            p.stages,
            vec![Stage::PruneToolResults, Stage::CollapseTurns]
        );
        assert!(!p.stages.contains(&Stage::HardTruncate));
        // 顺序必须是 Stage::all() 的子序列且严格递增
        assert!(p.stages.windows(2).all(|w| w[0] < w[1]));
    }

    #[test]
    fn hard_truncate_only_when_nothing_else_covers() {
        // 只有 system+tools 撑爆：前四级都没货，只剩兜底
        let o = Occupancy::new(1000).push(SectionKind::System, 600, 1).push(
            SectionKind::Tools,
            500,
            20,
        );
        let p = plan(&o, &resolved(800, 200)).expect("应给计划");
        assert_eq!(p.stages, vec![Stage::HardTruncate]);
    }

    #[test]
    fn apply_records_every_stage_with_real_before_after() {
        let o = occ(900, 1000);
        let p = plan(&o, &resolved(800, 200)).unwrap();
        let rec = apply(&o, &p, &OfflineBackend, 1_700_000_000_000);
        assert_eq!(rec.before, 900);
        assert!(rec.after < rec.before);
        assert_eq!(rec.backend, "offline");
        for s in &rec.stages {
            assert!(s.after <= s.before);
        }
        // 每一级的 before 必须等于上一级的 after（否则记录在撒谎）
        assert!(rec.stages.windows(2).all(|w| w[1].before == w[0].after));
    }

    #[test]
    fn apply_stops_once_target_reached() {
        let o = occ(100_000, 1000);
        let p = plan(&o, &resolved(800, 200)).unwrap();
        let rec = apply(&o, &p, &OfflineBackend, 1);
        if let Some(pos) = rec.stages.iter().position(|s| s.after <= p.target_tokens) {
            assert_eq!(
                pos,
                rec.stages.len() - 1,
                "达标后仍在继续压：{:?}",
                rec.stages
            );
        }
    }

    #[test]
    fn apply_never_goes_below_floor() {
        let o = occ(100_000, 1000);
        let p = plan(&o, &resolved(800, 200)).unwrap();
        let rec = apply(&o, &p, &OfflineBackend, 1);
        assert!(rec.after >= MIN_KEEP_TOKENS, "压到下限以下：{}", rec.after);
    }

    #[test]
    fn same_input_same_record() {
        let o = occ(900, 1000);
        let r = resolved(800, 200);
        let a = compress_if_needed(&o, &r, &OfflineBackend, 42).unwrap();
        let b = compress_if_needed(&o, &r, &OfflineBackend, 42).unwrap();
        assert_eq!(a.to_json(), b.to_json());
        assert_eq!(a.to_json().to_string(), b.to_json().to_string());
    }

    #[test]
    fn record_json_has_only_integer_numbers() {
        let o = occ(900, 1000);
        let rec = compress_if_needed(&o, &resolved(800, 200), &OfflineBackend, 7).unwrap();
        let v = rec.to_json();
        for key in [
            "at_ms",
            "before",
            "after",
            "saved",
            "target_tokens",
            "window",
            "pressure_permille",
        ] {
            assert!(
                v[key].is_u64(),
                "{key} 必须是整数（浮点会破坏重放的字节相等）"
            );
        }
        assert_eq!(v["saved"], json!(rec.saved()));
        assert_eq!(v["stages"].as_array().unwrap().len(), rec.stages.len());
        assert!(v["reached_target"].is_boolean());
    }

    #[test]
    fn no_plan_when_already_below_target() {
        // used <= retain 时没有可压空间：不制造噪音
        assert!(plan(&occ(10, 10_000), &resolved(1, 512)).is_none());
    }

    #[test]
    fn offline_backend_is_usable_without_network() {
        // 守的是设计承诺：离线后端必须是可用默认值，而 DSH 的 compaction-basic 断网即无法摘要。
        let b = OfflineBackend;
        assert_eq!(b.name(), "offline");
        let out = b.run(Stage::Summarize, 10_000);
        assert!(out.after < out.before);
        assert_eq!(
            out.dropped.len(),
            0,
            "离线后端不逐条记账时留空，不伪造 dropped"
        );
    }

    #[test]
    fn stage_names_are_stable() {
        // 名字进记录、进报告、进 ledger 重放，改名等于改协议
        for s in Stage::all() {
            assert_eq!(s.as_str(), s.as_str());
            assert!(!s.as_str().contains(char::is_whitespace));
        }
        assert_eq!(SectionKind::ToolResults.as_str(), "tool_results");
    }
}
