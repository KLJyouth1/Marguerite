//! 任务拆解规划（长难复杂任务自动拆解）
//!
//! 对齐 Web UI `types/plans.ts` 契约（PlanRevisionSnapshot / PlanRunSnapshot）：
//! - `plan.analyze`：确定性拆解（复用 Orchestrator 融合路由分析），长任务自动生成
//!   PlanStep 序列（含依赖序），Solo 短任务生成最小三阶段计划
//! - `plan.create` / `plan.list` / `plan.run` / `plan.cancel`：持久化修订 + 运行状态机
//!   （queued → running → completed / cancelled，步骤级 pending/in_progress/completed）
//!
//! 借鉴 TUI 工作台 `update_plan` 的 PlanStep 状态机 + Marguerite `session/plans.py`
//! 的 revision/run 分离（不可变修订 + 运行实例）。
//!
//! # 会话归属与持久化（2026-11-02 长程计划自愈）
//!
//! - 每条 `PlanRun` 携带 `session_id`；旧数据（`plans.json` 里没有该字段）在加载时
//!   归入 [`LEGACY_SESSION_ID`] 并置 `legacy_session=true`，绝不静默当成新会话。
//! - 存储从单一 `data_dir/plans.json` 改为 `data_dir/plans/<session>.json`，一会话一文件；
//!   旧 `plans.json` 只在 `plans/` 里还没有 legacy 文件时被**一次性**读入（不删原件）。
//! - `plans.list` / `prune` / `cancel` 等接口按会话过滤，避免 A 会话的计划出现在 B 会话。
//!
//! # 失败隔离与终态
//!
//! 单步失败只把**下游**（依赖闭包）标记为 `blocked`，无依赖的旁支继续执行；
//! 整条运行结束时区分 `partial`（有已完成步骤）与 `failed`（无任何完成步骤），
//! 不再用「失败即取消整条 run」把可交付的半成品一起丢掉。

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::memory::embedding::EmbeddingProvider;
use crate::orchestration::Orchestrator;
use crate::persistence::config::Config;

/// 复杂任务计划驱动长执行（自动拆解 + 分步长续航）
pub mod runner;

/// 步骤级检查点（断点续跑 + 账本对接；二期替代「整任务重发」）
pub mod checkpoint;

/// Plan-mode 审批闭环（DSH plan-mode 二开，Track 4）
pub mod approval;

/// 旧数据（无 `session_id`）的归档会话键。**必须是稳定字面量**：
/// 迁移后界面/日志靠它说明「这条 run 来自旧计划库，不知道属于哪个会话」。
pub const LEGACY_SESSION_ID: &str = "legacy";

/// 新调用未携带会话键时的归属。与既有 `plans.run` 产品事件口径一致
/// （`params.session.unwrap_or("default")`），避免凭空造第三个未知会话。
pub const DEFAULT_SESSION_ID: &str = "default";

/// 单条运行实例最多自动重规划几次（防止「重规划 → 再失败 → 再重规划」无限烧额度）。
///
/// 3 次足以覆盖「产物缺失 / 同类连续失败 / 预算将尽」各触发一次；
/// 超出后不再生成新修订，按真实失败收口。
pub const MAX_AUTO_REPLANS_PER_RUN: u32 = 3;

/// 重规划差异阈值：当前步骤与执行观测的向量余弦低于该值判定「偏离计划」
const REPLAN_THRESHOLD: f64 = 0.15;

/// 前瞻窗口上限：重规划时最多向前考察多少个**未完成**步骤（含当前步）。
///
/// 长计划（如 20 步）里「第 15 步」与观测相似并不构成「已推进到第 15 步」的证据；
/// 限定窗口既避免整段计划被一次误判跳掉，也让判定成本与计划长度解耦。
const REPLAN_LOOKAHEAD_WINDOW: usize = 4;

/// 前瞻跳步的相对优势门槛：命中步相似度须高出当前步该幅度。
///
/// 近义标题（「实施与产出」/「实施与验证」）容易互相串味，只按绝对阈值判定会误跳步。
const REPLAN_ADVANCE_MARGIN: f64 = 0.1;

/// 计划步骤状态（对齐 webui `PlanRunStepStatus`）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepStatus {
    Pending,
    InProgress,
    Completed,
    Blocked,
    Skipped,
}

/// 计划运行状态（对齐 webui `PlanRunStatus`）
///
/// `Partial` / `Failed` 是 2026-11-02 新增的**真实终态**：
/// - `Partial`：至少一步完成，同时存在失败/被阻塞的下游（半成品可交付）；
/// - `Failed`：没有任何步骤完成。
///
/// 二者与 `Cancelled` 的差别是「谁导致结束」：取消是外部意志，失败是执行结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    Queued,
    Running,
    Paused,
    Blocked,
    Completed,
    Cancelled,
    Superseded,
    Partial,
    Failed,
}

impl fmt::Display for RunStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl RunStatus {
    fn as_str(self) -> &'static str {
        match self {
            RunStatus::Queued => "queued",
            RunStatus::Running => "running",
            RunStatus::Paused => "paused",
            RunStatus::Blocked => "blocked",
            RunStatus::Completed => "completed",
            RunStatus::Cancelled => "cancelled",
            RunStatus::Superseded => "superseded",
            RunStatus::Partial => "partial",
            RunStatus::Failed => "failed",
        }
    }

    /// 是否已落终态（不会再自行推进；`Partial`/`Failed` 可被显式 resume 重新打开）。
    pub fn is_terminal(self) -> bool {
        matches!(
            self,
            RunStatus::Completed
                | RunStatus::Cancelled
                | RunStatus::Superseded
                | RunStatus::Partial
                | RunStatus::Failed
        )
    }
}

/// 计划修订（不可变）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanRevision {
    pub revision_id: String,
    pub plan_id: String,
    pub parent_revision_id: Option<String>,
    pub generation: u32,
    pub title: String,
    pub markdown: String,
    pub steps: Vec<Value>, // PlanRevisionStep
    /// 编排形态**机器键**（[`crate::domain::AgentMode::as_key`]，如 `"pipeline"`）。
    ///
    /// A5：只下发机器键，展示名由前端按 i18n 渲染；旧修订无此字段 → `None`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strategy: Option<String>,
    /// 决策理由（引擎自述文本）；旧修订无此字段 → `None`。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rationale: Option<String>,
    /// D-05/T08：需求文本的**归一化指纹**（16 位弱哈希，仅用于去重复用，
    /// 不作安全用途）。旧计划无此字段 → `None`（天然不参与复用）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    /// 归属会话（与 `PlanRun.session_id` 同一命名空间）。
    ///
    /// 旧修订没有该字段 ⇒ 反序列化回落 [`LEGACY_SESSION_ID`]，并在加载时置
    /// `legacy_session=true`。修订本身仍**不可变**，会话归属只决定它被哪个会话列出/复用。
    #[serde(default = "default_session_id", alias = "sessionId")]
    pub session_id: String,
    /// 是否来自旧 `plans.json`（迁移补标）。界面据此显示「旧计划（会话未知）」。
    #[serde(default)]
    pub legacy_session: bool,
    /// 是否已被后续修订取代（回滚时旧修订是**目标**，当前修订才是被取代的那个）。
    ///
    /// 不物理删除：`plans.rollback` 只翻 `current` / `superseded` 标记，历史始终可查。
    #[serde(default)]
    pub superseded: bool,
    /// 取代它的修订 id（`superseded=true` 时给出；旧数据缺省 `None`）。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub superseded_by: Option<String>,
    pub current: bool,
    pub created_at: u64,
}

fn default_session_id() -> String {
    LEGACY_SESSION_ID.to_string()
}

fn default_state_revision() -> u64 {
    1
}

/// 运行状态版本 +1（饱和，不 panic）。
fn bump_state(run: &mut PlanRun) {
    run.state_revision = run.state_revision.saturating_add(1);
}

/// D-05/T08：需求文本归一化指纹——trim + 空白折叠 + 小写 + sha256 前 16 hex。
///
/// **弱哈希声明**：仅用于「同一需求重复规划」的去重/复用匹配，不承担任何安全用途
/// （16 hex = 64 bit，足够避免日常重试碰撞，且不含敏感信息）。
pub fn normalize_fingerprint(text: &str) -> String {
    let normalized = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(normalized.as_bytes());
    digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// 执行前清单项（对齐 webui `PlanRunChecklistItem`，camelCase 序列化）
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChecklistItem {
    pub step_id: String,
    pub title: String,
    pub checked: bool,
}

/// 重规划判定模式（对齐 webui `PlanReplanInfo.mode`）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ReplanMode {
    /// 观测仍在当前步骤范围内 → 计划有效，不改动运行
    OnPlan,
    /// 观测命中的是**后续**步骤 → 计划已实际推进过去（前瞻跳步）
    Advance,
    /// 观测与剩余计划均不相关 → 判定偏离，重新拆解
    Rebuild,
}

impl ReplanMode {
    fn as_str(self) -> &'static str {
        match self {
            ReplanMode::OnPlan => "on_plan",
            ReplanMode::Advance => "advance",
            ReplanMode::Rebuild => "rebuild",
        }
    }
}

/// 前瞻命中项（真实向量比对结果，非占位值）
#[derive(Debug, Clone)]
struct LookaheadHit {
    step_id: String,
    title: String,
    similarity: f64,
    /// 相对当前步的前向距离（0 = 当前步本身）
    distance: usize,
}

/// 动态重规划结果（B4 + 前瞻）
#[derive(Debug, Clone)]
struct ReplanOutcome {
    /// 是否判定偏离计划（触发新修订）
    deviated: bool,
    /// 当前步骤与执行观测的向量余弦
    similarity: f64,
    /// 前瞻判定模式
    mode: ReplanMode,
    /// 判定是否已落到运行实例（`advance` 需显式 `apply`；`rebuild` 生成修订即算落地）
    applied: bool,
    /// 前瞻窗口内逐步相似度（含当前步，distance=0）
    lookahead: Vec<Value>,
    /// 前瞻命中步（无命中为 null）
    best_match: Value,
    /// 实际被跳过的步骤数（仅 advance 且落地时非 0）
    skipped_steps: usize,
    /// advance 判定下将被跳过的步骤 id（未落地时即为「建议」）
    proposed_skipped: Vec<String>,
    /// advance 判定因前置未完成而不能落地时的前置步骤 id
    blocked_by_deps: Vec<String>,
    /// 重规划前剩余代价（实测样本，无样本则为 null）
    cost_before: Value,
    /// 重规划后剩余代价（rebuild 为新计划的投影代价）
    cost_after: Value,
    /// 偏离时生成的新修订
    revision: Option<PlanRevision>,
}

/// 重规划结果基底：各分支只覆盖自己关心的字段，避免每处重复构造全部字段。
fn base_outcome(mode: ReplanMode, similarity: f64, cost_before: Value) -> ReplanOutcome {
    ReplanOutcome {
        deviated: mode == ReplanMode::Rebuild,
        similarity,
        mode,
        applied: false,
        lookahead: Vec::new(),
        best_match: Value::Null,
        skipped_steps: 0,
        proposed_skipped: Vec::new(),
        blocked_by_deps: Vec::new(),
        cost_after: cost_before.clone(),
        cost_before,
        revision: None,
    }
}

/// 计划运行实例
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanRun {
    pub run_id: String,
    pub plan_id: String,
    pub revision_id: String,
    /// 本条运行归属的会话键（`ws.*` / `tui.*` …）。
    ///
    /// 旧数据没有该字段 ⇒ 反序列化回落 [`LEGACY_SESSION_ID`]，加载时补
    /// `legacy_session=true`。**绝不**把缺失当成 `"default"`：那会把「不知道」
    /// 伪装成一个真实存在的会话。
    #[serde(default = "default_session_id", alias = "sessionId")]
    pub session_id: String,
    /// 是否由旧 `plans.json` 迁移而来（会话归属未知）。
    #[serde(default)]
    pub legacy_session: bool,
    pub status: RunStatus,
    /// 运行状态版本号（每次 store 变更 +1）。
    ///
    /// 前端 `shouldAdoptSameRun` 用它对账事件顺序：`paused → running` 这类**非终态**
    /// 跃迁在状态版本相同的情况下会被当成乱序丢弃（旧实现硬编码 1）。
    #[serde(default = "default_state_revision")]
    pub state_revision: u64,
    pub current_step_id: Option<String>,
    pub steps: Vec<Value>, // PlanRunStepSnapshot（含 result / parallel）
    /// 执行前清单（B4：`plans.run` 前置生成，逐项勾选推进）
    pub checklist: Vec<ChecklistItem>,
    /// 最近并行子任务批（B4：`plans.parallel.run` 扇出聚合结果）
    pub parallel_batch: Option<Value>,
    /// 最近重规划 diff（B4：`plans.replan` 触发后记录）
    pub replan: Option<Value>,
    /// 最近一次回滚记录（`plans.rollback`：fromRevisionId / toRevisionId / reason）。
    ///
    /// 回滚后 `replan` 会被清空（它描述的是「被回滚掉的那次重规划」），
    /// 回滚事实单独留在本字段，界面据此显示「已回滚到上一版计划」。
    #[serde(default)]
    pub rollback: Option<Value>,
    /// 已自动重规划次数（封顶 [`MAX_AUTO_REPLANS_PER_RUN`]；手动 `plans.replan` 不计）。
    #[serde(default)]
    pub replan_count: u32,
    pub created_at: u64,
    pub started_at: Option<u64>,
    pub finished_at: Option<u64>,
    pub terminal_reason: Option<String>,
}

/// 计划读写线程（惰性启动）。
///
/// 磁盘 IO 仍在专用线程中合并执行，但每个会话都有明确的待写、已落盘或失败状态。
/// 终态视图在快照尚未确认时必须返回 `persisted:false`，不能把「已投递」当成「已落盘」。
#[derive(Debug)]
struct PlanWriteRequest {
    session: String,
    path: PathBuf,
    raw: String,
    ack: Option<std::sync::mpsc::Sender<Result<(), String>>>,
}

#[derive(Debug, Clone, Default)]
struct PlanPersistenceStatus {
    persisted: bool,
    pending: bool,
    error: Option<String>,
}

static PLAN_WRITE_TX: std::sync::OnceLock<std::sync::mpsc::Sender<PlanWriteRequest>> =
    std::sync::OnceLock::new();

fn plan_persistence_registry() -> &'static Mutex<HashMap<String, PlanPersistenceStatus>> {
    static REGISTRY: OnceLock<Mutex<HashMap<String, PlanPersistenceStatus>>> = OnceLock::new();
    REGISTRY.get_or_init(|| Mutex::new(HashMap::new()))
}

fn set_plan_persistence(session: &str, persisted: bool, pending: bool, error: Option<String>) {
    plan_persistence_registry()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(
            session.to_string(),
            PlanPersistenceStatus {
                persisted,
                pending,
                error,
            },
        );
}

fn plan_persistence(session: &str) -> PlanPersistenceStatus {
    plan_persistence_registry()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(session)
        .cloned()
        .unwrap_or_else(|| PlanPersistenceStatus {
            // 启动后读到的既有计划确实来自磁盘；新会话则由 save 先登记 pending。
            persisted: PlanStore::session_path(session).is_file(),
            pending: false,
            error: None,
        })
}

fn write_plan_snapshot(session: &str, path: &Path, raw: &str) -> Result<(), String> {
    let result = (|| {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("创建计划快照目录失败 {}: {e}", dir.display()))?;
        }
        crate::persistence::write_json_atomic(path, raw)
            .map_err(|e| format!("写入计划快照失败 {}: {e}", path.display()))
    })();
    match &result {
        Ok(()) => set_plan_persistence(session, true, false, None),
        Err(error) => {
            set_plan_persistence(session, false, false, Some(error.clone()));
        }
    }
    result
}

fn plan_write_tx() -> Option<&'static std::sync::mpsc::Sender<PlanWriteRequest>> {
    Some(PLAN_WRITE_TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<PlanWriteRequest>();
        let spawned = std::thread::Builder::new()
            .name("marguerite-plan-writer".to_string())
            .spawn(move || {
                while let Ok(first) = rx.recv() {
                    // 合并连续快照：同一文件只落最后一份，更早的中间态已被后续状态覆盖。
                    let mut pending = HashMap::new();
                    for request in std::iter::once(first).chain(rx.try_iter()) {
                        let barrier = request.ack.is_some();
                        pending.insert(request.path.clone(), request);
                        if barrier {
                            break;
                        }
                    }
                    for (path, request) in pending {
                        let session = request.session;
                        let result = write_plan_snapshot(&session, &path, &request.raw);
                        if let Err(error) = &result {
                            tracing::warn!(session = %session, error = %error, "计划快照异步落盘失败");
                        }
                        if let Some(ack) = request.ack {
                            if ack.send(result).is_err() {
                                tracing::debug!("计划写入确认通道已关闭，等待方收不到本次结果");
                            }
                        }
                    }
                }
            });
        if spawned.is_err() {
            tracing::warn!("计划库写线程启动失败，发送方会记录持久化失败");
        }
        tx
    }))
}

/// 终态运行实例的保留条数（W4②；非终态一律保留，不受此数约束）。
const RUN_HISTORY_KEEP: usize = 200;

/// 单会话计划快照（`data_dir/plans/<session>.json` 的文件格式）。
///
/// 与 [`PlanStore`] 的扁平字段刻意分开：文件里只装**本会话**的修订与运行，
/// `runs_pruned` 是全局计数（每次 save 都写同一值，加载时取 max，不求和）。
#[derive(Debug, Default, Serialize, Deserialize)]
struct SessionPlanFile {
    #[serde(default)]
    session_id: String,
    #[serde(default)]
    revisions: Vec<PlanRevision>,
    #[serde(default)]
    runs: Vec<PlanRun>,
    #[serde(default)]
    runs_pruned: u64,
}

/// 计划存储（单例 + 按会话落盘 `data_dir/plans/<session>.json`）
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct PlanStore {
    pub revisions: Vec<PlanRevision>,
    pub runs: Vec<PlanRun>,
    next_generation: u32,
    /// 历史运行实例被回收的累计条数（W4②）。旧文件缺字段 ⇒ `default` 为 0。
    ///
    /// 这不是装饰：删掉用户的历史却不留任何可查的痕迹，界面就只能把
    /// 「已经裁了 800 条」显示成「你一共只有 200 条运行记录」——
    /// 本项目明令禁止这种「不知道/不存在」冒充（见 R57）。
    #[serde(default)]
    pub runs_pruned: u64,
}

/// 显式并行步骤的硬依赖尚未满足。
pub const PLAN_STEP_DEPENDENCY_NOT_READY: &str = "PLAN_STEP_DEPENDENCY_NOT_READY";
/// 显式指定的步骤不存在；不得静默返回空批成功。
pub const PLAN_STEP_NOT_FOUND: &str = "PLAN_STEP_NOT_FOUND";
/// 显式 opt-in 后，隐式纳入依赖的审计事件。
pub const PLAN_PARALLEL_DEPENDENCIES_INCLUDED: &str = "plan.parallel.dependencies_included";
const PLAN_DEPENDENCY_AUDIT_FAILED: &str = "PLAN_DEPENDENCY_AUDIT_FAILED";

/// 一次并行调用的授权范围与拓扑执行波次。
#[derive(Debug)]
pub(crate) struct ParallelTargetSelection {
    pub waves: Vec<Vec<(String, String)>>,
    pub included_dependencies: Vec<String>,
    pub dependencies: HashMap<String, Vec<String>>,
}

fn dependency_not_ready_error(
    run: &PlanRun,
    requested: &[String],
    relations: &[(String, String)],
    include_dependencies: bool,
) -> Value {
    let mut missing: Vec<Value> = Vec::new();
    for (target, dependency) in relations {
        if let Some(existing) = missing
            .iter_mut()
            .find(|item| item["step_id"].as_str() == Some(dependency))
        {
            if let Some(blocked_by) = existing["blocked_by"].as_array_mut() {
                blocked_by.push(json!(target));
            }
            continue;
        }
        let step = run
            .steps
            .iter()
            .find(|step| step["stepId"].as_str() == Some(dependency));
        let status = step
            .and_then(|step| step["status"].as_str())
            .unwrap_or("missing");
        let result = step
            .and_then(|step| step["result"].as_str())
            .unwrap_or_default();
        let (reason, detail) = if status == "failed"
            && (result.contains("产物缺失") || result.contains("产物未通过"))
        {
            ("artifact_missing", "产物缺失")
        } else if status == "failed" {
            ("failed", "跑了但失败")
        } else {
            ("not_run", "没跑")
        };
        missing.push(json!({
            "step_id": dependency,
            "title": step
                .and_then(|step| step["title"].as_str())
                .unwrap_or("未知依赖步骤"),
            "reason": reason,
            "detail": detail,
            "blocked_by": [target],
        }));
    }
    let blocked_by: Vec<Value> = relations
        .iter()
        .map(|(target, dependency)| {
            let title = run
                .steps
                .iter()
                .find(|step| step["stepId"].as_str() == Some(target))
                .and_then(|step| step["title"].as_str())
                .unwrap_or("未知目标步骤");
            json!({ "step_id": target, "title": title, "missing_step_id": dependency })
        })
        .collect();
    let hint = if include_dependencies {
        "依赖关系存在环或缺失步骤，请先修正计划后重试"
    } else {
        "先把上述步骤跑完，或传 include_dependencies=true 显式授权本次一并执行"
    };
    json!({
        "error": PLAN_STEP_DEPENDENCY_NOT_READY,
        "code": PLAN_STEP_DEPENDENCY_NOT_READY,
        "requested": requested,
        "missing": missing,
        "blocked_by": blocked_by,
        "hint": hint,
    })
}

fn parallel_dependency_audit_record(
    run_id: &str,
    session: &str,
    requested: &[String],
    included: &[String],
) -> crate::audit_store::AuditRecord {
    let target = json!({
        "event": PLAN_PARALLEL_DEPENDENCIES_INCLUDED,
        "run_id": run_id,
        "requested": requested,
        "included": included,
        "triggered_by": session,
    });
    crate::audit_store::AuditRecord::new(
        chrono::Utc::now().to_rfc3339(),
        session,
        format!("event.{PLAN_PARALLEL_DEPENDENCIES_INCLUDED}"),
        target.to_string(),
        "ok",
    )
}

pub(crate) fn audit_parallel_dependency_inclusions(
    run_id: &str,
    session: &str,
    requested: &[String],
    included: &[String],
) -> Result<(), String> {
    if included.is_empty() {
        return Ok(());
    }
    let store =
        crate::audit_store::AuditStore::open_default().map_err(|error| error.to_string())?;
    store
        .append(parallel_dependency_audit_record(
            run_id, session, requested, included,
        ))
        .map(|_| ())
        .map_err(|error| error.to_string())
}

impl PlanStore {
    /// 按会话隔离的计划目录。
    fn plans_dir() -> PathBuf {
        Config::data_dir().join("plans")
    }

    /// 旧版单一计划库（只读；迁移后不再写入它）。
    // 保留给旧 `plans.json` 的一次性迁移读取；当前调用方已移除，显式允许死代码。
    #[allow(dead_code)]
    fn legacy_path() -> PathBuf {
        Config::data_dir().join("plans.json")
    }

    /// 会话键 → 安全文件名（保留 `[A-Za-z0-9._-]`，其余替换为 `_`）。
    ///
    /// 若清洗改变了原键（可能发生碰撞），追加 8 hex 指纹；碰撞不再是「两个会话
    /// 悄悄共享一份文件」这种数据损坏，而是两份可区分的历史。
    fn session_file_name(session: &str) -> String {
        let raw = if session.trim().is_empty() {
            DEFAULT_SESSION_ID
        } else {
            session
        };
        let mut safe: String = raw
            .chars()
            .map(|ch| {
                if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
                    ch
                } else {
                    '_'
                }
            })
            .collect();
        if safe.is_empty() || safe == "." || safe == ".." || safe.starts_with('.') {
            safe = format!("s_{safe}");
        }
        let mut changed = safe != raw;
        if safe.len() > 64 {
            safe.truncate(48);
            changed = true;
        }
        if changed {
            use sha2::{Digest, Sha256};
            let digest = Sha256::digest(raw.as_bytes());
            let tag: String = digest.iter().take(4).map(|b| format!("{b:02x}")).collect();
            safe.push('-');
            safe.push_str(&tag);
        }
        format!("{safe}.json")
    }

    fn session_path(session: &str) -> PathBuf {
        Self::plans_dir().join(Self::session_file_name(session))
    }

    /// 迁移完成标记（位于 `data_dir` 根，**不在** `plans/` 内）。
    ///
    /// 为什么必须放在外层：若标记随 `plans/` 一起被删，旧 `plans.json` 会在下次启动
    /// 被误读回来（把迁移前的旧状态重新灌进内存）。标记放在 data_dir 根，
    /// 即使有人删掉整个 `plans/` 目录，旧文件也不会再被读入。
    fn legacy_marker_path(data_dir: &Path) -> PathBuf {
        data_dir.join(".plans-legacy-migrated")
    }

    fn load() -> Self {
        Self::load_from(&Config::data_dir())
    }

    /// [`Self::load`] 的「目录由调用方给」版本（单测用临时目录验证迁移窗口）。
    fn load_from(data_dir: &Path) -> Self {
        let mut store = Self::default();
        let plans_dir = data_dir.join("plans");
        let legacy_path = data_dir.join("plans.json");
        let marker_path = Self::legacy_marker_path(data_dir);
        let legacy_migrated = marker_path.exists();
        let mut legacy_file_seen = false;
        if let Ok(entries) = std::fs::read_dir(&plans_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|x| x.to_str()) != Some("json") {
                    continue;
                }
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default()
                    .to_string();
                if name == Self::session_file_name(LEGACY_SESSION_ID) {
                    legacy_file_seen = true;
                }
                let Ok(raw) = std::fs::read_to_string(&path) else {
                    continue;
                };
                match serde_json::from_str::<Value>(&raw) {
                    Ok(value) => store.adopt_snapshot(value, false),
                    Err(e) => {
                        tracing::warn!(path = %path.display(), err = %e, "计划会话文件解析失败，已跳过")
                    }
                }
            }
        }
        // 旧 `plans.json` 只在「迁移标记不存在」且「还没有 legacy 会话文件」时读入。
        // 标记存在 ⇒ 即使 plans/ 被删也绝不回读（避免旧状态复活）。
        if !legacy_migrated && !legacy_file_seen {
            if let Ok(raw) = std::fs::read_to_string(&legacy_path) {
                match serde_json::from_str::<Value>(&raw) {
                    Ok(value) => {
                        store.adopt_snapshot(value, true);
                        // 先确保迁移后的 legacy 会话文件真实落盘，再写标记；
                        // 写失败时不写标记 ⇒ 下次启动仍会回读旧文件（宁可重读不可丢数据）。
                        if store.persist_session_file(&plans_dir, LEGACY_SESSION_ID) {
                            write_legacy_marker(&marker_path);
                        } else {
                            tracing::warn!(
                                path = %plans_dir.display(),
                                "迁移后的 legacy 会话文件写入失败，暂不写迁移标记"
                            );
                        }
                    }
                    Err(e) => tracing::warn!(
                        path = %legacy_path.display(),
                        err = %e,
                        "旧 plans.json 解析失败（保留原件，不阻塞启动）"
                    ),
                }
            }
        } else if legacy_file_seen || legacy_migrated {
            // 迁移后的 legacy 会话文件已存在（或标记已在）⇒ 补一次标记，
            // 防止用户后续删掉 plans/ 时旧文件被重新读入。
            write_legacy_marker(&marker_path);
        }
        store.mark_interrupted_runs();
        // W4②：启动即把历史 run 裁进窗口（只动内存；磁盘等下一次 save 顺带收敛，
        // 不专门多写一遍 —— 那次「为了变小而写」正是本轮要消灭的多余写入）。
        store.prune_runs();
        store
    }

    /// 把一份会话快照并入内存 store。
    ///
    /// `force_legacy=true` 表示来源是旧 `plans.json`：其中每条修订/运行都归入
    /// [`LEGACY_SESSION_ID`] 并置 `legacy_session=true`。这是**迁移的唯一入口**，
    /// 单测直接喂旧格式 JSON 即可验证「缺失 session_id → legacy + 标注」。
    fn adopt_snapshot(&mut self, mut raw: Value, force_legacy: bool) {
        let Some(obj) = raw.as_object_mut() else {
            return;
        };
        for key in ["revisions", "runs"] {
            let Some(items) = obj.get_mut(key).and_then(Value::as_array_mut) else {
                continue;
            };
            for item in items.iter_mut() {
                let Some(entry) = item.as_object_mut() else {
                    continue;
                };
                let missing = !entry.contains_key("session_id") && !entry.contains_key("sessionId");
                if force_legacy || missing {
                    entry.insert(
                        "session_id".to_string(),
                        json!(LEGACY_SESSION_ID.to_string()),
                    );
                    entry.insert("legacy_session".to_string(), json!(true));
                }
            }
        }
        let Ok(file) = serde_json::from_value::<SessionPlanFile>(raw) else {
            tracing::warn!("计划会话快照结构不合法，已跳过");
            return;
        };
        for rev in file.revisions {
            if self
                .revisions
                .iter()
                .any(|r| r.revision_id == rev.revision_id)
            {
                continue;
            }
            self.next_generation = self.next_generation.max(rev.generation);
            self.revisions.push(rev);
        }
        for run in file.runs {
            if self.runs.iter().any(|r| r.run_id == run.run_id) {
                continue;
            }
            self.runs.push(run);
        }
        // 计数是全局的：多个会话文件写的是同一值，取 max 而不是求和。
        self.runs_pruned = self.runs_pruned.max(file.runs_pruned);
    }

    /// 进程重启后仍在 `running` 的 run 视为被中断：置 `paused` + `terminal_reason`。
    ///
    /// 绝不能直接改成 `completed`（那会把没跑完的任务伪装成成功），
    /// 也不直接重跑（用户可能已经改代码/改环境）；等 `plans.resume` 或再次
    /// `plans.implement` 从检查点续跑。
    fn mark_interrupted_runs(&mut self) {
        let mut count = 0usize;
        for run in self.runs.iter_mut() {
            if run.status == RunStatus::Running {
                run.status = RunStatus::Paused;
                run.terminal_reason = Some("interrupted".to_string());
                for step in &mut run.steps {
                    if step["dispatchedTool"].is_string() && step["status"] != "completed" {
                        step["status"] = json!("pending_confirmation");
                        step["reason"] = json!("外部动作回执待确认");
                        run.terminal_reason = Some("pending_confirmation".into());
                    }
                }
                bump_state(run);
                count += 1;
            }
        }
        if count > 0 {
            tracing::info!(
                count,
                "计划运行在重启后被标记为 paused（可从步骤检查点续跑）"
            );
        }
    }

    /// 裁剪历史运行实例（W4②），按会话分组执行，返回本次被回收的条数。
    ///
    /// 为什么必须裁：每次 `save()` 都会重写**该会话的整份快照**（见写线程注释），
    /// 实测 463 KB / 194 runs，而计划执行路径上每步会 save 多次。封顶条数后，
    /// 单次重写成本同时封顶。
    ///
    /// 保留口径（三条红线）：
    /// - **只裁终态**（Completed / Cancelled / Superseded / Partial / Failed）。
    ///   Running / Queued / Paused / Blocked 一条都不删 —— 删掉没跑完的 run 会让
    ///   `run_id` 查不到、状态机断线，那是数据损坏，不是清理。
    /// - 按结束时间倒序留最新 [`RUN_HISTORY_KEEP`] 条，其余回收并留痕。
    /// - **按会话独立计数**：A 会话的历史再多，也不会把 B 会话的 run 挤掉。
    fn prune_runs(&mut self) -> usize {
        let mut sessions: Vec<String> = self.runs.iter().map(|r| r.session_id.clone()).collect();
        sessions.sort();
        sessions.dedup();
        sessions
            .iter()
            .map(|s| self.prune_runs_for_session(s))
            .sum()
    }

    /// 单会话裁剪（`plans.list` / 清理接口按会话过滤的底层实现）。
    fn prune_runs_for_session(&mut self, session: &str) -> usize {
        let key = |r: &PlanRun| {
            (
                r.finished_at.unwrap_or(r.created_at),
                r.created_at,
                r.run_id.clone(),
            )
        };
        // 排序键带 run_id 兜底：同一毫秒结束的多条 run 也得有确定先后，
        // 否则「保留哪 200 条」随到达顺序漂移 —— 同一份文件两次启动裁掉不同批次，
        // 用户视角就是随机失忆。
        let mut terminal: Vec<usize> = self
            .runs
            .iter()
            .enumerate()
            .filter(|(_, r)| r.session_id == session && r.status.is_terminal())
            .map(|(i, _)| i)
            .collect();
        if terminal.len() <= RUN_HISTORY_KEEP {
            return 0;
        }
        terminal.sort_by(|&a, &b| key(&self.runs[b]).cmp(&key(&self.runs[a])));
        let drop: HashSet<usize> = terminal[RUN_HISTORY_KEEP..].iter().copied().collect();

        // 选完「丢哪些」再回到**原顺序**做 retain：直接 sort self.runs 会改写 run 的
        // 相对顺序，而 `plans.list` 正是按这个顺序喂给前端的 —— 清理不该顺手把
        // 列表排序也改了（那是用户看得见的行为变化，不在本次范围内）。
        let before = self.runs.len();
        let mut idx = 0usize;
        self.runs.retain(|_| {
            let keep = !drop.contains(&idx);
            idx += 1;
            keep
        });
        let removed = before - self.runs.len();
        if removed > 0 {
            self.runs_pruned += removed as u64;
            tracing::info!(
                removed,
                retained = self.runs.len(),
                total_pruned = self.runs_pruned,
                keep = RUN_HISTORY_KEEP,
                session,
                "计划历史运行实例已按会话裁剪（只裁终态；累计计数落盘，界面可如实显示）"
            );
        }
        removed
    }

    /// 当前保留的 run 条数（单测与 W7 存储面板用）。
    pub fn retained_runs(&self) -> usize {
        self.runs.len()
    }

    /// 落盘（见 `save` 的说明：序列化后投递给专用写线程，避免同步磁盘 IO
    /// 占住 tokio worker 而拖停同 runtime 的 WS 事件循环）。
    ///
    /// **按会话一文件**：只序列化本会话的修订/运行，A 会话的写不会重写 B 的盘上数据。
    fn save(&self) {
        let mut sessions: Vec<String> = self
            .revisions
            .iter()
            .map(|r| r.session_id.clone())
            .chain(self.runs.iter().map(|r| r.session_id.clone()))
            .collect();
        sessions.sort();
        sessions.dedup();
        for session in sessions {
            let snapshot = SessionPlanFile {
                session_id: session.clone(),
                revisions: self
                    .revisions
                    .iter()
                    .filter(|r| r.session_id == session)
                    .cloned()
                    .collect(),
                runs: self
                    .runs
                    .iter()
                    .filter(|r| r.session_id == session)
                    .cloned()
                    .collect(),
                runs_pruned: self.runs_pruned,
            };
            let path = Self::session_path(&session);
            let raw = match serde_json::to_string_pretty(&snapshot) {
                Ok(raw) => raw,
                Err(error) => {
                    let message = format!("序列化计划快照失败 {session}: {error}");
                    set_plan_persistence(&session, false, false, Some(message.clone()));
                    tracing::warn!(session = %session, error = %message, "计划快照序列化失败");
                    continue;
                }
            };
            set_plan_persistence(&session, false, true, None);
            if let Some(tx) = plan_write_tx() {
                let request = PlanWriteRequest {
                    session: session.clone(),
                    path,
                    raw,
                    ack: None,
                };
                if let Err(error) = tx.send(request) {
                    let message = format!("计划快照写入任务投递失败: {error}");
                    set_plan_persistence(&session, false, false, Some(message.clone()));
                    tracing::warn!(session = %session, error = %message, "计划快照写入任务投递失败");
                }
            } else if let Err(error) = write_plan_snapshot(&session, &path, &raw) {
                tracing::warn!(session = %session, error = %error, "计划快照同步落盘失败");
            }
        }
    }

    /// 同步写某个会话快照（迁移专用：必须在写迁移标记前确保 legacy.json 已落盘，
    /// 否则「标记已写但数据没落盘」会导致下次启动既不能读旧文件、也没有新文件）。
    fn persist_session_file(&self, plans_dir: &Path, session: &str) -> bool {
        let snapshot = self.snapshot_for(session);
        let raw = match serde_json::to_string_pretty(&snapshot) {
            Ok(raw) => raw,
            Err(error) => {
                let message = format!("序列化计划快照失败 {session}: {error}");
                set_plan_persistence(session, false, false, Some(message));
                return false;
            }
        };
        let path = plans_dir.join(Self::session_file_name(session));
        write_plan_snapshot(session, &path, &raw).is_ok()
    }

    /// 指定会话的快照（会话文件写入/单测分组验证共用）。
    fn snapshot_for(&self, session: &str) -> SessionPlanFile {
        SessionPlanFile {
            session_id: session.to_string(),
            revisions: self
                .revisions
                .iter()
                .filter(|r| r.session_id == session)
                .cloned()
                .collect(),
            runs: self
                .runs
                .iter()
                .filter(|r| r.session_id == session)
                .cloned()
                .collect(),
            runs_pruned: self.runs_pruned,
        }
    }

    /// 分析并创建修订（plan.create 入口；`parent_revision_id` 用于重规划生成同 plan 新修订）。
    ///
    /// 会话归属：有父修订则继承父会话，否则落到 [`DEFAULT_SESSION_ID`]。
    /// 需要显式归属的调用方走 [`Self::create_revision_in`]。
    fn create_revision(
        &mut self,
        prompt: &str,
        title: Option<&str>,
        parent_revision_id: Option<&str>,
    ) -> PlanRevision {
        let session = parent_revision_id
            .and_then(|pid| self.find_revision(pid).map(|r| r.session_id.clone()))
            .unwrap_or_else(|| DEFAULT_SESSION_ID.to_string());
        self.create_revision_in(prompt, title, parent_revision_id, &session)
    }

    /// 同 [`Self::create_revision`]，但显式指定会话归属（`plans.create` / 重规划使用）。
    fn create_revision_in(
        &mut self,
        prompt: &str,
        title: Option<&str>,
        parent_revision_id: Option<&str>,
        session_id: &str,
    ) -> PlanRevision {
        let session_id = if session_id.trim().is_empty() {
            DEFAULT_SESSION_ID.to_string()
        } else {
            session_id.to_string()
        };
        let plan_id = parent_revision_id
            .and_then(|pid| self.find_revision(pid).map(|r| r.plan_id.clone()))
            .unwrap_or_else(|| format!("plan-{}", Uuid::new_v4()));
        // 同 plan 旧修订 current 置 false（保持不可变修订 + 单一 current）
        for r in self.revisions.iter_mut() {
            if r.plan_id == plan_id {
                r.current = false;
            }
        }
        let revision_id = format!("rev-{}", Uuid::new_v4());
        self.next_generation += 1;
        let d = decompose(prompt);
        let t = title
            .map(str::to_string)
            .unwrap_or_else(|| derived_title(prompt));
        let rev = PlanRevision {
            revision_id: revision_id.clone(),
            plan_id: plan_id.clone(),
            parent_revision_id: parent_revision_id.map(str::to_string),
            generation: self.next_generation,
            title: t,
            markdown: d.markdown,
            steps: d.steps,
            strategy: Some(d.strategy),
            rationale: Some(d.rationale),
            fingerprint: Some(normalize_fingerprint(prompt)),
            session_id,
            legacy_session: false,
            superseded: false,
            superseded_by: None,
            current: true,
            created_at: now_ms(),
        };
        self.revisions.push(rev.clone());
        self.save();
        rev
    }

    /// M2-C2：基于既有修订派生新修订（步骤级增删改），保留同 plan 谱系与
    /// generation 递增、current 唯一。与 `create_revision` 的区别：不重新
    /// decompose，直接用调用方传来的 `steps`（用户执行前增删改后的步骤），
    /// 保证「计划编辑影响后续 Orchestrator 执行」（后续 `start_run` 消费新 steps）。
    fn spawn_child(
        &mut self,
        parent_revision_id: &str,
        title: String,
        steps: Vec<Value>,
    ) -> Option<PlanRevision> {
        let parent = self.find_revision(parent_revision_id)?.clone();
        // 同 plan 旧修订 current 置 false（保持不可变修订 + 单一 current）
        for r in self.revisions.iter_mut() {
            if r.plan_id == parent.plan_id {
                r.current = false;
            }
        }
        let revision_id = format!("rev-{}", Uuid::new_v4());
        self.next_generation += 1;
        let rev = PlanRevision {
            revision_id: revision_id.clone(),
            plan_id: parent.plan_id.clone(),
            parent_revision_id: Some(parent.revision_id.clone()),
            generation: self.next_generation,
            title: title.clone(),
            markdown: steps_to_markdown(&steps),
            steps,
            // 编辑派生修订沿用父修订的编排形态与决策理由（形态未因步骤增删而改变）。
            strategy: parent.strategy.clone(),
            rationale: parent.rationale.clone(),
            // 编辑派生修订沿用父修订指纹（需求文本未变）。
            fingerprint: parent.fingerprint.clone(),
            // 编辑派生修订沿用父修订的会话归属（同一会话继续编辑同一计划）。
            session_id: parent.session_id.clone(),
            legacy_session: parent.legacy_session,
            superseded: false,
            superseded_by: None,
            current: true,
            created_at: now_ms(),
        };
        self.revisions.push(rev.clone());
        self.save();
        Some(rev)
    }

    /// D-05/T08：按指纹找最近一次**终态成功**的修订（用于「继续上次计划」候选）。
    ///
    /// 只认可存在 `Completed` 运行实例的修订——未跑通/失败的计划不作为复用候选，
    /// 避免把「上次就没成功」的计划推给用户。旧修订无指纹 → 不参与。
    pub fn find_latest_by_fingerprint(&self, fingerprint: &str) -> Option<&PlanRevision> {
        self.find_latest_by_fingerprint_in(fingerprint, None)
    }

    /// 同 [`Self::find_latest_by_fingerprint`]，但只在**指定会话**的历史里找候选。
    ///
    /// 长任务按会话归属后，A 会话跑通的同需求计划不应该作为 B 会话的复用候选：
    /// 用户看不见、也无法确认 B 会话复用到的到底是哪次执行。
    fn find_latest_by_fingerprint_in(
        &self,
        fingerprint: &str,
        session: Option<&str>,
    ) -> Option<&PlanRevision> {
        if fingerprint.is_empty() {
            return None;
        }
        self.revisions
            .iter()
            .filter(|r| r.fingerprint.as_deref() == Some(fingerprint))
            .filter(|r| session.is_none_or(|s| r.session_id == s))
            .filter(|r| {
                self.runs.iter().any(|run| {
                    run.revision_id == r.revision_id && run.status == RunStatus::Completed
                })
            })
            .max_by_key(|r| r.created_at)
    }

    fn find_revision(&self, revision_id: &str) -> Option<&PlanRevision> {
        self.revisions.iter().find(|r| r.revision_id == revision_id)
    }

    /// 创建运行实例（会话继承修订归属；测试与内部便利入口）。
    fn start_run(&mut self, revision_id: &str) -> Option<PlanRun> {
        let session = self
            .find_revision(revision_id)
            .map(|r| r.session_id.clone())
            .unwrap_or_else(|| DEFAULT_SESSION_ID.to_string());
        self.start_run_for(revision_id, &session)
    }

    /// 创建运行实例（显式会话归属）。
    fn start_run_for(&mut self, revision_id: &str, session_id: &str) -> Option<PlanRun> {
        let rev = self.find_revision(revision_id)?.clone();
        let session_id = if session_id.trim().is_empty() {
            rev.session_id.clone()
        } else {
            session_id.to_string()
        };
        let run_id = format!("run-{}", Uuid::new_v4());
        let mut steps: Vec<Value> = Vec::new();
        let first = rev
            .steps
            .first()
            .and_then(|s| s["stepId"].as_str().map(str::to_string));
        for (i, s) in rev.steps.iter().enumerate() {
            let sid = s["stepId"].as_str().unwrap_or_default();
            // `deps` 随运行实例快照一起带走：失败隔离/下游阻塞/简历推进都据此判定，
            // 不再依赖「修订此刻还在不在」（重规划后旧修订仍保留，但运行已换新修订）。
            steps.push(json!({
                "stepId": sid,
                "title": s["title"].as_str().unwrap_or(""),
                "status": if i == 0 { "in_progress" } else { "pending" },
                "deps": s.get("deps").cloned().unwrap_or_else(|| json!([])),
            }));
        }
        // 执行前清单：每步一项，初始未勾选
        let checklist = steps
            .iter()
            .map(|st| ChecklistItem {
                step_id: st["stepId"].as_str().unwrap_or_default().to_string(),
                title: st["title"].as_str().unwrap_or_default().to_string(),
                checked: false,
            })
            .collect();
        let run = PlanRun {
            run_id: run_id.clone(),
            plan_id: rev.plan_id.clone(),
            revision_id: revision_id.to_string(),
            session_id,
            legacy_session: rev.legacy_session,
            status: RunStatus::Running,
            state_revision: 1,
            current_step_id: first,
            steps,
            checklist,
            parallel_batch: None,
            replan: None,
            rollback: None,
            replan_count: 0,
            created_at: now_ms(),
            started_at: Some(now_ms()),
            finished_at: None,
            terminal_reason: None,
        };
        self.runs.push(run.clone());
        // W4②：新建运行是 runs 唯一的增量入口 ⇒ 裁剪挂在这里（只裁本会话），
        // `save()` 的单会话重写成本随窗口封顶（不为了立刻收敛磁盘另开一次写）。
        self.prune_runs_for_session(&run.session_id);
        self.save();
        Some(run)
    }

    /// 取消运行；可限定会话（清理接口按会话过滤）。
    fn cancel_run(&mut self, run_id: &str, session: Option<&str>) -> Option<PlanRun> {
        let run = self
            .runs
            .iter_mut()
            .find(|r| r.run_id == run_id && session.is_none_or(|s| r.session_id == s))?;
        run.status = RunStatus::Cancelled;
        run.finished_at = Some(now_ms());
        for s in run.steps.iter_mut() {
            if s["status"].as_str() == Some("pending") {
                s["status"] = json!("skipped");
            } else if s["status"].as_str() == Some("in_progress") {
                s["status"] = json!("blocked");
            }
        }
        // 清单随步骤终态同步（skipped/blocked 步骤不得显示为已勾选）
        sync_checklist(run);
        bump_state(run);
        let run = run.clone();
        self.save();
        Some(run)
    }

    /// 推进运行（B4 执行前清单）：勾选清单项 / 完成当前步骤并推进
    ///
    /// - `checked` 为 `Some` 时按 `step_id` 勾选/取消清单项；
    /// - `advance=true` 时把当前步骤标记 completed、解开依赖已满足的 blocked 步骤，
    ///   再推进到下一可运行步骤；全部收口后按 [`settle_run_status`] 落到
    ///   `completed` / `partial` / `failed`（不再无条件写成 completed）。
    fn advance_run(
        &mut self,
        run_id: &str,
        step_id: Option<&str>,
        checked: Option<bool>,
        advance: bool,
        hold_for_completion_gate: bool,
    ) -> Option<PlanRun> {
        let idx = self.runs.iter().position(|r| r.run_id == run_id)?;
        let deps = self.dep_map(&self.runs[idx]);
        let run = &mut self.runs[idx];
        if let (Some(sid), Some(chk)) = (step_id, checked) {
            for item in run.checklist.iter_mut() {
                if item.step_id == sid {
                    item.checked = chk;
                }
            }
        }
        if advance {
            if let Some(cid) = run.current_step_id.clone() {
                for st in run.steps.iter_mut() {
                    if st["stepId"].as_str() == Some(cid.as_str()) {
                        st["status"] = json!("completed");
                    }
                }
                // 上游修复/完成后，因它而 blocked 的下游重新回到 pending（依赖序恢复）。
                unblock_satisfied(run, &deps);
                run.current_step_id = first_runnable(run);
                let awaiting_completion_gate = hold_for_completion_gate
                    && !run.steps.is_empty()
                    && run
                        .steps
                        .iter()
                        .all(|step| step["status"] == "completed");
                if awaiting_completion_gate {
                    // 自动计划的步骤事实已齐，但完成门禁尚未裁决：事件与轮询都必须
                    // 继续看到 running，不能提前把 completed 暴露给复用/交付消费者。
                    run.status = RunStatus::Running;
                    run.current_step_id = None;
                    run.finished_at = None;
                    run.terminal_reason = None;
                } else {
                    settle_run_status(run);
                }
            }
            // 清单勾选与步骤状态严格一致（仅 completed 步骤勾选；skipped/blocked 不勾）
            sync_checklist(run);
        }
        bump_state(run);
        let run = run.clone();
        self.save();
        Some(run)
    }

    /// 单步失败：只阻塞**下游依赖闭包**，无关旁支继续可运行；整条 run 的终态由
    /// [`settle_run_status`] 裁决（`partial` / `failed`），不再直接取消整条运行。
    fn fail_step(
        &mut self,
        run_id: &str,
        step_id: &str,
        reason: &str,
    ) -> Option<StepFailureReport> {
        let idx = self.runs.iter().position(|r| r.run_id == run_id)?;
        let deps = self.dep_map(&self.runs[idx]);
        let run = &mut self.runs[idx];
        {
            let st = run
                .steps
                .iter_mut()
                .find(|st| st["stepId"].as_str() == Some(step_id))?;
            st["status"] = if st["dispatchedTool"].is_string() {
                json!("pending_confirmation")
            } else {
                json!("failed")
            };
            st["reason"] = json!(reason);
        }
        let downstream_blocked = block_downstream(run, &deps, step_id, reason);
        run.current_step_id = first_runnable(run);
        settle_run_status(run);
        sync_checklist(run);
        bump_state(run);
        let run = run.clone();
        self.save();
        Some(StepFailureReport {
            run,
            downstream_blocked,
        })
    }

    /// 从步骤检查点恢复：把检查点里 `status=completed` 的步骤补标为已完成，
    /// 把首个 failed 步骤重新打开为 pending（等修复后重试），然后从首个可运行步骤续跑。
    ///
    /// 关键不变量：**已完成的步骤不会再次 dispatch** —— `current_step` 只看
    /// pending/in_progress，completed 天然被跳过；副作用因此不会重复执行。
    fn resume_run_with(
        &mut self,
        run_id: &str,
        completed_step_ids: &[String],
    ) -> Option<RunResumeReport> {
        let idx = self.runs.iter().position(|r| r.run_id == run_id)?;
        let was_interrupted = matches!(
            self.runs[idx].status,
            RunStatus::Paused | RunStatus::Partial | RunStatus::Failed
        );
        let deps = self.dep_map(&self.runs[idx]);
        let run = &mut self.runs[idx];
        let mut restored = 0usize;
        let mut orphaned = 0usize;
        for sid in completed_step_ids {
            match run
                .steps
                .iter_mut()
                .find(|st| st["stepId"].as_str() == Some(sid.as_str()))
            {
                Some(st) => {
                    if st["status"].as_str() != Some("completed") {
                        st["status"] = json!("completed");
                        restored += 1;
                    }
                }
                None => orphaned += 1,
            }
        }
        // 修复后重试：把首个 failed 步骤重新打开（下游仍 blocked，等它真正完成再解锁）。
        let mut reopened = None;
        let mut uncertain = Vec::new();
        for st in &mut run.steps {
            if st["dispatchedTool"].is_string() && st["status"] != "completed" {
                st["status"] = json!("pending_confirmation");
                st["reason"] = json!("外部动作回执待确认");
                if let Some(sid) = st["stepId"].as_str() {
                    uncertain.push(sid.to_owned());
                }
            }
        }
        if was_interrupted {
            for st in run.steps.iter_mut() {
                if st["status"].as_str() == Some("failed") {
                    st["status"] = json!("pending");
                    if let Some(obj) = st.as_object_mut() {
                        obj.remove("reason");
                    }
                    reopened = st["stepId"].as_str().map(str::to_string);
                    break;
                }
            }
        }
        unblock_satisfied(run, &deps);
        for sid in uncertain {
            block_downstream(run, &deps, &sid, "外部动作回执待确认");
        }
        run.status = RunStatus::Running;
        run.finished_at = None;
        run.terminal_reason = None;
        run.current_step_id = first_runnable(run);
        let skipped_steps = count_status(run, "completed");
        settle_run_status(run);
        sync_checklist(run);
        let remaining_steps = count_status(run, "pending") + count_status(run, "in_progress");
        bump_state(run);
        let run = run.clone();
        self.save();
        Some(RunResumeReport {
            run,
            was_interrupted,
            reopened_step: reopened,
            resumed_from_step: self
                .runs
                .iter()
                .find(|r| r.run_id == run_id)
                .and_then(|r| r.current_step_id.clone()),
            restored_steps: restored,
            skipped_steps,
            remaining_steps,
            orphaned_steps: orphaned,
        })
    }

    /// 取运行实例的步骤依赖表（优先用当前修订的 `deps`，旧快照缺 `deps` 时用运行快照）。
    fn dep_map(&self, run: &PlanRun) -> HashMap<String, Vec<String>> {
        let mut map = HashMap::new();
        if let Some(rev) = self.find_revision(&run.revision_id) {
            for s in &rev.steps {
                let Some(sid) = s["stepId"].as_str() else {
                    continue;
                };
                let deps: Vec<String> = s["deps"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                map.insert(sid.to_string(), deps);
            }
        }
        if map.is_empty() {
            for st in &run.steps {
                let Some(sid) = st["stepId"].as_str() else {
                    continue;
                };
                let deps: Vec<String> = st["deps"]
                    .as_array()
                    .map(|arr| {
                        arr.iter()
                            .filter_map(Value::as_str)
                            .map(str::to_string)
                            .collect()
                    })
                    .unwrap_or_default();
                map.insert(sid.to_string(), deps);
            }
        }
        map
    }

    /// 动态重规划（B4 + 前瞻）：多步前瞻判定 + 实测代价模型
    ///
    /// 与单步比对（原实现只看当前步骤）的区别：
    /// - **多步前瞻**：把观测与「当前步 + 窗口内后续未完成步」逐一做向量比对。观测命中
    ///   **后续**步骤说明计划其实已经推进过去（[`ReplanMode::Advance`]）——此时应跳步，
    ///   而不是丢弃整段剩余计划去重新拆解；只有与整个窗口都不相关才是真偏离
    ///   （[`ReplanMode::Rebuild`]）。二者在单步比对下同为「低相似度」，行为被混为一谈。
    /// - **依赖安全**：跳步目标若仍有未完成前置（修订 `deps` DAG），只回报判定、绝不落地，
    ///   避免破坏依赖序导致后续步骤读不到前置产物。
    /// - **代价模型**：以**实测**样本估算重规划前后的剩余代价，无样本时为 null，绝不虚报。
    ///
    /// `apply=false` 时跳步只作为建议返回（丢弃已排定步骤须由调用方显式确认）；
    /// `rebuild` 生成新修订不破坏运行实例，故不受 `apply` 约束（保持既有契约）。
    fn replan_run(
        &mut self,
        run_id: &str,
        observation: &str,
        prompt: &str,
        title: Option<&str>,
        apply: bool,
    ) -> Option<ReplanOutcome> {
        let run = self.runs.iter().find(|r| r.run_id == run_id)?.clone();
        let now = now_ms();
        let cost_before = estimate_cost(&run, now);
        let obs = if observation.trim().is_empty() {
            prompt.trim()
        } else {
            observation.trim()
        };
        let Some(current_idx) = run.current_step_id.as_ref().and_then(|cid| {
            run.steps
                .iter()
                .position(|st| st["stepId"].as_str() == Some(cid.as_str()))
        }) else {
            // 运行已收口（无当前步骤）→ 无重规划对象，保持计划不变。
            return Some(base_outcome(ReplanMode::OnPlan, 0.0, cost_before));
        };
        if obs.is_empty() {
            // 观测为空 = 没有偏离证据 → 不因缺证据改计划。
            return Some(base_outcome(ReplanMode::OnPlan, 0.0, cost_before));
        }

        let hits = lookahead_hits(&run.steps, current_idx, obs);
        let current_sim = hits
            .iter()
            .find(|h| h.distance == 0)
            .map(|h| h.similarity)
            .unwrap_or(0.0);
        let (mode, hit_idx) = decide_replan_mode(current_sim, &hits);
        let lookahead: Vec<Value> = hits.iter().map(hit_json).collect();
        let best_match = hit_idx.map(|i| hit_json(&hits[i])).unwrap_or(Value::Null);

        if mode == ReplanMode::OnPlan {
            let mut o = base_outcome(ReplanMode::OnPlan, current_sim, cost_before);
            o.lookahead = lookahead;
            o.best_match = best_match;
            return Some(o);
        }

        if mode == ReplanMode::Rebuild {
            // 偏离计划：基于观测重新拆解，生成同 plan 子修订（谱系继承 plan_id）
            let rev = self.create_revision_in(obs, title, Some(&run.revision_id), &run.session_id);
            // 新计划的投影代价：沿用实测平均单步耗时，步数换成新计划的步骤数。
            let cost_after = projected_cost(&cost_before, rev.steps.len());
            if let Some(r) = self.runs.iter_mut().find(|r| r.run_id == run_id) {
                r.replan = Some(json!({
                    "mode": ReplanMode::Rebuild.as_str(),
                    "revisionId": rev.revision_id,
                    "planId": rev.plan_id,
                    "previousRevisionId": run.revision_id,
                    "similarity": current_sim,
                    "prompt": obs,
                    "stepsChanged": rev.steps.len(),
                    "bestMatch": best_match,
                    "costBefore": cost_before,
                    "costAfter": cost_after,
                    "createdAt": now,
                }));
                bump_state(r);
            }
            let mut o = base_outcome(ReplanMode::Rebuild, current_sim, cost_before);
            o.applied = true;
            o.lookahead = lookahead;
            o.best_match = best_match;
            o.cost_after = cost_after;
            o.revision = Some(rev);
            self.save();
            return Some(o);
        }

        // ReplanMode::Advance：观测命中后续步骤 → 跳步（跳过其间的未完成步骤）
        let hit = &hits[hit_idx.expect("advance 判定必然带命中下标")];
        let target_idx = current_idx + hit.distance;
        let mut o = base_outcome(ReplanMode::Advance, current_sim, cost_before);
        o.lookahead = lookahead;
        o.best_match = best_match;
        o.proposed_skipped = run
            .steps
            .iter()
            .take(target_idx)
            .skip(current_idx)
            .filter(|st| matches!(st["status"].as_str(), Some("pending" | "in_progress")))
            .filter_map(|st| st["stepId"].as_str().map(str::to_string))
            .collect();
        o.blocked_by_deps = self.unmet_deps(&run, &hit.step_id);
        if !o.blocked_by_deps.is_empty() || !apply {
            // 前置未完成 / 调用方未确认 → 只回报前瞻判定，不改运行。
            return Some(o);
        }
        let skipped_count = o.proposed_skipped.len();
        if let Some(r) = self.runs.iter_mut().find(|r| r.run_id == run_id) {
            for st in r.steps.iter_mut() {
                let sid = st["stepId"].as_str().unwrap_or_default();
                if o.proposed_skipped.iter().any(|s| s == sid) {
                    st["status"] = json!("skipped");
                } else if sid == hit.step_id {
                    st["status"] = json!("in_progress");
                }
            }
            r.current_step_id = Some(hit.step_id.clone());
            // 清单随步骤终态同步（跳过的步骤不得显示为已勾选）
            sync_checklist(r);
        }
        let cost_after = self
            .runs
            .iter()
            .find(|r| r.run_id == run_id)
            .map(|r| estimate_cost(r, now))
            .unwrap_or_else(|| o.cost_before.clone());
        if let Some(r) = self.runs.iter_mut().find(|r| r.run_id == run_id) {
            r.replan = Some(json!({
                "mode": ReplanMode::Advance.as_str(),
                "revisionId": run.revision_id,
                "planId": run.plan_id,
                "previousRevisionId": run.revision_id,
                "similarity": current_sim,
                "prompt": obs,
                "stepsChanged": skipped_count,
                "skippedStepIds": o.proposed_skipped,
                "bestMatch": o.best_match,
                "costBefore": o.cost_before,
                "costAfter": cost_after,
                "createdAt": now,
            }));
            bump_state(r);
        }
        self.save();
        o.applied = true;
        o.skipped_steps = skipped_count;
        o.cost_after = cost_after;
        Some(o)
    }

    /// 自动重规划（runner 三种触发共用）：生成同 plan 的子修订并**落地到运行实例**。
    ///
    /// 与手动 `plans.replan` 的区别：
    /// - 记录稳定 `reasonCode`（`artifact_missing` / `repeated_step_failure` /
    ///   `budget_near_limit`）与旧计划 diff；
    /// - 把新修订**应用**到 `run.steps`（手动 replan 的 rebuild 只生成修订、不换运行）；
    /// - 已完成步骤按 stepId/标题**结算过来**，绝不因重规划重复执行已产生副作用的操作；
    /// - 旧修订本体留在 store（不可变），`previousRevisionId` 记入 replan diff 供回滚。
    /// - 每条运行封顶 [`MAX_AUTO_REPLANS_PER_RUN`] 次，超出后返回 `None` 走真实失败收口。
    fn auto_replan(
        &mut self,
        run_id: &str,
        reason_code: &str,
        detail: &str,
        prompt: &str,
        title: Option<&str>,
    ) -> Option<AutoReplanReport> {
        let run = self.runs.iter().find(|r| r.run_id == run_id)?.clone();
        if run.replan_count >= MAX_AUTO_REPLANS_PER_RUN {
            tracing::warn!(
                run_id = %run_id, reason = reason_code, count = run.replan_count,
                "自动重规划已达上限，不再生成新修订"
            );
            return None;
        }
        let previous_revision_id = run.revision_id.clone();
        if run.steps.iter().any(|s| s["dispatchedTool"].is_string() && s["status"] != "completed") {
            return None;
        }
        let observation = format!(
            "{prompt}\n\n【自动重规划触发：{reason_code}】{detail}\n\
             请保留已完成的成果，重新规划剩余步骤；不要重复已经完成的步骤。"
        );
        // 先在内存中核对候选步骤。自动恢复不能用同一个位置 ID 指代另一件事，
        // 否则旧 checkpoint 会把新任务误判为已完成，原待办也会从恢复视图消失。
        let parent = self.find_revision(&previous_revision_id)?;
        let mut candidate = parent.clone();
        candidate.steps = decompose(&observation).steps;
        sanitize_replan_revision(&mut candidate);
        let preserves_steps = run.steps.iter().all(|old| {
            candidate.steps.iter().any(|new| {
                new["stepId"] == old["stepId"] && new["title"] == old["title"]
            })
        });
        let steps = if preserves_steps {
            candidate.steps
        } else {
            parent.steps.clone()
        };
        let title = title.unwrap_or(&parent.title).to_string();
        let new_rev = self.spawn_child(&previous_revision_id, title, steps)?;

        let old_steps = run.steps.clone();
        let old_ids: HashSet<String> = old_steps
            .iter()
            .filter_map(|st| st["stepId"].as_str().map(str::to_string))
            .collect();
        // 步骤身份和标题都相同才继承完成记录，同名的另一步仍然待办。

        let mut carried_over_steps = 0usize;
        let mut new_ids: HashSet<String> = HashSet::new();
        let mut new_steps: Vec<Value> = Vec::with_capacity(new_rev.steps.len());
        for s in &new_rev.steps {
            let sid = s["stepId"].as_str().unwrap_or_default().to_string();
            let title = s["title"].as_str().unwrap_or("").to_string();
            new_ids.insert(sid.clone());
            let carried_result = old_steps
                .iter()
                .find(|old| old["stepId"] == sid && old["title"] == title && old["status"] == "completed")
                .map(|old| old["result"].clone());
            let carried = carried_result.is_some();
            if carried {
                carried_over_steps += 1;
            }
            new_steps.push(json!({
                "stepId": sid,
                "title": title,
                "status": if carried { "completed" } else { "pending" },
                "deps": s.get("deps").cloned().unwrap_or_else(|| json!([])),
                "carriedOver": carried,
                "result": carried_result.unwrap_or(Value::Null),
            }));
        }
        let added_ids: Vec<String> = new_ids.difference(&old_ids).cloned().collect();
        let removed_ids: Vec<String> = old_ids.difference(&new_ids).cloned().collect();
        let removed_steps = old_steps
            .iter()
            .filter(|st| {
                let sid = st["stepId"].as_str().unwrap_or_default();
                !new_ids.contains(sid)
                    && !matches!(st["status"].as_str(), Some("completed" | "skipped"))
            })
            .count();
        let diff = json!({
            "oldRevisionId": previous_revision_id,
            "newRevisionId": new_rev.revision_id,
            "oldSteps": old_steps.iter().map(|st| json!({
                "stepId": st["stepId"],
                "title": st["title"],
                "status": st["status"],
            })).collect::<Vec<_>>(),
            "newSteps": new_steps.iter().map(|st| json!({
                "stepId": st["stepId"],
                "title": st["title"],
                "status": st["status"],
                "carriedOver": st["carriedOver"],
            })).collect::<Vec<_>>(),
            "addedStepIds": added_ids,
            "removedStepIds": removed_ids,
        });

        let run = self.runs.iter_mut().find(|r| r.run_id == run_id)?;
        run.revision_id = new_rev.revision_id.clone();
        run.plan_id = new_rev.plan_id.clone();
        run.steps = new_steps;
        run.checklist = run
            .steps
            .iter()
            .map(|st| ChecklistItem {
                step_id: st["stepId"].as_str().unwrap_or_default().to_string(),
                title: st["title"].as_str().unwrap_or_default().to_string(),
                checked: false,
            })
            .collect();
        run.replan_count += 1;
        run.replan = Some(json!({
            "mode": "rebuild",
            "reasonCode": reason_code,
            "reasonDetail": detail,
            "revisionId": new_rev.revision_id,
            "planId": new_rev.plan_id,
            "previousRevisionId": previous_revision_id,
            // 旧修订不可变且未删除；回滚只需把 revision_id 指回这里。
            "rollbackRevisionId": previous_revision_id,
            "stepsChanged": new_rev.steps.len(),
            "carriedOverSteps": carried_over_steps,
            "removedSteps": removed_steps,
            "replanCount": run.replan_count,
            "diff": diff.clone(),
            "createdAt": now_ms(),
        }));
        run.status = RunStatus::Running;
        run.finished_at = None;
        run.terminal_reason = None;
        run.current_step_id = first_runnable(run);
        settle_run_status(run);
        sync_checklist(run);
        bump_state(run);
        let steps_changed = run.steps.len();
        self.save();
        Some(AutoReplanReport {
            run_id: run_id.to_string(),
            reason_code: reason_code.to_string(),
            previous_revision_id,
            revision_id: new_rev.revision_id,
            plan_id: new_rev.plan_id,
            steps_changed,
            carried_over_steps,
            removed_steps,
            diff,
        })
    }

    /// 回滚到上一修订（`plans.rollback`）：**不物理删除**任何修订，只翻转
    /// `current` / `superseded` 标记，并把运行实例的步骤切回目标修订。
    ///
    /// - 目标修订来自 `run.replan.rollbackRevisionId`（没有则退 `previousRevisionId`）；
    /// - 当前修订标 `superseded=true` + `supersededBy=目标`，目标修订恢复 `current=true`；
    /// - 已完成步骤按标题结算，回滚不会重复执行已产生副作用的操作；
    /// - 运行若是 Running 保持 Running；其余终态重启为 Paused（等用户点「继续本次任务」）。
    fn rollback_run(
        &mut self,
        run_id: &str,
        session: Option<&str>,
        reason: &str,
    ) -> Option<RollbackReport> {
        let idx = self
            .runs
            .iter()
            .position(|r| r.run_id == run_id && session.is_none_or(|s| r.session_id == s))?;
        let run = self.runs[idx].clone();
        let replan = run.replan.as_ref()?;
        let to_revision_id = replan["rollbackRevisionId"]
            .as_str()
            .or_else(|| replan["previousRevisionId"].as_str())?
            .to_string();
        if to_revision_id == run.revision_id {
            return None;
        }
        let target = self.find_revision(&to_revision_id)?.clone();
        let from_revision_id = run.revision_id.clone();

        // 1) 修订谱系标记：当前修订被取代（不删除），目标恢复为 current。
        for r in self
            .revisions
            .iter_mut()
            .filter(|r| r.plan_id == target.plan_id)
        {
            if r.revision_id == from_revision_id {
                r.current = false;
                r.superseded = true;
                r.superseded_by = Some(to_revision_id.clone());
            } else if r.revision_id == to_revision_id {
                r.current = true;
                r.superseded = false;
                r.superseded_by = None;
            } else {
                r.current = false;
            }
        }

        // 2) 步骤切回目标修订；已完成步骤按标题保留（不重复执行副作用）。
        let completed_by_title: HashMap<String, Value> = run
            .steps
            .iter()
            .filter(|st| st["status"].as_str() == Some("completed"))
            .filter_map(|st| {
                st["title"].as_str().map(|t| {
                    (
                        t.to_string(),
                        st.get("result").cloned().unwrap_or(Value::Null),
                    )
                })
            })
            .collect();
        let mut carried_over_steps = 0usize;
        let mut new_steps: Vec<Value> = Vec::with_capacity(target.steps.len());
        for s in &target.steps {
            let sid = s["stepId"].as_str().unwrap_or_default().to_string();
            let title = s["title"].as_str().unwrap_or("").to_string();
            let carried_result = completed_by_title.get(&title).cloned();
            let carried = carried_result.is_some();
            if carried {
                carried_over_steps += 1;
            }
            new_steps.push(json!({
                "stepId": sid,
                "title": title,
                "status": if carried { "completed" } else { "pending" },
                "deps": s.get("deps").cloned().unwrap_or_else(|| json!([])),
                "carriedOver": carried,
                "result": carried_result.unwrap_or(Value::Null),
            }));
        }

        let run_mut = &mut self.runs[idx];
        run_mut.revision_id = to_revision_id.clone();
        run_mut.plan_id = target.plan_id.clone();
        run_mut.steps = new_steps;
        run_mut.checklist = run_mut
            .steps
            .iter()
            .map(|st| ChecklistItem {
                step_id: st["stepId"].as_str().unwrap_or_default().to_string(),
                title: st["title"].as_str().unwrap_or_default().to_string(),
                checked: false,
            })
            .collect();
        run_mut.replan = None;
        let reason = if reason.trim().is_empty() {
            "user_requested"
        } else {
            reason.trim()
        };
        let steps_changed = run_mut.steps.len();
        run_mut.rollback = Some(json!({
            "runId": run_id,
            "fromRevisionId": from_revision_id,
            "toRevisionId": to_revision_id,
            "reason": reason,
            "stepsChanged": steps_changed,
            "carriedOverSteps": carried_over_steps,
            "createdAt": now_ms(),
        }));
        let next = first_runnable(run_mut);
        run_mut.current_step_id = next;
        run_mut.finished_at = None;
        // 回滚是一次显式动作：Running 的 run 继续跑；其余终态回到 Paused，
        // 由「继续本次任务」入口（plans.resume）决定何时继续，避免静默烧预算。
        run_mut.status = if run.status == RunStatus::Running {
            RunStatus::Running
        } else {
            RunStatus::Paused
        };
        run_mut.terminal_reason = Some("rolled_back".to_string());
        if run_mut.current_step_id.is_none() {
            run_mut.status = RunStatus::Completed;
            run_mut.terminal_reason = None;
            run_mut.finished_at = Some(now_ms());
        }
        sync_checklist(run_mut);
        bump_state(run_mut);
        let run = run_mut.clone();
        self.save();
        Some(RollbackReport {
            run,
            from_revision_id,
            to_revision_id,
            reason: reason.to_string(),
            steps_changed,
            carried_over_steps,
        })
    }

    /// 前瞻命中步骤是否存在**未完成**前置（修订 `deps` DAG）。
    ///
    /// 跳步改变执行顺序：目标步骤的前置若还没完成，跳过去等于破坏依赖序
    /// （后续步骤可能读不到前置产物），因此此时只回报判定、不落地跳步。
    fn unmet_deps(&self, run: &PlanRun, step_id: &str) -> Vec<String> {
        let Some(deps) = self.find_revision(&run.revision_id).and_then(|rev| {
            rev.steps
                .iter()
                .find(|s| s["stepId"].as_str() == Some(step_id))
                .and_then(|s| s["deps"].as_array())
                .cloned()
        }) else {
            return Vec::new();
        };
        deps.iter()
            .filter_map(Value::as_str)
            .filter(|dep| {
                run.steps
                    .iter()
                    .find(|st| st["stepId"].as_str() == Some(*dep))
                    .is_some_and(|st| st["status"].as_str() != Some("completed"))
            })
            .map(str::to_string)
            .collect()
    }

    /// 并行目标快照。缺省只取硬依赖已满足的 pending 步骤；显式步骤默认不扩大授权范围。
    fn parallel_targets(
        &self,
        run_id: &str,
        step_ids: &[String],
        include_dependencies: bool,
    ) -> Result<ParallelTargetSelection, Value> {
        let snapshot = self
            .runs
            .iter()
            .find(|run| run.run_id == run_id)
            .ok_or_else(|| json!({ "error": "运行不存在", "code": "PLAN_RUN_NOT_FOUND" }))?;
        let dependencies = self.dep_map(snapshot);
        let is_completed = |step_id: &str| {
            snapshot.steps.iter().any(|step| {
                step["stepId"].as_str() == Some(step_id)
                    && step["status"].as_str() == Some("completed")
            })
        };
        let target = |step_id: &str| {
            snapshot
                .steps
                .iter()
                .find(|step| step["stepId"].as_str() == Some(step_id))
                .map(|step| {
                    (
                        step_id.to_string(),
                        step["title"].as_str().unwrap_or_default().to_string(),
                    )
                })
        };

        if step_ids.is_empty() {
            let targets: Vec<(String, String)> = snapshot
                .steps
                .iter()
                .filter(|step| step["status"].as_str() == Some("pending"))
                .filter(|step| {
                    let step_id = step["stepId"].as_str().unwrap_or_default();
                    dependencies
                        .get(step_id)
                        .is_none_or(|deps| deps.iter().all(|dependency| is_completed(dependency)))
                })
                .filter_map(|step| target(step["stepId"].as_str().unwrap_or_default()))
                .collect();
            return Ok(ParallelTargetSelection {
                waves: if targets.is_empty() {
                    Vec::new()
                } else {
                    vec![targets]
                },
                included_dependencies: Vec::new(),
                dependencies,
            });
        }

        let requested = step_ids.to_vec();
        let check_confirmation = |ids: &[String]| -> Result<(), Value> {
            if let Some(step) = snapshot.steps.iter().find(|s| {
                s["dispatchedTool"].is_string() && s["status"] != "completed"
                    && ids.iter().any(|id| s["stepId"] == *id)
            }) {
                return Err(json!({"error":"外部动作回执待确认", "code":"PENDING_CONFIRMATION", "stepId":step["stepId"]}));
            }
            Ok(())
        };
        check_confirmation(&requested)?;
        let unknown: Vec<String> = requested
            .iter()
            .filter(|step_id| target(step_id).is_none())
            .cloned()
            .collect();
        if !unknown.is_empty() {
            return Err(json!({
                "error": PLAN_STEP_NOT_FOUND,
                "code": PLAN_STEP_NOT_FOUND,
                "requested": requested,
                "unknown": unknown,
                "hint": "请只传当前运行中实际存在的步骤 ID",
            }));
        }
        if !include_dependencies {
            let mut relations = Vec::new();
            for step_id in &requested {
                for dependency in dependencies.get(step_id).into_iter().flatten() {
                    if !is_completed(dependency) {
                        relations.push((step_id.clone(), dependency.clone()));
                    }
                }
            }
            if !relations.is_empty() {
                return Err(dependency_not_ready_error(
                    snapshot, &requested, &relations, false,
                ));
            }
            return Ok(ParallelTargetSelection {
                waves: vec![requested.iter().filter_map(|id| target(id)).collect()],
                included_dependencies: Vec::new(),
                dependencies,
            });
        }

        fn append_uncompleted(
            step_id: &str,
            run: &PlanRun,
            dependencies: &HashMap<String, Vec<String>>,
            selected: &mut Vec<String>,
            visiting: &mut HashSet<String>,
        ) {
            let Some(step) = run
                .steps
                .iter()
                .find(|step| step["stepId"].as_str() == Some(step_id))
            else {
                return;
            };
            if step["status"].as_str() == Some("completed")
                || selected.iter().any(|id| id == step_id)
            {
                return;
            }
            if !visiting.insert(step_id.to_string()) {
                return;
            }
            for dependency in dependencies.get(step_id).into_iter().flatten() {
                append_uncompleted(dependency, run, dependencies, selected, visiting);
            }
            visiting.remove(step_id);
            selected.push(step_id.to_string());
        }

        let mut selected = Vec::new();
        for step_id in &requested {
            for dependency in dependencies.get(step_id).into_iter().flatten() {
                append_uncompleted(
                    dependency,
                    snapshot,
                    &dependencies,
                    &mut selected,
                    &mut HashSet::new(),
                );
            }
            if !selected.contains(step_id) {
                selected.push(step_id.clone());
            }
        }
        let included_dependencies: Vec<String> = selected
            .iter()
            .filter(|step_id| !requested.contains(step_id))
            .cloned()
            .collect();
        check_confirmation(&selected)?;

        let mut completed: HashSet<String> = snapshot
            .steps
            .iter()
            .filter(|step| step["status"].as_str() == Some("completed"))
            .filter_map(|step| step["stepId"].as_str().map(str::to_string))
            .collect();
        let mut remaining = selected;
        let mut waves = Vec::new();
        while !remaining.is_empty() {
            let ready: Vec<String> = remaining
                .iter()
                .filter(|step_id| {
                    dependencies.get(*step_id).is_none_or(|deps| {
                        deps.iter().all(|dependency| completed.contains(dependency))
                    })
                })
                .cloned()
                .collect();
            if ready.is_empty() {
                let target_id = remaining[0].clone();
                let relations: Vec<(String, String)> = dependencies
                    .get(&target_id)
                    .into_iter()
                    .flatten()
                    .filter(|dependency| !completed.contains(*dependency))
                    .map(|dependency| (target_id.clone(), dependency.clone()))
                    .collect();
                return Err(dependency_not_ready_error(
                    snapshot, &requested, &relations, true,
                ));
            }
            completed.extend(ready.iter().cloned());
            remaining.retain(|step_id| !ready.contains(step_id));
            waves.push(ready.iter().filter_map(|id| target(id)).collect());
        }
        Ok(ParallelTargetSelection {
            waves,
            included_dependencies,
            dependencies,
        })
    }

    /// 并行子任务（B4）：确定性扇出聚合——**离线回退路径，非真执行**。
    fn parallel_run(
        &mut self,
        run_id: &str,
        step_ids: &[String],
        fail_step_ids: &[String],
        include_dependencies: bool,
    ) -> Result<PlanRun, Value> {
        self.parallel_run_with_audit_sink(
            run_id,
            step_ids,
            fail_step_ids,
            include_dependencies,
            |record| {
                let store = crate::audit_store::AuditStore::open_default()
                    .map_err(|error| error.to_string())?;
                store
                    .append(record)
                    .map(|_| ())
                    .map_err(|error| error.to_string())
            },
        )
    }

    fn parallel_run_with_audit_sink<F>(
        &mut self,
        run_id: &str,
        step_ids: &[String],
        fail_step_ids: &[String],
        include_dependencies: bool,
        audit_sink: F,
    ) -> Result<PlanRun, Value>
    where
        F: FnOnce(crate::audit_store::AuditRecord) -> Result<(), String>,
    {
        let selection = self.parallel_targets(run_id, step_ids, include_dependencies)?;
        let session = self
            .runs
            .iter()
            .find(|run| run.run_id == run_id)
            .map(|run| run.session_id.clone())
            .ok_or_else(|| json!({ "error": "运行不存在", "code": "PLAN_RUN_NOT_FOUND" }))?;
        if !selection.included_dependencies.is_empty() {
            audit_sink(parallel_dependency_audit_record(
                run_id,
                &session,
                step_ids,
                &selection.included_dependencies,
            ))
            .map_err(|error| {
                json!({
                    "error": "隐式依赖审计写入失败，本次未执行任何步骤",
                    "code": PLAN_DEPENDENCY_AUDIT_FAILED,
                    "detail": error,
                })
            })?;
        }
        let targets: Vec<(String, String)> = selection.waves.into_iter().flatten().collect();
        let mut results = Vec::with_capacity(targets.len());
        let mut successful = 0usize;
        let mut failed = 0usize;
        for (sid, title) in targets {
            let ok = !fail_step_ids.iter().any(|f| f == &sid);
            if ok {
                successful += 1;
            } else {
                failed += 1;
            }
            results.push(json!({
                "stepId": sid,
                "title": title,
                "status": if ok { "completed" } else { "failed" },
                "summary": if ok {
                    format!("已完成：{title}")
                } else {
                    format!("失败：{title}")
                },
            }));
        }
        let run = self
            .runs
            .iter_mut()
            .find(|run| run.run_id == run_id)
            .ok_or_else(|| json!({ "error": "运行不存在", "code": "PLAN_RUN_NOT_FOUND" }))?;
        run.parallel_batch = Some(json!({
            "status": if failed == 0 { "completed" } else { "failed" },
            "successful": successful,
            "failed": failed,
            "total": results.len(),
            "results": results,
            "requested": step_ids,
            "includedDependencies": selection.included_dependencies,
            "simulated": true,
        }));
        bump_state(run);
        let run = run.clone();
        self.save();
        Ok(run)
    }

    /// 并行真执行结果回填（v19 真执行化）：应用 runner 各步骤真实执行产物。
    ///
    /// - 逐项写步骤终态（completed / failed，含真实 summary）；
    /// - 写 `run.parallel_batch`（`executed=true`，与离线 simulated 批区分）；
    /// - 失败步骤只阻塞其下游，整条 run 由 [`settle_run_status`] 收口
    ///   （`completed` / `partial` / `failed`，对齐 webui `deliveryReady` 交付契约）。
    fn parallel_run_apply(&mut self, run_id: &str, results: &[Value]) -> Option<PlanRun> {
        let idx = self.runs.iter().position(|r| r.run_id == run_id)?;
        let deps = self.dep_map(&self.runs[idx]);
        let run = &mut self.runs[idx];
        let successful = results
            .iter()
            .filter(|r| r["status"].as_str() == Some("completed"))
            .count();
        let failed = results.len().saturating_sub(successful);
        for r in results {
            let sid = r["stepId"].as_str().unwrap_or_default();
            let status = r["status"].as_str().unwrap_or("failed");
            if let Some(st) = run
                .steps
                .iter_mut()
                .find(|st| st["stepId"].as_str() == Some(sid))
            {
                st["status"] = if status != "completed" && st["dispatchedTool"].is_string() {
                    json!("pending_confirmation")
                } else {
                    json!(status)
                };
                if !r["summary"].as_str().unwrap_or("").is_empty() {
                    st["result"] = r["summary"].clone();
                }
            }
        }
        run.parallel_batch = Some(json!({
            "status": if failed == 0 { "completed" } else { "failed" },
            "successful": successful,
            "failed": failed,
            "total": results.len(),
            "results": results,
            "executed": true,
        }));
        // 失败隔离：并行批里失败的步骤只阻塞其下游，其余已完成的兄弟不受影响；
        // 整条 run 的终态交给 settle（partial / failed / completed）。
        let failed_ids: Vec<String> = results
            .iter()
            .filter(|r| r["status"].as_str() != Some("completed"))
            .filter_map(|r| r["stepId"].as_str().map(str::to_string))
            .collect();
        for sid in &failed_ids {
            block_downstream(run, &deps, sid, "并行子任务执行失败");
        }
        run.current_step_id = first_runnable(run);
        settle_run_status(run);
        // 清单勾选与步骤状态严格一致（failed 步骤不得勾选）
        sync_checklist(run);
        bump_state(run);
        let run = run.clone();
        self.save();
        Some(run)
    }
}

fn store() -> &'static Mutex<PlanStore> {
    static S: OnceLock<Mutex<PlanStore>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(PlanStore::load()))
}

pub(crate) struct StepDispatch {
    pub run_id: String,
    pub step_id: String,
    pub attempt: Uuid,
}

pub(crate) fn step_needs_confirmation(run_id: &str, sid: &str) -> bool {
    store().lock().unwrap_or_else(|e| e.into_inner()).runs.iter()
        .find(|r| r.run_id == run_id)
        .and_then(|r| r.steps.iter().find(|s| s["stepId"] == sid))
        .is_some_and(|s| s["dispatchedTool"].is_string() && s["status"] != "completed")
}

impl StepDispatch {
    pub fn before_write(&self, tool: &str) -> anyhow::Result<()> {
        let mut s = store().lock().unwrap_or_else(|e| e.into_inner());
        let run = s.runs.iter_mut().find(|r| r.run_id == self.run_id)
            .ok_or_else(|| anyhow::anyhow!("计划运行不存在"))?;
        let step = run.steps.iter_mut().find(|st| st["stepId"] == self.step_id)
            .ok_or_else(|| anyhow::anyhow!("计划步骤不存在"))?;
        anyhow::ensure!(run.status == RunStatus::Running && matches!(step["status"].as_str(), Some("pending" | "in_progress")), "计划步骤不可派发");
        let attempt = self.attempt.to_string();
        if step["dispatchedTool"].is_string() {
            anyhow::ensure!(step["dispatchAttempt"] == attempt, "外部动作回执待确认");
            return Ok(());
        }
        step["dispatchedTool"] = json!(tool);
        step["dispatchAttempt"] = json!(attempt);
        let session = run.session_id.clone();
        let persist = || -> anyhow::Result<()> {
            let (tx, rx) = std::sync::mpsc::channel();
            plan_write_tx().ok_or_else(|| anyhow::anyhow!("计划快照不可用"))?
                .send(PlanWriteRequest {
                    path: PlanStore::session_path(&session),
                    raw: serde_json::to_string_pretty(&s.snapshot_for(&session))?,
                    session: session.clone(),
                    ack: Some(tx),
                })?;
            rx.recv()?.map_err(anyhow::Error::msg)
        };
        if let Err(error) = persist() {
            if let Some(step) = s.runs.iter_mut().find(|r| r.run_id == self.run_id)
                .and_then(|r| r.steps.iter_mut().find(|st| st["stepId"] == self.step_id))
            {
                if let Some(obj) = step.as_object_mut() {
                    obj.remove("dispatchedTool");
                    obj.remove("dispatchAttempt");
                }
            }
            return Err(error);
        }
        Ok(())
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// 写迁移完成标记（幂等；失败只告警——最坏情况是下次启动再读一次旧文件，
/// 由 `run_id`/`revision_id` 去重兜底，不会产生重复运行）。
fn write_legacy_marker(path: &Path) {
    if path.exists() {
        return;
    }
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = std::fs::write(path, format!("migrated_at={}\n", now_ms())) {
        tracing::warn!(path = %path.display(), err = %e, "计划迁移标记写入失败（不影响本次加载）");
    }
}

/// 清单与步骤状态一致性（Gap3）：令 `checklist[i].checked` 恒等于对应步骤
/// `status == "completed"`。
///
/// 修复「步骤 skipped/blocked/failed 但 checklist.checked=true」的自相矛盾：清单勾选
/// 只表示「该步骤已真实完成」，不再无条件全量勾选（原 `advance=true` 会把清单全部置勾）。
fn sync_checklist(run: &mut PlanRun) {
    let completed: std::collections::HashSet<String> = run
        .steps
        .iter()
        .filter(|st| st["status"].as_str() == Some("completed"))
        .filter_map(|st| st["stepId"].as_str().map(str::to_string))
        .collect();
    for item in run.checklist.iter_mut() {
        item.checked = completed.contains(&item.step_id);
    }
}

/// 单步失败的裁决结果（供 runner 记录事件与决定是否继续）。
#[derive(Debug, Clone)]
pub struct StepFailureReport {
    /// 失败后的运行快照（已写入 `partial` / `failed` / 继续可运行）。
    pub run: PlanRun,
    /// 因本次失败被阻塞的下游步骤 id（传递闭包）。
    pub downstream_blocked: Vec<String>,
}

/// 从检查点续跑的结果（供 `plan_resume` 结构化事件）。
#[derive(Debug, Clone)]
pub struct RunResumeReport {
    pub run: PlanRun,
    /// 恢复前是否处于「被中断/可重试」终态（Paused / Partial / Failed）。
    pub was_interrupted: bool,
    /// 被重新打开为 pending 的失败步骤（修复后重试）。
    pub reopened_step: Option<String>,
    /// 本次续跑的起点步骤。
    pub resumed_from_step: Option<String>,
    /// 本次由检查点补标的完成步骤数。
    pub restored_steps: usize,
    /// 已跳过（不再执行）的完成步骤总数。
    pub skipped_steps: usize,
    /// 仍需执行的步骤数。
    pub remaining_steps: usize,
    /// 检查点里有、但当前计划已不存在的步骤数（如重规划换了步骤 id）。
    pub orphaned_steps: usize,
}

/// 自动重规划结果（原因码 + 旧计划 diff + 新修订）。
#[derive(Debug, Clone)]
pub struct AutoReplanReport {
    pub run_id: String,
    pub reason_code: String,
    pub previous_revision_id: String,
    pub revision_id: String,
    pub plan_id: String,
    /// 新计划的步骤数。
    pub steps_changed: usize,
    /// 被保留完成状态的步骤数（不会重复执行副作用）。
    pub carried_over_steps: usize,
    /// 被丢弃的未完成旧步骤数。
    pub removed_steps: usize,
    /// 旧计划快照供回滚/审计（旧修订本体仍留在 store 中）。
    pub diff: Value,
}

/// 回滚结果（结构化事件的数据源）。
#[derive(Debug, Clone)]
pub struct RollbackReport {
    pub run: PlanRun,
    pub from_revision_id: String,
    pub to_revision_id: String,
    pub reason: String,
    /// 回滚后计划的步骤数。
    pub steps_changed: usize,
    /// 因标题相同而保留完成状态的步骤数（不会重复执行）。
    pub carried_over_steps: usize,
}

/// 统计某状态的步骤数。
fn count_status(run: &PlanRun, status: &str) -> usize {
    run.steps
        .iter()
        .filter(|st| st["status"].as_str() == Some(status))
        .count()
}

/// 首个可运行步骤：优先 `in_progress`，其次 `pending`（blocked/failed/completed/skipped 均跳过）。
fn first_runnable(run: &PlanRun) -> Option<String> {
    for want in ["in_progress", "pending"] {
        if let Some(sid) = run
            .steps
            .iter()
            .find(|st| st["status"].as_str() == Some(want))
            .and_then(|st| st["stepId"].as_str())
        {
            return Some(sid.to_string());
        }
    }
    None
}

/// 依赖已全部完成的 blocked 步骤回到 pending（别的分支修好后可继续）。
fn unblock_satisfied(run: &mut PlanRun, deps: &HashMap<String, Vec<String>>) {
    let completed: HashSet<String> = run
        .steps
        .iter()
        .filter(|st| st["status"].as_str() == Some("completed"))
        .filter_map(|st| st["stepId"].as_str().map(str::to_string))
        .collect();
    for st in run.steps.iter_mut() {
        if st["status"].as_str() != Some("blocked") {
            continue;
        }
        let Some(sid) = st["stepId"].as_str() else {
            continue;
        };
        let Some(ds) = deps.get(sid) else {
            continue;
        };
        if ds.iter().all(|d| completed.contains(d)) {
            st["status"] = json!("pending");
            if let Some(obj) = st.as_object_mut() {
                obj.remove("reason");
            }
        }
    }
}

/// 把 `failed_step` 的**下游依赖闭包**标记为 blocked（只动 pending/in_progress，
/// 已完成的步骤绝不回退）。
fn block_downstream(
    run: &mut PlanRun,
    deps: &HashMap<String, Vec<String>>,
    failed_step: &str,
    reason: &str,
) -> Vec<String> {
    let mut blocked: HashSet<String> = HashSet::from([failed_step.to_string()]);
    let mut out = Vec::new();
    loop {
        let mut changed = false;
        for st in run.steps.iter_mut() {
            let Some(sid) = st["stepId"].as_str().map(str::to_string) else {
                continue;
            };
            if blocked.contains(&sid) {
                continue;
            }
            if !matches!(st["status"].as_str(), Some("pending" | "in_progress")) {
                continue;
            }
            let Some(ds) = deps.get(&sid) else {
                continue;
            };
            if ds.iter().any(|d| blocked.contains(d)) {
                st["status"] = json!("blocked");
                st["reason"] = json!(format!("上游步骤 {failed_step} 失败，已阻塞（{reason}）"));
                blocked.insert(sid.clone());
                out.push(sid);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    out
}

/// 收口运行终态：还有可运行步骤 → 保持 running；否则按完成/失败事实裁决。
///
/// 这是「不再无条件 completed」的唯一裁决点：任一 failed/blocked 且已有完成步骤 →
/// `partial`；没有任何完成步骤 → `failed`。绝不把失败伪装成成功。
fn settle_run_status(run: &mut PlanRun) {
    // 取消/被替代是外部意志的终态，不能因为步骤计数被改写成 partial/failed。
    if matches!(run.status, RunStatus::Cancelled | RunStatus::Superseded) {
        return;
    }
    let runnable = count_status(run, "pending") + count_status(run, "in_progress");
    if runnable > 0 {
        if matches!(
            run.status,
            RunStatus::Queued | RunStatus::Paused | RunStatus::Partial | RunStatus::Failed
        ) {
            run.status = RunStatus::Running;
        }
        if run.current_step_id.is_none() {
            run.current_step_id = first_runnable(run);
        }
        run.finished_at = None;
        return;
    }
    let completed = count_status(run, "completed");
    if count_status(run, "pending_confirmation") > 0 {
        run.status = RunStatus::Paused;
        run.terminal_reason = Some("pending_confirmation".into());
        run.current_step_id = None;
        run.finished_at = None;
        return;
    }
    let failed = count_status(run, "failed");
    let blocked = count_status(run, "blocked");
    run.current_step_id = None;
    run.finished_at = Some(now_ms());
    if failed > 0 || blocked > 0 {
        run.status = if completed > 0 {
            RunStatus::Partial
        } else {
            RunStatus::Failed
        };
        run.terminal_reason = Some(if completed > 0 { "partial" } else { "failed" }.to_string());
    } else if completed > 0 {
        run.status = RunStatus::Completed;
        run.terminal_reason = None;
    } else {
        // 全部 skipped / 空计划：没有任何真实完成步骤，不能标 completed。
        run.status = RunStatus::Failed;
        run.terminal_reason = Some("no_completed_steps".to_string());
    }
}

/// 多步前瞻：把观测与「当前步 + 窗口内后续未完成步」逐一做向量比对。
///
/// 只考察 `pending`/`in_progress`：已完成/已跳过/已失败的步骤不再是前瞻目标。
/// 返回项含 `distance`（0 = 当前步），调用方据此区分「仍在当前步」与「已推进到后续步」。
fn lookahead_hits(steps: &[Value], from: usize, obs: &str) -> Vec<LookaheadHit> {
    let backend = EmbeddingProvider::global();
    let obs_vec = backend.embed(obs);
    let mut out = Vec::new();
    for (offset, st) in steps.iter().skip(from).enumerate() {
        if !matches!(st["status"].as_str(), Some("pending" | "in_progress")) {
            continue;
        }
        let title = st["title"].as_str().unwrap_or("");
        if title.trim().is_empty() {
            continue;
        }
        out.push(LookaheadHit {
            step_id: st["stepId"].as_str().unwrap_or_default().to_string(),
            title: title.to_string(),
            similarity: backend.cosine(&obs_vec, &backend.embed(title)),
            distance: offset,
        });
        if out.len() >= REPLAN_LOOKAHEAD_WINDOW {
            break;
        }
    }
    out
}

/// 前瞻命中项 → 契约 JSON（webui `PlanReplanLookaheadHit`）
fn hit_json(h: &LookaheadHit) -> Value {
    json!({
        "stepId": h.step_id,
        "title": h.title,
        "similarity": h.similarity,
        "distance": h.distance,
    })
}

/// 前瞻判定（纯函数，语义由单测锁定）。
///
/// 当前步达标 → 仍在计划内；否则取窗口内相似度最高的**后续**步骤，须同时满足
/// 「达到偏离阈值」且「显著高于当前步」才判为已推进，否则判偏离、重新拆解。
fn decide_replan_mode(current_sim: f64, hits: &[LookaheadHit]) -> (ReplanMode, Option<usize>) {
    if current_sim >= REPLAN_THRESHOLD {
        return (ReplanMode::OnPlan, None);
    }
    let best = hits
        .iter()
        .enumerate()
        .filter(|(_, h)| h.distance >= 1 && h.similarity >= REPLAN_THRESHOLD)
        .max_by(|a, b| a.1.similarity.total_cmp(&b.1.similarity));
    match best {
        Some((idx, hit)) if hit.similarity >= current_sim + REPLAN_ADVANCE_MARGIN => {
            (ReplanMode::Advance, Some(idx))
        }
        _ => (ReplanMode::Rebuild, None),
    }
}

/// 代价模型的实测样本（毫秒）。
///
/// 优先级：并行批的**逐步实测**耗时（`parallel_batch.results[].elapsedMs`）→ 本运行
/// 墙钟均值（整轮实测 ÷ 已完成步数；串行路径没有逐步耗时，用整轮折算仍是实测而非
/// 常量）→ 无任何已完成样本时返回空（调用方据此回传 null，绝不虚报）。
fn cost_samples(run: &PlanRun, now: u64) -> Vec<u64> {
    let mut samples: Vec<u64> = run
        .parallel_batch
        .as_ref()
        .and_then(|b| b.get("results"))
        .and_then(Value::as_array)
        .map(|rs| {
            rs.iter()
                .filter(|r| r["status"].as_str() == Some("completed"))
                .filter_map(|r| r["elapsedMs"].as_u64())
                .collect()
        })
        .unwrap_or_default();
    if samples.is_empty() {
        let completed = run
            .steps
            .iter()
            .filter(|st| st["status"].as_str() == Some("completed"))
            .count();
        if completed > 0 {
            if let Some(started) = run.started_at {
                samples.push(now.saturating_sub(started) / completed as u64);
            }
        }
    }
    samples
}

/// 剩余代价估算（`run_view.cost` 与 `plans.replan` 的 `costBefore`/`costAfter` 同源）。
///
/// 剩余步数 = 仍需推进的 `pending`/`in_progress` 步骤；平均单步耗时与预计剩余均来自
/// [`cost_samples`] 的**实测**样本，无样本时为 `null`——前端只在
/// `estimatedRemainingMs` 非空时展示剩余时间，缺证据就不显示。
fn estimate_cost(run: &PlanRun, now: u64) -> Value {
    let remaining = run
        .steps
        .iter()
        .filter(|st| matches!(st["status"].as_str(), Some("pending" | "in_progress")))
        .count();
    let samples = cost_samples(run, now);
    let avg = if samples.is_empty() {
        None
    } else {
        Some(samples.iter().sum::<u64>() / samples.len() as u64)
    };
    json!({
        "remainingSteps": remaining,
        "sampleCount": samples.len(),
        "avgStepMs": avg,
        "estimatedRemainingMs": avg.map(|a| a.saturating_mul(remaining as u64)),
    })
}

/// 新计划的投影剩余代价：沿用当前实测平均单步耗时，步数换成新计划的步骤数。
///
/// 这是**投影**而非实测（新修订尚未执行）——`sampleCount` 如实回传样本来源，
/// 无样本时 avg/eta 仍为 null。
fn projected_cost(cost_before: &Value, steps: usize) -> Value {
    let avg = cost_before.get("avgStepMs").and_then(Value::as_u64);
    json!({
        "remainingSteps": steps,
        "sampleCount": cost_before.get("sampleCount").cloned().unwrap_or(json!(0)),
        "avgStepMs": avg,
        "estimatedRemainingMs": avg.map(|a| a.saturating_mul(steps as u64)),
    })
}

/// 确定性拆解：复用 Orchestrator 融合路由分析生成 PlanStep 序列 + Markdown 计划
/// 未显式给标题时的派生标题：取 prompt 前 40 个字符。
///
/// ⚠️ 这里曾硬编码中文占位 `"未命名计划"` —— 那是**引擎里的硬编码语言**：
/// 界面切成 en/ja/de 之后，计划卡标题仍会冒出中文。引擎不假设语言，
/// 用**用户自己的话**做标题在任何 locale 下都成立。
/// `plans.analyze`（只读预览）与 `plans.create`（落库）必须用同一个派生规则，
/// 否则预览与落库的卡片标题会不一致。
fn derived_title(prompt: &str) -> String {
    prompt.trim().chars().take(40).collect()
}

/// 确定性拆解结果：Markdown 正文（**仅**步骤列表）+ 步骤 + 编排形态键 + 决策理由。
///
/// A4：计划标题由 [`derived_title`] **单一派生**（卡片 `<h3>` 已承载标题与 `aria`
/// 名称），正文不再重复写 `# 计划：…`（旧实现两处截断长度还不同：40 vs 60）。
/// A5：编排形态只下发**机器键**，展示标签由前端按 i18n 渲染——正文里不得出现硬编码
/// 中文标签（`**编排形态**` / `**决策理由**`），否则 en/de/fr/es/ja 界面会冒中文。
struct Decomposition {
    markdown: String,
    steps: Vec<Value>,
    strategy: String,
    rationale: String,
}

/// 步骤角色徽标（**仅展示层**）。
///
/// 机器标识 `role` 是 [`crate::orchestration::SubtaskSpec`] 的依赖匹配键，**不得改动**；
/// 这里只把交付物角色映射为本地化类名，消除中英混排（`[检索]` / `[HTML]` / `[PPT]`）。
fn step_role_badge(role: &str) -> &str {
    match role {
        "HTML" => "网页",
        "PPT" => "演示文稿",
        other => other,
    }
}

fn decompose(prompt: &str) -> Decomposition {
    static ROUTER: OnceLock<Orchestrator> = OnceLock::new();
    let orch = ROUTER.get_or_init(|| Orchestrator::new(Config::default()));
    let a = orch.analyze(prompt);

    let mut steps: Vec<Value> = Vec::new();
    if a.subtasks.is_empty() {
        // Solo / 简单任务：最小三阶段计划（线性依赖，构成可可视化 DAG）
        for (i, t) in ["理解需求与约束", "实施与产出", "验证与收尾"]
            .iter()
            .enumerate()
        {
            steps.push(json!({
                "stepId": format!("step-{}", i + 1),
                "title": t,
                "details": if i == 0 { Some(prompt.to_string()) } else { None },
                "deps": if i == 0 { Vec::<Value>::new() } else { vec![json!(format!("step-{}", i))] },
            }));
        }
    } else {
        // 复杂任务：按子任务拆解（附角色）。M2-C2：由 Orchestrator 的
        // SubtaskSpec.deps（角色依赖）映射为步骤间 DAG（deps=前置 stepId 列表），
        // 供 WebUI 计划卡直接可视化；无依赖步骤自动并行。
        let mut role_to_idx: HashMap<&str, usize> = HashMap::new();
        for (i, s) in a.subtasks.iter().enumerate() {
            role_to_idx.entry(s.role.as_str()).or_insert(i);
        }
        for (i, s) in a.subtasks.iter().enumerate() {
            let deps: Vec<Value> = s
                .deps
                .iter()
                .filter_map(|role| {
                    role_to_idx
                        .get(role.as_str())
                        .map(|idx| json!(format!("step-{}", idx + 1)))
                })
                .collect();
            steps.push(json!({
                "stepId": format!("step-{}", i + 1),
                // 步骤文案优先取 subtask.task（交付流水线的子任务已有明确 task）；
                // 为空时退化为角色名，避免出现「[角色] 」这种空标题。
                // 徽标用 `step_role_badge` 做展示层本地化，机器 role 保持不变。
                "title": format!(
                    "[{}] {}",
                    step_role_badge(&s.role),
                    if s.task.trim().is_empty() { s.role.as_str() } else { s.task.as_str() }
                ),
                "details": s.task,
                "deps": deps,
            }));
        }
    }

    // A4：正文只承载步骤列表。
    let mut markdown = String::new();
    for (i, s) in steps.iter().enumerate() {
        markdown.push_str(&format!(
            "{}. {}\n",
            i + 1,
            s["title"].as_str().unwrap_or("")
        ));
    }
    Decomposition {
        markdown,
        steps,
        strategy: a.strategy.as_key().to_string(),
        rationale: a.rationale,
    }
}

fn revision_view(r: &PlanRevision) -> Value {
    let persistence = plan_persistence(&r.session_id);
    json!({
        "revisionId": r.revision_id,
        "planId": r.plan_id,
        "parentRevisionId": r.parent_revision_id,
        "generation": r.generation,
        "title": r.title,
        "markdown": r.markdown,
        "steps": r.steps,
        "strategy": r.strategy,
        "rationale": r.rationale,
        "sessionId": r.session_id,
        "legacySession": r.legacy_session,
        "superseded": r.superseded,
        "supersededBy": r.superseded_by,
        "current": r.current,
        "createdAt": r.created_at,
        "persisted": persistence.persisted,
        "persistencePending": persistence.pending,
        "persistence_error": persistence.error,
    })
}

fn run_view(r: &PlanRun) -> Value {
    let persistence = plan_persistence(&r.session_id);
    json!({
        "runId": r.run_id,
        "planRevisionId": r.revision_id,
        "sessionId": r.session_id,
        "legacySession": r.legacy_session,
        "status": r.status.to_string(),
        "stateRevision": r.state_revision,
        "currentStepId": r.current_step_id,
        "driverKind": "manual",
        "steps": r.steps,
        "checklist": r.checklist,
        "parallelBatch": r.parallel_batch,
        "replan": r.replan,
        "rollback": r.rollback,
        "replanCount": r.replan_count,
        // 代价模型：剩余步数 + 实测平均单步耗时 + 预计剩余（无样本时为 null）。
        // `step_progress` 事件流在页面重载/重连后缺位，快照侧带上同一口径的估算值，
        // 前端才能在任何时刻显示 ETA，而不是退化成纯进度条。
        "cost": estimate_cost(r, now_ms()),
        "terminalReason": r.terminal_reason,
        "createdAt": r.created_at,
        "startedAt": r.started_at,
        "finishedAt": r.finished_at,
        "persisted": persistence.persisted,
        "persistencePending": persistence.pending,
        "persistence_error": persistence.error,
    })
}

/// `plans.analyze`：只读拆解预览（不落库）
pub fn plans_analyze(params: &Value) -> Value {
    let prompt = params.get("prompt").and_then(Value::as_str).unwrap_or("");
    if prompt.trim().is_empty() {
        return json!({ "error": "prompt 不可为空" });
    }
    let d = decompose(prompt);
    json!({
        "revisionId": format!("rev-preview-{}", Uuid::new_v4()),
        "planId": format!("plan-preview-{}", Uuid::new_v4()),
        "title": derived_title(prompt),
        "markdown": d.markdown,
        "steps": d.steps,
        "strategy": d.strategy,
        "rationale": d.rationale,
        "current": true,
        "createdAt": now_ms(),
    })
}

/// 从 RPC 参数里取会话键（兼容 `sessionKey` / `session_key` / `session` / `key`）。
///
/// 只接受**非空值**：空串不是会话，不能拿来当过滤条件（否则会把所有 legacy 数据
/// 混进来）。缺省返回 `None`，由调用方决定是「所有会话」还是默认会话。
pub(crate) fn session_from_params(params: &Value) -> Option<String> {
    for key in ["sessionKey", "session_key", "session", "key"] {
        if let Some(s) = params.get(key).and_then(Value::as_str) {
            let s = s.trim();
            if !s.is_empty() {
                return Some(s.to_string());
            }
        }
    }
    None
}

/// `plans.create`：分析并持久化修订
///
/// D-05/T08：落新修订前按**需求指纹**查最近一次终态成功的同需求修订；命中则把
/// `reuseCandidate`（revisionId/title/createdAt）随响应返回（**不静默复用**——
/// 由前端「继续上次计划」按钮决定），供用户选择复用而非重新规划。
///
/// 会话归属：`sessionKey`/`session` 参数命中则归该会话；缺省落 [`DEFAULT_SESSION_ID`]。
pub fn plans_create(params: &Value) -> Value {
    let prompt = params.get("prompt").and_then(Value::as_str).unwrap_or("");
    if prompt.trim().is_empty() {
        return json!({ "error": "prompt 不可为空" });
    }
    let title = params.get("title").and_then(Value::as_str);
    let fingerprint = normalize_fingerprint(prompt);
    let session = session_from_params(params).unwrap_or_else(|| DEFAULT_SESSION_ID.to_string());
    let mut store = store().lock().unwrap_or_else(|e| e.into_inner());
    let candidate = store
        .find_latest_by_fingerprint_in(&fingerprint, Some(&session))
        .map(|r| {
            json!({
                "revisionId": r.revision_id,
                "revision_id": r.revision_id,
                "title": r.title,
                "createdAt": r.created_at,
                "created_at": r.created_at,
            })
        });
    let rev = store.create_revision_in(prompt, title, None, &session);
    drop(store);
    let mut out = json!({ "revision": revision_view(&rev) });
    if let Some(candidate) = candidate {
        out["reuseCandidate"] = candidate.clone();
        out["reuse_candidate"] = candidate;
    }
    out
}

/// `plans.revise`：以既有修订为父生成同 plan 新修订（前端「修订方案」按钮）。
///
/// 与 `plans.create` 的区别：保留 plan 血缘（parent_revision_id + 同 plan_id +
/// generation 递增），旧修订 `current` 置 false、新修订 `current=true`，保证
/// 前端 `shouldAdoptPlanRevision` 的 generation 顺序判定可以采纳新卡片。
pub fn plans_revise(params: &Value) -> Value {
    let revision_id = params
        .get("planRevisionId")
        .and_then(Value::as_str)
        .unwrap_or("");
    let prompt = params.get("prompt").and_then(Value::as_str).unwrap_or("");
    if revision_id.is_empty() || prompt.trim().is_empty() {
        return json!({ "error": "planRevisionId 与 prompt 不可为空" });
    }
    let title = params.get("title").and_then(Value::as_str);
    let mut s = store().lock().unwrap_or_else(|e| e.into_inner());
    match revise_on_store(&mut s, revision_id, prompt, title) {
        Some(rev) => json!({ "planRevision": rev }),
        None => json!({ "error": format!("Plan revision not found: {revision_id}") }),
    }
}

/// 在指定 store 上执行修订（`plans_revise` 的 store 无关核心，便于内存单测）。
fn revise_on_store(
    s: &mut PlanStore,
    revision_id: &str,
    prompt: &str,
    title: Option<&str>,
) -> Option<Value> {
    s.find_revision(revision_id)?;
    let rev = s.create_revision(prompt, title, Some(revision_id));
    Some(revision_view(&rev))
}

/// 去除自动重规划注入到步骤标题里的原因说明，只保留任务本身。
///
/// 规划器会把 `auto_replan` 的观测文本原样带进标题：
/// `原标题\n\n【自动重规划触发：artifact_missing】...`。
/// 这段说明属于 `run.replan.reasonDetail`，不应进入步骤标题；否则每次重规划
/// 都让标题膨胀一倍，且重复的产物路径会干扰步骤级门禁的路径提取。
fn strip_replan_annotation(text: &str) -> String {
    const MARK: &str = "【自动重规划触发";
    match text.find(MARK) {
        Some(idx) => {
            let mut cut = idx;
            while cut > 0 && text.as_bytes()[cut - 1] == b'\n' {
                cut -= 1;
            }
            text[..cut].trim_end().to_string()
        }
        None => text.to_string(),
    }
}

/// 对自动重规划生成的新修订做一次就地清洗（步骤标题/详情 + 重建 Markdown）。
fn sanitize_replan_revision(rev: &mut PlanRevision) {
    rev.title = strip_replan_annotation(&rev.title);
    for step in &mut rev.steps {
        for key in ["title", "details"] {
            if let Some(raw) = step.get(key).and_then(Value::as_str) {
                let clean = strip_replan_annotation(raw);
                step[key] = json!(clean);
            }
        }
    }
    rev.markdown = steps_to_markdown(&rev.steps);
}

/// 由步骤序列重建计划 Markdown（供步骤编辑派生修订复用；含依赖标注）。
///
/// A4：正文只承载步骤列表，不再写 `# 计划：{title}` —— 标题由卡片 `<h3>` 单一呈现。
fn steps_to_markdown(steps: &[Value]) -> String {
    let mut md = String::new();
    for (i, s) in steps.iter().enumerate() {
        let deps: Vec<String> = s["deps"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default();
        let dep_note = if deps.is_empty() {
            String::new()
        } else {
            format!("（依赖 {}）", deps.join(" → "))
        };
        md.push_str(&format!(
            "{}. {}{}\n",
            i + 1,
            s["title"].as_str().unwrap_or(""),
            dep_note
        ));
    }
    md
}

/// M2-C2：计划步骤编辑动作（执行前增删改子任务）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StepEditAction {
    Add,
    Remove,
    Update,
}

/// 生成唯一步骤 id：给定（或生成）stepId 与已有步骤集合去冲突。
fn unique_step_id(base: &str, existing: &[Value]) -> String {
    let mut candidate = if base.trim().is_empty() {
        format!(
            "step-{}",
            Uuid::new_v4()
                .to_string()
                .chars()
                .take(6)
                .collect::<String>()
        )
    } else {
        base.to_string()
    };
    let taken: Vec<&str> = existing
        .iter()
        .filter_map(|s| s["stepId"].as_str())
        .collect();
    if taken.contains(&candidate.as_str()) {
        candidate = format!(
            "{}-{}",
            candidate,
            Uuid::new_v4()
                .to_string()
                .chars()
                .take(6)
                .collect::<String>()
        );
    }
    candidate
}

/// M2-C2：在既有修订上执行步骤级增删改，派生同 plan 新修订。
///
/// 参数动作（`params`，camelCase 对齐前端契约）：
/// - Add   ：`{ planRevisionId?, stepId?, stepTitle?, details?, deps?, beforeStepId? }`
///   （beforeStepId 可选，指定插入到该步骤之前；缺省追加到最后）
/// - Remove：`{ planRevisionId?, stepId }`（同时清理其它步对该 stepId 的依赖引用）
/// - Update：`{ planRevisionId?, stepId, title?, details?, deps? }`
fn edit_steps_on_store(
    s: &mut PlanStore,
    revision_id: &str,
    action: StepEditAction,
    params: &Value,
) -> Option<Value> {
    let rev = s.find_revision(revision_id)?.clone();
    let mut steps: Vec<Value> = rev.steps.clone();
    let title = params
        .get("title")
        .and_then(Value::as_str)
        .filter(|t| !t.trim().is_empty())
        .map(str::to_string)
        .unwrap_or(rev.title.clone());
    let step_id = params.get("stepId").and_then(Value::as_str).unwrap_or("");

    match action {
        StepEditAction::Add => {
            let new_id = unique_step_id(
                params.get("stepId").and_then(Value::as_str).unwrap_or(""),
                &steps,
            );
            let deps: Vec<Value> = params
                .get("deps")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(|s| json!(s))
                        .collect()
                })
                .unwrap_or_default();
            let new_step = json!({
                "stepId": new_id,
                "title": params.get("stepTitle").and_then(Value::as_str).unwrap_or("未命名步骤"),
                "details": params.get("details").and_then(Value::as_str),
                "deps": deps,
            });
            let before = params
                .get("beforeStepId")
                .and_then(Value::as_str)
                .unwrap_or("");
            if before.is_empty() {
                steps.push(new_step);
            } else if let Some(pos) = steps
                .iter()
                .position(|st| st["stepId"].as_str() == Some(before))
            {
                steps.insert(pos, new_step);
            } else {
                steps.push(new_step);
            }
        }
        StepEditAction::Remove => {
            if step_id.is_empty() {
                return None;
            }
            steps.retain(|st| st["stepId"].as_str() != Some(step_id));
            // 清理其它步骤对已删 stepId 的依赖引用（保持 DAG 无悬空边）
            for st in steps.iter_mut() {
                if let Some(arr) = st["deps"].as_array_mut() {
                    arr.retain(|d| d.as_str() != Some(step_id));
                }
            }
        }
        StepEditAction::Update => {
            if step_id.is_empty() {
                return None;
            }
            let target = steps
                .iter_mut()
                .find(|st| st["stepId"].as_str() == Some(step_id))?;
            if let Some(t) = params.get("title").and_then(Value::as_str) {
                target["title"] = json!(t);
            }
            if let Some(d) = params.get("details") {
                target["details"] = d.clone();
            }
            if let Some(deps) = params.get("deps").and_then(Value::as_array) {
                target["deps"] = json!(deps);
            }
        }
    }

    let child = s.spawn_child(&rev.revision_id, title, steps)?;
    Some(revision_view(&child))
}

/// `plans.step.add`：执行前为计划增加子任务（派生新修订，影响后续执行）
pub fn plans_step_add(params: &Value) -> Value {
    let revision_id = params
        .get("planRevisionId")
        .and_then(Value::as_str)
        .unwrap_or("");
    if revision_id.is_empty() {
        return json!({ "error": "planRevisionId 不可为空" });
    }
    let mut s = store().lock().unwrap_or_else(|e| e.into_inner());
    match edit_steps_on_store(&mut s, revision_id, StepEditAction::Add, params) {
        Some(rev) => json!({ "planRevision": rev }),
        None => json!({ "error": "Plan revision not found" }),
    }
}

/// `plans.step.remove`：执行前删除子任务（派生新修订，清理依赖引用）
pub fn plans_step_remove(params: &Value) -> Value {
    let revision_id = params
        .get("planRevisionId")
        .and_then(Value::as_str)
        .unwrap_or("");
    if revision_id.is_empty() {
        return json!({ "error": "planRevisionId 不可为空" });
    }
    let mut s = store().lock().unwrap_or_else(|e| e.into_inner());
    match edit_steps_on_store(&mut s, revision_id, StepEditAction::Remove, params) {
        Some(rev) => json!({ "planRevision": rev }),
        None => json!({ "error": "Plan revision not found" }),
    }
}

/// `plans.step.update`：执行前修改子任务（标题/详情/依赖，派生新修订）
pub fn plans_step_update(params: &Value) -> Value {
    let revision_id = params
        .get("planRevisionId")
        .and_then(Value::as_str)
        .unwrap_or("");
    if revision_id.is_empty() {
        return json!({ "error": "planRevisionId 不可为空" });
    }
    let mut s = store().lock().unwrap_or_else(|e| e.into_inner());
    match edit_steps_on_store(&mut s, revision_id, StepEditAction::Update, params) {
        Some(rev) => json!({ "planRevision": rev }),
        None => json!({ "error": "Plan revision not found" }),
    }
}

/// 读取修订视图（供 `plans.implement` 校验与复用步骤）。
pub fn get_revision_view(revision_id: &str) -> Option<Value> {
    let s = store().lock().unwrap_or_else(|e| e.into_inner());
    s.find_revision(revision_id).map(revision_view)
}

/// 该修订是否已有进行中的运行（`plans.implement` 防重复执行）。
///
/// 按 **plan 谱系**判定：自动重规划会把运行切到同一 `plan_id` 的子修订，
/// 只看 `revision_id` 会漏掉「旧修订的 run 其实还在跑」，从而重复启动第二条 run。
pub fn has_active_run(revision_id: &str) -> bool {
    let s = store().lock().unwrap_or_else(|e| e.into_inner());
    let plan_id = s.find_revision(revision_id).map(|r| r.plan_id.clone());
    s.runs.iter().any(|r| {
        r.status == RunStatus::Running
            && (r.revision_id == revision_id || plan_id.as_deref() == Some(r.plan_id.as_str()))
    })
}

/// 找该修订（或其同 plan 子修订）下**可续跑**的最近一条运行
/// （Paused / Partial / Failed）。
///
/// `plans.implement` 在启动新运行前先查这里：崩溃/失败后用户再次点「实施」时，
/// 从检查点续跑而不是重新发一整条新 run（已完成的步骤不会重复执行副作用）。
pub fn find_resumable_run(revision_id: &str, session: Option<&str>) -> Option<PlanRun> {
    let s = store().lock().unwrap_or_else(|e| e.into_inner());
    let plan_id = s.find_revision(revision_id).map(|r| r.plan_id.clone());
    s.runs
        .iter()
        .filter(|r| {
            (r.revision_id == revision_id || plan_id.as_deref() == Some(r.plan_id.as_str()))
                && matches!(
                    r.status,
                    RunStatus::Paused | RunStatus::Partial | RunStatus::Failed
                )
                && session.is_none_or(|sess| r.session_id == sess)
        })
        .max_by_key(|r| r.created_at)
        .cloned()
}

/// `plans.list`：列出**全部会话**的修订与运行（兼容旧调用方）。
pub fn plans_list() -> Value {
    plans_list_filtered(None)
}

/// `plans.list` 的会话过滤版：带 `sessionKey`/`session` 参数时只返回本会话的计划。
pub fn plans_list_for_session(params: &Value) -> Value {
    plans_list_filtered(session_from_params(params).as_deref())
}

fn plans_list_filtered(session: Option<&str>) -> Value {
    let s = store().lock().unwrap_or_else(|e| e.into_inner());
    let revisions: Vec<Value> = s
        .revisions
        .iter()
        .filter(|r| session.is_none_or(|sess| r.session_id == sess))
        .map(revision_view)
        .collect();
    let runs: Vec<Value> = s
        .runs
        .iter()
        .filter(|r| session.is_none_or(|sess| r.session_id == sess))
        .map(run_view)
        .collect();
    json!({
        "plans": revisions,
        "runs": runs,
        "sessionFilter": session,
    })
}

/// `plans.run`：为修订启动运行实例（会话取参数或继承修订归属）。
pub fn plans_run(params: &Value) -> Value {
    let revision_id = params
        .get("revisionId")
        .and_then(Value::as_str)
        .unwrap_or("");
    if revision_id.is_empty() {
        return json!({ "error": "revisionId 不可为空" });
    }
    let mut s = store().lock().unwrap_or_else(|e| e.into_inner());
    let session = session_from_params(params).or_else(|| {
        s.find_revision(revision_id)
            .map(|rev| rev.session_id.clone())
    });
    let started = match session {
        Some(sess) => s.start_run_for(revision_id, &sess),
        None => s.start_run(revision_id),
    };
    match started {
        Some(run) => {
            let session_key = run.session_id.clone();
            // M3-D1 产品事件：计划确认（开始执行）
            crate::events::product::emit(
                crate::events::product::PLAN_CONFIRMED,
                &session_key,
                json!({ "revision_id": revision_id, "run_id": run.run_id }),
            );
            json!({ "run": run_view(&run) })
        }
        None => json!({ "error": "修订不存在" }),
    }
}

/// `plans.cancel`：取消运行（带会话参数时只允许取消本会话的 run）。
pub fn plans_cancel(params: &Value) -> Value {
    let run_id = params.get("runId").and_then(Value::as_str).unwrap_or("");
    if run_id.is_empty() {
        return json!({ "error": "runId 不可为空" });
    }
    let session = session_from_params(params);
    match store()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .cancel_run(run_id, session.as_deref())
    {
        Some(run) => json!({ "run": run_view(&run) }),
        None => json!({ "error": "运行不存在" }),
    }
}

/// `plans.checklist`（B4）：读取运行执行前清单（含步骤进度）
pub fn plans_checklist(params: &Value) -> Value {
    let run_id = params.get("runId").and_then(Value::as_str).unwrap_or("");
    if run_id.is_empty() {
        return json!({ "error": "runId 不可为空" });
    }
    let session = session_from_params(params);
    let s = store().lock().unwrap_or_else(|e| e.into_inner());
    match s
        .runs
        .iter()
        .find(|r| r.run_id == run_id && session.as_deref().is_none_or(|sess| r.session_id == sess))
    {
        Some(run) => json!({ "run": run_view(run) }),
        None => json!({ "error": "运行不存在" }),
    }
}

/// v3.3：查询运行的步骤进度（当前第几步 / 总步数）。
///
/// 供 runner 发布 `step_progress` 进度事件使用；运行不存在时返回 (0, 0)。
pub fn plan_run_progress(run_id: &str) -> (usize, usize) {
    let s = store().lock().unwrap_or_else(|e| e.into_inner());
    match s.runs.iter().find(|r| r.run_id == run_id) {
        Some(run) => {
            let total = run.steps.len();
            // 当前步 = 第一个非 completed 步骤（1-based）；全完成则返回 total
            let idx = run
                .steps
                .iter()
                .position(|st| st.get("status").and_then(Value::as_str) != Some("completed"))
                .map(|i| i + 1)
                .unwrap_or(total);
            (idx, total)
        }
        None => (0, 0),
    }
}

/// `plans.run.advance`（B4）：勾选清单项 / 完成当前步骤并推进
pub fn plans_run_advance(params: &Value) -> Value {
    plans_run_advance_with_hold(params, false)
}

/// 自动计划专用：最后一步完成后保持 running，等待完成门禁作最终裁决。
pub(crate) fn plans_run_advance_for_verification(params: &Value) -> Value {
    plans_run_advance_with_hold(params, true)
}

fn plans_run_advance_with_hold(params: &Value, hold_for_completion_gate: bool) -> Value {
    let run_id = params.get("runId").and_then(Value::as_str).unwrap_or("");
    if run_id.is_empty() {
        return json!({ "error": "runId 不可为空" });
    }
    let step_id = params.get("stepId").and_then(Value::as_str);
    let checked = params.get("checked").and_then(Value::as_bool);
    let advance = params
        .get("advance")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let session = session_from_params(params);
    let mut s = store().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(sess) = session.as_deref() {
        if !s
            .runs
            .iter()
            .any(|r| r.run_id == run_id && r.session_id == sess)
        {
            return json!({ "error": "运行不存在" });
        }
    }
    match s.advance_run(run_id, step_id, checked, advance, hold_for_completion_gate) {
        Some(run) => json!({ "run": run_view(&run) }),
        None => json!({ "error": "运行不存在" }),
    }
}

/// `plans.resume`：从步骤检查点续跑（`{runId, sessionKey?}`）。
///
/// 网关侧只负责把运行重新打开并回传续跑信息；真正的逐步执行由 `plans.implement`
/// （或运维显式调用 runner）接管。返回里的 `resume` 字段就是结构化恢复事件的数据源。
pub fn plans_resume(params: &Value) -> Value {
    let run_id = params.get("runId").and_then(Value::as_str).unwrap_or("");
    if run_id.is_empty() {
        return json!({ "error": "runId 不可为空" });
    }
    let session = session_from_params(params);
    let mut s = store().lock().unwrap_or_else(|e| e.into_inner());
    // 只允许从「被中断/可重试终态」续跑：Running 可能仍在执行，Completed/Cancelled
    // 没有续跑语义——把已完成 run 重新打开是伪造进度。
    let resumable = s.runs.iter().find(|r| r.run_id == run_id).is_some_and(|r| {
        matches!(
            r.status,
            RunStatus::Paused | RunStatus::Partial | RunStatus::Failed
        ) && session.as_deref().is_none_or(|sess| r.session_id == sess)
    });
    if !resumable {
        return json!({ "error": "运行不可续跑（不存在或不在 paused/partial/failed）" });
    }
    let completed = checkpoint::completed_step_ids(run_id);
    match s.resume_run_with(run_id, &completed) {
        Some(report) => json!({
            "run": run_view(&report.run),
            "resume": {
                "runId": run_id,
                "reasonCode": "checkpoint_recovery",
                "wasInterrupted": report.was_interrupted,
                "reopenedStepId": report.reopened_step,
                "resumedFromStepId": report.resumed_from_step,
                "restoredSteps": report.restored_steps,
                "skippedSteps": report.skipped_steps,
                "remainingSteps": report.remaining_steps,
                "orphanedSteps": report.orphaned_steps,
            },
        }),
        None => json!({ "error": "运行不存在" }),
    }
}

/// 运行快照里的状态字符串（runner 收尾用）。
pub fn run_status(run_id: &str) -> Option<String> {
    let s = store().lock().unwrap_or_else(|e| e.into_inner());
    s.runs
        .iter()
        .find(|r| r.run_id == run_id)
        .map(|r| r.status.to_string())
}

/// 运行实例里已完成的步骤数（runner 的 max_steps 预算按**整条 run**计）。
pub fn completed_step_count(run_id: &str) -> usize {
    let s = store().lock().unwrap_or_else(|e| e.into_inner());
    s.runs
        .iter()
        .find(|r| r.run_id == run_id)
        .map(|r| count_status(r, "completed"))
        .unwrap_or(0)
}

/// 本会话当前仍在进行/可续跑的计划摘要（压缩交接 `active_plan` 数据源）。
pub fn active_plan_summary(session: &str) -> Option<(String, String, Option<String>)> {
    let s = store().lock().unwrap_or_else(|e| e.into_inner());
    let run = s
        .runs
        .iter()
        .filter(|r| r.session_id == session)
        .filter(|r| !r.status.is_terminal() || r.status == RunStatus::Partial)
        .max_by_key(|r| r.created_at)?;
    let title = s
        .find_revision(&run.revision_id)
        .map(|rev| rev.title.clone())
        .unwrap_or_else(|| run.run_id.clone());
    let current_step = run.current_step_id.as_deref().and_then(|sid| {
        run.steps
            .iter()
            .find(|st| st["stepId"].as_str() == Some(sid))
            .and_then(|st| st["title"].as_str().map(str::to_string))
    });
    Some((run.plan_id.clone(), title, current_step))
}

/// 交接包用的计划快照：把「已完成 / 待办 / 失败阻塞」从步骤状态里显式分出来。
///
/// 与 [`active_plan_summary`] 的差别：后者只给 UI 一个当前步骤，本结构给**下一段**
/// 足够接续的步骤清单；`skipped` 不算待办，`failed` 不算已完成。
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct PlanHandoff {
    pub plan_id: String,
    pub title: String,
    pub current_step: Option<String>,
    pub completed: Vec<String>,
    pub pending: Vec<String>,
    pub blocked: Vec<String>,
}

/// 读取本会话最近一条可续跑计划的交接快照；没有计划返回 `None`。
pub fn handoff_summary(session: &str) -> Option<PlanHandoff> {
    handoff_for(&store().lock().unwrap_or_else(|e| e.into_inner()), session)
}

fn handoff_for(s: &PlanStore, session: &str) -> Option<PlanHandoff> {
    let run = s
        .runs
        .iter()
        .filter(|r| r.session_id == session)
        .filter(|r| !r.status.is_terminal() || r.status == RunStatus::Partial)
        .max_by_key(|r| r.created_at)?;
    let title = s
        .find_revision(&run.revision_id)
        .map(|rev| rev.title.clone())
        .unwrap_or_else(|| run.run_id.clone());
    let current_step = run.current_step_id.as_deref().and_then(|sid| {
        run.steps
            .iter()
            .find(|st| st["stepId"].as_str() == Some(sid))
            .and_then(|st| st["title"].as_str().map(str::to_string))
    });
    let mut out = PlanHandoff {
        plan_id: run.plan_id.clone(),
        title,
        current_step,
        ..Default::default()
    };
    for step in &run.steps {
        let title = step["title"].as_str().unwrap_or("").trim();
        if title.is_empty() {
            continue;
        }
        match step["status"].as_str() {
            Some("completed") => out.completed.push(title.to_string()),
            Some("failed" | "blocked" | "pending_confirmation") => out.blocked.push(title.to_string()),
            Some("pending" | "in_progress") => out.pending.push(title.to_string()),
            // skipped 是「明确不做」，既不是待办也不是失败。
            _ => {}
        }
    }
    Some(out)
}

/// 上下文用量达到这个比例就触发重规划。分子/分母必须成对修改。
const REPLAN_USED_NUMERATOR: usize = 3;
const REPLAN_USED_DENOMINATOR: usize = 4;

/// 预算是否已接近上限（≥ 75%）：runner 在硬停前触发一次自动重规划。
///
/// 纯函数，便于单测钉住「接近」的定义；`max=0` 时永不触发（没有预算就没有上限）。
pub fn budget_near_limit(used: usize, max: usize) -> bool {
    max > 0
        && used.saturating_mul(REPLAN_USED_DENOMINATOR) >= max.saturating_mul(REPLAN_USED_NUMERATOR)
}

/// 自动重规划入口（runner 用）：加锁 + 调用 [`PlanStore::auto_replan`]。
pub(crate) fn auto_replan_run(
    run_id: &str,
    reason_code: &str,
    detail: &str,
    prompt: &str,
) -> Option<AutoReplanReport> {
    store()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .auto_replan(run_id, reason_code, detail, prompt, None)
}

/// 单步失败入口（runner 用）：返回失败后的运行快照与被阻塞的下游。
pub(crate) fn fail_step_run(
    run_id: &str,
    step_id: &str,
    reason: &str,
) -> Option<StepFailureReport> {
    store()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .fail_step(run_id, step_id, reason)
}

/// 从检查点续跑入口（runner 用）：读取检查点 + 并入运行状态。
pub(crate) fn resume_run_from_checkpoint(run_id: &str) -> Option<RunResumeReport> {
    let completed = checkpoint::completed_step_ids(run_id);
    store()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .resume_run_with(run_id, &completed)
}

/// 兜底收口入口（runner 循环意外退出时用）：按步骤事实落终态并持久化。
pub(crate) fn settle_run(run_id: &str) -> Option<String> {
    let mut s = store().lock().unwrap_or_else(|e| e.into_inner());
    let idx = s.runs.iter().position(|r| r.run_id == run_id)?;
    settle_run_status(&mut s.runs[idx]);
    sync_checklist(&mut s.runs[idx]);
    bump_state(&mut s.runs[idx]);
    let status = s.runs[idx].status.to_string();
    s.save();
    Some(status)
}

/// 自动计划是否处于「步骤全完成、等待完成门禁」的内部阶段。
pub(crate) fn run_awaits_completion_gate(run_id: &str) -> bool {
    let s = store().lock().unwrap_or_else(|e| e.into_inner());
    s.runs.iter().any(|run| {
        run.run_id == run_id
            && run.status == RunStatus::Running
            && run.current_step_id.is_none()
            && !run.steps.is_empty()
            && run
                .steps
                .iter()
                .all(|step| step["status"] == "completed")
    })
}

/// 完成门禁后的唯一运行终态提交点。
///
/// 待验收运行先按真实步骤结算；只有门禁放行才保留 completed，否决则写 partial。
/// 步骤完成事实不被改写，事件和 plans.list/checklist 在裁决前只能看到 running。
pub(crate) fn finalize_run_with_verdict(
    run_id: &str,
    completion_allowed: bool,
    reason_code: &str,
) -> Option<String> {
    let mut s = store().lock().unwrap_or_else(|e| e.into_inner());
    let idx = s.runs.iter().position(|r| r.run_id == run_id)?;
    let run = &mut s.runs[idx];
    settle_run_status(run);
    if !completion_allowed && run.status == RunStatus::Completed {
        run.status = RunStatus::Partial;
        run.terminal_reason = Some(reason_code.to_string());
    }
    sync_checklist(run);
    bump_state(run);
    let status = run.status.to_string();
    s.save();
    Some(status)
}

/// 执行体在任何步骤启动前失败时，显式收掉已经创建的 run。
///
/// `settle_run` 看到 pending/in_progress 会有意保持 running（供正常执行与续跑），
/// 因而不能处理「修订在启动后、派发前消失」这类入口失败。这里保留外部取消等
/// 既有终态，只把尚未启动的步骤标为 blocked，并把运行按事实收为 failed。
pub(crate) fn fail_run_before_start(run_id: &str, reason_code: &str) -> Option<String> {
    let mut s = store().lock().unwrap_or_else(|e| e.into_inner());
    let idx = s.runs.iter().position(|r| r.run_id == run_id)?;
    let run = &mut s.runs[idx];
    if run.status.is_terminal() {
        return Some(run.status.to_string());
    }
    run.status = RunStatus::Failed;
    run.current_step_id = None;
    run.finished_at = Some(now_ms());
    run.terminal_reason = Some(reason_code.to_string());
    for step in &mut run.steps {
        if matches!(step["status"].as_str(), Some("pending" | "in_progress")) {
            step["status"] = json!("blocked");
            step["reason"] = json!(format!("执行体在步骤启动前退出：{reason_code}"));
        }
    }
    sync_checklist(run);
    bump_state(run);
    let status = run.status.to_string();
    s.save();
    Some(status)
}

/// 后台执行体返回 Err 时的幂等终态兜底。
///
/// 与 `fail_run_before_start` 不同，这里允许执行体已经有真实完成步骤：
/// 未执行/未完成的步骤只标记 blocked，由统一步骤裁决得到 partial 或 failed。
/// 已有终态返回 None，晚到错误不得覆盖用户取消或已提交结果。
pub(crate) fn fail_run_after_runner_error(run_id: &str, reason_code: &str) -> Option<String> {
    let mut s = store().lock().unwrap_or_else(|e| e.into_inner());
    let idx = s.runs.iter().position(|r| r.run_id == run_id)?;
    let run = &mut s.runs[idx];
    if run.status.is_terminal() {
        return None;
    }
    for step in &mut run.steps {
        if matches!(step["status"].as_str(), Some("pending" | "in_progress")) {
            step["status"] = json!("blocked");
            step["reason"] = json!(format!("后台执行体提前退出：{reason_code}"));
        }
    }
    run.current_step_id = None;
    settle_run_status(run);
    run.terminal_reason = Some(reason_code.to_string());
    sync_checklist(run);
    bump_state(run);
    let status = run.status.to_string();
    s.save();
    Some(status)
}

/// `plans.rollback`：回滚到上一修订（`{runId, reason?, sessionKey?}`）。
///
/// 不删任何修订：当前修订标 `superseded`，目标修订恢复 `current`；
/// 运行切回目标步骤并发出 `kind=plan_rollback` 事件所需的数据。
pub fn plans_rollback(params: &Value) -> Value {
    let run_id = params.get("runId").and_then(Value::as_str).unwrap_or("");
    if run_id.is_empty() {
        return json!({ "error": "runId 不可为空" });
    }
    let reason = params
        .get("reason")
        .and_then(Value::as_str)
        .unwrap_or("user_requested");
    let session = session_from_params(params);
    let mut s = store().lock().unwrap_or_else(|e| e.into_inner());
    match s.rollback_run(run_id, session.as_deref(), reason) {
        Some(report) => json!({
            "run": run_view(&report.run),
            // 回滚后目标修订是新的 current：随响应返回，前端才能立刻把方案卡切回去
            // （`PlanRevision` 事件的 generation 是递减的，单调采纳守卫会拒绝）。
            "planRevision": s.find_revision(&report.to_revision_id).map(revision_view),
            "rollback": {
                "kind": "plan_rollback",
                "runId": run_id,
                "fromRevisionId": report.from_revision_id,
                "toRevisionId": report.to_revision_id,
                "reason": report.reason,
                "stepsChanged": report.steps_changed,
                "carriedOverSteps": report.carried_over_steps,
            },
        }),
        None => json!({ "error": "无可回滚的重规划记录（或目标修订不存在）" }),
    }
}

/// `plans.replan`（B4 + 前瞻）：多步前瞻动态重规划
///
/// 参数：`runId` / `observation`（或 `prompt`）/ `title?` / `apply?`。
/// `apply=true` 才允许「跳步」这类破坏性动作落地（跳过已排定步骤）；默认只回报
/// 前瞻判定与代价估算，便于调用方先看后定。`rebuild`（生成新修订）不破坏运行实例，
/// 故不受 `apply` 约束。
pub fn plans_replan(params: &Value) -> Value {
    let run_id = params.get("runId").and_then(Value::as_str).unwrap_or("");
    if run_id.is_empty() {
        return json!({ "error": "runId 不可为空" });
    }
    let observation = params
        .get("observation")
        .and_then(Value::as_str)
        .unwrap_or("");
    let prompt = params.get("prompt").and_then(Value::as_str).unwrap_or("");
    let title = params.get("title").and_then(Value::as_str);
    let apply = params
        .get("apply")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let session = session_from_params(params);
    let mut s = store().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(sess) = session.as_deref() {
        if !s
            .runs
            .iter()
            .any(|r| r.run_id == run_id && r.session_id == sess)
        {
            return json!({ "error": "运行不存在" });
        }
    }
    match s.replan_run(run_id, observation, prompt, title, apply) {
        Some(outcome) => {
            let mut res = json!({
                "deviated": outcome.deviated,
                "similarity": outcome.similarity,
                "mode": outcome.mode.as_str(),
                "applied": outcome.applied,
                "lookahead": outcome.lookahead,
                "bestMatch": outcome.best_match,
                "skippedSteps": outcome.skipped_steps,
                "proposedSkippedStepIds": outcome.proposed_skipped,
                "blockedByDeps": outcome.blocked_by_deps,
                "costBefore": outcome.cost_before,
                "costAfter": outcome.cost_after,
            });
            if let Some(rev) = &outcome.revision {
                res["revision"] = revision_view(rev);
            }
            // 落地的判定必须回传运行快照（跳步改了步骤状态、rebuild 改了 run.replan）
            if outcome.applied {
                if let Some(run) = s.runs.iter().find(|r| r.run_id == run_id) {
                    res["run"] = run_view(run);
                }
            }
            res
        }
        None => json!({ "error": "运行不存在" }),
    }
}

/// 并行执行目标快照（runner 真执行用）：缺省只取硬依赖已满足的 pending 步骤。
pub(crate) fn parallel_snapshot(
    run_id: &str,
    step_ids: &[String],
    include_dependencies: bool,
) -> Result<ParallelTargetSelection, Value> {
    store()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .parallel_targets(run_id, step_ids, include_dependencies)
}

/// 并行真执行结果回填（runner 真执行用）：写步骤终态 + `run.parallel_batch`。
pub(crate) fn parallel_apply(run_id: &str, results: &[Value]) -> Option<PlanRun> {
    store()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .parallel_run_apply(run_id, results)
}

/// `plans.parallel.run`（B4）：并行子任务——确定性扇出聚合（写 `run.parallel_batch`）
pub fn plans_parallel_run(params: &Value) -> Value {
    let run_id = params.get("runId").and_then(Value::as_str).unwrap_or("");
    if run_id.is_empty() {
        return json!({ "error": "runId 不可为空" });
    }
    let step_ids: Vec<String> = params
        .get("stepIds")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let fail_step_ids: Vec<String> = params
        .get("failStepIds")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let session = session_from_params(params);
    let mut s = store().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(sess) = session.as_deref() {
        if !s
            .runs
            .iter()
            .any(|r| r.run_id == run_id && r.session_id == sess)
        {
            return json!({ "error": "运行不存在" });
        }
    }
    let include_dependencies = params
        .get("include_dependencies")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    match s.parallel_run(run_id, &step_ids, &fail_step_ids, include_dependencies) {
        Ok(run) => json!({ "run": run_view(&run) }),
        Err(error) => error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decompose_simple_task_three_steps() {
        let d = decompose("解释什么是闭包");
        let steps = d.steps;
        assert_eq!(steps.len(), 3);
        assert_eq!(steps[0]["stepId"], "step-1");
        // A4：正文只承载步骤列表，不再重复写 `# 计划：…` 标题行（标题由卡片 `<h3>` 呈现）。
        assert!(
            !d.markdown.contains("# 计划："),
            "方案正文不得重复计划标题：{}",
            d.markdown
        );
        // A4/A5：正文不得残留硬编码中文标签。
        assert!(!d.markdown.contains("**编排形态**"));
        assert!(!d.markdown.contains("**决策理由**"));
    }

    #[test]
    fn test_decompose_complex_task_multiple_steps() {
        let steps = decompose("实现登录模块、写单元测试并部署到服务器").steps;
        assert!(steps.len() >= 2, "复杂任务应拆解为多步: {}", steps.len());
        // 每步含角色前缀
        assert!(steps
            .iter()
            .any(|s| s["title"].as_str().is_some_and(|t| t.starts_with('['))));
    }

    /// A10 回归护栏：角色徽标只在**展示层**本地化，机器标识（[`SubtaskSpec::role`] /
    /// `deps` 匹配键）**一字不改**。
    ///
    /// 背景：`[检索]` / `[HTML]` / `[PPT]` 中英混排。若有人把 `step_role_badge` 的映射
    /// 删掉（或写宽），或把本地化误落到机器 `role` 上，本用例必须变红。
    #[test]
    fn a10_role_badge_localized_display_machine_roles_unchanged() {
        // 1) 展示层映射：交付物角色 → 本地化类名。
        assert_eq!(
            step_role_badge("HTML"),
            "网页",
            "HTML 徽标应本地化为「网页」"
        );
        assert_eq!(
            step_role_badge("PPT"),
            "演示文稿",
            "PPT 徽标应本地化为「演示文稿」"
        );
        // 2) 其余角色必须**原样透传**（防映射写宽，把不该改的也改了）。
        for role in [
            "检索",
            "表格",
            "文档",
            "交付",
            "编码实现",
            "测试",
            "Research",
            "HTMLx",
        ] {
            assert_eq!(
                step_role_badge(role),
                role,
                "非 HTML/PPT 角色应原样透传，不得改写：{role}"
            );
        }

        // 3) 机器标识不变：复合交付任务的 SubtaskSpec.role 仍是原始机器键（deps 匹配键）。
        const COMPOSITE: &str = "搜索今天的AI新闻，并整理成html网页再成PPT给我看";
        let c = crate::orchestration::deliverable::detect(COMPOSITE)
            .expect("复合交付任务应识别出交付物契约");
        let specs = crate::orchestration::deliverable::contract_to_specs(&c);
        let roles: Vec<&str> = specs.iter().map(|s| s.role.as_str()).collect();
        assert_eq!(
            roles,
            vec!["检索", "HTML", "PPT"],
            "机器 role 必须保持原始标识（deps 匹配键），本地化只发生在展示层"
        );
        let deps: Vec<Vec<String>> = specs.iter().map(|s| s.deps.clone()).collect();
        assert_eq!(
            deps,
            vec![
                Vec::<String>::new(),
                vec!["检索".to_string()],
                vec!["HTML".to_string()],
            ],
            "SubtaskSpec.deps 仍由机器 role 解析（不因展示层本地化而漂移）"
        );

        // 4) 端到端：计划卡步骤展示本地化徽标，且 DAG deps 由机器 role 正确映射为 stepId。
        let steps = decompose(COMPOSITE).steps;
        let titles: Vec<String> = steps
            .iter()
            .map(|s| s["title"].as_str().unwrap_or_default().to_string())
            .collect();
        assert!(
            titles.iter().any(|t| t.starts_with("[网页]")),
            "HTML 步骤应展示本地化徽标「[网页]」，实际：{titles:?}"
        );
        assert!(
            titles.iter().any(|t| t.starts_with("[演示文稿]")),
            "PPT 步骤应展示本地化徽标「[演示文稿]」，实际：{titles:?}"
        );
        assert!(
            !titles
                .iter()
                .any(|t| t.starts_with("[HTML]") || t.starts_with("[PPT]")),
            "展示层不得残留中英混排的原始徽标「[HTML]」/「[PPT]」，实际：{titles:?}"
        );
        let html_idx = titles
            .iter()
            .position(|t| t.starts_with("[网页]"))
            .expect("应有本地化的 HTML 步骤");
        let ppt_idx = titles
            .iter()
            .position(|t| t.starts_with("[演示文稿]"))
            .expect("应有本地化的 PPT 步骤");
        assert_eq!(
            steps[ppt_idx]["deps"],
            json!(vec![format!("step-{}", html_idx + 1)]),
            "PPT 步骤的 DAG 依赖应由机器 role「HTML」映射到对应 stepId（证明机器标识未被本地化）"
        );
    }

    #[test]
    fn test_plan_store_roundtrip() {
        let dir = std::env::temp_dir().join(format!("mgt-plan-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        // 用临时路径测试序列化往返
        let mut s = PlanStore::default();
        let rev = s.create_revision("测试计划：重构并优化", None, None);
        assert!(rev.plan_id.starts_with("plan-"));
        assert!(!rev.markdown.is_empty());
        assert!(!rev.steps.is_empty());

        let run = s.start_run(&rev.revision_id).expect("应能启动运行");
        assert_eq!(run.status.to_string(), "running");
        assert_eq!(run.steps[0]["status"], "in_progress");
        // B4：启动即前置生成执行前清单，初始全未勾选
        assert_eq!(run.checklist.len(), run.steps.len());
        assert!(run.checklist.iter().all(|c| !c.checked));

        let cancelled = s.cancel_run(&run.run_id, None).expect("应能取消");
        assert_eq!(cancelled.status.to_string(), "cancelled");
        assert!(cancelled.finished_at.is_some());
    }

    /// Gap3：取消运行后，清单勾选必须与步骤状态一致（无完成步骤 → 全不勾选）。
    #[test]
    fn test_cancel_run_checklist_matches_step_status() {
        let mut s = PlanStore::default();
        let rev = s.create_revision("测试计划：重构并优化", None, None);
        let run = s.start_run(&rev.revision_id).unwrap();
        let cancelled = s.cancel_run(&run.run_id, None).expect("应能取消");
        assert!(
            cancelled.checklist.iter().all(|c| !c.checked),
            "取消后（无 completed 步骤）不得有勾选项：{:?}",
            cancelled.checklist
        );
        for st in &cancelled.steps {
            assert_ne!(
                st["status"].as_str(),
                Some("completed"),
                "取消后不得有 completed 步骤"
            );
        }
    }

    /// 未显式给标题时，标题必须由 prompt 派生，而不是硬编码的中文占位。
    ///
    /// 回归背景：`create_revision` 曾用 `"未命名计划"` 作兜底，于是计划卡标题
    /// 在任何非中文界面里都显示中文（实测在 en 界面截图里就是中文）。
    /// 同时钉住「引擎不硬编码语言」这条不变量。
    #[test]
    fn test_untitled_revision_derives_title_from_prompt() {
        let mut s = PlanStore::default();
        const CJK_START: char = '\u{4e00}';
        const CJK_END: char = '\u{9fff}';

        // 1) 无显式标题 -> 用 prompt 本身（用户自己的话）
        let prompt = "帮我做一个完善的 FPS 第一人称射击游戏";
        assert_eq!(s.create_revision(prompt, None, None).title, prompt);

        // 2) 不硬编码语言：英文 prompt 派生出的标题里不应出现 CJK
        let ascii_prompt = "build an FPS game in Rust";
        let ascii = s.create_revision(ascii_prompt, None, None);
        assert_eq!(ascii.title, ascii_prompt);
        assert!(
            !ascii
                .title
                .chars()
                .any(|c| (CJK_START..=CJK_END).contains(&c)),
            "英文 prompt 派生的标题不应含中文：{}",
            ascii.title
        );

        // 3) 显式标题优先；超长 prompt 截到 40 字符（与 plans.analyze 预览一致）
        assert_eq!(
            s.create_revision(prompt, Some("自定义标题"), None).title,
            "自定义标题"
        );
        assert_eq!(
            s.create_revision(&"x".repeat(100), None, None)
                .title
                .chars()
                .count(),
            40
        );
    }

    #[test]
    fn test_advance_run_checklist_and_completion() {
        let mut s = PlanStore::default();
        let rev = s.create_revision("测试计划：重构并优化", None, None);
        let run = s.start_run(&rev.revision_id).unwrap();
        let first_step = run.checklist[0].step_id.clone();

        // 勾选第一项清单
        let checked = s
            .advance_run(&run.run_id, Some(&first_step), Some(true), false, false)
            .unwrap();
        assert!(checked.checklist[0].checked);

        // 逐步推进：每轮完成当前步骤，直到全部完成
        let mut run = checked;
        while run.current_step_id.is_some() {
            run = s.advance_run(&run.run_id, None, None, true, false).unwrap();
        }
        assert_eq!(run.status.to_string(), "completed");
        assert!(run.current_step_id.is_none());
        assert!(run.finished_at.is_some());
        assert!(run.checklist.iter().all(|c| c.checked));
    }

    #[test]
    fn test_replan_similar_observation_stays_on_plan() {
        let mut s = PlanStore::default();
        let rev = s.create_revision("测试计划：重构并优化", None, None);
        let run = s.start_run(&rev.revision_id).unwrap();
        // 观测与当前步骤完全一致 → 相似度高 → 不偏离
        let current_title = run.steps[0]["title"].as_str().unwrap_or("").to_string();
        let outcome = s
            .replan_run(&run.run_id, &current_title, "", None, false)
            .unwrap();
        assert!(!outcome.deviated);
        assert_eq!(outcome.mode, ReplanMode::OnPlan);
        assert!(outcome.similarity > 0.9);
        assert!(outcome.revision.is_none());
        // 前瞻窗口含当前步（distance=0），未落地任何改动
        assert_eq!(outcome.lookahead[0]["distance"], 0);
        assert!(!outcome.applied);
        assert_eq!(outcome.cost_before, outcome.cost_after);
    }

    #[test]
    fn test_replan_deviated_creates_child_revision() {
        let mut s = PlanStore::default();
        let rev = s.create_revision("测试计划：重构并优化", None, None);
        let run = s.start_run(&rev.revision_id).unwrap();

        // 完全不相关观测 → 偏离 → 生成同 plan 子修订（谱系关联）
        let outcome = s
            .replan_run(&run.run_id, "遭遇网络超时，切换代理方案", "", None, false)
            .unwrap();
        assert!(outcome.deviated);
        assert_eq!(outcome.mode, ReplanMode::Rebuild);
        assert!(outcome.applied);
        assert!(outcome.similarity < 0.15);
        let child = outcome.revision.expect("偏离应生成新修订");
        assert_eq!(child.plan_id, rev.plan_id);
        assert_eq!(
            child.parent_revision_id.as_deref(),
            Some(rev.revision_id.as_str())
        );
        assert!(child.generation > rev.generation);
        // 运行实例记录 replan diff（含判定模式与代价模型）
        let run = s.runs.iter().find(|r| r.run_id == run.run_id).unwrap();
        let replan = run.replan.as_ref().expect("应记录 replan diff");
        assert_eq!(replan["previousRevisionId"], rev.revision_id);
        assert_eq!(replan["mode"], "rebuild");
        assert!(replan["costBefore"]["remainingSteps"].as_u64().unwrap() > 0);
        // 谱系 current 唯一性：旧修订 false、新修订 true
        assert!(
            !s.revisions
                .iter()
                .find(|r| r.revision_id == rev.revision_id)
                .unwrap()
                .current
        );
        assert!(
            s.revisions
                .iter()
                .find(|r| r.revision_id == child.revision_id)
                .unwrap()
                .current
        );
    }

    /// 构造受控修订：步骤标题用无交集 token，使向量余弦可预期（0 / 1）。
    fn store_with_steps(steps: Vec<Value>) -> (PlanStore, PlanRun) {
        let rev = PlanRevision {
            revision_id: "rev-fixed".to_string(),
            plan_id: "plan-fixed".to_string(),
            parent_revision_id: None,
            generation: 1,
            title: "controlled".to_string(),
            markdown: "controlled".to_string(),
            steps,
            strategy: None,
            rationale: None,
            fingerprint: None,
            session_id: DEFAULT_SESSION_ID.to_string(),
            legacy_session: false,
            superseded: false,
            superseded_by: None,
            current: true,
            created_at: 0,
        };
        let mut s = PlanStore {
            revisions: vec![rev],
            runs: Vec::new(),
            next_generation: 1,
            runs_pruned: 0,
        };
        let run = s.start_run("rev-fixed").expect("受控修订应能开跑");
        (s, run)
    }

    fn step(id: &str, title: &str, deps: Vec<&str>) -> Value {
        json!({ "stepId": id, "title": title, "deps": deps })
    }

    #[test]
    fn test_lookahead_window_bounded_and_skips_settled_steps() {
        let mut steps: Vec<Value> = (0..6)
            .map(|i| step(&format!("s{i}"), &format!("alpha{i} bravo{i}"), vec![]))
            .collect();
        // 已完成的步骤不再作为前瞻目标（不该被重新"命中"）
        steps[1]["status"] = json!("completed");
        for st in steps.iter_mut() {
            if st["status"].is_null() {
                st["status"] = json!("pending");
            }
        }
        let hits = lookahead_hits(&steps, 0, "alpha3 bravo3");
        assert_eq!(
            hits.len(),
            REPLAN_LOOKAHEAD_WINDOW,
            "前瞻窗口必须封顶，长计划不得整段参与判定"
        );
        assert!(
            hits.iter().all(|h| h.step_id != "s1"),
            "已完成步骤不得出现在前瞻窗口"
        );
        // distance 单调递增且 0 起（0 = 当前步）
        assert_eq!(hits[0].distance, 0);
        assert!(hits.windows(2).all(|w| w[0].distance < w[1].distance));
    }

    #[test]
    fn test_decide_replan_mode_semantics() {
        let hit = |id: &str, sim: f64, distance: usize| LookaheadHit {
            step_id: id.to_string(),
            title: id.to_string(),
            similarity: sim,
            distance,
        };
        // 当前步达标 → 计划内（即便后续步更相似也不跳）
        assert_eq!(
            decide_replan_mode(0.9, &[hit("a", 0.1, 0), hit("b", 1.0, 1)]),
            (ReplanMode::OnPlan, None)
        );
        // 当前步不达标、后续步显著命中 → 已推进（跳步），下标指向命中项
        let hits = vec![hit("a", 0.0, 0), hit("b", 0.05, 1), hit("c", 0.6, 2)];
        assert_eq!(
            decide_replan_mode(0.0, &hits),
            (ReplanMode::Advance, Some(2))
        );
        // 后续步全不达标 → 真偏离
        assert_eq!(
            decide_replan_mode(0.0, &[hit("a", 0.0, 0), hit("b", 0.05, 1)]),
            (ReplanMode::Rebuild, None)
        );
        // 仅命中当前步（distance=0）不算前瞻推进
        assert_eq!(
            decide_replan_mode(0.0, &[hit("a", 0.0, 0)]),
            (ReplanMode::Rebuild, None)
        );
        // 近义串味保护：命中步须显著高于当前步，微弱领先不足以跳步
        assert_eq!(
            decide_replan_mode(0.10, &[hit("a", 0.10, 0), hit("b", 0.16, 1)]),
            (ReplanMode::Rebuild, None)
        );
    }

    #[test]
    fn test_cost_model_never_fabricates_without_samples() {
        let (s, run) = store_with_steps(vec![
            step("s1", "alpha one", vec![]),
            step("s2", "bravo two", vec![]),
            step("s3", "charlie three", vec![]),
        ]);
        // 无任何已完成步骤 → 剩余步数可数，但平均/预计必须为 null（不虚报 ETA）
        let cost = estimate_cost(&run, run.started_at.unwrap_or(0) + 5_000);
        assert_eq!(cost["remainingSteps"], 3);
        assert_eq!(cost["sampleCount"], 0);
        assert!(cost["avgStepMs"].is_null());
        assert!(cost["estimatedRemainingMs"].is_null());

        // 并行批逐步实测样本 → 用真实均值外推（此处 1000/2000 → 均值 1500 × 剩 2 步）
        let mut s = s;
        s.runs[0].steps[0]["status"] = json!("completed");
        s.runs[0].parallel_batch = Some(json!({
            "results": [
                { "stepId": "s1", "status": "completed", "elapsedMs": 1000 },
                { "stepId": "s9", "status": "failed", "elapsedMs": 99999 },
            ],
        }));
        let cost = estimate_cost(&s.runs[0], run.started_at.unwrap_or(0) + 60_000);
        assert_eq!(cost["sampleCount"], 1, "失败步骤耗时不得计入样本");
        assert_eq!(cost["avgStepMs"], 1000);
        assert_eq!(cost["remainingSteps"], 2);
        assert_eq!(cost["estimatedRemainingMs"], 2000);
    }

    #[test]
    fn test_replan_advance_requires_apply_and_skips_intervening_steps() {
        let (mut s, run) = store_with_steps(vec![
            step("s1", "alpha bravo", vec![]),
            step("s2", "delta echo", vec![]),
            step("s3", "zulu yankee xray", vec![]),
        ]);
        // 观测命中第 3 步 → 前瞻判定「已推进」，但默认只回报建议、不改运行
        let dry = s
            .replan_run(&run.run_id, "zulu yankee xray", "", None, false)
            .unwrap();
        assert_eq!(dry.mode, ReplanMode::Advance);
        assert!(!dry.applied);
        assert_eq!(dry.best_match["stepId"], "s3");
        assert_eq!(
            dry.proposed_skipped,
            vec!["s1".to_string(), "s2".to_string()]
        );
        assert_eq!(dry.skipped_steps, 0);
        let untouched = s.runs.iter().find(|r| r.run_id == run.run_id).unwrap();
        assert_eq!(untouched.current_step_id.as_deref(), Some("s1"));
        assert!(untouched.replan.is_none(), "未落地不得写 run.replan");

        // apply=true → 落地跳步：其间未完成步骤置 skipped，命中步成为当前步
        let applied = s
            .replan_run(&run.run_id, "zulu yankee xray", "", None, true)
            .unwrap();
        assert!(applied.applied);
        assert_eq!(applied.skipped_steps, 2);
        let updated = s.runs.iter().find(|r| r.run_id == run.run_id).unwrap();
        assert_eq!(updated.current_step_id.as_deref(), Some("s3"));
        let status = |id: &str| {
            updated
                .steps
                .iter()
                .find(|st| st["stepId"].as_str() == Some(id))
                .and_then(|st| st["status"].as_str())
                .unwrap_or_default()
                .to_string()
        };
        assert_eq!(status("s1"), "skipped");
        assert_eq!(status("s2"), "skipped");
        assert_eq!(status("s3"), "in_progress");
        // 清单与步骤状态一致：被跳过的步骤不得显示为已勾选
        assert!(updated.checklist.iter().all(|c| !c.checked));
        let replan = updated.replan.as_ref().expect("落地跳步应记录 diff");
        assert_eq!(replan["mode"], "advance");
        assert_eq!(replan["stepsChanged"], 2);
        assert_eq!(replan["bestMatch"]["stepId"], "s3");
        assert_eq!(applied.cost_after["remainingSteps"], 1);
    }

    #[test]
    fn test_replan_advance_refuses_to_break_dependency_order() {
        // s3 依赖 s2：s2 未完成时跳过 s2 会破坏依赖序 → 只回报、不落地
        let (mut s, run) = store_with_steps(vec![
            step("s1", "alpha bravo", vec![]),
            step("s2", "delta echo", vec![]),
            step("s3", "zulu yankee xray", vec!["s2"]),
        ]);
        let outcome = s
            .replan_run(&run.run_id, "zulu yankee xray", "", None, true)
            .unwrap();
        assert_eq!(outcome.mode, ReplanMode::Advance);
        assert!(!outcome.applied, "前置未完成时不得落地跳步");
        assert_eq!(outcome.blocked_by_deps, vec!["s2".to_string()]);
        let untouched = s.runs.iter().find(|r| r.run_id == run.run_id).unwrap();
        assert_eq!(untouched.current_step_id.as_deref(), Some("s1"));
        assert!(untouched.replan.is_none());
    }

    #[test]
    fn test_plans_replan_rpc_validates_and_reports_unknown_run() {
        assert!(plans_replan(&json!({})).get("error").is_some());
        assert!(plans_replan(&json!({ "runId": "run-missing" }))
            .get("error")
            .is_some());
    }

    #[test]
    fn test_parallel_run_deterministic_aggregation() {
        let mut s = PlanStore::default();
        let rev = s.create_revision("测试计划：重构并优化", None, None);
        let run = s.start_run(&rev.revision_id).unwrap();
        let ids: Vec<String> = run
            .steps
            .iter()
            .filter_map(|st| st["stepId"].as_str().map(str::to_string))
            .collect();
        assert!(!ids.is_empty());

        // 全部成功：聚合 completed、successful=总数；离线路径显式 simulated=true
        let ok = s.parallel_run(&run.run_id, &ids, &[], false).unwrap();
        let batch = ok.parallel_batch.expect("应记录 parallel_batch");
        assert_eq!(batch["status"], "completed");
        assert_eq!(batch["successful"], ids.len() as u64);
        assert_eq!(batch["failed"], 0);
        assert_eq!(batch["total"], ids.len() as u64);
        assert_eq!(batch["simulated"], true, "确定性扇出必须显式声明 simulated");

        // 指定失败：聚合 failed、results 逐项 summary 完整
        let fail = vec![ids[0].clone()];
        let mixed = s.parallel_run(&run.run_id, &ids, &fail, false).unwrap();
        let batch = mixed.parallel_batch.unwrap();
        assert_eq!(batch["status"], "failed");
        assert_eq!(batch["successful"], (ids.len() - 1) as u64);
        assert_eq!(batch["failed"], 1);
        let results = batch["results"].as_array().unwrap();
        assert_eq!(results.len(), ids.len());
        assert_eq!(results[0]["status"], "failed");
        assert_eq!(results[0]["stepId"], ids[0]);
        assert!(results[0]["summary"].as_str().unwrap().starts_with("失败"));
    }

    #[test]
    fn test_parallel_snapshot_defaults_to_pending() {
        let mut s = PlanStore::default();
        let rev = s.create_revision("测试计划：重构并优化", None, None);
        let run = s.start_run(&rev.revision_id).unwrap();
        // start_run 后：step-1 in_progress、其余 pending → 快照应取全部 pending（排除 in_progress）
        let selection = s.parallel_targets(&run.run_id, &[], false).unwrap();
        let targets: Vec<(String, String)> = selection.waves.into_iter().flatten().collect();
        let pending_ids: Vec<&String> = targets.iter().map(|(sid, _)| sid).collect();
        assert!(pending_ids.iter().all(|sid| *sid != "step-1"));
        assert!(!targets.is_empty());
        // 指定 stepIds 时按存在的步骤取（含 in_progress 的 step-1）
        let all: Vec<String> = run
            .steps
            .iter()
            .filter_map(|st| st["stepId"].as_str().map(str::to_string))
            .collect();
        let explicit = s.parallel_targets(&run.run_id, &all, false).unwrap();
        let explicit: Vec<(String, String)> = explicit.waves.into_iter().flatten().collect();
        assert_eq!(explicit.len(), run.steps.len());
        assert!(s.parallel_targets("run-missing", &[], false).is_err());
    }

    #[test]
    fn parallel_explicit_step_rejects_unready_hard_dependency_with_actionable_error() {
        let (mut s, run) = store_with_steps(vec![
            step("s1", "准备数据", vec![]),
            step("s2", "生成页面", vec!["s1"]),
            step("s3", "渲染素材", vec![]),
            step("s4", "合成视频", vec!["s3"]),
            step("s5", "生成文档", vec![]),
            step("s6", "发布文档", vec!["s5"]),
        ]);
        s.runs[0].steps[2]["status"] = json!("failed");
        s.runs[0].steps[4]["status"] = json!("failed");
        s.runs[0].steps[4]["result"] = json!("产物缺失：output.html");

        let error = s
            .parallel_targets(
                &run.run_id,
                &["s2".to_string(), "s4".to_string(), "s6".to_string()],
                false,
            )
            .expect_err("未就绪硬依赖必须拒绝");
        assert_eq!(error["code"], "PLAN_STEP_DEPENDENCY_NOT_READY");
        assert_eq!(error["requested"], json!(["s2", "s4", "s6"]));
        let missing = error["missing"].as_array().expect("missing 必须非空");
        assert_eq!(missing.len(), 3);
        assert_eq!(missing[0]["step_id"], "s1");
        assert_eq!(missing[0]["reason"], "not_run");
        assert_eq!(missing[1]["step_id"], "s3");
        assert_eq!(missing[1]["reason"], "failed");
        assert_eq!(missing[2]["step_id"], "s5");
        assert_eq!(missing[2]["reason"], "artifact_missing");
        assert!(missing.iter().all(|item| {
            item["title"]
                .as_str()
                .is_some_and(|title| !title.is_empty())
                && item["blocked_by"]
                    .as_array()
                    .is_some_and(|ids| !ids.is_empty())
        }));
        assert!(error["blocked_by"]
            .as_array()
            .is_some_and(|items| !items.is_empty()));
        let hint = error["hint"].as_str().expect("必须有可操作 hint");
        assert!(hint.contains("先把上述步骤跑完"));
        assert!(hint.contains("include_dependencies=true"));
    }

    #[test]
    fn parallel_include_dependencies_expands_in_order_and_persists_audit() {
        let (mut s, run) = store_with_steps(vec![
            step("s1", "准备数据", vec![]),
            step("s2", "生成页面", vec!["s1"]),
            step("s3", "发布页面", vec!["s2"]),
        ]);
        let path = std::env::temp_dir().join(format!(
            "marguerite-plan-dependency-audit-{}-{}.db",
            std::process::id(),
            Uuid::new_v4()
        ));
        let audit = crate::audit_store::AuditStore::open(&path).expect("临时审计库可创建");
        let applied = s
            .parallel_run_with_audit_sink(&run.run_id, &["s3".to_string()], &[], true, |record| {
                audit.append(record).map(|_| ()).map_err(|e| e.to_string())
            })
            .expect("显式 opt-in 后应补齐硬依赖");
        let batch = applied.parallel_batch.expect("应有运行轨迹");
        assert_eq!(batch["includedDependencies"], json!(["s1", "s2"]));
        let ids: Vec<&str> = batch["results"]
            .as_array()
            .expect("应有步骤结果")
            .iter()
            .filter_map(|result| result["stepId"].as_str())
            .collect();
        assert_eq!(ids, vec!["s1", "s2", "s3"]);

        let conn = audit.conn().lock().expect("审计库锁可用");
        let (method, actor, target): (String, String, String) = conn
            .query_row("SELECT method, actor, target FROM audit_log", [], |row| {
                Ok((row.get(0)?, row.get(1)?, row.get(2)?))
            })
            .expect("隐式依赖审计必须真实落盘");
        assert_eq!(method, "event.plan.parallel.dependencies_included");
        assert_eq!(actor, run.session_id);
        let target: Value = serde_json::from_str(&target).expect("审计载荷应为 JSON");
        assert_eq!(target["requested"], json!(["s3"]));
        assert_eq!(target["included"], json!(["s1", "s2"]));
        assert_eq!(target["triggered_by"], json!(run.session_id));
        drop(conn);
        drop(audit);
        std::fs::remove_file(path).expect("临时审计库应清理");
    }

    #[test]
    fn parallel_explicit_step_without_dependencies_runs_without_audit_or_expansion() {
        let (mut s, run) = store_with_steps(vec![step("s1", "独立步骤", vec![])]);
        let applied = s
            .parallel_run_with_audit_sink(
                &run.run_id,
                &["s1".to_string()],
                &[],
                false,
                |_record| -> Result<(), String> { panic!("无隐式依赖时不应写审计") },
            )
            .expect("无依赖步骤不受影响");
        let batch = applied.parallel_batch.expect("应有运行轨迹");
        assert_eq!(batch["includedDependencies"], json!([]));
        assert_eq!(batch["successful"], 1);
        assert_eq!(batch["results"][0]["stepId"], "s1");
    }

    #[test]
    fn parallel_explicit_unknown_step_is_not_a_silent_success() {
        let (s, run) = store_with_steps(vec![step("s1", "独立步骤", vec![])]);
        let error = s
            .parallel_targets(&run.run_id, &["ghost".to_string()], false)
            .expect_err("不存在的显式步骤不得返回空批成功");
        assert_eq!(error["code"], "PLAN_STEP_NOT_FOUND");
        assert_eq!(error["requested"], json!(["ghost"]));
        assert_eq!(error["unknown"], json!(["ghost"]));
    }

    #[test]
    fn test_parallel_run_apply_true_execution_results() {
        let mut s = PlanStore::default();
        let rev = s.create_revision("测试计划：重构并优化", None, None);
        let run = s.start_run(&rev.revision_id).unwrap();
        let results: Vec<Value> = run
            .steps
            .iter()
            .enumerate()
            .map(|(i, st)| {
                let ok = i > 0;
                json!({
                    "stepId": st["stepId"].as_str().unwrap_or_default(),
                    "title": st["title"].as_str().unwrap_or_default(),
                    "status": if ok { "completed" } else { "failed" },
                    "summary": if ok { "真实执行结论" } else { "执行失败：模拟网络错误" },
                })
            })
            .collect();
        let applied = s.parallel_run_apply(&run.run_id, &results).unwrap();
        // executed=true（与离线 simulated 区分）；统计来自真实结果
        let batch = applied.parallel_batch.unwrap();
        assert_eq!(batch["executed"], true);
        assert_eq!(batch["simulated"], Value::Null);
        assert_eq!(batch["successful"], (results.len() - 1) as u64);
        assert_eq!(batch["failed"], 1);
        // 步骤终态 + result 回填
        assert_eq!(applied.steps[0]["status"], "failed");
        assert!(applied.steps[0]["result"]
            .as_str()
            .unwrap()
            .contains("模拟网络错误"));
        assert_eq!(applied.steps[1]["status"], "completed");
        // 并行批里有失败、也有真实完成的兄弟 → 运行如实收口为 partial（不再假报 completed）。
        assert_eq!(applied.status.to_string(), "partial");
        assert_eq!(applied.terminal_reason.as_deref(), Some("partial"));
        assert!(applied.current_step_id.is_none());
        assert!(applied.finished_at.is_some());
        // Gap3：清单勾选必须与步骤状态严格一致——failed 步骤不得勾选，其余勾选。
        assert!(
            !applied.checklist[0].checked,
            "failed 步骤不得显示为已勾选（修复 checklist 与 steps 自相矛盾）"
        );
        assert!(applied.checklist[1..].iter().all(|c| c.checked));
    }

    #[test]
    fn test_plans_analyze_validation() {
        let v = plans_analyze(&json!({}));
        assert!(v.get("error").is_some());
        let v2 = plans_analyze(&json!({ "prompt": "修复 bug" }));
        assert!(v2["steps"].is_array());
        assert!(!v2["steps"].as_array().unwrap().is_empty());
    }

    #[test]
    fn test_plans_run_unknown_revision() {
        let v = plans_run(&json!({ "revisionId": "rev-missing" }));
        assert!(v.get("error").is_some());
    }

    /// D-05/T08：指纹归一化——大小写/首尾与内部空白折叠后一致；固定 16 hex。
    #[test]
    fn normalize_fingerprint_is_case_and_whitespace_insensitive() {
        let a = normalize_fingerprint("  做一个  FPS  游戏 ");
        let b = normalize_fingerprint("做一个 fps 游戏");
        let c = normalize_fingerprint("做一个\nfps\t游戏");
        assert_eq!(a, b, "大小写与空白折叠后指纹必须一致");
        assert_eq!(a, c, "换行/制表符等空白同样折叠");
        assert_eq!(a.len(), 16, "指纹固定 16 hex（弱哈希去重用途）");
        assert_ne!(a, normalize_fingerprint("做一个赛车游戏"));
        assert!(a.chars().all(|ch| ch.is_ascii_hexdigit()));
    }

    /// D-05/T08：复用候选只认「有终态成功运行」的近期修订；无成功运行不算候选。
    #[test]
    fn find_latest_by_fingerprint_requires_completed_run() {
        let mut s = PlanStore::default();
        let fp = normalize_fingerprint("给我做一个日历应用");
        let older = s.create_revision("给我做一个日历应用", None, None);
        // 让 older 有一次 Completed 运行
        let run = s.start_run(&older.revision_id).expect("run");
        if let Some(r) = s.runs.iter_mut().find(|r| r.run_id == run.run_id) {
            r.status = RunStatus::Completed;
        }
        // 同需求再规划一次：新修订尚无成功运行，不应盖过 older。
        let newer = s.create_revision("给我做一个日历应用", None, None);
        assert_eq!(
            s.find_latest_by_fingerprint(&fp)
                .map(|r| r.revision_id.clone()),
            Some(older.revision_id.clone()),
            "只认有终态成功运行的近期修订"
        );
        // 给 newer 也补一次成功运行 → 取更近的修订。
        let run2 = s.start_run(&newer.revision_id).expect("run2");
        if let Some(r) = s.runs.iter_mut().find(|r| r.run_id == run2.run_id) {
            r.status = RunStatus::Completed;
        }
        assert_eq!(
            s.find_latest_by_fingerprint(&fp)
                .map(|r| r.revision_id.clone()),
            Some(newer.revision_id.clone()),
            "同需求取最近一次成功修订"
        );
        // 不同需求指纹无候选；旧修订无指纹（None）不参与。
        assert!(s.find_latest_by_fingerprint("deadbeefdeadbeef").is_none());
    }

    #[tokio::test]
    async fn verification_hold_hides_completed_from_polling_and_reuse() {
        let _singleton = crate::tests::test_serialization::lock().await;
        let root = crate::tests::test_serialization::unique_temp_path("verification-hold-poll");
        let _config = crate::tests::test_serialization::EnvVarGuard::set(
            "MARGUERITE_CONFIG_DIR",
            root.join("config"),
        );
        let _data = crate::tests::test_serialization::EnvVarGuard::set(
            "MARGUERITE_DATA_DIR",
            root.join("data"),
        );
        let prompt = format!("待验收复用隔离 {}", Uuid::new_v4());
        let session = format!("ws.verification-hold-{}", Uuid::new_v4());
        let created = plans_create(&json!({"prompt": prompt, "session": session}));
        let revision_id = created["revision"]["revisionId"]
            .as_str()
            .expect("应创建修订");
        let started = plans_run(&json!({"revisionId": revision_id, "sessionKey": session}));
        let run_id = started["run"]["runId"].as_str().expect("runId").to_string();
        let mut held_revision = 0;
        for _ in 0..16 {
            let advanced = plans_run_advance_for_verification(
                &json!({"runId": run_id, "advance": true}),
            );
            let run = &advanced["run"];
            if run["status"] == "running"
                && run["steps"].as_array().is_some_and(|steps| {
                    !steps.is_empty()
                        && steps.iter().all(|step| step["status"] == "completed")
                })
            {
                held_revision = run["stateRevision"].as_u64().unwrap_or(0);
                break;
            }
        }
        assert!(held_revision > 0, "用例必须进入内部待验收阶段");
        assert_eq!(
            plans_checklist(&json!({"runId": run_id}))["run"]["status"],
            "running"
        );
        let listed = plans_list_for_session(&json!({"sessionKey": session}));
        assert!(listed["runs"].as_array().is_some_and(|runs| {
            runs.iter().any(|run| run["runId"] == run_id && run["status"] == "running")
        }));
        let during = plans_create(&json!({"prompt": prompt, "session": session}));
        assert!(
            during.get("reuseCandidate").is_none(),
            "待验收 running 不得生成继续上次计划候选"
        );

        let final_status = finalize_run_with_verdict(&run_id, true, "completion_gate_blocked")
            .expect("门禁放行后应提交终态");
        assert_eq!(final_status, "completed");
        let final_view = plans_checklist(&json!({"runId": run_id}));
        assert_eq!(final_view["run"]["status"], "completed");
        assert!(final_view["run"]["stateRevision"].as_u64().unwrap_or(0) > held_revision);
        assert!(final_view["run"]["steps"].as_array().is_some_and(|steps| {
            steps.iter().all(|step| step["status"] == "completed")
        }));
        let after = plans_create(&json!({"prompt": prompt, "session": session}));
        assert_eq!(
            after["reuseCandidate"]["revisionId"], revision_id,
            "只有最终 completed 才允许成为复用候选"
        );
    }

    /// D-05/T08 真实入口：`plans.create` 同需求第二次提交时返回 `reuseCandidate`
    /// （前提是首次计划已有一次终态成功运行）——且不静默复用（仍返回全新修订）。
    #[test]
    fn plans_create_offers_reuse_candidate_on_second_identical_prompt() {
        let prompt = format!("T08 复用候选测试 {}", Uuid::new_v4());
        let first = plans_create(&json!({ "prompt": prompt }));
        let rev1 = first["revision"]["revisionId"]
            .as_str()
            .expect("首次应返回 revision")
            .to_string();
        assert!(
            first.get("reuseCandidate").is_none(),
            "首次规划无同需求成功修订 → 无候选"
        );

        // 让 rev1 拥有一次终态成功运行（真实 store + start_run）。
        {
            let mut s = store().lock().unwrap_or_else(|e| e.into_inner());
            let run = s.start_run(&rev1).expect("应能启动运行");
            if let Some(r) = s.runs.iter_mut().find(|r| r.run_id == run.run_id) {
                r.status = RunStatus::Completed;
            }
            s.save();
        }

        let second = plans_create(&json!({ "prompt": prompt }));
        assert_eq!(
            second["reuseCandidate"]["revisionId"], rev1,
            "第二次同需求提交应给出复用候选（且不静默复用，仍返回新 revision）"
        );
        assert_ne!(
            second["revision"]["revisionId"], rev1,
            "候选不等于自动复用：仍生成全新修订，由用户决定是否继续上次"
        );
    }

    #[test]
    fn test_plans_revise_keeps_lineage_and_single_current() {
        let mut s = PlanStore::default();
        let parent = s.create_revision("做一个 FPS 游戏", None, None);
        let parent_id = parent.revision_id.clone();
        let parent_plan_id = parent.plan_id.clone();

        // 修订成功：同 plan 谱系 + generation 递增 + current 唯一
        let child = revise_on_store(&mut s, &parent_id, "改为双人联机", None).expect("修订应成功");
        assert_eq!(child["planId"], parent_plan_id);
        assert_eq!(child["parentRevisionId"], parent_id);
        assert_eq!(child["generation"], parent.generation + 1);
        assert_eq!(child["current"], true);
        // 谱系 current 唯一性：旧修订 false、新修订 true
        assert!(
            !s.revisions
                .iter()
                .find(|r| r.revision_id == parent_id)
                .unwrap()
                .current
        );
        assert!(
            s.revisions
                .iter()
                .find(|r| r.revision_id == child["revisionId"])
                .unwrap()
                .current
        );
        // 前端 shouldAdoptPlanRevision 依赖 generation 顺序：子 > 父
        assert!(child["generation"].as_u64().unwrap() > u64::from(parent.generation));
    }

    #[test]
    fn test_plans_revise_validation_and_missing_parent() {
        // 缺失参数 → 报错（不触碰 store）
        let err = plans_revise(&json!({ "planRevisionId": "rev-x" }));
        assert!(err.get("error").is_some());
        let err2 = plans_revise(&json!({ "prompt": "改一下" }));
        assert!(err2.get("error").is_some());
        // 未知父修订 → 报 Plan revision not found（前端据此显示友好文案）
        let err3 = plans_revise(&json!({
            "planRevisionId": "rev-573410db-0000-0000-0000-000000000000",
            "prompt": "改",
        }));
        assert!(err3["error"]
            .as_str()
            .unwrap()
            .contains("Plan revision not found"));
    }

    // ── M2-C2 计划编辑（执行前增删改 + DAG 可视化数据）──

    #[test]
    fn test_decompose_solo_steps_form_linear_dag() {
        let steps = decompose("解释什么是闭包").steps;
        assert_eq!(steps.len(), 3);
        // 线性链：step-2 依赖 step-1，step-3 依赖 step-2，step-1 无依赖
        assert!(steps[0]["deps"].as_array().unwrap().is_empty());
        assert_eq!(steps[1]["deps"][0], "step-1");
        assert_eq!(steps[2]["deps"][0], "step-2");
        // deps 引用的 stepId 全部真实存在（DAG 无悬空边）
        let ids: std::collections::HashSet<&str> =
            steps.iter().filter_map(|s| s["stepId"].as_str()).collect();
        for s in steps.iter() {
            for d in s["deps"].as_array().unwrap() {
                assert!(ids.contains(d.as_str().unwrap()), "悬空依赖 {}", d);
            }
        }
    }

    #[test]
    fn test_decompose_complex_steps_deps_reference_existing_steps() {
        let steps = decompose("实现登录模块、写单元测试并部署到服务器").steps;
        assert!(steps.len() >= 2);
        let ids: std::collections::HashSet<&str> =
            steps.iter().filter_map(|s| s["stepId"].as_str()).collect();
        for s in steps.iter() {
            for d in s["deps"].as_array().unwrap() {
                assert!(ids.contains(d.as_str().unwrap()), "悬空依赖 {}", d);
            }
        }
    }

    #[test]
    fn test_step_edit_add_remove_update_end_to_end() {
        let mut s = PlanStore::default();
        let parent = s.create_revision("做一个 Markdown 转 PDF 工具", None, None);
        let parent_id = parent.revision_id.clone();
        let original_len = parent.steps.len();
        assert!(original_len >= 2);

        // 1) 执行前新增子任务（追加到最后）
        let after_add = edit_steps_on_store(
            &mut s,
            &parent_id,
            StepEditAction::Add,
            &json!({
                "stepTitle": "打包为独立可执行文件",
                "details": "生成 exe 供无环境机器使用",
                "deps": [format!("step-{}", original_len)],
            }),
        )
        .expect("add 应成功");
        let add_id = after_add["revisionId"].as_str().unwrap().to_string();
        let add_steps = after_add["steps"].as_array().unwrap();
        assert_eq!(add_steps.len(), original_len + 1);
        assert_eq!(add_steps.last().unwrap()["title"], "打包为独立可执行文件");
        // 派生修订谱系：同 plan + generation 递增 + current 唯一
        assert_eq!(after_add["planId"], parent.plan_id);
        assert_eq!(
            after_add["generation"].as_u64().unwrap(),
            parent.generation as u64 + 1
        );
        assert_eq!(after_add["parentRevisionId"], parent_id);

        // 2) 新增步骤执行前被删除
        let after_remove = edit_steps_on_store(
            &mut s,
            &add_id,
            StepEditAction::Remove,
            &json!({ "stepId": add_steps.last().unwrap()["stepId"] }),
        )
        .expect("remove 应成功");
        assert_eq!(
            after_remove["steps"].as_array().unwrap().len(),
            original_len
        );
        // stepId 引用唯一：删除的 id 不再存在
        let remove_id = after_remove["revisionId"].as_str().unwrap().to_string();

        // 3) 修改既有步骤标题/依赖
        let after_update = edit_steps_on_store(
            &mut s,
            &remove_id,
            StepEditAction::Update,
            &json!({
                "stepId": format!("step-{}", original_len),
                "title": "校验转换结果并输出报告",
                "deps": [],
            }),
        )
        .expect("update 应成功");
        let update_id = after_update["revisionId"].as_str().unwrap().to_string();
        let last = after_update["steps"].as_array().unwrap().last().unwrap();
        assert_eq!(last["title"], "校验转换结果并输出报告");
        assert!(last["deps"].as_array().unwrap().is_empty());

        // 4) 计划编辑影响后续 Orchestrator 执行：start_run 消费编辑后 steps
        let run = s.start_run(&update_id).expect("应能为编辑后修订启动运行");
        assert_eq!(run.steps.len(), original_len);
        assert!(run.steps[original_len - 1]["title"]
            .as_str()
            .unwrap()
            .contains("校验转换结果"));
        // 编辑派生链上旧修订 current 均置 false，最终修订 current=true
        assert!(
            !s.revisions
                .iter()
                .find(|r| r.revision_id == parent_id)
                .unwrap()
                .current
        );
        assert!(
            s.revisions
                .iter()
                .find(|r| r.revision_id == update_id)
                .unwrap()
                .current
        );
    }

    #[test]
    fn test_step_remove_cleans_up_dangling_dependencies() {
        let mut s = PlanStore::default();
        let parent = s.create_revision("做一个 FPS 游戏", None, None);
        let parent_id = parent.revision_id.clone();
        // 线性链（步骤 i 依赖 step-(i-1)）→ 删除中间步骤后，后置步骤依赖被清理或前移
        let mid_id = parent.steps[1]["stepId"].as_str().unwrap();
        let after = edit_steps_on_store(
            &mut s,
            &parent_id,
            StepEditAction::Remove,
            &json!({ "stepId": mid_id }),
        )
        .expect("remove 应成功");
        let steps = after["steps"].as_array().unwrap();
        assert_eq!(steps.len(), parent.steps.len() - 1);
        // 不存在任何对已删 stepId 的依赖（parse stepId 引用集合并校验）
        let removed = ["step-1", "step-2", "step-3"]; // 中间步骤触发清理后索引变化，直接校验无悬空
        for id in removed.iter() {
            for st in steps.iter() {
                for d in st["deps"].as_array().unwrap() {
                    assert!(
                        *d != json!(id),
                        "删除 {id} 后仍存在悬空依赖 in step {}",
                        st["stepId"]
                    );
                }
            }
        }
    }

    #[test]
    fn test_plans_step_edit_validation() {
        // 缺 planRevisionId → 报错
        for (name, f) in [
            ("add", plans_step_add as fn(&Value) -> Value),
            ("remove", plans_step_remove),
            ("update", plans_step_update),
        ] {
            let err = f(&json!({}));
            assert!(err.get("error").is_some(), "{name} 缺参应报错");
            let missing = f(&json!({
                "planRevisionId": "rev-573410db-0000-0000-0000-000000000000",
                "stepId": "step-1",
                "stepTitle": "x",
            }));
            assert!(
                missing["error"]
                    .as_str()
                    .unwrap()
                    .contains("Plan revision not found"),
                "{name} 未知修订应报 Plan revision not found"
            );
        }
        // remove/update 缺 stepId → 报错
        let mut s = PlanStore::default();
        let rev = s.create_revision("测试计划", None, None);
        assert!(
            edit_steps_on_store(&mut s, &rev.revision_id, StepEditAction::Remove, &json!({}))
                .is_none()
        );
        assert!(
            edit_steps_on_store(&mut s, &rev.revision_id, StepEditAction::Update, &json!({}))
                .is_none()
        );
    }

    // ── W4②（2026-10-30）：plans.json 历史运行实例必须有界 ──

    /// 造一条只填「裁剪看得见」字段的运行实例（避免每个用例重复 14 行构造）。
    fn run_of(id: &str, status: RunStatus, finished_at: Option<u64>) -> PlanRun {
        PlanRun {
            run_id: id.to_string(),
            plan_id: "plan-1".to_string(),
            revision_id: "rev-1".to_string(),
            session_id: DEFAULT_SESSION_ID.to_string(),
            legacy_session: false,
            status,
            state_revision: 1,
            current_step_id: None,
            steps: vec![],
            checklist: vec![],
            parallel_batch: None,
            replan: None,
            rollback: None,
            replan_count: 0,
            created_at: finished_at.unwrap_or(0),
            started_at: None,
            finished_at,
            terminal_reason: None,
        }
    }

    #[test]
    fn terminal_run_view_reports_snapshot_write_failure() {
        let root = std::env::temp_dir().join(format!("mgt-plan-persist-fail-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&root).expect("创建测试根目录");
        std::fs::write(root.join("plans"), "blocks plans directory").expect("创建写入阻挡文件");
        let session = format!("persist-fail-{}", Uuid::new_v4());
        let mut run = run_of("run-persist-fail", RunStatus::Completed, Some(1));
        run.session_id = session.clone();
        let mut store = PlanStore::default();
        store.runs.push(run.clone());

        assert!(
            !store.persist_session_file(&root.join("plans"), &session),
            "夹具前提：计划快照必须写入失败"
        );
        let view = run_view(&run);
        assert_eq!(view["persisted"], false, "终态不得假称已落盘: {view}");
        assert!(
            view["persistence_error"]
                .as_str()
                .is_some_and(|e| !e.is_empty()),
            "终态必须携带持久化失败原因: {view}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    fn ids(store: &PlanStore) -> Vec<String> {
        store.runs.iter().map(|r| r.run_id.clone()).collect()
    }

    #[test]
    fn terminal_run_history_is_capped_but_live_runs_are_never_pruned() {
        // 250 条终态 + 3 条没跑完的（故意给最老的 created_at）。
        let mut runs: Vec<PlanRun> = (0..250)
            .map(|i| run_of(&format!("run-{i:03}"), RunStatus::Completed, Some(i as u64)))
            .collect();
        runs.push(run_of("live-a", RunStatus::Running, None));
        runs.push(run_of("live-b", RunStatus::Paused, None));
        runs.push(run_of("live-c", RunStatus::Queued, None));
        let mut store = PlanStore {
            revisions: vec![],
            runs,
            next_generation: 0,
            runs_pruned: 0,
        };

        let removed = store.prune_runs();
        assert_eq!(
            removed,
            250 - RUN_HISTORY_KEEP,
            "终态超出窗口的部分才该被回收"
        );
        assert_eq!(
            store.retained_runs(),
            RUN_HISTORY_KEEP + 3,
            "窗口 + 全部非终态"
        );

        let left = ids(&store);
        assert!(left.contains(&"run-249".to_string()), "最新一条必须留下");
        assert!(
            left.contains(&format!("run-{:03}", 250 - RUN_HISTORY_KEEP)),
            "窗口边界那条刚好在界内，不该被裁"
        );
        assert!(!left.contains(&"run-000".to_string()), "最老的终态应被回收");
        for live in ["live-a", "live-b", "live-c"] {
            assert!(
                left.contains(&live.to_string()),
                "{live} 还没跑完就被裁 = 丢状态，那是数据损坏不是清理"
            );
        }
        assert_eq!(store.runs_pruned, removed as u64, "回收数必须累计进计数");

        // 裁剪只删不改序：`plans.list` 按 runs 的相对顺序喂前端，
        // 顺带把列表排序改掉是用户看得见的行为变化，不属于「清理」。
        // 保留的是**最新** `RUN_HISTORY_KEEP` 条终态 ⇒ 窗口起点是 `250 - RUN_HISTORY_KEEP`，
        // 与本用例前面「窗口边界那条刚好在界内」那条断言同一个口径。
        assert_eq!(
            ids(&store),
            (250 - RUN_HISTORY_KEEP..250)
                .map(|i| format!("run-{i:03}"))
                .chain(["live-a", "live-b", "live-c"].map(str::to_string))
                .collect::<Vec<String>>(),
            "留下的应该就是窗口内那批 + 全部非终态，且相对顺序与输入一致"
        );
    }

    #[test]
    fn pruning_is_a_no_op_until_the_window_is_exceeded() {
        let runs: Vec<PlanRun> = (0..RUN_HISTORY_KEEP)
            .map(|i| run_of(&format!("run-{i:03}"), RunStatus::Completed, Some(i as u64)))
            .collect();
        let mut store = PlanStore {
            revisions: vec![],
            runs,
            next_generation: 0,
            runs_pruned: 0,
        };
        assert_eq!(store.prune_runs(), 0, "刚好在窗口内不该动手");
        assert_eq!(store.retained_runs(), RUN_HISTORY_KEEP);
        assert_eq!(store.runs_pruned, 0, "没裁过就不能凭空记一笔");

        store
            .runs
            .push(run_of("over", RunStatus::Completed, Some(999)));
        assert_eq!(store.prune_runs(), 1, "超一条就裁一条");
        assert_eq!(store.retained_runs(), RUN_HISTORY_KEEP);
    }

    #[test]
    fn pruning_the_same_history_is_deterministic_regardless_of_arrival_order() {
        // 同一毫秒结束的 run：保留哪几条不能取决于它们以什么顺序进来，
        // 否则「重启后加载的顺序」会决定历史被裁掉哪些（用户视角是随机失忆）。
        let n = RUN_HISTORY_KEEP + 3;
        let make = |reverse: bool| -> PlanStore {
            let mut runs: Vec<PlanRun> = (0..n)
                .map(|i| run_of(&format!("run-{i:03}"), RunStatus::Completed, Some(100)))
                .collect();
            if reverse {
                runs.reverse();
            }
            PlanStore {
                revisions: vec![],
                runs,
                next_generation: 0,
                runs_pruned: 0,
            }
        };
        let (mut a, mut b) = (make(false), make(true));
        a.prune_runs();
        b.prune_runs();
        let mut got = ids(&a);
        let mut other = ids(&b);
        got.sort();
        other.sort();
        assert_eq!(got, other, "同一份历史两种到达顺序必须裁出同一批");
        assert_eq!(got.len(), RUN_HISTORY_KEEP);
        assert!(got.contains(&format!("run-{:03}", n - 1)));
        assert!(
            !got.contains(&"run-000".to_string()),
            "最旧的运行实例应被裁掉"
        );
    }

    #[test]
    fn pruning_leaves_a_trace_that_survives_the_roundtrip() {
        // R57：删用户历史必须留痕。留痕要能落盘、能被旧文件兼容读回。
        let runs: Vec<PlanRun> = (0..(RUN_HISTORY_KEEP + 7))
            .map(|i| run_of(&format!("run-{i:03}"), RunStatus::Completed, Some(i as u64)))
            .collect();
        let mut store = PlanStore {
            revisions: vec![],
            runs,
            next_generation: 0,
            runs_pruned: 0,
        };
        let removed = store.prune_runs();
        assert_eq!(removed, 7);

        let raw = serde_json::to_value(&store).unwrap();
        assert_eq!(raw["runs_pruned"], 7, "计数必须进文件，不然界面无从显示");
        assert_eq!(
            raw["runs"].as_array().map(|a| a.len()).unwrap_or(0),
            RUN_HISTORY_KEEP,
            "落盘的 runs 就是裁剪后的那一份"
        );

        // 老版本 plans.json 没有这个字段 ⇒ 缺省 0、不得报错（零迁移）。
        let legacy = json!({ "revisions": [], "runs": [], "next_generation": 3 });
        let back: PlanStore = serde_json::from_value(legacy).unwrap();
        assert_eq!(back.runs_pruned, 0, "旧文件缺字段应回落到 0");
        assert_eq!(back.next_generation, 3, "其余字段照旧读回");
    }

    // ── 2026-11-02 长程计划自愈：会话归属 / 失败隔离 / 续跑 / 自动重规划 ──

    /// 旧 `plans.json` 没有 `session_id`：加载时必须归入 `legacy` 并**显式标注**，
    /// 绝不能静默当成某个真实会话（R57：不知道 ≠ 不存在）。
    #[test]
    fn legacy_snapshot_without_session_is_migrated_and_marked() {
        let legacy = json!({
            "revisions": [{
                "revision_id": "rev-old",
                "plan_id": "plan-old",
                "parent_revision_id": null,
                "generation": 2,
                "title": "旧计划",
                "markdown": "1. 旧步骤",
                "steps": [{ "stepId": "step-1", "title": "旧步骤", "deps": [] }],
                "current": true,
                "created_at": 1
            }],
            "runs": [{
                "run_id": "run-old",
                "plan_id": "plan-old",
                "revision_id": "rev-old",
                "status": "running",
                "current_step_id": "step-1",
                "steps": [{ "stepId": "step-1", "title": "旧步骤", "status": "in_progress" }],
                "checklist": [],
                "parallel_batch": null,
                "replan": null,
                "created_at": 1,
                "started_at": 1,
                "finished_at": null,
                "terminal_reason": null
            }],
            "next_generation": 2,
            "runs_pruned": 0
        });
        let mut store = PlanStore::default();
        store.adopt_snapshot(legacy, true);
        let rev = store.find_revision("rev-old").expect("旧修订应被读入");
        assert_eq!(rev.session_id, LEGACY_SESSION_ID);
        assert!(rev.legacy_session, "旧修订必须标注 legacy_session");
        let run = store.runs.iter().find(|r| r.run_id == "run-old").unwrap();
        assert_eq!(run.session_id, LEGACY_SESSION_ID);
        assert!(run.legacy_session, "旧运行必须标注 legacy_session");
        assert!(store.next_generation >= 2, "generation 水位必须继承");

        // 进程重启时的 running → paused（不是 completed，也不是直接重跑）。
        store.mark_interrupted_runs();
        let run = store.runs.iter().find(|r| r.run_id == "run-old").unwrap();
        assert_eq!(run.status, RunStatus::Paused);
        assert_eq!(run.terminal_reason.as_deref(), Some("interrupted"));
    }

    /// 会话隔离：同一 store 里 A/B 两个会话的计划不能互相出现在对方的快照/列表/取消面。
    #[test]
    fn session_ownership_filters_snapshots_and_cleanup() {
        let mut s = PlanStore::default();
        let rev_a = s.create_revision_in("任务A：做网页", None, None, "sess-a");
        let rev_b = s.create_revision_in("任务B：做网页", None, None, "sess-b");
        let run_a = s.start_run_for(&rev_a.revision_id, "sess-a").unwrap();
        let run_b = s.start_run_for(&rev_b.revision_id, "sess-b").unwrap();

        let snap_a = s.snapshot_for("sess-a");
        assert_eq!(snap_a.revisions.len(), 1);
        assert_eq!(snap_a.runs.len(), 1);
        assert!(snap_a.revisions.iter().all(|r| r.session_id == "sess-a"));
        assert!(snap_a.runs.iter().all(|r| r.session_id == "sess-a"));
        let snap_b = s.snapshot_for("sess-b");
        assert!(snap_b
            .revisions
            .iter()
            .all(|r| r.revision_id != rev_a.revision_id));
        assert!(snap_b.runs.iter().all(|r| r.run_id != run_a.run_id));

        // 清理接口：用错误会话取消 → 找不到，不得跨会话误取消。
        assert!(s.cancel_run(&run_a.run_id, Some("sess-b")).is_none());
        assert!(s.cancel_run(&run_b.run_id, Some("sess-b")).is_some());

        // 复用候选按会话过滤：A 会话跑通的同需求计划不能推给 B 会话。
        let prompt = "同一个需求";
        let rev_a2 = s.create_revision_in(prompt, None, None, "sess-a");
        let _rev_b2 = s.create_revision_in(prompt, None, None, "sess-b");
        let run_a2 = s.start_run_for(&rev_a2.revision_id, "sess-a").unwrap();
        if let Some(r) = s.runs.iter_mut().find(|r| r.run_id == run_a2.run_id) {
            r.status = RunStatus::Completed;
        }
        let fp = normalize_fingerprint(prompt);
        assert_eq!(
            s.find_latest_by_fingerprint_in(&fp, Some("sess-b"))
                .map(|r| r.revision_id.clone()),
            None,
            "B 会话没有成功运行，不得复用 A 会话的候选"
        );
        assert!(s
            .find_latest_by_fingerprint_in(&fp, Some("sess-a"))
            .is_some());
    }

    /// 三步成功 → 第四步失败 → 下游阻塞、旁支完成 → 修复后从第四步续跑。
    ///
    /// 这是本轮核心验收场景：失败隔离 + partial 终态 + 检查点续跑三件事一起钉住。
    #[test]
    fn failure_isolation_then_resume_from_failed_step() {
        let (mut s, run) = store_with_steps(vec![
            step("s1", "alpha one", vec![]),
            step("s2", "bravo two", vec!["s1"]),
            step("s3", "charlie three", vec!["s2"]),
            step("s4", "delta four", vec!["s3"]),
            step("s5", "echo five", vec!["s4"]),
            step("s6", "foxtrot six", vec![]),
        ]);

        // 前三步成功（advance 使用 current_step_id 推进）。
        for _ in 0..3 {
            s.advance_run(&run.run_id, None, None, true, false).unwrap();
        }
        assert_eq!(
            s.runs[0].current_step_id.as_deref(),
            Some("s4"),
            "三步成功后应停在第四步"
        );
        let fail = s.fail_step(&run.run_id, "s4", "模拟构建失败").unwrap();
        assert_eq!(fail.run.steps[3]["status"], "failed");
        assert_eq!(fail.downstream_blocked, vec!["s5".to_string()]);
        assert_eq!(
            s.runs[0].current_step_id.as_deref(),
            Some("s6"),
            "无关旁支 s6 必须继续可运行（失败只阻塞下游）"
        );
        s.advance_run(&run.run_id, None, None, true, false).unwrap();
        let settled = &s.runs[0];
        assert_eq!(
            settled.status,
            RunStatus::Partial,
            "有完成步骤 + 失败/阻塞 → partial（不是 failed）"
        );
        assert_eq!(settled.steps[4]["status"], "blocked");
        assert_eq!(settled.steps[5]["status"], "completed");

        // 修复后从第四步续跑：检查点声明 s1-s3/s6 已完成 → 不重复执行。
        let report = s
            .resume_run_with(
                &run.run_id,
                &["s1".into(), "s2".into(), "s3".into(), "s6".into()],
            )
            .unwrap();
        assert!(report.was_interrupted);
        assert_eq!(report.reopened_step.as_deref(), Some("s4"));
        assert_eq!(report.resumed_from_step.as_deref(), Some("s4"));
        assert_eq!(report.skipped_steps, 4, "已完成步骤不应再执行");
        let resumed = &s.runs[0];
        assert_eq!(resumed.status, RunStatus::Running);
        assert_eq!(resumed.steps[0]["status"], "completed");
        assert_eq!(resumed.steps[1]["status"], "completed");
        assert_eq!(resumed.steps[2]["status"], "completed");

        // 第四步完成后自动解锁第五步，最终 completed。
        s.advance_run(&run.run_id, None, None, true, false).unwrap();
        assert_eq!(s.runs[0].current_step_id.as_deref(), Some("s5"));
        assert_eq!(s.runs[0].steps[4]["status"], "pending");
        s.advance_run(&run.run_id, None, None, true, false).unwrap();
        assert_eq!(s.runs[0].status, RunStatus::Completed);
    }

    /// 无任何完成步骤 → failed（与 partial 区分）。
    #[test]
    fn run_with_no_completed_step_is_failed_not_partial() {
        let (mut s, run) = store_with_steps(vec![
            step("s1", "alpha", vec![]),
            step("s2", "bravo", vec!["s1"]),
        ]);
        s.fail_step(&run.run_id, "s1", "第一步就失败").unwrap();
        let settled = &s.runs[0];
        assert_eq!(settled.status, RunStatus::Failed);
        assert_eq!(settled.steps[1]["status"], "blocked");
    }

    /// 自动重规划原因不得污染步骤标题；否则每轮重规划标题翻倍。
    #[test]
    fn strip_replan_annotation_keeps_only_task_title() {
        let raw = "[架构设计] 产出设计稿\n\n【自动重规划触发：artifact_missing】缺失 design-spec.md\n请重新规划";
        assert_eq!(strip_replan_annotation(raw), "[架构设计] 产出设计稿");
        assert_eq!(strip_replan_annotation("普通标题"), "普通标题");
    }

    #[tokio::test]
    async fn continuity_reopen_after_replan_keeps_open_work() {
        use crate::tests::test_serialization::{lock, unique_temp_path, EnvVarGuard};
        let _lock = lock().await;
        let root = unique_temp_path("continuity-reopen");
        let _config = EnvVarGuard::set("MARGUERITE_CONFIG_DIR", root.join("config"));
        let _data = EnvVarGuard::set("MARGUERITE_DATA_DIR", root.join("data"));
        let (mut s, run) = store_with_steps(vec![
            step("step-1", "核对原始输入", vec![]),
            step("step-2", "复测未闭环项", vec!["step-1"]),
        ]);
        s.advance_run(&run.run_id, None, None, true, false).unwrap();
        let report = s.auto_replan(&run.run_id, "artifact_missing", "缺少报告", "生成图表", None).unwrap();
        assert_ne!(report.revision_id, run.revision_id);
        assert!(s.persist_session_file(&root.join("data/plans"), &run.session_id));
        drop(s);
        let reopened = PlanStore::load_from(&root.join("data"));
        let snapshot = handoff_for(&reopened, &run.session_id).unwrap();
        assert_eq!(snapshot.plan_id, run.plan_id);
        assert_eq!(snapshot.completed, ["核对原始输入"]);
        assert_eq!(snapshot.pending, ["复测未闭环项"]);
        assert_eq!(snapshot.current_step.as_deref(), Some("复测未闭环项"));
        assert!(handoff_for(&reopened, "other-session").is_none());
    }

    /// 产物缺失触发自动重规划：记录原因码 + 旧计划 diff + 旧修订可回滚。
    #[test]
    fn artifact_missing_triggers_auto_replan_with_reason_and_diff() {
        // Solo 任务的最小三阶段计划（标题与 `decompose` 完全一致，便于验证「完成步保留」）。
        let (mut s, run) = store_with_steps(vec![
            step("step-1", "理解需求与约束", vec![]),
            step("step-2", "实施与产出", vec!["step-1"]),
            step("step-3", "验证与收尾", vec!["step-2"]),
        ]);
        s.advance_run(&run.run_id, None, None, true, false).unwrap();
        let old_revision = s.runs[0].revision_id.clone();
        let old_steps = s.runs[0].steps.clone();

        let report = s
            .auto_replan(
                &run.run_id,
                "artifact_missing",
                "第 2 步未产出 output.html",
                "解释什么是闭包",
                None,
            )
            .expect("应生成新修订");
        assert_eq!(report.reason_code, "artifact_missing");
        assert_eq!(report.previous_revision_id, old_revision);
        assert_ne!(report.revision_id, old_revision, "运行必须切到新修订");
        let run = &s.runs[0];
        assert_eq!(run.revision_id, report.revision_id);
        let replan = run.replan.as_ref().expect("必须记录 replan diff");
        assert_eq!(replan["reasonCode"], "artifact_missing");
        assert_eq!(replan["rollbackRevisionId"], old_revision);
        assert_eq!(
            replan["diff"]["oldSteps"].as_array().unwrap().len(),
            old_steps.len()
        );
        assert!(replan["diff"]["newSteps"].as_array().is_some());
        assert_eq!(run.replan_count, 1);
        assert!(
            s.find_revision(&old_revision).is_some(),
            "旧修订必须保留供回滚（不可变、不删除）"
        );
        // 已完成步骤不能被重规划弄丢：step-1 在新计划里保留 completed（按 stepId/标题结算）。
        assert!(
            run.steps
                .iter()
                .any(|st| st["stepId"] == "step-1" && st["status"] == "completed"),
            "已完成的 step-1 必须结算到新计划，避免重复执行：{:?}",
            run.steps
        );
        assert!(report.carried_over_steps >= 1);
        assert!(run.replan_count <= MAX_AUTO_REPLANS_PER_RUN);
    }

    #[test]
    fn budget_near_limit_is_75_percent_and_never_without_cap() {
        assert!(!budget_near_limit(0, 0), "没有上限就没有「接近上限」");
        assert!(!budget_near_limit(2, 4));
        assert!(budget_near_limit(3, 4), "75% 起算接近上限");
        assert!(budget_near_limit(4, 4));
        assert!(
            budget_near_limit(usize::MAX, usize::MAX),
            "饱和运算不 panic"
        );
    }

    /// 回滚：当前修订标 superseded（不删除），目标修订恢复 current；
    /// 运行切回目标步骤并保留标题相同的已完成步骤。
    #[test]
    fn rollback_marks_current_revision_superseded_without_deleting() {
        let (mut s, run) = store_with_steps(vec![
            step("step-1", "理解需求与约束", vec![]),
            step("step-2", "实施与产出", vec!["step-1"]),
            step("step-3", "验证与收尾", vec!["step-2"]),
        ]);
        s.advance_run(&run.run_id, None, None, true, false).unwrap();
        let original_revision = s.runs[0].revision_id.clone();
        let report = s
            .auto_replan(
                &run.run_id,
                "artifact_missing",
                "产物缺失",
                "解释什么是闭包",
                None,
            )
            .expect("自动重规划应成功");
        let replanned_revision = report.revision_id.clone();
        assert_ne!(replanned_revision, original_revision);

        let rollback = s
            .rollback_run(&run.run_id, None, "user_requested")
            .expect("应能回滚到上一修订");
        let run_id = s.runs[0].run_id.clone();
        assert_eq!(rollback.from_revision_id, replanned_revision);
        assert_eq!(rollback.to_revision_id, original_revision);
        assert!(rollback.carried_over_steps >= 1, "已完成步骤应保留");
        let run = &s.runs[0];
        assert_eq!(run.revision_id, original_revision);
        assert!(run.replan.is_none(), "回滚后清除被回滚的重规划记录");
        let record = run.rollback.as_ref().expect("应记录回滚事实");
        assert_eq!(record["fromRevisionId"], replanned_revision);
        assert_eq!(record["toRevisionId"], original_revision);
        assert_eq!(record["reason"], "user_requested");
        assert_eq!(run.status, RunStatus::Running);
        // 不物理删除：两条修订都还在，只是 current / superseded 翻转。
        assert_eq!(s.revisions.len(), 2);
        let old = s.find_revision(&original_revision).unwrap();
        assert!(old.current && !old.superseded);
        let new = s.find_revision(&replanned_revision).unwrap();
        assert!(!new.current);
        assert!(new.superseded);
        assert_eq!(
            new.superseded_by.as_deref(),
            Some(original_revision.as_str())
        );
        // 再次回滚没有目标（replan 已清空）→ None，不伪造第二次回滚。
        assert!(s.rollback_run(&run_id, None, "again").is_none());
        assert!(plans_rollback(&json!({})).get("error").is_some());
    }

    /// 双读窗口证据：迁移标记存在时，即使 `plans/` 目录被删，旧 `plans.json`
    /// 也不会被重新读入；删掉标记后才会回读（标记是唯一的开关）。
    #[test]
    fn migration_marker_prevents_re_reading_legacy_after_plans_dir_deleted() {
        let dir = std::env::temp_dir().join(format!("mgt-plan-mig-{}", Uuid::new_v4()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let legacy = json!({
            "revisions": [{
                "revision_id": "rev-legacy",
                "plan_id": "plan-legacy",
                "parent_revision_id": null,
                "generation": 1,
                "title": "旧计划",
                "markdown": "1. 旧步骤",
                "steps": [{ "stepId": "step-1", "title": "旧步骤", "deps": [] }],
                "current": true,
                "created_at": 1
            }],
            "runs": [{
                "run_id": "run-legacy",
                "plan_id": "plan-legacy",
                "revision_id": "rev-legacy",
                "status": "paused",
                "current_step_id": "step-1",
                "steps": [{ "stepId": "step-1", "title": "旧步骤", "status": "in_progress" }],
                "checklist": [],
                "parallel_batch": null,
                "replan": null,
                "created_at": 1,
                "started_at": 1,
                "finished_at": null,
                "terminal_reason": null
            }],
            "next_generation": 1,
            "runs_pruned": 0
        });
        std::fs::write(dir.join("plans.json"), legacy.to_string()).unwrap();

        // 第一次加载：迁移旧文件并写标记。
        let first = PlanStore::load_from(&dir);
        assert!(first.runs.iter().any(|r| r.run_id == "run-legacy"));
        assert!(
            PlanStore::legacy_marker_path(&dir).exists(),
            "迁移后必须留下 data_dir 级别的标记"
        );

        // 模拟「plans/ 被删，plans.json 仍在」：标记存在 ⇒ 不再回读旧文件。
        let _ = std::fs::remove_dir_all(dir.join("plans"));
        let second = PlanStore::load_from(&dir);
        assert!(
            second.runs.iter().all(|r| r.run_id != "run-legacy"),
            "迁移标记存在时旧 plans.json 不得被误读"
        );

        // 删掉标记（人工恢复场景）⇒ 才允许回读，证明标记是唯一开关。
        let _ = std::fs::remove_file(PlanStore::legacy_marker_path(&dir));
        let third = PlanStore::load_from(&dir);
        assert!(
            third.runs.iter().any(|r| r.run_id == "run-legacy"),
            "标记被删除后旧文件才可再次读入"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
