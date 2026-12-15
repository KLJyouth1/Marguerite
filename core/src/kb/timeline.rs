//! 知识库时间线（板块 5 §6.4 缺口一：时间线问答）。
//!
//! 知识库原先只有「当前理解」（Knowledge Card）与「原文检索」（chunk），没有按时间
//! 排列的事件视图，因此「这件事是什么时候变的」「上一次是怎么处理的」这类问题
//! 只能靠模型从检索结果里猜。本模块补上这一层。
//!
//! ## 设计约束
//!
//! - **只做排序与取窗，不做语义判断**。事件内容来自调用方（文档 chunk、经验台账、
//!   知识卡），本模块不产生新事实。
//! - **每个事件必须带锚点**（`kb://<doc_id>/chunk/<index>`）。时间线回答的每一条
//!   都能点回原文；没有锚点的事件不允许进入时间线 —— 这是 K1 的硬纪律，
//!   「库里没有就说没有」在时间线上的等价物是「给不出锚点就不给结论」。
//! - **确定性**：同输入同结果。排序键是 `(at_ms, anchor)`，同毫秒内按锚点字典序，
//!   不依赖插入顺序。
//! - **零 RPC**：本模块不进 `protocol.rs`，由网关的既有 KB 方法消费，
//!   避免幽灵声明与门禁漂移。
//!
//! ## 中文问英文库的带时间戳引用
//!
//! [`TimelineEvent::citation`] 给出 `kb://… @ <ISO8601>` 形式的引用，调用方在中文
//! 回答里直接拼接即可。**引用里的时间是证据的时间，不是回答的时间** —— 两者混淆
//! 会让读者以为结论是刚得出的。

use std::collections::BTreeMap;

/// 事件来源。用于在界面上区分「这是文档说的」还是「这是上次踩坑记下来的」。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TimelineSource {
    /// 知识库文档 chunk。
    Document,
    /// 经验台账（`marguerite_experience.db`）。
    Experience,
    /// 编译式知识卡（Knowledge Card）。
    Card,
}

impl TimelineSource {
    /// 面向界面的中文标签。
    pub fn label(&self) -> &'static str {
        match self {
            TimelineSource::Document => "文档",
            TimelineSource::Experience => "经验",
            TimelineSource::Card => "知识卡",
        }
    }
}

/// 时间线上的一件事。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimelineEvent {
    /// 事件发生时间（毫秒时间戳，与 `memory::cache::now_ms` 同口径）。
    pub at_ms: u64,
    /// K1 锚点：`kb://<doc_id>/chunk/<index>`。
    pub anchor: String,
    /// 一句话摘要（调用方提供；本模块不改写、不润色）。
    pub summary: String,
    /// 来源。
    pub source: TimelineSource,
}

impl TimelineEvent {
    /// 构造一个事件。
    pub fn new(
        at_ms: u64,
        anchor: impl Into<String>,
        summary: impl Into<String>,
        source: TimelineSource,
    ) -> Self {
        Self {
            at_ms,
            anchor: anchor.into(),
            summary: summary.into(),
            source,
        }
    }

    /// 锚点是否是可回查的 `kb://` 地址。
    pub fn is_anchored(&self) -> bool {
        self.anchor.starts_with(KB_ANCHOR_PREFIX)
    }

    /// 带时间戳的引用串：`kb://doc/chunk/3 @ 2026-12-08T13:38:00Z`。
    ///
    /// 时间是**证据的时间**，不是回答的时间。
    pub fn citation(&self) -> String {
        format!("{} @ {}", self.anchor, format_iso8601(self.at_ms))
    }
}

/// K1 锚点地址前缀（与 `kb::store::chunk_citation` / `kb::knowledge_card` 同口径）。
const KB_ANCHOR_PREFIX: &str = "kb://";

/// 一天的毫秒数。
const MS_PER_DAY: u64 = 24 * 60 * 60 * 1_000;

/// 把毫秒时间戳格式化为 UTC 的 `YYYY-MM-DDTHH:MM:SSZ`。
///
/// 不用 `chrono` / `time`：本模块只需要一个确定的、可单测的输出格式，
/// 引入依赖会把这个纯函数变成有外部版本风险的地方。
pub fn format_iso8601(at_ms: u64) -> String {
    let (days, ms_of_day) = (at_ms / MS_PER_DAY, at_ms % MS_PER_DAY);
    let (year, month, day) = civil_from_days(days);
    let hours = ms_of_day / 3_600_000;
    let minutes = (ms_of_day % 3_600_000) / 60_000;
    let seconds = (ms_of_day % 60_000) / 1_000;
    format!("{year:04}-{month:02}-{day:02}T{hours:02}:{minutes:02}:{seconds:02}Z")
}

/// Howard Hinnant 的 `civil_from_days`：把「自 1970-01-01 起的整天数」换成公历日期。
///
/// 纯整数运算，跨越闰年与世纪都正确（2000 是闰年，1900 不是）。
fn civil_from_days(days: u64) -> (i64, u32, u32) {
    let z = days as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64; // [0, 146096]
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365; // [0, 399]
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); // [0, 365]
    let mp = (5 * doy + 2) / 153; // [0, 11]
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32; // [1, 31]
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32; // [1, 12]
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// 时间线视图。
#[derive(Debug, Clone, Default)]
pub struct Timeline {
    events: Vec<TimelineEvent>,
}

impl Timeline {
    /// 空时间线。
    pub fn new() -> Self {
        Self { events: Vec::new() }
    }

    /// 从一组事件构建时间线。
    ///
    /// **未锚定的事件被丢弃**（并计入 [`Timeline::dropped`]）—— 给不出锚点的事件
    /// 无法点回原文，留在时间线里只会制造不可核实的结论。
    pub fn from_events<I>(events: I) -> Self
    where
        I: IntoIterator<Item = TimelineEvent>,
    {
        let mut timeline = Self::new();
        for event in events {
            timeline.push(event);
        }
        timeline
    }

    /// 追加一个事件；未锚定的直接丢弃并返回 `false`。
    pub fn push(&mut self, event: TimelineEvent) -> bool {
        if !event.is_anchored() {
            tracing::debug!(
                anchor = %event.anchor,
                at_ms = event.at_ms,
                "时间线丢弃未锚定事件：没有 kb:// 锚点就无法点回原文"
            );
            return false;
        }
        self.events.push(event);
        self.sort();
        true
    }

    fn sort(&mut self) {
        // 确定性：同毫秒按锚点字典序，不依赖插入顺序。
        self.events
            .sort_by(|a, b| a.at_ms.cmp(&b.at_ms).then_with(|| a.anchor.cmp(&b.anchor)));
    }

    /// 事件数。
    pub fn len(&self) -> usize {
        self.events.len()
    }

    /// 是否为空。
    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    /// 全部事件（按时间升序）。
    pub fn events(&self) -> &[TimelineEvent] {
        &self.events
    }

    /// 闭区间 `[from_ms, to_ms]` 内的事件。
    pub fn between(&self, from_ms: u64, to_ms: u64) -> Vec<&TimelineEvent> {
        if to_ms < from_ms {
            return Vec::new();
        }
        self.events
            .iter()
            .filter(|e| e.at_ms >= from_ms && e.at_ms <= to_ms)
            .collect()
    }

    /// 以 `at_ms` 为中心、`±window_ms` 窗口内的事件。
    pub fn around(&self, at_ms: u64, window_ms: u64) -> Vec<&TimelineEvent> {
        self.between(
            at_ms.saturating_sub(window_ms),
            at_ms.saturating_add(window_ms),
        )
    }

    /// 最近的 `n` 条（按时间降序，最新在前）。
    pub fn latest(&self, n: usize) -> Vec<&TimelineEvent> {
        if n == 0 {
            return Vec::new();
        }
        self.events.iter().rev().take(n).collect()
    }

    /// 按天分组（键是当天 00:00:00Z 的毫秒时间戳），用于界面上的时间轴分段。
    pub fn by_day(&self) -> BTreeMap<u64, Vec<&TimelineEvent>> {
        let mut out: BTreeMap<u64, Vec<&TimelineEvent>> = BTreeMap::new();
        for event in &self.events {
            let day_start = event.at_ms - event.at_ms % MS_PER_DAY;
            out.entry(day_start).or_default().push(event);
        }
        out
    }

    /// 只保留指定来源的事件。
    pub fn filter_source(&self, source: TimelineSource) -> Vec<&TimelineEvent> {
        self.events.iter().filter(|e| e.source == source).collect()
    }
}

/// 渲染成时间线问答的纯文本答案（确定性：同输入逐字节一致）。
///
/// 每条一行：`- [来源] 摘要（锚点 @ 时间）`。调用方可以再包一层 Markdown。
pub fn render_answer(events: &[&TimelineEvent]) -> String {
    if events.is_empty() {
        return "知识库里没有可锚定的时间线记录。".to_string();
    }
    let mut out = String::new();
    for event in events {
        out.push_str(&format!(
            "- [{}] {}（{}）\n",
            event.source.label(),
            event.summary,
            event.citation()
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(at_ms: u64, anchor: &str, summary: &str) -> TimelineEvent {
        TimelineEvent::new(at_ms, anchor, summary, TimelineSource::Document)
    }

    #[test]
    fn unanchored_events_are_dropped_instead_of_being_reported() {
        let mut t = Timeline::new();
        assert!(t.push(ev(1_000, "kb://a/chunk/0", "有锚点")));
        assert!(!t.push(ev(2_000, "docs/runbook.md", "没有锚点")));
        assert_eq!(t.len(), 1, "未锚定事件不得进入时间线");
        assert_eq!(t.events()[0].anchor, "kb://a/chunk/0");
    }

    #[test]
    fn ordering_is_deterministic_and_independent_of_insertion_order() {
        let forward = Timeline::from_events(vec![
            ev(3_000, "kb://b/chunk/1", "第三"),
            ev(1_000, "kb://a/chunk/0", "第一"),
            ev(2_000, "kb://c/chunk/0", "第二"),
        ]);
        let backward = Timeline::from_events(vec![
            ev(1_000, "kb://a/chunk/0", "第一"),
            ev(2_000, "kb://c/chunk/0", "第二"),
            ev(3_000, "kb://b/chunk/1", "第三"),
        ]);
        let anchors =
            |t: &Timeline| -> Vec<String> { t.events().iter().map(|e| e.anchor.clone()).collect() };
        assert_eq!(anchors(&forward), anchors(&backward));
        assert_eq!(
            anchors(&forward),
            vec!["kb://a/chunk/0", "kb://c/chunk/0", "kb://b/chunk/1"]
        );
    }

    #[test]
    fn same_millisecond_ties_break_on_anchor() {
        let t = Timeline::from_events(vec![
            ev(5_000, "kb://z/chunk/0", "后"),
            ev(5_000, "kb://a/chunk/0", "前"),
        ]);
        assert_eq!(t.events()[0].anchor, "kb://a/chunk/0");
        assert_eq!(t.events()[1].anchor, "kb://z/chunk/0");
    }

    #[test]
    fn window_queries_are_inclusive_and_reject_inverted_ranges() {
        let t = Timeline::from_events(vec![
            ev(1_000, "kb://a/chunk/0", "一"),
            ev(2_000, "kb://b/chunk/0", "二"),
            ev(3_000, "kb://c/chunk/0", "三"),
        ]);
        assert_eq!(t.between(1_000, 2_000).len(), 2, "闭区间两端都要含");
        assert_eq!(
            t.between(1_001, 1_999).len(),
            0,
            "区间两端之外的事件不得返回"
        );
        assert!(t.between(3_000, 1_000).is_empty(), "倒序区间返回空");
        assert_eq!(t.around(2_000, 1_000).len(), 3);
        assert_eq!(t.around(2_000, 0).len(), 1);
    }

    #[test]
    fn around_saturates_at_zero_instead_of_underflowing() {
        let t = Timeline::from_events(vec![ev(500, "kb://a/chunk/0", "早")]);
        let hits = t.around(100, 1_000);
        assert_eq!(hits.len(), 1, "窗口越过 epoch 不得 panic");
    }

    #[test]
    fn latest_returns_newest_first_and_honours_zero() {
        let t = Timeline::from_events(vec![
            ev(1_000, "kb://a/chunk/0", "一"),
            ev(2_000, "kb://b/chunk/0", "二"),
            ev(3_000, "kb://c/chunk/0", "三"),
        ]);
        let latest = t.latest(2);
        assert_eq!(latest[0].at_ms, 3_000);
        assert_eq!(latest[1].at_ms, 2_000);
        assert!(t.latest(0).is_empty());
        assert_eq!(t.latest(99).len(), 3);
    }

    #[test]
    fn by_day_groups_on_utc_midnight() {
        let t = Timeline::from_events(vec![
            ev(0, "kb://a/chunk/0", "第 0 天"),
            ev(MS_PER_DAY - 1, "kb://b/chunk/0", "仍是第 0 天"),
            ev(MS_PER_DAY, "kb://c/chunk/0", "第 1 天"),
        ]);
        let days = t.by_day();
        assert_eq!(days.len(), 2);
        assert_eq!(days[&0].len(), 2);
        assert_eq!(days[&MS_PER_DAY].len(), 1);
    }

    #[test]
    fn filter_source_keeps_only_the_requested_track() {
        let mut t = Timeline::new();
        t.push(ev(1_000, "kb://a/chunk/0", "文档"));
        t.push(TimelineEvent::new(
            2_000,
            "kb://b/chunk/0",
            "经验",
            TimelineSource::Experience,
        ));
        assert_eq!(t.filter_source(TimelineSource::Document).len(), 1);
        assert_eq!(t.filter_source(TimelineSource::Experience).len(), 1);
        assert_eq!(t.filter_source(TimelineSource::Card).len(), 0);
    }

    #[test]
    fn citation_carries_the_evidence_time_not_the_answer_time() {
        let event = ev(0, "kb://a/chunk/0", "起点");
        assert_eq!(event.citation(), "kb://a/chunk/0 @ 1970-01-01T00:00:00Z");
    }

    #[test]
    fn iso8601_handles_leap_years_and_century_boundaries() {
        assert_eq!(format_iso8601(0), "1970-01-01T00:00:00Z");
        // 2000 是闰年（能被 400 整除）
        assert_eq!(format_iso8601(951_782_400_000), "2000-02-29T00:00:00Z");
        // 1900 不是闰年 —— 但它早于 epoch，构造一个 1900 之后的对照：2100 不是闰年。
        // 2100-03-01 = epoch 第 47541 天（2100-01-01 是第 47482 天，+31 天 1 月 +28 天 2 月）。
        assert_eq!(format_iso8601(4_107_542_400_000), "2100-03-01T00:00:00Z");
        // 一天内的时分秒
        assert_eq!(
            format_iso8601(MS_PER_DAY + 3_723_000),
            "1970-01-02T01:02:03Z"
        );
    }

    #[test]
    fn empty_answer_says_so_instead_of_inventing_a_timeline() {
        assert_eq!(render_answer(&[]), "知识库里没有可锚定的时间线记录。");
        let t = Timeline::from_events(vec![ev(0, "kb://a/chunk/0", "起点")]);
        let rendered = render_answer(&t.events().iter().collect::<Vec<_>>());
        assert!(rendered.contains("[文档]"), "{rendered}");
        assert!(
            rendered.contains("kb://a/chunk/0 @ 1970-01-01T00:00:00Z"),
            "{rendered}"
        );
    }
}
