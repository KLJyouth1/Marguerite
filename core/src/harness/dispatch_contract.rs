//! 分发契约七字段（工单 #33 · 设计册 §8.8）
//!
//! # 为什么要有它
//!
//! 「派下去才知道要干什么」的返工，根因几乎都在分发那一刻没有可核对的契约：
//! 目标是一句话、边界没写、产物不可枚举、验收靠自觉、没人接手、回报格式随模型心情。
//! §8.8 的硬要求是：主智能体每次分发（子代理 / 蜂群席位 / 后台任务）**必须**产出
//! 七字段完整的契约；缺任一字段 → **拒绝分发并说明缺什么**，不得静默补默认。
//!
//! # 落点（真实接线，不是文档契约）
//!
//! 1. [`DispatchContract::from_seat`] 把既有 [`crate::agent::team_contract::SeatContract`]
//!    映射成七字段（席位契约本来就缺 `inputs` 与 `report` —— 本模块**如实报缺**，
//!    而不是假装 SeatContract 已经够用）；
//! 2. [`audit_dispatch`] 在派发入口调用：缺字段写 `run_activity` 台账 + 冒泡
//!    `run_liveness{code:DISPATCH_REJECTED}`；`enforce` 策略下直接拒绝派发；
//! 3. 契约哈希落 `harness_runs.contract_hash`，供 §11.1 的「返工率」按同一契约对账。
//!
//! # 诚实边界
//!
//! - `boundary` 的「必须含禁止条款」与 `inputs` 的「必须是指针」是**启发式**判据
//!   （见 [`is_prohibition`] 与 [`looks_like_pointer`]）：它们能拦住空泛写法，
//!   不能证明语义正确。真正的执行边界仍由工具注册表与信任档位决定
//!   （与 `team_contract.rs:14-16` 声明的是同一件事）。
//! - `acceptance.mechanical=false` 不构成拒绝，但会把 `verdict` 上限压到
//!   `unverified`（§8.8 最后一行），由验收侧执行。

use std::sync::{Arc, OnceLock};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::events::EventBus;

use super::ledger::{ActivityRecord, HarnessLedger};

/// 七个字段名（顺序固定，事件与台账按它列缺失项）。
pub const FIELDS: [&str; 7] = [
    "goal",
    "boundary",
    "inputs",
    "artifacts",
    "acceptance",
    "ownership",
    "report",
];

/// `goal` 的最短长度（按**字符**，CJK 不按字节）。
///
/// 低于这个长度就写不出可验收的目标（「修代码」「看看仓库」都属于 §8.8 要拒绝的空泛派发）。
pub const MIN_GOAL_CHARS: usize = 8;
/// 输入引用超过这个长度就认定是「粘贴正文」而不是指针（§8.8 的缓存/token 预算要求）。
pub const MAX_INPUT_REF_CHARS: usize = 200;
/// 看起来像占位符/敷衍写的标记。
const PLACEHOLDER_MARKERS: [&str; 7] = ["todo", "tbd", "待填", "xxx", "<...>", "{", "占位"];

/// 目标（一句话可验收）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Goal {
    pub text: String,
    /// 完成判据要能被谁看见（可空：默认由 acceptance 承担）
    #[serde(default)]
    pub success_hint: Option<String>,
}

/// 边界：明确不做什么、可用工具面、不得改动的路径 / 不得执行的命令类别。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Boundary {
    /// 「不做什么」清单（至少一条必须是禁止条款，见 [`is_prohibition`]）
    pub not_doing: Vec<String>,
    /// 允许使用的工具面（声明面；真实权限仍由注册表/信任档位执行）
    pub tools: Vec<String>,
    /// 不得改动的路径 / 不得执行的命令类别
    pub forbidden: Vec<String>,
}

/// 输入：必须是**指针**（文件路径 / URI / 产物 id），不是粘贴进来的正文。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputRef {
    /// 指针本身
    pub reference: String,
    /// 这条输入给谁的什么（一句话）
    pub note: String,
}

/// 产物声明：每条必须带可核对的路径或 glob，供 §8.2 的 E3 证据校验。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactDecl {
    pub path_or_glob: String,
    pub description: String,
    /// 必须是**必需**产物（可选产物不参与验收，也不能拿来充数）
    pub required: bool,
}

/// 验收：判定人 + 判据 + 判据是否机械可验。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AcceptanceSpec {
    pub judge: String,
    pub criteria: Vec<String>,
    /// 判据能否被命令/断言/回查机械核验。
    /// `false` 不拒绝派发，但把 `verdict` 上限压到 `unverified`（§8.8）。
    pub mechanical: bool,
}

/// 所有权：谁负责、谁接手、什么必须问人。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnershipSpec {
    pub owner: String,
    /// 接手路径（对应 §8.4 的改派动作，必须是可执行的落点而不是「看情况」）
    pub successor: String,
    /// 必须上报给人拍板的决策点
    pub to_human: Vec<String>,
}

/// 回报：何时、以什么格式、带哪些证据。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportSpec {
    /// 何时回报（`on_completion` / `every:5m` / 具体里程碑描述）
    pub when: String,
    /// 回报格式（字段清单或模板名）
    pub format: String,
    /// 必须附带的证据类型（日志片段 / 命令输出 / 文件路径 / 工具回执 id）
    pub evidence: Vec<String>,
}

/// 一次分发的完整契约（§8.8 七字段）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DispatchContract {
    pub goal: Goal,
    pub boundary: Boundary,
    pub inputs: Vec<InputRef>,
    pub artifacts: Vec<ArtifactDecl>,
    pub acceptance: AcceptanceSpec,
    pub ownership: OwnershipSpec,
    pub report: ReportSpec,
}

/// 一条缺失/不合格项。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractGap {
    /// 七字段之一
    pub field: &'static str,
    /// 稳定码（前端按码查文案，后端不塞句子）
    pub code: &'static str,
    /// 结构化细节（ASCII，进台账与事件）
    pub detail: String,
}

impl ContractGap {
    fn new(field: &'static str, code: &'static str, detail: impl Into<String>) -> Self {
        Self {
            field,
            code,
            detail: detail.into(),
        }
    }
}

// 本次派发声明的契约（task-local）。
//
// 为什么不用管理器字段当唯一入口：`SubAgentManager` 在一个回合里被多个并发成员共用，
// 把「这一棒的契约」写在共享对象上会让后发成员覆盖先发成员（与 `chat.rs` 里
// `SESSION`/`TURN_EFFORT` 必须按任务作用域传递是同一族问题）。调用点用
// [`with_contract`] 包住 spawn，`supervise_before_spawn` 用 [`current_contract`] 读回。
//
// 注：这里刻意用普通注释而不是 rustdoc——`tokio::task_local!` 展开后不会把文档
// 附到生成的项上，写 `///` 只会得到一条 `unused_doc_comments` 警告（假文档）。
tokio::task_local! {
    static CURRENT_CONTRACT: Option<DispatchContract>;
}

/// 在给定契约下运行一次派发（`None` = 本层不声明，回落到调用方已声明的默认契约）。
pub async fn with_contract<F: std::future::Future>(
    contract: Option<DispatchContract>,
    fut: F,
) -> F::Output {
    CURRENT_CONTRACT.scope(contract, fut).await
}

/// 当前任务作用域里声明的契约（没有 scope 时 `None`；调用方再回落到管理器级默认）。
pub fn current_contract() -> Option<DispatchContract> {
    CURRENT_CONTRACT.try_with(|c| c.clone()).ok().flatten()
}

/// 策略：`record` 记录不拦截（默认，行为兼容），`enforce` 拒绝缺字段的派发。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContractPolicy {
    Record,
    Enforce,
}

impl ContractPolicy {
    pub fn as_str(self) -> &'static str {
        match self {
            ContractPolicy::Record => "record",
            ContractPolicy::Enforce => "enforce",
        }
    }
}

/// 生效策略（`MARGUERITE_DISPATCH_CONTRACT=enforce|record`，默认 `record`）。
///
/// 为什么默认不拦截：仓内大量既有派发入口（编排成员、单测夹具）只给任务文本，
/// 一上来 enforce 会让「子代理」整条链路红掉，属于行为回归。默认记录 = 缺字段
/// **可观测**（§8.8 的最低要求），enforce 是显式收紧的产品开关。
pub fn policy() -> ContractPolicy {
    static P: OnceLock<ContractPolicy> = OnceLock::new();
    *P.get_or_init(|| {
        match std::env::var("MARGUERITE_DISPATCH_CONTRACT")
            .ok()
            .map(|v| v.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("enforce") => ContractPolicy::Enforce,
            _ => ContractPolicy::Record,
        }
    })
}

/// 契约不完整的错误（拒绝派发时的返回体）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContractRejected {
    pub gaps: Vec<ContractGap>,
}

impl std::fmt::Display for ContractRejected {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let list = self
            .gaps
            .iter()
            .map(|g| format!("{}:{}", g.field, g.code))
            .collect::<Vec<_>>()
            .join(" ");
        write!(f, "dispatch_contract_incomplete [{list}]")
    }
}

impl DispatchContract {
    /// 逐字段核对（§8.8「缺任一字段 → 拒绝分发并说明缺什么」）。
    pub fn gaps(&self) -> Vec<ContractGap> {
        let mut out = Vec::new();
        // goal
        let goal = self.goal.text.trim();
        if goal.is_empty() {
            out.push(ContractGap::new("goal", "missing", "goal is empty"));
        } else if goal.chars().count() < MIN_GOAL_CHARS {
            out.push(ContractGap::new(
                "goal",
                "too_vague",
                format!("goal_chars={} min={MIN_GOAL_CHARS}", goal.chars().count()),
            ));
        } else if has_placeholder(goal) {
            out.push(ContractGap::new(
                "goal",
                "placeholder",
                "goal contains placeholder marker",
            ));
        }
        // boundary
        if self.boundary.not_doing.is_empty() {
            out.push(ContractGap::new(
                "boundary",
                "missing",
                "boundary.not_doing is empty",
            ));
        } else if !self.boundary.not_doing.iter().any(|s| is_prohibition(s))
            && self.boundary.forbidden.is_empty()
        {
            out.push(ContractGap::new(
                "boundary",
                "no_prohibition",
                "boundary must state forbidden paths/command classes",
            ));
        }
        // inputs
        if self.inputs.is_empty() {
            out.push(ContractGap::new("inputs", "missing", "inputs is empty"));
        } else if let Some(bad) = self.inputs.iter().find(|i| {
            i.reference.trim().is_empty()
                || i.reference.chars().count() > MAX_INPUT_REF_CHARS
                || !looks_like_pointer(&i.reference)
        }) {
            out.push(ContractGap::new(
                "inputs",
                "not_a_pointer",
                format!(
                    "input_ref_chars={} max={MAX_INPUT_REF_CHARS} sample={}",
                    bad.reference.chars().count(),
                    truncate_for_detail(&bad.reference)
                ),
            ));
        }
        // artifacts
        let required: Vec<&ArtifactDecl> = self
            .artifacts
            .iter()
            .filter(|a| a.required && !a.path_or_glob.trim().is_empty())
            .collect();
        if required.is_empty() {
            out.push(ContractGap::new(
                "artifacts",
                "missing",
                "no required artifact declared",
            ));
        } else if let Some(bad) = required
            .iter()
            .find(|a| !looks_like_pointer(&a.path_or_glob))
        {
            out.push(ContractGap::new(
                "artifacts",
                "no_path",
                format!(
                    "artifact without path/glob: {}",
                    truncate_for_detail(&bad.path_or_glob)
                ),
            ));
        }
        // acceptance
        if self.acceptance.judge.trim().is_empty() {
            out.push(ContractGap::new(
                "acceptance",
                "no_judge",
                "acceptance.judge is empty",
            ));
        }
        if self.acceptance.criteria.is_empty()
            || self.acceptance.criteria.iter().all(|c| c.trim().is_empty())
        {
            out.push(ContractGap::new(
                "acceptance",
                "no_criteria",
                "acceptance.criteria is empty",
            ));
        }
        // ownership
        if self.ownership.owner.trim().is_empty() {
            out.push(ContractGap::new(
                "ownership",
                "no_owner",
                "ownership.owner is empty",
            ));
        }
        if self.ownership.successor.trim().is_empty() {
            out.push(ContractGap::new(
                "ownership",
                "no_successor",
                "ownership.successor (handoff path) is empty",
            ));
        }
        // report
        if self.report.when.trim().is_empty() {
            out.push(ContractGap::new(
                "report",
                "no_when",
                "report.when is empty",
            ));
        }
        if self.report.format.trim().is_empty() {
            out.push(ContractGap::new(
                "report",
                "no_format",
                "report.format is empty",
            ));
        }
        if self.report.evidence.is_empty() {
            out.push(ContractGap::new(
                "report",
                "no_evidence_required",
                "report.evidence is empty (回报必须含证据清单)",
            ));
        }
        out
    }

    pub fn is_complete(&self) -> bool {
        self.gaps().is_empty()
    }

    /// 契约指纹：同一契约的重复派发/改派能在 §11.1「返工率」里对得上。
    ///
    /// 只串接业务字段（不含时间戳、不含调用者 id），与 `ledger::replay_digest` 同纪律。
    pub fn hash(&self) -> String {
        use sha2::{Digest, Sha256};

        // 用嵌套函数而不是闭包：闭包会持续可变借用 `hasher`，
        // 使段间分隔符 `hasher.update([Nu8])` 触发 E0499。
        fn push(hasher: &mut Sha256, value: &str) {
            hasher.update(value.trim().as_bytes());
            hasher.update([0u8]);
        }

        let mut hasher = Sha256::new();
        push(&mut hasher, &self.goal.text);
        for v in &self.boundary.not_doing {
            push(&mut hasher, v);
        }
        hasher.update([1u8]);
        for v in &self.boundary.tools {
            push(&mut hasher, v);
        }
        hasher.update([2u8]);
        for v in &self.boundary.forbidden {
            push(&mut hasher, v);
        }
        hasher.update([3u8]);
        for i in &self.inputs {
            push(&mut hasher, &i.reference);
        }
        hasher.update([4u8]);
        for a in &self.artifacts {
            push(&mut hasher, &a.path_or_glob);
        }
        hasher.update([5u8]);
        push(&mut hasher, &self.acceptance.judge);
        for c in &self.acceptance.criteria {
            push(&mut hasher, c);
        }
        push(&mut hasher, &self.acceptance.judge);
        hasher.update([6u8]);
        push(&mut hasher, &self.ownership.owner);
        push(&mut hasher, &self.ownership.successor);
        hasher.update([7u8]);
        push(&mut hasher, &self.report.when);
        push(&mut hasher, &self.report.format);
        for e in &self.report.evidence {
            push(&mut hasher, e);
        }
        format!("{:x}", hasher.finalize())
    }

    /// 判据是否机械可验：不可验时 `verdict` 只能是 `unverified`（§8.8）。
    pub fn verdict_ceiling(&self) -> &'static str {
        if self.acceptance.mechanical {
            "passed"
        } else {
            "unverified"
        }
    }

    pub fn to_json(&self) -> Value {
        json!({
            "goal": { "text": self.goal.text, "successHint": self.goal.success_hint },
            "boundary": {
                "notDoing": self.boundary.not_doing,
                "tools": self.boundary.tools,
                "forbidden": self.boundary.forbidden,
            },
            "inputs": self.inputs.iter().map(|i| json!({
                "reference": i.reference, "note": i.note
            })).collect::<Vec<_>>(),
            "artifacts": self.artifacts.iter().map(|a| json!({
                "pathOrGlob": a.path_or_glob, "description": a.description, "required": a.required
            })).collect::<Vec<_>>(),
            "acceptance": {
                "judge": self.acceptance.judge,
                "criteria": self.acceptance.criteria,
                "mechanical": self.acceptance.mechanical,
            },
            "ownership": {
                "owner": self.ownership.owner,
                "successor": self.ownership.successor,
                "toHuman": self.ownership.to_human,
            },
            "report": {
                "when": self.report.when,
                "format": self.report.format,
                "evidence": self.report.evidence,
            },
            "contractHash": self.hash(),
            "verdictCeiling": self.verdict_ceiling(),
            "gaps": self.gaps().iter().map(|g| json!({
                "field": g.field, "code": g.code, "detail": g.detail
            })).collect::<Vec<_>>(),
            "complete": self.is_complete(),
        })
    }

    /// 从 JSON 读回（RPC / 契约文件）。形状不匹配时返回 `None`，不猜默认值。
    ///
    /// 「形状」= §8.8 的七字段骨架：五个对象段（goal/boundary/acceptance/ownership/report）
    /// 与两个数组段（inputs/artifacts），段内字段齐全且类型对。缺一段、把段写成字符串、
    /// 数组元素不是对象——一律 `None`。
    ///
    /// 这不是洁癖：本函数是 `runs.contract.*` RPC 与契约文件回读的唯一入口，
    /// 静默补默认等于把「一份没写验收的契约」读成「写好了」，正是本模块要拒绝的空泛派发。
    /// 唯一允许缺的字段是 `goal.successHint`——它在结构上就是 `Option`（`#[serde(default)]`），
    /// 缺省/`null` 都如实读成 `None`，但写成数字照样拒绝。
    pub fn from_json(value: &Value) -> Option<Self> {
        let obj = value.as_object()?;
        let section = |key: &str| -> Option<&Value> { obj.get(key).filter(|v| v.is_object()) };
        let str_field =
            |o: &Value, key: &str| -> Option<String> { o.get(key)?.as_str().map(str::to_string) };
        let strs = |o: &Value, key: &str| -> Option<Vec<String>> {
            o.get(key)?
                .as_array()?
                .iter()
                .map(|v| v.as_str().map(str::to_string))
                .collect()
        };
        let bool_field = |o: &Value, key: &str| -> Option<bool> { o.get(key)?.as_bool() };

        let goal = section("goal")?;
        let goal_text = str_field(goal, "text")?;
        let success_hint = match goal.get("successHint") {
            None | Some(Value::Null) => None,
            Some(v) => Some(v.as_str().map(str::to_string)?),
        };

        let boundary = section("boundary")?;
        let inputs = obj.get("inputs").and_then(Value::as_array).map(|arr| {
            arr.iter()
                .map(|i| {
                    Some(InputRef {
                        reference: str_field(i, "reference")?,
                        note: str_field(i, "note")?,
                    })
                })
                .collect::<Option<Vec<_>>>()
        })??;
        let artifacts = obj.get("artifacts").and_then(Value::as_array).map(|arr| {
            arr.iter()
                .map(|a| {
                    Some(ArtifactDecl {
                        path_or_glob: str_field(a, "pathOrGlob")?,
                        description: str_field(a, "description")?,
                        required: bool_field(a, "required")?,
                    })
                })
                .collect::<Option<Vec<_>>>()
        })??;
        let acceptance = section("acceptance")?;
        let ownership = section("ownership")?;
        let report = section("report")?;

        Some(Self {
            goal: Goal {
                text: goal_text,
                success_hint,
            },
            boundary: Boundary {
                not_doing: strs(boundary, "notDoing")?,
                tools: strs(boundary, "tools")?,
                forbidden: strs(boundary, "forbidden")?,
            },
            inputs,
            artifacts,
            acceptance: AcceptanceSpec {
                judge: str_field(acceptance, "judge")?,
                criteria: strs(acceptance, "criteria")?,
                mechanical: bool_field(acceptance, "mechanical")?,
            },
            ownership: OwnershipSpec {
                owner: str_field(ownership, "owner")?,
                successor: str_field(ownership, "successor")?,
                to_human: strs(ownership, "toHuman")?,
            },
            report: ReportSpec {
                when: str_field(report, "when")?,
                format: str_field(report, "format")?,
                evidence: strs(report, "evidence")?,
            },
        })
    }

    /// 从既有席位契约映射（§8.8 的落点：`SeatContract` + `roster_specs` 消费路径）。
    ///
    /// **如实报缺**：席位契约本来就写不出 `inputs`（运行时才知道）与 `report`
    /// （ADR 候选 12 里那条「新增必填字段」至今没进 JSON），所以本函数产出的契约
    /// 一定带 `inputs`/`report` 缺口 —— 这不是映射失败，而是设计册要暴露的真相。
    pub fn from_seat(team_id: &str, seat: &crate::agent::team_contract::SeatContract) -> Self {
        Self {
            goal: Goal {
                text: format!("{}（团队 {team_id}）", seat.mission.trim()),
                success_hint: None,
            },
            boundary: Boundary {
                not_doing: seat.not_doing.clone(),
                tools: seat.tools.clone(),
                forbidden: Vec::new(),
            },
            inputs: Vec::new(),
            artifacts: seat
                .deliverables
                .iter()
                .map(|d| ArtifactDecl {
                    path_or_glob: d.clone(),
                    description: String::new(),
                    required: true,
                })
                .collect(),
            acceptance: AcceptanceSpec {
                judge: seat.acceptance.judge.clone(),
                criteria: seat.acceptance.criteria.clone(),
                // 席位 JSON 没有「判据是否机械可验」这一位 → 不猜，按不可验处理
                mechanical: false,
            },
            ownership: OwnershipSpec {
                owner: seat.role.clone(),
                successor: seat.escalation.owner.clone(),
                to_human: seat.escalation.to_human.clone(),
            },
            report: ReportSpec::default(),
        }
    }

    /// 期望产物（供 §8.2 的 E3 证据采集）。
    pub fn expected_artifact_patterns(&self) -> Vec<String> {
        self.artifacts
            .iter()
            .filter(|a| a.required)
            .map(|a| a.path_or_glob.clone())
            .filter(|p| !p.trim().is_empty())
            .collect()
    }
}

fn has_placeholder(text: &str) -> bool {
    let lower = text.to_lowercase();
    PLACEHOLDER_MARKERS.iter().any(|m| lower.contains(m))
}

/// 「这是一条禁止条款」的启发式判定（中英常见写法）。
pub fn is_prohibition(text: &str) -> bool {
    let lower = text.trim().to_lowercase();
    const MARKERS: [&str; 12] = [
        "不得",
        "不要",
        "禁止",
        "不许",
        "不做",
        "不改动",
        "不碰",
        "never",
        "do not",
        "don't",
        "must not",
        "forbidden",
    ];
    MARKERS.iter().any(|m| lower.contains(m))
}

/// 看起来像指针（路径 / URI / glob / id），而不是粘贴进来的正文。
pub fn looks_like_pointer(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() {
        return false;
    }
    t.contains('/')
        || t.contains('\\')
        || t.contains(':')
        || t.contains('*')
        || t.chars().next().is_some_and(|c| c == '.')
        || t.ends_with(".md")
        || t.ends_with(".json")
        || t.ends_with(".rs")
        || t.ends_with(".py")
        || t.ends_with(".ts")
        || t.ends_with(".vue")
}

fn truncate_for_detail(text: &str) -> String {
    let t = text.trim();
    if t.chars().count() <= 40 {
        return t.to_string();
    }
    let head: String = t.chars().take(40).collect();
    format!("{head}…")
}

/// 一次派发审计的结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DispatchAudit {
    pub run_id: String,
    /// `false` 只有在 `enforce` 策略下才会出现（record 策略放行但仍记录）
    pub allowed: bool,
    pub gaps: Vec<ContractGap>,
    pub contract_hash: Option<String>,
    pub activity_id: Option<i64>,
    pub policy: ContractPolicy,
}

impl DispatchAudit {
    /// 缺字段的稳定描述（供日志/事件/RPC 直接引用）。
    pub fn missing_summary(&self) -> Vec<String> {
        self.gaps
            .iter()
            .map(|g| format!("{}:{}", g.field, g.code))
            .collect()
    }
}

/// 在派发入口审计契约：记录 + （`enforce` 且缺字段时）拒绝。
///
/// 无论放行还是拒绝，都会留下一条 `run_activity`：§8.8 要的是「缺字段可观测」，
/// 而不是「静默补个默认」。没有契约（`None`）本身就是七字段全缺。
pub fn audit_dispatch(
    run_id: &str,
    session_id: &str,
    contract: Option<&DispatchContract>,
    ledger: Option<&HarnessLedger>,
    bus: Option<&Arc<EventBus>>,
    at_ms: i64,
) -> DispatchAudit {
    let policy = policy();
    let gaps = match contract {
        Some(c) => c.gaps(),
        None => FIELDS
            .iter()
            .map(|f| ContractGap::new(f, "missing", "no dispatch contract supplied"))
            .collect(),
    };
    let hash = contract.map(|c| c.hash());
    let allowed = policy != ContractPolicy::Enforce || gaps.is_empty();
    let kind = if gaps.is_empty() {
        "dispatch_contract"
    } else {
        "dispatch_contract_missing"
    };
    let evidence = json!({
        "gaps": gaps.iter().map(|g| json!({"field": g.field, "code": g.code, "detail": g.detail})).collect::<Vec<_>>(),
        "contractHash": hash,
        "policy": policy.as_str(),
        "allowed": allowed,
    })
    .to_string();
    let activity_id = ledger.and_then(|l| {
        l.append_activity(&ActivityRecord {
            run_id: run_id.to_string(),
            session_id: session_id.to_string(),
            kind: kind.to_string(),
            state: String::new(),
            actor: "lead".to_string(),
            reason: Some(if gaps.is_empty() {
                "contract_complete".to_string()
            } else {
                gaps.iter()
                    .map(|g| format!("{}:{}", g.field, g.code))
                    .collect::<Vec<_>>()
                    .join(" ")
            }),
            evidence_json: evidence.clone(),
            at_ms,
        })
        .ok()
    });
    // 契约哈希进 run 行（返工率按它归组）
    if let (Some(l), Some(h)) = (ledger, hash.as_deref()) {
        let _ = l.set_run_liveness(&super::ledger::LivenessUpdate {
            run_id,
            contract_hash: Some(h),
            ..Default::default()
        });
    }
    if !allowed {
        // 拒绝必须冒泡：静默拒绝 = 用户只看到「什么都没发生」
        let session = session_id.trim();
        if let (Some(bus), false) = (bus, session.is_empty()) {
            bus.publish(crate::events::envelope::Envelope::run_liveness(
                session,
                json!({
                    "run_id": run_id,
                    "state": "queued",
                    "badge": "idle",
                    "transition": "dispatch_rejected",
                    "code": super::liveness::codes::DISPATCH_REJECTED,
                    "reason": gaps.iter().map(|g| format!("{}:{}", g.field, g.code)).collect::<Vec<_>>().join(" "),
                    "gaps": gaps.iter().map(|g| json!({"field": g.field, "code": g.code, "detail": g.detail})).collect::<Vec<_>>(),
                    "at_ms": at_ms,
                }),
            ));
        }
    }
    DispatchAudit {
        run_id: run_id.to_string(),
        allowed,
        gaps,
        contract_hash: hash,
        activity_id,
        policy,
    }
}

/// 派发前的硬闸（`enforce` 策略下拒绝空泛派发入口）。
///
/// 返回 `Err` 时调用方**必须**把缺的字段名回给用户，而不是自己补一个默认目标。
pub fn require_complete(
    contract: Option<&DispatchContract>,
    policy: ContractPolicy,
) -> Result<(), ContractRejected> {
    if policy != ContractPolicy::Enforce {
        return Ok(());
    }
    let gaps = match contract {
        Some(c) => c.gaps(),
        None => FIELDS
            .iter()
            .map(|f| ContractGap::new(f, "missing", "no dispatch contract supplied"))
            .collect(),
    };
    if gaps.is_empty() {
        Ok(())
    } else {
        Err(ContractRejected { gaps })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn complete() -> DispatchContract {
        DispatchContract {
            goal: Goal {
                text: "把状态卡接进 chat 右侧任务轴并跑通单测".into(),
                success_hint: Some("see acceptance".into()),
            },
            boundary: Boundary {
                not_doing: vec!["不做视觉改版".into()],
                tools: vec!["read_file".into(), "edit_file".into()],
                forbidden: vec!["不得改动 webui/src/locales".into()],
            },
            inputs: vec![InputRef {
                reference: "docs/design/2026-12-03-memory-liveness-architecture.md".into(),
                note: "§8.1c 状态卡字段".into(),
            }],
            artifacts: vec![ArtifactDecl {
                path_or_glob: "core/src/gateway/run_registry.rs".into(),
                description: "活性投影".into(),
                required: true,
            }],
            acceptance: AcceptanceSpec {
                judge: "verify.sh --core".into(),
                criteria: vec!["cargo test -p marguerite-core liveness 全绿".into()],
                mechanical: true,
            },
            ownership: OwnershipSpec {
                owner: "T5 轨".into(),
                successor: "主会话串行合并".into(),
                to_human: vec!["改协议表前必须问".into()],
            },
            report: ReportSpec {
                when: "on_completion".into(),
                format: "≤300 字回报 + 文件清单 + 退出码".into(),
                evidence: vec!["命令输出".into(), "文件路径".into()],
            },
        }
    }

    /// 空契约的缺口条数（本表就是 §8.8 判据的总量守卫）。
    const DEFAULT_CONTRACT_GAPS: usize = 11;

    /// 七字段齐全时必须判为完整（否则「拒绝空泛派发」会变成拒绝一切派发）。
    #[test]
    fn complete_contract_has_no_gaps() {
        let c = complete();
        let gaps = c.gaps();
        assert!(gaps.is_empty(), "完整契约不应报缺：{gaps:?}");
        assert!(c.is_complete());
        assert_eq!(c.verdict_ceiling(), "passed");
    }

    /// 空契约必须逐字段报缺（缺什么说什么，不静默补默认）。
    #[test]
    fn empty_contract_lists_every_field() {
        // 见 `DEFAULT_CONTRACT_GAPS`
        let gaps = DispatchContract::default().gaps();
        let fields: Vec<&str> = gaps.iter().map(|g| g.field).collect();
        for f in FIELDS {
            assert!(fields.contains(&f), "{f} 必须被报缺，实际 {fields:?}");
        }
        // 空契约的缺口总数就是这张表（acceptance 2 条 / ownership 2 条 / report 3 条，其余 1 条）
        assert_eq!(gaps.len(), DEFAULT_CONTRACT_GAPS, "逐项：{gaps:?}");
        assert_eq!(DEFAULT_CONTRACT_GAPS, 11);
    }

    /// 空泛目标（短 / 占位符）必须被拦下。
    #[test]
    fn vague_goal_is_rejected() {
        let mut c = complete();
        c.goal.text = "修代码".into();
        assert!(c
            .gaps()
            .iter()
            .any(|g| g.field == "goal" && g.code == "too_vague"));
        c.goal.text = "实现 TODO 的接入工作并补测试".into();
        assert!(c
            .gaps()
            .iter()
            .any(|g| g.field == "goal" && g.code == "placeholder"));
        c.goal.text = "   ".into();
        assert!(c
            .gaps()
            .iter()
            .any(|g| g.field == "goal" && g.code == "missing"));
    }

    /// 边界必须落到「不得改动的路径 / 不得执行的命令类别」。
    #[test]
    fn boundary_requires_prohibition_clause() {
        let mut c = complete();
        c.boundary.forbidden.clear();
        c.boundary.not_doing = vec!["保持原有视觉风格".into()];
        assert!(c
            .gaps()
            .iter()
            .any(|g| g.field == "boundary" && g.code == "no_prohibition"));
        c.boundary.forbidden = vec!["禁止改动 protocol.rs".into()];
        assert!(c.gaps().iter().all(|g| g.field != "boundary"));
    }

    /// 输入必须是指针：粘贴正文会打穿 token 预算，也毁掉 §8.8 的可核对性。
    #[test]
    fn inputs_must_be_pointers_not_pasted_bodies() {
        let mut c = complete();
        c.inputs = vec![InputRef {
            reference: "这是一整段被粘贴进来的正文".repeat(40),
            note: String::new(),
        }];
        assert!(c
            .gaps()
            .iter()
            .any(|g| g.field == "inputs" && g.code == "not_a_pointer"));
        c.inputs = vec![InputRef {
            reference: "整段没有路径特征的说明文字".into(),
            note: String::new(),
        }];
        assert!(c.gaps().iter().any(|g| g.field == "inputs"));
        c.inputs.clear();
        assert!(c
            .gaps()
            .iter()
            .any(|g| g.field == "inputs" && g.code == "missing"));
    }

    /// 产物必须能落到路径/glob，否则 E3 证据没法校验。
    #[test]
    fn artifacts_need_path_or_glob_for_evidence() {
        let mut c = complete();
        c.artifacts = vec![ArtifactDecl {
            path_or_glob: "一份好用的报告".into(),
            description: String::new(),
            required: true,
        }];
        assert!(c
            .gaps()
            .iter()
            .any(|g| g.field == "artifacts" && g.code == "no_path"));
        c.artifacts = vec![ArtifactDecl {
            path_or_glob: "out/*.md".into(),
            description: String::new(),
            required: true,
        }];
        assert!(c.gaps().iter().all(|g| g.field != "artifacts"));
        c.artifacts = Vec::new();
        assert!(c
            .gaps()
            .iter()
            .any(|g| g.field == "artifacts" && g.code == "missing"));
        // 只声明「可选」产物不算交付承诺
        c.artifacts = vec![ArtifactDecl {
            path_or_glob: "out/note.md".into(),
            description: String::new(),
            required: false,
        }];
        assert!(c
            .gaps()
            .iter()
            .any(|g| g.field == "artifacts" && g.code == "missing"));
    }

    /// 回报字段（§8.8 新增的必填项）缺任一条都要报缺。
    #[test]
    fn report_field_is_mandatory_with_evidence() {
        let mut c = complete();
        c.report.evidence.clear();
        assert!(c
            .gaps()
            .iter()
            .any(|g| g.field == "report" && g.code == "no_evidence_required"));
        c.report.when = String::new();
        c.report.format = String::new();
        let gaps = c.gaps();
        assert!(gaps.iter().any(|g| g.code == "no_when"));
        assert!(gaps.iter().any(|g| g.code == "no_format"));
    }

    /// 契约 JSON 必须能原样读回（RPC 与契约文件共用一份形状）。
    #[test]
    fn contract_json_roundtrips() {
        let c = complete();
        let value = c.to_json();
        assert_eq!(value["complete"], true);
        assert_eq!(value["contractHash"], c.hash());
        assert_eq!(value["gaps"].as_array().map(|a| a.len()), Some(0));
        let back = DispatchContract::from_json(&value).expect("必须能读回");
        assert_eq!(back, c);
        assert_eq!(back.hash(), c.hash());
        // 形状不对时拒绝猜测
        assert!(DispatchContract::from_json(&json!(null)).is_none());
    }

    /// 哈希只看业务字段：改描述性文字（note/description）不改指纹，改目标必须改指纹。
    #[test]
    fn hash_tracks_substance_not_decoration() {
        let a = complete();
        let mut b = complete();
        b.inputs[0].note = "换了个说法".into();
        b.artifacts[0].description = "换了个说法".into();
        assert_eq!(a.hash(), b.hash(), "装饰性文字不得改变契约指纹");
        b.goal.text = "换成完全不同的目标描述".into();
        assert_ne!(a.hash(), b.hash(), "目标变了必须换指纹");
    }

    /// 席位契约映射必须如实报缺 inputs / report（不把「没写」洗成「够用」）。
    #[test]
    fn seat_mapping_reports_real_gaps() {
        let team =
            crate::agent::team_contract::contract("delivery_squad").expect("内置契约必须存在");
        let seat = &team.seats[0];
        let mapped = DispatchContract::from_seat(team.id.as_str(), seat);
        let fields: Vec<&str> = mapped.gaps().iter().map(|g| g.field).collect();
        assert!(
            fields.contains(&"inputs"),
            "席位契约没有输入指针：{fields:?}"
        );
        assert!(
            fields.contains(&"report"),
            "席位契约没有回报契约：{fields:?}"
        );
        assert_eq!(
            mapped.verdict_ceiling(),
            "unverified",
            "机械可验位没写就只能未验证"
        );
        assert!(!mapped.is_complete());
    }

    /// 审计：台账留下可回放的一条流水；拒绝时给出缺口清单。
    #[test]
    fn audit_writes_ledger_and_lists_gaps() {
        let dir =
            std::env::temp_dir().join(format!("marguerite_dispatch_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let l = HarnessLedger::open(dir.join("harness.db")).unwrap();
        let run_id = "dispatch-1";
        l.register_run(&crate::harness::ledger::RunRegistration {
            run_id,
            session_id: "s1",
            target: "t",
            run_kind: "subagent",
            parent_run_id: None,
            lease_owner: Some("turn"),
            state: "queued",
            model: "",
            policy: "",
            contract_hash: None,
        })
        .unwrap();
        let audit = audit_dispatch(run_id, "s1", Some(&complete()), Some(&l), None, 123);
        // 完整契约在两种策略下都必须放行
        assert!(audit.allowed, "完整契约被拒：{audit:?}");
        assert_eq!(audit.policy, policy());
        assert!(audit.gaps.is_empty());
        assert!(audit.activity_id.is_some());
        let acts = l.list_activity(run_id, 10).unwrap();
        assert_eq!(acts[0].kind, "dispatch_contract");
        let row = l.get_run_liveness(run_id).unwrap().unwrap();
        assert_eq!(
            row.contract_hash.as_deref(),
            Some(complete().hash().as_str())
        );

        let vague = DispatchContract::default();
        let audit = audit_dispatch(run_id, "s1", Some(&vague), Some(&l), None, 456);
        assert_eq!(
            audit.gaps.len(),
            DEFAULT_CONTRACT_GAPS,
            "缺字段清单：{audit:?}"
        );
        assert_eq!(audit.missing_summary().len(), audit.gaps.len());
        let acts = l.list_activity(run_id, 10).unwrap();
        assert!(acts.iter().any(|a| a.kind == "dispatch_contract_missing"));
        drop(l);
        std::fs::remove_dir_all(dir).ok();
    }

    /// 策略闸：`record` 放行但记录，`enforce` 拒绝并说明缺什么。
    #[test]
    fn enforce_policy_rejects_incomplete_dispatch() {
        assert!(require_complete(None, ContractPolicy::Record).is_ok());
        let err = require_complete(None, ContractPolicy::Enforce).unwrap_err();
        assert_eq!(err.gaps.len(), FIELDS.len());
        let err = require_complete(Some(&DispatchContract::default()), ContractPolicy::Enforce)
            .unwrap_err();
        assert!(format!("{err}").contains("dispatch_contract_incomplete"));
        assert!(require_complete(Some(&complete()), ContractPolicy::Enforce).is_ok());
    }

    /// 判据辅助函数本身的边界（启发式判据必须自己可测）。
    #[test]
    fn heuristics_are_themselves_testable() {
        assert!(is_prohibition("不得改动 protocol.rs"));
        assert!(is_prohibition("Never touch artifacts/"));
        assert!(!is_prohibition("保持原有风格"));
        assert!(looks_like_pointer("docs/x.md"));
        assert!(looks_like_pointer("out/*.json"));
        assert!(looks_like_pointer("artifact:run-42"));
        assert!(!looks_like_pointer("把那个东西弄好"));
        assert!(!looks_like_pointer(""));
    }
}
