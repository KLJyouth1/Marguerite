//! 冷启动预检分段计时（只读诊断，不属于交付代码路径）。
//!
//! 运行：
//!   MARGUERITE_CONFIG_DIR=<临时配置副本> \
//!   MARGUERITE_UPGRADE_BACKUP_ROOT=<临时备份根> \
//!   cargo run --release --example preflight_bench -p marguerite-core
//!
//! 输出每个 PreflightStage 的进入时刻与阶段耗时，最后打印总耗时与文件数。
//! 只读取真实数据目录；备份写到 MARGUERITE_UPGRADE_BACKUP_ROOT 指向的临时目录。

use std::time::Instant;

use marguerite_core::persistence::upgrade_guard::{
    startup_preflight_with_progress, PreflightProgress,
};

fn main() {
    let started = Instant::now();
    let retry = std::env::var("PREFLIGHT_BENCH_RETRY").ok().as_deref() == Some("1");
    let mut attempts: u32 = 0;

    loop {
        attempts += 1;
        let mut last_at = started;
        let mut last_stage = String::new();
        let mut frames = 0usize;

        let mut callback = |progress: PreflightProgress| {
            frames += 1;
            let now = Instant::now();
            let stage = format!("{:?}", progress.stage);
            if stage != last_stage {
                eprintln!(
                    "attempt={attempts} stage={stage:<16} enter_ms={:<6} delta_ms={:<6} files={}/{} bytes={}/{}",
                    now.duration_since(started).as_millis(),
                    now.duration_since(last_at).as_millis(),
                    progress.completed_files,
                    progress.total_files,
                    progress.completed_bytes,
                    progress.total_bytes
                );
                last_stage = stage;
                last_at = now;
            }
            let _ = frames;
        };

        match startup_preflight_with_progress(&mut callback) {
            Ok(report) => {
                let total = started.elapsed().as_millis();
                eprintln!(
                    "PREFLIGHT_OK total_ms={total} attempts={attempts} files={} pruned={} backup_dir={}",
                    report.file_count,
                    report
                        .pruned
                        .as_ref()
                        .map(|p| p.removed_backups + p.removed_orphans)
                        .unwrap_or(0),
                    report.backup_dir.display()
                );
                println!("{total}");
                return;
            }
            Err(error) if retry && error.is_contended() && attempts <= 15 => {
                eprintln!(
                    "PREFLIGHT_CONTENDED attempt={attempts}/15 elapsed_ms={} error={error}；按 GUI 同款策略等待 2s 重试",
                    started.elapsed().as_millis()
                );
                std::thread::sleep(std::time::Duration::from_secs(2));
            }
            Err(error) => {
                eprintln!(
                    "PREFLIGHT_FAIL total_ms={} attempts={attempts} error={error}",
                    started.elapsed().as_millis()
                );
                std::process::exit(1);
            }
        }
    }
}
