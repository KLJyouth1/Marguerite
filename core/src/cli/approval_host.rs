//! CLI 审批宿主：在终端里接管工具回路的高危操作确认。
//!
//! 缺陷形态：审批门（[`crate::guard::gateway::ApprovalGate`]）早已存在，但 CLI 从未
//! 安装宿主 —— [`crate::guard::gateway::agent_approval_host_present`] 恒为 false，
//! 于是 ask 级工具（写文件、删文件、跑命令）在 `marguerite chat --tools` 里**直接按
//! 拒绝处理**：用户看不到任何确认，模型只会收到一条「未被批准」。同一产品里 TUI 与
//! 控制台都能裁决，只有最常用的命令行不能。
//!
//! 本模块补上宿主位：起一个后台线程盯住审批门，有新 pending 就把「工具 + 风险 +
//! unified diff 预览」打到 stderr，读一行 stdin 决定批准/拒绝。
//!
//! 语义边界（fail-closed，不放宽）：
//! - 非 TTY（脚本 / CI）上 `ask` 不可达 → 降级为 `never`（拒绝），绝不假装有人审批；
//! - `never` 不安装宿主，沿用既有的「无宿主即拒绝」；
//! - `auto` 只在用户显式指定时生效，并在 stderr 留下审计行；
//! - 预览只看不写：本模块不修改任何文件。

use std::collections::HashSet;
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use crate::guard::gateway::{agent_gate, install_agent_gate, ApprovalGate, RiskLevel};

/// 轮询间隔：审批抬起到用户看到提示的延迟上限。
const POLL_INTERVAL: Duration = Duration::from_millis(80);

/// 终端审批模式（`--approve ask|auto|never`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApproveMode {
    /// 有 pending 就询问（仅 TTY 有效）
    Ask,
    /// 自动批准（显式开启，stderr 留审计行）
    Auto,
    /// 一律拒绝（不安装宿主，沿用 fail-closed）
    Never,
}

impl ApproveMode {
    /// 解析 `--approve` 的取值；非法值返回 `None` 由调用方报用法错误。
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "ask" => Some(Self::Ask),
            "auto" | "yolo" => Some(Self::Auto),
            "never" => Some(Self::Never),
            _ => None,
        }
    }

    /// 解析后在当前终端上的**实际**生效模式。
    ///
    /// `ask` 依赖有人能回答；stdin 不是终端时没有任何人能回答，必须降级为 `never`，
    /// 否则工具回路会白等一个必然超时的审批（对脚本用户就是「卡住一分钟」）。
    pub fn resolved(self, stdin_is_tty: bool) -> Self {
        match (self, stdin_is_tty) {
            (Self::Ask, false) => Self::Never,
            (mode, _) => mode,
        }
    }

    /// 线上值（写进 JSON meta 与帮助文本）。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ask => "ask",
            Self::Auto => "auto",
            Self::Never => "never",
        }
    }
}

/// 审批宿主句柄。存活期间后台线程持续盯门；丢弃时只置停止位（**不 join**）。
///
/// 为什么不在 `Drop` 里 join：`ask` 模式下线程可能正阻塞在 `stdin.read_line` 上，
/// join 会把整个 CLI 卡在退出前。进程退出会回收该线程；REPL 场景里线程在无 pending
/// 时只是每 80ms 空转一次，不会误读用户输入（只有 pending 存在时才读一行，而那时
/// 主线程正阻塞在工具回路里等同一个裁决，stdin 没有第二个读者）。
pub struct ApprovalHost {
    stop: Arc<AtomicBool>,
    mode: ApproveMode,
}

impl ApprovalHost {
    /// 用进程级审批门启动宿主（生产路径）。
    pub fn start(mode: ApproveMode, workspace: PathBuf) -> Self {
        let resolved = mode.resolved(std::io::stdin().is_terminal());
        Self::start_with(agent_gate(), resolved, workspace, true)
    }

    /// 用指定审批门启动（供测试注入本地门，避免依赖进程级单例）。
    ///
    /// `adopt` 为 true 时调用 [`install_agent_gate`] 把该门交给工具回路；
    /// 测试进程里该调用不会点亮「宿主在场」位，故测试只验证门上的裁决行为。
    pub fn start_with(
        gate: Arc<ApprovalGate>,
        mode: ApproveMode,
        workspace: PathBuf,
        adopt: bool,
    ) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        if mode == ApproveMode::Never {
            return Self { stop, mode };
        }
        if adopt {
            install_agent_gate(gate.clone());
        }
        match mode {
            ApproveMode::Auto => eprintln!(
                "[approval] 已启用自动批准（--approve auto）：写类工具调用将不经确认直接执行。"
            ),
            ApproveMode::Ask => eprintln!(
                "[approval] 终端审批已启用：写类工具调用会先打印 diff，输入 y 批准，其它一律拒绝。"
            ),
            ApproveMode::Never => {}
        }

        let flag = stop.clone();
        std::thread::Builder::new()
            .name("marguerite-cli-approval".to_string())
            .spawn(move || {
                if mode == ApproveMode::Auto {
                    auto_loop(&gate, &flag);
                } else {
                    ask_loop(&gate, &flag, &workspace);
                }
            })
            .ok();
        Self { stop, mode }
    }

    /// 实际生效的审批模式。
    pub fn mode(&self) -> ApproveMode {
        self.mode
    }
}

impl Drop for ApprovalHost {
    fn drop(&mut self) {
        // 只置位，不 join（线程可能阻塞在 stdin 上，见类型文档）。
        self.stop.store(true, Ordering::SeqCst);
    }
}

/// 自动批准循环：见到 pending 就批，并留一行审计。
fn auto_loop(gate: &ApprovalGate, stop: &AtomicBool) {
    let mut handled: HashSet<String> = HashSet::new();
    while !stop.load(Ordering::SeqCst) {
        let mut acted = false;
        for pending in gate.live_pendings() {
            if !handled.insert(pending.id.clone()) {
                continue;
            }
            eprintln!(
                "[approval] auto 批准：{}（风险 {}）",
                pending.tool,
                risk_label(pending.risk)
            );
            gate.approve(&pending.id);
            acted = true;
        }
        if !acted {
            std::thread::sleep(POLL_INTERVAL);
        }
    }
}

/// 交互审批循环：每条 pending 只问一次。
fn ask_loop(gate: &ApprovalGate, stop: &AtomicBool, workspace: &Path) {
    let mut prompted: HashSet<String> = HashSet::new();
    while !stop.load(Ordering::SeqCst) {
        let pendings = gate.live_pendings();
        if pendings.is_empty() {
            std::thread::sleep(POLL_INTERVAL);
            continue;
        }
        for pending in pendings {
            if !prompted.insert(pending.id.clone()) {
                continue;
            }
            let preview = crate::cli::preview::render_approval_preview(
                &pending.tool,
                &pending.args,
                workspace,
            );
            let mut err = std::io::stderr();
            let _ = write!(
                err,
                "\n┌─ 需要审批：{}（风险 {}）\n{}\n",
                pending.tool,
                risk_label(pending.risk),
                indent(preview.trim_end())
            );
            if let Some(reason) = pending.policy_reason.as_deref() {
                let _ = writeln!(err, "│ 原因：{reason}");
            }
            let _ = write!(err, "└─ 允许执行？[y/N] ");
            let _ = err.flush();

            let mut line = String::new();
            let approved = match std::io::stdin().read_line(&mut line) {
                Ok(0) => false, // EOF：按拒绝处理，绝不当成批准
                Ok(_) => interpret_reply(&line),
                Err(_) => false,
            };
            if approved {
                gate.approve(&pending.id);
            } else {
                gate.deny(&pending.id);
            }
        }
    }
}

/// 解析用户的一行回答：只有明确的肯定词才算批准，其余（含空行 / EOF）一律拒绝。
pub fn interpret_reply(line: &str) -> bool {
    matches!(
        line.trim().to_lowercase().as_str(),
        "y" | "yes" | "是" | "同意" | "批准"
    )
}

/// 预览正文逐行加 `│ ` 前缀，让「框」在长 diff 下仍然对齐。
fn indent(body: &str) -> String {
    body.lines()
        .map(|line| format!("│ {line}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// 风险等级的线上值（`RiskLevel` 无 `Display`）。
fn risk_label(risk: RiskLevel) -> &'static str {
    match risk {
        RiskLevel::Low => "low",
        RiskLevel::Medium => "medium",
        RiskLevel::High => "high",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_parse_rejects_unknown_values() {
        assert_eq!(ApproveMode::parse("ask"), Some(ApproveMode::Ask));
        assert_eq!(ApproveMode::parse("auto"), Some(ApproveMode::Auto));
        assert_eq!(ApproveMode::parse("never"), Some(ApproveMode::Never));
        assert_eq!(ApproveMode::parse("always"), None);
        assert_eq!(ApproveMode::parse(""), None);
    }

    #[test]
    fn ask_degrades_to_never_without_a_tty() {
        assert_eq!(ApproveMode::Ask.resolved(false), ApproveMode::Never);
        assert_eq!(ApproveMode::Ask.resolved(true), ApproveMode::Ask);
        assert_eq!(ApproveMode::Auto.resolved(false), ApproveMode::Auto);
    }

    #[test]
    fn only_explicit_yes_approves() {
        for yes in ["y", "Y", "yes", "YES", " 是 ", "同意", "批准"] {
            assert!(interpret_reply(yes), "{yes:?} 应视为批准");
        }
        for no in ["", "n", "no", "算了", "随便", "y n"] {
            assert!(!interpret_reply(no), "{no:?} 不得视为批准");
        }
    }

    /// auto 模式真的会把手上的 pending 批掉（循环 + 门 + 线程串联生效）。
    #[test]
    fn auto_mode_approves_pending_requests() {
        let gate = Arc::new(ApprovalGate::new(Duration::from_secs(5)));
        let host =
            ApprovalHost::start_with(gate.clone(), ApproveMode::Auto, std::env::temp_dir(), false);
        let pending = gate.request("write_file", "{}".into(), RiskLevel::Medium);
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            match gate.outcome(&pending.id) {
                crate::guard::gateway::ApprovalOutcome::Pending => {
                    std::thread::sleep(Duration::from_millis(20))
                }
                other => {
                    assert_eq!(other, crate::guard::gateway::ApprovalOutcome::Approved);
                    drop(host);
                    return;
                }
            }
        }
        drop(host);
        panic!("auto 模式未在 5s 内批准 pending");
    }

    /// never 模式不安装宿主，pending 保持原样（无宿主语义由工具回路按拒绝处理）。
    #[test]
    fn never_mode_does_not_touch_pending() {
        let gate = Arc::new(ApprovalGate::new(Duration::from_secs(5)));
        let host = ApprovalHost::start_with(
            gate.clone(),
            ApproveMode::Never,
            std::env::temp_dir(),
            false,
        );
        let pending = gate.request("write_file", "{}".into(), RiskLevel::Medium);
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(
            gate.outcome(&pending.id),
            crate::guard::gateway::ApprovalOutcome::Pending,
            "never 不得替用户批准"
        );
        assert_eq!(host.mode(), ApproveMode::Never);
    }
}
