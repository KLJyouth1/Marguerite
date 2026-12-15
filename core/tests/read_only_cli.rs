use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct IsolatedCli {
    root: PathBuf,
    backups: PathBuf,
}

impl IsolatedCli {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "marguerite-read-only-cli-{tag}-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).expect("创建隔离根目录");
        let backups = root.join("backups");
        Self { root, backups }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_marguerite-core"))
            .args(args)
            .current_dir(&self.root)
            .env("MARGUERITE_CONFIG_DIR", self.root.join("config"))
            .env("MARGUERITE_DATA_DIR", self.root.join("data"))
            .env("MARGUERITE_UPGRADE_BACKUP_ROOT", &self.backups)
            .env("OPENSQUILLA_STATE_DIR", self.root.join("python-state"))
            .env("RUST_LOG", "warn")
            .output()
            .expect("运行 marguerite-core")
    }

    fn files(&self) -> Vec<PathBuf> {
        fn collect(dir: &Path, files: &mut Vec<PathBuf>) {
            for entry in std::fs::read_dir(dir).expect("读取隔离目录") {
                let path = entry.expect("读取隔离目录项").path();
                if path.is_dir() {
                    collect(&path, files);
                } else {
                    files.push(path);
                }
            }
        }

        let mut files = Vec::new();
        collect(&self.root, &mut files);
        files
    }
}

impl Drop for IsolatedCli {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn assert_success(args: &[&str], output: &Output) {
    assert!(
        output.status.success(),
        "{args:?} 应退出 0\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn version_stdout_is_stable_and_never_writes_preflight_files() {
    for arg in ["--version", "-V"] {
        let cli = IsolatedCli::new("version");
        let output = cli.run(&[arg]);
        assert_success(&[arg], &output);
        assert_eq!(
            output.stdout,
            format!("marguerite {}\n", env!("CARGO_PKG_VERSION")).as_bytes(),
            "版本 stdout 必须逐字节保持不变"
        );
        assert!(
            cli.files().is_empty(),
            "{arg} 不得写预检文件: {:?}",
            cli.files()
        );
    }
}

#[test]
fn top_level_and_subcommand_help_never_write_preflight_files() {
    let cases: &[&[&str]] = &[
        &["--help"],
        &["-h"],
        &["doctor", "--help"],
        &["doctor", "-h"],
    ];
    for args in cases {
        let cli = IsolatedCli::new("help");
        let output = cli.run(args);
        assert_success(args, &output);
        assert!(!output.stdout.is_empty(), "{args:?} 必须保留帮助输出");
        assert!(
            cli.files().is_empty(),
            "{args:?} 不得写预检文件: {:?}",
            cli.files()
        );
    }
}

#[test]
fn session_help_validates_actions_before_printing_generic_help() {
    for action in ["export", "import", "bogus"] {
        let cli = IsolatedCli::new("unknown-session-help");
        let args = ["session", action, "--help"];
        let output = cli.run(&args);
        assert_eq!(
            output.status.code(),
            Some(2),
            "未知 session 动作即使带 --help 也必须是用法错误\nstdout={}\nstderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("未知 session 动作"),
            "必须明确指出未知动作: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            cli.files().is_empty(),
            "help 早退路径的用法错误不得触发预检写链: {:?}",
            cli.files()
        );
    }

    for action in ["list", "show", "delete"] {
        let cli = IsolatedCli::new("legal-session-help");
        let args = ["session", action, "--help"];
        let output = cli.run(&args);
        assert_success(&args, &output);
        assert!(
            String::from_utf8_lossy(&output.stdout).contains("Marguerite session"),
            "合法动作仍须显示 session 帮助"
        );
        assert!(cli.files().is_empty(), "帮助不得写预检文件");
    }
}

#[test]
fn malformed_options_exit_with_usage_before_preflight_writes() {
    let cases: &[(&[&str], i32)] = &[
        (&["-p"], 2),
        (&["-f", "--json"], 2),
        (&["serve", "--port"], 2),
        (&["serve", "--port", "abc"], 2),
        (&["serve", "--port", "0"], 2),
        (&["serve", "--port", "65536"], 2),
        (&["--not-a-real-option"], 2),
    ];
    for (args, expected) in cases {
        let cli = IsolatedCli::new("usage");
        let output = cli.run(args);
        assert_eq!(
            output.status.code(),
            Some(*expected),
            "{args:?} 的退出码不符\nstdout={}\nstderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            cli.files().is_empty(),
            "用法错误不得触发预检写链: {args:?} → {:?}",
            cli.files()
        );
    }
}

#[test]
fn explicitly_missing_input_file_is_structured_not_found() {
    let cli = IsolatedCli::new("missing-input");
    let args = ["-p", "explain", "--json", "-f", "missing.rs"];
    let output = cli.run(&args);
    assert_eq!(output.status.code(), Some(4), "缺失显式输入文件不得成功");
    assert!(
        output.stdout.is_empty(),
        "JSON 错误不得混入 stdout 人读文本: {}",
        String::from_utf8_lossy(&output.stdout)
    );
    let payload: serde_json::Value = serde_json::from_slice(&output.stderr).unwrap_or_else(|e| {
        panic!(
            "stderr 应为单个 JSON 错误对象: {e}\n{}",
            String::from_utf8_lossy(&output.stderr)
        )
    });
    assert_eq!(payload["ok"], serde_json::json!(false));
    assert_eq!(payload["error"]["code"], serde_json::json!(4));
}

#[test]
fn ordinary_doctor_still_writes_preflight_manifest() {
    let cli = IsolatedCli::new("doctor");
    let output = cli.run(&["doctor"]);
    assert_success(&["doctor"], &output);
    let files = cli.files();
    let manifests: Vec<_> = files
        .iter()
        .filter(|path| {
            path.starts_with(&cli.backups) && path.file_name().is_some_and(|n| n == "manifest.json")
        })
        .collect();
    assert!(
        !manifests.is_empty(),
        "普通 doctor 仍须生成预检 manifest: {files:?}"
    );
}
