//! 多指针可视化：每个 agent 一个自绘胶囊 + 屏幕边框状态闪烁 + 全局热键。
//!
//! 已实测的四个关键事实（前三个都曾伪装成"画不出来"）：
//!   1. 引擎正常启动约 40s（`--safe` 隔离环境仅 0.1s）——自动化测试必须用 `--safe`；
//!   2. 小窗必须**分发消息**，否则收不到 `WM_PAINT`，窗口 `vis=True` 但屏幕空白；
//!   3. 新增 CLI 旗标必须同时登记到 `cli/argv.rs` 的白名单，否则 handler 收不到；
//!   4. 自绘窗口在该消息泵下可正常出画（胶囊与边框都用同一个类）。
//!
//! 交互：
//!   - 点击某个气泡 → 停该 worker，并用它的颜色闪一下屏幕边；
//!   - 长按 600ms / `Ctrl+Shift+X` → 全停：闪白边后退出；
//!   - `Esc` → 立即退出；
//!   - 置顶、不抢焦点；气泡不点击穿透（要接收点击），边框穿透（不挡操作）。

use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bubble {
    pub id: u8,
    pub label: String,
    pub rgb: (u8, u8, u8),
    pub x: i32,
    pub y: i32,
}

pub type SharedBubbles = Arc<Mutex<Vec<Bubble>>>;

pub fn parse_hex(hex: &str) -> (u8, u8, u8) {
    let h = hex.trim().trim_start_matches('#');
    if h.len() == 6 {
        if let Ok(v) = u32::from_str_radix(h, 16) {
            return (
                ((v >> 16) & 255) as u8,
                ((v >> 8) & 255) as u8,
                (v & 255) as u8,
            );
        }
    }
    (200, 200, 200)
}

pub fn label_rect(x: i32, y: i32, text_px: i32) -> (i32, i32, i32, i32) {
    let w = (text_px + 14).clamp(48, 240);
    (x + 14, y - 26, w, 20)
}

/// 呼吸曲线：`active` 时在 [0.55, 1.0] 间起伏（周期约 1.6s），静止时定在 0.55。
/// 抽成纯函数是为了能确定性验证——截图无法证明“在动”。
pub fn breath(seconds: f32, active: bool) -> f32 {
    if !active {
        return 0.55;
    }
    let phase = (seconds * 3.9).sin() * 0.5 + 0.5;
    0.55 + 0.45 * phase
}

pub fn scale_rgb(rgb: (u8, u8, u8), k: f32) -> (u8, u8, u8) {
    let f = |v: u8| ((v as f32 * k).clamp(0.0, 255.0)).round() as u8;
    (f(rgb.0), f(rgb.1), f(rgb.2))
}

/// 边框闪烁的单半个周期（毫秒）。180ms ≈ 2.8Hz，低于 3Hz 的光敏阈值上限。
pub const FLASH_HALF_MS: u128 = 180;

/// 给定经过毫秒数与周期数，返回此刻边框是否该亮。
pub fn flash_on(elapsed_ms: u128, cycles: u32) -> Option<bool> {
    let step = elapsed_ms / FLASH_HALF_MS;
    if step >= cycles as u128 * 2 {
        None
    } else {
        Some(step.is_multiple_of(2))
    }
}

#[cfg(windows)]
mod imp {
    use super::SharedBubbles;
    use std::collections::{HashMap, HashSet};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;
    use std::time::{Duration, Instant};
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, CreatePen, CreateRoundRectRgn, CreateSolidBrush, DeleteObject, DrawTextW,
        Ellipse, EndPaint, FillRect, GetStockObject, InvalidateRect, RoundRect, SelectObject,
        SetBkMode, SetTextColor, SetWindowRgn, DEFAULT_GUI_FONT, DT_LEFT, DT_SINGLELINE,
        DT_VCENTER, DT_WORDBREAK, HBRUSH, HGDIOBJ, NULL_BRUSH, PAINTSTRUCT, PS_SOLID, TRANSPARENT,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, MOD_CONTROL, MOD_SHIFT, VK_ESCAPE,
        VK_LBUTTON,
    };
    use windows::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect,
        GetCursorPos, GetSystemMetrics, GetWindowLongPtrW, GetWindowRect, IsWindowVisible,
        LoadIconW, PeekMessageW, RegisterClassW, SetWindowLongPtrW, SetWindowPos, ShowWindow,
        TranslateMessage, GWLP_USERDATA, HWND_TOPMOST, IDI_APPLICATION, MSG, PM_REMOVE,
        SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE,
        SW_SHOWNOACTIVATE, WM_APP, WM_HOTKEY, WM_NCDESTROY, WM_PAINT, WNDCLASSW, WS_EX_NOACTIVATE,
        WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
    };

    const WIN_W: i32 = 168;
    const WIN_H: i32 = 24;
    /// 悬停展开后的高度（标题 + 4 行详情）
    const WIN_H_EXPANDED: i32 = 104;
    const EDGE_PX: i32 = 6;
    const LONG_PRESS: Duration = Duration::from_millis(600);
    const HOTKEY_ID: i32 = 0x4D47; // 'MG'
    const FLASH_CYCLES: u32 = 3;
    /// 最短显示时长（秒）：传入更短也至少跑这么久。
    const MIN_OVERLAY_SECONDS: f32 = 0.2;
    /// 全停后停留这么久（毫秒）让边框闪完再退出。
    const EXIT_AFTER_STOP_FLASH_MS: u64 = 1200;
    /// 气泡在该窗口（毫秒）内有移动即视为活跃（呼吸动画）。
    const BUBBLE_ACTIVE_WINDOW_MS: u64 = 350;
    /// 悬停持续这么久（毫秒）后展开成详情卡片。
    const HOVER_EXPAND_DELAY_MS: u64 = 400;
    /// 找不到 worker 颜色时的兜底闪烁色：白色。
    const FALLBACK_FLASH_RGB: (u8, u8, u8) = (255, 255, 255);
    /// 消息泵/帧节奏（毫秒），约 60fps。
    const FRAME_PUMP_INTERVAL_MS: u64 = 16;

    /// 每个窗口一份样式：胶囊用 rgb+text+active，边框用 rgb+solid。
    struct Style {
        rgb: (u8, u8, u8),
        text: Vec<u16>,
        detail: Vec<u16>,
        active: bool,
        solid: bool,
        expanded: bool,
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn colorref(rgb: (u8, u8, u8)) -> COLORREF {
        COLORREF((rgb.2 as u32) << 16 | (rgb.1 as u32) << 8 | rgb.0 as u32)
    }

    fn pressed(vk: windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY) -> bool {
        unsafe { (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0 }
    }

    unsafe fn paint(hwnd: HWND) {
        let mut ps = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut ps);
        let mut rc = RECT::default();
        if let Err(err) = GetClientRect(hwnd, &mut rc) {
            tracing::debug!(error = %err, "overlay GetClientRect failed");
        }

        let bg = CreateSolidBrush(COLORREF(0x0013_1110));
        FillRect(hdc, &rc, bg);
        if !DeleteObject(HGDIOBJ(bg.0)).as_bool() {
            tracing::debug!("overlay DeleteObject failed");
        }

        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Style;
        if !ptr.is_null() {
            let st = &*ptr;

            if st.solid {
                // 屏幕边框：整块填充，不画圆角/文字
                let brush = CreateSolidBrush(colorref(st.rgb));
                FillRect(hdc, &rc, brush);
                if !DeleteObject(HGDIOBJ(brush.0)).as_bool() {
                    tracing::debug!("overlay DeleteObject failed");
                }
                if !EndPaint(hwnd, &ps).as_bool() {
                    tracing::debug!("overlay EndPaint failed");
                }
                return;
            }

            let secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs_f32())
                .unwrap_or(0.0);
            let accent = colorref(super::scale_rgb(st.rgb, super::breath(secs, st.active)));

            let fill = CreateSolidBrush(COLORREF(0x0022_1E1B));
            let pen = CreatePen(PS_SOLID, 1, accent);
            let old_brush = SelectObject(hdc, HGDIOBJ(fill.0));
            let old_pen = SelectObject(hdc, HGDIOBJ(pen.0));
            if !RoundRect(hdc, 0, 0, rc.right, rc.bottom, 14, 14).as_bool() {
                tracing::debug!("overlay RoundRect failed");
            }
            SelectObject(hdc, old_brush);
            SelectObject(hdc, old_pen);
            if !DeleteObject(HGDIOBJ(fill.0)).as_bool() {
                tracing::debug!("overlay DeleteObject failed");
            }
            if !DeleteObject(HGDIOBJ(pen.0)).as_bool() {
                tracing::debug!("overlay DeleteObject failed");
            }

            // 状态点：运行=实心，静止=空心环
            let cy = rc.bottom / 2;
            if st.active {
                let dot = CreateSolidBrush(accent);
                let old_dot = SelectObject(hdc, HGDIOBJ(dot.0));
                if !Ellipse(hdc, 7, cy - 3, 13, cy + 3).as_bool() {
                    tracing::debug!("overlay Ellipse failed");
                }
                SelectObject(hdc, old_dot);
                if !DeleteObject(HGDIOBJ(dot.0)).as_bool() {
                    tracing::debug!("overlay DeleteObject failed");
                }
            } else {
                let ring = CreatePen(PS_SOLID, 1, accent);
                let hollow = GetStockObject(NULL_BRUSH);
                let old_p = SelectObject(hdc, HGDIOBJ(ring.0));
                let old_b = SelectObject(hdc, hollow);
                if !Ellipse(hdc, 7, cy - 3, 13, cy + 3).as_bool() {
                    tracing::debug!("overlay Ellipse failed");
                }
                SelectObject(hdc, old_p);
                SelectObject(hdc, old_b);
                if !DeleteObject(HGDIOBJ(ring.0)).as_bool() {
                    tracing::debug!("overlay DeleteObject failed");
                }
            }

            SetBkMode(hdc, TRANSPARENT);
            SetTextColor(hdc, COLORREF(0x00EE_EDEC));
            let font = GetStockObject(DEFAULT_GUI_FONT);
            let old_font = SelectObject(hdc, font);
            if st.expanded {
                let mut head = RECT {
                    left: 19,
                    top: 6,
                    right: rc.right - 8,
                    bottom: 26,
                };
                let mut title = st.text.clone();
                DrawTextW(hdc, &mut title, &mut head, DT_LEFT | DT_SINGLELINE);
                let mut body = RECT {
                    left: 14,
                    top: 30,
                    right: rc.right - 10,
                    bottom: rc.bottom - 8,
                };
                let mut detail = st.detail.clone();
                DrawTextW(hdc, &mut detail, &mut body, DT_LEFT | DT_WORDBREAK);
            } else {
                let mut tr = RECT {
                    left: 19,
                    top: 0,
                    right: rc.right - 6,
                    bottom: rc.bottom,
                };
                let mut text = st.text.clone();
                DrawTextW(
                    hdc,
                    &mut text,
                    &mut tr,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                );
            }
            SelectObject(hdc, old_font);
        }
        if !EndPaint(hwnd, &ps).as_bool() {
            tracing::debug!("overlay EndPaint failed");
        }
    }

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if msg == WM_PAINT {
            paint(hwnd);
            return LRESULT(0);
        }
        if msg == WM_NCDESTROY {
            let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Style;
            if !p.is_null() {
                drop(Box::from_raw(p));
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            }
        }
        DefWindowProcW(hwnd, msg, wp, lp)
    }

    fn ensure_class() -> Vec<u16> {
        static REGISTERED: AtomicBool = AtomicBool::new(false);
        let name: Vec<u16> = "MargueriteBubble\0".encode_utf16().collect();
        if !REGISTERED.swap(true, Ordering::SeqCst) {
            unsafe {
                let wc = WNDCLASSW {
                    style: Default::default(),
                    lpfnWndProc: Some(wndproc),
                    cbClsExtra: 0,
                    cbWndExtra: 0,
                    hInstance: Default::default(),
                    hIcon: Default::default(),
                    hCursor: Default::default(),
                    hbrBackground: HBRUSH(std::ptr::null_mut()),
                    lpszMenuName: PCWSTR::null(),
                    lpszClassName: PCWSTR(name.as_ptr()),
                };
                RegisterClassW(&wc);
            }
        }
        name
    }

    /// 四条 6px 边框：置顶、点击穿透（不挡用户操作），初始隐藏。
    unsafe fn create_edges(class: &[u16]) -> Vec<HWND> {
        let w = GetSystemMetrics(SM_CXSCREEN);
        let h = GetSystemMetrics(SM_CYSCREEN);
        let rects = [
            (0, 0, w, EDGE_PX),
            (0, h - EDGE_PX, w, EDGE_PX),
            (0, 0, EDGE_PX, h),
            (w - EDGE_PX, 0, EDGE_PX, h),
        ];
        let mut out = Vec::new();
        for (x, y, cw, ch) in rects {
            let style = Box::into_raw(Box::new(Style {
                rgb: (255, 255, 255),
                text: Vec::new(),
                detail: Vec::new(),
                active: false,
                solid: true,
                expanded: false,
            }));
            let title = wide(" ");
            match CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
                PCWSTR(class.as_ptr()),
                PCWSTR(title.as_ptr()),
                WS_POPUP,
                x,
                y,
                cw,
                ch,
                None,
                None,
                None,
                None,
            ) {
                Ok(hwnd) if !hwnd.is_invalid() => {
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, style as isize);
                    let was_visible = ShowWindow(hwnd, SW_HIDE).as_bool();
                    tracing::debug!(was_visible, "overlay ShowWindow");
                    out.push(hwnd);
                }
                _ => {
                    drop(Box::from_raw(style));
                }
            }
        }
        out
    }

    unsafe fn set_edge(edge: HWND, rgb: (u8, u8, u8), visible: bool) {
        let ptr = GetWindowLongPtrW(edge, GWLP_USERDATA) as *mut Style;
        if !ptr.is_null() {
            (*ptr).rgb = rgb;
        }
        if !InvalidateRect(Some(edge), None, true).as_bool() {
            tracing::debug!("overlay InvalidateRect failed");
        }
        let was_visible =
            ShowWindow(edge, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE }).as_bool();
        tracing::debug!(was_visible, "overlay ShowWindow");
    }

    pub fn run(
        shared: SharedBubbles,
        seconds: f32,
        stop: Option<Arc<AtomicBool>>,
    ) -> Result<(), String> {
        let class = ensure_class();
        unsafe {
            let mut windows: HashMap<u8, HWND> = HashMap::new();
            let mut stopped: HashSet<u8> = HashSet::new();
            let mut press_start: Option<Instant> = None;
            let mut was_down = false;
            let mut last_pos: HashMap<u8, (i32, i32)> = HashMap::new();
            let mut last_moved: HashMap<u8, Instant> = HashMap::new();
            let mut tick: u32 = 0;
            let mut hover_since: HashMap<u8, Instant> = HashMap::new();
            let edges = create_edges(&class);
            // 托盘图标：以第一条边框窗口为宿主，活到本次 overlay 结束
            let mut tray: Option<NOTIFYICONDATAW> = None;
            if let Some(owner) = edges.first().copied() {
                let mut nid = NOTIFYICONDATAW {
                    cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: owner,
                    uID: 1,
                    uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
                    uCallbackMessage: WM_APP + 1,
                    hIcon: LoadIconW(None, IDI_APPLICATION).unwrap_or_default(),
                    ..Default::default()
                };
                let tip = wide("Marguerite 智能体：点气泡终止，Ctrl+Shift+X 全停");
                for (index, unit) in tip.iter().take(127).enumerate() {
                    nid.szTip[index] = *unit;
                }
                let ok = Shell_NotifyIconW(NIM_ADD, &nid).as_bool();
                eprintln!(
                    "[overlay] 托盘图标{}（Shell_NotifyIconW={ok}）",
                    if ok { "已注册" } else { "注册失败" }
                );
                if ok {
                    tray = Some(nid);
                }
            }
            let mut flash: Option<(Instant, (u8, u8, u8))> = None;
            let mut exit_after: Option<Instant> = None;
            let hotkey_ok =
                RegisterHotKey(None, HOTKEY_ID, MOD_CONTROL | MOD_SHIFT, 'X' as u32).is_ok();
            if hotkey_ok {
                eprintln!("[overlay] 全局热键已注册：Ctrl+Shift+X = 全停");
            } else {
                eprintln!("[overlay] 警告：Ctrl+Shift+X 注册失败（可能被占用），仍可用长按/Esc");
            }

            let start = Instant::now();
            let deadline = Duration::from_secs_f32(seconds.max(MIN_OVERLAY_SECONDS));

            loop {
                if start.elapsed() >= deadline {
                    break;
                }
                if let Some(t) = exit_after {
                    if Instant::now() >= t {
                        break;
                    }
                }
                if let Some(flag) = &stop {
                    if flag.load(Ordering::Relaxed) {
                        break;
                    }
                }
                if pressed(VK_ESCAPE) {
                    eprintln!("[overlay] Esc → 退出");
                    break;
                }

                // 先抽消息（热键与绘制都在这里进来）
                let mut msg = MSG::default();
                let mut pumped = 0;
                while pumped < 64 && PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_HOTKEY && msg.wParam.0 as i32 == HOTKEY_ID {
                        eprintln!("[overlay] 热键 Ctrl+Shift+X → 全停");
                        flash = Some((Instant::now(), (255, 255, 255)));
                        exit_after =
                            Some(Instant::now() + Duration::from_millis(EXIT_AFTER_STOP_FLASH_MS));
                    }
                    let translated = TranslateMessage(&msg).as_bool();
                    tracing::debug!(translated, "overlay TranslateMessage");
                    DispatchMessageW(&msg);
                    pumped += 1;
                }
                if exit_after.is_some() && windows.is_empty() {
                    // 已全停：只留边框闪完
                }

                let snapshot = shared.lock().map(|g| g.clone()).unwrap_or_default();
                // 光标只算一次：悬停展开与点击命中共用
                let mut pt = POINT::default();
                if let Err(err) = GetCursorPos(&mut pt) {
                    tracing::debug!(error = %err, "overlay GetCursorPos failed");
                }
                let mut hit: Option<u8> = None;
                for (id, hwnd) in windows.iter() {
                    if !IsWindowVisible(*hwnd).as_bool() {
                        continue;
                    }
                    let mut r = RECT::default();
                    if GetWindowRect(*hwnd, &mut r).is_ok()
                        && pt.x >= r.left
                        && pt.x <= r.right
                        && pt.y >= r.top
                        && pt.y <= r.bottom
                    {
                        hit = Some(*id);
                        break;
                    }
                }
                for b in &snapshot {
                    if stopped.contains(&b.id) {
                        continue;
                    }
                    let text = format!("{} · {}", b.id, b.label);
                    let moved = last_pos
                        .get(&b.id)
                        .map(|&p| p != (b.x, b.y))
                        .unwrap_or(true);
                    if moved {
                        last_pos.insert(b.id, (b.x, b.y));
                        last_moved.insert(b.id, Instant::now());
                    }
                    let active = last_moved
                        .get(&b.id)
                        .map(|t| t.elapsed() < Duration::from_millis(BUBBLE_ACTIVE_WINDOW_MS))
                        .unwrap_or(true);
                    // 悬停 400ms 后展开成详情卡片；离开立即收回
                    let expand = if hit == Some(b.id) {
                        hover_since.entry(b.id).or_insert_with(Instant::now);
                        hover_since
                            .get(&b.id)
                            .map(|t| t.elapsed() > Duration::from_millis(HOVER_EXPAND_DELAY_MS))
                            .unwrap_or(false)
                    } else {
                        hover_since.remove(&b.id);
                        false
                    };
                    let detail = format!(
                        "owner: {}\nid: {}\npos: ({}, {})\n{}",
                        b.label,
                        b.id,
                        b.x,
                        b.y,
                        if active { "运行中" } else { "静止" }
                    );
                    match windows.get(&b.id) {
                        None => {
                            let style = Box::into_raw(Box::new(Style {
                                rgb: b.rgb,
                                text: wide(&text),
                                detail: wide(&detail),
                                active,
                                solid: false,
                                expanded: false,
                            }));
                            let title = wide(&text);
                            let hwnd = CreateWindowExW(
                                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                                PCWSTR(class.as_ptr()),
                                PCWSTR(title.as_ptr()),
                                WS_POPUP,
                                b.x,
                                b.y,
                                WIN_W,
                                WIN_H,
                                None,
                                None,
                                None,
                                None,
                            )
                            .map_err(|e| format!("创建气泡失败：{e}"))?;
                            if hwnd.is_invalid() {
                                return Err("创建气泡返回无效 HWND".into());
                            }
                            SetWindowLongPtrW(hwnd, GWLP_USERDATA, style as isize);
                            let rgn = CreateRoundRectRgn(0, 0, WIN_W + 1, WIN_H + 1, 14, 14);
                            if !rgn.is_invalid() && SetWindowRgn(hwnd, Some(rgn), true) == 0 {
                                tracing::debug!("overlay SetWindowRgn failed");
                            }
                            let was_visible = ShowWindow(hwnd, SW_SHOWNOACTIVATE).as_bool();
                            tracing::debug!(was_visible, "overlay ShowWindow");
                            if !IsWindowVisible(hwnd).as_bool() {
                                return Err("气泡窗口不可见".into());
                            }
                            windows.insert(b.id, hwnd);
                        }
                        Some(&hwnd) => {
                            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Style;
                            if !ptr.is_null() {
                                let st = &mut *ptr;
                                let next = wide(&text);
                                let mut dirty = false;
                                if st.text != next {
                                    st.text = next;
                                    dirty = true;
                                }
                                if st.rgb != b.rgb || st.active != active {
                                    st.rgb = b.rgb;
                                    st.active = active;
                                    dirty = true;
                                }
                                let next_detail = wide(&detail);
                                if st.detail != next_detail {
                                    st.detail = next_detail;
                                    dirty = true;
                                }
                                if st.expanded != expand {
                                    st.expanded = expand;
                                    dirty = true;
                                    let h = if expand { WIN_H_EXPANDED } else { WIN_H };
                                    if let Err(err) = SetWindowPos(
                                        hwnd,
                                        Some(HWND_TOPMOST),
                                        b.x,
                                        b.y,
                                        WIN_W,
                                        h,
                                        SWP_NOACTIVATE,
                                    ) {
                                        tracing::debug!(error = %err, "overlay SetWindowPos failed");
                                    }
                                    let rgn = CreateRoundRectRgn(0, 0, WIN_W + 1, h + 1, 14, 14);
                                    if !rgn.is_invalid() && SetWindowRgn(hwnd, Some(rgn), true) == 0
                                    {
                                        tracing::debug!("overlay SetWindowRgn failed");
                                    }
                                }
                                if dirty && !InvalidateRect(Some(hwnd), None, true).as_bool() {
                                    tracing::debug!("overlay InvalidateRect failed");
                                }
                            }
                            if let Err(err) = SetWindowPos(
                                hwnd,
                                Some(HWND_TOPMOST),
                                b.x,
                                b.y,
                                WIN_W,
                                WIN_H,
                                SWP_NOACTIVATE | SWP_NOSIZE | SWP_SHOWWINDOW,
                            ) {
                                tracing::debug!(error = %err, "overlay SetWindowPos failed");
                            }
                        }
                    }
                }

                // 每 ~50ms 重绘一次，让运行中的气泡边框呼吸
                tick = tick.wrapping_add(1);
                if tick.is_multiple_of(3) {
                    for hwnd in windows.values() {
                        if !InvalidateRect(Some(*hwnd), None, false).as_bool() {
                            tracing::debug!("overlay InvalidateRect failed");
                        }
                    }
                }

                // 屏幕边框闪烁：3 个周期，每半周期 180ms
                if let Some((t0, rgb)) = flash {
                    match super::flash_on(t0.elapsed().as_millis(), FLASH_CYCLES) {
                        Some(on) => {
                            for e in &edges {
                                set_edge(*e, rgb, on);
                            }
                        }
                        None => {
                            for e in &edges {
                                let was_visible = ShowWindow(*e, SW_HIDE).as_bool();
                                tracing::debug!(was_visible, "overlay ShowWindow");
                            }
                            flash = None;
                        }
                    }
                }

                // 点击/长按命中测试
                let mut pt = POINT::default();
                if let Err(err) = GetCursorPos(&mut pt) {
                    tracing::debug!(error = %err, "overlay GetCursorPos failed");
                }
                let lmb = pressed(VK_LBUTTON);
                let mut hit: Option<u8> = None;
                for (id, hwnd) in windows.iter() {
                    if !IsWindowVisible(*hwnd).as_bool() {
                        continue;
                    }
                    let mut r = RECT::default();
                    if GetWindowRect(*hwnd, &mut r).is_ok()
                        && pt.x >= r.left
                        && pt.x <= r.right
                        && pt.y >= r.top
                        && pt.y <= r.bottom
                    {
                        hit = Some(*id);
                        break;
                    }
                }
                if lmb && !was_down {
                    press_start = Some(Instant::now());
                }
                if !lmb && was_down {
                    if let (Some(id), Some(t0)) = (hit, press_start) {
                        if t0.elapsed() >= LONG_PRESS {
                            eprintln!("[overlay] 长按 → 全部停止");
                            flash = Some((Instant::now(), (255, 255, 255)));
                            exit_after = Some(
                                Instant::now() + Duration::from_millis(EXIT_AFTER_STOP_FLASH_MS),
                            );
                        } else {
                            let rgb = snapshot
                                .iter()
                                .find(|b| b.id == id)
                                .map(|b| b.rgb)
                                .unwrap_or(FALLBACK_FLASH_RGB);
                            if let Some(hwnd) = windows.remove(&id) {
                                if let Err(err) = DestroyWindow(hwnd) {
                                    tracing::debug!(error = %err, "overlay DestroyWindow failed");
                                }
                            }
                            stopped.insert(id);
                            eprintln!("[overlay] 点击 → 停止 worker={id}");
                            flash = Some((Instant::now(), rgb));
                            if stopped.len() >= snapshot.len().max(1) {
                                exit_after = Some(
                                    Instant::now()
                                        + Duration::from_millis(EXIT_AFTER_STOP_FLASH_MS),
                                );
                            }
                        }
                    }
                    press_start = None;
                }
                was_down = lmb;

                std::thread::sleep(Duration::from_millis(FRAME_PUMP_INTERVAL_MS));
            }

            if hotkey_ok {
                if let Err(err) = UnregisterHotKey(None, HOTKEY_ID) {
                    tracing::debug!(error = %err, "overlay UnregisterHotKey failed");
                }
            }
            if let Some(nid) = tray {
                if !Shell_NotifyIconW(NIM_DELETE, &nid).as_bool() {
                    tracing::debug!("overlay Shell_NotifyIconW failed");
                }
            }
            for (_id, hwnd) in windows {
                if let Err(err) = DestroyWindow(hwnd) {
                    tracing::debug!(error = %err, "overlay DestroyWindow failed");
                }
            }
            for e in edges {
                if let Err(err) = DestroyWindow(e) {
                    tracing::debug!(error = %err, "overlay DestroyWindow failed");
                }
            }
            Ok(())
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::SharedBubbles;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    pub fn run(_s: SharedBubbles, _sec: f32, _stop: Option<Arc<AtomicBool>>) -> Result<(), String> {
        Err("多智能体悬浮小窗仅支持 Windows".to_string())
    }
}

pub use imp::run;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_hex_handles_valid_and_garbage() {
        assert_eq!(parse_hex("#22d3ee"), (0x22, 0xd3, 0xee));
        assert_eq!(parse_hex("ffffff"), (255, 255, 255));
        assert_eq!(parse_hex("nope"), (200, 200, 200));
    }

    #[test]
    fn label_rect_keeps_minimum_width_and_sits_above_pointer() {
        let (x, y, w, h) = label_rect(100, 200, 10);
        assert_eq!(x, 114);
        assert_eq!(y, 174);
        assert!(w >= 48 && h == 20);
    }

    #[test]
    fn breath_varies_only_while_active() {
        let a = breath(0.0, true);
        let b = breath(0.41, true);
        assert!((a - b).abs() > 0.01, "运行时应当起伏：{a} vs {b}");
        assert!((0.55..=1.0).contains(&a), "亮度系数越界：{a}");
        assert_eq!(breath(0.0, false), breath(9.9, false), "静止时必须恒定");
        assert!((breath(0.0, false) - 0.55).abs() < 1e-6);
    }

    #[test]
    fn scale_rgb_dims_linearly() {
        assert_eq!(scale_rgb((200, 100, 50), 0.5), (100, 50, 25));
        assert_eq!(scale_rgb((200, 100, 50), 0.0), (0, 0, 0));
        assert_eq!(scale_rgb((200, 100, 50), 1.0), (200, 100, 50));
    }

    #[test]
    fn flash_alternates_then_stops() {
        assert_eq!(flash_on(0, 3), Some(true));
        assert_eq!(flash_on(FLASH_HALF_MS, 3), Some(false));
        assert_eq!(flash_on(FLASH_HALF_MS * 2, 3), Some(true));
        assert_eq!(flash_on(FLASH_HALF_MS * 6, 3), None, "3 个周期后必须结束");
        // 频率上限：半周期 180ms → 2.8Hz
        assert!(1000.0 / (FLASH_HALF_MS as f64 * 2.0) < 3.0);
    }
}
