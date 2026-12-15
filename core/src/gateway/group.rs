//! 群聊方法族（`group.*`）：多 Agent 群聊 + 智能建群。
//!
//! # 四个方法
//!
//! | 方法 | 作用 |
//! |---|---|
//! | `group.create` | 建群：显式成员直建；不传 `roles` 则先确定性匹配，低置信度可追加一次 LLM 复核 |
//! | `group.list` | 列出本进程内所有群快照 |
//! | `group.turn` | 可选提交确定性检查 / 上一轮回报，然后取下一轮授权 |
//! | `group.close` | 终止群 |
//!
//! # 边界（诚实声明）
//!
//! - **建群两级匹配**：确定性打分达标时零模型调用；只有置信度不足且当前已配置
//!   可用模型（云端有 Key，或回环本地端点）时，异步 RPC 才发起**至多一次**
//!   LLM 验证。未配置模型、显式 `allowLlmVerify=false` 或验证失败时，响应如实
//!   写 `llmCalls` 与失败原因；仍不足 ⇒ `degraded: true` 且**不建群**，
//!   由调用方退回单 agent。同步 `create` 与既有单测保持确定性路径。
//! - **`group.turn` 不代打模型**：它只做确定性调度（选下一位发言人、生成结构化
//!   交接四件、扣预算、判退出条件），把授权交给调用方执行并回报。
//! - 群状态只在网关进程内存活（不落盘），重启即清空。

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, OnceLock};

use serde_json::{json, Value};

use crate::gateway::_helpers::DEFAULT_HTTP_TIMEOUT_SECS;
use crate::gateway::protocol::RpcError;
use crate::team::group::{
    DeterministicChecks, GroupLimits, GroupRole, GroupSession, TurnReport, VerifierAdmission,
};
use crate::team::role_match::{
    default_catalog, LlmVerdict, MatchOutcome, RoleMatchVerifier, RoleMatcher, RoleScore,
    LLM_VERIFY_MAX_TOKENS,
};

static REGISTRY: OnceLock<Mutex<BTreeMap<String, GroupSession>>> = OnceLock::new();
fn registry() -> &'static Mutex<BTreeMap<String, GroupSession>> {
    REGISTRY.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn lock() -> Result<std::sync::MutexGuard<'static, BTreeMap<String, GroupSession>>, RpcError> {
    registry()
        .lock()
        .map_err(|_| RpcError::new("GROUP_REGISTRY_POISONED", "群注册表锁已中毒"))
}

fn param_str(params: &Value, key: &str) -> Option<String> {
    params
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn parse<T: serde::de::DeserializeOwned>(params: &Value, key: &str) -> Result<Option<T>, RpcError> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(raw) => serde_json::from_value(raw.clone())
            .map(Some)
            .map_err(|err| {
                RpcError::new("INVALID_REQUEST", format!("参数 `{key}` 解析失败：{err}"))
            }),
    }
}

fn group_not_found(group_id: &str) -> RpcError {
    RpcError::new("GROUP_NOT_FOUND", format!("群不存在：{group_id}"))
}

struct PresetVerifier {
    verdict: Option<Result<LlmVerdict, String>>,
}

impl RoleMatchVerifier for PresetVerifier {
    fn verify(&mut self, _goal: &str, _candidates: &[RoleScore]) -> Result<LlmVerdict, String> {
        self.verdict
            .take()
            .unwrap_or_else(|| Err("LLM 验证裁决已被消费".to_string()))
    }
}

fn create_inner(
    params: &Value,
    verifier: Option<&mut dyn RoleMatchVerifier>,
) -> Result<Value, RpcError> {
    let goal = param_str(params, "goal")
        .ok_or_else(|| RpcError::new("INVALID_REQUEST", "goal 不可为空"))?;
    let explicit: Option<Vec<GroupRole>> = parse(params, "roles")?;
    let limits: GroupLimits = parse(params, "limits")?.unwrap_or_default();

    let (roles, match_value, degraded, solo_role) = match explicit {
        Some(roles) => (roles, Value::Null, false, Value::Null),
        None => {
            let catalog = default_catalog();
            let mut matcher = RoleMatcher::new();
            match matcher.match_roles(&goal, &catalog, verifier) {
                MatchOutcome::Matched { roles, report } => (
                    roles.iter().map(|spec| spec.to_role()).collect::<Vec<_>>(),
                    serde_json::to_value(&report).unwrap_or(Value::Null),
                    false,
                    Value::Null,
                ),
                MatchOutcome::DegradedSolo { role, report } => (
                    Vec::new(),
                    serde_json::to_value(&report).unwrap_or(Value::Null),
                    true,
                    role.and_then(|spec| serde_json::to_value(spec.to_role()).ok())
                        .unwrap_or(Value::Null),
                ),
            }
        }
    };

    if degraded {
        return Ok(json!({
            "ok": true,
            "degraded": true,
            "group": Value::Null,
            "match": match_value,
            "soloRole": solo_role,
            "reason": "置信度低于阈值：退化为单 agent，不建群",
        }));
    }

    let group_id = format!("grp.{}", uuid::Uuid::new_v4());
    let session = GroupSession::create(group_id.clone(), goal, roles, limits)
        .map_err(|err| RpcError::new("GROUP_INVALID", format!("建群被拒：{err}")))?;

    let snapshot = serde_json::to_value(session.snapshot()).unwrap_or(Value::Null);
    lock()?.insert(group_id.clone(), session);

    Ok(json!({
        "ok": true,
        "degraded": false,
        "groupId": group_id,
        "group": snapshot,
        "match": match_value,
    }))
}

/// 同步确定性建群入口；离线测试与不需要模型的调用方使用。
pub fn create(params: &Value) -> Result<Value, RpcError> {
    create_inner(params, None)
}

fn model_available(config: &crate::persistence::config::Config) -> bool {
    !config.model.api_key.trim().is_empty()
        || crate::model::router::is_loopback_endpoint(&config.model.base_url)
}

fn verification_prompt(goal: &str, scores: &Value) -> String {
    format!(
        "你是多 Agent 建群的低置信度复核器。只判断目标是否确实需要至少两个不同角色协作。\n\
         只能从下列候选角色 id 中选择，且必须包含 manager 与至少一个 actor；不要编造角色。\n\
         只输出一个 JSON 对象，不要 Markdown 代码围栏，格式：\n\
         {{\"accepted\":true,\"confidenceBp\":8000,\"chosenIds\":[\"manager\",\"coder\"],\"reason\":\"简短依据\"}}\n\
         confidenceBp 为 0..=10000 的整数；信息不足时 accepted=false、chosenIds=[]。\n\
         目标：{goal}\n候选打分（JSON）：{scores}"
    )
}

fn parse_verdict(
    raw: &str,
    valid_ids: &BTreeSet<String>,
    tokens_used: u64,
) -> Result<LlmVerdict, String> {
    let start = raw.find('{').ok_or("模型输出缺少 JSON 对象")?;
    let end = raw.rfind('}').ok_or("模型输出缺少 JSON 结束括号")?;
    if end <= start {
        return Err("模型输出的 JSON 区间无效".to_string());
    }
    let value: Value = serde_json::from_str(&raw[start..=end])
        .map_err(|err| format!("模型裁决不是合法 JSON：{err}"))?;
    let accepted = value
        .get("accepted")
        .and_then(Value::as_bool)
        .ok_or("裁决缺少 accepted 布尔值")?;
    let confidence_bp = value
        .get("confidenceBp")
        .and_then(Value::as_u64)
        .ok_or("裁决缺少 confidenceBp 整数")?;
    if confidence_bp > 10_000 {
        return Err("confidenceBp 超出 0..=10000".to_string());
    }
    let chosen_raw = value
        .get("chosenIds")
        .and_then(Value::as_array)
        .ok_or("裁决缺少 chosenIds 数组")?;
    let mut chosen_ids = Vec::new();
    for item in chosen_raw {
        let id = item.as_str().ok_or("chosenIds 含非字符串角色 id")?;
        if !valid_ids.contains(id) {
            return Err(format!("chosenIds 含未知角色 id：{id}"));
        }
        if !chosen_ids.iter().any(|existing| existing == id) {
            chosen_ids.push(id.to_string());
        }
    }
    if accepted && !chosen_ids.iter().any(|id| id == "manager") {
        return Err("accepted 裁决缺少 manager：星型拓扑不成立".to_string());
    }
    let reason = value
        .get("reason")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    Ok(LlmVerdict {
        accepted,
        confidence_bp: confidence_bp as u32,
        chosen_ids,
        tokens_used,
        reason,
    })
}

async fn request_verdict(
    config: &crate::persistence::config::Config,
    goal: &str,
    scores: &Value,
    valid_ids: &BTreeSet<String>,
) -> Result<LlmVerdict, String> {
    let router = crate::model::ModelRouter::new(config);
    let messages = vec![crate::types::Message::User {
        content: verification_prompt(goal, scores),
        timestamp: chrono::Utc::now(),
    }];
    let response = tokio::time::timeout(
        std::time::Duration::from_secs(DEFAULT_HTTP_TIMEOUT_SECS),
        router.chat_for_capped(
            &crate::model::IntentType::General,
            crate::model::Complexity::Medium,
            &messages,
            Some(LLM_VERIFY_MAX_TOKENS as u32),
        ),
    )
    .await
    .map_err(|_| "LLM 验证超过 20 秒".to_string())?
    .map_err(|err| err.to_string())?;
    let tokens_used = u64::from(response.usage.total_tokens);
    parse_verdict(&response.content, valid_ids, tokens_used)
}

/// `group.create` 的异步 RPC 入口：仅在确定性低置信度时请求一次模型复核。
pub async fn create_with_llm(
    params: &Value,
    config: &crate::persistence::config::Config,
) -> Result<Value, RpcError> {
    let should_verify = params
        .get("allowLlmVerify")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let explicit_roles = params.get("roles").is_some_and(|value| !value.is_null());
    if !should_verify || explicit_roles {
        return create_inner(params, None);
    }

    // 先跑确定性匹配：高置信度路径保持零网络、零 token。
    let deterministic = create_inner(params, None)?;
    let needs_verification = deterministic["degraded"].as_bool().unwrap_or(false)
        && deterministic["match"]["reasonCode"] == json!("low_confidence");
    if !needs_verification || !model_available(config) {
        return Ok(deterministic);
    }

    let goal = param_str(params, "goal")
        .ok_or_else(|| RpcError::new("INVALID_REQUEST", "goal 不可为空"))?;
    let catalog = default_catalog();
    let valid_ids: BTreeSet<String> = catalog.iter().map(|spec| spec.id.clone()).collect();
    let scores = deterministic["match"]["scores"].clone();
    let verdict = request_verdict(config, &goal, &scores, &valid_ids).await;
    let mut verifier = PresetVerifier {
        verdict: Some(verdict),
    };
    // 复用匹配器的预算、置信度、角色数与降级规则，避免出现第二套裁决口径。
    create_inner(params, Some(&mut verifier))
}

/// `group.list`
pub fn list(_params: &Value) -> Result<Value, RpcError> {
    let guard = lock()?;
    let groups: Vec<Value> = guard
        .values()
        .map(|session| serde_json::to_value(session.snapshot()).unwrap_or(Value::Null))
        .collect();
    Ok(json!({ "ok": true, "groups": groups }))
}

/// `group.turn`
///
/// 参数：`groupId`（必填）、`deterministicChecks`（可选）、`report`（可选）。
pub fn turn(params: &Value) -> Result<Value, RpcError> {
    let group_id = param_str(params, "groupId")
        .ok_or_else(|| RpcError::new("INVALID_REQUEST", "groupId 不可为空"))?;
    let checks: Option<DeterministicChecks> = parse(params, "deterministicChecks")?;
    let report: Option<TurnReport> = parse(params, "report")?;

    let mut guard = lock()?;
    let session = guard
        .get_mut(&group_id)
        .ok_or_else(|| group_not_found(&group_id))?;

    let mut admission = Value::Null;
    if let Some(checks) = checks {
        let verdict = session.submit_deterministic_checks(checks);
        admission = match verdict {
            VerifierAdmission::Admitted {
                verifier,
                token_cap,
            } => json!({ "admitted": true, "verifier": verifier, "tokenCap": token_cap }),
            VerifierAdmission::Denied { code, reason } => {
                json!({ "admitted": false, "code": code, "reason": reason })
            }
        };
    }

    let mut outcome = Value::Null;
    if let Some(report) = report {
        let recorded = session
            .record_turn(report)
            .map_err(|err| RpcError::new("GROUP_TURN_REJECTED", format!("本轮被拒：{err}")))?;
        outcome = serde_json::to_value(&recorded).unwrap_or(Value::Null);
    }

    let grant = if session.exit().is_none() {
        match session.next_speaker() {
            Ok(grant) => serde_json::to_value(&grant).unwrap_or(Value::Null),
            // 调度中发现预算见底：群已进入终止态，这不是 RPC 错误。
            Err(_) => Value::Null,
        }
    } else {
        Value::Null
    };

    Ok(json!({
        "ok": true,
        "groupId": group_id,
        "verifierAdmission": admission,
        "outcome": outcome,
        "grant": grant,
        "exit": session.exit().map(|exit| exit.as_str()),
        "group": serde_json::to_value(session.snapshot()).unwrap_or(Value::Null),
    }))
}

/// `group.close`
pub fn close(params: &Value) -> Result<Value, RpcError> {
    let group_id = param_str(params, "groupId")
        .ok_or_else(|| RpcError::new("INVALID_REQUEST", "groupId 不可为空"))?;
    let mut guard = lock()?;
    let session = guard
        .get_mut(&group_id)
        .ok_or_else(|| group_not_found(&group_id))?;
    session.close();
    Ok(json!({
        "ok": true,
        "groupId": group_id,
        "group": serde_json::to_value(session.snapshot()).unwrap_or(Value::Null),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_without_roles_degrades_when_goal_is_unmatched() {
        let res = create(&json!({ "goal": "zzz" })).expect("RPC 不应报错");
        assert_eq!(res["degraded"], json!(true));
        assert_eq!(res["group"], Value::Null);
        assert_eq!(res["match"]["llmCalls"], json!(0));
        assert_eq!(res["match"]["reasonCode"], json!("low_confidence"));
    }

    #[test]
    fn create_with_explicit_roles_builds_a_group() {
        let res = create(&json!({
            "goal": "修一个 bug",
            "roles": [
                { "id": "m", "name": "m", "kind": "manager", "modelFamily": "a", "systemPrompt": "p1", "toolDomains": ["plan"] },
                { "id": "w", "name": "w", "kind": "actor", "modelFamily": "b", "systemPrompt": "p2", "toolDomains": ["read"] },
                { "id": "v", "name": "v", "kind": "verifier", "modelFamily": "c", "systemPrompt": "p3", "toolDomains": ["review"] }
            ]
        }))
        .expect("显式成员应可建群");
        assert_eq!(res["degraded"], json!(false));
        assert!(res["groupId"].as_str().is_some());
        assert_eq!(res["group"]["roles"].as_array().map(Vec::len), Some(3));
    }

    #[test]
    fn create_rejects_homogeneous_roles() {
        let err = create(&json!({
            "goal": "修一个 bug",
            "roles": [
                { "id": "m", "name": "m", "kind": "manager", "modelFamily": "a", "systemPrompt": "same", "toolDomains": ["read"] },
                { "id": "w", "name": "w", "kind": "actor", "modelFamily": "a", "systemPrompt": "same", "toolDomains": ["read"] }
            ]
        }))
        .expect_err("三者全同必须被拒");
        assert_eq!(err.code, "GROUP_INVALID");
    }

    #[test]
    fn turn_rejects_unknown_group() {
        let err = turn(&json!({ "groupId": "grp.nope" })).expect_err("未知群必须报错");
        assert_eq!(err.code, "GROUP_NOT_FOUND");
    }

    #[test]
    fn turn_grants_then_records_and_lists() {
        let created = create(&json!({
            "goal": "修一个 bug",
            "roles": [
                { "id": "m", "name": "m", "kind": "manager", "modelFamily": "a", "systemPrompt": "p1", "toolDomains": ["plan"] },
                { "id": "w", "name": "w", "kind": "actor", "modelFamily": "b", "systemPrompt": "p2", "toolDomains": ["read"] }
            ]
        }))
        .expect("建群");
        let group_id = created["groupId"].as_str().unwrap().to_string();

        let first = turn(&json!({ "groupId": group_id })).expect("取授权");
        assert_eq!(
            first["grant"]["speaker"],
            json!("m"),
            "第一轮必须由 manager 开场"
        );
        assert!(first["grant"]["handoff"]["goal"].is_string());
        assert!(first["grant"]["handoff"]["outputFormat"].is_string());
        assert!(first["grant"]["handoff"]["toolBoundary"].is_array());
        assert!(first["grant"]["handoff"]["budgetTokens"].is_u64());

        let second = turn(&json!({
            "groupId": group_id,
            "report": { "speaker": "m", "summary": "拆成两步", "evidence": ["e1"], "tokens": 10, "toolCalls": 0 }
        }))
        .expect("回报 + 下一轮");
        assert_eq!(second["outcome"]["newEvidence"], json!(1));
        assert_eq!(second["grant"]["speaker"], json!("w"));

        let listed = list(&json!({})).expect("列表");
        assert!(listed["groups"].as_array().map(Vec::len).unwrap_or(0) >= 1);

        let closed = close(&json!({ "groupId": group_id })).expect("关闭");
        assert_eq!(closed["group"]["exit"], json!("closed"));
    }

    #[test]
    fn turn_surfaces_verifier_admission_denial() {
        let created = create(&json!({
            "goal": "修一个 bug",
            "roles": [
                { "id": "m", "name": "m", "kind": "manager", "modelFamily": "a", "systemPrompt": "p1", "toolDomains": ["plan"] },
                { "id": "w", "name": "w", "kind": "actor", "modelFamily": "b", "systemPrompt": "p2", "toolDomains": ["read"] },
                { "id": "v", "name": "v", "kind": "verifier", "modelFamily": "c", "systemPrompt": "p3", "toolDomains": ["review"] }
            ]
        }))
        .expect("建群");
        let group_id = created["groupId"].as_str().unwrap().to_string();
        let res = turn(&json!({
            "groupId": group_id,
            "deterministicChecks": { "compile": true, "test": false, "lint": true, "artifactsPresent": true, "source": "unit-test" }
        }))
        .expect("提交确定性检查");
        assert_eq!(res["verifierAdmission"]["admitted"], json!(false));
        assert_eq!(
            res["verifierAdmission"]["code"],
            json!("deterministic_checks_failed")
        );
    }

    fn valid_ids() -> BTreeSet<String> {
        ["manager", "coder", "researcher", "analyst", "verifier"]
            .into_iter()
            .map(str::to_string)
            .collect()
    }

    #[test]
    fn verdict_parser_reads_fenced_json_and_keeps_usage() {
        let raw = "```json\n{\"accepted\":true,\"confidenceBp\":8100,\"chosenIds\":[\"manager\",\"coder\",\"coder\"],\"reason\":\"需要协作\"}\n```";
        let verdict = parse_verdict(raw, &valid_ids(), 123).expect("合法裁决应解析");
        assert!(verdict.accepted);
        assert_eq!(verdict.confidence_bp, 8100);
        assert_eq!(verdict.chosen_ids, vec!["manager", "coder"]);
        assert_eq!(verdict.tokens_used, 123);
    }

    #[test]
    fn verdict_parser_rejects_unknown_role_or_missing_manager() {
        let unknown = r#"{"accepted":true,"confidenceBp":9000,"chosenIds":["manager","ghost"]}"#;
        assert!(parse_verdict(unknown, &valid_ids(), 1).is_err());
        let no_manager =
            r#"{"accepted":true,"confidenceBp":9000,"chosenIds":["coder","researcher"]}"#;
        assert!(parse_verdict(no_manager, &valid_ids(), 1).is_err());
        let bad_confidence = r#"{"accepted":false,"confidenceBp":10001,"chosenIds":[]}"#;
        assert!(parse_verdict(bad_confidence, &valid_ids(), 1).is_err());
    }

    #[test]
    fn low_confidence_preset_verdict_is_consumed_once_and_creates_group() {
        let mut verifier = PresetVerifier {
            verdict: Some(Ok(LlmVerdict {
                accepted: true,
                confidence_bp: 9_000,
                chosen_ids: vec!["manager".to_string(), "coder".to_string()],
                tokens_used: 200,
                reason: "需要编码与调度".to_string(),
            })),
        };
        let res = create_inner(&json!({ "goal": "zzz" }), Some(&mut verifier))
            .expect("LLM 裁决达标后应建群");
        assert_eq!(res["degraded"], json!(false));
        assert_eq!(res["match"]["level"], json!("llmVerified"));
        assert_eq!(res["match"]["llmCalls"], json!(1));
        assert_eq!(res["match"]["llmTokens"], json!(200));
        assert!(verifier.verdict.is_none());
    }

    #[tokio::test]
    async fn async_create_without_configured_model_keeps_offline_degradation() {
        let mut config = crate::persistence::config::Config::default();
        config.model.api_key.clear();
        config.model.base_url = "https://api.deepseek.com".to_string();
        let res = create_with_llm(&json!({ "goal": "zzz" }), &config)
            .await
            .expect("未配置模型也应完成确定性降级");
        assert_eq!(res["degraded"], json!(true));
        assert_eq!(res["match"]["llmCalls"], json!(0));
        assert_eq!(res["match"]["reasonCode"], json!("low_confidence"));
    }

    #[tokio::test]
    async fn async_create_high_confidence_never_calls_model_even_with_key() {
        let mut config = crate::persistence::config::Config::default();
        // 故意给一个不可达地址：若高置信度路径发网络请求，本测试会失败或超时。
        config.model.api_key = "unit-test-not-a-credential".to_string();
        config.model.base_url = "http://127.0.0.1:9".to_string();
        let res = create_with_llm(&json!({ "goal": "修复登录页的编码 bug" }), &config)
            .await
            .expect("高置信度应直接建群");
        assert_eq!(res["degraded"], json!(false));
        assert!(res["groupId"].as_str().is_some());
        assert_eq!(res["match"]["llmCalls"], json!(0));
    }
}
