//! 桌宠 ⇄ 助理桥（#89「专属个人助理」）。
//!
//! 一句话：**宠物不再只是会掉能量的装饰，它是助理的表达面。** 它开口说的每一句都要有
//! 出处（提醒台账 / 宠物台账 / 预算台账），拿不到事实就闭嘴 —— 不编造关心。
//!
//! # 六条纪律（借鉴竞品 dsh 桌宠打招呼插件的实测教训，是行为约束不是注释）
//! 1. **单飞锁**：同一时刻只允许一条主动搭话在途（[`NudgeLedger::in_flight`]）。多个消费者
//!    各自轮询、各自决策，就会各自发一条 —— 气泡变复读机的第一条根因。
//! 2. **防复读**：最近 [`RECENT_CAP`] 条的**类别**记入短名单；同类别再次命中就换下一条候选，
//!    全部重复则 [`SkipReason::RepetitionGuard`] 跳过（是「不说」，不是「硬说一句别的」）。
//! 3. **活跃时段**：默认 08:00–23:00（本地时区）之外不主动搭话。
//! 4. **预算闸**：配了预算且剩余比例 ≤ [`BUDGET_GUARD_RATIO`] 时不主动搭话 —— 主动行为是
//!    锦上添花，不该把账打穿。没配预算则此闸不存在（不把「没数据」读成「没额度」）。
//! 5. **默认关**：[`NudgePolicy::enabled`] 默认 `false`。自动搭话会突然动用户的桌面，
//!    这种副作用必须显式打开；`/pet nudge` 是**用户当轮问一次**，不受 `enabled` 影响。
//! 6. **决策 ≠ 送达**：[`decide`] 只产出待发消息，不写「已发送」。真正投递由调用方
//!    （网关 / CLI）完成，成功之后才调 [`commit`] 记账。
//!
//! # 分层
//! ```text
//! CompanionInputs  —— 注入快照（纯决策核的输入，单测不读盘不取钟）
//! affect_of        —— 情绪档：由真实信号推导，非随机
//! candidates       —— 候选话术：每条带 source，无事实即空表
//! decide           —— 六道闸 + 防复读换候选
//! commit / begin   —— 台账记账（单飞、短名单、当日计数、跨日翻转）
//! snapshot_with    —— 真实来源聚合（宠物台账 + 提醒台账），取不到如实留空
//! ```

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

/// 防复读短名单容量（与竞品实测口径一致：只留最近几条，不做全史）。
pub const RECENT_CAP: usize = 6;
/// 预算闸阈值：剩余 ≤ 5% 时闭嘴。
pub const BUDGET_GUARD_RATIO: f64 = 0.05;
/// 「久未互动」判定阈值（分钟）：到点才算 `Away`，不靠猜。
pub const QUIET_MINUTES: i64 = 240;
/// 能量低于此值算疲惫（与 [`crate::workbench::pet`] 的 `LOW_ENERGY` 同口径）。
const TIRED_ENERGY: u8 = 20;

/// 陪伴情绪档 —— 每一档都必须能被真实信号解释。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Affect {
    /// 助理在跑活（真实依据：agent 运行态）。
    Busy,
    /// 能量见底（真实依据：宠物台账 energy）。
    Tired,
    /// 刚互动过且能量尚可。
    Bright,
    /// 久未互动（真实依据：互动时间戳距今 ≥ [`QUIET_MINUTES`]）。
    Away,
    /// 其余：平稳。
    Steady,
}

impl Affect {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Busy => "busy",
            Self::Tired => "tired",
            Self::Bright => "bright",
            Self::Away => "away",
            Self::Steady => "steady",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Busy => "在忙",
            Self::Tired => "有点累",
            Self::Bright => "精神不错",
            Self::Away => "好久没见",
            Self::Steady => "平稳",
        }
    }
}

/// 决策核输入（全部可注入）。
#[derive(Debug, Clone)]
pub struct CompanionInputs {
    pub now_ms: i64,
    /// 本地时区小时（0..24）。
    pub hour: u32,
    pub energy: u8,
    pub affection: u32,
    /// 助理是否正在跑活。
    pub working: bool,
    /// 距上一次真实互动多少分钟；`None` = 台账里没有互动记录（**不等于**「刚刚互动过」）。
    pub minutes_since_interact: Option<i64>,
    pub due_reminders: usize,
    pub pending_reminders: usize,
    /// 最紧预算的剩余比例；`None` = 未配置预算或台账不可用。
    pub budget_remaining: Option<f64>,
}

/// 情绪档推导。优先级：在忙 > 疲惫 > 久未互动 > 精神不错 > 平稳。
///
/// 「在忙」压过一切是刻意的：助理替用户干活时，气泡该报的是工作状态而不是卖萌。
pub fn affect_of(i: &CompanionInputs) -> Affect {
    if i.working {
        Affect::Busy
    } else if i.energy < TIRED_ENERGY {
        Affect::Tired
    } else if matches!(i.minutes_since_interact, Some(m) if m >= QUIET_MINUTES) {
        Affect::Away
    } else if i.energy >= 70 && matches!(i.minutes_since_interact, Some(m) if m < 10) {
        Affect::Bright
    } else {
        Affect::Steady
    }
}

/// 一条有出处的事实。
///
/// 只 `Serialize`：`source` 是 `&'static str`（编出来是编译期常量，不是用户输入），
/// 反序列化它需要Owned类型 —— 视图是**出参**，没有回读路径，硬挂 Deserialize 只会编不过。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GroundedFact {
    /// 事实类别（同时作为防复读的指纹）。
    pub kind: String,
    pub text: String,
    /// 这句话从哪张台账来 —— 界面可直接标注，便于用户核对。
    pub source: &'static str,
}

/// 陪伴视图（CLI / RPC 共用形状 · 出参，不需要回读）。
#[derive(Debug, Clone, Serialize)]
pub struct CompanionView {
    pub affect: Affect,
    pub affect_label: String,
    pub energy: u8,
    pub affection: u32,
    pub working: bool,
    pub facts: Vec<GroundedFact>,
    /// 气泡文案：情绪 + 最要紧的一条事实；没有事实时只报情绪，不编内容。
    pub bubble: String,
    /// 取数过程中的降级说明（如「提醒台账打不开」）。**空数组代表一切正常**，
    /// 所以调用方不能把它当「没话可说」。
    pub notes: Vec<String>,
}

impl CompanionView {
    /// 组装视图：文案与事实同源，避免界面自己再拼一套口径。
    pub fn assemble(i: &CompanionInputs, facts: Vec<GroundedFact>, notes: Vec<String>) -> Self {
        let affect = affect_of(i);
        let bubble = match facts.first() {
            Some(f) => format!("{} · {}", affect.label(), f.text),
            None => affect.label().to_string(),
        };
        Self {
            affect,
            affect_label: affect.label().to_string(),
            energy: i.energy,
            affection: i.affection,
            working: i.working,
            facts,
            bubble,
            notes,
        }
    }
}

/// 主动搭话策略（落盘 `pet_companion_policy.json`，可手改）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NudgePolicy {
    /// 自动搭话总开关。**默认 false**（纪律 5）。
    pub enabled: bool,
    pub active_start_hour: u32,
    pub active_end_hour: u32,
    pub min_interval_secs: i64,
    pub max_per_day: u32,
}

impl Default for NudgePolicy {
    fn default() -> Self {
        Self {
            enabled: false,
            active_start_hour: 8,
            active_end_hour: 23,
            min_interval_secs: MIN_INTERVAL_SECS,
            max_per_day: MAX_PER_DAY,
        }
    }
}

/// 搭话台账（落盘 `pet_companion_ledger.json`）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NudgeLedger {
    pub last_nudge_ms: i64,
    /// 单飞锁：已 `begin` 未 `finish`。
    pub in_flight: bool,
    /// 形如 `2026-11-02`（本地日）；变了就清零当日计数。
    pub day_key: String,
    pub sent_today: u32,
    /// 最近搭话的类别指纹（队尾最新，容量 [`RECENT_CAP`]）。
    pub recent: VecDeque<String>,
}

/// 一条待发消息（出参：`source` 是编译期常量，见 [`GroundedFact`] 的同款说明）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Nudge {
    pub kind: String,
    pub text: String,
    pub source: &'static str,
}

/// 不说的原因 —— 每一种都要能被界面如实解释，而不是显示成「宠物今天不想理你」。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkipReason {
    Disabled,
    OutsideActiveHours,
    CoolingDown,
    SingleFlight,
    BudgetGuard,
    DailyCap,
    NothingGrounded,
    RepetitionGuard,
}

impl SkipReason {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Disabled => "disabled",
            Self::OutsideActiveHours => "outside_active_hours",
            Self::CoolingDown => "cooling_down",
            Self::SingleFlight => "single_flight",
            Self::BudgetGuard => "budget_guard",
            Self::DailyCap => "daily_cap",
            Self::NothingGrounded => "nothing_grounded",
            Self::RepetitionGuard => "repetition_guard",
        }
    }

    pub fn explain(&self) -> &'static str {
        match self {
            Self::Disabled => "自动搭话未开启（策略 enabled=false）",
            Self::OutsideActiveHours => "不在活跃时段",
            Self::CoolingDown => "距离上次搭话未到间隔",
            Self::SingleFlight => "已有一条搭话在途（单飞锁）",
            Self::BudgetGuard => "预算剩余过低，主动搭话让位",
            Self::DailyCap => "当日主动搭话已达上限",
            Self::NothingGrounded => "没有可依据的事实，宁可不说话",
            Self::RepetitionGuard => "候选内容都在复读名单里，跳过而不是硬发",
        }
    }
}

/// 决策结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    Fire(Nudge),
    Skip(SkipReason),
}

impl Decision {
    pub fn fired(&self) -> bool {
        matches!(self, Self::Fire(_))
    }
}

/// 本地日键（跨日翻转用）。
pub fn day_key(now_ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(now_ms)
        .map(|t| {
            t.with_timezone(&chrono::Local)
                .format("%Y-%m-%d")
                .to_string()
        })
        .unwrap_or_default()
}

/// 当日计数是否需要因跨日而清零。
fn rollover(ledger: &mut NudgeLedger, today: &str) {
    if !ledger.day_key.is_empty() && ledger.day_key != today {
        ledger.sent_today = 0;
    }
    if ledger.day_key != today {
        ledger.day_key = today.to_string();
    }
}

fn in_active_hours(hour: u32, p: &NudgePolicy) -> bool {
    // end == start 视为「全天」；否则按 [start, end) 闭开区间，跨零点的时段不支持（不猜）。
    if p.active_start_hour == p.active_end_hour {
        return true;
    }
    hour >= p.active_start_hour && hour < p.active_end_hour
}

/// 候选话术：只列**有真实依据**的，优先级从高到低。没有任何事实就是空表。
pub fn candidates(i: &CompanionInputs) -> Vec<Nudge> {
    let mut out = Vec::new();
    let quiet = matches!(i.minutes_since_interact, Some(m) if m >= QUIET_MINUTES);
    if i.due_reminders > 0 {
        out.push(Nudge {
            kind: "reminder_due".into(),
            text: format!("有 {} 条提醒到点了", i.due_reminders),
            source: "schedule",
        });
    }
    if i.working && i.energy < 50 {
        out.push(Nudge {
            kind: "working_low_energy".into(),
            text: format!("我在连着干活，能量只剩 {}（互动一下能回点）", i.energy),
            source: "pet_state",
        });
    }
    if i.pending_reminders > 0 && i.due_reminders == 0 {
        out.push(Nudge {
            kind: "open_loops".into(),
            text: format!("手上还挂着 {} 件事没到点", i.pending_reminders),
            source: "schedule",
        });
    }
    if !i.working && quiet {
        let quiet_minutes = i.minutes_since_interact.unwrap_or_default();
        out.push(Nudge {
            kind: "quiet".into(),
            text: format!("我们 {quiet_minutes} 分钟没说话了，需要我做什么吗"),
            source: "pet_state",
        });
    }
    if let Some(ratio) = i.budget_remaining {
        if ratio <= 0.2 {
            out.push(Nudge {
                kind: "budget_low".into(),
                text: format!("预算只剩 {:.0}% 了，要不要收着点用", ratio * 100.0),
                source: "usage",
            });
        }
    }
    out
}

/// 决策核（纯函数：同一个输入 + 同一份台账 → 同一个结论，可单测）。
///
/// 六道闸按代价从低到高排：开关 → 时段 → 单飞 → 冷却 → 当日上限 → 预算，
/// 然后才是候选生成与防复读。
pub fn decide(i: &CompanionInputs, policy: &NudgePolicy, ledger: &NudgeLedger) -> Decision {
    if !policy.enabled {
        return Decision::Skip(SkipReason::Disabled);
    }
    if !in_active_hours(i.hour, policy) {
        return Decision::Skip(SkipReason::OutsideActiveHours);
    }
    if ledger.in_flight {
        return Decision::Skip(SkipReason::SingleFlight);
    }
    if ledger.last_nudge_ms > 0
        && i.now_ms.saturating_sub(ledger.last_nudge_ms) < policy.min_interval_secs * 1000
    {
        return Decision::Skip(SkipReason::CoolingDown);
    }
    if ledger.sent_today >= policy.max_per_day {
        return Decision::Skip(SkipReason::DailyCap);
    }
    if let Some(ratio) = i.budget_remaining {
        if ratio <= BUDGET_GUARD_RATIO {
            return Decision::Skip(SkipReason::BudgetGuard);
        }
    }
    let pool = candidates(i);
    if pool.is_empty() {
        return Decision::Skip(SkipReason::NothingGrounded);
    }
    // 防复读：按优先级找第一条「类别不在短名单」的候选；全都重复则跳过（纪律 2）。
    match pool.into_iter().find(|n| !ledger.recent.contains(&n.kind)) {
        Some(n) => Decision::Fire(n),
        None => Decision::Skip(SkipReason::RepetitionGuard),
    }
}

/// 取了一条在途名额（投递前置为 true，避免并发消费者各发一条）。返回 false = 已被占。
pub fn begin(ledger: &mut NudgeLedger) -> bool {
    if ledger.in_flight {
        return false;
    }
    ledger.in_flight = true;
    true
}

/// 投递失败 / 放弃时释放单飞锁（**不记账**：没发出去就不算说过）。
pub fn abort(ledger: &mut NudgeLedger) {
    ledger.in_flight = false;
}

/// 记账一条**确实已投递**的搭话：清单飞、写时间戳、进短名单、当日计数 +1。
pub fn commit(ledger: &mut NudgeLedger, nudge: &Nudge, now_ms: i64, today: &str) {
    rollover(ledger, today);
    ledger.in_flight = false;
    ledger.last_nudge_ms = now_ms;
    ledger.sent_today = ledger.sent_today.saturating_add(1);
    if !ledger.recent.contains(&nudge.kind) {
        ledger.recent.push_back(nudge.kind.clone());
    }
    while ledger.recent.len() > RECENT_CAP {
        ledger.recent.pop_front();
    }
}

// ───────────────────────────── 真实来源聚合 ─────────────────────────────

/// 聚合出的原始读数 + 降级说明。
pub struct Gathered {
    pub inputs: CompanionInputs,
    pub notes: Vec<String>,
}

/// 从提醒列表数出「待触发 / 已到点」（纯函数：`fired` 的一次性提醒不计，到点看 `next_fire_ms`）。
pub fn count_reminders(rows: &[crate::schedule::Reminder], now_ms: i64) -> (usize, usize) {
    let mut pending = 0usize;
    let mut due = 0usize;
    for r in rows {
        if r.fired {
            continue;
        }
        pending += 1;
        if r.next_fire_ms <= now_ms {
            due += 1;
        }
    }
    (due, pending)
}

/// 读默认提醒台账。打不开时把原因原样带出去 —— 由调用方写进 `notes`，
/// 让「这一路没有事实」在界面上可见，而不是静默变成 0。
fn fetch_reminders() -> (Vec<crate::schedule::Reminder>, Option<String>) {
    match crate::schedule::ScheduleStore::open_default() {
        Ok(store) => (store.all(), None),
        Err(e) => (
            Vec::new(),
            Some(format!("提醒台账不可用（{e}）：这一路没有事实")),
        ),
    }
}

/// 从真实台账取快照（**测试请用 [`snapshot_with`]，这个会读用户本机数据**）。
///
/// `working` 由调用方提供（网关有 agent 运行态，CLI 没有 → 传 false）。
/// 预算读数走 [`crate::usage::tightest_budget_snapshot`]：台账没 init 就是 `None`，
/// 不会为了读一个数就把用户真实目录点亮。
pub fn snapshot(working: bool) -> Gathered {
    let budget = crate::usage::tightest_budget_snapshot().map(|s| s.remaining_ratio);
    let (rows, err) = fetch_reminders();
    let mut g = snapshot_with(working, budget, rows);
    if let Some(note) = err {
        g.notes.push(note);
    }
    g
}

/// 可注入版：提醒列表与预算都由参数给。
///
/// 提醒为什么不走 `open_default()`：`schedule_path()` 首选 `MARGUERITE_SCHEDULE_DB`
/// 这个**进程级环境变量**，同一次 `cargo test` 里兄弟用例会改它 —— 断言具体条数就成了
/// 掷骰子。把列表作为入参，既让单测能喂真 `Reminder` 结构（证明这条链不是装饰），
/// 又不碰全局状态。
pub fn snapshot_with(
    working: bool,
    budget: Option<f64>,
    reminders: Vec<crate::schedule::Reminder>,
) -> Gathered {
    let now_ms = chrono::Utc::now().timestamp_millis();
    use chrono::Timelike;
    let hour = chrono::Local::now().hour();

    let stored = crate::workbench::pet::status();
    let minutes_since_interact =
        crate::workbench::pet::interacted_at_ms().map(|at| (now_ms - at).max(0) / 60_000);

    let (due_reminders, pending_reminders) = count_reminders(&reminders, now_ms);

    let inputs = CompanionInputs {
        now_ms,
        hour,
        energy: stored.energy,
        affection: stored.affection,
        working,
        minutes_since_interact,
        due_reminders,
        pending_reminders,
        budget_remaining: budget,
    };
    Gathered {
        inputs,
        notes: Vec::new(),
    }
}

/// 一步到位：取真实快照并组装视图。
pub fn companion_view(working: bool) -> CompanionView {
    let g = snapshot(working);
    let facts = candidates(&g.inputs)
        .into_iter()
        .map(|n| GroundedFact {
            kind: n.kind,
            text: n.text,
            source: n.source,
        })
        .collect();
    CompanionView::assemble(&g.inputs, facts, g.notes)
}

/// 一步到位的「现在就问一次」：不受 `enabled` 影响（是用户主动问，不是自动搭话），
/// 但**仍过防复读**——同一类别连问两次该给出「刚刚说过了」而不是再发一条。
pub fn ask_once(working: bool) -> Decision {
    let g = snapshot(working);
    let policy = NudgePolicy {
        enabled: true,
        ..NudgePolicy::default()
    };
    let mut ledger = load_ledger();
    rollover(&mut ledger, &day_key(g.inputs.now_ms));
    // 显式问一次不该被冷却闸挡住，但仍受单飞 / 复读 / 预算 / 无事实四条约束。
    let relaxed = NudgePolicy {
        min_interval_secs: 0,
        max_per_day: u32::MAX,
        ..policy
    };
    decide(&g.inputs, &relaxed, &ledger)
}

// ───────────────────────────── 落盘 ─────────────────────────────

fn policy_path() -> std::path::PathBuf {
    crate::persistence::config::Config::config_dir().join("pet_companion_policy.json")
}

fn ledger_path() -> std::path::PathBuf {
    crate::persistence::config::Config::config_dir().join("pet_companion_ledger.json")
}

/// 读策略：文件缺失 / 解析失败都回落默认值（默认关），**不报错也不谎报已开启**。
pub fn load_policy() -> NudgePolicy {
    std::fs::read_to_string(policy_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_policy(p: &NudgePolicy) -> Result<(), String> {
    let json = serde_json::to_string_pretty(p).map_err(|e| e.to_string())?;
    super::write_atomic_text(&policy_path(), &json)
}

pub fn load_ledger() -> NudgeLedger {
    std::fs::read_to_string(ledger_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_ledger(l: &NudgeLedger) -> Result<(), String> {
    let json = serde_json::to_string_pretty(l).map_err(|e| e.to_string())?;
    super::write_atomic_text(&ledger_path(), &json)
}

/// 决策 + 记账 + 落盘的完整一轮（供网关轮询调用）。
///
/// 返回的 `Decision` 是**已经抢到单飞锁并决策通过**的待发内容；调用方投递完成后
/// 必须再调 [`settle`]（成功 → commit，失败 → abort）。这里刻意不叫 `send`：
/// 本模块不认识你的通道，也就没资格宣称消息已经到了用户眼前。
pub fn poll(working: bool) -> Decision {
    let g = snapshot(working);
    let policy = load_policy();
    let mut ledger = load_ledger();
    rollover(&mut ledger, &day_key(g.inputs.now_ms));
    let decision = decide(&g.inputs, &policy, &ledger);
    if let Decision::Fire(_) = decision {
        // 抢到锁才落盘；抢不到（并发）就让另一个消费者去做它那一轮。
        if !begin(&mut ledger) {
            return Decision::Skip(SkipReason::SingleFlight);
        }
        let _ = save_ledger(&ledger);
    }
    decision
}

/// 投递结果落账。`delivered` 由调用方给出真实结果，不在这里假装。
pub fn settle(nudge: &Nudge, delivered: bool) -> Result<(), String> {
    let mut ledger = load_ledger();
    if delivered {
        let now_ms = chrono::Utc::now().timestamp_millis();
        commit(&mut ledger, nudge, now_ms, &day_key(now_ms));
    } else {
        abort(&mut ledger);
    }
    save_ledger(&ledger)
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 主动提醒的最小间隔与每日上限：产品口径，集中命名。
const MIN_INTERVAL_SECS: i64 = 720;
const MAX_PER_DAY: u32 = 20;

#[cfg(test)]
mod tests {
    use super::*;

    fn iso(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "marguerite_companion_{}_{}",
            tag,
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        crate::persistence::config::Config::set_config_dir_override(dir.clone());
        dir
    }

    fn inputs() -> CompanionInputs {
        CompanionInputs {
            now_ms: 1_700_000_000_000,
            hour: 10,
            energy: 80,
            affection: 12,
            working: false,
            minutes_since_interact: Some(5),
            due_reminders: 0,
            pending_reminders: 0,
            budget_remaining: None,
        }
    }

    fn on() -> NudgePolicy {
        NudgePolicy {
            enabled: true,
            ..NudgePolicy::default()
        }
    }

    #[test]
    fn affect_is_driven_by_real_signals_only() {
        let mut i = inputs();
        assert_eq!(
            affect_of(&i),
            Affect::Bright,
            "高能量 + 刚互动过 = 精神不错"
        );
        i.working = true;
        assert_eq!(affect_of(&i), Affect::Busy, "在忙必须压过一切");
        i.working = false;
        i.energy = 5;
        assert_eq!(affect_of(&i), Affect::Tired);
        i.energy = 80;
        i.minutes_since_interact = Some(QUIET_MINUTES);
        assert_eq!(affect_of(&i), Affect::Away);
        // 关键反例：**没有互动记录**不等于「很久没见」，也不等于「刚聊过」。
        i.minutes_since_interact = None;
        assert_eq!(affect_of(&i), Affect::Steady);
    }

    #[test]
    fn candidates_are_empty_without_facts() {
        let i = inputs();
        assert!(
            candidates(&i).is_empty(),
            "无事实必须空表 —— 有内容就说明有人在编造关心"
        );
    }

    #[test]
    fn each_candidate_names_its_source() {
        let mut i = inputs();
        i.due_reminders = 2;
        i.pending_reminders = 1;
        i.working = true;
        i.energy = 30;
        i.budget_remaining = Some(0.1);
        let got = candidates(&i);
        assert_eq!(
            got.len(),
            3,
            "三条事实出话；open_loops 因与 reminder_due 同源（都数提醒台账）被压住：{got:?}"
        );
        assert_eq!(got[0].kind, "reminder_due", "到点提醒优先级最高");
        assert_eq!(got[1].kind, "working_low_energy");
        assert_eq!(got[2].kind, "budget_low");
        for n in &got {
            assert!(!n.source.is_empty(), "{:?} 没有出处", n.kind);
            assert!(!n.text.contains("{}"));
        }
        // 到点数为 0 时 open_loops 才该出现，两条同源话术不得同时开口。
        i.due_reminders = 0;
        let kinds: Vec<String> = candidates(&i).into_iter().map(|n| n.kind).collect();
        assert!(kinds.contains(&"open_loops".to_string()), "{kinds:?}");
        assert!(!kinds.contains(&"reminder_due".to_string()));
    }

    #[test]
    fn gates_skip_in_cost_order() {
        let mut i = inputs();
        i.due_reminders = 1;
        let l = NudgeLedger::default();

        assert_eq!(
            decide(&i, &NudgePolicy::default(), &l),
            Decision::Skip(SkipReason::Disabled)
        );

        i.hour = 23;
        assert_eq!(
            decide(&i, &on(), &l),
            Decision::Skip(SkipReason::OutsideActiveHours),
            "活跃时段是 [8,23)，23 点整不搭话"
        );
        i.hour = 8;
        assert!(decide(&i, &on(), &l).fired(), "08:00 属于活跃时段");

        let mut flying = l.clone();
        flying.in_flight = true;
        assert_eq!(
            decide(&i, &on(), &flying),
            Decision::Skip(SkipReason::SingleFlight)
        );

        let mut cooling = l.clone();
        cooling.last_nudge_ms = i.now_ms - 10_000;
        assert_eq!(
            decide(&i, &on(), &cooling),
            Decision::Skip(SkipReason::CoolingDown)
        );

        let mut capped = l.clone();
        capped.sent_today = on().max_per_day;
        assert_eq!(
            decide(&i, &on(), &capped),
            Decision::Skip(SkipReason::DailyCap)
        );

        i.budget_remaining = Some(BUDGET_GUARD_RATIO);
        assert_eq!(
            decide(&i, &on(), &l),
            Decision::Skip(SkipReason::BudgetGuard)
        );
        i.budget_remaining = Some(0.5);
        assert!(decide(&i, &on(), &l).fired(), "额度充足时预算闸不该拦");
    }

    #[test]
    fn repetition_guard_swaps_candidate_then_stays_silent() {
        let mut i = inputs();
        i.due_reminders = 1;
        i.pending_reminders = 0;
        i.working = true;
        i.energy = 30;
        let p = on();

        // 两条候选：短名单里只有第一条 → 换第二条（这就是竞品「重试一次」的形态）。
        let mut l = NudgeLedger::default();
        l.recent.push_back("reminder_due".into());
        match decide(&i, &p, &l) {
            Decision::Fire(n) => assert_eq!(n.kind, "working_low_energy"),
            other => panic!("应换下一条候选，实际 {other:?}"),
        }
        // 两条都在短名单 → **跳过**，不是硬凑第三条。
        l.recent.push_back("working_low_energy".into());
        assert_eq!(
            decide(&i, &p, &l),
            Decision::Skip(SkipReason::RepetitionGuard)
        );
    }

    #[test]
    fn nothing_grounded_beats_any_nice_sentence() {
        let i = inputs();
        assert_eq!(
            decide(&i, &on(), &NudgeLedger::default()),
            Decision::Skip(SkipReason::NothingGrounded)
        );
    }

    #[test]
    fn commit_records_and_caps_the_ring() {
        let mut l = NudgeLedger::default();
        assert!(begin(&mut l), "首次取锁应成功");
        assert!(!begin(&mut l), "单飞锁不得被第二次 begin 绕过");
        let n = Nudge {
            kind: "reminder_due".into(),
            text: "有 1 条提醒到点了".into(),
            source: "schedule",
        };
        commit(&mut l, &n, 1_700_000_000_000, "2023-11-14");
        assert!(!l.in_flight, "记账后必须释放单飞锁");
        assert_eq!(l.sent_today, 1);
        assert_eq!(l.last_nudge_ms, 1_700_000_000_000);
        assert_eq!(l.recent.back(), Some(&"reminder_due".to_string()));

        // 同一条重复 commit 不该把短名单灌水。
        commit(&mut l, &n, 1_700_000_090_000, "2023-11-14");
        assert_eq!(l.recent.len(), 1);
        assert_eq!(l.sent_today, 2);

        for k in 0..(RECENT_CAP + 5) {
            let n2 = Nudge {
                kind: format!("kind_{k}"),
                text: String::new(),
                source: "test",
            };
            commit(&mut l, &n2, 1_700_000_090_000, "2023-11-14");
        }
        assert_eq!(
            l.recent.len(),
            RECENT_CAP,
            "短名单必须有界（无界就是内存泄漏）"
        );
    }

    #[test]
    fn abort_frees_lock_without_counting() {
        let mut l = NudgeLedger::default();
        begin(&mut l);
        abort(&mut l);
        assert!(!l.in_flight);
        assert_eq!(l.sent_today, 0, "没发出去就不算说过");
        assert!(l.recent.is_empty());
    }

    #[test]
    fn day_rollover_resets_today_counter() {
        let mut l = NudgeLedger {
            day_key: "2026-11-01".into(),
            sent_today: 7,
            ..NudgeLedger::default()
        };
        rollover(&mut l, "2026-11-01");
        assert_eq!(l.sent_today, 7, "同一天不得清零（否则上限形同虚设）");
        rollover(&mut l, "2026-11-02");
        assert_eq!(l.sent_today, 0);
        assert_eq!(l.day_key, "2026-11-02");
    }

    #[test]
    fn active_hours_edge_cases() {
        let p = NudgePolicy {
            active_start_hour: 8,
            active_end_hour: 23,
            ..NudgePolicy::default()
        };
        assert!(!in_active_hours(7, &p));
        assert!(in_active_hours(8, &p));
        assert!(in_active_hours(22, &p));
        assert!(!in_active_hours(23, &p));
        let all_day = NudgePolicy {
            active_start_hour: 0,
            active_end_hour: 0,
            ..NudgePolicy::default()
        };
        assert!(in_active_hours(3, &all_day), "start==end 约定为全天");
    }

    #[test]
    fn policy_and_ledger_persist_under_injected_dir() {
        let dir = iso("persist");
        // 默认策略：文件不存在 → 回落默认关，且**不**创建目录外的真实用户文件。
        let loaded = load_policy();
        assert!(!loaded.enabled, "自动搭话默认必须关");
        assert_eq!(load_ledger(), NudgeLedger::default());

        let p = NudgePolicy {
            enabled: true,
            min_interval_secs: 300,
            ..NudgePolicy::default()
        };
        save_policy(&p).unwrap();
        assert_eq!(load_policy(), p, "策略落盘要能原样读回");

        let mut l = NudgeLedger::default();
        begin(&mut l);
        commit(
            &mut l,
            &Nudge {
                kind: "quiet".into(),
                text: "…".into(),
                source: "pet_state",
            },
            1_700_000_000_000,
            "2023-11-14",
        );
        save_ledger(&l).unwrap();
        assert_eq!(
            load_ledger(),
            l,
            "台账落盘要能原样读回（含 VecDeque 短名单）"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn corrupt_policy_file_falls_back_to_off() {
        let dir = iso("corrupt");
        std::fs::write(policy_path(), b"{ not json").unwrap();
        assert!(!load_policy().enabled, "半截/坏文件不得被读成「已开启」");
        std::fs::remove_dir_all(&dir).ok();
    }

    fn reminder(id: &str, next_fire_ms: i64, fired: bool) -> crate::schedule::Reminder {
        crate::schedule::Reminder {
            id: id.into(),
            session: "sess-test".into(),
            message: "喝水".into(),
            trigger: crate::schedule::ReminderTrigger::After { seconds: 1 },
            created_at_ms: 1_000,
            next_fire_ms,
            fired,
            agent_id: None,
        }
    }

    #[test]
    fn count_reminders_ignores_fired_and_uses_the_due_line() {
        let now = 5_000;
        let rows = vec![
            reminder("a", 4_000, false), // 到点
            reminder("b", 5_000, false), // 正好到点（闭区间）
            reminder("c", 9_000, false), // 还没到
            reminder("d", 1_000, true),  // 已触发的一次性，两条都不该计
        ];
        assert_eq!(count_reminders(&rows, now), (2, 3), "到点 2 / 待触发 3");
        assert_eq!(count_reminders(&[], now), (0, 0));
    }

    #[test]
    fn snapshot_with_reads_pet_ledger_and_degrades_honestly() {
        let dir = iso("snapshot");
        // 注入隔离后 pet_state 落在临时目录：全新台账就是默认读数。
        let g = snapshot_with(false, None, vec![]);
        assert_eq!(g.inputs.energy, 100, "全新台账能量应满格");
        assert_eq!(g.inputs.pending_reminders, 0);
        assert!(g.notes.is_empty());
        assert_eq!(
            g.inputs.budget_remaining, None,
            "未配预算就是 None，不是 0.0"
        );

        // 真互动一次：读数必须从宠物台账里走出来，而不是常量。
        crate::workbench::pet::interact("feed").unwrap();
        let g2 = snapshot_with(false, None, vec![]);
        assert_eq!(
            g2.inputs.affection, 1,
            "好感度应来自真实互动（这条断言就是防装饰的锚）"
        );
        assert_eq!(g2.inputs.energy, 100, "满格投喂仍夹紧 100");

        // 到点提醒进视图：气泡必须带上真事实，出处也要印出来。
        let now = chrono::Utc::now().timestamp_millis();
        let rows = vec![reminder("a", now - 1_000, false)];
        let g3 = snapshot_with(false, None, rows);
        assert_eq!(
            (g3.inputs.due_reminders, g3.inputs.pending_reminders),
            (1, 1)
        );
        let v = CompanionView::assemble(&g3.inputs, candidates_to_facts(&g3.inputs), vec![]);
        assert!(
            v.bubble.contains("提醒到点"),
            "气泡应带上真事实：{}",
            v.bubble
        );
        assert_eq!(v.facts[0].source, "schedule");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn view_bubble_without_facts_says_only_affect() {
        let dir = iso("bubble");
        let i = inputs();
        let v = CompanionView::assemble(&i, vec![], vec![]);
        assert_eq!(v.bubble, v.affect_label);
        assert!(
            !v.bubble.contains("提醒"),
            "没有事实就不该在文案里冒出来内容"
        );
        // 降级说明要能看见（空 notes 才代表一切正常）。
        let v2 = CompanionView::assemble(
            &i,
            vec![],
            vec!["提醒台账不可用（模拟）：这一路没有事实".into()],
        );
        assert_eq!(v2.notes.len(), 1);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// 投递结果落账：成功才计入「说过」，失败必须把单飞锁放回（否则永远卡住）。
    #[test]
    fn settle_only_counts_messages_that_actually_went_out() {
        let dir = iso("settle");
        let n = Nudge {
            kind: "open_loops".into(),
            text: "手上还挂着 2 件事没到点".into(),
            source: "schedule",
        };

        let mut l = NudgeLedger::default();
        begin(&mut l);
        save_ledger(&l).unwrap();
        assert!(load_ledger().in_flight, "在途状态必须能跨调用可见");

        settle(&n, false).unwrap();
        let after_fail = load_ledger();
        assert!(!after_fail.in_flight, "投递失败后必须释放单飞锁");
        assert_eq!(after_fail.sent_today, 0, "没发出去就不算说过");
        assert!(after_fail.recent.is_empty());

        let mut l2 = after_fail.clone();
        begin(&mut l2);
        save_ledger(&l2).unwrap();
        settle(&n, true).unwrap();
        let ok = load_ledger();
        assert_eq!(ok.sent_today, 1);
        assert_eq!(ok.recent.back().map(String::as_str), Some("open_loops"));
        assert!(!ok.in_flight);
        std::fs::remove_dir_all(&dir).ok();
    }

    fn candidates_to_facts(i: &CompanionInputs) -> Vec<GroundedFact> {
        candidates(i)
            .into_iter()
            .map(|n| GroundedFact {
                kind: n.kind,
                text: n.text,
                source: n.source,
            })
            .collect()
    }
}
