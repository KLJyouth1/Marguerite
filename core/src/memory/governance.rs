//! 记忆治理：来源（provenance）、取代（supersede）与遗忘（只降级、不删除）。
//!
//! # 为什么需要这一层
//!
//! 此前的记忆写入只有「记住」与「删掉」两个动作：一条记错的事实只能被整体删除，
//! 既不留「它原来是什么」，也不记录「它是谁写的、什么时候写的、有多可信」。
//! 于是排查「模型为什么信了这句话」时，磁盘上没有任何可追溯的字段。
//!
//! 本模块补上三件事，且全部由开关 [`FEATURE_ENV`] 控制（默认关）：
//! 1. **来源**：新写入的行记录 `source`（会话键或工具名）、`at_ms`、`confidence`
//!    （枚举，不是浮点 —— 浮点口径没有唯一取值，事后无法解释「0.62 是谁定的」）。
//! 2. **取代**：同主题键（显式 `key = value` / `key: value` 的 key）的新记忆**不覆盖**
//!    旧行，而是把旧行标 `superseded_by = 新 id`；默认读路径排除被取代行，审计读路径
//!    能连同旧值与原因一起取回。
//! 3. **遗忘**：一个只依赖 `(hit_count, last_hit_at_ms, confidence)` 的确定性策略，
//!    只**下调** `governance_rank`（永不删除、也永不把已下调的等级抬回去）。
//!
//! # 开关关闭时的保证
//!
//! 关闭时 [`ensure_schema`] 不会被调用（一列都不加），写入不带来源列、取代与遗忘
//! 都不执行，读写路径与引入本模块前逐字节等价。这一点由
//! `switch_off_writes_no_schema_and_keeps_behavior` 用例守着。
//!
//! # 边界（诚实标注）
//!
//! 自由文本**不猜主题**：只有显式 `key = value` / `key: value` 形式才产生主题键。
//! 对任意两段中文都做「语义归一」会把不同事实撞成一个键，从而互相取代 ——
//! 那是静默丢数据，比「没有主题键」糟得多。

use std::collections::HashMap;

use anyhow::Result;
use rusqlite::Connection;

use crate::memory::tiered::{sort_hits, TieredHit};

/// 治理开关：只有 `1` / `true`（忽略大小写与首尾空白）才启用。
pub const FEATURE_ENV: &str = "MARGUERITE_FEATURE_MEMORY_GOVERNANCE";

/// 治理列挂在既有分层记忆表上（不新建平行存储）。
pub(crate) const TIERED_TABLE: &str = "tiered_memory";

/// 迁移日志里标识这份库（与 `memory_tiered.sqlite` 同名）。
const STORE_LABEL: &str = "memory_tiered.sqlite";

/// 未标注来源时的回落值（历史行的 `source` 为空串，解析时同样回落到它）。
pub const UNKNOWN_SOURCE: &str = "unknown";

/// 来源字段的字符上限：来源会进审计展示，不设上限等于让一条长文当标签。
const MAX_SOURCE_CHARS: usize = 64;

/// 主题键的字符上限（与 `tiered::key_value` 的口径一致）。
const MAX_TOPIC_KEY_CHARS: usize = 96;

/// 毫秒与秒的换算（表的 `last_access` 是秒，策略入参是毫秒）。
const MS_PER_SEC: u64 = 1000;

/// 从未被召回过的条目在遗忘策略里的命中系数。
const NEVER_HIT_FACTOR: f64 = 0.5;

/// 达到「满分命中」所需的命中次数；再多也是满分。
pub const FULL_HIT_COUNT: u64 = 3;

/// 超过这个时长（毫秒）未命中，按陈旧系数下调。
///
/// 取值理由：30 天覆盖一个完整的迭代周期；再短会把「这个月没问到」误判成遗忘，
/// 再长则等于不衰减。
pub const STALE_AFTER_MS: u64 = 30 * 24 * 60 * 60 * 1000;

/// 陈旧条目的折减系数（与从未命中共用同一档，避免出现太多离散等级）。
const STALE_FACTOR: f64 = 0.5;

/// 高置信度权重。
const HIGH_CONFIDENCE_WEIGHT: f64 = 0.9;
/// 中置信度权重（默认档）。
const MEDIUM_CONFIDENCE_WEIGHT: f64 = 0.6;
/// 低置信度权重。
const LOW_CONFIDENCE_WEIGHT: f64 = 0.3;

/// 下调后的最低保留等级：再低也不删，只是排在同分末尾。
const MIN_RANK: f64 = 0.1;

/// 治理列默认等级：`1.0` = 从未被下调过。
pub const UNRANKED: f64 = 1.0;

/// 写入来源的置信度。
///
/// 用枚举而不是 `f64`：写入端只允许三档，策略与审计都按同一个映射换算，
/// 不会出现「库里既有 0.6 又有 0.62，谁对」的口径分叉。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Confidence {
    /// 低：推测性总结、间接推断。
    Low,
    /// 中：默认档（用户原话 / 常规工具产出）。
    #[default]
    Medium,
    /// 高：显式要求记住的口径或人工确认的事实。
    High,
}

impl Confidence {
    /// 落库口径。
    pub fn as_str(&self) -> &'static str {
        match self {
            Confidence::Low => "low",
            Confidence::Medium => "medium",
            Confidence::High => "high",
        }
    }

    /// 解析落库口径；空串 / 未知值返回 `None`（历史行没有这一列）。
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_lowercase().as_str() {
            "low" => Some(Confidence::Low),
            "medium" => Some(Confidence::Medium),
            "high" => Some(Confidence::High),
            _ => None,
        }
    }

    /// 遗忘策略里的权重。
    pub fn weight(&self) -> f64 {
        match self {
            Confidence::Low => LOW_CONFIDENCE_WEIGHT,
            Confidence::Medium => MEDIUM_CONFIDENCE_WEIGHT,
            Confidence::High => HIGH_CONFIDENCE_WEIGHT,
        }
    }
}

/// 一条记忆的来源记录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provenance {
    /// 产生这条记忆的会话键或工具名。
    pub source: String,
    /// 写入时刻（unix 毫秒，由调用方传入，不读墙钟）。
    pub at_ms: u64,
    /// 置信度。
    pub confidence: Confidence,
}

impl Provenance {
    /// 构造并清洗来源（去控制字符、限长；空串回落 [`UNKNOWN_SOURCE`]）。
    pub fn new(source: &str, at_ms: u64, confidence: Confidence) -> Self {
        Self {
            source: normalize_source(source),
            at_ms,
            confidence,
        }
    }

    /// 会话写入的默认来源：`source` 就是会话键（如 `agent:main:webchat:1`）。
    ///
    /// 置信度取默认档：模型从对话里提炼出的事实既非「用户显式要求」，
    /// 也非「纯推测」，用中间档才能让审计如实反映不确定性。
    pub fn for_session(session: &str, at_ms: u64) -> Self {
        Self::new(session, at_ms, Confidence::default())
    }
}

/// 来源清洗（与 `writeback::normalize_source` 同口径：控制字符替换、限长）。
fn normalize_source(source: &str) -> String {
    let cleaned: String = source
        .trim()
        .chars()
        .map(|c| if c.is_control() { '_' } else { c })
        .take(MAX_SOURCE_CHARS)
        .collect();
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        UNKNOWN_SOURCE.to_string()
    } else {
        cleaned.to_string()
    }
}

/// 治理开关是否启用。
pub fn feature_enabled() -> bool {
    #[cfg(test)]
    if test_force_enabled() {
        return true;
    }
    std::env::var(FEATURE_ENV)
        .map(|value| flag_value_is_on(&value))
        .unwrap_or(false)
}

/// 开关取值解析的可测内核（环境变量读取不可并行测，测试直接调这个）。
pub(crate) fn flag_value_is_on(raw: &str) -> bool {
    let trimmed = raw.trim();
    trimmed == "1" || trimmed.eq_ignore_ascii_case("true")
}

#[cfg(test)]
static TEST_FORCE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(test)]
fn test_force_enabled() -> bool {
    TEST_FORCE.load(std::sync::atomic::Ordering::Relaxed)
}

/// 测试用强制开关守卫：Drop 时复位，避免污染同进程其它用例。
///
/// 调用方必须同时持有 `memory::inject::test_guard_blocking()`，否则并行用例会
/// 互相看到对方的开关状态。
#[cfg(test)]
pub(crate) struct ForceGuard;

#[cfg(test)]
impl Drop for ForceGuard {
    fn drop(&mut self) {
        TEST_FORCE.store(false, std::sync::atomic::Ordering::Relaxed);
    }
}

#[cfg(test)]
pub(crate) fn force_for_test() -> ForceGuard {
    TEST_FORCE.store(true, std::sync::atomic::Ordering::Relaxed);
    ForceGuard
}

/// 给 `tiered_memory` 补齐治理列（幂等：缺则 `ALTER TABLE ADD COLUMN`，有则跳过）。
///
/// 只在开关打开时由 `TieredStore::open` 调用，所以关闭时**不会写任何 schema**。
pub(crate) fn ensure_schema(db: &Connection) -> Result<()> {
    for (column, ddl) in [
        ("source", "TEXT DEFAULT ''"),
        ("at_ms", "INTEGER DEFAULT 0"),
        ("confidence", "TEXT DEFAULT ''"),
        ("topic_key", "TEXT DEFAULT ''"),
        ("governance_rank", "REAL DEFAULT 1.0"),
    ] {
        crate::bot::migration::ensure_column(db, STORE_LABEL, TIERED_TABLE, column, ddl)
            .map_err(anyhow::Error::msg)?;
    }
    // 主题键上的取代查询每次写入都会跑；没有索引就是全表扫描。
    db.execute_batch("CREATE INDEX IF NOT EXISTS idx_tiered_topic ON tiered_memory(topic_key);")?;
    Ok(())
}

/// 主题键：只识别显式 `key = value` / `key: value` / `key：value` 里的 key。
///
/// 校验口径与 `tiered::key_value` 一致（ASCII 键、无空白、长度有界）：
/// 中文句子里的 `记住：……` 这类冒号**不会**成为主题键 —— 否则所有「记住：」开头的
/// 记忆会共享一个键并互相取代，等于静默丢数据。
pub fn topic_key(text: &str) -> Option<String> {
    let (key, value) = text
        .split_once('=')
        .or_else(|| text.split_once('：'))
        .or_else(|| text.split_once(':'))?;
    let key = key.trim().to_lowercase();
    let value = value.trim();
    let valid = !key.is_empty()
        && key.chars().count() <= MAX_TOPIC_KEY_CHARS
        && key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        && !value.is_empty();
    valid.then_some(key)
}

/// 遗忘策略：确定性地下调等级（纯函数，`now_ms` 由调用方注入）。
///
/// 输入只有三项可审计的事实：命中次数、最后一次命中时刻、置信度。输出落在
/// `[MIN_RANK, UNRANKED]` 内，**永远不会返回 0 或负数** —— 本策略只降级、不删除。
///
/// `last_hit_at_ms` 是「最近一次命中」；从未命中过的行应由调用方传入**写入时刻**
/// （见 [`maintain`] 的锚点规则），否则新行会被立刻当成陈旧。
pub fn down_rank(hit_count: u64, last_hit_at_ms: u64, confidence: Confidence, now_ms: u64) -> f64 {
    let base = confidence.weight();
    let age = now_ms.saturating_sub(last_hit_at_ms);
    let recency = if age <= STALE_AFTER_MS {
        1.0
    } else {
        STALE_FACTOR
    };
    let hit = if hit_count == 0 {
        NEVER_HIT_FACTOR
    } else {
        (hit_count as f64 / FULL_HIT_COUNT as f64).min(1.0)
    };
    (base * recency * hit).clamp(MIN_RANK, UNRANKED)
}

/// 一次维护的结果（如实：看了多少行、真正下调了多少行）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MaintenanceReport {
    /// 参与评估的活跃行数。
    pub inspected: usize,
    /// 实际被下调等级的行数。
    pub down_ranked: usize,
}

/// 维护入口：按 [`down_rank`] 下调活跃行的 `governance_rank`（只降不升、永不删除）。
///
/// `now_ms` 由调用方注入 —— 遗忘是策略，不是墙钟的副产品；测试必须能钉住时间。
pub fn maintain(db: &Connection, now_ms: u64) -> Result<MaintenanceReport> {
    let mut stmt = db.prepare(
        "SELECT id, access_count, last_access, created_at, COALESCE(confidence, '')
         FROM tiered_memory
         WHERE superseded_by IS NULL",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, i64>(2)?,
                row.get::<_, i64>(3)?,
                row.get::<_, String>(4)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    drop(stmt);

    let mut report = MaintenanceReport {
        inspected: rows.len(),
        down_ranked: 0,
    };
    for (id, hit_count, last_access_secs, created_secs, confidence) in rows {
        // 新鲜度锚点 = 最近一次命中，尚未命中过就用写入时刻：
        // 新写入的行还没有 `last_access`（0），不能因此被当成「陈旧」。
        let anchor_secs = last_access_secs.max(created_secs).max(0) as u64;
        let last_hit_at_ms = anchor_secs.saturating_mul(MS_PER_SEC);
        let confidence = Confidence::parse(&confidence).unwrap_or_default();
        let target = down_rank(hit_count.max(0) as u64, last_hit_at_ms, confidence, now_ms);
        // `governance_rank > target` 是「只降不升」的判据本身：已经更低的行不动。
        let updated = db.execute(
            "UPDATE tiered_memory SET governance_rank = ?1
             WHERE id = ?2 AND governance_rank > ?1",
            rusqlite::params![target, id],
        )?;
        report.down_ranked += updated;
    }
    Ok(report)
}

/// 审计视图里的一行：来源、取代关系与降级等级都在这里可读。
#[derive(Debug, Clone, PartialEq)]
pub struct GovernanceRow {
    /// 行主键。
    pub id: u64,
    /// 正文。
    pub text: String,
    /// 归属的会话键。
    pub meta: String,
    /// 来源（会话键或工具名）。
    pub source: String,
    /// 写入时刻（unix 毫秒）。
    pub at_ms: u64,
    /// 置信度（历史行可能没有）。
    pub confidence: Option<Confidence>,
    /// 主题键（自由文本为空）。
    pub topic_key: String,
    /// 降级等级（`1.0` = 未被下调）。
    pub governance_rank: f64,
    /// 命中次数。
    pub hit_count: u64,
    /// 最后一次命中时刻（unix 毫秒）。
    pub last_hit_at_ms: u64,
    /// 被哪条新记录取代；`None` = 仍参与默认召回。
    pub superseded_by: Option<u64>,
    /// 取代原因（审计文案）。
    pub conflict_reason: Option<String>,
}

impl GovernanceRow {
    /// 是否仍参与默认召回。
    pub fn is_active(&self) -> bool {
        self.superseded_by.is_none()
    }
}

/// 审计读：返回**全部**行（含被取代的留痕），按 id 升序。
///
/// 调用方必须确认治理列已存在（开关打开时由 [`ensure_schema`] 保证）。
pub fn audit_rows(db: &Connection) -> Result<Vec<GovernanceRow>> {
    let mut stmt = db.prepare(
        "SELECT id, text, meta, COALESCE(source, ''), COALESCE(at_ms, 0),
                COALESCE(confidence, ''), COALESCE(topic_key, ''),
                COALESCE(governance_rank, 1.0), access_count, last_access,
                superseded_by, conflict_reason
         FROM tiered_memory
         ORDER BY id",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok(GovernanceRow {
                id: row.get::<_, i64>(0)? as u64,
                text: row.get(1)?,
                meta: row.get(2)?,
                source: row.get(3)?,
                at_ms: row.get::<_, i64>(4)? as u64,
                confidence: None,
                topic_key: row.get(6)?,
                governance_rank: row.get(7)?,
                hit_count: row.get::<_, i64>(8)? as u64,
                last_hit_at_ms: (row.get::<_, i64>(9)? as u64).saturating_mul(MS_PER_SEC),
                superseded_by: row.get::<_, Option<i64>>(10)?.map(|id| id as u64),
                conflict_reason: row.get(11)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    // 置信度单独解析：闭包里拿不到 `Confidence`（非 rusqlite 类型），先读字符串再映射。
    let confidences: Vec<String> = db
        .prepare("SELECT COALESCE(confidence, '') FROM tiered_memory ORDER BY id")?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows
        .into_iter()
        .zip(confidences)
        .map(|(mut row, raw)| {
            row.confidence = Confidence::parse(&raw);
            row
        })
        .collect())
}

/// 同主题键的旧活跃行标 `superseded_by = new_id`（不删、不覆盖正文）。
///
/// 返回被取代的旧行 id（升序），调用方据此把它们移出内存活跃池。
pub(crate) fn supersede_topic(
    db: &Connection,
    topic: &str,
    new_id: u64,
    reason: &str,
) -> Result<Vec<u64>> {
    let mut stmt = db.prepare(
        "SELECT id FROM tiered_memory
         WHERE superseded_by IS NULL AND topic_key = ?1 AND id <> ?2
         ORDER BY id",
    )?;
    let mut old_ids = stmt
        .query_map(rusqlite::params![topic, new_id as i64], |row| {
            row.get::<_, i64>(0)
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    drop(stmt);
    old_ids.retain(|id| *id >= 0);
    let mut superseded = Vec::with_capacity(old_ids.len());
    for old_id in old_ids {
        let updated = db.execute(
            "UPDATE tiered_memory
             SET superseded_by = ?1, conflict_winner = ?1, conflict_reason = ?2
             WHERE id = ?3 AND superseded_by IS NULL",
            rusqlite::params![new_id as i64, reason, old_id],
        )?;
        if updated == 1 {
            superseded.push(old_id as u64);
        }
    }
    Ok(superseded)
}

/// 活跃行里被下调过等级的 `(id → 等级)`；`1.0` 的行不进表（调用方据此跳过重排）。
pub(crate) fn rank_map(db: &Connection) -> Result<HashMap<u64, f64>> {
    let mut stmt = db.prepare(
        "SELECT id, governance_rank FROM tiered_memory
         WHERE superseded_by IS NULL AND governance_rank < 1.0",
    )?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, i64>(0)? as u64, row.get::<_, f64>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows.into_iter().collect())
}

/// 把降级等级乘进命中分并重排（顺序口径与 `tiered::sort_hits` 完全一致）。
///
/// 只影响**同词面档内的次序**：词面证据仍然优先，降级不能把「有证据的」压到
/// 「零证据的」后面 —— 那会把排序语义从相关性改成陈旧度。
pub(crate) fn apply_rank(hits: &mut [TieredHit], ranks: &HashMap<u64, f64>) {
    if ranks.is_empty() {
        return;
    }
    for hit in hits.iter_mut() {
        if let Some(rank) = ranks.get(&hit.entry.id) {
            hit.rank *= *rank;
        }
    }
    sort_hits(hits);
}

/// 命中回写：把本轮命中的条目的 `access_count + 1`、`last_access` 刷新为 `now_ms`。
///
/// 遗忘策略的输入必须是**真实被召回过的**记录；否则 `hit_count` 恒为 0，
/// 策略就成了摆设（「有而不用」在本仓是明令禁止的缺陷）。
pub(crate) fn record_hits(db: &Connection, hits: &[TieredHit], now_ms: u64) -> Result<()> {
    if hits.is_empty() {
        return Ok(());
    }
    let now_secs = (now_ms / MS_PER_SEC) as i64;
    let mut stmt = db.prepare(
        "UPDATE tiered_memory SET access_count = access_count + 1, last_access = ?1
         WHERE id = ?2 AND superseded_by IS NULL",
    )?;
    for hit in hits {
        stmt.execute(rusqlite::params![now_secs, hit.entry.id as i64])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::tiered_store::TieredStore;
    use std::path::PathBuf;

    /// 注入时间：固定基准，所有策略断言都相对它，不读墙钟。
    const BASE_MS: u64 = 1_700_000_000_000;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mgt-governance-{name}-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).expect("创建隔离测试目录");
        dir
    }

    fn provenance(source: &str, at_ms: u64, confidence: Confidence) -> Provenance {
        Provenance::new(source, at_ms, confidence)
    }

    #[test]
    fn flag_parsing_is_explicit_and_defaults_off() {
        for raw in ["", "0", "false", "no", "yes", "on"] {
            assert!(!flag_value_is_on(raw), "{raw:?} 不得启用治理");
        }
        for raw in ["1", "true", " TRUE ", "True"] {
            assert!(flag_value_is_on(raw), "{raw:?} 应启用治理");
        }
    }

    #[test]
    fn confidence_roundtrip_is_total_over_the_three_levels() {
        for confidence in [Confidence::Low, Confidence::Medium, Confidence::High] {
            assert_eq!(Confidence::parse(confidence.as_str()), Some(confidence));
        }
        assert_eq!(Confidence::parse(""), None, "历史空值必须如实报 None");
        assert_eq!(Confidence::parse("0.62"), None, "浮点不是治理口径");
        assert_eq!(Confidence::default(), Confidence::Medium);
    }

    /// 自由文本不得被猜成同一主题；只有显式 ASCII 键才是主题键。
    #[test]
    fn topic_key_only_comes_from_explicit_ascii_scope() {
        assert_eq!(
            topic_key("deploy_target = windows"),
            Some("deploy_target".into())
        );
        assert_eq!(
            topic_key("Deploy-Target: linux"),
            Some("deploy-target".into())
        );
        assert_eq!(topic_key("记住：发布前先跑 verify.sh"), None);
        assert_eq!(topic_key("普通的一句话没有主题"), None);
        assert_eq!(topic_key("= 只有值没有键"), None);
    }

    /// 遗忘策略必须确定性、只降不删、且随三个输入单调。
    #[test]
    fn down_rank_is_deterministic_and_monotonic() {
        let now = BASE_MS + 10 * 60 * 1000;
        let a = down_rank(0, BASE_MS, Confidence::Low, now);
        let b = down_rank(0, BASE_MS, Confidence::Low, now);
        assert_eq!(a, b, "同一组输入必须给出同一等级");

        let low = down_rank(0, BASE_MS, Confidence::Low, now);
        let medium = down_rank(0, BASE_MS, Confidence::Medium, now);
        let high = down_rank(0, BASE_MS, Confidence::High, now);
        assert!(low < medium && medium < high, "置信度越高等级越高");

        let cold = down_rank(0, BASE_MS, Confidence::Medium, now);
        let warm = down_rank(FULL_HIT_COUNT, BASE_MS, Confidence::Medium, now);
        assert!(cold < warm, "命中过的条目不得比从未命中的更低");

        let fresh = down_rank(FULL_HIT_COUNT, now, Confidence::High, now);
        let stale = down_rank(
            FULL_HIT_COUNT,
            now.saturating_sub(STALE_AFTER_MS + 1),
            Confidence::High,
            now,
        );
        assert!(stale < fresh, "超过陈旧线必须被下调");

        for rank in [low, medium, high, cold, warm, fresh, stale] {
            assert!(
                (MIN_RANK..=UNRANKED).contains(&rank),
                "等级必须落在 [MIN_RANK, UNRANKED]：{rank}"
            );
        }
    }

    /// 来源写入 + 取代 + 审计：默认召回看不到被取代行，审计能看到它和它的来源。
    #[test]
    fn superseded_row_hidden_by_default_and_visible_in_audit() {
        let dir = temp_dir("supersede");
        let path = dir.join("tiered.sqlite");
        let old_text = "deploy_target = windows desktop production machine alpha";
        let new_text = "deploy_target = kubernetes arm cluster ubuntu";

        {
            let mut store = TieredStore::open_with_governance(&path, true).expect("打开治理记忆库");
            let old = store
                .remember(
                    old_text,
                    "agent:main:webchat:1",
                    Some(&provenance(
                        "agent:main:webchat:1",
                        BASE_MS,
                        Confidence::High,
                    )),
                )
                .expect("写入旧值");
            assert!(old.inserted, "{old:?}");
            let new = store
                .remember(
                    new_text,
                    "agent:main:webchat:1",
                    Some(&provenance(
                        "agent:main:webchat:1",
                        BASE_MS + 1,
                        Confidence::High,
                    )),
                )
                .expect("写入新值");
            assert!(new.inserted, "{new:?}");

            // 默认召回：只有新值。
            let hits = store.recall(old_text, 10).expect("默认召回");
            assert!(
                hits.iter().all(|h| h.entry.text != old_text),
                "被取代行不得出现在默认召回里：{hits:?}"
            );
            assert!(
                hits.iter().any(|h| h.entry.text == new_text),
                "新值必须可召回：{hits:?}"
            );

            // 审计召回：旧值仍在（证明「保留而不是覆盖」）。
            let audit_hits = store
                .recall_including_superseded(old_text, 10)
                .expect("审计召回");
            assert!(
                audit_hits.iter().any(|h| h.entry.text == old_text),
                "审计必须能看到被取代的旧值：{audit_hits:?}"
            );

            let rows = store.governance_audit().expect("审计读");
            assert_eq!(rows.len(), 2, "旧行保留，不覆盖：{rows:?}");
            let old_row = rows
                .iter()
                .find(|r| r.text == old_text)
                .expect("旧行必须在审计里");
            let new_row = rows
                .iter()
                .find(|r| r.text == new_text)
                .expect("新行必须在审计里");
            assert!(!old_row.is_active(), "旧行必须被标记取代");
            assert_eq!(old_row.superseded_by, Some(new_row.id));
            assert_eq!(old_row.topic_key, "deploy_target");
            assert_eq!(new_row.topic_key, "deploy_target");
            assert!(old_row.conflict_reason.is_some(), "取代必须留下原因");
            assert!(new_row.is_active(), "新行必须仍是活跃值");
            assert_eq!(old_row.source, "agent:main:webchat:1");
            assert_eq!(old_row.at_ms, BASE_MS);
            assert_eq!(old_row.confidence, Some(Confidence::High));
        }
        std::fs::remove_dir_all(&dir).expect("清理隔离测试目录");
    }

    /// 来源必须跨重启留存（写的是列，不是进程内结构）。
    #[test]
    fn provenance_persists_across_reopen() {
        let dir = temp_dir("reopen");
        let path = dir.join("tiered.sqlite");
        let text = "deploy_target = staging cluster on windows";
        {
            let mut store =
                TieredStore::open_with_governance(&path, true).expect("首次打开治理记忆库");
            let written = store
                .remember(
                    text,
                    "tool:memory_save",
                    Some(&provenance("tool:memory_save", BASE_MS, Confidence::Low)),
                )
                .expect("写入来源");
            assert!(written.inserted);
        }
        {
            let store = TieredStore::open_with_governance(&path, true).expect("模拟新进程重开");
            let row = store
                .governance_audit()
                .expect("审计读")
                .into_iter()
                .find(|r| r.text == text)
                .expect("重启后仍必须读到这条记忆");
            assert_eq!(row.source, "tool:memory_save");
            assert_eq!(row.at_ms, BASE_MS);
            assert_eq!(row.confidence, Some(Confidence::Low));
            assert_eq!(row.topic_key, "deploy_target");
        }
        std::fs::remove_dir_all(&dir).expect("清理隔离测试目录");
    }

    /// 维护入口：只降不升、同 `now_ms` 幂等、且永不删除行。
    #[test]
    fn maintenance_only_lowers_rank_with_injected_clock() {
        let dir = temp_dir("maintain");
        let path = dir.join("tiered.sqlite");
        let mut store = TieredStore::open_with_governance(&path, true).expect("打开治理记忆库");
        let first = store
            .remember(
                "topic_a = alpha production cluster",
                "s1",
                Some(&provenance("s1", BASE_MS, Confidence::Medium)),
            )
            .expect("写入 A");
        let second = store
            .remember(
                "topic_b = beta staging cluster",
                "s1",
                Some(&provenance("s1", BASE_MS, Confidence::Medium)),
            )
            .expect("写入 B");
        assert!(first.inserted && second.inserted);

        // 手工把 A 压到策略目标以下：维护不得把它抬回去。
        store
            .test_db()
            .execute(
                "UPDATE tiered_memory SET governance_rank = 0.2 WHERE id = ?1",
                [first.id as i64],
            )
            .expect("预置低等级");

        let report = store.maintain(BASE_MS).expect("维护");
        assert_eq!(report.inspected, 2);
        let rows = store.governance_audit().expect("审计读");
        let rank_a = rows
            .iter()
            .find(|r| r.id == first.id)
            .expect("A 必须还在")
            .governance_rank;
        assert!(
            (rank_a - 0.2).abs() < f64::EPSILON,
            "维护只降不升：0.2 不得被抬高，实际 {rank_a}"
        );

        let first_report = store.maintain(BASE_MS).expect("同一时刻再维护");
        assert_eq!(first_report.down_ranked, 0, "同一 now_ms 必须幂等");
        let again = store.governance_audit().expect("再次审计");
        assert_eq!(again.len(), rows.len(), "维护永不删除行");
        drop(store);
        std::fs::remove_dir_all(&dir).expect("清理隔离测试目录");
    }

    /// 开关关闭：不加列、不取代、不维护，写入/召回与引入治理前一致。
    #[test]
    fn switch_off_writes_no_schema_and_keeps_behavior() {
        let dir = temp_dir("off");
        let path = dir.join("tiered.sqlite");
        let mut store = TieredStore::open_with_governance(&path, false).expect("打开记忆库");

        for column in [
            "source",
            "at_ms",
            "confidence",
            "topic_key",
            "governance_rank",
        ] {
            let present =
                crate::bot::migration::column_present(store.test_db(), TIERED_TABLE, column)
                    .expect("读取列信息");
            assert!(!present, "开关关闭时不得新增列 {column}");
        }

        let text = "deploy_target = windows desktop production machine alpha";
        let prov = provenance("s1", BASE_MS, Confidence::High);
        let first = store
            .remember(text, "s1", Some(&prov))
            .expect("关闭时仍按既有路径写入");
        let duplicate = store
            .remember(text, "s1", Some(&prov))
            .expect("重复写入按既有去重裁决");
        assert!(first.inserted);
        assert!(!duplicate.inserted, "关闭时去重语义不得改变：{duplicate:?}");
        assert!(store.governance_audit().expect("审计读").is_empty());
        assert_eq!(
            store.maintain(BASE_MS).expect("维护"),
            MaintenanceReport::default()
        );

        let hits = store.recall("deploy_target windows", 5).expect("既有召回");
        assert_eq!(hits.len(), 1, "关闭时召回行为不变：{hits:?}");
        drop(store);
        std::fs::remove_dir_all(&dir).expect("清理隔离测试目录");
    }
}
