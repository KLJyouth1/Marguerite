//! Marguerite GUI 壳 — 入口

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod recovery;

fn main() {
    let result = marguerite_core::persistence::upgrade_guard::startup_preflight();
    match recovery::startup_action(&result) {
        recovery::StartupAction::Normal => {
            let report = result.expect("正常分支必须持有预检报告");
            if let Some(repair) = report.repair.as_ref().filter(|repair| repair.verified) {
                if let Some(step) = repair.succeeded_step {
                    eprintln!(
                        "UPGRADE_GUARD_REPAIRED step={step} rows={} verified={}",
                        repair.rows_after, repair.verified
                    );
                }
            }
            eprintln!(
                "[upgrade-guard] GUI_NORMAL_START files={} backup={}",
                report.file_count,
                report.backup_dir.display()
            );
            marguerite_gui_lib::run()
        }
        recovery::StartupAction::Recovery => {
            let error = result.expect_err("恢复分支必须持有预检错误");
            if let Err(show_error) = recovery::show(error) {
                eprintln!("[upgrade-guard] 恢复窗启动失败: {show_error}");
            }
        }
    }
}
