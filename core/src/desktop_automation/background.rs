//! 后台执行分轨：把「不打扰用户桌面」从口号变成可判定的契约。
//!
//! 背景：像素级 [[computer_use]] 目前走前台 [[SetCursorPos]] + [[SendInput]]，会抢走
//! 用户的硬件光标。这里定义动作画像 → 执行轨的纯函数判定，供 [[computer_use]] /
//! [[desktop]] RPC 在真正注入前使用。**background=true 时绝不回退到 Foreground**。

/// 动作实际可以在哪条轨上完成。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionLane {
    /// UI Automation / Win32 消息：不移动光标、不抢前台。
    Uia,
    /// 隐藏桌面（CreateDesktopW）：独立桌面上的真实键鼠。
    HiddenDesktop,
    /// 用户当前桌面；只有调用方明确允许前台时才可达。
    Foreground,
}

/// 一次动作的画像（由动作解析层填写，不靠猜）。
#[derive(Debug, Clone)]
pub struct ActionProfile {
    /// 动作名，例如 `click` / `type` / `screenshot`。
    pub action: String,
    /// 目标控件是否暴露可用的 UIA pattern（Invoke/SetValue/Toggle…）。
    pub has_uia_pattern: bool,
    /// 动作是否必须依赖像素坐标（例如坐标点击、拖拽）。
    pub requires_pixel: bool,
    /// 动作是否只能在前台完成（全局热键、独占全屏、安装器）。
    pub requires_foreground: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackgroundDecision {
    Allow(ExecutionLane),
    Reject { code: &'static str, message: String },
}

/// 判定一次动作能否在后台执行。
///
/// 规则：
/// - `background=false`：保留旧行为，Foreground；
/// - `background=true` 且要求前台：直接拒绝（不静默 fallback）；
/// - 有 UIA pattern 且不要求像素：Uia；
/// - 需要像素但不要求前台：HiddenDesktop（由上层确认能力可用）；
/// - 两者都不满足：BACKGROUND_NOT_SUPPORTED。
pub fn decide(profile: &ActionProfile, background: bool) -> BackgroundDecision {
    if !background {
        return BackgroundDecision::Allow(ExecutionLane::Foreground);
    }
    if profile.requires_foreground {
        return BackgroundDecision::Reject {
            code: "BACKGROUND_FOREGROUND_REQUIRED",
            message: format!(
                "动作 `{}` 只能在前台完成；background=true 不会静默抢前台，请改用 UIA/隐藏桌面或显式 background=false",
                profile.action
            ),
        };
    }
    if profile.has_uia_pattern && !profile.requires_pixel {
        return BackgroundDecision::Allow(ExecutionLane::Uia);
    }
    if profile.requires_pixel {
        return BackgroundDecision::Allow(ExecutionLane::HiddenDesktop);
    }
    BackgroundDecision::Reject {
        code: "BACKGROUND_NOT_SUPPORTED",
        message: format!(
            "动作 `{}` 没有可用的 UIA pattern，也未声明像素/隐藏桌面能力；拒绝在后台猜测执行",
            profile.action
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(action: &str) -> ActionProfile {
        ActionProfile {
            action: action.to_string(),
            has_uia_pattern: false,
            requires_pixel: false,
            requires_foreground: false,
        }
    }

    #[test]
    fn foreground_legacy_is_explicit() {
        let mut p = profile("click");
        p.requires_pixel = true;
        assert_eq!(
            decide(&p, false),
            BackgroundDecision::Allow(ExecutionLane::Foreground)
        );
    }

    #[test]
    fn background_prefers_uia_and_never_falls_back() {
        let mut p = profile("click");
        p.has_uia_pattern = true;
        assert_eq!(
            decide(&p, true),
            BackgroundDecision::Allow(ExecutionLane::Uia)
        );

        let mut fg = profile("global_hotkey");
        fg.requires_foreground = true;
        match decide(&fg, true) {
            BackgroundDecision::Reject { code, .. } => {
                assert_eq!(code, "BACKGROUND_FOREGROUND_REQUIRED")
            }
            other => panic!("必须拒绝而不是回退前台: {other:?}"),
        }
    }

    #[test]
    fn pixel_actions_need_hidden_desktop() {
        let mut p = profile("drag");
        p.requires_pixel = true;
        assert_eq!(
            decide(&p, true),
            BackgroundDecision::Allow(ExecutionLane::HiddenDesktop)
        );
    }

    #[test]
    fn unsupported_is_explicit() {
        match decide(&profile("unknown"), true) {
            BackgroundDecision::Reject { code, .. } => assert_eq!(code, "BACKGROUND_NOT_SUPPORTED"),
            other => panic!("未知动作必须拒绝: {other:?}"),
        }
    }
}
