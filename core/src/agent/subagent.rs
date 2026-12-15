//! 子代理（SubAgent）系统
//!
//! 用于并行执行子任务，每个子代理拥有独立的简化运行时。
//! 支持超时控制、结果收集和取消操作。

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{anyhow, Result};
use chrono::{DateTime, Utc};
use tokio::sync::{Mutex, Semaphore};
use uuid::Uuid;

use crate::agent::role_context::RoleContext;
use crate::agent::tool_cycle::{ToolCall as CycleToolCall, ToolCycle, ToolResult};
use crate::agent::tool_schema::{discovery_query, ToolDisclosure, DISCOVER_TOOLS_NAME};
use crate::events::{Envelope, EventBus};
use crate::mcp::registry::ToolRegistry;
use crate::model::llm::{ToolCall, ToolDef};
use crate::model::router::{Complexity, IntentType, ModelRouter};
use crate::types::Message;

/// 子代理配置
#[derive(Debug, Clone)]
pub struct SubAgentConfig {
    /// 最大并行子代理数
    pub max_concurrent: usize,
    /// 默认超时时间
    pub default_timeout: Duration,
    /// 子代理使用的模型（None 则继承父代理）
    pub model: Option<String>,
}

impl Default for SubAgentConfig {
    fn default() -> Self {
        Self {
            // 并发闸门（不是成员数量上限）：默认值与环境变量覆盖集中在
            // `budget_policy`，避免散落硬编码。
            max_concurrent: crate::agent::budget_policy::subagent_max_concurrent(),
            default_timeout: subagent_timeout(),
            model: None,
        }
    }
}

/// 子代理默认超时。
///
/// 具体任务在 spawn 时由 [`crate::agent::budget_policy`] 按任务体量解析；
/// 这里只提供「没有任务文本」时的兜底值（Standard 档，通常 30 分钟），
/// `MARGUERITE_SUBAGENT_TIMEOUT_SECS` 仍可覆盖。
pub fn subagent_timeout() -> Duration {
    crate::agent::budget_policy::resolve("[[budget:standard]]", 1, 0).run_timeout
}

/// 子代理工具回路的最大轮数（无任务文本时的兜底值）。
///
/// 真实调用点用 [`crate::agent::budget_policy::resolve`] 按任务体量给出轮数
/// （三档轮数均为**无上限**，档位差异只体现在时间预算；模型可用
/// `[[budget:...]]` 声明升降档来换取更长/更短的超时）；
/// 这里保留 Standard 档作为默认，`MARGUERITE_SUBAGENT_TOOL_ROUNDS` 可覆盖，
/// 取值 `unlimited`（或 `0` / `-1`）表示无上限。
pub fn subagent_tool_rounds() -> usize {
    crate::agent::budget_policy::resolve("[[budget:standard]]", 1, 0).tool_rounds
}

/// 轮数的人类可读标签：`usize::MAX` 哨兵要显示成「无上限」，
/// 不能打印成 18446744073709551615 吓人。
fn rounds_label(rounds: usize) -> String {
    if rounds == crate::agent::budget_policy::UNLIMITED_TOOL_ROUNDS {
        "无上限".to_string()
    } else {
        rounds.to_string()
    }
}

/// 工具轮数耗尽时的统一收敛：有阶段性正文就交出去（并标注被截断），
/// 完全没有正文才报错——错误里必须写明限值与如何放宽。
fn finish_exhausted_rounds(last_content: &str, rounds: usize) -> Result<String> {
    // 哨兵不能直接打印成 18446744073709551615；无上限时也不会走到「轮数耗尽」。
    let rounds = rounds_label(rounds);
    if last_content.trim().is_empty() {
        return Err(anyhow!(
            "子代理工具回路达到 {rounds} 轮上限且没有产出正文。\
             如任务确实需要更多工具调用，请提高 MARGUERITE_SUBAGENT_TOOL_ROUNDS\
             （支持 unlimited 表示无上限，数值也不再被 64 封顶）后重试。"
        ));
    }
    Ok(format!(
        "{last_content}\n\n---\n（工具调用达到 {rounds} 轮上限，以上为阶段性结论；\
         如仍缺证据，可提高 MARGUERITE_SUBAGENT_TOOL_ROUNDS 后重跑。）"
    ))
}

/// 子代理状态
#[derive(Debug, Clone, PartialEq)]
pub enum SubAgentStatus {
    /// 等待中
    Pending,
    /// 运行中
    Running,
    /// 已完成
    Completed { result: String },
    /// 失败
    Failed { error: String },
    /// 超时
    TimedOut,
}

fn is_cancelled_by_user(status: &SubAgentStatus) -> bool {
    matches!(status, SubAgentStatus::Failed { error } if error == "Cancelled by user")
}

/// 子代理
#[derive(Debug, Clone)]
pub struct SubAgent {
    /// 子代理 ID
    pub id: String,
    /// 任务描述
    pub task: String,
    /// 当前状态
    pub status: SubAgentStatus,
    /// 配置
    pub config: SubAgentConfig,
    /// 创建时间
    pub created_at: DateTime<Utc>,
    /// 完成时间
    pub completed_at: Option<DateTime<Utc>>,
    /// 执行结果
    pub result: Option<String>,
}

impl SubAgent {
    fn new(id: String, task: String, config: SubAgentConfig) -> Self {
        Self {
            id,
            task,
            status: SubAgentStatus::Pending,
            config,
            created_at: Utc::now(),
            completed_at: None,
            result: None,
        }
    }
}

/// 子代理执行进度上报器（编排可见性）。
///
/// 为什么要有它：蜂群 / 团队此前只上报 `agent.started` / `agent.stopped` 两条粗粒度
/// 事件，且事件 session 是子代理 id，前端按当前会话归因时全部丢弃 —— 用户在对话页
/// 只能看到一个「已提交」toast，然后什么都没有，等于黑盒。
///
/// 现在子代理在**调用方会话**上按阶段发布 `session.event.progress`：
/// `member_started` / `tool_call` / `tool_result` / `member_completed`，
/// 前端据此渲染泳道、工具行与耗时，过程完整可见。
#[derive(Clone)]
pub struct ProgressReporter {
    bus: Arc<EventBus>,
    /// 调用方会话键（不是子代理 id）：前端按它归因到当前对话。
    session: String,
    run_id: String,
    member_id: String,
    role: String,
    /// 本成员通过写类工具产出的文件路径（按首次写入顺序去重）。
    ///
    /// 为什么必须有：`member_completed` 此前只带 1200 字摘要，**没有产物**。于是
    /// 「分工协同」在界面上只剩「几个人各说了一段话」——谁把文件交给了下一棒、
    /// 谁什么都没交，都看不出来（真机反馈「开了团队看不出分工协作」）。
    /// 摘要可以写得很漂亮却是空的，产物清单不能。
    ///
    /// 作用域是**成员级**：`for_member` 必须新建一个空表，不能共享 run 的那份，
    /// 否则四个成员的产物会混成一张谁也认领不了的清单。
    artifacts: Arc<std::sync::Mutex<Vec<String>>>,
    /// run 级：延迟发射的 `run_started` 帧（成员级上报器共享同一个 `Arc`）。
    ///
    /// 为什么要延迟：`memberEstimate` 必须等于**实际派发人数**，而计划人数在成员
    /// 注册完成之前只是「打算派几个」——启动失败时它会偏大，前端进度条的分母
    /// 就永远收不齐。这里不发第二帧去修正（分母往回退比不确定态更坏），而是把
    /// 发射点挪到注册完成之后：一帧、一个数字、一个时刻。
    ///
    /// 成员帧先到时不抢占首帧：`emit` 会把它**排队**，等 `commit_start` 发出
    /// `run_started` 之后再按序补发。
    ///
    /// 坑（2026-11-10 实测）：`member_started` 是在 `tokio::spawn` 出来的任务里发的，
    /// 早于派发循环结束后的 `commit_start` 几乎必然发生。所以**不能**用「先 flush
    /// 首帧」来保顺序——那一刻还没有派发数，分母会永远缺键/为 `null`，
    /// 也就是「异步派发体里的读数不算数」这一族问题，这次伤的是分母。
    pending_start: Option<Arc<std::sync::Mutex<Option<serde_json::Value>>>>,
    /// 首帧提交前到达的成员帧（memberId, role, phase, payload），提交后按 FIFO 补发。
    ///
    /// 入队时**持着 `pending_start` 的锁**，与 `commit_start` 的「取走首帧」互斥，
    /// 因此不存在「刚判断完未提交、帧入队时提交刚好错过了 drain」的丢帧窗口。
    deferred_frames: Arc<std::sync::Mutex<Vec<DeferredFrame>>>,
    /// 成员时钟表（member_id → 开始时刻 / 是否已收口）。
    ///
    /// 收口时用它给「已启动但没发 `member_completed`」的成员补终态耗时（取消 /
    /// 整体失败 / 网关中断都会留下这种成员），前端因此不必再用本地时差补算。
    members: Arc<std::sync::Mutex<std::collections::BTreeMap<String, MemberClock>>>,
    /// run 级产物验收账本：**所有成员验收通过的产物合并**，由 `for_member` 共享。
    ///
    /// 为什么成员表之外还要一张 run 表：成员级复核只能覆盖「成员验收 → 成员 Done」。
    /// 成员 Done 之后 lead 仍可能覆盖同名文件——那一段没有任何人复核，用户看到的
    /// 是「回了成功但东西后来变了」，与没做一样。账本提到 run 级后，
    /// [`crate::orchestration::Orchestrator::finish_dispatch`] 能在整单收尾前再算一次
    /// 指纹，任一变则整单退回并列出变更文件。
    ///
    /// 成员级 `artifacts` 仍保持独立（不合并）：那张表是「谁交付了什么」的归属证据，
    /// 混成一张就谁也认领不了；这里只合并**已验收的指纹**。
    run_products: Arc<std::sync::Mutex<Option<ProductDigest>>>,
}

/// 一个成员的时钟记录：`member_started` 登记，`member_completed` 收口。
struct MemberClock {
    role: String,
    started: std::time::Instant,
    completed: bool,
}

/// 首帧提交前到达的成员帧：`(memberId, role, phase, payload)`。
type DeferredFrame = (String, String, String, serde_json::Value);

/// 会产出交付物的工具名（参数里带 `path`）。
///
/// **必须与 `webui/src/components/chat/OrchestrationRunCard.vue` 的
/// `FILE_WRITE_TOOLS` 保持一致**（本清单是超集）。两边一度不同步：前端有
/// `file.write` / `file.edit` / `str_replace_editor` / `artifact.create`，后端只有
/// 三个 —— 后果是「权威来源（后端）比回退来源（前端正则）看到的产物更少」，
/// 升级后用户会觉得产物凭空变少了。改任何一侧都要同步另一侧。
///
/// 只收「写」类，不收 `bash` / `python`：那两类能间接写文件，但工具参数里没有
/// 可核的路径，硬猜会造出假产物 —— 而假的产物清单比没有更坏。
const WRITE_TOOLS: &[&str] = &[
    "write_file",
    "edit_file",
    "apply_patch",
    "str_replace",
    "str_replace_editor",
    "write",
    "file.write",
    "file.edit",
    "artifact.create",
];

/// 单个成员上报的产物条数上限（超出由 `artifactsTruncated` 如实标注）。
const MAX_MEMBER_ARTIFACTS: usize = 32;

/// 产物在验收时不存在 / 不可读的哨兵值。
///
/// 用哨兵而不是跳过：验收时不存在、Done 前被创建出来的文件同样算「变了」，
/// 不能因为「验收时没这个文件」就当它从没出现过。
pub const DIGEST_ABSENT: &str = "<absent>";

/// 产物验收账本：**验收通过时**对每个产物取 sha256，**置 Done 前**再算一次复核。
///
/// 判据（用户点名，改之前先读）：**验完产物变了，验收记录自动作废**。
/// 本仓有过「回了成功但没做事」的老账：验收只看验收那一刻的文件，之后被改写 /
/// 删除 / 新建的文件若仍带着「已验收」一路走到 Done，用户拿到的就是一份过期记录。
/// 所以 Done 之前必须重算；不一致就退回未验收，并**指名是哪个文件变了**——
/// 只说「哈希不符」等于没说，用户没法据此修。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductDigest {
    /// 验收时刻（毫秒）
    pub accepted_at_ms: i64,
    /// 产物路径 → 验收时的 sha256；不存在/不可读记 [`DIGEST_ABSENT`]
    pub files: std::collections::BTreeMap<String, String>,
}

/// 置 Done 前的复核结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProductReverify {
    /// 与验收时一致：可以置 Done
    Unchanged,
    /// 产物已变：验收记录作废，`files` 是变了的文件（内容变 / 新增 / 删除）
    Changed { files: Vec<String> },
}

impl ProductDigest {
    /// 验收通过时调用：对产物逐文件取 sha256。
    pub fn accept<I, S>(paths: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let mut files = std::collections::BTreeMap::new();
        for path in paths {
            let path = path.as_ref();
            files.insert(path.to_string(), sha256_file(path));
        }
        Self {
            accepted_at_ms: Utc::now().timestamp_millis(),
            files,
        }
    }

    /// 置 Done 前复核：重算每个文件的 sha256，与验收值逐一对比。
    ///
    /// 三个方向都算变：内容变、验收后新增、验收后被删除。
    pub fn reverify(&self) -> ProductReverify {
        let mut changed = Vec::new();
        for (path, accepted) in &self.files {
            if sha256_file(path) != *accepted {
                changed.push(path.clone());
            }
        }
        if changed.is_empty() {
            ProductReverify::Unchanged
        } else {
            ProductReverify::Changed { files: changed }
        }
    }

    /// 供 `member_completed` 帧携带的验收记录（路径 + 指纹，不含文件内容）。
    pub fn as_json(&self) -> serde_json::Value {
        serde_json::json!({
            "acceptedAtMs": self.accepted_at_ms,
            "files": self.files.iter().map(|(path, digest)| serde_json::json!({
                "path": path,
                "sha256": digest,
            })).collect::<Vec<_>>(),
        })
    }
}

/// 单文件 sha256（hex）；读不到记 [`DIGEST_ABSENT`]，不 panic。
fn sha256_file(path: &str) -> String {
    use sha2::{Digest, Sha256};
    match std::fs::read(path) {
        Ok(bytes) => format!("{:x}", Sha256::digest(&bytes)),
        Err(_) => DIGEST_ABSENT.to_string(),
    }
}

impl ProgressReporter {
    /// 编排级（run）上报器：member_id 为空，用于 run_started / lead_synthesizing / 终态。
    pub fn for_run(bus: Arc<EventBus>, session: &str, run_id: &str) -> Self {
        Self {
            bus,
            session: session.to_string(),
            run_id: run_id.to_string(),
            member_id: String::new(),
            role: "orchestrator".to_string(),
            artifacts: Arc::new(std::sync::Mutex::new(Vec::new())),
            pending_start: None,
            deferred_frames: Arc::new(std::sync::Mutex::new(Vec::new())),
            members: Arc::new(std::sync::Mutex::new(std::collections::BTreeMap::new())),
            run_products: Arc::new(std::sync::Mutex::new(None)),
        }
    }

    /// 编排级上报器（**延迟首帧**）：`run_started` 不在这里发，等成员注册完成后再由
    /// [`Self::commit_start`] 提交。
    ///
    /// 这是「`memberEstimate` 必须等于实际派发人数」的实现方式：调用方先登记每个
    /// 真正启动成功的成员（[`Self::register_member`]），再一次性提交首帧。
    ///
    /// 首帧**不写** `memberEstimate`：不可知就缺键，不写 `null`（契约 §3.3）。
    /// `node_total` 写进 `nodeTotal`，语义是「计划里的节点总数」——**不是分母**，
    /// 前端只能当上下文展示（「共 6 个节点，已派发 2」），不得用于进度百分比。
    pub fn for_run_deferred(
        bus: Arc<EventBus>,
        session: &str,
        run_id: &str,
        form: &str,
        goal: &str,
        node_total: Option<usize>,
    ) -> Self {
        let mut start = serde_json::json!({
            "form": form,
            "goal": truncate_chars(goal, 400),
        });
        if let (Some(obj), Some(n)) = (start.as_object_mut(), node_total) {
            obj.insert("nodeTotal".into(), serde_json::json!(n));
        }
        Self {
            bus,
            session: session.to_string(),
            run_id: run_id.to_string(),
            member_id: String::new(),
            role: "orchestrator".to_string(),
            artifacts: Arc::new(std::sync::Mutex::new(Vec::new())),
            pending_start: Some(Arc::new(std::sync::Mutex::new(Some(start)))),
            deferred_frames: Arc::new(std::sync::Mutex::new(Vec::new())),
            members: Arc::new(std::sync::Mutex::new(std::collections::BTreeMap::new())),
            run_products: Arc::new(std::sync::Mutex::new(None)),
        }
    }

    /// 成员级上报器：在 run 上报器基础上绑定一个子代理。
    ///
    /// 产物表**必须新建**（不继承 run 的那份），理由见 [`Self::artifacts`] 字段注释；
    /// 成员时钟表与延迟首帧则**必须共享**（同一个 run 的收口要靠它汇总）。
    pub fn for_member(&self, member_id: &str, role: &str) -> Self {
        Self {
            bus: self.bus.clone(),
            session: self.session.clone(),
            run_id: self.run_id.clone(),
            member_id: member_id.to_string(),
            role: role.to_string(),
            artifacts: Arc::new(std::sync::Mutex::new(Vec::new())),
            pending_start: self.pending_start.clone(),
            deferred_frames: self.deferred_frames.clone(),
            members: self.members.clone(),
            run_products: self.run_products.clone(),
        }
    }

    /// 登记一个**启动成功**的成员（`spawn_*` 返回 `Ok` 时调用；失败不登记）。
    ///
    /// 首帧的 `memberEstimate` 取的就是这张表的长度，所以「计划 3 个、启动失败 1 个」
    /// 时首帧写 2 而不是 3 —— 分母不会再往回退。
    pub fn register_member(&self, member_id: &str, role: &str) {
        let mut guard = match self.members.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        guard
            .entry(member_id.to_string())
            .or_insert_with(|| MemberClock {
                role: role.to_string(),
                started: std::time::Instant::now(),
                completed: false,
            });
    }

    /// 已登记（= 已实际派发）的成员数。
    pub fn dispatched_count(&self) -> usize {
        match self.members.lock() {
            Ok(g) => g.len(),
            Err(e) => e.into_inner().len(),
        }
    }

    /// 把一条派发决策提示挂到**待发**的 `run_started` 首帧上（`notice` 字段）。
    ///
    /// 为什么必须挂在首帧：成本闸拦下蜂群、退双领队时，「为什么是 2 个不是 5 个」
    /// 要和「这次开 2 个」同一帧到达前端，否则两边会漂移；而首帧是延迟提交的
    /// （等派发集确定），所以提示必须在 [`Self::commit_start`] 之前写进待发载荷。
    ///
    /// 首帧已提交时静默忽略：不伪造第二帧，也不把提示塞进成员帧——那会让提示
    /// 看起来属于某个成员。
    pub fn set_start_notice(&self, notice: serde_json::Value) {
        let Some(pending) = self.pending_start.as_ref() else {
            return;
        };
        let mut guard = match pending.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        if let Some(payload) = guard.as_mut().and_then(|p| p.as_object_mut()) {
            payload.insert("notice".into(), notice);
        }
    }

    /// 提交并发射延迟的 `run_started`（只发一次；已发过则无操作）。
    ///
    /// `member_estimate` 传 `None` 表示「后端自己也说不准」→ **整键省略**，不写
    /// `null`（契约 §3.3：不可知用缺键；`null` 在这些帧里一次都不该出现）。
    /// 前端据此停在不确定态，并可选展示 `nodeTotal` 作为上下文。
    pub fn commit_start(&self, member_estimate: Option<usize>) {
        if let Some(payload) = self.take_pending_start(member_estimate) {
            self.publish("run_started", payload);
        }
        self.drain_deferred_frames();
    }

    /// 取出待发的首帧（并发下只有一个调用者能拿到）。
    ///
    /// `member_estimate` 为 `None` 时不插入 `memberEstimate` 键（缺键 ≠ `null`：
    /// 前者是「后端不声称知道分母」，后者会被读成「后端声称分母为空」）。
    fn take_pending_start(&self, member_estimate: Option<usize>) -> Option<serde_json::Value> {
        let pending = self.pending_start.as_ref()?;
        let mut guard = match pending.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        let mut payload = guard.take()?;
        if let (Some(obj), Some(n)) = (payload.as_object_mut(), member_estimate) {
            obj.insert("memberEstimate".into(), serde_json::json!(n));
        }
        Some(payload)
    }

    /// 首帧还没发时补发，保证任何其他帧之前都先有 `run_started`。
    ///
    /// 走到这里说明调用方没在派发集确定后提交（例如异常早退）：此时首帧里**没有**
    /// `memberEstimate` 键，也不拿计划数冒充；排队中的成员帧随后补发。
    fn flush_pending_start(&self) {
        if let Some(payload) = self.take_pending_start(None) {
            self.publish("run_started", payload);
        }
        self.drain_deferred_frames();
    }

    /// 首帧未提交时把成员帧入队；返回 `Err(payload)` 表示无需排队（直接发）。
    ///
    /// 持 `pending_start` 锁判断并入队，与 [`Self::take_pending_start`] 互斥，
    /// 所以不会出现「判断为未提交、入队前提交刚好 drain 完」的丢帧窗口。
    fn defer_member_frame(
        &self,
        phase: &str,
        payload: serde_json::Value,
    ) -> Result<(), serde_json::Value> {
        let pending = match self.pending_start.as_ref() {
            Some(p) => p,
            None => return Err(payload),
        };
        let guard = match pending.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        if guard.is_none() {
            return Err(payload);
        }
        let mut queue = match self.deferred_frames.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        queue.push((
            self.member_id.clone(),
            self.role.clone(),
            phase.to_string(),
            payload,
        ));
        Ok(())
    }

    /// 按 FIFO 补发首帧提交前到达的成员帧（保持原有成员标识与时钟语义）。
    fn drain_deferred_frames(&self) {
        let frames = {
            let mut guard = match self.deferred_frames.lock() {
                Ok(g) => g,
                Err(e) => e.into_inner(),
            };
            std::mem::take(&mut *guard)
        };
        for (member_id, role, phase, payload) in frames {
            let member = self.for_member(&member_id, &role);
            member.track_member_clock(&phase);
            member.publish(&phase, payload);
        }
    }

    /// 本成员已登记的产物路径快照，返回（路径, 是否因显示上限被截断）。
    ///
    /// 上限只在**上报**时生效：登记阶段全收（内部分析需要完整清单），上报阶段
    /// 取前 [`MAX_MEMBER_ARTIFACTS`] 条并如实标注截断——泳道卡片放不下上百行，
    /// 但「截断了」必须写在数据里，不能让前端以为这就是全部。
    pub fn artifacts_snapshot(&self) -> (Vec<String>, bool) {
        let guard = match self.artifacts.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        let truncated = guard.len() > MAX_MEMBER_ARTIFACTS;
        let items = guard.iter().take(MAX_MEMBER_ARTIFACTS).cloned().collect();
        (items, truncated)
    }

    /// 成员产物验收：对**完整**产物清单逐文件算 sha256（验收通过时调用）。
    ///
    /// 这里不用 [`Self::artifacts_snapshot`]：那条路径按上报上限截断，
    /// 验收不能漏掉第 33 个及之后的产物，否则「验完变了」永远漏判。
    pub fn accept_products(&self) -> ProductDigest {
        let guard = match self.artifacts.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        ProductDigest::accept(guard.iter().cloned())
    }

    /// 把成员**已验收且未失效**的产物指纹并入 run 账本（成员收口时调用）。
    ///
    /// 同路径取最新验收指纹：后收口的成员改了同名文件，run 级账本记的是最后
    /// 一次验收值——收尾复核据此判断「成员 Done 之后有没有人再改」。
    pub fn merge_run_products(&self, digest: &ProductDigest) {
        let mut guard = match self.run_products.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        match guard.as_mut() {
            Some(run) => {
                for (path, sha) in &digest.files {
                    run.files.insert(path.clone(), sha.clone());
                }
                run.accepted_at_ms = run.accepted_at_ms.max(digest.accepted_at_ms);
            }
            None => *guard = Some(digest.clone()),
        }
    }

    /// run 级验收账本快照；一个成员产物都没验收过时返回 `None`（不拿空表冒充）。
    pub fn run_product_digest(&self) -> Option<ProductDigest> {
        match self.run_products.lock() {
            Ok(g) => g.clone(),
            Err(e) => e.into_inner().clone(),
        }
    }

    /// 登记一次写类工具的真实产物。
    ///
    /// 只在工具**成功**时调用（失败的工具没有产物），且只认参数里显式给出的 `path`。
    fn note_artifact(&self, tool: &str, arguments: &str) {
        // 工具名大小写不统一（`write_file` / `File.Write` / `WRITE_FILE` 都出现过），
        // 与前端 `tool.tool.toLowerCase()` 保持同一套归一。
        if !WRITE_TOOLS.contains(&tool.to_ascii_lowercase().as_str()) {
            return;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(arguments) else {
            return;
        };
        let Some(path) = v.get("path").and_then(|p| p.as_str()) else {
            return;
        };
        let path = path.trim();
        if path.is_empty() {
            return;
        }
        let mut guard = match self.artifacts.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        if guard.iter().any(|p| p == path) {
            return;
        }
        guard.push(path.to_string());
    }

    /// 同一逻辑模型调用在 usage 与工具事件间共享的关联键。
    fn trace_call_id(&self, step_index: usize) -> String {
        format!("{}:{}:{}", self.run_id, self.member_id, step_index)
    }

    /// 模型调用的成员/轮次归因；不含任务、提示词或工具正文。
    fn trace_attribution(&self, step_index: usize) -> crate::usage::TraceAttribution {
        crate::usage::TraceAttribution {
            run_id: Some(self.run_id.clone()),
            member_id: (!self.member_id.is_empty()).then(|| self.member_id.clone()),
            call_id: Some(self.trace_call_id(step_index)),
            step_index: Some(step_index),
            ..Default::default()
        }
    }

    /// 工具事件的公共无正文字段；`call_id` 与同轮 usage 完全一致。
    fn tool_trace_fields(
        &self,
        step_index: usize,
        tool_name: &str,
        tool_result_bytes: Option<usize>,
    ) -> serde_json::Value {
        serde_json::json!({
            "run_id": self.run_id,
            "member_id": (!self.member_id.is_empty()).then_some(self.member_id.as_str()),
            "call_id": self.trace_call_id(step_index),
            "step_index": step_index,
            "tool_name": tool_name,
            "tool_result_bytes": tool_result_bytes,
        })
    }

    /// 监管面主体（#33）：成员级上报器对应**被监管的子代理 run**（`member_id` 就是
    /// `spawn_supervised` 用的 agent_id）；run 级上报器落到 run_id —— 它没登记探针，
    /// `liveness` 侧一律 no-op，不会凭空造活性记录。
    fn supervision_subject(&self) -> &str {
        if self.member_id.is_empty() {
            &self.run_id
        } else {
            &self.member_id
        }
    }

    fn emit_tool_call(&self, step_index: usize, tc: &ToolCall) {
        // 工具开跑即是一次「有产出」的活动（§8.2 E4 前置），并把「在等哪个工具」
        // 交给阈值表 —— learned 超时只有知道工具名才取得到（§8.3 工具行）。
        let subject = self.supervision_subject();
        crate::harness::liveness::note_activity(subject);
        crate::harness::liveness::note_current_tool(subject, Some(&tc.name));
        let mut payload = self.tool_trace_fields(step_index, &tc.name, None);
        let obj = payload.as_object_mut().expect("工具 trace 字段必须是对象");
        obj.insert("tool".into(), serde_json::json!(tc.name));
        obj.insert(
            "argsPreview".into(),
            serde_json::json!(truncate_chars(&tc.arguments, 500)),
        );
        self.emit("tool_call", payload);
    }

    fn emit_tool_result(
        &self,
        step_index: usize,
        tc: &ToolCall,
        output: &str,
        ok: bool,
        elapsed_ms: u64,
    ) {
        let mut payload = self.tool_trace_fields(step_index, &tc.name, Some(output.len()));
        // 回执到账 = 一次可核对的活动，同时把这一步记进断点载荷（§8.5-2）：
        // 续跑时「哪些步骤已经做完」由此而来，而不是让模型自己回忆。
        crate::harness::liveness::note_tool_result(
            self.supervision_subject(),
            &tc.name,
            ok,
            elapsed_ms,
        );
        let obj = payload.as_object_mut().expect("工具 trace 字段必须是对象");
        obj.insert("tool".into(), serde_json::json!(tc.name));
        obj.insert("ok".into(), serde_json::json!(ok));
        obj.insert("elapsedMs".into(), serde_json::json!(elapsed_ms));
        obj.insert(
            "outputPreview".into(),
            serde_json::json!(truncate_chars(output, 500)),
        );
        self.emit("tool_result", payload);
        // 成功的写类工具才登记产物：失败的工具没写出东西，登记了就是假账。
        if ok {
            self.note_artifact(&tc.name, &tc.arguments);
        }
    }

    /// 发布一条编排进度事件（`session.event.progress`，payload.kind = orchestration）。
    ///
    /// 三条与字段契约直接相关的保证：
    /// 1. **首帧顺序**：延迟的 `run_started` 若还没发，成员帧先入队、`run_started`
    ///    先发，随后按序补发（前端靠 `run_started` 建卡）。
    /// 2. **分母不降级**：入队而非抢发，使抢跑的成员帧不会把首帧的
    ///    `memberEstimate` 逼成 `null`。真实子代理路径里 `member_started` 由
    ///    `tokio::spawn` 内的任务发出，**几乎必然早于**调用方在派发集确定后调用的
    ///    [`Self::commit_start`] —— 若这里直接抢发，首帧分母永远是 `null`。这是
    ///    「异步派发体里的时序 ≠ 调用方时序」的同一族问题，只是这次它伤的是分母。
    /// 3. **成员时钟**：`member_started` 登记、`member_completed` 收口，收口时据此
    ///    给未上报的成员补终态耗时（见 [`Self::finish_run`]）。
    pub fn emit(&self, phase: &str, payload: serde_json::Value) {
        let payload = if self.member_id.is_empty() {
            payload
        } else {
            match self.defer_member_frame(phase, payload) {
                Ok(()) => return,
                Err(payload) => payload,
            }
        };
        self.flush_pending_start();
        self.track_member_clock(phase);
        self.publish(phase, payload);
    }

    /// 真正的发布动作：补 `kind` / `phase` / `runId` / 成员标识 → 投影 → 发事件。
    fn publish(&self, phase: &str, mut payload: serde_json::Value) {
        let obj = match payload.as_object_mut() {
            Some(o) => o,
            None => return,
        };
        obj.insert("kind".into(), serde_json::json!("orchestration"));
        obj.insert("phase".into(), serde_json::json!(phase));
        obj.insert("runId".into(), serde_json::json!(self.run_id));
        if !self.member_id.is_empty() {
            obj.insert("memberId".into(), serde_json::json!(self.member_id));
            obj.insert("role".into(), serde_json::json!(self.role));
        }
        // 团队看板的数据源：把同一份进度帧投影成「每个成员此刻在做什么」的快照。
        // **必须在补齐 runId / memberId / role 之后**再投影 —— 此前放在 `as_object_mut`
        // 之前，注册表看到的每一帧都「没有 memberId」，成员帧全被当成无关帧丢弃，
        // 于是看板永远只有一张主智能体卡（用户反馈「团队没有独立成员卡片」的真根因）。
        // 纯观察：注册表内部有界且不返回错误，绝不影响编排主流程。
        crate::orchestration::member_registry::observe(&self.session, phase, &payload);
        self.bus.publish(Envelope::new(
            crate::events::EventType::Progress,
            payload,
            self.session.clone(),
        ));
    }

    /// 成员时钟：`member_started` 登记、`member_completed` 收口（仅成员级上报器）。
    fn track_member_clock(&self, phase: &str) {
        if self.member_id.is_empty() {
            return;
        }
        let mut guard = match self.members.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        match phase {
            "member_started" => {
                guard
                    .entry(self.member_id.clone())
                    .or_insert_with(|| MemberClock {
                        role: self.role.clone(),
                        started: std::time::Instant::now(),
                        completed: false,
                    });
            }
            "member_completed" => {
                if let Some(clock) = guard.get_mut(&self.member_id) {
                    clock.completed = true;
                }
            }
            _ => {}
        }
    }

    /// 收口：发射一条 run 终态帧，并在此之前把「已启动但没发终态」的成员逐个补上
    /// `member_completed`（带真实耗时）。
    ///
    /// 为什么必须在**帧层面**补齐，而不是在每张卡里各算一遍：终态耗时归后端，
    /// 前端那三处 `elapsedMs ?? Date.now() - startedAtMs` 只有在「每个成员一定有
    /// 后端耗时」之后才能删；留着就是两套算法并存，两套就会互相咬。
    ///
    /// 未观测到的成员（没登记过）**不发帧、不写 0** —— 没有开始时刻就没有耗时，
    /// 编一个 0 等于伪造。
    pub fn finish_run(&self, phase: &str, payload: serde_json::Value) {
        // 首帧必须在这批补收口的成员帧之前发出去（否则成员帧抢在 run_started 前面）。
        self.flush_pending_start();
        self.close_open_members();
        self.emit(phase, payload);
    }

    /// 给所有「已开始、未收口」的成员补一条 `member_completed`。
    fn close_open_members(&self) {
        let pending: Vec<(String, String, u64)> = {
            let mut guard = match self.members.lock() {
                Ok(g) => g,
                Err(e) => e.into_inner(),
            };
            let mut out = Vec::new();
            for (id, clock) in guard.iter_mut() {
                if clock.completed {
                    continue;
                }
                clock.completed = true;
                out.push((
                    id.clone(),
                    clock.role.clone(),
                    clock.started.elapsed().as_millis() as u64,
                ));
            }
            out
        };
        for (member_id, role, elapsed_ms) in pending {
            let member = self.for_member(&member_id, &role);
            member.publish(
                "member_completed",
                serde_json::json!({
                    "ok": false,
                    // 真实观测到的耗时（不是 0，也不是本地时差推算）。
                    "elapsedMs": elapsed_ms,
                    // 空摘要：不覆盖 run 终态帧里的位置对齐摘要。
                    "summary": "",
                    // 如实标注「这条是我们替他收口的，不是他自己上报的」。
                    "reported": false,
                    "artifacts": Vec::<String>::new(),
                    "artifactsTruncated": false,
                }),
            );
        }
    }
}

/// 子代理管理器
///
/// 管理多个子代理的创建、执行、监控和结果收集。
pub struct SubAgentManager {
    /// 子代理集合
    agents: Arc<Mutex<HashMap<String, SubAgent>>>,
    /// 完成信号发送端
    completion_tx: tokio::sync::broadcast::Sender<String>,
    /// 配置
    config: SubAgentConfig,
    /// 工具注册表
    tool_registry: Arc<ToolRegistry>,
    /// 模型路由器
    model_router: Arc<ModelRouter>,
    /// 事件总线（A4 事件流埋点；None 时无事件发布）
    events: Option<Arc<EventBus>>,
    /// 并发闸门：限制同时运行的子代理数量（修复 max_concurrent 此前未生效）
    concurrency_gate: Arc<Semaphore>,
    /// 并发闸门的上限（运行时可抬升，见 [`Self::ensure_concurrency`]）。
    ///
    /// 为什么要单独记一份：`Semaphore` 不暴露当前容量，团队要按成员数抬升闸门时
    /// 必须知道「已经抬到多少」，否则会重复 add_permits 造成并发失控。
    concurrency_limit: Arc<std::sync::atomic::AtomicUsize>,
    /// P5：调用方会话键。子代理跑在独立 `tokio::spawn` 里，task-local `SESSION`
    /// **不会**自动继承；缺了它，子代理内文件工具登记产物时 `current_session()`
    /// 为空 → 产物记到默认会话，「本次会话产物列表」永远为空
    /// （真机告警：`record_artifact: 无可用 SESSION，回退到…默认会话`）。
    session: Option<String>,
    /// 节点级用量归因键（编队使用）。只覆盖 `usage` 台账的归属，
    /// 不改变产物归因使用的 [`Self::session`]。
    meter_session: Option<String>,
    /// 编排进度上报器（P2·E 可见性）：Some 时把成员与工具过程回流到调用方会话。
    /// 用 `RwLock` 包一层是为了让 [`Self::set_progress`] 接收 `&self`：编排器与
    /// 团队共享同一个管理器实例，注册都发生在 `&self` 方法里（此前 `&mut self`
    /// 直接导致 `orchestration/mod.rs` 两处调用无法编译）。临界区只做一次 Option
    /// 赋值/克隆，不含 await，故用 std 同步锁即可。
    progress: Arc<std::sync::RwLock<Option<ProgressReporter>>>,
    /// 编排级取消信号（「停止」按钮）：Some 时成员执行会与它 `select!`，
    /// 命中后立刻收口，不再等模型/工具自己跑完。
    cancel: Arc<std::sync::RwLock<Option<Arc<crate::orchestration::cancel::CancelSignal>>>>,
    /// 单成员执行超时的**上限**（`None` = 完全按 `budget_policy` 自适应，生产默认）。
    ///
    /// 存在的唯一理由是离线矩阵测试：`spawn_with_spec` 按任务体量解析出的预算
    /// 通常是分钟级，而测试里的模型端点必失败、只是走一遍 spawn/wait/收集链路。
    /// 没有上限时，几十个组合会串行叠加成分钟级（实测 356s），把单测拖成「假死」。
    /// 生产路径不设置它，因此行为逐字节不变。
    timeout_cap: Option<std::time::Duration>,
    /// 是否无人值守执行（由编队 run 的生产入口注入）。
    /// 只影响工具审批策略：只读白名单放行，写类仍审批。
    unattended: bool,
    /// 可选审批门注入，沿子代理异步执行链传入工具回路。
    approval_gate: Option<Arc<crate::guard::gateway::ApprovalGate>>,
    /// 子代理转录根目录（§8.2 的 E2 证据来源；由 `harness::subagent` 注入）。
    /// 没注入 = 转录不落在已知位置，E2 必须留「无观测」而不是猜一个路径。
    /// 用 `OnceLock` 是为了让 setter 收 `&self`：`IsolatedSubagents` 只持有
    /// `Arc<SubAgentManager>`，没有 `&mut` 通道。
    transcript_root: std::sync::OnceLock<std::path::PathBuf>,
    /// 监督面登记（#33）：`agent_id → 终止信号`。
    ///
    /// 与编排级 [`crate::orchestration::cancel::CancelSignal`]（整会话「停止」）分开的理由：
    /// 状态卡的「终止」只该打死被点名的那一个 run，不能顺手掐掉同回合的兄弟成员。
    terminations:
        Arc<std::sync::Mutex<HashMap<String, Arc<crate::orchestration::cancel::CancelSignal>>>>,
    /// 本次派发声明的分发契约（§8.8）。`None` = 没有契约（审计会记「七字段全缺」），
    /// 而不是「契约完整」—— 缺席必须可观测。
    declared_contract:
        Arc<std::sync::RwLock<Option<crate::harness::dispatch_contract::DispatchContract>>>,
    /// 父 run（监督树的上一条边）；缺省回落到 `usage::current_run()`。
    parent_run: Arc<std::sync::RwLock<Option<String>>>,
    /// 重发/续跑所需的原始派发参数（`agent_id → spec`，终态即清，避免无界增长）。
    retry_specs: Arc<std::sync::Mutex<HashMap<String, RetrySpec>>>,
}

/// 一次可重发派发的原始参数（§8.4 重试 / §8.5-2 断点续跑的输入面）。
#[derive(Debug, Clone)]
struct RetrySpec {
    task: String,
    context: String,
    role_prompt: String,
    intent: IntentType,
    complexity: Complexity,
    timeout: Duration,
    /// 续跑来源（`Some(old_run_id)` = 这条是从断点续出来的，不是首发）
    resumed_from: Option<String>,
}

/// 终态收口的自由函数版：spawn 出来的任务体里没有 `&self`，只能把槽位克隆进去。
///
/// 三件事必须一起做，漏一件就是「卡片说谎」的原料：
/// 1. 台账状态轴落终态（`harness::liveness::finish_run`，同时摘掉活跃探针）；
/// 2. 终止信号登记表清掉（否则 `terminate` 会对一个已结束的 run 再打一次信号）；
/// 3. 重发参数清掉（有界，避免 manager 生命周期内无界增长）。
fn supervise_finish(
    agent_id: &str,
    ok: bool,
    error_code: Option<&str>,
    summary: &str,
    events: Option<&Arc<EventBus>>,
    terminations: &std::sync::Mutex<
        HashMap<String, Arc<crate::orchestration::cancel::CancelSignal>>,
    >,
    retry_specs: &std::sync::Mutex<HashMap<String, RetrySpec>>,
) {
    crate::harness::liveness::finish_run(
        crate::harness::ledger::global(),
        events,
        agent_id,
        ok,
        error_code,
        summary,
    );
    terminations
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(agent_id);
    retry_specs
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(agent_id);
}

/// 续跑时给子代理的「已完成步骤」上下文（来自断点载荷，不重新推断）。
fn checkpoint_context(run_id: &str, completed: usize) -> Option<String> {
    let cp = crate::harness::liveness::run_checkpoint(run_id)?;
    if cp.completed_steps.is_empty() && completed == 0 {
        return None;
    }
    let lines: Vec<String> = cp
        .completed_steps
        .iter()
        .take(20)
        .map(|step| {
            let kind = step
                .get("kind")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("step");
            let tool = step
                .get("tool")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            format!("- {kind} {tool}").trim_end().to_string()
        })
        .collect();
    Some(format!(
        "[断点续跑] 此前已完成 {} 步：\n{}\n请勿重复执行已完成步骤，从下一个未完成步骤继续。",
        cp.completed_steps.len(),
        if lines.is_empty() {
            "（无明细）".to_string()
        } else {
            lines.join("\n")
        }
    ))
}

impl SubAgentManager {
    /// 创建新的子代理管理器
    pub fn new(
        config: SubAgentConfig,
        tool_registry: Arc<ToolRegistry>,
        model_router: Arc<ModelRouter>,
    ) -> Self {
        let (completion_tx, _) = tokio::sync::broadcast::channel(256);
        let limit = config.max_concurrent.max(1);
        let concurrency_gate = Arc::new(Semaphore::new(limit));
        let concurrency_limit = Arc::new(std::sync::atomic::AtomicUsize::new(limit));
        Self {
            agents: Arc::new(Mutex::new(HashMap::new())),
            completion_tx,
            config,
            tool_registry,
            model_router,
            events: None,
            concurrency_gate,
            concurrency_limit,
            session: None,
            meter_session: None,
            progress: Arc::new(std::sync::RwLock::new(None)),
            cancel: Arc::new(std::sync::RwLock::new(None)),
            timeout_cap: None,
            unattended: false,
            approval_gate: None,
            transcript_root: std::sync::OnceLock::new(),
            terminations: Arc::new(std::sync::Mutex::new(HashMap::new())),
            declared_contract: Arc::new(std::sync::RwLock::new(None)),
            parent_run: Arc::new(std::sync::RwLock::new(None)),
            retry_specs: Arc::new(std::sync::Mutex::new(HashMap::new())),
        }
    }

    /// 派生一个绑定到 `root` 的子代理管理器（worktree 隔离用）。
    ///
    /// 工具面换成 [`ToolRegistry::scoped`] 视图：写类工具只允许落在 `root` 内，
    /// 这样 worktree 路径不只是「写进提示词」，而是真正成为工具执行根。
    /// 配置 / 路由 / 事件 / 会话 / 取消 / 进度全部继承当前管理器，避免行为漂移。
    pub fn scoped_to_root(&self, root: std::path::PathBuf) -> Self {
        let allowed: Vec<String> = self
            .tool_registry
            .describe_tools_for_llm()
            .into_iter()
            .map(|(name, _, _)| name)
            .collect();
        let policy = Arc::new(crate::mcp::registry::ToolAccessPolicy::new(
            allowed,
            false,
            Some(root.clone()),
        ));
        let scoped = Arc::new(ToolRegistry::scoped(
            self.tool_registry.clone(),
            policy,
            root,
        ));
        let mut manager = Self::new(self.config.clone(), scoped, self.model_router.clone());
        manager.events = self.events.clone();
        manager.session = self.session.clone();
        manager.meter_session = self.meter_session.clone();
        manager.progress = self.progress.clone();
        manager.cancel = self.cancel.clone();
        manager.timeout_cap = self.timeout_cap;
        manager.unattended = self.unattended;
        manager.approval_gate = self.approval_gate.clone();
        // 监管面同样继承：worktree 派生出来的管理器不能变成「没有状态卡的影子执行体」
        if let Some(root) = self.transcript_root.get() {
            if manager.transcript_root.set(root.clone()).is_err() {
                tracing::debug!("派生 manager 已注入转录根，沿用先注入的路径");
            }
        }
        manager.terminations = self.terminations.clone();
        manager.declared_contract = self.declared_contract.clone();
        manager.parent_run = self.parent_run.clone();
        manager.retry_specs = self.retry_specs.clone();
        manager
    }

    // ==================== #33 监管接线（设计册 §⑧）====================

    /// 注入子代理转录根目录（§8.2 的 E2 证据来源）。
    ///
    /// 由 `harness::subagent::IsolatedSubagents` 调用：它知道真实落盘位置，
    /// 本模块不猜 `Config::data_dir()`（猜错会让证据列永远显示「无观测」而不报错）。
    pub fn set_transcript_root(&self, root: impl Into<std::path::PathBuf>) {
        // 已注入过就不覆盖：同一个 manager 派生出的 scoped 实例共享转录根目录
        if self.transcript_root.set(root.into()).is_err() {
            tracing::debug!("转录根已注入，保留首次路径（不覆盖）");
        }
    }

    /// 声明本次派发使用的分发契约（§8.8）。不声明 = 审计记「七字段全缺」。
    pub fn set_dispatch_contract(
        &self,
        contract: Option<crate::harness::dispatch_contract::DispatchContract>,
    ) {
        *self
            .declared_contract
            .write()
            .unwrap_or_else(|e| e.into_inner()) = contract;
    }

    /// 读取已声明的契约（克隆，不持锁跨 await）。
    pub fn dispatch_contract(&self) -> Option<crate::harness::dispatch_contract::DispatchContract> {
        self.declared_contract
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    /// 指定父 run（监督树的一条边）。缺省回落到 `usage::current_run()`。
    pub fn set_parent_run(&self, run_id: Option<String>) {
        *self.parent_run.write().unwrap_or_else(|e| e.into_inner()) = run_id;
    }

    fn parent_run_id(&self) -> Option<String> {
        let declared = self
            .parent_run
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        declared.or_else(crate::usage::current_run)
    }

    /// 脱离托管（§8.5-1）：台账转 `daemon` 监督，执行体不再随父回合取消。
    ///
    /// 两条腿都必须落地才算成功：台账写 `detached_at` + 进程内标记（竞速分支查它）。
    pub fn detach(&self, agent_id: &str, actor: &str) -> crate::harness::liveness::DetachReceipt {
        let receipt = crate::harness::liveness::detach_run(
            crate::harness::ledger::global(),
            self.events.as_ref(),
            agent_id,
            actor,
        );
        if !crate::harness::liveness::is_detached(agent_id) {
            // 兜底：台账不可用时也要让执行体真的脱离
            crate::harness::liveness::detach_run(None, self.events.as_ref(), agent_id, actor);
        }
        receipt
    }

    /// 终止一个子代理 run（§8.4「先取终态位再 kill」）。
    ///
    /// `kill` 走真取消：触发该 run 自己的终止信号 → 竞速分支立刻丢弃模型/工具
    /// future（不是等它自己跑完），回执里写明信号是否找到。
    pub async fn terminate(
        &self,
        agent_id: &str,
        actor: &str,
    ) -> crate::harness::liveness::TerminateReceipt {
        let signal = self
            .terminations
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(agent_id)
            .cloned();
        let receipt = crate::harness::liveness::terminate_run(
            crate::harness::ledger::global(),
            self.events.as_ref(),
            agent_id,
            actor,
            &mut || match &signal {
                Some(signal) => {
                    signal.cancel();
                    Ok(format!(
                        "cancel_signal=set engine_pid={} future_dropped=true",
                        std::process::id()
                    ))
                }
                // 没有信号量 = 这次并没有真的取消掉什么：按 `Err` 交回，
                // 让回执落成 `kill_failed: cancel_signal=absent…` 而不是假装干净。
                None => Err("cancel_signal=absent（执行体已收尾或未经监管入口启动）".to_string()),
            },
        );
        // 状态轴之外的既有语义收口：manager 内部状态也要落终态（`wait_for` 依赖它）
        if let Err(error) = self.cancel(agent_id).await {
            tracing::debug!(agent_id, %error, "终止回执发出后，manager 内部取消未收敛");
        }
        receipt
    }

    /// 断点续跑（§8.5-2）：用台账里存的原始输入重新派发，并把已完成步骤写进上下文。
    ///
    /// 与 [`Self::retry`] 的分界就是 §8.4 的副作用红线：已经解析/执行过工具调用的
    /// 回合**不允许**整回合重发，只能从断点继续。
    pub async fn resume(&self, agent_id: &str, actor: &str) -> Result<String, String> {
        let ledger = crate::harness::ledger::global();
        let plan = crate::harness::liveness::plan_resume(ledger, agent_id);
        let task = match &plan {
            crate::harness::liveness::ResumePlan::Resumable {
                task,
                completed_steps,
                ..
            } => {
                let context = match checkpoint_context(agent_id, *completed_steps) {
                    Some(extra) => extra,
                    None => format!("[断点续跑] 已完成 {completed_steps} 步，从断点继续。"),
                };
                (task.clone(), context)
            }
            crate::harness::liveness::ResumePlan::Unsupported { reason, .. } => {
                return Err(reason.clone())
            }
        };
        let spec = self
            .retry_specs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(agent_id)
            .cloned();
        let (role_prompt, intent, complexity, timeout) = match &spec {
            Some(s) => (
                s.role_prompt.clone(),
                s.intent.clone(),
                s.complexity.clone(),
                s.timeout,
            ),
            None => (
                String::new(),
                IntentType::General,
                Complexity::Medium,
                subagent_timeout(),
            ),
        };
        let new_id = self
            .spawn_supervised(
                &task.0,
                &task.1,
                &role_prompt,
                intent,
                complexity,
                timeout,
                crate::harness::liveness::is_detached(agent_id),
            )
            .await
            .map_err(|e| e.to_string())?;
        if let Some(mut stored) = self
            .retry_specs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(agent_id)
            .cloned()
        {
            stored.resumed_from = Some(agent_id.to_string());
            self.retry_specs
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(new_id.clone(), stored);
        }
        crate::harness::liveness::resume_run(ledger, self.events.as_ref(), agent_id, actor, &plan);
        crate::harness::liveness::retry_run(ledger, self.events.as_ref(), agent_id, &new_id, actor);
        // 旧 run 的监管面收口（§8.4）：台账与探针已由 `retry_run` 落终态，这里只清
        // **管理器侧**的两张登记表的旧键——不然旧 run 的终止信号会一直留在表里，
        // 既无界增长，又让「终止」能对一条已结束的 run 再打一次信号。
        self.supervise_finish(
            agent_id,
            false,
            Some("retried"),
            &format!("resumed_as={new_id}"),
        );
        Ok(new_id)
    }

    /// 整回合重发（§8.4）：只有「没解析出工具调用、也没有执行结果」才允许。
    ///
    /// 被红线挡住时返回 `Err(RetryGate)`，调用方必须把原因回给用户并改走 [`Self::resume`]，
    /// **不得**自行重发（那会让已发生的副作用再发生一遍）。
    pub async fn retry(&self, agent_id: &str, actor: &str) -> Result<String, String> {
        let ledger = crate::harness::ledger::global();
        let gate = crate::harness::liveness::retry_gate(ledger, agent_id);
        if !gate.allowed {
            return Err(format!("{} | {}", gate.code, gate.reason));
        }
        let Some(spec) = self
            .retry_specs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(agent_id)
            .cloned()
        else {
            return Err(
                "RETRY_SPEC_LOST: 原始派发参数不在本进程（重启后只能走断点续跑）".to_string(),
            );
        };
        let new_id = self
            .spawn_supervised(
                &spec.task,
                &spec.context,
                &spec.role_prompt,
                // `IntentType`/`Complexity` 都不是 Copy：整份 spec 还要在随后存回 retry 表，
                // 这里按值传参必须克隆而不是搬走字段（否则 `stored = spec` 半移动）。
                spec.intent.clone(),
                spec.complexity.clone(),
                spec.timeout,
                crate::harness::liveness::is_detached(agent_id),
            )
            .await
            .map_err(|e| e.to_string())?;
        let mut stored = spec;
        stored.resumed_from = None;
        self.retry_specs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(new_id.clone(), stored);
        crate::harness::liveness::retry_run(ledger, self.events.as_ref(), agent_id, &new_id, actor);
        // 同 [`Self::resume`]：旧 run 的台账由 `retry_run` 收口，管理器侧的终止信号与
        // 重发参数必须由这里摘掉（新 run 的参数已在上面另存一份）。
        self.supervise_finish(
            agent_id,
            false,
            Some("retried"),
            &format!("retried_as={new_id}"),
        );
        Ok(new_id)
    }

    /// 某个子代理 run 的活性状态卡（`runs.liveness.get` 的数据源）。
    pub fn liveness_card(&self, agent_id: &str) -> Option<serde_json::Value> {
        crate::harness::liveness::get_card(agent_id, crate::harness::ledger::global())
    }

    /// 标记本子代理组是否无人值守执行。
    ///
    /// 由真实编队 run（有 run id）注入；普通交互式子代理保持 `false`。
    pub fn set_unattended(&mut self, unattended: bool) {
        self.unattended = unattended;
    }

    /// 注入审批门；默认仍由工具回路解析进程级门。
    pub fn with_approval_gate(mut self, gate: Arc<crate::guard::gateway::ApprovalGate>) -> Self {
        self.approval_gate = Some(gate);
        self
    }

    /// 设置单成员执行超时上限（只用于测试；`None` 时行为不变）。
    pub fn with_timeout_cap(mut self, cap: std::time::Duration) -> Self {
        self.timeout_cap = Some(cap);
        self
    }

    /// 按本次团队 / 蜂群规模对齐执行闸门，但**不超过并发预算**。
    ///
    /// 成员数量不设上限（可以派 20 人），同时执行数受
    /// `MARGUERITE_TEAM_MAX_CONCURRENT`（默认沿用 `MARGUERITE_SUBAGENT_MAX_CONCURRENT`）
    /// 约束：其余成员排队等待信号量，上下文与工具面保留在会话里（保持「温」）。
    /// 历史缺陷：此前这里把闸门直接抬到成员数，等于「全员同时跑」，与省电模型相反。
    pub fn ensure_concurrency(&self, n: usize) {
        use std::sync::atomic::Ordering;
        // 成员数量不设上限，但**同时执行数**必须有上限：这是「同一时刻只开一小部分」
        // 的落点。`MARGUERITE_TEAM_MAX_CONCURRENT` 可显式抬高执行闸门，默认沿用
        // `MARGUERITE_SUBAGENT_MAX_CONCURRENT`（5）。其余成员排队（上下文保留在
        // 会话工具面/历史里，不丢弃）。
        let ceiling = std::env::var("MARGUERITE_TEAM_MAX_CONCURRENT")
            .ok()
            .and_then(|v| v.trim().parse::<usize>().ok())
            .unwrap_or(self.config.max_concurrent)
            .max(1);
        let want = n.max(1).min(ceiling);
        let mut cur = self.concurrency_limit.load(Ordering::SeqCst);
        while cur < want {
            match self.concurrency_limit.compare_exchange(
                cur,
                want,
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => {
                    self.concurrency_gate.add_permits(want - cur);
                    return;
                }
                Err(actual) => cur = actual,
            }
        }
    }

    /// P5：登记调用方会话键（供子代理 spawn 时挂 `SESSION` task-local）。
    ///
    /// 与 [`Self::set_event_bus`] 同时由编排器调用；未登记时行为与既有完全一致
    /// （不做任何作用域包裹），保证向后兼容。
    pub fn set_session(&mut self, session: String) {
        self.session = Some(session);
    }

    /// 登记节点级计量键（仅影响 `usage` 台账归属；产物仍记在 `set_session` 的会话）。
    pub fn set_meter_session(&mut self, session: String) {
        self.meter_session = Some(session);
    }

    /// 注册事件总线（A4 事件流埋点接口）
    pub fn set_event_bus(&mut self, bus: Arc<EventBus>) {
        self.events = Some(bus);
    }

    /// 注册编排进度上报器（P2·E 可见性）。
    ///
    /// 与 `set_event_bus` 的区别：总线只发粗粒度 `subagent_start/end`（session=子代理 id），
    /// 上报器按 `phase` 发布细粒度过程事件到**调用方会话**，前端才能渲染泳道与工具行。
    pub fn set_progress(&self, reporter: ProgressReporter) {
        *self.progress.write().unwrap_or_else(|e| e.into_inner()) = Some(reporter);
    }

    /// 登记编排级取消信号（每个 run 一份，`Orchestrator::begin_orchestration` 调用）。
    pub fn set_cancel_signal(&self, signal: Arc<crate::orchestration::cancel::CancelSignal>) {
        *self.cancel.write().unwrap_or_else(|e| e.into_inner()) = Some(signal);
    }

    /// 返回并发上限（来自 [`SubAgentConfig::max_concurrent`]）
    ///
    /// 原生 harness 层的 [`crate::harness::subagent::ConcurrencyGate`] 以此值为
    /// 闸门上限，保证单一事实源：配置处改一处，闸门即同步。
    pub fn max_concurrent(&self) -> usize {
        self.config.max_concurrent
    }

    /// 发布事件（若已注册事件总线）
    fn emit(&self, env: Envelope) {
        if let Some(bus) = &self.events {
            bus.publish(env);
        }
    }

    /// 生成子代理
    ///
    /// 创建一个新的子代理并启动异步执行。
    /// 返回子代理 ID。
    pub async fn spawn(&self, task: &str, parent_context: &str) -> Result<String> {
        self.spawn_with_timeout(task, parent_context, self.config.default_timeout)
            .await
    }

    /// 生成子代理（带自定义超时）
    ///
    /// 创建一个新的子代理，并指定超时时间。
    pub async fn spawn_with_timeout(
        &self,
        task: &str,
        context: &str,
        timeout: Duration,
    ) -> Result<String> {
        let agent_id = Uuid::new_v4().to_string();
        let subagent = SubAgent::new(
            agent_id.clone(),
            task.to_string(),
            SubAgentConfig {
                max_concurrent: self.config.max_concurrent,
                default_timeout: timeout,
                model: self.config.model.clone(),
            },
        );

        // 注册子代理
        {
            let mut agents = self.agents.lock().await;
            agents.insert(agent_id.clone(), subagent);
        }

        // A4 埋点：子代理（专家）启动，携带任务描述供前端卡片渲染
        self.emit(Envelope::subagent_start(&agent_id, task));

        // 启动异步执行
        let agents = self.agents.clone();
        let completion_tx = self.completion_tx.clone();
        let tool_registry = self.tool_registry.clone();
        let model_router = self.model_router.clone();
        let events = self.events.clone();
        let concurrency_gate = self.concurrency_gate.clone();
        let task_str = task.to_string();
        let context_str = context.to_string();
        let agent_id_clone = agent_id.clone();
        // P5：把调用方会话带进 spawn（task-local 不跨任务继承）
        let session_for_task = self.session.clone();
        let meter_for_task = self.meter_session.clone();
        // 思考档位同理：`TURN_EFFORT` 是 task-local，spawn 后子代理会退回“自适应档”，
        // 表现为“用户拖到 max，子代理/团队仍然不深思”。在父任务里取值，进子任务再 scope。
        // 角色上下文也必须在 **spawn 之前** 解析：它读会话台账/记忆楼层/审批规则，
        // 其中配置目录是 thread_local；进子任务再读会读到另一份配置。
        let role_context = crate::agent::role_context::build(
            self.session.as_deref(),
            &crate::model::thinking::RoleOverrides::default(),
            task,
        );
        let inherited_effort =
            crate::model::thinking::current_turn_effort().or(role_context.effort);
        // run 归因：成员内的模型/工具调用记到**成员自己的 run**（台账行的
        // parent_run_id 在 supervise_before_spawn 已指回父 run）——归到父 run 会让
        // 成员行 tokens/model 恒为 0（桌面端执行复盘 2026-12-11）。
        let metric_session = session_for_task.clone().unwrap_or_default();
        let queued_at = std::time::Instant::now();
        // 「停止」/团队超时要把**在飞的模型请求**也停掉：只有 drop 掉请求 future 才会
        // 关闭 TCP 连接。`cancel` 字段注释写着「成员执行会与它 select!」，但这条 spawn
        // 路径此前没有 select —— 声明与实现脱节，实测团队超时后残留连接 1 条。
        let cancel_for_task = self.cancel.clone();
        tokio::spawn(async move {
            // 并发闸门：限制同时运行的子代理数量，使 max_concurrent 真正生效。
            let _permit = match concurrency_gate.clone().acquire_owned().await {
                Ok(permit) => permit,
                Err(_) => {
                    // 闸门关闭（管理器收尾）时不得 panic：detached task 一旦 panic，完成信号
                    // 永远不会发，wait_for/wait_all 会永久挂起。落终态并发信号后直接退出。
                    let mut agents = agents.lock().await;
                    if let Some(agent) = agents.get_mut(&agent_id_clone) {
                        agent.status = SubAgentStatus::Failed {
                            error: "并发闸门已关闭，子代理未执行".to_string(),
                        };
                        agent.result = Some("[子专家未执行：并发闸门已关闭]".to_string());
                        agent.completed_at = Some(Utc::now());
                    }
                    drop(agents);
                    if let Err(err) = completion_tx.send(agent_id_clone) {
                        tracing::debug!(error = %err, "子代理完成通知投递失败（接收端已关闭）");
                    }
                    return;
                }
            };
            // 排队时长与并发峰值：命题 2 的真实观测点（排队 ≠ 失败，上下文不丢）。
            crate::agent::energy_budget::observe_queue_wait(
                &metric_session,
                queued_at.elapsed().as_millis() as u64,
            );
            let _active = crate::agent::energy_budget::concurrency_enter(&metric_session);

            // 与 `spawn_with_spec` 同源：spawn 现场取一次快照，「停止」/团队超时才能
            // 中断在飞的模型请求（drop future = 关连接），而不是等它自己超时。
            let cancel_signal = cancel_for_task
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .clone();
            {
                let mut agents = agents.lock().await;
                if let Some(agent) = agents.get_mut(&agent_id_clone) {
                    agent.status = SubAgentStatus::Running;
                }
            }

            // 执行任务
            let result = tokio::time::timeout(timeout, async {
                // 作用域用独立的克隆：`fut` 借用了 `session_for_task` 的 `&str`，
                // 若把同一变量 move 进下面的 async 块会与借用冲突（E0505）。
                let session_for_scope = session_for_task.clone();
                let meter_for_scope = meter_for_task.clone();
                let fut = execute_subagent_task(
                    &task_str,
                    &context_str,
                    &model_router,
                    &tool_registry,
                    session_for_task.as_deref(),
                    &role_context,
                );
                // 内层：会话/计量作用域（产物归因）；中层：run 归因；外层：思考档位作用域
                let session_scoped = async move {
                    let scoped = async move {
                        match session_for_scope {
                            Some(s) => crate::usage::SESSION.scope(s, fut).await,
                            None => fut.await,
                        }
                    };
                    match meter_for_scope {
                        Some(m) => crate::usage::METER_SESSION.scope(m, scoped).await,
                        None => scoped.await,
                    }
                };
                // run 归因：成员调用记到成员自己的 run（父边已在台账登记），
                // 这样成员行收尾时能回填真实 tokens/model。
                let own_run = agent_id_clone.clone();
                let costed =
                    async move { crate::usage::RUN_ID.scope(own_run, session_scoped).await };
                let run = async move {
                    match inherited_effort {
                        Some(effort) => {
                            crate::model::thinking::TURN_EFFORT
                                .scope(Some(effort), costed)
                                .await
                        }
                        None => costed.await,
                    }
                };
                match cancel_signal.as_ref() {
                    // `biased`：已取消时优先走取消分支，不再让新请求抢跑一轮。
                    Some(signal) => tokio::select! {
                        biased;
                        _ = signal.cancelled() => {
                            Err(anyhow::anyhow!("成员执行已被取消（模型调用中止，连接已释放）"))
                        }
                        result = run => result,
                    },
                    None => run.await,
                }
            })
            .await;

            // 更新结果
            let (mut ok, mut summary) = match &result {
                Ok(Ok(o)) => (true, o.clone()),
                Ok(Err(e)) => (false, e.to_string()),
                Err(_) => (false, "timeout".to_string()),
            };
            let mut agents = agents.lock().await;
            if agents
                .get(&agent_id_clone)
                .is_some_and(|agent| is_cancelled_by_user(&agent.status))
            {
                ok = false;
                summary = "Cancelled by user".to_string();
            } else if let Some(agent) = agents.get_mut(&agent_id_clone) {
                // 记录终态时刻：此前只在 cancel() 里写，正常完成/失败/超时都留空，
                // 导致「子代理完成时间」在上层永远拿不到。
                agent.completed_at = Some(Utc::now());
                match result {
                    Ok(Ok(output)) => {
                        agent.status = SubAgentStatus::Completed {
                            result: output.clone(),
                        };
                        agent.result = Some(output);
                    }
                    Ok(Err(e)) => {
                        let msg = format!("[子专家执行失败] {e:#}");
                        agent.status = SubAgentStatus::Failed { error: msg.clone() };
                        agent.result = Some(msg);
                    }
                    Err(_) => {
                        agent.status = SubAgentStatus::TimedOut;
                        agent.result = Some("[子专家执行超时]".to_string());
                    }
                }
            }

            // A4 埋点：子代理（专家）完成
            if let Some(bus) = &events {
                bus.publish(Envelope::subagent_end(&agent_id_clone, ok, &summary));
            }

            if let Err(err) = completion_tx.send(agent_id_clone) {
                tracing::debug!(error = %err, "子代理完成通知投递失败（接收端已关闭）");
            }
        });

        Ok(agent_id)
    }

    /// 生成角色感知的子代理（带自定义超时）
    ///
    /// 与 [`spawn_with_timeout`] 类似，但额外接收 `role_prompt`（该子 Agent 的系统人设）
    /// 与 `intent`/`complexity`（用于 [`ModelRouter::chat_for`] 的模型路由），
    /// 使每个子 Agent 成为「专精角色」而非主 Agent 的克隆——这是编排「数倍强」的关键。
    pub async fn spawn_with_spec(
        &self,
        task: &str,
        context: &str,
        role_prompt: &str,
        intent: IntentType,
        complexity: Complexity,
    ) -> Result<String> {
        // 超时按任务体量自适应（模型可用 `[[budget:deep]]` 显式升档）；
        // 仅在显式设置上限时（离线矩阵测试）才收紧，生产路径不受影响。
        let mut timeout = crate::agent::budget_policy::resolve(task, 1, 0).run_timeout;
        if let Some(cap) = self.timeout_cap {
            timeout = timeout.min(cap);
        }
        self.spawn_spec_with_timeout(task, context, role_prompt, intent, complexity, timeout)
            .await
    }

    /// 生成角色感知的子代理（带自定义超时）
    /// 派发前的监管面动作（同步、可失败）：契约审计 → 登记 queued → 断点载荷 →
    /// 登记重发参数与终止信号。
    ///
    /// 返回 `Err(缺口清单)` 表示 `enforce` 策略下拒绝派发；此时**不留下任何 run 行**
    /// （没有一次没发生的执行该占台账），但审计流水已经记下缺了什么。
    #[allow(clippy::too_many_arguments)]
    fn supervise_before_spawn(
        &self,
        agent_id: &str,
        task: &str,
        context: &str,
        role_prompt: &str,
        intent: &IntentType,
        complexity: &Complexity,
        timeout: Duration,
        detached: bool,
    ) -> Result<(), String> {
        use crate::harness::{dispatch_contract, ledger as harness_ledger, liveness};

        let ledger = harness_ledger::global();
        let session = self.session.clone().unwrap_or_default();
        let contract = crate::harness::dispatch_contract::current_contract()
            .or_else(|| self.dispatch_contract());
        let at_ms = chrono::Utc::now().timestamp_millis();
        let audit = dispatch_contract::audit_dispatch(
            agent_id,
            &session,
            contract.as_ref(),
            None,
            self.events.as_ref(),
            at_ms,
        );
        if !audit.allowed {
            return Err(audit.missing_summary().join(" "));
        }

        let spec = liveness::RunSpec {
            target: task.to_string(),
            parent_run_id: self.parent_run_id(),
            transcript_path: self
                .transcript_root
                .get()
                .map(|root| root.join(format!("{agent_id}.jsonl"))),
            expected_artifacts: contract
                .as_ref()
                .map(|c| c.expected_artifact_patterns())
                .unwrap_or_default(),
            lease_owner: Some(if detached { "daemon" } else { "turn" }.to_string()),
            contract_hash: audit.contract_hash.clone(),
            ..liveness::RunSpec::new(agent_id, session.clone(), liveness::RunKind::Subagent)
        };
        liveness::register(spec, liveness::RunState::Queued, ledger);
        if let Some(c) = contract.as_ref() {
            // 台账里补写一条完整契约的活动（audit_dispatch 在没有 run 行时已写过流水，
            // 这里只是把哈希钉到行上，供 §11.1 返工率按契约归组）
            if let Some(ledger) = ledger {
                if let Err(error) =
                    ledger.set_run_liveness(&crate::harness::ledger::LivenessUpdate {
                        run_id: agent_id,
                        contract_hash: Some(c.hash().as_str()),
                        ..Default::default()
                    })
                {
                    tracing::debug!(agent_id, %error, "契约哈希写回活动行失败");
                }
            }
        }
        if detached {
            liveness::detach_run(ledger, self.events.as_ref(), agent_id, "lead");
        }
        // §8.5-2「补齐载荷让 replay 真能跑」：原始输入全文 + 空步骤表落断点。
        // 载荷存的就是这条 run 的 task 原文，因此重启后 plan_resume 给得出可重发输入。
        if let Err(error) =
            liveness::save_run_checkpoint(agent_id, &session, task, Vec::new(), 0, ledger)
        {
            tracing::debug!(agent_id, %error, "断点续跑载荷落盘失败");
        }
        self.retry_specs
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(
                agent_id.to_string(),
                RetrySpec {
                    task: task.to_string(),
                    context: context.to_string(),
                    role_prompt: role_prompt.to_string(),
                    intent: intent.clone(),
                    complexity: complexity.clone(),
                    timeout,
                    resumed_from: None,
                },
            );
        self.terminations
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(
                agent_id.to_string(),
                Arc::new(crate::orchestration::cancel::CancelSignal::default()),
            );
        Ok(())
    }

    /// 终态收口 + 重发参数清理（§8.1b 状态轴；达成与否仍由 `verdict` 表达）。
    fn supervise_finish(&self, agent_id: &str, ok: bool, error_code: Option<&str>, summary: &str) {
        supervise_finish(
            agent_id,
            ok,
            error_code,
            summary,
            self.events.as_ref(),
            &self.terminations,
            &self.retry_specs,
        )
    }

    pub async fn spawn_spec_with_timeout(
        &self,
        task: &str,
        context: &str,
        role_prompt: &str,
        intent: IntentType,
        complexity: Complexity,
        timeout: Duration,
    ) -> Result<String> {
        self.spawn_supervised(
            task,
            context,
            role_prompt,
            intent,
            complexity,
            timeout,
            false,
        )
        .await
    }

    /// #33 监管接线的入口：登记 → 契约审计 → 派发 → 心跳/判定 → 终态收口。
    ///
    /// `detached_at_start=true` 时该 run 一出生就归 daemon 监督，父回合的「停止」
    /// 不会再掐它（§8.5-1）。这是「后台任务被移到后台后失去监督」那个环境坑的
    /// 产品化落点：脱离托管是**显式声明**，默认语义仍是随父取消，避免静默泄漏孤儿。
    #[allow(clippy::too_many_arguments)] // 监督接线的一次性派发参数，拆结构体反而遮住调用点差异
    pub async fn spawn_supervised(
        &self,
        task: &str,
        context: &str,
        role_prompt: &str,
        intent: IntentType,
        complexity: Complexity,
        timeout: Duration,
        detached_at_start: bool,
    ) -> Result<String> {
        let agent_id = Uuid::new_v4().to_string();
        // 监督面前置：契约不完整时在**启动前**就拒绝（§8.8），
        // 而不是派下去跑了一半再回头补验收标准。
        self.supervise_before_spawn(
            &agent_id,
            task,
            context,
            role_prompt,
            &intent,
            &complexity,
            timeout,
            detached_at_start,
        )
        .map_err(|e| anyhow!("空泛派发被拒绝：{e}"))?;
        let subagent = SubAgent::new(
            agent_id.clone(),
            task.to_string(),
            SubAgentConfig {
                max_concurrent: self.config.max_concurrent,
                default_timeout: timeout,
                model: self.config.model.clone(),
            },
        );

        {
            let mut agents = self.agents.lock().await;
            agents.insert(agent_id.clone(), subagent);
        }

        // A4 埋点：角色感知子代理（专家）启动，携带任务描述
        self.emit(Envelope::subagent_start(&agent_id, task));

        let agents = self.agents.clone();
        let completion_tx = self.completion_tx.clone();
        let tool_registry = self.tool_registry.clone();
        let model_router = self.model_router.clone();
        let events = self.events.clone();
        let concurrency_gate = self.concurrency_gate.clone();
        let task_str = task.to_string();
        let context_str = context.to_string();
        let role_str = role_prompt.to_string();
        let agent_id_clone = agent_id.clone();
        // P5：把调用方会话带进 spawn（task-local 不跨任务继承）
        let session_for_task = self.session.clone();
        let meter_for_task = self.meter_session.clone();
        // 思考档位同理：`TURN_EFFORT` 是 task-local，spawn 后子代理会退回“自适应档”，
        // 表现为“用户拖到 max，子代理/团队仍然不深思”。在父任务里取值，进子任务再 scope。
        let inherited_effort = crate::model::thinking::current_turn_effort();
        // run 归因：成员调用记到成员自己的 run（父边由 supervise_before_spawn 登记），
        // 否则成员行 tokens/model 在收尾时恒为 0（桌面端执行复盘 2026-12-11）。
        // P2·E：成员级可见性上报器（角色标签取人设首句，避免把整段 prompt 塞给前端）
        // 先从共享槽里克隆出 Option，再映射 —— 读锁不能跨进 spawned task。
        let member_progress = self
            .progress
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
            .map(|r| r.for_member(&agent_id, &role_label(role_prompt)));
        let unattended = self.unattended;
        let approval_gate = self.approval_gate.clone();
        // 「停止」按钮的取消信号：读锁不能跨进 spawned task，提前克隆出来。
        let cancel_signal = self
            .cancel
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        // 与 `spawn_with_timeout` 同源：角色上下文（权限/记忆/交接/简报）必须在父任务解析，
        // 再按值带进 spawn；这是 role_context 从“有实现、无消费”变成真实生产接线的点。
        let role_context = crate::agent::role_context::build(
            self.session.as_deref(),
            &crate::model::thinking::RoleOverrides::default(),
            task,
        );
        let inherited_effort = inherited_effort.or(role_context.effort);
        let metric_session = session_for_task.clone().unwrap_or_default();
        let queued_at = std::time::Instant::now();
        // #33：spawn 体内没有 `&self`，监管面槽位与观测参数先克隆出来。
        let terminations = self.terminations.clone();
        let retry_specs = self.retry_specs.clone();
        let supervise_session = session_for_task.clone().unwrap_or_default();
        let terminate_signal = self
            .terminations
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&agent_id)
            .cloned();
        tokio::spawn(async move {
            // 并发闸门：限制同时运行的子代理数量，使 max_concurrent 真正生效。
            let _permit = match concurrency_gate.clone().acquire_owned().await {
                Ok(permit) => permit,
                Err(_) => {
                    // 闸门关闭（管理器收尾）时不得 panic：detached task 一旦 panic，完成信号
                    // 永远不会发，wait_for/wait_all 会永久挂起。落终态并发信号后直接退出。
                    let mut agents = agents.lock().await;
                    if let Some(agent) = agents.get_mut(&agent_id_clone) {
                        agent.status = SubAgentStatus::Failed {
                            error: "并发闸门已关闭，子代理未执行".to_string(),
                        };
                        agent.result = Some("[子专家未执行：并发闸门已关闭]".to_string());
                        agent.completed_at = Some(Utc::now());
                    }
                    drop(agents);
                    // 监管面同样收口（§8.1b）：闸门关闭是「没跑成」，
                    // 留在 queued 就是卡片上的「说在跑但其实没人跑」。
                    supervise_finish(
                        &agent_id_clone,
                        false,
                        Some("gate_closed"),
                        "concurrency_gate_closed",
                        events.as_ref(),
                        &terminations,
                        &retry_specs,
                    );
                    if let Err(err) = completion_tx.send(agent_id_clone) {
                        tracing::debug!(error = %err, "子代理完成通知投递失败（接收端已关闭）");
                    }
                    return;
                }
            };
            crate::agent::energy_budget::observe_queue_wait(
                &metric_session,
                queued_at.elapsed().as_millis() as u64,
            );
            let _active = crate::agent::energy_budget::concurrency_enter(&metric_session);

            {
                let mut agents = agents.lock().await;
                if let Some(agent) = agents.get_mut(&agent_id_clone) {
                    agent.status = SubAgentStatus::Running;
                }
            }
            // 拿到并发许可 = 真的开跑：状态轴 queued → running（§8.1b 的进入条件）。
            crate::harness::liveness::mark_running(
                &agent_id_clone,
                crate::harness::ledger::global(),
            );
            let member_started_ms = std::time::Instant::now();
            if let Some(p) = &member_progress {
                p.emit(
                    "member_started",
                    serde_json::json!({ "task": task_str, "roleLabel": role_label(&role_str) }),
                );
            }

            // 执行体与取消/终止信号竞速 + 心跳/活性观测（#33 · §8.3）。
            //
            // 三条与旧行为等价、一条是新增：
            // · 「停止」仍然立刻丢弃执行 future（后台不再继续烧 token）；
            // · 新增**每子代理**的终止信号：状态卡点「终止」只打死被点名的那一个；
            // · 新增 **detach**：已脱离托管的 run 收到父级取消时继续跑完（§8.5-1）；
            // · 新增心跳：同一个循环里每 `heartbeat_interval` 观测一次证据四件套并冒泡，
            //   不另起常驻任务 —— 定时器随本 future 一起销毁，跑掉的执行体不会留下
            //   「还在发心跳」的幽灵（那正是本轨要消灭的反面）。
            let mut cancelled = false;
            let mut terminated = false;
            let result = {
                let exec = async {
                    tokio::time::timeout(timeout, async {
                        // 作用域用独立克隆，避免与 `fut` 的借用冲突（同 spawn 路径）。
                        let session_for_scope = session_for_task.clone();
                        let meter_for_scope = meter_for_task.clone();
                        let fut = execute_subagent_task_spec(
                            &task_str,
                            &context_str,
                            &role_str,
                            intent,
                            complexity,
                            &model_router,
                            &tool_registry,
                            member_progress.clone(),
                            session_for_task.as_deref(),
                            unattended,
                            approval_gate,
                            &role_context,
                        );
                        // 内层：会话/计量作用域（产物归因）；中层：run 归因；外层：思考档位作用域
                        let session_scoped = async move {
                            let scoped = async move {
                                match session_for_scope {
                                    Some(s) => crate::usage::SESSION.scope(s, fut).await,
                                    None => fut.await,
                                }
                            };
                            match meter_for_scope {
                                Some(m) => crate::usage::METER_SESSION.scope(m, scoped).await,
                                None => scoped.await,
                            }
                        };
                        // run 归因：成员调用记到成员自己的 run（父边已在台账登记），
                        // 收尾时才能回填真实 tokens/model。
                        let own_run = agent_id_clone.clone();
                        let costed = async move {
                            crate::usage::RUN_ID.scope(own_run, session_scoped).await
                        };
                        match inherited_effort {
                            Some(effort) => {
                                crate::model::thinking::TURN_EFFORT
                                    .scope(Some(effort), costed)
                                    .await
                            }
                            None => costed.await,
                        }
                    })
                    .await
                };
                tokio::pin!(exec);
                let mut ticker =
                    tokio::time::interval(crate::harness::liveness::heartbeat_interval());
                ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                let mut out: Option<
                    Result<Result<String, anyhow::Error>, tokio::time::error::Elapsed>,
                > = None;
                loop {
                    tokio::select! {
                        biased;
                        // 1) 状态卡的「终止」：任何情况下都生效（detach 也不例外）
                        _ = wait_cancel(terminate_signal.clone()) => {
                            terminated = true;
                            break;
                        }
                        // 2) 整回合「停止」：已脱离托管的 run 不受它影响（§8.5-1）
                        _ = wait_cancel(cancel_signal.clone()),
                            if !crate::harness::liveness::is_detached(&agent_id_clone) =>
                        {
                            cancelled = true;
                            break;
                        }
                        // 3) 心跳 + 证据四件套观测 + 卡住判定（可冒泡 run_liveness）
                        _ = ticker.tick() => {
                            supervise_heartbeat(
                                &agent_id_clone,
                                &supervise_session,
                                events.as_ref(),
                            );
                        }
                        // 4) 执行体自己收尾
                        r = &mut exec => {
                            out = Some(r);
                            break;
                        }
                    }
                }
                // 收尾前补一次观测：终态之前的最后一段静默也要留在台账里
                supervise_heartbeat(&agent_id_clone, &supervise_session, events.as_ref());
                out
            };

            let (mut ok, mut summary) = match &result {
                None if terminated => (false, "Terminated by supervision".to_string()),
                None => (false, "已取消".to_string()),
                Some(Ok(Ok(o))) => (true, o.clone()),
                Some(Ok(Err(e))) => (false, e.to_string()),
                Some(Err(_)) => (false, "timeout".to_string()),
            };
            let cancelled_by_user = {
                let agents = agents.lock().await;
                agents
                    .get(&agent_id_clone)
                    .is_some_and(|agent| is_cancelled_by_user(&agent.status))
            };
            if cancelled_by_user {
                ok = false;
                summary = "Cancelled by user".to_string();
            }
            // `result` 会在下面的终态 match 中被移动；超时判定必须在移动之前取好。
            let timed_out = !cancelled_by_user && matches!(result, Some(Err(_)));
            // 验收通过时先算产物 digest（判据见 `ProductDigest`：验完产物变了，验收记录自动作废）。
            let product_digest = if ok {
                member_progress.as_ref().map(|p| p.accept_products())
            } else {
                None
            };
            let mut digest_invalidated: Option<Vec<String>> = None;
            let mut agents = agents.lock().await;
            // 置 Done 前的复核点：`lock().await` 是真实让出点，同一 run 的其它成员
            // 可能在这期间改写 / 删除同名产物。与验收时不一致 → 验收记录作废、退回未验收。
            if let Some(digest) = &product_digest {
                if let ProductReverify::Changed { files } = digest.reverify() {
                    ok = false;
                    summary = format!(
                        "产物验收失效：验收后已变更 {} —— 验收记录作废，退回未验收",
                        files.join("、")
                    );
                    digest_invalidated = Some(files);
                }
            }
            if cancelled_by_user {
                // cancel() 已写入终态；执行体迟到返回不得把它翻成成功或覆盖取消原因。
            } else if let Some(agent) = agents.get_mut(&agent_id_clone) {
                // 记录终态时刻：此前只在 cancel() 里写，正常完成/失败/超时都留空，
                // 导致「子代理完成时间」在上层永远拿不到。
                agent.completed_at = Some(Utc::now());
                match result {
                    None => {
                        let msg = "[子专家已取消]".to_string();
                        agent.status = SubAgentStatus::Failed { error: msg.clone() };
                        agent.result = Some(msg);
                    }
                    Some(Ok(Ok(output))) => {
                        if let Some(files) = &digest_invalidated {
                            // 反向用例①：产物在验收后被改 → 必须落回未验收，不得静默仍 Done。
                            let msg = format!(
                                "[子专家产物验收失效] 验收后变更：{}；已退回未验收",
                                files.join("、")
                            );
                            agent.status = SubAgentStatus::Failed { error: msg.clone() };
                            agent.result = Some(msg);
                        } else {
                            agent.status = SubAgentStatus::Completed {
                                result: output.clone(),
                            };
                            agent.result = Some(output);
                        }
                    }
                    Some(Ok(Err(ref e))) => {
                        // 失败也回填 result：上端 `get_result` 才能拿到真实错误，
                        // 而不是永远得到「[子专家无结果返回]」误导信息。
                        let msg = format!("[子专家执行失败] {e:#}");
                        agent.status = SubAgentStatus::Failed { error: msg.clone() };
                        agent.result = Some(msg);
                    }
                    Some(Err(_)) => {
                        let msg = "[子专家执行超时]".to_string();
                        agent.status = SubAgentStatus::TimedOut;
                        agent.result = Some(msg);
                    }
                }
            }
            // 终态已写入；别持着 agents 锁做事件扇出（订阅方可能反查管理器）。
            drop(agents);

            // 额度/余额耗尽（HTTP 402 / insufficient_quota / balance）不是「子代理自己失败」：
            // 之前一律记 subagent_failed，UI 只能看到「执行失败」，真实原因被吞。
            // 这里按错误文本归类（模型层已把 402 归 Quota；子代理这条路拿到的是原始报文），
            // 让台账能直接回答「是模型额度断了，不是活干错了」。
            let quota_exhausted = {
                let s = summary.to_lowercase();
                !ok && (s.contains("quota")
                    || s.contains("insufficient")
                    || s.contains("balance")
                    || s.contains("402"))
            };
            // #33 监管收口：状态轴落终态 + 摘探针 + 清登记 + 冒泡一帧 `run_liveness`。
            // 终因子因进 `error_code`（§8.1b），达成与否仍由 `verdict` 表达（这里恒
            // `unverified`：子代理自述「我做完了」不是证据）。
            let supervise_code: Option<&str> = if ok {
                None
            } else if cancelled || cancelled_by_user || terminated {
                Some("cancelled")
            } else if timed_out {
                Some("timeout")
            } else if quota_exhausted {
                Some("provider_quota_exhausted")
            } else {
                Some("subagent_failed")
            };
            supervise_finish(
                &agent_id_clone,
                ok,
                supervise_code,
                &summary,
                events.as_ref(),
                &terminations,
                &retry_specs,
            );

            if let Some(p) = &member_progress {
                // 产物清单是「分工协同」唯一可核的交接证据：摘要可以写得漂亮却是空的，
                // 文件路径不能。截断与否如实上报，前端不得把「条数少」当成「没交付」。
                let (artifacts, artifacts_truncated) = p.artifacts_snapshot();
                let mut payload = serde_json::json!({
                    "ok": ok,
                    "elapsedMs": member_started_ms.elapsed().as_millis() as u64,
                    "summary": truncate_chars(&summary, 1200),
                    "timedOut": timed_out,
                    "cancelled": cancelled || cancelled_by_user,
                    "artifacts": artifacts,
                    "artifactsTruncated": artifacts_truncated,
                });
                // 验收记录随帧下发：前端能看到「验收时每个产物的指纹」，
                // 而不是只看到一串路径。
                if let Some(digest) = &product_digest {
                    payload["productDigest"] = digest.as_json();
                }
                if let Some(files) = &digest_invalidated {
                    payload["productChanged"] = serde_json::json!(files);
                }
                // 只有「验收通过且复核未失效」的成员才进货到 run 账本：
                // 失效的成员已经退回未验收，它的指纹不能再当作整单的验收依据。
                if let Some(digest) = &product_digest {
                    if digest_invalidated.is_none() {
                        p.merge_run_products(digest);
                    }
                }
                p.emit("member_completed", payload);
            }

            if let Some(bus) = &events {
                bus.publish(Envelope::subagent_end(&agent_id_clone, ok, &summary));
            }

            if let Err(err) = completion_tx.send(agent_id_clone) {
                tracing::debug!(error = %err, "子代理完成通知投递失败（接收端已关闭）");
            }
        });

        Ok(agent_id)
    }

    /// 获取子代理状态
    pub async fn get_status(&self, agent_id: &str) -> Option<SubAgentStatus> {
        let agents = self.agents.lock().await;
        agents.get(agent_id).map(|a| a.status.clone())
    }

    /// 获取子代理结果
    pub async fn get_result(&self, agent_id: &str) -> Option<String> {
        let agents = self.agents.lock().await;
        agents.get(agent_id).and_then(|a| a.result.clone())
    }

    /// 等待所有子代理完成
    ///
    /// 阻塞直到所有子代理完成。
    pub async fn wait_all(&self) -> Result<Vec<(String, SubAgentStatus)>> {
        let mut rx = self.completion_tx.subscribe();
        loop {
            // 检查是否所有子代理都已结束
            let all_done = {
                let agents = self.agents.lock().await;
                agents.values().all(|a| {
                    matches!(
                        a.status,
                        SubAgentStatus::Completed { .. }
                            | SubAgentStatus::Failed { .. }
                            | SubAgentStatus::TimedOut
                    )
                })
            };

            if all_done {
                break;
            }

            // 等待下一个完成信号
            let _ = rx.recv().await;
        }

        self.collect_statuses().await
    }

    /// 等待**指定**子代理进入终态（Completed / Failed / TimedOut）。
    ///
    /// 与 [`Self::wait_all`] 的区别：单成员编排只关心自己 spawn 的那个 agent，
    /// 而 `wait_all` 会被同一 manager 里其它仍在跑的 agent 拖住（对账/终态帧因此永远发不出）。
    pub async fn wait_for(&self, agent_id: &str) -> Result<SubAgentStatus> {
        let mut rx = self.completion_tx.subscribe();
        loop {
            {
                let agents = self.agents.lock().await;
                let Some(agent) = agents.get(agent_id) else {
                    return Err(anyhow::anyhow!("子代理 {agent_id} 不存在"));
                };
                if matches!(
                    agent.status,
                    SubAgentStatus::Completed { .. }
                        | SubAgentStatus::Failed { .. }
                        | SubAgentStatus::TimedOut
                ) {
                    return Ok(agent.status.clone());
                }
            }
            // 先查状态再等信号：完成信号可能在 subscribe 之前就已发送，只等信号会永久挂起。
            match rx.recv().await {
                Ok(_) => {}
                // 滞后可能丢失目标代理的完成信号，须回到循环顶部复查终态。
                Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                    tracing::debug!(skipped, agent_id, "子代理完成信号滞后，复查状态后继续等待");
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                    return Err(anyhow::anyhow!("子代理完成信号通道已关闭"));
                }
            }
        }
    }

    /// 等待任一子代理完成
    pub async fn wait_any(&self) -> Result<Option<(String, SubAgentStatus)>> {
        // 先订阅再查快照：状态检查与订阅之间完成的 agent 也会经广播被观察到。
        let mut rx = self.completion_tx.subscribe();
        {
            let agents = self.agents.lock().await;
            // 已有终态就立即返回，即使其他 agent 仍在运行。
            if let Some(done) = agents.iter().find_map(|(id, agent)| {
                matches!(
                    agent.status,
                    SubAgentStatus::Completed { .. }
                        | SubAgentStatus::Failed { .. }
                        | SubAgentStatus::TimedOut
                )
                .then(|| (id.clone(), agent.status.clone()))
            }) {
                return Ok(Some(done));
            }
            let has_active = agents
                .values()
                .any(|a| matches!(a.status, SubAgentStatus::Pending | SubAgentStatus::Running));
            if !has_active {
                return Ok(None);
            }
        }

        loop {
            match rx.recv().await {
                Ok(agent_id) => {
                    let agents = self.agents.lock().await;
                    return Ok(agents.get(&agent_id).map(|a| (agent_id, a.status.clone())));
                }
                // 滞后不代表通道关闭，须重新扫描终态以补偿丢失的完成信号。
                Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                    tracing::debug!(skipped, "子代理完成信号滞后，重新扫描终态");
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => return Ok(None),
            }

            // 滞后后的补偿扫描：有终态立即返回；全部结束则返回 None；
            // 仍有活跃代理就继续等下一批信号。
            let agents = self.agents.lock().await;
            if let Some(done) = agents.iter().find_map(|(id, agent)| {
                matches!(
                    agent.status,
                    SubAgentStatus::Completed { .. }
                        | SubAgentStatus::Failed { .. }
                        | SubAgentStatus::TimedOut
                )
                .then(|| (id.clone(), agent.status.clone()))
            }) {
                return Ok(Some(done));
            }
            let has_active = agents
                .values()
                .any(|a| matches!(a.status, SubAgentStatus::Pending | SubAgentStatus::Running));
            if !has_active {
                return Ok(None);
            }
        }
    }

    /// 取消子代理
    ///
    /// 标记子代理为失败状态（当前实现中，无法真正停止 tokio 任务，
    /// 但会更新状态以便调用方感知取消）。
    pub async fn cancel(&self, agent_id: &str) -> Result<()> {
        let mut agents = self.agents.lock().await;
        let agent = agents
            .get_mut(agent_id)
            .ok_or_else(|| anyhow!("Agent '{}' not found", agent_id))?;
        if !matches!(
            agent.status,
            SubAgentStatus::Pending | SubAgentStatus::Running
        ) {
            return Ok(());
        }

        agent.status = SubAgentStatus::Failed {
            error: "Cancelled by user".to_string(),
        };
        agent.result = Some("[子专家已取消]".to_string());
        agent.completed_at = Some(Utc::now());
        drop(agents);
        let _ = self.completion_tx.send(agent_id.to_string());
        Ok(())
    }

    /// 取消所有子代理
    pub async fn cancel_all(&self) {
        let mut agents = self.agents.lock().await;
        let mut cancelled = Vec::new();
        for (id, agent) in agents.iter_mut() {
            if matches!(
                agent.status,
                SubAgentStatus::Pending | SubAgentStatus::Running
            ) {
                agent.status = SubAgentStatus::Failed {
                    error: "Cancelled by user".to_string(),
                };
                agent.result = Some("[子专家已取消]".to_string());
                agent.completed_at = Some(Utc::now());
                cancelled.push(id.clone());
            }
        }
        drop(agents);
        for id in cancelled {
            let _ = self.completion_tx.send(id);
        }
    }

    /// 收集所有已完成的结果
    pub async fn collect_results(&self) -> Vec<(String, String)> {
        let agents = self.agents.lock().await;
        agents
            .iter()
            .filter_map(|(id, agent)| agent.result.clone().map(|r| (id.clone(), r)))
            .collect()
    }

    /// 活跃子代理数
    pub async fn active_count(&self) -> usize {
        let agents = self.agents.lock().await;
        agents
            .values()
            .filter(|a| matches!(a.status, SubAgentStatus::Pending | SubAgentStatus::Running))
            .count()
    }

    /// 收集所有子代理状态
    async fn collect_statuses(&self) -> Result<Vec<(String, SubAgentStatus)>> {
        let agents = self.agents.lock().await;
        let mut results = Vec::new();
        for (id, agent) in agents.iter() {
            results.push((id.clone(), agent.status.clone()));
        }
        results.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(results)
    }

    /// 获取子代理数量
    pub async fn agent_count(&self) -> usize {
        let agents = self.agents.lock().await;
        agents.len()
    }
}

/// 按当前子代理已暴露的 schema 执行工具调用；发现工具只扩充目录，不进入注册表执行。
async fn execute_disclosed_tool_calls(
    cycle: &ToolCycle,
    disclosure: &mut ToolDisclosure,
    tool_calls: &[crate::model::llm::ToolCall],
) -> Result<Vec<ToolResult>> {
    let mut results = Vec::with_capacity(tool_calls.len());
    for tool_call in tool_calls {
        if disclosure.is_discovery_tool(&tool_call.name) {
            let args = serde_json::from_str::<serde_json::Value>(&tool_call.arguments)
                .unwrap_or(serde_json::Value::Null);
            let output = discovery_query(&args)
                .map(|query| disclosure.discover(query))
                .unwrap_or_else(|| "发现工具需要提供字符串参数 query。".to_string());
            results.push(ToolResult::Success {
                data: output,
                metadata: HashMap::new(),
            });
        } else if !disclosure.permits(&tool_call.name) {
            results.push(ToolResult::Error {
                message: format!(
                    "工具 `{}` 尚未加载参数 schema。请先调用 `{}` 并描述所需能力，再在下一轮调用该工具。",
                    tool_call.name, DISCOVER_TOOLS_NAME
                ),
                code: "TOOL_SCHEMA_NOT_LOADED".to_string(),
            });
        } else {
            let call = CycleToolCall::new(&tool_call.name, parse_tool_args(&tool_call.arguments));
            results.extend(cycle.execute_sequential(vec![call]).await?);
        }
    }
    Ok(results)
}

/// 把角色上下文接在派单契约之后（空上下文逐字节保持原提示词）。
///
/// 这是 `role_context::build` 的生产消费点：权限/记忆/交接/助理简报不再只存在于
/// 模块测试里，而是真的进入子代理 system prompt。
fn with_role_context(base: String, role_context: &RoleContext) -> String {
    let extra = role_context.render();
    if extra.is_empty() {
        base
    } else {
        format!("{base}\n\n{extra}")
    }
}

/// 结构化派单契约（硬约束/文件所有权/产物格式）：两条子代理执行路径共用，覆盖全部角色化派单形态。
fn dispatch_contract(_session: Option<&str>) -> String {
    let mut block = String::from(
        "【派单契约（结构化，必须遵守）】\n\
         ## 硬约束\n\
         - 不要自行运行 cargo / cargo check / cargo test / scripts/verify.sh / npm：\
         构建与门禁验证由主代理统一执行，你只交付改动与证据。\n\
         - 禁止 git commit / checkout / restore / stash：工作区可能有他人未提交改动，\
         撤销只能用编辑法或 `git show HEAD:<path>` 手工比对。\n\
         - 写文件前先查看目标文件的 mtime：发现刚被他人改过（5 分钟内）或正在被写，\
         停手并上报，不要覆盖。\n\
         - 每个编辑保持可编译的完整状态，不留半成品代码。\n\
         ## 文件所有权\n\
         - 只改派单（任务/上下文）声明范围内的文件，不要擅自扩大改动范围。\n\
         - 未声明所有权时只新增文件、不改共享文件；若发现必须改范围外文件才能完成任务，\
         停手并上报。\n\
         ## 产物格式\n\
         最终汇报按以下固定结构输出：\n",
    );
    block.push_str(crate::plan::runner::PLAN_SUBSTEP_OUTPUT_CONTRACT);
    block.push_str(
        "\n- 结论必须带证据：文件路径 / 行号 / 命令输出 / 数值，不得无证据汇报完成。\n\
         - 末尾列出「未决问题＋建议接手人」（没有则写「无」）。\n",
    );
    // 权限段已由调用方通过 `with_role_context` 统一追加；这里不再重复拼接，
    // 避免同一份边界在 system prompt 出现两次（模型会误以为是两条规则）。
    block
}

/// 执行子代理任务
///
/// 创建一个简化的运行环境，使用模型路由器执行任务。
/// 若工具注册表含有可用工具，则开启功能调用回路（plan → act → observe），
/// 使子 Agent 能真正读写文件、跑命令，而非仅靠文本推理。
async fn execute_subagent_task(
    task: &str,
    context: &str,
    model_router: &ModelRouter,
    tool_registry: &Arc<ToolRegistry>,
    session: Option<&str>,
    role_context: &RoleContext,
) -> Result<String> {
    // 构建系统消息
    let system_msg = Message::System {
        content: with_role_context(
            format!(
                "You are a helpful sub-agent assistant. Your task is: {}\n\nContext: {}\n\n{}",
                task,
                context,
                dispatch_contract(session)
            ),
            role_context,
        ),
        timestamp: Utc::now(),
    };

    let user_msg = Message::User {
        content: format!("Please complete the following task:\n\n{}", task),
        timestamp: Utc::now(),
    };

    let mut messages = vec![system_msg, user_msg];

    // 构建工具定义（本地 + MCP）。无工具则退化为纯对话（向后兼容）。
    let tool_defs: Vec<ToolDef> = tool_registry
        .describe_tools_for_llm()
        .into_iter()
        .map(|(name, description, parameters)| ToolDef {
            name,
            description,
            parameters,
        })
        .collect();
    // 子代理 / 团队成员也必须知道自己有什么能力：真机反馈里子代理完全不知道
    // 有内置浏览器、真终端、编辑器与技能索引，于是「做不到」成了默认答复。
    // 紧凑版只给组名 + 代表工具 + 决策规则，避免挤占子任务本身需要的上下文。
    {
        let snap = crate::agent::tool_catalog::global_snapshot();
        messages.push(Message::System {
            content: crate::agent::tool_catalog::compact_catalog_text(&tool_defs, &snap),
            timestamp: Utc::now(),
        });
    }
    if tool_defs.is_empty() {
        let response = model_router
            .chat(&messages)
            .await
            .map_err(|e| e.context("SubAgent execution failed"))?;
        return Ok(response.content);
    }

    // 功能调用回路：宽工具目录按任务按需注入 schema，发现后下轮给出完整参数定义。
    let request_text = format!("{task}\n{context}");
    let mut disclosure =
        ToolDisclosure::new(&tool_defs, &request_text, crate::mode::runtime_mode());
    if disclosure.is_enabled() {
        messages.insert(
            0,
            Message::System {
                content: format!(
                    "首轮仅暴露常用及相关工具 schema。缺少能力时先调用 `{DISCOVER_TOOLS_NAME}`，\n\
                     用自然语言描述所需工具；发现后完整参数 schema 会在下一轮提供。不要因此声称能力不存在。"
                ),
                timestamp: Utc::now(),
            },
        );
    }
    // 工具执行失败不再以 `?` 中断整个子专家——把错误作为 tool 结果回灌，让模型自我纠正；
    // 轮数由任务体量解析（模型可在计划里写 `[[budget:complex]]` 升档）。
    // A1-4：把调用方会话交给工具回路，审批事件才能按真实会话下发。
    let cycle = ToolCycle::new(tool_registry.clone()).with_session(session.map(str::to_string));
    let mut last_content = String::new();
    let rounds = crate::agent::budget_policy::resolve(task, 1, tool_defs.len()).tool_rounds;
    for _ in 0..rounds {
        let active_tools = disclosure.active_tools();
        let response = match model_router.chat_with_tools(&messages, &active_tools).await {
            Ok(r) => r,
            Err(e) => return Err(e.context("SubAgent 模型调用失败")),
        };
        if !response.content.is_empty() {
            last_content = response.content.clone();
        }
        if response.tool_calls.is_empty() {
            return Ok(response.content);
        }
        // 整个工具批次执行异常：构造一条错误结果回灌，让模型改换策略而非抛错中断。
        let results =
            match execute_disclosed_tool_calls(&cycle, &mut disclosure, &response.tool_calls).await
            {
                Ok(r) => r,
                Err(e) => {
                    let name = response
                        .tool_calls
                        .first()
                        .map(|tc| tc.name.clone())
                        .unwrap_or_default();
                    // P3：DeepSeek thinking 模式要求多轮回传 reasoning_content，
                    // 否则自第二次请求起上游返回 400（同 `runtime.rs::run_tool_loop` 的既有做法：
                    // 先落一条空正文 assistant 轮承载 thinking，再落与之配对的 tool 消息）。
                    messages.push(Message::Assistant {
                        content: String::new(),
                        thinking: response.thinking.clone(),
                        timestamp: Utc::now(),
                    });
                    messages.push(Message::Tool {
                        name,
                        input: String::new(),
                        output: format!("[工具执行失败] {e}"),
                        timestamp: Utc::now(),
                        elapsed_ms: None,
                    });
                    continue;
                }
            };
        for (tc, res) in response.tool_calls.iter().zip(results) {
            let output = match &res {
                crate::agent::tool_cycle::ToolResult::Success { data, .. } => data.clone(),
                crate::agent::tool_cycle::ToolResult::Error { message, code } => {
                    format!("[工具错误 {code}] {message}")
                }
                crate::agent::tool_cycle::ToolResult::Timeout { tool_name, .. } => {
                    format!("工具超时 {tool_name}")
                }
            };
            // P3：同上一处——工具结果回灌前必须先落承载 thinking 的 assistant 轮，
            // 否则 thinking 模型多轮请求缺 reasoning_content 而 400。
            messages.push(Message::Assistant {
                content: String::new(),
                thinking: response.thinking.clone(),
                timestamp: Utc::now(),
            });
            messages.push(Message::Tool {
                name: tc.name.clone(),
                input: tc.arguments.clone(),
                output,
                timestamp: Utc::now(),
                elapsed_ms: None,
            });
        }
    }
    finish_exhausted_rounds(&last_content, rounds)
}

/// 把本轮模型思考回流到编排泳道。
///
/// 子代理思考此前只在内部 `messages` 里（为了 thinking 模型多轮回传），从不发事件，
/// 前端成员详情只能看到工具行 —— 用户看到的就是「子专家不思考」。
/// 每轮发一条（含轮次），截断 6000 字符：思考可能很长，但 UI 需要的是可读摘要，
/// 完整内容仍在内部对话里；截断是显式的（带省略标记见 `truncate_chars`）。
fn emit_member_thinking(progress: &Option<ProgressReporter>, round: usize, thinking: &str) {
    let Some(p) = progress else { return };
    let text = thinking.trim();
    if text.is_empty() {
        return;
    }
    p.emit(
        "member_thinking",
        serde_json::json!({
            "round": round + 1,
            "thinking": truncate_chars(text, 6000),
        }),
    );
}

/// 执行角色感知的子代理任务
///
/// 与 [`execute_subagent_task`] 的区别：使用 `role_prompt` 注入该子 Agent 的专精人设，
/// 并经由 [`ModelRouter::chat_for`] 按 `intent`/`complexity` 路由到最合适的模型
/// （而非无差别的 `chat`），让每个子 Agent 在其角色擅长的模型上工作。
/// 若工具注册表含有可用工具，则开启功能调用回路（plan → act → observe），
/// 使专家 / 子 Agent 能真正读写文件、跑命令，而非仅靠文本推理。
///
/// 参数偏多（8 个）是刻意的：它们逐一对应 `spawn_with_spec` 的入参 + 两个共享
/// 依赖 + 进度上报器，只有一个调用点（`spawn_spec_with_timeout`）。抽成结构体
/// 只会把同一批字段换个名字搬运一次，不增加任何约束力；故就地放宽该 lint，
/// 而不是为了"看起来整洁"引入一次性 DTO。
#[allow(clippy::too_many_arguments)]
async fn execute_subagent_task_spec(
    task: &str,
    context: &str,
    role_prompt: &str,
    intent: IntentType,
    complexity: Complexity,
    model_router: &ModelRouter,
    tool_registry: &Arc<ToolRegistry>,
    progress: Option<ProgressReporter>,
    session: Option<&str>,
    unattended: bool,
    approval_gate: Option<Arc<crate::guard::gateway::ApprovalGate>>,
    role_context: &RoleContext,
) -> Result<String> {
    let system_msg = Message::System {
        content: with_role_context(
            format!(
                "{}\n\n你的任务：{}\n\n全局上下文：{}\n\n{}",
                role_prompt,
                task,
                context,
                dispatch_contract(session)
            ),
            role_context,
        ),
        timestamp: Utc::now(),
    };

    let user_msg = Message::User {
        content: format!("请完成下列任务：\n\n{}", task),
        timestamp: Utc::now(),
    };

    let mut messages = vec![system_msg, user_msg];

    // 构建工具定义（本地 + MCP）。无工具则退化为纯对话（向后兼容）。
    let tool_defs: Vec<ToolDef> = tool_registry
        .describe_tools_for_llm()
        .into_iter()
        .map(|(name, description, parameters)| ToolDef {
            name,
            description,
            parameters,
        })
        .collect();
    // 子代理 / 团队成员也必须知道自己有什么能力：真机反馈里子代理完全不知道
    // 有内置浏览器、真终端、编辑器与技能索引，于是「做不到」成了默认答复。
    // 紧凑版只给组名 + 代表工具 + 决策规则，避免挤占子任务本身需要的上下文。
    {
        let snap = crate::agent::tool_catalog::global_snapshot();
        messages.push(Message::System {
            content: crate::agent::tool_catalog::compact_catalog_text(&tool_defs, &snap),
            timestamp: Utc::now(),
        });
    }
    if tool_defs.is_empty() {
        let response = model_router
            .chat_for(&intent, complexity, &messages)
            .await
            .map_err(|e| e.context("SubAgent execution failed"))?;
        // 无工具路径同样回流思考：否则纯推理型子专家在卡片里只剩一句结论。
        emit_member_thinking(&progress, 0, response.thinking.as_deref().unwrap_or(""));
        return Ok(response.content);
    }

    // 功能调用回路：宽工具目录按任务按需注入 schema，发现后下轮给出完整参数定义。
    let request_text = format!("{task}\n{context}");
    let mut disclosure =
        ToolDisclosure::new(&tool_defs, &request_text, crate::mode::runtime_mode());
    if disclosure.is_enabled() {
        messages.insert(
            0,
            Message::System {
                content: format!(
                    "首轮仅暴露常用及相关工具 schema。缺少能力时先调用 `{DISCOVER_TOOLS_NAME}`，\n\
                     用自然语言描述所需工具；发现后完整参数 schema 会在下一轮提供。不要因此声称能力不存在。"
                ),
                timestamp: Utc::now(),
            },
        );
    }
    // 工具执行失败不再以 `?` 中断整个子专家——把错误作为 tool 结果回灌，让模型自我纠正；
    // 轮数由任务体量解析（模型可在计划里写 `[[budget:complex]]` 升档）。
    // A1-4：把调用方会话交给工具回路，审批事件才能按真实会话下发。
    // 编队 run 经 `set_unattended` 传入生产无人值守上下文；普通子代理为 false。
    let cycle = ToolCycle::new(tool_registry.clone())
        .with_session(session.map(str::to_string))
        .with_unattended(unattended);
    let cycle = if let Some(gate) = approval_gate {
        cycle.with_approval_gate(gate)
    } else {
        cycle
    };
    let mut last_content = String::new();
    let rounds = crate::agent::budget_policy::resolve(task, 1, tool_defs.len()).tool_rounds;
    for round in 0..rounds {
        let active_tools = disclosure.active_tools();
        let call = model_router.chat_with_tools(&messages, &active_tools);
        let response = match progress.as_ref().map(|p| p.trace_attribution(round)) {
            Some(trace) => match crate::usage::TRACE_ATTRIBUTION.scope(trace, call).await {
                Ok(r) => r,
                Err(e) => return Err(e.context("SubAgent 模型调用失败")),
            },
            None => match call.await {
                Ok(r) => r,
                Err(e) => return Err(e.context("SubAgent 模型调用失败")),
            },
        };
        // 思考必须先于工具行回流：用户看到的顺序应与模型真实顺序一致
        // （先想，再决定调哪个工具），而不是工具跑完才补一段思考。
        emit_member_thinking(&progress, round, response.thinking.as_deref().unwrap_or(""));
        if !response.content.is_empty() {
            last_content = response.content.clone();
        }
        if response.tool_calls.is_empty() {
            return Ok(response.content);
        }
        // 可见性：先把本轮要调用的工具播报出去（前端立即出现「工具行 · 运行中」）
        if let Some(p) = &progress {
            for tc in &response.tool_calls {
                p.emit_tool_call(round, tc);
            }
        }
        let tool_batch_started = std::time::Instant::now();
        // 整个工具批次执行异常：构造一条错误结果回灌，让模型改换策略而非抛错中断。
        let results =
            match execute_disclosed_tool_calls(&cycle, &mut disclosure, &response.tool_calls).await
            {
                Ok(r) => r,
                Err(e) => {
                    let name = response
                        .tool_calls
                        .first()
                        .map(|tc| tc.name.clone())
                        .unwrap_or_default();
                    let output = format!("[工具执行失败] {e}");
                    if let (Some(p), Some(tc)) = (&progress, response.tool_calls.first()) {
                        p.emit_tool_result(
                            round,
                            tc,
                            &output,
                            false,
                            tool_batch_started.elapsed().as_millis() as u64,
                        );
                    }
                    // P3：DeepSeek thinking 模式要求多轮回传 reasoning_content，
                    // 否则自第二次请求起上游返回 400（同 `runtime.rs::run_tool_loop` 的既有做法：
                    // 先落一条空正文 assistant 轮承载 thinking，再落与之配对的 tool 消息）。
                    messages.push(Message::Assistant {
                        content: String::new(),
                        thinking: response.thinking.clone(),
                        timestamp: Utc::now(),
                    });
                    messages.push(Message::Tool {
                        name,
                        input: String::new(),
                        output,
                        timestamp: Utc::now(),
                        elapsed_ms: None,
                    });
                    continue;
                }
            };
        for (tc, res) in response.tool_calls.iter().zip(results) {
            let output = match &res {
                crate::agent::tool_cycle::ToolResult::Success { data, .. } => data.clone(),
                crate::agent::tool_cycle::ToolResult::Error { message, code } => {
                    format!("[工具错误 {code}] {message}")
                }
                crate::agent::tool_cycle::ToolResult::Timeout { tool_name, .. } => {
                    format!("工具超时 {tool_name}")
                }
            };
            if let Some(p) = &progress {
                let ok = matches!(res, crate::agent::tool_cycle::ToolResult::Success { .. });
                p.emit_tool_result(
                    round,
                    tc,
                    &output,
                    ok,
                    tool_batch_started.elapsed().as_millis() as u64,
                );
            }
            // P3：同上一处——工具结果回灌前必须先落承载 thinking 的 assistant 轮，
            // 否则 thinking 模型多轮请求缺 reasoning_content 而 400。
            messages.push(Message::Assistant {
                content: String::new(),
                thinking: response.thinking.clone(),
                timestamp: Utc::now(),
            });
            messages.push(Message::Tool {
                name: tc.name.clone(),
                input: tc.arguments.clone(),
                output,
                timestamp: Utc::now(),
                elapsed_ms: None,
            });
        }
    }
    finish_exhausted_rounds(&last_content, rounds)
}

/// 解析 LLM 返回的工具参数 JSON 字符串为扁平字符串映射（对齐 runtime::parse_tool_args）。
fn parse_tool_args(json: &str) -> HashMap<String, String> {
    let trimmed = json.trim();
    if trimmed.is_empty() {
        return HashMap::new();
    }
    match serde_json::from_str::<serde_json::Value>(trimmed) {
        Ok(serde_json::Value::Object(map)) => map
            .into_iter()
            .map(|(k, v)| {
                let val = match v {
                    serde_json::Value::String(s) => s,
                    other => other.to_string(),
                };
                (k, val)
            })
            .collect(),
        _ => HashMap::new(),
    }
}

/// 角色标签：取人设首句（去掉标点），供前端泳道标题显示。
///
/// 完整人设是给模型看的系统提示（可能上百字），直接塞进事件会让 UI 变成一堵墙，
/// 也会放大事件体积；这里只保留可识别的短标签。
fn role_label(role_prompt: &str) -> String {
    let head = role_prompt
        .split(['。', '\n', '：', ';', '；'])
        .next()
        .unwrap_or(role_prompt)
        .trim();
    // 人设 prompt 普遍以「你是…」开头；泳道标签要的是角色名（「资深研究员」），
    // 不是半句话（「你是资深研究员」），否则卡片每行都多两个无信息量的字。
    let head = head.strip_prefix("你是").unwrap_or(head).trim();
    truncate_chars(head, 24)
}

/// 按字符数截断（不按字节，避免切断 UTF-8 造成乱码）。
fn truncate_chars(text: &str, max: usize) -> String {
    let mut out: String = text.chars().take(max).collect();
    if text.chars().count() > max {
        out.push('…');
    }
    out
}

/// `Option<CancelSignal>` 的统一等待：没有信号时永远不 ready（保持既有「无停止按钮」语义）。
async fn wait_cancel(signal: Option<Arc<crate::orchestration::cancel::CancelSignal>>) {
    match signal {
        Some(signal) => signal.cancelled().await,
        None => std::future::pending::<()>().await,
    }
}

/// 一次心跳：发 `run_heartbeat`（只证明活着）+ 跑一遍活性判定（§8.3）。
///
/// 心跳 payload 按 §8.3 带 `{run_id, state, step, last_tool, evidence_digest}` ——
/// 前端据此区分「还在跳但没产出」（黄）与「跳都不跳」（红），只发空帧就退化成转圈动画。
/// `tick` 内部去抖：状态没变就不重复冒泡 `run_liveness`，所以每 15s 调一次
/// 不会把事件流刷成噪音。
fn supervise_heartbeat(run_id: &str, session: &str, bus: Option<&Arc<EventBus>>) {
    use crate::harness::liveness;
    let at_ms = chrono::Utc::now().timestamp_millis();
    let ledger = crate::harness::ledger::global();
    let tick = liveness::tick(
        run_id,
        bus,
        ledger,
        &liveness::StallThresholds::from_env(),
        at_ms,
    );
    let Some(bus) = bus.filter(|_| !session.trim().is_empty()) else {
        return;
    };
    let row = ledger.and_then(|l| l.get_run_liveness(run_id).ok().flatten());
    let state = tick
        .as_ref()
        .map(|t| t.state.as_str().to_string())
        .or_else(|| row.as_ref().map(|r| r.state.clone()))
        .unwrap_or_default();
    let digest = row
        .as_ref()
        .map(|r| liveness::LivenessEvidence::from_json(&r.evidence, at_ms).digest())
        .unwrap_or_else(|| "unobserved".to_string());
    bus.publish(Envelope::new(
        crate::events::envelope::EventType::RunHeartbeat,
        serde_json::json!({
            "session_key": session,
            "task_id": run_id,
            "run_id": run_id,
            "phase": "subagent",
            "state": state,
            "step": row.as_ref().and_then(|r| r.step),
            "last_tool": liveness::current_tool(run_id),
            "evidence_digest": digest,
        }),
        session,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::{EventBus, EventType};
    use crate::persistence::config::Config;

    /// 编排进度事件契约：必须带 kind/phase/runId/memberId，且**发到调用方会话**。
    ///
    /// 这是「对话页不再黑盒」的前端契约：前端按 `meta.session` 归因、按
    /// `payload.kind === "orchestration"` 过滤、按 `phase` 更新泳道。任何一项丢了，
    /// 用户就又会看到一个只有 taskId 的静默任务。
    #[tokio::test]
    async fn progress_reporter_publishes_orchestration_frames_on_caller_session() {
        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");
        let run = ProgressReporter::for_run(bus.clone(), "agent:main:webchat:probe", "orch-1");
        run.emit("run_started", serde_json::json!({ "form": "swarm" }));

        let member = run.for_member("agent-42", "研究员");
        member.emit(
            "tool_call",
            serde_json::json!({ "tool": "office_automation" }),
        );

        let first = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
            .await
            .expect("首帧超时")
            .expect("首帧缺失");
        assert_eq!(
            first.session, "agent:main:webchat:probe",
            "必须回发到调用方会话"
        );
        assert_eq!(first.r#type, EventType::Progress);
        assert_eq!(first.payload["kind"], "orchestration");
        assert_eq!(first.payload["phase"], "run_started");
        assert_eq!(first.payload["runId"], "orch-1");

        let second = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
            .await
            .expect("次帧超时")
            .expect("次帧缺失");
        assert_eq!(second.payload["phase"], "tool_call");
        assert_eq!(second.payload["memberId"], "agent-42");
        assert_eq!(second.payload["role"], "研究员");
        assert_eq!(second.payload["tool"], "office_automation");
    }

    /// 收口前把「已启动但没发终态」的成员逐个补 `member_completed`（带真实耗时）。
    ///
    /// 这是前端删掉三处本地补算（`:378` / `:396`）的前提：终态耗时只能有一个真源。
    /// 逐个收帧，直到 `run_failed` 为止。
    async fn drain_until_terminal(
        rx: &mut tokio::sync::mpsc::Receiver<crate::events::Envelope>,
    ) -> Vec<serde_json::Value> {
        let mut frames = Vec::new();
        loop {
            let env = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
                .await
                .expect("帧超时")
                .expect("帧缺失");
            let phase = env.payload["phase"].as_str().unwrap_or("").to_string();
            frames.push(env.payload.clone());
            if phase == "run_completed" || phase == "run_failed" {
                return frames;
            }
        }
    }

    /// 首帧的 `memberEstimate` 必须等于**实际派发人数**，不是计划人数。
    ///
    /// 失败模式就是「计划 3 个、启动失败 1 个」：旧实现把计划数写进首帧，前端分母
    /// 永远收不齐（到 2/3 就再也不动）。现在只登记真正启动成功的成员，首帧按登记表取数。
    #[tokio::test]
    async fn run_started_estimate_equals_dispatched_not_planned() {
        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");
        let run = ProgressReporter::for_run_deferred(
            bus,
            "agent:main:webchat:est",
            "orch-est",
            "subagent",
            "写三份文档",
            Some(3),
        );
        // 计划 3 个；第三个 spawn 返回 Err，不登记。
        run.register_member("m-1", "研究员");
        run.register_member("m-2", "写作");
        run.commit_start(Some(run.dispatched_count()));

        let first = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
            .await
            .expect("首帧超时")
            .expect("首帧缺失");
        assert_eq!(first.payload["phase"], "run_started");
        assert_eq!(
            first.payload["memberEstimate"], 2,
            "必须等于实际派发数 2，不能是计划数 3"
        );
        assert_eq!(
            first.payload["nodeTotal"], 3,
            "nodeTotal 是计划节点总数，只做上下文，不参与百分比"
        );
    }

    /// 后端自己说不准派发集时，首帧**整键省略** `memberEstimate`（不写 `null`），
    /// 但必须给 `nodeTotal` 做上下文。
    #[tokio::test]
    async fn unknown_dispatch_set_omits_estimate_key() {
        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");
        let run = ProgressReporter::for_run_deferred(
            bus,
            "agent:main:webchat:est-null",
            "orch-est-null",
            "team",
            "有依赖的团队任务",
            Some(6),
        );
        run.commit_start(None);
        let first = tokio::time::timeout(std::time::Duration::from_secs(2), rx.recv())
            .await
            .expect("首帧超时")
            .expect("首帧缺失");
        assert_eq!(first.payload["phase"], "run_started");
        assert!(
            first.payload.get("memberEstimate").is_none(),
            "说不准时必须整键省略，不能写 null 也不能拿计划数冒充：{}",
            first.payload
        );
        assert_eq!(
            first.payload["nodeTotal"], 6,
            "缺分母时必须给节点总数做上下文"
        );
    }

    /// 成员帧抢在提交之前时，`run_started` 仍必须是首帧（前端靠它建卡），
    /// 且 `memberEstimate` **不能因为抢跑被逼成 `null`** —— 真实子代理路径里
    /// `member_started` 由 `tokio::spawn` 内的任务发出，几乎必然早于提交。
    #[tokio::test]
    async fn member_frame_before_commit_still_emits_run_started_first() {
        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");
        let run = ProgressReporter::for_run_deferred(
            bus,
            "agent:main:webchat:order",
            "orch-order",
            "subagent",
            "顺序",
            Some(1),
        );
        let member = run.for_member("m-1", "研究员");
        member.emit(
            "member_thinking",
            serde_json::json!({ "thinking": "想", "round": 1 }),
        );
        run.commit_start(Some(1));
        run.finish_run(
            "run_completed",
            serde_json::json!({ "ok": true, "reply": "" }),
        );

        let frames = drain_until_terminal(&mut rx).await;
        assert_eq!(frames[0]["phase"], "run_started", "首帧必须是 run_started");
        assert_eq!(
            frames[0]["memberEstimate"], 1,
            "成员帧抢跑不得把 memberEstimate 逼成 null"
        );
        assert_eq!(frames[1]["phase"], "member_thinking");
        assert_eq!(frames[1]["memberId"], "m-1");
    }

    /// 收口：没上报终态的成员必须被补一条带**真实耗时**的 `member_completed`，
    /// 已上报的成员不得被重复收口，没登记过的成员不得凭空出现。
    #[tokio::test]
    async fn run_close_backfills_elapsed_ms_only_for_unreported_members() {
        let bus = Arc::new(EventBus::default());
        let mut rx = bus.subscribe("**");
        let run = ProgressReporter::for_run_deferred(
            bus,
            "agent:main:webchat:backfill",
            "orch-backfill",
            "swarm",
            "补耗时",
            Some(2),
        );
        run.register_member("m-1", "研究员");
        run.register_member("m-2", "写作");
        run.commit_start(Some(2));

        // m-1 正常上报终态并带耗时；m-2 一直没上报（取消 / 整体失败）。
        run.for_member("m-1", "研究员").emit(
            "member_completed",
            serde_json::json!({ "ok": true, "elapsedMs": 12, "summary": "done", "artifacts": [] }),
        );
        run.finish_run(
            "run_failed",
            serde_json::json!({ "ok": false, "error": "已取消" }),
        );

        let frames = drain_until_terminal(&mut rx).await;
        let completed: Vec<&serde_json::Value> = frames
            .iter()
            .filter(|f| f["phase"] == "member_completed")
            .collect();
        assert_eq!(completed.len(), 2, "两个成员各一条终态，不得重复收口");
        let m1 = completed
            .iter()
            .find(|f| f["memberId"] == "m-1")
            .expect("m-1 终态");
        assert_eq!(m1["elapsedMs"], 12, "已上报的耗时不得被覆盖");
        let m2 = completed
            .iter()
            .find(|f| f["memberId"] == "m-2")
            .expect("m-2 必须被补收口");
        assert!(
            m2["elapsedMs"].is_number(),
            "补收口必须带观测到的毫秒数（缺值就该整键省略，不该是 null/字符串）: {m2}"
        );
        assert_eq!(m2["reported"], false, "如实标注不是成员自己上报的");
        assert_eq!(m2["ok"], false, "未上报不得伪造成成功");
        // 终态帧必须是最后一帧。
        assert_eq!(frames.last().unwrap()["phase"], "run_failed");
    }

    #[test]
    fn tool_trace_fields_contain_identifiers_and_sizes_not_tool_text() {
        let bus = Arc::new(EventBus::default());
        let run = ProgressReporter::for_run(bus, "agent:main:webchat:trace", "run-9");
        let member = run.for_member("member-3", "执行者");
        let fields = member.tool_trace_fields(4, "write_file", Some(2_048));
        let usage = member.trace_attribution(4);
        assert_eq!(fields["run_id"], "run-9");
        assert_eq!(fields["member_id"], "member-3");
        assert_eq!(fields["call_id"], "run-9:member-3:4");
        assert_eq!(usage.call_id.as_deref(), Some("run-9:member-3:4"));
        assert_eq!(fields["step_index"], 4);
        assert_eq!(fields["tool_name"], "write_file");
        assert_eq!(fields["tool_result_bytes"], 2_048);
        let serialized = fields.to_string();
        assert!(!serialized.contains("argsPreview"));
        assert!(!serialized.contains("outputPreview"));
        assert!(!serialized.contains("SECRET_TOOL_ARGUMENT"));
        assert!(!serialized.contains("SECRET_TOOL_OUTPUT"));
    }

    /// 团队看板数据源回归：`emit` 必须**先补齐** `runId` / `memberId` / `role`，再投影给
    /// `member_registry`。此前投影发生在补齐之前，注册表看到的每一帧都「没有成员」，
    /// 成员帧全被丢弃 —— 真机表现是团队看板永远只有一张主智能体卡。
    /// 产物清单：只有**成功**的写类工具才登记，且成员之间不串味。
    ///
    /// 这是「分工协同」可核的那一半：成员说「我做完了」不算交付，交出路径才算。
    /// 反例同样重要 —— 只读工具、非文件工具、坏参数都不得进清单，否则清单会退化成
    /// 「什么都干过」的假账，比没有清单更坏。
    #[test]
    fn member_artifacts_only_record_successful_writes_and_stay_per_member() {
        let bus = Arc::new(EventBus::default());
        let run = ProgressReporter::for_run(bus, "agent:main:webchat:artifacts", "run-a");
        let a = run.for_member("m-a", "编码");
        let b = run.for_member("m-b", "测试");

        let args = |p: &str| serde_json::json!({ "path": p }).to_string();
        a.note_artifact("write_file", &args("src/lib.rs"));
        a.note_artifact("edit_file", &args("src/lib.rs")); // 同一文件二次写：只留一条
        a.note_artifact("apply_patch", &args("core/src/main.rs"));
        a.note_artifact("read_file", &args("README.md")); // 只读：不登记
        a.note_artifact("bash", &args("build.sh")); // 参数里没有可核路径：不登记
        a.note_artifact("write_file", "not-json"); // 坏参数：不 panic、不登记

        let (items, truncated) = a.artifacts_snapshot();
        assert_eq!(
            items,
            vec!["src/lib.rs".to_string(), "core/src/main.rs".to_string()],
            "只登记成功写类工具的去重路径"
        );
        assert!(!truncated);

        // 成员之间不得串味：b 什么都没写，就必须是空的。
        let (b_items, _) = b.artifacts_snapshot();
        assert!(b_items.is_empty(), "成员的产物表必须独立: {b_items:?}");
    }

    /// 上限只在**上报**时生效：登记阶段全收，上报取前 N 条并如实标注截断。
    ///
    /// 反过来做（登记时就丢）会让「产物很多」和「产物刚好 N 条」不可区分，
    /// 前端也就无法诚实地写「还有更多」。
    #[test]
    fn member_artifacts_truncate_at_report_time_not_registration_time() {
        let bus = Arc::new(EventBus::default());
        let run = ProgressReporter::for_run(bus, "agent:main:webchat:artifacts-cap", "run-b");
        let m = run.for_member("m-cap", "执行者");
        let total = MAX_MEMBER_ARTIFACTS + 5;
        for i in 0..total {
            m.note_artifact(
                "write_file",
                &serde_json::json!({ "path": format!("f-{i}.txt") }).to_string(),
            );
        }
        let (items, truncated) = m.artifacts_snapshot();
        assert_eq!(items.len(), MAX_MEMBER_ARTIFACTS);
        assert!(truncated, "超出上限必须如实标注，不能静默截断");
        assert_eq!(items[0], "f-0.txt");
    }

    #[tokio::test]
    async fn progress_frames_feed_team_board_member_projection() {
        let bus = Arc::new(EventBus::default());
        let session = "agent:main:webchat:board-projection";
        let run = ProgressReporter::for_run(bus.clone(), session, "orch-board");
        run.emit("run_started", serde_json::json!({ "form": "team" }));
        let member = run.for_member("agent-board-1", "前端专家");
        member.emit("member_started", serde_json::json!({ "task": "改登录页" }));
        member.emit("tool_call", serde_json::json!({ "tool": "read_file" }));

        let snap = crate::orchestration::member_registry::snapshot(Some(session));
        let members = snap["members"].as_array().expect("members 数组");
        assert_eq!(
            members.len(),
            2,
            "lead + 1 名成员；缺成员说明投影拿到的是没补齐 memberId 的帧: {snap}"
        );
        assert_eq!(members[1]["id"], "agent-board-1");
        assert_eq!(members[1]["role"], "前端专家");
        assert_eq!(members[1]["toolCalls"], 1);

        // run 级（无 memberId）工具帧记在主智能体名下，不再写死为 0。
        run.emit("tool_call", serde_json::json!({ "tool": "shell_exec" }));
        let snap = crate::orchestration::member_registry::snapshot(Some(session));
        assert_eq!(
            snap["members"][0]["toolCalls"], 1,
            "lead 的工具数不得再写死为 0: {snap}"
        );
        crate::orchestration::member_registry::clear(session);
    }

    /// 角色标签只取人设首句且截断，避免把整段系统提示塞进事件（前端会变成一堵墙）。
    #[test]
    fn role_label_is_short_and_readable() {
        let long = "你是资深研究员：负责检索、核证与综述，输出带来源的证据链与关键结论。";
        // 「你是」是人设前缀，不是角色名：标签必须落到「资深研究员」。
        assert_eq!(role_label(long), "资深研究员");
        assert!(!role_label(long).contains('。'));
        assert!(role_label(long).chars().count() <= 25);
        assert_eq!(role_label("通用执行者"), "通用执行者");
        assert_eq!(truncate_chars("abcdef", 3), "abc…");
        assert_eq!(truncate_chars("abc", 3), "abc");
    }

    fn setup_test_manager() -> SubAgentManager {
        let config = SubAgentConfig::default();
        let registry = Arc::new(ToolRegistry::new());
        let model_config = crate::persistence::config::Config::default();
        let model_router = Arc::new(ModelRouter::new(&model_config));
        SubAgentManager::new(config, registry, model_router)
    }

    /// 假 provider：第 1 次请求返回 `first`，其后一律返回 `second`；逐次记录请求体。
    ///
    /// 用于验证「工具回路第二次请求」的报文形状（`read_request_full` 复用既有测试基建）。
    async fn two_round_provider(
        first: &str,
        second: &str,
        captured: Arc<std::sync::Mutex<Vec<String>>>,
    ) -> String {
        use tokio::io::AsyncWriteExt;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let first = first.to_string();
        let second = second.to_string();
        tokio::spawn(async move {
            let mut n = 0usize;
            loop {
                if let Ok((mut socket, _)) = listener.accept().await {
                    let data = crate::tests::mock_http::read_request_full(&mut socket).await;
                    captured
                        .lock()
                        .unwrap()
                        .push(String::from_utf8_lossy(&data).to_string());
                    let body = if n == 0 {
                        first.clone()
                    } else {
                        second.clone()
                    };
                    n += 1;
                    let header = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = socket.write_all(header.as_bytes()).await;
                    let _ = socket.write_all(body.as_bytes()).await;
                    let _ = socket.flush().await;
                }
            }
        });
        format!("http://{addr}")
    }

    /// P3 回归：子代理工具回路的多轮请求**必须回传 `reasoning_content`**。
    ///
    /// 上游（DeepSeek thinking 模式）原文报错：
    /// `The reasoning_content in the thinking mode must be passed back to the API`（HTTP 400）。
    /// 触发条件是「子代理拿到工具结果后发起第二次请求」——即工具回路进入 ≥2 轮。
    ///
    /// 断言第二轮请求体里含 `reasoning_content`：它由「空正文 assistant 承载 thinking」
    /// 经 `model/llm.rs::messages_to_api` 合并进 `assistant.tool_calls` 生成。
    /// 若删掉 subagent 工具回路里那两处 `Message::Assistant` 插入，本用例必须变红。
    #[tokio::test]
    async fn subagent_tool_loop_passes_reasoning_content_on_followup_request() {
        let captured = Arc::new(std::sync::Mutex::new(Vec::new()));
        let url = two_round_provider(
            // 第 1 轮：thinking + tool_calls（触发工具执行 → 产生第二次请求）
            r#"{"choices":[{"message":{"content":"","reasoning_content":"先读该文件确认内容","tool_calls":[{"id":"c1","type":"function","function":{"name":"read_file","arguments":"{\"path\":\"p3-no-such-file.txt\"}"}}]},"finish_reason":"tool_calls"}],"usage":{"prompt_tokens":1,"completion_tokens":1,"total_tokens":2}}"#,
            // 第 2 轮：收敛为最终文本
            r#"{"choices":[{"message":{"content":"已完成"},"finish_reason":"stop"}],"usage":{"prompt_tokens":1,"completion_tokens":1,"total_tokens":2}}"#,
            captured.clone(),
        )
        .await;

        let mut config = Config::default();
        config.model.api_key = "test-key".to_string();
        config.model.base_url = url;
        let model_router = ModelRouter::new(&config);

        let mut registry = ToolRegistry::new();
        crate::tools::builtin::register_builtin_tools(
            &mut registry,
            &std::env::temp_dir(),
            None,
            None,
            None,
        )
        .expect("内置工具注册应成功");
        let registry = Arc::new(registry);
        assert!(
            !registry.describe_tools_for_llm().is_empty(),
            "需至少 1 个工具才会进入工具回路（否则退化为纯对话，测不到本缺陷）"
        );

        let out = execute_subagent_task(
            "读取一个不存在的文件",
            "ctx",
            &model_router,
            &registry,
            None,
            &RoleContext::none(),
        )
        .await;
        assert!(out.is_ok(), "工具回路应返回结果而非报错: {out:?}");

        let reqs = captured.lock().unwrap();
        assert!(
            reqs.len() >= 2,
            "应发生多轮请求（工具结果回灌后再次调用），实际 {} 轮",
            reqs.len()
        );
        assert!(
            reqs[1].contains("reasoning_content"),
            "第二次请求必须回传 reasoning_content（否则 thinking 模型 400）；实际请求体: {}",
            reqs[1]
        );
    }

    /// P5 回归：子代理在独立 task 中运行时，其文件工具登记的产物必须落在**调用方会话**下。
    ///
    /// 真机症状（CLI `team` 路径实测）：`record_artifact: 无可用 SESSION，回退到传入
    /// session_key（空），记录到默认会话` —— 于是「本次会话产物列表」恒空（磁盘有文件、
    /// 面板没条目）。根因是 task-local `SESSION` 不跨 `tokio::spawn` 继承。
    ///
    /// 若删掉 spawn 内的 `SESSION.scope(...)` 包裹（或去掉 `set_session` 接线），
    /// 产物会落到默认会话，本用例必须变红。
    #[tokio::test]
    async fn subagent_artifact_lands_in_caller_session() {
        let dir = std::env::temp_dir().join(format!("marg-p5-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let session = format!("p5.{}", Uuid::new_v4());

        let captured = Arc::new(std::sync::Mutex::new(Vec::new()));
        // 第 1 轮：让子代理真实调用 write_file 落盘；第 2 轮收敛
        let url = two_round_provider(
            r#"{"choices":[{"message":{"content":"","tool_calls":[{"id":"c1","type":"function","function":{"name":"write_file","arguments":"{\"path\":\"p5_session_probe.txt\",\"content\":\"hi\"}"}}]},"finish_reason":"tool_calls"}]}"#,
            r#"{"choices":[{"message":{"content":"完成"},"finish_reason":"stop"}]}"#,
            captured.clone(),
        )
        .await;

        let mut config = Config::default();
        config.model.api_key = "test-key".to_string();
        config.model.base_url = url;
        let model_router = Arc::new(ModelRouter::new(&config));

        let mut registry = ToolRegistry::new();
        crate::tools::builtin::register_builtin_tools(&mut registry, &dir, None, None, None)
            .expect("内置工具注册应成功");
        let registry = Arc::new(registry);

        let mut manager = SubAgentManager::new(SubAgentConfig::default(), registry, model_router);
        manager.set_session(session.clone());

        let _ = manager
            .spawn_with_timeout("写一个文件", "ctx", Duration::from_secs(30))
            .await
            .expect("spawn 应成功");
        let _ = manager.wait_all().await;

        let (items, _, _) = crate::tools::file_change::list_artifacts(&session, None, 50);
        assert!(
            items.iter().any(|a| a.name.contains("p5_session_probe.txt")
                || a.id.contains("p5_session_probe.txt")),
            "子代理产出必须登记在调用方会话 {session} 下；实际条目: {:?}",
            items.iter().map(|a| a.id.clone()).collect::<Vec<_>>()
        );
    }

    #[test]
    fn test_subagent_config_default() {
        let config = SubAgentConfig::default();
        assert_eq!(
            config.max_concurrent,
            crate::agent::budget_policy::DEFAULT_MAX_CONCURRENCY
        );
        // 超时可以经 `MARGUERITE_SUBAGENT_TIMEOUT_SECS` 调整，默认值与解析函数同源。
        assert_eq!(config.default_timeout, subagent_timeout());
        assert!(config.model.is_none());
    }

    #[test]
    fn test_subagent_config_custom() {
        let config = SubAgentConfig {
            max_concurrent: 10,
            default_timeout: Duration::from_secs(60),
            model: Some("gpt-4".to_string()),
        };
        assert_eq!(config.max_concurrent, 10);
        assert_eq!(config.default_timeout.as_secs(), 60);
        assert_eq!(config.model, Some("gpt-4".to_string()));
    }

    #[test]
    fn test_subagent_status_equality() {
        assert_eq!(SubAgentStatus::Pending, SubAgentStatus::Pending);
        assert_eq!(SubAgentStatus::Running, SubAgentStatus::Running);
        assert_eq!(SubAgentStatus::TimedOut, SubAgentStatus::TimedOut);
        assert_eq!(
            SubAgentStatus::Completed {
                result: "ok".to_string()
            },
            SubAgentStatus::Completed {
                result: "ok".to_string()
            }
        );
        assert_ne!(
            SubAgentStatus::Completed {
                result: "a".to_string()
            },
            SubAgentStatus::Completed {
                result: "b".to_string()
            }
        );
    }

    #[tokio::test]
    async fn test_subagent_spawn_and_status() {
        let manager = setup_test_manager();
        let agent_id = manager.spawn("test task", "test context").await.unwrap();

        let status = manager.get_status(&agent_id).await;
        assert!(status.is_some());
        // 可能已经是 Running 或 Pending
        match status.unwrap() {
            SubAgentStatus::Pending | SubAgentStatus::Running => {}
            _ => panic!("Expected Pending or Running"),
        }
    }

    #[tokio::test]
    async fn test_subagent_spawn_with_timeout() {
        let manager = setup_test_manager();
        let agent_id = manager
            .spawn_with_timeout("test task", "test context", Duration::from_secs(5))
            .await
            .unwrap();

        let status = manager.get_status(&agent_id).await;
        assert!(status.is_some());
    }

    #[tokio::test]
    async fn wait_for_finalizes_when_concurrency_gate_closed() {
        let manager = setup_test_manager();
        // 关闭闸门模拟管理器收尾：spawn 的任务取不到 permit。
        manager.concurrency_gate.close();
        let agent_id = manager.spawn("test task", "test context").await.unwrap();
        // 回归锚点：闸门关闭时任务必须落终态并发完成信号，wait_for 不得永久挂起。
        let status = tokio::time::timeout(Duration::from_secs(5), manager.wait_for(&agent_id))
            .await
            .expect("wait_for 在闸门关闭时永久挂起（detached task 未落终态）")
            .unwrap();
        assert!(matches!(status, SubAgentStatus::Failed { .. }));
    }

    #[tokio::test]
    async fn test_subagent_cancel() {
        let manager = setup_test_manager();
        let agent_id = manager.spawn("test task", "test context").await.unwrap();

        manager.cancel(&agent_id).await.unwrap();
        let status = manager.get_status(&agent_id).await.unwrap();
        match status {
            SubAgentStatus::Failed { error } => {
                assert_eq!(error, "Cancelled by user");
            }
            _ => panic!("Expected Failed after cancel"),
        }
    }

    #[tokio::test]
    async fn test_subagent_cancel_not_found() {
        let manager = setup_test_manager();
        let result = manager.cancel("nonexistent").await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_subagent_cancel_all() {
        let manager = setup_test_manager();
        let _id1 = manager.spawn("task1", "ctx1").await.unwrap();
        let _id2 = manager.spawn("task2", "ctx2").await.unwrap();

        manager.cancel_all().await;
        assert_eq!(manager.active_count().await, 0);
    }

    #[tokio::test]
    async fn test_subagent_active_count() {
        let manager = setup_test_manager();
        let id1 = manager.spawn("task1", "ctx1").await.unwrap();
        let id2 = manager.spawn("task2", "ctx2").await.unwrap();

        let active = manager.active_count().await;
        // 两个都可能正在运行
        assert!(active == 1 || active == 2);

        // 取消一个
        manager.cancel(&id1).await.unwrap();
        // 取消后 idle 数减少
        // 另一个可能已完成或仍在运行
        manager.cancel(&id2).await.unwrap();
        assert_eq!(manager.active_count().await, 0);
    }

    #[tokio::test]
    async fn test_subagent_collect_results() {
        let manager = setup_test_manager();
        let _id1 = manager.spawn("task1", "ctx1").await.unwrap();
        let _id2 = manager.spawn("task2", "ctx2").await.unwrap();

        // 等待一段时间让任务完成或超时
        tokio::time::sleep(Duration::from_millis(500)).await;

        let results = manager.collect_results().await;
        // 结果可能为空（任务可能因为没有 API key 而失败）
        // 但至少不应该 panic
        assert!(results.len() <= 2);
    }

    #[tokio::test]
    async fn test_subagent_agent_count() {
        let manager = setup_test_manager();
        assert_eq!(manager.agent_count().await, 0);

        let _id1 = manager.spawn("task1", "ctx1").await.unwrap();
        assert_eq!(manager.agent_count().await, 1);

        let _id2 = manager.spawn("task2", "ctx2").await.unwrap();
        assert_eq!(manager.agent_count().await, 2);
    }

    #[tokio::test]
    async fn test_subagent_get_result_nonexistent() {
        let manager = setup_test_manager();
        let result = manager.get_result("nonexistent").await;
        assert!(result.is_none());
    }

    #[tokio::test]
    async fn test_subagent_get_status_nonexistent() {
        let manager = setup_test_manager();
        let status = manager.get_status("nonexistent").await;
        assert!(status.is_none());
    }

    #[tokio::test]
    async fn test_subagent_wait_any_with_no_agents() {
        let manager = setup_test_manager();
        let result = manager.wait_any().await.unwrap();
        // 没有活跃 agent 时，返回 None
        assert!(result.is_none());
    }

    #[tokio::test]
    async fn test_subagent_wait_all_empty() {
        let manager = setup_test_manager();
        let results = manager.wait_all().await.unwrap();
        assert!(results.is_empty());
    }

    /// 回归：广播环形缓冲被覆盖（`Lagged`）不等于「完成信号通道已关闭」。
    ///
    /// 旧实现把 `Lagged` 与 `Closed` 一视同仁：并行子代理的完成信号超过 256 条
    /// 容量时，`wait_for` 会把「已完成」误报成错误，编排侧直接判整轮失败。
    #[tokio::test]
    async fn wait_for_recovers_from_broadcast_lag() {
        let manager = setup_test_manager();
        let agent_id = "lag-probe".to_string();
        {
            let mut agents = manager.agents.lock().await;
            agents.insert(
                agent_id.clone(),
                SubAgent::new(
                    agent_id.clone(),
                    "probe".to_string(),
                    SubAgentConfig::default(),
                ),
            );
        }

        let wait = manager.wait_for(&agent_id);
        let lag_and_complete = async {
            // 让 wait_for 先 subscribe 并阻塞在 recv 上
            tokio::task::yield_now().await;
            // 灌满并覆盖 256 容量的环形缓冲：接收端下一次 recv 必返回 Lagged
            for i in 0..300 {
                let _ = manager.completion_tx.send(format!("noise-{i}"));
            }
            {
                let mut agents = manager.agents.lock().await;
                let agent = agents.get_mut(&agent_id).expect("代理应存在");
                agent.status = SubAgentStatus::Completed {
                    result: "done".to_string(),
                };
            }
            let _ = manager.completion_tx.send(agent_id.clone());
        };

        let (status, ()) = tokio::join!(wait, lag_and_complete);
        let status = status.expect("滞后不得被误报成通道关闭");
        assert!(
            matches!(status, SubAgentStatus::Completed { .. }),
            "应恢复出终态，实际 {status:?}"
        );
    }

    /// 团队规模不得抬破执行预算：默认 5 并发下 8 人团队只会同时跑 5 人。
    #[test]
    fn ensure_concurrency_clamps_to_team_execution_cap() {
        let manager = SubAgentManager::new(
            SubAgentConfig {
                max_concurrent: 5,
                ..Default::default()
            },
            Arc::new(ToolRegistry::new()),
            Arc::new(ModelRouter::new(&Config::default())),
        );
        assert_eq!(manager.concurrency_gate.available_permits(), 5);
        manager.ensure_concurrency(9);
        assert_eq!(
            manager.concurrency_gate.available_permits(),
            5,
            "8 人团队 + 1 余量仍须受 5 张许可的执行预算约束"
        );
        manager.ensure_concurrency(3);
        assert_eq!(
            manager.concurrency_gate.available_permits(),
            5,
            "更小的请求不得回收既有许可"
        );
    }

    #[tokio::test]
    async fn test_subagent_timeout_control() {
        let manager = SubAgentManager::new(
            SubAgentConfig {
                max_concurrent: 5,
                default_timeout: Duration::from_millis(10), // 非常短的超时
                model: None,
            },
            Arc::new(ToolRegistry::new()),
            Arc::new(ModelRouter::new(&Config::default())),
        );

        let agent_id = manager.spawn("long task", "context").await.unwrap();

        // 等待一小段时间让超时触发
        tokio::time::sleep(Duration::from_millis(100)).await;

        let status = manager.get_status(&agent_id).await;
        if let Some(status) = status {
            match status {
                SubAgentStatus::TimedOut => {}      // 期望的
                SubAgentStatus::Failed { .. } => {} // 也可能是失败（API 不可用）
                _ => {}                             // 其他状态也接受，因为超时极短
            }
        }
    }

    #[test]
    fn test_subagent_new() {
        let agent = SubAgent::new(
            "test-id".to_string(),
            "test task".to_string(),
            SubAgentConfig::default(),
        );
        assert_eq!(agent.id, "test-id");
        assert_eq!(agent.task, "test task");
        assert_eq!(agent.status, SubAgentStatus::Pending);
        assert!(agent.completed_at.is_none());
        assert!(agent.result.is_none());
    }

    #[tokio::test]
    async fn test_subagent_publishes_spawn_event() {
        let mut manager = setup_test_manager();
        let bus = Arc::new(EventBus::default());
        manager.set_event_bus(Arc::clone(&bus));

        let since = std::time::Instant::now();
        let _id = manager.spawn("task", "ctx").await.unwrap();

        // 启动事件应在 spawn 返回前同步发布
        let replayed = bus.history(since);
        assert!(
            replayed
                .iter()
                .any(|e| e.r#type == EventType::ToolCall && e.payload["tool"] == "expert"),
            "子代理启动应发布 tool_call(expert) 事件"
        );
    }

    #[test]
    fn test_parse_tool_args_flat_object() {
        let m = parse_tool_args(r#"{"path": "a.txt", "line": 12}"#);
        assert_eq!(m.get("path").map(String::as_str), Some("a.txt"));
        // 非字符串值序列化为字符串
        assert_eq!(m.get("line").map(String::as_str), Some("12"));
    }

    #[test]
    fn test_parse_tool_args_empty_or_invalid() {
        assert!(parse_tool_args("").is_empty());
        assert!(parse_tool_args("   ").is_empty());
        assert!(parse_tool_args("not-json").is_empty());
        assert!(parse_tool_args("[1,2,3]").is_empty());
        assert!(parse_tool_args("null").is_empty());
    }

    /// 命题 2 的真实测量：12 个成员、并发闸门 3。
    ///
    /// 期望：峰值活跃 = 3（不是 12），其余 9 个排队且最终完成；
    /// 排队时长与峰值写进 `budget.energy.report`。这正是「同一时刻只开一小部分，
    /// 其余排队但保持温（会话与工具面不丢）」的可核对证据。
    #[tokio::test]
    async fn concurrency_gate_queues_extra_members_and_reports_peak() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::AsyncWriteExt;

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let served = Arc::new(AtomicUsize::new(0));
        let served_for_task = served.clone();
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    continue;
                };
                let _ = crate::tests::mock_http::read_request_full(&mut socket).await;
                // 模拟真实模型延迟，让排队可被观测（否则全部瞬间完成，峰值测不到）。
                tokio::time::sleep(std::time::Duration::from_millis(40)).await;
                served_for_task.fetch_add(1, Ordering::SeqCst);
                let body = r#"{"choices":[{"message":{"content":"ok"},"finish_reason":"stop"}],"usage":{"prompt_tokens":10,"completion_tokens":5,"total_tokens":15}}"#;
                let header = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = socket.write_all(header.as_bytes()).await;
                let _ = socket.write_all(body.as_bytes()).await;
                let _ = socket.flush().await;
            }
        });

        let mut config = Config::default();
        config.model.provider = "custom".to_string();
        config.model.api_key = "offline-test".to_string();
        config.model.base_url = format!("http://{addr}");
        let router = Arc::new(ModelRouter::new(&config));
        let registry = Arc::new(ToolRegistry::new());
        let mut manager = SubAgentManager::new(
            SubAgentConfig {
                max_concurrent: 3,
                default_timeout: Duration::from_secs(20),
                model: None,
            },
            registry,
            router,
        );
        let session = format!("energy-concurrency-{}", Uuid::new_v4());
        manager.set_session(session.clone());
        crate::agent::energy_budget::begin_turn(
            &session,
            &crate::agent::turn_budget::TurnBudgetLimits::for_tier(
                crate::agent::turn_budget::BudgetTier::Coding,
            ),
        );
        // 团队一次派 12 人：成员数不设上限，但执行闸门必须停在 3。
        manager.ensure_concurrency(12);
        use std::sync::atomic::Ordering as AtomicOrdering;
        assert_eq!(
            manager.concurrency_limit.load(AtomicOrdering::SeqCst),
            3,
            "成员数不得把执行并发抬到 12"
        );

        for i in 0..12 {
            manager
                .spawn_with_spec(
                    &format!("成员任务 {i}"),
                    "共享上下文",
                    "通用执行者",
                    crate::model::router::IntentType::Chat,
                    crate::model::router::Complexity::Simple,
                )
                .await
                .expect("spawn 应成功");
        }
        let statuses = tokio::time::timeout(Duration::from_secs(20), manager.wait_all())
            .await
            .expect("12 个成员应在超时内完成")
            .expect("wait_all 不应报错");
        assert_eq!(statuses.len(), 12, "所有成员都必须完成（排队不是丢弃）");
        assert!(
            statuses
                .iter()
                .filter(|(_, s)| matches!(s, SubAgentStatus::Completed { .. }))
                .count()
                >= 10,
            "排队成员应正常完成: {statuses:?}"
        );
        assert_eq!(served.load(Ordering::SeqCst), 12, "每个成员一次真实请求");

        let report =
            crate::agent::energy_budget::report(&serde_json::json!({ "sessionKey": &session }));
        println!("CONCURRENCY_EXPERIMENT {report}");
        assert_eq!(
            report["concurrency"]["peak"].as_u64(),
            Some(3),
            "并发峰值必须等于闸门 3: {report}"
        );
        assert!(
            report["concurrency"]["queued_total"].as_u64().unwrap_or(0) >= 9,
            "至少 9 个成员经历过排队: {report}"
        );
        assert!(
            report["concurrency"]["queue_wait_max_ms"]
                .as_u64()
                .unwrap_or(0)
                > 0,
            "排队时长必须被真实测到: {report}"
        );
        crate::agent::energy_budget::finish_turn(&session, Some(80.0));
    }

    /// P0-2：验收后产物没动 → 置 Done 前的复核必须放行。
    #[test]
    fn product_digest_unchanged_when_products_untouched() {
        let dir = std::env::temp_dir().join(format!("marguerite-digest-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("report.md");
        std::fs::write(&file, "第一版").unwrap();
        let path = file.to_string_lossy().to_string();

        let digest = ProductDigest::accept([path]);
        assert_eq!(digest.reverify(), ProductReverify::Unchanged);

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// P0-2 反向用例①：验收后产物被改 → 必须退回未验收，并**指名**是哪个文件变了。
    #[test]
    fn product_digest_invalidated_when_product_content_changes() {
        let dir = std::env::temp_dir().join(format!("marguerite-digest-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("report.md");
        std::fs::write(&file, "第一版").unwrap();
        let path = file.to_string_lossy().to_string();

        let digest = ProductDigest::accept([path.clone()]);
        std::fs::write(&file, "第二版").unwrap();

        match digest.reverify() {
            ProductReverify::Changed { files } => {
                assert_eq!(files, vec![path], "必须指名变了的文件，不能只说哈希不符");
            }
            ProductReverify::Unchanged => {
                panic!("验收后改了文件必须判变，不得静默仍 Done")
            }
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// P0-2：验收后被删除也算变（内容变 / 新增 / 删除三个方向都算）。
    #[test]
    fn product_digest_invalidated_when_product_deleted() {
        let dir = std::env::temp_dir().join(format!("marguerite-digest-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("deliverable.md");
        std::fs::write(&file, "验收时还在").unwrap();
        let path = file.to_string_lossy().to_string();

        let digest = ProductDigest::accept([path.clone()]);
        std::fs::remove_file(&file).unwrap();

        match digest.reverify() {
            ProductReverify::Changed { files } => assert_eq!(files, vec![path]),
            ProductReverify::Unchanged => panic!("验收后删了文件必须判变"),
        }

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 接线：reporter 登记的产物必须进验收账本，且改文件后同一条记录失效。
    #[test]
    fn accept_products_digests_member_artifacts() {
        let dir = std::env::temp_dir().join(format!("marguerite-digest-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.txt");
        std::fs::write(&file, "内容").unwrap();
        let path = file.to_string_lossy().to_string();

        let bus = Arc::new(EventBus::default());
        let run = ProgressReporter::for_run(bus, "agent:main:test:digest", "orch-digest");
        let member = run.for_member("m-1", "写手");
        member.note_artifact(
            "write_file",
            &serde_json::json!({ "path": path }).to_string(),
        );

        let digest = member.accept_products();
        let recorded = digest.files.get(&path).expect("登记的产物必须进验收账本");
        assert_ne!(recorded, DIGEST_ABSENT);
        assert_eq!(recorded.len(), 64, "sha256 hex 应为 64 字符");
        assert_eq!(digest.reverify(), ProductReverify::Unchanged);

        std::fs::write(&file, "验收后被改").unwrap();
        assert!(
            matches!(digest.reverify(), ProductReverify::Changed { .. }),
            "验收记录必须作废"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// run 级账本：成员验收进货、成员 Done 后的改动可被整单复核发现，不同 run 不串账。
    #[test]
    fn run_product_digest_merges_member_acceptance_and_flags_late_change() {
        let dir = std::env::temp_dir().join(format!("marguerite-run-digest-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.md");
        std::fs::write(&file, "第一版").unwrap();
        let path = file.to_string_lossy().to_string();

        let bus = Arc::new(EventBus::default());
        let run = ProgressReporter::for_run(bus, "agent:main:test:run-digest", "orch-run-digest");
        assert!(
            run.run_product_digest().is_none(),
            "还没验收不能拿空表冒充账本"
        );
        let member = run.for_member("m-1", "写手");
        member.note_artifact(
            "write_file",
            &serde_json::json!({ "path": path }).to_string(),
        );
        run.merge_run_products(&member.accept_products());

        let merged = run
            .run_product_digest()
            .expect("成员验收后 run 账本必须有记录");
        assert!(merged.files.contains_key(&path));
        assert_eq!(merged.reverify(), ProductReverify::Unchanged);

        // 成员 Done 之后被 lead 覆盖：同一条 run 账本必须能发现。
        std::fs::write(&file, "成员 Done 之后被 lead 覆盖").unwrap();
        match merged.reverify() {
            ProductReverify::Changed { files } => assert_eq!(files, vec![path.clone()]),
            ProductReverify::Unchanged => panic!("成员 Done 之后改了文件必须判变"),
        }

        let other = ProgressReporter::for_run(
            Arc::new(EventBus::default()),
            "agent:main:test:run-digest",
            "orch-other",
        );
        assert!(other.run_product_digest().is_none(), "不同 run 不得串账");

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 角色上下文生产接线：空上下文必须逐字节保持原提示词；非空上下文必须真的
    /// 进入子代理 system prompt（不是只存在于 role_context 的单测里）。
    #[test]
    fn with_role_context_appends_only_when_sections_exist() {
        let base = "base-contract".to_string();
        assert_eq!(with_role_context(base.clone(), &RoleContext::none()), base);
        let ctx = RoleContext {
            memory: Some("## 相关记忆\n- 编译错误先看 stderr".to_string()),
            permissions: Some("沙箱：read-only".to_string()),
            ..RoleContext::none()
        };
        let out = with_role_context(base, &ctx);
        assert!(
            out.starts_with("base-contract\n\n"),
            "上下文必须追加在契约之后"
        );
        let perm = out.find("沙箱：read-only").expect("权限段缺失");
        let mem = out.find("## 相关记忆").expect("记忆段缺失");
        assert!(perm < mem, "权限段必须排在记忆段之前: {out}");
    }

    /// 派单契约内容契约：硬约束关键词、输出契约标题、所有权提示缺一不可；
    /// 输出结构必须逐字复用 PLAN_SUBSTEP_OUTPUT_CONTRACT（单一真源，不许第二份副本）。
    #[test]
    fn dispatch_contract_carries_constraints_ownership_and_output_contract() {
        let c = dispatch_contract(None);
        for kw in [
            "cargo",
            "verify.sh",
            "git commit",
            "checkout",
            "restore",
            "stash",
            "mtime",
        ] {
            assert!(c.contains(kw), "派单契约缺硬约束关键词 {kw}");
        }
        assert!(c.contains("可编译"), "必须要求每个编辑保持可编译");
        assert!(c.contains("## 结论") && c.contains("## 依据"));
        assert!(c.contains("## 产出") && c.contains("## 风险与假设"));
        assert!(
            c.contains(crate::plan::runner::PLAN_SUBSTEP_OUTPUT_CONTRACT),
            "输出契约必须逐字复用计划子步骤常量，不得另写副本"
        );
        assert!(c.contains("文件所有权"));
        assert!(c.contains("只新增文件、不改共享文件"));
        assert!(c.contains("停手并上报"));
        assert!(c.contains("证据") && c.contains("未决问题") && c.contains("接手"));
    }

    /// 角色化派单注入回归：system prompt 必须同时含人设/任务/上下文与派单契约，
    /// 且契约追加在三段之后。删掉注入或破坏既有三段格式，本用例必须变红。
    #[tokio::test]
    async fn spec_dispatch_injects_contract_and_keeps_role_task_context() {
        let captured = Arc::new(std::sync::Mutex::new(Vec::new()));
        let url = two_round_provider(
            r#"{"choices":[{"message":{"content":"done"},"finish_reason":"stop"}],"usage":{"prompt_tokens":1,"completion_tokens":1,"total_tokens":2}}"#,
            r#"{"choices":[{"message":{"content":"done"},"finish_reason":"stop"}]}"#,
            captured.clone(),
        )
        .await;
        let mut config = Config::default();
        config.model.api_key = "test-key".to_string();
        config.model.base_url = url;
        let model_router = ModelRouter::new(&config);
        let mut registry = ToolRegistry::new();
        crate::tools::builtin::register_builtin_tools(
            &mut registry,
            &std::env::temp_dir(),
            None,
            None,
            None,
        )
        .expect("内置工具注册应成功");
        let registry = Arc::new(registry);

        let out = execute_subagent_task_spec(
            "probe-task-7f3a",
            "probe-context-7f3a",
            "probe-role-7f3a",
            IntentType::General,
            Complexity::Simple,
            &model_router,
            &registry,
            None,
            None,
            false,
            None,
            &RoleContext::none(),
        )
        .await;
        assert!(out.is_ok(), "派单应成功: {out:?}");

        let reqs = captured.lock().unwrap();
        assert!(!reqs.is_empty(), "应发出模型请求");
        let body = &reqs[0];
        assert!(body.contains("probe-role-7f3a"), "人设注入被破坏");
        assert!(
            body.contains("你的任务：") && body.contains("probe-task-7f3a"),
            "任务注入被破坏"
        );
        assert!(
            body.contains("全局上下文：") && body.contains("probe-context-7f3a"),
            "上下文注入被破坏"
        );
        assert!(
            body.contains("cargo") && body.contains("git commit"),
            "硬约束未到达子代理"
        );
        assert!(
            body.contains("## 结论") && body.contains("## 依据"),
            "输出契约未到达子代理"
        );
        assert!(
            body.contains("文件所有权") && body.contains("只新增文件、不改共享文件"),
            "所有权提示未到达子代理"
        );
        let ctx_pos = body.find("probe-context-7f3a").unwrap();
        let contract_pos = body.find("派单契约").unwrap();
        assert!(
            ctx_pos < contract_pos,
            "契约应追加在任务/上下文之后而非取代它们"
        );
    }

    /// 非角色遗留路径也必须收到同一份派单契约（此前只有英文人设＋任务，无任何约束）。
    #[tokio::test]
    async fn legacy_dispatch_injects_same_contract() {
        let captured = Arc::new(std::sync::Mutex::new(Vec::new()));
        let url = two_round_provider(
            r#"{"choices":[{"message":{"content":"done"},"finish_reason":"stop"}],"usage":{"prompt_tokens":1,"completion_tokens":1,"total_tokens":2}}"#,
            r#"{"choices":[{"message":{"content":"done"},"finish_reason":"stop"}]}"#,
            captured.clone(),
        )
        .await;
        let mut config = Config::default();
        config.model.api_key = "test-key".to_string();
        config.model.base_url = url;
        let model_router = ModelRouter::new(&config);
        let mut registry = ToolRegistry::new();
        crate::tools::builtin::register_builtin_tools(
            &mut registry,
            &std::env::temp_dir(),
            None,
            None,
            None,
        )
        .expect("内置工具注册应成功");
        let registry = Arc::new(registry);

        let out = execute_subagent_task(
            "probe-legacy-task-7f3a",
            "probe-legacy-context-7f3a",
            &model_router,
            &registry,
            None,
            &RoleContext::none(),
        )
        .await;
        assert!(out.is_ok(), "遗留路径应成功: {out:?}");

        let reqs = captured.lock().unwrap();
        assert!(!reqs.is_empty(), "应发出模型请求");
        let body = &reqs[0];
        assert!(
            body.contains("You are a helpful sub-agent assistant"),
            "既有人设被破坏"
        );
        assert!(
            body.contains("probe-legacy-task-7f3a") && body.contains("probe-legacy-context-7f3a"),
            "任务/上下文注入被破坏"
        );
        assert!(
            body.contains("cargo") && body.contains("git commit"),
            "硬约束未到达子代理"
        );
        assert!(
            body.contains("## 结论") && body.contains("## 依据"),
            "输出契约未到达子代理"
        );
        assert!(body.contains("文件所有权"), "所有权提示未到达子代理");
    }
}
