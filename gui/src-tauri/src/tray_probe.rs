//! 托盘图标的**可定位**证据面。
//!
//! # 为什么需要
//!
//! 通知区图标对 UIA 不可见：枚举不到可访问名、没有 chevron 溢出入口、键盘焦点也进不去
//! （实测见 `artifacts/agent-layer/runtime-acceptance.md` §4）。于是「右键看一眼菜单」
//! 这件事只能靠人，单测只能证明规格与分发，证明不了用户看到的那个菜单。
//!
//! 本模块把托盘图标的**屏幕矩形**变成可读事实：`TrayIcon::rect()` 内部就是
//! `Shell_NotifyIconGetRect`（tray-icon crate 的 Windows 实现），拿到的坐标是屏幕坐标。
//! 有了它，自动化可以「点到那个图标」而不是在通知区里瞎点。
//!
//! 边界：这里只**定位**，不代替人判断菜单长什么样；rect 取不到时明确报错，
//! 不返回 `{x:0,y:0}` 这种看起来成功的零值。

use serde_json::{json, Value};

use crate::tray_menu::{menu_spec, TrayEntry};

/// 托盘图标 id（与 `build_tray` 里 `TrayIconBuilder::with_id` 同源）。
pub const TRAY_ID: &str = "main-tray";

/// 把 `tauri::Rect` 归一成屏幕坐标（像素）。
///
/// `Position` / `Size` 各有 Physical / Logical 两种形态，必须四种组合都覆盖：
/// 只处理 Physical 会在高 DPI + 逻辑尺寸的场景下 panic。
pub fn rect_fields(rect: tauri::Rect) -> (i64, i64, i64, i64) {
    use tauri::{Position, Size};
    let (x, y) = match rect.position {
        Position::Physical(p) => (p.x as i64, p.y as i64),
        Position::Logical(p) => (p.x.round() as i64, p.y.round() as i64),
    };
    let (w, h) = match rect.size {
        Size::Physical(s) => (s.width as i64, s.height as i64),
        Size::Logical(s) => (s.width.round() as i64, s.height.round() as i64),
    };
    (x, y, w, h)
}

/// 菜单条目文案（含子菜单内层），供「定位到图标之后核对菜单」使用。
pub fn menu_labels(entries: &[TrayEntry]) -> Vec<String> {
    let mut out = Vec::new();
    for entry in entries {
        match entry {
            TrayEntry::Separator => {}
            TrayEntry::Item(item) => out.push(item.label.clone()),
            TrayEntry::Submenu { label, items } => {
                out.push((*label).to_string());
                out.extend(menu_labels(items));
            }
        }
    }
    out
}

/// 一次定位的结论。`found=false` 时附带试过的路径，避免「没结果 = 没图标」被误读。
pub fn payload_for(rect: Result<Option<tauri::Rect>, String>, current_hotkey: &str) -> Value {
    let items = menu_labels(&menu_spec(current_hotkey));
    match rect {
        Ok(Some(rect)) => {
            let (x, y, w, h) = rect_fields(rect);
            json!({
                "ok": true,
                "found": true,
                "trayId": TRAY_ID,
                "rect": {"x": x, "y": y, "width": w, "height": h},
                // 右键落点用中心；图标被折叠进溢出面板时 rect 仍有效。
                "clickCenter": {"x": x + w / 2, "y": y + h / 2},
                "menuItems": items,
                "source": "Shell_NotifyIconGetRect",
            })
        }
        Ok(None) => json!({
            "ok": false,
            "found": false,
            "trayId": TRAY_ID,
            "rect": Value::Null,
            "menuItems": items,
            "error": "托盘图标已注册但取不到屏幕矩形（可能被折叠进溢出面板或在非 Windows 平台）",
        }),
        Err(e) => json!({
            "ok": false,
            "found": false,
            "trayId": TRAY_ID,
            "rect": Value::Null,
            "menuItems": items,
            "error": e,
        }),
    }
}

/// 读当前托盘状态。`rect()` 取不到时保留原因，不吞掉。
pub fn payload(app: &tauri::AppHandle) -> Value {
    let hotkey = crate::read_agent_layer_hotkey();
    let rect = match app.tray_by_id(TRAY_ID) {
        Some(tray) => tray.rect().map_err(|e| format!("tray.rect() 失败：{e}")),
        None => Err(format!("未找到 id 为 {TRAY_ID} 的托盘图标")),
    };
    payload_for(rect, &hotkey)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tray_menu::{menu_spec, TrayEntry};

    #[test]
    fn physical_rect_maps_to_screen_coordinates() {
        let rect = tauri::Rect {
            position: tauri::Position::Physical(tauri::PhysicalPosition::new(1520, 40)),
            size: tauri::Size::Physical(tauri::PhysicalSize::new(24, 24)),
        };
        assert_eq!(rect_fields(rect), (1520, 40, 24, 24));
    }

    #[test]
    fn logical_rect_is_rounded_not_truncated_to_zero() {
        let rect = tauri::Rect {
            position: tauri::Position::Logical(tauri::LogicalPosition::new(10.4, 20.6)),
            size: tauri::Size::Logical(tauri::LogicalSize::new(16.0, 16.0)),
        };
        assert_eq!(rect_fields(rect), (10, 21, 16, 16));
    }

    #[test]
    fn menu_labels_flatten_the_submenu_in_order() {
        let labels = menu_labels(&menu_spec("Ctrl+Shift+X"));
        assert!(labels.iter().any(|l| l == "可视化层热键"), "{labels:?}");
        assert!(labels.iter().any(|l| l.starts_with("当前：")), "{labels:?}");
        // 子菜单项必须在内层之后出现，便于人按顺序核对
        let hotkey_idx = labels.iter().position(|l| l == "可视化层热键").unwrap();
        let current_idx = labels.iter().position(|l| l.starts_with("当前：")).unwrap();
        assert!(hotkey_idx < current_idx);
    }

    #[test]
    fn missing_rect_is_reported_not_zeroed() {
        let v = payload_for(Ok(None), "Ctrl+Shift+X");
        assert_eq!(v["ok"], false);
        assert_eq!(v["found"], false);
        assert!(v["rect"].is_null(), "取不到就必须是 null，不能是 0,0");
        assert!(v["error"].as_str().unwrap().contains("取不到"));
    }

    #[test]
    fn rect_source_names_the_win32_api() {
        let rect = tauri::Rect {
            position: tauri::Position::Physical(tauri::PhysicalPosition::new(1, 2)),
            size: tauri::Size::Physical(tauri::PhysicalSize::new(3, 4)),
        };
        let v = payload_for(Ok(Some(rect)), "Ctrl+Shift+X");
        assert_eq!(v["source"], "Shell_NotifyIconGetRect");
        assert_eq!(v["clickCenter"]["x"], 2);
        assert_eq!(v["clickCenter"]["y"], 4);
        assert!(v["menuItems"].as_array().is_some_and(|a| !a.is_empty()));
    }

    #[test]
    fn separator_entries_do_not_leak_into_labels() {
        let entries = vec![
            TrayEntry::Item(crate::tray_menu::TrayItem {
                id: "a",
                label: "A".to_string(),
                enabled: true,
                shortcut: None,
            }),
            TrayEntry::Separator,
        ];
        assert_eq!(menu_labels(&entries), vec!["A".to_string()]);
    }
}
