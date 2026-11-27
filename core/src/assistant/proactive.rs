//! 本地主动关注（借鉴 Linger `docs/proactive.md` 的决策模型）。
//!
//! 目标不是“多一个提醒列表”，而是让 Marguerite 在**不编造关心**的前提下，
//! 对值得说的事做一次有出处的判断：
//!
//! 1. **记录**：外部来源（邮件 / 日历 / 任务 / 提醒 / 系统）把事件放进本地收件箱；
//! 2. **判断**：`tell_now` / `follow_up` / `silent`，并受安静时段、每日上限、
//!    聊天冷却、同类去重四道闸约束；
//! 3. **学习**：用户回复“以后直接告诉我”“太晚了”“别提醒这类”会被归成线索，
//!    同类线索重复出现（或用户明确说“以后”）才升级成规则；
//! 4. **呈现**：只在**下一次真实对话**的角色上下文里附一小段待关注事项，
//!    模型可以自然地提一句；不新增页面、不主动弹窗、不写“已送达”。
//!
//! # 六条硬边界
//!
//! - **默认关闭**：`ProactivePolicy::enabled` 默认 `false`。主动打扰必须显式打开。
//! - **决策 ≠ 送达**：[`decide`] 只产出建议；真正投递后由调用方 [`settle`] 记账。
//! - **安静时段不是静音**：落在安静时段的事件记为 `defer`，到点仍会重新判断，
//!   不会被悄悄丢弃。
//! - **一日一条**：同一 `dedupe_key` 在同一天只入箱一次；同一事件只判断一次。
//! - **规则可解释**：每条规则都带 `evidence`（几条线索）与 `source`，不做黑箱画像。
//! - **无事实不补话**：消息只拼标题、摘要、`facts` 与 `next_step`，没有依据就留空。
//!
//! 落盘：`Config::config_dir()/assistant_proactive.json`。文件损坏回落默认值，
//! 不因为一个坏 JSON 就让助理不可用。所有写操作走 [`super::write_atomic_text`]。

use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, Duration, Local, TimeZone, Timelike};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use super::write_atomic_text;

/// 收件箱保留上限（超出先淘汰已送达 / 已静音 / 已过期，再淘汰最旧）。
pub const INBOX_CAP: usize = 200;
/// 已学习规则上限。
pub const RULES_CAP: usize = 64;
/// 待合并线索上限。
pub const CLUES_CAP: usize = 200;
/// 送达日志上限（只用于每日上限与复盘，不承担审计职责）。
pub const LOG_CAP: usize = 200;
/// 默认安静时段起点（本地时间）。
pub const DEFAULT_QUIET_START_HOUR: u32 = 22;
/// 默认安静时段终点（本地时间）。
pub const DEFAULT_QUIET_END_HOUR: u32 = 8;
/// 默认每日最多主动送达次数。
pub const DEFAULT_MAX_PER_DAY: u32 = 5;
/// 用户刚说完话时的聊天冷却（分钟）：避免助理在对话中途插嘴。
pub const DEFAULT_CHAT_QUIET_MINUTES: i64 = 3;
/// 默认“稍后再说”的间隔（分钟）。
pub const DEFAULT_FOLLOW_UP_MINUTES: i64 = 12 * 60;
/// 同类线索升级为规则所需的条数（显式“以后”不受此限）。
pub const CLUE_RULE_THRESHOLD: usize = 2;
/// 注入角色上下文的待关注事项条数上限。
pub const CONTEXT_ITEM_LIMIT: usize = 3;
/// 注入角色上下文的字符硬上限。
pub const CONTEXT_CHAR_BUDGET: usize = 600;

/// 一条关注项最终应该怎么处理。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Attention {
    /// 现在就说。
    TellNow,
    /// 记下来，稍后再说。
    FollowUp,
    /// 这类不再主动说。
    Silent,
}

impl Attention {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TellNow => "tell_now",
            Self::FollowUp => "follow_up",
            Self::Silent => "silent",
        }
    }
}

/// 关注项在收件箱里的状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ItemState {
    /// 刚入箱，尚未判断。
    #[default]
    New,
    /// 已判断为稍后 / 受安静时段或每日上限推迟。
    Deferred,
    /// 已真实送达。
    Delivered,
    /// 已判断为不打扰。
    Silent,
    /// 过期（保留痕迹，不再参与判断）。
    Expired,
}

impl ItemState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::New => "new",
            Self::Deferred => "deferred",
            Self::Delivered => "delivered",
            Self::Silent => "silent",
            Self::Expired => "expired",
        }
    }
}

/// 事件来源。只接受已知集合，未知来源在 [`NewItem::validate`] 被拒绝。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventSource {
    Mail,
    Calendar,
    Chat,
    Task,
    Reminder,
    System,
}

impl EventSource {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "mail" | "email" | "inbox" => Some(Self::Mail),
            "calendar" | "cal" => Some(Self::Calendar),
            "chat" | "message" | "slack" => Some(Self::Chat),
            "task" | "job" | "agent" => Some(Self::Task),
            "reminder" | "schedule" => Some(Self::Reminder),
            "system" | "local" => Some(Self::System),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Mail => "mail",
            Self::Calendar => "calendar",
            Self::Chat => "chat",
            Self::Task => "task",
            Self::Reminder => "reminder",
            Self::System => "system",
        }
    }

    /// 是否属于 Linger 口径里的“应用事件”：安静时段只记录、不推送。
    fn is_app_event(self) -> bool {
        matches!(self, Self::Mail | Self::Calendar | Self::Chat)
    }
}

/// 用户的回复被解读成哪一种偏好信号。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplySignal {
    TellNow,
    StaySilent,
    FollowUp,
    /// “太晚了 / 晚上别发”：不是静音，而是换到白天再说。
    TooLate,
}

impl ReplySignal {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TellNow => "tell_now",
            Self::StaySilent => "stay_silent",
            Self::FollowUp => "follow_up",
            Self::TooLate => "too_late",
        }
    }

    fn attention(self) -> Attention {
        match self {
            Self::TellNow => Attention::TellNow,
            Self::StaySilent => Attention::Silent,
            Self::FollowUp | Self::TooLate => Attention::FollowUp,
        }
    }
}

/// 安静时段（可跨午夜，例如 22 → 8）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuietWindow {
    pub start_hour: u32,
    pub end_hour: u32,
}

impl QuietWindow {
    pub fn new(start_hour: u32, end_hour: u32) -> Self {
        Self {
            start_hour: start_hour.min(23),
            end_hour: end_hour.min(23),
        }
    }

    pub fn contains(&self, hour: u32) -> bool {
        let hour = hour.min(23);
        if self.start_hour == self.end_hour {
            // 起止相同 = 没有安静时段。把“全天静音”留给 enabled=false，避免
            // 一个手滑的小时数让助理永远闭嘴且界面看不出原因。
            return false;
        }
        if self.start_hour < self.end_hour {
            hour >= self.start_hour && hour < self.end_hour
        } else {
            hour >= self.start_hour || hour < self.end_hour
        }
    }
}

/// 本地主动关注策略。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProactivePolicy {
    /// 默认关闭：主动打扰必须显式打开。
    pub enabled: bool,
    #[serde(default = "default_quiet_start")]
    pub quiet_start_hour: u32,
    #[serde(default = "default_quiet_end")]
    pub quiet_end_hour: u32,
    #[serde(default = "default_max_per_day")]
    pub max_per_day: u32,
    #[serde(default = "default_chat_quiet_minutes")]
    pub chat_quiet_minutes: i64,
    #[serde(default = "default_follow_up_minutes")]
    pub follow_up_minutes: i64,
}

fn default_quiet_start() -> u32 {
    DEFAULT_QUIET_START_HOUR
}
fn default_quiet_end() -> u32 {
    DEFAULT_QUIET_END_HOUR
}
fn default_max_per_day() -> u32 {
    DEFAULT_MAX_PER_DAY
}
fn default_chat_quiet_minutes() -> i64 {
    DEFAULT_CHAT_QUIET_MINUTES
}
fn default_follow_up_minutes() -> i64 {
    DEFAULT_FOLLOW_UP_MINUTES
}

impl Default for ProactivePolicy {
    fn default() -> Self {
        Self {
            enabled: false,
            quiet_start_hour: DEFAULT_QUIET_START_HOUR,
            quiet_end_hour: DEFAULT_QUIET_END_HOUR,
            max_per_day: DEFAULT_MAX_PER_DAY,
            chat_quiet_minutes: DEFAULT_CHAT_QUIET_MINUTES,
            follow_up_minutes: DEFAULT_FOLLOW_UP_MINUTES,
        }
    }
}

impl ProactivePolicy {
    pub fn quiet_window(&self) -> QuietWindow {
        QuietWindow::new(self.quiet_start_hour, self.quiet_end_hour)
    }

    /// 把外部输入夹到合法范围；非法值不静默“猜一个”，而是由调用方在
    /// `policy_set` 里先拒绝。这里只做持久化前最后一道夹取。
    fn sanitize(&mut self) {
        self.quiet_start_hour = self.quiet_start_hour.min(23);
        self.quiet_end_hour = self.quiet_end_hour.min(23);
        self.max_per_day = self.max_per_day.min(100);
        self.chat_quiet_minutes = self.chat_quiet_minutes.clamp(0, 240);
        self.follow_up_minutes = self.follow_up_minutes.clamp(5, 7 * 24 * 60);
    }
}

/// 收件箱里的一条事件。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InboxItem {
    pub id: String,
    pub source: String,
    /// 事件类型，例如 `vendor_invoice` / `meeting_change` / `task_done`。
    pub kind: String,
    pub title: String,
    #[serde(default)]
    pub summary: String,
    /// 有出处的依据（邮件主题 / 日历变更 / 任务回执）。
    #[serde(default)]
    pub facts: Vec<String>,
    /// 建议的下一步；没有就留空，不写套话。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_step: Option<String>,
    pub occurred_at_ms: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due_at_ms: Option<i64>,
    /// 同日去重键；空串表示不去重（调用方应为每条事件提供稳定键）。
    #[serde(default)]
    pub dedupe_key: String,
    #[serde(default)]
    pub state: ItemState,
    /// 已做终局判断的本地日期（`YYYY-MM-DD`）。`defer` 不算终局。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub judged_on: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivered_at_ms: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow_up_at_ms: Option<i64>,
    /// 最近一次判断原因，便于用户问“为什么没说”。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_reason: Option<String>,
}

impl InboxItem {
    fn is_open(&self) -> bool {
        matches!(self.state, ItemState::New | ItemState::Deferred)
    }
}

/// 新建事件的入参（网关 `assistant.proactive.enqueue` 与测试共用）。
#[derive(Debug, Clone, Default)]
pub struct NewItem {
    pub source: String,
    pub kind: String,
    pub title: String,
    pub summary: String,
    pub facts: Vec<String>,
    pub next_step: Option<String>,
    pub occurred_at_ms: Option<i64>,
    pub due_at_ms: Option<i64>,
    pub dedupe_key: Option<String>,
}

impl NewItem {
    pub fn validate(&self) -> Result<(), String> {
        if EventSource::parse(&self.source).is_none() {
            return Err(format!(
                "source='{}' 非法；合法值 mail|calendar|chat|task|reminder|system",
                self.source
            ));
        }
        if self.kind.trim().is_empty() {
            return Err("kind 不能为空（例如 vendor_invoice / meeting_change）".to_string());
        }
        if self.title.trim().is_empty() {
            return Err("title 不能为空".to_string());
        }
        if self.title.chars().count() > 200 {
            return Err("title 过长（最多 200 字符）".to_string());
        }
        if self.summary.chars().count() > 2_000 {
            return Err("summary 过长（最多 2000 字符）".to_string());
        }
        if self.facts.len() > 12 {
            return Err("facts 最多 12 条".to_string());
        }
        if self.facts.iter().any(|f| f.chars().count() > 500) {
            return Err("单条 fact 最多 500 字符".to_string());
        }
        Ok(())
    }
}

/// 一条待合并的偏好线索。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Clue {
    pub kind: String,
    pub signal: ReplySignal,
    pub source_item: String,
    pub at_ms: i64,
    /// 用户是否明确说了“以后 / 从现在起 / 每次”。
    #[serde(default)]
    pub explicit: bool,
}

/// 已学习的规则。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearnedRule {
    /// 事件类型；`*` 表示兜底。
    pub kind: String,
    pub attention: Attention,
    /// “太晚了”类规则：在安静时段内改为稍后，而不是永久静音。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quiet_window: Option<QuietWindow>,
    /// 支撑线索条数（显式规则也至少为 1）。
    pub evidence: u32,
    /// `user_reply` / `explicit_reply` / `default`。
    pub source: String,
    pub created_at_ms: i64,
}

/// 送达日志（只记“真的送达”，不记“打算送达”）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeliveryRecord {
    pub item_id: String,
    pub day: String,
    pub at_ms: i64,
}

/// 本地持久化状态。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct ProactiveState {
    #[serde(default)]
    pub policy: ProactivePolicy,
    #[serde(default)]
    pub items: Vec<InboxItem>,
    #[serde(default)]
    pub rules: Vec<LearnedRule>,
    #[serde(default)]
    pub clues: Vec<Clue>,
    #[serde(default)]
    pub delivered_log: Vec<DeliveryRecord>,
    /// 最近一条真实用户消息时间（聊天冷却用）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_user_message_ms: Option<i64>,
}

impl ProactiveState {
    fn sanitize(&mut self) {
        self.policy.sanitize();
        self.items.retain(|i| !i.id.trim().is_empty());
        for item in &mut self.items {
            if item.dedupe_key.is_empty() {
                item.dedupe_key = format!("{}:{}:{}", item.source, item.kind, item.id);
            }
            if item.facts.len() > 12 {
                item.facts.truncate(12);
            }
        }
        self.rules.retain(|r| !r.kind.trim().is_empty());
        self.clues.retain(|c| !c.kind.trim().is_empty());
        trim_to_cap(&mut self.items, INBOX_CAP, |i| {
            !matches!(i.state, ItemState::New | ItemState::Deferred)
        });
        trim_to_cap(&mut self.rules, RULES_CAP, |_| true);
        trim_to_cap(&mut self.clues, CLUES_CAP, |_| true);
        trim_to_cap(&mut self.delivered_log, LOG_CAP, |_| true);
    }

    pub fn delivered_today(&self, day: &str) -> u32 {
        self.delivered_log.iter().filter(|r| r.day == day).count() as u32
    }

    pub fn open_items(&self) -> Vec<&InboxItem> {
        self.items.iter().filter(|i| i.is_open()).collect()
    }
}

fn trim_to_cap<T, F>(rows: &mut Vec<T>, cap: usize, droppable: F)
where
    F: Fn(&T) -> bool,
{
    if rows.len() <= cap {
        return;
    }
    let mut idx = 0usize;
    while rows.len() > cap && idx < rows.len() {
        if droppable(&rows[idx]) {
            rows.remove(idx);
        } else {
            idx += 1;
        }
    }
    // 全是不可淘汰项时仍要守住文件大小：从最旧开始截。
    if rows.len() > cap {
        let drop_n = rows.len() - cap;
        rows.drain(0..drop_n);
    }
}

/// 判断所需的只读上下文（全部可注入，单测不读钟、不读盘）。
#[derive(Debug, Clone)]
pub struct DecisionContext {
    pub now_ms: i64,
    pub hour: u32,
    pub day: String,
}

impl DecisionContext {
    pub fn from_now(now_ms: i64) -> Self {
        Self {
            now_ms,
            hour: local_hour(now_ms),
            day: day_key(now_ms),
        }
    }
}

/// 一次判断的结果。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Decision {
    TellNow {
        item_id: String,
        message: String,
        reason: String,
    },
    FollowUp {
        item_id: String,
        at_ms: i64,
        reason: String,
    },
    Silent {
        item_id: String,
        reason: String,
    },
    /// 现在不说，但不是终局；到 `until_ms` 重新判断。
    Defer {
        item_id: String,
        until_ms: i64,
        reason: String,
    },
    /// 不参与判断（已送达 / 已静音 / 同一天已判断 / 策略关闭）。
    Skip {
        item_id: String,
        reason: String,
    },
}

impl Decision {
    pub fn action(&self) -> &'static str {
        match self {
            Self::TellNow { .. } => "tell_now",
            Self::FollowUp { .. } => "follow_up",
            Self::Silent { .. } => "silent",
            Self::Defer { .. } => "defer",
            Self::Skip { .. } => "skip",
        }
    }

    pub fn item_id(&self) -> &str {
        match self {
            Self::TellNow { item_id, .. }
            | Self::FollowUp { item_id, .. }
            | Self::Silent { item_id, .. }
            | Self::Defer { item_id, .. }
            | Self::Skip { item_id, .. } => item_id,
        }
    }
}

/// 用户回复的解读结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyReading {
    pub signal: ReplySignal,
    /// 用户明确说“以后 / 从现在起 / 每次” → 可立即成规则。
    pub explicit: bool,
}

/// 解读一句用户回复；普通道谢 / 确认 / 无信号返回 `None`。
///
/// 只做**显式措辞**匹配：不猜语气、不做情绪推断。匹配顺序固定为
/// “太晚” → “别提醒” → “稍后” → “直接说”，因为一句“以后别晚上提醒我”
/// 同时命中多个词时，应该按“太晚”处理（改时间，不是永久静音）。
pub fn interpret_reply(reply: &str) -> Option<ReplyReading> {
    let text = reply.trim().to_lowercase();
    if text.is_empty() {
        return None;
    }
    let explicit = contains_any(
        &text,
        &[
            "以后",
            "从现在起",
            "从今天起",
            "每次",
            "一律",
            "今后",
            "from now on",
            "always",
            "every time",
        ],
    );

    let too_late = contains_any(
        &text,
        &[
            "太晚",
            "晚上别",
            "夜里别",
            "这个点别",
            "半夜",
            "too late",
            "at night",
            "late at night",
        ],
    );
    if too_late {
        return Some(ReplyReading {
            signal: ReplySignal::TooLate,
            explicit,
        });
    }

    let silent = contains_any(
        &text,
        &[
            "不用提醒",
            "不要提醒",
            "别再提醒",
            "别提醒我",
            "不需要提醒",
            "不用告诉我",
            "不要告诉我",
            "别告诉我",
            "不想知道",
            "don't remind",
            "do not remind",
            "stop reminding",
            "no need to tell",
            "don't tell me",
        ],
    );
    if silent {
        return Some(ReplyReading {
            signal: ReplySignal::StaySilent,
            explicit,
        });
    }

    let follow_up = contains_any(
        &text,
        &[
            "先记下",
            "记下来",
            "之后再说",
            "晚点再说",
            "回头再说",
            "明天再说",
            "稍后提醒",
            "晚点提醒",
            "keep track",
            "follow up",
            "later",
            "remind me later",
        ],
    );
    if follow_up {
        return Some(ReplyReading {
            signal: ReplySignal::FollowUp,
            explicit,
        });
    }

    let tell_now = contains_any(
        &text,
        &[
            "直接告诉我",
            "马上告诉我",
            "现在就告诉我",
            "第一时间",
            "早点告诉我",
            "应该早点说",
            "及时告诉我",
            "tell me right away",
            "tell me directly",
            "tell me sooner",
            "should have told me",
            "ping me",
        ],
    );
    if tell_now {
        return Some(ReplyReading {
            signal: ReplySignal::TellNow,
            explicit,
        });
    }

    // 明确的无信号：道谢、确认、完成。保留在这里是为了让“没有学习”也有依据。
    None
}

fn contains_any(text: &str, needles: &[&str]) -> bool {
    needles.iter().any(|n| text.contains(n))
}

/// 选规则：同类精确规则优先于 `*`；多条同类规则取最后写入的一条。
fn rule_for<'a>(rules: &'a [LearnedRule], kind: &str) -> Option<&'a LearnedRule> {
    let mut exact: Option<&LearnedRule> = None;
    let mut wildcard: Option<&LearnedRule> = None;
    for rule in rules {
        if rule.kind == kind {
            exact = Some(rule);
        } else if rule.kind == "*" {
            wildcard = Some(rule);
        }
    }
    exact.or(wildcard)
}

/// 纯决策核：给定事件、策略、规则与上下文，回答“现在该不该说”。
///
/// 顺序是刻意的，改顺序会改变产品语义：
/// 关闭 → 终局状态 → 同日已判断 → 用户明确静音 → 规则稍后 → 安静时段 →
/// 每日上限 → 聊天冷却 → 规则立即 → 默认。
pub fn decide(
    item: &InboxItem,
    policy: &ProactivePolicy,
    rules: &[LearnedRule],
    delivered_today: u32,
    last_user_message_ms: Option<i64>,
    ctx: &DecisionContext,
) -> Decision {
    let id = item.id.clone();
    if !policy.enabled {
        return Decision::Skip {
            item_id: id,
            reason: "主动关注未开启（默认关闭，需显式打开）".to_string(),
        };
    }
    if matches!(
        item.state,
        ItemState::Delivered | ItemState::Silent | ItemState::Expired
    ) {
        return Decision::Skip {
            item_id: id,
            reason: format!("事件已是 {} 状态，不再判断", item.state.as_str()),
        };
    }
    if item.judged_on.as_deref() == Some(ctx.day.as_str()) {
        return Decision::Skip {
            item_id: id,
            reason: "同一事件今天已经判断过（一日一条）".to_string(),
        };
    }

    // 用户明确说过“这类别提醒”：静音优先于时段与上限，直接终局。
    if let Some(rule) = rule_for(rules, &item.kind) {
        if rule.attention == Attention::Silent {
            return Decision::Silent {
                item_id: id,
                reason: format!(
                    "已学习规则：{} 不主动提醒（{} 条证据）",
                    item.kind, rule.evidence
                ),
            };
        }
    }

    let source = EventSource::parse(&item.source).unwrap_or(EventSource::System);
    let quiet = source.is_app_event() && policy.quiet_window().contains(ctx.hour);

    // 安静时段：应用事件只记录，到点再说。规则要求“稍后”的也走这条。
    if quiet {
        let until = next_quiet_end_ms(ctx.now_ms, policy.quiet_end_hour)
            .unwrap_or(ctx.now_ms + 8 * 60 * 60 * 1000);
        return Decision::Defer {
            item_id: id,
            until_ms: until,
            reason: format!(
                "安静时段（{}:00–{}:00），只记录不打扰",
                policy.quiet_start_hour, policy.quiet_end_hour
            ),
        };
    }

    if delivered_today >= policy.max_per_day {
        let until = next_quiet_end_ms(ctx.now_ms, policy.quiet_end_hour)
            .unwrap_or(ctx.now_ms + 8 * 60 * 60 * 1000);
        return Decision::Defer {
            item_id: id,
            until_ms: until,
            reason: format!(
                "今日主动送达已达上限（{} 条），明天 {}:00 后再判断",
                policy.max_per_day, policy.quiet_end_hour
            ),
        };
    }

    if policy.chat_quiet_minutes > 0 {
        if let Some(last) = last_user_message_ms {
            let quiet_ms = policy.chat_quiet_minutes * 60 * 1000;
            if ctx.now_ms >= last && ctx.now_ms - last < quiet_ms {
                return Decision::Defer {
                    item_id: id,
                    until_ms: last + quiet_ms,
                    reason: format!(
                        "用户刚说过话（{} 分钟内），等对话安静下来",
                        policy.chat_quiet_minutes
                    ),
                };
            }
        }
    }

    if let Some(rule) = rule_for(rules, &item.kind) {
        match rule.attention {
            Attention::TellNow => {
                return Decision::TellNow {
                    item_id: id,
                    message: compose_message(item),
                    reason: format!(
                        "已学习规则：{} 直接说（{} 条证据）",
                        item.kind, rule.evidence
                    ),
                };
            }
            Attention::FollowUp => {
                // “太晚了”类规则：只在安静窗口内改成稍后；白天仍按普通规则判断。
                let in_rule_quiet = rule
                    .quiet_window
                    .map(|w| w.contains(ctx.hour))
                    .unwrap_or(false);
                if in_rule_quiet {
                    // in_rule_quiet == true 蕴含 quiet_window 为 Some；and_then 与原
                    // unwrap 语义一致，且为不可达的 None 分支同样给出回退。
                    let until = rule
                        .quiet_window
                        .and_then(|w| next_quiet_end_ms(ctx.now_ms, w.end_hour))
                        .unwrap_or(ctx.now_ms + policy.follow_up_minutes * 60 * 1000);
                    return Decision::Defer {
                        item_id: id,
                        until_ms: until,
                        reason: "已学习规则：这个时段先不说，白天再提醒".to_string(),
                    };
                }
                let at = item
                    .follow_up_at_ms
                    .unwrap_or(ctx.now_ms + policy.follow_up_minutes * 60 * 1000);
                if at > ctx.now_ms {
                    return Decision::FollowUp {
                        item_id: id,
                        at_ms: at,
                        reason: format!("已学习规则：{} 稍后再说", item.kind),
                    };
                }
            }
            Attention::Silent => {
                return Decision::Silent {
                    item_id: id,
                    reason: "已学习规则：这类不主动提醒".to_string(),
                };
            }
        }
    }

    if let Some(at) = item.follow_up_at_ms {
        if at > ctx.now_ms {
            return Decision::FollowUp {
                item_id: id,
                at_ms: at,
                reason: "事件已安排稍后判断".to_string(),
            };
        }
    }

    let due = item.due_at_ms.map(|at| at <= ctx.now_ms).unwrap_or(false);
    if due {
        return Decision::TellNow {
            item_id: id,
            message: compose_message(item),
            reason: "事件已到点".to_string(),
        };
    }

    match source {
        EventSource::Task | EventSource::Reminder | EventSource::System => Decision::TellNow {
            item_id: id,
            message: compose_message(item),
            reason: "本地任务 / 提醒 / 系统事件".to_string(),
        },
        EventSource::Mail | EventSource::Calendar | EventSource::Chat => {
            let at = item
                .due_at_ms
                .unwrap_or(ctx.now_ms + policy.follow_up_minutes * 60 * 1000);
            Decision::FollowUp {
                item_id: id,
                at_ms: at,
                reason: "应用事件先记下，按当前策略稍后再判断".to_string(),
            }
        }
    }
}

/// 把事件拼成一条**短**消息：标题 + 摘要 + 依据 + 下一步，不补套话。
pub fn compose_message(item: &InboxItem) -> String {
    let mut parts: Vec<String> = Vec::new();
    let title = item.title.trim();
    let summary = item.summary.trim();
    if summary.is_empty() {
        parts.push(title.to_string());
    } else if summary.contains(title) {
        parts.push(summary.to_string());
    } else {
        parts.push(format!("{title}：{summary}"));
    }
    let facts: Vec<&str> = item
        .facts
        .iter()
        .map(|f| f.trim())
        .filter(|f| !f.is_empty())
        .take(4)
        .collect();
    if !facts.is_empty() {
        parts.push(format!("依据：{}", facts.join("；")));
    }
    if let Some(next) = item
        .next_step
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        parts.push(format!("下一步：{next}"));
    }
    parts.join("。")
}

/// 本地小时（0..24）。
pub fn local_hour(now_ms: i64) -> u32 {
    Local
        .timestamp_millis_opt(now_ms)
        .single()
        .map(|dt| dt.hour())
        .unwrap_or(0)
}

/// 本地日期键 `YYYY-MM-DD`。
pub fn day_key(now_ms: i64) -> String {
    Local
        .timestamp_millis_opt(now_ms)
        .single()
        .map(|dt| format!("{:04}-{:02}-{:02}", dt.year(), dt.month(), dt.day()))
        .unwrap_or_else(|| "1970-01-01".to_string())
}

/// 下一个本地 `end_hour:00` 的毫秒时间戳；坏时间回落 `None`。
fn next_quiet_end_ms(now_ms: i64, end_hour: u32) -> Option<i64> {
    let now = Local.timestamp_millis_opt(now_ms).single()?;
    let mut date = now.date_naive();
    let end = end_hour.min(23);
    if now.hour() >= end {
        date += Duration::days(1);
    }
    let naive = date.and_hms_opt(end, 0, 0)?;
    Local
        .from_local_datetime(&naive)
        .single()
        .map(|dt| dt.timestamp_millis())
}

/// 收件箱路径。
pub fn state_path() -> std::path::PathBuf {
    crate::persistence::config::Config::config_dir().join("assistant_proactive.json")
}

/// 读状态；缺失 / 损坏 / 旧版本字段缺失都回落默认值。
pub fn load_state() -> ProactiveState {
    let raw = match std::fs::read_to_string(state_path()) {
        Ok(raw) => raw,
        Err(_) => return ProactiveState::default(),
    };
    let mut state: ProactiveState = serde_json::from_str(&raw).unwrap_or_default();
    state.sanitize();
    state
}

/// 写状态（原子写 + 上限裁剪）。
pub fn save_state(state: &mut ProactiveState) -> Result<(), String> {
    state.sanitize();
    let body = serde_json::to_string_pretty(state).map_err(|e| format!("序列化失败: {e}"))?;
    write_atomic_text(&state_path(), &body)
}

fn new_id() -> String {
    format!("evt-{}", uuid::Uuid::new_v4())
}

/// 把一条事件放进收件箱；同一天同 `dedupe_key` 不重复入箱。
///
/// 返回 `(事件, 是否新建)`。重复时返回已有事件而不是错误 —— 上游轮询重试
/// 不该被当成失败。
pub fn enqueue_into(
    state: &mut ProactiveState,
    req: NewItem,
    now_ms: i64,
) -> Result<(InboxItem, bool), String> {
    req.validate()?;
    let source = EventSource::parse(&req.source).expect("validate 已检查");
    let occurred = req.occurred_at_ms.unwrap_or(now_ms);
    let day = day_key(occurred);
    let dedupe = req
        .dedupe_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("{}:{}:{}", source.as_str(), req.kind.trim(), day));

    // 同一个 `dedupe_key` 在同一天只入箱一次；跨天允许再次提醒（每日待办会再次出现）。
    if let Some(existing) = state.items.iter().find(|item| {
        item.dedupe_key == dedupe
            && day_key(item.occurred_at_ms) == day
            && matches!(
                item.state,
                ItemState::New | ItemState::Deferred | ItemState::Delivered
            )
    }) {
        return Ok((existing.clone(), false));
    }

    let item = InboxItem {
        id: new_id(),
        source: source.as_str().to_string(),
        kind: req.kind.trim().to_string(),
        title: req.title.trim().to_string(),
        summary: req.summary.trim().to_string(),
        facts: req
            .facts
            .into_iter()
            .map(|f| f.trim().to_string())
            .filter(|f| !f.is_empty())
            .collect(),
        next_step: req
            .next_step
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        occurred_at_ms: occurred,
        due_at_ms: req.due_at_ms,
        dedupe_key: dedupe,
        state: ItemState::New,
        judged_on: None,
        delivered_at_ms: None,
        follow_up_at_ms: None,
        last_reason: None,
    };
    state.items.push(item.clone());
    Ok((item, true))
}

/// `assistant.proactive.enqueue` 的落盘包装。
pub fn enqueue(req: NewItem) -> Result<(InboxItem, bool), String> {
    let mut state = load_state();
    let outcome = enqueue_into(&mut state, req, now_ms())?;
    save_state(&mut state)?;
    Ok(outcome)
}

/// 当前毫秒时间。
pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// 记录一条真实用户消息（聊天冷却用）。
pub fn mark_user_message(at_ms: i64) {
    let mut state = load_state();
    state.last_user_message_ms = Some(at_ms);
    if let Err(error) = save_state(&mut state) {
        tracing::warn!(%error, "proactive: 聊天冷却状态落盘失败");
    }
}

/// 判断指定事件（不落盘、不标记送达）。
pub fn decide_item(id: &str, now_ms: i64) -> Result<Decision, String> {
    let state = load_state();
    let item = state
        .items
        .iter()
        .find(|i| i.id == id)
        .ok_or_else(|| format!("事件不存在: {id}"))?;
    let ctx = DecisionContext::from_now(now_ms);
    Ok(decide(
        item,
        &state.policy,
        &state.rules,
        state.delivered_today(&ctx.day),
        state.last_user_message_ms,
        &ctx,
    ))
}

/// 投递结果落账。
///
/// - `delivered=true`：记 `Delivered` + 当日日志 + 终局日期；
/// - `delivered=false` 且 `defer_minutes>0`：记 `Deferred`，到点再判断；
/// - 其余：记 `Silent`（用户跳过 / 没有通道）。
pub fn settle(
    id: &str,
    delivered: bool,
    defer_minutes: Option<i64>,
    now_ms: i64,
) -> Result<InboxItem, String> {
    let mut state = load_state();
    let day = day_key(now_ms);
    let item = state
        .items
        .iter_mut()
        .find(|i| i.id == id)
        .ok_or_else(|| format!("事件不存在: {id}"))?;
    if delivered {
        item.state = ItemState::Delivered;
        item.delivered_at_ms = Some(now_ms);
        item.judged_on = Some(day.clone());
        item.last_reason = Some("已送达".to_string());
        state.delivered_log.push(DeliveryRecord {
            item_id: item.id.clone(),
            day,
            at_ms: now_ms,
        });
    } else if let Some(minutes) = defer_minutes.filter(|m| *m > 0) {
        item.state = ItemState::Deferred;
        item.follow_up_at_ms = Some(now_ms + minutes.min(7 * 24 * 60) * 60 * 1000);
        item.last_reason = Some(format!("用户/通道要求延后 {minutes} 分钟"));
    } else {
        item.state = ItemState::Silent;
        item.judged_on = Some(day);
        item.last_reason = Some("已跳过".to_string());
    }
    let out = item.clone();
    save_state(&mut state)?;
    Ok(out)
}

/// 一次学习的结果（显式返回，便于 RPC 与测试断言）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Learning {
    pub item_id: String,
    pub signal: ReplySignal,
    pub explicit: bool,
    pub clue_added: bool,
    pub rule_added: bool,
    pub rules: Vec<LearnedRule>,
}

/// 从用户对某条主动消息的回复里学习。
///
/// `None` = 这句话不是“怎么提醒我”的信号（道谢、确认、跑题），不落任何线索。
pub fn learn_from_reply(id: &str, reply: &str, now_ms: i64) -> Result<Option<Learning>, String> {
    let Some(reading) = interpret_reply(reply) else {
        return Ok(None);
    };
    let mut state = load_state();
    let item = state
        .items
        .iter()
        .find(|i| i.id == id)
        .ok_or_else(|| format!("事件不存在: {id}"))?
        .clone();

    let mut clue_added = false;
    if !reading.explicit {
        let already = state
            .clues
            .iter()
            .any(|c| c.kind == item.kind && c.signal == reading.signal && c.source_item == item.id);
        if !already {
            state.clues.push(Clue {
                kind: item.kind.clone(),
                signal: reading.signal,
                source_item: item.id.clone(),
                at_ms: now_ms,
                explicit: false,
            });
            clue_added = true;
        }
    }

    let before = state.rules.len();
    if reading.explicit {
        add_rule(
            &mut state,
            &item.kind,
            reading.signal,
            1,
            "explicit_reply",
            now_ms,
        );
    }
    consolidate_clues(&mut state, now_ms);
    let rule_added = state.rules.len() > before;
    save_state(&mut state)?;
    Ok(Some(Learning {
        item_id: item.id,
        signal: reading.signal,
        explicit: reading.explicit,
        clue_added,
        rule_added,
        rules: state
            .rules
            .iter()
            .filter(|r| r.kind == item.kind || r.kind == "*")
            .cloned()
            .collect(),
    }))
}

fn add_rule(
    state: &mut ProactiveState,
    kind: &str,
    signal: ReplySignal,
    evidence: u32,
    source: &str,
    now_ms: i64,
) {
    let attention = signal.attention();
    let quiet_window = if signal == ReplySignal::TooLate {
        Some(QuietWindow::new(
            state.policy.quiet_start_hour,
            state.policy.quiet_end_hour,
        ))
    } else {
        None
    };
    if let Some(existing) = state
        .rules
        .iter_mut()
        .find(|r| r.kind == kind && r.attention == attention)
    {
        existing.evidence = existing.evidence.saturating_add(evidence);
        existing.created_at_ms = now_ms;
        existing.source = source.to_string();
        if quiet_window.is_some() {
            existing.quiet_window = quiet_window;
        }
        return;
    }
    state.rules.push(LearnedRule {
        kind: kind.to_string(),
        attention,
        quiet_window,
        evidence: evidence.max(1),
        source: source.to_string(),
        created_at_ms: now_ms,
    });
}

/// 把同类线索合并成规则：同类同信号 ≥ [`CLUE_RULE_THRESHOLD`] 条才升级。
///
/// 返回本次新增的规则数。
pub fn consolidate_clues(state: &mut ProactiveState, now_ms: i64) -> usize {
    let mut groups: BTreeMap<(String, String), (ReplySignal, u32)> = BTreeMap::new();
    for clue in &state.clues {
        let key = (clue.kind.clone(), clue.signal.as_str().to_string());
        let entry = groups.entry(key).or_insert((clue.signal, 0));
        entry.1 += 1;
    }
    let mut promoted: Vec<((String, String), ReplySignal, u32)> = groups
        .into_iter()
        .filter(|(_, (_, count))| *count >= CLUE_RULE_THRESHOLD as u32)
        .map(|(key, (signal, count))| (key, signal, count))
        .collect();
    promoted.sort_by(|a, b| a.0.cmp(&b.0));

    let mut added = 0usize;
    let mut consumed: BTreeSet<(String, String)> = BTreeSet::new();
    for ((kind, _), signal, count) in promoted {
        let before = state.rules.len();
        add_rule(state, &kind, signal, count, "user_reply", now_ms);
        if state.rules.len() > before {
            added += 1;
        }
        consumed.insert((kind, signal.as_str().to_string()));
    }
    if !consumed.is_empty() {
        state
            .clues
            .retain(|c| !consumed.contains(&(c.kind.clone(), c.signal.as_str().to_string())));
    }
    added
}

/// 每日复盘：统计 + 合并线索。**不做模型总结**，避免把规则学习伪装成“AI 思考”。
pub fn review(now_ms: i64) -> Value {
    let mut state = load_state();
    let day = day_key(now_ms);
    let rules_before = state.rules.len();
    let added = consolidate_clues(&mut state, now_ms);
    if let Err(error) = save_state(&mut state) {
        tracing::warn!(%error, "proactive: review 状态落盘失败");
    }
    let delivered = state.delivered_today(&day);
    let open = state.open_items();
    let deferred = open
        .iter()
        .filter(|i| i.state == ItemState::Deferred)
        .count();
    let silent_today = state
        .items
        .iter()
        .filter(|i| i.state == ItemState::Silent && i.judged_on.as_deref() == Some(day.as_str()))
        .count();
    json!({
        "date": day,
        "deliveredToday": delivered,
        "open": open.len(),
        "deferred": deferred,
        "silentToday": silent_today,
        "clues": state.clues.len(),
        "rules": state.rules.len(),
        "rulesAdded": added,
        "rulesBefore": rules_before,
        "openLoops": open_loops_value(&state, now_ms, 5),
    })
}

/// 收件箱 JSON（按截止时间 / 发生时间倒序）。
pub fn inbox_value(state: &ProactiveState, filter: Option<&str>) -> Value {
    let wanted = filter.map(|f| f.trim().to_ascii_lowercase());
    let mut items: Vec<&InboxItem> = state
        .items
        .iter()
        .filter(|i| match wanted.as_deref() {
            None | Some("") | Some("all") => true,
            Some(state_filter) => i.state.as_str() == state_filter,
        })
        .collect();
    items.sort_by(|a, b| {
        let a_at = a.due_at_ms.unwrap_or(a.occurred_at_ms);
        let b_at = b.due_at_ms.unwrap_or(b.occurred_at_ms);
        b_at.cmp(&a_at)
    });
    json!({
        "items": items,
        "count": items.len(),
    })
}

/// `assistant.proactive.status` 的载荷。
pub fn status_value(now_ms: i64) -> Value {
    let state = load_state();
    let day = day_key(now_ms);
    let open = state.open_items();
    json!({
        "policy": state.policy,
        "counts": {
            "open": open.len(),
            "deferred": open.iter().filter(|i| i.state == ItemState::Deferred).count(),
            "deliveredToday": state.delivered_today(&day),
            "rules": state.rules.len(),
            "clues": state.clues.len(),
        },
        "rules": state.rules,
        "clues": state.clues,
        "lastUserMessageMs": state.last_user_message_ms,
        "path": state_path().display().to_string(),
    })
}

/// 待关注事项的结构化列表（简报 / 前端用）。
pub fn open_loops_value(state: &ProactiveState, now_ms: i64, limit: usize) -> Vec<Value> {
    let mut open: Vec<&InboxItem> = state.open_items();
    open.sort_by_key(|i| i.due_at_ms.unwrap_or(i.occurred_at_ms));
    open.into_iter()
        .take(limit)
        .map(|item| {
            json!({
                "id": item.id,
                "title": item.title,
                "source": item.source,
                "kind": item.kind,
                "dueAtMs": item.due_at_ms,
                "state": item.state.as_str(),
                "overdue": item.due_at_ms.map(|at| at <= now_ms).unwrap_or(false),
                "message": compose_message(item),
            })
        })
        .collect()
}

/// 角色上下文里的待关注段。
///
/// 没有待关注事项时返回 `None`（不注入空段落）。这一段是**只读**的：
/// 模型可以据此提醒一句，但真正的送达仍要调用 `assistant.proactive.settle`。
pub fn context_block(now_ms: i64, limit: usize) -> Option<String> {
    let state = load_state();
    let mut open: Vec<&InboxItem> = state
        .items
        .iter()
        .filter(|i| i.is_open())
        .filter(|i| {
            // 只把“今天/最近三天内发生，或 24 小时内到期”的事项带进上下文，
            // 不把陈年旧账每轮都塞给模型。
            let anchor = i.due_at_ms.unwrap_or(i.occurred_at_ms);
            anchor >= now_ms - 3 * 24 * 60 * 60 * 1000 || i.due_at_ms.is_some()
        })
        .collect();
    open.sort_by_key(|i| i.due_at_ms.unwrap_or(i.occurred_at_ms));
    if open.is_empty() {
        return None;
    }
    const HEADER: &str = "## 待关注事项（只读，来自本地主动关注台账）";
    const RULE: &str =
        "只在与本轮相关时提醒一句；不要逐条播报，不要编造台账之外的事实，也不要说“已发送”。";
    let mut out = String::from(HEADER);
    out.push_str("\n- ");
    out.push_str(RULE);
    let mut used = out.chars().count();
    let mut kept = 0usize;
    for item in open.into_iter().take(limit.max(1)) {
        let line = format!(
            "\n- [{}] {}（{}）",
            item.source,
            item.title,
            due_label(item.due_at_ms, now_ms)
        );
        let cost = line.chars().count();
        if used + cost > CONTEXT_CHAR_BUDGET {
            break;
        }
        out.push_str(&line);
        used += cost;
        kept += 1;
    }
    if kept == 0 {
        return None;
    }
    Some(out)
}

fn due_label(due_at_ms: Option<i64>, now_ms: i64) -> String {
    let Some(at) = due_at_ms else {
        return "未设截止".to_string();
    };
    if at <= now_ms {
        return "已到点".to_string();
    }
    Local
        .timestamp_millis_opt(at)
        .single()
        .map(|dt| {
            let today = day_key(now_ms);
            let day = format!("{:04}-{:02}-{:02}", dt.year(), dt.month(), dt.day());
            if day == today {
                format!("今天 {:02}:{:02}", dt.hour(), dt.minute())
            } else {
                format!(
                    "{:02}-{:02} {:02}:{:02}",
                    dt.month(),
                    dt.day(),
                    dt.hour(),
                    dt.minute()
                )
            }
        })
        .unwrap_or_else(|| "时间未知".to_string())
}

/// 修改策略（只接受显式字段；非法值拒绝，不静默夹取）。
pub fn update_policy(patch: &Value) -> Result<ProactivePolicy, String> {
    let mut state = load_state();
    let mut policy = state.policy.clone();
    if let Some(v) = patch.get("enabled") {
        policy.enabled = v
            .as_bool()
            .ok_or_else(|| "enabled 必须是布尔值".to_string())?;
    }
    if let Some(v) = patch.get("quiet_start_hour") {
        policy.quiet_start_hour = hour_arg(v, "quiet_start_hour")?;
    }
    if let Some(v) = patch.get("quiet_end_hour") {
        policy.quiet_end_hour = hour_arg(v, "quiet_end_hour")?;
    }
    if let Some(v) = patch.get("max_per_day") {
        let n = v
            .as_u64()
            .ok_or_else(|| "max_per_day 必须是 0–100 的整数".to_string())?;
        if n > 100 {
            return Err("max_per_day 不能超过 100".to_string());
        }
        policy.max_per_day = n as u32;
    }
    if let Some(v) = patch.get("chat_quiet_minutes") {
        let n = v
            .as_i64()
            .ok_or_else(|| "chat_quiet_minutes 必须是 0–240 的整数".to_string())?;
        if !(0..=240).contains(&n) {
            return Err("chat_quiet_minutes 必须在 0–240 之间".to_string());
        }
        policy.chat_quiet_minutes = n;
    }
    if let Some(v) = patch.get("follow_up_minutes") {
        let n = v
            .as_i64()
            .ok_or_else(|| "follow_up_minutes 必须是 5–10080 的整数".to_string())?;
        if !(5..=10_080).contains(&n) {
            return Err("follow_up_minutes 必须在 5–10080 之间".to_string());
        }
        policy.follow_up_minutes = n;
    }
    if policy.quiet_start_hour == policy.quiet_end_hour {
        return Err(
            "quiet_start_hour 与 quiet_end_hour 不能相同（想关掉请设 enabled=false）".to_string(),
        );
    }
    state.policy = policy.clone();
    save_state(&mut state)?;
    Ok(policy)
}

fn hour_arg(value: &Value, field: &str) -> Result<u32, String> {
    let n = value
        .as_u64()
        .ok_or_else(|| format!("{field} 必须是 0–23 的整数"))?;
    if n > 23 {
        return Err(format!("{field} 必须在 0–23 之间"));
    }
    Ok(n as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iso(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "marguerite_proactive_{}_{}",
            tag,
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        crate::persistence::config::Config::set_config_dir_override(dir.clone());
        dir
    }

    fn at(y: i32, m: u32, d: u32, h: u32, min: u32) -> i64 {
        Local
            .with_ymd_and_hms(y, m, d, h, min, 0)
            .single()
            .expect("合法本地时间")
            .timestamp_millis()
    }

    fn item(kind: &str, source: &str) -> InboxItem {
        InboxItem {
            id: "evt-test".to_string(),
            source: source.to_string(),
            kind: kind.to_string(),
            title: "客户要改报价".to_string(),
            summary: "Acme 在邮件里要求周三前给修订报价".to_string(),
            facts: vec!["邮件主题：Revised quote".to_string()],
            next_step: Some("先确认折扣区间".to_string()),
            occurred_at_ms: at(2026, 11, 20, 10, 0),
            due_at_ms: Some(at(2026, 11, 22, 18, 0)),
            dedupe_key: "mail:quote:2026-11-20".to_string(),
            state: ItemState::New,
            judged_on: None,
            delivered_at_ms: None,
            follow_up_at_ms: None,
            last_reason: None,
        }
    }

    fn enabled() -> ProactivePolicy {
        ProactivePolicy {
            enabled: true,
            ..ProactivePolicy::default()
        }
    }

    fn ctx(now: i64) -> (String, DecisionContext) {
        let day = day_key(now);
        let ctx = DecisionContext {
            now_ms: now,
            hour: local_hour(now),
            day: day.clone(),
        };
        (day, ctx)
    }

    #[test]
    fn disabled_by_default_never_speaks() {
        let now = at(2026, 11, 21, 10, 0);
        let (_, c) = ctx(now);
        let d = decide(
            &item("vendor_invoice", "mail"),
            &ProactivePolicy::default(),
            &[],
            0,
            None,
            &c,
        );
        assert_eq!(d.action(), "skip");
        assert!(format!("{d:?}").contains("未开启"));
    }

    #[test]
    fn quiet_hours_defer_app_events_until_morning() {
        let now = at(2026, 11, 21, 23, 0);
        let (_, c) = ctx(now);
        let d = decide(
            &item("vendor_invoice", "mail"),
            &enabled(),
            &[],
            0,
            None,
            &c,
        );
        match d {
            Decision::Defer {
                until_ms, reason, ..
            } => {
                assert!(reason.contains("安静时段"), "{reason}");
                assert_eq!(local_hour(until_ms), 8);
                assert!(until_ms > now);
            }
            other => panic!("安静时段必须 defer，实际 {other:?}"),
        }
    }

    #[test]
    fn quiet_hours_do_not_silence_local_task_events() {
        let now = at(2026, 11, 21, 23, 0);
        let (_, c) = ctx(now);
        let d = decide(&item("task_done", "task"), &enabled(), &[], 0, None, &c);
        assert_eq!(d.action(), "tell_now");
    }

    #[test]
    fn daily_cap_defers_to_next_morning() {
        let now = at(2026, 11, 21, 10, 0);
        let (_, c) = ctx(now);
        let d = decide(
            &item("task_done", "task"),
            &enabled(),
            &[],
            DEFAULT_MAX_PER_DAY,
            None,
            &c,
        );
        match d {
            Decision::Defer { reason, .. } => assert!(reason.contains("上限"), "{reason}"),
            other => panic!("达到上限必须 defer，实际 {other:?}"),
        }
    }

    #[test]
    fn chat_quiet_window_defers_without_dropping() {
        let now = at(2026, 11, 21, 10, 0);
        let (_, c) = ctx(now);
        let d = decide(
            &item("task_done", "task"),
            &enabled(),
            &[],
            0,
            Some(now - 60_000),
            &c,
        );
        match d {
            Decision::Defer {
                until_ms, reason, ..
            } => {
                assert!(reason.contains("刚说过话"), "{reason}");
                assert_eq!(until_ms, now - 60_000 + DEFAULT_CHAT_QUIET_MINUTES * 60_000);
            }
            other => panic!("聊天冷却必须 defer，实际 {other:?}"),
        }
    }

    #[test]
    fn delivered_today_blocks_second_judgment() {
        let now = at(2026, 11, 21, 10, 0);
        let (day, c) = ctx(now);
        let mut it = item("task_done", "task");
        it.state = ItemState::Delivered;
        it.judged_on = Some(day);
        let d = decide(&it, &enabled(), &[], 0, None, &c);
        assert_eq!(d.action(), "skip");
    }

    #[test]
    fn learned_silent_rule_wins() {
        let now = at(2026, 11, 21, 10, 0);
        let (_, c) = ctx(now);
        let rules = vec![LearnedRule {
            kind: "vendor_invoice".to_string(),
            attention: Attention::Silent,
            quiet_window: None,
            evidence: 2,
            source: "user_reply".to_string(),
            created_at_ms: now,
        }];
        let d = decide(
            &item("vendor_invoice", "mail"),
            &enabled(),
            &rules,
            0,
            None,
            &c,
        );
        assert_eq!(d.action(), "silent");
    }

    #[test]
    fn explicit_reply_creates_rule_immediately() {
        let dir = iso("explicit");
        let now = at(2026, 11, 21, 10, 0);
        let mut state = ProactiveState::default();
        let (it, _) = enqueue_into(
            &mut state,
            NewItem {
                source: "mail".to_string(),
                kind: "vendor_invoice".to_string(),
                title: "Acme 报价".to_string(),
                ..NewItem::default()
            },
            now,
        )
        .unwrap();
        save_state(&mut state).unwrap();

        let learning = learn_from_reply(&it.id, "以后这类直接告诉我", now)
            .unwrap()
            .unwrap();
        assert!(learning.explicit);
        assert!(learning.rule_added);
        assert_eq!(learning.rules[0].attention, Attention::TellNow);
        assert_eq!(learning.rules[0].evidence, 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn two_same_kind_clues_become_one_rule() {
        let dir = iso("clues");
        let now = at(2026, 11, 21, 10, 0);
        let mut state = ProactiveState::default();
        for key in ["m1", "m2"] {
            let (it, _) = enqueue_into(
                &mut state,
                NewItem {
                    source: "mail".to_string(),
                    kind: "vendor_invoice".to_string(),
                    title: key.to_string(),
                    dedupe_key: Some(key.to_string()),
                    ..NewItem::default()
                },
                now,
            )
            .unwrap();
            save_state(&mut state).unwrap();
            learn_from_reply(&it.id, "应该早点告诉我", now).unwrap();
            state = load_state();
        }
        let state = load_state();
        assert_eq!(state.rules.len(), 1);
        assert_eq!(state.rules[0].attention, Attention::TellNow);
        assert_eq!(state.rules[0].evidence, 2);
        assert!(state.clues.is_empty(), "升级后线索应被消费");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn too_late_rewrites_time_not_silence() {
        let reading = interpret_reply("以后太晚了就别发，早上再说").unwrap();
        assert_eq!(reading.signal, ReplySignal::TooLate);
        assert!(reading.explicit);
    }

    #[test]
    fn thanks_is_not_a_learning_signal() {
        for text in ["谢谢", "收到，辛苦了", "great", "done", ""] {
            assert!(interpret_reply(text).is_none(), "{text} 不应被当成偏好信号");
        }
    }

    #[test]
    fn enqueue_deduplicates_same_key_same_day() {
        let now = at(2026, 11, 21, 10, 0);
        let mut state = ProactiveState::default();
        let req = NewItem {
            source: "calendar".to_string(),
            kind: "meeting_change".to_string(),
            title: "评审改到 15:00".to_string(),
            dedupe_key: Some("cal:review:2026-11-21".to_string()),
            ..NewItem::default()
        };
        let (a, created_a) = enqueue_into(&mut state, req.clone(), now).unwrap();
        let (b, created_b) = enqueue_into(&mut state, req, now).unwrap();
        assert!(created_a);
        assert!(!created_b);
        assert_eq!(a.id, b.id);
        assert_eq!(state.items.len(), 1);
    }

    #[test]
    fn settle_delivered_counts_toward_daily_cap_and_is_terminal() {
        let dir = iso("settle");
        let now = at(2026, 11, 21, 10, 0);
        let mut state = ProactiveState::default();
        let (it, _) = enqueue_into(
            &mut state,
            NewItem {
                source: "task".to_string(),
                kind: "task_done".to_string(),
                title: "导出完成".to_string(),
                ..NewItem::default()
            },
            now,
        )
        .unwrap();
        save_state(&mut state).unwrap();

        let settled = settle(&it.id, true, None, now).unwrap();
        assert_eq!(settled.state, ItemState::Delivered);
        let state = load_state();
        assert_eq!(state.delivered_today(&day_key(now)), 1);
        assert_eq!(decide_item(&it.id, now).unwrap().action(), "skip");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn context_block_is_absent_when_empty_and_capped_when_present() {
        let dir = iso("context");
        let now = at(2026, 11, 21, 10, 0);
        assert!(context_block(now, CONTEXT_ITEM_LIMIT).is_none());

        let mut state = ProactiveState::default();
        for i in 0..6 {
            enqueue_into(
                &mut state,
                NewItem {
                    source: "task".to_string(),
                    kind: "task_done".to_string(),
                    title: format!("任务 {i}"),
                    ..NewItem::default()
                },
                now + i,
            )
            .unwrap();
        }
        save_state(&mut state).unwrap();
        let block = context_block(now, CONTEXT_ITEM_LIMIT).expect("有待关注事项时必须注入");
        assert!(block.contains("待关注事项"));
        assert!(block.chars().count() <= CONTEXT_CHAR_BUDGET + 80);
        assert!(block.lines().count() <= CONTEXT_ITEM_LIMIT + 2);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn compose_message_only_uses_real_fields() {
        let it = item("vendor_invoice", "mail");
        let msg = compose_message(&it);
        assert!(msg.contains("客户要改报价"));
        assert!(msg.contains("Revised quote"));
        assert!(msg.contains("先确认折扣区间"));
        assert!(!msg.contains("关心"));
    }

    #[test]
    fn corrupt_state_falls_back_and_policy_is_still_safe() {
        let dir = iso("corrupt");
        std::fs::write(state_path(), "{ not json").unwrap();
        let state = load_state();
        assert!(!state.policy.enabled);
        assert_eq!(state.policy.quiet_start_hour, 22);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn policy_update_rejects_invalid_hours() {
        let dir = iso("policy");
        let err = update_policy(&json!({"quiet_start_hour": 25})).unwrap_err();
        assert!(err.contains("0–23"), "{err}");
        let err = update_policy(&json!({"quiet_start_hour": 8, "quiet_end_hour": 8})).unwrap_err();
        assert!(err.contains("不能相同"), "{err}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
