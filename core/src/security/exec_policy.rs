//! 命令执行前的沙箱策略闸门（执行层的**唯一收敛点**）。
//!
//! # 为什么需要它
//!
//! 审计 CTL-03：`sandbox::policy::EffectiveSandboxPolicy` 的收紧项判定
//! （[`EffectiveSandboxPolicy::approval_prefix_hit`] /
//! [`EffectiveSandboxPolicy::disabled_runtime_hit`] /
//! [`EffectiveSandboxPolicy::path_denied_for_write`]）在接线前**只有单元测试调用**，
//! 生产调用点为 0 —— 界面上的 `commands.requireApprovalPrefixes` 与 `runtimes.*`
//! 开关是装饰。本模块把其中**可在命令边界确定性判定**的两项接到真实执行链上：
//! [`security::exec::exec_with`] 与 [`security::exec::exec_with_scoped`]
//! 在 spawn **之前**调用 [`check`]，因此**所有**调用方（`tools/builtin/web.rs`、
//! `tools/computer_use.rs`、provider 后端等）都被同一道闸覆盖。
//!
//! # fail-closed
//!
//! 策略文件存在但不可读 / 损坏 / 默认物化失败时**拒绝执行**并返回
//! [`POLICY_UNAVAILABLE_CODE`]，绝不静默退回默认放行 —— 与
//! `sandbox::policy_store::egress_guard::check()` 同一写法（每次重新读盘，
//! 不缓存共享 client）。
//!
//! # 明确不做的边界（禁写路径）
//!
//! 本模块**不**通过「扫描命令字符串里的路径」去实现
//! [`EffectiveSandboxPolicy::path_denied_for_write`]。原因：命令串扫描挡不住
//! `$(...)` / 反引号、变量展开（`$P` / `%TEMP%` / `~`）、编码变形（base64、
//! `\\?\` 前缀、8.3 短名）、以及解释器内写文件（`python -c "open(...,'w')"`、
//! `node -e "fs.writeFileSync(...)"`）—— 那只会制造「已禁写」的假声明。
//! 禁写路径由两条真实通道各自负责：
//! - **OS 沙箱**：`security::os_sandbox`（roots / Seatbelt profile / Landlock）
//!   按 [`EffectiveSandboxPolicy::sandbox_policy`] 生成的规则在内核层拒绝写；
//! - **文件类工具**：走各自的路径判定（`sandbox::path_guard` 等），拿到的是
//!   真实 `Path`，可做规范化与包含判定。
//!
//! # 其它已知边界
//!
//! - 只认 `;` / `&&` / `||` / `|` / 换行这五类**确定**命令分隔符；引号内的分隔符
//!   不解析（会多判不会少判，方向是收紧）。
//! - 不解析 `VAR=value cmd` 形式的环境变量前缀，也不解析 `sudo` / `env` /
//!   PowerShell `&` 调用运算符等包装器 —— 这些是逃逸面，见测试清单外的说明。
//! - `disabled_runtime_hit` 只判**命令起始位置**的程序名（串首与分隔符之后），
//!   因此 `echo node` 不会被误拒。

use std::path::PathBuf;

use crate::sandbox::policy::EffectiveSandboxPolicy;
use crate::sandbox::policy_store::{to_typed, SandboxPolicyStore};

/// 命中「被禁用的运行时」
pub const RUNTIME_DISABLED_CODE: &str = "SANDBOX_RUNTIME_DISABLED";
/// 命中「需审批前缀」（执行层无审批通道 → fail-closed 拒绝）
pub const APPROVAL_REQUIRED_CODE: &str = "SANDBOX_APPROVAL_REQUIRED";
/// 策略不可读 / 损坏 / 默认物化失败
pub const POLICY_UNAVAILABLE_CODE: &str = "SANDBOX_POLICY_UNAVAILABLE";

const RUNTIME_DISABLED_MESSAGE: &str =
    "沙箱策略已禁用该运行时（设置 → 沙箱 → 运行时）；请在策略中重新启用后重试";
const APPROVAL_REQUIRED_MESSAGE: &str =
    "该命令命中沙箱策略的「需审批前缀」；执行层没有审批通道，需在审批链路确认后重试";
const POLICY_UNAVAILABLE_MESSAGE: &str =
    "沙箱策略读取或默认物化失败；已按失败关闭阻止执行，请先修复策略文件";

/// 执行被沙箱策略拒绝（`code()` 可辨识，`Display` 可直接进错误信息）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecPolicyDenied {
    code: &'static str,
    message: &'static str,
    /// 命中的具体项（运行时名 / 审批前缀 / 策略路径），便于排错
    detail: Option<String>,
}

impl ExecPolicyDenied {
    pub const fn code(&self) -> &'static str {
        self.code
    }

    pub const fn message(&self) -> &'static str {
        self.message
    }

    /// 命中的具体项（无则 `None`）
    pub fn detail(&self) -> Option<&str> {
        self.detail.as_deref()
    }

    fn runtime_disabled(detail: String) -> Self {
        Self {
            code: RUNTIME_DISABLED_CODE,
            message: RUNTIME_DISABLED_MESSAGE,
            detail: Some(detail),
        }
    }

    fn approval_required(detail: String) -> Self {
        Self {
            code: APPROVAL_REQUIRED_CODE,
            message: APPROVAL_REQUIRED_MESSAGE,
            detail: Some(detail),
        }
    }

    fn policy_unavailable() -> Self {
        Self {
            code: POLICY_UNAVAILABLE_CODE,
            message: POLICY_UNAVAILABLE_MESSAGE,
            detail: None,
        }
    }
}

impl std::fmt::Display for ExecPolicyDenied {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.detail {
            Some(detail) => write!(f, "{}: {}（命中：{}）", self.code, self.message, detail),
            None => write!(f, "{}: {}", self.code, self.message),
        }
    }
}

impl std::error::Error for ExecPolicyDenied {}

#[cfg(test)]
thread_local! {
    static DATA_DIR_OVERRIDE: std::cell::RefCell<Option<PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

/// 测试线程独立的策略目录；避免临时收紧项经进程环境变量误伤其它用例。
#[cfg(test)]
pub(crate) fn set_data_dir_for_test(path: Option<PathBuf>) -> Option<PathBuf> {
    DATA_DIR_OVERRIDE.with(|cell| std::mem::replace(&mut *cell.borrow_mut(), path))
}

fn data_dir() -> PathBuf {
    #[cfg(test)]
    if let Some(dir) = DATA_DIR_OVERRIDE.with(|cell| cell.borrow().clone()) {
        return dir;
    }
    crate::persistence::config::Config::data_dir()
}

/// 把命令串切成「命令起始位置」的各段。
///
/// `&&` / `||` 先归一成 `;`，再按 `;` / `|` / 换行切分。
/// 引号内的分隔符不解析 —— 方向是**收紧**（可能多判，不会少判）。
fn command_segments(cmd: &str) -> Vec<String> {
    let normalized: String = if cmd.contains("&&") || cmd.contains("||") {
        cmd.replace("&&", ";").replace("||", ";")
    } else {
        cmd.to_string()
    };
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    for ch in normalized.chars() {
        if matches!(ch, ';' | '|' | '\n' | '\r') {
            if !current.trim().is_empty() {
                out.push(current.trim().to_string());
            }
            current.clear();
        } else {
            current.push(ch);
        }
    }
    if !current.trim().is_empty() {
        out.push(current.trim().to_string());
    }
    out
}

/// 取一段命令的**起始程序名**（去引号；不解析 `VAR=value` 前缀与包装器）。
fn leading_program(segment: &str) -> Option<&str> {
    let token = segment.split_whitespace().next()?;
    let token = token.trim_matches(|c| c == '"' || c == '\'');
    if token.is_empty() {
        None
    } else {
        Some(token)
    }
}

/// 用给定策略判定一条命令；命中收紧项即拒绝。
fn check_with(policy: &EffectiveSandboxPolicy, cmd: &str) -> Result<(), ExecPolicyDenied> {
    // ① 需审批前缀：整串与每个命令段都判（fail-closed，执行层没有审批通道）
    if let Some(prefix) = policy.approval_prefix_hit(cmd) {
        return Err(ExecPolicyDenied::approval_required(prefix));
    }
    for segment in command_segments(cmd) {
        if let Some(prefix) = policy.approval_prefix_hit(&segment) {
            return Err(ExecPolicyDenied::approval_required(prefix));
        }
        // ② 被禁运行时：只判命令起始位置，`echo node` 不得误拒
        if let Some(program) = leading_program(&segment) {
            if let Some(runtime) = policy.disabled_runtime_hit(program) {
                return Err(ExecPolicyDenied::runtime_disabled(format!(
                    "{runtime}（程序：{program}）"
                )));
            }
        }
    }
    Ok(())
}

/// 在 spawn **之前**调用：每次重新读盘，命中收紧项或策略不可用即拒绝。
pub fn check(cmd: &str) -> Result<(), ExecPolicyDenied> {
    let store = SandboxPolicyStore::new(&data_dir());
    let policy = match store.try_read() {
        Ok(policy) => policy,
        Err(error) => {
            tracing::warn!(
                code = error.code,
                error = %error.message,
                "沙箱策略不可用，命令执行按失败关闭处理"
            );
            return Err(ExecPolicyDenied::policy_unavailable());
        }
    };
    let (tier, tightening) = to_typed(&policy);
    let effective = EffectiveSandboxPolicy {
        tier,
        tightening,
        // 根 / 禁写路径由 OS 沙箱与文件类工具负责，见模块文档「明确不做的边界」
        workspace: None,
        mode_tracked: false,
    };
    check_with(&effective, cmd)
}

/// 供测试与外部构造收紧项（生产路径请走 [`check`]）。
#[cfg(test)]
fn effective_from(tightening: crate::sandbox::policy::SandboxTightening) -> EffectiveSandboxPolicy {
    EffectiveSandboxPolicy {
        tier: crate::sandbox::policy::SandboxPolicy::default(),
        tightening,
        workspace: None,
        mode_tracked: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn policy_dir_with(policy: serde_json::Value) -> PathBuf {
        let dir = crate::tests::test_serialization::unique_temp_path("exec-policy");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("sandbox-policy.json"),
            serde_json::to_string(&policy).unwrap(),
        )
        .unwrap();
        dir
    }

    fn base_policy() -> serde_json::Value {
        json!({
            "schemaVersion": 2,
            "policyVersion": 1,
            "files": { "customDenyWritePaths": [] },
            "commands": { "requireApprovalPrefixes": [], "systemTools": "auto" },
            "network": { "blockAllNetwork": false },
            "runtimes": { "enabled": true, "python": true, "node": true, "gitBash": true },
        })
    }

    #[test]
    fn unreadable_policy_fails_closed() {
        let dir = crate::tests::test_serialization::unique_temp_path("exec-policy-corrupt");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("sandbox-policy.json"), "{not-json").unwrap();
        let previous = set_data_dir_for_test(Some(dir.clone()));
        let rejection = check("echo hello").expect_err("策略不可读时不得执行");
        set_data_dir_for_test(previous);

        assert_eq!(rejection.code(), POLICY_UNAVAILABLE_CODE);
        assert!(rejection.to_string().contains("失败关闭"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn disabled_runtime_is_rejected_at_command_start() {
        let mut policy = base_policy();
        policy["runtimes"]["python"] = json!(false);
        let dir = policy_dir_with(policy);
        let previous = set_data_dir_for_test(Some(dir.clone()));

        for cmd in [
            "python x.py",
            "python.exe x.py",
            "C:\\Python312\\python.exe x.py",
            "ls; python x.py",
            "true && python x.py",
            "false || python x.py",
            "cat a | python x.py",
        ] {
            let rejection = check(cmd).expect_err(cmd);
            assert_eq!(rejection.code(), RUNTIME_DISABLED_CODE, "cmd: {cmd}");
            assert!(rejection.detail().is_some(), "cmd: {cmd}");
        }

        // 未在命令起始位置出现 → 不得误拒
        for cmd in ["echo node", "echo python", "ls -la"] {
            assert!(check(cmd).is_ok(), "cmd: {cmd}");
        }

        set_data_dir_for_test(previous);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn approval_prefix_is_rejected_and_says_retry_after_approval() {
        let mut policy = base_policy();
        policy["commands"]["requireApprovalPrefixes"] = json!(["npm publish"]);
        let dir = policy_dir_with(policy);
        let previous = set_data_dir_for_test(Some(dir.clone()));

        let rejection = check("npm publish --tag next").expect_err("命中审批前缀必须拒绝");
        assert_eq!(rejection.code(), APPROVAL_REQUIRED_CODE);
        assert!(rejection.to_string().contains("审批链路确认后重试"));
        assert!(check("npm install").is_ok(), "未命中不得误拒");

        set_data_dir_for_test(previous);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_policy_file_uses_default_and_allows_normal_commands() {
        let dir = crate::tests::test_serialization::unique_temp_path("exec-policy-missing");
        std::fs::create_dir_all(&dir).unwrap();
        let previous = set_data_dir_for_test(Some(dir.clone()));
        let result = check("cargo build --workspace");
        let materialized = dir.join("sandbox-policy.json").exists();
        set_data_dir_for_test(previous);

        assert!(result.is_ok(), "默认策略不得误拒正常命令：{result:?}");
        assert!(materialized, "默认策略应被物化落盘");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 判定语义直接单测（不依赖落盘）：分隔符切分与起始程序提取。
    #[test]
    fn segment_and_program_extraction() {
        assert_eq!(
            command_segments("a; b && c || d | e\nf"),
            vec!["a", "b", "c", "d", "e", "f"]
        );
        assert_eq!(leading_program("  python x.py "), Some("python"));
        assert_eq!(
            leading_program("\"C:\\x\\python.exe\" x.py"),
            Some("C:\\x\\python.exe")
        );
        assert_eq!(leading_program(""), None);

        let eff = effective_from(crate::sandbox::policy::SandboxTightening {
            disabled_runtimes: vec!["python".into()],
            ..Default::default()
        });
        assert!(check_with(&eff, "echo node").is_ok());
        assert!(check_with(&eff, "ls; python x.py").is_err());
    }
}
