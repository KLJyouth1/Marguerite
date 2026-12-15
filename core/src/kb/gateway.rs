//! 知识库网关 RPC（`kb.status` / `kb.search` / `kb.ingest`）
//!
//! 把 `kb/` 引擎（BM25 检索 + 去噪 + 图谱 + 审计）暴露给 Web UI：
//! - 进程级 `KnowledgeBase` 单例，索引持久化到 `<data_dir>/kb/store.json`；
//! - 首次访问且索引为空时，把 context 台账（会话历史）作为种子灌入；
//! - `kb.ingest` 的入库关卡顺序固定：去噪 → 内容哈希去重 → 切块索引 → 图谱 → 审计。
//!
//! 失败一律**如实回报**（带稳定错误码），不静默丢弃：
//! `KB_QUOTA_EXCEEDED` / `KB_DOC_TOO_LARGE` / `KB_FILE_TOO_LARGE` /
//! `KB_INVALID_PARAMS` / `PATH_OUTSIDE_ROOTS` / `RBAC_FORBIDDEN`。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use serde_json::{json, Value};

#[cfg(not(test))]
use crate::context::session::SessionContext;
use crate::kb::compiler;
use crate::kb::denoiser::filter_documents;
use crate::kb::integrity::{audit, audit_sources, SourceAuditReport, SourceVerdict};
use crate::kb::store::{
    document_hash, mtime_ms, parse_citation, EvidenceAnchor, EvidenceKind, KnowledgeBase,
    RetrievalResult,
};
use crate::persistence::config::Config;
use crate::rbac::policy::Policy;
use crate::rbac::roles::Role;
use crate::tools::fs_path::safe_resolve_any;

/// 单文档文本上限：2 MiB。
pub const MAX_DOC_BYTES: usize = 2 * 1024 * 1024;
/// 单库文档数上限。
pub const MAX_DOCUMENTS: usize = 5_000;
/// `kb.ingest_file` 文件大小上限：5 MiB。
pub const MAX_FILE_BYTES: u64 = 5 * 1024 * 1024;

/// 持久化 + 健康状态（`persisted` 如实反映最近一次加载/写盘结果）。
struct KbState {
    kb: KnowledgeBase,
    path: PathBuf,
    persisted: bool,
    last_error: Option<String>,
    /// 自动召回查询缓存。只缓存可审计的 BM25 原始命中，不缓存 RRF 分。
    auto_recall_cache: Mutex<HashMap<AutoRecallKey, Vec<RetrievalResult>>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct AutoRecallKey {
    query: String,
    top_k: usize,
}

/// 自动召回查询缓存上限；达到上限整体清空，避免长期会话无限增长。
const AUTO_RECALL_CACHE_CAPACITY: usize = 64;
/// 单条用户消息送入 BM25 的最大字符数。用户可能粘贴整份日志；不限制时
/// 查询 token 数 × 全库 chunk 数会让每轮召回的开销随粘贴长度失控。
const AUTO_RECALL_MAX_QUERY_CHARS: usize = 2_000;

/// 索引文件路径（生产：`Config::data_dir()/kb/store.json`）。
///
/// 单测用独立临时目录：否则每个 `cargo test` 都会写用户真实数据目录，
/// 且用例间相互污染（上一次运行的文档会让本次的去重用例直接失败）。
fn index_path() -> PathBuf {
    #[cfg(test)]
    {
        static TEST_DIR: OnceLock<PathBuf> = OnceLock::new();
        let dir = TEST_DIR.get_or_init(|| {
            std::env::temp_dir().join(format!("mgt-kb-gw-{}", uuid::Uuid::new_v4()))
        });
        dir.join("kb").join("store.json")
    }
    #[cfg(not(test))]
    {
        Config::data_dir().join("kb").join("store.json")
    }
}

fn load_state(path: PathBuf) -> KbState {
    // 兼容旧路径：历史版本把索引写在 `index.json`。首次升级到 `store.json` 时
    // 先读旧文件并把内容迁移到新路径，避免「升级后知识库凭空清空」。
    let legacy = path.with_file_name("index.json");
    let read_path = if !path.exists() && legacy.is_file() {
        legacy
    } else {
        path.clone()
    };
    let migrating = read_path != path;
    match KnowledgeBase::load_from(&read_path) {
        Ok(kb) => {
            let mut st = KbState {
                kb,
                path,
                persisted: true,
                last_error: None,
                auto_recall_cache: Mutex::new(HashMap::new()),
            };
            if migrating {
                persist(&mut st);
            }
            st
        }
        Err(e) => {
            // 首次启动（文件尚不存在）不是持久化故障：空库 + 可写即视为健康。
            // 只有「文件存在但读不出来/损坏/超限」才如实标 persisted:false。
            let exists = read_path.exists();
            KbState {
                kb: KnowledgeBase::new(),
                path,
                persisted: !exists,
                last_error: exists.then_some(e),
                auto_recall_cache: Mutex::new(HashMap::new()),
            }
        }
    }
}

/// 进程级知识库单例
fn state() -> &'static Mutex<KbState> {
    static KB: OnceLock<Mutex<KbState>> = OnceLock::new();
    KB.get_or_init(|| Mutex::new(load_state(index_path())))
}

/// `/knowledge` 页面知识库的只读快照（研究 pipeline 与页面同源）。
///
/// 复制一份而不是返回句柄：调用方在 `run_pipeline` 里跨 await 使用，不能持锁。
pub(crate) fn knowledge_snapshot() -> KnowledgeBase {
    lock_state().kb.clone()
}

fn lock_state() -> std::sync::MutexGuard<'static, KbState> {
    state().lock().unwrap_or_else(|e| e.into_inner())
}

/// 任何可能改变检索语料或证据锚点的写入口都必须调用；统计字段变化不必调用，
/// 但统一在 `persist` 中失效可以覆盖现有及后续写路径，避免漏失效导致旧命中残留。
fn invalidate_auto_recall_cache(st: &KbState) {
    st.auto_recall_cache
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clear();
}

/// 原子写回索引，并把真实结果写进 `persisted` / `lastError`。
fn persist(st: &mut KbState) {
    invalidate_auto_recall_cache(st);
    match st.kb.save_to(&st.path) {
        Ok(()) => {
            st.persisted = true;
            st.last_error = None;
        }
        Err(e) => {
            st.persisted = false;
            st.last_error = Some(format!("写入索引失败: {e}"));
        }
    }
}

/// 启动自检发现漂移时写下的重建标记文件名（与索引文件同目录）。
///
/// 标记是给**运维/下次自检**看的证据：漂移未被静默吞掉，也没有在启动时
/// 擅自重建（重建会阻塞启动且可能覆盖用户正在编辑的索引）。
pub const REBUILD_MARKER_FILE: &str = "rebuild_required.json";

/// 启动自检：把索引里的文件来源记录与磁盘现状逐条对账。
///
/// 由 `gateway::server::run` 在后台任务里调用（调用方负责 2s 超时）；
/// 无漂移则清掉陈旧标记，有漂移则写下 [`REBUILD_MARKER_FILE`] 并 `warn`。
///
/// **发现漂移后就地消费它**（工单 #27a · 设计册 ④.4.1）：写完标记后起一个独立后台线程
/// 调 [`rebuild_drifts`]，给零生产调用方的 `KnowledgeBase::apply_changes` 接上第一个
/// 生产调用点。用**线程**而不是在本函数里顺序做完，是因为调用方只给 2 秒预算
/// （`gateway/server.rs:468-476`，超时即放弃自检）——重建 100+ 篇文档必然超预算，
/// 撑爆那条纪律比晚几秒重建更糟。预算与断点见 [`crate::kb::rebuild`]。
pub fn startup_source_audit() {
    let drifted = {
        let st = lock_state();
        let marker = st.path.with_file_name(REBUILD_MARKER_FILE);
        let report = audit_sources_and_mark(&st.kb, &marker);
        report.verified && report.needs_rebuild()
    };
    if !drifted {
        return;
    }
    if !crate::kb::rebuild::auto_rebuild_enabled() {
        tracing::info!(
            env = crate::kb::rebuild::AUTO_REBUILD_ENV,
            "KB 漂移已标记，自动重建被关闭（本轮只标记）"
        );
        return;
    }
    // 单测不起了线程：`index_path()` 在 test 档是临时目录，线程与用例抢同一把锁
    // 只会制造 flaky；重建路径本身由 `crate::kb::rebuild` 的用例直接驱动。
    #[cfg(not(test))]
    std::thread::spawn(move || {
        let outcome = rebuild_drifts(crate::kb::rebuild::Scope::StaleOnly, false, None);
        tracing::info!(report = %outcome, "KB 漂移标记消费完成（结果已落 rebuild_report.json）");
    });
    #[cfg(test)]
    tracing::debug!("KB 漂移已标记（测试档不启动后台重建线程）");
}

/// **重建入口**：消费漂移标记 → `apply_changes` → 持久化 → 重新对账 → 落报告。
///
/// `dry_run = true` 只出计划不动索引。`budget` 是本轮最多处理的来源数
/// （默认 [`crate::kb::rebuild::DEFAULT_BUDGET`]）；跑不完的留下断点，下轮续跑。
///
/// 这是设计册 ⑩ 里 `kb.rebuild { scope, dryRun, budget }` 的 core 侧实现，
/// RPC 臂本身属 #27d（网关热文件由主会话串行合并）。
pub fn rebuild_drifts(
    scope: crate::kb::rebuild::Scope,
    dry_run: bool,
    budget: Option<usize>,
) -> Value {
    let started = std::time::Instant::now();
    let mut st = lock_state();
    let marker = st.path.with_file_name(REBUILD_MARKER_FILE);
    let budget = budget.unwrap_or(crate::kb::rebuild::DEFAULT_BUDGET);
    let marker_json = crate::kb::rebuild::load_marker(&marker);
    let plan = crate::kb::rebuild::plan(
        &st.kb,
        marker_json.as_ref(),
        scope,
        dry_run,
        budget,
        &st.path,
    );
    if dry_run {
        let report = crate::kb::rebuild::execute(&mut st.kb, &plan, &|| false);
        return json!({
            "ok": true,
            "dryRun": true,
            "scope": scope.as_str(),
            "planned": report.planned,
            "paths": report.unchanged,
            "elapsedMs": started.elapsed().as_millis() as u64,
        });
    }
    if plan.paths.is_empty() {
        return json!({
            "ok": true,
            "scope": scope.as_str(),
            "planned": plan.planned,
            "resumedSkipped": plan.resumed_skipped,
            "message": "没有待重建的来源（标记已消费完或库中没有文件来源记录）",
            "elapsedMs": started.elapsed().as_millis() as u64,
        });
    }
    let mut report = crate::kb::rebuild::execute(&mut st.kb, &plan, &|| false);
    // 索引变了就落盘（`persist` 会把 `persisted/lastError` 如实记进状态）。
    if report.changed() > 0 {
        persist(&mut st);
    }
    crate::kb::rebuild::reaudit_and_mark(&st.kb, &marker, &mut report, &|payload| {
        write_json_file(&marker, payload)
    });
    let all_done = plan.deferred == 0 && report.error.is_none();
    crate::kb::rebuild::advance_checkpoint(&st.path, scope, &report, all_done);
    report.checkpoint_cleared = all_done;
    crate::kb::rebuild::write_report(&st.path, &report);
    let mut value = report.to_value();
    if let Some(obj) = value.as_object_mut() {
        obj.insert("deferred".into(), json!(plan.deferred));
        obj.insert("resumedSkipped".into(), json!(plan.resumed_skipped));
        obj.insert("persisted".into(), json!(st.persisted));
        obj.insert(
            "elapsedMsTotal".into(),
            json!(started.elapsed().as_millis() as u64),
        );
    }
    value
}

/// 写 JSON 文件（重建标记用；标记不是主数据，直写即可，失败由调用方记 warn）。
fn write_json_file(path: &Path, payload: &Value) -> bool {
    (|| -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(
            path,
            serde_json::to_string_pretty(payload).unwrap_or_default(),
        )
    })()
    .is_ok()
}

/// `kb.rebuild` RPC：`{ scope?: "stale_only"|"all", dryRun?: bool, budget?: number }`。
///
/// 薄接线到 [`rebuild_drifts`]：参数非法如实回 `KB_INVALID_PARAMS`，不猜默认值；
/// 结果由 `rebuild_drifts` 自带 `ok`/报告字段（dryRun 时只出计划不动索引）。
pub fn rebuild(params: &Value) -> Value {
    let scope_raw = params.get("scope").and_then(Value::as_str).unwrap_or("");
    let Some(scope) = crate::kb::rebuild::Scope::parse(scope_raw) else {
        return json!({
            "ok": false,
            "code": "KB_INVALID_PARAMS",
            "message": format!("scope 只接受 stale_only | all（收到 {scope_raw:?}）"),
        });
    };
    let dry_run = params
        .get("dryRun")
        .or_else(|| params.get("dry_run"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let budget = params
        .get("budget")
        .and_then(Value::as_u64)
        .map(|b| b as usize);
    rebuild_drifts(scope, dry_run, budget)
}

/// `kb.rebuild.status`：重建面只读快照（漂移标记 / 断点 / 上一轮报告）。
///
/// 三个文件全部来自磁盘真实状态；缺失即为空（`null`），不编造「最近一次成功」。
pub fn rebuild_status() -> Value {
    let st = lock_state();
    let marker_path = st.path.with_file_name(REBUILD_MARKER_FILE);
    let marker = crate::kb::rebuild::load_marker(&marker_path);
    let checkpoint = crate::kb::rebuild::load_checkpoint(&st.path);
    let last_report = std::fs::read_to_string(crate::kb::rebuild::report_path(&st.path))
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok());
    json!({
        "ok": true,
        "pendingDrift": marker.is_some(),
        "marker": marker,
        "markerPath": marker_path.display().to_string(),
        "checkpoint": checkpoint.map(|c| json!({
            "scope": c.scope,
            "processed": c.processed.len(),
            "updatedAtMs": c.updated_at_ms,
        })),
        "lastReport": last_report,
        "indexPath": st.path.display().to_string(),
        "autoRebuildEnabled": crate::kb::rebuild::auto_rebuild_enabled(),
    })
}

/// 对账 + 落标记（纯函数式入口：不读时钟以外的外部状态，测试可直接驱动）。
fn audit_sources_and_mark(kb: &KnowledgeBase, marker: &Path) -> SourceAuditReport {
    let report = audit_sources(kb);
    if !report.verified {
        tracing::info!(
            checked = report.checked,
            "KB 启动自检：索引里没有文件来源记录，无法对账（不得当成已通过）"
        );
        return report;
    }
    if !report.needs_rebuild() {
        // 干净：清掉上一次留下的陈旧标记（陈旧标记会冒充「当前仍需重建」）。
        if marker.exists() {
            if let Err(e) = std::fs::remove_file(marker) {
                tracing::warn!(
                    err = %e,
                    path = %marker.display(),
                    "清理陈旧的 KB 重建标记失败"
                );
            }
        }
        tracing::info!(
            checked = report.checked,
            up_to_date = report.up_to_date,
            "KB 启动自检通过：来源记录与磁盘一致"
        );
        return report;
    }

    let needs_rebuild = report
        .drifts
        .iter()
        .filter(|d| d.verdict == SourceVerdict::NeedsRebuild)
        .count();
    let missing = report.drifts.len() - needs_rebuild;
    let payload = json!({
        "ok": false,
        "checked": report.checked,
        "upToDate": report.up_to_date,
        "needsRebuild": needs_rebuild,
        "missing": missing,
        "drifts": report.drifts.iter().map(|d| json!({
            "path": d.path,
            "docId": d.doc_id,
            "verdict": source_verdict_label(d.verdict),
            "detail": d.detail,
        })).collect::<Vec<_>>(),
        "generatedAtMs": crate::cache::now_ms(),
    });
    let write_result = (|| -> std::io::Result<()> {
        if let Some(dir) = marker.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let body = serde_json::to_string_pretty(&payload)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(marker, body)
    })();
    match write_result {
        Ok(()) => tracing::warn!(
            drifts = report.drifts.len(),
            needs_rebuild,
            missing,
            marker = %marker.display(),
            "KB 启动自检发现来源漂移：已写重建标记（本次不自动重建）"
        ),
        Err(e) => tracing::warn!(
            err = %e,
            drifts = report.drifts.len(),
            marker = %marker.display(),
            "KB 启动自检发现来源漂移，但重建标记写入失败"
        ),
    }
    report
}

pub(crate) fn source_verdict_label(verdict: SourceVerdict) -> &'static str {
    match verdict {
        SourceVerdict::UpToDate => "up_to_date",
        SourceVerdict::NeedsRebuild => "needs_rebuild",
        SourceVerdict::Missing => "missing",
    }
}

/// 测试用：读取进程级单例库的来源记录快照（验证 `ingest_file` 真的登记了来源）。
#[cfg(test)]
fn sources_snapshot() -> Vec<crate::kb::store::KbSource> {
    lock_state().kb.sources().to_vec()
}

/// 种子灌入标记（进程内只执行一次）
#[cfg(not(test))]
static SEEDED: OnceLock<()> = OnceLock::new();

/// 首次调用时把 context 台账（各会话历史）灌入 KB 作为种子。
///
/// **只在索引为空时灌入**：已有持久化索引时再灌一次只会制造与去重无关的
/// 重复文档（会话历史本来就会变化），破坏「重启后库内容不变」的预期。
///
/// 单测**不做种子灌入**：否则会读开发者本机真实 `data_dir/context`（数百个会话），
/// 既污染用例的文档计数，又让每条入库都拖上全量审计的 O(n²) 开销。
fn ensure_seeded() {
    #[cfg(test)]
    return;
    #[cfg(not(test))]
    SEEDED.get_or_init(|| {
        // ── 默认不灌（2026-11-08）────────────────────────────────────────
        // 实测这一段的产出就是知识库的全部内容：329 篇 / 115 万字符，
        // 全部是 `agent:main:webchat:*` 会话原文 + `ws.*` 测试夹具，**没有一篇
        // 用户参考资料**。中位快照只有几十个字符，`stats.last_ingest_at` 恒 null。
        //
        // 概念上也错位：会话历史属于「记忆」（感知/短期层已经在做），
        // 知识库是「用户提供的参考资料」。把前者灌进后者，结果是检索永远先在
        // 自己的对话记录里找答案 —— 看起来"有知识库"，实际是回音壁。
        //
        // 因此改为**显式开启**：确实想把历史会话当语料时才设
        // `MARGUERITE_KB_SEED_FROM_SESSIONS=1`，不设就不灌。
        let enabled = std::env::var("MARGUERITE_KB_SEED_FROM_SESSIONS")
            .map(|v| matches!(v.trim(), "1" | "true" | "yes" | "on"))
            .unwrap_or(false);
        if !enabled {
            tracing::info!(
                "KB 会话种子未启用（默认关闭）：知识库只收显式 ingest 的参考资料；如需灌历史会话请设 MARGUERITE_KB_SEED_FROM_SESSIONS=1"
            );
            return;
        }
        let mut st = lock_state();
        if st.kb.document_count() > 0 {
            return;
        }
        let dir = Config::data_dir().join("context");
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for entry in rd.flatten() {
                // 种子同样受配额边界约束：超限就停，不把「首次启动」变成一次静默的无限膨胀。
                if st.kb.document_count() >= MAX_DOCUMENTS {
                    tracing::warn!(limit = MAX_DOCUMENTS, "KB 种子灌入达到文档上限，后续会话不再灌入");
                    break;
                }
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
                let text: Vec<String> = ctx.entries.iter().map(|e| e.text.clone()).collect();
                if text.is_empty() {
                    continue;
                }
                let body = text.join("\n");
                if body.len() > MAX_DOC_BYTES {
                    tracing::warn!(session = %ctx.session, bytes = body.len(), "会话种子超过单文档上限，跳过");
                    continue;
                }
                let hash = document_hash(&ctx.session, &body);
                if st.kb.find_by_hash(&hash).is_none() {
                    st.kb.insert_document(&ctx.session, &body, &hash);
                }
            }
        }
        if st.kb.document_count() > 0 {
            persist(&mut st);
        }
    });
}

/// 全量两两审计的规模上限。
///
/// `integrity::audit` 的分块重复检测是 O(n²)；语料大到这个量级时每次入库都跑一遍会
/// 让网关长时间不可用。超限时**如实标 skipped**（不是假装健康，也不是静默跳过）。
const MAX_AUDIT_CHUNKS: usize = 2_000;

/// 审计视图：结果同时给结构化指标与可读 `issues`（空数组 = 无问题）。
fn audit_view(kb: &KnowledgeBase) -> (Value, Vec<String>) {
    if kb.chunk_count() > MAX_AUDIT_CHUNKS {
        let issues = vec![format!("audit_skipped:chunk_count>{}", MAX_AUDIT_CHUNKS)];
        return (
            json!({
                "ok": true,
                "skipped": true,
                "issues": issues,
                "chunkTotal": kb.chunk_count(),
            }),
            issues,
        );
    }
    let report = audit(kb);
    let mut issues: Vec<String> = Vec::new();
    if report.empty_chunks > 0 {
        issues.push(format!("empty_chunks:{}", report.empty_chunks));
    }
    if report.duplicate_chunk_pairs > 0 {
        issues.push(format!(
            "duplicate_chunk_pairs:{}",
            report.duplicate_chunk_pairs
        ));
    }
    if report.score_anomalies > 0 {
        issues.push(format!("score_anomalies:{}", report.score_anomalies));
    }
    (
        json!({
            "ok": report.ok,
            "issues": issues,
            "chunkTotal": report.chunk_total,
            "duplicateChunkPairs": report.duplicate_chunk_pairs,
            "emptyChunks": report.empty_chunks,
            "scoreAnomalies": report.score_anomalies,
        }),
        issues,
    )
}

/// 配额判定（纯函数，便于单测覆盖 5000 边界而不必真的灌 5000 篇）。
pub(crate) fn quota_violation(
    documents: usize,
    text_bytes: usize,
) -> Option<(&'static str, String)> {
    if text_bytes > MAX_DOC_BYTES {
        return Some((
            "KB_DOC_TOO_LARGE",
            format!(
                "单文档文本 {text_bytes} 字节超过上限 {MAX_DOC_BYTES} 字节（2MB，当前已索引 {documents} 篇）"
            ),
        ));
    }
    if documents >= MAX_DOCUMENTS {
        return Some((
            "KB_QUOTA_EXCEEDED",
            format!(
                "单库文档数已达上限 {MAX_DOCUMENTS}（当前 {documents} 篇），请先 kb.delete 再入库"
            ),
        ));
    }
    None
}

/// 写入口的 RBAC 校验（本地 owner 恒为 `Admin` → 恒通过，但校验真实执行）。
///
/// 说明：`SecuritySeam` 尚未接进 dispatch；在写函数入口直接调用 `Policy::check`
/// 是成本最低且可验证的接入方式 —— 未登记的方法会被 `requirement_for` 拒绝。
fn rbac_denied(method: &str) -> Option<Value> {
    match Policy.check(method, Role::Admin) {
        Ok(()) => None,
        Err(forbidden) => Some(json!({
            "ok": false,
            "code": forbidden.code,
            "method": method,
            "error": forbidden.message,
        })),
    }
}

/// `kb.status`：知识库健康 + 入库质量报告（全部取真实计数/真实文件大小）。
pub fn status() -> Value {
    ensure_seeded();
    let st = lock_state();
    let (audit_value, _) = audit_view(&st.kb);
    let stats = st.kb.stats();
    let size_bytes = std::fs::metadata(&st.path).map(|m| m.len()).unwrap_or(0);
    json!({
        "documents": st.kb.document_count(),
        "chunks": st.kb.chunk_count(),
        "engine": "bm25",
        "persisted": st.persisted,
        "storePath": st.path.display().to_string(),
        "duplicatesRejected": stats.duplicate_rejected,
        "denoisedDropped": stats.denoised_dropped,
        "rejected": stats.rejected,
        "lastIngestAt": stats.last_ingest_at,
        "sizeBytes": size_bytes,
        // 兼容旧前端/旧调用：`path` 与单数形式的质量计数保留为别名。
        "path": st.path.display().to_string(),
        "duplicateRejected": stats.duplicate_rejected,
        "denoisedRejected": stats.denoised_dropped,
        "audit": audit_value,
        "lastError": st.last_error,
        // 自动召回是否启用（楼层 `knowledge` 的生效值，唯一事实源在
        // `memory::layers`）。命中情况不在这里报：它属于每轮注入快照
        // （`memory.inject.last` 的 `knowledge` 行），两处各报一份必然漂移。
        "autoRecallEnabled": crate::memory::layers::ResolvedLayers::load().knowledge,
    })
}

fn anchor_json(anchor: &EvidenceAnchor) -> Value {
    json!({
        "kind": anchor.kind,
        "locator": anchor.locator(),
        "page": anchor.page,
        "block": anchor.block,
        "paragraph": anchor.paragraph,
        "table": anchor.table,
        "cell": anchor.cell,
        "t_start_ms": anchor.t_start_ms,
        "t_end_ms": anchor.t_end_ms,
        "bbox": anchor.bbox,
        "extractor": anchor.extractor,
    })
}

fn card_json(card: &crate::kb::knowledge_card::KnowledgeCard) -> Value {
    json!({
        "id": card.id,
        "title": card.title,
        "scope": card.scope,
        "claims": card.claims,
        "evidence": card.evidence,
        "supersedes": card.supersedes,
        "superseded_by": card.superseded_by,
        "updated_at": card.updated_at,
        "confidence": card.confidence,
        "compiled_by": card.compiled_by,
        "verification": card.verification,
        "active": card.is_active(),
    })
}

/// `kb.cards.list`：返回已持久化的 L1 卡片，默认包含历史版本以便审计。
pub fn cards_list(params: &Value) -> Value {
    let active_only = params
        .get("activeOnly")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let doc_id = params.get("doc_id").and_then(Value::as_str).unwrap_or("");
    let st = lock_state();
    let cards: Vec<Value> = st
        .kb
        .cards()
        .iter()
        .filter(|card| !active_only || card.is_active())
        .filter(|card| doc_id.is_empty() || card.scope == format!("source:{doc_id}"))
        .map(card_json)
        .collect();
    json!({ "ok": true, "cards": cards, "total": cards.len() })
}

/// `kb.cards.lint`：结构检查；不把它当成语义真实性证明。
pub fn cards_lint(params: &Value) -> Value {
    let stale_after_ms = params
        .get("stale_after_ms")
        .and_then(Value::as_u64)
        .unwrap_or(30 * 24 * 60 * 60 * 1000);
    let now_ms = crate::cache::now_ms();
    let st = lock_state();
    let issues = crate::kb::knowledge_card::lint_cards(st.kb.cards(), now_ms, stale_after_ms);
    let items: Vec<Value> = issues
        .iter()
        .map(|issue| {
            json!({
                "card_id": issue.card_id,
                "kind": issue.kind.label(),
                "detail": issue.detail,
            })
        })
        .collect();
    json!({
        "ok": items.is_empty(),
        "issues": items,
        "scanned": st.kb.cards().len(),
        "boundary": "仅检查结构、证据 locator 形态与 supersede 链；不验证 claim 语义真实性",
    })
}

fn compile_response(card: &crate::kb::knowledge_card::KnowledgeCard, created: bool) -> Value {
    json!({
        "ok": true,
        "created": created,
        "card": card_json(card),
        // 长任务完成通知的最小状态：当前编译在请求内同步完成，不虚构后台 job id。
        "job": { "state": "succeeded", "stage": "published" },
    })
}

/// `kb.cards.compile`：把指定文档编译成 L1 卡片并持久化。
///
/// `mode=deterministic` 为本地原文摘录；`mode=cloud_model` 必须显式
/// `cloud_consent=true`。云端调用失败返回 `KB_CARD_MODEL_FAILED`，不会静默改标
/// 为 deterministic 或返回一张未生成的假卡。
pub async fn cards_compile(params: &Value) -> Value {
    if let Some(denied) = rbac_denied("kb.cards.compile") {
        return denied;
    }
    let doc_id = params
        .get("doc_id")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let mode = params
        .get("mode")
        .and_then(Value::as_str)
        .unwrap_or("deterministic");
    if doc_id.is_empty() {
        return json!({"ok": false, "code": "KB_INVALID_PARAMS", "error": "doc_id 不可为空"});
    }
    if !matches!(mode, "deterministic" | "cloud_model") {
        return json!({"ok": false, "code": "KB_CARD_MODE_INVALID", "error": "mode 只接受 deterministic | cloud_model"});
    }
    if mode == "cloud_model"
        && !params
            .get("cloud_consent")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    {
        return json!({
            "ok": false,
            "code": "KB_CLOUD_CONSENT_REQUIRED",
            "error": "云端整理会把所选资料正文发送给用户配置的模型提供方；必须显式确认 cloud_consent=true",
        });
    }
    let at_ms = crate::cache::now_ms();
    let snapshot = lock_state().kb.clone();
    let Some(source_hash) = snapshot.document_hash(doc_id) else {
        return json!({
            "ok": false,
            "code": "KB_CARD_SOURCE_MISSING",
            "error": "源文档不存在或已删除，不能编译知识卡",
        });
    };
    let card = match mode {
        "deterministic" => match compiler::deterministic_card(&snapshot, doc_id, at_ms) {
            Ok(card) => card,
            Err(error) => {
                return json!({"ok": false, "code": "KB_CARD_COMPILE_FAILED", "error": error.to_string()});
            }
        },
        _ => {
            let prompt = cloud_compile_prompt(&snapshot, doc_id);
            let config = match Config::load() {
                Ok(config) => config,
                Err(error) => {
                    return json!({"ok": false, "code": "KB_CARD_MODEL_FAILED", "error": format!("模型配置读取失败: {error}")});
                }
            };
            let router = crate::model::ModelRouter::new(&config);
            let messages = vec![crate::types::Message::User {
                content: prompt,
                timestamp: chrono::Utc::now(),
            }];
            match router.chat(&messages).await {
                Ok(response) => {
                    match compiler::parse_cloud_card(&response.content, &snapshot, doc_id, at_ms) {
                        Ok(mut card) => {
                            card.compiled_by = format!("cloud_model:{}", config.model.model_name);
                            card
                        }
                        Err(error) => {
                            return json!({"ok": false, "code": "KB_CARD_OUTPUT_REJECTED", "error": error.to_string()});
                        }
                    }
                }
                Err(error) => {
                    return json!({"ok": false, "code": "KB_CARD_MODEL_FAILED", "error": error.to_string()});
                }
            }
        }
    };
    let mut st = lock_state();
    match publish_card_if_source_current(&mut st.kb, doc_id, &source_hash, card, at_ms) {
        Ok((published, created)) => {
            persist(&mut st);
            compile_response(&published, created)
        }
        Err(response) => response,
    }
}

/// 模型请求可能耗时很久；发布前必须重新确认源文档未被删除或替换。
/// 只比较文档级哈希：锚点单独变化不会改变它，因此这里不是证据正文的完整证明。
fn publish_card_if_source_current(
    kb: &mut KnowledgeBase,
    doc_id: &str,
    expected_hash: &str,
    card: crate::kb::knowledge_card::KnowledgeCard,
    at_ms: u64,
) -> Result<(crate::kb::knowledge_card::KnowledgeCard, bool), Value> {
    let Some(current_hash) = kb.document_hash(doc_id) else {
        return Err(json!({
            "ok": false,
            "code": "KB_CARD_SOURCE_MISSING",
            "error": "编译期间源文档已删除，本次知识卡不得发布",
        }));
    };
    if current_hash != expected_hash {
        return Err(json!({
            "ok": false,
            "code": "KB_CARD_SOURCE_CHANGED",
            "error": "编译期间源文档已变化，请重新检索并编译",
            "expected_document_sha256": expected_hash,
            "actual_document_sha256": current_hash,
        }));
    }
    kb.publish_card(card, at_ms)
        .map_err(|error| json!({"ok": false, "code": "KB_CARD_PUBLISH_FAILED", "error": error}))
}

fn cloud_compile_prompt(kb: &KnowledgeBase, doc_id: &str) -> String {
    let mut evidence = String::new();
    if let Some(doc) = kb.documents().iter().find(|doc| doc.doc_id == doc_id) {
        for (index, text) in doc.chunks.iter().enumerate().take(20) {
            evidence.push_str(&format!(
                "\n[citation: {}]\n{}\n",
                crate::kb::store::chunk_citation(doc_id, index),
                text
            ));
        }
    }
    format!(
        "你是知识库编译员。只能依据下列证据，不得使用外部常识。\n\
         返回严格 JSON：{{\"title\":\"...\",\"claims\":[{{\"text\":\"...\",\"citation\":\"kb://...\"}}]}}。\n\
         每条 claim 必须引用下方真实 citation；资料不足就返回空 claims 并在 title 说明。\n\
         不要输出 Markdown 代码围栏，不要编造 citation。\n{evidence}"
    )
}

/// `kb.evidence.get`：按 citation 独立回读证据正文与锚点。
///
/// 不接受路径、URL 或任意原文：citation 只能是 `kb://<doc_id>/chunk/<index>`，
/// 因而不能用这个 RPC 读取索引之外的本地文件。
pub fn get_evidence(params: &Value) -> Value {
    let citation = params.get("citation").and_then(Value::as_str).unwrap_or("");
    let (base_citation, expected_chunk_hash) = match citation.split_once("#sha256=") {
        Some((base, hash)) if hash.len() == 64 => (base, Some(hash)),
        Some(_) => {
            return json!({"ok": false, "code": "KB_CITATION_INVALID",
                "error": "citation 的 sha256 片段必须是 64 位十六进制"});
        }
        None => (citation, None),
    };
    let Some((doc_id, chunk_index)) = parse_citation(base_citation) else {
        return json!({
            "ok": false, "code": "KB_CITATION_INVALID",
            "error": "citation 必须是 kb://<doc_id>/chunk/<index>[#sha256=...]"
        });
    };
    let st = lock_state();
    let Some(record) = st.kb.evidence_for_chunk(&doc_id, chunk_index) else {
        return json!({
            "ok": false, "code": "KB_EVIDENCE_NOT_FOUND",
            "error": "找不到对应证据；文档可能已删除或重建", "citation": base_citation
        });
    };
    if let Some(expected) = expected_chunk_hash {
        if !expected.as_bytes().iter().all(u8::is_ascii_hexdigit)
            || !expected.eq_ignore_ascii_case(&record.content_sha256)
        {
            return json!({
                "ok": false, "code": "KB_EVIDENCE_HASH_MISMATCH",
                "error": "引用生成后证据正文已变化；请重新检索并编译知识卡",
                "citation": base_citation,
                "actual_sha256": record.content_sha256,
            });
        }
    }
    let document_sha256 = st.kb.document_hash(&doc_id);
    json!({
        "ok": true,
        "evidence": {
            "citation": record.citation,
            "doc_id": record.doc_id,
            "title": record.title,
            "chunk_index": record.chunk_index,
            "text": record.text,
            "content_sha256": record.content_sha256,
            "document_sha256": document_sha256,
            "source_path": record.source_path,
            "anchor": anchor_json(&record.anchor),
            "locator": record.anchor.locator(),
        }
    })
}

/// `kb.search`：BM25 语义检索
///
/// params: `{ query: string, topK?: number }` → `{ items: [{ doc_id, title, chunk, score }] }`
pub fn search(params: &Value) -> Value {
    ensure_seeded();
    let query = params.get("query").and_then(Value::as_str).unwrap_or("");
    let top_k = params
        .get("topK")
        .and_then(Value::as_u64)
        .or_else(|| params.get("top_k").and_then(Value::as_u64))
        .unwrap_or(5) as usize;
    if query.trim().is_empty() {
        return json!({ "items": [] });
    }
    let st = lock_state();
    let hits = st.kb.retrieve(query, top_k.min(20));
    json!({
        "items": hits.iter().map(|h| json!({
            "doc_id": h.doc_id,
            "title": h.title,
            "chunk": h.chunk,
            "chunk_index": h.chunk_index,
            "citation": h.citation,
            "source_path": h.source_path,
            "score": h.score,
            "evidence": anchor_json(&h.evidence),
        })).collect::<Vec<_>>(),
    })
}

/// `kb.search.hybrid`：BM25 + 向量 + RRF 融合检索（向量检索页数据源）。
///
/// 向量后端 = 进程级嵌入提供者（默认零依赖特征哈希 256 维；配置 backend=model 且启用 real-embed
/// 时为真实模型）。语料 > 2000 块时诚实降级纯 BM25；engine 字段如实回报，不冒充。
pub fn search_hybrid(params: &Value) -> Value {
    ensure_seeded();
    let query = params.get("query").and_then(Value::as_str).unwrap_or("");
    let top_k = params
        .get("topK")
        .and_then(Value::as_u64)
        .or_else(|| params.get("top_k").and_then(Value::as_u64))
        .unwrap_or(5) as usize;
    if query.trim().is_empty() {
        return json!({ "items": [], "engine": "bm25" });
    }
    let kb_snapshot = lock_state().kb.clone();
    let chunk_count = kb_snapshot.chunk_count();
    if chunk_count > 2000 {
        let hits = kb_snapshot.retrieve(query, top_k.min(20));
        return json!({
            "engine": "bm25",
            "items": hits.iter().map(|h| json!({
                "doc_id": h.doc_id, "title": h.title, "chunk": h.chunk,
                "citation": h.citation, "source_path": h.source_path,
                "evidence": anchor_json(&h.evidence),
                "bm25_score": h.score, "vector_score": 0.0, "fused_score": h.score,
            })).collect::<Vec<_>>(),
        });
    }
    let embedder = crate::memory::embedding::EmbeddingProvider::global();
    let mut retriever = crate::kb::hybrid::HybridRetriever::with_embedder(kb_snapshot, embedder);
    retriever.reindex_embeddings();
    let engine = match crate::persistence::config::Config::load() {
        Ok(c) if c.embeddings.backend.eq_ignore_ascii_case("model") => {
            "bm25+vector(model)".to_string()
        }
        _ => "bm25+vector(hash256)".to_string(),
    };
    let hits = retriever.retrieve(query, top_k.min(20));
    json!({
        "engine": engine,
        "items": hits.iter().map(|h| json!({
            "doc_id": h.doc_id,
            "title": h.title,
            "chunk": h.chunk,
            "bm25_score": h.bm25_score,
            "vector_score": h.vector_score,
            "fused_score": h.fused_score,
            "citation": h.citation,
            "source_path": h.source_path,
            "evidence": h.evidence.as_ref().map(anchor_json),
        })).collect::<Vec<_>>(),
    })
}

/// 自动召回：给聊天主链路用的**只读**知识库检索（楼层 `knowledge` 的实现）。
///
/// # 与 `kb.search` RPC 的三处差别（都是故意的）
///
/// 1. **不调 `ensure_seeded`**：会话种子会把知识库变回「会话日志」（见
///    [`ensure_seeded`] 的说明），而那正是知识库变成 100% 噪声的原因。
/// 2. **不做 RBAC**：这不是用户发起的 RPC，是模型自己上下文的一部分；
///    调用方已经过网关鉴权。
/// 3. **有相对分位下限**：`bm25_score` 只剔除零重合，只要有一个 bigram 相同就算命中。
///    不设下限时每轮都会塞进 3 条弱相关片段 —— 噪声挤占 1200 token 预算，
///    比不召回更糟（用户看到的是「记忆很丰富」，实际是干扰）。
///
/// 返回按得分降序，最多 `top_k` 条。库空时返回空 vec（正常路径，非错误）。
pub fn auto_recall(query: &str, top_k: usize) -> Vec<RetrievalResult> {
    auto_recall_from_state(&lock_state(), query, top_k)
}

fn auto_recall_from_state(st: &KbState, query: &str, top_k: usize) -> Vec<RetrievalResult> {
    let query = normalize_auto_recall_query(query);
    if query.is_empty() || top_k == 0 || st.kb.chunk_count() == 0 {
        return Vec::new();
    }
    let top_k = top_k.min(8);
    let key = AutoRecallKey {
        query: query.clone(),
        top_k,
    };
    if let Some(hits) = st
        .auto_recall_cache
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(&key)
        .cloned()
    {
        return hits;
    }
    let hits = auto_recall_in(&st.kb, &query, top_k);
    let mut cache = st
        .auto_recall_cache
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if cache.len() >= AUTO_RECALL_CACHE_CAPACITY {
        cache.clear();
    }
    cache.insert(key, hits.clone());
    hits
}

/// 查询级输入预算：按字符而非字节截断，避免切断 UTF-8；只取前缀，
/// 不做摘要或外部模型调用。
fn normalize_auto_recall_query(query: &str) -> String {
    let query = query.trim();
    if query.chars().count() <= AUTO_RECALL_MAX_QUERY_CHARS {
        return query.to_string();
    }
    query.chars().take(AUTO_RECALL_MAX_QUERY_CHARS).collect()
}

/// [`auto_recall`] 的纯函数内核：不碰单例，测试可直接驱动（避免并行用例争抢全局库）。
///
/// 复用 [`crate::kb::hybrid::HybridRetriever`] 的 BM25 路与查询缓存，但**不传入
/// 全局 embedder、不重建向量索引**：当前全局状态没有 KB 向量缓存，直接接向量会让
/// 每轮聊天对全库重新嵌入。因此这里的 `fused_score` 在单路时只承担 BM25 排名，
/// 返回给调用方的 `score` 始终是原始 BM25 分，弱相关阈值也只比较 BM25 原分。
fn auto_recall_in(kb: &KnowledgeBase, query: &str, top_k: usize) -> Vec<RetrievalResult> {
    let query = normalize_auto_recall_query(query);
    if query.is_empty() || top_k == 0 || kb.chunk_count() == 0 {
        return Vec::new();
    }
    // 每次调用新建的检索器只在本次多路融合内复用其内部缓存；跨轮查询去重
    // 由 `KbState::auto_recall_cache` 负责，不能把此处误说成跨轮缓存。
    let retriever = crate::kb::hybrid::HybridRetriever::bm25(kb);
    let hits = retriever.retrieve(&query, top_k.min(8));
    // 相对分位：低于头名 BM25 原分一半的视为弱相关。RRF 分只有名次倒数，
    // 不能与这个原始分阈值比较；向量路未接入时也没有向量相似度阈值可言。
    let floor = hits
        .iter()
        .find(|h| h.bm25_rank > 0)
        .map(|h| h.bm25_score * 0.5)
        .unwrap_or(0.0);
    hits.into_iter()
        .filter(|h| h.bm25_rank > 0 && h.bm25_score >= floor)
        .filter_map(|h| retrieval_from_hybrid(kb, h))
        .collect()
}

/// 把 hybrid 命中映射回调用方长期使用的 [`RetrievalResult`]。
///
/// `score` 只取原查询 BM25 原始分；`citation/chunk_index/title/source_path/evidence`
/// 全部经当前 KB 独立回读确认。向量独有或元信息缺失的候选没有真实 citation，
/// 这里返回 `None`，绝不按 `chunk-N` 猜 doc_id、chunk 下标或锚点。
fn retrieval_from_hybrid(
    kb: &KnowledgeBase,
    hit: crate::kb::hybrid::HybridResult,
) -> Option<RetrievalResult> {
    let (doc_id, chunk_index) = parse_citation(&hit.citation)?;
    if doc_id != hit.doc_id {
        return None;
    }
    let record = kb.evidence_for_chunk(&doc_id, chunk_index)?;
    if record.text != hit.chunk || record.citation != hit.citation {
        return None;
    }
    Some(RetrievalResult {
        doc_id,
        title: record.title,
        chunk: record.text,
        chunk_index,
        citation: record.citation,
        source_path: record.source_path,
        score: hit.bm25_score,
        evidence: record.anchor,
    })
}

#[derive(Debug)]
struct ParsedBlock {
    text: String,
    anchor: EvidenceAnchor,
}

fn optional_u64(obj: &Value, field: &str) -> Result<Option<u64>, Value> {
    match obj.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(value) => value.as_u64().map(Some).ok_or_else(|| {
            json!({"ok": false, "code": "KB_INVALID_PARAMS", "error": format!("{field} 必须是非负整数")})
        }),
    }
}

fn optional_u32(obj: &Value, field: &str) -> Result<Option<u32>, Value> {
    optional_u64(obj, field)?
        .map(|value| {
            u32::try_from(value).map_err(|_| {
                json!({
                    "ok": false,
                    "code": "KB_INVALID_PARAMS",
                    "error": format!("{field} 超出 u32 范围（0..={}）", u32::MAX),
                })
            })
        })
        .transpose()
}

/// 解析可选的结构化 block。调用方（PDF/表格/音视频适配器）负责提供真实定位；
/// 网关不根据文本内容猜测页码或时间。
fn parse_blocks(value: Option<&Value>) -> Result<Vec<ParsedBlock>, Value> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let Some(items) = value.as_array() else {
        return Err(
            json!({"ok": false, "code": "KB_INVALID_PARAMS", "error": "blocks 必须是数组"}),
        );
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let Some(obj) = item.as_object() else {
            return Err(
                json!({"ok": false, "code": "KB_INVALID_PARAMS", "error": "blocks[] 必须是对象"}),
            );
        };
        let text = obj
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        if text.trim().is_empty() {
            return Err(
                json!({"ok": false, "code": "KB_INVALID_PARAMS", "error": "blocks[].text 不可为空"}),
            );
        }
        let page = optional_u32(item, "page")?;
        let paragraph = optional_u32(item, "paragraph")?;
        let t_start_ms = optional_u64(item, "t_start_ms")?;
        let t_end_ms = optional_u64(item, "t_end_ms")?;
        let kind = match obj.get("kind").and_then(Value::as_str) {
            Some("paragraph") => EvidenceKind::Paragraph,
            Some("page_block") => EvidenceKind::PageBlock,
            Some("timestamp") => EvidenceKind::Timestamp,
            Some("table_cell") => EvidenceKind::TableCell,
            Some("image_region") => EvidenceKind::ImageRegion,
            Some("legacy_chunk") | None if page.is_some() || obj.contains_key("block") => {
                EvidenceKind::PageBlock
            }
            Some("legacy_chunk") | None if t_start_ms.is_some() => EvidenceKind::Timestamp,
            Some("legacy_chunk") | None
                if obj.contains_key("table") || obj.contains_key("cell") =>
            {
                EvidenceKind::TableCell
            }
            Some("legacy_chunk") | None if obj.contains_key("bbox") => EvidenceKind::ImageRegion,
            Some("legacy_chunk") | None => EvidenceKind::Paragraph,
            Some(other) => {
                return Err(
                    json!({"ok": false, "code": "KB_INVALID_PARAMS", "error": format!("未知 evidence kind: {other}")}),
                )
            }
        };
        let bbox = match obj.get("bbox") {
            None | Some(Value::Null) => None,
            Some(value) => {
                let arr = value.as_array().filter(|a| a.len() == 4).ok_or_else(|| {
                    json!({"ok": false, "code": "KB_INVALID_PARAMS", "error": "bbox 必须是 4 个整数"})
                })?;
                let mut coords = [0i32; 4];
                for (idx, value) in arr.iter().enumerate() {
                    coords[idx] = value.as_i64().and_then(|v| i32::try_from(v).ok()).ok_or_else(|| {
                        json!({"ok": false, "code": "KB_INVALID_PARAMS", "error": "bbox 坐标必须是 i32 整数"})
                    })?;
                }
                Some(coords)
            }
        };
        let string_field = |name: &str| obj.get(name).and_then(Value::as_str).map(str::to_string);
        out.push(ParsedBlock {
            text,
            anchor: EvidenceAnchor {
                kind,
                page,
                block: string_field("block"),
                paragraph,
                table: string_field("table"),
                cell: string_field("cell"),
                t_start_ms,
                t_end_ms,
                bbox,
                extractor: string_field("extractor"),
            },
        });
    }
    Ok(out)
}

/// 按原始顺序把 chunk 对回 block。长 block 被切成多块时共享同一锚点；
/// 对不上的 chunk 保持 legacy，绝不按数组下标猜页码。
fn apply_block_anchors(kb: &mut KnowledgeBase, doc_id: &str, blocks: &[ParsedBlock]) -> usize {
    if blocks.is_empty() {
        return 0;
    }
    let chunks: Vec<(usize, String)> = kb
        .documents()
        .iter()
        .find(|doc| doc.doc_id == doc_id)
        .map(|doc| doc.chunks.iter().cloned().enumerate().collect())
        .unwrap_or_default();
    let mut cursor = 0usize;
    let mut anchored = 0usize;
    for (index, text) in chunks {
        while cursor < blocks.len() {
            let block_text = blocks[cursor].text.trim();
            if block_text == text.trim() || block_text.contains(text.trim()) {
                break;
            }
            cursor += 1;
        }
        if let Some(block) = blocks.get(cursor) {
            if (block.text.trim() == text.trim() || block.text.contains(text.trim()))
                && kb.set_chunk_anchor(doc_id, index, block.anchor.clone())
            {
                anchored += 1;
            }
        }
    }
    anchored
}

/// `kb.ingest`：灌入一篇文档（标题 + 正文）。
///
/// params: `{ title: string, text: string, blocks?: ParsedBlock[] }`；
/// 成功回包含 `doc_id`、`hash`（去噪后正文的 sha256）与分块统计。
pub fn ingest(params: &Value) -> Value {
    if let Some(denied) = rbac_denied("kb.ingest") {
        return denied;
    }
    let blocks = match parse_blocks(params.get("blocks")) {
        Ok(blocks) => blocks,
        Err(response) => return response,
    };
    let title = params
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("untitled")
        .trim()
        .to_string();
    let title = if title.is_empty() {
        "untitled".to_string()
    } else {
        title
    };
    let text = params.get("text").and_then(Value::as_str).unwrap_or("");
    let owned_blocks;
    let blocks = if blocks.is_empty() {
        owned_blocks = plain_text_blocks(text);
        &owned_blocks
    } else {
        &blocks
    };
    ingest_gated(&title, text, blocks)
}

/// 纯文本按空行段落生成真实序号；不推断页码、表格或时间戳。
fn plain_text_blocks(text: &str) -> Vec<ParsedBlock> {
    text.split("\n\n")
        .enumerate()
        .filter_map(|(index, paragraph)| {
            let trimmed = paragraph.trim();
            (!trimmed.is_empty()).then(|| ParsedBlock {
                text: trimmed.to_string(),
                anchor: EvidenceAnchor {
                    kind: EvidenceKind::Paragraph,
                    paragraph: Some(u32::try_from(index + 1).unwrap_or(u32::MAX)),
                    ..EvidenceAnchor::default()
                },
            })
        })
        .collect()
}

/// 段落级去噪：`filter_documents` 逐段判定（过短 / 模板 / 标点噪声 / 低信息量 / 段间近重复），
/// 返回（保留正文, 丢弃段落数, 丢弃原因）。
///
/// 这是「被丢弃的段落计数」的唯一来源：`denoisedDropped` 统计的是段落数，不是文档数。
fn denoise_paragraphs(title: &str, text: &str) -> (String, u64, Vec<String>) {
    let pairs: Vec<(String, String)> = text
        .split("\n\n")
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| (title.to_string(), p.to_string()))
        .collect();
    let (kept, report) = filter_documents(&pairs);
    let clean = kept
        .iter()
        .map(|(_, body)| body.as_str())
        .collect::<Vec<_>>()
        .join("\n\n");
    let mut reasons: Vec<String> = report
        .reasons
        .iter()
        .map(|(reason, count)| format!("{reason}:{count}"))
        .collect();
    reasons.sort();
    (clean, report.dropped as u64, reasons)
}

/// 入库关卡（`kb.ingest` / `kb.ingest_file` 共用，顺序固定）：
/// 1. 参数校验（空内容 / 单文档 > 2MB / 文档数配额）
/// 2. 去噪（`denoiser::filter_documents`，段落级，统计丢弃段落数）
/// 3. 内容哈希去重（`sha256(title + "\n" + 正文)`）
/// 4. 段落切块 + 索引
/// 5. 图谱索引
/// 6. 完整性审计 + 立即持久化
fn ingest_gated(title: &str, text: &str, blocks: &[ParsedBlock]) -> Value {
    ensure_seeded();
    let mut st = lock_state();
    if text.trim().is_empty() {
        st.kb.stats_mut().rejected += 1;
        persist(&mut st);
        return json!({
            "ok": false,
            "code": "KB_INVALID_PARAMS",
            "error": "text 不可为空",
            "documents": st.kb.document_count(),
            "chunks": st.kb.chunk_count(),
        });
    }
    let documents = st.kb.document_count();
    if let Some((code, message)) = quota_violation(documents, text.len()) {
        st.kb.stats_mut().rejected += 1;
        persist(&mut st);
        return json!({
            "ok": false,
            "code": code,
            "error": message,
            "documents": documents,
            "chunks": st.kb.chunk_count(),
            "size": text.len(),
            "limits": { "maxDocumentBytes": MAX_DOC_BYTES, "maxDocuments": MAX_DOCUMENTS },
        });
    }

    // ① 去噪：逐段判定，保留合格段落
    let (clean, dropped, reasons) = denoise_paragraphs(title, text);
    if dropped > 0 {
        st.kb.stats_mut().denoised_dropped += dropped;
    }
    if clean.trim().is_empty() {
        st.kb.stats_mut().rejected += 1;
        persist(&mut st);
        let (audit_value, _) = audit_view(&st.kb);
        return json!({
            "ok": true,
            "ingested": false,
            "rejectedByDenoiser": true,
            "denoisedDropped": dropped,
            "reasons": reasons,
            "documents": st.kb.document_count(),
            "chunks": st.kb.chunk_count(),
            "quality": { "rejectedByDenoiser": true, "duplicate": false, "audit": audit_value },
        });
    }

    // ② 内容哈希去重：同一标题 + 正文只保留一篇（跨重启有效）
    let hash = document_hash(title, &clean);
    let duplicate_id = st.kb.find_by_hash(&hash).map(str::to_string);
    if let Some(doc_id) = duplicate_id {
        st.kb.stats_mut().duplicate_rejected += 1;
        persist(&mut st);
        let (audit_value, _) = audit_view(&st.kb);
        return json!({
            "ok": true,
            "ingested": false,
            "deduped": true,
            "duplicate": true,
            "doc_id": doc_id,
            "hash": hash,
            "denoisedDropped": dropped,
            "documents": st.kb.document_count(),
            "chunks": st.kb.chunk_count(),
            "quality": { "rejectedByDenoiser": false, "duplicate": true, "audit": audit_value },
        });
    }

    // ③ 切块 + 索引 + 调用方提供的真实证据锚点
    let doc_id = st.kb.insert_document(title, &clean, &hash);
    // 去噪可能删除段落并改变拼接正文：只有仍能按原文包含关系对上的块才落锚点。
    let anchored_chunks = apply_block_anchors(&mut st.kb, &doc_id, blocks);
    st.kb.stats_mut().last_ingest_at = Some(chrono::Utc::now().to_rfc3339());
    // ④ 同步索引进全局知识图谱（kb.graph.view 的可视化数据源）
    if let Ok(mut graph) = crate::kb::graph::global_graph().lock() {
        graph.index_document(&doc_id, &clean);
    }
    // ⑤ 审计 + 立即持久化
    let (audit_value, _) = audit_view(&st.kb);
    persist(&mut st);
    json!({
        "ok": true,
        "ingested": true,
        "deduped": false,
        "duplicate": false,
        "doc_id": doc_id,
        "hash": hash,
        "anchored_chunks": anchored_chunks,
        "denoisedDropped": dropped,
        "documents": st.kb.document_count(),
        "chunks": st.kb.chunk_count(),
        "persisted": st.persisted,
        "quality": { "rejectedByDenoiser": false, "duplicate": false, "audit": audit_value },
    })
}

/// `kb.list`：列出所有已索引文档（含内容哈希与分块数）
pub fn list() -> Value {
    ensure_seeded();
    let st = lock_state();
    let docs: Vec<Value> = st
        .kb
        .documents()
        .iter()
        .map(|d| {
            json!({
                "doc_id": d.doc_id,
                "title": d.title,
                "chunks": d.chunks.len(),
                "hash": d.hash,
            })
        })
        .collect();
    json!({ "documents": docs, "total": docs.len() })
}

/// `kb.delete`：删除指定文档并立即写回索引
pub fn delete(params: &Value) -> Value {
    if let Some(denied) = rbac_denied("kb.delete") {
        return denied;
    }
    let doc_id = params.get("doc_id").and_then(Value::as_str).unwrap_or("");
    if doc_id.is_empty() {
        return json!({ "ok": false, "code": "KB_INVALID_PARAMS", "error": "doc_id 不可为空" });
    }
    let mut st = lock_state();
    let removed = st.kb.delete_document(doc_id);
    if removed {
        if let Ok(mut graph) = crate::kb::graph::global_graph().lock() {
            graph.remove_document(doc_id);
        }
        persist(&mut st);
    }
    json!({
        "ok": removed,
        "doc_id": doc_id,
        "documents": st.kb.document_count(),
        "chunks": st.kb.chunk_count(),
        "persisted": st.persisted,
    })
}

/// 允许 `kb.ingest_file` 读取的根：显式 workspace 根 / 会话工作区根 + 应用数据目录。
///
/// 显式根支持 `root` / `workspace` / `workspacePath`（前端不同入口的既有键名）；
/// 未显式传根时优先用 `sessionKey` 对应的真实会话工作区根，最后回退进程 cwd。
fn ingest_roots(params: &Value) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    for key in ["root", "workspace", "workspacePath", "workspace_path"] {
        if let Some(raw) = params.get(key).and_then(Value::as_str) {
            let raw = raw.trim();
            if !raw.is_empty() {
                roots.push(PathBuf::from(raw));
            }
        }
    }
    // 会话工作区根（多根按主根优先）：前端未显式传 root 时用真实会话归属，
    // 而不是让调用方随便指定一个目录当白名单。
    if roots.is_empty() {
        if let Some(session) = params
            .get("sessionKey")
            .or_else(|| params.get("session_key"))
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
        {
            roots.extend(crate::gateway::chat::session_project_roots(session));
        }
    }
    if roots.is_empty() {
        if let Ok(cwd) = std::env::current_dir() {
            roots.push(cwd);
        }
    }
    let data = Config::data_dir();
    if !roots.iter().any(|r| r == &data) {
        roots.push(data);
    }
    roots
}

/// 解析并校验 `kb.ingest_file` 的目标路径（越界 → `PATH_OUTSIDE_ROOTS`，不做任何读取）。
pub(crate) fn resolve_ingest_path(params: &Value) -> Result<PathBuf, Value> {
    let path = params.get("path").and_then(Value::as_str).unwrap_or("");
    if path.trim().is_empty() {
        return Err(json!({
            "ok": false,
            "code": "KB_INVALID_PARAMS",
            "error": "path 不可为空",
        }));
    }
    let roots = ingest_roots(params);
    match safe_resolve_any(&roots, path) {
        Ok(p) => Ok(p),
        Err(e) => Err(json!({
            "ok": false,
            "code": "PATH_OUTSIDE_ROOTS",
            "error": format!(
                "只允许读取会话工作区根或应用数据目录内的文件：{e}"
            ),
            "roots": roots.iter().map(|r| r.display().to_string()).collect::<Vec<_>>(),
        })),
    }
}

/// `kb.wiki.generate`：生成/刷新 workspace 的 Repo Wiki 页（确定性、离线、幂等）。
///
/// 入参 `workspace?`（缺省回落网关进程工作目录，与 `codeintel.*` 同口径）。
/// 页面写入 PageStore（`pages.list` / `pages.search` 与 KnowledgePagesView 即消费面）；
/// 实现与诚实边界见 [`crate::kb::wiki`]。空索引时如实报错并提示先跑 `codeintel.index`。
pub fn wiki_generate(params: &Value) -> Value {
    if let Some(denied) = rbac_denied("kb.wiki.generate") {
        return denied;
    }
    let workspace = params
        .get("workspace")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let at_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    match crate::memory::PageStore::open_default() {
        Ok(mut store) => match crate::kb::wiki::generate(&workspace, &mut store, at_ms) {
            Ok(report) => json!({ "ok": true, "report": report }),
            Err(e) => json!({ "ok": false, "error": e.to_string() }),
        },
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
}

/// `kb.ingest_file`：从磁盘读取文件并灌入知识库。
///
/// 安全边界：路径必须落在 workspace 根或 `Config::data_dir()` 内，文件 ≤ 5 MiB。
pub fn ingest_file(params: &Value) -> Value {
    if let Some(denied) = rbac_denied("kb.ingest_file") {
        return denied;
    }
    ensure_seeded();
    let p = match resolve_ingest_path(params) {
        Ok(p) => p,
        Err(v) => return v,
    };
    if !p.is_file() {
        return json!({
            "ok": false,
            "code": "KB_INVALID_PARAMS",
            "error": format!("文件不存在或不是普通文件: {}", p.display()),
        });
    }
    let metadata = match std::fs::metadata(&p) {
        Ok(m) => m,
        Err(e) => {
            return json!({ "ok": false, "code": "KB_INVALID_PARAMS", "error": format!("读取文件元数据失败: {e}") });
        }
    };
    if metadata.len() > MAX_FILE_BYTES {
        return json!({
            "ok": false,
            "code": "KB_FILE_TOO_LARGE",
            "error": format!(
                "文件 {} 字节超过上限 {MAX_FILE_BYTES} 字节: {}",
                metadata.len(),
                p.display()
            ),
            "size": metadata.len(),
            "limit": MAX_FILE_BYTES,
        });
    }
    let title = params
        .get("title")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            p.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("untitled")
                .to_string()
        });
    let text = match std::fs::read_to_string(&p) {
        Ok(t) => t,
        Err(_) => {
            // read_to_string 对非 UTF-8 文本和二进制 PDF/DOCX 都会失败。
            // 不把 lossy 乱码送入索引，也不伪造页码；解析器接入前明确拒绝。
            return json!({
                "ok": false,
                "code": "KB_TEXT_DECODE_REQUIRED",
                "error": "当前直接导入仅支持 UTF-8 文本；PDF/Word/GBK 等需先解析为带 blocks 的文本。原文件未被修改。",
                "path": p.display().to_string(),
            });
        }
    };
    let key = p.display().to_string();
    let previous_doc_id = {
        let st = lock_state();
        st.kb
            .sources()
            .iter()
            .find(|source| source.path == key)
            .map(|source| source.doc_id.clone())
    };
    let blocks = plain_text_blocks(&text);
    let mut result = ingest_gated(&title, &text, &blocks);
    // 登记文件来源记录：启动自检（`startup_source_audit`）要靠它与磁盘 mtime/字节数对账。
    // 没有这一步，索引里的文档永远「没有来源」，自检恒为「不可校验」。
    // 仅当确实有文档落库（新入库或命中去重）时登记；被拒/判噪时没有 doc_id，不登记。
    if let Some(doc_id) = result
        .get("doc_id")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
    {
        let mut st = lock_state();
        if let Some(old_doc_id) = previous_doc_id
            .as_deref()
            .filter(|old_doc_id| *old_doc_id != doc_id.as_str())
        {
            if st.kb.delete_document(old_doc_id) {
                if let Ok(mut graph) = crate::kb::graph::global_graph().lock() {
                    graph.remove_document(old_doc_id);
                }
                if let Some(obj) = result.as_object_mut() {
                    obj.insert("replaced_doc_id".to_string(), json!(old_doc_id));
                }
            }
        }
        st.kb
            .record_source(&key, &doc_id, mtime_ms(&metadata), metadata.len());
        persist(&mut st);
    }
    if let Some(obj) = result.as_object_mut() {
        obj.insert("title".to_string(), json!(title));
        obj.insert("path".to_string(), json!(p.display().to_string()));
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 自动召回的三条边界：空库返回空、弱相关被相对分位挡掉、强相关命中。
    ///
    /// 用纯函数内核 + 本地 `KnowledgeBase`，**不碰进程级单例**：kb 的其余用例会
    /// 读同一个单例（`status()`），并行跑时互相改库会造出随机失败。
    #[test]
    fn auto_recall_hits_relevant_chunks_and_drops_weak_ones() {
        let mut kb = KnowledgeBase::new();
        kb.insert_document(
            "部署说明",
            "部署之前必须先运行 verify.sh 全量门禁，门禁不过不许打包。",
            "deploy-doc",
        );
        kb.insert_document("烘焙", "番茄披萨的烘焙温度是 220 度。", "pizza-doc");
        kb.insert_document("无关", "今天风向东南，风力三级。", "weather-doc");

        let hits = auto_recall_in(&kb, "verify.sh 门禁怎么跑", 3);
        assert_eq!(hits.len(), 1, "弱相关与无关块必须被分位挡掉: {hits:?}");
        assert_eq!(hits[0].title, "部署说明");
        assert!(hits[0].chunk.contains("verify.sh"));

        // 空库 / 空查询 / top_k=0 都是正常路径，不是错误
        let empty = KnowledgeBase::new();
        assert!(auto_recall_in(&empty, "verify.sh", 3).is_empty());
        assert!(auto_recall_in(&kb, "   ", 3).is_empty());
        assert!(auto_recall_in(&kb, "verify.sh", 0).is_empty());
    }

    #[test]
    fn auto_recall_maps_real_citation_and_drops_weak_bm25_scores() {
        let mut kb = KnowledgeBase::new();
        let doc_id = kb.insert_document(
            "证据部署",
            "自动召回必须保留 kb:// 引用与第二段落锚点。",
            "auto-recall-evidence",
        );
        kb.record_source("D:/fixtures/auto-recall.md", &doc_id, 1, 42);
        kb.set_chunk_anchor(
            &doc_id,
            0,
            EvidenceAnchor {
                paragraph: Some(2),
                ..Default::default()
            },
        );
        kb.insert_document(
            "弱相关",
            "今天的番茄披萨烘焙温度是 220 度。",
            "auto-recall-weak",
        );

        let hits = auto_recall_in(&kb, "自动召回 kb 引用", 3);
        assert_eq!(
            hits.len(),
            1,
            "只有真实 BM25 命中且达到相对分位的块可返回: {hits:?}"
        );
        let hit = &hits[0];
        assert_eq!(hit.doc_id, doc_id);
        assert_eq!(hit.chunk_index, 0);
        assert_eq!(hit.citation, format!("kb://{doc_id}/chunk/0"));
        assert_eq!(hit.title, "证据部署");
        assert!(hit.chunk.contains("第二段落锚点"));
        assert_eq!(
            hit.source_path.as_deref(),
            Some("D:/fixtures/auto-recall.md")
        );
        assert_eq!(hit.evidence.paragraph, Some(2));
        assert!(hit.score > 0.0, "返回分必须是 BM25 原分，不是 RRF 分");
        let evidence = kb.evidence(&hit.citation).expect("citation 必须能独立回读");
        assert_eq!(evidence.text, hit.chunk);
        assert_eq!(evidence.source_path, hit.source_path);
        assert_eq!(evidence.anchor, hit.evidence);

        // 无有效 citation 的候选不能靠伪造 doc_id/chunk_index 进入调用方。
        let mut missing = crate::kb::hybrid::HybridResult {
            doc_id: doc_id.clone(),
            title: String::new(),
            chunk: "自动召回必须保留 kb:// 引用与第二段落锚点。".into(),
            bm25_rank: 1,
            vector_rank: 0,
            fused_score: 1.0,
            bm25_score: 1.0,
            vector_score: 0.0,
            contributions: vec![("bm25".into(), 1)],
            citation: String::new(),
            source_path: None,
            evidence: None,
        };
        assert!(retrieval_from_hybrid(&kb, missing.clone()).is_none());
        missing.citation = format!("kb://{doc_id}/chunk/999");
        assert!(retrieval_from_hybrid(&kb, missing).is_none());
    }

    #[test]
    fn auto_recall_relative_floor_uses_raw_bm25_not_rrf_rank_score() {
        let mut kb = KnowledgeBase::new();
        kb.insert_document(
            "强相关",
            "qzstrength qzstrength qzstrength qzstrength 部署门禁 verify.sh",
            "strong-bm25",
        );
        kb.insert_document("弱相关", "顺便提到 qzstrength 的一句闲聊。", "weak-bm25");
        let bm25 = kb.retrieve("qzstrength", 8);
        assert!(bm25.len() >= 2, "夹具需要两条非零 BM25 命中: {bm25:?}");
        assert!(
            bm25[0].score > bm25[1].score * 2.0,
            "夹具必须让第二条低于头名一半: {:?}",
            bm25.iter().map(|h| h.score).collect::<Vec<_>>()
        );

        let hits = auto_recall_in(&kb, "qzstrength", 3);
        assert_eq!(hits.len(), 1, "弱 BM25 命中应被相对分位剔除: {hits:?}");
        assert_eq!(hits[0].title, "强相关");

        let retriever = crate::kb::hybrid::HybridRetriever::bm25(&kb);
        let hybrid = retriever.retrieve("qzstrength", 3);
        assert_eq!(hybrid.len(), 2);
        assert!(
            hybrid[1].fused_score >= hybrid[0].fused_score * 0.5,
            "若误用 RRF 分做相对阈值，弱命中会被保留，从而证明该对照有区分度"
        );
    }

    #[test]
    fn auto_recall_cache_is_bounded_and_invalidated_by_persist() {
        let dir = std::env::temp_dir().join(format!("mgt-kb-auto-cache-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("create test kb dir");
        let path = dir.join("store.json");
        let mut kb = KnowledgeBase::new();
        kb.insert_document("cache", "缓存命中令牌 qzcacheone。", "cache-hash-1");
        kb.insert_document(
            "other",
            "保留一篇无关文档，避免空库前置分支遮蔽缓存读取。",
            "cache-other",
        );
        let mut st = KbState {
            kb,
            path: path.clone(),
            persisted: true,
            last_error: None,
            auto_recall_cache: Mutex::new(HashMap::new()),
        };
        assert_eq!(auto_recall_from_state(&st, "qzcacheone", 3).len(), 1);
        assert_eq!(
            st.auto_recall_cache
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .len(),
            1
        );
        st.kb.delete_document("doc_0");
        let cached = auto_recall_from_state(&st, "qzcacheone", 3);
        assert_eq!(
            cached.len(),
            1,
            "第二次应直接返回缓存，而不是重新读已删除的 KB"
        );
        assert_eq!(
            st.auto_recall_cache
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .len(),
            1
        );

        st.kb
            .insert_document("cache-new", "新令牌 qzcachetwo。", "cache-hash-2");
        persist(&mut st);
        assert!(st
            .auto_recall_cache
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_empty());
        assert_eq!(auto_recall_from_state(&st, "qzcachetwo", 3).len(), 1);

        for i in 0..(AUTO_RECALL_CACHE_CAPACITY + 4) {
            let query = format!("qzmissing{i}");
            let _ = auto_recall_from_state(&st, &query, 3);
        }
        assert!(
            st.auto_recall_cache
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .len()
                <= AUTO_RECALL_CACHE_CAPACITY,
            "缓存必须有界"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn auto_recall_query_budget_preserves_utf8_prefix() {
        let query = format!("{}召回", "知".repeat(AUTO_RECALL_MAX_QUERY_CHARS + 50));
        let truncated = normalize_auto_recall_query(&query);
        assert_eq!(truncated.chars().count(), AUTO_RECALL_MAX_QUERY_CHARS);
        assert!(!truncated.is_empty());
    }

    fn unique(tag: &str) -> String {
        format!("{tag}-{}", uuid::Uuid::new_v4())
    }

    #[test]
    fn test_kb_ingest_and_search_roundtrip() {
        // ingest 命中唯一特征词 → search 应返回对应文档
        let title = unique("fps-guide");
        let token = format!("ox{}", uuid::Uuid::new_v4().simple());
        let ingest = ingest(&json!({
            "title": title,
            "text": format!("体素竞速游戏使用三缓冲渲染与固定时间步长来保证帧率稳定。{token}"),
        }));
        assert_eq!(ingest["ok"], true, "{ingest}");
        assert_eq!(ingest["ingested"], true, "{ingest}");
        let res = search(&json!({ "query": token, "topK": 3 }));
        let items = res["items"].as_array().cloned().unwrap_or_default();
        assert!(!items.is_empty(), "应检索到灌入的文档: {res}");
        assert!(items.iter().any(|i| i["title"] == title.as_str()));
    }

    #[test]
    fn evidence_rpc_roundtrips_anchor_and_rejects_unknown_citation() {
        let token = format!("ev{}", uuid::Uuid::new_v4().simple());
        let ingest = ingest(&json!({
            "title": unique("evidence-pdf"),
            "text": format!("封面无关键内容。\n\n唯一证据标记 {token} 位于第二页。"),
            "blocks": [
                {"text": "封面无关键内容。", "page": 1, "block": "cover"},
                {"text": format!("唯一证据标记 {token} 位于第二页。"), "page": 2, "block": "p-0002", "paragraph": 2}
            ]
        }));
        assert_eq!(ingest["ingested"], true, "{ingest}");
        let found = search(&json!({ "query": token, "topK": 5 }));
        let item = found["items"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|item| item["title"] == ingest["title"])
            .or_else(|| found["items"].as_array().and_then(|items| items.first()))
            .expect("evidence hit");
        let citation = item["citation"].as_str().expect("citation");
        assert_eq!(item["evidence"]["page"], 2, "{item}");

        let evidence = get_evidence(&json!({ "citation": citation }));
        assert_eq!(evidence["ok"], true, "{evidence}");
        assert_eq!(evidence["evidence"]["text"], item["chunk"]);
        assert_eq!(evidence["evidence"]["anchor"]["page"], 2);
        assert_eq!(
            evidence["evidence"]["locator"],
            "page=2&block=p-0002&paragraph=2"
        );
        assert_eq!(
            evidence["evidence"]["content_sha256"]
                .as_str()
                .unwrap()
                .len(),
            64
        );

        let missing = get_evidence(&json!({ "citation": "kb://doc_missing/chunk/0" }));
        assert_eq!(missing["ok"], false);
        assert_eq!(missing["code"], "KB_EVIDENCE_NOT_FOUND");
        let invalid = get_evidence(&json!({ "citation": "file:///etc/passwd" }));
        assert_eq!(invalid["code"], "KB_CITATION_INVALID");

        let content_hash = evidence["evidence"]["content_sha256"].as_str().unwrap();
        let with_hash = get_evidence(&json!({
            "citation": format!("{citation}#sha256={content_hash}")
        }));
        assert_eq!(with_hash["ok"], true, "{with_hash}");
        assert_eq!(with_hash["evidence"]["document_sha256"], ingest["hash"]);
        let tampered = get_evidence(&json!({
            "citation": format!("{citation}#sha256={}", "0".repeat(64))
        }));
        assert_eq!(tampered["code"], "KB_EVIDENCE_HASH_MISMATCH");
    }

    #[test]
    fn compile_publish_rechecks_source_after_slow_model_request() {
        let mut kb = KnowledgeBase::new();
        let original_text = "第一段证据正文。\n\n第二段用于验证删除与替换。";
        let doc_id = kb.insert_document(
            "编译竞争",
            original_text,
            &document_hash("编译竞争", original_text),
        );
        let expected = kb.document_hash(&doc_id).expect("source hash");
        let card = compiler::deterministic_card(&kb, &doc_id, 1).expect("card");
        let (_, created) =
            publish_card_if_source_current(&mut kb, &doc_id, &expected, card.clone(), 2)
                .expect("unchanged source publishes");
        assert!(created);
        assert_eq!(kb.cards().len(), 1);

        let mut changed = KnowledgeBase::new();
        let changed_text = "编译期间正文被替换成另一段内容。";
        changed.insert_document(
            "编译竞争",
            changed_text,
            &document_hash("编译竞争", changed_text),
        );
        let changed_id = changed.documents()[0].doc_id.clone();
        let response =
            publish_card_if_source_current(&mut changed, &changed_id, &expected, card.clone(), 2)
                .expect_err("different document hash must reject");
        assert_eq!(response["code"], "KB_CARD_SOURCE_CHANGED");
        assert!(changed.cards().is_empty(), "拒绝时不得发布卡片");

        assert!(changed.delete_document(&changed_id));
        let response =
            publish_card_if_source_current(&mut changed, &changed_id, &expected, card, 2)
                .expect_err("deleted source must reject");
        assert_eq!(response["code"], "KB_CARD_SOURCE_MISSING");
        assert!(changed.cards().is_empty());
    }

    #[tokio::test]
    async fn card_compile_requires_cloud_consent_and_is_idempotent() {
        let title = unique("card-consent");
        let token = format!("card{}", uuid::Uuid::new_v4().simple());
        let ingested = ingest(&json!({
            "title": title,
            "text": format!("第一段足够长的背景说明。\n\n知识卡必须绑定真实证据 {token}。")
        }));
        let doc_id = ingested["doc_id"].as_str().expect("doc id");

        let denied = cards_compile(&json!({ "doc_id": doc_id, "mode": "cloud_model" })).await;
        assert_eq!(denied["code"], "KB_CLOUD_CONSENT_REQUIRED");

        let first = cards_compile(&json!({ "doc_id": doc_id, "mode": "deterministic" })).await;
        assert_eq!(first["ok"], true, "{first}");
        assert_eq!(first["created"], true, "{first}");
        let card_id = first["card"]["id"].as_str().unwrap_or("");
        assert!(!card_id.is_empty());
        assert_eq!(first["card"]["verification"], "structural_only");

        let second = cards_compile(&json!({ "doc_id": doc_id, "mode": "deterministic" })).await;
        assert_eq!(second["ok"], true, "{second}");
        assert_eq!(second["created"], false, "同证据重复编译不得新增卡");
        assert_eq!(second["card"]["id"], card_id);

        let listed = cards_list(&json!({ "doc_id": doc_id, "activeOnly": true }));
        let cards = listed["cards"].as_array().expect("cards");
        assert!(cards.iter().any(|card| card["id"] == card_id));
        let lint = cards_lint(&json!({}));
        assert!(lint["scanned"].as_u64().unwrap_or(0) >= 1);
    }

    #[test]
    fn plain_text_ingest_assigns_real_paragraph_anchor_without_page_guess() {
        let token = format!("para{}", uuid::Uuid::new_v4().simple());
        let result = ingest(&json!({
            "title": unique("paragraph-anchor"),
            "text": format!("第一段是背景说明，长度足以保留。\n\n第二段包含唯一标记 {token}，用于验证真实段落定位。")
        }));
        assert_eq!(result["ingested"], true, "{result}");
        let found = search(&json!({ "query": token, "topK": 5 }));
        let item = found["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["doc_id"] == result["doc_id"])
            .expect("hit");
        assert_eq!(item["evidence"]["kind"], "paragraph");
        assert_eq!(item["evidence"]["paragraph"], 2, "{item}");
        assert!(item["evidence"]["page"].is_null(), "文本导入不得猜测页码");
    }

    #[test]
    fn blocks_reject_out_of_range_numeric_anchors_instead_of_erasing_them() {
        let error = parse_blocks(Some(&json!([{
            "text": "第二页", "page": 4_294_967_296u64
        }])))
        .expect_err("page > u32 must fail");
        assert_eq!(error["code"], "KB_INVALID_PARAMS");
        let ok = parse_blocks(Some(&json!([{
            "text": "音视频", "t_start_ms": 1200, "t_end_ms": 2500
        }])))
        .expect("valid timestamp");
        assert_eq!(ok[0].anchor.kind, EvidenceKind::Timestamp);
        assert_eq!(ok[0].anchor.t_start_ms, Some(1200));
    }

    #[test]
    fn test_kb_status_reports_documents() {
        let before = status()["documents"].as_u64().unwrap_or(0);
        let _ = ingest(&json!({
            "title": unique("status-probe"),
            "text": format!("唯一性探针文本 {} 用于验证状态统计。", uuid::Uuid::new_v4()),
        }));
        let after = status()["documents"].as_u64().unwrap_or(0);
        assert!(after >= before, "ingest 后文档数不应减少");
    }

    #[test]
    fn test_kb_search_hybrid_uses_vector_engine() {
        let _ = ingest(&json!({
            "title": unique("hybrid-probe"),
            "text": format!("混合检索探针：特征哈希向量与 BM25 融合排序验证。{}", uuid::Uuid::new_v4()),
        }));
        let res = search_hybrid(&json!({ "query": "混合检索", "topK": 3 }));
        let engine = res["engine"].as_str().unwrap_or("");
        assert!(
            engine == "bm25" || engine.starts_with("bm25+vector"),
            "引擎字段应如实回报（语料 > 2000 块允许诚实降级 bm25）: {res}"
        );
        let items = res["items"].as_array().cloned().unwrap_or_default();
        assert!(!items.is_empty(), "融合检索应有结果: {res}");
        assert!(items[0]["fused_score"].is_number());
    }

    /// 关卡 2：同标题 + 同正文重复入库 → `duplicate:true` 且不新增。
    #[test]
    fn duplicate_ingest_is_rejected_without_growing_the_index() {
        let title = unique("dup-probe");
        let text = format!(
            "重复入库探针正文：同一份内容只应被索引一次，避免 BM25 语料被稀释。{}",
            uuid::Uuid::new_v4()
        );
        let first = ingest(&json!({ "title": title, "text": text }));
        assert_eq!(first["ingested"], true, "{first}");
        let doc_id = first["doc_id"].as_str().unwrap_or_default().to_string();
        let second = ingest(&json!({ "title": title, "text": text }));
        assert_eq!(second["ok"], true, "{second}");
        assert_eq!(second["duplicate"], true, "{second}");
        assert_eq!(second["doc_id"], doc_id, "必须回指已存在的 doc_id");
        assert_eq!(
            second["hash"], first["hash"],
            "去重响应也必须提供同一文档哈希"
        );
        // 进程级单例库会被其它用例并发写入，故按「同标题文档只有一篇」判定，不比较全局快照。
        let listed = list();
        let same_title = listed["documents"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .filter(|d| d["title"] == title.as_str())
            .count();
        assert_eq!(same_title, 1, "重复入库不得新增文档: {listed}");
        assert_eq!(second["quality"]["duplicate"], true);
    }

    /// 关卡 1：去噪拒绝（过短文本）→ `rejectedByDenoiser:true`，不新增。
    #[test]
    fn denoiser_rejects_noise_before_indexing() {
        let title = unique("noise");
        let res = ingest(&json!({ "title": title, "text": "hi" }));
        assert_eq!(res["ok"], true, "{res}");
        assert_eq!(res["ingested"], false, "{res}");
        assert_eq!(res["rejectedByDenoiser"], true, "{res}");
        assert_eq!(res["quality"]["rejectedByDenoiser"], true);
        // 单例库是进程级共享的（其它用例并发写入），因此按「该标题是否真的进了索引」判定，
        // 而不是比较全局文档数的前后快照。
        let listed = list();
        let hit = listed["documents"]
            .as_array()
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .any(|d| d["title"] == title.as_str());
        assert!(!hit, "被去噪拒绝的文档不得进入索引: {listed}");
        assert!(status()["denoisedRejected"].as_u64().unwrap_or(0) >= 1);
    }

    /// 配额：5000 篇 / 2 MiB 边界由纯函数判定，超限必须报明确错误码。
    #[test]
    fn quota_rejects_when_document_count_or_size_exceeds_limit() {
        assert!(quota_violation(0, 1).is_none());
        assert!(quota_violation(MAX_DOCUMENTS - 1, MAX_DOC_BYTES).is_none());
        let (code, msg) = quota_violation(MAX_DOCUMENTS, 1).expect("达到 5000 篇必须超限");
        assert_eq!(code, "KB_QUOTA_EXCEEDED");
        assert!(msg.contains("5000"), "{msg}");
        let (code, msg) = quota_violation(0, MAX_DOC_BYTES + 1).expect("超过 2 MiB 必须超限");
        assert_eq!(code, "KB_DOC_TOO_LARGE");
        assert!(msg.contains("2097152"), "{msg}");
    }

    /// 配额真实拒绝路径：超 2 MiB 的正文由 `kb.ingest` 返回错误码，不静默截断。
    #[test]
    fn ingest_over_size_returns_doc_too_large_code() {
        let big = "a".repeat(MAX_DOC_BYTES + 1);
        let res = ingest(&json!({ "title": unique("too-big"), "text": big }));
        assert_eq!(res["ok"], false, "{}", res["error"]);
        assert_eq!(res["code"], "KB_DOC_TOO_LARGE");
    }

    /// 段落级去噪：混合文档只丢噪声段，合格正文仍入库；naive 计数如实累加。
    #[test]
    fn paragraph_denoise_drops_only_noisy_paragraphs() {
        let title = unique("para-denoise");
        let token = format!("pd{}", uuid::Uuid::new_v4().simple());
        let good = format!("本段是有效技术说明，描述三缓冲渲染与固定时间步长的实现细节。{token}");
        let noise = "hi";
        let res = ingest(&json!({
            "title": title,
            "text": format!("{noise}\n\n{good}"),
        }));
        assert_eq!(res["ok"], true, "{res}");
        assert_eq!(res["ingested"], true, "合格段落必须入库: {res}");
        assert!(
            res["denoisedDropped"].as_u64().unwrap_or(0) >= 1,
            "噪声段应被计数并丢弃: {res}"
        );
        let hits = search(&json!({ "query": token, "topK": 3 }));
        assert!(!hits["items"].as_array().unwrap().is_empty(), "{hits}");
    }

    /// 路径越界：只允许 workspace 根 / data_dir 内的文件。
    #[test]
    fn ingest_file_rejects_paths_outside_roots() {
        let base = std::env::temp_dir().join(format!("mgt_kb_deny_{}", uuid::Uuid::new_v4()));
        let root = base.join("ws");
        let outside = base.join("outside");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.txt"), "top secret content").unwrap();

        let denied = resolve_ingest_path(&json!({
            "path": outside.join("secret.txt").display().to_string(),
            "root": root.display().to_string(),
        }))
        .expect_err("根外文件必须拒绝");
        assert_eq!(denied["code"], "PATH_OUTSIDE_ROOTS", "{denied}");

        // 根内文件放行
        let inside = root.join("ok.txt");
        std::fs::write(&inside, "workspace 内部可读内容").unwrap();
        let ok = resolve_ingest_path(&json!({
            "path": inside.display().to_string(),
            "root": root.display().to_string(),
        }))
        .expect("根内文件应放行");
        assert_eq!(ok, inside);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// 文件过大：`kb.ingest_file` 返回 KB_FILE_TOO_LARGE，而不是把 2 MiB 文本塞进索引。
    #[test]
    fn ingest_file_rejects_oversized_file() {
        let root = std::env::temp_dir().join(format!("mgt_kb_big_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let file = root.join("big.md");
        std::fs::write(&file, vec![b'a'; MAX_FILE_BYTES as usize + 1]).unwrap();
        let res = ingest_file(&json!({
            "path": file.display().to_string(),
            "root": root.display().to_string(),
        }));
        assert_eq!(res["ok"], false, "{res}");
        assert_eq!(res["code"], "KB_FILE_TOO_LARGE", "{res}");
        let _ = std::fs::remove_dir_all(&root);
    }

    /// 状态契约：持久化标记 / 路径 / 质量计数 / 审计字段齐全。
    #[test]
    fn status_exposes_persistence_and_quality_fields() {
        let v = status();
        for key in [
            "documents",
            "chunks",
            "engine",
            "persisted",
            "storePath",
            "duplicatesRejected",
            "denoisedDropped",
            "rejected",
            "lastIngestAt",
            "sizeBytes",
            "audit",
        ] {
            assert!(v.get(key).is_some(), "status 缺少字段 {key}: {v}");
        }
        assert_eq!(v["engine"], "bm25");
        assert!(v["persisted"].is_boolean());
        assert!(v["sizeBytes"].is_number());
        assert!(v["audit"]["ok"].is_boolean());
        assert!(v["audit"]["issues"].is_array());
        assert!(
            v["storePath"]
                .as_str()
                .is_some_and(|p| p.ends_with("store.json")),
            "storePath 必须指向持久化文件: {v}"
        );
    }

    /// 启动自检的**真实副作用**：无漂移不留标记；mtime 漂移必须落下重建标记
    /// （标记内容与报告自洽）；恢复一致后陈旧标记被清掉。
    #[test]
    fn startup_audit_writes_and_clears_the_rebuild_marker() {
        use std::time::{Duration, SystemTime};

        let dir =
            std::env::temp_dir().join(format!("mgt-kb-startup-audit-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("src.md");
        std::fs::write(&path, "启动自检的对账源文件：索引记录 mtime 与字节数。").unwrap();

        let mut kb = KnowledgeBase::new();
        let rep = kb.apply_changes(std::slice::from_ref(&path));
        assert_eq!(rep.rebuilt.len(), 1, "{rep:?}");

        let marker = dir.join(REBUILD_MARKER_FILE);
        let clean = audit_sources_and_mark(&kb, &marker);
        assert!(clean.verified && clean.ok, "{clean:?}");
        assert!(!marker.exists(), "无漂移不得留下重建标记");

        // 只改 mtime（正文与字节数不变）→ 必须写标记
        let file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
        let later = SystemTime::now() + Duration::from_secs(5);
        file.set_times(std::fs::FileTimes::new().set_modified(later))
            .expect("设置 mtime");
        drop(file);

        let dirty = audit_sources_and_mark(&kb, &marker);
        assert!(dirty.needs_rebuild(), "{dirty:?}");
        assert!(marker.is_file(), "漂移必须落标记文件: {}", marker.display());
        let payload: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&marker).unwrap()).unwrap();
        assert_eq!(payload["needsRebuild"].as_u64(), Some(1), "{payload}");
        assert_eq!(payload["drifts"][0]["path"], path.display().to_string());
        assert_eq!(payload["drifts"][0]["verdict"], "needs_rebuild");

        // 重新对账一致后，陈旧标记必须被清掉
        let again_apply = kb.apply_changes(std::slice::from_ref(&path));
        assert_eq!(again_apply.rebuilt.len(), 1, "{again_apply:?}");
        let again = audit_sources_and_mark(&kb, &marker);
        assert!(again.ok, "{again:?}");
        assert!(!marker.exists(), "恢复一致后陈旧标记不得残留");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `kb.ingest_file` 必须登记来源记录，否则启动自检对生产流量恒为「不可校验」。
    #[test]
    fn ingest_file_registers_a_source_record_for_startup_audit() {
        let dir =
            std::env::temp_dir().join(format!("mgt-kb-ingest-source-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("note.md");
        let body = format!(
            "文件入库必须留下来源记录：记录入库时的 mtime 与字节数，重启后才能判断是否需要重建。{}",
            uuid::Uuid::new_v4()
        );
        std::fs::write(&file, &body).unwrap();

        let res = ingest_file(&json!({
            "path": file.display().to_string(),
            "root": dir.display().to_string(),
        }));
        assert_eq!(res["ingested"], true, "{res}");
        let doc_id = res["doc_id"].as_str().expect("入库应有 doc_id").to_string();
        let key = file.display().to_string();
        let sources = sources_snapshot();
        let hit = sources
            .iter()
            .find(|s| s.path == key)
            .unwrap_or_else(|| panic!("ingest_file 必须登记来源记录: {sources:?}"));
        assert_eq!(hit.doc_id, doc_id);
        assert_eq!(hit.size, std::fs::metadata(&file).unwrap().len());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reingesting_a_changed_file_removes_stale_document_and_graph_entries() {
        let dir = std::env::temp_dir().join(format!("mgt-kb-reingest-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("changing.md");
        let old_token = format!("Old{}", uuid::Uuid::new_v4().simple());
        let new_token = format!("New{}", uuid::Uuid::new_v4().simple());
        std::fs::write(
            &file,
            format!("Deployment runbook retains this obsolete marker {old_token}."),
        )
        .unwrap();
        let first = ingest_file(&json!({
            "path": file.display().to_string(),
            "root": dir.display().to_string(),
        }));
        assert_eq!(first["ingested"], true, "{first}");
        let old_doc = first["doc_id"].as_str().unwrap().to_string();

        std::fs::write(
            &file,
            format!("Deployment runbook now contains replacement guidance {new_token} with more detail."),
        )
        .unwrap();
        let second = ingest_file(&json!({
            "path": file.display().to_string(),
            "root": dir.display().to_string(),
        }));
        assert_eq!(second["ingested"], true, "{second}");
        let new_doc = second["doc_id"].as_str().unwrap().to_string();
        assert_ne!(old_doc, new_doc);

        let old_hits = search(&json!({ "query": old_token, "topK": 5 }));
        assert!(
            old_hits["items"].as_array().unwrap().is_empty(),
            "旧正文必须失效: {old_hits}"
        );
        let new_hits = search(&json!({ "query": new_token, "topK": 5 }));
        assert!(
            !new_hits["items"].as_array().unwrap().is_empty(),
            "新正文必须可检索: {new_hits}"
        );
        let listed = list();
        assert!(!listed["documents"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["doc_id"] == old_doc));
        let mut graph = crate::kb::graph::global_graph()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        assert!(
            !graph.remove_document(&old_doc),
            "旧文档图谱应在重摄取时已经摘除"
        );
        drop(graph);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn deleting_a_document_also_purges_its_graph_entries() {
        let title = unique("delete-graph");
        let ingested = ingest(&json!({
            "title": title,
            "text": "Rust and Kubernetes describe distributed systems for graph deletion coverage.",
        }));
        assert_eq!(ingested["ingested"], true, "{ingested}");
        let doc_id = ingested["doc_id"].as_str().unwrap().to_string();
        let deleted = delete(&json!({ "doc_id": doc_id }));
        assert_eq!(deleted["ok"], true, "{deleted}");
        let mut graph = crate::kb::graph::global_graph()
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        assert!(
            !graph.remove_document(&doc_id),
            "网关删除必须已经摘除该文档的图谱条目"
        );
    }

    /// #27d：`kb.rebuild` 参数映射与 `kb.rebuild.status` 只读快照。
    #[test]
    fn rebuild_rpc_maps_scope_and_reports_status_honestly() {
        // 非法 scope 必须如实报错，不猜默认值。
        let bad = rebuild(&json!({ "scope": "everything" }));
        assert_eq!(bad["ok"], false, "{bad}");
        assert_eq!(bad["code"], "KB_INVALID_PARAMS");

        // dryRun：只出计划不动索引；空库下 planned=0 仍是真实读数。
        let dry = rebuild(&json!({ "scope": "all", "dryRun": true, "budget": 4 }));
        assert_eq!(dry["ok"], true, "{dry}");
        assert_eq!(dry["dryRun"], true);
        assert_eq!(dry["scope"], "all");

        // 状态快照三个文件来源字段必须齐全（缺失即为 null，不编造）。
        let status = rebuild_status();
        assert_eq!(status["ok"], true, "{status}");
        assert!(status.get("pendingDrift").is_some());
        assert!(status.get("markerPath").is_some());
        assert!(status.get("checkpoint").is_some());
        assert!(status.get("lastReport").is_some());
    }
}
