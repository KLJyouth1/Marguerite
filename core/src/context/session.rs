//! 会话上下文台账与渐进压缩（B2 升级）
//!
//! 对齐 Web UI `session.event.compaction` / `contextPressure` 契约：
//! - 每个会话维护 (role, text, token 估算) 台账，落盘 `data_dir/context/<session>.json`
//! - [`context_status`] 返回 token 用量 / 预算 / 压缩次数 / 压缩质量
//! - 压缩采用 **4 层渐进**（对齐 Claude Code 的 折叠→微压缩→自动压缩 思想）：
//!   1. 压缩前折叠（[`snip_long`]）：超长工具结果/代码块保留头尾、省略中段；
//!   2. 结构化语义摘要：优先 LLM（[`build_summary_llm`] 按 目标/进展/决策/下一步/文件 维度
//!      生成），无 LLM / 失败时回退确定性规则（[`build_summary`]，零依赖可用）；
//!   3. 滑动窗口保留：最近 [`KEEP_RECENT_TURNS`] 轮原文 verbatim（head/tail 保护）；
//!   4. 预压缩快照 + 可回滚（[`ContextLedger::rollback`]），保证可追溯。
//! - 质量评估：`compression_ratio`（1 - 压缩后/压缩前 token）+ 摘要模式记录。

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::context::cache::SummaryCache;
use crate::context::compaction::{self, Occupancy, OfflineBackend, SectionKind};
use crate::context::compaction_policy::{CompactionPolicy, ResolvedCompaction, RetainBudget};
use crate::context::prefix_guard::PrefixPin;
use crate::events::{Envelope, EventBus, EventType};
use crate::model::llm::{LLMClient, LLMConfig, LLMProvider};
use crate::persistence::config::{CompactionConfig, Config, HandoffConfig};
use crate::types::Message;

/// 引擎默认上下文窗口（token）。
///
/// **单一真源**：`agent::turn_budget::context_window_tokens` 的兜底与
/// [`UNKNOWN_WINDOW_BUDGET`] 都从这里推导，避免同一个「窗口未知」在压缩层与
/// 回合层给出两个不同答案（历史缺陷：128K vs 64K，压缩永远赶不上回合掐断）。
pub const ENGINE_DEFAULT_WINDOW: u64 = crate::model::thinking::CONTEXT_WINDOW_DEFAULT as u64;

/// 回合 token 上限相对窗口的默认比例（与 `agent::turn_budget` 共用）。
pub const TURN_TOKEN_RATIO: f64 = 0.60;

/// 窗口未知时的压缩预算（token）。
///
/// **不变量**：`触发点(UNKNOWN_WINDOW_BUDGET) < 回合 token 上限`
/// 即 `预算 × COMPACT_RATIO(0.85) < ENGINE_DEFAULT_WINDOW × TURN_TOKEN_RATIO(0.60)`。
/// 若按常规 [`budget_for_window`] 的 3/4 推导（64K × 3/4 = 48K），触发点
/// 48K × 0.85 = 40.8K **大于** 回合上限 64K × 0.60 = 39.3K —— 这种口径分裂
/// 会让压缩还没到阈值，回合 token 预算先把本轮掐断。
/// 因此未知窗口取窗口的 2/3（43.7K）：触发 37.1K < 上限 39.3K，留出余量。
pub const UNKNOWN_WINDOW_BUDGET: u64 = ENGINE_DEFAULT_WINDOW * 2 / 3;
/// 压缩触发阈值（相对预算的比例）
pub const COMPACT_RATIO: f64 = 0.85;
/// 告警阈值
pub const WARN_RATIO: f64 = 0.80;
/// 压缩后保留的最近轮次（原文 verbatim）
pub const KEEP_RECENT_TURNS: usize = 8;
/// 压缩跳过低水位：仅当条目数不多**且**用量占比低于此值时，才判定「无多少可回收」并跳过。
///
/// 只看条目数（`entries.len() <= KEEP_RECENT_TURNS * 2`）会漏判少数几条巨大工具输出
/// （单条几十万 token）——它们会一直不压缩，直到撞上 provider 上下文窗口。因此结合
/// **真实 token 压力**判断：低占比才是真正的「短/轻」；高占比即使条目很少也必须压缩。
pub const COMPACT_SKIP_RATIO: f64 = 0.5;
/// 硬压缩上界：已有有效交接包、但用户继续在**同一会话**硬撑时，到这个窗口比例
/// 必须压缩（交接包不能替当前会话挡住 provider 窗口）。
pub const HARD_COMPACT_RATIO: f64 = 0.92;
/// 折叠保留头部字符数
const SNIP_HEAD: usize = 400;
/// 折叠保留尾部字符数
const SNIP_TAIL: usize = 200;

/// 一条上下文记录
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ContextEntry {
    pub role: String,
    pub text: String,
    pub tokens: u64,
    pub at_ms: u64,
}

/// 会话上下文（落盘结构）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionContext {
    pub session: String,
    pub entries: Vec<ContextEntry>,
    pub budget: u64,
    pub compaction_count: u32,
    pub last_compact_ms: Option<u64>,
    /// 最近一次压缩的结构化摘要（Markdown）
    pub summary: Option<String>,
    /// 最近一次压缩模式（"deterministic" | "llm"）
    pub last_mode: Option<String>,
    /// 最近一次压缩率（1 - 压缩后/压缩前 token）
    pub compression_ratio: Option<f64>,
    /// 可用预压缩快照数量（rollback 目标）
    pub snapshot_count: u32,
    /// 会话关联的项目根目录（跨重启持久化；None = 未绑定项目，属「最近」）
    pub project_path: Option<String>,
    /// 会话关联的全部项目目录（P2-9 多根；首项与 `project_path` 一致）。
    ///
    /// `#[serde(default)]` 兼容旧台账 JSON：缺字段 → 空 Vec，读取时回退
    /// `project_path` 单值（见 [`session_projects`]）。
    #[serde(default)]
    pub project_paths: Vec<String>,
    /// 流式生成中的「部分文本」（F1：turn 进行中增量持久化，
    /// 供前端切走再切回时恢复正在生成的消息占位，不丢流式文本）。
    #[serde(default)]
    pub partial_text: Option<String>,
    /// 非对话文本的 token 开销：**工具调用参数 + 工具输出**。
    ///
    /// `used_tokens()` 若只统计 user/assistant 聊天文本，工具密集的长任务会被
    /// 严重低估 → `ratio()` 偏低 → 压缩触发过晚 → 撞上 provider 上下文窗口（HTTP 400）。
    /// 这里**只累计 token 数、不保存原文**，保证落盘有界；`#[serde(default)]` 兼容
    /// 既有磁盘 JSON（缺该字段时反序列化为 0）。
    ///
    /// 口径边界（2026-10-30 核实，避免注释再次漂移）：这里的账只有一个来源——
    /// **工具文本真正进入模型上下文**（工具调用入参 + `Message::Tool.output`）。
    /// 写入点：
    /// - `agent::stream_loop`（真流式回路）、`agent::runtime`（非流式回路）与
    ///   `agent::multi_strategy`（多策略回路，不发事件，只能自记）—— 主路径，在
    ///   `Message::Tool` 入历史处同步记。**入参按原样**计；**输出**先经
    ///   `context::middle_truncate::truncate_for_context`（D11），记的是截断后文本，
    ///   与真正入历史的 `Message::Tool.output` 逐字节相同。被砍掉的原文进工具活动台账
    ///   与磁盘留底（`context::spool`），不在这个口径里；
    /// - `gateway::chat` 的事件桥与 `plan::runner` 的 `LedgerTap` —— 工具结果**兜底**
    ///   （引擎侧已按同一 `call_id` 记过则被幂等键跳过）；流式路径的**调用入参**
    ///   目前由事件桥记一次。
    ///
    /// **工具 schema 与系统提示不计**：它们是每轮恒定的基线，既不随对话增长、
    /// 也不由本台账的「累计」语义表达；若需要把它们纳入，应作为 `used_tokens()`
    /// 之外的独立基线项，而不是累加进这里。
    #[serde(default)]
    pub overhead_tokens: u64,
    /// 最近一次 provider 调用返回的**真实 token 总量**（prompt + completion）。
    ///
    /// 为什么需要它：`used_tokens()` 是启发式估算（CJK 1.6 token/字），且**不含**
    /// 每轮恒定的系统提示 / 工具 schema / 记忆召回 / 消息框架。真机实测同一会话
    /// 台账估算 1.5K，而 provider 返回的 `prompt_tokens` 已到 23K —— 上下文表显示
    /// 「65 / 65.5k (0%)」这种几乎为空的状态，用户完全看不到真实的窗口压力。
    /// provider 返回 usage 时把 `total_tokens` 记在这里，作为压力读数的**下界**。
    /// 0 = 尚未观测到；压缩后归零（压缩确实让上下文变小，旧的最大值必须作废）。
    #[serde(default)]
    pub provider_tokens: u64,
    /// 上述真实用量的观测时间（毫秒），供 UI/日志核对新鲜度。
    #[serde(default)]
    pub provider_tokens_at_ms: Option<u64>,
    /// 当前生效模型的**原始**上下文窗口（token）。0 = 从未设置。
    ///
    /// 为什么要单独存：`budget` 是 `window*3/4` 再 `clamp(32K, 1.5M)`
    /// （见 [`budget_for_window`]），**不可逆** —— 从预算反推出来的「窗口」是假的
    /// （128K 预算可能来自 170K 窗口，也可能来自 clamp 之后的 2M 窗口）。
    /// 而压力芯片显示的是 `已用 / 窗口`，必须用真值，否则百分比整体偏低、
    /// 用户永远看不到「即将压缩」。`#[serde(default)]` 兼容既有磁盘 JSON（缺 → 0）。
    #[serde(default)]
    pub context_window: u64,
    /// 最近一次压缩留下的**结构化交接状态**（M1 Task 4）。
    ///
    /// 旧台账缺此键 ⇒ `None`；前端按 `source_gaps` 显示「未知」而不是 0
    /// （见 `context::compact_state` 的设计红线）。
    #[serde(default)]
    pub compact_state: Option<crate::context::compact_state::CompactState>,
}

impl SessionContext {
    fn new(session: &str) -> Self {
        Self {
            session: session.to_string(),
            entries: Vec::new(),
            budget: UNKNOWN_WINDOW_BUDGET,
            compaction_count: 0,
            last_compact_ms: None,
            summary: None,
            last_mode: None,
            compression_ratio: None,
            snapshot_count: 0,
            project_path: None,
            project_paths: Vec::new(),
            partial_text: None,
            overhead_tokens: 0,
            provider_tokens: 0,
            provider_tokens_at_ms: None,
            context_window: 0,
            compact_state: None,
        }
    }

    /// 绑定/更新项目根目录
    fn set_project(&mut self, project: &str) {
        if self.project_path.as_deref() != Some(project) {
            self.project_path = Some(project.to_string());
        }
    }

    /// 绑定会话的全部项目目录（P2-9 多根）：去重保序，首个同步为 `project_path`。
    /// 空列表视为无操作——不得把已有归属清空。
    fn set_projects(&mut self, projects: &[String]) {
        let normalized = normalize_projects(projects);
        if normalized.is_empty() {
            return;
        }
        self.project_path = normalized.first().cloned();
        self.project_paths = normalized;
    }

    /// 读取项目目录集合：`project_paths` 优先（去重保序），空则回退旧字段
    /// `project_path` 单值；都空 → 空 Vec。
    fn projects(&self) -> Vec<String> {
        projects_of(&self.project_paths, self.project_path.as_deref())
    }

    /// 当前 token 用量（对话条目 + 非对话开销）
    pub fn used_tokens(&self) -> u64 {
        self.entries.iter().map(|e| e.tokens).sum::<u64>() + self.overhead_tokens
    }

    /// 上下文压力 token 数：本地估算与 provider 真实用量的**较大者**。
    ///
    /// **单一真源**：`ratio()`、[`effective_compaction_with`] 的触发判断、以及
    /// `context::pressure` 的展示都必须用它。历史缺陷：芯片口径用
    /// `max(used, provider)`，而 `ratio()` 只算 `used_tokens` —— 同一会话在界面上
    /// 显示 100%，自动压缩却认为用量很低，于是一路撑到 provider 400。
    pub fn pressure_tokens(&self) -> u64 {
        self.used_tokens().max(self.provider_tokens)
    }

    /// 当前预算是否来自**估算兜底**（模型档案没给出可信窗口）。
    ///
    /// 判据就是 `context_window == 0`：0 在本台账里始终表示「窗口未知」
    /// （见 [`Self::context_window`] 的不可逆说明），此时 `budget` 是
    /// [`budget_for_window`] 按 [`UNKNOWN_WINDOW_BUDGET`] 推出的估算值。
    /// 之所以不另设 bool 字段：磁盘上已有这个唯一判据，多存一份就可能与它不一致。
    pub fn window_estimated(&self) -> bool {
        self.context_window == 0
    }

    /// 用量占比（0-1，预算口径；分子与触发判断同源，见 [`Self::pressure_tokens`]）。
    pub fn ratio(&self) -> f64 {
        if self.budget == 0 {
            return 0.0;
        }
        self.pressure_tokens() as f64 / self.budget as f64
    }
}

/// 会话上下文台账（进程单例 + 落盘）
pub struct ContextLedger {
    dir: std::path::PathBuf,
    sessions: HashMap<String, SessionContext>,
    /// 每会话最近记账过的工具文本幂等键（**仅内存**，不落盘）。
    ///
    /// 同一工具结果可能被两条路径看到：引擎侧（文本真正写进 `Message::Tool` 时）
    /// 与网关事件桥（`ToolResult` 事件回流兜底）。谁先记都行，但只能记一次 ——
    /// 这里按 `call_id`（缺 id 时按「工具名 + 内容 hash」）去重。
    recent_tool_keys: HashMap<String, RecentToolKeys>,
    /// 每会话上一次把流式 `partial_text` **落盘**的时刻（**仅内存**，不落盘）。
    ///
    /// 为什么需要它：台账是「整份 JSON 原子重写」，而 `partial_text` 是累积串 ——
    /// 每个流式帧都落盘 ⇒ 单轮写入字节数随回复长度**平方增长**（与 Codex 烧 SSD
    /// 那批 issue 同形的缺陷，见 `docs/plans/2026-10-30-0.2.19-formal-release-plan.md` W-A）。
    ///
    /// 拆开两个口径：**内存永远即时**（`partial_text()` 读到最新帧，切走再切回不落后），
    /// **磁盘限流**（同一会话两次落盘间隔 ≥ `PARTIAL_FLUSH_INTERVAL_MS`）。
    /// 代价是有意的：进程崩溃最多丢一个窗口内的部分文本，而**已提交的 entries 不受影响**
    /// —— 部分文本只是「这一轮还没说完的话」的恢复态，不是历史。
    partial_flushed_at: HashMap<String, u64>,
    /// 最近一次压缩因预压缩快照写失败而中止的错误（按会话隔离）。
    compact_errors: HashMap<String, String>,
    /// 整档落盘次数（**只在测试里存在**）。
    ///
    /// W1 的回归网要按「一轮对话把整份台账重写了多少次」下断言，而 `io_report` 的计数是
    /// **进程级**的 —— libtest 并发跑，别的用例会污染它。所以记在实例上，口径见
    /// `tests::streaming_frames_do_not_rewrite_the_ledger_once_per_frame`。
    #[cfg(test)]
    persist_calls: std::cell::Cell<usize>,
    /// 累计落盘字节（同样只在测试里存在，口径见 [`Self::persist_calls`]）。
    #[cfg(test)]
    persist_bytes: std::cell::Cell<u64>,
}

/// 流式 `partial_text` 两次落盘之间的最小间隔（毫秒）。
///
/// 1 s 是「恢复体验」与「写入量」的折中：切走再切回最多丢 1 s 内的增量，
/// 而一轮回复的落盘次数从「帧数」降到「秒数」。
/// `pub(crate)`：这两个数要随 `system.health` 的 `io` 段下发（W7），
/// 面板显示的预算/节流必须取自同一处定义，不能各写一份字面量。
pub(crate) const PARTIAL_FLUSH_INTERVAL_MS: u64 = 1_000;

/// 台账目录的总字节预算（W4，256 MB）。
///
/// 本机活跃台账实测 7–32 KB ⇒ 这个预算够放上千个会话，正常使用永远碰不到；
/// 它挡的是「几年不删、会话无限累积」那种必然会发生的增长。
pub(crate) const CONTEXT_DIR_BUDGET_BYTES: u64 = 256 * 1024 * 1024;

/// 台账目录的字节预算回收。单独成一个函数，是为了让用例能用**小预算**驱动它 ——
/// 生产预算 256 MB，测试不能真造 256 MB 的文件。
///
/// 口径与 [`crate::observability::rotation::prune_dir_matching_to_budget`] 一致：
/// 只动 `.json` 台账、**排除** `*.corrupt-*.json`（损坏隔离件是唯一恢复凭据）、
/// mtime 最新的一份永不删。
fn prune_ledger_dir(
    dir: &std::path::Path,
    budget: u64,
) -> std::io::Result<Vec<std::path::PathBuf>> {
    crate::observability::rotation::prune_dir_matching_to_budget(dir, budget, &|name| {
        name.ends_with(".json") && !name.contains(".corrupt-")
    })
}

/// 每会话保留的幂等键上限（超出按 FIFO 淘汰，内存有界）。
const RECENT_TOOL_KEYS_MAX: usize = 512;

/// 有界的幂等键集合（FIFO 淘汰）。
#[derive(Default)]
struct RecentToolKeys {
    order: VecDeque<String>,
    set: HashSet<String>,
}

impl RecentToolKeys {
    fn contains(&self, key: &str) -> bool {
        self.set.contains(key)
    }

    fn insert(&mut self, key: String) {
        if self.set.insert(key.clone()) {
            self.order.push_back(key);
            while self.order.len() > RECENT_TOOL_KEYS_MAX {
                if let Some(old) = self.order.pop_front() {
                    self.set.remove(&old);
                }
            }
        }
    }
}

/// 会话键 → 台账文件名（**单射**编码）。
///
/// 把每个非 `[A-Za-z0-9._-]` 字符一律替换为 `_` 会让 `web:1` 与 `web_1`
/// 落到同一份文件 —— 后写者覆盖前者的上下文、项目归属与压缩快照，读回时还可能
/// 拿到**另一个会话**的历史（静默串会话）。因此把非法字符按 UTF-8 字节转义成
/// `%XX`（`%` 自身也转义），不同键绝不共用一个文件。
fn safe_session_file_name(session: &str) -> String {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out = String::with_capacity(session.len());
    for ch in session.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
            out.push(ch);
        } else {
            let mut buf = [0u8; 4];
            for byte in ch.encode_utf8(&mut buf).bytes() {
                out.push('%');
                out.push(HEX[(byte >> 4) as usize] as char);
                out.push(HEX[(byte & 0x0f) as usize] as char);
            }
        }
    }
    out
}

/// 旧版文件名（仅供读取迁移前的台账，不再用于写入）。
fn legacy_session_file_name(session: &str) -> String {
    session
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

impl ContextLedger {
    fn new(data_dir: &std::path::Path) -> Self {
        let dir = data_dir.join("context");
        let _ = std::fs::create_dir_all(&dir);
        // W4（2026-10-30）：目录级字节预算。
        // 仅有「每份 8192 条」的**条数**封顶时，总量 = 会话数 × 每份大小，
        // 完全没有上界 —— 几百个不活跃会话就能把 `~/.marguerite/context/` 堆到 GB 级，
        // 而用户看不到任何信号。回收口径复用 `observability::rotation`（别再写第三份）：
        // 按 mtime 从旧到新删到预算内，最新一份永不删（它极可能就是当前会话），
        // `*.corrupt-*.json` 隔离件不删（那是损坏台账唯一的恢复凭据）。
        match prune_ledger_dir(&dir, CONTEXT_DIR_BUDGET_BYTES) {
            Ok(removed) if !removed.is_empty() => {
                // 删的是**用户的历史**，必须留痕（AGENTS.md R57：不能静默把「没了」
                // 表现成「本来就没有」）。名字全部打出来，便于事后从备份找回。
                let names: Vec<String> = removed
                    .iter()
                    .filter_map(|p| p.file_name().and_then(|n| n.to_str()))
                    .map(|n| n.to_string())
                    .collect();
                tracing::warn!(
                    dir = %dir.display(),
                    removed = removed.len(),
                    budget_bytes = CONTEXT_DIR_BUDGET_BYTES,
                    files = %names.join(","),
                    "台账目录超出字节预算，已按最旧回收这些会话历史（当前会话与损坏隔离件不在其中）"
                );
            }
            Ok(_) => {}
            Err(err) => {
                tracing::warn!(
                    dir = %dir.display(),
                    error = %err,
                    "台账目录预算回收失败，本次跳过（不影响对话）"
                );
            }
        }
        let sessions = HashMap::new();
        Self {
            dir,
            sessions,
            recent_tool_keys: HashMap::new(),
            partial_flushed_at: HashMap::new(),
            compact_errors: HashMap::new(),
            #[cfg(test)]
            persist_calls: std::cell::Cell::new(0),
            #[cfg(test)]
            persist_bytes: std::cell::Cell::new(0),
        }
    }

    fn path(&self, session: &str) -> std::path::PathBuf {
        self.dir
            .join(format!("{}.json", safe_session_file_name(session)))
    }

    /// 旧版（把非法字符一律替换为 `_`）的文件名，只用于读取迁移前的台账。
    fn legacy_path(&self, session: &str) -> std::path::PathBuf {
        self.dir
            .join(format!("{}.json", legacy_session_file_name(session)))
    }

    fn snapshots_dir(&self, session: &str) -> std::path::PathBuf {
        self.dir
            .join("snapshots")
            .join(safe_session_file_name(session))
    }

    fn legacy_snapshots_dir(&self, session: &str) -> std::path::PathBuf {
        self.dir
            .join("snapshots")
            .join(legacy_session_file_name(session))
    }

    /// 读取一份台账文件；**内容里的 `session` 才是权威**。
    ///
    /// 旧文件名不单射，磁盘上可能存在「文件名相同、会话不同」的残留；
    /// 名字匹配不代表内容属于该会话，必须逐字核对，否则就是串会话。
    fn read_ctx(path: &std::path::Path, session: &str) -> Option<SessionContext> {
        let raw = match std::fs::read_to_string(path) {
            Ok(raw) => raw,
            Err(err) => {
                // NotFound 是「新会话」的正常路径；其余（权限/IO）若同样
                // 静默回落为空上下文 —— 用户看到的是「历史凭空消失」，日志全无，故必须留痕。
                if err.kind() != std::io::ErrorKind::NotFound {
                    tracing::warn!(
                        path = %path.display(),
                        session = %session,
                        error = %err,
                        "会话台账读取失败，本次按空上下文继续（磁盘上的历史可能仍然完整）"
                    );
                }
                return None;
            }
        };
        match serde_json::from_str::<SessionContext>(&raw) {
            Ok(ctx) => (ctx.session == session).then_some(ctx),
            Err(err) => {
                // 损坏的台账必须留证：后面的 `persist` 会原子覆盖同一路径，
                // 不先把原文件挪开就再也无法人工恢复。
                let quarantine = path.with_extension(format!("corrupt-{}.json", now_ms()));
                let kept = std::fs::rename(path, &quarantine).is_ok();
                tracing::warn!(
                    path = %path.display(),
                    session = %session,
                    error = %err,
                    bytes = raw.len(),
                    quarantined = kept,
                    quarantine = %quarantine.display(),
                    "会话台账 JSON 损坏，已回退为空上下文（原文件已隔离保留）"
                );
                None
            }
        }
    }

    fn load(&mut self, session: &str) -> SessionContext {
        if let Some(s) = self.sessions.get(session) {
            return s.clone();
        }
        let mut loaded = Self::read_ctx(&self.path(session), session);
        let legacy = self.legacy_path(session);
        if loaded.is_none() && legacy != self.path(session) {
            loaded = Self::read_ctx(&legacy, session);
            if let Some(ctx) = loaded.as_ref() {
                // 只有新文件真实落盘后才能删除旧文件；失败时两份都保留，绝不丢历史。
                if let Err(error) = self.persist_checked(ctx) {
                    tracing::warn!(session = %session, error = %error, "会话迁移落盘失败，旧文件已保留");
                } else if let Err(error) = std::fs::remove_file(&legacy) {
                    tracing::warn!(session = %session, error = %error, "迁移后旧文件删除失败，保留双份供人工核对");
                }
            }
        }
        let ctx = loaded.unwrap_or_else(|| SessionContext::new(session));
        self.sessions.insert(session.to_string(), ctx.clone());
        ctx
    }

    /// 删除会话台账（内存 + 落盘 + 压缩快照），返回是否删掉了任何落盘文件。
    fn remove(&mut self, session: &str) -> bool {
        self.sessions.remove(session);
        self.recent_tool_keys.remove(session);
        self.partial_flushed_at.remove(session);
        self.compact_errors.remove(session);
        let mut removed = false;
        for path in [self.path(session), self.legacy_path(session)] {
            if std::fs::remove_file(&path).is_ok() {
                removed = true;
            }
        }
        for dir in [
            self.snapshots_dir(session),
            self.legacy_snapshots_dir(session),
        ] {
            if std::fs::remove_dir_all(&dir).is_ok() {
                removed = true;
            }
        }
        removed
    }

    /// `sessions.reset` 的台账侧清理：清空对话内容，**保留会话壳**。
    ///
    /// 与 [`Self::remove`] 的差别只在一处：项目归属与预算留着（会话还在侧栏，
    /// 还属于同一个工作区）。其余描述「这段对话」的状态全部归零——条目、压缩
    /// 摘要与计数、部分文本、工具记账、以及**压缩快照**。快照必须删：它是压缩前
    /// 的旧对话，留着会让 `context_rollback` 把用户刚清空的内容整段复活。
    ///
    /// 返回是否真的清掉了什么（有内容或有快照），供 RPC 如实回包。
    fn reset(&mut self, session: &str) -> bool {
        let mut ctx = self.load(session);
        let had_content = !ctx.entries.is_empty()
            || ctx.summary.is_some()
            || ctx.partial_text.is_some()
            || ctx.overhead_tokens > 0
            || ctx.provider_tokens > 0
            || ctx.compact_state.is_some();
        let snapshots_removed = [
            self.snapshots_dir(session),
            self.legacy_snapshots_dir(session),
        ]
        .iter()
        .filter(|dir| std::fs::remove_dir_all(dir).is_ok())
        .count();
        ctx.entries.clear();
        ctx.overhead_tokens = 0;
        ctx.partial_text = None;
        ctx.summary = None;
        ctx.compaction_count = 0;
        ctx.last_compact_ms = None;
        ctx.last_mode = None;
        ctx.compression_ratio = None;
        ctx.snapshot_count = 0;
        ctx.provider_tokens = 0;
        ctx.provider_tokens_at_ms = None;
        ctx.compact_state = None;
        self.recent_tool_keys.remove(session);
        self.partial_flushed_at.remove(session);
        self.compact_errors.remove(session);
        self.persist(&ctx);
        self.sessions.insert(session.to_string(), ctx);
        had_content || snapshots_removed > 0
    }

    /// 落盘（原子写，走 `persistence::write_json_atomic`）。
    ///
    /// R13（2026-10-18）：`std::fs::write` 直写会先截断再写，故不可用。
    /// 这是**全仓最高频**的台账写入（每轮对话写两次：用户消息 + 助手回复），
    /// 一旦在写入途中被杀/断电，文件留半截 JSON，而 `load()` 的兜底是
    /// `SessionContext::new(session)`（**整份归零**）。用户可见后果是：
    /// 聊了几十轮后某次崩溃重开 → 上下文全丢，`memory_search` / 压缩 / 令牌
    /// 计量同时失去依据，且界面看不出「曾经有过历史」。
    /// 原子写下，读者要么看到旧完整内容、要么看到新完整内容。
    ///
    /// W2（2026-10-30）：不再 `to_string_pretty`。缩进和换行对一份**只有程序读**的
    /// 台账没有任何价值，却让每次重写多吐约 1/4 的字节（本机活跃台账 7–32 KB、
    /// 单轮最多被重写 `3 + 2K` 次）。`serde_json::from_str` 与是否 pretty 无关，
    /// 读侧与损坏隔离逻辑都不受影响。
    fn persist(&self, ctx: &SessionContext) {
        if let Err(error) = self.persist_checked(ctx) {
            // 普通聊天允许内存继续前进，但落盘失败必须留痕。
            tracing::warn!(
                path = %self.path(&ctx.session).display(),
                session = %ctx.session,
                entries = ctx.entries.len(),
                error = %error,
                "会话台账落盘失败"
            );
        }
    }

    /// 把「已保存」当成功条件的调用方使用：失败必须返回错误，不得只告警后推进。
    fn persist_checked(&self, ctx: &SessionContext) -> Result<(), String> {
        let raw = serde_json::to_string(ctx)
            .map_err(|error| format!("会话台账序列化失败 {}：{error}", ctx.session))?;
        let path = self.path(&ctx.session);
        // 计数点放在序列化之后：序列化失败根本没有写盘，不算一次写入。
        #[cfg(test)]
        self.persist_calls.set(self.persist_calls.get() + 1);
        #[cfg(test)]
        self.persist_bytes
            .set(self.persist_bytes.get() + raw.len() as u64);
        crate::persistence::write_json_atomic(&path, &raw)
            .map_err(|error| format!("会话台账落盘失败 {}：{error}", path.display()))
    }

    /// 流式帧到达时的写入：**内存即时、磁盘限流**（口径见 [`Self::partial_flushed_at`]）。
    ///
    /// `at_ms` 由调用方给出 —— 测试可以伪造时刻来确定性验证限流窗口，不必 sleep。
    fn set_partial(&mut self, session: &str, text: &str, at_ms: u64) {
        // 冷会话先 load（含旧文件名迁移；load 自己会回填缓存），之后一律原地改 ——
        // `load()` 会 clone 整份 entries，每帧 clone 一遍历史等于把 CPU 也做成平方增长。
        if !self.sessions.contains_key(session) {
            self.load(session);
        }
        // 空文本 = 回合边界（清位）。
        let boundary = text.is_empty();
        if let Some(ctx) = self.sessions.get_mut(session) {
            ctx.partial_text = if boundary {
                None
            } else {
                Some(text.to_string())
            };
        }
        // 清位必须**无条件**落盘：否则「这一轮已经结束」只存在于内存，
        // 进程重启会恢复出一段永远不会说完的部分文本。
        if !boundary && !self.partial_flush_due(session, at_ms) {
            return;
        }
        if let Some(ctx) = self.sessions.get(session) {
            self.persist(ctx);
        }
        if boundary {
            // 清位后作废窗口：下一轮的第一帧应当立即留下恢复点，不被上一轮拖住。
            self.partial_flushed_at.remove(session);
        } else {
            self.partial_flushed_at.insert(session.to_string(), at_ms);
        }
    }

    /// 本会话现在是否该把 `partial_text` 写盘。
    fn partial_flush_due(&self, session: &str, at_ms: u64) -> bool {
        match self.partial_flushed_at.get(session) {
            // 本进程还没为这个会话落过盘：先落一次，给「切走再切回」留一个恢复点。
            None => true,
            // `saturating_sub`：系统时钟回拨时差值取 0（本帧不落盘），
            // 而不是 panic 或把「刚写过」误判成「很久没写」而狂写。
            Some(last) => at_ms.saturating_sub(*last) >= PARTIAL_FLUSH_INTERVAL_MS,
        }
    }

    /// 回合结束：清位并**无条件**落盘。
    ///
    /// 直接走 [`Self::set_partial`] 的空文本分支，而不是再抄一遍清位逻辑 ——
    /// 两条清位路径（`clear_partial` 与 `record_partial(session, "")`）语义必须一致。
    fn clear_partial_state(&mut self, session: &str) {
        let at_ms = now_ms();
        self.set_partial(session, "", at_ms);
    }

    /// 记录一轮对话（role: user / assistant），返回更新后的用量占比
    fn record(&mut self, session: &str, role: &str, text: &str) -> f64 {
        let mut ctx = self.load(session);
        ctx.entries.push(ContextEntry {
            role: role.to_string(),
            text: text.to_string(),
            tokens: estimate_tokens(text),
            at_ms: now_ms(),
        });
        // 有界：防止无界增长（每侧最多 4096 条，超出丢弃最旧）
        if ctx.entries.len() > 8192 {
            let drop = ctx.entries.len() - 8192;
            ctx.entries.drain(0..drop);
        }
        let ratio = ctx.ratio();
        self.persist(&ctx);
        self.sessions.insert(session.to_string(), ctx);
        ratio
    }

    /// 把最后一条用户消息的**模型输入文本**替换为展开版（附件块等）。
    ///
    /// 只改台账，不动 DB 用户正文——UI 历史仍显示用户原话；下一轮
    /// `session_history_messages` 用台账喂模型，因此附件内容跨轮、跨重启仍在。
    /// 失败（还没有用户消息）返回 false，不制造空条目。
    fn replace_last_user_text(&mut self, session: &str, text: &str) -> bool {
        let mut ctx = self.load(session);
        if let Some(entry) = ctx.entries.iter_mut().rev().find(|e| e.role == "user") {
            entry.text = text.to_string();
            entry.tokens = estimate_tokens(text);
        } else {
            return false;
        }
        self.persist(&ctx);
        self.sessions.insert(session.to_string(), ctx);
        true
    }

    /// 累计非对话文本的 token 开销（工具输出 / schema / 系统提示），返回更新后的用量占比。
    ///
    /// 只保存 token 数（不保存原文），因此落盘与内存都有界；饱和加法防止溢出。
    fn record_overhead(&mut self, session: &str, tokens: u64) -> f64 {
        if tokens == 0 {
            // W2：0 token 不改变任何一个字节 —— 整档重写一次纯属白烧 SSD。
            // 典型来源是空工具输出（`append_tool_activity(.., "")`）。
            return self.ratio_only(session);
        }
        let mut ctx = self.load(session);
        ctx.overhead_tokens = ctx.overhead_tokens.saturating_add(tokens);
        let ratio = ctx.ratio();
        self.persist(&ctx);
        self.sessions.insert(session.to_string(), ctx);
        ratio
    }

    /// 记一次 provider 返回的真实用量（prompt + completion），作为上下文压力下界。
    ///
    /// 只接受**更大**的观测值（同一轮上下文只会增长）；压缩后字段被归零，
    /// 下一次调用即可写入新的（更小的）真实值。返回更新后的预算口径占比。
    fn record_provider_usage(&mut self, session: &str, tokens: u64) -> f64 {
        if tokens == 0 {
            return self.ratio_only(session);
        }
        let mut ctx = self.load(session);
        if tokens < ctx.provider_tokens {
            // 更小的观测值不一定更真实（可能是子代理调用）；保留更大的下界。
            return ctx.ratio();
        }
        ctx.provider_tokens = tokens;
        ctx.provider_tokens_at_ms = Some(now_ms());
        let ratio = ctx.ratio();
        self.persist(&ctx);
        self.sessions.insert(session.to_string(), ctx);
        ratio
    }

    /// 只读当前占比：不为了一个 `f64` 而 clone 整份 entries。
    fn ratio_only(&mut self, session: &str) -> f64 {
        if !self.sessions.contains_key(session) {
            self.load(session);
        }
        self.sessions
            .get(session)
            .map(SessionContext::ratio)
            .unwrap_or(0.0)
    }

    /// 带幂等键的工具文本记账。
    ///
    /// - `dedupe = true`（事件桥兜底）：键已记过 → 直接返回当前占比，不再累加；
    /// - `dedupe = false`（引擎侧主路径）：**必定**累加（同一工具产生相同文本的
    ///   多次真实调用各算一次），但同样登记键 —— 引擎在发送 `ToolResult` 事件
    ///   **之前**调用，故桥上后到的同一条结果一定能看到键并跳过。
    fn record_tool_overhead_keyed(
        &mut self,
        session: &str,
        key: Option<String>,
        tokens: u64,
        dedupe: bool,
    ) -> f64 {
        if let Some(k) = key {
            let already = {
                let seen = self
                    .recent_tool_keys
                    .entry(session.to_string())
                    .or_default();
                if dedupe && seen.contains(&k) {
                    true
                } else {
                    seen.insert(k);
                    false
                }
            };
            if already {
                return self.ratio_only(session);
            }
        }
        self.record_overhead(session, tokens)
    }

    /// 读取会话状态
    fn status(&mut self, session: &str) -> SessionContext {
        self.load(session)
    }

    /// 按窗口重算本会话预算并落盘；**窗口未知（0）时同样必须落盘**。
    ///
    /// 旧 [`set_budget`] 在 `window == 0` 时提前 return，台账里既没有窗口也没有新预算：
    /// 换到「档案未给出窗口」的模型后，`budget` 会停在上一模型的旧值，而芯片分母
    /// （未设置窗口时退回 [`UNKNOWN_WINDOW_BUDGET`]）与它不同源 —— 表现即
    /// 「上下文 100% 却不压缩」。现在无论窗口是否已知都写入 `budget`，
    /// 使 `ratio()` 的分母与实际触发预算始终是同一个数；
    /// [`SessionContext::window_estimated`] 负责说明这个预算是估算的。
    fn apply_budget(&mut self, session: &str, context_window: u64) -> u64 {
        let budget = budget_for_window(context_window);
        let mut ctx = self.load(session);
        // 「预算变了」**不足以**判定要写盘：`budget_for_window` 会 clamp，
        // 于是 2M 与 3M 两个窗口映射出同一个 1.5M 预算 —— 只比预算的话，
        // 换模型后台账里的窗口永远停在旧值，芯片算出来的百分比就是错的。
        if ctx.budget != budget || ctx.context_window != context_window {
            ctx.budget = budget;
            ctx.context_window = context_window;
            self.persist(&ctx);
            self.sessions.insert(session.to_string(), ctx);
        }
        budget
    }

    /// 写入会话的全部项目目录（P2-9；原子落盘，语义同 [`Self::persist`]）。
    fn set_projects(&mut self, session: &str, projects: &[String]) {
        let mut ctx = self.load(session);
        ctx.set_projects(projects);
        self.persist(&ctx);
        self.sessions.insert(session.to_string(), ctx);
    }

    /// 读取会话的项目目录集合（多值优先，旧单值字段回退）。
    fn projects(&mut self, session: &str) -> Vec<String> {
        self.status(session).projects()
    }

    /// 列出目录下的快照文件，按**修改时间**升序（最旧在前）。
    ///
    /// ⚠️ 不能按文件名排序：快照名是 `cmp-<uuid>`，字典序与时间无关 —— 历史缺陷
    /// 让「清理最旧」与「回滚最新」都作用在**随机**一份上（`/compact undo` 可能
    /// 恢复到更早或更晚的状态）。按 mtime 排序才是真正的时间序。
    fn snapshot_files_by_mtime(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
        let mut files: Vec<(std::time::SystemTime, std::path::PathBuf)> = std::fs::read_dir(dir)
            .map(|rd| {
                rd.flatten()
                    .filter(|e| e.path().extension().map(|x| x == "json").unwrap_or(false))
                    .map(|e| {
                        let t = e
                            .metadata()
                            .and_then(|m| m.modified())
                            .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
                        (t, e.path())
                    })
                    .collect()
            })
            .unwrap_or_default();
        files.sort_by_key(|a| a.0);
        files.into_iter().map(|(_, p)| p).collect()
    }

    /// 保存预压缩快照（供 `/compact undo` 回滚；超过 5 份清理最旧）。
    /// 写入未成功就返回错误，调用方不得继续压缩或增加快照计数。
    fn save_snapshot(&self, ctx: &SessionContext, compaction_id: &str) -> Result<usize, String> {
        let dir = self.snapshots_dir(&ctx.session);
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("创建预压缩快照目录失败 {}: {e}", dir.display()))?;
        let mut snap = ctx.clone();
        snap.snapshot_count = 0; // 快照内不递归计数
        let raw = serde_json::to_string(&snap)
            .map_err(|e| format!("序列化预压缩快照失败 {}: {e}", ctx.session))?;
        let path = dir.join(format!("{compaction_id}.json"));
        std::fs::write(&path, raw)
            .map_err(|e| format!("写入预压缩快照失败 {}: {e}", path.display()))?;
        // 清理：只保留最近 5 份（按 mtime 判新旧，见 snapshot_files_by_mtime）
        let files = Self::snapshot_files_by_mtime(&dir);
        if files.len() > 5 {
            for oldest in files.iter().take(files.len() - 5) {
                if let Err(error) = std::fs::remove_file(oldest) {
                    tracing::warn!(path = %oldest.display(), error = %error, "旧预压缩快照清理失败");
                }
            }
        }
        Ok(Self::snapshot_files_by_mtime(&dir).len())
    }

    /// 恢复最近一次预压缩快照；成功返回 true
    fn rollback(&mut self, session: &str) -> bool {
        let mut ctx = self.load(session);
        let mut dir = self.snapshots_dir(session);
        // 旧文件名下保存的快照：新目录为空时回退读取，别让「升级后回滚不了」发生。
        if Self::snapshot_files_by_mtime(&dir).is_empty() {
            let legacy = self.legacy_snapshots_dir(session);
            if legacy != dir && !Self::snapshot_files_by_mtime(&legacy).is_empty() {
                dir = legacy;
            }
        }
        let files = Self::snapshot_files_by_mtime(&dir);
        let Some(latest) = files.last() else {
            return false;
        };
        let Ok(raw) = std::fs::read_to_string(latest) else {
            return false;
        };
        let Ok(restored) = serde_json::from_str::<SessionContext>(&raw) else {
            return false;
        };
        ctx.entries = restored.entries;
        ctx.summary = None; // 摘要回到压缩前状态
        ctx.last_mode = None;
        ctx.compression_ratio = None;
        // 先让恢复后的台账真实落盘，再消费快照；失败时快照仍可供下次恢复。
        ctx.snapshot_count = files.len().saturating_sub(1) as u32;
        if let Err(error) = self.persist_checked(&ctx) {
            tracing::warn!(session = %session, error = %error, "回滚台账落盘失败，快照已保留");
            return false;
        }
        if let Err(error) = std::fs::remove_file(latest) {
            tracing::warn!(session = %session, error = %error, "回滚后快照消费失败");
            return false;
        }
        self.sessions.insert(session.to_string(), ctx);
        true
    }

    /// 执行渐进压缩（4 层：折叠 → 语义摘要 → 滑动窗口 → 快照），返回压缩报告
    ///
    /// `llm_summary`：LLM 语义摘要（调用方已尝试生成；None 时回退确定性规则）。
    fn compact(
        &mut self,
        session: &str,
        compaction_id: &str,
        llm_summary: Option<String>,
    ) -> Option<CompactReport> {
        self.compact_errors.remove(session);
        let mut ctx = self.load(session);
        // 跳过条件必须基于**真实 token 压力**，而非仅条目数：条目少但 token 压力高
        // （少数几条巨大工具输出）同样必须压缩，否则会撞上 provider 上下文窗口。
        if ctx.entries.len() <= KEEP_RECENT_TURNS * 2 && ctx.ratio() < COMPACT_SKIP_RATIO {
            return None; // 条目少且压力低 → 无多少可回收，跳过
        }
        // 第 4 层：保存预压缩快照（回滚目标）。快照未落盘时禁止压缩。
        if let Err(error) = self.save_snapshot(&ctx, compaction_id) {
            self.compact_errors.insert(session.to_string(), error);
            return None;
        }
        let tokens_before = ctx.used_tokens();
        // 治理证据接线：把压缩执行层（context::compaction）抬进生产路径，用真实分区
        // 占用 + 策略触发/保留预算产出可回放 Record（投影口径），与物理事实并存。
        let compaction_record = compaction_evidence(&ctx);
        // 第 1 层：压缩前折叠（超长条目保留头尾，供摘要与保留窗口使用）
        let folded: Vec<ContextEntry> = ctx
            .entries
            .iter()
            .map(|e| ContextEntry {
                role: e.role.clone(),
                text: snip_long(&e.text),
                tokens: e.tokens,
                at_ms: e.at_ms,
            })
            .collect();
        // 第 2 层：语义摘要（LLM 优先，确定性回退）——经内容 hash 缓存复用，
        // 相同内容第二次压缩不再重复计算（`SummaryCache` 生产接线）。
        let (summary, mode) = {
            let mut cache = summary_cache().lock().unwrap_or_else(|e| e.into_inner());
            select_summary(&mut cache, &ctx.entries, &folded, llm_summary)
        };
        // 第 3 层：保留最近 N 轮原文，其余替换为摘要（摘要前置）
        let keep = ctx.entries.len().saturating_sub(KEEP_RECENT_TURNS);
        let tail = ctx.entries.split_off(keep);
        ctx.entries.clear();
        if !summary.is_empty() {
            ctx.entries.push(ContextEntry {
                role: "summary".to_string(),
                text: summary.clone(),
                tokens: estimate_tokens(&summary),
                at_ms: now_ms(),
            });
        }
        ctx.entries.extend(tail);
        let tokens_after_entries = ctx.used_tokens();
        // 工具文本没有逐条归属，不能精确重算；按历史 token 收缩比例缩放是**估算**，
        // 总比原样保留全部已删除工具输出更符合实际，也保证压缩后开销不反升。
        ctx.overhead_tokens = if tokens_before == 0 {
            0
        } else {
            let scaled = (ctx.overhead_tokens as u128 * tokens_after_entries as u128)
                / tokens_before as u128;
            scaled.min(u64::MAX as u128) as u64
        };
        let tokens_after = ctx.used_tokens();
        ctx.compaction_count += 1;
        ctx.last_compact_ms = Some(now_ms());
        // 压缩后真实上下文变小：旧的 provider 最大用量必须作废，否则压力表会
        // 永远停在高位（用户看到「压缩完成但仍是 99%」）。
        ctx.provider_tokens = 0;
        ctx.provider_tokens_at_ms = None;
        ctx.summary = Some(summary.clone());
        ctx.last_mode = Some(mode.to_string());
        ctx.compression_ratio = if tokens_before == 0 {
            Some(0.0)
        } else {
            Some(1.0 - tokens_after as f64 / tokens_before as f64)
        };
        ctx.snapshot_count =
            Self::snapshot_files_by_mtime(&self.snapshots_dir(session)).len() as u32;
        // M1 Task 4：结构化交接状态。**只用已经持有的 ctx** —— `collect_for` 里绝不能再
        // 走 `context_status()` / `session_project()`，它们各自再取一次 `ledger()` 互斥锁，
        // 而本函数正是拿着那把锁被调进来的（自死锁）。
        ctx.compact_state = Some(crate::context::compact_state::collect_for(
            session,
            ctx.project_path.as_deref(),
            ctx.snapshot_count,
        ));
        if let Err(error) = self.persist_checked(&ctx) {
            self.compact_errors.insert(session.to_string(), error);
            return None;
        }
        self.sessions.insert(session.to_string(), ctx);
        // 压缩确实改写了历史 ⇒ 缓存必然重建一次。登记的 `tokens_after` 是**投影值**
        // （压缩后仍在请求里的历史 token 全部要重新 prefill）；provider 真报出
        // cache_creation 时以对账台账里的 provider 事实优先。
        note_compaction_cache_repay(tokens_after);
        Some(CompactReport {
            summary,
            mode: mode.to_string(),
            tokens_before,
            tokens_after,
            compression_ratio: 1.0 - tokens_after as f64 / tokens_before.max(1) as f64,
            compaction_record,
        })
    }
}

impl ContextLedger {
    fn compact_error(&self, session: &str) -> Option<String> {
        self.compact_errors.get(session).cloned()
    }
}

/// 压缩报告（模式 + 质量指标）
#[derive(Debug, Clone)]
pub struct CompactReport {
    pub summary: String,
    pub mode: String,
    pub tokens_before: u64,
    pub tokens_after: u64,
    pub compression_ratio: f64,
    /// 治理证据：压缩执行层（[`crate::context::compaction`]）产出的可回放计划记录（JSON）。
    ///
    /// 口径诚实标注：这是**离线后端的投影**（计划压哪几级、投影省多少），与物理压缩的
    /// 真实 `tokens_before`/`tokens_after` 并存——前者回答「计划怎么压」，后者回答「实际
    /// 省了多少」。`None` = 压力未达策略触发点（手动压缩仍物理执行，只是没有策略计划）。
    pub compaction_record: Option<Value>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Token 估算（兼容旧调用点，转发到高精度实现）。
pub fn estimate_tokens(text: &str) -> u64 {
    estimate_tokens_precise(text)
}

/// 压缩执行层的治理证据：真实分区占用 → 策略触发/保留预算 → 可回放 Record（JSON）。
///
/// 这是把 [`crate::context::compaction`] 执行层接进生产压缩路径的接缝：物理压缩
/// （折叠→摘要→保留近 N 轮）仍由 [`ContextLedger::compact`] 执行，本函数只负责让
/// 执行层产出「计划压哪几级、投影省多少」的可回放记录，供治理报告（AuditBundle）回答
/// 「哪一条被丢了、为什么」。口径诚实标注：离线后端是**投影**，逐条事实由物理压缩的
/// `tokens_before`/`tokens_after` 承载。压力未达策略触发点时返回 `None`。
fn compaction_evidence(ctx: &SessionContext) -> Option<Value> {
    let eff = effective_compaction_for(ctx);
    let resolved = ResolvedCompaction {
        trigger_tokens: eff.trigger_tokens,
        retain_tokens: eff.retain_tokens,
    };
    let history_tokens: u64 = ctx.entries.iter().map(|e| e.tokens).sum();
    // 工具文本无逐条归属，overhead_tokens 是其聚合桶——如实记为 ToolResults 区段。
    let occ = Occupancy::new(ctx.context_window)
        .push(SectionKind::History, history_tokens, ctx.entries.len())
        .push(SectionKind::ToolResults, ctx.overhead_tokens, 0);
    compaction::compress_if_needed(&occ, &resolved, &OfflineBackend, now_ms()).map(|record| {
        let mut json = record.to_json();
        // §⑤.1a「压缩必然带来一次缓存重建」：把重建代价计入压缩收益投影。
        // 口径 = 压缩后仍留在请求里的历史 token（冻结前缀之后的部分全部要重新预填充）。
        // 这是**投影**而不是实测：真实重付量由 `cache.status` 的 `reconcile` 残差对账给出。
        let repay = projected_cache_repay_tokens(ctx);
        if let Some(object) = json.as_object_mut() {
            object.insert("cache_repay_tokens".to_string(), serde_json::json!(repay));
            object.insert(
                "cache_repay_basis".to_string(),
                serde_json::json!("压缩改写历史 → 冻结前缀之后的 token 需重新预填充（投影口径）"),
            );
        }
        json
    })
}

/// 压缩带来的缓存重建代价投影（token）。
///
/// 冻结前缀（开头连续 System 段 + 工具声明）保持逐字节不变，所以不计；
/// 从历史区起点之后的一切都要重新 prefill。数值同时登记给
/// [`crate::cache::PrefixCacheTracker::note_prefix_repay`]，让 §⑤.3 的
/// miss 三分类能把这笔算成「压缩重付」而不是「用户说了新内容」。
fn projected_cache_repay_tokens(ctx: &SessionContext) -> u64 {
    let history_tokens: u64 = ctx.entries.iter().map(|e| e.tokens).sum();
    history_tokens.saturating_add(ctx.overhead_tokens)
}

/// 物理压缩完成后把重付预告登记进缓存台账。
fn note_compaction_cache_repay(tokens: u64) {
    if tokens == 0 {
        return;
    }
    crate::cache::prefix_cache_tracker()
        .note_prefix_repay(crate::cache::RepayCause::Compaction, tokens);
}

/// 预算与上下文占用所用启发式估算的**可见口径文案**。
///
/// 注意：这不是 tokenizer 精确计数，也不含模型家族词表差异；因此所有展示给用户的
/// token 数字都必须带上它，不能把估算值伪装成精确值。
pub const TOKEN_ESTIMATE_METHOD: &str =
    "CJK 1.6 token/字 · 拉丁 0.25 token/字符 · 空白 0.3 token/字符";

/// [`TOKEN_ESTIMATE_METHOD`] 的稳定机器标识（前端不必解析中文文案）。
pub const TOKEN_ESTIMATE_METHOD_ID: &str = "heuristic_cjk_1_6_latin_0_25";

/// 高精度 Token 估算：区分 CJK 与拉丁字符，避免「字节/3」对中文严重低估。
///
/// - CJK / 全角字符：约 1.6 token/字（中文 token 化后通常 1~2 token）；
/// - 拉丁字母 / 数字 / 符号：约 4 字符/token；
/// - 空白：约 0.3 token。
///
/// 最终向上取整且至少 1，保证 `estimate_tokens("")=1` 等不变式成立。
///
/// 注：家族级精确计数需接入各模型 tokenizer（tiktoken/cl100k 等）；当前以
/// 跨家族稳健的多语种启发式替代，**不伪造**精度。
pub fn estimate_tokens_precise(text: &str) -> u64 {
    let mut tokens: f64 = 0.0;
    for ch in text.chars() {
        if is_cjk_char(ch) {
            tokens += 1.6;
        } else if ch.is_whitespace() {
            tokens += 0.3;
        } else {
            tokens += 0.25;
        }
    }
    tokens.ceil().max(1.0) as u64
}

/// 用真实 provider 计量校准后的 CJK 系数（2026-11-03 `deepseek-flash` 实测）。
///
/// 实测样本：
/// - M2 四段静态前缀：214 字符 → provider `prompt_tokens` 增量 **122**（旧估算 283，2.32×）；
/// - 长静态前缀：1151 字符 → **644**（旧估算 1532，2.38×）。
///
/// 因此该模型下 CJK 约 **0.57–0.60 token/字**，拉丁/数字约 0.30，空白约 0.20。
///
/// **只用于报告里的「校准估算」**；预算逻辑继续用 [`estimate_tokens`] 的保守值
/// （CJK 1.6/字）——按真实 tokenizer 放宽预算会在 CJK 词表更差的模型上造成上下文溢出。
pub const CALIBRATED_CJK_TOKENS_PER_CHAR: f64 = 0.60;

/// 校准后的 token 估算（报告口径，不是预算口径）。
pub fn estimate_tokens_calibrated(text: &str) -> u64 {
    if text.is_empty() {
        return 0;
    }
    let mut tokens: f64 = 0.0;
    for ch in text.chars() {
        if is_cjk_char(ch) {
            tokens += CALIBRATED_CJK_TOKENS_PER_CHAR;
        } else if ch.is_whitespace() {
            tokens += 0.20;
        } else {
            tokens += 0.30;
        }
    }
    tokens.ceil().max(1.0) as u64
}

/// 判断是否为 CJK（含日文假名、韩文、全角标点）字符。
fn is_cjk_char(ch: char) -> bool {
    ('\u{3000}'..='\u{303F}').contains(&ch) // CJK 符号和标点
        || ('\u{3040}'..='\u{309F}').contains(&ch) // 平假名
        || ('\u{30A0}'..='\u{30FF}').contains(&ch) // 片假名
        || ('\u{3400}'..='\u{4DBF}').contains(&ch) // 扩展A
        || ('\u{4E00}'..='\u{9FFF}').contains(&ch) // 基本汉字
        || ('\u{AC00}'..='\u{D7AF}').contains(&ch) // 谚文音节
        || ('\u{FF00}'..='\u{FFEF}').contains(&ch) // 全角字符
}

/// 第 1 层折叠：超长文本保留头尾、省略中段（压缩前预处理，降低摘要输入体积）
pub fn snip_long(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= SNIP_HEAD + SNIP_TAIL {
        return text.to_string();
    }
    let head: String = chars[..SNIP_HEAD].iter().collect();
    let tail: String = chars[chars.len() - SNIP_TAIL..].iter().collect();
    format!(
        "{head}\n…[省略 {} 字符]…\n{tail}",
        chars.len() - SNIP_HEAD - SNIP_TAIL
    )
}

/// 从配置加载 LLM 摘要用的 LLM 配置（环境变量 / .env 覆盖；无 key 返回 None）
fn llm_config() -> Option<LLMConfig> {
    let cfg = Config::load().ok()?;
    let m = &cfg.model;
    if m.api_key.trim().is_empty() {
        return None;
    }
    Some(LLMConfig {
        provider: LLMProvider::Custom {
            base_url: m.base_url.clone(),
        },
        model: m.model_name.clone(),
        api_key: m.api_key.clone(),
        base_url: m.base_url.clone(),
        max_tokens: 1024,
        temperature: 0.3,
        timeout_secs: 30,
        thinking: crate::model::thinking::ThinkingEffort::Off,
        context_window: crate::model::thinking::CONTEXT_WINDOW_DEFAULT,
        wire_api: m.wire_api,
        capability: Default::default(),
    })
}

/// 第 2 层语义摘要：LLM 按「目标/进展/关键决策/下一步/涉及文件」维度生成 Markdown 摘要。
///
/// 无可用 LLM / 调用失败 / 返回空 → None（调用方回退确定性摘要），绝不 panic。
pub async fn build_summary_llm(entries: &[ContextEntry]) -> Option<String> {
    let llm = llm_config()?;
    let sys = "你是一个会话上下文摘要器。请把对话历史压缩为结构化 Markdown 摘要，\
        必须包含以下五个维度（缺数据写「（无）」）：\
        ## 会话摘要\n- **目标**: 用户最初要完成什么\n- **进展**: 已完成到什么程度\n- **关键决策**: 已确定的技术方案/决定\n- **下一步**: 尚未完成的待办\n- **涉及文件**: 出现的文件路径\n\
        要求：保留关键决策与文件路径原文，删除客套与重复，控制在 400 字以内。";
    let body: String = entries
        .iter()
        .map(|e| format!("[{}]\n{}", e.role, snip_long(&e.text)))
        .collect::<Vec<_>>()
        .join("\n\n");
    let messages = [
        Message::System {
            content: sys.to_string(),
            timestamp: chrono::Utc::now(),
        },
        Message::User {
            content: body,
            timestamp: chrono::Utc::now(),
        },
    ];
    let client = LLMClient::new(llm);
    match client.chat_complete(&messages).await {
        Ok(r) if !r.content.trim().is_empty() => Some(r.content),
        _ => None,
    }
}

/// 结构化摘要（确定性规则抽取，零 LLM 调用）
fn build_summary(entries: &[ContextEntry]) -> String {
    let mut goal = String::new();
    let mut progress = String::new();
    let mut decisions: Vec<String> = Vec::new();
    let mut next_steps: Vec<String> = Vec::new();
    let mut files: Vec<String> = Vec::new();

    for e in entries {
        let text = e.text.trim();
        if text.is_empty() {
            continue;
        }
        let is_user = e.role == "user";
        if goal.is_empty() && is_user {
            goal = clip(text, 120);
        }
        if decisions.len() < 3
            && contains_any(
                text,
                &[
                    "决定",
                    "方案",
                    "选择",
                    "采用",
                    "修改为",
                    "decided",
                    "choose",
                ],
            )
        {
            decisions.push(clip(text, 100));
        }
        if next_steps.len() < 3
            && contains_any(text, &["接下来", "下一步", "待办", "需要", "Next", "TODO"])
        {
            next_steps.push(clip(text, 100));
        }
        if is_user && progress.is_empty() {
            // 保留最近用户输入作为进度锚点（末尾覆盖）
            progress = clip(text, 100);
        }
        // 提取疑似文件路径
        extract_files(text, &mut files);
    }
    // decisions 去重保序
    decisions.dedup();
    next_steps.dedup();
    files.dedup();
    let mut files_list: Vec<String> = files.into_iter().take(5).collect();

    let mut out = String::from("## 会话摘要\n");
    out.push_str(&format!(
        "- **目标**: {}\n",
        if goal.is_empty() { "（无）" } else { &goal }
    ));
    out.push_str(&format!(
        "- **进展**: {}\n",
        if progress.is_empty() {
            "（无）"
        } else {
            &progress
        }
    ));
    out.push_str("- **关键决策**:\n");
    if decisions.is_empty() {
        out.push_str("  - （无）\n");
    } else {
        for d in &decisions {
            out.push_str(&format!("  - {d}\n"));
        }
    }
    out.push_str("- **下一步**:\n");
    if next_steps.is_empty() {
        out.push_str("  - （无）\n");
    } else {
        for n in &next_steps {
            out.push_str(&format!("  - {n}\n"));
        }
    }
    out.push_str("- **涉及文件**:\n");
    if files_list.is_empty() {
        out.push_str("  - （无）\n");
    } else {
        files_list.truncate(5);
        for f in files_list.iter().rev() {
            out.push_str(&format!("  - {f}\n"));
        }
    }
    out
}

fn contains_any(text: &str, keys: &[&str]) -> bool {
    keys.iter().any(|k| text.contains(k))
}

fn clip(text: &str, max: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max {
        return text.to_string();
    }
    let cut: String = chars[..max].iter().collect();
    format!("{cut}…")
}

/// 提取疑似文件路径（带常见扩展名或含 / \ 的片段）
fn extract_files(text: &str, out: &mut Vec<String>) {
    const EXTS: &[&str] = &[
        ".rs", ".py", ".ts", ".tsx", ".js", ".jsx", ".json", ".toml", ".yaml", ".yml", ".md",
        ".txt", ".vue", ".css", ".html", ".go", ".java", ".c", ".cpp", ".h",
    ];
    for token in text.split_whitespace() {
        let t = token.trim_matches(|c: char| "(),。；;\"'`【】[]".contains(c));
        if (t.contains('/') || t.contains('\\') || EXTS.iter().any(|e| t.contains(e)))
            && t.len() > 2
            && t.len() <= 220
            && !out.contains(&t.to_string())
        {
            out.push(t.to_string());
            if out.len() >= 8 {
                return;
            }
        }
    }
}

/// 摘要缓存上限（条目数）与 TTL（秒）。
const SUMMARY_CACHE_MAX: usize = 256;
const SUMMARY_CACHE_TTL_SECS: u64 = 3600;

/// 进程级摘要缓存单例（内容 hash → 摘要）。
///
/// 压缩时按内容复用摘要，避免对同一内容重复调用 LLM 或重复跑确定性抽取。
fn summary_cache() -> &'static Mutex<SummaryCache> {
    static CACHE: OnceLock<Mutex<SummaryCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(SummaryCache::new(SUMMARY_CACHE_MAX, SUMMARY_CACHE_TTL_SECS)))
}

/// 摘要内容键：`mode`（llm / deterministic）+ 每条 (role, `snip_long(text)`) 的规范串 hash。
///
/// 键必须在**原始条目**上取（函数内部对文本做 `snip_long`）：[`compact`] 传入的 `folded`
/// 已是折叠结果，而 [`build_summary_llm`] 也以原始条目为输入（内部折叠）——对原始条目
/// 折叠后的规范串，两处天然一致，缓存方能真正命中。
fn summary_key(mode: &str, entries: &[ContextEntry]) -> u64 {
    let mut s = String::new();
    s.push_str(mode);
    s.push('\u{1f}');
    for e in entries {
        s.push_str(&e.role);
        s.push('\u{1e}');
        s.push_str(&snip_long(&e.text));
        s.push('\u{1d}');
    }
    SummaryCache::content_hash(&s)
}

/// 选择摘要（LLM 优先、确定性回退），经给定缓存按内容复用。返回 `(summary, mode)`。
///
/// `raw` 用于取内容键（见 [`summary_key`]），`folded` 供确定性摘要使用。
fn select_summary(
    cache: &mut SummaryCache,
    raw: &[ContextEntry],
    folded: &[ContextEntry],
    llm_summary: Option<String>,
) -> (String, &'static str) {
    let llm = llm_summary.filter(|s| !s.trim().is_empty());
    let mode: &'static str = if llm.is_some() {
        "llm"
    } else {
        "deterministic"
    };
    let key = summary_key(mode, raw);
    if let Some(hit) = cache.get(key) {
        return (hit, mode);
    }
    let summary = match llm {
        Some(s) => s,
        None => build_summary(folded),
    };
    cache.put(key, summary.clone());
    (summary, mode)
}

/// 带缓存的 LLM 摘要生成：先按内容 hash 查缓存，未命中才调用 LLM 并回填。
///
/// LLM 摘要在 [`compact`] 之外生成（异步调用点），故缓存查询必须放在这里才能真正跳过
/// 重复的 LLM 调用；[`compact`] 内部再用同一内容键复用（双保险，键一致）。
async fn cached_llm_summary(entries: &[ContextEntry]) -> Option<String> {
    let key = summary_key("llm", entries);
    let cached = {
        let mut c = summary_cache().lock().unwrap_or_else(|e| e.into_inner());
        c.get(key)
    };
    if let Some(hit) = cached {
        return Some(hit);
    }
    let summary = build_summary_llm(entries).await;
    if let Some(s) = &summary {
        let mut c = summary_cache().lock().unwrap_or_else(|e| e.into_inner());
        c.put(key, s.clone());
    }
    summary
}

/// 台账根目录（其下 `context/` 存会话 JSON、`snapshots/` 存压缩快照）。
///
/// `cfg(test)` 下固定落到进程级临时目录：全局单例会经 `record_turn` 等入口
/// **无条件写盘**，若指向真实 `data_dir` 就会把夹具条目写进用户的会话台账
/// （与 R64 的 `usage.db` 事故同型：测试污染真实数据，界面随后显示假历史）。
///
/// 生产口径与 `sessions.db` 同根（[`Config::config_dir`]）。历史实现落在
/// `data_dir()`：`sessions.list` 合并「DB + 台账」，`sessions.export` 只读 DB，
/// 两个根不一致时同一会话在不同 RPC 上给出互相矛盾的答案（隔离环境实测：
/// list 返回 20+ 真实历史、export 返回空数组）。同根后两者必然一致。
fn context_root() -> std::path::PathBuf {
    #[cfg(test)]
    {
        std::env::temp_dir().join(format!("marguerite-context-test-{}", std::process::id()))
    }
    #[cfg(not(test))]
    {
        let root = Config::config_dir();
        static MIGRATED: std::sync::Once = std::sync::Once::new();
        MIGRATED.call_once(|| migrate_legacy_ledger(&root));
        root
    }
}

/// 一次性把旧台账（`data_dir()/context`）复制到新根（`config_dir()/context`）。
///
/// 只在新目录缺失或为空时执行；**复制而不是移动**——旧目录保留原样，迁移中途
/// 失败最多是没迁成，不会让用户历史凭空消失。递归复制失败仅告警，不阻断启动。
#[cfg(not(test))]
fn migrate_legacy_ledger(target_root: &std::path::Path) {
    let target = target_root.join("context");
    let legacy = Config::data_dir().join("context");
    if !legacy.is_dir() || legacy == target {
        return;
    }
    let target_empty = std::fs::read_dir(&target)
        .map(|mut d| d.next().is_none())
        .unwrap_or(true);
    if !target_empty {
        return;
    }
    match copy_dir_recursive(&legacy, &target) {
        Ok(n) => tracing::info!(
            files = n,
            from = %legacy.display(),
            to = %target.display(),
            "会话台账已迁移到 config_dir"
        ),
        Err(e) => tracing::warn!(
            err = %e,
            from = %legacy.display(),
            "会话台账迁移失败（旧目录保留，不影响启动）"
        ),
    }
}

/// 递归复制目录（仅标准库；调用方负责幂等与失败降级）。
#[cfg(not(test))]
fn copy_dir_recursive(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<usize> {
    std::fs::create_dir_all(to)?;
    let mut count = 0usize;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let src = entry.path();
        let dst = to.join(entry.file_name());
        if src.is_dir() {
            count += copy_dir_recursive(&src, &dst)?;
        } else {
            std::fs::copy(&src, &dst)?;
            count += 1;
        }
    }
    Ok(count)
}

fn ledger() -> &'static Mutex<ContextLedger> {
    static LEDGER: OnceLock<Mutex<ContextLedger>> = OnceLock::new();
    LEDGER.get_or_init(|| Mutex::new(ContextLedger::new(&context_root())))
}

/// 读取指定会话的台账文件（新单射名优先，旧名回退；内容归属不符一律视为不存在）。
///
/// 供 `memory.*` 等**只读**旁路使用：它们不能各自拼文件名 —— 旧口径
/// `{session}.json` 在键含 `:` 时已经对不上盘上的文件，表现为「感知记忆永远为空」。
pub fn read_session_context(session: &str) -> Option<SessionContext> {
    let dir = context_root().join("context");
    let new = dir.join(format!("{}.json", safe_session_file_name(session)));
    if let Some(ctx) = ContextLedger::read_ctx(&new, session) {
        return Some(ctx);
    }
    let legacy = dir.join(format!("{}.json", legacy_session_file_name(session)));
    if legacy != new {
        return ContextLedger::read_ctx(&legacy, session);
    }
    None
}

/// 指定会话生效的模型上下文窗口（0 = 未设置 / 无台账，调用方自行回落）。
///
/// 供回合预算使用：会话级 `contextWindow` 覆盖（控制台可设）比档案默认窗口更具体，
/// 预算跟随它才不会把 1M 窗口的会话按 64K 提前掐断。
pub fn context_window_of(session: &str) -> u64 {
    read_session_context(session)
        .map(|ctx| ctx.context_window)
        .unwrap_or(0)
}

/// 台账目录（供需要枚举文件的旁路使用；与 [`ledger`] 同源）。
pub(crate) fn context_dir() -> std::path::PathBuf {
    context_root().join("context")
}

/// `context.record_turn`（内部：chat 链路调用）
pub fn record_turn(session: &str, role: &str, text: &str) -> f64 {
    ledger()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .record(session, role, text)
}

/// `context.replace_last_user_text`（内部：chat 链路注入附件内容后调用）。
///
/// 只替换台账里最后一条用户消息的模型输入文本，不改 DB 中展示给用户的原话。
pub fn replace_last_user_text(session: &str, text: &str) -> bool {
    ledger()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .replace_last_user_text(session, text)
}

/// 记一次 provider 返回的真实 token 总量（`usage::record` 调用；进程级台账）。
///
/// 这是上下文压力表的**真实用量下界**：`used_tokens()` 只统计可见对话 + 工具文本，
/// 不含系统提示/工具 schema/消息框架，真机上会低估一个数量级（65 vs 23K）。
/// 无会话归属（CLI 一次性调用）时为空操作。
pub fn note_provider_tokens(session: &str, tokens: u64) {
    if session.trim().is_empty() || tokens == 0 {
        return;
    }
    let _ = ledger()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .record_provider_usage(session, tokens);
}

/// `context.record_overhead`：计入非对话文本（工具输出 / schema / 系统提示）的 token 开销。
///
/// 返回更新后的用量占比；只累计 token 数，不保存原文。
pub fn record_overhead(session: &str, tokens: u64) -> f64 {
    ledger()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .record_overhead(session, tokens)
}

/// `context.record_tool_output`：把一次工具输出估算为 token 并计入 overhead。
///
/// 复用 [`estimate_tokens`]；**只累加 token 数、不保存原文**，故对超长输出天然有界。
/// 空/纯空白输出不计（返回当前占比）。
pub fn record_tool_output(session: &str, tool: &str, output: &str) -> f64 {
    if output.trim().is_empty() {
        return ledger()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .status(session)
            .ratio();
    }
    let tokens = estimate_tokens(output);
    tracing::debug!(session = %session, tool = %tool, tokens, "记录工具输出 token 开销");
    record_overhead(session, tokens)
}

/// 工具文本的幂等键（引擎侧与事件桥按同一键去重）。
///
/// `call_id` 优先：两边拿到的是同一个模型调用 id，与文本序列化格式无关；
/// 缺 id 时（部分本地模型的 `tool_calls` 不带 id）退化为「工具名 + 内容 hash」。
fn tool_record_key(call_id: Option<&str>, slot: &str, tool: &str, text: &str) -> String {
    match call_id.map(str::trim).filter(|s| !s.is_empty()) {
        Some(id) => format!("{slot}:id:{id}"),
        None => format!(
            "{slot}:txt:{tool}:{:016x}",
            SummaryCache::content_hash(text)
        ),
    }
}

/// 引擎侧：工具输出**真正写入模型上下文**（`Message::Tool.output`）时调用。
///
/// 与 [`record_tool_output`] 的区别是带 `call_id` 幂等键：**必定**累加本次文本
/// （同一工具产生相同文本的多次真实调用各算一次），同时登记键，使随后到达的
/// 网关 `ToolResult` 事件（见 [`record_tool_output_event_fallback`]）不会重复计数。
pub fn record_tool_output_at_context(
    session: &str,
    call_id: Option<&str>,
    tool: &str,
    output: &str,
) -> f64 {
    if output.trim().is_empty() {
        return ledger()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .status(session)
            .ratio();
    }
    let tokens = estimate_tokens(output);
    let key = tool_record_key(call_id, "out", tool, output);
    tracing::debug!(
        session = %session, tool = %tool, tokens, call_id = ?call_id,
        "工具输出进入模型上下文，计入台账"
    );
    ledger()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .record_tool_overhead_keyed(session, Some(key), tokens, false)
}

/// 引擎侧：工具**入参**进入模型上下文（与输出共用同一套幂等键，slot=`in`）。
///
/// 与 [`record_tool_output_at_context`] 的区别只在幂等槽位：入参与输出是同一
/// `call_id` 的两段不同文本，必须分别登记，否则「入参已记 → 输出被误跳过」。
pub fn record_tool_input_at_context(
    session: &str,
    call_id: Option<&str>,
    tool: &str,
    input: &str,
) -> f64 {
    if input.trim().is_empty() {
        return ledger()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .status(session)
            .ratio();
    }
    let tokens = estimate_tokens(input);
    let key = tool_record_key(call_id, "in", tool, input);
    ledger()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .record_tool_overhead_keyed(session, Some(key), tokens, false)
}

/// 事件桥：同一条**入参**事件若引擎侧已记过 → 跳过（与输出同一套去重语义）。
pub fn record_tool_input_event_fallback(
    session: &str,
    call_id: Option<&str>,
    tool: &str,
    input: &str,
) -> f64 {
    if input.trim().is_empty() {
        return ledger()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .status(session)
            .ratio();
    }
    let tokens = estimate_tokens(input);
    let key = tool_record_key(call_id, "in", tool, input);
    ledger()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .record_tool_overhead_keyed(session, Some(key), tokens, true)
}

/// 网关事件桥兜底：同一工具结果若已由引擎侧（或前一条事件）记过 → 跳过。
///
/// 只在**没有引擎记账**的路径（如 `Envelope::tool_result` 只带摘要的链路/工作台）
/// 真正生效；它不替代引擎侧记账，只是补漏。失败结果（`ok:false`）同样按实际
/// 事件文本计，不因失败跳过。
pub fn record_tool_output_event_fallback(
    session: &str,
    call_id: Option<&str>,
    tool: &str,
    text: &str,
) -> f64 {
    if text.trim().is_empty() {
        return ledger()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .status(session)
            .ratio();
    }
    let tokens = estimate_tokens(text);
    let key = tool_record_key(call_id, "out", tool, text);
    tracing::debug!(
        session = %session, tool = %tool, tokens, call_id = ?call_id,
        "事件桥兜底记录工具结果 token 开销"
    );
    ledger()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .record_tool_overhead_keyed(session, Some(key), tokens, true)
}

/// 增量持久化流式「部分文本」（F1）：turn 进行中调用，切走再切回可恢复。
///
/// **内存即时、磁盘限流**：本函数每个流式帧都会被调用，而台账是整份 JSON 原子重写，
/// 逐帧落盘会让单轮写入字节数随回复长度平方增长。拆开两个口径后，
/// [`partial_text`]（走内存）看不到任何延迟，只有磁盘恢复点被限流到
/// [`PARTIAL_FLUSH_INTERVAL_MS`]。签名与读取口径不变，调用方零改动。
pub fn record_partial(session: &str, text: &str) {
    let at_ms = now_ms();
    ledger()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .set_partial(session, text, at_ms)
}

/// 读取会话的流式部分文本（无则 None）。
pub fn partial_text(session: &str) -> Option<String> {
    ledger()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .status(session)
        .partial_text
        .clone()
}

/// 清除部分文本（turn 完成后调用，避免残留占位）。
///
/// 这是限流的**例外**：清位必须当场落盘，否则「这一轮结束了」只存在于内存里，
/// 进程重启后前端会恢复出一段永远不会说完的部分文本。
pub fn clear_partial(session: &str) {
    ledger()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clear_partial_state(session)
}

/// 读取会话的全部上下文条目（供网关把会话历史落盘到 sessions.db / 水合 chat.history）。
/// 无该会话时返回空 Vec。
pub fn context_entries(session: &str) -> Vec<ContextEntry> {
    ledger()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .status(session)
        .entries
}

/// `sessions.delete` 的台账侧清理：内存、落盘 JSON 与压缩快照一并删除。
///
/// 返回是否删掉了任何落盘文件。删除不能只清 `sessions.db`：台账与快照若留在
/// `data_dir/context/`，会话从列表消失后 `sessions.list` 的台账兜底又会把它
/// 「复活」，压缩快照也继续占着磁盘。
pub fn remove_session(session: &str) -> bool {
    ledger()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .remove(session)
}

/// `sessions.reset` 的台账侧清理：清空对话内容，保留项目归属与预算。
///
/// **这是「清空对话」是否真的清空的唯一判据**：模型的历史是从这份台账灌进上下文
/// 的（`gateway/chat.rs::session_history_messages`），而 `sessions.db` 只是给前端
/// 翻看的历史记录。只清 DB 会让用户在空对话里继续被模型「记得」全部前文。
pub fn reset_session(session: &str) -> bool {
    ledger()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .reset(session)
}

/// 最后一条台账条目的时间戳（R70：供逐条落盘时取与台账一致的毫秒时间）。
///
/// 与 `context_entries(session).last()` 等价，但**不复制整段条目** —— 每轮对话
/// 都会调用，长会话（数千条）下避免一次 O(n) 克隆。
pub fn last_entry_at_ms(session: &str) -> Option<u64> {
    ledger()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .status(session)
        .entries
        .last()
        .map(|e| e.at_ms)
}

/// 项目目录归一化：去空白、丢空串、去重（保持首次出现顺序）。
fn normalize_projects(projects: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(projects.len());
    for p in projects {
        let p = p.trim();
        if !p.is_empty() && !out.iter().any(|x| x == p) {
            out.push(p.to_string());
        }
    }
    out
}

/// 读取口径：`project_paths` 优先；为空则回退旧字段 `project_path` 单值。
fn projects_of(project_paths: &[String], project_path: Option<&str>) -> Vec<String> {
    let paths = normalize_projects(project_paths);
    if !paths.is_empty() {
        return paths;
    }
    project_path
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| vec![s.to_string()])
        .unwrap_or_default()
}

/// 绑定会话的全部项目目录（P2-9 多根；跨重启持久化到台账 JSON）。
///
/// 与 [`bind_session_project`] 的区别：这里是**集合**语义（去重保序），并把
/// `project_path` 同步为第一个，保证旧读取方（单值 API / 旧前端）行为不变。
/// 空列表为无操作，不会清空已有归属。
pub fn bind_session_projects(session: &str, projects: &[String]) {
    ledger()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .set_projects(session, projects);
}

/// 读取会话绑定的全部项目目录（P2-9）。
///
/// 优先返回 `project_paths`；为空时回退旧字段 `project_path`（`vec![p]`）；
/// 都空返回空 Vec。
pub fn session_projects(session: &str) -> Vec<String> {
    ledger()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .projects(session)
}

/// 绑定会话到项目根目录（跨重启持久化到台账 JSON）。
/// `chat.send` 携带 workspaceId 时调用，使台账层面的会话归属不丢。
pub fn bind_session_project(session: &str, project: &str) {
    let mut g = ledger().lock().unwrap_or_else(|e| e.into_inner());
    let mut ctx = g.load(session);
    ctx.set_project(project);
    g.persist(&ctx);
    g.sessions.insert(session.to_string(), ctx);
}

/// 读取会话绑定的项目根目录（台账优先；无则 None）。
pub fn session_project(session: &str) -> Option<String> {
    ledger()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .status(session)
        .project_path
        .clone()
}

/// 一个会话的上下文台账摘要（供 `sessions.list` 合并，防「数据在、列表丢」）。
#[derive(Debug, Clone)]
pub struct ContextSessionSummary {
    /// 真实 session id（来自 JSON 内容，不受文件名 safe 化影响）
    pub session: String,
    pub message_count: usize,
    /// 最近一次记录的毫秒时间戳
    pub updated_ms: u64,
    /// 展示标题（摘要优先，其次最后一条原文，截断 200 字）
    pub title: String,
    /// 关联的项目根目录（None = 未绑定项目，归「最近」）
    pub project_path: Option<String>,
    /// 关联的全部项目目录（P2-9 多根；首项与 `project_path` 一致，空 = 未绑定）
    pub project_paths: Vec<String>,
}

/// 枚举全部有上下文台账的会话（扫描 `data_dir/context/*.json`，跳过快照目录）。
///
/// 会话在 `chat.send` 记录用户消息时即落盘台账 JSON（`record_turn`），但
/// `sessions.db` 只在整轮完整结束时才写入。中途关闭/引擎失败会造成
/// 「context JSON 在、sessions.list 无记录」的可见性丢失；本函数让列表
/// 数据源合并台账，避免会话重启后从侧边栏消失。
pub fn context_sessions() -> Vec<ContextSessionSummary> {
    let dir = context_dir();
    let mut out: Vec<ContextSessionSummary> = Vec::new();
    let Ok(rd) = std::fs::read_dir(&dir) else {
        return out;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        if !path.is_file() || path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(ctx) = serde_json::from_str::<SessionContext>(&raw) else {
            continue;
        };
        if ctx.entries.is_empty() {
            continue;
        }
        let last = ctx.entries.last();
        let updated_ms = last.map(|e| e.at_ms).unwrap_or(0);
        // 标题口径与 `sessions.db` 的 `generate_summary` 一致：**首条用户消息**
        // 才是这个会话「在聊什么」。若回退到 `last`（最后一条 assistant 输出），
        // 只有台账、尚未整轮落库的会话在侧栏会显示成一段回复正文 —— 同题重开
        // 的多个会话标题几乎一样，看起来像重复行。
        let title = ctx.summary.clone().unwrap_or_else(|| {
            ctx.entries
                .iter()
                .find(|e| e.role == "user")
                .or_else(|| ctx.entries.first())
                .map(|e| e.text.clone())
                .unwrap_or_default()
        });
        // 先按「多根优先、旧单值回退」取值，再把 `project_path` 移入结构体。
        let project_paths = ctx.projects();
        out.push(ContextSessionSummary {
            session: ctx.session,
            message_count: ctx.entries.len(),
            updated_ms,
            title: clip(&title, 200),
            project_path: ctx.project_path,
            project_paths,
        });
    }
    out.sort_by_key(|cs| std::cmp::Reverse(cs.updated_ms));
    out
}

/// 一次「按窗口比例」解析后的压缩策略（状态视图与回合边界共用）。
#[derive(Debug, Clone)]
pub struct EffectiveCompaction {
    pub enabled: bool,
    /// 是否允许自动压缩（false = 只提示，不自动 `context_compact`）。
    pub auto: bool,
    /// `policy` = 窗口比例；`legacy` = 预算 × 0.85（窗口未知/策略解析失败时回落）。
    pub mode: &'static str,
    pub window_tokens: u64,
    pub trigger_tokens: u64,
    pub retain_tokens: u64,
    pub warn_tokens: u64,
    pub handoff_tokens: u64,
    pub hard_tokens: u64,
    pub pressure_tokens: u64,
    pub reason: String,
}

impl EffectiveCompaction {
    /// 压力档位（压缩触发仍是唯一硬判据）。
    pub fn alert(&self) -> &'static str {
        if !self.auto {
            return if self.warn_tokens > 0 && self.pressure_tokens >= self.warn_tokens {
                "warning"
            } else {
                "normal"
            };
        }
        if self.trigger_tokens > 0 && self.pressure_tokens >= self.trigger_tokens {
            "compact_required"
        } else if self.warn_tokens > 0 && self.pressure_tokens >= self.warn_tokens {
            "warning"
        } else {
            "normal"
        }
    }

    /// 是否已到交接软阈值。
    pub fn handoff_ready(&self) -> bool {
        self.handoff_tokens != u64::MAX && self.pressure_tokens >= self.handoff_tokens
    }

    /// 是否已到硬压缩上界。
    pub fn hard_ready(&self) -> bool {
        self.hard_tokens != u64::MAX && self.pressure_tokens >= self.hard_tokens
    }

    pub fn to_json(&self) -> Value {
        json!({
            "enabled": self.enabled,
            "auto": self.auto,
            "mode": self.mode,
            "window_tokens": self.window_tokens,
            "trigger_tokens": self.trigger_tokens,
            "retain_tokens": self.retain_tokens,
            "warn_tokens": self.warn_tokens,
            "handoff_tokens": self.handoff_tokens,
            "hard_tokens": self.hard_tokens,
            "pressure_tokens": self.pressure_tokens,
            "reason": self.reason,
        })
    }
}

fn legacy_trigger(budget: u64) -> u64 {
    (budget as f64 * COMPACT_RATIO) as u64
}

fn legacy_retain(budget: u64) -> u64 {
    (budget as f64 * 0.16) as u64
}

/// 纯计算：给定会话上下文与策略配置，解析触发点/保留预算/交接软阈值。
pub fn effective_compaction_with(
    ctx: &SessionContext,
    compaction: &CompactionConfig,
    handoff: &HandoffConfig,
) -> EffectiveCompaction {
    let pressure = ctx.pressure_tokens();
    let window = ctx.context_window;
    let (mode, trigger, retain, warn, reason) = if compaction.enabled && window > 0 {
        let policy = CompactionPolicy {
            threshold_ratio: compaction.threshold_ratio,
            headroom_tokens: compaction.headroom_tokens,
            retain: RetainBudget::Ratio(compaction.retain_ratio),
            auto: compaction.auto,
        };
        match policy.resolve(window, compaction.output_reserve_tokens) {
            Ok(ResolvedCompaction {
                trigger_tokens,
                retain_tokens,
            }) => (
                "policy",
                trigger_tokens,
                retain_tokens,
                trigger_tokens.saturating_mul(9) / 10,
                format!(
                    "窗口 {window} × {:.2}，输出预留 {}，余量 {}",
                    compaction.threshold_ratio,
                    compaction.output_reserve_tokens,
                    compaction.headroom_tokens
                ),
            ),
            Err(e) => {
                let t = legacy_trigger(ctx.budget);
                (
                    "legacy",
                    t,
                    legacy_retain(ctx.budget),
                    (ctx.budget as f64 * WARN_RATIO) as u64,
                    format!("窗口策略解析失败，回落 legacy：{e}"),
                )
            }
        }
    } else {
        let t = legacy_trigger(ctx.budget);
        (
            "legacy",
            t,
            legacy_retain(ctx.budget),
            (ctx.budget as f64 * WARN_RATIO) as u64,
            "窗口未知或策略关闭，使用 legacy 预算比例".to_string(),
        )
    };
    let ratio = if handoff.ratio.is_finite() {
        handoff.ratio.clamp(0.0, 1.0)
    } else {
        0.60
    };
    let handoff_tokens = if handoff.enabled && window > 0 {
        (window as f64 * ratio) as u64
    } else {
        u64::MAX
    };
    let hard_tokens = if window > 0 {
        // 硬上界也按窗口比例，但必须给输出预留留出空间：小窗口（32K）如果硬撑到
        // 0.92×W，只剩 2.6K，provider 会先 400。取「比例上界」与「窗口 − 输出预留 − 1K」
        // 的较小值，两者都是窗口派生量，没有固定 token 硬数。
        let by_ratio = (window as f64 * HARD_COMPACT_RATIO) as u64;
        let by_budget = window
            .saturating_sub(compaction.output_reserve_tokens)
            .saturating_sub(1_024);
        by_ratio.min(by_budget)
    } else {
        u64::MAX
    };
    EffectiveCompaction {
        enabled: compaction.enabled,
        auto: compaction.auto,
        mode,
        window_tokens: window,
        trigger_tokens: trigger,
        retain_tokens: retain,
        warn_tokens: warn,
        handoff_tokens,
        hard_tokens,
        pressure_tokens: pressure,
        reason,
    }
}

/// 生产入口：读取配置后解析；配置读不到时用默认（窗口策略 0.80）。
///
/// 单测下**不碰磁盘**：没有显式配置目录覆盖时直接用默认策略。否则 `Config::load()`
/// 会在配置缺失时 `save()` 一份默认配置，把测试写进用户真实目录（同 R64 的教训）。
pub fn effective_compaction_for(ctx: &SessionContext) -> EffectiveCompaction {
    #[cfg(test)]
    {
        if crate::persistence::config::Config::current_config_dir_override().is_none() {
            return effective_compaction_with(
                ctx,
                &CompactionConfig::default(),
                &HandoffConfig::default(),
            );
        }
    }
    let cfg = Config::load().map(|c| c.context).unwrap_or_default();
    effective_compaction_with(ctx, &cfg.compaction, &cfg.handoff)
}

/// 回合边界：**先交接、后压缩**。
///
/// 顺序：
/// 1. 压力到 `window × handoff.ratio` → 产/刷新交接包（不压缩）；
/// 2. 压力到 `compaction trigger` 且已有有效包、未到硬上界 → 跳过压缩（交接优先）；
/// 3. 压力到硬上界（`window × 0.92`）或没有有效包 → 执行压缩。
///
/// `prefix` 是稳定前缀的不可变快照；压缩链路拿不到可写句柄，SHA 前后必须一致。
pub fn turn_boundary(session: &str, bus: Option<&EventBus>, prefix: Option<&PrefixPin>) -> Value {
    let before_sha = prefix.map(|p| p.sha().to_string());
    let status = context_status(session);
    let pressure = status["compaction"]["pressure_tokens"]
        .as_u64()
        .unwrap_or(0);
    let handoff_tokens = status["compaction"]["handoff_tokens"]
        .as_u64()
        .unwrap_or(u64::MAX);
    let hard_tokens = status["compaction"]["hard_tokens"]
        .as_u64()
        .unwrap_or(u64::MAX);
    let handoff_enabled = status["handoff"]["enabled"].as_bool().unwrap_or(false);
    let compact_required = status["alert"] == "compact_required";
    let entries = status["entries"].as_u64().unwrap_or(0) as usize;
    let snapshot_count = status["snapshot_count"].as_u64().unwrap_or(0) as u32;

    let mut action = "none";
    let mut reason = "未到交接/压缩阈值".to_string();
    let mut pack_json = Value::Null;

    if handoff_enabled && handoff_tokens != u64::MAX && pressure >= handoff_tokens {
        let existing = crate::context::handoff::load_for_session(session);
        // 刷新节流：每轮都重跑 git status（最长 5s）不可接受。新增 ≥4 条或距上次
        // 产包 ≥5 分钟才刷新；状态突变靠这 4 条/5 分钟兜底，交接包不是实时快照。
        let stale = match &existing {
            Some(p) => {
                entries.saturating_sub(p.source_stats.entries_scanned) >= 4
                    || now_ms().saturating_sub(p.created_at_ms) >= 5 * 60 * 1000
            }
            None => true,
        };
        if stale {
            match crate::context::handoff::build_and_store(
                session,
                session_project(session).as_deref(),
                snapshot_count,
                now_ms(),
            ) {
                Ok(pack) => {
                    action = "handoff";
                    reason = "已产交接包（软阈值，不压缩）".to_string();
                    pack_json = serde_json::to_value(&pack).unwrap_or(Value::Null);
                    publish_handoff(bus, session, "handoff_ready", &pack_json);
                }
                Err(e) => {
                    reason = format!("交接包构建失败，等待压缩兜底：{e}");
                }
            }
        } else {
            action = "handoff";
            reason = "交接包已是当前状态，未重复产包".to_string();
            if let Some(existing) = existing {
                pack_json = serde_json::to_value(&existing).unwrap_or(Value::Null);
                publish_handoff(bus, session, "handoff_ready", &pack_json);
            }
        }
    }

    let has_valid_pack = crate::context::handoff::load_for_session(session).is_some();
    if compact_required {
        if has_valid_pack && pressure < hard_tokens {
            action = "handoff";
            reason = "已有有效交接包且未到硬上界：跳过压缩（交接优先）".to_string();
            publish_handoff(bus, session, "handoff_required", &pack_json);
        } else {
            let outcome = context_compact(session, bus);
            if outcome["compacted"].as_bool().unwrap_or(false) {
                action = "compact";
                reason = if pressure >= hard_tokens {
                    "已到硬压缩上界，必须压缩".to_string()
                } else {
                    "没有有效交接包，回落压缩".to_string()
                };
            } else if let Some(error) = outcome["error"].as_str() {
                action = "compact_failed";
                reason = format!("压缩失败：{error}");
            } else {
                action = "compact_skipped";
                reason = "压缩被跳过：当前未达到实际执行条件".to_string();
            }
        }
    }

    let after_sha = prefix.map(|p| p.sha().to_string());
    json!({
        "session": session,
        "action": action,
        "reason": reason,
        "pack": pack_json,
        "prefix_sha_before": before_sha,
        "prefix_sha_after": after_sha,
        "prefix_chars": prefix.map(|p| p.chars()).unwrap_or(0),
        // 这里只能校验调用方冻结 pin 的自洽性，不能代替压缩后重新装配前缀的对比；
        // 没有 pin 时必须返回 null，不能无条件宣称 unchanged=true。
        "prefix_unchanged": match prefix {
            Some(pin) => json!(before_sha == after_sha && pin.verify()),
            None => Value::Null,
        },
    })
}

fn publish_handoff(bus: Option<&EventBus>, session: &str, kind: &str, pack: &Value) {
    let Some(b) = bus else {
        return;
    };
    let count = |key: &str| {
        pack.get(key)
            .and_then(|v| v.as_array())
            .map(|a| a.len())
            .unwrap_or(0)
    };
    b.publish(Envelope::new(
        EventType::Status,
        // status-kind: handoff_ready,handoff_required
        json!({
            "kind": kind,
            "session_key": session,
            "key": session,
            "goal": pack.get("goal").and_then(|v| v.as_str()).unwrap_or(""),
            "next_step": pack.get("next_step").and_then(|v| v.as_str()).unwrap_or(""),
            "completed": count("completed"),
            "todo": count("todo"),
            "decisions": count("decisions"),
            "failed_attempts": count("failed_attempts"),
        }),
        session,
    ));
}

/// `context.status`：会话上下文状态视图
pub fn context_status(session: &str) -> Value {
    let ctx = ledger()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .status(session);
    let ratio = ctx.ratio();
    let effective = effective_compaction_for(&ctx);
    json!({
        "session": ctx.session,
        "used_tokens": ctx.used_tokens(),
        // 口径声明：`used_tokens` 是本地启发式估算，不是 tokenizer 精确计数。
        // 前端所有展示该数字的位置都必须带「估算」标记与 `method`，不能装成精确值。
        "token_estimate": {
            "used_tokens_is_estimate": true,
            "provider_tokens_is_estimate": false,
            "method": TOKEN_ESTIMATE_METHOD,
            "method_id": TOKEN_ESTIMATE_METHOD_ID,
        },
        "overhead_tokens": ctx.overhead_tokens,
        // 真实用量下界（provider 返回的 total_tokens）。0 = 尚未观测到。
        "provider_tokens": ctx.provider_tokens,
        "provider_tokens_at_ms": ctx.provider_tokens_at_ms,
        "budget": ctx.budget,
        // 原始窗口（0 = 从未设置）。`ratio` 用的是**预算**口径，芯片用的是**窗口**口径
        // —— 两者必须各自可见，否则前端只能拿不可逆的预算反推窗口（那是假的）。
        "context_window": ctx.context_window,
        // true = 上面的窗口是未知（0）时的**估算兜底**，`budget` 才是分母。
        // 前端据此把芯片标成「估算」，而不是假装这是模型档案声明的真窗口。
        "window_estimated": ctx.window_estimated(),
        "budget_ledger": crate::context::budget_ledger::status(session),
        "auto_1m": crate::context::auto_expand::current_decision(session).map(|decision| {
            if ctx.provider_tokens > 0
                && ctx.provider_tokens_at_ms.unwrap_or(0) >= decision.started_at_ms
            {
                decision.calibrate(ctx.provider_tokens)
            } else {
                decision
            }
        }),
        "ratio": ratio,
        "window_ratio": if ctx.context_window > 0 {
            Some(effective.pressure_tokens as f64 / ctx.context_window as f64)
        } else {
            None
        },
        "alert": effective.alert(),
        "compaction": effective.to_json(),
        "handoff": {
            "enabled": effective.handoff_tokens != u64::MAX,
            "ready": effective.handoff_ready(),
            "hard_ready": effective.hard_ready(),
            "soft_tokens": effective.handoff_tokens,
        },
        "compaction_count": ctx.compaction_count,
        "last_compact_ms": ctx.last_compact_ms,
        "last_mode": ctx.last_mode,
        "compression_ratio": ctx.compression_ratio,
        "snapshot_count": ctx.snapshot_count,
        "entries": ctx.entries.len(),
        "summary": ctx.summary,
        // F1：暴露流式 partial_text，供前端切回时恢复「正在生成」占位
        "partial_text": ctx.partial_text,
        // M1-T4：结构化交接状态（上一次压缩留下的）。None ⇒ 前端按 null 显示「未知」。
        "compact_state": ctx.compact_state,
    })
}

/// 由模型上下文窗口推导台账预算：预留 25% 给输出与系统提示，
/// 并钳制在 `[32K, 1.5M]`（小窗口不能用不可用的低预算，异常配置不能抬到无穷）。
///
/// 历史缺陷：预算曾是固定 128K —— 1M 窗口的旗舰模型在 ~109K 就被判定
/// `compact_required`，长任务关键中间结论被有损摘要掉（表现即「越聊越差」）；
/// 小窗口模型又压得太晚，直接撞 provider 400。
pub fn budget_for_window(context_window: u64) -> u64 {
    if context_window == 0 {
        // 窗口未知：用与回合层同源的兜底（见 [`UNKNOWN_WINDOW_BUDGET`] 的不变量）。
        return UNKNOWN_WINDOW_BUDGET;
    }
    (context_window.saturating_mul(3) / 4).clamp(32_000, 1_500_000)
}

/// 按当前生效模型窗口设置本会话上下文预算（写台账并持久化）。
///
/// 窗口未知（`context_window == 0`）时**不再跳过落盘**：预算按
/// [`UNKNOWN_WINDOW_BUDGET`] 估算写入，`context_window` 保留 0 表示「未知」，
/// 读取方用 [`SessionContext::window_estimated`] 区分真实窗口与估算兜底。
pub fn set_budget(session: &str, context_window: u64) -> u64 {
    let mut l = ledger().lock().unwrap_or_else(|e| e.into_inner());
    l.apply_budget(session, context_window)
}

/// `context.compact`：确定性压缩（快速路径，chat 自动压缩使用）。
pub fn context_compact(session: &str, bus: Option<&EventBus>) -> Value {
    let compaction_id = format!("cmp-{}", uuid::Uuid::new_v4());
    if let Some(b) = bus {
        b.publish(Envelope::new(
            EventType::Compaction,
            json!({
                "status": "started",
                "phase": "summarize",
                "compaction_id": compaction_id,
                "compactionId": compaction_id,
                "session_key": session,
                "key": session,
            }),
            session,
        ));
    }
    compact_and_publish(session, bus, &compaction_id, None)
}

/// `context.compact`：LLM 语义压缩（手动/网关路径，LLM 优先、确定性回退）。
pub async fn context_compact_async(session: &str, bus: Option<&EventBus>) -> Value {
    let compaction_id = format!("cmp-{}", uuid::Uuid::new_v4());
    if let Some(b) = bus {
        b.publish(Envelope::new(
            EventType::Compaction,
            json!({
                "status": "started",
                "phase": "summarize",
                "compaction_id": compaction_id,
                "compactionId": compaction_id,
                "session_key": session,
                "key": session,
            }),
            session,
        ));
    }
    // 第 2 层：LLM 语义摘要（失败/无 key → None → 确定性回退）。
    // 先按内容 hash 查缓存，命中则直接复用、跳过 LLM 调用。
    let llm_summary = {
        let entries = ledger()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .status(session)
            .entries;
        cached_llm_summary(&entries).await
    };
    compact_and_publish(session, bus, &compaction_id, llm_summary)
}

/// 核心：执行渐进压缩并发布生命周期事件（LLM 摘要已由调用方预生成）。
fn compact_and_publish(
    session: &str,
    bus: Option<&EventBus>,
    compaction_id: &str,
    llm_summary: Option<String>,
) -> Value {
    let (report, compact_error) = {
        let mut ledger = ledger().lock().unwrap_or_else(|e| e.into_inner());
        let report = ledger.compact(session, compaction_id, llm_summary);
        let compact_error = ledger.compact_error(session);
        (report, compact_error)
    };
    if let Some(error) = compact_error {
        if let Some(b) = bus {
            b.publish(Envelope::new(
                EventType::Compaction,
                json!({
                    "status": "failed",
                    "compacted": false,
                    "phase": "done",
                    "compaction_id": compaction_id,
                    "compactionId": compaction_id,
                    "session_key": session,
                    "key": session,
                    "safe_to_send": false,
                    "snapshot_persisted": false,
                    "rollback_available": false,
                    "error": error,
                }),
                session,
            ));
        }
        return json!({
            "compaction_id": compaction_id,
            "compactionId": compaction_id,
            "compacted": false,
            "safe_to_send": false,
            "snapshot_persisted": false,
            "rollback_available": false,
            "error": error,
            "session_key": session,
        });
    }
    match report {
        Some(r) => {
            if let Some(b) = bus {
                b.publish(Envelope::new(
                    EventType::Compaction,
                    json!({
                        "status": "completed",
                        "compacted": true,
                        "phase": "done",
                        "mode": r.mode,
                        "compression_ratio": r.compression_ratio,
                        "tokens_before": r.tokens_before,
                        "tokens_after": r.tokens_after,
                        "compaction_id": compaction_id,
                        "compactionId": compaction_id,
                        "summary": r.summary,
                        "compaction_record": r.compaction_record,
                        "session_key": session,
                        "key": session,
                        "safe_to_send": true,
                        "snapshot_persisted": true,
                        "rollback_available": true,
                    }),
                    session,
                ));
            }
            json!({
                "compaction_id": compaction_id,
                "compactionId": compaction_id,
                "compacted": true,
                "snapshot_persisted": true,
                "rollback_available": true,
                "mode": r.mode,
                "compression_ratio": r.compression_ratio,
                "tokens_before": r.tokens_before,
                "tokens_after": r.tokens_after,
                "summary": r.summary,
                "compaction_record": r.compaction_record,
                "session_key": session,
            })
        }
        None => {
            if let Some(b) = bus {
                b.publish(Envelope::new(
                    EventType::Compaction,
                    json!({
                        "status": "skipped",
                        "compacted": false,
                        "phase": "done",
                        "compaction_id": compaction_id,
                        "compactionId": compaction_id,
                        "session_key": session,
                        "key": session,
                        "safe_to_send": true,
                    }),
                    session,
                ));
            }
            json!({
                "compaction_id": compaction_id,
                "compactionId": compaction_id,
                "compacted": false,
                "summary": Value::Null,
                "session_key": session,
            })
        }
    }
}

/// `context.rollback`：回滚到最近一次预压缩快照（`/compact undo`）。
pub fn context_rollback(session: &str) -> Value {
    let ok = ledger()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .rollback(session);
    json!({
        "rolled_back": ok,
        "session_key": session,
        "message": if ok { "已回滚到压缩前上下文" } else { "无可用快照（尚未压缩或快照已清空）" },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp_ledger(tag: &str) -> (ContextLedger, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("mgt-ctx-{tag}-{}", uuid::Uuid::new_v4()));
        (ContextLedger::new(&dir), dir)
    }

    #[test]
    fn test_record_and_status_ratio() {
        let (mut l, _d) = tmp_ledger("rec");
        l.record("s1", "user", "hello world");
        l.record("s1", "assistant", "hi there");
        let ctx = l.status("s1");
        assert_eq!(ctx.entries.len(), 2);
        assert!(ctx.used_tokens() >= 2);
        assert_eq!(ctx.session, "s1");
        // 未知会话返回空台账
        assert_eq!(l.status("none").entries.len(), 0);
    }

    // ---- W1（2026-10-30）：流式 partial_text 落盘限流 -------------------------------
    //
    // 病灶：`orchestration/mod.rs` 的 TextDelta 分支每帧都调 `record_partial`，而台账是
    // **整份 JSON 原子重写** ⇒ 单轮写入字节数随回复长度平方增长（Codex 烧 SSD 的同形缺陷）。
    // 下面这组用例钉的是**两个口径必须分开**：内存即时、磁盘限流。

    /// 只看**盘上真的写了什么**（绕开内存缓存，否则测了个寂寞）。
    fn disk_partial(l: &ContextLedger, session: &str) -> Option<String> {
        let raw = std::fs::read_to_string(l.path(session)).expect("台账文件应存在");
        serde_json::from_str::<serde_json::Value>(&raw)
            .expect("台账 JSON 应可解析")
            .get("partial_text")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string())
    }

    #[test]
    fn partial_frames_are_immediate_in_memory_but_rate_limited_on_disk() {
        let (mut l, _d) = tmp_ledger("partial-throttle");
        let s = "s-partial-throttle";
        let t0 = now_ms();
        // 200 帧，帧间隔 1ms ⇒ 全程落在同一个限流窗口内。
        for i in 0..200u64 {
            l.set_partial(s, &format!("frame-{i}"), t0 + i);
        }
        assert_eq!(
            l.status(s).partial_text.as_deref(),
            Some("frame-199"),
            "内存必须读到最新帧：前端切走再切回不能落后一帧"
        );
        assert_eq!(
            disk_partial(&l, s).as_deref(),
            Some("frame-0"),
            "窗口内不得逐帧重写整份台账 —— 这正是平方写入的来源"
        );
    }

    #[test]
    fn partial_flush_happens_once_the_interval_elapses() {
        let (mut l, _d) = tmp_ledger("partial-interval");
        let s = "s-partial-interval";
        let t0 = now_ms();
        l.set_partial(s, "first", t0);
        l.set_partial(s, "still-within-window", t0 + PARTIAL_FLUSH_INTERVAL_MS - 1);
        assert_eq!(disk_partial(&l, s).as_deref(), Some("first"));
        l.set_partial(s, "after-window", t0 + PARTIAL_FLUSH_INTERVAL_MS);
        assert_eq!(
            disk_partial(&l, s).as_deref(),
            Some("after-window"),
            "跨过窗口必须补一次落盘，否则恢复点会一直停在第一轮"
        );
    }

    /// W1 的**回归网**：一轮流式回复只能按窗口落盘，不能按帧落盘。
    ///
    /// 改 W1 之前这里会失败：200 帧 ⇒ 200 次整档重写（且文件随帧越长越大 ⇒ 写入字节
    /// 平方增长）。断言写在**计数**上而不是 sleep 上，所以它在任何机器上都是确定的。
    #[test]
    fn streaming_frames_do_not_rewrite_the_ledger_once_per_frame() {
        let (mut l, _d) = tmp_ledger("w1-write-count");
        let s = "s-w1-write-count";
        let before = l.persist_calls.get();

        let t0 = 100_000_000;
        let mut partial = String::new();
        for i in 0..200u64 {
            partial.push_str(&format!("帧{i} "));
            l.set_partial(s, &partial, t0 + i); // 200 帧全落在同一个 1 s 窗口内
        }
        let within_window = l.persist_calls.get() - before;
        assert!(
            within_window <= 2,
            "200 帧在同一个限流窗口内最多只能落盘 2 次（第一帧建立恢复点 + 跨窗口补一次），实测 {within_window} 次 —— 逐帧落盘就是平方写入"
        );
        assert_eq!(
            l.status(s).partial_text.as_deref(),
            Some(partial.as_str()),
            "磁盘限流不能拖累内存：读到的一定是最新帧"
        );

        // 回合结束清位必须无条件落盘，并且作废窗口。
        l.set_partial(s, "", t0 + 200);
        assert_eq!(
            l.persist_calls.get() - before,
            within_window + 1,
            "回合边界必须补这一次落盘"
        );
        assert!(l.status(s).partial_text.is_none());
    }

    /// 跑一轮「K 帧流式回复」，返回 `(落盘次数, 落盘字节)`。
    ///
    /// `step_ms` 决定每帧之间的间隔：`1` ⇒ 全部落在同一个限流窗口内（W1 之后的真实
    /// 行为）；`PARTIAL_FLUSH_INTERVAL_MS` ⇒ 每帧都「到期」，等价于 **W1 之前**的
    /// 逐帧整档重写。同一个入口、同一份文本，只差时刻 —— 这样对照组不需要把生产
    /// 常量改掉再改回来（那种实测做完就没人能保证源文件还原干净）。
    fn run_streaming_turn(tag: &str, frames: u64, step_ms: u64) -> (usize, u64) {
        let (mut l, _d) = tmp_ledger(tag);
        let s = format!("s-{tag}");
        let mut partial = String::new();
        for i in 0..frames {
            // 每帧 ~36 字节增量 ⇒ 200 帧约 7 KB，接近一轮真实回复的量级。
            partial.push_str(&format!("f{i} 这是一段流式增量输出 payload "));
            l.set_partial(&s, &partial, i * step_ms);
        }
        // 真实流水线在回合结束时会把这轮回复**提交成 entry**（这一次整档重写两种口径
        // 都逃不掉）；不把它算进来的话，收益会被明显夸大。
        l.record(&s, "assistant", &partial);
        // 回合边界：这一轮说完必须清位并落盘，两种口径都逃不掉这一次写。
        l.clear_partial_state(&s);
        (l.persist_calls.get(), l.persist_bytes.get())
    }

    /// W1 的收益必须是**数字**（发布计划 §7：没有数字就宣称「省了 100 倍」＝伪完成）。
    ///
    /// 这里同时钉两件事：① 窗口限流确实只写两次；② 对照组（逐帧）确实写了 200 次 ——
    /// 没有 ② 的话，任何一次「把 set_partial 改成不落盘」的改动都会让对比假绿。
    #[test]
    fn windowed_flush_writes_orders_of_magnitude_fewer_bytes_than_per_frame() {
        const FRAMES: u64 = 200;
        let (windowed_calls, windowed_bytes) = run_streaming_turn("w1-windowed", FRAMES, 1);
        let (per_frame_calls, per_frame_bytes) =
            run_streaming_turn("w1-per-frame", FRAMES, PARTIAL_FLUSH_INTERVAL_MS);

        assert!(
            windowed_calls <= 3,
            "200 帧挤在一个窗口内最多落盘 3 次（首帧恢复点 + 提交 entry + 清位），实测 {windowed_calls} 次"
        );
        assert!(
            per_frame_calls as u64 >= FRAMES,
            "对照组必须真的逐帧落盘（W1 之前的行为），实测 {per_frame_calls} 次 —— 它不再逐帧就说明对比失效了"
        );
        assert!(
            per_frame_bytes >= 20 * windowed_bytes.max(1),
            "逐帧重写至少要多写 20 倍字节，实测只有 {per_frame_bytes} vs {windowed_bytes}"
        );
        println!(
            "W1 实测（{FRAMES} 帧 / 一轮回复）：逐帧落盘 {per_frame_calls} 次 · {per_frame_bytes} 字节 \
             → 窗口限流 {windowed_calls} 次 · {windowed_bytes} 字节；字节省 {} 倍，次数省 {} 倍",
            per_frame_bytes / windowed_bytes.max(1),
            per_frame_calls / windowed_calls.max(1)
        );
    }

    #[test]
    fn turn_boundary_clear_always_flushes_and_opens_next_window() {
        let (mut l, _d) = tmp_ledger("partial-boundary");
        let s = "s-partial-boundary";
        let t0 = now_ms();
        l.set_partial(s, "frame", t0);
        // 清位就发生在**同一毫秒**：限流绝不能把「这一轮结束了」挡在内存里。
        l.clear_partial_state(s);
        assert_eq!(l.status(s).partial_text, None);
        assert_eq!(
            disk_partial(&l, s),
            None,
            "清位必须当场落盘，否则进程重启会恢复出一段永远不会说完的部分文本"
        );
        // 窗口作废：下一轮第一帧应当立即留下恢复点。
        assert!(
            !l.partial_flushed_at.contains_key(s),
            "清位后必须作废限流记录"
        );
        l.set_partial(s, "next-turn-first-frame", t0);
        assert_eq!(
            disk_partial(&l, s).as_deref(),
            Some("next-turn-first-frame")
        );
    }

    #[test]
    fn partial_throttle_is_per_session() {
        let (mut l, _d) = tmp_ledger("partial-per-session");
        let t0 = now_ms();
        l.set_partial("s-a", "a-frame-1", t0);
        l.set_partial("s-a", "a-frame-2", t0 + 5);
        assert_eq!(disk_partial(&l, "s-a").as_deref(), Some("a-frame-1"));
        // B 会话在本进程第一次落盘：不能被 A 的窗口压住。
        l.set_partial("s-b", "b-frame-1", t0 + 6);
        assert_eq!(
            disk_partial(&l, "s-b").as_deref(),
            Some("b-frame-1"),
            "限流状态必须按会话隔离"
        );
    }

    /// 「崩溃」口径：窗口内被 kill 后重开，**已提交的历史必须还在**，
    /// 允许只恢复到窗口内第一个恢复点。这是采用限流的代价，不是缺陷。
    #[test]
    fn partial_throttle_never_loses_committed_entries() {
        let (mut l, d) = tmp_ledger("partial-entries");
        let s = "s-partial-entries";
        let t0 = now_ms();
        l.record(s, "user", "q1");
        for i in 0..50u64 {
            l.set_partial(s, &format!("f{i}"), t0 + i);
        }
        // 换一个实例从盘上读 = 进程重启（不能复用内存缓存，否则证明不了落盘）。
        let mut reopened = ContextLedger::new(&d);
        let ctx = reopened.status(s);
        assert_eq!(ctx.entries.len(), 1, "限流绝不能挡住已提交的历史");
        assert_eq!(ctx.entries[0].text, "q1");
        assert_eq!(
            ctx.partial_text.as_deref(),
            Some("f0"),
            "重启允许只恢复到窗口内第一个恢复点"
        );
    }

    /// 写入量的直接测量（W1 的验收口径，不是推算）：
    /// 同样 200 帧、同样真实量级的台账，
    /// **改动前** = 每帧一次「整档 + 累积 partial」的序列化重写（逐帧算，用的是旧代码那套
    /// `to_string_pretty`）；**改动后** = 盘上实际存在的那一次写的字节数（真实读文件）。
    ///
    /// 断言留 50× 余量：这条用例的作用是让「以后有人把限流改回每帧一写」立刻变红，
    /// 而不是记一个会随文案长度漂移的精确数字。
    #[test]
    fn partial_path_writes_orders_of_magnitude_fewer_bytes() {
        let (mut l, _d) = tmp_ledger("partial-bytes");
        let s = "s-partial-bytes";
        // 造一份真实量级的台账：20 轮 × 每轮 400 字符（本机活跃会话实测 7–32 KB 档）。
        for _ in 0..20 {
            l.record(s, "user", &"问".repeat(200));
            l.record(s, "assistant", &"答".repeat(200));
        }
        let base = l.status(s);
        let base_bytes = serde_json::to_string_pretty(&base).unwrap().len() as u64;
        assert!(
            base_bytes >= 8_000,
            "台账至少要有真实量级，否则这条测量没有意义：{base_bytes} B"
        );

        // 帧循环若每帧重写「整档 + 该帧的累积文本」，200 帧就是 200 次全量写，写放大按平方增长。
        let mut before = 0u64;
        let mut ghost = base.clone();
        for i in 1..=200u64 {
            ghost.partial_text = Some("x".repeat((i * 40) as usize));
            before += serde_json::to_string_pretty(&ghost).unwrap().len() as u64;
        }

        // 新实现：同一批帧全部落在一个窗口内 ⇒ 盘上只有一次写。
        let t0 = now_ms();
        for i in 1..=200u64 {
            l.set_partial(s, &"x".repeat((i * 40) as usize), t0 + i);
        }
        let after = std::fs::metadata(l.path(s)).unwrap().len();
        assert!(
            after * 50 < before,
            "改动前 {before} B vs 改动后 {after} B —— 写入放大没有被消掉"
        );
    }

    // ---- W2（2026-10-30）：序列化体积 + 空写剔除 ------------------------------------

    /// 盘上的原始字节（判断「到底有没有被重写」比看内容更直接）。
    fn disk_raw(l: &ContextLedger, session: &str) -> String {
        std::fs::read_to_string(l.path(session)).expect("台账文件应存在")
    }

    #[test]
    fn ledger_is_stored_compact_and_still_roundtrips() {
        let (mut l, d) = tmp_ledger("w2-compact");
        let s = "s-w2-compact";
        l.record(s, "user", "hello");
        l.record(s, "assistant", "world");
        let raw = disk_raw(&l, s);
        assert!(
            !raw.contains('\n'),
            "缩进对一份只有程序读的台账没有价值，只让每次重写多吐约 1/4 字节：{raw}"
        );
        // 换实例从盘上读 = 进程重启：compact 与 pretty 对 `from_str` 同价，
        // 这条断言才是「去掉 pretty 不影响读侧」的证明。
        let mut reopened = ContextLedger::new(&d);
        let ctx = reopened.status(s);
        assert_eq!(ctx.entries.len(), 2);
        assert_eq!(ctx.entries[1].text, "world");
    }

    #[test]
    fn zero_token_overhead_does_not_rewrite_the_ledger() {
        let (mut l, _d) = tmp_ledger("w2-noop");
        let s = "s-w2-noop";
        l.record(s, "user", "q");
        // 用哨兵字节占住文件：如果这次调用真的重写了台账，哨兵一定消失。
        let sentinel = r#"{"session":"s-w2-noop","entries":[],"overhead_tokens":0,"budget":0}"#;
        std::fs::write(l.path(s), sentinel).unwrap();

        let ratio = l.record_overhead(s, 0);
        assert_eq!(
            disk_raw(&l, s),
            sentinel,
            "0 token 不改变任何字节，不该整档重写"
        );
        // 占比口径必须与正常路径**完全一致**：短路省的是写盘，不是算数。
        // （不是 0.0 —— 已缓存的会话用的是默认 128k 预算，哨兵那串字节只是盘上内容，
        // 不会反向改写内存里的 ctx；这里若去比 0.0 就是在断言一个不存在的行为。）
        assert_eq!(ratio, l.status(s).ratio(), "短路只省写盘，不改口径");

        // 对照：真的有增量时**必须**落盘（否则这条剔除就变成了丢数据）。
        l.record_overhead(s, 7);
        assert_ne!(disk_raw(&l, s), sentinel);
        assert_eq!(l.status(s).overhead_tokens, 7);
    }

    #[test]
    fn zero_token_overhead_keeps_reporting_the_real_ratio() {
        let (mut l, _d) = tmp_ledger("w2-ratio");
        let s = "s-w2-ratio";
        {
            let mut ctx = l.load(s);
            ctx.budget = 1_000;
            l.persist(&ctx);
            l.sessions.insert(s.to_string(), ctx);
        }
        l.record(s, "user", "hello hello hello");
        let before = l.status(s).ratio();
        assert!(before > 0.0, "用例本身要成立：此时占比应已非零");
        // 走的是 ratio_only（不再 clone 整档），口径必须与直接读一致。
        assert_eq!(l.record_overhead(s, 0), before);
        assert!(l.record_overhead(s, 100) > before);
    }

    // ---- W4（2026-10-30）：台账目录字节预算 -------------------------------------------

    /// 预算回收的三条口径：认 `.json`、放过 `*.corrupt-*.json`、保住 mtime 最新一份。
    /// 用 1 字节预算驱动，免得测试真造 256 MB 文件。
    #[test]
    fn ledger_dir_prunes_oldest_but_keeps_quarantine_and_current() {
        let dir = std::env::temp_dir().join(format!("mgt-ctx-budget-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let old = dir.join("sess-old.json");
        let corrupt = dir.join("sess-z.corrupt-1.json");
        let newest = dir.join("sess-new.json");
        std::fs::write(&old, "a".repeat(2000)).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&corrupt, "c".repeat(2000)).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&newest, "n".repeat(2000)).unwrap();

        let removed = prune_ledger_dir(&dir, 1).unwrap();
        assert_eq!(removed.len(), 1, "只应回收最旧那一份: {removed:?}");
        assert!(!old.exists(), "超预算时最旧的一份台账必须被回收");
        assert!(corrupt.exists(), "损坏隔离件是唯一恢复凭据，不许被预算回收");
        assert!(newest.exists(), "最新一份可能就是当前会话，永不删");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 旧文件名把 `:` 与 `_` 混为一谈：`web:1` 与 `web_1` 共用一份文件并串会话。
    /// 单射编码必须让两者各自落盘、各自读回。
    #[test]
    fn colliding_session_keys_no_longer_share_one_ledger_file() {
        let (mut l, dir) = tmp_ledger("keys");
        l.record("web:1", "user", "colon session");
        l.record("web_1", "user", "underscore session");
        assert_eq!(l.status("web:1").entries.len(), 1);
        assert_eq!(l.status("web_1").entries.len(), 1);
        assert_eq!(l.status("web:1").entries[0].text, "colon session");
        assert_eq!(l.status("web_1").entries[0].text, "underscore session");
        let json_files = std::fs::read_dir(&l.dir)
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().map(|x| x == "json").unwrap_or(false))
            .count();
        assert_eq!(json_files, 2, "不同会话键必须各写一份台账");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 迁移前写下的台账仍然可读，但只有**内容里的 session 一致**才算属主；
    /// 读取后迁到单射文件名，旧文件移除（否则列表会扫出重复会话）。
    #[test]
    fn legacy_ledger_file_is_migrated_only_to_its_real_owner() {
        let (mut l, dir) = tmp_ledger("legacy");
        let mut legacy_ctx = SessionContext::new("web:1");
        legacy_ctx.entries.push(ContextEntry {
            role: "user".into(),
            text: "legacy".into(),
            tokens: 1,
            at_ms: 1,
        });
        std::fs::write(
            l.legacy_path("web:1"),
            serde_json::to_string(&legacy_ctx).unwrap(),
        )
        .unwrap();

        // 同形文件名的另一个键不得继承这份历史
        assert!(
            l.status("web_1").entries.is_empty(),
            "旧文件名同形不代表属主相同"
        );
        // 真正的属主读得到，并完成迁移
        assert_eq!(l.status("web:1").entries[0].text, "legacy");
        assert!(l.path("web:1").exists(), "应写入单射文件名");
        assert!(!l.legacy_path("web:1").exists(), "迁移后旧文件必须移除");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 捕获指定线程上的 WARN 日志（`with_default` 是线程局部的，并行跑安全）。
    fn capture_warn<T>(f: impl FnOnce() -> T) -> (T, String) {
        #[derive(Clone, Default)]
        struct Sink(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
        impl std::io::Write for Sink {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let buffer = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = Sink(buffer.clone());
        let subscriber = tracing_subscriber::fmt()
            .with_writer(move || sink.clone())
            .with_ansi(false)
            .with_max_level(tracing::Level::WARN)
            .finish();
        let out = tracing::subscriber::with_default(subscriber, f);
        let text = String::from_utf8_lossy(&buffer.lock().unwrap()).to_string();
        (out, text)
    }

    /// 损坏的台账不能只在内存里当空处理：随后的 `persist` 会原子覆盖同一路径，
    /// 静默回落等于把用户的历史文件永久抹掉，且日志里零证据。
    #[test]
    fn corrupt_ledger_is_quarantined_and_reported_instead_of_silently_replaced() {
        let (mut l, dir) = tmp_ledger("corrupt");
        let path = l.path("s-corrupt");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"{\"session\":\"s-corrupt\",\"entries\":[trunc").unwrap();

        let (ctx, logs) = capture_warn(|| l.status("s-corrupt"));
        assert!(ctx.entries.is_empty(), "损坏台账按空上下文继续");
        assert!(
            logs.contains("会话台账 JSON 损坏"),
            "损坏必须留下可诊断的日志，实际: {logs}"
        );

        let quarantined: Vec<_> = std::fs::read_dir(&l.dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".corrupt-"))
            .map(|e| e.path())
            .collect();
        assert_eq!(quarantined.len(), 1, "原文件必须被隔离保留，而不是就地丢弃");
        let kept = std::fs::read_to_string(&quarantined[0]).unwrap();
        assert!(
            kept.starts_with("{\"session\":\"s-corrupt\""),
            "隔离件必须是原始字节"
        );

        // 新的一轮记录不得覆盖隔离件（否则「先保留」毫无意义）
        l.record("s-corrupt", "user", "after corruption");
        assert!(quarantined[0].exists(), "后续落盘不得碰隔离件");
        assert_eq!(l.status("s-corrupt").entries.len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 落盘失败（父目录不可用）此前是 `let _ =` 静默吞掉 —— 台账会永远为空，
    /// 而表面上会话照常可聊。必须至少留一条 WARN。
    #[test]
    fn persist_write_failure_is_logged_not_swallowed() {
        let (mut l, dir) = tmp_ledger("wfail");
        // 把 context 目录换成同名文件：create_dir_all 与写入都会失败。
        let ctx_dir = l.dir.clone();
        std::fs::remove_dir_all(&ctx_dir).unwrap();
        std::fs::write(&ctx_dir, b"not a directory").unwrap();

        let (_, logs) = capture_warn(|| l.record("s-wfail", "user", "hello"));
        assert!(
            logs.contains("会话台账落盘失败"),
            "落盘失败必须留痕，实际: {logs}"
        );
        // 内存态仍然前进（落盘失败不应中断对话）
        assert_eq!(l.status("s-wfail").entries.len(), 1);

        let _ = std::fs::remove_file(&ctx_dir);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn remove_clears_memory_disk_and_snapshots() {
        let (mut l, dir) = tmp_ledger("remove");
        l.record("s-del", "user", "bye");
        let ctx = l.status("s-del");
        l.save_snapshot(&ctx, "cmp-x").expect("测试快照必须落盘");
        assert!(l.path("s-del").exists());
        assert!(l.snapshots_dir("s-del").exists());

        assert!(l.remove("s-del"), "应报告删掉了落盘文件");
        assert!(
            l.status("s-del").entries.is_empty(),
            "内存缓存也必须一并清掉（否则列表兜底会复活会话）"
        );
        assert!(!l.path("s-del").exists());
        assert!(!l.snapshots_dir("s-del").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// `sessions.reset` 的语义：「清空对话」= 模型也忘记，但工作区归属还在。
    ///
    /// 这条测试盯两件事：① 描述这段对话的状态全部归零，且**压缩快照**一并删掉
    /// （否则 `rollback` 会把用户刚清空的旧对话整段复活）；② 项目归属与预算
    /// 不被抹掉 —— 会话还在侧栏、还属于同一个工作区。
    #[test]
    fn reset_forgets_conversation_and_snapshots_but_keeps_workspace_binding() {
        let (mut l, dir) = tmp_ledger("reset");
        l.record("s-reset", "user", "记住这个暗号：青鸟");
        l.record_overhead("s-reset", 42);
        l.set_projects("s-reset", &["D:/proj/a".to_string()]);
        {
            let mut ctx = l.load("s-reset");
            ctx.budget = 9000;
            ctx.summary = Some("旧对话摘要".into());
            ctx.compaction_count = 2;
            ctx.last_mode = Some("deterministic".into());
            ctx.compression_ratio = Some(0.5);
            ctx.provider_tokens = 12_345;
            ctx.provider_tokens_at_ms = Some(999);
            ctx.compact_state = Some(crate::context::compact_state::collect_for(
                "s-reset", None, 1,
            ));
            l.save_snapshot(&ctx, "cmp-test").expect("测试快照必须落盘");
            l.persist(&ctx);
            l.sessions.insert("s-reset".to_string(), ctx);
        }
        assert!(l.snapshots_dir("s-reset").exists());

        assert!(l.reset("s-reset"), "有内容时必须如实回报清到了东西");

        let ctx = l.status("s-reset");
        assert!(ctx.entries.is_empty(), "模型历史必须真的被清空");
        assert_eq!(ctx.overhead_tokens, 0);
        assert!(ctx.summary.is_none(), "压缩摘要属于被清空的那段对话");
        assert_eq!(ctx.compaction_count, 0);
        assert_eq!(ctx.snapshot_count, 0);
        assert_eq!(ctx.provider_tokens, 0, "旧 provider 压力不得复活");
        assert!(ctx.provider_tokens_at_ms.is_none());
        assert!(ctx.compact_state.is_none(), "旧交接状态不得复活");
        assert_eq!(
            ctx.projects(),
            vec!["D:/proj/a".to_string()],
            "工作区归属必须保留"
        );
        assert_eq!(ctx.budget, 9000, "预算属于会话壳，不属于这段对话");
        assert!(!l.snapshots_dir("s-reset").exists(), "压缩快照必须删掉");
        assert!(!l.rollback("s-reset"), "清空后不得还能回滚出旧对话");

        // 重新从磁盘加载：清空必须已经落盘，而不是只改了内存
        let mut reread = ContextLedger::new(&dir);
        assert!(reread.status("s-reset").entries.is_empty());
        assert_eq!(reread.projects("s-reset"), vec!["D:/proj/a".to_string()]);

        assert!(!l.reset("s-reset"), "已经清空 → 第二次应回报未清到东西");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn migration_write_failure_keeps_legacy_file() {
        let (mut l, dir) = tmp_ledger("migration-write-failure");
        let session = "a:b";
        let new_path = l.path(session);
        std::fs::create_dir_all(&new_path).unwrap();
        let legacy = l.legacy_path(session);
        let ctx = SessionContext::new(session);
        std::fs::write(&legacy, serde_json::to_string(&ctx).unwrap()).unwrap();

        let _ = l.load(session);
        assert!(legacy.exists(), "新文件写不进时旧台账不得被删除");
        assert!(new_path.is_dir(), "失败夹具必须仍是目录而非被覆盖");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rollback_write_failure_keeps_snapshot_for_retry() {
        let (mut l, dir) = tmp_ledger("rollback-write-failure");
        let session = "rollback-write-failure";
        l.record(session, "user", "需要恢复的历史");
        let ctx = l.status(session);
        l.save_snapshot(&ctx, "cmp-rollback").unwrap();
        let path = l.path(session);
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir_all(&path).unwrap();

        assert!(!l.rollback(session), "台账写不进不得报告回滚成功");
        let snapshots = ContextLedger::snapshot_files_by_mtime(&l.snapshots_dir(session));
        assert_eq!(snapshots.len(), 1, "失败后快照必须保留供重试");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn compact_write_failure_is_not_a_completed_compaction() {
        let (mut l, dir) = tmp_ledger("compact-write-failure");
        let session = "compact-write-failure";
        for i in 0..20 {
            l.record(session, "user", &format!("第 {i} 条需要压缩的长文本"));
        }
        let path = l.path(session);
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir_all(&path).unwrap();

        let report = l.compact(session, "cmp-persist-fail", None);
        assert!(report.is_none(), "台账写失败不得返回压缩报告");
        assert!(l.compact_error(session).is_some());
        assert_eq!(
            ContextLedger::snapshot_files_by_mtime(&l.snapshots_dir(session)).len(),
            1
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn snapshot_count_reflects_pruned_files_on_disk() {
        let (l, dir) = tmp_ledger("snapshot-count");
        let ctx = SessionContext::new("snapshot-count");
        for i in 0..6 {
            let count = l.save_snapshot(&ctx, &format!("cmp-{i}")).unwrap();
            if i < 5 {
                assert_eq!(count, i + 1);
            } else {
                assert_eq!(count, 5, "超过上限后应按实际文件数封顶");
            }
        }
        assert_eq!(
            ContextLedger::snapshot_files_by_mtime(&l.snapshots_dir("snapshot-count")).len(),
            5
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// P2-9：多路径写入后按原序读出；只有旧字段时回退为单值。
    #[test]
    fn session_projects_multi_roundtrip_and_legacy_fallback() {
        let (mut l, dir) = tmp_ledger("projects");
        l.set_projects(
            "s-multi",
            &[
                "D:/proj/a".to_string(),
                "D:/proj/b".to_string(),
                "D:/proj/a".to_string(), // 重复 → 丢弃
            ],
        );
        assert_eq!(
            l.projects("s-multi"),
            vec!["D:/proj/a".to_string(), "D:/proj/b".to_string()],
            "多值必须去重且保持写入顺序"
        );
        assert_eq!(
            l.status("s-multi").project_path.as_deref(),
            Some("D:/proj/a"),
            "旧单值字段必须同步为第一个"
        );

        // 旧台账只有 project_path 字段 → 回退单值
        let mut legacy = SessionContext::new("s-legacy");
        legacy.project_path = Some("D:/proj/only".to_string());
        std::fs::write(l.path("s-legacy"), serde_json::to_string(&legacy).unwrap()).unwrap();
        assert_eq!(
            l.projects("s-legacy"),
            vec!["D:/proj/only".to_string()],
            "旧字段必须回退为单值"
        );

        // 两者都空 → 空 Vec
        assert!(l.projects("s-none").is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn budget_follows_model_window_with_output_reserve() {
        assert_eq!(budget_for_window(u64::MAX), 1_500_000, "饱和乘不得回绕");
        // 1M 窗口：预留 25% 输出空间，而不是固定 128K 提早丢历史
        assert_eq!(budget_for_window(1_000_000), 750_000);
        // 均衡档 64K：预算 48K
        assert_eq!(budget_for_window(65_536), 49_152);
        // Turbo 16K：不可压到不可用，钳到 32K 下限
        assert_eq!(budget_for_window(16_384), 32_000);
        // 未声明窗口：与回合层共用 ENGINE_DEFAULT_WINDOW 推导的保守预算
        assert_eq!(budget_for_window(0), UNKNOWN_WINDOW_BUDGET);
        assert_eq!(UNKNOWN_WINDOW_BUDGET, ENGINE_DEFAULT_WINDOW * 2 / 3);
        // 异常超大窗口：上限防呆
        assert_eq!(budget_for_window(10_000_000), 1_500_000);
    }

    /// 口径统一回归：窗口未知时，压缩触发点必须**严格小于**回合 token 上限。
    ///
    /// 压缩层用 128K、回合层用 64K 时，触发点（128K×0.85）永远大于回合上限
    /// （64K×0.60），压缩一次都触发不了，回合先被 token 预算掐断。
    #[test]
    fn unknown_window_compaction_triggers_before_turn_token_cap() {
        let mut ctx = SessionContext::new("unknown-window");
        ctx.context_window = 0;
        assert_eq!(
            ctx.budget, UNKNOWN_WINDOW_BUDGET,
            "未知窗口必须用统一的兜底预算"
        );
        let eff = effective_compaction_with(
            &ctx,
            &CompactionConfig::default(),
            &HandoffConfig::default(),
        );
        let turn_cap = crate::agent::turn_budget::token_cap_for_window(ENGINE_DEFAULT_WINDOW);
        assert!(turn_cap > 0, "回合 token 上限必须可计算");
        assert!(
            eff.trigger_tokens < turn_cap,
            "压缩触发点 {} 必须严格小于回合 token 上限 {turn_cap}，\
             否则压缩永远赶不上回合掐断",
            eff.trigger_tokens
        );
    }

    /// 展示口径 = 触发口径：provider 真实用量远大于本地估算时，`ratio()` 必须 > 1，
    /// 且压缩触发判断必须给出 `compact_required`。
    ///
    /// `ratio()` 必须按 `max(used_tokens, provider_tokens)` 计算：只算本地估算时，
    /// 同一会话会显示 100% 却不压缩，一路撑到 provider 400。
    #[test]
    fn ratio_counts_provider_usage_so_display_and_trigger_agree() {
        let (mut l, dir) = tmp_ledger("pressure-src");
        let session = "s-pressure-src";
        l.apply_budget(session, 10_000); // 10K 窗口 → 预算 clamp 到 32K
        l.record(session, "user", "hi");
        assert!(
            l.status(session).ratio() < 0.05,
            "本地估算本身必须很低，否则夹具不成立"
        );
        l.record_provider_usage(session, 48_000);
        let ctx = l.status(session);
        assert_eq!(ctx.pressure_tokens(), 48_000, "压力分子必须取较大观测值");
        assert!(
            ctx.ratio() > 1.0,
            "provider 用量必须进 ratio（实际 {}），否则展示与触发不同源",
            ctx.ratio()
        );
        let eff = effective_compaction_with(
            &ctx,
            &CompactionConfig::default(),
            &HandoffConfig::default(),
        );
        assert_eq!(
            eff.alert(),
            "compact_required",
            "ratio > 1 的同一读数必须直接要求压缩"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 窗口未知（0）时预算必须落盘，且 `window_estimated()` 为 true。
    ///
    /// 旧 [`set_budget`] 在 `window == 0` 时提前 return：换到「档案没给窗口」的模型后，
    /// 台账 `budget` 停在旧模型值，芯片分母与触发预算不同源（表现即
    /// 「上下文 100% 却不压缩」）。
    #[test]
    fn unknown_window_budget_is_persisted_and_marked_estimated() {
        let (mut l, dir) = tmp_ledger("budget-unknown");
        let session = "s-budget-unknown";
        l.apply_budget(session, 200_000); // 先按 200K 窗口：预算 150K，非估算
        assert_eq!(l.status(session).budget, 150_000);
        assert!(!l.status(session).window_estimated());

        let budget = l.apply_budget(session, 0); // 换到窗口未知的模型
        assert_eq!(budget, UNKNOWN_WINDOW_BUDGET);
        let ctx = l.status(session);
        assert_eq!(ctx.budget, UNKNOWN_WINDOW_BUDGET, "估算预算必须落盘");
        assert_eq!(ctx.context_window, 0, "窗口保留「未知」语义，不反推假窗口");
        assert!(ctx.window_estimated(), "必须有估算兜底标记");
        // 不只是内存：磁盘上也是这份预算（ratio 的分母与触发预算同源）
        let raw = std::fs::read_to_string(l.path(session)).expect("台账必须落盘");
        assert!(
            raw.contains(&format!("\"budget\":{}", UNKNOWN_WINDOW_BUDGET)),
            "磁盘台账必须带估算预算，实际片段缺失"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn test_compact_short_session_skips() {
        let (mut l, _d) = tmp_ledger("short");
        for i in 0..4 {
            l.record("s2", "user", &format!("msg {i}"));
        }
        assert!(l.compact("s2", "id", None).is_none(), "过短会话应跳过压缩");
        assert_eq!(l.status("s2").compaction_count, 0);
    }

    /// 缺陷回归（HIGH）：条目数少但 token 压力极高（几条巨大工具输出）**必须**压缩。
    ///
    /// 判定若只看 `entries.len() <= KEEP_RECENT_TURNS * 2`，少数巨型条目会被永久跳过，
    /// 直到撞上 provider 上下文窗口。此处把「按真实 token 压力判定」钉死。
    #[test]
    fn test_compact_few_entries_high_ratio_compacts() {
        let (mut l, _d) = tmp_ledger("fewhuge");
        let mut ctx = l.status("fh1");
        ctx.budget = 1000; // 小预算使 ratio 越过 COMPACT_SKIP_RATIO
        ctx.entries = (0..4)
            .map(|i| ContextEntry {
                role: if i % 2 == 0 { "user" } else { "assistant" }.into(),
                text: format!("巨大工具输出 {i} {}", "x".repeat(200)),
                tokens: 400,
                at_ms: i as u64,
            })
            .collect();
        l.sessions.insert("fh1".into(), ctx);
        assert!(
            l.status("fh1").ratio() >= COMPACT_SKIP_RATIO,
            "构造的少数大条目应处于高 token 压力"
        );
        let report = l.compact("fh1", "cmp-fh", None);
        assert!(
            report.is_some(),
            "条目少但高 token 压力必须触发压缩（缺陷回归）"
        );
        assert!(l.status("fh1").compaction_count >= 1);
    }

    /// 反向守卫：条目不多且 token 压力低（小消息、低 ratio）→ 仍应跳过，不做无谓工作。
    #[test]
    fn test_compact_many_tiny_entries_low_ratio_skips() {
        let (mut l, _d) = tmp_ledger("manytiny");
        let mut ctx = l.status("mt1");
        ctx.budget = UNKNOWN_WINDOW_BUDGET; // 未知窗口的保守预算，条目虽多但 token 极小
        ctx.entries = (0..KEEP_RECENT_TURNS * 2)
            .map(|i| ContextEntry {
                role: "user".into(),
                text: format!("hi {i}"),
                tokens: 2,
                at_ms: i as u64,
            })
            .collect();
        l.sessions.insert("mt1".into(), ctx);
        assert!(
            l.status("mt1").ratio() < COMPACT_SKIP_RATIO,
            "小消息应处于低 token 压力"
        );
        assert!(
            l.compact("mt1", "cmp-mt", None).is_none(),
            "低压力下不应压缩（无谓工作）"
        );
    }

    #[test]
    fn compact_aborts_when_precompact_snapshot_cannot_be_written() {
        let (mut l, dir) = tmp_ledger("snapshot-write-failure");
        for i in 0..20 {
            l.record("s-snapshot-fail", "user", &format!("第 {i} 步的原始上下文"));
            l.record(
                "s-snapshot-fail",
                "assistant",
                &format!("第 {i} 步的原始回复"),
            );
        }
        let before = l.status("s-snapshot-fail");
        std::fs::write(
            dir.join("context").join("snapshots"),
            "blocks snapshot directory",
        )
        .expect("创建快照目录阻挡文件");

        let report = l.compact("s-snapshot-fail", "cmp-must-not-complete", None);
        assert!(
            report.is_none(),
            "快照写失败时必须禁止压缩，不得返回成功报告"
        );
        assert!(
            l.compact_error("s-snapshot-fail")
                .as_deref()
                .is_some_and(|e| e.contains("快照")),
            "调用方必须能读到快照失败原因"
        );
        let after = l.status("s-snapshot-fail");
        assert_eq!(after.compaction_count, before.compaction_count);
        assert_eq!(after.snapshot_count, before.snapshot_count);
        assert_eq!(after.entries.len(), before.entries.len());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_compact_keeps_tail_and_summary() {
        let (mut l, _d) = tmp_ledger("tail");
        // 20 轮 user/assistant 交替
        for i in 0..20 {
            l.record("s3", "user", &format!("关键任务：实现第 {i} 步功能"));
            l.record("s3", "assistant", &format!("下一步，继续第 {} 项", i + 1));
        }
        l.record_overhead("s3", 1_000);
        let overhead_before = l.status("s3").overhead_tokens;
        let report = l.compact("s3", "cmp-1", None).expect("长会话应压缩");
        assert!(report.summary.contains("## 会话摘要"));
        assert!(report.summary.contains("关键决策"));
        assert_eq!(report.mode, "deterministic");
        assert!(report.tokens_before > report.tokens_after);
        assert!(report.compression_ratio > 0.0);
        // E13：压缩必须覆盖**可见历史的开头**，不能只压中间一段。
        // 第 0 步只存在于最早那条 user 消息里；摘要里出现它，说明压缩窗口
        // 是从会话起点算起的，而不是从某个保留锚点之后才开始的。
        assert!(
            report.summary.contains("第 0 步"),
            "摘要必须覆盖最早的可见历史：{}",
            report.summary
        );
        let ctx = l.status("s3");
        assert!(ctx.compaction_count >= 1);
        // 压缩后条目 = 摘要 1 + 保留最近 KEEP_RECENT_TURNS 条
        assert_eq!(ctx.entries.len(), 1 + KEEP_RECENT_TURNS);
        // 最近一轮原文必须原样保留；被压掉的早期条目不得再以原文出现。
        let tail: Vec<&str> = ctx
            .entries
            .iter()
            .skip(1)
            .map(|e| e.text.as_str())
            .collect();
        assert!(
            tail.iter().any(|t| t.contains("第 19 步")),
            "最近条目必须原样保留：{tail:?}"
        );
        assert!(
            !tail.iter().any(|t| t.contains("第 0 步")),
            "已压缩的早期条目不应再以原文出现：{tail:?}"
        );
        assert!(
            ctx.overhead_tokens < overhead_before,
            "工具开销必须随历史收缩"
        );
        assert!(ctx.summary.is_some());
        assert_eq!(ctx.last_mode.as_deref(), Some("deterministic"));
        assert!(ctx.compression_ratio.unwrap_or(0.0) > 0.0);
        assert!(ctx.snapshot_count >= 1, "压缩应保存预压缩快照");
    }

    /// M1 Task 4：压缩必须留下**结构化交接状态**，且空白可解释。
    ///
    /// 这里刻意用未绑定项目的会话（`project_path == None`）：`branch` 必须是 `None`
    /// 而不是 `""`/`"main"`，并且每个取不到的字段都要在 `source_gaps` 里点名 ——
    /// 这是 AGENTS.md R57「『不知道』不得被渲染成『不存在』」的落盘版。
    #[test]
    fn test_compact_writes_structured_state_with_explainable_gaps() {
        let (mut l, d) = tmp_ledger("cstate");
        for i in 0..20 {
            l.record("s9", "user", &format!("交接任务 {i}：修 FTS5"));
            l.record("s9", "assistant", &format!("已完成 {i}"));
        }
        l.compact("s9", "cmp-9", None).expect("长会话应压缩");
        let state = l
            .status("s9")
            .compact_state
            .clone()
            .expect("压缩后必须有交接状态");
        assert!(
            state.branch.is_none(),
            "未绑定项目不得凭空给分支：{:?}",
            state.branch
        );
        assert!(
            state.source_gaps.iter().any(|g| g.contains("branch")),
            "空白必须可解释：{:?}",
            state.source_gaps
        );
        assert!(state.generated_at_ms > 0, "必须有生成时间");
        assert!(state.snapshot_count >= 1);
        // 换一个**全新实例**从磁盘读回：证明落盘真的带了这一栏（内存缓存不算）。
        let mut l2 = ContextLedger::new(&d);
        assert!(
            l2.status("s9").compact_state.is_some(),
            "交接状态必须落盘并能重新解析"
        );
    }

    #[test]
    fn test_snip_long_folds_head_tail() {
        let long = "头".repeat(100) + &"中".repeat(900) + &"尾".repeat(100);
        let s = snip_long(&long);
        assert!(s.contains("头"), "应保留头部");
        assert!(s.contains("尾"), "应保留尾部");
        assert!(s.contains("省略"), "应标注省略");
        assert!(s.len() < long.len(), "折叠后应显著变短");
        // 短文本不折叠
        assert_eq!(snip_long("short"), "short");
    }

    #[test]
    fn test_context_sessions_enumerates_ledger_json() {
        // context_sessions 扫描测试隔离的台账目录；写一个临时台账 JSON 验证枚举，
        // 断言后立即删除（绝不碰真实 data_dir）。
        let dir = context_dir();
        let _ = std::fs::create_dir_all(&dir);
        let probe = format!("mgt-ctx-enum-{}", uuid::Uuid::new_v4());
        let path = dir.join(format!("{probe}.json"));
        let ctx = SessionContext {
            session: probe.clone(),
            entries: vec![
                ContextEntry {
                    role: "user".into(),
                    text: "帮我做一个 fps 射击游戏".into(),
                    tokens: 12,
                    at_ms: 1_700_000_000_000,
                },
                ContextEntry {
                    role: "assistant".into(),
                    text: "好的，开始构建".into(),
                    tokens: 8,
                    at_ms: 1_700_000_000_500,
                },
            ],
            budget: UNKNOWN_WINDOW_BUDGET,
            compaction_count: 0,
            last_compact_ms: None,
            summary: None,
            last_mode: None,
            compression_ratio: None,
            snapshot_count: 0,
            project_path: None,
            project_paths: Vec::new(),
            partial_text: None,
            overhead_tokens: 0,
            provider_tokens: 0,
            provider_tokens_at_ms: None,
            context_window: 0,
            compact_state: None,
        };
        let write = std::fs::write(&path, serde_json::to_string(&ctx).unwrap());
        assert!(write.is_ok(), "临时台账写入失败");
        let summaries = context_sessions();
        let hit = summaries.iter().find(|s| s.session == probe);
        assert!(hit.is_some(), "context_sessions 应枚举到临时台账");
        let hit = hit.unwrap();
        assert_eq!(hit.message_count, 2);
        assert_eq!(hit.updated_ms, 1_700_000_000_500);
        // 标题口径 = 首条用户消息（与 sessions.db 的 generate_summary 一致）；
        // 取最后一条 assistant 输出会让侧栏出现「回复正文当标题」的重复行。
        assert!(
            hit.title.contains("fps"),
            "标题应取首条用户消息，而不是最后一条回复：{}",
            hit.title
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn turn_boundary_without_prefix_pin_reports_unknown_not_true() {
        let session = format!("no-prefix-{}", uuid::Uuid::new_v4());
        let value = turn_boundary(&session, None, None);
        assert!(value["prefix_unchanged"].is_null());
    }

    #[test]
    fn test_rollback_restores_pre_compact() {
        let (mut l, _d) = tmp_ledger("rollback");
        for i in 0..20 {
            l.record("rb1", "user", &format!("任务 {i}"));
            l.record("rb1", "assistant", &format!("回复 {i}"));
        }
        let before = l.status("rb1").entries.len();
        let r = l.compact("rb1", "cmp-1", None).expect("应压缩");
        assert!(l.status("rb1").entries.len() < before);
        assert!(r.tokens_before > 0);
        // 回滚恢复
        assert!(l.rollback("rb1"), "应能回滚");
        let ctx = l.status("rb1");
        assert_eq!(ctx.entries.len(), before, "回滚后条目数应恢复");
        assert!(ctx.summary.is_none(), "回滚后摘要应清空");
        // 无快照时回滚失败
        let (mut l2, _d2) = tmp_ledger("noroll");
        assert!(!l2.rollback("none"), "无快照应返回 false");
    }

    #[test]
    fn test_compact_llm_summary_used_when_provided() {
        let (mut l, _d) = tmp_ledger("llmsum");
        for i in 0..20 {
            l.record("llm1", "user", &format!("任务 {i}"));
            l.record("llm1", "assistant", &format!("回复 {i}"));
        }
        let report = l
            .compact("llm1", "cmp-9", Some("## 会话摘要\nLLM 生成的摘要".into()))
            .expect("应压缩");
        assert_eq!(report.mode, "llm");
        assert!(report.summary.contains("LLM 生成的摘要"));
        assert_eq!(l.status("llm1").last_mode.as_deref(), Some("llm"));
    }

    #[test]
    fn test_estimate_tokens_never_zero() {
        assert_eq!(estimate_tokens(""), 1);
        assert_eq!(estimate_tokens("abc"), 1);
        assert!(estimate_tokens("abcdefghij") >= 3);
    }

    /// 缺陷回归（MEDIUM）：相同内容的第二次压缩必须复用 `SummaryCache` 缓存的摘要，
    /// 不再重复跑确定性/LLM 摘要计算（内容 hash 键）。
    #[test]
    fn test_summary_cache_reuses_second_compaction() {
        let raw = vec![
            ContextEntry {
                role: "user".into(),
                text: "帮我重构登录模块并写测试".into(),
                tokens: 10,
                at_ms: 1,
            },
            ContextEntry {
                role: "assistant".into(),
                text: "决定采用 tokens.rs 方案".into(),
                tokens: 10,
                at_ms: 2,
            },
        ];
        let folded: Vec<ContextEntry> = raw
            .iter()
            .map(|e| ContextEntry {
                role: e.role.clone(),
                text: snip_long(&e.text),
                tokens: e.tokens,
                at_ms: e.at_ms,
            })
            .collect();
        let mut cache = SummaryCache::new(16, 60);
        let (s1, m1) = select_summary(&mut cache, &raw, &folded, None);
        assert_eq!(m1, "deterministic");
        assert_eq!(cache.stats.misses, 1, "首次应未命中并写入");
        let (s2, m2) = select_summary(&mut cache, &raw, &folded, None);
        assert_eq!(m2, "deterministic");
        assert_eq!(s2, s1, "相同内容的第二次压缩必须复用缓存摘要");
        assert_eq!(cache.stats.hits, 1, "第二次必须命中缓存");
    }

    #[test]
    fn test_auto_compact_trigger_on_over_budget() {
        // 模拟 chat 链路：usage 越触发线（alert == compact_required）→ 自动压缩，压缩率可度量
        let (mut l, _d) = tmp_ledger("autocompact");
        // 注入小预算 + 超量 entries，使 ratio 越过 COMPACT_RATIO（0.85）
        let mut ctx = l.status("ac1");
        ctx.budget = 100;
        ctx.entries = (0..30)
            .map(|i| ContextEntry {
                role: if i % 2 == 0 { "user" } else { "assistant" }.into(),
                text: format!("关键任务 msg {i} {}", "x".repeat(20)),
                tokens: 40,
                at_ms: i as u64,
            })
            .collect();
        l.sessions.insert("ac1".into(), ctx);
        // 达到触发线：context_status 应判 alert == compact_required
        assert!(
            l.status("ac1").ratio() >= COMPACT_RATIO,
            "使用率应越过压缩触发线"
        );
        // 触发压缩（chat 链路 `if alert==compact_required { context_compact }`）
        let report = l.compact("ac1", "auto-1", None).expect("超预算应自动压缩");
        assert!(
            (0.0..=1.0).contains(&report.compression_ratio),
            "压缩率应在 [0,1]：{}",
            report.compression_ratio
        );
        let after = l.status("ac1");
        assert!(after.compaction_count >= 1);
        assert!(after.compression_ratio.is_some(), "压缩率应可度量");
        assert_eq!(after.last_mode.as_deref(), Some("deterministic"));
    }

    #[test]
    fn test_build_summary_extracts_sections() {
        let entries = vec![
            ContextEntry {
                role: "user".into(),
                text: "帮我重构登录模块并写测试".into(),
                tokens: 10,
                at_ms: 1,
            },
            ContextEntry {
                role: "assistant".into(),
                text: "决定采用 tokens.rs 方案".into(),
                tokens: 10,
                at_ms: 2,
            },
            ContextEntry {
                role: "user".into(),
                text: "下一步需要处理边界情况".into(),
                tokens: 10,
                at_ms: 3,
            },
            ContextEntry {
                role: "assistant".into(),
                text: "改动 src/auth.rs 完成".into(),
                tokens: 10,
                at_ms: 4,
            },
        ];
        let s = build_summary(&entries);
        assert!(s.contains("目标"));
        assert!(s.contains("采用 tokens.rs 方案"));
        assert!(s.contains("下一步需要处理边界情况"));
        assert!(s.contains("src/auth.rs"));
    }

    #[test]
    fn test_persist_roundtrip() {
        let (mut l, dir) = tmp_ledger("persist");
        l.record("p1", "user", "持久化测试");
        drop(l);
        let mut l2 = ContextLedger::new(&dir);
        let ctx = l2.status("p1");
        assert_eq!(ctx.entries.len(), 1);
        assert_eq!(ctx.entries[0].text, "持久化测试");
    }

    /// 删除测试台账中的临时会话文件（in-memory 条目无碍）。
    fn cleanup_ledger_file(session: &str) {
        let _ = std::fs::remove_file(context_dir().join(format!("{session}.json")));
        let _ = std::fs::remove_file(
            context_dir().join(format!("{}.json", safe_session_file_name(session))),
        );
    }

    #[test]
    fn test_overhead_raises_used_and_ratio() {
        let (mut l, _d) = tmp_ledger("overhead");
        l.record("ov1", "user", "hello world");
        let before = l.status("ov1");
        let used_before = before.used_tokens();
        let ratio_before = before.ratio();
        let r = l.record_overhead("ov1", 500);
        let after = l.status("ov1");
        assert_eq!(after.overhead_tokens, 500, "overhead 应被累计");
        assert!(
            after.used_tokens() > used_before,
            "overhead 应抬升 used_tokens：{used_before} -> {}",
            after.used_tokens()
        );
        assert!(
            after.ratio() > ratio_before,
            "overhead 应抬升 ratio：{ratio_before} -> {}",
            after.ratio()
        );
        assert!(
            (r - after.ratio()).abs() < 1e-12,
            "record_overhead 返回值应等于最新 ratio"
        );
        // 饱和累加：再次叠加应继续增长
        l.record_overhead("ov1", 1000);
        assert_eq!(l.status("ov1").overhead_tokens, 1500);
    }

    #[test]
    fn test_record_tool_output_accounts_large_output() {
        // 走全局台账：record_tool_output 是唯一对外的写入入口，context_status 读取同一单例。
        let session = format!("mgt-ctx-tool-{}", uuid::Uuid::new_v4());
        let big = "x".repeat(40_000); // 拉丁字符 ≈ 10k token，远超普通对话
        let expected = estimate_tokens(&big);
        assert!(expected > 5_000, "大工具输出应估算出大量 token：{expected}");
        let ratio = record_tool_output(&session, "shell", &big);
        let status = context_status(&session);
        assert_eq!(
            status["overhead_tokens"].as_u64(),
            Some(expected),
            "大工具输出应完整计入 overhead"
        );
        assert_eq!(status["used_tokens"].as_u64(), Some(expected));
        assert!(ratio > 0.0);
        // 空/纯空白输出不计（返回当前占比，overhead 不变）
        let r0 = record_tool_output(&session, "shell", "   ");
        assert_eq!(
            context_status(&session)["overhead_tokens"].as_u64(),
            Some(expected),
            "空输出不应改变 overhead"
        );
        assert!((r0 - ratio).abs() < 1e-12);
        cleanup_ledger_file(&session);
    }

    /// E12 回归：工具输出**真正进入模型上下文**时按完整文本记账，事件桥随后收到
    /// 同一条结果（按同一 `call_id`）不得重复计数。
    #[test]
    fn test_record_tool_output_at_context_counts_full_once() {
        let session = format!("mgt-ctx-e12-full-{}", uuid::Uuid::new_v4());
        let big = "x".repeat(40_000); // 拉丁字符 ≈ 10k token
        let expected = estimate_tokens(&big);
        assert!(expected > 5_000, "40k 字符应估算出大量 token：{expected}");

        // 引擎侧：完整输出进上下文 → 计满
        record_tool_output_at_context(&session, Some("call-1"), "read_file", &big);
        assert_eq!(
            context_status(&session)["overhead_tokens"].as_u64(),
            Some(expected),
            "完整输出必须计满（而不是摘要的个位数）"
        );

        // 事件桥兜底：同一 call_id 的同一条结果 → 跳过（即便事件只带摘要）
        record_tool_output_event_fallback(&session, Some("call-1"), "read_file", "ok");
        assert_eq!(
            context_status(&session)["overhead_tokens"].as_u64(),
            Some(expected),
            "同一工具结果被引擎与事件桥各看到一次时只能记一次"
        );

        // 另一次真实调用（不同 call_id）即使输出完全相同，也必须各记一次
        record_tool_output_at_context(&session, Some("call-2"), "read_file", &big);
        assert_eq!(
            context_status(&session)["overhead_tokens"].as_u64(),
            Some(expected * 2),
            "不同调用 id 的相同输出是两次真实上下文开销"
        );

        let ratio = context_status(&session)["ratio"].as_f64().unwrap_or(0.0);
        assert!(ratio > 0.1, "40k×2 字符输出应显著抬升 ratio：{ratio}");
        cleanup_ledger_file(&session);
    }

    /// 入参与输出共用同一 `call_id` 但必须分别记账：槽位不同（`in` / `out`），
    /// 否则「入参已记 → 输出被误判重复而丢掉」。事件桥重复收到时两边都要跳过。
    #[test]
    fn test_tool_input_and_output_dedupe_independently() {
        let session = format!("mgt-ctx-inout-{}", uuid::Uuid::new_v4());
        let input = r#"{"path":"src/main.rs"}"#;
        let output = "file body";
        let expected = estimate_tokens(input) + estimate_tokens(output);

        record_tool_input_at_context(&session, Some("call-1"), "read_file", input);
        record_tool_output_at_context(&session, Some("call-1"), "read_file", output);
        assert_eq!(
            context_status(&session)["overhead_tokens"].as_u64(),
            Some(expected),
            "入参与输出必须各记一次，不能互相吞掉"
        );

        // 网关桥/计划 tap 随后看到同两条事件 → 都跳过
        record_tool_input_event_fallback(&session, Some("call-1"), "read_file", input);
        record_tool_output_event_fallback(&session, Some("call-1"), "read_file", output);
        assert_eq!(
            context_status(&session)["overhead_tokens"].as_u64(),
            Some(expected),
            "重复事件不得二次计入"
        );
        cleanup_ledger_file(&session);
    }

    /// 无 `call_id`（部分本地模型不带 id）时按「工具名 + 内容 hash」去重：
    /// 引擎侧仍对每次真实调用各记一次，事件桥只跳过已登记的那些。
    #[test]
    fn test_tool_output_dedupes_without_call_id_by_content() {
        let session = format!("mgt-ctx-e12-noid-{}", uuid::Uuid::new_v4());
        let text = "same tool output";
        let one = estimate_tokens(text);

        // 两次真实调用（都无 id）→ 各记一次
        record_tool_output_at_context(&session, None, "shell", text);
        record_tool_output_at_context(&session, None, "shell", text);
        assert_eq!(
            context_status(&session)["overhead_tokens"].as_u64(),
            Some(one * 2)
        );

        // 桥随后收到这两条事件 → 全部跳过（引擎已登记）
        record_tool_output_event_fallback(&session, None, "shell", text);
        record_tool_output_event_fallback(&session, None, "shell", text);
        assert_eq!(
            context_status(&session)["overhead_tokens"].as_u64(),
            Some(one * 2),
            "无 call_id 时也必须靠内容键去重"
        );
        cleanup_ledger_file(&session);
    }

    /// 失败结果按实际错误文本计；空输出（实际文本为空）不改变台账。
    #[test]
    fn test_tool_output_event_fallback_counts_failure_and_skips_empty() {
        let session = format!("mgt-ctx-e12-fail-{}", uuid::Uuid::new_v4());
        let err_text = "[工具错误 E_TIMEOUT] shell_exec 超时 120s";
        let expected = estimate_tokens(err_text);

        record_tool_output_event_fallback(&session, Some("call-f"), "shell_exec", err_text);
        assert_eq!(
            context_status(&session)["overhead_tokens"].as_u64(),
            Some(expected),
            "失败的工具结果不得因失败而跳过记账"
        );

        record_tool_output_event_fallback(&session, Some("call-e"), "shell_exec", "   ");
        assert_eq!(
            context_status(&session)["overhead_tokens"].as_u64(),
            Some(expected),
            "空输出不改变台账"
        );
        cleanup_ledger_file(&session);
    }

    #[test]
    fn test_context_status_surfaces_overhead() {
        let session = format!("mgt-ctx-status-{}", uuid::Uuid::new_v4());
        record_overhead(&session, 1234);
        let v = context_status(&session);
        assert!(
            v.get("overhead_tokens").is_some(),
            "context_status 必须暴露 overhead_tokens（使此前的漏记可观测）"
        );
        assert_eq!(v["overhead_tokens"].as_u64(), Some(1234));
        assert_eq!(v["used_tokens"].as_u64(), Some(1234));
        cleanup_ledger_file(&session);
    }

    #[test]
    fn test_legacy_json_without_overhead_deserializes() {
        // 旧版磁盘 JSON 无 overhead_tokens / partial_text 字段 → serde(default) 回退为 0/None
        let legacy = r#"{
            "session": "legacy1",
            "entries": [],
            "budget": 128000,
            "compaction_count": 0,
            "last_compact_ms": null,
            "summary": null,
            "last_mode": null,
            "compression_ratio": null,
            "snapshot_count": 0,
            "project_path": null
        }"#;
        let ctx: SessionContext = serde_json::from_str(legacy).expect("旧 JSON 必须仍可反序列化");
        assert_eq!(ctx.overhead_tokens, 0, "缺失字段应回退为 0");
        assert_eq!(ctx.partial_text, None);
        assert_eq!(ctx.used_tokens(), 0);
    }

    fn ctx_with(window: u64, budget: u64, used: u64) -> SessionContext {
        SessionContext {
            session: "policy-test".to_string(),
            entries: vec![ContextEntry {
                role: "user".to_string(),
                text: "x".repeat(used as usize),
                tokens: used,
                at_ms: 1,
            }],
            budget,
            compaction_count: 0,
            last_compact_ms: None,
            summary: None,
            last_mode: None,
            compression_ratio: None,
            snapshot_count: 0,
            project_path: None,
            project_paths: Vec::new(),
            partial_text: None,
            overhead_tokens: 0,
            provider_tokens: 0,
            provider_tokens_at_ms: None,
            context_window: window,
            compact_state: None,
        }
    }

    #[test]
    fn compaction_evidence_wires_execution_layer_into_production_path() {
        // 大窗口 + 高压力：策略触发点 1M×0.80=800K，用量 850K 越限 → 执行层必须给出
        // 可回放计划记录。这是「休眠执行层接进生产路径」的回归守卫。
        let ctx = ctx_with(1_000_000, 750_000, 850_000);
        let rec = compaction_evidence(&ctx).expect("压力越限应产出治理记录");
        assert_eq!(rec["backend"].as_str(), Some("offline"));
        assert_eq!(rec["before"].as_u64(), Some(850_000));
        assert!(rec["after"].as_u64().unwrap() < 850_000, "投影必须真的收缩");
        assert!(rec["pressure_permille"].is_u64());
        let stages = rec["stages"].as_array().expect("stages 必须是数组");
        assert!(!stages.is_empty(), "越限计划至少含一级");
        for s in stages {
            assert!(s["before"].is_u64(), "整数口径：浮点会破坏重放字节相等");
            assert!(s["after"].is_u64());
        }
        // 未越限 → 无策略计划（手动压缩仍物理执行，只是没有治理证据）。
        let calm = ctx_with(1_000_000, 750_000, 100_000);
        assert!(compaction_evidence(&calm).is_none());
    }

    #[test]
    fn policy_uses_window_ratio_not_a_fixed_token_ceiling() {
        // 1M 窗口、用掉 250K：固定 250K 硬数会误判「必须压缩」，窗口比例不应。
        let ctx = ctx_with(1_000_000, 750_000, 250_000);
        let eff = effective_compaction_with(
            &ctx,
            &CompactionConfig::default(),
            &HandoffConfig::default(),
        );
        assert_eq!(eff.mode, "policy");
        assert_eq!(eff.trigger_tokens, 800_000, "1M × 0.80");
        assert_eq!(eff.alert(), "normal");
        assert!(eff.handoff_tokens == 600_000, "软阈值 1M × 0.60");
        assert!(eff.hard_tokens == 920_000, "硬上界 1M × 0.92");
    }

    #[test]
    fn policy_triggers_at_window_ratio() {
        let ctx = ctx_with(200_000, 150_000, 160_000);
        let eff = effective_compaction_with(
            &ctx,
            &CompactionConfig::default(),
            &HandoffConfig::default(),
        );
        assert_eq!(eff.trigger_tokens, 160_000);
        assert_eq!(eff.alert(), "compact_required");
        assert!(eff.handoff_ready());
        assert!(!eff.hard_ready());
    }

    #[test]
    fn small_window_is_protected_by_headroom() {
        let ctx = ctx_with(32_000, 24_000, 20_000);
        let eff = effective_compaction_with(
            &ctx,
            &CompactionConfig::default(),
            &HandoffConfig::default(),
        );
        // min(32000×0.8=25600, 32000−8192−8192=15616) = 15616
        assert_eq!(eff.trigger_tokens, 15_616);
        assert_eq!(eff.alert(), "compact_required");
    }

    #[test]
    fn unknown_window_falls_back_to_legacy_budget_ratio() {
        let ctx = ctx_with(0, 100_000, 90_000);
        let eff = effective_compaction_with(
            &ctx,
            &CompactionConfig::default(),
            &HandoffConfig::default(),
        );
        assert_eq!(eff.mode, "legacy");
        assert_eq!(eff.trigger_tokens, 85_000);
        assert_eq!(eff.alert(), "compact_required");
    }

    #[test]
    fn disabling_policy_returns_legacy_even_with_window() {
        let ctx = ctx_with(200_000, 150_000, 120_000);
        let compaction = CompactionConfig {
            enabled: false,
            ..CompactionConfig::default()
        };
        let eff = effective_compaction_with(&ctx, &compaction, &HandoffConfig::default());
        assert_eq!(eff.mode, "legacy");
        assert_eq!(eff.trigger_tokens, legacy_trigger(150_000));
    }

    #[test]
    fn handoff_soft_threshold_and_hard_ceiling_are_window_ratios() {
        let ctx = ctx_with(200_000, 150_000, 130_000);
        let eff = effective_compaction_with(
            &ctx,
            &CompactionConfig::default(),
            &HandoffConfig::default(),
        );
        assert!(eff.handoff_ready(), "130K ≥ 200K×0.60");
        assert!(!eff.hard_ready(), "130K < 200K×0.92");
        let hard = ctx_with(200_000, 150_000, 185_000);
        let eff_hard = effective_compaction_with(
            &hard,
            &CompactionConfig::default(),
            &HandoffConfig::default(),
        );
        assert!(eff_hard.hard_ready(), "185K ≥ 200K×0.92");
    }

    #[test]
    fn hard_ceiling_reserves_output_space_on_small_window() {
        // 32K 窗口：0.92×W=29440 会只剩 2.5K 给输出；硬上界必须再被
        // 「W − 输出预留 − 1K」压到 22784，否则压缩还没触发就先撞 provider 400。
        let ctx = ctx_with(32_000, 24_000, 0);
        let eff = effective_compaction_with(
            &ctx,
            &CompactionConfig::default(),
            &HandoffConfig::default(),
        );
        assert_eq!(eff.hard_tokens, 22_784);
    }
}
