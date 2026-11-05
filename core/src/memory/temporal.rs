//! 证据优先的**双时态事实台账**（P0·新增模块，默认关闭）。
//!
//! # 解决的问题（Marguerite 现状缺口）
//!
//! 现有 `memory::writeback` 只做「同 key 重写 → 旧记录标 `superseded_by`」。
//! 这能处理**同一句话**被改写，但处理不了：
//! - 「项目用 SQLite」→ 后来「项目改用 Postgres」：主语相同、谓语不同、宾语不同，
//!   key 完全不同，两条会同时活跃，模型只能自己猜该信哪个；
//! - 一条旧事实在某个时间点之前是真的、之后不再为真（时序有效性）；
//! - 新事实来自低置信来源（模型猜测）却覆盖了高置信来源（用户原话/测试结果）。
//!
//! # 外部依据（2026-11-02 扫描）
//!
//! - Graphiti/Zep：边带 `valid_at / invalid_at`，新事实**失效**旧事实而不是删除；
//! - Eywa（arXiv 2605.30771）：「证据先于信念」——不可变源证据 → 派生事实，检索零 LLM；
//! - supermemory 本体：`updates`（替代）/ `extends`（补充）/ `derives`（推导），
//!   `isLatest` 控制「当前为真」，历史保留；
//! - HN 共识：记忆必须可删除、可溯源、可解释「为什么它现在成立」。
//!
//! # 本模块的取舍（单机、离线、无图数据库）
//!
//! - **不建图数据库**：只维护 `Vec<Fact>` 的台账，调用方负责持久化（JSONL 即可）；
//! - **不做 LLM 抽取**：主语/谓语/宾语由调用方给出，本模块只做**裁决**；
//! - **只失效不删除**：被替代的事实保留 `valid_to` 与 `superseded_by`，可追溯；
//! - **确定性**：裁决顺序是「置信度 → 证据条数 → 生效时间 → id」，无随机、不读时钟；
//! - **尚未接线**：本模块只有裁决函数与单测，运行时不参与任何决策，因此**不提供开关**
//!   （不存在「设了环境变量就会改变行为」的假承诺）。接入记忆写入链路时再补开关与门禁。
//!
//! # 已知边界（不假装）
//!
//! - 只处理「同主语 + 同谓语、不同宾语」这一种冲突；跨谓语的逻辑矛盾
//!   （「A 是 B」与「A 不是 B」）需要调用方把否定归一成不同 object 或显式 `negated` 字段，
//!   本模块不猜自然语言否定；
//! - 不做实体消歧（「PG」与「PostgreSQL」是两条 scope）；那是 P1 的图谱层；
//! - 置信度是调用方给的，本模块不评估来源可信度，只做比较与留痕。

use serde::{Deserialize, Serialize};

/// 置信度比较的容差：小于它视为「一样可信」，继续看证据条数。
const CONFIDENCE_EPSILON: f64 = 1e-9;

/// 一条不可变证据（原话/测试结果/文件行）。
///
/// `quote` 建议保留原文片段而不是摘要：摘要一旦写错，事后无法判断是抽取错还是源错。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    /// 来源标识（`user` / `test:verify.sh` / `file:docs/x.md#L10`）。
    pub source: String,
    /// 证据原文（尽量逐字，便于核对）。
    pub quote: String,
    /// 采集时刻（unix 秒，由调用方传入）。
    pub captured_at: i64,
}

impl Evidence {
    /// 构造一条证据。
    pub fn new(source: impl Into<String>, quote: impl Into<String>, captured_at: i64) -> Self {
        Self {
            source: source.into(),
            quote: quote.into(),
            captured_at,
        }
    }
}

/// 一条事实（带时序与证据）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fact {
    /// 台账内唯一 id（写入顺序）。
    pub id: u64,
    /// 主语（实体/项目/配置项）。
    pub subject: String,
    /// 谓语（关系/属性）。
    pub predicate: String,
    /// 宾语（值）。
    pub object: String,
    /// 生效起点（unix 秒，含）。
    pub valid_from: i64,
    /// 生效终点（unix 秒，**不含**）；`None` 表示当前仍有效。
    pub valid_to: Option<i64>,
    /// 置信度 0..=1（NaN/越界会被钳制）。
    pub confidence: f64,
    /// 支撑证据（可多条）。
    pub evidence: Vec<Evidence>,
    /// 被哪条新事实替代；有值表示「留痕但不参与当前召回」。
    pub superseded_by: Option<u64>,
}

impl Fact {
    /// 构造一条尚无证据、当前有效的事实。
    pub fn new(
        id: u64,
        subject: impl Into<String>,
        predicate: impl Into<String>,
        object: impl Into<String>,
        valid_from: i64,
        confidence: f64,
    ) -> Self {
        Self {
            id,
            subject: subject.into(),
            predicate: predicate.into(),
            object: object.into(),
            valid_from,
            valid_to: None,
            confidence: sanitize_confidence(confidence),
            evidence: Vec::new(),
            superseded_by: None,
        }
    }

    /// 追加一条证据（链式构造）。
    pub fn with_evidence(
        mut self,
        source: impl Into<String>,
        quote: impl Into<String>,
        at: i64,
    ) -> Self {
        self.evidence.push(Evidence::new(source, quote, at));
        self
    }

    /// 在 `at` 时刻是否有效：`[valid_from, valid_to)`。
    pub fn is_active_at(&self, at: i64) -> bool {
        self.valid_from <= at && self.valid_to.is_none_or(|end| at < end)
    }

    /// 冲突判定用的 scope：主语 + 谓语（归一化后）。
    pub fn scope(&self) -> (String, String) {
        (
            normalize_part(&self.subject),
            normalize_part(&self.predicate),
        )
    }

    /// 完整三元组键（用于去重/日志）。
    pub fn triplet_key(&self) -> String {
        format!(
            "{}|{}|{}",
            normalize_part(&self.subject),
            normalize_part(&self.predicate),
            normalize_part(&self.object)
        )
    }

    /// 归一化后的置信度（NaN → 0，越界钳制）。
    pub fn normalized_confidence(&self) -> f64 {
        sanitize_confidence(self.confidence)
    }
}

/// 冲突类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictKind {
    /// 完全重复（同 scope 同 object，已有活跃条目）：不插入。
    Duplicate,
    /// 与已有条目冲突，且已裁决出胜者（可能插入新条目，也可能拒绝新条目）。
    Supersede,
    /// 无冲突：可独立插入。
    Independent,
}

/// 裁决结果（**如实**：`inserted` 表示候选是否真的进了台账）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConflictOutcome {
    /// 冲突类型。
    pub kind: ConflictKind,
    /// 胜者 id（重复时是已有条目；无冲突时是候选 id）。
    pub winner: Option<u64>,
    /// 被本次裁决关闭的已有条目 id（胜者除外）。
    pub superseded: Vec<u64>,
    /// 候选是否被插入（`Duplicate` 与「候选落败」为 `None`）。
    pub inserted: Option<u64>,
    /// 人话理由（进日志 / 观测面）。
    pub reason: String,
}

/// 置信度清洗：NaN/无穷 → 0；越界钳制到 `[0, 1]`。
fn sanitize_confidence(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
    }
}

/// 三元组组成部分的归一化：去首尾、合并重复空白、转小写。
///
/// 只做这些：更激进的「语义归一」（去标点、同义词替换）会让两条不同事实撞成一个 scope，
/// 从而互相失效——那是静默丢数据，比不归一糟得多。
pub fn normalize_part(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// `a` 是否严格强于 `b`。
///
/// 次序：置信度 → 证据条数 → 生效时间（更晚者优先）→ id（更大者优先，代表写入更晚）。
/// 四层都相同则返回 false（保持现状，不无谓替换）。
fn stronger(a: &Fact, b: &Fact) -> bool {
    let ca = a.normalized_confidence();
    let cb = b.normalized_confidence();
    if (ca - cb).abs() > CONFIDENCE_EPSILON {
        return ca > cb;
    }
    if a.evidence.len() != b.evidence.len() {
        return a.evidence.len() > b.evidence.len();
    }
    if a.valid_from != b.valid_from {
        return a.valid_from > b.valid_from;
    }
    a.id > b.id
}

/// 纯裁决：候选 `candidate` 与 `existing` 在 `candidate.valid_from` 时刻的冲突。
///
/// 不修改任何输入；`apply` 在此结果上执行变更。
pub fn resolve(existing: &[Fact], candidate: &Fact) -> ConflictOutcome {
    let at = candidate.valid_from;
    let scope = candidate.scope();
    let active: Vec<&Fact> = existing
        .iter()
        .filter(|f| f.is_active_at(at) && f.scope() == scope)
        .collect();

    // 1) 完全重复：同 scope 同 object 仍活跃 → 不插入，不覆盖。
    if let Some(dup) = active
        .iter()
        .find(|f| normalize_part(&f.object) == normalize_part(&candidate.object))
    {
        return ConflictOutcome {
            kind: ConflictKind::Duplicate,
            winner: Some(dup.id),
            superseded: Vec::new(),
            inserted: None,
            reason: format!("重复事实：同 scope 同宾语，已有 id={} 仍有效", dup.id),
        };
    }

    // 2) 无冲突：独立插入。
    if active.is_empty() {
        return ConflictOutcome {
            kind: ConflictKind::Independent,
            winner: Some(candidate.id),
            superseded: Vec::new(),
            inserted: Some(candidate.id),
            reason: "无同 scope 的活跃事实，独立插入".to_string(),
        };
    }

    // 3) 有冲突：先找已有条目中的最强者，再与候选比。
    let mut best_existing = active[0];
    for f in &active[1..] {
        if stronger(f, best_existing) {
            best_existing = f;
        }
    }
    if stronger(candidate, best_existing) {
        let superseded: Vec<u64> = active.iter().map(|f| f.id).collect();
        ConflictOutcome {
            kind: ConflictKind::Supersede,
            winner: Some(candidate.id),
            superseded,
            inserted: Some(candidate.id),
            reason: format!(
                "候选更强（置信度 {:.3} / 证据 {} 条 / 生效 {}），关闭 {} 条旧事实",
                candidate.normalized_confidence(),
                candidate.evidence.len(),
                candidate.valid_from,
                active.len()
            ),
        }
    } else {
        let superseded: Vec<u64> = active
            .iter()
            .filter(|f| f.id != best_existing.id)
            .map(|f| f.id)
            .collect();
        ConflictOutcome {
            kind: ConflictKind::Supersede,
            winner: Some(best_existing.id),
            superseded,
            inserted: None,
            reason: format!(
                "候选落败：已有 id={} 更强（置信度 {:.3} / 证据 {} 条），候选不插入",
                best_existing.id,
                best_existing.normalized_confidence(),
                best_existing.evidence.len()
            ),
        }
    }
}

/// 裁决并落地：必要时关闭旧事实、插入候选。
///
/// 关闭语义：旧事实 `valid_to = candidate.valid_from`（不含），
/// `superseded_by = 胜者 id`。**永不删除**。
pub fn apply(facts: &mut Vec<Fact>, candidate: Fact) -> ConflictOutcome {
    let outcome = resolve(facts, &candidate);
    match outcome.kind {
        ConflictKind::Independent => {
            facts.push(candidate);
        }
        ConflictKind::Duplicate => {}
        ConflictKind::Supersede => {
            if outcome.inserted == Some(candidate.id) {
                let close_at = candidate.valid_from;
                for id in &outcome.superseded {
                    if let Some(old) = facts.iter_mut().find(|f| f.id == *id) {
                        old.valid_to = Some(close_at);
                        old.superseded_by = Some(candidate.id);
                    }
                }
                facts.push(candidate);
            } else if let Some(winner_id) = outcome.winner {
                let close_at = candidate.valid_from;
                for id in &outcome.superseded {
                    if let Some(old) = facts.iter_mut().find(|f| f.id == *id) {
                        old.valid_to = Some(close_at);
                        old.superseded_by = Some(winner_id);
                    }
                }
            }
        }
    }
    outcome
}

/// 在 `at` 时刻仍然有效的事实（按 id 升序，稳定）。
pub fn active_at(facts: &[Fact], at: i64) -> Vec<&Fact> {
    let mut out: Vec<&Fact> = facts.iter().filter(|f| f.is_active_at(at)).collect();
    out.sort_by_key(|f| f.id);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fact(id: u64, object: &str, at: i64, confidence: f64) -> Fact {
        Fact::new(id, "project", "database", object, at, confidence)
    }

    #[test]
    fn empty_ledger_inserts_candidate_as_independent() {
        let mut facts = Vec::new();
        let out = apply(&mut facts, fact(1, "SQLite", 100, 0.8));
        assert_eq!(out.kind, ConflictKind::Independent);
        assert_eq!(out.inserted, Some(1));
        assert_eq!(facts.len(), 1);
        assert!(facts[0].is_active_at(100));
    }

    #[test]
    fn exact_duplicate_is_not_inserted_twice() {
        let mut facts = Vec::new();
        apply(&mut facts, fact(1, "SQLite", 100, 0.8));
        let out = apply(&mut facts, fact(2, "SQLite", 200, 0.9));
        assert_eq!(out.kind, ConflictKind::Duplicate);
        assert_eq!(out.inserted, None);
        assert_eq!(facts.len(), 1, "重复事实不得膨胀台账");
    }

    #[test]
    fn higher_confidence_candidate_closes_old_fact_not_deletes_it() {
        let mut facts = Vec::new();
        apply(&mut facts, fact(1, "SQLite", 100, 0.5));
        let out = apply(&mut facts, fact(2, "Postgres", 200, 0.9));
        assert_eq!(out.kind, ConflictKind::Supersede);
        assert_eq!(out.inserted, Some(2));
        assert_eq!(facts.len(), 2, "旧事实必须留痕，不得删除");
        let old = &facts[0];
        assert_eq!(old.valid_to, Some(200));
        assert_eq!(old.superseded_by, Some(2));
        assert!(!old.is_active_at(200), "valid_to 是开区间");
        assert_eq!(active_at(&facts, 200).len(), 1);
        assert_eq!(active_at(&facts, 200)[0].id, 2);
    }

    #[test]
    fn lower_confidence_candidate_is_rejected_without_mutation() {
        let mut facts = Vec::new();
        apply(&mut facts, fact(1, "SQLite", 100, 0.9));
        let out = apply(&mut facts, fact(2, "Postgres", 200, 0.4));
        assert_eq!(out.kind, ConflictKind::Supersede);
        assert_eq!(out.inserted, None, "低置信候选不得覆盖高置信事实");
        assert_eq!(out.winner, Some(1));
        assert_eq!(facts.len(), 1);
        assert!(facts[0].is_active_at(200));
    }

    #[test]
    fn equal_confidence_more_evidence_wins() {
        let mut facts = Vec::new();
        let old = fact(1, "SQLite", 100, 0.8)
            .with_evidence("user", "就用 SQLite", 100)
            .with_evidence("test", "sqlite 测试通过", 110);
        apply(&mut facts, old);
        let candidate =
            fact(2, "Postgres", 200, 0.8).with_evidence("assistant", "也许 Postgres 更好", 200);
        let out = apply(&mut facts, candidate);
        assert_eq!(out.inserted, None, "证据更少的新事实不得仅凭新就覆盖");
        assert_eq!(out.winner, Some(1));
    }

    #[test]
    fn equal_evidence_newer_valid_from_wins() {
        let mut facts = Vec::new();
        apply(
            &mut facts,
            fact(1, "SQLite", 100, 0.8).with_evidence("user", "用 SQLite", 100),
        );
        let out = apply(
            &mut facts,
            fact(2, "Postgres", 200, 0.8).with_evidence("user", "改用 Postgres", 200),
        );
        assert_eq!(out.inserted, Some(2));
        assert_eq!(facts[0].valid_to, Some(200));
    }

    #[test]
    fn complete_tie_falls_back_to_larger_id() {
        let mut facts = Vec::new();
        apply(
            &mut facts,
            fact(1, "SQLite", 100, 0.8).with_evidence("user", "用 SQLite", 100),
        );
        let out = apply(
            &mut facts,
            fact(3, "Postgres", 100, 0.8).with_evidence("user", "改用 Postgres", 100),
        );
        assert_eq!(
            out.inserted,
            Some(3),
            "完全同分时以写入 id 作稳定 tie-break"
        );
    }

    #[test]
    fn active_at_uses_half_open_interval() {
        let f = Fact {
            valid_to: Some(200),
            ..fact(1, "SQLite", 100, 0.8)
        };
        assert!(!f.is_active_at(99), "valid_from 之前无效");
        assert!(f.is_active_at(100), "valid_from 含");
        assert!(f.is_active_at(199));
        assert!(!f.is_active_at(200), "valid_to 不含");
    }

    #[test]
    fn scope_normalization_is_case_and_whitespace_insensitive() {
        let a = Fact::new(1, "  Project ", "Database", "SQLite", 100, 0.8);
        let b = Fact::new(2, "project", "database ", "Postgres", 200, 0.9);
        assert_eq!(a.scope(), b.scope());
    }

    #[test]
    fn different_predicate_is_independent_not_conflict() {
        let mut facts = Vec::new();
        apply(
            &mut facts,
            Fact::new(1, "project", "language", "Rust", 100, 0.9),
        );
        let out = apply(
            &mut facts,
            Fact::new(2, "project", "database", "SQLite", 200, 0.9),
        );
        assert_eq!(out.kind, ConflictKind::Independent);
        assert_eq!(facts.len(), 2);
        assert_eq!(active_at(&facts, 200).len(), 2);
    }

    #[test]
    fn chain_of_supersedes_leaves_only_latest_active() {
        let mut facts = Vec::new();
        apply(&mut facts, fact(1, "SQLite", 100, 0.8));
        apply(&mut facts, fact(2, "MySQL", 200, 0.85));
        apply(&mut facts, fact(3, "Postgres", 300, 0.9));
        assert_eq!(facts.len(), 3);
        let active = active_at(&facts, 300);
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].id, 3);
        assert_eq!(facts[0].superseded_by, Some(2));
        assert_eq!(facts[1].superseded_by, Some(3));
        assert!(facts[2].superseded_by.is_none());
    }

    #[test]
    fn nan_confidence_is_treated_as_zero() {
        let f = fact(1, "SQLite", 100, f64::NAN);
        assert_eq!(f.normalized_confidence(), 0.0);
        assert_eq!(f.confidence, 0.0, "构造时就应钳制，避免 NaN 进序列化");
    }
}
