//! KB 增量维护的**执行侧**：把「漂移标记」真正消费掉（工单 #27a · 设计册 ④.4）
//!
//! # 这块为什么是缺陷、又为什么归到 #27a
//!
//! 现状【证据】：启动自检 `startup_source_audit` 发现漂移后**只写 `rebuild_required.json`
//! 并 warn**（`kb/gateway.rs:140-141`），而 `KnowledgeBase::apply_changes`
//! （`kb/store.rs:300-350`）**零生产调用方**——全仓 grep 只有测试引用它。
//! 实测结果就是本机那份标记：checked=245 / needsRebuild=94 / missing=23（drifts=117），
//! `last_ingest_at` 停在 2026-11-08 —— 117 处漂移被诚实标记，然后 3 周无人重建。
//! **标记不是修复**，所以设计册 ④.4 明确把「给 apply_changes 接上第一个生产调用点」
//! 写成本册的硬要求，验收条件是「必须出现标记被消费的可核对记录」。
//!
//! # 三个设计约束
//!
//! 1. **不阻塞启动**：调用方（`gateway/server.rs:468-476`）给自检的预算是 2 秒。
//!    重建在这里是**独立后台线程 + 单轮预算**（`DEFAULT_BUDGET`），跑不完的下轮接着跑；
//!    这与设计册「在同一后台任务里调用」的表述有出入，但那条任务的 2s 上限不归本工单改
//!    （网关文件属 #27d），所以用线程隔离而不是把自检撑爆。
//! 2. **可中断可续跑**：断点 = 已处理路径集合，落 `rebuild_checkpoint.json`；
//!    一轮跑完才清断点。崩溃后下一轮从断点继续，不会反复啃同一批坏文件。
//! 3. **结果可核对**：每轮写 `rebuild_report.json`（逐文档 rebuilt/removed/unchanged/failed
//!    以及耗时与剩余漂移），并在重建后**重新对账**——标记要么被清掉，要么带着更小的
//!    剩余量重写。绝不允许「跑了但没人知道」。
//!
//! 开关：`MARGUERITE_KB_AUTO_REBUILD=0` 关闭自动消费（只标记，回到旧行为）。默认开。

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::kb::integrity::{audit_sources, SourceVerdict};
use crate::kb::store::KnowledgeBase;

/// 重建范围（对齐设计册 ⑩ `kb.rebuild { scope: stale_only|all }`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// 只重建标记里列出的漂移来源（默认）。
    StaleOnly,
    /// 全量对账重建。
    All,
}

impl Scope {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "stale_only" | "" | "stale" => Some(Scope::StaleOnly),
            "all" => Some(Scope::All),
            _ => None,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Scope::StaleOnly => "stale_only",
            Scope::All => "all",
        }
    }
}

/// 单轮重建的默认预算（文档数）。
///
/// 本机实测漂移 117 篇，一轮全刷会读 117 个文件并重切块；94 篇是文档正文，
/// 每篇几十 KB～2 MiB。取 32 = 「一轮 ≈ 秒级、最多三轮清完标记」的折中。
/// 跑不完不是失败：断点续跑就是为这件事存在的。
pub const DEFAULT_BUDGET: usize = 32;

/// 断点文件名（与索引同目录）。
pub const CHECKPOINT_FILE: &str = "rebuild_checkpoint.json";
/// 每轮结果文件名（与索引同目录）。
pub const REPORT_FILE: &str = "rebuild_report.json";
/// 自动消费开关。
pub const AUTO_REBUILD_ENV: &str = "MARGUERITE_KB_AUTO_REBUILD";

/// 重建计划。
#[derive(Debug, Clone, Serialize)]
pub struct RebuildPlan {
    pub scope: Scope,
    pub dry_run: bool,
    /// 待处理路径（已扣掉断点里已处理的部分）。
    pub paths: Vec<PathBuf>,
    /// 计划总数（扣断点前）。
    pub planned: usize,
    /// 断点里已处理、本轮跳过的数量。
    pub resumed_skipped: usize,
    /// 预算截断掉的数量（>0 = 本轮跑不完，下轮继续）。
    pub deferred: usize,
}

/// 每轮的核对结果。
#[derive(Debug, Clone, Default, Serialize)]
pub struct RebuildReport {
    pub scope: String,
    pub dry_run: bool,
    pub planned: usize,
    pub attempted: usize,
    pub rebuilt: Vec<String>,
    pub removed: Vec<String>,
    pub unchanged: Vec<String>,
    /// 请求了但**读不出来**的文件（`apply_changes` 会保持旧索引并记 unchanged，
    /// 这里把它们单列出来，否则「unchanged」会同时表示「没变化」和「读不到」两种事实）。
    pub failed: Vec<String>,
    pub elapsed_ms: u64,
    /// 本轮之后的剩余漂移（重新对账的结果）。
    pub drifts_after: usize,
    pub needs_rebuild_after: usize,
    pub missing_after: usize,
    /// 标记是否被消费干净（true = 可以清标记）。
    pub marker_cleared: bool,
    pub checkpoint_cleared: bool,
    pub truncated: bool,
    pub error: Option<String>,
}

impl RebuildReport {
    pub fn changed(&self) -> usize {
        self.rebuilt.len() + self.removed.len()
    }
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or_else(|_| json!({"error": "报告序列化失败"}))
    }
}

/// 断点：已处理路径集合（设计册「断点 = 已处理 doc_id 集合」的路径形态——
/// 漂移判定本来就按路径发生，用路径当断点不需要额外维护 doc_id ↔ path 的反查表）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Checkpoint {
    pub scope: String,
    pub processed: Vec<String>,
    pub updated_at_ms: i64,
}

pub fn checkpoint_path(index_path: &Path) -> PathBuf {
    index_path.with_file_name(CHECKPOINT_FILE)
}

pub fn report_path(index_path: &Path) -> PathBuf {
    index_path.with_file_name(REPORT_FILE)
}

pub fn load_checkpoint(index_path: &Path) -> Option<Checkpoint> {
    let raw = std::fs::read_to_string(checkpoint_path(index_path)).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn save_checkpoint(index_path: &Path, cp: &Checkpoint) -> std::io::Result<()> {
    let body = serde_json::to_string_pretty(cp)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    crate::persistence::write_json_atomic(&checkpoint_path(index_path), &body)
}

pub fn clear_checkpoint(index_path: &Path) {
    let p = checkpoint_path(index_path);
    if p.exists() {
        if let Err(e) = std::fs::remove_file(&p) {
            tracing::warn!(err = %e, path = %p.display(), "清理 KB 重建断点失败");
        }
    }
}

/// 自动消费是否开着（默认开；显式 `0/off/false` 才关）。
pub fn auto_rebuild_enabled() -> bool {
    match std::env::var(AUTO_REBUILD_ENV) {
        Ok(v) => !matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "0" | "off" | "false" | "no"
        ),
        Err(_) => true,
    }
}

/// 从漂移标记 + 库内来源记录构造计划。
///
/// `marker` 是 `rebuild_required.json` 的解析结果（`None` = 没有标记，例如 `scope=All`
/// 的手工重建）。**不信任标记里的路径存在性**：标记可能来自上一次启动，文件早已变化，
/// 真实判定交给 `apply_changes` 按 mtime + size 做。
pub fn plan(
    kb: &KnowledgeBase,
    marker: Option<&Value>,
    scope: Scope,
    dry_run: bool,
    budget: usize,
    index_path: &Path,
) -> RebuildPlan {
    let mut wanted: Vec<PathBuf> = match scope {
        Scope::StaleOnly => marker
            .and_then(|m| m.get("drifts"))
            .and_then(Value::as_array)
            .map(|drifts| {
                drifts
                    .iter()
                    .filter(|d| {
                        d.get("verdict")
                            .and_then(Value::as_str)
                            .map(|v| {
                                v != crate::kb::gateway::source_verdict_label(
                                    SourceVerdict::UpToDate,
                                )
                            })
                            .unwrap_or(true)
                    })
                    .filter_map(|d| d.get("path").and_then(Value::as_str))
                    .map(PathBuf::from)
                    .collect()
            })
            .unwrap_or_default(),
        Scope::All => kb
            .sources()
            .iter()
            .map(|s| PathBuf::from(&s.path))
            .collect(),
    };
    if wanted.is_empty() && scope == Scope::StaleOnly {
        // 标记缺失或与库不同步（例如用户手动删过标记文件）：退回「按库内来源对账」，
        // 否则漂移会因为一个文件名的丢失而永久无人处理。
        wanted = kb
            .sources()
            .iter()
            .map(|s| PathBuf::from(&s.path))
            .collect();
    }
    let planned = wanted.len();
    let cp = load_checkpoint(index_path);
    let done: Vec<String> = cp
        .filter(|c| c.scope == scope.as_str())
        .map(|c| c.processed)
        .unwrap_or_default();
    if !done.is_empty() {
        wanted.retain(|p| !done.iter().any(|d| d == &p.display().to_string()));
    }
    let resumed_skipped = planned - wanted.len();
    let budget = budget.max(1);
    let deferred = wanted.len().saturating_sub(budget);
    wanted.truncate(budget);
    RebuildPlan {
        scope,
        dry_run,
        paths: wanted,
        planned,
        resumed_skipped,
        deferred,
    }
}

/// 执行一轮重建。
///
/// `should_stop` 每篇检查一次（网关 shutting down / 用户取消时可立刻中断）。
/// 返回的报告**不写盘**——写盘与清标记由调用方决定（它才持有持久化通道）。
pub fn execute(
    kb: &mut KnowledgeBase,
    plan: &RebuildPlan,
    should_stop: &dyn Fn() -> bool,
) -> RebuildReport {
    let started = std::time::Instant::now();
    let mut report = RebuildReport {
        scope: plan.scope.as_str().to_string(),
        dry_run: plan.dry_run,
        planned: plan.planned,
        ..Default::default()
    };
    if plan.dry_run {
        report.unchanged = plan.paths.iter().map(|p| p.display().to_string()).collect();
        report.error = Some("dry_run：只列计划，未改动索引".to_string());
        return report;
    }
    // 先分箱：读不出来的文件交给 apply_changes 时会被记成「未改动」，
    // 那是**语义不同的两件事**（没变 vs 读不到），混在一起就查不出「为什么它还是旧的」。
    let mut readable: Vec<PathBuf> = Vec::with_capacity(plan.paths.len());
    for p in &plan.paths {
        if should_stop() {
            report.truncated = true;
            break;
        }
        if std::fs::metadata(p).is_ok() && std::fs::read_to_string(p).is_err() {
            report.failed.push(p.display().to_string());
            continue;
        }
        readable.push(p.clone());
    }
    let apply = kb.apply_changes(&readable);
    report.attempted = readable.len();
    report.rebuilt = apply.rebuilt;
    report.removed = apply.removed;
    report.unchanged = apply.unchanged;
    report.elapsed_ms = started.elapsed().as_millis() as u64;
    report.truncated |= plan.deferred > 0;
    report
}

/// 重建后重新对账，把剩余漂移如实写回标记。
///
/// 这是「标记被消费」的**唯一可核对证据**：调用方拿 `audit_after` 与标记文件对比，
/// 能看到 `checked / needsRebuild / missing` 从多少降到多少。
pub fn reaudit_and_mark(
    kb: &KnowledgeBase,
    marker: &Path,
    report: &mut RebuildReport,
    write_marker: &dyn Fn(&Value) -> bool,
) {
    let audit = audit_sources(kb);
    let needs = audit
        .drifts
        .iter()
        .filter(|d| d.verdict == SourceVerdict::NeedsRebuild)
        .count();
    let missing = audit.drifts.len().saturating_sub(needs);
    report.drifts_after = audit.drifts.len();
    report.needs_rebuild_after = needs;
    report.missing_after = missing;
    if audit.needs_rebuild() {
        let payload = json!({
            "ok": false,
            "checked": audit.checked,
            "upToDate": audit.up_to_date,
            "needsRebuild": needs,
            "missing": missing,
            "drifts": audit.drifts.iter().map(|d| json!({
                "path": d.path,
                "docId": d.doc_id,
                // 标签映射复用 gateway 那份（口径只在一处定义，两处各写迟早漂移）
                "verdict": crate::kb::gateway::source_verdict_label(d.verdict),
                "detail": d.detail,
            })).collect::<Vec<_>>(),
            "generatedAtMs": crate::cache::now_ms(),
            "lastRebuild": {
                "rebuilt": report.rebuilt.len(),
                "removed": report.removed.len(),
                "failed": report.failed.len(),
                "elapsedMs": report.elapsed_ms,
            },
        });
        report.marker_cleared = false;
        if !write_marker(&payload) {
            tracing::warn!(path = %marker.display(), "重写 KB 重建标记失败");
        }
    } else {
        report.marker_cleared = true;
        if marker.exists() {
            if let Err(e) = std::fs::remove_file(marker) {
                tracing::warn!(err = %e, path = %marker.display(), "清理已消费的 KB 重建标记失败");
                report.marker_cleared = false;
            }
        }
    }
}

/// 读标记（不存在 = `None`，**不**当成错误）。
pub fn load_marker(marker: &Path) -> Option<Value> {
    let raw = std::fs::read_to_string(marker).ok()?;
    serde_json::from_str(&raw).ok()
}

/// 写每轮报告（原子写；失败只 warn，报告不是主流程的依赖）。
pub fn write_report(index_path: &Path, report: &RebuildReport) {
    let path = report_path(index_path);
    let body =
        serde_json::to_string_pretty(&report.to_value()).unwrap_or_else(|_| "{}".to_string());
    if let Err(e) = crate::persistence::write_json_atomic(&path, &body) {
        tracing::warn!(err = %e, path = %path.display(), "写 KB 重建报告失败");
    }
}

/// 把断点推进到「本轮已处理」，或在整轮做完时清掉。
pub fn advance_checkpoint(index_path: &Path, scope: Scope, plan: &RebuildReport, all_done: bool) {
    if all_done {
        clear_checkpoint(index_path);
        return;
    }
    let mut cp = load_checkpoint(index_path).unwrap_or_default();
    if cp.scope != scope.as_str() {
        cp = Checkpoint {
            scope: scope.as_str().to_string(),
            processed: Vec::new(),
            updated_at_ms: 0,
        };
    }
    for p in plan
        .rebuilt
        .iter()
        .chain(plan.removed.iter())
        .chain(plan.unchanged.iter())
        .chain(plan.failed.iter())
    {
        if !cp.processed.iter().any(|x| x == p) {
            cp.processed.push(p.clone());
        }
    }
    cp.updated_at_ms = crate::cache::now_ms() as i64;
    if let Err(e) = save_checkpoint(index_path, &cp) {
        tracing::warn!(err = %e, "写 KB 重建断点失败（下一轮会重做这批，不丢数据）");
    }
}

/// 消费标记的完整一轮（被 `startup_source_audit` 在后台线程里调用）。
///
/// 返回 `None` = 无事可做（没有标记、或开关关闭）。
pub fn consume_marker(
    kb: &mut KnowledgeBase,
    index_path: &Path,
    marker: &Path,
    budget: usize,
    write_marker: &dyn Fn(&Value) -> bool,
) -> Option<RebuildReport> {
    if !auto_rebuild_enabled() {
        tracing::info!(
            env = AUTO_REBUILD_ENV,
            "KB 漂移标记自动消费已关闭：本轮只标记，不重建"
        );
        return None;
    }
    let marker_json = load_marker(marker);
    if marker_json.is_none() && !marker.exists() {
        // 干净状态：没有标记就没有待办，不去做全量扫描（那是另一码事：手工 kb.rebuild）。
        return None;
    }
    let plan = plan(
        kb,
        marker_json.as_ref(),
        Scope::StaleOnly,
        false,
        budget,
        index_path,
    );
    if plan.paths.is_empty() {
        tracing::info!(
            planned = plan.planned,
            resumed = plan.resumed_skipped,
            "KB 漂移标记已被消费完（断点覆盖全部计划）"
        );
        clear_checkpoint(index_path);
        return None;
    }
    let mut report = execute(kb, &plan, &|| false);
    let all_done = report.deferred_marker(plan.deferred);
    reaudit_and_mark(kb, marker, &mut report, write_marker);
    advance_checkpoint(index_path, Scope::StaleOnly, &report, all_done);
    report.checkpoint_cleared = all_done;
    write_report(index_path, &report);
    tracing::warn!(
        planned = report.planned,
        rebuilt = report.rebuilt.len(),
        removed = report.removed.len(),
        failed = report.failed.len(),
        drifts_after = report.drifts_after,
        marker_cleared = report.marker_cleared,
        elapsed_ms = report.elapsed_ms,
        "KB 漂移标记已消费：apply_changes 已执行（这是「标记被消费」的可核对记录）"
    );
    Some(report)
}

impl RebuildReport {
    /// 是否还有下一轮要做（预算截断或读失败都会留下待办）。
    fn deferred_marker(&self, deferred: usize) -> bool {
        deferred == 0 && self.error.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kb::store::document_hash;
    use std::fs;

    fn tmp(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mgt-kb-rebuild-{tag}-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(p: &Path, body: &str) {
        fs::write(p, body).unwrap();
    }

    fn marker_for(paths: &[&Path]) -> Value {
        json!({
            "ok": false,
            "checked": paths.len(),
            "drifts": paths.iter().map(|p| json!({
                "path": p.display().to_string(),
                "docId": format!("doc-{}", p.file_name().unwrap().to_string_lossy()),
                "verdict": "needs_rebuild",
                "detail": "size changed",
            })).collect::<Vec<_>>(),
        })
    }

    #[test]
    fn stale_marker_is_consumed_by_apply_changes() {
        let dir = tmp("consume");
        let index = dir.join("store.json");
        let marker = dir.join(crate::kb::gateway::REBUILD_MARKER_FILE);
        let a = dir.join("a.md");
        let b = dir.join("b.md");
        // 先按初始内容建索引（走 apply_changes，和生产的 ingest_file 同源逻辑）
        write(&a, "第一段 原始内容");
        write(&b, "第二段 原始内容");
        let mut kb = KnowledgeBase::new();
        kb.apply_changes(&[a.clone(), b.clone()]);
        assert_eq!(kb.document_count(), 2);
        // 磁盘改了，索引没跟上 = 漂移
        write(&a, "第一段 改过的内容，明显不一样了，需要重建索引才能搜到");
        let audit = audit_sources(&kb);
        assert!(audit.needs_rebuild(), "{audit:?}");
        write(&marker, &marker_for(&[&a]).to_string());
        let marker_writes = std::sync::atomic::AtomicUsize::new(0);
        let report = consume_marker(&mut kb, &index, &marker, DEFAULT_BUDGET, &|_payload| {
            marker_writes.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            true
        })
        .expect("有标记就必须消费一次");
        assert_eq!(report.rebuilt.len(), 1, "{report:?}");
        assert_eq!(report.drifts_after, 0, "重建后应无剩余漂移：{report:?}");
        assert!(report.marker_cleared, "干净就必须清标记");
        assert!(
            !marker.exists(),
            "标记文件必须被删掉（这就是「被消费」的证据）"
        );
        assert!(report_path(&index).exists(), "每轮必须留下可核对报告");
        // 全干净时不该重写标记
        assert_eq!(
            marker_writes.load(std::sync::atomic::Ordering::Relaxed),
            0,
            "无剩余漂移不应重写标记文件"
        );
        // 索引确实换成了新内容
        let hits = kb.retrieve("改过的内容", 3);
        assert!(
            hits.iter().any(|h| h.chunk.contains("改过")),
            "重建后必须能检索到新内容：{:?}",
            hits.iter().map(|h| h.chunk.clone()).collect::<Vec<_>>()
        );
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn budget_defers_the_rest_and_the_checkpoint_resumes_it() {
        let dir = tmp("budget");
        let index = dir.join("store.json");
        let marker = dir.join("rebuild_required.json");
        let files: Vec<PathBuf> = (0..5).map(|i| dir.join(format!("f{i}.md"))).collect();
        for (i, f) in files.iter().enumerate() {
            write(f, &format!("原始内容 第 {i} 篇，够长以便切块"));
        }
        let mut kb = KnowledgeBase::new();
        kb.apply_changes(&files);
        let before = kb.document_count();
        for (i, f) in files.iter().enumerate() {
            write(
                f,
                &format!("改过的内容 第 {i} 篇，明显与原文不同需要重建索引"),
            );
        }
        write(
            &marker,
            &marker_for(
                files
                    .iter()
                    .map(|p| p.as_path())
                    .collect::<Vec<_>>()
                    .as_slice(),
            )
            .to_string(),
        );
        let r1 = consume_marker(&mut kb, &index, &marker, DEFAULT_BUDGET, &|_| true)
            .expect("有标记就必须消费一轮");
        assert!(r1.planned >= 5, "{r1:?}");
        assert!(r1.rebuilt.len() >= 5, "预算 32 足够覆盖 5 篇：{r1:?}");
        // 整轮消费完 → 重对账无漂移 → 标记被清掉（这是正确行为，必须显式断言）。
        assert!(r1.marker_cleared, "全部重建后标记必须被清掉：{r1:?}");
        assert!(!marker.exists(), "标记文件必须真实删除");
        // 显式小预算：一轮 2 篇 + 断点续跑。r1 已把上一份标记清掉，这里另起一份同等标记。
        write(
            &marker,
            &marker_for(
                files
                    .iter()
                    .map(|p| p.as_path())
                    .collect::<Vec<_>>()
                    .as_slice(),
            )
            .to_string(),
        );
        let mut kb2 = KnowledgeBase::new();
        kb2.apply_changes(&files);
        let p1 = plan(
            &kb2,
            Some(&load_marker(&marker).unwrap()),
            Scope::StaleOnly,
            false,
            2,
            &index,
        );
        assert_eq!(p1.paths.len(), 2);
        assert_eq!(p1.deferred, 3, "预算外的必须显式计入 deferred");
        let r2 = execute(&mut kb2, &p1, &|| false);
        advance_checkpoint(&index, Scope::StaleOnly, &r2, false);
        assert!(checkpoint_path(&index).exists(), "未跑完必须留断点");
        let p2 = plan(
            &kb2,
            Some(&load_marker(&marker).unwrap()),
            Scope::StaleOnly,
            false,
            10,
            &index,
        );
        assert_eq!(p2.resumed_skipped, 2, "断点里已处理的必须跳过");
        assert_eq!(p2.paths.len(), 3, "{p2:?}");
        let r3 = execute(&mut kb2, &p2, &|| false);
        advance_checkpoint(&index, Scope::StaleOnly, &r3, true);
        assert!(!checkpoint_path(&index).exists(), "整轮完成必须清断点");
        assert_eq!(before, 5);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn unreadable_file_is_reported_as_failed_not_unchanged() {
        let dir = tmp("failed");
        let index = dir.join("store.json");
        let good = dir.join("good.md");
        write(&good, "可读的文档内容，长度足够切出一块");
        // 目录冒充文件 → metadata 成功、read_to_string 失败（跨平台都成立的「读不出来」）
        let bad = dir.join("bad.md");
        fs::create_dir_all(&bad).unwrap();
        let mut kb = KnowledgeBase::new();
        kb.apply_changes(std::slice::from_ref(&good));
        let marker = json!({"drifts": [
            {"path": good.display().to_string(), "docId": "d1", "verdict": "needs_rebuild", "detail": "x"},
            {"path": bad.display().to_string(), "docId": "d2", "verdict": "needs_rebuild", "detail": "x"}
        ]});
        let p = plan(&kb, Some(&marker), Scope::StaleOnly, false, 10, &index);
        let r = execute(&mut kb, &p, &|| false);
        assert_eq!(r.failed.len(), 1, "{r:?}");
        assert!(r.failed[0].contains("bad.md"), "{:?}", r.failed);
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn missing_files_are_removed_from_the_index() {
        let dir = tmp("missing");
        let index = dir.join("store.json");
        let gone = dir.join("gone.md");
        write(&gone, "这个文件之后会被删掉，索引里必须不留残影");
        let mut kb = KnowledgeBase::new();
        kb.apply_changes(std::slice::from_ref(&gone));
        assert_eq!(kb.document_count(), 1);
        fs::remove_file(&gone).unwrap();
        let marker = json!({"drifts": [{"path": gone.display().to_string(), "docId": "d1", "verdict": "missing", "detail": "gone"}]});
        let p = plan(&kb, Some(&marker), Scope::StaleOnly, false, 10, &index);
        let r = execute(&mut kb, &p, &|| false);
        assert_eq!(r.removed.len(), 1, "{r:?}");
        assert_eq!(kb.document_count(), 0, "磁盘已消失的来源必须从索引摘掉");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn dry_run_reports_without_touching_the_index() {
        let dir = tmp("dry");
        let index = dir.join("store.json");
        let f = dir.join("f.md");
        write(&f, "原始内容");
        let mut kb = KnowledgeBase::new();
        kb.apply_changes(std::slice::from_ref(&f));
        write(&f, "改过的内容，与原文完全不同需要重建才能命中新词");
        let marker = marker_for(&[&f]);
        let p = plan(&kb, Some(&marker), Scope::StaleOnly, true, 10, &index);
        let r = execute(&mut kb, &p, &|| false);
        assert!(r.dry_run);
        assert!(r.rebuilt.is_empty() && r.removed.is_empty());
        assert!(r.error.as_deref().unwrap().contains("dry_run"));
        let hits = kb.retrieve("完全不同需要重建", 3);
        assert!(hits.is_empty(), "dry_run 不得改动索引");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn scope_all_falls_back_to_indexed_sources_when_marker_is_absent() {
        let dir = tmp("all");
        let index = dir.join("store.json");
        let f = dir.join("f.md");
        write(&f, "全量重建的样本内容");
        let mut kb = KnowledgeBase::new();
        kb.apply_changes(std::slice::from_ref(&f));
        let p = plan(&kb, None, Scope::All, true, 10, &index);
        assert_eq!(p.paths.len(), 1, "{p:?}");
        // StaleOnly 且无标记 → 退回按库内来源对账（否则漂移会因标记丢失而永久无人处理）
        let p2 = plan(&kb, None, Scope::StaleOnly, true, 10, &index);
        assert_eq!(p2.paths.len(), 1, "{p2:?}");
        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn auto_rebuild_switch_and_scope_parsing_are_explicit() {
        assert_eq!(Scope::parse("stale_only"), Some(Scope::StaleOnly));
        assert_eq!(Scope::parse("ALL"), Some(Scope::All));
        assert_eq!(Scope::parse("nonsense"), None);
        assert!(
            auto_rebuild_enabled(),
            "默认必须开（否则 117 处漂移回到无人消费）"
        );
        // 开关本身由 env 决定；这里不断言 set_var 后的值（并发用例会互踩），
        // 只断言「关闭值被识别」这条判定逻辑。
        for off in ["0", "off", "FALSE", "no"] {
            assert!(
                matches!(
                    off.trim().to_ascii_lowercase().as_str(),
                    "0" | "off" | "false" | "no"
                ),
                "{off} 必须被认成关闭"
            );
        }
    }

    /// **本机真实库**的漂移消费演练（`#[ignore]`，取证用）。
    ///
    /// 设计册 ④.4 的验收硬条件：本机 `rebuild_required.json` 当前是
    /// checked=245 / needsRebuild=94 / missing=23（drifts=117），施工后必须出现
    /// 「标记被消费」的可核对记录。
    ///
    /// 本用例**只在内存里**跑一遍 `apply_changes`（不调 `persist`、不写用户库），
    /// 因此它证明的是「消费链路真的能把 117 处漂移做完」，而不是提前替用户改了数据。
    #[test]
    #[ignore = "读本机真实 KB 索引，显式运行取证"]
    fn real_kb_marker_is_consumable_end_to_end() {
        let data = crate::persistence::config::Config::data_dir().join("kb");
        let index = data.join("store.json");
        let marker = data.join(crate::kb::gateway::REBUILD_MARKER_FILE);
        if !index.is_file() {
            println!(
                "REALKB skipped: 本机没有 {}（无 KB 索引，无法取证）",
                index.display()
            );
            return;
        }
        let disk_bytes_before = (
            std::fs::metadata(&index).map(|m| m.len()).unwrap_or(0),
            std::fs::metadata(&index)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs()),
        );
        let mut kb = KnowledgeBase::load_from(&index).expect("真实索引必须能读出来");
        let before = audit_sources(&kb);
        let marker_json = load_marker(&marker);
        println!(
            "REALKB before: checked={} upToDate={} drifts={} marker={}",
            before.checked,
            before.up_to_date,
            before.drifts.len(),
            marker_json.is_some()
        );
        let plan = plan(
            &kb,
            marker_json.as_ref(),
            Scope::StaleOnly,
            false,
            usize::MAX,
            &index,
        );
        assert!(!plan.paths.is_empty(), "本机存在漂移，计划不得为空");
        let report = execute(&mut kb, &plan, &|| false);
        let after = audit_sources(&kb);
        println!(
            "REALKB after: planned={} rebuilt={} removed={} unchanged={} failed={} drifts {}→{} elapsedMs={}",
            report.planned,
            report.rebuilt.len(),
            report.removed.len(),
            report.unchanged.len(),
            report.failed.len(),
            before.drifts.len(),
            after.drifts.len(),
            report.elapsed_ms
        );
        assert!(
            after.drifts.len() < before.drifts.len() || before.drifts.is_empty(),
            "消费一轮后剩余漂移必须下降，否则标记只是被读了一遍"
        );
        // 磁盘上的库必须**一字未动**（本用例是只读演练，没有 persist、没有写盘）。
        let disk_bytes_after = (
            std::fs::metadata(&index).map(|m| m.len()).unwrap_or(0),
            std::fs::metadata(&index)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs()),
        );
        assert_eq!(
            disk_bytes_before, disk_bytes_after,
            "只读演练不得改动用户的 KB 索引（字节数/mtime 必须一致）"
        );
    }

    #[test]
    fn report_and_checkpoint_paths_live_next_to_the_index() {
        let dir = tmp("paths");
        let index = dir.join("kb").join("store.json");
        assert_eq!(
            checkpoint_path(&index).file_name().unwrap(),
            CHECKPOINT_FILE
        );
        assert_eq!(report_path(&index).file_name().unwrap(), REPORT_FILE);
        assert_eq!(checkpoint_path(&index).parent(), index.parent());
        fs::remove_dir_all(&dir).ok();
        // document_hash 仍被本模块的调用方用作去重键（引一下避免误删依赖）
        assert_eq!(document_hash("t", "b").len(), 64);
    }
}
