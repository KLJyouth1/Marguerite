//! 编队 RPC（`formation.compile` / `formation.run`）。
//!
//! 这两个方法的唯一职责是**把编队内核的真实产物投影成前端契约**：
//! - `formation.compile`：`FormationPlan::compile` 的角色 / 宽度 / 预算份额；
//!   只有调用方给了 `tasks` 时才额外返回真实 DAG（`bridge::plan_with_switches`），
//!   没给就明确返回 `dag: null + dagReason: "tasks_missing"`，不由前端猜依赖。
//! - `formation.run`：走 `bridge::execute`（即 `execute_team`）真实执行
//!   `SubAgentNodeExecutor`，返回运行后的节点快照（含真实 token、cost units、
//!   approvalId、deps）与预算账本。
//!
//! 诚实边界：
//! - 内核的预算单位是抽象 cost units（工具调用 + 1），不是 token；本模块
//!   原样返回 `unit: "units"`，不把 units 冒充 token。
//! - 内核没有「成员」实体，角色即成员；节点是 DAG 节点。两者都在 `members` /
//!   `nodes` 里分开返回。
//! - `experience` 开关没有对应的内核字段（TeamSwitches 未定义），返回
//!   `unsupportedToggles` 而不是假装生效。

use std::path::PathBuf;
use std::time::Duration;

use serde_json::{json, Value};

use crate::domain::AgentMode;
use crate::gateway::_helpers::param_str;
use crate::gateway::methods::GatewayContext;
use crate::gateway::protocol::RpcError;
use crate::team::bridge::{self, BridgeRequest, BridgeTask, TeamPlan};
use crate::team::formation::{
    AdaptiveFormationPolicy, FormationInputs, FormationPlan, TaskScale, TeamSwitches,
};
use crate::team::routing::Difficulty;

use crate::model::router::{Complexity, IntentType};
use crate::team::dag::{DagNode, DagSpec};
use crate::team::real_executor::NodePrompt;
use crate::team::routing::RoleKind;

const DEFAULT_BUDGET_UNITS: u64 = 10_000;

/// 给编队 DAG 补一个**真实执行**的主控节点（等全部成员完成后汇总裁决）。
///
/// 只在 `formation.*` 路径调用：生产 `bridge::plan` 的既有行为不变。
/// 主控节点只读、无领地，执行后产生真实 token / 事件，不伪造。
fn ensure_lead_node(team: &mut TeamPlan) -> Result<(), RpcError> {
    if !team.formation.roles.iter().any(|role| role.id == "lead") {
        return Ok(());
    }
    if team
        .spec
        .nodes()
        .iter()
        .any(|node| node.role == "lead" || node.id == "lead")
    {
        return Ok(());
    }
    let deps: Vec<String> = team
        .spec
        .nodes()
        .iter()
        .map(|node| node.id.clone())
        .collect();
    let mut nodes = team.spec.nodes().to_vec();
    nodes.push(DagNode::new("lead", "lead", RoleKind::Lead).with_deps(deps));
    team.spec = DagSpec::new(nodes)
        .map_err(|err| RpcError::new("FORMATION_DAG_REJECTED", err.to_string()))?;
    team.prompts.insert(
        "lead".to_string(),
        NodePrompt::new(
            "汇总上游成员的产出，给出最终结论、未收敛项与交付顺序。",
            "你是主控智能体：只读汇总裁决，不写工作区；结论必须区分已完成与待办。",
            IntentType::General,
            Complexity::Medium,
        ),
    );
    Ok(())
}

fn parse_difficulty(raw: &str) -> Difficulty {
    match raw.trim().to_ascii_lowercase().as_str() {
        "high" => Difficulty::High,
        "medium" => Difficulty::Medium,
        _ => Difficulty::Low,
    }
}

fn parse_config(params: &Value) -> Result<(TeamSwitches, bool), RpcError> {
    let config = params.get("config").cloned().unwrap_or_else(|| json!({}));
    let bool_of = |camel: &str, snake: &str, default: bool| -> bool {
        config
            .get(camel)
            .or_else(|| config.get(snake))
            .and_then(Value::as_bool)
            .unwrap_or(default)
    };
    let sub_agents = config
        .get("subAgents")
        .or_else(|| config.get("sub_agents"))
        .and_then(|value| {
            value
                .as_u64()
                .map(|n| n.min(64) as u32)
                .or_else(|| value.as_i64().map(|n| n.clamp(0, 64) as u32))
        });
    let task_scale = config
        .get("taskScale")
        .or_else(|| config.get("task_scale"))
        .cloned()
        .unwrap_or_else(|| json!({}));
    let tool_domains = config
        .get("toolDomains")
        .or_else(|| config.get("tool_domains"))
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .filter(|items| !items.is_empty())
        .unwrap_or_else(|| vec!["workspace".to_string()]);
    let experience = bool_of("experience", "experience", false);
    let switches = TeamSwitches {
        multi_model: bool_of("multiModel", "multi_model", false),
        primary_agent: bool_of("mainAgent", "main_agent", true),
        sub_agents,
        expert_team: bool_of("expertTeam", "expert_team", false),
        swarm: bool_of("swarm", "swarm", false),
        memory: bool_of("memory", "memory", false),
        knowledge_base: bool_of("knowledgeBase", "knowledge_base", false),
        tool_domains,
        task_scale: TaskScale {
            modules: task_scale
                .get("modules")
                .and_then(Value::as_u64)
                .unwrap_or(0) as u32,
            steps: task_scale.get("steps").and_then(Value::as_u64).unwrap_or(0) as u32,
            difficulty: parse_difficulty(
                task_scale
                    .get("difficulty")
                    .and_then(Value::as_str)
                    .unwrap_or("low"),
            ),
        },
    };
    Ok((switches, experience))
}

fn parse_tasks(params: &Value) -> Result<Option<Vec<BridgeTask>>, RpcError> {
    let Some(raw) = params.get("tasks") else {
        return Ok(None);
    };
    let items = raw
        .as_array()
        .ok_or_else(|| RpcError::new("FORMATION_TASKS_INVALID", "tasks 必须是数组"))?;
    if items.is_empty() {
        return Ok(None);
    }
    let mut tasks = Vec::with_capacity(items.len());
    for (index, task) in items.iter().enumerate() {
        let id = task
            .get("id")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .ok_or_else(|| {
                RpcError::new(
                    "FORMATION_TASKS_INVALID",
                    format!("tasks[{index}].id 不可为空"),
                )
            })?;
        let role_label = task
            .get("roleLabel")
            .or_else(|| task.get("role"))
            .and_then(Value::as_str)
            .unwrap_or("执行");
        let text = task
            .get("task")
            .and_then(Value::as_str)
            .unwrap_or("完成分配的子任务");
        let system_prompt = task
            .get("systemPrompt")
            .or_else(|| task.get("system_prompt"))
            .and_then(Value::as_str)
            .unwrap_or("你是编队成员：只在你的领地内完成任务，给出可核验的产出。");
        let deps = match task.get("deps") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(raw_deps)) => raw_deps
                .iter()
                .map(|dep| {
                    dep.as_str().map(str::to_string).ok_or_else(|| {
                        RpcError::new(
                            "FORMATION_TASKS_INVALID",
                            format!("tasks[{index}].deps 必须全部是字符串"),
                        )
                    })
                })
                .collect::<Result<Vec<_>, _>>()?,
            Some(_) => {
                return Err(RpcError::new(
                    "FORMATION_TASKS_INVALID",
                    format!("tasks[{index}].deps 必须是数组"),
                ))
            }
        };
        tasks
            .push(BridgeTask::new(id.to_string(), role_label, text, system_prompt).with_deps(deps));
    }
    Ok(Some(tasks))
}

/// 未提供任务时，按开关推导一组可执行的子任务（后端确定性规则，不是前端假数据）。
fn derive_tasks(goal: &str, switches: &TeamSwitches) -> Vec<BridgeTask> {
    if !switches.primary_agent {
        return Vec::new();
    }
    let workers = switches.sub_agents.unwrap_or(2).max(1);
    if switches.expert_team {
        let mut tasks: Vec<BridgeTask> = (0..workers)
            .map(|index| {
                BridgeTask::new(
                    format!("worker-{}", index + 1),
                    format!("执行-{}", index + 1),
                    format!(
                        "{goal}（支线 {}）：完成分配的实现 / 调研并给出可核验步骤。",
                        index + 1
                    ),
                    "你是编队子体：只做本条支线，输出结论与证据，不越界。",
                )
            })
            .collect();
        let worker_labels: Vec<String> = tasks.iter().map(|task| task.role_label.clone()).collect();
        tasks.push(
            BridgeTask::new(
                "reviewer-1",
                "审查-1",
                format!("{goal}：复核所有子体产出，标出未覆盖边界并给出裁决。"),
                "你是审查者：只读复核，逐条检查证据，输出通过 / 驳回与理由。",
            )
            .with_deps(worker_labels),
        );
        return tasks;
    }
    if switches.swarm {
        let shards = switches.sub_agents.unwrap_or(3).max(2);
        return (0..shards)
            .map(|index| {
                BridgeTask::new(
                    format!("swarm-{}", index + 1),
                    format!("分片-{}", index + 1),
                    format!("{goal}（分片 {}）：只读枚举与核对，不写工作区。", index + 1),
                    "你是蜂群节点：只读枚举，输出事实与缺口。",
                )
            })
            .collect();
    }
    if switches.sub_agents.unwrap_or(0) == 0 {
        return Vec::new();
    }
    (0..workers)
        .map(|index| {
            BridgeTask::new(
                format!("worker-{}", index + 1),
                format!("执行-{}", index + 1),
                format!(
                    "{goal}（支线 {}）：完成分配的子任务并给出可核验产出。",
                    index + 1
                ),
                "你是编队子体：只做本条支线，输出结论与证据，不越界。",
            )
        })
        .collect()
}

fn strategy_for(switches: &TeamSwitches, tasks: &[BridgeTask]) -> AgentMode {
    if switches.swarm {
        AgentMode::Cluster
    } else if switches.expert_team {
        AgentMode::ExpertTeam
    } else if tasks.is_empty() {
        AgentMode::Solo
    } else {
        AgentMode::DualLeader
    }
}

fn workspace_root() -> PathBuf {
    crate::workspace::Workspace::resolve(None).root
}

fn role_budget(role_bp: u32, total: u64) -> Value {
    json!({
        "shareBp": role_bp,
        "grantedUnits": ((u128::from(total) * u128::from(role_bp)) / 10_000) as u64,
        "used": Value::Null,
        "remaining": Value::Null,
    })
}

fn compile_budget(plan: &FormationPlan, budget_units: Option<u64>) -> Value {
    let limit = budget_units.unwrap_or(DEFAULT_BUDGET_UNITS);
    json!({
        "unit": "units",
        "limit": limit,
        "limitSource": if budget_units.is_some() { "explicit" } else { "default" },
        "used": Value::Null,
        "remaining": Value::Null,
        "released": Value::Null,
        "roles": plan.roles.iter().map(|role| {
            let mut item = role_budget(role.budget_bp, limit);
            item["role"] = json!(role.id);
            item
        }).collect::<Vec<_>>(),
        // 未开始：used/remaining 故意为 null，前端显示「未开始」而不是 0。
        "started": false,
    })
}

fn node_rows(plan: &FormationPlan, team: Option<&TeamPlan>) -> Value {
    match team {
        Some(team_plan) => json!(team_plan
            .spec
            .nodes()
            .iter()
            .map(|node| {
                json!({
                    "id": node.id,
                    "role": node.role,
                    "roleKind": node.role_kind.as_str(),
                    "deps": node.deps,
                    "state": "pending",
                    "write": node.write,
                    "territory": node.territory,
                    "priority": node.priority,
                    "tokensUsed": Value::Null,
                    "cacheReadTokens": Value::Null,
                    "costUnits": Value::Null,
                    "approvalId": Value::Null,
                    "approvalStatus": Value::Null,
                    "evidenceCount": 0,
                    "verifiedArtifacts": Vec::<String>::new(),
                    "toolCalls": 0,
                    "denials": 0,
                })
            })
            .collect::<Vec<_>>()),
        None => {
            // 没有任务就没有 DAG；不按角色数量伪造节点。
            let _ = plan;
            json!([])
        }
    }
}
/// `formation.compile`：确定性编队编译（无模型调用）。
pub fn compile(params: &Value) -> Result<Value, RpcError> {
    let (switches, experience) = parse_config(params)?;
    let budget_units = params
        .get("budgetUnits")
        .or_else(|| params.get("budget_units"))
        .and_then(Value::as_u64)
        .filter(|value| *value > 0);
    let goal = param_str(params, "goal", "goal", "");
    let tasks = parse_tasks(params)?.or_else(|| {
        // 有目标时按与 run 相同的后端规则推导子任务，让编译阶段就能给出真实 DAG；
        // 没有目标时保持 `dag=null`，不伪造节点。
        if goal.trim().is_empty() {
            None
        } else {
            Some(derive_tasks(goal, &switches))
        }
    });
    let policy = AdaptiveFormationPolicy::default();

    if let Some(tasks) = &tasks {
        let request = BridgeRequest {
            goal: goal.to_string(),
            strategy: strategy_for(&switches, tasks),
            tasks: tasks.clone(),
        };
        let team =
            bridge::plan_with_switches(&request, &workspace_root(), switches.clone(), budget_units)
                .map_err(|reason| RpcError::new("FORMATION_PLAN_REJECTED", reason.detail))?;
        let mut team = team;
        ensure_lead_node(&mut team)?;
        return Ok(json!({
            "ok": true,
            "formation": &team.formation,
            "members": &team.formation.roles,
            "dag": {
                "nodes": node_rows(&team.formation, Some(&team)),
                "edges": team.spec.nodes().iter().flat_map(|node| {
                    node.deps.iter().map(move |dep| json!({ "from": dep, "to": node.id }))
                }).collect::<Vec<_>>(),
            },
            "dagReason": Value::Null,
            "budget": compile_budget(&team.formation, budget_units),
            "unsupportedToggles": if experience { json!(["experience"]) } else { json!([]) },
            "compiledAtMs": chrono::Utc::now().timestamp_millis(),
        }));
    }

    let formation = FormationPlan::compile(
        &FormationInputs {
            switches,
            budget_units,
        },
        &policy,
    )
    .map_err(|err| match err {
        crate::team::formation::FormationError::LeadRequired => {
            RpcError::new("FORMATION_LEAD_REQUIRED", err.to_string())
        }
        other => RpcError::new("FORMATION_COMPILE_FAILED", other.to_string()),
    })?;
    Ok(json!({
        "ok": true,
        "formation": &formation,
        "members": &formation.roles,
        "dag": Value::Null,
        "dagReason": "tasks_missing",
        "budget": compile_budget(&formation, budget_units),
        "unsupportedToggles": if experience { json!(["experience"]) } else { json!([]) },
        "compiledAtMs": chrono::Utc::now().timestamp_millis(),
    }))
}

fn ledger_json(snapshot: &crate::team::budget::LedgerSnapshot) -> Value {
    json!({
        "unit": "units",
        "limit": snapshot.total,
        "limitSource": "ledger",
        "used": snapshot.used,
        "remaining": snapshot.total.saturating_sub(snapshot.used),
        "released": snapshot.released,
        "pool": snapshot.pool,
        "expansions": snapshot.expansions,
        "roles": snapshot.roles,
        "started": true,
    })
}

fn aggregate_usage(nodes: &[Value]) -> (Option<u64>, Option<u64>) {
    let mut tokens: Option<u64> = None;
    let mut cache: Option<u64> = None;
    for node in nodes {
        if let Some(value) = node.get("tokensUsed").and_then(Value::as_u64) {
            tokens = Some(tokens.unwrap_or(0).saturating_add(value));
        }
        if let Some(value) = node.get("cacheReadTokens").and_then(Value::as_u64) {
            cache = Some(cache.unwrap_or(0).saturating_add(value));
        }
    }
    (tokens, cache)
}

/// `formation.run`：真实执行 `bridge::execute`（`execute_team`）并返回运行快照。
pub async fn run(ctx: &GatewayContext, params: &Value) -> Result<Value, RpcError> {
    let goal = param_str(params, "goal", "goal", "").trim();
    if goal.is_empty() {
        return Err(RpcError::new(
            "FORMATION_GOAL_REQUIRED",
            "formation.run 需要 goal",
        ));
    }
    let session = param_str(params, "sessionKey", "session_key", "formation");
    // 思考档位在入口解析一次并记录来源：`TURN_EFFORT` 是 task-local，
    // 编队节点执行在独立任务里，不重新注入就会退回自适应档。
    let (effort, effort_source) = crate::gateway::team::entry_effort(session);
    tracing::info!(
        session = %session,
        effort = effort.as_key(),
        source = effort_source,
        "formation.run 入口思考档位"
    );
    let (switches, experience) = parse_config(params)?;
    let budget_units = params
        .get("budgetUnits")
        .or_else(|| params.get("budget_units"))
        .and_then(Value::as_u64)
        .filter(|value| *value > 0);
    let node_approval = params
        .get("nodeApproval")
        .or_else(|| params.get("node_approval"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let tasks = parse_tasks(params)?.unwrap_or_else(|| derive_tasks(goal, &switches));

    let cfg = crate::persistence::config::Config::load()
        .map(|cfg| crate::model::selector::apply_effective_model(&cfg))
        .map_err(|error| {
            RpcError::new(
                "FORMATION_CONFIG_LOAD_FAILED",
                format!("加载编队模型配置失败：{error}"),
            )
        })?;
    let mut orch = crate::orchestration::Orchestrator::new(cfg);
    orch.set_event_bus(ctx.bus.clone(), session.to_string());
    let mut run_ctx = orch.team_run_context(session);
    run_ctx.node_approval = node_approval;

    let request = BridgeRequest {
        goal: goal.to_string(),
        strategy: strategy_for(&switches, &tasks),
        tasks,
    };
    let plan = bridge::plan_with_switches(&request, &run_ctx.workspace, switches, budget_units)
        .map_err(|reason| RpcError::new("FORMATION_PLAN_REJECTED", reason.detail))?;
    let mut plan = plan;
    ensure_lead_node(&mut plan)?;
    let formation = plan.formation.clone();
    let started = std::time::Instant::now();
    let timeout = Duration::from_secs(run_ctx.turn_timeout_secs);
    // 用量/产物归属：RPC 任务不继承 `usage::SESSION`（task-local），
    // lead 节点自身的模型调用与工具产物同样要归到本会话。
    let executed = match crate::model::thinking::scoped_effort(
        Some(effort),
        crate::usage::SESSION.scope(session.to_string(), async {
            tokio::time::timeout(timeout, bridge::execute(&run_ctx, plan)).await
        }),
    )
    .await
    {
        Err(_) => {
            run_ctx.cancel.cancel();
            return Err(RpcError::new(
                "FORMATION_RUN_TIMEOUT",
                format!("编队执行超时（{} 秒）", run_ctx.turn_timeout_secs),
            ));
        }
        Ok(Err(reason)) => {
            return Err(RpcError::new("FORMATION_RUN_FALLBACK", reason.detail));
        }
        Ok(Ok(run)) => run,
    };

    let report = &executed.report;
    let nodes = serde_json::to_value(&report.nodes)
        .map_err(|err| RpcError::new("FORMATION_SERIALIZE_FAILED", err.to_string()))?;
    let node_list = nodes.as_array().cloned().unwrap_or_default();
    let (tokens_total, cache_total) = aggregate_usage(&node_list);
    let cache_hit_rate = match (tokens_total, cache_total) {
        (Some(total), Some(cache)) if total > 0 => Some(cache as f64 / total as f64),
        _ => None,
    };
    let approval_count = node_list
        .iter()
        .filter(|node| node.get("approvalId").and_then(Value::as_str).is_some())
        .count();

    let run_ok = report.settled && report.verdict.code == "pass";
    Ok(json!({
        "ok": run_ok,
        "code": if run_ok { Value::Null } else { json!("FORMATION_RUN_NOT_PASSED") },
        "error": if run_ok { Value::Null } else { json!(&report.verdict.reason) },
        "runId": report.formation_id,
        "session": session,
        "formation": &formation,
        "members": &formation.roles,
        "nodes": node_list,
        "edges": nodes_edges(report),
        "budget": ledger_json(&report.ledger),
        "tokens": {
            "total": tokens_total,
            "cacheRead": cache_total,
            "cacheHitRate": cache_hit_rate,
        },
        "approvals": {
            "count": approval_count,
            "nodeApprovalRequested": node_approval,
        },
        "verdict": &report.verdict,
        "settled": report.settled,
        "leadReply": &executed.lead_reply,
        "nodeOutputs": &report.outputs,
        "evidence": {
            "count": report.evidence.len(),
            "verified": report.evidence.iter().filter(|item| item.is_verified()).count(),
            "artifacts": &report.verified_artifacts,
        },
        "toolCalls": report.tool_calls,
        "denials": report.denials,
        "releases": &report.releases,
        "events": &report.events,
        "batches": &report.batches,
        "elapsedMs": started.elapsed().as_millis() as u64,
        "unsupportedToggles": if experience { json!(["experience"]) } else { json!([]) },
    }))
}

fn nodes_edges(report: &crate::team::executor::RunReport) -> Vec<Value> {
    report
        .nodes
        .iter()
        .flat_map(|node| {
            node.deps
                .iter()
                .map(|dep| json!({ "from": dep, "to": node.id }))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_config() -> Value {
        json!({
            "config": {
                "mainAgent": true,
                "multiModel": false,
                "subAgents": 2,
                "expertTeam": false,
                "swarm": false,
                "memory": true,
                "knowledgeBase": true,
                "toolDomains": ["workspace"],
                "taskScale": { "modules": 0, "steps": 0, "difficulty": "low" }
            }
        })
    }

    #[test]
    fn compile_without_goal_keeps_dag_null() {
        let result = compile(&base_config()).expect("编译应成功");
        assert_eq!(result["dag"], Value::Null);
        assert_eq!(result["dagReason"], "tasks_missing");
        assert_eq!(result["budget"]["used"], Value::Null);
        assert_eq!(result["budget"]["started"], false);
        assert!(result["formation"]["roles"]
            .as_array()
            .expect("roles")
            .iter()
            .any(|role| role["id"] == "lead"));
    }

    #[test]
    fn compile_with_goal_returns_real_dag_nodes() {
        let mut params = base_config();
        params["goal"] = json!("为编队页补组织图");
        let result = compile(&params).expect("编译应成功");
        let nodes = result["dag"]["nodes"].as_array().expect("dag nodes");
        assert_eq!(nodes.len(), 3, "两个显式子体 + 一个真实主控节点");
        assert!(
            nodes.iter().any(|node| node["id"] == "lead"),
            "必须有主控节点"
        );
        assert!(nodes.iter().all(|node| node["state"] == "pending"));
        assert!(result["dag"]["edges"].is_array());
    }

    #[test]
    fn malformed_explicit_tasks_are_rejected_instead_of_replaced() {
        let mut params = base_config();
        params["goal"] = json!("不得把坏输入换成自动任务");
        params["tasks"] = json!([{ "task": "缺少 id" }]);
        let error = compile(&params).expect_err("显式坏任务必须拒绝");
        assert_eq!(error.code, "FORMATION_TASKS_INVALID");
    }

    #[test]
    fn compile_without_primary_agent_is_rejected() {
        let mut params = base_config();
        params["config"]["mainAgent"] = json!(false);
        let error = compile(&params).expect_err("没有主控必须拒绝");
        assert_eq!(error.code, "FORMATION_LEAD_REQUIRED");
    }

    #[tokio::test]
    async fn run_rejects_invalid_model_config_before_execution() {
        let _serial = crate::tests::test_serialization::lock().await;
        let dir = crate::tests::test_serialization::unique_temp_path("formation-invalid-config");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config.yaml"), "model: [not-a-mapping").unwrap();
        let previous = crate::persistence::OVERRIDE_CONFIG_DIR.with(|c| c.borrow().clone());
        crate::persistence::config::Config::set_config_dir_override(dir.clone());
        let ctx = GatewayContext {
            config: crate::persistence::config::Config::default(),
            token: "test".into(),
            started_at: std::time::Instant::now(),
            bus: std::sync::Arc::new(crate::events::EventBus::default()),
        };
        let mut params = base_config();
        params["goal"] = json!("损坏配置不得进入编队执行");
        let result = run(&ctx, &params).await;
        crate::persistence::OVERRIDE_CONFIG_DIR.with(|c| *c.borrow_mut() = previous);
        std::fs::remove_dir_all(&dir).unwrap();

        let error = result.expect_err("配置损坏必须在任何执行前失败");
        assert_eq!(error.code, "FORMATION_CONFIG_LOAD_FAILED");
        assert!(ctx.bus.history_all().is_empty());
    }
}
