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

pub fn show(error: GuardError) -> Result<(), String> {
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
    let app = tauri::Builder::default()
        .setup(move |app| {
            // 恢复进程只承载这一张主 WebView；不再创建第二个 WebView，也不启动网关。
            let window = app
                .get_webview_window("main")
                .ok_or_else(|| "恢复主窗口缺失".to_string())?;
            window.set_title("Marguerite · 数据恢复")?;
            window.eval(&script)?;
            eprintln!("[upgrade-guard] GUI_RECOVERY_VISIBLE");
            Ok(())
        })
        .build(tauri::generate_context!())
        .map_err(|error| error.to_string())?;
    app.run(|_, _| {});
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
    let backup_status = if recovery.backup_verified {
        "备份已验证，可以用于恢复。".into()
    } else if recovery.backup_complete {
        "已备份未验证；原始字节快照已保留，暂不可用于自动还原。".into()
    } else {
        "备份不存在或未形成完整冷拷贝；不要删除任何原始数据。".into()
    };
    let repair_details = recovery
        .repair
        .as_ref()
        .map(|repair| {
            let attempted = repair
                .attempted
                .iter()
                .map(|step| step.to_string())
                .collect::<Vec<_>>()
                .join(",");
            let succeeded = repair
                .succeeded_step
                .map(|step| step.to_string())
                .unwrap_or_else(|| "未成功".into());
            format!(
                "attempted={attempted}\nrepair_step={succeeded}\nrows_before={}\nrows_after={}\nverified={}",
                repair.rows_before, repair.rows_after, repair.verified
            )
        })
        .unwrap_or_else(|| "未尝试修复".into());
    RecoveryCopy {
        heading: "数据异常".into(),
        mode: "已进入只读模式".into(),
        originals: "原始数据未改动".into(),
        backup_path,
        manifest_path,
        backup_status,
        repair_details,
        steps: vec![
            "不要删除、重命名或覆盖原始数据目录，也不要反复重装。".into(),
            "复制下方备份目录到安全位置；点击路径输入框后按 Ctrl+C 可复制。".into(),
            "恢复前关闭所有 Marguerite 进程，并保留当前异常目录的副本。".into(),
            "按备份清单将各文件还原到对应原目录；还原完成后再启动。若清单未验证，请先联系技术支持。".into(),
        ],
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
mod tests {
    use super::*;
    use marguerite_core::persistence::upgrade_guard::{write_permit, PreflightPaths};
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Mutex;

    static NEXT: AtomicU64 = AtomicU64::new(0);
    static TEST_LOCK: Mutex<()> = Mutex::new(());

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

    #[test]
    fn healthy_data_uses_normal_gui_startup() {
        let _lock = TEST_LOCK.lock().unwrap_or_else(|error| error.into_inner());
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
        assert!(copy.backup_status.contains("已验证"));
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
}
