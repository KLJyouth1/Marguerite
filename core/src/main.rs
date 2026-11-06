//! Marguerite CLI Workbench - 入口
//!
//! 创建 Program 实例并运行主循环，无参数时启动 TUI 模式。

use anyhow::Result;

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();

    // 纯元信息命令复用 Program 内既有打印与早退路径，不得触发预检写链。
    let cli_args = marguerite_core::cli::parse_args();
    if cli_args.version || cli_args.help || cli_args.subcommand_help {
        let mut program = marguerite_core::cli::Program::new();
        return program.run();
    }

    // Safe Mode（S10）：必须在**任何 Config 读取之前**注入隔离目录 ——
    // 一旦 `Config::load()` 先跑过，用户的 config.yaml 就已经被读进来了。
    // 三个目录（config/data/sidecar-log）必须一起换，只换其一仍会漏读用户数据。
    let safe_mode = marguerite_core::persistence::safe_mode::requested(&args);
    if safe_mode {
        match marguerite_core::persistence::safe_mode::activate() {
            Ok(paths) => {
                eprintln!(
                    "[safe-mode] 已启用隔离环境（不读写用户数据）: {}",
                    paths.root.display()
                );
            }
            Err(e) => {
                // 无法隔离 → 绝不降级为普通启动：那会让用户以为数据被保护了。
                eprintln!("[safe-mode] 启用失败，已中止：{e:#}");
                std::process::exit(2);
            }
        }
    }

    // 升级第一道防护：任何 Config 读取、迁移、seed 或 save 之前，先备份并验证。
    // 失败时绝不进入正常启动；这样损坏原件不会被后续默认初始化路径覆写。
    if !safe_mode {
        match marguerite_core::persistence::upgrade_guard::startup_preflight() {
            Ok(report) => {
                if let Some(repair) = report.repair.filter(|repair| repair.verified) {
                    if let Some(step) = repair.succeeded_step {
                        eprintln!(
                            "UPGRADE_GUARD_REPAIRED step={step} rows={} verified={}",
                            repair.rows_after, repair.verified
                        );
                    }
                }
            }
            Err(error) => {
                eprintln!(
                    "[{}] {error}；已拒绝正常启动，migrate/seed/save 均未执行",
                    marguerite_core::persistence::upgrade_guard::READ_ONLY
                );
                std::process::exit(2);
            }
        }
    }

    if args.len() == 1 {
        // 无参数，启动 TUI 模式（加载真实配置）
        //
        // 「用户选了哪个模型」由 `models.json` 的 active 档案决定（`model use` / 控制台
        // `llmProfile.activate` 写的就是它），而执行侧只认 `config.model.*`。不叠加则
        // 会出现「切换了模型、TUI 里回答仍来自旧 provider」——在**会话入口**叠加一次，
        // 让三端（CLI / TUI / 网关）看到同一个生效模型。
        let config = marguerite_core::model::selector::apply_effective_model(
            &marguerite_core::persistence::config::Config::load().unwrap_or_default(),
        );
        // 按配置初始化嵌入后端（默认 local；backend=model 加载真实模型，失败回退）
        marguerite_core::memory::EmbeddingProvider::configure(&config);
        if std::env::var("MARGUERITE_LEGACY_UI").is_ok() {
            let mut app = marguerite_core::tui::App::with_config(config);
            app.run()
        } else {
            let mut app = marguerite_core::tui::WorkbenchApp::from_config(&config)?;
            app.run()
        }
    } else {
        let mut program = marguerite_core::cli::Program::new();
        program.run()
    }
}
