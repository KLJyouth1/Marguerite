//! 托盘菜单的可测模型：菜单规格 + `id → 动作` 的纯函数分发。
//!
//! 为什么单独抽出来：托盘菜单只能在真实桌面里右键才能看到，而通知区图标对
//! UIA 不可见（见 `artifacts/agent-layer/runtime-acceptance.md`），外观验证做不了。
//! 所以把「菜单里有什么、什么顺序、哪些项会改状态」做成纯数据 + 纯函数，
//! 用单测钉住；`build_tray` 与 `on_menu_event` 都从这份模型取值，避免测试与实现漂移。

/// 菜单中的一个叶子项。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayItem {
    pub id: &'static str,
    pub label: String,
    pub enabled: bool,
    /// 展示用的快捷键提示（不负责注册）。
    pub shortcut: Option<&'static str>,
}

/// 菜单结构（只有托盘子菜单这一层嵌套）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayEntry {
    Separator,
    Item(TrayItem),
    Submenu {
        label: &'static str,
        items: Vec<TrayEntry>,
    },
}

/// 热键预设：菜单 id 与规格一一对应。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyPreset {
    Default,
    Alt,
    Nine,
}

impl HotkeyPreset {
    pub fn menu_id(self) -> &'static str {
        match self {
            HotkeyPreset::Default => "agent_hk_default",
            HotkeyPreset::Alt => "agent_hk_alt",
            HotkeyPreset::Nine => "agent_hk_nine",
        }
    }

    pub fn spec(self) -> &'static str {
        match self {
            HotkeyPreset::Default => "CmdOrCtrl+Shift+X",
            HotkeyPreset::Alt => "CmdOrCtrl+Alt+X",
            HotkeyPreset::Nine => "CmdOrCtrl+Shift+9",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            HotkeyPreset::Default => "Ctrl+Shift+X（默认）",
            HotkeyPreset::Alt => "Ctrl+Alt+X",
            HotkeyPreset::Nine => "Ctrl+Shift+9",
        }
    }

    pub fn all() -> [HotkeyPreset; 3] {
        [HotkeyPreset::Default, HotkeyPreset::Alt, HotkeyPreset::Nine]
    }
}

/// 托盘菜单的全部动作。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Show,
    Hide,
    MallowToggle,
    MallowHide,
    TaskToggle,
    TaskHide,
    AgentToggle,
    AgentPauseAll,
    AgentStopAll,
    AgentSettings,
    SetHotkey(HotkeyPreset),
    Quit,
    /// 未知 id：保持既有行为——忽略，不 panic、不误触发。
    Unknown,
}

/// 菜单 id → 动作。**唯一**的分发真源。
pub fn action_for(id: &str) -> TrayAction {
    match id {
        "show" => TrayAction::Show,
        "hide" => TrayAction::Hide,
        "mallow_toggle" => TrayAction::MallowToggle,
        "mallow_hide" => TrayAction::MallowHide,
        "task_toggle" => TrayAction::TaskToggle,
        "task_hide" => TrayAction::TaskHide,
        "agent_layer_toggle" => TrayAction::AgentToggle,
        "agent_layer_pause_all" => TrayAction::AgentPauseAll,
        "agent_layer_stop_all" => TrayAction::AgentStopAll,
        "agent_layer_settings" => TrayAction::AgentSettings,
        "agent_hk_default" => TrayAction::SetHotkey(HotkeyPreset::Default),
        "agent_hk_alt" => TrayAction::SetHotkey(HotkeyPreset::Alt),
        "agent_hk_nine" => TrayAction::SetHotkey(HotkeyPreset::Nine),
        "quit" => TrayAction::Quit,
        _ => TrayAction::Unknown,
    }
}

/// 哪些动作必须先进二次确认（原生确认由渲染层弹出，取消则什么都不做）。
pub fn needs_confirm(action: TrayAction) -> bool {
    matches!(action, TrayAction::AgentStopAll)
}

/// 菜单规格：顺序即真实菜单顺序（`build_tray` 逐项照建）。
///
/// `current_hotkey` 是「当前：…」那一行的展示值，禁用态，只读。
pub fn menu_spec(current_hotkey: &str) -> Vec<TrayEntry> {
    let mut entries = vec![
        item("show", "显示工作台", true, None),
        item("hide", "隐藏到托盘", true, None),
        TrayEntry::Separator,
        item(
            "mallow_toggle",
            "Mallow 桌宠 · 切换显示",
            true,
            Some("CmdOrCtrl+Shift+P"),
        ),
        item("mallow_hide", "Mallow 桌宠 · 隐藏", true, None),
        item("task_toggle", "任务悬浮球 · 切换显示", true, None),
        item("task_hide", "任务悬浮球 · 隐藏", true, None),
        TrayEntry::Separator,
        item(
            "agent_layer_toggle",
            "多智能体桌面层 · 切换显示（Ctrl+Shift+X）",
            true,
            None,
        ),
        item(
            "agent_layer_pause_all",
            "多智能体桌面层 · 暂停全部",
            true,
            None,
        ),
        item(
            "agent_layer_stop_all",
            "多智能体桌面层 · 终止全部…",
            true,
            None,
        ),
        item(
            "agent_layer_settings",
            "多智能体桌面层 · 打开设置",
            true,
            None,
        ),
    ];

    let mut hotkey_items = vec![TrayEntry::Item(TrayItem {
        id: "agent_hk_current",
        label: format!("当前：{current_hotkey}"),
        enabled: false,
        shortcut: None,
    })];
    hotkey_items.push(TrayEntry::Separator);
    for preset in HotkeyPreset::all() {
        hotkey_items.push(item(preset.menu_id(), preset.label(), true, None));
    }
    entries.push(TrayEntry::Submenu {
        label: "可视化层热键",
        items: hotkey_items,
    });

    entries.push(TrayEntry::Separator);
    entries.push(item("quit", "退出 Marguerite", true, None));
    entries
}

fn item(id: &'static str, label: &str, enabled: bool, shortcut: Option<&'static str>) -> TrayEntry {
    TrayEntry::Item(TrayItem {
        id,
        label: label.to_string(),
        enabled,
        shortcut,
    })
}

/// 「打开设置」的落点：主窗 + webui 的扩展分区路由。
pub fn settings_url(control_base: &str) -> String {
    format!("{control_base}settings/extensions")
}

/// 退出顺序：先删实例指针，再退出进程。
///
/// 顺序反了就会留下指向已死进程的 `instances/<port>.json`，脚本照读会拿到失效 token 路径。
pub fn quit_with(remove_instance_pointer: impl FnOnce(), exit: impl FnOnce()) {
    remove_instance_pointer();
    exit();
}

/// 热键切换失败时的结果：**保留旧组合**并把错误原样交给调用方提示。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeySwitchOutcome {
    Applied(String),
    /// 失败：保留旧组合（`previous` 为 None 表示当前没有可用组合）+ 原始错误文案。
    Failed {
        requested: String,
        previous: Option<String>,
        error: String,
    },
}

/// 把注册结果折成可测的结果值；不吞错误、不静默回退。
pub fn hotkey_switch_outcome(
    requested: &str,
    previous: Option<&str>,
    result: Result<String, String>,
) -> HotkeySwitchOutcome {
    match result {
        Ok(spec) => HotkeySwitchOutcome::Applied(spec),
        Err(error) => HotkeySwitchOutcome::Failed {
            requested: requested.to_string(),
            previous: previous.map(|s| s.to_string()),
            error,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(entries: &[TrayEntry]) -> Vec<(&'static str, &str, bool)> {
        let mut out = Vec::new();
        for entry in entries {
            if let TrayEntry::Item(item) = entry {
                out.push((item.id, item.label.as_str(), item.enabled));
            }
        }
        out
    }

    #[test]
    fn agent_items_and_order_are_stable() {
        let spec = menu_spec("CmdOrCtrl+Shift+X");
        let ids: Vec<&str> = flat(&spec).into_iter().map(|(id, _, _)| id).collect();
        assert_eq!(
            ids,
            vec![
                "show",
                "hide",
                "mallow_toggle",
                "mallow_hide",
                "task_toggle",
                "task_hide",
                "agent_layer_toggle",
                "agent_layer_pause_all",
                "agent_layer_stop_all",
                "agent_layer_settings",
                "quit",
            ],
            "顶层项顺序变化会直接改变用户肌肉记忆，必须显式评审"
        );

        // 四项桌面层入口 + 文案
        let labels: Vec<(&str, &str)> = flat(&spec)
            .into_iter()
            .map(|(id, label, _)| (id, label))
            .collect();
        assert!(labels.contains(&(
            "agent_layer_toggle",
            "多智能体桌面层 · 切换显示（Ctrl+Shift+X）"
        )));
        assert!(labels.contains(&("agent_layer_pause_all", "多智能体桌面层 · 暂停全部")));
        assert!(labels.contains(&("agent_layer_stop_all", "多智能体桌面层 · 终止全部…")));
        assert!(labels.contains(&("agent_layer_settings", "多智能体桌面层 · 打开设置")));
        // 带「…」的项必须真的需要二次确认
        assert!(needs_confirm(action_for("agent_layer_stop_all")));
        assert!(!needs_confirm(action_for("agent_layer_pause_all")));
        assert!(!needs_confirm(action_for("agent_layer_toggle")));
    }

    #[test]
    fn hotkey_submenu_has_current_line_and_three_presets_in_order() {
        let spec = menu_spec("CmdOrCtrl+Alt+X");
        let submenu = spec
            .iter()
            .find_map(|entry| match entry {
                TrayEntry::Submenu { label, items } if *label == "可视化层热键" => {
                    Some(items)
                }
                _ => None,
            })
            .expect("必须有「可视化层热键」子菜单");

        let current = match &submenu[0] {
            TrayEntry::Item(item) => item,
            other => panic!("首项应���「当前：…」只读行，实际 {other:?}"),
        };
        assert_eq!(current.id, "agent_hk_current");
        assert_eq!(current.label, "当前：CmdOrCtrl+Alt+X");
        assert!(!current.enabled, "「当前」行不可点");

        assert_eq!(submenu[1], TrayEntry::Separator);

        let presets: Vec<(&str, &str)> = submenu[2..]
            .iter()
            .map(|entry| match entry {
                TrayEntry::Item(item) => (item.id, item.label.as_str()),
                other => panic!("预设项应为 Item，实际 {other:?}"),
            })
            .collect();
        assert_eq!(
            presets,
            vec![
                ("agent_hk_default", "Ctrl+Shift+X（默认）"),
                ("agent_hk_alt", "Ctrl+Alt+X"),
                ("agent_hk_nine", "Ctrl+Shift+9"),
            ]
        );
        for preset in HotkeyPreset::all() {
            assert_eq!(action_for(preset.menu_id()), TrayAction::SetHotkey(preset));
        }
    }

    #[test]
    fn every_menu_id_dispatches_and_unknown_is_ignored() {
        // 规格里的每个 id 都必须有动作，否则会出现「菜单看得见、点了没反应」。
        fn walk(entries: &[TrayEntry], seen: &mut Vec<&'static str>) {
            for entry in entries {
                match entry {
                    // 禁用项（「当前：…」）是只读展示，不需要动作。
                    TrayEntry::Item(item) if item.enabled => seen.push(item.id),
                    TrayEntry::Item(_) => {}
                    TrayEntry::Submenu { items, .. } => walk(items, seen),
                    TrayEntry::Separator => {}
                }
            }
        }
        let mut ids = Vec::new();
        walk(&menu_spec("CmdOrCtrl+Shift+X"), &mut ids);
        for id in ids {
            assert_ne!(
                action_for(id),
                TrayAction::Unknown,
                "菜单项 {id} 没有分发动作"
            );
        }
        assert_eq!(action_for("not_a_menu_id"), TrayAction::Unknown);
        assert_eq!(action_for(""), TrayAction::Unknown);
    }

    #[test]
    fn settings_target_is_the_extensions_section() {
        let url = settings_url("http://localhost:18790/control/");
        assert_eq!(url, "http://localhost:18790/control/settings/extensions");
    }

    #[test]
    fn quit_removes_instance_pointer_before_exiting() {
        let steps = std::cell::RefCell::new(Vec::new());
        quit_with(
            || steps.borrow_mut().push("remove-instance-pointer"),
            || steps.borrow_mut().push("exit"),
        );
        assert_eq!(
            steps.into_inner(),
            vec!["remove-instance-pointer", "exit"],
            "先删指针再退出；顺序反了会留下指向死进程的残片"
        );
    }

    #[test]
    fn hotkey_switch_failure_keeps_previous_and_surfaces_reason() {
        let failed = hotkey_switch_outcome(
            "CmdOrCtrl+Alt+X",
            Some("CmdOrCtrl+Shift+X"),
            Err("HotKey already registered".into()),
        );
        assert_eq!(
            failed,
            HotkeySwitchOutcome::Failed {
                requested: "CmdOrCtrl+Alt+X".into(),
                previous: Some("CmdOrCtrl+Shift+X".into()),
                error: "HotKey already registered".into(),
            }
        );
        // 没有任何旧组合时也不能假装成功
        let no_previous =
            hotkey_switch_outcome("CmdOrCtrl+Shift+9", None, Err("no handler".into()));
        assert!(matches!(
            no_previous,
            HotkeySwitchOutcome::Failed { previous: None, .. }
        ));
        assert_eq!(
            hotkey_switch_outcome("CmdOrCtrl+Shift+X", None, Ok("CmdOrCtrl+Shift+X".into())),
            HotkeySwitchOutcome::Applied("CmdOrCtrl+Shift+X".into())
        );
    }

    #[test]
    fn default_hotkey_constant_matches_the_preset_spec() {
        // 常量在 lib.rs，规格在 tray_menu；两边漂移会让「当前热键」与实际注册不一致。
        assert_eq!(
            crate::AGENT_LAYER_DEFAULT_HOTKEY,
            HotkeyPreset::Default.spec()
        );
    }

    /// 契约测试：Rust 只发事件，真正 RPC 在 `webui/public/agent-layer.js`。
    /// 这里钉住「暂停全部 → long_running.pause」「终止全部 → 先确认、取消则不做」。
    #[test]
    fn tray_events_match_the_frontend_contract() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../webui/public/agent-layer.js");
        let js = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("读取 {} 失败: {e}", path.display()));

        assert!(
            js.contains("if (action === 'pause-all') pauseAllFromTray();"),
            "托盘 pause-all 必须接到 pauseAllFromTray"
        );
        assert!(
            js.contains("if (action === 'stop-all') stopAllFromTray();"),
            "托盘 stop-all 必须接到 stopAllFromTray"
        );
        assert!(
            js.contains("Rpc.call('long_running.pause', { taskId: a.taskId })"),
            "暂停全部必须真的调 long_running.pause"
        );
        // 终止全部：先确认，取消（!ok）直接 return，之后才可能 abort
        let confirm_at = js.find("确定终止？").expect("终止全部必须带二次确认文案");
        let after_confirm = &js[confirm_at..];
        let cancel_at = after_confirm
            .find("if (!ok) return;")
            .expect("取消确认必须直接返回，什么都不做");
        let abort_at = after_confirm
            .find("Rpc.call('sessions.abort'")
            .expect("确认之后必须调 sessions.abort");
        assert!(
            cancel_at < abort_at,
            "取消分支必须在 abort 之前返回（先确认、取消即无操作）"
        );
        // 失败时逐项保留：单条失败要把原因和「卡片保留」一起告诉用户，不静默吞掉
        assert!(
            js.contains("· 卡片保留"),
            "终止失败必须保留卡片并保留失败原因"
        );
        assert!(js.contains("暂停失败："), "暂停失败必须保留原因，不得静默");
    }
}
