//! 蓝图门（W2）：复杂 / 创意任务先有已批准蓝图，才允许进入执行。
//!
//! 设计要点（对齐 docs/agent-engineering-construction-report.md W2）：
//! - [`analyze`]（`blueprint.analyze`）用确定性启发式判定任务是否需要蓝图：
//!   复杂（多步骤 / 长描述）或创意（创作 / 设计 / 方案类关键词）→ 需要；
//!   该会话没有已批准蓝图时返回 `blueprint_required=true`（错误码
//!   `blueprint_required`），编排层据此把任务挡在执行之前；
//! - [`draft`]（`blueprint.draft`）生成确定性的蓝图骨架（目标 / 步骤 / 约束 /
//!   验收标准 / 风险），供人工编辑后走审批；
//! - 状态机：`draft →（approve）approved /（reject）rejected /（revise）draft@v+1`；
//!   已批准蓝图被 revise 后立即失效回到 draft —— 「批准」不覆盖后续改版。
//!
//! 台账为进程内有界表（[`MAX_BLUEPRINTS`]），全部规则离线确定性，可单测。

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

/// 台账容量上限：超出时淘汰最旧的已终态（approved/rejected）蓝图。
pub const MAX_BLUEPRINTS: usize = 128;

/// 蓝图状态机。
pub const STATUS_DRAFT: &str = "draft";
pub const STATUS_APPROVED: &str = "approved";
pub const STATUS_REJECTED: &str = "rejected";
pub const STATUS_NEEDS_REVISION: &str = "needs_revision";

/// 任务复杂度的确定性启发式阈值：描述超过该字符数视为复杂任务。
pub const COMPLEX_TASK_MIN_CHARS: usize = 80;

/// 创意类关键词（出现即按创意任务处理，需要蓝图先审方案方向）。
const CREATIVE_MARKERS: &[&str] = &[
    "创作",
    "设计",
    "方案",
    "海报",
    "故事",
    "小说",
    "文案",
    "海报图",
    "logo",
    "Logo",
    "网站",
    "网页",
    "PPT",
    "ppt",
    "演示",
    "插画",
    "原型",
    "策划",
    "脚本",
    "剧本",
];

/// 复杂类信号：步骤连接词 / 显式编号（出现 ≥2 处视为多步任务）。
const COMPLEX_MARKERS: &[&str] = &["然后", "接着", "再", "之后", "最后", "同时", "；", ";"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlueprintStep {
    pub title: String,
    pub detail: String,
}

/// 一份任务蓝图（含版本与状态机）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Blueprint {
    pub id: String,
    pub session: String,
    /// 原始任务描述（analyze/draft 的输入）。
    pub task: String,
    /// complex / creative / simple
    pub kind: String,
    /// draft / approved / rejected / needs_revision
    pub status: String,
    /// 语义版本（每次 revise +1；已批准蓝图 revise 后回 draft 并失效）。
    pub version: u32,
    pub goal: String,
    pub steps: Vec<BlueprintStep>,
    pub constraints: Vec<String>,
    pub acceptance: Vec<String>,
    pub risks: Vec<String>,
    pub created_at_ms: u64,
    pub decided_at_ms: Option<u64>,
    /// approve/reject/revise 的操作者标注（可空）。
    pub decided_by: Option<String>,
    pub revision_note: Option<String>,
}

impl Blueprint {
    pub fn to_json(&self) -> Value {
        serde_json::to_value(self).unwrap_or_else(|_| json!({}))
    }

    /// 是否处于「已批准且未失效」状态（蓝图门放行的唯一条件）。
    pub fn is_approved(&self) -> bool {
        self.status == STATUS_APPROVED
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 进程内蓝图台账（BTreeMap 按 id 有序；[`MAX_BLUEPRINTS`] 有界）。
static BLUEPRINTS: Mutex<BTreeMap<String, Blueprint>> = Mutex::new(BTreeMap::new());

fn blueprints() -> std::sync::MutexGuard<'static, BTreeMap<String, Blueprint>> {
    BLUEPRINTS.lock().unwrap_or_else(|e| e.into_inner())
}

/// 淘汰最旧的已终态蓝图；没有已终态时淘汰最旧一条（保证有界）。
fn evict_oldest(map: &mut BTreeMap<String, Blueprint>) {
    let victim = map
        .values()
        .min_by_key(|b| {
            let terminal = u8::from(b.status == STATUS_APPROVED || b.status == STATUS_REJECTED);
            (terminal, b.created_at_ms)
        })
        .map(|b| b.id.clone());
    if let Some(id) = victim {
        map.remove(&id);
    }
}

/// 参数读取：字符串字段。
fn param_str(params: &Value, key: &str) -> Option<String> {
    params
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// 确定性任务分类：creative > complex > simple（创意优先于复杂，先审方向）。
pub fn classify_task(task: &str) -> &'static str {
    let task = task.trim();
    if CREATIVE_MARKERS.iter().any(|m| task.contains(m)) {
        return "creative";
    }
    if task.chars().count() >= COMPLEX_TASK_MIN_CHARS {
        return "complex";
    }
    let multi_step = COMPLEX_MARKERS.iter().filter(|m| task.contains(*m)).count();
    if multi_step >= 2 {
        return "complex";
    }
    "simple"
}

/// 蓝图门判定：该会话是否存在对当前任务仍然有效的已批准蓝图。
///
/// 有效 = 同会话内存在 `status=approved` 的蓝图（同会话多蓝图取最新批准者）。
/// 返回 `(requires_blueprint, has_approved, latest blueprint json or null)`。
fn gate_state(session: &str, task: &str) -> (bool, bool, Option<Value>) {
    let kind = classify_task(task);
    let requires = kind != "simple";
    let approved = blueprints()
        .values()
        .filter(|b| !session.is_empty() && b.session == session && b.is_approved())
        .max_by_key(|b| b.decided_at_ms.unwrap_or(b.created_at_ms))
        .map(Blueprint::to_json);
    (requires, approved.is_some(), approved)
}

/// 从任务描述拆出确定性步骤：按「然后 / 接着 / 之后 / 最后 / ；/ ; / 换行」切段，
/// 每段一个步骤；切不出多段时给默认三步（调研 → 实现 → 验证）。
fn steps_from_task(task: &str) -> Vec<BlueprintStep> {
    let normalized = task.replace(['；', ';', '\n'], "|然后|");
    let segments: Vec<&str> = normalized
        .split("|然后|")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if segments.len() >= 2 {
        return segments
            .into_iter()
            .enumerate()
            .map(|(i, s)| BlueprintStep {
                title: format!("步骤 {}", i + 1),
                detail: s.to_string(),
            })
            .collect();
    }
    vec![
        BlueprintStep {
            title: "步骤 1".to_string(),
            detail: "澄清目标与约束，确认交付物形态".to_string(),
        },
        BlueprintStep {
            title: "步骤 2".to_string(),
            detail: "按方案实现主体内容".to_string(),
        },
        BlueprintStep {
            title: "步骤 3".to_string(),
            detail: "验证与自检（测试 / 门禁 / 人工验收）".to_string(),
        },
    ]
}

/// `blueprint.analyze`：判定任务是否需要蓝图、当前是否已放行。
///
/// 需要 + 未放行 → `ok:false, code:"blueprint_required"`（编排层据此挡执行），
/// 但同时给出 `blueprint` 字段说明如何补（draft → approve）。
pub fn rpc_analyze(params: &Value) -> Value {
    let Some(task) = param_str(params, "task") else {
        return json!({ "ok": false, "error": "task 不能为空" });
    };
    let session = param_str(params, "session").unwrap_or_default();
    let kind = classify_task(&task);
    let (requires, has_approved, approved) = gate_state(&session, &task);
    if !requires {
        return json!({
            "ok": true,
            "kind": kind,
            "blueprintRequired": false,
            "approved": false,
        });
    }
    if has_approved {
        return json!({
            "ok": true,
            "kind": kind,
            "blueprintRequired": true,
            "approved": true,
            "blueprint": approved,
        });
    }
    json!({
        "ok": false,
        "code": "blueprint_required",
        "error": "复杂/创意任务需要先有已批准蓝图（blueprint.draft → 人工审批 → blueprint.approve）",
        "kind": kind,
        "blueprintRequired": true,
        "approved": false,
    })
}

/// `blueprint.draft`：为任务生成确定性蓝图骨架（状态 draft，待人工审批）。
pub fn rpc_draft(params: &Value) -> Value {
    let Some(task) = param_str(params, "task") else {
        return json!({ "ok": false, "error": "task 不能为空" });
    };
    let session = param_str(params, "session").unwrap_or_default();
    let kind = classify_task(&task);
    let steps = steps_from_task(&task);
    let risks = match kind {
        "creative" => vec![
            "方向性偏差：创意任务先审方向再动手，避免整批返工".to_string(),
            "验收主观：必须带人工验收标准".to_string(),
        ],
        "complex" => vec![
            "步骤间依赖：并行推进可能产生顺序冲突".to_string(),
            "范围蔓延：以蓝图步骤为边界，超出须 revise 再批".to_string(),
        ],
        _ => vec!["范围蔓延：简单任务通常无蓝图，超时即复核".to_string()],
    };
    let blueprint = Blueprint {
        id: format!("bp-{}", Uuid::new_v4()),
        session,
        goal: task.clone(),
        task,
        kind: kind.to_string(),
        status: STATUS_DRAFT.to_string(),
        version: 1,
        steps,
        constraints: vec![
            "以蓝图步骤为执行边界".to_string(),
            "验证必须以可复核证据收口".to_string(),
        ],
        acceptance: vec![
            "蓝图内每个步骤都有可复核的完成证据".to_string(),
            "最终验证门禁全绿（或如实披露未验证项）".to_string(),
        ],
        risks,
        created_at_ms: now_ms(),
        decided_at_ms: None,
        decided_by: None,
        revision_note: None,
    };
    let view = blueprint.to_json();
    let mut map = blueprints();
    if map.insert(blueprint.id.clone(), blueprint).is_none() && map.len() > MAX_BLUEPRINTS {
        evict_oldest(&mut map);
    }
    json!({ "ok": true, "blueprint": view })
}

/// `blueprint.get`：按 id 取蓝图。
pub fn rpc_get(params: &Value) -> Value {
    let Some(id) = param_str(params, "id") else {
        return json!({ "ok": false, "error": "id 不能为空" });
    };
    match blueprints().get(&id) {
        Some(bp) => json!({ "ok": true, "blueprint": bp.to_json() }),
        None => json!({ "ok": false, "error": format!("蓝图 `{id}` 不存在") }),
    }
}

/// `blueprint.list`：列出蓝图（可选 `session` 过滤；最新在前）。
pub fn rpc_list(params: &Value) -> Value {
    let session = param_str(params, "session");
    let map = blueprints();
    let mut rows: Vec<&Blueprint> = map
        .values()
        .filter(|b| session.as_deref().is_none_or(|s| b.session == s))
        .collect();
    rows.sort_by_key(|b| std::cmp::Reverse(b.created_at_ms));
    let items: Vec<Value> = rows.iter().map(|b| b.to_json()).collect();
    json!({ "ok": true, "total": items.len(), "blueprints": items })
}

/// `blueprint.approve` / `blueprint.reject` / `blueprint.revise` 的公共实现：
/// 校验存在性与状态转移合法性后落台账。
fn decide(id: &str, action: &str, by: Option<String>, note: Option<String>) -> Value {
    let mut map = blueprints();
    let Some(bp) = map.get_mut(id) else {
        return json!({ "ok": false, "error": format!("蓝图 `{id}` 不存在") });
    };
    match action {
        "approve" => {
            if bp.status != STATUS_DRAFT && bp.status != STATUS_NEEDS_REVISION {
                return json!({
                    "ok": false,
                    "error": format!("蓝图 `{id}` 当前状态 `{}` 不可批准（仅 draft / needs_revision 可批）", bp.status),
                });
            }
            bp.status = STATUS_APPROVED.to_string();
        }
        "reject" => {
            if bp.status == STATUS_APPROVED {
                return json!({
                    "ok": false,
                    "error": format!("蓝图 `{id}` 已批准，不可直接驳回；请先 revise 再处理"),
                });
            }
            bp.status = STATUS_REJECTED.to_string();
        }
        "revise" => {
            if bp.status == STATUS_APPROVED {
                // 批准不覆盖后续改版：revise 使批准失效，回到 draft 等重新审批。
            }
            let Some(note) = note else {
                return json!({ "ok": false, "error": "revise 必须携带 note（改版说明）" });
            };
            bp.status = STATUS_DRAFT.to_string();
            bp.version += 1;
            bp.revision_note = Some(note);
        }
        _ => {
            return json!({ "ok": false, "error": format!("未知动作 `{action}`") });
        }
    }
    bp.decided_at_ms = Some(now_ms());
    bp.decided_by = by;
    let view = bp.to_json();
    json!({ "ok": true, "blueprint": view })
}

/// `blueprint.approve`：draft / needs_revision → approved。
pub fn rpc_approve(params: &Value) -> Value {
    let Some(id) = param_str(params, "id") else {
        return json!({ "ok": false, "error": "id 不能为空" });
    };
    decide(&id, "approve", param_str(params, "by"), None)
}

/// `blueprint.reject`：非 approved → rejected。
pub fn rpc_reject(params: &Value) -> Value {
    let Some(id) = param_str(params, "id") else {
        return json!({ "ok": false, "error": "id 不能为空" });
    };
    decide(&id, "reject", param_str(params, "by"), None)
}

/// `blueprint.revise`：任意状态 → draft（version+1，批准即失效），须带 note。
pub fn rpc_revise(params: &Value) -> Value {
    let Some(id) = param_str(params, "id") else {
        return json!({ "ok": false, "error": "id 不能为空" });
    };
    decide(
        &id,
        "revise",
        param_str(params, "by"),
        param_str(params, "note"),
    )
}

/// 测试专用：清空进程内蓝图台账。
#[cfg(test)]
pub(crate) fn reset_for_tests() {
    blueprints().clear();
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// 测试共用进程内台账（BLUEPRINTS），并行跑会互相清表 / 算错 total：
    /// 任一用例的 `reset_for_tests()` 都会抹掉另一个用例刚 draft 的蓝图，
    /// 表现为「approve 找不到 id」（2026-12-15 18:00 全量门禁实测红）。
    /// 与同目录 `critic.rs`、以及 `usage/live_counters.rs` 同一口径：
    /// 同一把锁把本模块用例串行化，锁在断言前拿到、持有到用例结束；
    /// 锁若被恐慌的用例污染，照常取出继续用（不改变任何断言）。
    static TEST_SERIAL: Mutex<()> = Mutex::new(());

    fn serial_reset() -> std::sync::MutexGuard<'static, ()> {
        let guard = TEST_SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        reset_for_tests();
        guard
    }

    fn draft_ok(params: Value) -> Value {
        let out = rpc_draft(&params);
        assert_eq!(out["ok"], true, "blueprint.draft 应成功: {out}");
        out
    }

    #[test]
    fn classify_simple_task_needs_no_blueprint() {
        assert_eq!(classify_task("修复 README 的错别字"), "simple");
        assert_eq!(classify_task("跑一遍测试"), "simple");
    }

    #[test]
    fn classify_creative_task_by_marker() {
        assert_eq!(classify_task("为产品写一份海报方案"), "creative");
        assert_eq!(classify_task("设计一个 logo"), "creative");
    }

    #[test]
    fn classify_complex_task_by_length_or_multi_step() {
        let long = "把模块 A 重构".repeat(12);
        assert_eq!(classify_task(&long), "complex");
        assert_eq!(classify_task("先拉数据；然后清洗；最后出报表"), "complex");
    }

    #[test]
    fn simple_task_passes_gate_without_blueprint() {
        let _serial = serial_reset();
        let out = rpc_analyze(&json!({ "task": "修复错别字", "session": "ws.s1" }));
        assert_eq!(out["ok"], true);
        assert_eq!(out["blueprintRequired"], false);
    }

    #[test]
    fn complex_task_without_approved_blueprint_is_blocked() {
        let _serial = serial_reset();
        let out = rpc_analyze(&json!({ "task": "为产品写一份海报方案", "session": "ws.s1" }));
        assert_eq!(out["ok"], false);
        assert_eq!(out["code"], "blueprint_required");
        assert_eq!(out["blueprintRequired"], true);
        assert_eq!(out["approved"], false);
    }

    #[test]
    fn approved_blueprint_opens_the_gate_for_same_session() {
        let _serial = serial_reset();
        let session = "ws.gate-1";
        let task = "为产品写一份海报方案";
        let blocked = rpc_analyze(&json!({ "task": task, "session": session }));
        assert_eq!(blocked["code"], "blueprint_required");

        let drafted = draft_ok(json!({ "task": task, "session": session }));
        let id = drafted["blueprint"]["id"].as_str().unwrap().to_string();
        // 只有 draft 不足以放行。
        let still_blocked = rpc_analyze(&json!({ "task": task, "session": session }));
        assert_eq!(still_blocked["approved"], false);

        let approved = rpc_approve(&json!({ "id": id, "by": "user" }));
        assert_eq!(approved["ok"], true);
        assert_eq!(approved["blueprint"]["status"], STATUS_APPROVED);

        let opened = rpc_analyze(&json!({ "task": task, "session": session }));
        assert_eq!(opened["ok"], true);
        assert_eq!(opened["blueprintRequired"], true);
        assert_eq!(opened["approved"], true);
        assert_eq!(opened["blueprint"]["id"], id);
    }

    #[test]
    fn approved_blueprint_does_not_leak_across_sessions() {
        let _serial = serial_reset();
        let drafted = draft_ok(json!({ "task": "写一份方案", "session": "ws.a" }));
        let id = drafted["blueprint"]["id"].as_str().unwrap().to_string();
        rpc_approve(&json!({ "id": id }));
        let other = rpc_analyze(&json!({ "task": "写一份方案", "session": "ws.b" }));
        assert_eq!(other["approved"], false, "批准不得跨会话泄漏");
    }

    #[test]
    fn revise_invalidates_approval_and_bumps_version() {
        let _serial = serial_reset();
        let drafted = draft_ok(json!({ "task": "设计一个 logo", "session": "ws.r" }));
        let id = drafted["blueprint"]["id"].as_str().unwrap().to_string();
        assert_eq!(drafted["blueprint"]["version"], 1);
        rpc_approve(&json!({ "id": id }));
        let revised = rpc_revise(&json!({ "id": id, "note": "配色方向调整" }));
        assert_eq!(revised["ok"], true);
        assert_eq!(revised["blueprint"]["status"], STATUS_DRAFT);
        assert_eq!(revised["blueprint"]["version"], 2);
        // 前端契约 webui/src/api/governance.ts：Blueprint 序列化保持 snake_case。
        assert_eq!(revised["blueprint"]["revision_note"], "配色方向调整");
        let after = rpc_analyze(&json!({ "task": "设计一个 logo", "session": "ws.r" }));
        assert_eq!(after["approved"], false, "revise 后批准必须失效");
    }

    #[test]
    fn revise_requires_note_and_reject_flow_works() {
        let _serial = serial_reset();
        let drafted = draft_ok(json!({ "task": "写个故事", "session": "ws.j" }));
        let id = drafted["blueprint"]["id"].as_str().unwrap().to_string();

        let no_note = rpc_revise(&json!({ "id": id }));
        assert_eq!(no_note["ok"], false);

        let rejected = rpc_reject(&json!({ "id": id, "by": "user" }));
        assert_eq!(rejected["blueprint"]["status"], STATUS_REJECTED);

        // 已驳回不可直接批准（须先 revise 回 draft）。
        let approve_rejected = rpc_approve(&json!({ "id": id }));
        assert_eq!(approve_rejected["ok"], false);
        let revived = rpc_revise(&json!({ "id": id, "note": "按驳回意见改" }));
        assert_eq!(revived["blueprint"]["status"], STATUS_DRAFT);
        let approved = rpc_approve(&json!({ "id": id }));
        assert_eq!(approved["ok"], true);
    }

    #[test]
    fn draft_produces_deterministic_skeleton() {
        let _serial = serial_reset();
        let out = draft_ok(json!({
            "task": "先拉数据；然后清洗；最后出报表",
            "session": "ws.d",
        }));
        let bp = &out["blueprint"];
        assert_eq!(bp["status"], STATUS_DRAFT);
        assert_eq!(bp["kind"], "complex");
        assert_eq!(bp["goal"], "先拉数据；然后清洗；最后出报表");
        let steps = bp["steps"].as_array().expect("骨架必须含步骤");
        assert!(steps.len() >= 2, "多步任务骨架应按任务切段: {steps:?}");
        assert!(!bp["acceptance"].as_array().unwrap().is_empty());
    }

    #[test]
    fn get_list_and_missing_id_paths() {
        let _serial = serial_reset();
        let out = draft_ok(json!({ "task": "写份方案", "session": "ws.l" }));
        let id = out["blueprint"]["id"].as_str().unwrap().to_string();
        let got = rpc_get(&json!({ "id": id }));
        assert_eq!(got["ok"], true);
        let listed = rpc_list(&json!({ "session": "ws.l" }));
        assert_eq!(listed["total"], 1);
        let missing = rpc_get(&json!({ "id": "bp-nope" }));
        assert_eq!(missing["ok"], false);
        let empty = rpc_analyze(&json!({}));
        assert_eq!(empty["ok"], false);
    }
}
