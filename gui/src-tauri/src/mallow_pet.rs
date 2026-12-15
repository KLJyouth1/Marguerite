// mallow_pet.rs — Mallow 桌宠窗口的 Tauri 命令（已上桥，**未编译**）。
//
// 状态：已合入 lib.rs（`mod mallow_pet`、四命令已注册、托盘已联动），
// 不再是 staged；合入步骤文档（lib-rs-integration-snippet.txt 等）
// 已完成使命，见设计稿与 Mallow 升级提交 bc78600。
// **未编译、未在真实桌面跑过**仍属实。
// Windows 上须先 `cargo check` / `cargo test`（本文件含 `#[cfg(test)]`
// 单元测试），再谈接线；真机建窗后才能验证拖拽、置顶与透明。
// **未编译、未在真实桌面跑过**仍属实。
//
// 与既有 `pet-overlay` 的关系（2026-11-30 闭环审计 B-01 修正）：
// - Noah 2026-11-29 22:48 拍板：鲸鱼娘桌宠不留，pet-overlay 已移除，
//   Mallow 独占；“两扇窗共存、去留待定”是旧口径，已作废。
// - Mallow 桌宠是独立窗口：label=`mallow-pet`，168×208，URL 指向
//   /control/mallow-pet（网关只托管 /control/ 下的控制台），渲染 MallowPetView 里的 Mallow。
//
// 写法范例是 `pet_overlay_show`（batch-9 lib.rs）：
// - 建窗命令必须是 `async fn`：同步命令在 Windows 上建 WebView 会死锁
//   （WebView2 已知问题；本文件命令只建窗、不做同步阻塞操作）；
// - 窗口创建后由 Tauri 按 label 管理生命周期，无需本地持有句柄；
// - 失败返回 Err(String)，绝不谎报成功；不存在的窗口 hide/toggle 静默
//   幂等，不报错。
// - Mallow 是纯 SVG/CSS，没有 WebGL：不需要 pet-overlay 那套
//   reset_background / QA 故障注入命令。

use serde::Serialize;
use tauri::Manager;

use crate::gateway_port;

/// Mallow 桌宠窗口 label。**绝不与 `pet-overlay` 复用**（见文件头注释）。
pub const MALLOW_PET_LABEL: &str = "mallow-pet";

/// Mallow 桌宠窗口 URL。端口取自全壳生效网关端口 `gateway_port()`
/// （D-2 覆盖/附着解析，回退 `DEFAULT_PORT`），与 task_overlay_url /
/// conversation_float_url 同一事实源，不硬编码。
///
/// **必须带 `/control` 前缀**（2026-12-15 真机实测修正）：网关只在 `/control/` 下托管
/// `webui/dist`，裸路径 `/mallow-pet` 返回 **308 → `/control/`**，于是桌宠窗口渲染出来的
/// 是控制台首页（侧栏 / 顶栏 / 状态带挤在 168×208 里），而不是 Mallow 本体。
/// `/control/mallow-pet` 实测 200 + 渲染出 `MallowPetView`。
fn mallow_pet_url() -> String {
    format!("http://localhost:{}/control/mallow-pet", gateway_port())
}

const MALLOW_PET_W: f64 = 168.0;
const MALLOW_PET_H: f64 = 208.0;

/// 新增的 4 个命令名：build.rs 与 capabilities/default.json 必须逐条对齐。
/// 生产路径经 `generate_handler!` 宏间接引用，clippy 看不见该引用，需显式豁免。
#[allow(dead_code)]
pub const MALLOW_PET_COMMANDS: [&str; 4] = [
    "mallow_pet_show",
    "mallow_pet_hide",
    "mallow_pet_toggle",
    "mallow_pet_open_chat",
];

/// 创建 / 显示桌宠窗口（幂等：已存在则 show + 置前）。
///
/// 类型必须 `pub`：`#[tauri::command]` 展开的 `__cmd__*` 包装器位于 `generate_handler`
/// 调用处（lib.rs），私有类型会以 `type is private` 编译失败。
#[derive(Serialize)]
pub struct MallowPetOp {
    pub created: bool,
    /// 命令完成后的真实可见状态；`created` 只表示是否新建窗口。
    pub visible: bool,
    pub label: String,
}

/// 计算桌宠窗口缺省位置：屏幕右下角（有工作区则避开任务栏 + 24px 边距）。
/// 纯函数（可单测）：`workarea = (x, y, width, height)`；无显示器信息时回退 (640, 480)。
fn mallow_pet_default_position(
    workarea: Option<(f64, f64, f64, f64)>,
    w: f64,
    h: f64,
) -> (f64, f64) {
    match workarea {
        Some((x, y, ww, wh)) => (x + ww - w - 24.0, y + wh - h - 24.0),
        None => (640.0, 480.0),
    }
}

/// 创建 / 显示 Mallow 桌宠窗口。**必须是 async 命令**（见文件头：同步建窗死锁）。
#[tauri::command]
pub(crate) async fn mallow_pet_show(app: tauri::AppHandle) -> Result<MallowPetOp, String> {
    use tauri::WebviewWindowBuilder;

    if let Some(win) = app.get_webview_window(MALLOW_PET_LABEL) {
        win.show()
            .map_err(|e| format!("Mallow 桌宠显示失败: {e}"))?;
        win.set_always_on_top(true)
            .map_err(|e| format!("Mallow 桌宠置顶失败: {e}"))?;
        return Ok(MallowPetOp {
            created: false,
            visible: true,
            label: MALLOW_PET_LABEL.into(),
        });
    }

    let work = match app.primary_monitor() {
        Ok(Some(monitor)) => {
            let a = monitor.work_area();
            Some((
                a.position.x as f64,
                a.position.y as f64,
                a.size.width as f64,
                a.size.height as f64,
            ))
        }
        _ => None,
    };
    let (x, y) = mallow_pet_default_position(work, MALLOW_PET_W, MALLOW_PET_H);

    let target = mallow_pet_url();
    eprintln!("[mallow-pet] build external webview label={MALLOW_PET_LABEL} url={target}");
    let mut builder = WebviewWindowBuilder::new(
        &app,
        MALLOW_PET_LABEL,
        tauri::WebviewUrl::External(
            target
                .parse()
                .map_err(|e| format!("非法 Mallow 桌宠 URL: {e}"))?,
        ),
    );
    // CDP 开关：参数必须与其它窗口逐字节相同，否则 WebView2 以 0x8007139F 拒绝启动。
    if let Some(args) = crate::cdp_browser_args() {
        builder = builder.additional_browser_args(args);
    }
    let _win = builder
        .title("Mallow")
    .inner_size(MALLOW_PET_W, MALLOW_PET_H)
    .position(x, y)
    .decorations(false)
    .transparent(true)
    .always_on_top(true)
    .visible(true)
    .skip_taskbar(true)
    .resizable(false)
    .build()
    .map_err(|e| format!("Mallow 桌宠创建失败: {e}"))?;

    Ok(MallowPetOp {
        created: true,
        visible: true,
        label: MALLOW_PET_LABEL.into(),
    })
}

/// 隐藏 Mallow 桌宠窗口（存在则 hide，不存在静默跳过，保持幂等）。
#[tauri::command]
pub(crate) fn mallow_pet_hide(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(win) = app.get_webview_window(MALLOW_PET_LABEL) {
        win.hide()
            .map_err(|e| format!("Mallow 桌宠隐藏失败: {e}"))?;
    }
    Ok(())
}

/// 切换显示/隐藏（托盘右键菜单快捷入口）。
#[tauri::command]
pub(crate) async fn mallow_pet_toggle(app: tauri::AppHandle) -> Result<MallowPetOp, String> {
    match app.get_webview_window(MALLOW_PET_LABEL) {
        Some(win) => {
            let was_visible = win
                .is_visible()
                .map_err(|e| format!("读取 Mallow 桌宠可见性失败: {e}"))?;
            if was_visible {
                win.hide()
                    .map_err(|e| format!("Mallow 桌宠隐藏失败: {e}"))?;
            } else {
                win.show()
                    .map_err(|e| format!("Mallow 桌宠显示失败: {e}"))?;
                win.set_always_on_top(true)
                    .map_err(|e| format!("Mallow 桌宠置顶失败: {e}"))?;
            }
            Ok(MallowPetOp {
                created: false,
                visible: !was_visible,
                label: MALLOW_PET_LABEL.into(),
            })
        }
        None => mallow_pet_show(app).await,
    }
}

/// 桌宠里“打开聊天”：显示并聚焦主窗口（聊天页在主窗口内，桌宠窗口本身
/// 不承载聊天）。主窗口不存在时返回 Err，不谎报“已打开”。
#[tauri::command]
pub(crate) fn mallow_pet_open_chat(app: tauri::AppHandle) -> Result<(), String> {
    let main = app
        .get_webview_window("main")
        .ok_or_else(|| "主窗口不存在，无法打开聊天".to_string())?;
    main.show().map_err(|e| format!("主窗口显示失败: {e}"))?;
    main.set_focus()
        .map_err(|e| format!("主窗口聚焦失败: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_position_is_bottom_right_with_margin() {
        assert_eq!(
            mallow_pet_default_position(
                Some((0.0, 0.0, 1920.0, 1080.0)),
                MALLOW_PET_W,
                MALLOW_PET_H
            ),
            (1920.0 - 168.0 - 24.0, 1080.0 - 208.0 - 24.0)
        );
    }

    #[test]
    fn default_position_falls_back_without_monitor() {
        assert_eq!(
            mallow_pet_default_position(None, MALLOW_PET_W, MALLOW_PET_H),
            (640.0, 480.0)
        );
    }

    #[test]
    fn label_and_commands_do_not_collide_with_pet_overlay() {
        assert_ne!(MALLOW_PET_LABEL, "pet-overlay");
        for cmd in MALLOW_PET_COMMANDS {
            assert!(
                cmd.starts_with("mallow_pet_"),
                "{cmd} 必须以 mallow_pet_ 开头"
            );
            assert!(
                !cmd.starts_with("pet_overlay"),
                "{cmd} 不许复用 pet_overlay 命令名"
            );
        }
    }

    #[test]
    fn url_must_live_under_the_control_prefix() {
        // 网关只在 /control/ 下托管 webui/dist：裸 /mallow-pet 实测 308 → /control/，
        // 桌宠窗口会渲染出控制台首页而不是 Mallow 本体。
        let url = mallow_pet_url();
        assert!(
            url.ends_with("/control/mallow-pet"),
            "桌宠 URL 必须落在 /control/ 下，实得 {url}"
        );
        assert!(
            url.starts_with("http://localhost:"),
            "桌宠 URL 必须是本机回环，实得 {url}"
        );
    }
}
