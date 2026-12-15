//! 任务简报 RPC 适配器（任务 #19）——网关面 ⇄ [`crate::brief`] 域面的薄接线。
//!
//! 本文件只做三件事：参数解析、错误映射、事件发布。**业务语义全部在
//! `crate::brief`**（存储/状态机/模板/蒸馏），避免网关里长出第二份简报逻辑。
//!
//! 方法清单（与 `protocol::SUPPORTED_METHODS`、`methods::dispatch` 异步臂一一对应，
//! 且全部列入 `ASYNC_ONLY_METHODS` —— 单一实现，同步路径诚实回 `ASYNC_ONLY`）：
//! - `brief.distill`   原话 → LLM 蒸馏 → draft 简报（失败 = `brief_llm_unavailable`，不落半成品）
//! - `brief.get`       按 briefId 取全量（含 state）
//! - `brief.update`    用户编辑正文（乐观锁 revision；冲突 = `brief_revision_conflict`）
//! - `brief.confirmRun` 确认并喂给既有自主计划链（`plan::runner::run_autonomous`）
//! - `briefProfile.list / save / remove` 模板 profile（内置不可删 = `brief_profile_builtin`）

use std::time::Duration;

use serde_json::{json, Value};

use crate::brief::{
    self, BriefBody, BriefError, BriefState, CODE_LOCKED, CODE_NOT_FOUND, CODE_RUN_FAILED,
    CODE_RUN_STARTING, CONFIRM_RUN_WAIT_SECS,
};
use crate::events::EventType;
use crate::gateway::methods::GatewayContext;
use crate::gateway::protocol::RpcError;

/// 域错误 → RPC 错误（错误码逐字透传，正是契约要求的稳定码）。
/// `brief_llm_unavailable` 显式标注不可重试：重放蒸馏等于二次扣费打模型，
/// 是否再试由用户点「重新蒸馏」决定（guard_retryable 也会剥非只读方法的
/// retryable 标记，这里是双保险）。
fn to_rpc(e: BriefError) -> RpcError {
    let err = RpcError::new(e.code, e.message);
    if e.code == brief::CODE_LLM_UNAVAILABLE {
        return err.with_retryable(false, None);
    }
    err
}

fn req_str<'a>(params: &'a Value, key: &str) -> Result<&'a str, RpcError> {
    params
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| RpcError::new("INVALID_REQUEST", format!("{key} 不可为空")))
}

/// 会话键（与 `methods::session_key_param` 同口径：兼容 camelCase/snake_case，
/// 空值响亮拒绝 —— 静默空键会往 briefs 目录写出垃圾文件）。
fn session_key_param(params: &Value) -> Result<String, RpcError> {
    params
        .get("sessionKey")
        .or_else(|| params.get("session_key"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| RpcError::new("INVALID_REQUEST", "sessionKey 不可为空"))
}

/// `brief.distill`：用户原话逐字入参，LLM 只产结构化正文。
pub async fn distill(ctx: &GatewayContext, params: &Value) -> Result<Value, RpcError> {
    let session = session_key_param(params)?;
    let message = req_str(params, "message")?;
    let profile_id = params
        .get("profileId")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let context_depth = params
        .get("contextDepth")
        .and_then(Value::as_u64)
        .map(|v| v as usize);
    let brief = brief::distill(&ctx.config, &session, message, profile_id, context_depth)
        .await
        .map_err(to_rpc)?;
    brief::publish_brief_updated(&ctx.bus, &brief);
    Ok(json!({
        "ok": true,
        "briefId": brief.id,
        "revision": brief.revision,
        "profileId": brief.profile_id,
        "verbatim": brief.verbatim,
        "state": brief.state.as_str(),
        "brief": brief.brief,
    }))
}

/// `brief.get`：铺平整个 Brief（含 state/runId/taskId/runError）+ ok。
pub fn get(params: &Value) -> Result<Value, RpcError> {
    let brief_id = req_str(params, "briefId")?;
    let brief = brief::get_brief(brief_id)
        .ok_or_else(|| RpcError::new(CODE_NOT_FOUND, format!("简报不存在：{brief_id}")))?;
    let mut v = brief.to_value();
    if let Some(obj) = v.as_object_mut() {
        obj.insert("ok".to_string(), json!(true));
    }
    Ok(v)
}

/// `brief.update`：用户编辑正文。乐观锁：客户端带 `revision`（顶层或 brief 内）
/// 且与当前不一致 → `brief_revision_conflict`；没带则按「最后写入」推进。
/// draft|edited 才允许改；confirmed 起正文冻结（执行链已吃进目标文本）。
pub async fn update(ctx: &GatewayContext, params: &Value) -> Result<Value, RpcError> {
    let brief_id = req_str(params, "briefId")?.to_string();
    let body_val = params
        .get("brief")
        .filter(|v| v.is_object())
        .ok_or_else(|| RpcError::new("INVALID_REQUEST", "brief 需为正文对象"))?;
    let expected = body_val
        .get("revision")
        .and_then(Value::as_u64)
        .or_else(|| params.get("revision").and_then(Value::as_u64));
    let mut body: BriefBody = serde_json::from_value(body_val.clone()).map_err(|e| {
        RpcError::new(
            brief::CODE_BODY_INVALID,
            format!("brief 正文结构不合法：{e}"),
        )
    })?;
    body.normalize();
    if body.goal.trim().is_empty() {
        return Err(RpcError::new(
            brief::CODE_BODY_INVALID,
            "brief.goal 不可为空（简报没有目标就不是简报）",
        ));
    }
    let (updated, ()) = brief::mutate_brief(&brief_id, |b| {
        if !b.state.is_editable() {
            return Err(BriefError::new(
                CODE_LOCKED,
                format!("状态 `{}` 下正文已冻结，不可编辑", b.state.as_str()),
            ));
        }
        if let Some(exp) = expected {
            if exp != b.revision {
                return Err(BriefError::new(
                    brief::CODE_REVISION_CONFLICT,
                    format!(
                        "版本冲突：客户端 revision={exp}，当前 revision={}",
                        b.revision
                    ),
                ));
            }
        }
        b.brief = body.clone();
        b.state = BriefState::Edited;
        b.revision += 1;
        Ok(())
    })
    .map_err(to_rpc)?;
    brief::publish_brief_updated(&ctx.bus, &updated);
    Ok(json!({ "ok": true, "revision": updated.revision }))
}

/// `brief.confirmRun`：确认简报并喂给既有自主计划链。
///
/// 设计要点（契约红线）：
/// - **不新造审批门**：用户点「确认」本身就是闸门。传入计划链的配置强制
///   `plan.require_approval = false`（简报确认即批准，同一条链上再抬 plan.run
///   审批就是第二道门）与 `plan.auto_decompose = true`（简报必然是已确认要干的
///   项目任务，全局拆解开关不得让 confirmRun 静默哑火）。
/// - 执行走 `plan::runner::run_autonomous`，事件天然落既有
///   `session.event.plan_*` 总线；简报侧只追加 `brief_updated` 状态跃迁帧。
/// - runId 在首个 PlanRun 帧出现后回传（窗口 `CONFIRM_RUN_WAIT_SECS`）。计划链
///   若迟迟没给出运行号，响应如实回 `runId:null, starting:true`（state 仍是
///   confirmed，后台监督任务补写 executing/done），**不谎报已在跑**。
/// - 幂等：executing|done 再调用直接回原 runId/taskId，绝不二次开跑；
///   confirmed+run_pending（上一次还在启动）回 `brief_run_starting`。
pub async fn confirm_run(ctx: &GatewayContext, params: &Value) -> Result<Value, RpcError> {
    let brief_id = req_str(params, "briefId")?.to_string();
    let current = brief::get_brief(&brief_id)
        .ok_or_else(|| RpcError::new(CODE_NOT_FOUND, format!("简报不存在：{brief_id}")))?;
    if matches!(current.state, BriefState::Executing | BriefState::Done) {
        return Ok(json!({
            "ok": true,
            "runId": current.run_id,
            "sessionKey": current.session_key,
            "taskId": current.task_id,
            "state": current.state.as_str(),
        }));
    }
    if current.state == BriefState::Confirmed && current.run_pending {
        return Err(RpcError::new(
            CODE_RUN_STARTING,
            "上一次确认仍在启动中（计划链未给出运行号），请稍后用 brief.get 查询",
        ));
    }
    // 阻断问题没有 answer/resolved 线协议：只要正文仍保留 blocking:true，
    // 就不能把用户的「确认」当成已经回答。必须在状态跃迁、task_id 生成和
    // 后台计划链启动之前拒绝，避免确认动作本身制造一次未授权执行。
    let blocking: Vec<&str> = current
        .brief
        .open_questions
        .iter()
        .filter(|question| question.blocking)
        .map(|question| question.text.as_str())
        .filter(|text| !text.trim().is_empty())
        .collect();
    if !blocking.is_empty() {
        return Err(RpcError::new(
            brief::CODE_BLOCKING_QUESTIONS,
            format!("仍有 {} 个阻断问题未解决，不能确认执行", blocking.len()),
        )
        .with_details(json!({
            "openQuestions": blocking,
            "requires": "resolve_or_remove_blocking_questions",
        })));
    }

    // 状态跃迁 draft|edited|confirmed(失败重试) → confirmed，并渲染执行目标。
    let (brief, goal) = brief::mutate_brief(&brief_id, |b| {
        if !matches!(
            b.state,
            BriefState::Draft | BriefState::Edited | BriefState::Confirmed
        ) {
            return Err(BriefError::new(
                CODE_LOCKED,
                format!("状态 `{}` 不可确认执行", b.state.as_str()),
            ));
        }
        b.state = BriefState::Confirmed;
        b.revision += 1;
        b.run_pending = true;
        b.run_error = None;
        if b.task_id.is_none() {
            b.task_id = Some(uuid::Uuid::new_v4().to_string());
        }
        Ok(brief::render_run_goal(b))
    })
    .map_err(to_rpc)?;
    let task_id = brief
        .task_id
        .clone()
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    brief::publish_brief_updated(&ctx.bus, &brief);

    let mut config = ctx.config.clone();
    config.plan.auto_decompose = true;
    config.plan.require_approval = false;
    let bus = ctx.bus.clone();
    let session = brief.session_key.clone();
    let bid = brief.id.clone();
    // 先订阅再开跑：run_autonomous 的 PlanRevision/PlanRun 可能紧随其后。
    let mut env_rx = bus.subscribe(&format!("{session}.*"));
    let (rid_tx, mut rid_rx) = tokio::sync::oneshot::channel::<Result<String, String>>();
    // oneshot::Sender::send 消耗自身，循环里用 Option take 保命。
    let mut rid_tx = Some(rid_tx);
    tokio::spawn(async move {
        let runner = crate::plan::runner::run_autonomous(
            config,
            goal,
            session.clone(),
            bus.clone(),
            String::new(),
            None,
            crate::mode::runtime_mode(),
        );
        let mut runner = std::pin::pin!(runner);
        let mut sent = false;
        let mut expected_rev: Option<String> = None;
        loop {
            tokio::select! {
                biased;
                maybe = env_rx.recv() => {
                    match maybe {
                        Some(env) => match env.r#type {
                            EventType::PlanRevision if expected_rev.is_none() => {
                                expected_rev = env.payload["plan_revision"]["revisionId"]
                                    .as_str()
                                    .map(str::to_string);
                            }
                            EventType::PlanRun => {
                                let run = &env.payload["plan_run"];
                                if let Some(rid) =
                                    run["runId"].as_str().filter(|s| !s.is_empty())
                                {
                                    let is_ours = expected_rev
                                        .as_ref()
                                        .map(|e| run["planRevisionId"].as_str() == Some(e.as_str()))
                                        .unwrap_or(true);
                                    if is_ours && !sent {
                                        sent = true;
                                        // 先落盘 + 发事件，再回传 runId：RPC 应答时
                                        // brief.get 必须已能看到 executing。
                                        if let Ok((b, ())) = brief::mutate_brief(&bid, |b| {
                                            if b.state == BriefState::Confirmed {
                                                b.state = BriefState::Executing;
                                                b.revision += 1;
                                            }
                                            b.run_id = Some(rid.to_string());
                                            Ok(())
                                        }) {
                                            brief::publish_brief_updated(&bus, &b);
                                        }
                                        if let Some(tx) = rid_tx.take() {
                                            // 发送失败 = 接收端已离开（RPC 超时按 starting
                                            // 应答或调用方取消）：预期竞态，debug 留痕，
                                            // 执行链仍由本监督任务继续照看。
                                            if tx.send(Ok(rid.to_string())).is_err() {
                                                tracing::debug!(
                                                    brief = %bid,
                                                    "brief.confirmRun runId 回传时接收端已离开"
                                                );
                                            }
                                        }
                                    }
                                }
                            }
                            _ => {}
                        },
                        // 总线端先于 runner 结束关闭（网关拆除）：退出监听，让 runner 自终。
                        None => break,
                    }
                }
                outcome = &mut runner => {
                    match outcome {
                        Ok(_orchestration) => {
                            if let Ok((b, ())) = brief::mutate_brief(&bid, |b| {
                                b.state = BriefState::Done;
                                b.revision += 1;
                                b.run_pending = false;
                                b.run_error = None;
                                Ok(())
                            }) {
                                brief::publish_brief_updated(&bus, &b);
                            }
                            if !sent {
                                if let Some(tx) = rid_tx.take() {
                                    if tx
                                        .send(Err("计划链在给出 runId 前已正常收尾".to_string()))
                                        .is_err()
                                    {
                                        tracing::debug!(
                                            brief = %bid,
                                            "brief.confirmRun 收尾回执发送时接收端已离开（状态已落 done）"
                                        );
                                    }
                                }
                            }
                        }
                        Err(e) => {
                            let msg = e.to_string();
                            // 契约状态枚举里没有 failed：诚实回落 confirmed（可重确认），
                            // 失败原因留在 runError 字段，绝不吞。
                            if let Ok((b, ())) = brief::mutate_brief(&bid, |b| {
                                b.state = BriefState::Confirmed;
                                b.revision += 1;
                                b.run_pending = false;
                                b.run_error = Some(msg.clone());
                                Ok(())
                            }) {
                                brief::publish_brief_updated(&bus, &b);
                            }
                            if !sent {
                                if let Some(tx) = rid_tx.take() {
                                    if tx.send(Err(msg)).is_err() {
                                        tracing::debug!(
                                            brief = %bid,
                                            "brief.confirmRun 失败原因回传时接收端已离开（原因已落 runError）"
                                        );
                                    }
                                }
                            }
                        }
                    }
                    break;
                }
            }
        }
    });

    match tokio::time::timeout(Duration::from_secs(CONFIRM_RUN_WAIT_SECS), &mut rid_rx).await {
        Err(_elapsed) => Ok(json!({
            "ok": true,
            "runId": Value::Null,
            "sessionKey": brief.session_key,
            "taskId": task_id,
            "state": BriefState::Confirmed.as_str(),
            "starting": true,
        })),
        Ok(Err(_recv_dropped)) => Err(RpcError::new(
            CODE_RUN_FAILED,
            "计划链监督任务在启动前结束（简报状态未推进，可重新确认）",
        )),
        Ok(Ok(Err(msg))) => Err(RpcError::new(CODE_RUN_FAILED, msg)),
        Ok(Ok(Ok(run_id))) => Ok(json!({
            "ok": true,
            "runId": run_id,
            "sessionKey": brief.session_key,
            "taskId": task_id,
            "state": BriefState::Executing.as_str(),
        })),
    }
}

// ───────────────────────────────────────────────────────────────────────────
// briefProfile.*（模板面：列 / 存 / 删；内置不可删，用户目录同名覆盖）
// ───────────────────────────────────────────────────────────────────────────

pub fn profile_list() -> Result<Value, RpcError> {
    Ok(json!({ "ok": true, "profiles": brief::list_profiles() }))
}

pub fn profile_save(params: &Value) -> Result<Value, RpcError> {
    let profile = params
        .get("profile")
        .filter(|v| v.is_object())
        .ok_or_else(|| RpcError::new("INVALID_REQUEST", "profile 需为对象"))?;
    let saved = brief::save_profile(profile).map_err(to_rpc)?;
    Ok(json!({ "ok": true, "id": saved.id }))
}

pub fn profile_remove(params: &Value) -> Result<Value, RpcError> {
    let id = req_str(params, "id")?;
    brief::remove_profile(id).map_err(to_rpc)?;
    Ok(json!({ "ok": true }))
}

// ───────────────────────────────────────────────────────────────────────────
// 测试
// ───────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{Envelope, EventBus};
    use std::time::Instant;

    fn ctx_with(
        bus: std::sync::Arc<EventBus>,
        config: crate::persistence::config::Config,
    ) -> GatewayContext {
        GatewayContext {
            config,
            token: "test-token".to_string(),
            started_at: Instant::now(),
            bus,
        }
    }

    fn sample_draft(session: &str) -> brief::Brief {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        brief::Brief {
            id: uuid::Uuid::new_v4().to_string(),
            session_key: session.to_string(),
            profile_id: brief::DEFAULT_PROFILE_ID.to_string(),
            verbatim: "帮我把那个销售表弄一下出个汇报".to_string(),
            brief: brief::BriefBody {
                goal: "把销售表格清洗后生成季度汇报文档".to_string(),
                background: "数据在 sales.xlsx".to_string(),
                resources: vec![brief::BriefResource {
                    label: "源表".to_string(),
                    reference: "sales.xlsx".to_string(),
                }],
                constraints: vec![brief::BriefConstraint {
                    text: "不得修改原始文件".to_string(),
                    kind: "redline".to_string(),
                }],
                steps: vec![brief::BriefStep {
                    title: "清洗并出报告".to_string(),
                    detail: "去重后统计".to_string(),
                    parallelizable: false,
                }],
                acceptance: vec![brief::BriefAcceptance {
                    text: "汇报含同比环比两图".to_string(),
                }],
                deliverable_format: "PDF 报告".to_string(),
                open_questions: vec![],
            },
            state: BriefState::Draft,
            revision: 1,
            run_id: None,
            task_id: None,
            run_error: None,
            run_pending: false,
            created_at: ts,
            updated_at: ts,
        }
    }

    struct Sandbox {
        // 串行闸与 env guard 同生命周期：EnvVarGuard 是进程级环境变量，
        // 松开锁让别的测试换目录会互踩（test_serialization 模块头同口径）。
        _lock: tokio::sync::MutexGuard<'static, ()>,
        _guards: Vec<crate::tests::test_serialization::EnvVarGuard>,
    }

    impl Sandbox {
        async fn new(tag: &str) -> Self {
            let lock = crate::tests::test_serialization::lock().await;
            let mut guards = Vec::new();
            for (key, suffix) in [
                ("MARGUERITE_CONFIG_DIR", "cfg"),
                ("MARGUERITE_DATA_DIR", "data"),
                ("MARGUERITE_LONG_RUNNING_DB", "db"),
            ] {
                let path =
                    crate::tests::test_serialization::unique_temp_path(&format!("{tag}-{suffix}"));
                std::fs::create_dir_all(&path).unwrap();
                guards.push(crate::tests::test_serialization::EnvVarGuard::set(
                    key,
                    path.display().to_string(),
                ));
            }
            Self {
                _lock: lock,
                _guards: guards,
            }
        }
    }

    async fn mock_llm_url(content: &str) -> String {
        use tokio::io::AsyncWriteExt;
        use tokio::net::TcpListener;
        let body = json!({
            "choices": [{"message": {"content": content}, "finish_reason": "stop"}],
            "usage": {"prompt_tokens": 5, "completion_tokens": 5, "total_tokens": 10},
        })
        .to_string();
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let body = std::sync::Arc::new(body);
        tokio::spawn(async move {
            loop {
                if let Ok((mut socket, _)) = listener.accept().await {
                    let _ = crate::tests::mock_http::read_request_full(&mut socket).await;
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    let _ = socket.write_all(resp.as_bytes()).await;
                    let _ = socket.flush().await;
                }
            }
        });
        format!("http://{addr}")
    }

    fn config_for(url: &str) -> crate::persistence::config::Config {
        let mut config = crate::persistence::config::Config::default();
        config.model.api_key = "test-key".to_string();
        config.model.base_url = url.to_string();
        config
    }

    #[tokio::test]
    async fn distill_rpc_shape_and_llm_failure_code() {
        let _sandbox = Sandbox::new("rpc-distill").await;
        let bus = std::sync::Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");
        let url = mock_llm_url(
            r#"{"goal":"清洗销售表并产出季度汇报","resources":[{"label":"源表","ref":"sales.xlsx"}],"constraints":[{"text":"不得改原文件","kind":"redline"}],"steps":[{"title":"清洗","detail":"","parallelizable":false}],"acceptance":[{"text":"含两图"}],"deliverableFormat":"PDF","openQuestions":[{"text":"口径?","blocking":true}]}"#,
        )
        .await;
        let ctx = ctx_with(bus.clone(), config_for(&url));
        let resp = distill(
            &ctx,
            &json!({"sessionKey": "ws.brief.rpc1", "message": " 把销售表弄个汇报 "}),
        )
        .await
        .expect("mock 下应蒸馏成功");
        assert_eq!(resp["ok"], json!(true));
        let brief_id = resp["briefId"].as_str().unwrap().to_string();
        assert_eq!(resp["revision"], json!(1));
        assert_eq!(resp["profileId"], json!(brief::DEFAULT_PROFILE_ID));
        // 原话只去首尾空白（trim 边界），中间逐字。
        assert_eq!(resp["verbatim"], json!("把销售表弄个汇报"));
        assert_eq!(resp["brief"]["goal"], json!("清洗销售表并产出季度汇报"));
        assert_eq!(resp["brief"]["resources"][0]["ref"], json!("sales.xlsx"));
        assert_eq!(resp["brief"]["openQuestions"][0]["blocking"], json!(true));
        // 事件帧：draft 落盘即发 brief_updated。
        let env = rx.try_recv().expect("distill 应发布 brief_updated");
        assert_eq!(env.r#type, EventType::BriefUpdated);
        assert_eq!(env.payload["briefId"], json!(brief_id));
        assert_eq!(env.payload["state"], json!("draft"));

        // LLM 不可达 → 契约码逐字为 brief_llm_unavailable，且无半成品。
        let mut dead = config_for("http://127.0.0.1:9");
        dead.model.timeout_secs = 1;
        let ctx_dead = ctx_with(bus.clone(), dead);
        let err = distill(
            &ctx_dead,
            &json!({"sessionKey": "ws.brief.rpc2", "message": "做个系统"}),
        )
        .await
        .expect_err("不可达必须诚实失败");
        assert_eq!(err.code, brief::CODE_LLM_UNAVAILABLE);
        assert_eq!(err.retryable, Some(false), "蒸馏失败不应引导自动重放");
        assert!(brief::list_briefs("ws.brief.rpc2").is_empty());
    }

    #[tokio::test]
    async fn update_rpc_revision_conflict_and_lock() {
        let _sandbox = Sandbox::new("rpc-update").await;
        let bus = std::sync::Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");
        let ctx = ctx_with(bus.clone(), crate::persistence::config::Config::default());
        let draft = sample_draft("ws.brief.upd");
        let bid = draft.id.clone();
        brief::save_brief(&draft).unwrap();

        // 正常编辑：revision 1 → 2，事件 state=edited。
        let mut body = serde_json::to_value(&draft.brief).unwrap();
        body["goal"] = json!("改过的目标");
        let resp = update(&ctx, &json!({"briefId": bid, "brief": body, "revision": 1}))
            .await
            .unwrap();
        assert_eq!(resp, json!({"ok": true, "revision": 2}));
        let env = rx.try_recv().unwrap();
        assert_eq!(env.payload["state"], json!("edited"));
        assert_eq!(env.payload["revision"], json!(2));

        // 陈旧 revision（1）→ brief_revision_conflict，且不落盘。
        let err = update(&ctx, &json!({"briefId": bid, "brief": body, "revision": 1}))
            .await
            .expect_err("冲突必须报错");
        assert_eq!(err.code, brief::CODE_REVISION_CONFLICT);
        assert_eq!(brief::get_brief(&bid).unwrap().revision, 2);

        // 空 goal 正文 → brief_body_invalid。
        let empty = json!({"goal": "  "});
        let err = update(&ctx, &json!({"briefId": bid, "brief": empty}))
            .await
            .expect_err("空目标必须拒绝");
        assert_eq!(err.code, brief::CODE_BODY_INVALID);

        // get 找不到要诚实。
        let err = get(&json!({"briefId": "ghost"})).expect_err("未知 id 必须 404 语义");
        assert_eq!(err.code, brief::CODE_NOT_FOUND);
    }

    #[tokio::test]
    async fn confirm_run_rejects_unresolved_blocking_questions_before_state_mutation() {
        let _sandbox = Sandbox::new("rpc-confirm-blocking").await;
        let bus = std::sync::Arc::new(EventBus::default());
        let ctx = ctx_with(bus, crate::persistence::config::Config::default());
        let mut draft = sample_draft("ws.brief.confirm-blocking");
        let bid = draft.id.clone();
        draft.brief.open_questions.push(brief::BriefOpenQuestion {
            text: "是否允许覆盖原文件？".to_string(),
            blocking: true,
        });
        brief::save_brief(&draft).unwrap();

        let err = confirm_run(&ctx, &json!({"briefId": bid}))
            .await
            .expect_err("仍有阻断问题时不得启动计划链");
        assert_eq!(err.code, brief::CODE_BLOCKING_QUESTIONS);
        let stored = brief::get_brief(&bid).unwrap();
        assert_eq!(stored.state, BriefState::Draft);
        assert!(!stored.run_pending);
        assert!(stored.run_id.is_none());
        assert!(stored.task_id.is_none());
    }

    /// 关键回归（任务 #19 的核心断言）：确认后的简报**真的**进入既有计划链。
    /// 判据不是响应字符串，而是总线上出现了带 runId 的 PlanRun 帧、简报转为
    /// executing，且重复确认幂等（不二次开跑）。
    #[tokio::test]
    async fn confirm_run_feeds_plan_chain_and_is_idempotent() {
        let _sandbox = Sandbox::new("rpc-confirm").await;
        let bus = std::sync::Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");
        // 步骤执行会打模型：把 base_url 指到本地 mock，全程不出网。
        let url = mock_llm_url(r#"{"error":"offline-stop"}"#).await;
        let ctx = ctx_with(bus.clone(), config_for(&url));
        let draft = sample_draft("ws.brief.confirm");
        let bid = draft.id.clone();
        brief::save_brief(&draft).unwrap();

        let resp = confirm_run(&ctx, &json!({"briefId": bid}))
            .await
            .expect("确认应受理");
        assert_eq!(resp["ok"], json!(true));
        assert!(
            !resp["runId"].is_null(),
            "计划链应在窗口内给出 runId（拿到 PlanRun 帧）: {resp}"
        );
        let run_id = resp["runId"].as_str().unwrap().to_string();
        let task_id = resp["taskId"].as_str().unwrap().to_string();
        assert!(!task_id.is_empty());

        // 简报落盘进入 executing，且 runId 已写回。
        let stored = brief::get_brief(&bid).unwrap();
        assert_eq!(stored.state, BriefState::Executing);
        assert_eq!(stored.run_id.as_deref(), Some(run_id.as_str()));
        assert_eq!(stored.task_id.as_deref(), Some(task_id.as_str()));

        // 既有计划链事件族真的在总线上（不是新造的执行机制）。
        let mut saw_revision = false;
        let mut saw_run = false;
        let mut saw_brief_executing = false;
        for _ in 0..64 {
            match rx.try_recv() {
                Ok(env) => match env.r#type {
                    EventType::PlanRevision => saw_revision = true,
                    EventType::PlanRun
                        if env.payload["plan_run"]["runId"].as_str() == Some(run_id.as_str()) =>
                    {
                        saw_run = true;
                    }
                    EventType::BriefUpdated if env.payload["state"] == json!("executing") => {
                        saw_brief_executing = true;
                    }
                    _ => {}
                },
                Err(_) => break,
            }
        }
        assert!(saw_revision, "计划修订帧必须来自既有 plans_create 链");
        assert!(saw_run, "计划运行帧（含 runId）必须来自既有 plans_run 链");
        assert!(
            saw_brief_executing,
            "确认 → executing 的 brief_updated 帧必须发出"
        );

        // 幂等：executing 下重复确认回同一 runId，不产生第二个任务。
        let again = confirm_run(&ctx, &json!({"briefId": bid})).await.unwrap();
        assert_eq!(again["runId"], json!(run_id));
        assert_eq!(again["taskId"], json!(task_id));

        // executing 后正文冻结。
        let body = serde_json::to_value(&stored.brief).unwrap();
        let err = update(&ctx, &json!({"briefId": bid, "brief": body}))
            .await
            .expect_err("executing 不可再编辑");
        assert_eq!(err.code, CODE_LOCKED);
    }

    #[tokio::test]
    async fn profile_rpc_builtin_and_override() {
        let _sandbox = Sandbox::new("rpc-profile").await;
        let listed = profile_list().unwrap();
        assert_eq!(listed["ok"], json!(true));
        assert_eq!(
            listed["profiles"][0]["id"],
            json!(brief::DEFAULT_PROFILE_ID),
            "内置模板应排在首位"
        );
        assert_eq!(listed["profiles"][0]["builtin"], json!(true));

        // 保存自定义 + 删除。
        let save = profile_save(&json!({
            "profile": {"id":"rpc-custom","name":"R","sections":[{"id":"role","content":"简报角色 {{cwd}}"}]}
        }))
        .unwrap();
        assert_eq!(save, json!({"ok": true, "id": "rpc-custom"}));
        let listed = profile_list().unwrap();
        assert!(listed["profiles"]
            .as_array()
            .unwrap()
            .iter()
            .any(|p| p["id"] == json!("rpc-custom")));

        // 内置拒绝删除（契约逐字码）。
        let err = profile_remove(&json!({"id": brief::DEFAULT_PROFILE_ID})).unwrap_err();
        assert_eq!(err.code, brief::CODE_PROFILE_BUILTIN);
        assert_eq!(
            profile_remove(&json!({"id": "rpc-custom"})).unwrap()["ok"],
            json!(true)
        );
        let err = profile_remove(&json!({"id": "rpc-custom"})).unwrap_err();
        assert_eq!(err.code, brief::CODE_PROFILE_NOT_FOUND);
    }

    #[test]
    fn envelope_import_is_used_for_future_events_and_frame_default() {
        // 守卫性小测：BriefUpdated 的线名走 envelope_to_frame 默认映射
        // （session.event.brief_updated），并且 Envelope 可直接构造。
        let env = Envelope::new(
            EventType::BriefUpdated,
            json!({"briefId":"b1","revision":2,"state":"edited"}),
            "ws.brief.frame",
        );
        let frame = crate::gateway::events::envelope_to_frame(&env, 1);
        assert_eq!(frame["event"], json!("session.event.brief_updated"));
        assert_eq!(frame["payload"]["state"], json!("edited"));
    }
}
