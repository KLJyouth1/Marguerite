//! 「接上电」验收：真实回合里的 MCP 按需激活 / 进程复用 / 伪就绪反例。
//!
//! 这些用例刻意不 mock 宿主层：每个用例真起一个 Python stdio server，
//! 用 **PID 与 `initialize` 计数**（而不是墙钟）证明复用与按需开启。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::*;
use crate::mcp::activation::{DetachReason, TrimReason};
use crate::mcp::client::McpClient;
use crate::mcp::host::HostManager;
use crate::persistence::config::McpServerConfig;

fn python() -> String {
    for candidate in ["python", "python3", "py"] {
        let ok = Command::new(candidate)
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|status| status.success())
            .unwrap_or(false);
        if ok {
            return candidate.to_string();
        }
    }
    panic!("找不到 python：MCP 真实回合用例需要一个能跑 stdio server 的解释器");
}

/// 假 MCP server：声明 `count` 个工具（描述里带 PID），`boom` 的调用恒返回 `isError`。
fn write_fake_server(tag: &str, count: usize) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "marguerite-activation-{tag}-{}-{}.py",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let script = r#"import json, os, sys

TOOLS = [
    {"name": "tool_%02d" % i,
     "description": "pid=%d tool %02d" % (os.getpid(), i),
     "input_schema": {"type": "object", "properties": {}}}
    for i in range(@COUNT@)
]
TOOLS.append({"name": "boom", "description": "always fails",
              "input_schema": {"type": "object", "properties": {}}})

for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    try:
        msg = json.loads(line)
    except Exception:
        continue
    rid = msg.get("id")
    if rid is None:
        continue
    method = msg.get("method")
    if method == "initialize":
        reply = {"protocolVersion": "2025-06-18", "capabilities": {"tools": {}},
                 "serverInfo": {"name": "fake", "version": "0"}}
    elif method == "tools/list":
        reply = {"tools": TOOLS}
    elif method == "tools/call":
        name = msg.get("params", {}).get("name")
        if name == "boom":
            reply = {"content": [{"type": "text", "text": "boom"}], "isError": True}
        else:
            reply = {"content": [{"type": "text", "text": "pid=%d" % os.getpid()}],
                     "isError": False}
    else:
        sys.stdout.write(json.dumps({"jsonrpc": "2.0", "id": rid,
            "error": {"code": -32601, "message": method}}) + "\n")
        sys.stdout.flush()
        continue
    sys.stdout.write(json.dumps({"jsonrpc": "2.0", "id": rid, "result": reply}) + "\n")
    sys.stdout.flush()
"#
    .replace("@COUNT@", &count.to_string());
    std::fs::write(&path, script).unwrap();
    path
}

fn server(name: &str, script: &Path) -> McpServerConfig {
    McpServerConfig {
        name: name.to_string(),
        command: python(),
        args: vec![script.to_string_lossy().to_string()],
        env: HashMap::new(),
        url: None,
        enabled: true,
        dsn: None,
        secret_env: Vec::new(),
        bearer_token_env: None,
        bearer_token_ref: None,
    }
}

fn config_with(servers: Vec<McpServerConfig>) -> Config {
    let mut config = Config::default();
    config.mcp.servers = servers;
    config
}

fn workspace(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "marguerite-activation-ws-{tag}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn endpoint_of(server: &McpServerConfig) -> String {
    // 与生产同一口径：配置键参与端点身份。
    McpClient::new_stdio_scoped(
        &server.name,
        &server.command,
        &server.args,
        server.env.clone(),
    )
    .endpoint_identity()
}

fn report_lines(workspace: &Path, session: &str) -> Vec<serde_json::Value> {
    let path = workspace
        .join("mcp")
        .join("activation")
        .join(format!("{session}.jsonl"));
    let content = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("激活记录 {} 不可读: {e}", path.display()));
    content
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn now_stamp() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// 把「本轮证据」打成一行：PID / initialize 计数 / 谁没被连 / 五类计数。
/// 断言才是判据，这些打印只是给人看的对账材料（`--nocapture` 可见）。
fn print_turn(
    round: &str,
    report: &crate::mcp::activation::ActivationReport,
    hosts: &[(String, String)],
) {
    let hosts: Vec<String> = hosts
        .iter()
        .map(
            |(server, endpoint)| match HostManager::global().status(endpoint) {
                Some(status) => format!(
                    "{server}: pid={:?} initializeCount={} ready={}",
                    status.pid, status.initialize_count, status.ready
                ),
                None => format!("{server}: <未拉起>"),
            },
        )
        .collect();
    let detached: Vec<String> = report
        .detached
        .iter()
        .map(|d| format!("{}={:?}", d.server, d.reason))
        .collect();
    eprintln!("[{round}] ts={}", now_stamp());
    eprintln!(
        "[{round}] enabled={:?} injected={} trimmed={} missedAdv={} unmeasured={:?}",
        report.enabled,
        report.injected.len(),
        report.trimmed.len(),
        report.missed_advertisement.len(),
        report.unmeasured
    );
    eprintln!("[{round}] hosts: {}", hosts.join(" | "));
    eprintln!("[{round}] detached: {}", detached.join(" | "));
}

/// 真实回合：只有命中的 server 被连接，单台注入 ≤8，五类记录随会话落盘。
#[tokio::test]
async fn real_turn_activates_only_matched_server_and_persists_record() {
    let excel_script = write_fake_server("excel", 12);
    let word_script = write_fake_server("word", 12);
    let excel = server("excel", &excel_script);
    let word = server("word", &word_script);
    let excel_endpoint = endpoint_of(&excel);
    let word_endpoint = endpoint_of(&word);
    let ws = workspace("turn");

    let mut orchestrator =
        Orchestrator::new_with_workspace(config_with(vec![excel, word]), ws.clone());
    // 装配阶段不得连接（否则「不用的服务不 initialize」无从谈起）。
    assert!(HostManager::global().status(&excel_endpoint).is_none());
    assert!(HostManager::global().status(&word_endpoint).is_none());

    orchestrator
        .activate_mcp_for_turn("把这个季度的销售明细 .xlsx 按区域汇总并算占比", "sess-turn")
        .await;

    let report = orchestrator
        .last_mcp_activation()
        .expect("真实回合必须产出激活报告");
    print_turn(
        "turn/one",
        report,
        &[
            ("excel".to_string(), excel_endpoint.clone()),
            ("word".to_string(), word_endpoint.clone()),
        ],
    );
    assert_eq!(report.enabled, vec!["excel".to_string()]);
    // 单台 ≤ 8：假 server 声明 12 个 tool_* + 1 个 boom = 13 个，只注入 8 个，
    // 其余 5 个带 OverBudget 记账（数字来自实际声明面，不是手算的想象值）。
    assert_eq!(report.injected.len(), 8, "单台每轮最多注入 8 个工具");
    assert_eq!(
        report
            .trimmed
            .iter()
            .filter(|t| t.reason == TrimReason::OverBudget)
            .count(),
        5
    );
    // 未命中的 word：显式 detach（不是静默消失），且**从未被拉起**。
    let word_detach = report
        .detached
        .iter()
        .find(|d| d.server == "word")
        .expect("未命中的 server 必须留 detach 记录");
    assert_eq!(word_detach.reason, DetachReason::NotMatchedRetrieval);
    assert!(
        HostManager::global().status(&word_endpoint).is_none(),
        "不用的服务不得 initialize（宿主里不应有进程记录）"
    );

    // 宿主证据：Excel 进程 PID + initialize 恰好 1 次。
    let status = HostManager::global()
        .status(&excel_endpoint)
        .expect("命中的 server 必须已拉起");
    assert!(status.ready);
    assert_eq!(status.initialize_count, 1);
    assert!(status.pid.is_some());

    // 工具面真的只剩 8 个 MCP 工具（不是报告里写了、注入面没变）。
    let visible: Vec<String> = orchestrator
        .tool_registry
        .describe_mcp_tools()
        .into_iter()
        .map(|(name, _, _)| name)
        .collect();
    assert_eq!(visible.len(), 8, "注入面必须与报告的 injected 一致");
    assert!(visible.iter().all(|name| name.starts_with("tool_")));

    // 五类记录 + PID 证据落盘。
    let lines = report_lines(&ws, "sess-turn");
    eprintln!(
        "[persist] path={} lines={} keys={:?}",
        ws.join("mcp")
            .join("activation")
            .join("sess-turn.jsonl")
            .display(),
        lines.len(),
        lines[0]["report"]
            .as_object()
            .map(|o| o.keys().cloned().collect::<Vec<_>>())
            .unwrap_or_default()
    );
    assert_eq!(lines.len(), 1);
    let line = &lines[0];
    let record = &line["report"];
    assert!(record["enabled"].is_array());
    assert!(record["detached"].is_array());
    assert!(record["trimmed"].is_array());
    assert!(record["missedAdvertisement"].is_array());
    assert!(record["unmeasured"].is_array());
    assert_eq!(
        line["hosts"][0]["pid"].as_u64().map(|pid| pid as u32),
        status.pid
    );
    assert_eq!(line["hosts"][0]["initializeCount"], 1);

    HostManager::global().shutdown(&excel_endpoint);
    HostManager::global().shutdown(&word_endpoint);
}

/// 连续两轮（两个 Orchestrator）：复用同一个进程，`initialize` 仍为 1。
#[tokio::test]
async fn two_turns_reuse_same_process() {
    let script = write_fake_server("reuse", 3);
    let excel = server("excel", &script);
    let endpoint = endpoint_of(&excel);
    let ws = workspace("reuse");

    let mut first = Orchestrator::new_with_workspace(config_with(vec![excel.clone()]), ws.clone());
    first
        .activate_mcp_for_turn("汇总 .xlsx 报表", "sess-reuse")
        .await;
    let pid_first = HostManager::global()
        .status(&endpoint)
        .and_then(|status| status.pid)
        .expect("第一轮必须拉起进程");
    print_turn(
        "reuse/round-1",
        first.last_mcp_activation().unwrap(),
        &[("excel".to_string(), endpoint.clone())],
    );

    let mut second = Orchestrator::new_with_workspace(config_with(vec![excel]), ws.clone());
    second
        .activate_mcp_for_turn("再汇总一次 .xlsx 报表", "sess-reuse")
        .await;
    let status = HostManager::global()
        .status(&endpoint)
        .expect("第二轮应复用现有进程");
    print_turn(
        "reuse/round-2",
        second.last_mcp_activation().unwrap(),
        &[("excel".to_string(), endpoint.clone())],
    );
    assert_eq!(status.pid, Some(pid_first), "两轮之间必须复用同一个 PID");
    assert_eq!(status.initialize_count, 1, "复用不得重新 initialize");
    assert!(second
        .last_mcp_activation()
        .unwrap()
        .enabled
        .contains(&"excel".to_string()));

    let lines = report_lines(&ws, "sess-reuse");
    assert_eq!(lines.len(), 2);
    let pid_line =
        |line: &serde_json::Value| line["hosts"][0]["pid"].as_u64().map(|pid| pid as u32);
    assert_eq!(pid_line(&lines[0]), Some(pid_first));
    assert_eq!(pid_line(&lines[1]), Some(pid_first), "第二轮记录同一 PID");

    HostManager::global().shutdown(&endpoint);
}

/// 真实回合：多台命中时单轮注入总量卡在 40，被挤掉的那台必须留 `missedAdvertisement`。
#[tokio::test]
async fn real_turn_caps_total_injected_tools_at_forty() {
    let names = [
        "excel",
        "chrome-devtools",
        "playwright",
        "filesystem",
        "git",
        "memory",
        "sqlite",
    ];
    // 七台共用同一份脚本 + 同一条命令行：只有配置键不同。
    // 这正是旧身份口径会串台的场景 —— 现在必须各自独立进程。
    let script = write_fake_server("budget", 10);
    let servers: Vec<McpServerConfig> = names.iter().map(|name| server(name, &script)).collect();
    let endpoints: Vec<(String, String)> = servers
        .iter()
        .map(|s| (s.name.clone(), endpoint_of(s)))
        .collect();
    assert_eq!(
        endpoints
            .iter()
            .map(|(_, ep)| ep)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        names.len(),
        "不同配置键必须得到不同端点"
    );
    let ws = workspace("budget");

    let mut orchestrator = Orchestrator::new_with_workspace(config_with(servers), ws.clone());
    orchestrator
        .activate_mcp_for_turn(
            "把 .xlsx 汇总后让浏览器截图页面，读取目录文件并用 git 提交分支，记住这些记忆，再查 sqlite 数据库的表结构",
            "sess-budget",
        )
        .await;

    let report = orchestrator.last_mcp_activation().unwrap();
    print_turn("budget", report, &endpoints);
    // 七台同命令行、不同配置键：必须是七个进程，且各自只 initialize 一次。
    let mut pids = std::collections::BTreeSet::new();
    let mut spawned = 0;
    for (name, ep) in &endpoints {
        if let Some(status) = HostManager::global().status(ep) {
            spawned += 1;
            assert_eq!(status.initialize_count, 1, "{name} 只许 initialize 一次");
            if let Some(pid) = status.pid {
                assert!(
                    pids.insert(pid),
                    "{name} 与其他 server 共用了子进程 pid={pid}"
                );
            }
        }
    }
    assert_eq!(spawned, names.len(), "命中的七台都必须拉起");
    assert_eq!(pids.len(), names.len(), "七台必须是七个独立进程");
    assert_eq!(
        report.injected.len(),
        40,
        "单轮注入总量必须卡在 40，实际 {}",
        report.injected.len()
    );
    let visible = orchestrator.tool_registry.describe_mcp_tools();
    assert_eq!(visible.len(), 40, "真实注入面必须与报告的 40 一致");

    // 被预算挤掉的 server：不是静默消失，而是 `missedAdvertisement(OverBudget)` + 逐条 `trimmed(OverBudget)`。
    let starved: Vec<_> = report
        .missed_advertisement
        .iter()
        .filter(|m| m.reason == TrimReason::OverBudget && m.advertised > 0 && m.exposed == 0)
        .collect();
    assert!(
        !starved.is_empty(),
        "预算挤掉整台 server 时必须留 missedAdvertisement: {report:?}"
    );
    for entry in &starved {
        assert!(
            report
                .trimmed
                .iter()
                .any(|t| t.server == entry.server && t.reason == TrimReason::OverBudget),
            "{} 的工具必须逐条留 OverBudget 记录",
            entry.server
        );
    }

    for (_, endpoint) in &endpoints {
        HostManager::global().shutdown(endpoint);
    }
}

/// 反例：握手/`tools/list` 都通、`tools/call` 返回 `isError` → 下一轮不得进 `enabled`。
#[tokio::test]
async fn ready_but_failing_tool_call_is_not_enabled_next_turn() {
    let script = write_fake_server("demy", 3);
    let excel = server("excel", &script);
    let endpoint = endpoint_of(&excel);
    let ws = workspace("demy");

    let mut orchestrator = Orchestrator::new_with_workspace(config_with(vec![excel]), ws.clone());
    orchestrator
        .activate_mcp_for_turn("汇总 .xlsx 报表", "sess-demy")
        .await;
    print_turn(
        "demy/round-1",
        orchestrator.last_mcp_activation().unwrap(),
        &[("excel".to_string(), endpoint.clone())],
    );
    assert_eq!(
        orchestrator.last_mcp_activation().unwrap().enabled,
        vec!["excel".to_string()],
        "先证明这台确实被判为就绪"
    );

    // 真实调用失败：isError=true（`fake_ready_server.py` 的同款伪就绪）。
    let client = orchestrator.mcp_servers[0].client.clone();
    let result = client
        .call_tool("boom", &HashMap::new())
        .await
        .expect("协议层成功，业务层 isError");
    assert!(result.is_error);
    let host = HostManager::global().status(&endpoint).unwrap();
    assert!(!host.ready, "tools/call 失败后不得再报就绪");

    // 下一轮：它只能出现在 detached(ServerNotReady)，绝不能进 enabled。
    orchestrator
        .activate_mcp_for_turn("再汇总一次 .xlsx 报表", "sess-demy")
        .await;
    let report = orchestrator.last_mcp_activation().unwrap();
    print_turn(
        "demy/round-2",
        report,
        &[("excel".to_string(), endpoint.clone())],
    );
    assert!(
        !report.enabled.contains(&"excel".to_string()),
        "伪就绪的 server 不得进入 enabled: {:?}",
        report.enabled
    );
    let detached = report
        .detached
        .iter()
        .find(|d| d.server == "excel")
        .expect("必须留下 detach 记录");
    assert_eq!(detached.reason, DetachReason::ServerNotReady);
    assert!(
        detached.detail.contains("isError") || detached.detail.contains("熔断"),
        "detail 必须能追到真实失败原因: {}",
        detached.detail
    );

    let visible = orchestrator.tool_registry.describe_mcp_tools();
    assert!(visible.is_empty(), "未就绪的 server 一个工具都不许注入");

    HostManager::global().shutdown(&endpoint);
}
