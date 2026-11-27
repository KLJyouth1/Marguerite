//! 真实节点执行器：把 `SubAgentManager` 包装成编队 DAG 的节点执行体。
//!
//! # 为什么不是「用提示词约束」
//!
//! 每个节点都拿到一个 [`crate::mcp::registry::ToolRegistry::scoped`] 视图：
//! 白名单之外的工具既不广告给模型，也无法执行；写类工具在执行前校验领地。
//! 模型即使从历史对话里"记得"某个工具名，调用也会在注册表层被拒。
//!
//! # 证据
//!
//! 证据不从 `NodeOutcome::Done` 反推。执行器读取 scoped registry 的真实调用轨迹，
//! 对成功的 `write_file` / `edit_file` 等**重新** stat + sha256 产物，
//! 生成带 `VerificationStatus::Passed` 的 `Hash` 证据；文件不存在则生成 `Failed`
//! 证据（不是省略），让终态至少停在 `blocked`。

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use sha2::{Digest, Sha256};

use super::dag::DagNode;
use super::executor::{AsyncNodeExecutor, NodeExecution};
use super::formation::RolePlan;
use super::routing::ModelTier;
use crate::agent::subagent::{SubAgentConfig, SubAgentManager, SubAgentStatus};
use crate::governance::completion_gate::VerificationStatus;
use crate::governance::settlement::TURN_ARTIFACT_CRITERION;
use crate::governance::task_contract::{EvidenceOrigin, EvidenceRecord};
use crate::mcp::registry::{ToolAccessPolicy, ToolRegistry, ToolVerdict};
use crate::model::router::{Complexity, IntentType, ModelRouter};

/// 一个节点的提示材料（映射层从 `SubtaskSpec` 生成）。
#[derive(Debug, Clone)]
pub struct NodePrompt {
    /// 子任务描述。
    pub task: String,
    /// 角色人设。
    pub system_prompt: String,
    /// 模型路由意图。
    pub intent: IntentType,
    /// 模型路由复杂度。
    pub complexity: Complexity,
}

impl NodePrompt {
    /// 构造。
    pub fn new(
        task: impl Into<String>,
        system_prompt: impl Into<String>,
        intent: IntentType,
        complexity: Complexity,
    ) -> Self {
        Self {
            task: task.into(),
            system_prompt: system_prompt.into(),
            intent,
            complexity,
        }
    }
}

/// 真实异步节点执行器。
pub struct SubAgentNodeExecutor {
    parent: Arc<ToolRegistry>,
    router: Arc<ModelRouter>,
    workspace: PathBuf,
    session: Option<String>,
    prompts: BTreeMap<String, NodePrompt>,
    /// 所有节点的策略引用（用于把「越权拒绝」汇总回调用方）。
    policies: std::sync::Mutex<Vec<Arc<ToolAccessPolicy>>>,
    /// 整轮取消信号（回退/超时时由调用方触发，成员任务协作式退出）。
    cancel: Option<Arc<crate::orchestration::cancel::CancelSignal>>,
    /// 本次编队 run id（审批事件与台账归因）。
    run_id: String,
    /// 写节点执行前是否需要人工审批。
    node_approval: bool,
    /// 全局 ApprovalGate 一次只允许一个挂起项：节点审批必须串行。
    approval_lock: tokio::sync::Mutex<()>,
    /// 可选工具审批门注入；生产默认仍使用进程级门。
    tool_approval_gate: Option<Arc<crate::guard::gateway::ApprovalGate>>,
}

impl SubAgentNodeExecutor {
    /// 构造执行器。
    pub fn new(
        parent: Arc<ToolRegistry>,
        router: Arc<ModelRouter>,
        workspace: PathBuf,
        session: Option<String>,
        prompts: BTreeMap<String, NodePrompt>,
    ) -> Self {
        Self {
            parent,
            router,
            workspace,
            session,
            prompts,
            policies: std::sync::Mutex::new(Vec::new()),
            cancel: None,
            run_id: String::new(),
            node_approval: false,
            approval_lock: tokio::sync::Mutex::new(()),
            tool_approval_gate: None,
        }
    }

    /// 绑定 run id（写审批事件与计量键）。
    pub fn with_run_id(mut self, run_id: impl Into<String>) -> Self {
        self.run_id = run_id.into();
        self
    }

    /// 注入节点内工具的审批门；节点级审批仍沿用原进程级门。
    pub fn with_approval_gate(
        mut self,
        gate: Arc<crate::guard::gateway::ApprovalGate>,
    ) -> Self {
        self.tool_approval_gate = Some(gate);
        self
    }

    /// 写节点执行前是否要求人工审批（默认关闭）。
    pub fn with_node_approval(mut self, enabled: bool) -> Self {
        self.node_approval = enabled;
        self
    }

    /// 节点计量键：只影响 usage 台账，不改变产物归因会话。
    fn meter_key(&self, node_id: &str) -> String {
        let session = self.session.as_deref().unwrap_or("formation");
        format!("{session}#{node_id}")
    }

    /// 挂起节点审批并等待裁决；返回 `(approval_id, status)`。
    async fn request_node_approval(
        &self,
        node: &DagNode,
        role: &RolePlan,
    ) -> (Option<String>, Option<String>) {
        let args = serde_json::json!({
            "runId": self.run_id,
            "nodeId": node.id,
            "role": role.id,
            "territory": node.territory,
            "reason": "写节点执行前需要人工确认",
        });
        // 编队节点的裁决与工具调用共用同一张规则表；真实 run id 同时是
        // 生产无人值守上下文标记（测试直接构造的空 run id 不触发）。
        let input = crate::guard::approval_policy::ApprovalInput {
            tool: "formation.node",
            args: &args,
            unattended: !self.run_id.is_empty(),
            workspace: Some(self.workspace.as_path()),
        };
        let decision = crate::guard::approval_policy::global().evaluate(&input);
        match decision.level {
            crate::guard::approval_policy::ApprovalLevel::Allow => return (None, None),
            crate::guard::approval_policy::ApprovalLevel::Deny => {
                return (None, Some("denied_by_policy".to_string()));
            }
            crate::guard::approval_policy::ApprovalLevel::Ask => {}
        }
        if !crate::guard::gateway::agent_approval_host_present() {
            return (None, Some("unavailable".to_string()));
        }
        let gate = crate::guard::gateway::agent_gate();
        let args = args.to_string();
        // 归属：会话 = 编队会话，任务 = run id；多 pending 下每条节点审批互不阻塞。
        let pending = gate.request_with(crate::guard::gateway::ApprovalRequest {
            tool: "formation.node".to_string(),
            args,
            risk: crate::guard::gateway::RiskLevel::Medium,
            origin: crate::guard::gateway::ApprovalOrigin::default(),
            session: self.session.clone(),
            turn: None,
            task: Some(self.run_id.clone()),
            unattended: !self.run_id.is_empty(),
            // 宿主位逐条快照，不再改写门级默认（并发节点不会互相污染）。
            interactive: Some(true),
            timeout: None,
            policy_rule: decision.rule.clone(),
            policy_reason: Some(decision.reason.clone()),
        });
        crate::guard::approval_registry::global_registry().register(gate.clone(), &pending);
        if let Some(bus) = crate::events::global_bus() {
            let deadline_secs = chrono::Utc::now().timestamp() + pending.timeout.as_secs() as i64;
            bus.publish(crate::events::Envelope::new(
                crate::events::EventType::Approval,
                serde_json::json!({
                    "approval_id": pending.id,
                    "id": pending.id,
                    "tool": "formation.node",
                    "tool_name": "formation.node",
                    "node_id": node.id,
                    "run_id": self.run_id,
                    "role": role.id,
                    "territory": node.territory,
                    "risk": "medium",
                    "policy_rule": decision.rule,
                    "policy_reason": decision.reason,
                    "session_key": self.session,
                    "source": "team.node",
                    "deadline": deadline_secs,
                }),
                self.session.clone().unwrap_or_else(|| "formation".to_string()),
            ));
        }
        // 等待裁决：订阅审批门的 record() 唤醒，不轮询（第四个入口已与
        // agent::tool_cycle / chain::executor / plan::runner 收敛到同一实现）。
        let outcome = gate.wait(&pending).await;
        crate::guard::approval_registry::global_registry().unregister(&pending.id);
        let status = match outcome {
            crate::guard::gateway::ApprovalOutcome::Approved => "approved",
            crate::guard::gateway::ApprovalOutcome::Denied => "denied",
            crate::guard::gateway::ApprovalOutcome::Timeout => "timeout",
            crate::guard::gateway::ApprovalOutcome::Pending => "pending",
        };
        (Some(pending.id), Some(status.to_string()))
    }

    /// 注入整轮取消信号（编排器在回退/超时时触发）。
    pub fn with_cancel_signal(
        mut self,
        signal: Arc<crate::orchestration::cancel::CancelSignal>,
    ) -> Self {
        self.cancel = Some(signal);
        self
    }

    /// 累计越权拒绝次数（所有节点）。
    pub fn total_denials(&self) -> u32 {
        self.policies
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .map(|policy| policy.denials())
            .sum()
    }

    fn build_manager(&self, policy: Arc<ToolAccessPolicy>, node_id: &str) -> SubAgentManager {
        let scoped = Arc::new(ToolRegistry::scoped(
            self.parent.clone(),
            policy,
            self.workspace.clone(),
        ));
        let mut manager = SubAgentManager::new(SubAgentConfig::default(), scoped, self.router.clone());
        // 生产编队 run 一定带 run id：从这里开始，节点内工具按无人值守层判定。
        // 只读白名单不打断，写类与跨领地操作仍走审批。
        manager.set_unattended(!self.run_id.is_empty());
        if let Some(gate) = &self.tool_approval_gate {
            manager = manager.with_approval_gate(gate.clone());
        }
        if let Some(session) = &self.session {
            manager.set_session(session.clone());
        }
        manager.set_meter_session(self.meter_key(node_id));
        if let Some(signal) = &self.cancel {
            manager.set_cancel_signal(signal.clone());
        }
        manager
    }
}

#[async_trait]
impl AsyncNodeExecutor for SubAgentNodeExecutor {
    async fn execute(
        &self,
        node: &DagNode,
        role: &RolePlan,
        relayed: &[String],
    ) -> NodeExecution {
        let policy = Arc::new(super::isolation::policy_for(role, node, &self.workspace));
        self.policies
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(policy.clone());
        let Some(prompt) = self.prompts.get(&node.id) else {
            return NodeExecution::failed(format!("节点 {} 没有提示材料（映射层缺陷）", node.id));
        };

        // 写节点审批：真实挂起全局 ApprovalGate，等待外部裁决（不自动放行）。
        let (approval_id, approval_status) = if self.node_approval && node.write {
            let _serialized = self.approval_lock.lock().await;
            self.request_node_approval(node, role).await
        } else {
            (None, None)
        };
        if let Some(status) = approval_status.as_deref() {
            if status != "approved" {
                let mut execution =
                    NodeExecution::failed(format!("节点审批未通过（{status}），未执行"));
                execution.approval_id = approval_id;
                execution.approval_status = approval_status;
                return execution;
            }
        }

        let manager = self.build_manager(policy.clone(), &node.id);
        let relayed_text = if relayed.is_empty() {
            String::new()
        } else {
            format!(
                "\n\n【主控转述：上游依赖产出（成员之间没有直接信箱）】\n{}",
                relayed.join("\n\n")
            )
        };
        let context = format!(
            "编队节点 {}（角色 {}，领地 {}）。只在你的领地内完成任务。{}",
            node.id,
            role.id,
            node.territory.as_deref().unwrap_or("（只读）"),
            relayed_text
        );
        // 档位路由：编队给出的 tier 必须真实影响模型选择，而不是只写进审计事件。
        let complexity = match role.tier {
            ModelTier::Cheap => Complexity::Simple,
            ModelTier::Standard => Complexity::Medium,
            ModelTier::Strong => Complexity::Complex,
        };
        let spawned = manager
            .spawn_with_spec(
                &prompt.task,
                &context,
                &prompt.system_prompt,
                prompt.intent.clone(),
                complexity,
            )
            .await;
        let agent_id = match spawned {
            Ok(id) => id,
            Err(err) => {
                let mut execution =
                    NodeExecution::failed(format!("[成员启动失败] {err}"));
                execution.denials = policy.denials();
                execution.approval_id = approval_id;
                execution.approval_status = approval_status;
                return execution;
            }
        };
        let status = manager.wait_for(&agent_id).await;
        let (output, ok) = match status {
            Ok(SubAgentStatus::Completed { result }) => (result, true),
            Ok(SubAgentStatus::Failed { error }) => (format!("[成员执行失败] {error}"), false),
            Ok(SubAgentStatus::TimedOut) => ("[成员执行超时]".to_string(), false),
            Ok(SubAgentStatus::Pending) | Ok(SubAgentStatus::Running) => {
                ("[成员未完成]".to_string(), false)
            }
            Err(err) => (format!("[成员状态读取失败] {err}"), false),
        };
        let mut evidence = Vec::new();
        let mut verified_artifacts = Vec::new();
        collect_file_evidence(
            &self.workspace,
            &policy,
            &role.id,
            &mut evidence,
            &mut verified_artifacts,
        );
        let tool_calls = policy.trace().len() as u32;
        let cost_units = u64::from(tool_calls).saturating_add(1);
        // 节点级真实用量：meter_key 只归因到 usage 台账；没有记录就是 None。
        let usage = crate::usage::session_usage(&self.meter_key(&node.id));
        let tokens_used = usage.map(|item| item.total_tokens);
        let cache_read_tokens = usage.map(|item| item.cache_read_tokens);
        let outcome = if ok {
            super::dag::NodeOutcome::done(output, cost_units)
        } else {
            super::dag::NodeOutcome::failed(output, cost_units).unchanged()
        };
        NodeExecution {
            outcome,
            evidence,
            tool_calls,
            denials: policy.denials(),
            verified_artifacts,
            tokens_used,
            cache_read_tokens,
            approval_id,
            approval_status,
        }
    }
}

/// 从真实工具轨迹生成文件证据（重新 stat + sha256，不信任工具自述）。
fn collect_file_evidence(
    workspace: &std::path::Path,
    policy: &ToolAccessPolicy,
    executor: &str,
    evidence: &mut Vec<EvidenceRecord>,
    verified_artifacts: &mut Vec<String>,
) {
    let mut seen: BTreeMap<PathBuf, ()> = BTreeMap::new();
    for record in policy.trace() {
        if !matches!(record.verdict, ToolVerdict::Allowed) || record.ok != Some(true) {
            continue;
        }
        if !matches!(
            record.tool.as_str(),
            "write_file" | "append_file" | "edit_file" | "str_replace_editor"
        ) {
            continue;
        }
        let Some((_, raw)) = record.args.iter().find(|(key, _)| key == "path") else {
            continue;
        };
        let Ok(path) = crate::tools::fs_path::safe_resolve(workspace, raw) else {
            continue;
        };
        if seen.insert(path.clone(), ()).is_some() {
            continue;
        }
        match std::fs::read(&path) {
            Ok(bytes) => {
                let digest = hex_sha256(&bytes);
                let mut item = EvidenceRecord::hash(
                    TURN_ARTIFACT_CRITERION,
                    "sha256",
                    digest.clone(),
                    Some(digest.as_str()),
                );
                item.reference = format!("{}:sha256", path.display());
                // `observed` 必须是摘要本身：`EvidenceRecord::is_admissible` 会拿它与
                // `expected` 做等值比对，写成 "sha256=… bytes=…" 会让合法证据变不可采纳。
                item.observed = digest.clone();
                item.note = Some(format!("bytes={}", bytes.len()));
                // 执行器自证：保留原始哈希，但**不得**标 `Passed`——它只证明
                // 「产物存在且哈希可复算」，不证明「任务语义已完成」。终态要靠
                // 异体复核者（governance::independent_review）给出 `Passed`。
                item = item.with_origin(EvidenceOrigin::executor_self_check(
                    executor,
                    "stat+sha256",
                ));
                verified_artifacts.push(path.display().to_string());
                evidence.push(item);
            }
            Err(err) => {
                // 工具声称写入成功但磁盘上没有：留一条**核验失败**的证据，
                // 让缺口显式存在，而不是省略成"没有证据"。
                let mut item = EvidenceRecord::hash(
                    TURN_ARTIFACT_CRITERION,
                    "sha256",
                    "missing-file",
                    None,
                );
                item.reference = format!("{}:sha256", path.display());
                item.observed = format!("read_failed: {err}");
                item = item
                    .with_origin(EvidenceOrigin::executor_self_check(executor, "stat+sha256"))
                    .with_verification(VerificationStatus::Failed);
                evidence.push(item);
            }
        }
    }
}

fn hex_sha256(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn digest_is_stable_and_matches_known_vector() {
        assert_eq!(
            hex_sha256(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn file_evidence_is_recomputed_from_disk_not_from_tool_claim() {
        let dir = std::env::temp_dir().join(format!("marg-ev-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("out.txt"), "hello").unwrap();
        let policy = ToolAccessPolicy::new(
            ["write_file".to_string()],
            false,
            crate::tools::fs_path::safe_resolve(&dir, ".").ok(),
        );
        let args: HashMap<String, String> = [("path".to_string(), "out.txt".to_string())]
            .into_iter()
            .collect();
        policy.record(crate::mcp::registry::ToolTraceRecord {
            tool: "write_file".to_string(),
            args: args.into_iter().collect::<Vec<_>>(),
            verdict: crate::mcp::registry::ToolVerdict::Allowed,
            ok: Some(true),
            output_preview: Some("wrote 5 bytes".to_string()),
        });
        let mut evidence = Vec::new();
        let mut artifacts = Vec::new();
        collect_file_evidence(&dir, &policy, "worker-1", &mut evidence, &mut artifacts);
        assert_eq!(evidence.len(), 1, "一条成功写轨迹应产出一条哈希证据");
        assert!(
            !evidence[0].is_verified(),
            "执行器自产哈希不得标成已核验（Passed）"
        );
        assert_eq!(
            evidence[0].verification,
            None,
            "自产证据保持 Unverified（verification=None）"
        );
        let origin = evidence[0].origin.as_ref().expect("自产证据必须带来源");
        assert_eq!(origin.producer, "worker-1");
        assert!(origin.same_as_executor(), "来源必须标明与执行者同主体");
        assert_eq!(artifacts.len(), 1);
        let expected = hex_sha256(b"hello");
        assert_eq!(evidence[0].observed, expected);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 团队节点审批的等待必须由裁决**唤醒**，而不是 sleep 轮询：
    /// 在暂停时钟下，批准与拒绝都不得推进任何虚拟时间。
    #[tokio::test(start_paused = true)]
    async fn node_approval_wait_is_woken_by_decision_not_polled() {
        use crate::events::EventType;
        use crate::guard::approval_registry::{global_registry, DecisionResult};
        use crate::team::formation::MemoryScope;
        use crate::team::routing::{RoleKind, TaskKind};

        let _guard = crate::tests::test_serialization::lock().await;
        // 宿主在场判据是「进程级总线已注册」（gateway::agent_approval_host_present）。
        crate::events::set_global_bus(Arc::new(crate::events::EventBus::default()));
        // 若其它用例先注册过总线，上面的设置会被忽略：必须用实际生效的那条订阅。
        let bus = crate::events::global_bus().expect("全局事件总线必须已就绪");

        for approve in [true, false] {
            let session = format!("team-approval-{}", uuid::Uuid::new_v4());
            let dir = std::env::temp_dir().join(&session);
            std::fs::create_dir_all(&dir).unwrap();
            let executor = SubAgentNodeExecutor::new(
                Arc::new(ToolRegistry::new()),
                Arc::new(ModelRouter::new_with_cache(
                    &crate::persistence::config::Config::default(),
                    Arc::new(crate::cache::PrefixCache::new(16)),
                )),
                dir.clone(),
                Some(session.clone()),
                BTreeMap::new(),
            )
            .with_node_approval(true);
            let node = DagNode::new("node-1", "worker-1", RoleKind::Worker).as_write("src");
            let role = RolePlan {
                id: "worker-1".to_string(),
                kind: RoleKind::Worker,
                task: TaskKind::CodeEdit,
                tier: ModelTier::Cheap,
                tool_domains: vec!["fs".to_string()],
                territory: Some("src".to_string()),
                read_only: false,
                memory_scope: MemoryScope::None,
                knowledge_scopes: Vec::new(),
                budget_bp: 5000,
                rationale: "审批唤醒测试".to_string(),
            };

            let mut rx = bus.subscribe(&format!("{session}.approval"));
            let task =
                tokio::spawn(async move { executor.request_node_approval(&node, &role).await });

            // 只等 mpsc 唤醒，不 sleep：事件到达即说明挂起项已注册。
            let envelope = rx.recv().await.expect("等待中必须收到审批事件");
            assert_eq!(envelope.r#type, EventType::Approval);
            let approval_id = envelope.payload["approval_id"]
                .as_str()
                .expect("审批事件必须携带 approval_id")
                .to_string();

            let t0 = tokio::time::Instant::now();
            let decision = global_registry().decide(&approval_id, approve);
            assert!(
                matches!(decision, DecisionResult::Decided(_)),
                "裁决必须落到本次挂起项: {decision:?}"
            );

            let (reported_id, status) = task.await.expect("审批任务不应 panic");
            assert_eq!(reported_id.as_deref(), Some(approval_id.as_str()));
            assert_eq!(
                status.as_deref(),
                Some(if approve { "approved" } else { "denied" }),
                "批准/拒绝必须原样回传裁决结果"
            );
            // 若退化成 sleep 轮询，暂停时钟会被自动推进，这里就不再相等。
            assert_eq!(
                tokio::time::Instant::now(),
                t0,
                "审批等待必须由裁决唤醒；sleep 轮询会推进虚拟时间"
            );
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
