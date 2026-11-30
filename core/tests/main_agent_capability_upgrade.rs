use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use marguerite_core::governance::{CompletionGate, ShellRunner};
use marguerite_core::memory::MemoryHooks;

static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new(tag: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("系统时钟必须晚于 Unix epoch")
            .as_nanos();
        let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "marguerite-main-agent-{tag}-{}-{nanos}-{sequence}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("创建隔离测试目录");
        Self(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct NoopShell;

impl ShellRunner for NoopShell {
    fn run(&self, _cmd: &str) -> (bool, String) {
        unreachable!("空判据不应触发 shell")
    }
}

#[test]
fn empty_verification_criteria_are_unverified_not_passed() {
    let shell: Arc<dyn ShellRunner> = Arc::new(NoopShell);
    let summary = CompletionGate::new().verify_criteria(&[], Path::new("."), &shell);

    assert!(
        !summary.all_passed,
        "没有执行任何判据时必须落 UNVERIFIED，不能 all_passed=true：{summary:?}"
    );
}

async fn write_hook_log(dir: &Path) -> String {
    const FAKE_SK: &str = "sk-fake-0123456789abcdef0123456789";
    const FAKE_BEARER: &str = "Bearer fakefakefakefakefakefake";

    let hooks = MemoryHooks::new("capability-audit", "marguerite", dir.to_path_buf());
    hooks
        .on_user_prompt(&format!("请检查 api_key={FAKE_SK} 的配置"))
        .await;
    hooks
        .on_post_tool_use("shell_exec", false, FAKE_BEARER, 1)
        .await;

    hooks.on_summary("已有 [redacted] 的普通正文").await;

    let date = chrono::Utc::now().format("%Y-%m-%d").to_string();
    let path = dir
        .join("memory")
        .join("hooks")
        .join(format!("hooks-{date}.jsonl"));
    std::fs::read_to_string(path).expect("读取记忆钩子 JSONL")
}

#[tokio::test]
async fn memory_hook_jsonl_never_contains_raw_secret_shapes() {
    let dir = TempDir::new("secret-jsonl");
    let content = write_hook_log(dir.path()).await;

    assert!(
        !content.contains("sk-fake-0123456789abcdef0123456789"),
        "用户提示中的密钥不得原样落盘：{content}"
    );
    assert!(
        !content.contains("fakefakefakefakefakefake"),
        "工具输出中的 Bearer 凭据不得原样落盘：{content}"
    );
    assert!(
        content.contains("[redacted]"),
        "脱敏后应保留可识别占位符：{content}"
    );
}

#[tokio::test]
async fn memory_hook_redaction_leaves_structural_audit_marker() {
    let dir = TempDir::new("redaction-audit");
    let content = write_hook_log(dir.path()).await;

    let events: Vec<serde_json::Value> = content
        .lines()
        .map(|line| serde_json::from_str(line).expect("解析钩子事件"))
        .collect();
    assert_eq!(events.len(), 3);
    assert_eq!(events[0]["prompt"], "请检查 api_key=[redacted] 的配置");
    assert_eq!(events[0]["redacted"], true);
    assert_eq!(events[1]["output_preview"], "Bearer [redacted]");
    assert_eq!(events[1]["redacted"], true);
    assert_eq!(events[2]["summary"], "已有 [redacted] 的普通正文 | 观察: 1 条");
    assert_eq!(events[2]["redacted"], false);
}

#[test]
fn private_key_blocks_are_redacted_before_leaving_the_process() {
    let private_key = "-----BEGIN PRIVATE KEY-----\nQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFB\n-----END PRIVATE KEY-----";
    use marguerite_core::observability::redact::scrub_text;

    let output = scrub_text(&format!("前文\n{private_key}\n后文"));
    assert_eq!(output, "前文\n[redacted]\n后文");
    assert_eq!(
        scrub_text("说明\r\n-----BEGIN RSA PRIVATE KEY-----\r\nQUFB"),
        "说明\r\n[redacted]"
    );

    assert!(
        !output.contains("QUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFBQUFB"),
        "PEM 私钥正文不得保留：{output}"
    );
    assert!(
        output.contains("[redacted]"),
        "PEM 私钥脱敏必须留下占位符：{output}"
    );
}

#[test]
fn pdf_header_alone_is_not_openable_delivery_evidence() {
    let dir = TempDir::new("fake-pdf");
    let path = dir.path().join("header-only.pdf");
    std::fs::write(&path, b"%PDF-1.7\n1 0 obj\n<<>>\nendobj\n").expect("写入伪 PDF");

    assert!(
        marguerite_core::tools::ooxml::validate_office_container(&path).is_err(),
        "只有 %PDF 头、没有可解析交叉引用与 EOF 的文件不得算可打开产物"
    );
}

#[test]
fn completion_gate_file_exists_rejects_fake_pdf() {
    use std::sync::Arc;

    use marguerite_core::governance::completion_gate::{
        CompletionGate, Criterion, RealShellRunner, ShellRunner,
    };

    let dir = TempDir::new("claimed-fake-pdf");
    std::fs::write(
        dir.path().join("header-only.pdf"),
        b"%PDF-1.7\n1 0 obj\n<<>>\nendobj\n",
    )
    .expect("写入伪 PDF");
    let shell: Arc<dyn ShellRunner> = Arc::new(RealShellRunner);
    let summary = CompletionGate::new().verify_criteria(
        &[Criterion::FileExists("header-only.pdf".to_string())],
        dir.path(),
        &shell,
    );

    assert!(
        !summary.all_passed,
        "文件存在但 PDF 容器非法时不得通过完成核验：{}",
        summary.summary
    );
    assert!(
        summary.results[0].message.contains("%%EOF"),
        "拒绝原因必须来自真实容器校验：{}",
        summary.results[0].message
    );
    let report = CompletionGate::new().verify_required_artifacts(&["header-only.pdf"], dir.path());
    assert!(
        report.human_summary().contains("%%EOF"),
        "计划运行收据必须保留原始拒绝原因：{}",
        report.human_summary()
    );
}
