//! 遗忘曲线与退场闸门（工单 #27a · 设计册 ⑥.3 / ⑥.4）
//!
//! # 曲线
//!
//! ```text
//! R(d)   = exp(−Δt / S_eff)
//! S_eff  = base_halflife(kind) × (1 + 0.5·ln(1 + access_count)) / ln 2
//! ```
//!
//! `Δt` 是**距最后命中**的天数，不是距创建的天数——一条还在被用的老记忆不该退场
//! （同 [`crate::memory::promote::retention`] 的口径，那里用的是秒级半衰期，本模块是
//! 设计册 ⑥.3 的按天口径 + 频率加权）。除以 `ln 2` 是把「半衰期」换算成指数曲线的
//! **时间常数**，否则 `exp(−t/半衰期)` 会把衰减速率写快一倍（这不是风格问题，是单位错误）。
//!
//! # `strength` 与 `access_count` 的关系（③.2 与 ⑥.3 的对账，本模块的显式裁决）
//!
//! 设计册同时要求两件事：`S_eff` 由 `access_count` 算（⑥.3），而 `strength`
//! 「命中 +1、饱和 32、失效即冻结」（③.2）。若只实现前者，`strength` 就是一列
//! 没人读的死数据；若只实现后者，就丢了设计写下的频率加权式。
//! 本模块取**后者作为下限**：
//!
//! ```text
//! S_eff = max( ⑥.3 的公式值 , strength 天 )
//! ```
//!
//! 这样①公式逐字生效、②`strength` 是「历史命中给过的最牢状态」的可审计快照、
//! ③上限 32 天，永远追不上 `fact` 的 90 天口径，不会出现「用得越多越像永久」。
//! 这条裁决进 ADR（设计册 ADR 候选 3 的施工补充），若评审不认可，只需删掉这层 max。
//!
//! # 退场纪律（C1–C7，逐条落在这里）
//!
//! - **C1 失效即冻结**：`invalid_at` 或 `superseded_by` 有值的行，`strength/access_count`
//!   不再变化，且不进清理候选队列头部。
//! - **C2 候选判据**：`recency < 0.02` **且** `access_count ≤ 1` **且** `kind = 'session'`，
//!   三者同时成立——有效事实/画像/教训永不由时间触发改动作（调研A R2 原文强调）。
//! - **C3 被取代的 fact 长期保留**：本模块**不**把 `invalid_at` 行当作清理对象，
//!   「以前住哪」是合法问题。
//! - **C4 两类删除语义**：系统清理 = tombstone（写 `deleted_at` + 台账留痕 +
//!   **FTS/vec 行物理删**，索引不留僵尸）；用户显式「忘掉」= 唯一即时物理删除通道，
//!   在 [`crate::memory::memstore::MemoryStore::forget`] 里，不在这里。
//! - **C5 竞态让路**：近 24h 内被更新过的行（`meta.updated_at`）本轮跳过，
//!   即「知识更新赢，清理让路」，下一轮再判。
//! - **C6 容量闸门与时间闸门分离**：[`enforce_capacity`] 是另一条通道，
//!   判据是「最旧 + 未验证 + 低命中」，不与遗忘曲线混算（混用会让容量策略伪装成遗忘）。
//! - **C7 可核对**：每次清理产出 `(候选数, tombstone 数, 物理删数, 依据分布)` 并落台账。

use std::collections::BTreeMap;

use rusqlite::{Connection, Row};
use serde::Serialize;

/// session 半衰期（天）。工程师经验值，非同行评议标定——设计册 ⑥.3 已登记为「无可靠参考」。
pub const SESSION_HALFLIFE_DAYS: f64 = 7.0;
/// fact 半衰期（天）。衰减**只影响排序与清理候选**，永不删除有效事实。
pub const FACT_HALFLIFE_DAYS: f64 = 90.0;
/// `strength` 每命中增量与饱和上限（③.2：防半衰期无界）。
pub const STRENGTH_GAIN: f64 = 1.0;
pub const STRENGTH_CAP: f64 = 32.0;
/// 频率加权系数（⑥.3 的 `0.5 · ln(1 + access_count)`）。
pub const FREQUENCY_GAIN: f64 = 0.5;
/// C2：recency 地板。低于它才算「老到可以进候选」。
pub const CLEAN_RECENCY_FLOOR: f64 = 0.02;
/// C2：命中次数上限。命中过两次以上的行不由时间退场。
pub const CLEAN_MAX_ACCESS_COUNT: i64 = 1;
/// C5：知识更新让路窗口（毫秒）。
pub const UPDATE_GRACE_MS: i64 = 24 * 3600 * 1000;
/// 一天（毫秒）。recency **按天**取整：同一天内的多次召回不得让排序来回抖动
/// （现状 `tiered.rs:7-13` 自述旧实现失败根因之一就是读路径抖动）。
pub const DAY_MS: i64 = 86_400_000;

const LN2: f64 = std::f64::consts::LN_2;

/// 基础半衰期（天）；`None` = 不衰减（tier=permanent 或 profile/reflection/lesson）。
pub fn base_halflife_days(kind: &str, tier: &str) -> Option<f64> {
    if tier == "permanent" || matches!(kind, "profile" | "reflection" | "lesson") {
        return None;
    }
    match kind {
        "session" => Some(SESSION_HALFLIFE_DAYS),
        // transient 与 session 同半衰期但更早进候选（tier 决定清理优先级，见 candidates 排序）
        "transient" | "fact" if tier == "transient" => Some(SESSION_HALFLIFE_DAYS),
        "fact" => Some(FACT_HALFLIFE_DAYS),
        _ => Some(FACT_HALFLIFE_DAYS),
    }
}

/// 有效时间常数（天）。
pub fn s_eff_days(kind: &str, tier: &str, access_count: i64, strength: f64) -> f64 {
    let Some(base) = base_halflife_days(kind, tier) else {
        return f64::INFINITY;
    };
    let freq = 1.0 + FREQUENCY_GAIN * (1.0 + access_count.max(0) as f64).ln();
    let designed = base * freq / LN2;
    // strength 作下限（见模块头「对账」段）。
    designed.max(strength.clamp(0.0, STRENGTH_CAP))
}

/// 保留度 `R = exp(−Δt / S_eff)`，`Δt` 按**整天**取整。
///
/// 不衰减的条目恒为 1.0：这样「profile 永不由时间退场」是算出来的，不是靠调用方记得跳过。
pub fn retention(
    now_ms: i64,
    last_access_ms: i64,
    kind: &str,
    tier: &str,
    access_count: i64,
    strength: f64,
) -> f64 {
    let s = s_eff_days(kind, tier, access_count, strength);
    if !s.is_finite() {
        return 1.0;
    }
    let anchor = if last_access_ms > 0 {
        last_access_ms
    } else {
        now_ms
    };
    // last_accessed_at = 0 表示「从未被召回命中」——此时用 created_at 兜底由调用方传入，
    // 这里以 `last_access_ms = 0 → 不过期` 处理会造成僵尸行永生，所以调用方必须传 created_at。
    let delta_ms = now_ms.saturating_sub(anchor).max(0);
    let days = (delta_ms / DAY_MS) as f64;
    (-days / s).exp()
}

/// 命中后的曲线状态推进（⑥.3）。**冻结行不变**（C1）。
pub fn on_hit(strength: f64, access_count: i64, frozen: bool) -> (f64, i64) {
    if frozen {
        return (strength, access_count);
    }
    (
        (strength + STRENGTH_GAIN).min(STRENGTH_CAP),
        access_count.saturating_add(1),
    )
}

/// C1：失效即冻结。
pub fn is_frozen(invalid_at: Option<i64>, superseded_by: Option<i64>) -> bool {
    invalid_at.is_some() || superseded_by.is_some()
}

/// 一行记忆中与曲线有关的字段（从库里读出来的最小视图）。
#[derive(Debug, Clone)]
pub struct CurveRow {
    pub id: i64,
    pub kind: String,
    pub tier: String,
    pub last_accessed_at: i64,
    pub created_at: i64,
    pub access_count: i64,
    pub strength: f64,
    pub invalid_at: Option<i64>,
    pub superseded_by: Option<i64>,
    pub meta_updated_at: Option<i64>,
}

impl CurveRow {
    pub fn frozen(&self) -> bool {
        is_frozen(self.invalid_at, self.superseded_by)
    }
    /// 曲线的计时起点：被命中过用命中时间，从未命中用创建时间（**不会因 0 而永生**）。
    pub fn anchor_ms(&self) -> i64 {
        if self.last_accessed_at > 0 {
            self.last_accessed_at
        } else {
            self.created_at
        }
    }
    pub fn retention_at(&self, now_ms: i64) -> f64 {
        retention(
            now_ms,
            self.anchor_ms(),
            &self.kind,
            &self.tier,
            self.access_count,
            self.strength,
        )
    }
}

/// 从 `SELECT` 出来的行构造 [`CurveRow`]（列序由 [`CURVE_SELECT`] 固定）。
pub const CURVE_SELECT: &str = "id, kind, tier, last_accessed_at, created_at, access_count, strength, invalid_at, superseded_by, meta";

fn row_to_curve(r: &Row<'_>) -> rusqlite::Result<CurveRow> {
    let meta: String = r.get(9)?;
    let meta_updated_at = meta
        .get(..40)
        .and_then(|_| serde_json::from_str::<serde_json::Value>(&meta).ok())
        .and_then(|v| v.get("updated_at").and_then(|x| x.as_i64()))
        .filter(|x| *x > 0);
    Ok(CurveRow {
        id: r.get(0)?,
        kind: r.get(1)?,
        tier: r.get(2)?,
        last_accessed_at: r.get(3)?,
        created_at: r.get(4)?,
        access_count: r.get(5)?,
        strength: r.get(6)?,
        invalid_at: r.get(7)?,
        superseded_by: r.get(8)?,
        meta_updated_at,
    })
}

/// 读出全库曲线视图（清理与容量闸门的输入）。
pub fn load_curve_rows(conn: &Connection) -> Result<Vec<CurveRow>, String> {
    let sql = format!("SELECT {CURVE_SELECT} FROM memory");
    let mut stmt = conn.prepare(&sql).map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], row_to_curve)
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();
    Ok(rows)
}

/// 一个清理候选。
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Candidate {
    pub id: i64,
    pub kind: String,
    pub tier: String,
    pub recency: f64,
    pub access_count: i64,
    /// C1：已失效/被取代的行排在活跃行**之后**（僵尸行不该占队头）。
    pub frozen: bool,
    /// 判据标签（进台账，供 C7 的「依据分布」）。
    pub reason: &'static str,
}

/// C2 + C5 的判定（纯函数，可对拍）。
///
/// 返回 `None` = 不是候选，并给出让路原因（让路也要能解释，否则事后查不到「为什么它还在」）。
pub fn classify(row: &CurveRow, now_ms: i64) -> Classification {
    let recency = row.retention_at(now_ms);
    if row.frozen() {
        return Classification::NotCandidate {
            why: "frozen-invalid",
        };
    }
    if row.kind != "session" {
        // 时间永不删有效事实/画像/教训（C3 + 调研A R2）。
        return Classification::NotCandidate {
            why: "kind-protected",
        };
    }
    if row.access_count > CLEAN_MAX_ACCESS_COUNT {
        return Classification::NotCandidate {
            why: "accessed-too-often",
        };
    }
    if let Some(updated) = row.meta_updated_at {
        if now_ms.saturating_sub(updated) < UPDATE_GRACE_MS {
            return Classification::NotCandidate {
                why: "recently-updated-yields",
            };
        }
    }
    if recency >= CLEAN_RECENCY_FLOOR {
        return Classification::NotCandidate {
            why: "recency-above-floor",
        };
    }
    Classification::Candidate(Candidate {
        id: row.id,
        kind: row.kind.clone(),
        tier: row.tier.clone(),
        recency,
        access_count: row.access_count,
        frozen: false,
        reason: "c2-session-stale",
    })
}

#[derive(Debug, Clone, PartialEq)]
pub enum Classification {
    Candidate(Candidate),
    NotCandidate { why: &'static str },
}

/// 列出候选（按「tier 越 transient 越前 → 越不活跃越前 → id」稳定排序）。
pub fn candidates(conn: &Connection, now_ms: i64) -> Result<Vec<Candidate>, String> {
    let mut out: Vec<Candidate> = load_curve_rows(conn)?
        .iter()
        .filter_map(|r| match classify(r, now_ms) {
            Classification::Candidate(c) => Some(c),
            _ => None,
        })
        .collect();
    out.sort_by(|a, b| {
        tier_rank(&a.tier)
            .cmp(&tier_rank(&b.tier))
            .then(
                a.recency
                    .partial_cmp(&b.recency)
                    .unwrap_or(std::cmp::Ordering::Equal),
            )
            .then(a.id.cmp(&b.id))
    });
    Ok(out)
}

fn tier_rank(tier: &str) -> u8 {
    match tier {
        "transient" => 0,
        "session" => 1,
        "durable" => 2,
        "permanent" => 3,
        _ => 4,
    }
}

/// 一次清理的完整读数（C7：候选数 / tombstone 数 / 物理删数 / 依据分布）。
#[derive(Debug, Clone, Default, Serialize)]
pub struct SweepReport {
    pub scanned: usize,
    pub candidates: usize,
    pub tombstoned: usize,
    pub physically_deleted: usize,
    pub yielded: usize,
    pub truncated: bool,
    pub reason_breakdown: BTreeMap<String, usize>,
    pub yielded_breakdown: BTreeMap<String, usize>,
}

/// 时间闸门：把候选 tombstone 掉（**不物理删记忆行**，只物理删索引行）。
///
/// `limit` 是单轮上限（防一次扫描把半年前的会话片段全清掉）。
pub fn sweep(conn: &Connection, limit: usize, now_ms: i64) -> Result<SweepReport, String> {
    let rows = load_curve_rows(conn)?;
    let mut report = SweepReport {
        scanned: rows.len(),
        ..Default::default()
    };
    let mut cands = Vec::new();
    for row in &rows {
        match classify(row, now_ms) {
            Classification::Candidate(c) => cands.push(c),
            Classification::NotCandidate { why } => {
                *report.yielded_breakdown.entry(why.to_string()).or_insert(0) += 1;
            }
        }
    }
    cands.sort_by(|a, b| {
        tier_rank(&a.tier)
            .cmp(&tier_rank(&b.tier))
            .then(
                a.recency
                    .partial_cmp(&b.recency)
                    .unwrap_or(std::cmp::Ordering::Equal),
            )
            .then(a.id.cmp(&b.id))
    });
    report.candidates = cands.len();
    report.truncated = cands.len() > limit;
    for c in cands.into_iter().take(limit) {
        crate::memory::memstore::tombstone_row(conn, c.id, c.reason, now_ms)?;
        report.tombstoned += 1;
        report.physically_deleted += 1; // 索引行（FTS/trigram/vec）是真删，记忆行留 tombstone
        *report
            .reason_breakdown
            .entry(c.reason.to_string())
            .or_insert(0) += 1;
    }
    if report.tombstoned > 0 || report.yielded > 0 {
        let detail = serde_json::json!({
            "scanned": report.scanned,
            "candidates": report.candidates,
            "tombstoned": report.tombstoned,
            "index_rows_removed": report.physically_deleted,
            "yielded": report.yielded_breakdown,
            "truncated": report.truncated,
        });
        crate::memory::memstore::ledger(
            conn,
            now_ms,
            "lifecycle.sweep",
            "memory.db",
            "time-gate cleanup pass",
            &detail.to_string(),
        )?;
    }
    Ok(report)
}

/// C6：容量闸门（与时间闸门**分开**）。
///
/// 淘序 = 「最旧 + 未验证 + 低命中」，参照现成先例（`writeback.rs:42-47` 先淘已取代留痕、
/// `experience.rs:22-24` 最旧+未验证优先）。已失效/被取代的留痕行**先**被淘——
/// 它们的历史价值已经由 `memory_version` 与台账承担。
#[derive(Debug, Clone, Default, Serialize)]
pub struct CapacityReport {
    pub active_before: i64,
    pub max_active: usize,
    pub tombstoned: usize,
}

pub fn enforce_capacity(
    conn: &Connection,
    max_active: usize,
    now_ms: i64,
) -> Result<CapacityReport, String> {
    let active: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM memory WHERE deleted_at IS NULL",
            [],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    let mut report = CapacityReport {
        active_before: active,
        max_active,
        tombstoned: 0,
    };
    if active <= max_active as i64 {
        return Ok(report);
    }
    let excess = (active - max_active as i64) as usize;
    // 「未验证」在 memory 表里是 `meta.validated`（经验升格的证据），不是独立列——
    // 用 JSON1 取；SQLite 过旧不带 JSON1 时退回「只按已取代留痕 + 最旧 + 低命中」排序，
    // 少一个因子但仍然可解释，**不会因为函数缺失而整条清理失败**。
    let sql_with_meta = "SELECT id FROM memory
             WHERE deleted_at IS NULL
             ORDER BY
               CASE WHEN invalid_at IS NOT NULL OR superseded_by IS NOT NULL THEN 0 ELSE 1 END,
               COALESCE(json_extract(meta, '$.validated'), 0) ASC,
               access_count ASC,
               created_at ASC,
               id ASC
             LIMIT ?1";
    let sql_plain = "SELECT id FROM memory
             WHERE deleted_at IS NULL
             ORDER BY
               CASE WHEN invalid_at IS NOT NULL OR superseded_by IS NOT NULL THEN 0 ELSE 1 END,
               access_count ASC,
               created_at ASC,
               id ASC
             LIMIT ?1";
    let mut stmt = match conn.prepare(sql_with_meta) {
        Ok(s) => s,
        Err(e) => {
            tracing::warn!(
                error = %e,
                "容量闸门：JSON1 不可用，本轮不按 validated 排序（其余判据不变）"
            );
            conn.prepare(sql_plain).map_err(|e| e.to_string())?
        }
    };
    let ids: Vec<i64> = stmt
        .query_map([excess as i64], |r| r.get(0))
        .map_err(|e| e.to_string())?
        .filter_map(|x| x.ok())
        .collect();
    drop(stmt);
    for id in ids {
        crate::memory::memstore::tombstone_row(conn, id, "c6-capacity-gate", now_ms)?;
        report.tombstoned += 1;
    }
    if report.tombstoned > 0 {
        let detail = serde_json::json!({
            "active_before": report.active_before,
            "max_active": max_active,
            "tombstoned": report.tombstoned,
        });
        crate::memory::memstore::ledger(
            conn,
            now_ms,
            "lifecycle.capacity",
            "memory.db",
            "容量超限按最旧+未验证+低命中淘",
            &detail.to_string(),
        )?;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(kind: &str, tier: &str, age_days: i64, access: i64, strength: f64) -> CurveRow {
        let now = 1_700_000_000_000i64;
        CurveRow {
            id: 1,
            kind: kind.to_string(),
            tier: tier.to_string(),
            last_accessed_at: now - age_days * DAY_MS,
            created_at: now - 400 * DAY_MS,
            access_count: access,
            strength,
            invalid_at: None,
            superseded_by: None,
            meta_updated_at: None,
        }
    }

    #[test]
    fn halflife_units_are_right() {
        // 一个半衰期 = 0.5（不是 0.37）。这是「除以 ln2」的直接回归。
        let s = row("session", "session", 0, 0, 1.0);
        let at_zero = s.retention_at(s.last_accessed_at);
        assert!((at_zero - 1.0).abs() < 1e-9);
        // access_count = 0 → 频率项 = 1 → S_eff = 7/ln2 ≈ 10.10 天 → 半衰期 = ln2·S_eff = 7 天
        let half = retention(
            s.last_accessed_at + 7 * DAY_MS,
            s.last_accessed_at,
            "session",
            "session",
            0,
            1.0,
        );
        assert!((half - 0.5).abs() < 0.02, "7 天应约为 0.5，实际 {half}");
        assert!(s_eff_days("session", "session", 0, 1.0) > SESSION_HALFLIFE_DAYS);
    }

    #[test]
    fn frequency_and_strength_make_it_stronger() {
        let cold = s_eff_days("session", "session", 0, 1.0);
        let hot = s_eff_days("session", "session", 8, 1.0);
        assert!(hot > cold, "越用越牢：{hot} vs {cold}");
        let reinforced = s_eff_days("session", "session", 0, 20.0);
        assert!(
            (reinforced - 20.0).abs() < 1e-9,
            "strength 作为下限生效：{reinforced}"
        );
        // 上限 32 天，不会追过 fact 的 90 天口径
        assert!(s_eff_days("session", "session", 0, 1e9) <= STRENGTH_CAP + 1e-9);
    }

    #[test]
    fn permanent_kinds_never_decay() {
        for kind in ["profile", "reflection", "lesson"] {
            let r = retention(
                1_700_000_000_000,
                1_700_000_000_000 - 3650 * DAY_MS,
                kind,
                "permanent",
                0,
                1.0,
            );
            assert!((r - 1.0).abs() < 1e-12, "{kind} 不该随时间衰减");
            assert!(base_halflife_days(kind, "durable").is_none());
        }
        // 有效 fact 也永不由时间改动作（候选判据只认 session）
        let r = retention(
            1_700_000_000_000,
            1_700_000_000_000 - 3650 * DAY_MS,
            "fact",
            "durable",
            0,
            1.0,
        );
        assert!(r < 1e-6, "排序上它确实排到后面");
        let c = classify(&row("fact", "durable", 3650, 0, 1.0), 1_700_000_000_000);
        assert_eq!(
            c,
            Classification::NotCandidate {
                why: "kind-protected"
            }
        );
    }

    #[test]
    fn candidate_needs_all_three_conditions() {
        let now = 1_700_000_000_000;
        // 够老、零命中、session → 候选
        let stale = classify(&row("session", "session", 400, 0, 1.0), now);
        assert!(matches!(stale, Classification::Candidate(_)), "{stale:?}");
        // 命中过两次 → 让路
        assert_eq!(
            classify(&row("session", "session", 400, 2, 1.0), now),
            Classification::NotCandidate {
                why: "accessed-too-often"
            }
        );
        // 不够老 → 让路
        assert_eq!(
            classify(&row("session", "session", 3, 0, 1.0), now),
            Classification::NotCandidate {
                why: "recency-above-floor"
            }
        );
        // 已失效 → 冻结，不做清理候选（C1/C3）
        let mut frozen = row("session", "session", 400, 0, 1.0);
        frozen.invalid_at = Some(now - DAY_MS);
        assert_eq!(
            classify(&frozen, now),
            Classification::NotCandidate {
                why: "frozen-invalid"
            }
        );
    }

    #[test]
    fn recent_update_wins_over_cleanup() {
        // C5：刚被纠正的行按旧时间戳会被判死，必须让路一轮
        let now = 1_700_000_000_000;
        let mut r = row("session", "session", 400, 0, 1.0);
        r.meta_updated_at = Some(now - UPDATE_GRACE_MS / 2);
        assert_eq!(
            classify(&r, now),
            Classification::NotCandidate {
                why: "recently-updated-yields"
            }
        );
        r.meta_updated_at = Some(now - UPDATE_GRACE_MS * 2);
        assert!(matches!(classify(&r, now), Classification::Candidate(_)));
    }

    #[test]
    fn never_hit_rows_age_from_creation_not_from_zero() {
        // last_accessed_at = 0（从未命中）若被当成「现在」，僵尸行永生。
        let now = 1_700_000_000_000;
        let mut r = row("session", "session", 0, 0, 1.0);
        r.last_accessed_at = 0;
        r.created_at = now - 400 * DAY_MS;
        assert!(r.retention_at(now) < CLEAN_RECENCY_FLOOR);
        assert!(matches!(classify(&r, now), Classification::Candidate(_)));
    }

    #[test]
    fn on_hit_freezes_invalid_rows() {
        let (s, a) = on_hit(1.0, 0, false);
        assert_eq!((s, a), (2.0, 1));
        let (s2, a2) = on_hit(STRENGTH_CAP, 5, false);
        assert_eq!(s2, STRENGTH_CAP, "饱和上限必须生效");
        assert_eq!(a2, 6);
        assert_eq!(on_hit(9.0, 7, true), (9.0, 7), "冻结行不再变化（C1）");
    }

    #[test]
    fn sweep_and_capacity_act_on_a_real_db() {
        let c = Connection::open_in_memory().unwrap();
        crate::memory::tune_connection(&c).unwrap();
        crate::memory::schema::ensure_memory_schema(&c, 1_000).unwrap();
        let now = 1_700_000_000_000i64;
        // 400 天前的 session（候选）+ 一条有效 fact（不该被时间动）
        c.execute(
            "INSERT INTO memory (kind, tier, text, created_at, last_accessed_at, access_count, strength)
             VALUES ('session','session','老会话',?1,?1,0,1.0)",
            rusqlite::params![now - 400 * DAY_MS],
        )
        .unwrap();
        c.execute(
            "INSERT INTO memory (kind, tier, text, created_at, last_accessed_at, access_count, strength)
             VALUES ('fact','durable','有效事实',?1,?1,0,1.0)",
            rusqlite::params![now - 400 * DAY_MS],
        )
        .unwrap();
        let report = sweep(&c, 10, now).unwrap();
        assert_eq!(report.candidates, 1, "{report:?}");
        assert_eq!(report.tombstoned, 1);
        let still_active: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM memory WHERE deleted_at IS NULL AND kind = 'fact'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(still_active, 1, "时间闸门不得碰有效事实");
        let tombstoned: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM memory WHERE deleted_at IS NOT NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(tombstoned, 1);

        // 台账留痕（C7）
        let ops: Vec<String> = c
            .prepare("SELECT op FROM memory_ledger")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        assert!(ops.iter().any(|o| o == "lifecycle.sweep"), "{ops:?}");

        // 容量闸门：上限压到 0 时两条都被 tombstone（含有效事实——那是容量决定，不是遗忘）
        let cap = enforce_capacity(&c, 0, now + DAY_MS).unwrap();
        assert_eq!(cap.tombstoned, 1, "只剩 fact 一条，超上限 1 条");
        let active: i64 = c
            .query_row(
                "SELECT COUNT(*) FROM memory WHERE deleted_at IS NULL",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(active, 0);
    }

    #[test]
    fn sweep_respects_the_per_pass_limit() {
        let c = Connection::open_in_memory().unwrap();
        crate::memory::tune_connection(&c).unwrap();
        crate::memory::schema::ensure_memory_schema(&c, 1).unwrap();
        let now = 1_700_000_000_000i64;
        for i in 0..5 {
            c.execute(
                "INSERT INTO memory (kind, tier, text, created_at, access_count, strength)
                 VALUES ('session','session',?1,?2,0,1.0)",
                rusqlite::params![format!("老会话 {i}"), now - 400 * DAY_MS],
            )
            .unwrap();
        }
        let r = sweep(&c, 2, now).unwrap();
        assert_eq!(
            (r.candidates, r.tombstoned, r.truncated),
            (5, 2, true),
            "{r:?}"
        );
    }
}
