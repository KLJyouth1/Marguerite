//! 红队盲审（W1）：上下文隔离的批评者审查门。
//!
//! 设计要点（对齐 docs/agent-engineering-construction-report.md W1）：
//! - **上下文隔离**：批评者只见「任务描述 + 被审工件」，看不到执行者的推理轨迹、
//!   对话历史或身份字段（[`blind_packet`] 是对外唯一视角）；
//! - **互盲**：审查记录里的 `executor_model` 只用于判定异源性，[`blind_packet`]
//!   不携带它；批评者不知道谁来执行，执行者也不知道批评者的中间结论；
//! - **异源模型**：批评者模型默认经 [`resolve_role_model`] 取角色表偏好
//!   （`critic` → 强推理档），与执行者模型同源时如实标注 `heterogeneous=false`；
//! - **带证据打回**：盲审不通过时 verdict 必须逐条携带 evidence，状态落
//!   `sent_back=true`，须经 [`rpc_resolve`]（采纳返工 / 人工覆盖）才闭环。
//!
//! 离线盲审预检是**确定性规则**（缺工件 / 无验证证据 / 空结论），不联网、不调模型；
//! 它给的是「必然成立的扣分项」，模型侧批评可在此之上叠加。台账为进程内有界表
//! （[`MAX_REVIEWS`]），测试用 [`reset_for_tests`] 复位。

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::agent::multi_strategy::resolve_role_model;

/// 批评者角色键（与 `resolve_role_model` 内置表一致：critic → 强推理档）。
pub const CRITIC_ROLE: &str = "critic";

/// 台账容量上限：超出时淘汰最旧的已办结记录，未办结的不淘汰。
pub const MAX_REVIEWS: usize = 128;

/// 严重级（与 webui ReviewCard 的着色一一对应）。
pub const SEVERITY_CRITICAL: &str = "critical";
pub const SEVERITY_MAJOR: &str = "major";
pub const SEVERITY_MINOR: &str = "minor";

/// 状态：pending（已登记待审）→ completed（有结论）→ resolved（已办结）。
pub const STATUS_PENDING: &str = "pending";
pub const STATUS_COMPLETED: &str = "completed";
pub const STATUS_RESOLVED: &str = "resolved";

/// 处置：rework = 采纳打回意见返工；override = 人工覆盖放行（须给理由）。
pub const RESOLUTION_REWORK: &str = "rework";
pub const RESOLUTION_OVERRIDE: &str = "override";

/// 一条批评意见。`evidence` 必填：没有证据的意见不允许出现在打回结论里。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CriticIssue {
    /// critical / major / minor
    pub severity: String,
    /// 意见类别（如 missing_artifact / no_verification_evidence / empty_conclusion）
    pub kind: String,
    /// 证据：指向工件中可复核的事实（原文片段或缺失事实的说明）。
    pub evidence: String,
    /// 建议的返工方向。
    pub suggestion: String,
}

/// 盲审结论。`approved=false` 时 `issues` 必须非空（打回必须带证据）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CriticVerdict {
    pub approved: bool,
    /// 一句话结论。
    pub summary: String,
    pub issues: Vec<CriticIssue>,
}

/// 一次盲审的完整记录（台账内视角：含执行者身份，仅用于异源判定与审计）。
/// 序列化保持 snake_case（前端契约 `webui/src/api/governance.ts` 同名同形；
/// 盲审包 blindPacket 才是 camelCase）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CriticReview {
    pub id: String,
    pub session: String,
    /// 任务描述（批评者可见）。
    pub task: String,
    /// 被审工件正文（批评者可见；可为空 → 必然打回）。
    pub artifact: String,
    /// 工件 sha256（防篡改标识）。
    pub artifact_sha256: String,
    /// 执行者模型（**批评者不可见**，仅用于异源判定与审计）。
    pub executor_model: String,
    /// 批评者模型（`resolve_role_model(CRITIC_ROLE, …)` 的解析结果）。
    pub critic_model: String,
    /// 批评者与执行者是否异源（不同模型）。同源时如实标注 false，不伪装隔离。
    pub heterogeneous_model: bool,
    /// 上下文隔离恒为 true（本模块的构造路径保证了这一点）。
    pub context_isolated: bool,
    /// pending / completed / resolved
    pub status: String,
    /// 盲审不通过即打回：结论未获采纳（rework/override）前为 true。
    pub sent_back: bool,
    pub verdict: Option<CriticVerdict>,
    /// rework / override
    pub resolution: Option<String>,
    pub resolved_reason: Option<String>,
    pub created_at_ms: u64,
    pub resolved_at_ms: Option<u64>,
}

impl CriticReview {
    /// 批评者视角的盲审包：不含 session 身份、执行者模型与处置历史。
    pub fn blind_packet(&self) -> Value {
        json!({
            "reviewId": self.id,
            "task": self.task,
            "artifact": self.artifact,
            "artifactSha256": self.artifact_sha256,
            "criticModel": self.critic_model,
            "contextIsolated": self.context_isolated,
        })
    }

    /// 台账视图（review.get 返回）：完整记录 + 盲审包一并给出。
    pub fn to_json(&self) -> Value {
        let mut body = serde_json::to_value(self).unwrap_or_else(|_| json!({}));
        body["blindPacket"] = self.blind_packet();
        body
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn sha256_hex(text: &str) -> String {
    let mut h = Sha256::new();
    h.update(text.as_bytes());
    format!("{:x}", h.finalize())
}

/// 进程内盲审台账（BTreeMap 按 id 有序；[`MAX_REVIEWS`] 有界）。
static REVIEWS: Mutex<BTreeMap<String, CriticReview>> = Mutex::new(BTreeMap::new());

fn reviews() -> std::sync::MutexGuard<'static, BTreeMap<String, CriticReview>> {
    REVIEWS.lock().unwrap_or_else(|e| e.into_inner())
}

/// 淘汰最旧的已办结记录；没有已办结记录时淘汰最旧一条（保证有界）。
fn evict_oldest(map: &mut BTreeMap<String, CriticReview>) {
    let victim = map
        .values()
        .min_by_key(|r| (u8::from(r.status != STATUS_RESOLVED), r.created_at_ms))
        .map(|r| r.id.clone());
    if let Some(id) = victim {
        map.remove(&id);
    }
}

/// 离线确定性盲审：只依据「任务 + 工件」可复核的事实给意见。
/// 规则全部可离线复现，绝不联网、不臆造证据。
fn offline_critic_pass(task: &str, artifact: &str) -> CriticVerdict {
    let mut issues: Vec<CriticIssue> = Vec::new();
    if artifact.trim().is_empty() {
        issues.push(CriticIssue {
            severity: SEVERITY_CRITICAL.to_string(),
            kind: "missing_artifact".to_string(),
            evidence: "被审工件为空：盲审无可复核对象".to_string(),
            suggestion: "提交工件正文后重新发起盲审".to_string(),
        });
    } else {
        // 验证证据：工件必须出现可复核的验证痕迹（命令/测试/退出码/门禁关键词）。
        let lowered = artifact.to_lowercase();
        let markers = [
            "test", "verify", "cargo", "npm", "pytest", "pass", "exit 0", "[pass]",
        ];
        let has_evidence = markers.iter().any(|m| lowered.contains(m));
        if !has_evidence {
            issues.push(CriticIssue {
                severity: SEVERITY_MAJOR.to_string(),
                kind: "no_verification_evidence".to_string(),
                evidence: "工件内未发现任何验证痕迹（test/verify/构建命令/退出码）".to_string(),
                suggestion: "补充可复核的验证输出（命令、退出码、测试结果）".to_string(),
            });
        }
        if artifact.trim().len() < 16 {
            issues.push(CriticIssue {
                severity: SEVERITY_MINOR.to_string(),
                kind: "thin_artifact".to_string(),
                evidence: format!(
                    "工件正文仅 {} 字节，信息量不足以支撑结论",
                    artifact.trim().len()
                ),
                suggestion: "补充结论的支撑内容".to_string(),
            });
        }
    }
    if task.trim().is_empty() {
        issues.push(CriticIssue {
            severity: SEVERITY_MAJOR.to_string(),
            kind: "empty_task".to_string(),
            evidence: "任务描述为空：盲审无法对照验收目标".to_string(),
            suggestion: "补写任务目标后重新发起盲审".to_string(),
        });
    }
    let approved = issues.iter().all(|i| i.severity == SEVERITY_MINOR);
    CriticVerdict {
        approved,
        summary: if approved {
            "盲审通过：未发现须打回的扣分项".to_string()
        } else {
            format!("盲审不通过：{} 条须处理的意见（均附证据）", issues.len())
        },
        issues,
    }
}

/// 从 params 取必填字符串；缺失/空串返回 `None`。
fn param_str(params: &Value, key: &str) -> Option<String> {
    params
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// `review.start`：登记一次盲审并立即跑离线盲审预检。
///
/// params：`task`（必填）、`session`（可选）、`artifact`（可空 → 必然打回）、
/// `executorModel`（可选；缺省按未知处理）。返回完整台账视图。
pub fn rpc_start(params: &Value) -> Value {
    let Some(task) = param_str(params, "task") else {
        return json!({ "ok": false, "error": "task 不能为空：盲审需要对照的验收目标" });
    };
    let session = param_str(params, "session").unwrap_or_default();
    let artifact = params
        .get("artifact")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let executor_model = param_str(params, "executorModel")
        .or_else(|| param_str(params, "executor_model"))
        .unwrap_or_default();
    // 异源模型：批评者走角色表（critic → 强推理档）；执行者身份未知时无法判定异源，
    // 如实标 false，不伪装。
    let critic_model = resolve_role_model(CRITIC_ROLE, "deepseek-v4-pro");
    let heterogeneous_model = !executor_model.is_empty() && critic_model != executor_model;

    let verdict = offline_critic_pass(&task, &artifact);
    let artifact_sha256 = sha256_hex(&artifact);
    let review = CriticReview {
        id: format!("rev-{}", Uuid::new_v4()),
        session,
        task,
        artifact,
        artifact_sha256,
        executor_model,
        critic_model,
        heterogeneous_model,
        context_isolated: true,
        status: STATUS_COMPLETED.to_string(),
        sent_back: !verdict.approved,
        verdict: Some(verdict),
        resolution: None,
        resolved_reason: None,
        created_at_ms: now_ms(),
        resolved_at_ms: None,
    };
    let view = review.to_json();
    let review_id = review.id.clone();
    let mut map = reviews();
    if map.insert(review.id.clone(), review).is_none() && map.len() > MAX_REVIEWS {
        evict_oldest(&mut map);
    }
    // 真回读（动作证据门禁口径，同 poker.start）：登记后从存储读回，证明记录确实落地。
    let stored = map.contains_key(&review_id);
    json!({ "ok": true, "review": view, "stored": stored })
}

/// `review.get`：按 id 取一条盲审记录。
pub fn rpc_get(params: &Value) -> Value {
    let Some(id) = param_str(params, "id") else {
        return json!({ "ok": false, "error": "id 不能为空" });
    };
    match reviews().get(&id) {
        Some(review) => json!({ "ok": true, "review": review.to_json() }),
        None => json!({ "ok": false, "error": format!("盲审记录 `{id}` 不存在") }),
    }
}

/// `review.list`：列出盲审记录（可选 `session` 过滤；最新在前）。
pub fn rpc_list(params: &Value) -> Value {
    let session = param_str(params, "session");
    let map = reviews();
    let mut rows: Vec<&CriticReview> = map
        .values()
        .filter(|r| session.as_deref().is_none_or(|s| r.session == s))
        .collect();
    rows.sort_by_key(|r| std::cmp::Reverse(r.created_at_ms));
    let items: Vec<Value> = rows.iter().map(|r| r.to_json()).collect();
    json!({ "ok": true, "total": items.len(), "reviews": items })
}

/// `review.resolve`：办结一次盲审。未通过（sent_back）的记录必须显式处置：
/// `resolution = rework`（采纳返工）或 `override`（人工覆盖，须给 reason）。
pub fn rpc_resolve(params: &Value) -> Value {
    let Some(id) = param_str(params, "id") else {
        return json!({ "ok": false, "error": "id 不能为空" });
    };
    let resolution = param_str(params, "resolution");
    let reason = param_str(params, "reason");
    let mut map = reviews();
    let Some(review) = map.get_mut(&id) else {
        return json!({ "ok": false, "error": format!("盲审记录 `{id}` 不存在") });
    };
    if review.status == STATUS_RESOLVED {
        return json!({ "ok": false, "error": format!("盲审记录 `{id}` 已办结，不可重复处置") });
    }
    let Some(resolution) = resolution else {
        return json!({
            "ok": false,
            "error": "resolution 必填：`rework`（采纳打回返工）或 `override`（人工覆盖，须给 reason）",
        });
    };
    if resolution != RESOLUTION_REWORK && resolution != RESOLUTION_OVERRIDE {
        return json!({
            "ok": false,
            "error": format!("未知 resolution `{resolution}`：只接受 rework / override"),
        });
    }
    if resolution == RESOLUTION_OVERRIDE && reason.is_none() {
        return json!({
            "ok": false,
            "error": "override 必须携带 reason：人工覆盖打回结论必须留痕",
        });
    }
    review.resolution = Some(resolution);
    review.resolved_reason = reason;
    review.status = STATUS_RESOLVED.to_string();
    review.resolved_at_ms = Some(now_ms());
    // 已显式处置：打回闭环（采纳返工或人工覆盖），不再悬挂 sent_back。
    review.sent_back = false;
    let view = review.to_json();
    json!({ "ok": true, "review": view })
}

/// 测试专用：清空进程内盲审台账。
#[cfg(test)]
pub(crate) fn reset_for_tests() {
    reviews().clear();
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const EXECUTOR: &str = "deepseek-v4-flash";

    /// 测试共用进程内台账（REVIEWS），并行跑会互相算错 total / 触发淘汰；
    /// 用同一把锁把本模块测试串行化（断言前先拿锁，持有到测试结束）。
    static TEST_SERIAL: Mutex<()> = Mutex::new(());

    fn test_serial() -> std::sync::MutexGuard<'static, ()> {
        TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn start_ok(params: Value) -> Value {
        let out = rpc_start(&params);
        assert_eq!(out["ok"], true, "review.start 应成功: {out}");
        out
    }

    #[test]
    fn blind_packet_never_carries_executor_identity() {
        let _serial = test_serial();
        reset_for_tests();
        let out = start_ok(json!({
            "task": "实现登录 API",
            "session": "ws.s1",
            "artifact": "cargo test 全绿 [PASS] exit 0",
            "executorModel": EXECUTOR,
        }));
        let packet = &out["review"]["blindPacket"];
        assert!(
            packet.get("executor_model").is_none(),
            "盲审包不得带执行者模型: {packet}"
        );
        assert!(packet.get("executorModel").is_none());
        assert!(packet.get("session").is_none(), "盲审包不得带会话身份");
        // 互盲是构造路径保证的：完整记录里 context_isolated 恒 true。
        assert_eq!(out["review"]["context_isolated"], true);
    }

    #[test]
    fn critic_model_resolved_via_role_table_and_heterogeneous_by_default() {
        let _serial = test_serial();
        reset_for_tests();
        let out = start_ok(json!({
            "task": "实现登录 API",
            "artifact": "cargo test 全绿 [PASS] exit 0",
            "executorModel": EXECUTOR,
        }));
        // 内置角色表：critic → 强推理档，与 coder 默认（轻量快档）异源。
        assert_eq!(
            out["review"]["critic_model"],
            resolve_role_model(CRITIC_ROLE, "deepseek-v4-pro")
        );
        assert_eq!(out["review"]["heterogeneous_model"], true);
    }

    #[test]
    fn same_model_is_honestly_marked_not_heterogeneous() {
        let _serial = test_serial();
        reset_for_tests();
        let out = start_ok(json!({
            "task": "实现登录 API",
            "artifact": "cargo test 全绿 [PASS] exit 0",
            "executorModel": "deepseek-v4-pro",
        }));
        // critic 角色表偏好恰好也是 deepseek-v4-pro → 同源，如实标注 false。
        assert_eq!(out["review"]["heterogeneous_model"], false);
    }

    #[test]
    fn passing_artifact_is_approved() {
        let _serial = test_serial();
        reset_for_tests();
        let out = start_ok(json!({
            "task": "实现登录 API",
            "artifact": "cargo test --workspace 全绿：每条 [PASS]，exit 0",
        }));
        assert_eq!(out["review"]["verdict"]["approved"], true);
        assert_eq!(out["review"]["sent_back"], false);
        assert_eq!(out["review"]["status"], STATUS_COMPLETED);
    }

    #[test]
    fn missing_artifact_is_sent_back_with_evidence() {
        let _serial = test_serial();
        reset_for_tests();
        let out = start_ok(json!({ "task": "实现登录 API" }));
        assert_eq!(out["review"]["verdict"]["approved"], false);
        assert_eq!(out["review"]["sent_back"], true);
        let issues = out["review"]["verdict"]["issues"]
            .as_array()
            .expect("打回必须带意见");
        assert!(
            issues
                .iter()
                .all(|i| !i["evidence"].as_str().unwrap_or("").is_empty()),
            "每条打回意见都必须带证据: {issues:?}"
        );
    }

    #[test]
    fn artifact_without_verification_evidence_is_sent_back() {
        let _serial = test_serial();
        reset_for_tests();
        let out = start_ok(json!({
            "task": "实现登录 API",
            "artifact": "我觉得代码看起来已经写完了。",
        }));
        assert_eq!(out["review"]["verdict"]["approved"], false);
        let issues = out["review"]["verdict"]["issues"].as_array().unwrap();
        assert!(issues
            .iter()
            .any(|i| i["kind"] == "no_verification_evidence"));
    }

    #[test]
    fn resolve_requires_explicit_resolution_for_sent_back() {
        let _serial = test_serial();
        reset_for_tests();
        let start = start_ok(json!({ "task": "t" }));
        let id = start["review"]["id"].as_str().unwrap().to_string();

        // 缺 resolution → 拒绝
        let missing = rpc_resolve(&json!({ "id": id }));
        assert_eq!(missing["ok"], false);

        // override 无 reason → 拒绝（人工覆盖必须留痕）
        let no_reason = rpc_resolve(&json!({ "id": id, "resolution": "override" }));
        assert_eq!(no_reason["ok"], false);

        // rework → 闭环，sent_back 复位
        let done =
            rpc_resolve(&json!({ "id": id, "resolution": "rework", "reason": "按证据返工" }));
        assert_eq!(done["ok"], true);
        assert_eq!(done["review"]["status"], STATUS_RESOLVED);
        assert_eq!(done["review"]["sent_back"], false);
        assert_eq!(done["review"]["resolution"], RESOLUTION_REWORK);

        // 已办结不可重复处置
        let again = rpc_resolve(&json!({ "id": id, "resolution": "rework" }));
        assert_eq!(again["ok"], false);
    }

    #[test]
    fn override_with_reason_closes_review() {
        let _serial = test_serial();
        reset_for_tests();
        let start = start_ok(json!({ "task": "t" }));
        let id = start["review"]["id"].as_str().unwrap().to_string();
        let done = rpc_resolve(&json!({
            "id": id,
            "resolution": "override",
            "reason": "证据已线下复核，放行",
        }));
        assert_eq!(done["ok"], true);
        assert_eq!(done["review"]["resolution"], RESOLUTION_OVERRIDE);
        assert_eq!(done["review"]["resolved_reason"], "证据已线下复核，放行");
    }

    #[test]
    fn get_and_list_roundtrip_with_session_filter() {
        let _serial = test_serial();
        reset_for_tests();
        let a = start_ok(
            json!({ "task": "任务 A", "session": "ws.a", "artifact": "cargo test exit 0 [PASS]" }),
        );
        let _b =
            start_ok(json!({ "task": "任务 B", "session": "ws.b", "artifact": "npm test exit 0" }));
        let id_a = a["review"]["id"].as_str().unwrap();
        let got = rpc_get(&json!({ "id": id_a }));
        assert_eq!(got["ok"], true);
        assert_eq!(got["review"]["task"], "任务 A");

        let all = rpc_list(&json!({}));
        assert_eq!(all["total"], 2);
        let filtered = rpc_list(&json!({ "session": "ws.a" }));
        assert_eq!(filtered["total"], 1);
        assert_eq!(filtered["reviews"][0]["session"], "ws.a");

        let missing = rpc_get(&json!({ "id": "rev-nope" }));
        assert_eq!(missing["ok"], false);
    }

    #[test]
    fn start_without_task_is_rejected() {
        let _serial = test_serial();
        reset_for_tests();
        let out = rpc_start(&json!({}));
        assert_eq!(out["ok"], false);
        assert!(out["error"].as_str().unwrap_or("").contains("task"));
    }

    #[test]
    fn artifact_digest_is_sha256_of_submitted_text() {
        let _serial = test_serial();
        reset_for_tests();
        let artifact = "cargo test exit 0";
        let out = start_ok(json!({ "task": "t", "artifact": artifact }));
        assert_eq!(out["review"]["artifact_sha256"], sha256_hex(artifact));
    }
}
