//! 左侧边栏（文件树/搜索/技能/会话/命令 五面板，随活动栏切换）

use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Paragraph};
use ratatui::Frame;

use crate::tui::workbench::slot::{Slot, SlotId};
use crate::tui::workbench::state::WorkbenchState;
use crate::tui::workbench::theme::Theme;

/// 侧边栏渲染器
pub struct SidebarPanel;

impl Slot for SidebarPanel {
    fn id(&self) -> SlotId {
        // 侧边栏 id 随活动面板动态变化
        // 注：Slot::id 用于注册表索引；此处返回当前激活面板 id 以反映实际渲染目标
        SlotId::LeftSidebarFileTree
    }
    fn render(&self, frame: &mut Frame, area: Rect, state: &WorkbenchState) {
        render_sidebar(frame, area, state);
    }
}

/// 渲染侧边栏（按当前激活面板分发）
pub fn render_sidebar(frame: &mut Frame, area: Rect, state: &WorkbenchState) {
    let t = Theme::effective();
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(t.border))
        .title(" 侧边栏 ");
    let inner = block.inner(area);
    frame.render_widget(block, area);

    match state.active_sidebar {
        SlotId::LeftSidebarFileTree => render_file_tree(frame, inner, state),
        SlotId::LeftSidebarSessions => render_sessions(frame, inner, state),
        _ => {
            let p = Paragraph::new(Line::from("未启用面板"));
            frame.render_widget(p, inner);
        }
    }
}

fn render_file_tree(frame: &mut Frame, area: Rect, state: &WorkbenchState) {
    let t = Theme::effective();
    if let Some(error) = &state.file_error {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                format!("读取工作区失败：{error}"),
                Style::default().fg(t.text_muted),
            ))),
            area,
        );
        return;
    }
    if state.file_entries.is_empty() {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "（工作区为空）",
                Style::default().fg(t.text_muted),
            ))),
            area,
        );
        return;
    }
    let lines: Vec<Line> = state
        .file_entries
        .iter()
        .map(|entry| Line::from(Span::styled(entry.clone(), Style::default().fg(t.text_primary))))
        .collect();
    frame.render_widget(Paragraph::new(lines), area);
}

fn render_sessions(frame: &mut Frame, area: Rect, state: &WorkbenchState) {
    let t = Theme::effective();
    if let Some(error) = &state.session_error {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                format!("读取会话失败：{error}"),
                Style::default().fg(t.text_muted),
            ))),
            area,
        );
        return;
    }
    if state.session_entries.is_empty() {
        frame.render_widget(
            Paragraph::new(Line::from(Span::styled(
                "（无历史会话）",
                Style::default().fg(t.text_muted),
            ))),
            area,
        );
        return;
    }
    let lines: Vec<Line> = state
        .session_entries
        .iter()
        .map(|entry| Line::from(Span::styled(entry.clone(), Style::default().fg(t.text_primary))))
        .collect();
    frame.render_widget(Paragraph::new(lines), area);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;

    fn render_text(state: &WorkbenchState) -> String {
        let mut terminal = Terminal::new(TestBackend::new(50, 12)).unwrap();
        terminal.draw(|f| render_sidebar(f, f.area(), state)).unwrap();
        terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|cell| cell.symbol())
            .collect::<String>()
            .replace(' ', "")
    }

    #[test]
    fn file_tree_and_sessions_render_real_entries() {
        let mut state = WorkbenchState::new("s1".into(), "m".into());
        state.file_entries = vec!["src/".into(), "README.md".into()];
        state.session_entries = vec!["真实历史会话 (2 条消息)".into()];

        state.active_sidebar = SlotId::LeftSidebarFileTree;
        let files = render_text(&state);
        assert!(files.contains("src/"));
        assert!(files.contains("README.md"));
        assert!(!files.contains("gui/"), "不得渲染固定演示目录");

        state.active_sidebar = SlotId::LeftSidebarSessions;
        let sessions = render_text(&state);
        assert!(sessions.contains("真实历史会话"));
        assert!(!sessions.contains("无历史会话"), "有真实数据时不得显示固定空态");
    }

    #[test]
    fn placeholder_sidebars_are_not_rendered() {
        for id in [
            SlotId::LeftSidebarSearch,
            SlotId::LeftSidebarSkills,
            SlotId::LeftSidebarCommands,
        ] {
            let mut state = WorkbenchState::new("s1".into(), "m".into());
            state.active_sidebar = id;
            let text = render_text(&state);
            assert!(text.contains("未启用"), "占位面板必须显式未启用：{id:?}");
            assert!(!text.contains("输入关键字"));
            assert!(!text.contains("无已安装技能"));
            assert!(!text.contains("查看全部命令"));
        }
    }
}
