//! 编译式 Wiki 的 Knowledge Card 层（L0 证据 → L1 编译页 → L2 图谱 → L3 索引 → L4 技能）。
//!
//! 对标 `docs/prd/2026-11-23-workspace-shell-three-modes.md` §5：
//! - **L1 编译页**即 Knowledge Card：写入时已完成综合、去重、矛盾与交叉引用，
//!   查询时读「当前理解」而不是从零推导；
//! - 字段契约来自 §5.4：`id`、`title`、`scope`、`claims[]`、`evidence[]`、
//!   `supersedes`、`updated_at`、`confidence`；
//! - **显式 supersede**：取代不覆盖 —— 旧卡保留供审计，新卡指向旧卡；
//! - **Lint**：断链、重复实体（标题）、无证据断言、过期页、矛盾 claims、
//!   孤立页、未引用产物七类结构性检查。
//!
//! 本模块只负责**结构与裁决**（纯函数、确定性、可单测）；落盘沿用
//! `memory::PageStore` 的知识页存储，检索层（L3）由 `kb::hybrid` 承接。

use std::collections::{HashMap, HashSet};

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

/// 知识体系五层（PRD §5.1 的 L0–L4 约定枚举化，防止调用方拿字符串瞎写）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KnowledgeLayer {
    /// L0 证据：原始对话、文件、网页、截图、任务日志（追加，不改写）
    Evidence,
    /// L1 编译页：Knowledge Card（Agent 编译、显式 supersede）
    CompiledPage,
    /// L2 图谱：实体、关系、时间、来源（`kb::graph`）
    Graph,
    /// L3 索引：FTS5/BM25 + 向量 + 元数据（`kb::store` + `kb::hybrid`）
    RetrievalIndex,
    /// L4 技能：可复用流程、检查表、脚本（评测后晋级）
    Skill,
}

impl KnowledgeLayer {
    pub fn label(&self) -> &'static str {
        match self {
            KnowledgeLayer::Evidence => "L0-evidence",
            KnowledgeLayer::CompiledPage => "L1-compiled-page",
            KnowledgeLayer::Graph => "L2-graph",
            KnowledgeLayer::RetrievalIndex => "L3-retrieval-index",
            KnowledgeLayer::Skill => "L4-skill",
        }
    }
}

/// L1 编译页：一张 Knowledge Card。
///
/// `updated_at` 为毫秒时间戳（与 `memory::cache::now_ms` 同口径）；
/// `confidence` 取 0.0–1.0，超出区间按裁剪后的值落盘（lint 不因此报错）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KnowledgeCard {
    pub id: String,
    pub title: String,
    /// 适用范围（人物 / 项目 / 决策 / 概念 / 坑），同 scope 才参与矛盾判定。
    pub scope: String,
    /// 本卡断言的「当前理解」，每条一句话。
    pub claims: Vec<String>,
    /// 支撑 claims 的 L0 证据引用，约定形如 `path#locator`（例：`docs/x.md#§5.4`）。
    pub evidence: Vec<String>,
    /// 本卡取代的旧卡 id（显式 supersede 链的入边）。
    pub supersedes: Option<String>,
    /// 取代本卡的新卡 id（链的出边；被取代卡不再参与召回与矛盾判定）。
    pub superseded_by: Option<String>,
    pub updated_at: u64,
    pub confidence: f64,
    /// `deterministic`（原文摘录）或 `cloud_model:<model>`（模型综合）。
    #[serde(default = "default_compiled_by")]
    pub compiled_by: String,
    /// `structural_only`：只验证了 citation 存在与归属，尚未做语义蕴含/人工核验。
    #[serde(default = "default_verification")]
    pub verification: String,
    /// K1 证据锚点：每条 claim 可点回原文的稳定地址，约定形如
    /// `kb://<doc_id>/chunk/<index>`（由 `kb::store::chunk_citation` 生成）。
    ///
    /// 与 `evidence` 的分工：`evidence` 是作者写的 `path#locator` 引用（给人看、可读），
    /// `anchors` 是编译期从知识库取回的**可寻址**地址（给程序用、可回查）。
    /// 旧卡没有这个字段，反序列化时默认为空——空不报错，但 lint 会标为未锚定。
    #[serde(default)]
    pub anchors: Vec<String>,
    /// 本卡已知的、与其他卡的显式矛盾记录。lint 的 `ContradictoryClaims`
    /// 只能发现同 scope 下 `key = value` 形式的冲突；跨 scope 或语义层面的矛盾
    /// 由编译期写进这里，供召回时如实告知「这两条互相打架」。
    #[serde(default)]
    pub contradictions: Vec<Contradiction>,
}

/// 一条显式矛盾记录：本卡与 `card_id` 在 `key` 上给出不同理解。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contradiction {
    /// 与本卡冲突的另一张卡的 id。
    pub card_id: String,
    /// 冲突键（与 `conflict_key()` 的 `key = value` 约定同口径）。
    pub key: String,
    /// 本卡的值。
    pub our_value: String,
    /// 对方的值（缺失表示只知道「不一致」，不知道对方具体说了什么）。
    #[serde(default)]
    pub their_value: Option<String>,
    /// 为什么判为矛盾 / 怎么处置（面向作者，可直接贴回编译回路）。
    #[serde(default)]
    pub note: String,
}

fn default_compiled_by() -> String {
    "unknown_legacy".to_string()
}

/// K1 锚点的地址前缀。与 `kb::store::chunk_citation` 的 `kb://{doc_id}/chunk/{index}`
/// 同口径；这里只做格式校验，不解析 doc_id / index（那是 store 的职责）。
const KB_ANCHOR_PREFIX: &str = "kb://";

fn default_verification() -> String {
    "structural_only".to_string()
}

impl KnowledgeCard {
    pub fn new(id: impl Into<String>, title: impl Into<String>, scope: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            scope: scope.into(),
            claims: Vec::new(),
            evidence: Vec::new(),
            supersedes: None,
            superseded_by: None,
            updated_at: 0,
            confidence: 0.5,
            compiled_by: default_compiled_by(),
            verification: default_verification(),
            anchors: Vec::new(),
            contradictions: Vec::new(),
        }
    }

    /// K1 锚点是否齐备：有 claims 却没有一条可寻址锚点时，召回结果无法点回原文。
    pub fn has_anchors(&self) -> bool {
        !self.anchors.is_empty()
    }

    pub fn is_active(&self) -> bool {
        self.superseded_by.is_none()
    }

    /// 从 claim 文本里解析 `key = value` 冲突键（与 tiered 冲突裁决同一约定）。
    /// 只认「实词 = 值」的最简形式；没有等号就没有可判定的矛盾键。
    fn conflict_key(&self) -> Option<(String, String)> {
        self.claims.iter().find_map(|claim| {
            let (key, value) = claim.split_once('=')?;
            let key = key.trim();
            let value = value.trim();
            if key.is_empty() || value.is_empty() {
                None
            } else {
                Some((key.to_string(), value.to_string()))
            }
        })
    }
}

/// Lint 问题类别（PRD §5.4 的七类，中文语义名 → 枚举）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LintKind {
    /// 断链：supersedes / superseded_by 指向不存在的卡。
    BrokenLink,
    /// 重复实体：同标题的活跃卡多于一张。
    DuplicateTitle,
    /// 无证据断言：有 claims 但 evidence 为空。
    ClaimWithoutEvidence,
    /// 过期页：活跃卡超过 `stale_after_ms` 未更新且未被取代。
    StalePage,
    /// 矛盾 claims：同 scope 的两张活跃卡对同一 `key` 给出不同 `value`。
    ContradictoryClaims,
    /// 孤立页：与任何卡都无 supersede 关联、scope 也不与任何卡共享的活跃卡。
    OrphanPage,
    /// 未引用产物：evidence 引用缺 `#locator`，取回时无法定位到证据位置。
    UnanchoredEvidence,
}

impl LintKind {
    pub fn label(&self) -> &'static str {
        match self {
            LintKind::BrokenLink => "断链",
            LintKind::DuplicateTitle => "重复实体",
            LintKind::ClaimWithoutEvidence => "无证据断言",
            LintKind::StalePage => "过期页",
            LintKind::ContradictoryClaims => "矛盾 claims",
            LintKind::OrphanPage => "孤立页",
            LintKind::UnanchoredEvidence => "未引用产物",
        }
    }
}

/// 一条 lint 结论：哪张卡、哪类问题、为什么（detail 面向作者，可直接贴回编译回路）。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LintIssue {
    pub card_id: String,
    pub kind: LintKind,
    pub detail: String,
}

/// 对一批卡做七类结构性 lint。
///
/// 确定性：输出按 (card_id, kind 判定顺序, detail) 排序；`now_ms` 由调用方注入
/// （同输入同 `now_ms` 逐字节一致，与 repo wiki 的时钟纪律一致）。
/// 边界说明：这是**结构层**检查 —— 语义正确性（claim 是否为真）不属于 lint 能力。
pub fn lint_cards(cards: &[KnowledgeCard], now_ms: u64, stale_after_ms: u64) -> Vec<LintIssue> {
    let by_id: HashMap<&str, &KnowledgeCard> = cards.iter().map(|c| (c.id.as_str(), c)).collect();
    let mut issues: Vec<LintIssue> = Vec::new();

    // 断链 + 未引用产物 + 无证据断言：单卡即可判定。
    for card in cards {
        for linked in [card.supersedes.as_deref(), card.superseded_by.as_deref()]
            .into_iter()
            .flatten()
        {
            if !by_id.contains_key(linked) {
                issues.push(LintIssue {
                    card_id: card.id.clone(),
                    kind: LintKind::BrokenLink,
                    detail: format!("指向的卡「{linked}」不存在于本批卡中"),
                });
            }
        }
        if !card.claims.is_empty() && card.evidence.is_empty() {
            issues.push(LintIssue {
                card_id: card.id.clone(),
                kind: LintKind::ClaimWithoutEvidence,
                detail: format!("{} 条 claim 没有任何 evidence 支撑", card.claims.len()),
            });
        }
        for ref_ in &card.evidence {
            if !ref_.contains('#') {
                issues.push(LintIssue {
                    card_id: card.id.clone(),
                    kind: LintKind::UnanchoredEvidence,
                    detail: format!("证据引用「{ref_}」缺 #locator，取回时无法定位"),
                });
            }
        }
        // K1 锚点：不是 `kb://` 形式的地址取回时无从回查，按未引用产物处理。
        for anchor in &card.anchors {
            if !anchor.starts_with(KB_ANCHOR_PREFIX) {
                issues.push(LintIssue {
                    card_id: card.id.clone(),
                    kind: LintKind::UnanchoredEvidence,
                    detail: format!(
                        "锚点「{anchor}」不是 {KB_ANCHOR_PREFIX} 形式，取回时无法点回原文"
                    ),
                });
            }
        }
        // 显式矛盾记录指向的卡必须在本批里，否则读者会追一条不存在的冲突。
        for contradiction in &card.contradictions {
            if !by_id.contains_key(contradiction.card_id.as_str()) {
                issues.push(LintIssue {
                    card_id: card.id.clone(),
                    kind: LintKind::BrokenLink,
                    detail: format!(
                        "矛盾记录指向的卡「{}」不存在于本批卡中",
                        contradiction.card_id
                    ),
                });
            }
        }
    }

    // 重复实体：同标题的活跃卡（被取代卡只留审计，不算重复）。
    let mut seen_titles: HashMap<String, String> = HashMap::new();
    let mut active: Vec<&KnowledgeCard> = cards.iter().filter(|c| c.is_active()).collect();
    active.sort_by(|a, b| a.id.cmp(&b.id));
    for card in active.iter() {
        let title = card.title.trim().to_string();
        match seen_titles.get(&title) {
            Some(first_id) => issues.push(LintIssue {
                card_id: card.id.clone(),
                kind: LintKind::DuplicateTitle,
                detail: format!("与活跃卡「{first_id}」标题重复：{title}"),
            }),
            None => {
                seen_titles.insert(title, card.id.clone());
            }
        }
    }

    // 过期页：活跃卡超过 stale_after_ms 未更新。
    for card in cards.iter().filter(|c| c.is_active()) {
        if stale_after_ms > 0
            && card.updated_at > 0
            && now_ms.saturating_sub(card.updated_at) > stale_after_ms
        {
            issues.push(LintIssue {
                card_id: card.id.clone(),
                kind: LintKind::StalePage,
                detail: format!(
                    "已 {} ms 未更新且未被取代（阈值 {stale_after_ms} ms）",
                    now_ms - card.updated_at
                ),
            });
        }
    }

    // 矛盾 claims：同 scope 的两张活跃卡对同一 key 给出不同 value。
    // 口径与 tiered 冲突裁决一致：`key = value`；每个 (scope, key) 只报一次，确定性输出。
    let mut claimed: HashMap<(String, String), &KnowledgeCard> = HashMap::new();
    let mut reported_conflicts: HashSet<(String, String)> = HashSet::new();
    for card in active.iter() {
        if let Some((key, value)) = card.conflict_key() {
            let scope_key = (card.scope.trim().to_string(), key.clone());
            match claimed.get(&scope_key) {
                Some(first)
                    if first.conflict_key().map(|(_, v)| v) != Some(value.clone())
                        && reported_conflicts.insert(scope_key.clone()) =>
                {
                    for offender in [first, card] {
                        issues.push(LintIssue {
                            card_id: offender.id.clone(),
                            kind: LintKind::ContradictoryClaims,
                            detail: format!(
                                "scope「{}」下同一 key「{key}」与另一活跃卡给出不同值",
                                offender.scope.trim()
                            ),
                        });
                    }
                }
                Some(_) => {}
                None => {
                    claimed.insert(scope_key, card);
                }
            }
        }
    }

    // 孤立页：无 supersede 关联、scope 也不与任何卡共享的活跃卡。
    let shared_scopes: HashSet<String> = cards
        .iter()
        .map(|c| c.scope.trim().to_string())
        .filter(|s| cards.iter().filter(|c| c.scope.trim() == *s).count() > 1)
        .collect();
    for card in cards.iter().filter(|c| c.is_active()) {
        let linked = card.supersedes.is_some()
            || card.superseded_by.is_some()
            || cards
                .iter()
                .any(|c| c.supersedes.as_deref() == Some(card.id.as_str()));
        if !linked && !shared_scopes.contains(card.scope.trim()) && cards.len() > 1 {
            issues.push(LintIssue {
                card_id: card.id.clone(),
                kind: LintKind::OrphanPage,
                detail: format!(
                    "scope「{}」不与任何卡共享，也没有 supersede 关联",
                    card.scope.trim()
                ),
            });
        }
    }

    issues.sort_by(|a, b| {
        a.card_id
            .cmp(&b.card_id)
            .then_with(|| a.detail.cmp(&b.detail))
    });
    issues
}

/// 显式 supersede：新卡取代旧卡，旧卡保留供审计（取代不覆盖）。
///
/// 规则：
/// 1. 旧卡必须存在且**活跃**（已被取代的卡不能再被取代，必须先取代现役卡）；
/// 2. 新卡 id 必须全局唯一且不等于旧卡 id；
/// 3. 成功后 `new.supersedes = old.id`、`old.superseded_by = new.id`，
///    双方 `updated_at` 都写成 `at_ms`（调用方注入时钟，同输入同结果）。
pub fn supersede(
    cards: &mut Vec<KnowledgeCard>,
    old_id: &str,
    mut replacement: KnowledgeCard,
    at_ms: u64,
) -> Result<KnowledgeCard> {
    if replacement.id == old_id {
        bail!("新卡 id 不能与被取代卡相同：{old_id}");
    }
    if cards.iter().any(|c| c.id == replacement.id) {
        bail!("新卡 id 已存在：{}", replacement.id);
    }
    let old = cards
        .iter_mut()
        .find(|c| c.id == old_id)
        .ok_or_else(|| anyhow::anyhow!("被取代卡不存在：{old_id}"))?;
    if !old.is_active() {
        bail!(
            "被取代卡 {old_id} 已被「{}」取代；请取代现役卡而不是历史卡",
            old.superseded_by.as_deref().unwrap_or("?")
        );
    }
    old.superseded_by = Some(replacement.id.clone());
    old.updated_at = at_ms;
    replacement.supersedes = Some(old_id.to_string());
    replacement.updated_at = at_ms;
    cards.push(replacement.clone());
    Ok(replacement)
}

/// 渲染为 L1 编译页 Markdown（确定性：同卡逐字节一致）。
///
/// 该格式同时是 webui 端 Knowledge Card lint 的解析约定（`## Claims` /
/// `## Evidence` 小节 + `supersedes:` 行），两侧由同一份结构导出，不靠注释对齐。
pub fn render_markdown(card: &KnowledgeCard) -> String {
    let mut out = String::new();
    out.push_str(&format!("# {}\n\n", card.title));
    out.push_str(&format!("- scope: {}\n", card.scope));
    out.push_str(&format!("- confidence: {:.2}\n", card.confidence));
    out.push_str(&format!("- updated_at: {}\n", card.updated_at));
    out.push_str(&format!(
        "- supersedes: {}\n",
        card.supersedes.as_deref().unwrap_or("none")
    ));
    out.push_str("\n## Claims\n\n");
    if card.claims.is_empty() {
        out.push_str("（暂无断言）\n");
    } else {
        for claim in &card.claims {
            out.push_str(&format!("- {claim}\n"));
        }
    }
    out.push_str("\n## Evidence\n\n");
    if card.evidence.is_empty() {
        out.push_str("（暂无证据）\n");
    } else {
        for ev in &card.evidence {
            out.push_str(&format!("- {ev}\n"));
        }
    }
    // 下面两个小节追加在末尾：webui 端解析只依赖 `## Claims` / `## Evidence` 与
    // `supersedes:` 行，追加不破坏既有解析约定。
    out.push_str("\n## Anchors\n\n");
    if card.anchors.is_empty() {
        out.push_str("（暂无锚点）\n");
    } else {
        for anchor in &card.anchors {
            out.push_str(&format!("- {anchor}\n"));
        }
    }
    out.push_str("\n## Contradictions\n\n");
    if card.contradictions.is_empty() {
        out.push_str("（暂无显式矛盾）\n");
    } else {
        for c in &card.contradictions {
            out.push_str(&format!(
                "- 与卡「{}」在 key「{}」上冲突：本卡「{}」，对方「{}」。{}\n",
                c.card_id,
                c.key,
                c.our_value,
                c.their_value.as_deref().unwrap_or("未记录"),
                c.note
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(id: &str, title: &str, scope: &str) -> KnowledgeCard {
        let mut c = KnowledgeCard::new(id, title, scope);
        c.updated_at = 1_000;
        c
    }

    #[test]
    fn anchors_must_be_kb_addresses_and_contradictions_must_point_at_real_cards() {
        let mut k1 = card("k1", "部署", "deploy");
        k1.claims = vec!["deploy_target = windows".to_string()];
        k1.evidence = vec!["docs/runbook.md#§2".to_string()];
        k1.anchors = vec!["kb://doc-a/chunk/3".to_string()];
        k1.contradictions = vec![Contradiction {
            card_id: "k2".to_string(),
            key: "deploy_target".to_string(),
            our_value: "windows".to_string(),
            their_value: Some("linux".to_string()),
            note: "跨 scope 冲突".to_string(),
        }];
        let k2 = card("k2", "发布", "release");
        let issues = lint_cards(&[k1.clone(), k2], 2_000, 0);
        assert!(
            !issues.iter().any(|i| i.kind == LintKind::BrokenLink),
            "k2 存在时矛盾记录不应报断链：{issues:?}"
        );
        assert!(
            !issues
                .iter()
                .any(|i| i.kind == LintKind::UnanchoredEvidence),
            "合法 kb:// 锚点不应报未引用产物：{issues:?}"
        );
        assert!(k1.has_anchors());

        // 锚点写成裸路径 → 取回时无法点回原文。
        let mut bad_anchor = k1.clone();
        bad_anchor.anchors = vec!["docs/runbook.md".to_string()];
        let issues = lint_cards(&[bad_anchor, card("k2", "发布", "release")], 2_000, 0);
        assert!(
            issues
                .iter()
                .any(|i| i.kind == LintKind::UnanchoredEvidence),
            "非 kb:// 锚点必须被标为未引用产物：{issues:?}"
        );

        // 矛盾记录指向不存在的卡 → 读者会追一条不存在的冲突。
        let mut dangling = k1.clone();
        dangling.contradictions[0].card_id = "ghost".to_string();
        let issues = lint_cards(&[dangling, card("k2", "发布", "release")], 2_000, 0);
        assert!(
            issues.iter().any(|i| i.kind == LintKind::BrokenLink),
            "指向不存在卡的矛盾记录必须报断链：{issues:?}"
        );
    }

    #[test]
    fn legacy_cards_without_the_new_fields_still_deserialize() {
        // 落盘的旧卡没有 anchors / contradictions；缺字段不能反序列化失败。
        let legacy = serde_json::json!({
            "id": "old",
            "title": "旧卡",
            "scope": "deploy",
            "claims": ["deploy_target = windows"],
            "evidence": ["docs/runbook.md#§2"],
            "supersedes": null,
            "superseded_by": null,
            "updated_at": 1_000u64,
            "confidence": 0.5,
        });
        let parsed: KnowledgeCard = serde_json::from_value(legacy).expect("旧卡必须能反序列化");
        assert!(parsed.anchors.is_empty());
        assert!(parsed.contradictions.is_empty());
        assert!(!parsed.has_anchors());
    }

    #[test]
    fn markdown_renders_anchor_and_contradiction_sections() {
        let mut k = card("k1", "部署", "deploy");
        k.anchors = vec!["kb://doc-a/chunk/3".to_string()];
        k.contradictions = vec![Contradiction {
            card_id: "k2".to_string(),
            key: "deploy_target".to_string(),
            our_value: "windows".to_string(),
            their_value: None,
            note: "待裁决".to_string(),
        }];
        let md = render_markdown(&k);
        assert!(md.contains("## Anchors"), "{md}");
        assert!(md.contains("kb://doc-a/chunk/3"), "{md}");
        assert!(md.contains("## Contradictions"), "{md}");
        assert!(md.contains("未记录"), "缺失的对方值必须如实标出：{md}");
    }

    #[test]
    fn supersede_links_both_sides_and_keeps_the_old_card_for_audit() {
        let mut cards = vec![card("k1", "旧理解", "deploy")];
        let now = 2_000;
        let mut new = card("k2", "新理解", "deploy");
        new.claims = vec!["deploy_target = linux".to_string()];
        new.evidence = vec!["docs/runbook.md#§2".to_string()];
        let stored = supersede(&mut cards, "k1", new, now).expect("取代成功");
        assert_eq!(stored.supersedes.as_deref(), Some("k1"));
        assert_eq!(stored.updated_at, now);
        assert_eq!(cards.len(), 2, "旧卡保留供审计");
        assert_eq!(cards[0].superseded_by.as_deref(), Some("k2"));
        assert_eq!(cards[0].updated_at, now);
    }

    #[test]
    fn supersede_rejects_replacing_an_already_superseded_card() {
        let mut cards = vec![card("k1", "第一代", "deploy")];
        let new = card("k2", "第二代", "deploy");
        supersede(&mut cards, "k1", new, 2_000).expect("第一次取代");
        let third = card("k3", "第三代", "deploy");
        let error = supersede(&mut cards, "k1", third, 3_000).expect_err("历史卡不能再被取代");
        assert!(error.to_string().contains("现役卡"), "{error}");
    }

    #[test]
    fn supersede_rejects_duplicate_ids() {
        // 撞 id 用例：新卡 id 与**另一张并存卡**重复（非被取代卡本身，
        // 那条守卫更靠前，由「不能与被取代卡相同」分支负责）。
        let mut cards = vec![card("k1", "旧", "deploy"), card("k2", "并存", "deploy")];
        let dup = card("k1", "撞 id", "deploy");
        let error = supersede(&mut cards, "k2", dup, 2_000).expect_err("id 必须唯一");
        assert!(error.to_string().contains("已存在"), "{error}");
    }

    #[test]
    fn lint_flags_all_seven_structural_defects() {
        let mut k1 = card("k1", "部署", "deploy");
        k1.claims = vec!["deploy_target = windows".to_string()];
        k1.evidence = vec!["docs/runbook.md#§2".to_string()];
        k1.supersedes = Some("ghost".to_string()); // 断链

        let mut k2 = card("k2", "部署", "deploy"); // 重复标题
        k2.claims = vec!["deploy_target = linux".to_string()]; // 矛盾 claims（同 scope 同 key 不同值）

        let mut k3 = card("k3", "检索", "retrieval");
        k3.claims = vec!["hybrid uses RRF fusion".to_string()]; // 无证据断言
        k3.evidence = vec!["docs/kb.md".to_string()]; // 未引用产物（缺 #locator）
        k3.updated_at = 0; // 过期页（now 远大于 0 + 阈值）

        let mut k4 = card("k4", "孤立", "island");
        k4.claims = vec!["note without equals sign".to_string()];
        k4.evidence = vec!["a.md#x".to_string()];
        k4.updated_at = 1_000; // 新鲜，不撞过期
                               // 无 supersede、scope 无人共享 → 孤立页

        let cards = vec![k1, k2, k3, k4];
        let issues = lint_cards(&cards, 100_000, 10_000);
        let kinds: HashSet<LintKind> = issues.iter().map(|i| i.kind).collect();
        for expected in [
            LintKind::BrokenLink,
            LintKind::DuplicateTitle,
            LintKind::ClaimWithoutEvidence,
            LintKind::StalePage,
            LintKind::ContradictoryClaims,
            LintKind::OrphanPage,
            LintKind::UnanchoredEvidence,
        ] {
            assert!(
                kinds.contains(&expected),
                "缺 {}：{issues:?}",
                expected.label()
            );
        }
        // 断言报告里矛盾双方都被点名（同 scope 两张卡）
        let contradictory: Vec<&str> = issues
            .iter()
            .filter(|i| i.kind == LintKind::ContradictoryClaims)
            .map(|i| i.card_id.as_str())
            .collect();
        assert!(contradictory.contains(&"k1") && contradictory.contains(&"k2"));
    }

    #[test]
    fn lint_stays_quiet_on_a_healthy_linked_pair() {
        let mut k1 = card("k1", "旧", "deploy");
        k1.superseded_by = Some("k2".to_string());
        let mut k2 = card("k2", "新", "deploy");
        k2.supersedes = Some("k1".to_string());
        k2.claims = vec!["deploy_target = linux".to_string()];
        k2.evidence = vec!["docs/runbook.md#§2".to_string()];
        let issues = lint_cards(&[k1, k2], 2_000, 10_000);
        assert!(issues.is_empty(), "健康卡不应有 lint 结论：{issues:?}");
    }

    #[test]
    fn superseded_cards_do_not_count_as_duplicates_or_conflicts() {
        let mut k1 = card("k1", "同名", "deploy");
        k1.claims = vec!["deploy_target = windows".to_string()];
        k1.superseded_by = Some("k2".to_string());
        let mut k2 = card("k2", "同名", "deploy");
        k2.claims = vec!["deploy_target = linux".to_string()];
        k2.supersedes = Some("k1".to_string());
        k2.evidence = vec!["docs/x.md#1".to_string()];
        let issues = lint_cards(&[k1, k2], 2_000, 10_000);
        assert!(
            !issues.iter().any(|i| matches!(
                i.kind,
                LintKind::DuplicateTitle | LintKind::ContradictoryClaims
            )),
            "被取代卡不参与重复/矛盾判定：{issues:?}"
        );
    }

    #[test]
    fn markdown_render_is_deterministic_and_round_trip_friendly() {
        let mut c = card("k1", "缓存策略", "design");
        c.claims = vec!["cache = lru".to_string()];
        c.evidence = vec!["docs/perf.md#§3".to_string()];
        c.supersedes = Some("k0".to_string());
        let a = render_markdown(&c);
        let b = render_markdown(&c);
        assert_eq!(a, b, "同卡必须逐字节一致");
        assert!(a.contains("## Claims") && a.contains("- cache = lru"));
        assert!(a.contains("## Evidence") && a.contains("docs/perf.md#§3"));
        assert!(a.contains("- supersedes: k0"));
    }

    #[test]
    fn layer_labels_cover_l0_through_l4() {
        assert_eq!(KnowledgeLayer::Evidence.label(), "L0-evidence");
        assert_eq!(KnowledgeLayer::CompiledPage.label(), "L1-compiled-page");
        assert_eq!(KnowledgeLayer::Graph.label(), "L2-graph");
        assert_eq!(KnowledgeLayer::RetrievalIndex.label(), "L3-retrieval-index");
        assert_eq!(KnowledgeLayer::Skill.label(), "L4-skill");
    }
}
