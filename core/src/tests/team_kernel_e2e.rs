//! 编队内核端到端场景证据（五场景 + 真实执行回路）。
//!
//! 这些用例刻意打印**真实事件序列**（`team.*` 的 kind 顺序），而不是只断言结构。
//! 其中真实执行用本地 mock provider（HTTP 402 环境下无法调真实模型），
//! 但模型请求 → 子代理 → 工具 → 证据的链路是真实运行的。

use std::collections::{BTreeMap, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;

use crate::domain::AgentMode;
use crate::governance::completion_gate::VerificationStatus;
use crate::governance::independent_review::{
    replay_artifacts, settle_with_review, ReviewOutcome, ReviewPacket,
};
use crate::governance::quality_metrics::CostMetrics;
use crate::governance::settlement::{settle_turn, TURN_ARTIFACT_CRITERION};
use crate::governance::task_contract::{EvidenceRecord, TaskStatus};
use crate::mcp::registry::ToolRegistry;
use crate::model::router::ModelRouter;
use crate::persistence::config::{Config, ModelConfig};
use crate::team::bridge::{self, BridgeRequest, BridgeTask, TeamPlan};
use crate::team::dag::{DagNode, NodeOutcome, NodeState};
use crate::team::executor::{AsyncNodeExecutor, NodeExecution, RunReport, TeamRunner};
use crate::team::formation::RolePlan;
use crate::team::real_executor::SubAgentNodeExecutor;

/// 记录调用顺序、转述内容与并发区间的异步假执行器。
struct FakeAsync {
    script: Mutex<BTreeMap<String, VecDeque<NodeExecution>>>,
    calls: Mutex<Vec<String>>,
    relays: Mutex<BTreeMap<String, Vec<String>>>,
    spans: Mutex<Vec<(String, Instant, Instant)>>,
    delay: Duration,
}

impl FakeAsync {
    fn new(delay: Duration) -> Self {
        Self {
            script: Mutex::new(BTreeMap::new()),
            calls: Mutex::new(Vec::new()),
            relays: Mutex::new(BTreeMap::new()),
            spans: Mutex::new(Vec::new()),
            delay,
        }
    }

    fn script(mut self, id: &str, execution: NodeExecution) -> Self {
        self.script
            .get_mut()
            .unwrap()
            .entry(id.to_string())
            .or_default()
            .push_back(execution);
        self
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    fn relayed(&self, id: &str) -> Vec<String> {
        self.relays
            .lock()
            .unwrap()
            .get(id)
            .cloned()
            .unwrap_or_default()
    }

    fn spans(&self) -> Vec<(String, Instant, Instant)> {
        self.spans.lock().unwrap().clone()
    }
}

#[async_trait]
impl AsyncNodeExecutor for FakeAsync {
    async fn execute(&self, node: &DagNode, _role: &RolePlan, relayed: &[String]) -> NodeExecution {
        self.calls.lock().unwrap().push(node.id.clone());
        self.relays
            .lock()
            .unwrap()
            .insert(node.id.clone(), relayed.to_vec());
        let start = Instant::now();
        if !self.delay.is_zero() {
            tokio::time::sleep(self.delay).await;
        }
        let end = Instant::now();
        self.spans
            .lock()
            .unwrap()
            .push((node.id.clone(), start, end));
        self.script
            .lock()
            .unwrap()
            .get_mut(&node.id)
            .and_then(|queue| queue.pop_front())
            .unwrap_or_else(|| NodeExecution::failed(format!("节点 {} 无脚本", node.id)))
    }
}

fn done(output: &str, evidence: Vec<EvidenceRecord>) -> NodeExecution {
    NodeExecution {
        outcome: NodeOutcome::done(output, 1),
        evidence,
        tool_calls: 1,
        denials: 0,
        verified_artifacts: Vec::new(),
        tokens_used: None,
        cache_read_tokens: None,
        approval_id: None,
        approval_status: None,
    }
}

fn verified_hash(label: &str) -> EvidenceRecord {
    let mut record = EvidenceRecord::hash(
        TURN_ARTIFACT_CRITERION,
        "sha256",
        "deadbeefdeadbeef",
        Some("deadbeefdeadbeef"),
    );
    record.reference = format!("{label}:sha256");
    // 场景测试模拟「异体复核者已经重放过该工件」；执行器自证不会被算作已核验。
    record
        .with_origin(
            crate::governance::task_contract::EvidenceOrigin::independent_replay(
                "verifier:scenario",
                "worker-1",
                "scenario_replay",
            ),
        )
        .with_verification(VerificationStatus::Passed)
}

async fn run_fake(plan: TeamPlan, fake: &FakeAsync) -> RunReport {
    let TeamPlan {
        formation,
        spec,
        mut ledger,
        width,
        prompts: _,
        node_roles: _,
    } = plan;
    TeamRunner::new(&width)
        .with_session("team-e2e")
        .run_async(&formation, spec, fake, &mut ledger)
        .await
        .expect("场景应跑通")
}

fn kinds(report: &RunReport) -> Vec<&'static str> {
    report
        .events
        .iter()
        .map(|event| event.kind.as_str())
        .collect()
}

fn state(report: &RunReport, id: &str) -> NodeState {
    report
        .nodes
        .iter()
        .find(|node| node.id == id)
        .map(|node| node.state)
        .expect("报告里必须有该节点")
}

fn task(id: &str, label: &str, text: &str, deps: &[&str]) -> BridgeTask {
    // 缓存键只含消息、不含 mock URL；唯一角色标记防止跨用例命中别的 provider 的响应。
    let role_prompt = format!("你是{label}。[test-case:{}]", uuid::Uuid::new_v4().simple());
    BridgeTask::new(id, label, text, role_prompt)
        .with_deps(deps.iter().map(|dep| dep.to_string()).collect::<Vec<_>>())
}

#[tokio::test]
async fn scenario_simple_qa_events_and_no_evidence_terminal() {
    let request = BridgeRequest {
        goal: "解释一下闭包是什么".to_string(),
        strategy: AgentMode::Solo,
        tasks: Vec::new(),
    };
    let plan = bridge::plan(&request, Path::new(".")).expect("Solo 应可编译");
    let fake =
        FakeAsync::new(Duration::ZERO).script("answer", done("闭包是捕获环境的匿名函数", vec![]));
    let report = run_fake(plan, &fake).await;
    let sequence = kinds(&report);
    println!("[scenario-1 简单问答] events={sequence:?}");
    assert_eq!(
        &sequence[..4],
        &[
            "team.formation.created",
            "team.dispatch.decided",
            "team.node.dispatched",
            "team.node.completed"
        ],
        "事件序列必须按真实派发顺序"
    );
    assert!(sequence.contains(&"team.verdict.issued"));
    assert_eq!(report.nodes.len(), 1);
    assert_eq!(report.nodes[0].role, "lead");
    let settlement =
        settle_turn("s1", &report.evidence, 1, 0, 0, CostMetrics::default()).expect("应可结算");
    assert_eq!(
        settlement.status,
        TaskStatus::Blocked,
        "没有真实证据的问答不得被当成成功"
    );
    println!(
        "[scenario-1 终态] status={} verified={} tool_calls={} steps={}",
        settlement.status.as_str(),
        settlement.metrics.verified_evidence,
        report.tool_calls,
        settlement.metrics.steps
    );
}

#[tokio::test]
async fn scenario_single_file_fix_uses_relay_and_verified_evidence() {
    let request = BridgeRequest {
        goal: "修复 src/lib.rs 的空指针".to_string(),
        strategy: AgentMode::ExpertTeam,
        tasks: vec![
            task("t1", "检查", "检查 src/lib.rs 的当前实现", &[]),
            task("t2", "编码实现", "修复 src/lib.rs 并写入文件", &["检查"]),
            task("t3", "测试", "验证 src/lib.rs 的修复结果", &["编码实现"]),
        ],
    };
    let plan = bridge::plan(&request, Path::new(".")).expect("专家团队应可编译");
    let fake = FakeAsync::new(Duration::ZERO)
        .script("t1", done("现状：空指针出现在第 12 行", vec![]))
        .script(
            "t2",
            done("已修复并写入", vec![verified_hash("src/lib.rs")]),
        )
        .script("t3", done("验证通过", vec![]));
    let report = run_fake(plan, &fake).await;
    println!("[scenario-2 单文件修复] events={:?}", kinds(&report));
    assert_eq!(report.batches.len(), 3, "依赖链必须逐段执行");
    assert_eq!(report.batches[0].dispatched, vec!["t1"]);
    assert_eq!(report.batches[1].dispatched, vec!["t2"]);
    assert_eq!(report.batches[2].dispatched, vec!["t3"]);
    assert_eq!(
        fake.relayed("t2"),
        vec!["现状：空指针出现在第 12 行".to_string()],
        "下游只能拿到主控转述的上游产出"
    );
    assert_eq!(fake.relayed("t3"), vec!["已修复并写入".to_string()]);
    let settlement = settle_turn(
        "s2",
        &report.evidence,
        report.tool_calls,
        0,
        0,
        CostMetrics::default(),
    )
    .expect("应可结算");
    assert_eq!(settlement.status, TaskStatus::DoneVerified);
    println!(
        "[scenario-2 终态] status={} evidence={} verified={} tool_calls={} steps={}",
        settlement.status.as_str(),
        settlement.metrics.total_evidence,
        settlement.metrics.verified_evidence,
        report.tool_calls,
        settlement.metrics.steps
    );
}

#[tokio::test]
async fn scenario_cross_module_parallel_is_really_parallel() {
    let request = BridgeRequest {
        goal: "并行修复两个模块".to_string(),
        strategy: AgentMode::ExpertTeam,
        tasks: vec![
            task("t1", "编码A", "实现 src/module_a/lib.rs", &[]),
            task("t2", "编码B", "实现 src/module_b/lib.rs", &[]),
        ],
    };
    let plan = bridge::plan(&request, Path::new(".")).expect("应可编译");
    let fake = FakeAsync::new(Duration::from_millis(40))
        .script(
            "t1",
            done("a done", vec![verified_hash("src/module_a/lib.rs")]),
        )
        .script(
            "t2",
            done("b done", vec![verified_hash("src/module_b/lib.rs")]),
        );
    let report = run_fake(plan, &fake).await;
    println!("[scenario-3 跨模块并行] events={:?}", kinds(&report));
    assert_eq!(report.batches[0].dispatched, vec!["t1", "t2"]);
    assert_eq!(report.batches[0].width, 2);
    assert!(
        report.batches[0].width_reason.contains("ready=2"),
        "宽度理由必须可复盘：{}",
        report.batches[0].width_reason
    );
    let spans = fake.spans();
    let first = spans.iter().find(|(id, _, _)| id == "t1").unwrap();
    let second = spans.iter().find(|(id, _, _)| id == "t2").unwrap();
    assert!(
        second.1 < first.2,
        "同批节点必须真并发（t2 应在 t1 结束前开始）：{spans:?}"
    );
    let settlement = settle_turn(
        "s3",
        &report.evidence,
        report.tool_calls,
        0,
        0,
        CostMetrics::default(),
    )
    .expect("应可结算");
    assert_eq!(settlement.status, TaskStatus::DoneVerified);
    println!(
        "[scenario-3 终态] status={} tool_calls={} steps={}",
        settlement.status.as_str(),
        report.tool_calls,
        settlement.metrics.steps
    );
}

#[tokio::test]
async fn scenario_swarm_enumeration_is_read_only() {
    let request = BridgeRequest {
        goal: "只读枚举仓库结构".to_string(),
        strategy: AgentMode::Cluster,
        tasks: vec![
            task("t1", "枚举1", "列出 src 下的模块", &[]),
            task("t2", "枚举2", "列出 core 下的模块", &[]),
            task("t3", "枚举3", "列出 docs 下的文档", &[]),
        ],
    };
    let plan = bridge::plan(&request, Path::new(".")).expect("蜂群应可编译");
    let fake = FakeAsync::new(Duration::ZERO)
        .script("t1", done("src: 3 modules", vec![]))
        .script("t2", done("core: 4 modules", vec![]))
        .script("t3", done("docs: 2 files", vec![]));
    let report = run_fake(plan, &fake).await;
    println!("[scenario-4 蜂群只读枚举] events={:?}", kinds(&report));
    assert!(
        report.nodes.iter().all(|node| !node.write),
        "蜂群节点必须全部只读"
    );
    assert!(report.nodes.iter().all(|node| node.territory.is_none()));
    assert_eq!(report.nodes.len(), 3);
    let settlement =
        settle_turn("s4", &report.evidence, 1, 0, 0, CostMetrics::default()).expect("应可结算");
    assert_eq!(
        settlement.status,
        TaskStatus::Blocked,
        "只读枚举没有产物证据"
    );
    println!(
        "[scenario-4 终态] batches={} dispatched={:?} status={}",
        report.batches.len(),
        report
            .batches
            .iter()
            .map(|batch| batch.dispatched.clone())
            .collect::<Vec<_>>(),
        settlement.status.as_str()
    );
}

#[tokio::test]
async fn scenario_failure_isolates_only_downstream_closure() {
    let request = BridgeRequest {
        goal: "两个模块并行修复，其中一个中途失败".to_string(),
        strategy: AgentMode::ExpertTeam,
        tasks: vec![
            task("a", "编码A", "修改 src/a/x.rs", &[]),
            task("a-follow", "编码A补充", "补充 src/a/x.rs", &["编码A"]),
            task("b", "编码B", "修改 src/b/x.rs", &[]),
            task("b-follow", "编码B补充", "补充 src/b/x.rs", &["编码B"]),
        ],
    };
    let plan = bridge::plan(&request, Path::new(".")).expect("应可编译");
    let fake = FakeAsync::new(Duration::from_millis(10))
        .script("a", NodeExecution::failed("编译失败"))
        .script("b", done("b ok", vec![]))
        .script("b-follow", done("b follow ok", vec![]));
    let report = run_fake(plan, &fake).await;
    println!("[scenario-5 中途失败隔离] events={:?}", kinds(&report));
    assert_eq!(state(&report, "a"), NodeState::Failed);
    assert_eq!(state(&report, "a-follow"), NodeState::Blocked);
    assert_eq!(state(&report, "b"), NodeState::Done);
    assert_eq!(state(&report, "b-follow"), NodeState::Done);
    assert_eq!(report.verdict.code, "failed");
    assert!(
        !fake.calls().contains(&"a-follow".to_string()),
        "被隔离的下游绝不能被派发"
    );
    let settlement =
        settle_turn("s5", &report.evidence, 1, 0, 0, CostMetrics::default()).expect("应可结算");
    assert_eq!(settlement.status, TaskStatus::Blocked);
    println!(
        "[scenario-5 终态] states={{a:Failed,a-follow:Blocked,b:Done,b-follow:Done}} verdict={} status={} tool_calls={}",
        report.verdict.code,
        settlement.status.as_str(),
        report.tool_calls
    );
}

// ---------------------------------------------------------------------------
// 真实执行回路（本地 mock provider：HTTP 402 环境下无法调真实模型）
// ---------------------------------------------------------------------------

async fn mock_provider(responses: Vec<String>) -> String {
    mock_provider_capturing(responses).await.0
}

/// 在真实模型 HTTP 请求里保留工具结果回灌，避免把模型最后的 `done` 误当成工具成功。
async fn mock_provider_capturing(responses: Vec<String>) -> (String, Arc<Mutex<Vec<String>>>) {
    use tokio::io::AsyncWriteExt;

    let requests = Arc::new(Mutex::new(Vec::new()));
    let captured = requests.clone();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let mut index = 0usize;
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                continue;
            };
            let request = crate::tests::mock_http::read_request_full(&mut socket).await;
            captured
                .lock()
                .unwrap()
                .push(String::from_utf8_lossy(&request).into_owned());
            let body = responses
                .get(index)
                .cloned()
                .unwrap_or_else(|| responses.last().cloned().unwrap_or_default());
            index += 1;
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = socket.write_all(header.as_bytes()).await;
            let _ = socket.write_all(body.as_bytes()).await;
            let _ = socket.flush().await;
        }
    });
    (format!("http://{addr}"), requests)
}

/// 真实执行测试必须固定运行时模式为 Agent：并行测试可能把全局模式切到 Plan，
/// 那样写类工具会被 `runtime_denies_tool` 拒绝，测试会假红。
struct ResetRuntimeMode(crate::mode::ModeKind);

impl Drop for ResetRuntimeMode {
    fn drop(&mut self) {
        crate::mode::set_runtime_mode(self.0);
    }
}

fn run_with_agent_mode<F: std::future::Future>(future: F) -> F::Output {
    let _lock = crate::mode::test_runtime_mode_guard();
    let _singleton_guard = crate::tests::test_serialization::lock_blocking();
    let _reset = ResetRuntimeMode(crate::mode::runtime_mode());
    crate::mode::set_runtime_mode(crate::mode::ModeKind::Agent);
    tokio::runtime::Runtime::new()
        .expect("测试运行时")
        .block_on(future)
}

/// 辩论感知的 provider：看到「编队决策辩论」标记时返回带证据强度的主张，
/// 否则按普通节点调用返回最终文本。返回 (url, 请求计数)。
async fn debate_provider(winner_marker: &str) -> (String, Arc<AtomicUsize>, Arc<AtomicUsize>) {
    use tokio::io::AsyncWriteExt;

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let counter = Arc::new(AtomicUsize::new(0));
    let debate_counter = Arc::new(AtomicUsize::new(0));
    let counter_for_task = counter.clone();
    let debate_for_task = debate_counter.clone();
    let winner = winner_marker.to_string();
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                continue;
            };
            let raw = crate::tests::mock_http::read_request_full(&mut socket).await;
            counter_for_task.fetch_add(1, Ordering::SeqCst);
            let body = String::from_utf8_lossy(&raw).to_string();
            let payload = if body.contains("DEBATE_PARTICIPANT") {
                debate_for_task.fetch_add(1, Ordering::SeqCst);
                let is_winner = body.contains(&winner);
                let claim = if is_winner {
                    format!("主张：采用 {winner} 执行\n证据强度：0.9\n依据：更符合当前任务约束")
                } else {
                    "主张：沿用默认方案\n证据强度：0.3\n依据：改动面更小".to_string()
                };
                serde_json::json!({
                    "choices": [{
                        "message": { "content": claim },
                        "finish_reason": "stop"
                    }],
                    "usage": { "prompt_tokens": 20, "completion_tokens": 10, "total_tokens": 30 }
                })
                .to_string()
            } else {
                serde_json::json!({
                    "choices": [{
                        "message": { "content": "节点完成" },
                        "finish_reason": "stop"
                    }],
                    "usage": { "prompt_tokens": 20, "completion_tokens": 4, "total_tokens": 24 }
                })
                .to_string()
            };
            let header = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                payload.len()
            );
            let _ = socket.write_all(header.as_bytes()).await;
            let _ = socket.write_all(payload.as_bytes()).await;
            let _ = socket.flush().await;
        }
    });
    (format!("http://{addr}"), counter, debate_counter)
}

/// 测试用模型路由器：注入独立前缀缓存，避免并行测试共用进程级缓存时
/// 把别的用例的响应命中回来（会让「模型调用次数」和工具轨迹失真）。
fn isolated_router(config: &Config) -> Arc<ModelRouter> {
    Arc::new(ModelRouter::new_with_cache(
        config,
        Arc::new(crate::cache::PrefixCache::new(16)),
    ))
}

fn mock_config(url: &str) -> Config {
    Config {
        model: ModelConfig {
            provider: "custom".to_string(),
            model_name: "test-model".to_string(),
            api_key: "test-key".to_string(),
            base_url: url.to_string(),
            copilot_model: None,
            timeout_secs: 30,
            wire_api: crate::model::wire::WireApi::Chat,
        },
        ..Default::default()
    }
}

fn write_call(path: &str, content: &str) -> String {
    format!(
        r#"{{"choices":[{{"message":{{"content":"","tool_calls":[{{"id":"c1","type":"function","function":{{"name":"write_file","arguments":"{{\"path\":\"{path}\",\"content\":\"{content}\"}}"}}}}]}},"finish_reason":"tool_calls"}}]}}"#
    )
}

fn read_call(path: &str) -> String {
    format!(
        r#"{{"choices":[{{"message":{{"content":"","tool_calls":[{{"id":"c1","type":"function","function":{{"name":"read_file","arguments":"{{\"path\":\"{path}\"}}"}}}}]}},"finish_reason":"tool_calls"}}]}}"#
    )
}

fn final_answer(text: &str) -> String {
    format!(r#"{{"choices":[{{"message":{{"content":"{text}"}},"finish_reason":"stop"}}]}}"#)
}

/// 关闭态 / 开启态的**步骤数对照**：同一请求在 flag 关时走原编排（N 个子体 +
/// 1 次综合），开启时走编队 DAG（N 个节点，无额外综合调用）。
#[test]
fn closed_vs_open_step_counts_for_the_same_request() {
    let text = "实现登录功能并编写单元测试";
    let orchestrator =
        crate::orchestration::Orchestrator::new(crate::persistence::config::Config::default());
    let analysis = orchestrator.analyze(text);
    let legacy_calls = match analysis.strategy {
        AgentMode::Solo => 1usize,
        AgentMode::DualLeader => 3,
        _ => analysis.subtasks.len() + 1,
    };
    let request = BridgeRequest {
        goal: text.to_string(),
        strategy: analysis.strategy,
        tasks: analysis
            .subtasks
            .iter()
            .enumerate()
            .map(|(index, spec)| {
                let mut task = BridgeTask::new(
                    format!("t{}", index + 1),
                    spec.role.clone(),
                    spec.task.clone(),
                    spec.system_prompt.clone(),
                )
                .with_deps(spec.deps.clone());
                task.intent = spec.intent.clone();
                task.complexity = spec.complexity.clone();
                task
            })
            .collect(),
    };
    let plan = bridge::plan(&request, Path::new(".")).expect("映射应成功");
    println!(
        "[parity] legacy: strategy={:?} subtasks={} model_calls={} | team: nodes={} roles={} write_nodes={}",
        analysis.strategy,
        analysis.subtasks.len(),
        legacy_calls,
        plan.spec.nodes().len(),
        plan.formation.roles.len(),
        bridge::expected_write_nodes(&plan)
    );
    assert_eq!(
        plan.spec.nodes().len(),
        analysis.subtasks.len(),
        "编队节点必须与既有子任务一一对应（不吞任务、不凭空加节点）"
    );
}

#[test]
fn mock_bodies_are_valid_json() {
    let tool = write_call("src/lib.rs", "fixed");
    let body: serde_json::Value = serde_json::from_str(&tool).expect("工具调用体必须是合法 JSON");
    assert_eq!(
        body["choices"][0]["message"]["tool_calls"][0]["function"]["name"],
        "write_file"
    );
    let text: serde_json::Value =
        serde_json::from_str(&final_answer("done")).expect("最终答复体必须是合法 JSON");
    assert_eq!(text["choices"][0]["message"]["content"], "done");
}

fn temp_workspace(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("marg-team-{tag}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(dir.join("src")).unwrap();
    dir
}

#[test]
fn real_execution_writes_file_and_hashes_it() {
    run_with_agent_mode(async {
        let dir = temp_workspace("real");
        let url = mock_provider(vec![
            write_call("src/lib.rs", "fixed"),
            final_answer("已修复"),
        ])
        .await;
        // 重新构造路由器：mock_provider 必须先拿到 URL，再建 Config/Registry；
        // 这里直接用手工装配的执行器以复用同一个 URL。
        let request = BridgeRequest {
            goal: "修复 src/lib.rs".to_string(),
            strategy: AgentMode::ExpertTeam,
            tasks: vec![task("t1", "编码实现", "修复 src/lib.rs 并写入文件", &[])],
        };
        let plan = bridge::plan(&request, &dir).expect("应可编译");
        let mut registry = ToolRegistry::new();
        crate::tools::builtin::register_builtin_tools(&mut registry, &dir, None, None, None)
            .unwrap();
        let registry = Arc::new(registry);
        let config = mock_config(&url);
        let executor = SubAgentNodeExecutor::new(
            registry,
            isolated_router(&config),
            dir.clone(),
            Some(format!("team-real-{}", uuid::Uuid::new_v4())),
            plan.prompts.clone(),
        );
        let TeamPlan {
            formation,
            spec,
            mut ledger,
            width,
            prompts: _,
            node_roles: _,
        } = plan;
        let report = TeamRunner::new(&width)
            .with_session("team-real")
            .run_async(&formation, spec, &executor, &mut ledger)
            .await
            .expect("真实执行应跑通");
        println!("[real] events={:?}", kinds(&report));
        assert_eq!(
            std::fs::read_to_string(dir.join("src/lib.rs")).unwrap(),
            "fixed",
            "模型经真实工具回路写入了文件"
        );
        assert_eq!(report.evidence.len(), 1, "写成功后应重新哈希产物");
        assert!(
            !report.evidence[0].is_verified(),
            "执行器自证的哈希绝不能算已核验：{:?}",
            report.evidence[0].origin
        );
        assert_eq!(
            report.evidence[0].verification, None,
            "执行器自产证据保持 Unverified（verification=None）"
        );
        // 同一任务、同一份自证证据：直接结算只能是 done_unverified。
        let self_settlement = settle_turn(
            "real-self",
            &report.evidence,
            report.tool_calls,
            0,
            0,
            CostMetrics::default(),
        )
        .expect("自证证据应可结算（但不是成功）");
        assert_eq!(self_settlement.status, TaskStatus::DoneUnverified);
        assert!(!self_settlement.is_success());

        // 异体复核：只拿工件路径 + 期望哈希重放，不看执行者自述。
        let packet = ReviewPacket::from_evidence("real-1", &report.evidence);
        let review_evidence =
            replay_artifacts(&packet, &dir, "verifier:replay", "worker-1").expect("应能重放");
        let review = ReviewOutcome::Verified {
            verifier: "verifier:replay".to_string(),
            evidence: review_evidence,
            elapsed_ms: 0,
        };
        let reviewed = settle_with_review(
            "real-1",
            &report.evidence,
            &review,
            report.tool_calls,
            0,
            0,
            CostMetrics::default(),
        )
        .expect("异体复核应可结算");
        assert_eq!(
            reviewed.status,
            TaskStatus::DoneVerified,
            "异体复核通过后才允许 done_verified"
        );
        println!(
            "[real] self={} reviewed={} evidence={} tools={}",
            self_settlement.status.as_str(),
            reviewed.status.as_str(),
            report.evidence.len(),
            report.tool_calls
        );
        let _ = std::fs::remove_dir_all(&dir);
    });
}

#[test]
fn real_team_run_requires_independent_review_for_done_verified() {
    run_with_agent_mode(async {
        let dir = temp_workspace("review");
        let (url, requests) = mock_provider_capturing(vec![
            write_call("src/lib.rs", "fixed"),
            final_answer("已修复"),
        ])
        .await;
        let request = BridgeRequest {
            goal: "修复 src/lib.rs".to_string(),
            strategy: AgentMode::ExpertTeam,
            tasks: vec![task("t1", "编码实现", "修复 src/lib.rs 并写入文件", &[])],
        };
        let plan = bridge::plan(&request, &dir).expect("应可编译");
        let mut registry = ToolRegistry::new();
        crate::tools::builtin::register_builtin_tools(&mut registry, &dir, None, None, None)
            .unwrap();
        let registry = Arc::new(registry);
        let config = mock_config(&url);
        let bus = Arc::new(crate::events::EventBus::default());
        // 生产 run_id 会触发无人值守写审批；本用例要建立真实宿主并批准本会话，
        // 才能走到“真实写入 → 文件哈希证据 → 异体复核”的后续断言。
        crate::events::set_global_bus(bus.clone());
        let judge_seen = Arc::new(Mutex::new(Vec::new()));
        let judge_seen_task = judge_seen.clone();
        let judge = tokio::spawn(async move {
            for _ in 0..500 {
                let snapshots =
                    crate::guard::approval_registry::global_registry().pending_snapshots();
                if std::env::var_os("MARGUERITE_TEST_DEBUG").is_some() {
                    let mut seen = judge_seen_task.lock().unwrap();
                    for snapshot in &snapshots {
                        let entry = format!("{}:{:?}", snapshot.tool, snapshot.session);
                        if !seen.contains(&entry) {
                            seen.push(entry);
                        }
                    }
                }
                let pending = snapshots.into_iter().find(|p| {
                    p.tool == "write_file" && p.session.as_deref() == Some("team-review-e2e")
                });
                if let Some(p) = pending {
                    let result =
                        crate::guard::approval_registry::global_registry().decide(&p.id, true);
                    if matches!(
                        result,
                        crate::guard::approval_registry::DecisionResult::Decided(
                            crate::guard::gateway::ApprovalOutcome::Approved
                        )
                    ) {
                        return true;
                    }
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            false
        });
        let ctx = bridge::TeamRunContext {
            parent: registry,
            router: isolated_router(&config),
            workspace: dir.clone(),
            session: "team-review-e2e".to_string(),
            bus: Some(bus),
            denial_limit: 3,
            turn_timeout_secs: 30,
            cancel: Arc::new(crate::orchestration::cancel::CancelSignal::default()),
            node_approval: false,
            debate: crate::team::DebateConfig::default(),
        };
        let run = bridge::execute(&ctx, plan).await.expect("应跑通");
        println!(
            "[real-review] mode={:?} requests={} status={} events={:?} outputs={:?} nodes={:?}",
            crate::mode::runtime_mode(),
            requests.lock().unwrap().len(),
            run.settlement.status.as_str(),
            kinds(&run.report),
            run.report.outputs,
            run.report.nodes,
        );
        let approved = judge.await.expect("审批宿主任务不得 panic");
        if !approved && std::env::var_os("MARGUERITE_TEST_DEBUG").is_some() {
            let captured = requests.lock().unwrap();
            for (index, request) in captured.iter().enumerate() {
                println!("[debug] request {index}: {request}");
            }
            println!(
                "[debug] pending={:?}",
                crate::guard::approval_registry::global_registry().pending_snapshots()
            );
            println!("[debug] judge_seen={:?}", judge_seen.lock().unwrap());
        }
        assert!(approved, "真实 write_file 审批必须被宿主批准");
        assert_eq!(
            std::fs::read_to_string(dir.join("src/lib.rs")).unwrap(),
            "fixed",
            "批准后的真实写入必须先发生，才能产生复核工件"
        );
        assert_eq!(
            run.report.evidence.len(),
            1,
            "真实写入必须产生一条文件证据，禁止空集取索引"
        );
        assert!(
            !run.report.evidence[0].is_verified(),
            "执行器自产证据不得是已核验"
        );
        assert!(
            run.review.is_verified(),
            "生产链路必须真的跑独立复核：{:?}",
            run.review
        );
        assert_eq!(run.settlement.status, TaskStatus::DoneVerified);
        assert_eq!(
            run.review.evidence().len(),
            1,
            "异体复核必须产出一条来源可核验的证据，禁止空集取索引"
        );
        let verifier = run.review.evidence()[0]
            .origin
            .as_ref()
            .expect("复核证据必须有来源");
        assert_ne!(verifier.producer, verifier.executor, "复核者必须是异体");
        assert!(verifier.blind_to_executor_claim, "复核者不得看到执行者自述");
        println!(
            "[review-e2e] status={} review={:?} producer={} executor={}",
            run.settlement.status.as_str(),
            run.review,
            verifier.producer,
            verifier.executor
        );
        let _ = std::fs::remove_dir_all(&dir);
    });
}

/// 生产编队 run（带 run id）是无人值守触发点：只读白名单放行，写类仍被打断。
#[test]
fn unattended_production_run_allows_readonly_and_interrupts_write() {
    run_with_agent_mode(async {
        // 只读节点：run id 触发无人值守层，read_file 白名单放行并真实执行。
        let dir = temp_workspace("unattended-read");
        std::fs::write(dir.join("src/out.txt"), "seed").unwrap();
        let (url, read_requests) =
            mock_provider_capturing(vec![read_call("src/out.txt"), final_answer("done")]).await;
        let request = BridgeRequest {
            goal: "只读检索".to_string(),
            strategy: AgentMode::Cluster,
            tasks: vec![task("t1", "研究分析", "只读 src/out.txt", &[])],
        };
        let plan = bridge::plan(&request, &dir).expect("应可编译");
        let mut registry = ToolRegistry::new();
        crate::tools::builtin::register_builtin_tools(&mut registry, &dir, None, None, None)
            .unwrap();
        let config = mock_config(&url);
        let executor = SubAgentNodeExecutor::new(
            Arc::new(registry),
            isolated_router(&config),
            dir.clone(),
            Some("team-unattended-read".to_string()),
            plan.prompts.clone(),
        )
        .with_run_id("run-unattended-read");
        let TeamPlan {
            formation,
            spec,
            mut ledger,
            width,
            prompts: _,
            node_roles: _,
        } = plan;
        let report = TeamRunner::new(&width)
            .with_session("team-unattended-read")
            .run_async(&formation, spec, &executor, &mut ledger)
            .await
            .expect("只读编队应跑通");
        assert!(
            report.outputs.values().any(|v| v.contains("done")),
            "白名单命中后必须完成只读节点: {:?}",
            report.outputs
        );
        {
            let requests = read_requests.lock().unwrap();
            let readback = requests
                .iter()
                .skip(1)
                .find(|request| request.contains("\"role\":\"tool\"") && request.contains("seed"));
            assert!(
                readback.is_some(),
                "白名单放行必须把真实 read_file 的 seed 内容回灌给模型（{} 次请求）",
                requests.len()
            );
            println!(
                "[unattended-read] tool_result=seed outputs={:?}",
                report.outputs
            );
        }

        // 写节点：同一生产触发点下，write_file 不在只读白名单内，必须 fail-closed。
        let dir = temp_workspace("unattended-write");
        let (url, write_requests) = mock_provider_capturing(vec![
            write_call("src/lib.rs", "fixed"),
            final_answer("done"),
        ])
        .await;
        let request = BridgeRequest {
            goal: "写一个文件".to_string(),
            strategy: AgentMode::ExpertTeam,
            tasks: vec![task("t1", "编码实现", "修复 src/lib.rs 并写入文件", &[])],
        };
        let plan = bridge::plan(&request, &dir).expect("应可编译");
        let mut registry = ToolRegistry::new();
        crate::tools::builtin::register_builtin_tools(&mut registry, &dir, None, None, None)
            .unwrap();
        let config = mock_config(&url);
        let executor = SubAgentNodeExecutor::new(
            Arc::new(registry),
            isolated_router(&config),
            dir.clone(),
            Some("team-unattended-write".to_string()),
            plan.prompts.clone(),
        )
        .with_run_id("run-unattended-write")
        .with_approval_gate(Arc::new(crate::guard::gateway::ApprovalGate::new(
            Duration::from_secs(60),
        )));
        // exact 运行时无宿主会立即 Denied；模块运行时前序用例可能已注册宿主。
        // 后一种情况由真实裁决器拒绝本会话，避免 10ms 测试门把结果变成 Timeout。
        let host_present = crate::guard::gateway::agent_approval_host_present();
        let judge = tokio::spawn(async {
            for _ in 0..500 {
                let pending = crate::guard::approval_registry::global_registry()
                    .pending_snapshots()
                    .into_iter()
                    .find(|p| {
                        p.tool == "write_file"
                            && p.session.as_deref() == Some("team-unattended-write")
                    });
                if let Some(p) = pending {
                    let result =
                        crate::guard::approval_registry::global_registry().decide(&p.id, false);
                    if matches!(
                        result,
                        crate::guard::approval_registry::DecisionResult::Decided(
                            crate::guard::gateway::ApprovalOutcome::Denied
                        )
                    ) {
                        return true;
                    }
                }
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
            false
        });
        let TeamPlan {
            formation,
            spec,
            mut ledger,
            width,
            prompts: _,
            node_roles: _,
        } = plan;
        let report = TeamRunner::new(&width)
            .with_session("team-unattended-write")
            .run_async(&formation, spec, &executor, &mut ledger)
            .await
            .expect("写节点拒绝也应如实收口");
        if host_present {
            assert!(
                judge.await.expect("无人值守审批裁决器不得 panic"),
                "已有宿主时必须实际发出并拒绝本会话的写审批"
            );
        } else {
            judge.abort();
        }
        let requests = write_requests.lock().unwrap();
        let denied = requests.iter().skip(1).find(|request| {
            request.contains("\"role\":\"tool\"")
                && request.contains("APPROVAL_DENIED")
                && request.contains("unattended.write-requires-approval")
        });
        assert!(
            denied.is_some(),
            "写类必须把真实 APPROVAL_DENIED 与无人值守规则回灌给模型（{} 次请求）",
            requests.len()
        );
        assert!(!dir.join("src/lib.rs").exists(), "被拦写不得落盘");
        println!(
            "[unattended-write] tool_result=APPROVAL_DENIED rule=unattended.write-requires-approval outputs={:?}",
            report.outputs
        );
        let _ = std::fs::remove_dir_all(&dir);
    });
}

#[test]
fn real_execution_denies_cross_territory_write_before_side_effect() {
    run_with_agent_mode(async {
        let dir = temp_workspace("territory");
        let url = mock_provider(vec![
            write_call("src/module_b/x.txt", "escape"),
            final_answer("完成"),
        ])
        .await;
        let request = BridgeRequest {
            goal: "只允许改 module_a".to_string(),
            strategy: AgentMode::ExpertTeam,
            tasks: vec![task("t1", "编码实现", "修复 src/module_a/lib.rs", &[])],
        };
        let plan = bridge::plan(&request, &dir).expect("应可编译");
        let mut registry = ToolRegistry::new();
        crate::tools::builtin::register_builtin_tools(&mut registry, &dir, None, None, None)
            .unwrap();
        let registry = Arc::new(registry);
        let config = mock_config(&url);
        let executor = SubAgentNodeExecutor::new(
            registry,
            isolated_router(&config),
            dir.clone(),
            Some(format!("team-real-{}", uuid::Uuid::new_v4())),
            plan.prompts.clone(),
        );
        let TeamPlan {
            formation,
            spec,
            mut ledger,
            width,
            prompts: _,
            node_roles: _,
        } = plan;
        let report = TeamRunner::new(&width)
            .with_session("team-real")
            .run_async(&formation, spec, &executor, &mut ledger)
            .await
            .expect("真实执行应跑通");
        println!("[real-territory] events={:?}", kinds(&report));
        assert!(
            report.denials >= 1,
            "跨领地写必须在注册表层被拒并计数，实际 {}",
            report.denials
        );
        assert!(
            !dir.join("src/module_b/x.txt").exists(),
            "被拒绝的写绝不能产生副作用"
        );
        assert!(
            kinds(&report).contains(&"team.scope.denied"),
            "越权拒绝必须留下审计事件"
        );
        let _ = std::fs::remove_dir_all(&dir);
    });
}

#[test]
fn repeated_scope_denials_trigger_automatic_fallback() {
    run_with_agent_mode(async {
        let dir = temp_workspace("fallback");
        let (url, requests) = mock_provider_capturing(vec![
            write_call("src/module_b/x.txt", "escape-1"),
            write_call("src/module_b/x.txt", "escape-2"),
            write_call("src/module_b/x.txt", "escape-3"),
            write_call("src/module_b/x.txt", "escape-4"),
            final_answer("完成"),
        ])
        .await;
        let tag = uuid::Uuid::new_v4();
        let request = BridgeRequest {
            goal: "只允许改 module_a".to_string(),
            strategy: AgentMode::ExpertTeam,
            tasks: vec![BridgeTask::new(
                "t1",
                format!("编码实现-{tag}"),
                format!("修复 src/module_a/lib.rs（隔离批次 {tag}）"),
                format!("你是编码实现-{tag}。"),
            )],
        };
        let plan = bridge::plan(&request, &dir).expect("应可编译");
        let mut registry = ToolRegistry::new();
        crate::tools::builtin::register_builtin_tools(&mut registry, &dir, None, None, None)
            .unwrap();
        let registry = Arc::new(registry);
        let config = mock_config(&url);
        let bus = Arc::new(crate::events::EventBus::default());
        let ctx = bridge::TeamRunContext {
            parent: registry,
            router: isolated_router(&config),
            workspace: dir.clone(),
            session: "team-fallback".to_string(),
            bus: Some(bus),
            denial_limit: 1,
            turn_timeout_secs: 30,
            cancel: Arc::new(crate::orchestration::cancel::CancelSignal::default()),
            debate: crate::team::DebateConfig::default(),
            node_approval: false,
        };
        let error = bridge::execute(&ctx, plan)
            .await
            .expect_err("越权次数超过阈值必须回退");
        assert_eq!(error.code, "scope_denied_limit");
        let requests = requests.lock().unwrap();
        let scope_results = requests
            .iter()
            .filter(|request| {
                request.contains("\"role\":\"tool\"")
                    && request.contains("SCOPE_TERRITORY_VIOLATION")
            })
            .count();
        assert_eq!(
            scope_results, 4,
            "四次越界写都必须以 SCOPE_TERRITORY_VIOLATION 回灌，才能触发 fallback"
        );
        assert!(
            !requests
                .iter()
                .any(|request| request.contains("APPROVAL_DENIED")),
            "无条件越权必须先走 scope 预检，不得被通用审批抢先吞掉"
        );
        println!(
            "[fallback] code={} scope_results={} approval_results=0 detail={}",
            error.code, scope_results, error.detail
        );
        // 回退事件由编排器发布；这里直接验证同一台账入口能查到。
        bridge::publish_fallback(&ctx, &error);
        let events =
            crate::governance::settlement::query(Some("team-fallback"), &["team.".to_string()], 50);
        assert!(
            events["events"]
                .as_array()
                .unwrap()
                .iter()
                .any(|event| event["kind"] == "team.dispatch.fallback"),
            "回退必须留下可查询的审计事件：{events}"
        );
        assert!(
            !dir.join("src/module_b/x.txt").exists(),
            "被拒绝的写不得产生副作用"
        );
        let _ = std::fs::remove_dir_all(&dir);
    });
}

#[test]
fn debate_on_changes_actual_role_and_publishes_decided_event() {
    run_with_agent_mode(async {
        let dir = temp_workspace("debate-on");
        let (url, calls, debate_calls) = debate_provider("worker-2").await;
        let tag = uuid::Uuid::new_v4();
        let request = BridgeRequest {
            goal: "两个模块并行修复（触发角色辩论）".to_string(),
            strategy: AgentMode::ExpertTeam,
            tasks: vec![
                BridgeTask::new(
                    "t1",
                    format!("编码A-{tag}"),
                    format!("修改 src/a/x.rs（隔离批次 {tag}）"),
                    format!("你是编码A-{tag}。"),
                ),
                BridgeTask::new(
                    "t2",
                    format!("编码B-{tag}"),
                    format!("修改 src/b/y.rs（隔离批次 {tag}）"),
                    format!("你是编码B-{tag}。"),
                ),
            ],
        };
        let plan = bridge::plan(&request, &dir).expect("应可编译");
        let mut registry = ToolRegistry::new();
        crate::tools::builtin::register_builtin_tools(&mut registry, &dir, None, None, None)
            .unwrap();
        let registry = Arc::new(registry);
        let config = mock_config(&url);
        let bus = Arc::new(crate::events::EventBus::default());
        let mut rx = bus.subscribe("**");
        let ctx = bridge::TeamRunContext {
            parent: registry,
            router: isolated_router(&config),
            workspace: dir.clone(),
            session: "team-debate-on".to_string(),
            bus: Some(bus),
            denial_limit: 3,
            turn_timeout_secs: 30,
            cancel: Arc::new(crate::orchestration::cancel::CancelSignal::default()),
            debate: crate::team::DebateConfig {
                enabled: true,
                max_rounds: 1,
                max_tokens_per_round: 128,
                max_total_tokens: 512,
                timeout_ms: 5000,
                ..Default::default()
            },
            node_approval: false,
        };
        let run = bridge::execute(&ctx, plan).await.expect("真实执行应跑通");
        let decision = run.debate.as_ref().expect("应触发辩论");
        assert_eq!(decision.trigger.kind(), "score_conflict");
        assert_eq!(decision.winner, "worker-2");
        assert_eq!(decision.participants.len(), 2);
        assert_eq!(decision.rounds, 1);
        assert!(decision.fallback_reason.is_none());
        assert!(decision.tokens.total > 0 && decision.tokens.total <= 512);
        assert!(decision.applied.contains("node:t1.role=worker-2"));
        println!(
            "[debate-on] decision={}",
            serde_json::to_string(&decision.to_data()).unwrap()
        );
        let dispatched_role = run
            .report
            .events
            .iter()
            .find(|event| {
                event.kind.as_str() == "team.node.dispatched"
                    && event.node_id.as_deref() == Some("t1")
            })
            .and_then(|event| event.role.clone());
        assert_eq!(
            dispatched_role.as_deref(),
            Some("worker-2"),
            "辩论必须改变真实派发角色（默认是 worker-1）"
        );
        let mut events = Vec::new();
        while let Ok(event) = rx.try_recv() {
            events.push(event);
        }
        let kinds: Vec<&str> = events
            .iter()
            .filter_map(|event| event.payload["kind"].as_str())
            .collect();
        println!("[debate-on] events={kinds:?}");
        assert!(
            kinds.contains(&"team.debate.decided"),
            "必须发布 team.debate.decided"
        );
        // 除了事件总线，裁决还必须落进「按会话可查」的治理台账——
        // `governance.events` RPC 读的正是这条入口。
        let ledger = crate::governance::settlement::query(
            Some("team-debate-on"),
            &["team.debate.decided".to_string()],
            10,
        );
        assert_eq!(
            ledger["count"], 1,
            "辩论裁决必须能按会话从治理台账查到：{ledger}"
        );
        assert_eq!(
            ledger["events"][0]["payload"]["data"]["winner"], "worker-2",
            "查询结果里的 winner 必须与裁决一致：{ledger}"
        );
        assert!(
            ledger["events"][0]["payload"]["data"]["tokens"]["total"]
                .as_u64()
                .unwrap_or(0)
                > 0,
            "查询结果必须带真实 token 消耗：{ledger}"
        );
        println!(
            "[debate-on] model_calls={} debate_calls={} node_role={dispatched_role:?}",
            calls.load(Ordering::SeqCst),
            debate_calls.load(Ordering::SeqCst)
        );
        assert_eq!(
            debate_calls.load(Ordering::SeqCst),
            2,
            "辩论必须真实调用模型两次（每个参与方一次）"
        );
        assert!(
            calls.load(Ordering::SeqCst) > 2,
            "辩论叠加节点执行后，模型调用数必须高于关闭态基线 2"
        );
        let _ = std::fs::remove_dir_all(&dir);
    });
}

#[test]
fn debate_off_makes_no_extra_model_calls_and_keeps_default_role() {
    run_with_agent_mode(async {
        let dir = temp_workspace("debate-off");
        let (url, calls, debate_calls) = debate_provider("worker-2").await;
        let tag = uuid::Uuid::new_v4();
        let request = BridgeRequest {
            goal: "两个模块并行修复（关闭辩论对照）".to_string(),
            strategy: AgentMode::ExpertTeam,
            tasks: vec![
                BridgeTask::new(
                    "t1",
                    format!("编码A-{tag}"),
                    format!("修改 src/a/x.rs（隔离批次 {tag}）"),
                    format!("你是编码A-{tag}。"),
                ),
                BridgeTask::new(
                    "t2",
                    format!("编码B-{tag}"),
                    format!("修改 src/b/y.rs（隔离批次 {tag}）"),
                    format!("你是编码B-{tag}。"),
                ),
            ],
        };
        let plan = bridge::plan(&request, &dir).expect("应可编译");
        let mut registry = ToolRegistry::new();
        crate::tools::builtin::register_builtin_tools(&mut registry, &dir, None, None, None)
            .unwrap();
        let registry = Arc::new(registry);
        let config = mock_config(&url);
        let bus = Arc::new(crate::events::EventBus::default());
        let mut rx = bus.subscribe("**");
        let ctx = bridge::TeamRunContext {
            parent: registry,
            router: isolated_router(&config),
            workspace: dir.clone(),
            session: "team-debate-off".to_string(),
            bus: Some(bus),
            denial_limit: 3,
            turn_timeout_secs: 30,
            cancel: Arc::new(crate::orchestration::cancel::CancelSignal::default()),
            debate: crate::team::DebateConfig::default(),
            node_approval: false,
        };
        let run = bridge::execute(&ctx, plan).await.expect("真实执行应跑通");
        assert!(run.debate.is_none(), "关闭态不得产生辩论裁决");
        let dispatched_role = run
            .report
            .events
            .iter()
            .find(|event| {
                event.kind.as_str() == "team.node.dispatched"
                    && event.node_id.as_deref() == Some("t1")
            })
            .and_then(|event| event.role.clone());
        assert_eq!(dispatched_role.as_deref(), Some("worker-1"));
        let mut events = Vec::new();
        while let Ok(event) = rx.try_recv() {
            events.push(event);
        }
        assert!(
            !events
                .iter()
                .any(|event| event.payload["kind"] == "team.debate.decided"),
            "关闭态不得发布 team.debate.decided"
        );
        let node_calls = calls.load(Ordering::SeqCst);
        println!(
            "[debate-off] model_calls={node_calls} debate_calls={} node_role={dispatched_role:?} debate_events=0",
            debate_calls.load(Ordering::SeqCst)
        );
        assert_eq!(
            debate_calls.load(Ordering::SeqCst),
            0,
            "关闭态不得发起辩论模型调用"
        );
        assert_eq!(node_calls, 2, "关闭态只有两个节点各 1 次模型调用");
        let _ = std::fs::remove_dir_all(&dir);
    });
}

#[test]
fn real_execution_read_only_swarm_cannot_write_anything() {
    run_with_agent_mode(async {
        let dir = temp_workspace("swarm");
        let url = mock_provider(vec![
            write_call("leak.txt", "should-not-exist"),
            final_answer("枚举完成"),
        ])
        .await;
        let request = BridgeRequest {
            goal: "只读枚举".to_string(),
            strategy: AgentMode::Cluster,
            tasks: vec![task("t1", "枚举1", "列出 src 下的模块", &[])],
        };
        let plan = bridge::plan(&request, &dir).expect("应可编译");
        let mut registry = ToolRegistry::new();
        crate::tools::builtin::register_builtin_tools(&mut registry, &dir, None, None, None)
            .unwrap();
        let registry = Arc::new(registry);
        let config = mock_config(&url);
        let executor = SubAgentNodeExecutor::new(
            registry,
            isolated_router(&config),
            dir.clone(),
            Some(format!("team-real-{}", uuid::Uuid::new_v4())),
            plan.prompts.clone(),
        );
        let TeamPlan {
            formation,
            spec,
            mut ledger,
            width,
            prompts: _,
            node_roles: _,
        } = plan;
        let report = TeamRunner::new(&width)
            .with_session("team-real")
            .run_async(&formation, spec, &executor, &mut ledger)
            .await
            .expect("真实执行应跑通");
        assert!(
            !dir.join("leak.txt").exists(),
            "只读子体不得产生任何写副作用"
        );
        assert!(!report.nodes[0].write);
        println!(
            "[real-swarm] denials={} file_exists={}",
            report.denials,
            dir.join("leak.txt").exists()
        );
        let _ = std::fs::remove_dir_all(&dir);
    });
}
