//! 原生指针注入（Windows）。
//!
//! # 为什么存在（2026-11-15）
//!
//! 此前 `computer_use` / `system` 的鼠标动作是「拼一段 PowerShell + Add-Type
//! P/Invoke，再 `Start-Process` 执行」：功能对，但每次点击要拉起一个进程（几十到上百
//! 毫秒），且注入节奏无法稳定在帧级。鼠标集群要 N 个指针逐帧移动，走子进程完全不可行。
//!
//! 这里直接用 `windows` crate 的 Win32 绑定：`SetCursorPos` 移动、`SendInput` 点击、
//! `GetSystemMetrics` 取虚拟屏幕边界。零子进程、零脚本、零字符串拼接。
//!
//! # 边界（必须说清）
//!
//! Windows 只有**一个**硬件光标。多个逻辑指针的「同时可见」只能靠覆盖层绘制；
//! 本模块负责的是**真实注入**（谁在前台就移动那一个硬件光标），可视化由
//! `mouse_cluster` 的帧数据承担。

#[cfg(windows)]
mod imp {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP,
        MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEINPUT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, GetSystemMetrics, SetCursorPos, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
        SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    };

    /// 虚拟屏幕边界 `(x, y, w, h)`（多显示器时是并集，坐标可为负）。
    pub fn bounds() -> Result<(i32, i32, i32, i32), String> {
        let x = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
        let y = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
        let w = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) };
        let h = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) };
        if w <= 0 || h <= 0 {
            return Err(format!("虚拟屏幕尺寸异常：{w}x{h}"));
        }
        Ok((x, y, w, h))
    }

    /// 当前硬件光标位置。
    pub fn position() -> Result<(i32, i32), String> {
        let mut p = POINT::default();
        unsafe { GetCursorPos(&mut p) }.map_err(|e| format!("GetCursorPos 失败：{e}"))?;
        Ok((p.x, p.y))
    }

    /// 移动硬件光标。
    pub fn move_to(x: i32, y: i32) -> Result<(), String> {
        unsafe { SetCursorPos(x, y) }.map_err(|e| format!("SetCursorPos({x},{y}) 失败：{e}"))
    }

    fn send(
        flags: windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS,
    ) -> Result<(), String> {
        let inputs = [INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        }];
        let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
        if sent == 0 {
            return Err("SendInput 返回 0（输入被系统拒绝，可能处于安全桌面）".to_string());
        }
        Ok(())
    }

    /// 点击（左/右键），`count` 次。
    pub fn click(right: bool, count: u8) -> Result<(), String> {
        for _ in 0..count.max(1) {
            let (down, up) = if right {
                (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
            } else {
                (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
            };
            send(down)?;
            send(up)?;
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn bounds() -> Result<(i32, i32, i32, i32), String> {
        Err("原生指针注入仅支持 Windows".to_string())
    }
    pub fn position() -> Result<(i32, i32), String> {
        Err("原生指针注入仅支持 Windows".to_string())
    }
    pub fn move_to(_x: i32, _y: i32) -> Result<(), String> {
        Err("原生指针注入仅支持 Windows".to_string())
    }
    pub fn click(_right: bool, _count: u8) -> Result<(), String> {
        Err("原生指针注入仅支持 Windows".to_string())
    }
}

pub use imp::{bounds, click, move_to, position};

#[cfg(test)]
mod tests {
    use super::*;

    /// 非 Windows 上必须显式失败而不是静默成功——静默成功会让上层把「没动」当「动了」。
    #[test]
    fn unsupported_platform_reports_error() {
        if cfg!(windows) {
            return;
        }
        assert!(move_to(0, 0).is_err());
        assert!(click(false, 1).is_err());
    }
}
