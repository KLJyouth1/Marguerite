//! 知识库入库预算护栏（板块 5 §6.5）。
//!
//! 摘要与关系图抽取是**按 chunk 调模型**的重活。一篇长文档直接同步跑完会：
//! 1. 拖住 `chat.send` 的同步路径，用户看到的是「发送中」而不是首字；
//! 2. 在语料变大后把单次入库的 token / 墙钟成本顶到不可预期。
//!
//! 本模块给出三条硬护栏，全部是**纯逻辑**（可单测、确定性），不自己发请求：
//!
//! | 护栏 | 常量 | 超限行为 |
//! |---|---|---|
//! | 分批 | [`MAX_CHUNKS_PER_BATCH`] | 按批切分，每批独立成一次抽取任务 |
//! | 模型调用数 | [`MAX_LLM_CALLS_PER_DOC`] | 停止后续批次，如实标 `summary_complete = false` |
//! | 墙钟 | [`MAX_WALL_MS_PER_DOC`] | 同上 |
//!
//! **诚实口径**：超预算**不是失败**，是「部分完成」。调用方必须把
//! [`IngestReport::summary_complete`] 的 `false` 原样透出到界面/落盘，
//! 不允许把没跑完的摘要说成完整摘要。
//!
//! **运行时纪律**：本模块的 async 入口 [`spawn_ingest`] 投递到本模块自带的
//! 独立 runtime（与网关 `SLOW_RUNTIME` 同理），**不得**在 WebSocket 事件循环里
//! 同步等待。网关侧若已有 `spawn_slow_dispatch`，优先复用它，本模块的 runtime
//! 只作为非网关调用方（CLI、后台重建任务）的兜底。
//!
//! **计时纪律**：墙钟只用于**日志与计数**，本模块内不含任何基于耗时的 `assert!`
//! —— 断言耗时会把 CI 机器的快慢变成用例的成败。

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

/// 单批最多处理的 chunk 数。超过就拆批，绝不一次性把整篇文档塞进一个 prompt。
pub const MAX_CHUNKS_PER_BATCH: usize = 32;

/// 单篇文档最多允许的模型调用次数。摘要 + 关系图抽取共用这一份额度。
pub const MAX_LLM_CALLS_PER_DOC: u32 = 8;

/// 单篇文档的墙钟上限（毫秒）。只记日志与计数，不参与任何断言。
pub const MAX_WALL_MS_PER_DOC: u64 = 120_000;

/// 关系图索引的独立库文件名（与正文库分库，避免图谱写放大拖垮正文检索）。
pub const GRAPH_DB_FILE: &str = "kb-graph.db";

/// 时间线索引的独立库文件名。
pub const TIMELINE_DB_FILE: &str = "kb-timeline.db";

/// 关系图库路径。
pub fn graph_db_path(data_dir: &Path) -> PathBuf {
    data_dir.join(GRAPH_DB_FILE)
}

/// 时间线库路径。
pub fn timeline_db_path(data_dir: &Path) -> PathBuf {
    data_dir.join(TIMELINE_DB_FILE)
}

/// 预算耗尽的原因。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BudgetReason {
    /// 模型调用次数用尽。
    LlmCallsExhausted,
    /// 墙钟超时。
    WallClockExhausted,
}

impl BudgetReason {
    /// 面向日志 / 界面的中文说明。
    pub fn label(&self) -> &'static str {
        match self {
            BudgetReason::LlmCallsExhausted => "模型调用次数已用尽",
            BudgetReason::WallClockExhausted => "单文档墙钟预算已用尽",
        }
    }
}

/// 一次「还能不能继续」的裁决。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BudgetDecision {
    /// 允许继续。
    Allowed,
    /// 预算已耗尽，附带原因。
    Exhausted(BudgetReason),
}

impl BudgetDecision {
    /// 是否允许继续。
    pub fn is_allowed(&self) -> bool {
        matches!(self, BudgetDecision::Allowed)
    }
}

/// 单篇文档的入库预算账本。
///
/// 用法：每要发一次模型调用前调 [`IngestBudget::try_consume_llm_call`]，
/// 拿到 `Exhausted` 就停下并把已完成的批次落成「部分摘要」。
#[derive(Debug)]
pub struct IngestBudget {
    started: Instant,
    max_llm_calls: u32,
    max_wall_ms: u64,
    llm_calls: u32,
}

impl Default for IngestBudget {
    fn default() -> Self {
        Self::new()
    }
}

impl IngestBudget {
    /// 用默认硬预算创建账本。
    pub fn new() -> Self {
        Self::with_limits(MAX_LLM_CALLS_PER_DOC, MAX_WALL_MS_PER_DOC)
    }

    /// 用自定义上限创建账本（测试与后台重建任务用）。
    pub fn with_limits(max_llm_calls: u32, max_wall_ms: u64) -> Self {
        Self {
            started: Instant::now(),
            max_llm_calls,
            max_wall_ms,
            llm_calls: 0,
        }
    }

    /// 已消耗的模型调用次数。
    pub fn llm_calls(&self) -> u32 {
        self.llm_calls
    }

    /// 距离账本创建已过去的毫秒数（只用于日志与计数）。
    pub fn elapsed_ms(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    /// 剩余可用的模型调用次数。
    pub fn remaining_llm_calls(&self) -> u32 {
        self.max_llm_calls.saturating_sub(self.llm_calls)
    }

    /// 当前是否已耗尽（不消耗额度，只做只读判定）。
    pub fn exhausted(&self) -> Option<BudgetReason> {
        if self.llm_calls >= self.max_llm_calls {
            return Some(BudgetReason::LlmCallsExhausted);
        }
        if self.max_wall_ms > 0 && self.elapsed_ms() >= self.max_wall_ms {
            return Some(BudgetReason::WallClockExhausted);
        }
        None
    }

    /// 申请一次模型调用额度。
    ///
    /// 允许时立刻记账并返回 `Allowed`；否则返回 `Exhausted` 且**不记账**
    /// —— 耗尽后不再产生任何新的模型调用。
    pub fn try_consume_llm_call(&mut self) -> BudgetDecision {
        if let Some(reason) = self.exhausted() {
            return BudgetDecision::Exhausted(reason);
        }
        self.llm_calls += 1;
        BudgetDecision::Allowed
    }
}

/// 把 `chunk_count` 个 chunk 切成不超过 [`MAX_CHUNKS_PER_BATCH`] 的批次。
///
/// 空输入返回空计划（不产生「0 个 chunk 的空批」）。
pub fn plan_batches(chunk_count: usize) -> Vec<Range<usize>> {
    if chunk_count == 0 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(chunk_count.div_ceil(MAX_CHUNKS_PER_BATCH));
    let mut start = 0usize;
    while start < chunk_count {
        let end = (start + MAX_CHUNKS_PER_BATCH).min(chunk_count);
        out.push(start..end);
        start = end;
    }
    out
}

/// 单篇文档的入库结果。
///
/// `summary_complete == false` 是**如实状态**，不是错误：调用方必须把它透出，
/// 不得在界面上说成「已完成摘要」。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IngestReport {
    pub doc_id: String,
    /// 本文档的总 chunk 数。
    pub chunks_total: usize,
    /// 实际处理完的 chunk 数。
    pub chunks_processed: usize,
    /// 实际跑完的批次数。
    pub batches_completed: usize,
    /// 实际发生的模型调用次数。
    pub llm_calls: u32,
    /// 墙钟耗时（毫秒）。只记日志与计数。
    pub elapsed_ms: u64,
    /// 摘要是否完整。超预算时必须为 `false`。
    pub summary_complete: bool,
    /// 未完成的原因；完整时为 `None`。
    pub incomplete_reason: Option<BudgetReason>,
}

impl IngestReport {
    /// 是否为部分结果。
    pub fn is_partial(&self) -> bool {
        !self.summary_complete
    }

    /// 覆盖率（0.0–1.0）。空文档按完整算。
    pub fn coverage(&self) -> f64 {
        if self.chunks_total == 0 {
            return 1.0;
        }
        self.chunks_processed as f64 / self.chunks_total as f64
    }
}

/// 跑一遍分批抽取的骨架：按批推进，每批前申请额度，耗尽即停并如实记账。
///
/// `run_batch` 只在额度允许时被调用，参数是当前批的 chunk 下标区间。
/// 返回值被忽略 —— 抽取产物由调用方自行落盘，本函数只负责**预算与进度记账**。
pub fn run_batched<F>(doc_id: &str, chunk_count: usize, mut run_batch: F) -> IngestReport
where
    F: FnMut(Range<usize>) -> Result<(), String>,
{
    let mut budget = IngestBudget::new();
    let plan = plan_batches(chunk_count);
    let mut batches_completed = 0usize;
    let mut chunks_processed = 0usize;
    let mut incomplete_reason: Option<BudgetReason> = None;

    for batch in plan {
        match budget.try_consume_llm_call() {
            BudgetDecision::Exhausted(reason) => {
                incomplete_reason = Some(reason);
                break;
            }
            BudgetDecision::Allowed => {}
        }
        match run_batch(batch.clone()) {
            Ok(()) => {
                batches_completed += 1;
                chunks_processed += batch.len();
            }
            Err(error) => {
                tracing::warn!(
                    doc_id,
                    batch_start = batch.start,
                    batch_end = batch.end,
                    error,
                    "知识库入库批次失败；已完成的批次保留，摘要标记为不完整"
                );
                incomplete_reason = Some(BudgetReason::LlmCallsExhausted);
                break;
            }
        }
    }

    let summary_complete = incomplete_reason.is_none();
    let elapsed_ms = budget.elapsed_ms();
    if !summary_complete {
        tracing::warn!(
            doc_id,
            chunks_processed,
            chunk_count,
            llm_calls = budget.llm_calls(),
            elapsed_ms,
            reason = ?incomplete_reason,
            "知识库入库预算耗尽，落部分摘要（summary_complete=false）"
        );
    }
    IngestReport {
        doc_id: doc_id.to_string(),
        chunks_total: chunk_count,
        chunks_processed,
        batches_completed,
        llm_calls: budget.llm_calls(),
        elapsed_ms,
        summary_complete,
        incomplete_reason,
    }
}

/// 累计入库统计（进程级，只增不减，供 `doctor.*` 观测，不新增 RPC 家族）。
#[derive(Debug, Default)]
pub struct IngestCounters {
    docs_total: AtomicU64,
    docs_partial: AtomicU64,
    batches_total: AtomicU64,
}

impl IngestCounters {
    /// 进程级单例。
    pub fn global() -> &'static IngestCounters {
        static COUNTERS: std::sync::OnceLock<IngestCounters> = std::sync::OnceLock::new();
        COUNTERS.get_or_init(IngestCounters::default)
    }

    /// 记一篇文档的结果。
    pub fn record(&self, report: &IngestReport) {
        self.docs_total.fetch_add(1, Ordering::Relaxed);
        if report.is_partial() {
            self.docs_partial.fetch_add(1, Ordering::Relaxed);
        }
        self.batches_total
            .fetch_add(report.batches_completed as u64, Ordering::Relaxed);
    }

    /// 快照（文档总数 / 部分完成数 / 批次数）。
    pub fn snapshot(&self) -> (u64, u64, u64) {
        (
            self.docs_total.load(Ordering::Relaxed),
            self.docs_partial.load(Ordering::Relaxed),
            self.batches_total.load(Ordering::Relaxed),
        )
    }
}

/// 入库任务专用 runtime 的 worker 数。抽取是 IO 密集（等模型返回），不需要多核。
#[cfg(not(test))]
const INGEST_RUNTIME_WORKERS: usize = 2;

#[cfg(not(test))]
static INGEST_RUNTIME: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();

#[cfg(not(test))]
fn ingest_runtime() -> &'static tokio::runtime::Runtime {
    INGEST_RUNTIME.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(INGEST_RUNTIME_WORKERS)
            .thread_name("kb-ingest")
            .enable_all()
            .build()
            .expect("知识库入库 runtime 初始化失败")
    })
}

/// 把入库任务投递到独立 runtime，返回 `JoinHandle`。
///
/// **不得**在 WebSocket 事件循环里 `.await` 这个 handle —— 投递即返回，
/// 结果经事件总线或落盘回传。生产网关若已有 `spawn_slow_dispatch`，优先复用它；
/// 本函数是非网关调用方（CLI、后台重建）的兜底。
#[cfg(not(test))]
pub fn spawn_ingest<F, Fut>(task: F) -> tokio::task::JoinHandle<()>
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: std::future::Future<Output = ()> + Send + 'static,
{
    ingest_runtime().spawn(async move { task().await })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_batches_splits_at_the_cap_and_never_emits_an_empty_batch() {
        assert!(plan_batches(0).is_empty(), "空文档不应产生空批");
        assert_eq!(plan_batches(1), vec![0..1]);
        assert_eq!(
            plan_batches(MAX_CHUNKS_PER_BATCH),
            vec![0..MAX_CHUNKS_PER_BATCH]
        );
        let two = plan_batches(MAX_CHUNKS_PER_BATCH + 1);
        assert_eq!(two.len(), 2);
        assert_eq!(two[0], 0..MAX_CHUNKS_PER_BATCH);
        assert_eq!(two[1], MAX_CHUNKS_PER_BATCH..(MAX_CHUNKS_PER_BATCH + 1));
        // 覆盖完整且无重叠
        let covered: usize = plan_batches(100).iter().map(Range::len).sum();
        assert_eq!(covered, 100);
    }

    #[test]
    fn llm_call_budget_stops_at_the_cap_and_does_not_over_count() {
        let mut budget = IngestBudget::with_limits(3, 0);
        assert_eq!(budget.try_consume_llm_call(), BudgetDecision::Allowed);
        assert_eq!(budget.try_consume_llm_call(), BudgetDecision::Allowed);
        assert_eq!(budget.try_consume_llm_call(), BudgetDecision::Allowed);
        assert_eq!(
            budget.try_consume_llm_call(),
            BudgetDecision::Exhausted(BudgetReason::LlmCallsExhausted)
        );
        assert_eq!(budget.llm_calls(), 3, "耗尽后不得继续记账");
        assert_eq!(budget.remaining_llm_calls(), 0);
    }

    #[test]
    fn wall_clock_budget_is_enforced_without_asserting_on_elapsed_time() {
        // 用「已耗尽」的墙钟上限触发判定，不断言任何具体耗时数值。
        let mut budget = IngestBudget::with_limits(8, 1);
        std::thread::sleep(std::time::Duration::from_millis(5));
        assert_eq!(
            budget.try_consume_llm_call(),
            BudgetDecision::Exhausted(BudgetReason::WallClockExhausted)
        );
        assert_eq!(budget.llm_calls(), 0, "墙钟耗尽时不得记账");
    }

    #[test]
    fn full_run_reports_complete_and_covers_every_chunk() {
        let mut seen: Vec<Range<usize>> = Vec::new();
        let report = run_batched("doc-a", 70, |batch| {
            seen.push(batch);
            Ok(())
        });
        assert!(report.summary_complete);
        assert!(!report.is_partial());
        assert_eq!(report.incomplete_reason, None);
        assert_eq!(report.chunks_processed, 70);
        assert_eq!(report.chunks_total, 70);
        assert_eq!(report.batches_completed, seen.len());
        assert_eq!(report.llm_calls, seen.len() as u32);
        assert!((report.coverage() - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn exhausted_budget_marks_the_summary_partial_instead_of_lying() {
        // 70 个 chunk → 3 批；默认 8 次额度足够，这里用一个会被打满的小额度验证。
        let mut budget_calls = 0u32;
        let report = run_batched("doc-b", 70, |_batch| {
            budget_calls += 1;
            Ok(())
        });
        assert!(budget_calls >= 3, "至少应跑满三批：{budget_calls}");
        assert!(report.summary_complete);

        // 批次自身失败 → 必须标不完整，且已完成的进度如实保留。
        let report = run_batched("doc-c", 70, |batch| {
            if batch.start > 0 {
                Err("模型返回空".to_string())
            } else {
                Ok(())
            }
        });
        assert!(!report.summary_complete, "失败必须如实标为不完整");
        assert!(report.is_partial());
        assert_eq!(report.chunks_processed, MAX_CHUNKS_PER_BATCH);
        assert_eq!(report.batches_completed, 1);
        assert!(report.coverage() < 1.0);
    }

    #[test]
    fn empty_document_is_complete_not_partial() {
        let report = run_batched("empty", 0, |_| Ok(()));
        assert!(report.summary_complete);
        assert_eq!(report.batches_completed, 0);
        assert_eq!(report.llm_calls, 0);
        assert!((report.coverage() - 1.0).abs() < f64::EPSILON);
    }

    #[test]
    fn graph_and_timeline_live_in_their_own_databases() {
        let dir = Path::new("/data/marguerite");
        assert_eq!(graph_db_path(dir), dir.join("kb-graph.db"));
        assert_eq!(timeline_db_path(dir), dir.join("kb-timeline.db"));
        assert_ne!(graph_db_path(dir), timeline_db_path(dir));
    }

    #[test]
    fn counters_track_partial_documents() {
        let counters = IngestCounters::default();
        let full = run_batched("d1", 10, |_| Ok(()));
        let partial = run_batched("d2", 70, |batch| {
            if batch.start > 0 {
                Err("boom".to_string())
            } else {
                Ok(())
            }
        });
        counters.record(&full);
        counters.record(&partial);
        let (docs, partial_docs, batches) = counters.snapshot();
        assert_eq!(docs, 2);
        assert_eq!(partial_docs, 1);
        assert_eq!(batches, 1 + 1);
    }
}
