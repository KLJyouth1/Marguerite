//! 上下文预算的**模型可见**提示：常驻指引 / 临近耗尽提醒 / 已耗尽兜底。
//!
//! # 为什么需要它
//!
//! `context::compaction` 与 `context::budget_ledger` 解决的是「系统怎么压、何时拒绝」，
//! 但模型本身一直不知道窗口快满了。实测后果是：长任务跑到阈值附近，模型还在继续
//! 展开细节，最后一轮直接收到 `enforce_context_budget` 的错误，前面的推理无法交接。
//!
//! 本模块只产出**提示词**，不读时钟、不读环境、不发请求；同一输入必然得到逐字节
//! 相同的输出，因此可以安全进入每轮请求（提示文案本身也是纯常量）。
//!
//! 三级语义（对齐 Codex 的 guidance / reminder / fallback 三档，但阈值按本仓窗口自适应）：
//! - **Guidance**：长任务常驻建议，教模型主动写检查点；
//! - **Reminder**：剩余 token 低于阈值时提醒「先存进度，再续窗口」；
//! - **Fallback**：窗口已耗尽，只允许写检查点与结束本轮，避免继续消耗。
//!
//! # 边界
//!
//! - 不新增工具、不伪造工具名：文案里只引用工作台真实存在的 `write_file` 与
//!   `memory_save`，两者都在 [`crate::agent::tool_catalog`] 的工具分组里。
//! - 是否注入由调用方决定（`agent::runtime` 在装配后调用 [`level`]）。

/// 提醒阈值（token）：剩余量低于它时进入第 2 级。
///
/// 6144 与 Codex 同值；窗口更小时按窗口的 1/4 收缩，避免小窗口一开局就告警。
pub const REMINDER_THRESHOLD_TOKENS: u64 = 6144;

/// 提醒阈值的下限：再小就没有写检查点的余地，告警本身也会变成噪音。
pub const MIN_REMINDER_TOKENS: u64 = 512;

/// 上下文提示的等级。`Ord` 顺序即严重程度。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    /// 临近耗尽：先保存检查点，再续窗口。
    Reminder,
    /// 已耗尽：只允许写检查点并结束本轮。
    Fallback,
}

/// 当前窗口对应的提醒阈值。
///
/// `window == 0` 视为未配置窗口，返回 0（调用方据此不告警）。
#[must_use]
pub fn reminder_threshold(window_tokens: u64) -> u64 {
    if window_tokens == 0 {
        return 0;
    }
    REMINDER_THRESHOLD_TOKENS
        .min(window_tokens / 4)
        .max(MIN_REMINDER_TOKENS)
}

/// 按剩余 token 判定是否需要提示。
///
/// - 窗口未配置（0）→ `None`，不制造噪音；
/// - 剩余为 0 → 第 3 级兜底；
/// - 剩余低于阈值 → 第 2 级提醒；
/// - 其余 → `None`。
#[must_use]
pub fn level(remaining_tokens: u64, window_tokens: u64) -> Option<Level> {
    if window_tokens == 0 {
        return None;
    }
    if remaining_tokens == 0 {
        return Some(Level::Fallback);
    }
    if remaining_tokens <= reminder_threshold(window_tokens) {
        return Some(Level::Reminder);
    }
    None
}

/// 常驻指引：长任务应主动写检查点。内容为纯常量，可逐轮重复注入。
#[must_use]
pub fn guidance_message() -> &'static str {
    "<context_window_guidance>\n\
     长任务可能跨越多个上下文窗口。请定期把关键进度写成可恢复的检查点：\n\
     - 当前目标与已确认的结论；\n\
     - 改过的文件、验证命令与结果；\n\
     - 还没做完的事与下一步。\n\
     优先用 write_file 写进工作区里的 Markdown 文件，或用 memory_save 存一条记忆。\n\
     检查点写给你自己看，不要在回复里对用户复述这些内部记录。\n\
     </context_window_guidance>"
}

/// 渲染第 2 / 3 级提示。`remaining_tokens` 只用于第 2 级的数字展示。
#[must_use]
pub fn render(level: Level, remaining_tokens: u64) -> String {
    match level {
        Level::Reminder => format!(
            "<context_window_reminder>\n\
             当前上下文窗口只剩 {remaining_tokens} tokens。请先保存进度检查点\n\
             （目标、已完成、未完成、下一步、关键文件路径与验证结果），再结束本轮或开始新的上下文窗口。\n\
             新的窗口不会自动带上这段对话。\n\
             </context_window_reminder>"
        ),
        Level::Fallback => "<context_window_reminder>\n\
             当前上下文窗口已耗尽。不要继续原任务，也不要给出最终答案。\n\
             现在只做一件事：把进度写成一份简短检查点\n\
             （目标、已完成、未完成、下一步、关键文件路径），保存后结束本轮。\n\
             除保存检查点外不要再调用其他工具。\n\
             </context_window_reminder>"
            .to_string(),
    }
}

/// 从渲染结果反解析等级：供「must render + must parse」双断言使用。
///
/// 返回 `None` 表示文本不是本模块产出的提示（标签缺失）。
#[must_use]
pub fn parse_level(text: &str) -> Option<Level> {
    if !text.contains("<context_window_reminder>") {
        return None;
    }
    if text.contains("已耗尽") {
        Some(Level::Fallback)
    } else {
        Some(Level::Reminder)
    }
}

/// 文本是否是常驻指引（结构断言用）。
#[must_use]
pub fn is_guidance(text: &str) -> bool {
    text.contains("<context_window_guidance>")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ample_window_needs_no_hint() {
        assert_eq!(level(40_000, 64 * 1024), None);
    }

    #[test]
    fn reminder_triggers_at_threshold_boundary() {
        let window = 64 * 1024;
        let threshold = reminder_threshold(window);
        assert_eq!(threshold, 6144);
        assert_eq!(level(threshold + 1, window), None);
        assert_eq!(level(threshold, window), Some(Level::Reminder));
        assert_eq!(level(1, window), Some(Level::Reminder));
    }

    #[test]
    fn exhausted_window_falls_back() {
        assert_eq!(level(0, 64 * 1024), Some(Level::Fallback));
    }

    #[test]
    fn small_window_shrinks_threshold_without_noise() {
        // 2K 窗口：阈值收缩到 512（下限），不会一开局就告警。
        assert_eq!(reminder_threshold(2048), 512);
        assert_eq!(level(1024, 2048), None);
        assert_eq!(level(512, 2048), Some(Level::Reminder));
    }

    #[test]
    fn zero_window_is_silent() {
        assert_eq!(reminder_threshold(0), 0);
        assert_eq!(level(0, 0), None);
        assert_eq!(level(100, 0), None);
    }

    #[test]
    fn reminder_renders_remaining_and_parses_back() {
        let text = render(Level::Reminder, 1234);
        assert!(text.contains("1234"));
        assert_eq!(parse_level(&text), Some(Level::Reminder));
    }

    #[test]
    fn fallback_renders_and_parses_back() {
        let text = render(Level::Fallback, 0);
        assert_eq!(parse_level(&text), Some(Level::Fallback));
        assert!(text.contains("不要继续原任务"));
    }

    #[test]
    fn non_prompt_text_does_not_parse() {
        assert_eq!(parse_level("普通回复"), None);
        assert!(!is_guidance("普通回复"));
    }

    #[test]
    fn guidance_is_structural() {
        let text = guidance_message();
        assert!(is_guidance(text));
        assert!(text.contains("write_file"));
        assert!(text.contains("memory_save"));
    }

    #[test]
    fn render_is_deterministic() {
        let a = render(Level::Reminder, 999);
        let b = render(Level::Reminder, 999);
        assert_eq!(a, b);
    }
}
