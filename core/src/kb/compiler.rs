//! L1 知识卡编译：从真实证据生成可审计卡片，并校验模型输出。
//!
//! 确定性模式只做原文摘录与 citation 绑定，不调用模型；云端模式的输出必须经过
//! [`parse_cloud_card`] 的结构与来源校验。卡片不是新的事实源，原始 chunk 才是。

use anyhow::{bail, Result};
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::knowledge_card::KnowledgeCard;
use super::store::{chunk_citation, KnowledgeBase};

/// 确定性摘要的最大 claim 数：避免把整篇原文搬进卡片。
const MAX_DETERMINISTIC_CLAIMS: usize = 12;
const MAX_CLAIM_CHARS: usize = 500;

fn card_id(doc_id: &str, evidence_fingerprint: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(doc_id.as_bytes());
    hasher.update(b"\n");
    hasher.update(evidence_fingerprint.as_bytes());
    let digest = format!("{:x}", hasher.finalize());
    format!("kbc_{}", &digest[..24])
}

fn clipped(text: &str) -> String {
    let normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = normalized.chars();
    let value: String = chars.by_ref().take(MAX_CLAIM_CHARS).collect();
    if chars.next().is_some() {
        format!("{value}…")
    } else {
        value
    }
}

/// 从索引 chunk 生成逐段摘录卡。每个 claim 对应一个真实 citation + 内容哈希。
pub fn deterministic_card(kb: &KnowledgeBase, doc_id: &str, at_ms: u64) -> Result<KnowledgeCard> {
    let doc = kb
        .documents()
        .iter()
        .find(|doc| doc.doc_id == doc_id)
        .ok_or_else(|| anyhow::anyhow!("KB_DOC_NOT_FOUND: {doc_id}"))?;
    let mut claims = Vec::new();
    let mut evidence = Vec::new();
    let mut fingerprint = String::new();
    for (index, text) in doc.chunks.iter().enumerate() {
        let text = text.trim();
        if text.is_empty() || text.chars().count() < 8 {
            continue;
        }
        let citation = chunk_citation(doc_id, index);
        let Some(record) = kb.evidence(&citation) else {
            continue;
        };
        fingerprint.push_str(&record.content_sha256);
        fingerprint.push('\n');
        claims.push(clipped(text));
        // 哈希后缀让引用可检测「卡片生成后原文被重建/改写」。
        evidence.push(format!("{citation}#sha256={}", &record.content_sha256));
        if claims.len() >= MAX_DETERMINISTIC_CLAIMS {
            break;
        }
    }
    if claims.is_empty() {
        bail!("KB_CARD_NO_EVIDENCE: 文档没有可编译的非空证据块");
    }
    let id = card_id(doc_id, &fingerprint);
    let mut card = KnowledgeCard::new(
        id,
        format!("摘要 · {}", doc.title),
        format!("source:{doc_id}"),
    );
    card.claims = claims;
    card.evidence = evidence;
    card.updated_at = at_ms;
    card.confidence = 0.6;
    card.compiled_by = "deterministic".into();
    card.verification = "structural_only".into();
    Ok(card)
}

/// 校验云端模型输出。模型只能引用目标 doc 的现存 chunk；这里不验证语义是否被原文蕴含，
/// 因此发布状态仍是「待人工/后续核验」，不得标成 verified。
pub fn parse_cloud_card(
    raw: &str,
    kb: &KnowledgeBase,
    doc_id: &str,
    at_ms: u64,
) -> Result<KnowledgeCard> {
    let value: Value = serde_json::from_str(raw)
        .map_err(|_| anyhow::anyhow!("KB_CARD_MODEL_JSON_INVALID: 模型未返回合法 JSON"))?;
    let title = value
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    if title.is_empty() || title.chars().count() > 200 {
        bail!("KB_CARD_TITLE_INVALID: title 必须为 1–200 字");
    }
    let Some(claims) = value.get("claims").and_then(Value::as_array) else {
        bail!("KB_CARD_CLAIMS_INVALID: claims 必须是数组");
    };
    if claims.is_empty() || claims.len() > MAX_DETERMINISTIC_CLAIMS {
        bail!("KB_CARD_CLAIMS_INVALID: claims 数量必须为 1–12");
    }
    let mut clean_claims = Vec::new();
    let mut clean_evidence = Vec::new();
    let mut fingerprint = String::new();
    for claim in claims {
        let text = claim
            .get("text")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let citation = claim
            .get("citation")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        if text.is_empty() || text.chars().count() > MAX_CLAIM_CHARS {
            bail!("KB_CARD_CLAIM_INVALID: claim 正文为空或超过 500 字");
        }
        let Some(record) = kb.evidence(citation) else {
            bail!("KB_CARD_CITATION_INVALID: citation 不存在或已失效");
        };
        if record.doc_id != doc_id {
            bail!("KB_CARD_CITATION_FOREIGN: 模型引用了目标资料之外的文档");
        }
        fingerprint.push_str(&record.content_sha256);
        fingerprint.push('\n');
        clean_claims.push(text.to_string());
        clean_evidence.push(format!("{citation}#sha256={}", record.content_sha256));
    }
    let id = card_id(doc_id, &fingerprint);
    let mut card = KnowledgeCard::new(id, title, format!("source:{doc_id}"));
    card.claims = clean_claims;
    card.evidence = clean_evidence;
    card.updated_at = at_ms;
    // 结构校验不证明模型概括忠实于原文；保守置信度，界面必须显示「待核验」。
    card.confidence = 0.5;
    card.compiled_by = "cloud_model".into();
    card.verification = "structural_only".into();
    Ok(card)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kb::store::KnowledgeBase;

    const AT: u64 = 1_780_000_000_000;

    fn kb_with_doc() -> (KnowledgeBase, String) {
        let mut kb = KnowledgeBase::new();
        let doc = kb.add_document(
            "2026 产品纪要",
            "第一章。\n\nAgent 任务必须携带证据引用。\n\n知识库在四月发生了策略变化。",
        );
        (kb, doc)
    }

    #[test]
    fn deterministic_compile_is_idempotent_and_every_claim_has_evidence() {
        let (kb, doc) = kb_with_doc();
        let card = deterministic_card(&kb, &doc, AT).expect("compile");
        assert_eq!(card.scope, format!("source:{doc}"));
        assert_eq!(card.claims.len(), card.evidence.len());
        assert!(card.claims.len() >= 2);
        for evidence in &card.evidence {
            let citation = evidence.split('#').next().unwrap();
            let record = kb.evidence(citation).expect("valid citation");
            assert_eq!(record.doc_id, doc);
        }
        let again = deterministic_card(&kb, &doc, AT + 1).expect("same content");
        assert_eq!(again.id, card.id, "相同证据内容必须得到稳定 card id");
    }

    #[test]
    fn cloud_output_rejects_missing_and_foreign_citations() {
        let (mut kb, doc) = kb_with_doc();
        let foreign = kb.add_document("另一资料", "不属于目标文档的内容");
        let foreign_citation = format!("kb://{foreign}/chunk/0");
        let valid_citation = format!("kb://{doc}/chunk/1");

        let bad = serde_json::json!({
            "title": "伪造卡片",
            "claims": [{"text": "这条引用来自别的文档", "citation": foreign_citation}]
        })
        .to_string();
        let error = parse_cloud_card(&bad, &kb, &doc, AT).unwrap_err();
        assert!(
            error.to_string().contains("KB_CARD_CITATION_FOREIGN"),
            "{error}"
        );

        let missing = serde_json::json!({
            "title": "无证据",
            "claims": [{"text": "没有 citation", "citation": ""}]
        })
        .to_string();
        assert!(parse_cloud_card(&missing, &kb, &doc, AT).is_err());

        let valid = serde_json::json!({
            "title": "证据规则",
            "claims": [{"text": "Agent 任务必须携带证据引用。", "citation": valid_citation}]
        })
        .to_string();
        let card = parse_cloud_card(&valid, &kb, &doc, AT).expect("valid");
        assert_eq!(card.title, "证据规则");
        assert_eq!(card.claims.len(), 1);
        assert!(card.evidence[0].starts_with(&(valid_citation + "#sha256=")));
    }

    #[test]
    fn deleting_source_removes_only_its_derived_cards() {
        let (mut kb, doc) = kb_with_doc();
        let other = kb.add_document("其它资料", "另一段足够长且可编译的证据。");
        let card = deterministic_card(&kb, &doc, AT).unwrap();
        kb.publish_card(card, AT).unwrap();
        let other_card = deterministic_card(&kb, &other, AT).unwrap();
        kb.publish_card(other_card, AT).unwrap();
        assert_eq!(kb.cards().len(), 2);

        assert!(kb.delete_document(&doc));
        assert_eq!(kb.cards().len(), 1);
        assert_eq!(kb.cards()[0].scope, format!("source:{other}"));
    }

    #[test]
    fn publish_changed_compilation_supersedes_old_card() {
        let (mut kb, doc) = kb_with_doc();
        let first = deterministic_card(&kb, &doc, AT).unwrap();
        let (first, created) = kb.publish_card(first, AT).unwrap();
        assert!(created);
        let (same, created_again) = kb.publish_card(first.clone(), AT + 1).unwrap();
        assert!(!created_again);
        assert_eq!(same.id, first.id);

        let mut replacement = first.clone();
        replacement.id = "card_changed".into();
        replacement.claims = vec!["新的当前理解".into()];
        replacement.evidence = first.evidence[..1].to_vec();
        let (second, created) = kb.publish_card(replacement, AT + 2).unwrap();
        assert!(created);
        assert_eq!(second.supersedes.as_deref(), Some(first.id.as_str()));
        assert_eq!(kb.cards().len(), 2);
        assert_eq!(
            kb.cards()[0].superseded_by.as_deref(),
            Some(second.id.as_str())
        );

        let restored = KnowledgeBase::load_from_str_for_test(&kb.to_index_json());
        assert_eq!(restored.cards().len(), 2);
        assert_eq!(restored.cards()[0].superseded_by, Some(second.id));
    }
}
