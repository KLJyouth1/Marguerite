//! 手机端配对 REST 面：`POST /api/phone/redeem | /progress | /revoke`。
//!
//! # 为什么必须由 Rust 网关直接服务
//!
//! 手机端唯一通道 [`mobile Net.kt · DesktopLink`]（`mobile/android/src/main/java/
//! app/marguerite/phone/Net.kt:117-142`）把这三个调用直接发向桌面网关的
//! `http://127.0.0.1:18790/api/phone/*`。core 里 `crate::node` 的域逻辑
//! （`issue_pairing/redeem/authorize/revoke` + 落盘台账）一直**只有自身测试在调**，
//! 没有任何 HTTP 入口——于是手机端永远得到 `/api/{*path}` 通配的 501/代理失败。
//! 本模块把这三条路由接上真实域逻辑：路由匹配上即由 Rust 服务，**不落侧车代理**
//! （Python 侧车没有这套台账，代理过去就是双真相）。
//!
//! # 契约（与 Net.kt 逐字段对齐，手机端不可改）
//!
//! | 端点 | 凭据（`Authorization: Bearer …`） | 成功响应 | Net.kt 解析点 |
//! |---|---|---|---|
//! | `POST /api/phone/redeem` | **配对码**（`node.pairing.issue` / 桌面 UI 签发的 6 位码） | `200 {"token": "<设备令牌>"}` | `redeem()` :119-122（`optString("token")`） |
//! | `POST /api/phone/progress` | **设备令牌**（redeem 当场下发的那一份） | `200 {"progress": {"state","step","total","percent"} \| null}` | `refresh()` :127-131（`optJSONObject("progress")` + `isNull` 判空） |
//! | `POST /api/phone/revoke` | **设备令牌** | `200 {"revoked": true}` | `revoke()` :137-139（`optBoolean("revoked")`） |
//!
//! 另有 `GET /phone`（`probe()` :111-116）只做**可达性探测**（只断言 200，不解析
//! 响应体），在 [`crate::gateway::server::build_router`] 里复用控制台入口。
//!
//! # 鉴权姿势（有意区别于 `/api/approvals`）
//!
//! 这三条的凭据**不是网关主令牌**，而是 `crate::node` 签发的逐设备令牌——这正是
//! node 模块头注释列出的存在理由：主令牌整机一份、不可撤销，手机丢了必须能单独
//! 踢掉那一台。因此：
//!
//! - 只接受 `Authorization: Bearer` 头。不走 [`crate::gateway::auth::token_from_request`]
//!   的多源提取：它的 `?token=` 通道会把配对码/设备令牌写进访问日志与 URL，
//!   而手机端（`Http.call`）只用 bearer 头，没有任何调用方需要那条宽松路径。
//! - 主令牌**不能**驱动这三条（redeem 时主令牌不在配对码台账、progress 时哈希
//!   不命中任何设备），杜绝「拿到网页 token 就等于拿到全部手机」。
//! - 失败状态码按 Net.kt 的分支语义映射：`401` 会让手机端清本地令牌并提示
//!   「请在桌面重新签发配对码」（:107-110）——这正是「令牌无效/设备已被踢」时
//!   唯一正确的客户端行为；`403` 只报「失败」不清令牌，留给「凭据有效但当前
//!   操作不允许」（作用域缺失、码已用过这类重签无用/需换码的场景之外的拒绝）。
//!
//! # 台账并发纪律
//!
//! 每次请求都在**进程内互斥锁**下做「从盘读 → 域操作 → 原子写回」（[`update_registry`]）：
//! 域层语义是**消耗性**的（redeem 一次性、revoke 不可逆），两个并发请求交错丢写会造出
//! 「同一个码兑换出两台设备」或「撤销被覆盖、被踢的手机仍然有效」这类安全级偏差。
//! 落盘沿用 [`crate::node::save_registry`] 的原子写。持久化失败的取舍逐端点写明在
//! 调用点：redeem/revoke 必须报 500（落不了盘的凭据/撤销都是谎言），
//! progress 的 `last_seen` 与拒绝事件允许只降级为告警（不影响本次判定的正确性）。

use std::sync::Mutex;

use axum::body::Bytes;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::{json, Value};

use crate::gateway::protocol::RpcError;
use crate::gateway::run_registry;
use crate::node::{self, AccessDeny, NodeRegistry, NodeScope, PairingDeny};

/// 台账读-改-写的进程内互斥锁（见模块头「台账并发纪律」）。
static REGISTRY_LOCK: Mutex<()> = Mutex::new(());

fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// 锁内「读 → 改 → 落盘」——三步必须在**同一把锁**里完成：域语义是消耗性的
/// （一次性配对码、不可逆撤销），读与写之间放锁就等于把「重放已用码」「撤销被
/// 并发写覆盖」重新请回来。
/// 返回 `(域操作结果, 持久化结果)`；是否容忍落盘失败由调用方按端点语义决定（见模块头）。
fn update_registry<R, F: FnOnce(&mut NodeRegistry) -> R>(f: F) -> (R, Result<(), String>) {
    let _guard = lock_registry();
    let mut reg = node::load_registry();
    let out = f(&mut reg);
    let saved = node::save_registry(&reg);
    (out, saved)
}

/// 锁内只读（不写回，不产生副作用）。
fn read_registry<R, F: FnOnce(&NodeRegistry) -> R>(f: F) -> R {
    let _guard = lock_registry();
    f(&node::load_registry())
}

/// 取台账锁。中毒恢复用 `into_inner`：`f` 若在锁内 panic，台账文件**没有被写过**
/// （save 只在 `f` 正常返回后执行），内存值不会半新半旧；盘上真相每次请求重载，
/// 锁状态本身不承载事实。
fn lock_registry() -> std::sync::MutexGuard<'static, ()> {
    REGISTRY_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// 只从 `Authorization: Bearer` 提取凭据（有意收紧，见模块头鉴权姿势）。
fn bearer(headers: &HeaderMap) -> Option<String> {
    let raw = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())?
        .trim();
    let value = raw
        .strip_prefix("Bearer ")
        .or_else(|| raw.strip_prefix("bearer "))?
        .trim();
    (!value.is_empty()).then(|| value.to_string())
}

fn json_response(status: StatusCode, body: Value) -> Response {
    (status, axum::Json(body)).into_response()
}

/// `PairingDeny` → HTTP 状态码。
///
/// - `Unknown/Expired/ClockBehind` → **401**：提示语「请在桌面重新签发配对码」
///   恰是这三种情形的正确下一步（Net.kt:107-110）。
/// - `AlreadyRedeemed` → **409**：码存在但已被用掉——清手机本地令牌毫无意义
///   （此刻还没有令牌），语义是「换一个码」，与「你的授权失效了」区分开。
/// - `QueueFull` → **403**：设备名额满，重签无用，得先在桌面撤销旧设备。
fn pairing_deny_status(deny: PairingDeny) -> StatusCode {
    match deny {
        PairingDeny::Unknown | PairingDeny::Expired | PairingDeny::ClockBehind => {
            StatusCode::UNAUTHORIZED
        }
        PairingDeny::AlreadyRedeemed => StatusCode::CONFLICT,
        PairingDeny::QueueFull => StatusCode::FORBIDDEN,
    }
}

/// `AccessDeny` → HTTP 状态码。
///
/// `UnknownToken/Revoked` → 401：手机端清令牌并引导重新配对（这正是唯一出路）。
/// `ScopeMissing/NoScopeRequested` → 403：令牌本身有效，不能把用户的配对清掉。
fn access_deny_status(deny: AccessDeny) -> StatusCode {
    match deny {
        AccessDeny::UnknownToken | AccessDeny::Revoked => StatusCode::UNAUTHORIZED,
        AccessDeny::ScopeMissing | AccessDeny::NoScopeRequested => StatusCode::FORBIDDEN,
    }
}

fn access_deny_explain(deny: AccessDeny) -> &'static str {
    match deny {
        AccessDeny::UnknownToken => "设备令牌无效，请在桌面端重新配对",
        AccessDeny::Revoked => "本机配对已在桌面端被撤销，请重新配对",
        AccessDeny::ScopeMissing => "该设备作用域不足以执行此操作",
        AccessDeny::NoScopeRequested => "服务端调用缺少作用域要求",
    }
}

/// 运行投影 → Net.kt `refresh()` 消费的进度对象（:131 逐字段：state/step/total/percent）。
///
/// `None`（本进程没见过任何产出事件）如实映射为 JSON `null`——手机端据此显示
/// 「尚未收到任务进度」，绝不用 0/idle 冒充（run_registry 模块纪律）。
fn progress_view(snapshot: Option<Value>) -> Value {
    let Some(snap) = snapshot else {
        return Value::Null;
    };
    json!({
        "state": progress_state(&snap),
        "step": snap.get("step").and_then(Value::as_u64),
        "total": snap.get("stepsTotal").and_then(Value::as_u64),
        // Net.kt 用 optInt 读 percent：这里定稿为取整后的整数，不给浮点歧义。
        "percent": snap.get("percent").and_then(Value::as_f64).map(|p| p.round() as i64),
        // 以下为附加字段（org.json 对未知字段天然忽略），便于桌面端同形复用与排障。
        "phase": snap.get("phase").and_then(Value::as_str),
        "detail": snap.get("detail").and_then(Value::as_str),
        "session": snap.get("session").and_then(Value::as_str),
        "updatedAtMs": snap.get("lastEventAtMs").cloned().unwrap_or(Value::Null),
    })
}

/// 事件投影 → 中文状态词（手机端一屏行的主语）。
///
/// 终态优先（`run_registry` 已把 done/failed/cancelled/timeout 归一成 `terminal`）；
/// 未终态按最近事件种类描述。映射不到的一律「运行中」而不是「未知」——
/// 能进到这里说明存在带时间戳的真实产出，说「运行中」不越事实。
fn progress_state(snapshot: &Value) -> String {
    if let Some(terminal) = snapshot.get("terminal").and_then(Value::as_str) {
        return match terminal {
            "done" => "已完成",
            "failed" => "已失败",
            "cancelled" => "已取消",
            "timeout" => "已超时",
            other => return format!("已结束（{other}）"),
        }
        .to_string();
    }
    match snapshot
        .get("lastKind")
        .and_then(Value::as_str)
        .unwrap_or("")
    {
        "thinking" => "思考中",
        "responding" => "回复中",
        "tool" => "执行工具",
        "tool_result" => "工具完成",
        "approval" => "等待审批",
        _ => "运行中",
    }
    .to_string()
}

/// 可选 JSON body 里取设备标签（Net.kt 的 redeem 不带 body——缺省回落到签发时的
/// 标签，由 `NodeRegistry::redeem` 的 presented-为空语义保证）。
fn label_from_body(body: &Bytes) -> String {
    serde_json::from_slice::<Value>(body)
        .ok()
        .and_then(|v| {
            ["label", "device_name", "deviceName"]
                .iter()
                .filter_map(|k| v.get(*k).and_then(Value::as_str))
                .map(str::trim)
                .find(|s| !s.is_empty())
                .map(str::to_string)
        })
        .unwrap_or_default()
}

/// `POST /api/phone/redeem`：配对码 → 一次性设备令牌（Net.kt:117-123）。
pub async fn redeem(headers: HeaderMap, body: Bytes) -> Response {
    let Some(code) = bearer(&headers) else {
        return json_response(
            StatusCode::UNAUTHORIZED,
            json!({
                "error": "missing_credential",
                "message": "缺少配对码：请以 Authorization: Bearer <配对码> 调用",
            }),
        );
    };
    let label = label_from_body(&body);
    let now = now_ms();
    let (result, saved) = update_registry(|reg| reg.redeem(&code, &label, now));
    match result {
        Ok(grant) => {
            if let Err(err) = saved {
                // 明文令牌此刻不出手：落不了盘的凭据重启即失效，
                // 宁可在配对这一步明确失败，也不发一个「注定要 401」的令牌。
                tracing::error!(err = %err, "配对台账落盘失败，已拒绝下发设备令牌");
                return json_response(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    json!({ "error": "ledger_persist_failed", "message": err }),
                );
            }
            json_response(
                StatusCode::OK,
                json!({
                    // Net.kt:121 只认这一个必填字段；其余为附加信息。
                    "token": grant.token_plain,
                    "device_id": grant.device.id,
                    "label": grant.device.label,
                    "scopes": grant.device.scopes.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
                }),
            )
        }
        Err(deny) => {
            // 拒绝也要进事件账（谁在什么时候试过什么）；写不进去只是审计线索
            // 缺失，不改变「本次被拒」的事实，故此处容忍落盘失败、只告警。
            if let Err(err) = saved {
                tracing::warn!(err = %err, "配对拒绝事件未落盘");
            }
            json_response(
                pairing_deny_status(deny),
                json!({
                    "error": "pairing_denied",
                    "code": deny.as_str(),
                    "message": deny.explain(),
                }),
            )
        }
    }
}

/// `POST /api/phone/progress`：设备令牌 → 桌面任务进度快照（Net.kt:124-134）。
pub async fn progress(headers: HeaderMap) -> Response {
    let Some(token) = bearer(&headers) else {
        return json_response(
            StatusCode::UNAUTHORIZED,
            json!({ "error": "missing_credential", "message": "缺少设备令牌" }),
        );
    };
    let now = now_ms();
    let (result, saved) = update_registry(|reg| reg.authorize(&token, NodeScope::Observe, now));
    match result {
        Ok(device) => {
            // last_seen 与放行事件刷新失败只是观测缺失，不改变本次鉴权结论。
            if let Err(err) = saved {
                tracing::warn!(err = %err, "设备在网时间未落盘");
            }
            json_response(
                StatusCode::OK,
                json!({
                    "progress": progress_view(run_registry::latest_snapshot()),
                    "device_id": device.id,
                    "label": device.label,
                }),
            )
        }
        Err(deny) => {
            if let Err(err) = saved {
                tracing::warn!(err = %err, "访问拒绝事件未落盘");
            }
            json_response(
                access_deny_status(deny),
                json!({
                    "error": "access_denied",
                    "code": deny.as_str(),
                    "message": access_deny_explain(deny),
                }),
            )
        }
    }
}

/// `POST /api/phone/revoke`：设备令牌 → 撤销本机配对（Net.kt:135-142）。
///
/// 幂等：同一个令牌第二次撤销仍回 `200 {"revoked": true}`（「早已撤销」就是
/// 期望终态，这正是 `node::device_by_token` 存在的理由）。未知令牌 → 401。
pub async fn revoke(headers: HeaderMap) -> Response {
    let Some(token) = bearer(&headers) else {
        return json_response(
            StatusCode::UNAUTHORIZED,
            json!({ "error": "missing_credential", "message": "缺少设备令牌" }),
        );
    };
    let now = now_ms();
    let (outcome, saved) = update_registry(|reg| match reg.device_by_token(&token) {
        None => ("unknown", None),
        Some(device) if device.revoked => ("already", Some(device.id.clone())),
        Some(device) => {
            let id = device.id.clone();
            (
                if reg.revoke(&id, now) {
                    "revoked"
                } else {
                    "race"
                },
                Some(id),
            )
        }
    });
    let (status, body) = match outcome {
        ("unknown", _) => (
            StatusCode::UNAUTHORIZED,
            json!({
                "error": "access_denied",
                "code": AccessDeny::UnknownToken.as_str(),
                "message": access_deny_explain(AccessDeny::UnknownToken),
            }),
        ),
        ("already", Some(id)) => (
            StatusCode::OK,
            json!({ "revoked": true, "device_id": id, "already_revoked": true }),
        ),
        ("revoked", Some(id)) => (StatusCode::OK, json!({ "revoked": true, "device_id": id })),
        // 同一把锁内 `revoke` 不该失手；真失手（台账被外部改成不一致）宁可报错。
        _ => (
            StatusCode::INTERNAL_SERVER_ERROR,
            json!({ "error": "ledger_inconsistent", "message": "撤销未生效，请重试" }),
        ),
    };
    if status == StatusCode::OK && outcome.0 != "already" {
        if let Err(err) = saved {
            // 「撤销已生效」必须落盘才算数：只在内存里踢人，重启后设备又活了。
            tracing::error!(err = %err, "撤销结果落盘失败");
            return json_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                json!({ "error": "ledger_persist_failed", "message": err }),
            );
        }
    }
    json_response(status, body)
}

// ---------------------------------------------------------------------------
// 桌面侧 RPC（`node.*`）：让桌面端真的能产生/查看/撤销配对码。
// 命名对齐既有 `devices.*` 风格；REST 面归手机，RPC 面归桌面控制台（Tauri/webui
// 经 `/ws` JSON-RPC 调用）。由 `gateway::methods::dispatch` 的 `node.` 臂接入。
// ---------------------------------------------------------------------------

/// RPC `node.pairing.issue`：签发一次性配对码。
///
/// 参数：`{label?: string}`（设备展示名，缺省「手机」）、`{role?: "viewer"|"collaborator"|"operator"}`
/// 或 `{scopes?: ["observe","interact","command"]}`。
///
/// **作用域在签发时定死**，兑换路径改不了（`crate::node` 纪律 3）。缺省仍是
/// `DEFAULT_SCOPES` = 只读观察，与改动前逐字节一致 —— 既有调用方与测试不受影响。
///
/// 返回：`{ok, code, label, scopes, role, expires_in_ms}`。
pub(crate) fn rpc_issue_pairing(params: &Value) -> Result<Value, RpcError> {
    let label = params
        .get("label")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("手机")
        .to_string();

    // 作用域来源优先级：显式 scopes > role 预设 > 默认只读。
    // 两者同时给且互相矛盾时报错，不做静默取舍 —— 静默取舍会让「我明明要 operator」
    // 变成「实际拿到 viewer」，而用户在手机端要过很久才会发现。
    let explicit = params.get("scopes").and_then(Value::as_array);
    let role_arg = params.get("role").and_then(Value::as_str);
    let (scopes, role_name) = match (explicit, role_arg) {
        (Some(_), Some(_)) => {
            return Err(RpcError::new(
                "INVALID_REQUEST",
                "scopes 与 role 只能给一个（两者语义重叠，同时给无法判定以哪个为准）",
            ));
        }
        (Some(arr), None) => {
            let mut out = Vec::new();
            for v in arr {
                let Some(s) = v.as_str() else {
                    return Err(RpcError::new("INVALID_REQUEST", "scopes 必须是字符串数组"));
                };
                let Some(parsed) = NodeScope::parse(s) else {
                    return Err(RpcError::new(
                        "INVALID_REQUEST",
                        format!("未知作用域 `{s}`（可选：observe / interact / command）"),
                    ));
                };
                if !out.contains(&parsed) {
                    out.push(parsed);
                }
            }
            if out.is_empty() {
                return Err(RpcError::new("INVALID_REQUEST", "scopes 不能为空数组"));
            }
            (out, None)
        }
        (None, Some(r)) => {
            let Some(role) = node::scope_map::DeviceRole::parse(r) else {
                return Err(RpcError::new(
                    "INVALID_REQUEST",
                    format!("未知角色 `{r}`（可选：viewer / collaborator / operator）"),
                ));
            };
            (role.scopes(), Some(role.as_str()))
        }
        (None, None) => (node::DEFAULT_SCOPES.to_vec(), Some("viewer")),
    };

    let now = now_ms();
    let scopes_out: Vec<&'static str> = {
        // `issue_pairing_with_scopes` 会强制补 Observe；回包里报**实际**落库的作用域，
        // 而不是请求里的 —— 否则「请求 command 却被降级」会被 UI 当成成功。
        let mut uniq: Vec<NodeScope> = Vec::new();
        for s in &scopes {
            if !uniq.contains(s) {
                uniq.push(*s);
            }
        }
        if !uniq.contains(&NodeScope::Observe) {
            uniq.push(NodeScope::Observe);
        }
        uniq.iter().map(|s| s.as_str()).collect()
    };
    let (result, saved) =
        update_registry(|reg| reg.issue_pairing_with_scopes(&label, &scopes, now));
    match result {
        Ok(code) => {
            if let Err(err) = saved {
                tracing::error!(err = %err, "配对码台账落盘失败");
                return Err(RpcError::new("LEDGER_PERSIST_FAILED", err));
            }
            Ok(json!({
                "ok": true,
                "code": code,
                "label": label,
                "scopes": scopes_out,
                "role": role_name,
                "expires_in_ms": node::PAIRING_TTL_MILLIS,
                "issued_at_ms": now,
            }))
        }
        Err(deny) => {
            if let Err(err) = saved {
                tracing::warn!(err = %err, "签发拒绝事件未落盘");
            }
            Err(RpcError::new(
                format!("PAIRING_{}", deny.as_str().to_ascii_uppercase()),
                deny.explain(),
            ))
        }
    }
}

/// RPC `node.devices.list`：配对台账（只读，凭据字段绝不出现在返回里）。
pub(crate) fn rpc_devices_list() -> Value {
    read_registry(|reg| {
        json!({
            "ok": true,
            "devices": reg.devices().iter().map(|d| json!({
                "id": d.id,
                "label": d.label,
                "scopes": d.scopes.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
                "granted_at_ms": d.granted_ms,
                "last_seen_at_ms": d.last_seen_ms,
                "revoked": d.revoked,
                "active": !d.revoked,
            })).collect::<Vec<_>>(),
            "pending_pairings": reg
                .pairings
                .iter()
                .filter(|p| !p.redeemed)
                .count(),
        })
    })
}

/// RPC `node.device.revoke`：桌面侧撤销一台设备（按台账 id，非令牌）。
///
/// 返回 `{ok, revoked}`：`revoked:false` = 该 id 不存在或早已撤销（如实上报，
/// 与域层 `NodeRegistry::revoke` 的「重复撤销返回 false」一致，不造幂等假象——
/// 桌面 UI 知道设备本来就不在用）。
pub(crate) fn rpc_revoke_device(params: &Value) -> Result<Value, RpcError> {
    let Some(id) = params
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Err(RpcError::new("INVALID_REQUEST", "id 不可为空"));
    };
    let now = now_ms();
    let (revoked, saved) = update_registry(|reg| reg.revoke(id, now));
    if revoked {
        if let Err(err) = saved {
            tracing::error!(err = %err, "桌面侧撤销结果落盘失败");
            return Err(RpcError::new("LEDGER_PERSIST_FAILED", err));
        }
    }
    Ok(json!({ "ok": true, "revoked": revoked, "id": id }))
}

/// RPC `node.device.upgrade`：桌面侧升/降一台**已配对**设备的作用域。
///
/// # 为什么必须走桌面主令牌
///
/// [`crate::node::scope_map::device_method_policy`] 把整个 `node.*` 族对设备令牌关死，
/// 本方法因此**在类型上不可能被设备自己调用** —— 一台 `Observe` 设备无法把自己升成
/// `Command`。这正是 `NodeRegistry::upgrade` 注释里「只能由已鉴权的本机操作发起」
/// 要防的那件事：作用域分档一旦能自升，就只是装饰。
///
/// # 参数
///
/// `{id: string, role?: "viewer"|"collaborator"|"operator"}` 或
/// `{id: string, scopes?: ["observe", ...]}`（两者互斥，同 `node.pairing.issue`）。
///
/// # 返回
///
/// `{ok, upgraded, id, scopes, role}`。`upgraded:false` = 该 id 不存在或已撤销
/// （如实上报，不造幂等假象）。
pub(crate) fn rpc_upgrade_device(params: &Value) -> Result<Value, RpcError> {
    let Some(id) = params
        .get("id")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    else {
        return Err(RpcError::new("INVALID_REQUEST", "id 不可为空"));
    };

    let explicit = params.get("scopes").and_then(Value::as_array);
    let role_arg = params.get("role").and_then(Value::as_str);
    let (scopes, role_name) = match (explicit, role_arg) {
        (Some(_), Some(_)) => {
            return Err(RpcError::new(
                "INVALID_REQUEST",
                "scopes 与 role 只能给一个（两者语义重叠，同时给无法判定以哪个为准）",
            ));
        }
        (Some(arr), None) => {
            let mut out = Vec::new();
            for v in arr {
                let Some(s) = v.as_str() else {
                    return Err(RpcError::new("INVALID_REQUEST", "scopes 必须是字符串数组"));
                };
                let Some(parsed) = NodeScope::parse(s) else {
                    return Err(RpcError::new(
                        "INVALID_REQUEST",
                        format!("未知作用域 `{s}`（可选：observe / interact / command）"),
                    ));
                };
                if !out.contains(&parsed) {
                    out.push(parsed);
                }
            }
            if out.is_empty() {
                return Err(RpcError::new("INVALID_REQUEST", "scopes 不能为空数组"));
            }
            (out, None)
        }
        (None, Some(r)) => {
            let Some(role) = node::scope_map::DeviceRole::parse(r) else {
                return Err(RpcError::new(
                    "INVALID_REQUEST",
                    format!("未知角色 `{r}`（可选：viewer / collaborator / operator）"),
                ));
            };
            (role.scopes(), Some(role.as_str()))
        }
        (None, None) => {
            return Err(RpcError::new(
                "INVALID_REQUEST",
                "必须给 role 或 scopes（不给无法判定要升到哪一档）",
            ));
        }
    };

    let now = now_ms();
    let (upgraded, saved) = update_registry(|reg| reg.upgrade(id, &scopes, now));
    if upgraded {
        if let Err(err) = saved {
            tracing::error!(err = %err, "设备作用域升级结果落盘失败");
            return Err(RpcError::new("LEDGER_PERSIST_FAILED", err));
        }
    }
    // 回包里的 scopes 从**台账**读，不回显请求值：`upgrade` 会强制补 Observe，
    // 且 `upgraded:false` 时设备行根本没变 —— 回显请求值会让 UI 在失败时显示一个
    // 从未生效的作用域。
    let actual: Vec<&'static str> = read_registry(|reg| {
        reg.devices()
            .iter()
            .find(|d| d.id == id)
            .map(|d| d.scopes.iter().map(|s| s.as_str()).collect())
            .unwrap_or_default()
    });
    Ok(json!({
        "ok": true,
        "upgraded": upgraded,
        "id": id,
        "scopes": actual,
        "role": role_name,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::envelope::{Envelope, EventType};
    use crate::gateway::server::{build_router, GatewayState};
    use crate::persistence::config::Config;
    use std::sync::Arc;
    use std::time::Instant;

    fn isolated_dir() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "marguerite-phone-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn test_state() -> Arc<GatewayState> {
        // 假的 webui 产物目录：`GET /phone`（probe）复用控制台入口，需要 index.html。
        let webui_dir =
            std::env::temp_dir().join(format!("marguerite-phone-dist-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&webui_dir).unwrap();
        std::fs::write(
            webui_dir.join("index.html"),
            "<!doctype html><html><head><title>t</title></head><body><div id=\"app\"></div></body></html>",
        )
        .unwrap();
        let bucket = crate::gateway::rate_limit::BucketConfig::new(240, 40.0);
        Arc::new(GatewayState {
            config: Config::default(),
            bus: crate::events::EventBus::default(),
            token: "gateway-master-token".to_string(),
            started_at: Instant::now(),
            webui_dir,
            rate_limiter: Arc::new(crate::gateway::rate_limit::RateLimiter::new(bucket, bucket)),
            rate_limit_enabled: false,
        })
    }

    async fn spawn_gateway(state: Arc<GatewayState>) -> std::net::SocketAddr {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, build_router(state)).await.unwrap();
        });
        addr
    }

    /// 模拟 Net.kt `Http.call`：POST + `Authorization: Bearer` + 可选 JSON body。
    async fn phone_call(
        addr: std::net::SocketAddr,
        method: &str,
        path: &str,
        bearer: Option<&str>,
        body: Option<&str>,
    ) -> (u16, Value, String) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
        let body = body.unwrap_or("");
        let auth = match bearer {
            Some(token) => format!("Authorization: Bearer {token}\r\n"),
            None => String::new(),
        };
        let req = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n\
             Content-Type: application/json\r\n{auth}\
             Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(req.as_bytes()).await.unwrap();
        let mut buf = Vec::new();
        stream.read_to_end(&mut buf).await.unwrap();
        let raw = String::from_utf8_lossy(&buf).to_string();
        let status: u16 = raw
            .split_whitespace()
            .nth(1)
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let json = raw
            .split_once("\r\n\r\n")
            .and_then(|(_, rest)| serde_json::from_str::<Value>(rest).ok())
            .unwrap_or(Value::Null);
        (status, json, raw)
    }

    /// 端到端全流程（任务 #14 的主验收）：桌面 RPC 出码 → 手机 redeem →
    /// progress（空 → 有）→ revoke（幂等）→ 撤销后 progress 401。
    /// 字段名逐一对照 Net.kt 的解析点。
    #[tokio::test]
    async fn phone_pairing_full_flow_over_http() {
        let _serial = crate::tests::test_serialization::lock().await;
        let dir = isolated_dir();
        Config::set_config_dir_override(dir.clone());
        let state = test_state();
        let addr = spawn_gateway(Arc::clone(&state)).await;

        // ① 桌面侧：RPC `node.pairing.issue` 真的产生配对码（Net.kt 侧对应「桌面上出码」）。
        let issued = methods_dispatch_node("node.pairing.issue", json!({ "label": "我的手机" }))
            .await
            .expect("桌面必须能签发配对码");
        let code = issued["code"].as_str().unwrap_or("").to_string();
        assert_eq!(code.len(), node::PAIRING_CODE_LEN, "6 位码：{issued}");
        assert_eq!(issued["scopes"][0], "observe", "新配对固定只读");
        assert_eq!(issued["expires_in_ms"], node::PAIRING_TTL_MILLIS);

        // ② 手机兑换：POST /api/phone/redeem，Bearer=配对码，无 body（Net.kt:119）。
        let (status, body, raw) =
            phone_call(addr, "POST", "/api/phone/redeem", Some(&code), None).await;
        assert_eq!(status, 200, "redeem 应 200: {raw}");
        let token = body["token"].as_str().unwrap_or("").to_string(); // Net.kt:121
        assert_eq!(token.len(), 43, "网关同款 32 字节 base64url：{body}");
        let device_id = body["device_id"].as_str().unwrap_or("").to_string();
        assert!(!device_id.is_empty());
        // 台账此刻已落盘：兑换不依赖进程内状态（重启后令牌仍应可鉴权）。
        assert_eq!(node::load_registry().active_device_count(), 1);

        // ③ 没有任何运行事件 → progress 为 null（Net.kt:130 的 optJSONObject null 分支）。
        let (status, body, raw) =
            phone_call(addr, "POST", "/api/phone/progress", Some(&token), None).await;
        assert_eq!(status, 200, "progress 应 200: {raw}");
        assert!(body["progress"].is_null(), "无产出必须如实 null: {body}");

        // ④ 模拟在跑的任务：progress.state/step/total/percent 与 Net.kt:131 逐字段对齐。
        let mut env = Envelope::new(
            EventType::Progress,
            json!({ "phase": "generate", "step": 2, "stepsTotal": 5, "percent": 40.0, "detail": "生成第 2/5 页" }),
            "agent:main:webchat:phone-flow-probe",
        );
        // 时间戳推到未来：并发测试也会 observe，必须让本会话稳居「最新」。
        env.ts = chrono::Utc::now() + chrono::Duration::seconds(3600);
        run_registry::observe(&env);
        let (status, body, raw) =
            phone_call(addr, "POST", "/api/phone/progress", Some(&token), None).await;
        assert_eq!(status, 200, "{raw}");
        let p = &body["progress"];
        assert_eq!(p["state"].as_str().unwrap_or(""), "运行中", "{p}");
        assert_eq!(p["step"], 2, "字段名必须是 step（Net.kt:131）: {p}");
        assert_eq!(p["total"], 5, "字段名必须是 total（不是 stepsTotal）: {p}");
        assert_eq!(p["percent"], 40, "percent 取整数: {p}");
        run_registry::forget("agent:main:webchat:phone-flow-probe");

        // ⑤ 撤销（Net.kt:137-139）：200 + revoked:true。
        let (status, body, raw) =
            phone_call(addr, "POST", "/api/phone/revoke", Some(&token), None).await;
        assert_eq!(status, 200, "revoke 应 200: {raw}");
        assert_eq!(
            body["revoked"], true,
            "Net.kt:139 要布尔 revoked=true: {body}"
        );

        // ⑥ 幂等：第二次撤销同一台仍 200 revoked:true。
        let (status, body, raw) =
            phone_call(addr, "POST", "/api/phone/revoke", Some(&token), None).await;
        assert_eq!(status, 200, "重复撤销必须幂等: {raw}");
        assert_eq!(body["revoked"], true, "{body}");
        assert_eq!(body["already_revoked"], true);

        // ⑦ 撤销后 progress → 401（Net.kt:107-110：清本地令牌并引导重新配对）。
        let (status, body, raw) =
            phone_call(addr, "POST", "/api/phone/progress", Some(&token), None).await;
        assert_eq!(status, 401, "撤销后的令牌必须 401: {raw}");
        assert_eq!(body["code"], "revoked", "{body}");

        // ⑧ 同一配对码重放 → 409 already_redeemed（不是「打错」，引导换新码）。
        let (status, body, raw) =
            phone_call(addr, "POST", "/api/phone/redeem", Some(&code), None).await;
        assert_eq!(status, 409, "一次性码重放必须 409: {raw}");
        assert_eq!(body["code"], "already_redeemed", "{body}");

        // ⑨ probe：GET /phone 只要可达（Net.kt:111-116 断言 200，不解析 body）。
        let (status, _, _) = phone_call(addr, "GET", "/phone", None, None).await;
        assert_eq!(status, 200, "GET /phone 必须可达（复用控制台入口）");

        std::fs::remove_dir_all(&dir).ok();
        let _ = std::fs::remove_dir_all(&state.webui_dir);
    }

    /// 经异步分派入口调 node.*（同时验证 methods.rs 的接线真实存在）。
    async fn methods_dispatch_node(method: &str, params: Value) -> Result<Value, RpcError> {
        let ctx = crate::gateway::methods::GatewayContext {
            config: Config::default(),
            token: "master".to_string(),
            started_at: Instant::now(),
            bus: Arc::new(crate::events::EventBus::default()),
        };
        crate::gateway::methods::dispatch(&ctx, method, params).await
    }

    /// 失败面 fail-closed：缺凭据/错码/未知令牌/主令牌越权，全部明确拒绝；
    /// 且 `POST /api/phone/*` 绝不落进侧车通配代理（没有这些路由时是 501）。
    #[tokio::test]
    async fn phone_endpoints_fail_closed_without_valid_credentials() {
        let _serial = crate::tests::test_serialization::lock().await;
        let dir = isolated_dir();
        Config::set_config_dir_override(dir.clone());
        let state = test_state();
        let addr = spawn_gateway(Arc::clone(&state)).await;

        // 缺 Authorization → 401（三条一致）。
        for path in [
            "/api/phone/redeem",
            "/api/phone/progress",
            "/api/phone/revoke",
        ] {
            let (status, body, raw) = phone_call(addr, "POST", path, None, None).await;
            assert_eq!(status, 401, "{path} 缺凭据必须 401: {raw}");
            assert_eq!(body["error"], "missing_credential", "{body}");
        }

        // 未知配对码 → 401 unknown（与「已用过」区分，Net.kt 侧都引导重新拿码）。
        let (status, body, _) =
            phone_call(addr, "POST", "/api/phone/redeem", Some("ZZZZZZ"), None).await;
        assert_eq!(status, 401);
        assert_eq!(body["code"], "unknown", "{body}");

        // 网关主令牌不是配对码，也不是设备令牌：两条都 401（整机凭据不得驱动逐设备通道）。
        let (status, _, _) = phone_call(
            addr,
            "POST",
            "/api/phone/redeem",
            Some("gateway-master-token"),
            None,
        )
        .await;
        assert_eq!(status, 401, "主令牌不得当配对码用");
        let (status, body, _) = phone_call(
            addr,
            "POST",
            "/api/phone/progress",
            Some("gateway-master-token"),
            None,
        )
        .await;
        assert_eq!(status, 401, "主令牌不得读设备通道进度");
        assert_eq!(body["code"], "unknown_token", "{body}");

        // 方法必须 POST：GET 不允许（防止把撤销当可缓存的读操作）。
        let (status, _, _) = phone_call(addr, "GET", "/api/phone/revoke", Some("x"), None).await;
        assert_eq!(status, StatusCode::METHOD_NOT_ALLOWED.as_u16());

        std::fs::remove_dir_all(&dir).ok();
        let _ = std::fs::remove_dir_all(&state.webui_dir);
    }

    /// 桌面侧 RPC 台账视图与撤销：issue → devices.list 可见 → device.revoke 生效，
    /// 撤销行留在台账（占历史不占名额，与 node 域一致）。
    #[tokio::test]
    async fn node_rpc_ledger_issue_list_revoke() {
        let _serial = crate::tests::test_serialization::lock().await;
        let dir = isolated_dir();
        Config::set_config_dir_override(dir.clone());

        let issued = methods_dispatch_node("node.pairing.issue", json!({ "label": "平板" }))
            .await
            .expect("签发应成功");
        let code = issued["code"].as_str().unwrap().to_string();
        let (grant, saved) = update_registry(|reg| reg.redeem(&code, "平板", now_ms()));
        saved.expect("测试目录落盘成功");
        let device_id = grant.expect("兑换成功").device.id.clone();

        let list = rpc_devices_list();
        assert_eq!(list["devices"].as_array().map(Vec::len), Some(1), "{list}");
        assert_eq!(list["devices"][0]["id"], device_id);
        assert_eq!(list["devices"][0]["active"], true);
        // 凭据字段绝不出现在 RPC 台账视图（明文与哈希都不行）。
        let dump = list.to_string();
        assert!(!dump.contains("token_hash"), "不得回显令牌哈希");

        let revoked = methods_dispatch_node("node.device.revoke", json!({ "id": device_id }))
            .await
            .expect("桌面侧撤销应成功");
        assert_eq!(revoked["revoked"], true, "{revoked}");
        let after = rpc_devices_list();
        assert_eq!(after["devices"][0]["revoked"], true);
        assert_eq!(after["devices"][0]["active"], false);

        // 撤销后再点一次：如实 false（桌面 UI 提示「本来就不在用」，不造幂等假象）。
        let again = methods_dispatch_node("node.device.revoke", json!({ "id": device_id }))
            .await
            .expect("重复撤销不报错，只报 revoked:false");
        assert_eq!(again["revoked"], false, "{again}");

        // 空 id 明确拒绝。
        let bad = methods_dispatch_node("node.device.revoke", json!({ "id": "  " })).await;
        assert_eq!(bad.unwrap_err().code, "INVALID_REQUEST");

        std::fs::remove_dir_all(&dir).ok();
    }

    /// 状态码映射与 progress 视图：纯函数级断言，兜住 Net.kt 分支语义。
    #[test]
    fn deny_status_mapping_matches_net_kt_branches() {
        assert_eq!(
            pairing_deny_status(PairingDeny::Unknown),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            pairing_deny_status(PairingDeny::AlreadyRedeemed),
            StatusCode::CONFLICT
        );
        assert_eq!(
            pairing_deny_status(PairingDeny::QueueFull),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            access_deny_status(AccessDeny::Revoked),
            StatusCode::UNAUTHORIZED
        );
        assert_eq!(
            access_deny_status(AccessDeny::ScopeMissing),
            StatusCode::FORBIDDEN
        );
    }

    #[test]
    fn progress_view_matches_net_kt_field_names() {
        let snap = json!({
            "session": "s", "lastEventAtMs": 123, "lastKind": "tool",
            "step": 3u64, "stepsTotal": 7u64, "percent": 42.6, "phase": "x", "detail": null,
            "terminal": "done",
        });
        let view = progress_view(Some(snap));
        // 终态优先于 lastKind。
        assert_eq!(view["state"], "已完成");
        assert_eq!(view["step"], 3);
        assert_eq!(view["total"], 7, "对外字段名是 total（Net.kt:131）");
        assert_eq!(view["percent"], 43, "浮点取整上报");
        assert!(
            view["detail"].is_null(),
            "没有 detail 就如实 null，不编空串"
        );
        assert!(
            progress_view(None).is_null(),
            "无快照 = JSON null，不是空对象"
        );
    }

    /// 凭据提取只认 Authorization: Bearer；`?token=` 宽松通道（主令牌 REST 用的）
    /// 在这里必须无效——配对码/设备令牌不得从 URL 进出。
    #[test]
    fn bearer_extraction_is_header_only() {
        use axum::http::HeaderValue;
        let mut headers = HeaderMap::new();
        assert!(bearer(&headers).is_none());
        headers.insert(
            header::AUTHORIZATION,
            HeaderValue::from_static("Bearer abc123"),
        );
        assert_eq!(bearer(&headers).as_deref(), Some("abc123"));
        headers.insert(
            header::AUTHORIZATION,
            HeaderValue::from_static("Bearer   spaced  "),
        );
        assert_eq!(bearer(&headers).as_deref(), Some("spaced"));
        headers.insert(
            header::AUTHORIZATION,
            HeaderValue::from_static("Basic notbearer"),
        );
        assert_eq!(bearer(&headers), None);
        // x-marguerite-token 是主令牌 REST 面的头，这里不采认。
        let mut alt = HeaderMap::new();
        alt.insert(
            crate::gateway::auth::TOKEN_HEADER,
            HeaderValue::from_static("pairing-from-custom-header"),
        );
        assert_eq!(bearer(&alt), None);
    }

    // -----------------------------------------------------------------------
    // P0（OPC 遥控链路）验收：设备令牌过 `/ws`，逐方法按 NodeScope 判定。
    //
    // 这组用例同时是设计文档 §5 P0 判据的机械载体：每条正例都配一条负例，
    // 且负例断言的是**错误码**而不只是「失败了」—— 401 与 403 在手机端
    // `Net.kt` 的分支语义完全不同（前者清本地令牌并引导重新配对，后者只报失败），
    // 判错码就是判客户端会不会做出错误动作。
    // -----------------------------------------------------------------------

    /// 用给定令牌做 `/ws` 握手，返回 (握手结果 JSON, 已完成握手的 WS 流)。
    async fn ws_handshake_with(
        addr: std::net::SocketAddr,
        token: &str,
    ) -> (
        Value,
        tokio_tungstenite::WebSocketStream<
            tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
        >,
    ) {
        use futures_util::{SinkExt, StreamExt};
        let url = format!("ws://{addr}/ws");
        let (mut ws, _) = tokio_tungstenite::connect_async(url).await.unwrap();
        // 先吃掉 challenge 事件帧。
        let _challenge = ws.next().await.unwrap().unwrap();
        ws.send(tokio_tungstenite::tungstenite::Message::Text(format!(
            r#"{{"type":"req","id":"c1","method":"connect","params":{{"minProtocol":3,"maxProtocol":3,"auth":{{"token":"{token}"}}}}}}"#
        )))
        .await
        .unwrap();
        let raw = ws.next().await.unwrap().unwrap();
        let v: Value = serde_json::from_str(raw.to_text().unwrap()).unwrap();
        (v, ws)
    }

    /// 发一条业务 req 并读回**同一 id** 的 res（跳过事件帧与无关 res）。
    async fn ws_call(
        ws: &mut tokio_tungstenite::WebSocketStream<
            tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
        >,
        id: &str,
        method: &str,
        params: Value,
    ) -> Value {
        use futures_util::{SinkExt, StreamExt};
        let frame = json!({
            "type": "req",
            "id": id,
            "method": method,
            "params": params,
        });
        ws.send(tokio_tungstenite::tungstenite::Message::Text(
            frame.to_string(),
        ))
        .await
        .unwrap();
        for _ in 0..64 {
            let Some(Ok(msg)) = ws.next().await else {
                break;
            };
            let Ok(v) = serde_json::from_str::<Value>(msg.to_text().unwrap_or("{}")) else {
                continue;
            };
            if v["type"] == "res" && v["id"] == id {
                return v;
            }
        }
        panic!("等了 64 帧仍没拿到 id={id} 的响应（method={method}）");
    }

    /// P0 主验收：只读设备 → 越权方法 403 + SCOPE_MISSING；升级后可调；撤销后握手 401。
    #[tokio::test]
    async fn p0_device_token_scope_enforced_over_ws() {
        let _serial = crate::tests::test_serialization::lock().await;
        let dir = isolated_dir();
        Config::set_config_dir_override(dir.clone());
        let state = test_state();
        let addr = spawn_gateway(Arc::clone(&state)).await;

        // ① 桌面签发 viewer 配对码（只读）。
        let issued = methods_dispatch_node(
            "node.pairing.issue",
            json!({ "label": "P0 手机", "role": "viewer" }),
        )
        .await
        .expect("桌面必须能签发配对码");
        assert_eq!(issued["role"], "viewer", "{issued}");
        assert_eq!(
            issued["scopes"][0], "observe",
            "viewer 只给 observe: {issued}"
        );
        let code = issued["code"].as_str().unwrap_or("").to_string();

        // ② 手机兑换拿设备令牌。
        let (status, body, raw) =
            phone_call(addr, "POST", "/api/phone/redeem", Some(&code), None).await;
        assert_eq!(status, 200, "redeem 应 200: {raw}");
        let token = body["token"].as_str().unwrap_or("").to_string();
        let device_id = body["device_id"].as_str().unwrap_or("").to_string();
        assert!(!token.is_empty() && !device_id.is_empty(), "{body}");

        // ③ 设备令牌握手**必须成功**（P0 之前这里是 UNAUTHORIZED）。
        let (hello, mut ws) = ws_handshake_with(addr, &token).await;
        assert_eq!(
            hello["ok"], true,
            "设备令牌必须能进 /ws（P0 修复前是 UNAUTHORIZED）: {hello}"
        );
        // ③b 身份必须如实：设备连接不得拿到本地 owner 的 principal，
        //     否则手机端无法做角色分级，还会误以为自己是 owner。
        assert_eq!(
            hello["auth"]["principal"]["isOwner"], false,
            "设备令牌不得声称 isOwner: {hello}"
        );
        assert_eq!(hello["auth"]["principal"]["kind"], "device", "{hello}");
        assert_eq!(
            hello["auth"]["principal"]["deviceId"],
            device_id.as_str(),
            "{hello}"
        );
        assert_eq!(
            hello["auth"]["principal"]["scopes"],
            json!(["observe"]),
            "viewer 的 scopes 必须如实回报 observe: {hello}"
        );

        // ④ 只读方法可达（手机端 GatewayRpc 现在就在调这些）。
        let r = ws_call(&mut ws, "s1", "skills.list", json!({})).await;
        assert_eq!(r["ok"], true, "Observe 档必须能拉只读列表: {r}");

        // ⑤ 负例：`chat.send` 需要 Interact，viewer 只有 Observe。
        //    必须是 **SCOPE_MISSING**，不是 UNAUTHORIZED —— 后者会让手机端清掉本地令牌
        //    并引导重新配对，而重新配对对「作用域不足」毫无用处。
        let r = ws_call(&mut ws, "s2", "chat.send", json!({ "message": "hi" })).await;
        assert_eq!(r["ok"], false, "越权必须被拒: {r}");
        assert_eq!(
            r["error"]["code"], "SCOPE_MISSING",
            "必须是 SCOPE_MISSING（不是 UNAUTHORIZED）: {r}"
        );

        // ⑥ 负例：治理面整族对设备关闭——设备不能自己升自己。
        let r = ws_call(
            &mut ws,
            "s3",
            "node.device.upgrade",
            json!({ "id": device_id, "role": "operator" }),
        )
        .await;
        assert_eq!(r["ok"], false, "设备令牌绝不能自升作用域: {r}");
        assert_eq!(
            r["error"]["code"], "DEVICE_METHOD_NOT_ALLOWED",
            "治理面拒绝码: {r}"
        );

        // ⑦ 负例：未登记方法默认拒绝（fail-closed），不回落到最低作用域。
        let r = ws_call(&mut ws, "s4", "some.unregistered.method", json!({})).await;
        assert_eq!(r["ok"], false, "未登记方法必须拒绝: {r}");
        assert_eq!(r["error"]["code"], "DEVICE_METHOD_NOT_ALLOWED", "{r}");

        // ⑧ 桌面侧升级到 operator（主令牌 RPC，不经设备连接）。
        let up = methods_dispatch_node(
            "node.device.upgrade",
            json!({ "id": device_id, "role": "operator" }),
        )
        .await
        .expect("桌面必须能升级作用域");
        assert_eq!(up["ok"], true, "{up}");
        assert_eq!(up["upgraded"], true, "{up}");
        let scopes: Vec<&str> = up["scopes"]
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_str()).collect())
            .unwrap_or_default();
        assert!(scopes.contains(&"command"), "升级后必须含 command: {up}");

        // ⑨ 升级后**同一条连接**立刻放行（判定每次重读台账，不依赖握手快照）。
        let r = ws_call(&mut ws, "s5", "chat.send", json!({ "message": "hi" })).await;
        assert_ne!(
            r["error"]["code"], "SCOPE_MISSING",
            "升级后不应再报作用域缺失: {r}"
        );

        // ⑩ 负例：撤销后同一令牌**握手**必须 401（手机端据此清令牌重新配对）。
        let rev = methods_dispatch_node("node.device.revoke", json!({ "id": device_id }))
            .await
            .expect("桌面必须能撤销");
        assert_eq!(rev["revoked"], true, "{rev}");
        drop(ws);
        let (hello2, _ws2) = ws_handshake_with(addr, &token).await;
        assert_eq!(hello2["ok"], false, "撤销后握手必须被拒: {hello2}");
        assert_eq!(
            hello2["error"]["code"], "UNAUTHORIZED",
            "撤销后必须是 UNAUTHORIZED（引导重新配对）: {hello2}"
        );

        std::fs::remove_dir_all(&dir).ok();
        let _ = std::fs::remove_dir_all(&state.webui_dir);
    }

    /// `node.pairing.issue` / `node.device.upgrade` 的参数校验：互斥参数与未知取值必须响亮拒绝。
    #[tokio::test]
    async fn p0_pairing_and_upgrade_reject_ambiguous_or_unknown_scope_args() {
        let _serial = crate::tests::test_serialization::lock().await;
        let dir = isolated_dir();
        Config::set_config_dir_override(dir.clone());

        // scopes 与 role 同时给 → 拒绝（不做静默取舍）。
        let e = methods_dispatch_node(
            "node.pairing.issue",
            json!({ "label": "x", "role": "operator", "scopes": ["observe"] }),
        )
        .await
        .expect_err("互斥参数必须报错");
        assert_eq!(e.code, "INVALID_REQUEST", "{e:?}");

        // 未知 role → 拒绝。
        let e = methods_dispatch_node("node.pairing.issue", json!({ "role": "root" }))
            .await
            .expect_err("未知角色必须报错");
        assert_eq!(e.code, "INVALID_REQUEST", "{e:?}");

        // 未知 scope → 拒绝。
        let e = methods_dispatch_node("node.pairing.issue", json!({ "scopes": ["root"] }))
            .await
            .expect_err("未知作用域必须报错");
        assert_eq!(e.code, "INVALID_REQUEST", "{e:?}");

        // upgrade 不给 role 也不给 scopes → 拒绝（无法判定要升到哪一档）。
        let issued = methods_dispatch_node("node.pairing.issue", json!({ "label": "y" }))
            .await
            .expect("签发应成功");
        let code = issued["code"].as_str().unwrap_or("").to_string();
        let reg = node::load_registry();
        drop(reg);
        // 兑换一次以产生 device id（upgrade 只对已配对设备生效）。
        let (status, body, raw) = phone_call_raw_redeem(&code);
        assert_eq!(status, 200, "{raw}");
        let device_id = body["device_id"].as_str().unwrap_or("").to_string();
        let e = methods_dispatch_node("node.device.upgrade", json!({ "id": device_id }))
            .await
            .expect_err("不给 role/scopes 必须报错");
        assert_eq!(e.code, "INVALID_REQUEST", "{e:?}");

        // 升级一台不存在的设备 → upgraded:false（如实上报，不造幂等假象）。
        let r = methods_dispatch_node(
            "node.device.upgrade",
            json!({ "id": "no-such-device", "role": "operator" }),
        )
        .await
        .expect("不存在的设备不应报错，只报 false");
        assert_eq!(r["upgraded"], false, "{r}");

        std::fs::remove_dir_all(&dir).ok();
    }

    /// 兑换一次配对码（不经 HTTP，直接走域层）——参数校验用例只需要 device id。
    fn phone_call_raw_redeem(code: &str) -> (u16, Value, String) {
        let mut reg = node::load_registry();
        let now = now_ms();
        match reg.redeem(code, "p0-test-device", now) {
            Ok(grant) => {
                node::save_registry(&reg).expect("台账落盘");
                (200, json!({ "device_id": grant.device.id }), String::new())
            }
            Err(d) => (400, json!({ "code": d.as_str() }), d.explain().to_string()),
        }
    }
}
