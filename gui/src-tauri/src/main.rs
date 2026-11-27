//! Marguerite GUI 壳 — 入口

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // Safe Mode（S10）：必须早于任何 Config 读取与 Tauri 初始化。
    // 三个目录（config/data/sidecar-log）一起换成一次性目录，不读写用户数据。
    if marguerite_core::persistence::safe_mode::requested(&args) {
        // 恢复页点「安全模式」是「先起新进程、旧进程 800ms 后退出」，
        // 这里稍等，避免抢 18790 端口。
        std::thread::sleep(std::time::Duration::from_millis(1500));
        match marguerite_core::persistence::safe_mode::activate() {
            Ok(paths) => eprintln!(
                "[safe-mode] GUI 已启用隔离环境（不读写用户数据）: {}",
                paths.root.display()
            ),
            Err(error) => {
                eprintln!("[safe-mode] 启用失败，已中止：{error:#}");
                std::process::exit(2);
            }
        }
    }
    marguerite_gui_lib::run();
}
