//! CLI 对标落地项的外部契约测试。
//!
//! 全部用**真实二进制**（`CARGO_BIN_EXE_marguerite-core`）+ 隔离目录运行，断言
//! 的是用户/脚本能观察到的三样东西：退出码、stdout 的 JSON 契约、stderr 的可操作提示。
//! 覆盖本轮四项落地：
//! 1. 单发 `-p` 的会话恢复（`--continue` / `--resume`）；
//! 2. `session list/show/delete` 的 JSON 与退出码；
//! 3. 用法 / 未找到 / 临时失败的退出码语义；
//! 4. `--approve` 的取值校验（宿主行为在单元测试里验，TTY 交互不进集成测试）。

use std::path::PathBuf;
use std::process::{Command, Output};

use marguerite_core::persistence::session::SessionManager;
use marguerite_core::types::Message;

struct Cli {
    root: PathBuf,
}

impl Cli {
    fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "marguerite-cli-bench-{tag}-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&root).expect("创建隔离根目录");
        Self { root }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_marguerite-core"))
            .args(args)
            .current_dir(&self.root)
            .env("MARGUERITE_CONFIG_DIR", self.root.join("config"))
            .env("MARGUERITE_DATA_DIR", self.root.join("data"))
            .env("MARGUERITE_UPGRADE_BACKUP_ROOT", self.root.join("backups"))
            .env("OPENSQUILLA_STATE_DIR", self.root.join("python-state"))
            .env("RUST_LOG", "warn")
            // 确保不读到开发机真实密钥：本测试必须走「无密钥」路径
            .env_remove("MARGUERITE_API_KEY")
            .env_remove("OPENAI_API_KEY")
            .output()
            .expect("运行 marguerite-core")
    }

    /// 在**被测进程会读取的**库里播种一个会话（与 CLI 同路径、同 schema）。
    fn seed_session(&self, id: &str) {
        let dir = self.root.join("config");
        std::fs::create_dir_all(&dir).unwrap();
        let mut manager = SessionManager::new(&dir.join("sessions.db"));
        manager.init().unwrap();
        let now = chrono::Utc::now();
        let messages = vec![
            Message::User {
                content: "第一轮问题".into(),
                timestamp: now,
            },
            Message::Assistant {
                content: "第一轮回答".into(),
                thinking: None,
                timestamp: now,
            },
        ];
        manager.save_snapshot(id, "active", &messages, 0).unwrap();
    }
}

impl Drop for Cli {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn stdout_json(out: &Output) -> serde_json::Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "stdout 必须是合法 JSON（{e}）\nstdout={}\nstderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    })
}

fn code_of(out: &Output) -> i32 {
    out.status.code().unwrap_or(-1)
}

/// 错误信封按 `docs/cli-reference.md`「输出格式契约」走 **stderr**
/// （`stdout = 业务数据；stderr = 错误/日志`），成功信封才走 stdout。
fn stderr_json(out: &Output) -> serde_json::Value {
    serde_json::from_slice(&out.stderr).unwrap_or_else(|e| {
        panic!(
            "stderr 必须是合法 JSON（{e}）\nstdout={}\nstderr={}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    })
}

// ---------- 1. 单发会话恢复 ----------

#[test]
fn continue_without_any_session_is_not_found_not_silent_fresh_start() {
    let cli = Cli::new("continue-empty");
    let out = cli.run(&["-p", "继续上次的任务", "--continue", "--json"]);
    assert_eq!(
        code_of(&out),
        4,
        "无会话可续必须是 NotFound，绝不能静默新建后退出 0\nstdout={}\nstderr={}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.stdout.is_empty(), "错误场景 stdout 必须为空");
    let v = stderr_json(&out);
    assert_eq!(v["ok"], false);
    assert_eq!(v["error"]["code"], 4);
}

#[test]
fn resume_unknown_id_is_not_found_even_without_api_key() {
    let cli = Cli::new("resume-unknown");
    let out = cli.run(&["-p", "hi", "--resume", "deadbeef", "--json"]);
    assert_eq!(
        code_of(&out),
        4,
        "打错的会话 id 必须先报 NotFound，而不是走离线回显后退出 0\nstderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(stderr_json(&out)["error"]["code"], 4);
}

#[test]
fn resume_known_short_id_passes_session_check() {
    let cli = Cli::new("resume-known");
    let full = "aaaa1111-bbbb-2222-cccc-333344445555";
    cli.seed_session(full);
    // 无密钥 → 离线回显，但会话校验必须已经通过（否则会是退出码 4）
    let out = cli.run(&["-p", "接着聊", "--resume", "aaaa1111"]);
    assert_ne!(
        code_of(&out),
        4,
        "存在的短 id 不应被判为未找到\nstderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
}

// ---------- 2. session 子命令 ----------

#[test]
fn session_list_json_is_stable_and_empty_by_default() {
    let cli = Cli::new("list-empty");
    let out = cli.run(&["session", "list", "--json"]);
    assert_eq!(
        code_of(&out),
        0,
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v = stdout_json(&out);
    assert_eq!(v["ok"], true);
    assert_eq!(v["data"]["count"], 0);
    assert!(v["data"]["sessions"].as_array().unwrap().is_empty());
    assert_eq!(v["meta"]["schema_version"], "1.0");
}

#[test]
fn session_list_json_exposes_id_summary_and_count() {
    let cli = Cli::new("list-one");
    let full = "bbbb1111-bbbb-2222-cccc-333344445555";
    cli.seed_session(full);
    let out = cli.run(&["session", "list", "--json"]);
    assert_eq!(code_of(&out), 0);
    let v = stdout_json(&out);
    assert_eq!(v["data"]["count"], 1);
    let s = &v["data"]["sessions"][0];
    assert_eq!(s["session_id"], full);
    assert_eq!(s["message_count"], 2);
    assert!(s["summary"].is_string());
}

#[test]
fn session_show_accepts_short_id_and_returns_messages() {
    let cli = Cli::new("show-short");
    let full = "cccc1111-bbbb-2222-cccc-333344445555";
    cli.seed_session(full);
    let out = cli.run(&["session", "show", "cccc1111", "--json"]);
    assert_eq!(
        code_of(&out),
        0,
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let v = stdout_json(&out);
    assert_eq!(v["data"]["session"]["session_id"], full);
    let msgs = v["data"]["messages"].as_array().unwrap();
    assert_eq!(msgs.len(), 2);
    assert_eq!(msgs[0]["role"], "user");
    assert_eq!(msgs[1]["role"], "assistant");
}

#[test]
fn session_show_without_id_is_usage_error_exit_2() {
    let cli = Cli::new("show-usage");
    let out = cli.run(&["session", "show"]);
    assert_eq!(
        code_of(&out),
        2,
        "缺必选参数是用法错误\nstderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn session_show_unknown_id_is_not_found_exit_4() {
    let cli = Cli::new("show-unknown");
    let out = cli.run(&["session", "show", "ffffffff", "--json"]);
    assert_eq!(code_of(&out), 4);
    assert_eq!(stderr_json(&out)["error"]["code"], 4);
}

#[test]
fn session_delete_unknown_id_must_not_claim_success() {
    let cli = Cli::new("delete-unknown");
    let out = cli.run(&["session", "delete", "ffffffff"]);
    assert_eq!(
        code_of(&out),
        4,
        "删不存在的会话必须非零退出（此前打印「删除失败」却 exit 0）\nstderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !String::from_utf8_lossy(&out.stdout).contains("已删除"),
        "未命中时不得打印成功文案"
    );
}

#[test]
fn session_delete_by_short_id_actually_deletes() {
    let cli = Cli::new("delete-short");
    let full = "dddd1111-bbbb-2222-cccc-333344445555";
    cli.seed_session(full);
    let out = cli.run(&["session", "delete", "dddd1111"]);
    assert_eq!(
        code_of(&out),
        0,
        "stderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
    let after = cli.run(&["session", "list", "--json"]);
    assert_eq!(
        stdout_json(&after)["data"]["count"],
        0,
        "短 id 删除必须真的删掉"
    );
}

// ---------- 3. 用法 / 审批取值 ----------

#[test]
fn empty_prompt_is_usage_error_exit_2() {
    let cli = Cli::new("empty-prompt");
    let out = cli.run(&["-p", ""]);
    assert_eq!(
        code_of(&out),
        2,
        "空指令是用法错误\nstderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn invalid_approve_value_is_usage_error_exit_2() {
    let cli = Cli::new("approve-bad");
    let out = cli.run(&["-p", "hi", "--approve", "always"]);
    assert_eq!(code_of(&out), 2);
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("--approve"),
        "错误信息要点名该选项\nstderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn approve_never_is_accepted_and_non_tty_keeps_fail_closed() {
    let cli = Cli::new("approve-never");
    let out = cli.run(&["-p", "hi", "--approve", "never"]);
    assert_ne!(
        code_of(&out),
        2,
        "--approve never 是合法取值\nstderr={}",
        String::from_utf8_lossy(&out.stderr)
    );
}
