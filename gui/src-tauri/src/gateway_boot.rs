//! 桌面壳网关启动失败的可测状态模型与原生错误页。
//!
//! 这里不直接发网络请求：`lib.rs` 采集 `/api/health`、`/control/` 与端口占用
//! 事实，本模块只负责分类、恢复决策和 HTML。只有健康检查与真实控制台入口都
//! 成功时才允许进入主界面，避免 TCP 可连或 HTTP 200 兜底页被当成在线。

/// 错误页重新检测动作；由 `lib.rs` 的自定义协议接入。
pub const RETRY_PATH: &str = "/retry-gateway";
/// 重启桌面壳动作；由 `lib.rs` 的自定义协议接入。
pub const RESTART_PATH: &str = "/restart-app";
/// 等待/错误状态页地址；未确认就绪时 splash 的「进入控制台」也落到这里。
pub const STATUS_URL: &str = "http://marguerite-control.localhost/gateway-status";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FailureKind {
    /// 端口未监听，内嵌网关没有起来或已经退出。
    NotRunning,
    /// 端口上是明确的其它程序，不能附着。
    PortConflict,
    /// 端口有响应，但本产品健康检查失败，或响应无法证明网关健康。
    HealthFailed,
    /// 健康检查通过，但 `/control/` 不是可用的真实控制台。
    ControlUnavailable,
}

impl FailureKind {
    pub fn code(&self) -> &'static str {
        match self {
            Self::NotRunning => "gateway_not_running",
            Self::PortConflict => "port_conflict",
            Self::HealthFailed => "health_check_failed",
            Self::ControlUnavailable => "control_unavailable",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HealthEvidence {
    Healthy { version: String },
    Foreign { detail: String },
    Unhealthy { detail: String },
    Unreachable { detail: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlEvidence {
    Ready,
    FallbackPage { status: u16 },
    HttpStatus { status: u16 },
    Unreachable { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub port: u16,
    /// TCP 能连上目标端口；用于区分「没启动」与「端口被占但健康失败」。
    pub port_open: bool,
    pub health: HealthEvidence,
    pub control: ControlEvidence,
    pub webui_missing: bool,
    pub webui_candidates: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatewayFailure {
    pub kind: FailureKind,
    pub title: String,
    pub summary: String,
    pub hint: String,
    pub technical: String,
}

fn html_escape(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn failure(
    kind: FailureKind,
    title: &str,
    summary: String,
    hint: String,
    technical: String,
) -> GatewayFailure {
    GatewayFailure {
        kind,
        title: title.to_string(),
        summary,
        hint,
        technical,
    }
}

/// 只有 `Healthy + ControlEvidence::Ready` 返回 `None`。
pub fn classify_failure(snapshot: &Snapshot) -> Option<GatewayFailure> {
    let port = snapshot.port;
    match &snapshot.health {
        HealthEvidence::Foreign { detail } => {
            return Some(failure(
                FailureKind::PortConflict,
                "网关端口被其它程序占用",
                format!(
                    "127.0.0.1:{port} 上有程序响应，但没有通过 Marguerite 的健康检查，不能作为本产品网关附着。"
                ),
                format!(
                    "请先确认并处理占用 127.0.0.1:{port} 的程序，然后点「重新检测」；也可设置 {}=<空闲端口> 后重启桌面壳。\n\
                     查询占用者：netstat -ano | findstr :{port}",
                    "MARGUERITE_GATEWAY_PORT"
                ),
                detail.clone(),
            ));
        }
        HealthEvidence::Unreachable { detail } if !snapshot.port_open => {
            let control_note = match &snapshot.control {
                ControlEvidence::Ready => {
                    "控制页曾返回成功，但健康检查无法连接；不能据此判定可用。"
                }
                _ => "目标端口没有接受连接，内嵌网关可能尚未启动或已经退出。",
            };
            return Some(failure(
                FailureKind::NotRunning,
                "网关尚未启动",
                format!("无法连接 127.0.0.1:{port}：{control_note}"),
                "请点「重新检测」；若网关已经退出或多次检测仍未启动，请点「重启桌面壳并重试」。\n\
                 重启不会删除会话或设置；不要反复启动多个 Marguerite 实例。"
                    .to_string(),
                detail.clone(),
            ));
        }
        HealthEvidence::Unhealthy { detail } => {
            return Some(failure(
                FailureKind::HealthFailed,
                "网关健康检查未通过",
                format!(
                    "127.0.0.1:{port} 可以连接，但 /api/health 未证明网关已就绪；主界面不会冒充可用。"
                ),
                "请等待网关完成启动后点「重新检测」。若持续失败，请查看网关日志；端口上若是旧版或异常进程，请先处理该进程。"
                    .to_string(),
                detail.clone(),
            ));
        }
        HealthEvidence::Unreachable { detail } => {
            return Some(failure(
                FailureKind::HealthFailed,
                "网关健康检查失败",
                format!(
                    "127.0.0.1:{port} 的端口可以连接，但无法取得有效的 /api/health 响应。"
                ),
                "这不是「网关未启动」的充分证据，也不会被当成健康实例附着。请重新检测；持续失败时检查端口上的进程与网关日志。"
                    .to_string(),
                detail.clone(),
            ));
        }
        HealthEvidence::Healthy { .. } => {}
    }

    if let ControlEvidence::Ready = snapshot.control {
        return None;
    }

    let (status, reason) = match &snapshot.control {
        ControlEvidence::Ready => unreachable!("ready handled above"),
        ControlEvidence::FallbackPage { status } => (
            Some(*status),
            "网关返回了「控制台产物缺失」诊断页".to_string(),
        ),
        ControlEvidence::HttpStatus { status } => (
            Some(*status),
            format!("GET /control/ 返回 HTTP {status}，期望 200"),
        ),
        ControlEvidence::Unreachable { reason } => (None, reason.clone()),
    };
    let mut hint = String::new();
    if snapshot.webui_missing || matches!(snapshot.control, ControlEvidence::FallbackPage { .. }) {
        hint.push_str("未找到可用的 webui/dist。已探测以下目录：\n");
        if snapshot.webui_candidates.is_empty() {
            hint.push_str("  （附着网关的产物目录由该网关进程管理，壳未取得本地候选路径）\n");
        } else {
            for candidate in &snapshot.webui_candidates {
                hint.push_str("  - ");
                hint.push_str(candidate);
                hint.push('\n');
            }
        }
        hint.push_str(
            "请把 webui/dist 放到 exe 同级目录，或设置 MARGUERITE_WEBUI_DIST=<绝对路径>；源码运行时可在 webui/ 执行 npm run build。",
        );
    } else {
        hint.push_str(
            "健康检查已通过，但真实控制台入口尚不可用。请确认 /control/ 返回完整页面而不是错误页；修复后点「重新检测」。",
        );
    }
    Some(failure(
        FailureKind::ControlUnavailable,
        "控制台界面尚未可用",
        format!(
            "网关健康，但控制台入口未通过检查（{}{reason}）。",
            status
                .map(|code| format!("HTTP {code}，"))
                .unwrap_or_default()
        ),
        hint,
        format!(
            "control_probe={reason}; webui_missing={}",
            snapshot.webui_missing
        ),
    ))
}

/// 恢复循环的唯一导航闸门。同一轮恢复中不得重复 `navigate`。
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RecoveryMachine {
    navigated: bool,
    attempts: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryAction {
    Wait,
    Navigate,
    AlreadyNavigated,
}

impl RecoveryMachine {
    pub fn observe(&mut self, failure: Option<&GatewayFailure>) -> RecoveryAction {
        if failure.is_some() || self.navigated {
            return if self.navigated {
                RecoveryAction::AlreadyNavigated
            } else {
                RecoveryAction::Wait
            };
        }
        self.navigated = true;
        RecoveryAction::Navigate
    }

    pub fn request_retry(&mut self) {
        self.attempts = self.attempts.saturating_add(1);
    }

    pub fn attempts(&self) -> u32 {
        self.attempts
    }

    /// `navigate` 调用失败时允许下一轮重试；不把「已判定健康」误记成「已进入界面」。
    pub fn reset_navigation_after_failed_navigate(&mut self) {
        self.navigated = false;
    }
}

/// splash 人工入口也不能绕过就绪证据。
pub fn entry_url(confirmed_ready: bool, control_url: &str) -> String {
    if confirmed_ready {
        control_url.to_string()
    } else {
        STATUS_URL.to_string()
    }
}

pub fn render_failure_page(failure: &GatewayFailure, attempt: u32) -> String {
    let title = html_escape(&failure.title);
    let summary = html_escape(&failure.summary);
    let hint = html_escape(&failure.hint);
    let technical = html_escape(&failure.technical);
    let kind = html_escape(failure.kind.code());
    format!(
        r#"<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title} · Marguerite</title>
<style>
:root {{ color-scheme: dark; font-family: "Segoe UI", "Microsoft YaHei", sans-serif; }}
body {{ margin: 0; min-height: 100vh; display: grid; place-items: center; background: #0b0e14; color: #f2f5fb; }}
main {{ width: min(720px, calc(100vw - 48px)); padding: 32px; border: 1px solid #293449; border-radius: 14px; background: #111827; }}
h1 {{ margin: 0 0 16px; font-size: 22px; }}
p {{ line-height: 1.7; color: #c5d0e0; white-space: pre-wrap; }}
.hint {{ color: #a9b8cc; }}
.actions {{ display: flex; flex-wrap: wrap; gap: 12px; margin: 24px 0; }}
a {{ display: inline-block; padding: 10px 18px; border: 1px solid #60a5fa; border-radius: 8px; color: #f2f5fb; text-decoration: none; }}
a.secondary {{ border-color: #64748b; }}
a:focus-visible, summary:focus-visible {{ outline: 3px solid #93c5fd; outline-offset: 3px; }}
details {{ margin-top: 18px; color: #a9b8cc; }}
pre {{ overflow: auto; white-space: pre-wrap; word-break: break-word; }}
.status {{ font-size: 12px; color: #8fa1b8; }}
</style>
</head>
<body data-failure-kind="{kind}">
<main role="alert" aria-labelledby="gateway-error-title">
<h1 id="gateway-error-title">{title}</h1>
<p>{summary}</p>
<p class="hint">{hint}</p>
<p class="status">第 {attempt} 次检测；网关恢复后会自动进入可用界面。</p>
<div class="actions">
<a id="retry-gateway" href="http://marguerite-control.localhost{RETRY_PATH}">重新检测</a>
<a class="secondary" id="restart-app" href="http://marguerite-control.localhost{RESTART_PATH}">重启桌面壳并重试</a>
</div>
<details><summary>技术详情</summary><pre>{technical}</pre></details>
</main>
</body>
</html>"#
    )
}

pub fn render_waiting_page() -> &'static str {
    "<!doctype html><html lang=\"zh-CN\"><meta charset=\"utf-8\"><title>等待网关</title><body><h1>正在等待网关就绪</h1><p>健康检查与控制台入口确认可用后，会自动进入 Marguerite。</p></body></html>"
}

pub fn render_retry_page(attempt: u32) -> String {
    format!(
        "<!doctype html><html lang=\"zh-CN\"><meta charset=\"utf-8\"><title>重新检测</title><body><h1>正在重新检测网关</h1><p>第 {attempt} 次手动重试；恢复后自动进入控制台。</p></body></html>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn healthy() -> HealthEvidence {
        HealthEvidence::Healthy {
            version: "0.2.25".into(),
        }
    }

    fn snapshot(health: HealthEvidence, control: ControlEvidence) -> Snapshot {
        Snapshot {
            port: 18790,
            port_open: true,
            health,
            control,
            webui_missing: false,
            webui_candidates: vec!["C:/app/webui/dist".into()],
        }
    }

    #[test]
    fn distinguishes_not_running_conflict_unhealthy_and_control_failure() {
        let mut not_running = snapshot(
            HealthEvidence::Unreachable {
                detail: "connection refused".into(),
            },
            ControlEvidence::Unreachable {
                reason: "connection refused".into(),
            },
        );
        not_running.port_open = false;
        assert_eq!(
            classify_failure(&not_running).map(|f| f.kind),
            Some(FailureKind::NotRunning)
        );

        let foreign = snapshot(
            HealthEvidence::Foreign {
                detail: "missing engine=rust".into(),
            },
            ControlEvidence::HttpStatus { status: 404 },
        );
        let failure = classify_failure(&foreign).expect("foreign must fail");
        assert_eq!(failure.kind, FailureKind::PortConflict);
        assert!(failure.hint.contains("netstat"));
        assert!(!failure.summary.contains("网关未启动"));

        let unhealthy = snapshot(
            HealthEvidence::Unhealthy {
                detail: "HTTP 503 status=degraded".into(),
            },
            ControlEvidence::HttpStatus { status: 503 },
        );
        assert_eq!(
            classify_failure(&unhealthy).map(|f| f.kind),
            Some(FailureKind::HealthFailed)
        );

        let no_health_but_open = snapshot(
            HealthEvidence::Unreachable {
                detail: "timed out".into(),
            },
            ControlEvidence::Unreachable {
                reason: "timed out".into(),
            },
        );
        assert_eq!(
            classify_failure(&no_health_but_open).map(|f| f.kind),
            Some(FailureKind::HealthFailed)
        );

        let control = snapshot(healthy(), ControlEvidence::HttpStatus { status: 404 });
        let failure = classify_failure(&control).expect("404 must fail");
        assert_eq!(failure.kind, FailureKind::ControlUnavailable);
        assert!(failure.summary.contains("404"));

        let missing = snapshot(healthy(), ControlEvidence::FallbackPage { status: 503 });
        let failure = classify_failure(&missing).expect("fallback must fail");
        assert_eq!(failure.kind, FailureKind::ControlUnavailable);
        assert!(failure.hint.contains("C:/app/webui/dist"));
        assert!(failure.hint.contains("MARGUERITE_WEBUI_DIST"));
    }

    #[test]
    fn only_health_and_real_control_are_ready() {
        assert!(classify_failure(&snapshot(healthy(), ControlEvidence::Ready)).is_none());
        assert!(classify_failure(&snapshot(
            healthy(),
            ControlEvidence::FallbackPage { status: 200 },
        ))
        .is_some());
        assert!(classify_failure(&snapshot(
            HealthEvidence::Unhealthy {
                detail: "status=starting".into()
            },
            ControlEvidence::Ready,
        ))
        .is_some());
    }

    #[test]
    fn recovery_navigates_once_after_failure_clears() {
        let mut recovery = RecoveryMachine::default();
        let failed = classify_failure(&snapshot(
            healthy(),
            ControlEvidence::HttpStatus { status: 500 },
        ));
        assert_eq!(recovery.observe(failed.as_ref()), RecoveryAction::Wait);
        recovery.request_retry();
        assert_eq!(recovery.attempts(), 1);
        recovery.request_retry();
        assert_eq!(recovery.attempts(), 2);
        assert_eq!(recovery.observe(None), RecoveryAction::Navigate);
        assert_eq!(recovery.observe(None), RecoveryAction::AlreadyNavigated);
        assert_eq!(recovery.attempts(), 2);
        recovery.reset_navigation_after_failed_navigate();
        assert_eq!(recovery.observe(None), RecoveryAction::Navigate);
    }

    #[test]
    fn error_page_has_distinguishable_retry_restart_and_escaped_details() {
        let failure = classify_failure(&snapshot(
            HealthEvidence::Foreign {
                detail: "<script>alert(1)</script>".into(),
            },
            ControlEvidence::Unreachable { reason: "x".into() },
        ))
        .unwrap();
        let page = render_failure_page(&failure, 3);
        assert!(page.contains("data-failure-kind=\"port_conflict\""));
        assert!(page.contains(RETRY_PATH));
        assert!(page.contains(RESTART_PATH));
        assert!(page.contains("自动"));
        assert!(!page.contains("<script>alert(1)</script>"));
        assert!(page.contains("&lt;script&gt;"));
        assert!(page.contains("第 3 次"));
        assert!(!page.contains("在线"));
    }

    #[test]
    fn manual_entry_is_gated_until_ready() {
        let url = "http://localhost:18791/control/";
        assert_eq!(entry_url(true, url), url);
        assert_eq!(entry_url(false, url), STATUS_URL);
    }

    #[test]
    fn production_wiring_and_existing_shell_contracts_remain_present() {
        let source = include_str!("lib.rs");
        for token in [
            "gateway_boot::classify_failure",
            "gateway_boot::render_failure_page",
            "gateway_boot::entry_url",
            "gateway_boot::RETRY_PATH",
            "gateway_boot::RESTART_PATH",
            "path.starts_with(gateway_boot::RETRY_PATH)",
            "path.starts_with(gateway_boot::RESTART_PATH)",
            "path.starts_with(\"/gateway-status\")",
            "spawn_gateway_recovery",
            "tauri_plugin_single_instance::init",
            "install_shell_chrome(app)",
            "win.unminimize()",
            "win.show()",
            "win.set_focus()",
        ] {
            assert!(source.contains(token), "生产接线缺少 {token}");
        }
        assert!(!source.contains("0.0.0.0"), "壳不得新增公网/局域网监听地址");
    }
}
