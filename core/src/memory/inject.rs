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
        match slot.store.remember(t, meta) {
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

/// 召回：按开关选择「意图路由计划」或「历史预算」，再交给 [`recall_with_plan`]。
///
/// 开关关闭（默认）时与引入意图路由前逐字节等价：top_k = 3、字符预算 = 1200。
/// 开关打开时由 `memory::retrieval_intent::plan` 决定取多少、取哪几层。
pub fn recall(query: &str) -> Option<Vec<String>> {
    let plan = if crate::memory::retrieval_intent::feature_enabled() {
        crate::memory::retrieval_intent::plan(query)
    } else {
        crate::memory::retrieval_intent::RetrievalPlan::legacy()
    };
    recall_with_plan(query, &plan)
}

/// 按显式计划召回（可单测、无环境变量依赖）。
///
/// `plan.top_k == 0` 或预算为 0 时**不检索**（不是「查了不用」——那既浪费 IO，
/// 又会在日志里留下假命中）。
pub fn recall_with_plan(
    query: &str,
    plan: &crate::memory::retrieval_intent::RetrievalPlan,
) -> Option<Vec<String>> {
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
    let mut out = Vec::new();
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
        out.push(line);
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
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
}
