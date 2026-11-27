use marguerite_core::persistence::upgrade_guard::{GuardError, PreflightReport};
use tauri::Manager;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupAction {
    Normal,
    Recovery,
}

pub fn startup_action(result: &Result<PreflightReport, GuardError>) -> StartupAction {
    if result.is_ok() {
        StartupAction::Normal
    } else {
        StartupAction::Recovery
    }
}

pub fn show_in_window(app: &tauri::AppHandle, error: GuardError) -> Result<(), String> {
    let script = recovery_script(&error);
    let recovery = error.recovery();
    eprintln!(
        "[upgrade-guard] GUI_RECOVERY_WINDOW backup={} verified={}",
        recovery
            .backup_dir
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "未取得".into()),
        recovery.backup_verified
    );
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "恢复主窗口缺失".to_string())?;
    window
        .set_title("Marguerite · 数据恢复")
        .map_err(|error| error.to_string())?;
    window.eval(&script).map_err(|error| error.to_string())?;
    eprintln!("[upgrade-guard] GUI_RECOVERY_VISIBLE");
    Ok(())
}

/// 并发占用页：**不是**只读恢复页。
///
/// 触发条件只有 `GuardError::is_contended()`：文件在预检期间消失/变化，
/// 数据本身未损坏。页面给两条真出路（重新检查 / 安全模式），都不放宽校验。
pub fn show_contention(
    app: &tauri::AppHandle,
    error: &GuardError,
    attempts: u32,
) -> Result<(), String> {
    let payload = serde_json::json!({
        "attempts": attempts,
        "technical": error.to_string(),
    });
    let script = format!(
        r#"
const renderContention = () => {{
    const copy = {payload};
    const body = document.body;
    body.replaceChildren();
    body.style.fontFamily = 'Segoe UI, sans-serif';
    const add = (tag, text) => {{
        const node = document.createElement(tag);
        node.textContent = text;
        body.appendChild(node);
        return node;
    }};
    add('h1', '数据目录正被另一个进程使用');
    add('p', '检测到另一个进程正在写入同一数据目录（通常是另一个 Marguerite 实例）；本次启动已自动重试 ' + copy.attempts + ' 次仍失败。');
    add('p', '这不是数据损坏，也不会改动任何文件。请关闭其他 Marguerite 窗口后点下面的按钮重新检查。');
    const retry = document.createElement('a');
    retry.href = 'http://marguerite-control.localhost/retry-startup';
    retry.textContent = '重新检查并启动';
    const safe = document.createElement('a');
    safe.href = 'http://marguerite-control.localhost/safe-mode';
    safe.textContent = '以只读安全模式进入（不读写你的数据）';
    for (const link of [retry, safe]) {{
        link.style.display = 'inline-block';
        link.style.margin = '12px 12px 0 0';
        link.style.padding = '8px 14px';
        link.style.border = '1px solid #888';
        link.style.borderRadius = '6px';
        link.style.color = 'inherit';
        link.style.textDecoration = 'none';
        body.appendChild(link);
    }}
    const details = document.createElement('details');
    const summary = document.createElement('summary');
    summary.textContent = '技术详情';
    details.appendChild(summary);
    const technical = document.createElement('pre');
    technical.textContent = copy.technical;
    details.appendChild(technical);
    body.appendChild(details);
}};
if (document.readyState === 'loading') {{
    window.addEventListener('DOMContentLoaded', renderContention);
}} else {{
    renderContention();
}}
"#
    );
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "恢复主窗口缺失".to_string())?;
    window
        .set_title("Marguerite · 数据目录被占用")
        .map_err(|error| error.to_string())?;
    window.eval(&script).map_err(|error| error.to_string())?;
    eprintln!("[upgrade-guard] GUI_CONTENTION_VISIBLE attempts={attempts}");
    Ok(())
}

#[derive(Debug, Default)]
struct RecoveryCopy {
    heading: String,
    mode: String,
    originals: String,
    backup_path: String,
    manifest_path: String,
    backup_status: String,
    repair_details: String,
    steps: Vec<String>,
    technical: String,
}

fn recovery_copy(error: &GuardError) -> RecoveryCopy {
    let recovery = error.recovery();
    let backup_path = recovery
        .backup_dir
        .as_ref()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| "未取得".into());
    let manifest_path = recovery
        .manifest_path
        .as_ref()
        .map(|path| path.display().to_string())
        .unwrap_or_else(|| "未取得".into());
    // 「备份与源字节一致」≠「源本身通过校验」：只有后者成立，还原才可能有用。
    let recoverable = recovery.backup_verified && recovery.source_valid;
    let backup_status = if recoverable {
        "备份已验证，可以用于恢复。".into()
    } else if recovery.backup_verified {
        "这份备份与损坏的原件逐字节一致，恢复它不会有帮助。".into()
    } else if recovery.backup_complete {
        "已备份未验证；原始字节快照已保留，暂不可用于自动还原。".into()
    } else {
        "备份不存在或未形成完整冷拷贝；不要删除任何原始数据。".into()
    };
    let repair_details = match recovery.repair_status {
        marguerite_core::persistence::upgrade_guard::RepairStatus::NotAttempted => {
            format!(
                "未进入修复（{}）",
                recovery
                    .repair_reason
                    .as_deref()
                    .unwrap_or("本次预检没有需要修复的 SQLite 本体")
            )
        }
        marguerite_core::persistence::upgrade_guard::RepairStatus::Skipped => {
            format!(
                "已评估但跳过（{}）",
                recovery
                    .repair_reason
                    .as_deref()
                    .unwrap_or("当前错误不允许自动修复")
            )
        }
        marguerite_core::persistence::upgrade_guard::RepairStatus::AttemptedFailed => {
            let repair = recovery.repair.as_ref();
            let attempted = repair
                .map(|repair| {
                    repair
                        .attempted
                        .iter()
                        .map(|step| step.to_string())
                        .collect::<Vec<_>>()
                        .join(",")
                })
                .unwrap_or_else(|| "未取得".into());
            let succeeded = repair
                .and_then(|repair| repair.succeeded_step)
                .map(|step| step.to_string())
                .unwrap_or_else(|| "未成功".into());
            let rows_before = repair.map(|repair| repair.rows_before).unwrap_or(0);
            let rows_after = repair.map(|repair| repair.rows_after).unwrap_or(0);
            let verified = repair.map(|repair| repair.verified).unwrap_or(false);
            format!(
                "尝试失败（{}）\nattempted={attempted}\nrepair_step={succeeded}\nrows_before={rows_before}\nrows_after={rows_after}\nverified={verified}",
                recovery
                    .repair_reason
                    .as_deref()
                    .unwrap_or("修复阶梯未通过复验")
            )
        }
        marguerite_core::persistence::upgrade_guard::RepairStatus::AttemptedSucceeded => {
            let repair = recovery.repair.as_ref();
            let attempted = repair
                .map(|repair| {
                    repair
                        .attempted
                        .iter()
                        .map(|step| step.to_string())
                        .collect::<Vec<_>>()
                        .join(",")
                })
                .unwrap_or_else(|| "未取得".into());
            let succeeded = repair
                .and_then(|repair| repair.succeeded_step)
                .map(|step| step.to_string())
                .unwrap_or_else(|| "未成功".into());
            let rows_before = repair.map(|repair| repair.rows_before).unwrap_or(0);
            let rows_after = repair.map(|repair| repair.rows_after).unwrap_or(0);
            let verified = repair.map(|repair| repair.verified).unwrap_or(false);
            format!(
                "修复成功\nattempted={attempted}\nrepair_step={succeeded}\nrows_before={rows_before}\nrows_after={rows_after}\nverified={verified}"
            )
        }
    };
    let originals = match recovery.repair_status {
        marguerite_core::persistence::upgrade_guard::RepairStatus::AttemptedSucceeded => {
            "部分 SQLite 原始数据已被修复替换；修复前冷备份已保留。"
        }
        marguerite_core::persistence::upgrade_guard::RepairStatus::AttemptedFailed => {
            "修复曾尝试执行；原始数据状态以技术详情和备份清单为准，请勿假定其未被改动。"
        }
        _ => "原始数据未改动",
    }
    .into();
    let mut steps: Vec<String> = vec![
        "不要删除、重命名或覆盖原始数据目录，也不要反复重装。".into(),
        "复制下方备份目录到安全位置；点击路径输入框后按 Ctrl+C 可复制。".into(),
        "恢复前关闭所有 Marguerite 进程，并保留当前异常目录的副本。".into(),
    ];
    if recoverable {
        steps.push("按备份清单将各文件还原到对应原目录；还原完成后再启动。".into());
    } else if recovery.backup_verified {
        steps.push(
            "本页备份与损坏原件一致，按它还原只会回到本页；请从更早的历史备份中选择，或联系技术支持。"
                .into(),
        );
    } else {
        steps.push(
            "按备份清单将各文件还原到对应原目录；还原完成后再启动。若清单未验证，请先联系技术支持。"
                .into(),
        );
    }
    RecoveryCopy {
        heading: "数据异常".into(),
        mode: "已进入只读模式".into(),
        originals,
        backup_path,
        manifest_path,
        backup_status,
        repair_details,
        steps,
        technical: error.to_string(),
    }
}

fn recovery_script(error: &GuardError) -> String {
    let copy = recovery_copy(error);
    let payload = serde_json::json!({
        "heading": copy.heading,
        "mode": copy.mode,
        "originals": copy.originals,
        "backupPath": copy.backup_path,
        "manifestPath": copy.manifest_path,
        "backupStatus": copy.backup_status,
        "repairDetails": copy.repair_details,
        "steps": copy.steps,
        "technical": copy.technical,
    });
    format!(
        r#"
const renderRecovery = () => {{
    const copy = {payload};
    const body = document.body;
    body.replaceChildren();
    body.style.fontFamily = 'Segoe UI, sans-serif';
    const add = (tag, text) => {{
        const node = document.createElement(tag);
        node.textContent = text;
        body.appendChild(node);
        return node;
    }};
    add('h1', copy.heading);
    add('h2', copy.mode);
    add('p', copy.originals);
    add('p', copy.backupStatus);
    add('label', '备份位置（点击后按 Ctrl+C 复制）');
    const input = document.createElement('input');
    input.id = 'backup-path';
    input.setAttribute('readonly', '');
    input.value = copy.backupPath;
    input.style.width = '100%';
    input.addEventListener('focus', () => input.select());
    body.appendChild(input);
    add('label', '备份清单');
    add('pre', copy.manifestPath);
    add('h2', '恢复步骤');
    const steps = document.createElement('ol');
    for (const text of copy.steps) {{
        const item = document.createElement('li');
        item.textContent = text;
        steps.appendChild(item);
    }}
    body.appendChild(steps);
    // 安全模式出口：GUI 原本没有 CLI 的 --safe；这里给一个真入口（由自定义协议在 Rust 侧
    // 重启一个 --safe 进程），不是只改文案。
    const safe = document.createElement('a');
    safe.href = 'http://marguerite-control.localhost/safe-mode';
    safe.textContent = '以只读安全模式进入（不读写你的数据）';
    safe.style.display = 'inline-block';
    safe.style.margin = '12px 0';
    safe.style.padding = '8px 14px';
    safe.style.border = '1px solid #888';
    safe.style.borderRadius = '6px';
    safe.style.color = 'inherit';
    safe.style.textDecoration = 'none';
    body.appendChild(safe);
    const repairDetails = document.createElement('details');
    const repairSummary = document.createElement('summary');
    repairSummary.textContent = '查看修复详情';
    repairDetails.appendChild(repairSummary);
    const repair = document.createElement('pre');
    repair.textContent = copy.repairDetails;
    repairDetails.appendChild(repair);
    body.appendChild(repairDetails);
    const details = document.createElement('details');
    const summary = document.createElement('summary');
    summary.textContent = '技术详情';
    details.appendChild(summary);
    const technical = document.createElement('pre');
    technical.textContent = copy.technical;
    details.appendChild(technical);
    body.appendChild(details);
}};
if (document.readyState === 'loading') {{
    window.addEventListener('DOMContentLoaded', renderRecovery);
}} else {{
    renderRecovery();
}}
"#
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use marguerite_core::persistence::upgrade_guard::{write_permit, PreflightPaths};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Mutex;

    static NEXT: AtomicU64 = AtomicU64::new(0);
    /// 进程级预检状态是**全局**的（gui 测试里的 core 依赖按正常编译，走
    /// `PROCESS_MODE` 而非 core 单测的线程级 `TEST_MODE`），所以凡是触发预检
    /// 的用例都要共用同一把锁，并与 `startup_preflight_tests` 串行。
    pub(crate) static TEST_LOCK: Mutex<()> = Mutex::new(());

    struct Fixture {
        root: PathBuf,
        data: PathBuf,
        paths: PreflightPaths,
    }

    impl Fixture {
        fn new(tag: &str) -> Self {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir().join(format!(
                "marguerite-gui-recovery-{tag}-{}-{id}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&root);
            let config = root.join("config");
            let data = root.join("data");
            let python = root.join("python");
            let workbench = root.join("workbench");
            for dir in [&config, &data, &python, &workbench] {
                std::fs::create_dir_all(dir).unwrap();
            }
            let paths = PreflightPaths::new(config, data.clone(), root.join("backups"))
                .with_source("python", python)
                .with_source("workbench", workbench);
            Self { root, data, paths }
        }

        fn direct_file_count(dir: &Path) -> usize {
            std::fs::read_dir(dir).unwrap().count()
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    /// 把进程级 raw mode 复位回 READY。
    ///
    /// 为什么必须有：失败预检（恢复/只读路径）会把**整个测试进程**置为 READ_ONLY，
    /// 之后同进程任何 `write_permit()` 都返回 `UPGRADE_GUARD_READ_ONLY` —— 实测
    /// `corrupt_model_file_...` 的 `selector.save()` 因此偶发失败（两次全量跑一绿一红，
    /// 取决于测试线程调度）。healthy 夹具跑一次成功预检是公开 API 里唯一的复位路径。
    /// 放在 Drop 里，断言 panic 时也能复位；不对复位本身做断言（panic 中再 panic 会 abort）。
    struct ReadyRestore;

    impl ReadyRestore {
        fn new() -> Self {
            Self
        }
    }

    impl Drop for ReadyRestore {
        fn drop(&mut self) {
            let fixture = Fixture::new("restore-ready");
            if let Err(error) =
                marguerite_core::persistence::upgrade_guard::preflight(&fixture.paths)
            {
                eprintln!("[test] READY 复位失败（后续用例可能误红）: {error}");
            }
        }
    }

    #[test]
    fn healthy_data_uses_normal_gui_startup() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let _ready = ReadyRestore::new();
        let fixture = Fixture::new("healthy");
        let result = marguerite_core::persistence::upgrade_guard::preflight(&fixture.paths);
        assert!(result.is_ok());
        assert_eq!(startup_action(&result), StartupAction::Normal);
        assert!(write_permit().is_ok());
        println!("GUI_STARTUP_DECISION=Normal NORMAL_LIB_RUN=true");
    }

    #[test]
    fn bad_data_renders_recovery_without_source_writes() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let _ready = ReadyRestore::new();
        let fixture = Fixture::new("bad");
        let agents = fixture.data.join("agents.json");
        std::fs::write(&agents, b"").unwrap();
        let before = std::fs::read(&agents).unwrap();
        let result = marguerite_core::persistence::upgrade_guard::preflight(&fixture.paths);
        let error = result.expect_err("坏数据必须进入恢复模式");
        assert_eq!(startup_action(&Err(error)), StartupAction::Recovery);

        let error = marguerite_core::persistence::upgrade_guard::preflight(&fixture.paths)
            .expect_err("再次预检仍必须失败关闭");
        let copy = recovery_copy(&error);
        let script = recovery_script(&error);
        assert_eq!(copy.heading, "数据异常");
        assert_eq!(copy.mode, "已进入只读模式");
        assert_eq!(copy.originals, "原始数据未改动");
        assert_eq!(
            copy.backup_path,
            error
                .recovery()
                .backup_dir
                .as_ref()
                .unwrap()
                .display()
                .to_string()
        );
        assert!(Path::new(&copy.backup_path).is_dir());
        assert!(Path::new(&copy.manifest_path).is_file());
        // 空 agents.json = 字节完整但内容非法的源：冷备份**逐字节等于原件**，
        // 所以 `backup_verified` 为真、`source_valid` 为假 —— 还原这份备份只会
        // 回到同一份坏数据。文案必须如实说"恢复它不会有帮助"，不得冒充"可用于恢复"。
        assert!(copy.backup_status.contains("逐字节一致"));
        assert!(!copy.backup_status.contains("可以用于恢复"));
        assert!(script.contains("数据异常"));
        assert!(script.contains("readonly"));
        assert!(write_permit().is_err());
        assert_eq!(std::fs::read(&agents).unwrap(), before);
        assert_eq!(Fixture::direct_file_count(&fixture.data), 1);
        println!(
            "GUI_STARTUP_DECISION=Recovery NORMAL_LIB_RUN=false WRITE_PERMIT=denied SOURCE_WRITES=0"
        );
        println!(
            "RECOVERY_COPY={} | {} | {} | {} | {}",
            copy.heading, copy.mode, copy.originals, copy.backup_status, copy.backup_path
        );
    }

    #[test]
    fn recovery_copy_distinguishes_missing_backup() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let _ready = ReadyRestore::new();
        let fixture = Fixture::new("missing-backup");
        let paths = PreflightPaths::new(
            fixture.root.join("config"),
            fixture.data.clone(),
            fixture.root.join("config/backups"),
        );
        let error = marguerite_core::persistence::upgrade_guard::preflight(&paths)
            .expect_err("无法创建备份时必须进入恢复窗");
        let copy = recovery_copy(&error);
        let script = recovery_script(&error);
        assert!(copy.backup_status.contains("备份不存在"));
        assert!(script.contains("查看修复详情"));
    }

    #[test]
    fn recovery_copy_shows_unverified_backup_and_repair_details() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let _ready = ReadyRestore::new();
        let fixture = Fixture::new("unverified-backup");
        std::fs::write(fixture.data.join("broken.db"), b"not sqlite").unwrap();
        let error = marguerite_core::persistence::upgrade_guard::preflight(&fixture.paths)
            .expect_err("不可修复库必须保留冷备份并拒绝启动");
        let copy = recovery_copy(&error);
        let script = recovery_script(&error);
        assert!(copy.backup_status.contains("已备份未验证"));
        assert!(script.contains("查看修复详情"));
        assert!(script.contains("L1"));
    }

    #[test]
    fn recovery_copy_explains_non_sqlite_repair_is_not_applicable() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let _ready = ReadyRestore::new();
        let fixture = Fixture::new("repair-not-applicable");
        std::fs::write(fixture.data.join("agents.json"), b"").unwrap();
        let error = marguerite_core::persistence::upgrade_guard::preflight(&fixture.paths)
            .expect_err("非 SQLite 损坏必须进入恢复态");
        let copy = recovery_copy(&error);
        assert!(copy.repair_details.contains("未进入修复"));
        assert!(copy.repair_details.contains("非 SQLite"));
    }

    #[test]
    fn recovery_copy_explains_repair_skipped_with_reason() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let _ready = ReadyRestore::new();
        let fixture = Fixture::new("repair-skipped");
        let path = fixture.root.join("python/agents/main/memory.db");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let db = rusqlite::Connection::open(&path).unwrap();
        db.execute_batch(
            "CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE chunks(id TEXT PRIMARY KEY, text TEXT);
             INSERT INTO meta VALUES('memory_index_meta_v1', 'v1');
             INSERT INTO chunks VALUES('c1', 'keep');",
        )
        .unwrap();
        drop(db);
        let error = marguerite_core::persistence::upgrade_guard::preflight(&fixture.paths)
            .expect_err("旧记忆索引必须失败关闭");
        let copy = recovery_copy(&error);
        assert!(copy.repair_details.contains("已评估但跳过"));
        assert!(copy.repair_details.contains("版本"));
    }

    #[test]
    fn recovery_copy_explains_failed_repair_steps() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let _ready = ReadyRestore::new();
        let fixture = Fixture::new("repair-failed-copy");
        std::fs::write(fixture.data.join("broken.db"), b"not sqlite").unwrap();
        let error = marguerite_core::persistence::upgrade_guard::preflight(&fixture.paths)
            .expect_err("不可修复库必须保留冷备份并拒绝启动");
        let copy = recovery_copy(&error);
        assert!(copy.repair_details.contains("尝试失败"));
        assert!(copy.repair_details.contains("L1"));
    }

    #[test]
    fn recovery_copy_explains_cold_backup_writer_policy() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
        let _ready = ReadyRestore::new();
        let fixture = Fixture::new("cold-backup-reason");
        std::fs::write(fixture.data.join("agents.json"), b"").unwrap();
        let error = marguerite_core::persistence::upgrade_guard::preflight(&fixture.paths)
            .expect_err("坏数据必须进入恢复态");
        let copy = recovery_copy(&error);
        assert!(copy.repair_details.contains("SQLite Online Backup API"));
        assert!(copy.repair_details.contains("外部持续写入"));
    }
}
