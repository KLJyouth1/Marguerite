//! P2·B 分层稀疏记忆的**引擎接线层**（把 `flyhash` + `tiered` 从"能测的库"变成"真的在用"）。
//!
//! # 为什么需要这一层（而不是直接调 `TieredMemory`）
//!
//! `memory::tiered::TieredMemory` 是**值类型**：谁 new 谁独享。而"记忆"必须跨轮、跨会话
//! 共享——否则每轮 new 一个空库，检索永远 0 条，功能等于不存在（本项目最典型的
//! "有而不用"缺陷）。所以需要一层**进程级单例**把生命周期抬到进程维度。
//!
//! # 与既有五路召回的关系（复用，不替代）
//!
//! `gateway::chat::memory_stable_prefix` 已经有五路并行召回（跨项目 / 长期向量 /
//! 短期 FTS / 召回库 / 经验台账）。本模块提供的是**第六路**，且：
//! - **默认关闭**（`memory.tiered_enabled = false`）：开启会让所有历史会话的 prompt
//!   多一段内容，属于最难排查的静默回归，必须由用户显式打开；
//! - 开启后**只增不减**：不改动前五路的任何行为，只追加 tiered 命中；
//! - 命中带独立前缀 `[分层记忆]`，出问题时可一眼定位是哪一路注入的。
//!
//! # 为什么写入放在召回之前（同一轮内）
//!
//! 没有独立的"记忆写入"时机：会话历史由 `session_history` 管理，本模块不想再复制一份
//! 会话存储。每轮把当前用户消息 `remember` 进 tiered；生产经 `tiered_store` 立即落 SQLite，
//! 未显式隔离目录的单测才使用纯内存，避免测试写入真实用户数据。

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use crate::memory::tiered::{MemoryTierVariant, TieredMemory};
use crate::memory::tiered_store::{TieredStore, MAX_PER_TIER};

fn cell() -> &'static Mutex<TieredMemory> {
    static CELL: OnceLock<Mutex<TieredMemory>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(TieredMemory::with_capacity(MAX_PER_TIER)))
}

struct PersistentSlot {
    path: PathBuf,
    store: TieredStore,
}

fn persistent_cell() -> &'static Mutex<Option<PersistentSlot>> {
    static CELL: OnceLock<Mutex<Option<PersistentSlot>>> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(None))
}

/// chat 的 `spawn_blocking` 召回线程读不到线程局部 Config 覆盖；测试显式共享同一隔离库。
#[cfg(test)]
fn test_persistent_path() -> &'static Mutex<Option<PathBuf>> {
    static PATH: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();
    PATH.get_or_init(|| Mutex::new(None))
}

#[cfg(test)]
pub(crate) fn set_persistent_path_for_test(path: Option<PathBuf>) {
    let mut guard = test_persistent_path()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    *guard = path;
}

/// 生产总是落盘；单测只有显式注入隔离配置目录时才允许建 SQLite 文件。
fn persistent_path() -> Option<PathBuf> {
    #[cfg(test)]
    {
        if let Some(path) = test_persistent_path()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
        {
            return Some(path);
        }
        crate::persistence::config::Config::current_config_dir_override()
            .map(|dir| dir.join("memory_tiered.sqlite"))
    }
    #[cfg(not(test))]
    {
        Some(crate::persistence::config::Config::config_dir().join("memory_tiered.sqlite"))
    }
}

fn lock_persistent(
    path: &Path,
) -> anyhow::Result<std::sync::MutexGuard<'static, Option<PersistentSlot>>> {
    let mut guard = persistent_cell().lock().unwrap_or_else(|e| e.into_inner());
    let needs_open = guard.as_ref().is_none_or(|slot| slot.path != path);
    if needs_open {
        *guard = Some(PersistentSlot {
            path: path.to_path_buf(),
            store: TieredStore::open(path)?,
        });
    }
    Ok(guard)
}

/// 测试用：串行化**所有**触碰 tiered 单例的用例。
///
/// 必须是唯一入口：此前 `memory::inject` 与 `gateway::chat` 各自 `OnceLock<Mutex>`，
/// 两把不同的锁保护同一个单例 —— 并行跑时必然互相清库（实测：单跑绿、混跑红）。
/// 锁与被保护对象必须同源，这是同一个原则的延伸。
#[cfg(test)]
pub(crate) struct TestGuard {
    _guard: tokio::sync::MutexGuard<'static, ()>,
}

#[cfg(test)]
impl Drop for TestGuard {
    fn drop(&mut self) {
        // panic unwind 同样经过 Drop：内存、持久化路径与 SQLite 侧车一并复位。
        reset_after_test();
    }
}

#[cfg(test)]
#[track_caller]
pub(crate) fn test_guard() -> impl std::future::Future<Output = TestGuard> {
    let guard = crate::tests::test_serialization::lock();
    async move {
        TestGuard {
            _guard: guard.await,
        }
    }
}

#[cfg(test)]
#[track_caller]
pub(crate) fn test_guard_blocking() -> TestGuard {
    TestGuard {
        _guard: crate::tests::test_serialization::lock_blocking(),
    }
}

/// 测试用：清空进程级库（避免用例相互污染）。
#[cfg(test)]
pub(crate) fn reset_for_test() {
    let mut g = cell().lock().unwrap_or_else(|e| e.into_inner());
    *g = TieredMemory::with_capacity(MAX_PER_TIER);
    let mut persistent = persistent_cell().lock().unwrap_or_else(|e| e.into_inner());
    *persistent = None;
}

/// 测试作用域结束后的完整复位：清内存、持久化句柄与隔离 SQLite 文件。
/// 只在 guard Drop / 串行闸复位时调用；测试开始时的 `reset_for_test` 不删除库，
/// 以免把同用例随后要验证的持久化写入抹掉。
#[cfg(test)]
pub(crate) fn reset_after_test() {
    reset_for_test();
    let path = test_persistent_path()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .take();
    if let Some(path) = path {
        for candidate in [
            path.clone(),
            path.with_extension("sqlite-wal"),
            path.with_extension("sqlite-shm"),
        ] {
            if let Err(error) = std::fs::remove_file(&candidate) {
                if error.kind() != std::io::ErrorKind::NotFound {
                    eprintln!(
                        "TEST_PERSISTENT_CLEANUP_FAILED path={} error={error}",
                        candidate.display()
                    );
                }
            }
        }
    }
}

/// 把一段文本写入分层记忆（幂等：完全相同的文本不重复入库）。
///
/// 写入落在 `LongTerm`（语义长时层）——它是跨轮持久的那一层；
/// `Sensory`/`Working` 由 `tiered` 内部按其 TTL 语义管理，本层不越权。
///
/// # 写回闸门（本函数是全仓**唯一**的自动写入入口）
///
/// tiered 写入成功后同时经过 [`crate::memory::writeback::remember_fact`]：它按
/// [`crate::memory::promote`] 的阈值决定这条文本值不值得**落盘**、落跨项目层还是
/// 项目局部层。`Drop` 时不产生任何磁盘记录（闸门有牙），但进程内的 tiered 缓存
/// 行为保持不变 —— 那是**临时**层，与「值得长期记住」是两件事，不该被同一道闸门
/// 顺带改掉（那是比本功能大得多的行为变更）。
///
/// `meta` 就是写回层的「项目」：会话键（`agent:main:webchat:…`）本身标识了这条事实
/// 属于哪条工作流，写入后跨项目检索能按它标注来源。
pub fn remember(text: &str, meta: &str) -> bool {
    let t = text.trim();
    // 太短的消息（"hi" / "继续"）没有检索价值，入库只会稀释近邻质量
    if t.chars().count() < 8 {
        return false;
    }
    // 治理开关打开时，写入必须带来源（会话键）与注入的写入时刻；关闭时为 `None`，
    // 写入路径与引入治理前逐字节一致（不带新列、不做取代）。
    let provenance = if crate::memory::governance::feature_enabled() {
        Some(crate::memory::governance::Provenance::for_session(
            meta,
            crate::cache::now_ms(),
        ))
    } else {
        None
    };
    let inserted = if let Some(path) = persistent_path() {
        let mut guard = match lock_persistent(&path) {
            Ok(guard) => guard,
            Err(error) => {
                tracing::warn!(%error, path = %path.display(), "分层记忆库打开失败");
                return false;
            }
        };
        let Some(slot) = guard.as_mut() else {
            tracing::warn!(path = %path.display(), "分层记忆库打开后状态为空");
            return false;
        };
        match slot.store.remember(t, meta, provenance.as_ref()) {
            Ok(outcome) => outcome.inserted,
            Err(error) => {
                tracing::warn!(%error, path = %path.display(), "分层记忆写入失败");
                return false;
            }
        }
    } else {
        let mut g = match cell().lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        g.remember_long_term(t, meta).inserted
    };
    if !inserted {
        return false;
    }
    // 写回闸门：只有真正过闸的文本才会在磁盘上留下事实记录。
    let _ = crate::memory::writeback::remember_fact(meta, t, "tiered", crate::cache::now_ms());
    true
}

/// 只读计数快照：`(sensory, short_term, long_term, flyhash 索引条目数)`。
///
/// 供 `memory.tiered.status` RPC 观测「分层稀疏记忆到底在用没用、索引是否健全」。
/// **不加任何写入能力**：本层是进程内单例，外部只应观测，不应绕过 chat 链路灌数据。
pub fn tier_counts() -> (usize, usize, usize, usize) {
    if let Some(path) = persistent_path() {
        return match lock_persistent(&path) {
            Ok(mut guard) => match guard.as_mut() {
                Some(slot) => match slot.store.snapshot() {
                    Ok(g) => (
                        g.len(MemoryTierVariant::Sensory),
                        g.len(MemoryTierVariant::ShortTerm),
                        g.len(MemoryTierVariant::LongTerm),
                        g.fly_len(),
                    ),
                    Err(error) => {
                        tracing::warn!(%error, path = %path.display(), "分层记忆计数前刷新失败");
                        (0, 0, 0, 0)
                    }
                },
                None => {
                    tracing::warn!(path = %path.display(), "分层记忆计数时状态为空");
                    (0, 0, 0, 0)
                }
            },
            Err(error) => {
                tracing::warn!(%error, path = %path.display(), "分层记忆计数前打开失败");
                (0, 0, 0, 0)
            }
        };
    }
    let g = cell().lock().unwrap_or_else(|e| e.into_inner());
    (
        g.len(MemoryTierVariant::Sensory),
        g.len(MemoryTierVariant::ShortTerm),
        g.len(MemoryTierVariant::LongTerm),
        g.fly_len(),
    )
}

/// 只读配置快照：`(每层容量上限, 弱证据标注线)`。
///
/// 第二个量的历史名字叫「余弦门控阈值」—— 语义已变（见 `tiered` 模块头）：它不再决定
/// 丢弃，只决定注入行是否带 `(弱相关)`。真正的丢弃规则是相对截断，见 [`tier_cutoff_rule`]。
pub fn tier_limits() -> (usize, f64) {
    if let Some(path) = persistent_path() {
        return match lock_persistent(&path) {
            Ok(guard) => match guard.as_ref() {
                Some(slot) => {
                    let g = slot.store.memory();
                    (g.max_per_tier(), g.weak_evidence())
                }
                None => (MAX_PER_TIER, crate::memory::scoring::WEAK_EVIDENCE),
            },
            Err(error) => {
                tracing::warn!(%error, path = %path.display(), "分层记忆配置读取前打开失败");
                (MAX_PER_TIER, crate::memory::scoring::WEAK_EVIDENCE)
            }
        };
    }
    let g = cell().lock().unwrap_or_else(|e| e.into_inner());
    (g.max_per_tier(), g.weak_evidence())
}

/// 只读截断规则：`(正证据分位 P, 零重合可否单独成立)`。
///
/// 后者在默认后端下恒为 `false`（词面共享 0 个实词的候选一律不给，
/// 见 `scoring::LOCAL_HASH_IS_SEMANTIC`）。
pub fn tier_cutoff_rule() -> (f64, bool) {
    if let Some(path) = persistent_path() {
        return match lock_persistent(&path) {
            Ok(guard) => match guard.as_ref() {
                Some(slot) => slot.store.memory().cutoff_rule(),
                None => (
                    crate::memory::scoring::RELATIVE_KEEP_QUANTILE,
                    crate::memory::scoring::LOCAL_HASH_IS_SEMANTIC,
                ),
            },
            Err(error) => {
                tracing::warn!(%error, path = %path.display(), "分层记忆截断规则读取前打开失败");
                (
                    crate::memory::scoring::RELATIVE_KEEP_QUANTILE,
                    crate::memory::scoring::LOCAL_HASH_IS_SEMANTIC,
                )
            }
        };
    }
    let g = cell().lock().unwrap_or_else(|e| e.into_inner());
    g.cutoff_rule()
}

/// 治理审计读：返回持久分层记忆库里的**全部**行（含被取代的历史与来源字段）。
///
/// 开关关闭时返回空表（治理列不存在，也不该假装有数据）；这是「默认召回排除
/// 被取代行、审计显式包含」里的显式通道。
pub fn governance_audit() -> Vec<crate::memory::governance::GovernanceRow> {
    if !crate::memory::governance::feature_enabled() {
        return Vec::new();
    }
    let Some(path) = persistent_path() else {
        return Vec::new();
    };
    let guard = match lock_persistent(&path) {
        Ok(guard) => guard,
        Err(error) => {
            tracing::warn!(%error, path = %path.display(), "治理审计读取前打开失败");
            return Vec::new();
        }
    };
    match guard.as_ref() {
        Some(slot) => match slot.store.governance_audit() {
            Ok(rows) => rows,
            Err(error) => {
                tracing::warn!(%error, "治理审计读取失败");
                Vec::new()
            }
        },
        None => Vec::new(),
    }
}

/// 维护入口：按**注入的** `now_ms` 下调活跃记忆等级（只降不升、永不删除）。
///
/// 时间必须由调用方给出：遗忘是策略，不是墙钟的副产品；测试要能钉住时间。
/// 开关关闭时返回 `None`（不写库，也不产生「看起来做了维护」的假记录）。
pub fn maintain_governance(now_ms: u64) -> Option<crate::memory::governance::MaintenanceReport> {
    if !crate::memory::governance::feature_enabled() {
        return None;
    }
    let path = persistent_path()?;
    let mut guard = lock_persistent(&path).ok()?;
    let slot = guard.as_mut()?;
    match slot.store.maintain(now_ms) {
        Ok(report) => Some(report),
        Err(error) => {
            tracing::warn!(%error, "治理维护失败");
            None
        }
    }
}

/// 审计召回：显式**包含**被取代的历史行（默认 [`recall`] 只回活跃值）。
///
/// 返回正文行（不含引用块）：审计目的是「看见旧值与来源」，不是注入 prompt。
/// 开关关闭时返回空表 —— 治理列不存在时不假装有审计数据。
pub fn recall_audit(query: &str, top_k: usize) -> Vec<String> {
    if !crate::memory::governance::feature_enabled() {
        return Vec::new();
    }
    let Some(path) = persistent_path() else {
        return Vec::new();
    };
    let mut guard = match lock_persistent(&path) {
        Ok(guard) => guard,
        Err(error) => {
            tracing::warn!(%error, path = %path.display(), "审计召回前打开失败");
            return Vec::new();
        }
    };
    let Some(slot) = guard.as_mut() else {
        return Vec::new();
    };
    match slot.store.recall_including_superseded(query, top_k) {
        Ok(hits) => hits.into_iter().map(|hit| hit.entry.text).collect(),
        Err(error) => {
            tracing::warn!(%error, "审计召回失败");
            Vec::new()
        }
    }
}

/// 单条记忆引用：把「用了哪条记忆」变成可解析、可归因、可统计的定位符。
///
/// 格式刻意不用 Codex 的 `<file>:<start>-<end>`：我们的记忆在 sqlite / 向量库里，
/// 没有文件行号。这里用 `mem:<layer>/<id>|note=[...]`，`layer` 取分层名
/// （`sensory` / `short` / `long`），`id` 是条目主键，`note` 是短摘要。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryCitation {
    /// 记忆分层（`sensory` / `short` / `long`）。
    pub layer: String,
    /// 条目主键。
    pub id: String,
    /// 短摘要（用于人读与归因；解码后不保证与原文本逐字节相同）。
    pub note: String,
}

impl MemoryCitation {
    /// 编码成一行引用。
    #[must_use]
    pub fn encode(&self) -> String {
        let note = sanitize_note(&self.note);
        format!("mem:{}/{}|note=[{}]", self.layer, self.id, note)
    }

    /// 从一行引用解析回结构体；不是引用行时返回 `None`。
    #[must_use]
    pub fn parse(line: &str) -> Option<Self> {
        let rest = line.trim().strip_prefix("mem:")?;
        let (layer_id, note_part) = rest.split_once("|note=[")?;
        let note = note_part.strip_suffix(']')?;
        let (layer, id) = layer_id.split_once('/')?;
        if layer.is_empty() || id.is_empty() {
            return None;
        }
        Some(Self {
            layer: layer.to_string(),
            id: id.to_string(),
            note: note.to_string(),
        })
    }

    /// 从完整的引用块解析出全部引用（不是引用块时返回空）。
    #[must_use]
    pub fn parse_block(block: &str) -> Vec<Self> {
        let Some(body) = block
            .trim()
            .strip_prefix(CITATION_OPEN)
            .and_then(|rest| rest.strip_suffix(CITATION_CLOSE))
        else {
            return Vec::new();
        };
        body.lines().filter_map(Self::parse).collect()
    }
}

/// 引用块的开 / 闭标签。块内每行一条 `mem:` 引用。
pub const CITATION_OPEN: &str = "<mem-citations>";
/// 引用块的闭合标签。
pub const CITATION_CLOSE: &str = "</mem-citations>";

/// 一次召回的结果：注入行 + 与行对应的引用。
#[derive(Debug, Clone, Default)]
pub struct CitedRecall {
    /// 可直接注入的正文行（已带 `[分层记忆]` 前缀）。
    pub lines: Vec<String>,
    /// 与 `lines` 一一对应的引用（仅被保留的行才有）。
    pub citations: Vec<MemoryCitation>,
}

impl CitedRecall {
    /// 渲染唯一引用块；没有引用时返回 `None`（不产生空块）。
    #[must_use]
    pub fn citation_block(&self) -> Option<String> {
        if self.citations.is_empty() {
            return None;
        }
        let mut out = String::from(CITATION_OPEN);
        for citation in &self.citations {
            out.push('\n');
            out.push_str(&citation.encode());
        }
        out.push('\n');
        out.push_str(CITATION_CLOSE);
        Some(out)
    }
}

/// 召回：按开关选择「意图路由计划」或「历史预算」，再交给 [`recall_with_plan`]。
///
/// 开关关闭（默认）时与引入意图路由前逐字节等价：top_k = 3、字符预算 = 1200。
/// 开关打开时由 `memory::retrieval_intent::plan` 决定取多少、取哪几层。
pub fn recall(query: &str) -> Option<Vec<String>> {
    recall_cited(query).map(|recalled| recalled.lines)
}

/// 与 [`recall`] 同源，但同时带回每条命中的引用（供注入层拼引用块）。
pub fn recall_cited(query: &str) -> Option<CitedRecall> {
    let plan = if crate::memory::retrieval_intent::feature_enabled() {
        crate::memory::retrieval_intent::plan(query)
    } else {
        crate::memory::retrieval_intent::RetrievalPlan::legacy()
    };
    recall_with_plan_cited(query, &plan)
}

/// 按显式计划召回（可单测、无环境变量依赖）。
///
/// `plan.top_k == 0` 或预算为 0 时**不检索**（不是「查了不用」——那既浪费 IO，
/// 又会在日志里留下假命中）。
pub fn recall_with_plan(
    query: &str,
    plan: &crate::memory::retrieval_intent::RetrievalPlan,
) -> Option<Vec<String>> {
    recall_with_plan_cited(query, plan).map(|recalled| recalled.lines)
}

/// [`recall_with_plan`] 的带引用版本。
pub fn recall_with_plan_cited(
    query: &str,
    plan: &crate::memory::retrieval_intent::RetrievalPlan,
) -> Option<CitedRecall> {
    if plan.top_k == 0 || plan.char_budget == 0 {
        return None;
    }
    let hits = if let Some(path) = persistent_path() {
        let mut guard = match lock_persistent(&path) {
            Ok(guard) => guard,
            Err(error) => {
                tracing::warn!(%error, path = %path.display(), "分层记忆召回前打开失败");
                return None;
            }
        };
        let Some(slot) = guard.as_mut() else {
            tracing::warn!(path = %path.display(), "分层记忆召回时状态为空");
            return None;
        };
        match slot.store.recall(query, plan.top_k) {
            Ok(hits) => hits,
            Err(error) => {
                tracing::warn!(%error, path = %path.display(), "分层记忆召回前刷新失败");
                return None;
            }
        }
    } else {
        let mut g = match cell().lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        g.progressive_retrieve(query, plan.top_k)
    };
    if hits.is_empty() {
        return None;
    }
    let mut recalled = CitedRecall::default();
    let mut used = 0usize;
    for h in hits {
        // 弱证据仍会注入（相对截断认为它是本查询能拿到的最好几条之一），
        // 但必须让模型知道这是候选、不是事实——否则模糊召回会被当成既定结论引用。
        let tag = if h.weak { "(弱相关) " } else { "" };
        let line = format!("[分层记忆] {}{}", tag, h.entry.text.trim());
        let cost = line.chars().count();
        if used + cost > plan.char_budget {
            break;
        }
        used += cost;
        recalled.citations.push(MemoryCitation {
            layer: h.entry.tier.label().to_string(),
            id: h.entry.id.to_string(),
            note: note_of(&h.entry.text),
        });
        recalled.lines.push(line);
    }
    if recalled.lines.is_empty() {
        None
    } else {
        Some(recalled)
    }
}

/// 引用摘要：单行、限长；只用于归因，不承担正文职责。
pub(crate) fn note_of(text: &str) -> String {
    const MAX_NOTE_CHARS: usize = 60;
    let flat = text.trim().replace(['\n', '\r'], " ");
    if flat.chars().count() > MAX_NOTE_CHARS {
        let head: String = flat.chars().take(MAX_NOTE_CHARS).collect();
        format!("{head}…")
    } else {
        flat
    }
}

/// 引用摘要里不允许出现会破坏 `|note=[...]` 结构的字符。
fn sanitize_note(note: &str) -> String {
    note.replace(['\n', '\r', ']'], " ")
}

/// 组装成一段可直接塞进 System 消息的文本（带标题与来源标识）。
pub fn render(lines: &[String]) -> String {
    let mut s = String::from(
        "## 相关分层记忆（关键词/语义两路证据，仅作参考；标 `(弱相关)` 的是候选不是事实）\n",
    );
    for l in lines {
        s.push_str("- ");
        s.push_str(l);
        s.push('\n');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 用例必须串行：单例是进程级的，并行会互相看到对方的条目。
    /// 统一走 `test_guard()`，与 `gateway::chat` 的 tiered 用例共用**同一把锁**。
    #[track_caller]
    fn lock() -> TestGuard {
        test_guard_blocking()
    }

    #[test]
    fn remember_then_recall_returns_the_same_item() {
        let _g = lock();
        reset_for_test();
        assert!(remember("这次部署本地模型要记得先激活再发布快照", "s1"));
        let got = recall("本地模型部署后怎么让它生效").expect("应命中");
        assert!(
            got.iter().any(|l| l.contains("先激活再发布快照")),
            "应召回刚写入的条目: {got:?}"
        );
    }

    /// D7 生产接线：清空进程单例相当于重新启动，之后必须从 SQLite 恢复。
    #[test]
    fn inject_memory_survives_a_singleton_reset_through_sqlite() {
        let _g = lock();
        let dir = std::env::temp_dir().join(format!(
            "mgt-inject-reopen-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).expect("建隔离配置目录");
        crate::persistence::config::Config::set_config_dir_override(dir.clone());
        reset_for_test();
        let text = "tiered memory must survive a process restart through sqlite";
        assert!(remember(text, "restart-test"));
        reset_for_test();
        let lines = recall("tiered memory process restart sqlite").expect("重启后应从磁盘召回");
        assert!(lines.iter().any(|line| line.contains(text)), "{lines:?}");
        reset_for_test();
        std::fs::remove_dir_all(&dir).expect("清理隔离配置目录");
    }

    #[test]
    fn short_messages_are_rejected() {
        let _g = lock();
        reset_for_test();
        // "hi" / "继续" 这类没有检索价值，入库只会稀释近邻质量
        assert!(!remember("hi", "s1"));
        assert!(!remember("继续", "s1"));
    }

    #[test]
    fn duplicate_write_is_ignored() {
        let _g = lock();
        reset_for_test();
        let t = "同一条消息重复投递不应占多个槽位";
        assert!(remember(t, "s1"));
        assert!(!remember(t, "s1"), "第二次写入应被判重");
    }

    /// 写回闸门**真的接在写入路径上**：过闸的文本必须在事实库里留下记录
    /// （只断言「调用了闸门」是不够的 —— 那正是本仓最典型的「有而不用」缺陷）。
    #[test]
    fn remembering_through_the_inject_path_leaves_a_fact_record() {
        let _g = lock();
        reset_for_test();
        let dir = std::env::temp_dir().join(format!(
            "mgt-inject-writeback-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        crate::persistence::config::Config::set_config_dir_override(dir.clone());

        let text =
            "记住：团队约定发布前必须先跑 verify.sh --clean --all（脚本在 /scripts/verify.sh）";
        assert!(remember(text, "agent:main:webchat:1"));
        let facts = crate::memory::writeback::active_records();
        let hit = facts
            .iter()
            .find(|f| f.text == text)
            .unwrap_or_else(|| panic!("过闸的文本必须落进事实库: {facts:?}"));
        assert_eq!(hit.tier, "cross_project", "高分文本应进跨项目层: {hit:?}");
        assert_eq!(
            hit.project, "agent:main:webchat:1",
            "会话键就是写回层的项目标识"
        );

        std::fs::remove_dir_all(&dir).unwrap_or(());
    }

    #[test]
    fn unrelated_query_yields_nothing_or_only_unrelated() {
        let _g = lock();
        reset_for_test();
        // 只写一条关于音乐的，再问数据库索引——不应把它当"相关记忆"注入
        remember("这首歌的鼓点落在 129 BPM，切镜要吸附拍点", "s1");
        match recall("PostgreSQL 的 B-tree 索引在什么情况下失效") {
            None => {}
            Some(lines) => {
                // 允许把唯一一条当近邻返回（库太小），但**必须**只返回一条，
                // 不能把整个库都倒进上下文
                assert!(
                    lines.len() <= crate::memory::retrieval_intent::LEGACY_TOP_K,
                    "不得超召回上限: {lines:?}"
                );
            }
        }
    }

    #[test]
    fn empty_store_returns_none_not_empty_vec() {
        let _g = lock();
        reset_for_test();
        assert!(recall("任何查询").is_none(), "空库必须返回 None 而非空数组");
    }

    #[test]
    fn rendered_block_carries_provenance_prefix() {
        let _g = lock();
        reset_for_test();
        remember("渲染出来的记忆块要带来源前缀，便于定位是哪一路注入的", "s1");
        let lines = recall("记忆块要带来源前缀").expect("应命中");
        let text = render(&lines);
        assert!(text.contains("## 相关分层记忆"), "{text}");
        assert!(text.contains("[分层记忆]"), "每条都要带来源标记: {text}");
    }

    #[test]
    fn recall_respects_char_budget() {
        let _g = lock();
        reset_for_test();
        // 灌入多条长文本，注入总长必须被预算截住
        for i in 0..8 {
            remember(
                &format!("第{i}条很长的记忆片段，用来验证注入预算是否生效：这一段刻意写得很长很长以求撑爆预算上限"),
                "s1",
            );
        }
        let lines = recall("验证注入预算是否生效").expect("应命中");
        let total: usize = lines.iter().map(|l| l.chars().count()).sum();
        assert!(
            total <= crate::memory::retrieval_intent::LEGACY_CHAR_BUDGET,
            "注入总长 {total} 超过预算"
        );
    }

    /// 接线守卫：意图计划说「不取记忆」时，即使库里有命中也不得检索/注入。
    ///
    /// 这条用例直接调用 `recall_with_plan`，不修改进程环境变量（并行测试安全）。
    #[test]
    fn chat_plan_returns_none_even_when_library_has_items() {
        let _g = lock();
        reset_for_test();
        remember("以后都用中文回复我，这条记忆不应该在闲聊轮被注入", "s1");
        let plan = crate::memory::retrieval_intent::RetrievalPlan::none("test: chat");
        assert!(
            recall_with_plan("以后都用中文回复我", &plan).is_none(),
            "闲聊计划必须完全不取记忆"
        );
    }

    /// 接线守卫：计划可以显式放宽预算，且注入行数不超过计划上限。
    #[test]
    fn explicit_plan_controls_top_k_and_budget() {
        let _g = lock();
        reset_for_test();
        for i in 0..6 {
            remember(
                &format!("第{i}条预算测试记忆：这条文本用于验证显式计划是否真的控制条数与字符预算"),
                "s1",
            );
        }
        let mut plan = crate::memory::retrieval_intent::RetrievalPlan::legacy();
        plan.top_k = 5;
        plan.char_budget = 2_000;
        let lines = recall_with_plan("显式计划 预算 测试", &plan).expect("应命中");
        assert!(lines.len() <= 5, "不得超过计划 top_k: {lines:?}");
        let total: usize = lines.iter().map(|l| l.chars().count()).sum();
        assert!(total <= 2_000, "不得超过计划预算: {total}");
    }

    fn cite(layer: &str, id: &str, note: &str) -> MemoryCitation {
        MemoryCitation {
            layer: layer.to_string(),
            id: id.to_string(),
            note: note.to_string(),
        }
    }

    /// 没有召回 → 不产生引用块（不注入空标签）。
    #[test]
    fn citation_absent_when_nothing_recalled() {
        let _g = lock();
        reset_for_test();
        assert!(recall_cited("任何查询").is_none(), "空库不得产生召回");
        assert!(
            CitedRecall::default().citation_block().is_none(),
            "没有引用时不得渲染空块"
        );
    }

    /// 两条命中 → 两条引用，每条都有 id 与 note；且引用块唯一。
    #[test]
    fn citations_count_matches_recalled_lines() {
        let recalled = CitedRecall {
            lines: vec![
                "[分层记忆] 部署前先激活授权".to_string(),
                "[分层记忆] 发布前检查磁盘空间".to_string(),
            ],
            citations: vec![
                cite("long", "42", "部署前先激活授权"),
                cite("long", "43", "发布前检查磁盘空间"),
            ],
        };
        assert_eq!(recalled.citations.len(), 2);
        let block = recalled.citation_block().expect("有引用必须成块");
        assert_eq!(
            block.matches(CITATION_OPEN).count(),
            1,
            "块必须唯一: {block}"
        );
        assert_eq!(
            block.matches(CITATION_CLOSE).count(),
            1,
            "块必须闭合: {block}"
        );
        assert_eq!(MemoryCitation::parse_block(&block).len(), 2);
        for citation in &recalled.citations {
            assert!(!citation.id.is_empty());
            assert!(!citation.note.is_empty());
        }
    }

    /// 真实召回路径：每条注入行都必须有且只有一条引用（数量对齐）。
    #[test]
    fn citations_align_with_real_recalled_lines() {
        let _g = lock();
        reset_for_test();
        remember("发布快照前先激活授权，再检查磁盘空间", "s1");
        remember("发布快照失败时先读最内层错误再重试", "s1");
        let mut plan = crate::memory::retrieval_intent::RetrievalPlan::legacy();
        plan.top_k = 2;
        plan.char_budget = 2_000;
        let recalled = recall_with_plan_cited("发布快照 激活授权 磁盘空间", &plan).expect("应命中");
        assert_eq!(
            recalled.citations.len(),
            recalled.lines.len(),
            "引用数必须与注入行数一致"
        );
        assert!(recalled.citations.iter().all(|c| !c.id.is_empty()));
    }

    /// 引用块可被解析器逐条还原成结构体（编码 ↔ 解码闭环）。
    #[test]
    fn citation_roundtrip() {
        let citations = vec![
            cite("long", "42", "部署前先激活授权"),
            cite("short", "7", "弱相关候选：发布节奏"),
        ];
        let block = CitedRecall {
            lines: Vec::new(),
            citations: citations.clone(),
        }
        .citation_block()
        .expect("有引用必须成块");
        assert!(block.starts_with(CITATION_OPEN));
        assert!(block.ends_with(CITATION_CLOSE));
        assert_eq!(MemoryCitation::parse_block(&block), citations);

        // 单行也要能独立还原。
        let line = citations[0].encode();
        assert_eq!(MemoryCitation::parse(&line), Some(citations[0].clone()));
        assert_eq!(MemoryCitation::parse("普通文本"), None);
    }

    /// 治理接线：经**真实写入入口**落下的记忆必须带会话来源（不是平行存储）。
    #[test]
    fn governance_provenance_is_recorded_through_the_inject_path() {
        let _g = lock();
        let _force = crate::memory::governance::force_for_test();
        let dir = std::env::temp_dir().join(format!(
            "mgt-inject-governance-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).expect("建隔离配置目录");
        crate::persistence::config::Config::set_config_dir_override(dir.clone());
        reset_for_test();

        let text = "记住：部署前必须激活授权，脚本在 /scripts/verify.sh";
        assert!(remember(text, "agent:main:webchat:7"));
        let rows = governance_audit();
        let row = rows
            .iter()
            .find(|r| r.text == text)
            .unwrap_or_else(|| panic!("治理审计必须看到刚写入的行：{rows:?}"));
        assert_eq!(row.source, "agent:main:webchat:7", "来源必须是写作的会话键");
        assert_eq!(
            row.confidence,
            Some(crate::memory::governance::Confidence::Medium)
        );
        assert_eq!(row.meta, "agent:main:webchat:7");
        assert!(row.at_ms > 0, "写入时刻必须落库");
        assert!(row.is_active());

        reset_for_test();
        std::fs::remove_dir_all(&dir).expect("清理隔离配置目录");
    }
}
