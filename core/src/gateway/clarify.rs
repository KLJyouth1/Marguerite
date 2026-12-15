//! 澄清问卷 RPC 面：`chat.clarify`（开启/快照一批提问）与 `chat.clarify_submit`（回填答案）。
//!
//! # 为什么必须由 **Rust** 网关提供
//!
//! 控制台的澄清卡片完全由事件流驱动：前端（`webui/src/composables/chat/useChatApprovals.ts`
//! 的 `handleToolResult`）只认 `session.event.tool_result` 里 `kind:"user_input",
//! paused:true` 的载荷，答案经 `chat.clarify_submit` 回传。此前这两个方法都在
//! `PY_ENGINE_PREFIXES`（`methods.rs` 的 `"chat.clarify"` 前缀）里 —— 纯 Rust 模式
//! （侧车离线/失败）下 `chat.clarify_submit` 只能拿到 NOT_IMPLEMENTED：卡片或许推得出
//! （历史遗留载荷），答案却永远提交不回去，**整条澄清链在纯 Rust 模式下是断的**。
//! 而 `mode/ask.rs` 的 `QuestionQueue`（ask_user 二开的提问模型，fail-closed 语义）
//! 一直没有消费者 —— 本模块就是它的第一任消费者：Rust 侧真实开卡、真实回填、真实推进分支。
//!
//! # 契约（与 pyengine `rpc_chat.py::chat_clarify_submit` / 前端解析器对齐）
//!
//! - 挂起载荷（tool_result 事件 payload）：
//!   `{ session_key, key, result: { kind:"user_input", paused:true, request_id, run_id,
//!   step, clarify_schema:{ intro, fields:[{name, prompt, type:"choice"|"string", required,
//!   options:[{label,description}], choices:[label…], allow_other?, header?}] } } }`
//!   —— 刻意**不**携带 `presentation:"plan_questionnaire_v1"`：那是计划问卷的逐题向导
//!   模式，会把计划专属 dock 行为拖进团队开工场景。同批字段整卡渲染。
//! - 终态载荷：`{ kind:"user_input", paused:false, status:"answered", request_id }`
//!   （前端据此折叠卡片）。
//! - `chat.clarify_submit` 请求：`{ sessionKey, fields:{name:value}, request_id?, run_id? }`。
//! - 每次阶段推进都会**换新 request_id**（前端 ClarifyCard 仅在 requestId 变化时重置表单，
//!   复用旧 id 会让第二阶段字段无法渲染）。
//!
//! # 两侧队列（双引擎）与诚实规则
//!
//! 侧车自己也会为交互工具挂起抬澄清（它的 request_id 不在本注册表里）。与
//! [`crate::gateway::approvals`] 同一口径：**先查本地注册表，未命中如实转发给侧车**
//! （3s 超时，与 `py_call_timeout` 一致），两侧都没有 → 明确报错，绝不假成功；
//! 自由文本或 `allow_other` 题目的选项外提交按自定义回答记录（`custom`）；
//! 非法选项、单选题的多余答案与未知字段名进 `ignored_fields` 如实上报，不静默吞掉。
//!
//! 会员/素材库探测字段维持三态诚实口径（[`crate::gateway::team::MembershipProbe`]）：
//! 自动探测需要 computer-use 感知层（VLMM 接地 + 多步 UIA）才能完成，本 RPC 链路
//! 不做屏幕抓取，题面按 `未探测` 呈现 —— 详见 `team::current_membership_probe`。

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};
// 与 `methods.rs::py_call_timeout` 同值（3s）：WS dispatch 不能被慢侧车拖住
use crate::timeouts::SIDECAR_FORWARD_TIMEOUT;

use serde_json::{json, Value};

use crate::events::{Envelope, EventBus, EventType};
use crate::gateway::methods::GatewayContext;
use crate::gateway::protocol::RpcError;
use crate::gateway::server;
use crate::gateway::team;
use crate::mode::ask::{Answer, Question, QuestionOption, QuestionQueue};
use uuid::Uuid;

/// 字段的表单元数据（队列逻辑不关心，但它决定卡片怎么渲染/怎么跳过）。
#[derive(Debug, Clone)]
struct FieldMeta {
    /// 是否必答。`false` = 可跳过（卡片显示 optional，提交时允许缺省）。
    required: bool,
    /// 默认值：卡片会预填；提交缺省时后端按默认值回填。
    default: Option<String>,
}

impl Default for FieldMeta {
    fn default() -> Self {
        Self {
            required: true,
            default: None,
        }
    }
}

/// 一个会话的进行中澄清队列（进程级注册表；每个会话至多一张卡）。
struct SessionClarify {
    run_id: String,
    /// 阶段号（1 起）。request_id = `<run_id>-s<stage>`，阶段推进必须换 id。
    stage: u32,
    queue: QuestionQueue,
    intro: String,
    /// tool_result 里 `step` 的前缀：团队开工 = `kickoff`（保持历史载荷不变），
    /// 任意问题集 = `clarify`。
    step_prefix: &'static str,
    /// 按问题 id 索引的表单元数据；缺省 = required + 无默认值（团队问卷口径）。
    meta: HashMap<String, FieldMeta>,
}

impl SessionClarify {
    fn request_id(&self) -> String {
        format!("{}-s{}", self.run_id, self.stage)
    }
}

fn registry() -> &'static Mutex<HashMap<String, SessionClarify>> {
    static REG: OnceLock<Mutex<HashMap<String, SessionClarify>>> = OnceLock::new();
    REG.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 取注册表锁：中毒时取内值继续 —— 澄清队列是纯内存状态，宁可带着未完成的
/// 队列继续服务，也不能让一次 panic 把整条 RPC 面变成永久 panic。
fn lock_registry() -> std::sync::MutexGuard<'static, HashMap<String, SessionClarify>> {
    registry()
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// 该会话是否仍有**未回答**的澄清问题。
///
/// 用途：回合看门狗据此区分「在等用户回答」与「真的卡死」。等人期间没有任何
/// 总线事件，如果只看 idle 时间，90 秒必杀——用户看到的就是「我只是在想怎么答，
/// 会话却被判卡死」。
pub fn session_has_pending(key: &str) -> bool {
    lock_registry()
        .get(key)
        .map(|entry| entry.queue.pending_count() > 0)
        .unwrap_or(false)
}

/// `chat.clarify` / `chat.clarify_submit` 的模块入口（由 `methods::dispatch` 在
/// 大 match 之后、侧车代理之前拦截分派 —— 见 methods.rs 注册点注释）。
pub(crate) async fn dispatch(
    ctx: &GatewayContext,
    method: &str,
    params: &Value,
) -> Result<Value, RpcError> {
    match method {
        "chat.clarify" => clarify_open(ctx, params).await,
        "chat.clarify_submit" => clarify_submit(ctx, params).await,
        other => Err(RpcError::not_implemented(other)),
    }
}

/// `chat.clarify`：开启（或快照）一个会话的澄清队列。
///
/// 入参优先级：
/// 1. **显式 `questions`**（阶段 A 新增）：承载任意问题集（多题、每题带选项/多选标记/
///    默认值/可跳过标记），装载进 [`QuestionQueue`] 并开第一阶段。会话已有未完成队列时
///    如实报 `CLARIFY_ALREADY_OPEN`，不静默覆盖（覆盖会让正在答题的卡片与用户已填内容作废）。
/// 2. 会话已有队列 → 快照当前阶段并原 request_id 重发挂起载荷（前端按 requestId 去重，幂等安全）；
/// 3. 参数带团队 id 且该团队有开工问卷 → 用 [`QuestionQueue`] 装载并开启第一阶段；
/// 4. 以上皆无 → 侧车在线时转发（保留侧车自身交互工具的澄清兼容面），
///    否则如实报 `CLARIFY_NO_QUESTIONNAIRE`（不伪造一张空问卷冒充成功）。
async fn clarify_open(ctx: &GatewayContext, params: &Value) -> Result<Value, RpcError> {
    let key = crate::gateway::methods::session_key_param(params)?;
    let team_id =
        crate::gateway::_helpers::param_str_keys(params, &["teamId", "team_id", "team"], "");
    // 显式问题集优先于 teamId：调用方已经明确给了 questions，就不再猜它想要哪份问卷。
    let explicit = parse_questions(params)?;
    let local = {
        let mut reg = lock_registry();
        // 用 contains_key 判存在，而不是 `if let Some(entry)=reg.get_mut(..) … else reg.insert(..)`
        // —— 后者的 get_mut 借用会覆盖整个 if/else 链，else 分支再碰 reg 直接 E0499。
        if let Some(parsed) = explicit {
            if reg.contains_key(&key) {
                let rid = reg
                    .get(&key)
                    .map(SessionClarify::request_id)
                    .unwrap_or_default();
                return Err(RpcError::new(
                    "CLARIFY_ALREADY_OPEN",
                    format!(
                        "会话 {key} 已有进行中的澄清队列（request_id={rid}）；显式 questions \
                         不会覆盖未完成队列，请先提交答案，或等它完成后再开新问题集"
                    ),
                ));
            }
            let intro = params
                .get("intro")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("请确认以下问题")
                .to_string();
            let mut queue = QuestionQueue::new();
            let enqueued = queue.ask_many(parsed.questions);
            if enqueued.is_empty() {
                return Err(RpcError::internal("questions 校验后没有任何问题入队"));
            }
            let mut entry = SessionClarify {
                run_id: format!("clr-{}", Uuid::new_v4()),
                stage: 1,
                queue,
                intro,
                step_prefix: "clarify",
                meta: parsed.meta,
            };
            let batch = entry.queue.ready_batch();
            let rid = entry.request_id();
            let summary = publish_stage_and_summary(ctx, &key, &entry, &rid, batch);
            reg.insert(key.clone(), entry);
            Some(summary)
        } else if reg.contains_key(&key) {
            let entry = reg.get_mut(&key).expect("contains_key 刚确认存在");
            let batch = entry.queue.ready_batch();
            let rid = entry.request_id();
            Some(publish_stage_and_summary(ctx, &key, entry, &rid, batch))
        } else if let Some((intro, questions)) = team::kickoff_questionnaire_for(team_id.trim()) {
            let mut queue = QuestionQueue::new();
            let enqueued = queue.ask_many(questions);
            if enqueued.is_empty() {
                return Err(RpcError::internal("开工问卷校验失败：没有任何问题入队"));
            }
            let mut entry = SessionClarify {
                run_id: format!("clr-{}", Uuid::new_v4()),
                stage: 1,
                queue,
                intro: intro.to_string(),
                step_prefix: "kickoff",
                meta: HashMap::new(),
            };
            let batch = entry.queue.ready_batch();
            let rid = entry.request_id();
            let summary = publish_stage_and_summary(ctx, &key, &entry, &rid, batch);
            reg.insert(key.clone(), entry);
            Some(summary)
        } else {
            None
        }
    }; // 锁在此释放 —— 转发路径的 await 不得持锁
    if let Some(res) = local {
        return res;
    }
    if let Some(res) = forward_to_sidecar("chat.clarify", params).await {
        return res;
    }
    Err(RpcError::new(
        "CLARIFY_NO_QUESTIONNAIRE",
        format!(
            "会话 {key} 没有进行中的澄清队列，参数也未命中任何团队的开工问卷\
             （侧车不在线，无法转发；不伪造空问卷冒充成功）"
        ),
    ))
}

/// 发布当前阶段的挂起载荷并返回 RPC 摘要（快照与首轮开启共用）。
fn publish_stage_and_summary(
    ctx: &GatewayContext,
    key: &str,
    entry: &SessionClarify,
    rid: &str,
    batch: Vec<Question>,
) -> Result<Value, RpcError> {
    emit_paused(
        ctx,
        key,
        &entry.run_id,
        rid,
        entry.stage,
        entry.step_prefix,
        &entry.intro,
        &batch,
        &entry.meta,
    );
    Ok(json!({
        "ok": true,
        "session_key": key,
        "run_id": entry.run_id,
        "request_id": rid,
        "stage": entry.stage,
        "intro": entry.intro,
        "fields": batch.iter().map(|q| q.id.clone()).collect::<Vec<_>>(),
        "pending_count": entry.queue.pending_count(),
    }))
}

/// `chat.clarify_submit`：回填一批答案，并推进分支/阶段。
///
/// 与 approvals 的 `forward_resolve` 同型：**本地注册表命中 → 真实记录 Answer；
/// 未命中（无队列 / request_id 不是当前阶段）→ 转发侧车；两侧皆无 → 明确错误**。
/// 错误消息必须说明「本次提交没有记录到任何地方」，否则就是一次假成功。
async fn clarify_submit(ctx: &GatewayContext, params: &Value) -> Result<Value, RpcError> {
    let key = crate::gateway::methods::session_key_param(params)?;
    let provided_rid = params
        .get("request_id")
        .or_else(|| params.get("requestId"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let local = {
        let mut reg = lock_registry();
        submit_locked(ctx, &mut reg, &key, params, provided_rid.as_deref())
    }; // 锁释放后才 await 转发
    if let Some(res) = local {
        return res;
    }
    if let Some(res) = forward_to_sidecar("chat.clarify_submit", params).await {
        return res;
    }
    Err(RpcError::new(
        "CLARIFY_REQUEST_NOT_FOUND",
        format!(
            "会话 {key} 在 Rust 侧没有匹配的澄清队列（request_id 缺失/过期，或该澄清由侧车挂起），\
             且侧车当前不可转发 —— 本次提交未被记录到任何地方"
        ),
    ))
}

/// 本地注册表内的提交处理。返回 `None` = 本地无主（无队列，或提交的 request_id
/// 与当前阶段不符）→ 调用方转侧车/报错；返回 `Some(Err(..))` = 本地命中但请求本身非法。
fn submit_locked(
    ctx: &GatewayContext,
    reg: &mut HashMap<String, SessionClarify>,
    key: &str,
    params: &Value,
    provided_rid: Option<&str>,
) -> Option<Result<Value, RpcError>> {
    let entry = reg.get_mut(key)?;
    let current_rid = entry.request_id();
    if let Some(rid) = provided_rid {
        if rid != current_rid {
            // 阶段已推进（或这是侧车侧的 request_id）：本地拒收旧 id，交由调用方转发
            return None;
        }
    }
    let Some(fields) = params.get("fields").and_then(Value::as_object) else {
        return Some(Err(RpcError::new(
            "INVALID_REQUEST",
            "fields 必须是 {name: value} 对象",
        )));
    };
    let mut recorded = Vec::new();
    let mut ignored: Vec<String> = Vec::new();
    for (name, value) in fields {
        // 只回填当前仍挂起的问题；未知 id / 已回答 / 空白值都进 ignored，不静默吞
        let pending = entry
            .queue
            .pending()
            .iter()
            .find(|q| q.id == *name)
            .cloned();
        match pending {
            Some(q) => match classify_answer(&q, value) {
                Some(ans) => {
                    let ok = entry.queue.answer(ans);
                    if ok {
                        recorded.push(json!({
                            "id": q.id,
                            "selected": value_cloned_selected(&q, value),
                            "custom": value_cloned_custom(&q, value),
                        }));
                    } else {
                        ignored.push(name.clone());
                    }
                }
                None => ignored.push(name.clone()),
            },
            None => ignored.push(name.clone()),
        }
    }
    // 可跳过 / 带默认值的题：用户没提交时在这里收口。
    // 不收口的话它们会永远挂在 pending 里，下一次 ready_batch 又把同一题抛回来
    // —— 卡片会陷入「跳过→再问同一题」的死循环。
    let mut defaulted: Vec<String> = Vec::new();
    let mut skipped: Vec<String> = Vec::new();
    let pending_now: Vec<Question> = entry.queue.pending().to_vec();
    for q in pending_now {
        let meta = entry.meta.get(&q.id).cloned().unwrap_or_default();
        if let Some(default_value) = meta.default {
            let value = json!(default_value);
            if let Some(ans) = classify_answer(&q, &value) {
                let selected = value_cloned_selected(&q, &value);
                let custom = value_cloned_custom(&q, &value);
                if entry.queue.answer(ans) {
                    recorded.push(json!({
                        "id": q.id,
                        "selected": selected,
                        "custom": custom,
                        "defaulted": true,
                    }));
                    defaulted.push(q.id.clone());
                }
                continue;
            }
        }
        if !meta.required {
            entry.queue.skip(&q.id);
            skipped.push(q.id.clone());
        }
    }
    if recorded.is_empty() && skipped.is_empty() {
        return Some(Err(RpcError::new(
            "CLARIFY_NO_VALID_ANSWER",
            format!("提交的字段里没有任何可回填的挂起问题（ignored_fields={ignored:?}）"),
        )));
    }
    let run_id = entry.run_id.clone();
    emit_answered(ctx, key, &run_id, &current_rid);
    // 推进：ready_batch 顺带丢弃不可达分支追问；剩余就绪题开启新阶段
    let next = entry.queue.ready_batch();
    let summary = json!({
        "ok": true,
        "session_key": key,
        "run_id": run_id,
        "answered_request_id": current_rid,
        "recorded": recorded,
        "ignored_fields": ignored,
        "defaulted": defaulted,
        "skipped": skipped,
        "completed": next.is_empty() && entry.queue.is_empty(),
        "pending_count": entry.queue.pending_count(),
    });
    if next.is_empty() {
        let completed = entry.queue.is_empty();
        if completed {
            reg.remove(key);
        }
        // 就绪批为空但仍有 pending（依赖死锁）→ 保留队列，如实报告 pending_count
        return Some(Ok(summary));
    }
    entry.stage += 1;
    let next_rid = entry.request_id();
    let next_fields: Vec<String> = next.iter().map(|q| q.id.clone()).collect();
    emit_paused(
        ctx,
        key,
        &run_id,
        &next_rid,
        entry.stage,
        entry.step_prefix,
        &entry.intro,
        &next,
        &entry.meta,
    );
    Some(Ok(json!({
        "ok": true,
        "session_key": key,
        "run_id": run_id,
        "answered_request_id": current_rid,
        "recorded": recorded,
        "ignored_fields": ignored,
        "defaulted": defaulted,
        "skipped": skipped,
        "completed": false,
        "next_request_id": next_rid,
        "next_fields": next_fields,
        "pending_count": entry.queue.pending_count(),
    })))
}

/// `chat.clarify` 显式问题集的解析结果。
struct ParsedQuestions {
    questions: Vec<Question>,
    meta: HashMap<String, FieldMeta>,
}

fn invalid_questions(message: impl Into<String>) -> RpcError {
    RpcError::new("INVALID_REQUEST", message.into())
}

fn str_field<'a>(obj: &'a serde_json::Map<String, Value>, keys: &[&str]) -> Option<&'a str> {
    for key in keys {
        if let Some(text) = obj.get(*key).and_then(Value::as_str) {
            let text = text.trim();
            if !text.is_empty() {
                return Some(text);
            }
        }
    }
    None
}

fn bool_field(obj: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<bool> {
    keys.iter()
        .find_map(|key| obj.get(*key).and_then(Value::as_bool))
}

fn option_value(value: &Value, q_idx: usize, o_idx: usize) -> Result<QuestionOption, RpcError> {
    match value {
        Value::String(label) => {
            let label = label.trim();
            if label.is_empty() {
                return Err(invalid_questions(format!(
                    "questions[{q_idx}].options[{o_idx}] 的 label 不能为空"
                )));
            }
            Ok(QuestionOption {
                label: label.to_string(),
                description: None,
            })
        }
        Value::Object(obj) => {
            let label = obj
                .get("label")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    invalid_questions(format!(
                        "questions[{q_idx}].options[{o_idx}].label 不能为空"
                    ))
                })?;
            let description = obj
                .get("description")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            Ok(QuestionOption {
                label: label.to_string(),
                description,
            })
        }
        _ => Err(invalid_questions(format!(
            "questions[{q_idx}].options[{o_idx}] 必须是字符串或 {{label, description}} 对象"
        ))),
    }
}

/// 解析 `chat.clarify` 的 `questions` 入参（阶段 A：任意一次性问题集）。
///
/// 接受的形状（每题）：
/// ```jsonc
/// {
///   "id": "q1",                       // 可省，省略时按序生成 q1/q2…；同批必须唯一
///   "header": "可选小标题",
///   "question": "问题文本",            // 也接受 prompt / label
///   "options": ["甲", {"label":"乙","description":"…"}],  // 省略/空数组 = 纯自由文本
///   "multi_select": false,            // 载荷会带上；前端 ClarifyCard 当前按单选渲染（阶段 B）
///   "allow_other": true,              // 有 options 时默认 true
///   "default": "甲",                   // 卡片预填；提交缺省时后端按默认值回填
///   "required": true,                 // false = 可跳过（也接受 skippable: true）
/// }
/// ```
///
/// 校验失败必须响亮：空数组、非对象、重名 id、空题面、重复/空选项 label、
/// 默认值既不在选项里又不允许自填 —— 全部 `INVALID_REQUEST` 并点名下标，
/// 绝不装载一份「看起来成功但字段是坏的」问卷。
fn parse_questions(params: &Value) -> Result<Option<ParsedQuestions>, RpcError> {
    let Some(raw) = params.get("questions") else {
        return Ok(None);
    };
    if raw.is_null() {
        return Ok(None);
    }
    let items = raw
        .as_array()
        .ok_or_else(|| invalid_questions("questions 必须是数组"))?;
    if items.is_empty() {
        return Err(invalid_questions(
            "questions 不能为空数组（空问卷会渲染成一张没有字段的卡）",
        ));
    }
    let mut questions = Vec::with_capacity(items.len());
    let mut meta = HashMap::new();
    let mut seen: HashSet<String> = HashSet::new();
    for (i, item) in items.iter().enumerate() {
        let obj = item
            .as_object()
            .ok_or_else(|| invalid_questions(format!("questions[{i}] 必须是对象")))?;
        let id = str_field(obj, &["id", "name"])
            .map(str::to_string)
            .unwrap_or_else(|| format!("q{}", i + 1));
        if !seen.insert(id.clone()) {
            return Err(invalid_questions(format!(
                "questions[{i}] 的 id「{id}」重复（回填按 id 索引，不能重名）"
            )));
        }
        let question = str_field(obj, &["question", "prompt", "label"])
            .ok_or_else(|| invalid_questions(format!("questions[{i}].question 不能为空")))?;
        let header = str_field(obj, &["header"]).map(str::to_string);
        let options = match obj.get("options") {
            None | Some(Value::Null) => Vec::new(),
            Some(Value::Array(list)) => {
                let mut out = Vec::with_capacity(list.len());
                let mut labels: HashSet<String> = HashSet::new();
                for (j, value) in list.iter().enumerate() {
                    let option = option_value(value, i, j)?;
                    if !labels.insert(option.label.clone()) {
                        return Err(invalid_questions(format!(
                            "questions[{i}].options 里 label「{}」重复（无法区分用户选了哪个）",
                            option.label
                        )));
                    }
                    out.push(option);
                }
                out
            }
            Some(_) => {
                return Err(invalid_questions(format!(
                    "questions[{i}].options 必须是数组"
                )))
            }
        };
        let multi_select = bool_field(obj, &["multi_select", "multiSelect"]).unwrap_or(false);
        let allow_other =
            bool_field(obj, &["allow_other", "allowOther"]).unwrap_or(!options.is_empty());
        // required 与 skippable 是同一语义的正反写法；skippable 优先表达「可跳过」。
        let required = bool_field(obj, &["required"]).unwrap_or(true)
            && !bool_field(obj, &["skippable"]).unwrap_or(false);
        let default_value = str_field(obj, &["default", "defaultValue"]).map(str::to_string);
        if let Some(d) = &default_value {
            if !options.is_empty() && !options.iter().any(|o| &o.label == d) && !allow_other {
                return Err(invalid_questions(format!(
                    "questions[{i}].default「{d}」不在选项中，且该题未允许自填"
                )));
            }
        }
        questions.push(Question {
            id: id.clone(),
            header,
            question: question.to_string(),
            options,
            multi_select,
            allow_other,
            depends_on: None,
        });
        meta.insert(
            id,
            FieldMeta {
                required,
                default: default_value,
            },
        );
    }
    Ok(Some(ParsedQuestions { questions, meta }))
}

/// 把提交值分类成 [`Answer`]：命中选项标签进 `selected`；自由文本或
/// `allow_other` 题目的选项外文本进 `custom`。非多选题只接受一个答案，
/// 非法选项与多余答案都返回 `None`，由调用方列入 `ignored_fields`。
fn classify_answer(q: &Question, value: &Value) -> Option<Answer> {
    let strings = value_strings(value);
    let mut selected: Vec<String> = Vec::new();
    let mut custom: Option<String> = None;
    for s in strings {
        if q.options.iter().any(|o| o.label == s) {
            selected.push(s);
        } else if (q.options.is_empty() || q.allow_other) && custom.is_none() {
            custom = Some(s);
        } else {
            return None;
        }
    }
    if !q.multi_select && selected.len() + usize::from(custom.is_some()) > 1 {
        return None;
    }
    if selected.is_empty() && custom.is_none() {
        return None;
    }
    Some(Answer {
        id: q.id.clone(),
        selected,
        custom,
    })
}

fn value_strings(value: &Value) -> Vec<String> {
    let one = |v: &Value| -> Option<String> {
        v.as_str()
            .map(str::to_string)
            .or_else(|| v.as_bool().map(|b| b.to_string()))
    };
    let raw: Vec<String> = match value {
        Value::Array(items) => items.iter().filter_map(one).collect(),
        other => one(other)
            .map(|s| vec![s])
            .unwrap_or_else(|| vec![other.to_string()]),
    };
    raw.into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// 回执里如实回显分类结果（与 classify_answer 同一口径；调用方据此核对，
/// 而不是「记录成功」四个字糊弄 —— 假成功不可接受）。
fn value_cloned_selected(q: &Question, value: &Value) -> Vec<String> {
    value_strings(value)
        .into_iter()
        .filter(|s| q.options.iter().any(|o| &o.label == s))
        .collect()
}

fn value_cloned_custom(q: &Question, value: &Value) -> Option<String> {
    value_strings(value)
        .into_iter()
        .find(|s| !q.options.iter().any(|o| &o.label == s))
}

/// 澄清 schema 的单字段序列化（形状对齐 `webui/src/utils/chat/clarify.ts` 解析器；
/// 未知键会被前端忽略，因此这里只写前端消费过的键）。
fn field_json(q: &Question, meta: &HashMap<String, FieldMeta>) -> Value {
    let m = meta.get(&q.id).cloned().unwrap_or_default();
    let mut obj = serde_json::Map::new();
    obj.insert("name".into(), json!(q.id));
    obj.insert("prompt".into(), json!(q.question));
    obj.insert(
        "type".into(),
        json!(if q.options.is_empty() {
            "string"
        } else {
            "choice"
        }),
    );
    obj.insert("required".into(), json!(m.required));
    if let Some(default_value) = &m.default {
        obj.insert("default".into(), json!(default_value));
    }
    if !q.options.is_empty() {
        obj.insert(
            "options".into(),
            json!(q
                .options
                .iter()
                .map(|o| json!({
                    "label": o.label,
                    "description": o.description.clone().unwrap_or_default(),
                }))
                .collect::<Vec<_>>()),
        );
        obj.insert(
            "choices".into(),
            json!(q
                .options
                .iter()
                .map(|o| o.label.clone())
                .collect::<Vec<_>>()),
        );
    }
    if q.allow_other {
        obj.insert("allow_other".into(), json!(true));
    }
    if let Some(header) = &q.header {
        obj.insert("header".into(), json!(header));
    }
    if q.multi_select {
        obj.insert("multi_select".into(), json!(true));
    }
    Value::Object(obj)
}

/// 挂起态 tool_result：前端 ClarifyCard 的唯一开卡入口。
///
/// `session_key` 与 `key` 都要写 —— 前端的会话过滤读
/// `payload.key || payload.session_key || payload.sessionKey`（streamEvents.ts）。
///
/// 参数多而彼此无隐含关系（会话键 / 运行 id / 阶段 / 文案 / 字段表都是并列输入），
/// 抽结构体只会让两个调用点各多一层壳；这里显式放行 `too_many_arguments`。
#[allow(clippy::too_many_arguments)]
fn emit_paused(
    ctx: &GatewayContext,
    key: &str,
    run_id: &str,
    request_id: &str,
    stage: u32,
    step_prefix: &str,
    intro: &str,
    fields: &[Question],
    meta: &HashMap<String, FieldMeta>,
) {
    let payload = json!({
        "session_key": key,
        "key": key,
        "tool": "clarify",
        "result": {
            "kind": "user_input",
            "paused": true,
            "request_id": request_id,
            "run_id": run_id,
            "step": format!("{step_prefix}-stage-{stage}"),
            "clarify_schema": {
                "intro": intro,
                "fields": fields.iter().map(|q| field_json(q, meta)).collect::<Vec<_>>(),
            },
        }
    });
    publish_tool_result(&ctx.bus, key, payload);
}

/// 终态 tool_result：`paused:false` + `status:"answered"`，前端据此折叠卡片。
fn emit_answered(ctx: &GatewayContext, key: &str, run_id: &str, request_id: &str) {
    let payload = json!({
        "session_key": key,
        "key": key,
        "tool": "clarify",
        "result": {
            "kind": "user_input",
            "paused": false,
            "status": "answered",
            "request_id": request_id,
            "run_id": run_id,
        }
    });
    publish_tool_result(&ctx.bus, key, payload);
}

fn publish_tool_result(bus: &Arc<EventBus>, key: &str, payload: Value) {
    bus.publish(Envelope::new(EventType::ToolResult, payload, key));
}

/// 把请求原样转发给侧车；`None` = 侧车不可用（离线/超时），调用方据此给明确错误。
async fn forward_to_sidecar(method: &str, params: &Value) -> Option<Result<Value, RpcError>> {
    let client = server::py_client()?;
    let res =
        tokio::time::timeout(SIDECAR_FORWARD_TIMEOUT, client.call(method, params.clone())).await;
    Some(match res {
        Ok(inner) => inner,
        Err(_) => Err(
            RpcError::internal(&format!("Python 侧车响应超时（{method}）"))
                .with_retryable(true, Some(RETRY_AFTER_MS)),
        ),
    })
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 澄清后允许重试的等待时间（毫秒）。
const RETRY_AFTER_MS: u64 = 800;

#[cfg(test)]
mod clarify_chain_tests {
    //! 纯 Rust 模式澄清链的路线级测试：全部经 `methods::dispatch` 走真实分派
    //! 路径（含 methods.rs 的拦截注册点），断言事件面载荷形状与队列推进。
    //! 侧车在单测里未注册（`server::py_client()` 为 None）→ 转发路径天然不可用，
    //! 正好钉住「两侧皆无时必须如实报错」。

    use super::*;
    use crate::gateway::methods;
    use crate::persistence::config::Config;
    use std::time::Instant;

    /// 测试走真实网关分派（含 methods.rs 的拦截注册点），与生产调用同一条路径。
    async fn dispatch(
        ctx: &GatewayContext,
        method: &str,
        params: Value,
    ) -> Result<Value, RpcError> {
        methods::dispatch(ctx, method, params).await
    }

    fn test_ctx() -> (GatewayContext, Arc<EventBus>) {
        let bus = Arc::new(EventBus::default());
        (
            GatewayContext {
                config: Config::default(),
                token: String::new(),
                started_at: Instant::now(),
                bus: bus.clone(),
            },
            bus,
        )
    }

    fn unique_key(tag: &str) -> String {
        format!("clarify-test-{tag}-{}", Uuid::new_v4())
    }

    /// 事件历史里最新的澄清载荷（`result` 为 object 的 tool_result 信封）。
    fn clarify_results(bus: &Arc<EventBus>, since: Instant) -> Vec<Value> {
        bus.history(since)
            .into_iter()
            .filter(|e| e.r#type == EventType::ToolResult)
            .filter_map(|e| e.payload.get("result").cloned())
            .collect()
    }

    #[tokio::test]
    async fn chat_clarify_opens_deck_craft_and_publishes_pause_card() {
        let (ctx, bus) = test_ctx();
        let key = unique_key("open");
        let since = Instant::now();
        let res = dispatch(
            &ctx,
            "chat.clarify",
            json!({ "sessionKey": key, "teamId": "deck_craft" }),
        )
        .await
        .expect("chat.clarify 必须已被 Rust 网关服务（纯 Rust 模式）");
        assert_eq!(res["ok"], true);
        assert_eq!(res["fields"][0], "deck_form", "第一阶段只出分支 gate");
        assert_eq!(res["pending_count"], 5);
        let rid = res["request_id"].as_str().unwrap().to_string();
        assert!(rid.ends_with("-s1"), "阶段 request_id 必须可派生: {rid}");

        let events = clarify_results(&bus, since);
        let paused = events
            .iter()
            .find(|r| r["paused"] == json!(true))
            .expect("应发布挂起载荷");
        assert_eq!(paused["kind"], "user_input");
        assert_eq!(paused["request_id"], rid);
        let schema = &paused["clarify_schema"];
        let fields = schema["fields"].as_array().unwrap();
        assert_eq!(fields[0]["name"], "deck_form");
        assert_eq!(fields[0]["type"], "choice");
        assert_eq!(
            fields[0]["allow_other"], true,
            "C 分支（其他自填）入口必须在字段上"
        );
        assert_eq!(fields[0]["options"].as_array().unwrap().len(), 2);
        assert!(
            schema.get("presentation").is_none(),
            "不得携带 plan_questionnaire_v1（会拖进计划向导语义）"
        );
        // 会话过滤键：前端读 payload.key / session_key
        let envelopes = bus.history(since);
        let ev = envelopes
            .iter()
            .find(|e| e.r#type == EventType::ToolResult)
            .unwrap();
        assert_eq!(ev.payload["session_key"], key);
        assert_eq!(ev.payload["key"], key);
        assert_eq!(ev.session, key);
    }

    #[tokio::test]
    async fn computer_branch_unlocks_software_and_membership_then_completes() {
        let (ctx, bus) = test_ctx();
        let key = unique_key("branch-a");
        let since = Instant::now();
        let opened = dispatch(
            &ctx,
            "chat.clarify",
            json!({ "sessionKey": key, "teamId": "deck_craft" }),
        )
        .await
        .unwrap();
        let rid1 = opened["request_id"].as_str().unwrap().to_string();

        let after_form = dispatch(
            &ctx,
            "chat.clarify_submit",
            json!({
                "sessionKey": key,
                "request_id": rid1,
                "fields": { "deck_form": "操控电脑" },
            }),
        )
        .await
        .unwrap();
        assert_eq!(after_form["completed"], false);
        let next_fields: Vec<&str> = after_form["next_fields"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert!(
            next_fields.contains(&"deck_software"),
            "A 分支必须追问软件: {next_fields:?}"
        );
        assert!(
            next_fields.contains(&"deck_membership"),
            "A 分支必须追问会员可用性: {next_fields:?}"
        );
        let rid2 = after_form["next_request_id"].as_str().unwrap().to_string();
        assert_ne!(
            rid2, rid1,
            "阶段推进必须换新 request_id（前端靠它重置卡片）"
        );

        let done = dispatch(
            &ctx,
            "chat.clarify_submit",
            json!({
                "sessionKey": key,
                "request_id": rid2,
                "fields": {
                    "deck_software": "WPS",
                    "deck_membership": "无法确定",
                    "deck_outline": "按需求中的大纲执行",
                    "deck_image_source": "我自己供图，路径 D:\\pics",
                },
            }),
        )
        .await
        .unwrap();
        assert_eq!(done["completed"], true);
        assert_eq!(done["pending_count"], 0);
        // 自填值必须落到 custom，而不是被硬塞进 selected（伪造「选项命中」）
        let recorded = done["recorded"].as_array().unwrap();
        let membership = recorded
            .iter()
            .find(|r| r["id"] == "deck_membership")
            .unwrap();
        assert_eq!(membership["selected"].as_array().unwrap()[0], "无法确定");
        let image = recorded
            .iter()
            .find(|r| r["id"] == "deck_image_source")
            .unwrap();
        assert!(image["selected"].as_array().unwrap().is_empty());
        assert_eq!(image["custom"], "我自己供图，路径 D:\\pics");

        // 事件面：两次挂起 + 两次 answered 终态，顺序与阶段号一致
        let events = clarify_results(&bus, since);
        let paused: Vec<&Value> = events
            .iter()
            .filter(|r| r["paused"] == json!(true))
            .collect();
        let answered: Vec<&Value> = events
            .iter()
            .filter(|r| r["paused"] == json!(false))
            .collect();
        assert_eq!(paused.len(), 2, "阶段 1 + 阶段 2 各一条挂起载荷");
        assert_eq!(
            answered.len(),
            2,
            "两次提交各一条 answered 终态（前端据此折叠卡片）"
        );
        assert_eq!(answered[0]["request_id"], rid1);
        assert_eq!(answered[1]["request_id"], rid2);
        assert_eq!(answered[0]["status"], "answered");
    }

    #[tokio::test]
    async fn script_branch_never_asks_computer_questions_and_still_completes() {
        let (ctx, _bus) = test_ctx();
        let key = unique_key("branch-b");
        let opened = dispatch(
            &ctx,
            "chat.clarify",
            json!({ "sessionKey": key, "teamId": "deck_craft" }),
        )
        .await
        .unwrap();
        let rid1 = opened["request_id"].as_str().unwrap().to_string();
        let after = dispatch(
            &ctx,
            "chat.clarify_submit",
            json!({ "sessionKey": key, "request_id": rid1, "fields": { "deck_form": "脚本生成" } }),
        )
        .await
        .unwrap();
        let next_fields: Vec<&str> = after["next_fields"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert!(
            !next_fields.contains(&"deck_software"),
            "B 分支不得追问软件"
        );
        assert!(
            !next_fields.contains(&"deck_membership"),
            "B 分支不得追问会员"
        );
        assert_eq!(next_fields, vec!["deck_outline", "deck_image_source"]);
        let rid2 = after["next_request_id"].as_str().unwrap().to_string();
        let done = dispatch(
            &ctx,
            "chat.clarify_submit",
            json!({
                "sessionKey": key,
                "request_id": rid2,
                "fields": { "deck_outline": "先生成大纲再逐项确认", "deck_image_source": "自动生成图片" },
            }),
        )
        .await
        .unwrap();
        assert_eq!(done["completed"], true);
    }

    #[tokio::test]
    async fn custom_branch_skips_label_gated_followups() {
        // C 分支：自填「其他」不匹配任何选项标签 → A 分支专属追问被丢弃（不伪造回答），
        // 但「gate 已答」的大纲/图源仍要确认。
        let (ctx, _bus) = test_ctx();
        let key = unique_key("branch-c");
        let opened = dispatch(
            &ctx,
            "chat.clarify",
            json!({ "sessionKey": key, "teamId": "deck_craft" }),
        )
        .await
        .unwrap();
        let rid1 = opened["request_id"].as_str().unwrap().to_string();
        let after = dispatch(
            &ctx,
            "chat.clarify_submit",
            json!({
                "sessionKey": key,
                "request_id": rid1,
                "fields": { "deck_form": "用在线协作工具直接产出" },
            }),
        )
        .await
        .unwrap();
        let next_fields: Vec<&str> = after["next_fields"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        assert_eq!(next_fields, vec!["deck_outline", "deck_image_source"]);
    }

    #[tokio::test]
    async fn unknown_requests_fail_loudly_without_any_fake_success() {
        let (ctx, bus) = test_ctx();
        let key = unique_key("honest");
        let since = Instant::now();
        // 未开启的队列 + 侧车不在线 → 如实报错，不发任何假事件
        let err = dispatch(
            &ctx,
            "chat.clarify_submit",
            json!({ "sessionKey": key, "fields": { "deck_form": "操控电脑" } }),
        )
        .await
        .expect_err("两侧皆无主时必须报错（假成功是红线）");
        assert_eq!(err.code, "CLARIFY_REQUEST_NOT_FOUND");
        assert!(bus.history(since).is_empty(), "失败提交不得发布任何事件");

        let err2 = dispatch(
            &ctx,
            "chat.clarify",
            json!({ "sessionKey": unique_key("nope"), "teamId": "no_such_team" }),
        )
        .await
        .expect_err("无此团队问卷 → 如实拒绝");
        assert_eq!(err2.code, "CLARIFY_NO_QUESTIONNAIRE");

        // 缺 sessionKey → 响亮拒绝（复用 session_key_param 的口径）
        let err3 = dispatch(&ctx, "chat.clarify", json!({ "teamId": "deck_craft" }))
            .await
            .expect_err("空会话键必须拒绝");
        assert_eq!(err3.code, "INVALID_REQUEST");
    }

    #[tokio::test]
    async fn stale_request_id_after_advance_is_not_locally_accepted() {
        let (ctx, _bus) = test_ctx();
        let key = unique_key("stale");
        let opened = dispatch(
            &ctx,
            "chat.clarify",
            json!({ "sessionKey": key, "teamId": "deck_craft" }),
        )
        .await
        .unwrap();
        let rid1 = opened["request_id"].as_str().unwrap().to_string();
        dispatch(
            &ctx,
            "chat.clarify_submit",
            json!({ "sessionKey": key, "request_id": rid1, "fields": { "deck_form": "脚本生成" } }),
        )
        .await
        .unwrap();
        // 再拿旧 rid 提交 → 本地不再命中 → 侧车缺席 → NOT_FOUND（不能把重复提交记成新答案）
        let err = dispatch(
            &ctx,
            "chat.clarify_submit",
            json!({ "sessionKey": key, "request_id": rid1, "fields": { "deck_form": "操控电脑" } }),
        )
        .await
        .expect_err("过期 request_id 必须拒收");
        assert_eq!(err.code, "CLARIFY_REQUEST_NOT_FOUND");
    }

    #[test]
    fn answer_classification_enforces_choice_and_custom_constraints() {
        let single = Question {
            id: "choice".into(),
            header: None,
            question: "单选".into(),
            options: vec![
                crate::mode::ask::QuestionOption {
                    label: "甲".into(),
                    description: None,
                },
                crate::mode::ask::QuestionOption {
                    label: "乙".into(),
                    description: None,
                },
            ],
            multi_select: false,
            allow_other: false,
            depends_on: None,
        };
        assert!(classify_answer(&single, &json!("未开放自填")).is_none());
        assert!(classify_answer(&single, &json!(["甲", "乙"])).is_none());

        let mut with_other = single.clone();
        with_other.allow_other = true;
        let custom = classify_answer(&with_other, &json!("其他自填")).expect("允许自填");
        assert!(custom.selected.is_empty());
        assert_eq!(custom.custom.as_deref(), Some("其他自填"));
        assert!(classify_answer(&with_other, &json!(["甲", "其他自填"])).is_none());

        let mut multi = with_other;
        multi.multi_select = true;
        let mixed = classify_answer(&multi, &json!(["甲", "乙", "其他自填"]))
            .expect("多选应允许选项与一个自填值");
        assert_eq!(mixed.selected, vec!["甲", "乙"]);
        assert_eq!(mixed.custom.as_deref(), Some("其他自填"));

        let free_text = Question {
            options: Vec::new(),
            ..single
        };
        let answer = classify_answer(&free_text, &json!("自由输入"))
            .expect("无选项的自由文本题不应受 allow_other 限制");
        assert_eq!(answer.custom.as_deref(), Some("自由输入"));
    }

    #[test]
    fn field_json_matches_the_frontend_parser_contract() {
        // 前端 clarify.ts 消费的键：name/prompt/type/required/options/choices/allow_other/header
        let q = Question {
            id: "q1".into(),
            header: Some("头".into()),
            question: "问题？".into(),
            options: vec![crate::mode::ask::QuestionOption {
                label: "甲".into(),
                description: None,
            }],
            multi_select: false,
            allow_other: true,
            depends_on: None,
        };
        let f = field_json(&q, &HashMap::new());
        assert_eq!(f["name"], "q1");
        assert_eq!(f["type"], "choice");
        assert_eq!(f["required"], true);
        assert_eq!(f["options"][0]["label"], "甲");
        assert_eq!(f["options"][0]["description"], "");
        assert_eq!(f["choices"][0], "甲");
        assert_eq!(f["allow_other"], true);
        assert_eq!(f["header"], "头");
        assert!(f.get("multi_select").is_none(), "未多选时不铺多余键");
    }

    /// 阶段 A 验收 1：任意问题集（≥2 题、含选项、含多选标记、含默认值/可跳过）
    /// 经 `chat.clarify` 下发后，载荷形状必须与
    /// `webui/src/utils/chat/clarify.ts` 的现有解析器对得上。
    #[tokio::test]
    async fn arbitrary_question_set_payload_matches_the_existing_card_parser() {
        let (ctx, bus) = test_ctx();
        let key = unique_key("explicit");
        let since = Instant::now();
        let res = dispatch(
            &ctx,
            "chat.clarify",
            json!({
                "sessionKey": key,
                "intro": "先确认两件事",
                "questions": [
                    {
                        "id": "stack",
                        "header": "技术栈",
                        "question": "用哪套技术栈？",
                        "options": [
                            { "label": "Rust", "description": "原生核心" },
                            { "label": "TypeScript", "description": "前端优先" }
                        ],
                        "multi_select": true,
                        "default": "Rust"
                    },
                    {
                        "question": "还有什么要补充的？",
                        "skippable": true
                    }
                ]
            }),
        )
        .await
        .expect("显式问题集必须可开卡");
        assert_eq!(res["ok"], true);
        assert_eq!(res["fields"], json!(["stack", "q2"]));
        assert_eq!(res["pending_count"], 2);
        let rid = res["request_id"].as_str().unwrap().to_string();
        assert!(rid.ends_with("-s1"), "阶段 request_id 必须可派生: {rid}");

        let paused = clarify_results(&bus, since)
            .into_iter()
            .find(|r| r["paused"] == json!(true))
            .expect("应发布挂起载荷");
        assert_eq!(paused["kind"], "user_input");
        assert_eq!(paused["request_id"], rid);
        assert_eq!(
            paused["step"], "clarify-stage-1",
            "任意问题集不得冒用 kickoff"
        );
        let schema = &paused["clarify_schema"];
        assert_eq!(schema["intro"], "先确认两件事");
        assert!(
            schema.get("presentation").is_none(),
            "任意问题集不得拖入计划向导语义"
        );
        let fields = schema["fields"].as_array().unwrap();
        assert_eq!(fields.len(), 2);

        // 前端解析器（clarify.ts:33-60）实际消费的键：name/prompt/type/required/default/
        // choices/options[].label/options[].description/allow_other/header。
        // 这些键必须齐全且类型正确，卡片才能不改一行地渲染。
        for field in fields {
            assert!(
                field["name"].as_str().is_some_and(|s| !s.is_empty()),
                "{field}"
            );
            assert!(
                field["prompt"].as_str().is_some_and(|s| !s.is_empty()),
                "{field}"
            );
            assert!(
                matches!(field["type"].as_str(), Some("choice" | "string" | "bool")),
                "{field}"
            );
            assert!(field["required"].is_boolean(), "{field}");
        }
        let q1 = &fields[0];
        assert_eq!(q1["name"], "stack");
        assert_eq!(q1["type"], "choice");
        assert_eq!(q1["required"], true);
        assert_eq!(q1["default"], "Rust", "默认值必须随字段下发");
        assert_eq!(
            q1["multi_select"], true,
            "多选标记必须随字段下发（解析器当前忽略，阶段 B 才渲染）"
        );
        assert_eq!(q1["allow_other"], true, "有选项时 allow_other 默认 true");
        assert_eq!(q1["choices"], json!(["Rust", "TypeScript"]));
        assert_eq!(q1["options"][0]["description"], "原生核心");
        assert_eq!(q1["header"], "技术栈");
        let q2 = &fields[1];
        assert_eq!(q2["name"], "q2", "省略 id 时按序生成");
        assert_eq!(q2["type"], "string");
        assert_eq!(q2["required"], false, "skippable 必须落成 required=false");
        assert!(
            q2.get("multi_select").is_none(),
            "未多选不铺多余键（解析器忽略未知键，但不制造噪声）"
        );

        // 提交：答第一题，跳过第二题 → 正常完成；跳过 != 回答
        let done = dispatch(
            &ctx,
            "chat.clarify_submit",
            json!({
                "sessionKey": key,
                "request_id": rid,
                "fields": { "stack": "TypeScript" }
            }),
        )
        .await
        .unwrap();
        assert_eq!(done["completed"], true);
        assert_eq!(done["skipped"], json!(["q2"]));
        assert_eq!(done["pending_count"], 0);
        assert_eq!(done["recorded"][0]["selected"], json!(["TypeScript"]));
        assert!(
            done["recorded"][0].get("defaulted").is_none(),
            "显式回答不得标成 defaulted"
        );
    }

    /// 带默认值的可选题：用户没提交时按默认值回填（并标 defaulted），
    /// 而不是伪造一条「用户回答了」或把题永远挂着。
    #[tokio::test]
    async fn omitted_optional_answer_is_filled_from_default() {
        let (ctx, _bus) = test_ctx();
        let key = unique_key("default");
        let opened = dispatch(
            &ctx,
            "chat.clarify",
            json!({
                "sessionKey": key,
                "questions": [
                    { "id": "pick", "question": "选一个", "options": ["甲", "乙"] },
                    { "id": "note", "question": "补充说明", "skippable": true, "default": "无" }
                ]
            }),
        )
        .await
        .unwrap();
        let rid = opened["request_id"].as_str().unwrap().to_string();
        let done = dispatch(
            &ctx,
            "chat.clarify_submit",
            json!({ "sessionKey": key, "request_id": rid, "fields": { "pick": "甲" } }),
        )
        .await
        .unwrap();
        assert_eq!(done["completed"], true);
        assert_eq!(done["defaulted"], json!(["note"]));
        assert_eq!(done["skipped"], json!([]));
        let note = done["recorded"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["id"] == "note")
            .expect("默认值必须落成一条记录");
        assert_eq!(note["defaulted"], true);
        assert_eq!(note["custom"], "无");
    }

    /// 阶段 A 验收 2（负控）：deck_craft 开工问卷的挂起载荷逐字段不变。
    /// 整个事件 payload 与「阶段 A 之前」的形状完全相等，只有动态 id 用同一来源代入。
    #[tokio::test]
    async fn deck_craft_pause_payload_stays_field_by_field_identical() {
        let (ctx, bus) = test_ctx();
        let key = unique_key("golden");
        let since = Instant::now();
        let res = dispatch(
            &ctx,
            "chat.clarify",
            json!({ "sessionKey": key, "teamId": "deck_craft" }),
        )
        .await
        .unwrap();
        let rid = res["request_id"].as_str().unwrap().to_string();
        let run_id = res["run_id"].as_str().unwrap().to_string();
        let intro = res["intro"].clone();
        let envelopes = bus.history(since);
        let ev = envelopes
            .iter()
            .find(|e| e.r#type == EventType::ToolResult)
            .expect("应发布 tool_result");
        let expected = json!({
            "session_key": key,
            "key": key,
            "tool": "clarify",
            "result": {
                "kind": "user_input",
                "paused": true,
                "request_id": rid,
                "run_id": run_id,
                "step": "kickoff-stage-1",
                "clarify_schema": {
                    "intro": intro,
                    "fields": [{
                        "name": "deck_form",
                        "prompt": "这份 PPT 希望怎样生成？",
                        "type": "choice",
                        "required": true,
                        "options": [
                            {
                                "label": "操控电脑",
                                "description": "真实驱动本机安装的演示软件（如 WPS）生成页面"
                            },
                            {
                                "label": "脚本生成",
                                "description": "由脚本/程序直接产出大纲与 PPT 结构，不驱动本机软件"
                            }
                        ],
                        "choices": ["操控电脑", "脚本生成"],
                        "allow_other": true,
                        "header": "生成方式"
                    }]
                }
            }
        });
        assert_eq!(
            ev.payload, expected,
            "deck_craft 载荷必须逐字段保持原样（阶段 A 不得回归既有产出方）"
        );
    }

    /// 显式问题集的坏入参一律响亮拒绝；已开队列不被静默覆盖。
    #[tokio::test]
    async fn explicit_questions_fail_loudly_and_never_replace_an_open_card() {
        let (ctx, _bus) = test_ctx();
        let key = unique_key("bad-input");

        let empty = dispatch(
            &ctx,
            "chat.clarify",
            json!({ "sessionKey": key, "questions": [] }),
        )
        .await
        .expect_err("空问题集必须拒绝");
        assert_eq!(empty.code, "INVALID_REQUEST");
        assert!(empty.message.contains("不能为空数组"), "{}", empty.message);

        let dup = dispatch(
            &ctx,
            "chat.clarify",
            json!({
                "sessionKey": key,
                "questions": [
                    { "id": "same", "question": "第一题" },
                    { "id": "same", "question": "第二题" }
                ]
            }),
        )
        .await
        .expect_err("重名 id 必须拒绝");
        assert_eq!(dup.code, "INVALID_REQUEST");
        assert!(dup.message.contains("重复"), "{}", dup.message);

        let bad_default = dispatch(
            &ctx,
            "chat.clarify",
            json!({
                "sessionKey": key,
                "questions": [{
                    "question": "选一个",
                    "options": ["甲"],
                    "allow_other": false,
                    "default": "乙"
                }]
            }),
        )
        .await
        .expect_err("默认值不在选项且禁止自填时必须拒绝");
        assert_eq!(bad_default.code, "INVALID_REQUEST");
        assert!(
            bad_default.message.contains("default"),
            "{}",
            bad_default.message
        );

        // 已有队列：显式问题集不得覆盖（前端正在答题，换 request_id 会清空已填内容）
        let opened = dispatch(
            &ctx,
            "chat.clarify",
            json!({ "sessionKey": key, "teamId": "deck_craft" }),
        )
        .await
        .unwrap();
        let rid = opened["request_id"].as_str().unwrap().to_string();
        let conflict = dispatch(
            &ctx,
            "chat.clarify",
            json!({
                "sessionKey": key,
                "questions": [{ "question": "新问题" }]
            }),
        )
        .await
        .expect_err("未完成队列必须拒绝显式问题集");
        assert_eq!(conflict.code, "CLARIFY_ALREADY_OPEN");
        assert!(conflict.message.contains(&rid), "{}", conflict.message);
        // 原队列仍可快照，request_id 未变
        let snapshot = dispatch(&ctx, "chat.clarify", json!({ "sessionKey": key }))
            .await
            .unwrap();
        assert_eq!(snapshot["request_id"], rid);
        assert_eq!(snapshot["fields"][0], "deck_form");
    }
}
