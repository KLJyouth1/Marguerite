//! 知识图谱（KB 质量层 · Exclusive 能力 `kb.graph`）
//!
//! 在 BM25 关键词检索之外，构建实体-关系结构，支撑跨文档推理。
//! 离线启发式抽取（零 NLP 依赖、确定性、可单测）：
//! - 实体：大写开头的词序列（1–3 词）与引号短语；
//! - 关系：同块共现 → `CoOccurs` 加权边；句式 "X is a Y" / "X uses Y" 等 → 定型边。
//!
//! # LLM triple 抽取与 Personalized PageRank（2026-11-22 调研 §模式6）
//!
//! 对标 Graphiti/HippoRAG 2 的升级路径（**高难度项，分两步落地**）：
//! 1. **triple 抽取走插件接口** [`TripleExtractor`]：内置确定性实现
//!    [`PatternTripleExtractor`] 保证离线可用；真实 LLM 抽取实现同一 trait
//!    从网关侧注入，**不要**在 graph 模块内联网络调用或模型依赖。
//! 2. **[`KnowledgeGraph::personalized_pagerank`]（PPR）**：给定种子实体做
//!    幂迭代扩散，把「邻域扩展」从 1-hop 升级为全局相关性排序；
//!    固定迭代次数，同输入逐字节一致。

use std::collections::{HashMap, HashSet};

/// 关系类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RelationKind {
    CoOccurs,
    IsA,
    Uses,
    Implements,
    Provides,
    /// LLM triple 抽取产出的边（自由谓词，原始谓词保留在 [`KnowledgeGraph::triples_of`]）。
    Llm,
}

impl RelationKind {
    pub fn label(&self) -> &'static str {
        match self {
            RelationKind::CoOccurs => "co_occurs",
            RelationKind::IsA => "is_a",
            RelationKind::Uses => "uses",
            RelationKind::Implements => "implements",
            RelationKind::Provides => "provides",
            RelationKind::Llm => "llm",
        }
    }
}

/// 一条有向加权边。
#[derive(Debug, Clone)]
pub struct Edge {
    pub from: String,
    pub to: String,
    pub kind: RelationKind,
    pub weight: f64,
}

/// 内存知识图谱。
#[derive(Debug, Clone, Default)]
pub struct KnowledgeGraph {
    entities: HashSet<String>,
    edges: Vec<Edge>,
    doc_entities: HashMap<String, HashSet<String>>,
    /// 每篇文档抽到的定型关系：`remove_document` 据此重放剩余文档，避免留下悬空边。
    doc_relations: HashMap<String, Vec<(String, String, RelationKind)>>,
    /// 每篇文档经 [`TripleExtractor`] 抽到的 triple（含 LLM 产出的自由谓词）。
    doc_triples: HashMap<String, Vec<Triple>>,
}

/// 一条 (主语, 谓词, 宾语) 三元组。谓词是自由文本（如 "believes" / "supersedes"），
/// 不强行归入 [`RelationKind`] 的定型枚举。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Triple {
    pub subject: String,
    pub predicate: String,
    pub object: String,
    pub origin: TripleOrigin,
}

/// triple 的来源：确定性启发式，还是某个具名 LLM 抽取器。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TripleOrigin {
    Deterministic,
    /// 记录模型/抽取器名，审计「这条边是谁说的」。
    Llm(String),
}

impl TripleOrigin {
    pub fn label(&self) -> &str {
        match self {
            TripleOrigin::Deterministic => "pattern",
            TripleOrigin::Llm(name) => name,
        }
    }
}

/// LLM triple 抽取的插件接口（高难度项的注入点）。
///
/// 契约：实现方自己负责超时/降级/密钥治理；抽取失败返回空 `Vec` 并留日志，
/// **不得** panic 也不得阻塞调用方。graph 侧只认结果，不感知模型。
pub trait TripleExtractor {
    fn name(&self) -> &str;
    fn extract(&self, text: &str) -> Vec<Triple>;
}

/// 内置确定性抽取器：把现有定型关系（is_a / uses / implements / provides）
/// 映射为 triple，保证不接 LLM 时图谱升级路径依然离线可用。
#[derive(Debug, Clone, Copy, Default)]
pub struct PatternTripleExtractor;

impl TripleExtractor for PatternTripleExtractor {
    fn name(&self) -> &str {
        "pattern"
    }

    fn extract(&self, text: &str) -> Vec<Triple> {
        extract_relations(text)
            .into_iter()
            .map(|(subject, object, kind)| Triple {
                subject,
                predicate: kind.label().to_string(),
                object,
                origin: TripleOrigin::Deterministic,
            })
            .collect()
    }
}

const IGNORE_SUBJECTS: &[&str] = &[
    "The", "A", "An", "It", "This", "That", "These", "Those", "When", "Then", "If", "For", "In",
    "On", "At", "To", "Of", "As", "But", "Or", "And", "We", "They", "You", "He", "She", "I",
];

const OBJECT_STOPWORDS: &[&str] = &[
    "the", "a", "an", "and", "or", "but", "of", "to", "in", "on", "for", "with", "is", "are",
    "was", "were", "be", "been", "being", "it", "this", "that", "as", "at", "by", "from", "not",
    "no",
];

fn is_capitalized_word(w: &str) -> bool {
    match w.chars().next() {
        Some(c) => c.is_uppercase(),
        None => false,
    }
}

fn strip_trailing_nonword(s: &str) -> String {
    s.trim_end_matches(|c: char| !c.is_alphanumeric() && c != ' ')
        .trim()
        .to_string()
}

/// 抽取文本中的实体（大写词序列 / 引号短语），确定性、保序去重。
pub fn extract_entities(text: &str) -> Vec<String> {
    let mut entities: Vec<String> = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'"' {
            let mut j = i + 1;
            let mut s = String::new();
            while j < bytes.len() && bytes[j] != b'"' {
                s.push(bytes[j] as char);
                j += 1;
            }
            let s = s.trim().to_string();
            if s.len() >= 3 && s.chars().any(|c| c.is_alphabetic()) {
                entities.push(s);
            }
            i = j + 1;
        } else {
            i += 1;
        }
    }

    let words: Vec<&str> = text.split_whitespace().collect();
    let mut k = 0;
    while k < words.len() {
        if is_capitalized_word(words[k]) {
            let mut run: Vec<&str> = Vec::new();
            let mut m = k;
            while m < words.len() && is_capitalized_word(words[m]) && run.len() < 3 {
                run.push(words[m]);
                m += 1;
            }
            if run.len() == 1 && IGNORE_SUBJECTS.contains(&run[0]) {
                k = m;
                continue;
            }
            let ent = strip_trailing_nonword(&run.join(" "));
            if !ent.is_empty() && ent.chars().any(|c| c.is_alphabetic()) {
                entities.push(ent);
            }
            k = m;
        } else {
            k += 1;
        }
    }

    let mut seen = HashSet::new();
    entities.retain(|e| seen.insert(e.clone()));
    entities
}

/// 取某位置之前的实体主语（大写词序列，逆序扫描，剥离尾随忽略词）。
fn entity_at_left(text: &str, pos: usize) -> Option<String> {
    let left = &text[..pos];
    let words: Vec<&str> = left.split_whitespace().rev().collect();
    let mut run: Vec<&str> = Vec::new();
    for w in words {
        if is_capitalized_word(w) && run.len() < 3 {
            run.push(w);
        } else {
            break;
        }
    }
    while let Some(last) = run.last() {
        if IGNORE_SUBJECTS.contains(last) {
            run.pop();
        } else {
            break;
        }
    }
    if run.is_empty() {
        return None;
    }
    run.reverse();
    let ent = strip_trailing_nonword(&run.join(" "));
    if ent.chars().any(|c| c.is_alphabetic()) {
        Some(ent)
    } else {
        None
    }
}

/// 取某位置之后的宾语名词短语（1–3 词，允许小写，剥离尾随停用词）。
fn phrase_at_right(text: &str, pos: usize) -> Option<String> {
    let right = &text[pos..];
    let words: Vec<&str> = right.split_whitespace().collect();
    let mut run: Vec<String> = Vec::new();
    for w in words {
        let bare = w.trim_end_matches(|c: char| !c.is_alphanumeric());
        if bare.is_empty() || run.len() >= 3 {
            break;
        }
        run.push(bare.to_string());
    }
    while let Some(last) = run.last() {
        if OBJECT_STOPWORDS.contains(&last.to_lowercase().as_str()) || last.is_empty() {
            run.pop();
        } else {
            break;
        }
    }
    if run.is_empty() {
        return None;
    }
    let phrase = run.join(" ");
    if phrase.chars().any(|c| c.is_alphabetic()) {
        Some(phrase)
    } else {
        None
    }
}

/// 抽取文本中的定型关系（is_a / uses / implements / provides）。
pub fn extract_relations(text: &str) -> Vec<(String, String, RelationKind)> {
    let mut out = Vec::new();
    let connectors: &[(&str, RelationKind)] = &[
        (" is a ", RelationKind::IsA),
        (" is an ", RelationKind::IsA),
        (" uses ", RelationKind::Uses),
        (" implements ", RelationKind::Implements),
        (" provides ", RelationKind::Provides),
    ];
    for (pat, kind) in connectors {
        let mut search_from = 0;
        while let Some(rel) = text[search_from..].find(pat) {
            let abs = search_from + rel;
            let right_pos = abs + pat.len();
            if let (Some(from), Some(to)) =
                (entity_at_left(text, abs), phrase_at_right(text, right_pos))
            {
                if !from.is_empty() && !to.is_empty() && from != to {
                    out.push((from, to, *kind));
                }
            }
            search_from = right_pos;
        }
    }
    out
}

impl KnowledgeGraph {
    pub fn new() -> Self {
        Self::default()
    }

    /// 索引一篇文档，抽取实体与关系。
    pub fn index_document(&mut self, doc_id: &str, text: &str) {
        let entities = extract_entities(text);
        let relations = extract_relations(text);
        self.doc_entities
            .entry(doc_id.to_string())
            .or_default()
            .extend(entities.iter().cloned());
        self.doc_relations
            .entry(doc_id.to_string())
            .or_default()
            .extend(relations.iter().cloned());
        for e in &entities {
            self.entities.insert(e.clone());
        }
        // 共现边（同块内两两配对）
        for i in 0..entities.len() {
            for j in (i + 1)..entities.len() {
                let (a, b) = if entities[i] <= entities[j] {
                    (entities[i].clone(), entities[j].clone())
                } else {
                    (entities[j].clone(), entities[i].clone())
                };
                self.add_or_update_edge(&a, &b, RelationKind::CoOccurs, 1.0);
            }
        }
        // 定型关系边
        for (from, to, kind) in relations {
            self.entities.insert(from.clone());
            self.entities.insert(to.clone());
            self.add_or_update_edge(&from, &to, kind, 2.0);
        }
    }

    /// 摘掉一篇文档并重放剩余文档：只属于它的实体与边（含悬空边）全被清掉。
    ///
    /// 返回 `false` 表示图谱里没有这篇文档（没有做任何改动）。
    pub fn remove_document(&mut self, doc_id: &str) -> bool {
        if self.doc_entities.remove(doc_id).is_none()
            && !self.doc_triples.contains_key(doc_id)
            && !self.doc_relations.contains_key(doc_id)
        {
            return false;
        }
        self.doc_relations.remove(doc_id);
        self.doc_triples.remove(doc_id);
        self.rebuild_from_documents();
        true
    }

    /// 按 `doc_entities` / `doc_relations` 重建实体集与边集（确定性：文档 id 升序）。
    fn rebuild_from_documents(&mut self) {
        self.entities.clear();
        self.edges.clear();
        let mut doc_ids: Vec<String> = self.doc_entities.keys().cloned().collect();
        doc_ids.sort();
        for doc_id in doc_ids {
            let mut ents: Vec<String> = self
                .doc_entities
                .get(&doc_id)
                .map(|s| s.iter().cloned().collect())
                .unwrap_or_default();
            ents.sort();
            self.entities.extend(ents.iter().cloned());
            for i in 0..ents.len() {
                for j in (i + 1)..ents.len() {
                    let (a, b) = if ents[i] <= ents[j] {
                        (ents[i].clone(), ents[j].clone())
                    } else {
                        (ents[j].clone(), ents[i].clone())
                    };
                    self.add_or_update_edge(&a, &b, RelationKind::CoOccurs, 1.0);
                }
            }
            let relations = self
                .doc_relations
                .get(&doc_id)
                .cloned()
                .unwrap_or_default();
            for (from, to, kind) in relations {
                self.entities.insert(from.clone());
                self.entities.insert(to.clone());
                self.add_or_update_edge(&from, &to, kind, 2.0);
            }
            // triple 重放：按 (主语, 谓词, 宾语, 来源) 排序，与写入顺序无关，保持确定性。
            let mut triples = self.doc_triples.get(&doc_id).cloned().unwrap_or_default();
            triples.sort_by(|a, b| {
                a.subject
                    .cmp(&b.subject)
                    .then_with(|| a.predicate.cmp(&b.predicate))
                    .then_with(|| a.object.cmp(&b.object))
                    .then_with(|| a.origin.label().cmp(b.origin.label()))
            });
            for triple in triples {
                self.entities.insert(triple.subject.clone());
                self.entities.insert(triple.object.clone());
                self.add_or_update_edge(&triple.subject, &triple.object, RelationKind::Llm, 2.0);
            }
        }
    }

    fn add_or_update_edge(&mut self, from: &str, to: &str, kind: RelationKind, delta: f64) {
        if let Some(e) = self
            .edges
            .iter_mut()
            .find(|e| e.from == from && e.to == to && e.kind == kind)
        {
            e.weight += delta;
            return;
        }
        self.edges.push(Edge {
            from: from.to_string(),
            to: to.to_string(),
            kind,
            weight: delta,
        });
    }

    pub fn entity_count(&self) -> usize {
        self.entities.len()
    }

    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }

    pub fn entities(&self) -> Vec<&str> {
        self.entities.iter().map(|s| s.as_str()).collect()
    }

    pub fn edges(&self) -> &[Edge] {
        &self.edges
    }

    /// 与某实体直接相连的所有邻居（出/入边均计，去重）。
    pub fn neighbors(&self, entity: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut seen = HashSet::new();
        for e in &self.edges {
            if e.from == entity && seen.insert(e.to.clone()) {
                out.push(e.to.clone());
            } else if e.to == entity && seen.insert(e.from.clone()) {
                out.push(e.from.clone());
            }
        }
        out
    }

    /// 索引一篇文档并同时应用指定抽取器：实体/共现/定型关系照旧，
    /// 抽取器产出的 triple 额外入库（LLM 抽取器从网关侧注入，见 [`TripleExtractor`]）。
    pub fn index_document_with_extractor(
        &mut self,
        doc_id: &str,
        text: &str,
        extractor: &dyn TripleExtractor,
    ) {
        self.index_document(doc_id, text);
        let triples = extractor.extract(text);
        self.index_triples(doc_id, &triples);
    }

    /// 把 triple 直接入库（可与 [`KnowledgeGraph::index_document`] 同 doc_id 叠加）。
    ///
    /// 每条有效 triple 生成一条 [`RelationKind::Llm`] 加权边；主语/宾语为空或
    /// 自环的 triple 只记档、不建边。原始谓词保留在 [`KnowledgeGraph::triples_of`]。
    pub fn index_triples(&mut self, doc_id: &str, triples: &[Triple]) {
        if triples.is_empty() {
            return;
        }
        self.doc_triples
            .entry(doc_id.to_string())
            .or_default()
            .extend(triples.iter().cloned());
        for triple in triples {
            if triple.subject.is_empty()
                || triple.object.is_empty()
                || triple.subject == triple.object
            {
                continue;
            }
            self.entities.insert(triple.subject.clone());
            self.entities.insert(triple.object.clone());
            self.add_or_update_edge(&triple.subject, &triple.object, RelationKind::Llm, 2.0);
        }
    }

    /// 某篇文档抽到的全部 triple（含来源标签，供审计）。
    pub fn triples_of(&self, doc_id: &str) -> Vec<&Triple> {
        match self.doc_triples.get(doc_id) {
            Some(triples) => triples.iter().collect(),
            None => Vec::new(),
        }
    }

    /// Personalized PageRank：以 `seeds` 为传送集的幂迭代排序（确定性）。
    ///
    /// - 图是有权重无向图（边权 = 共现/定型/triple 累计权重）；
    /// - 固定 `iterations` 轮幂迭代，无随机初始化、无收敛阈值导致的路径分歧，
    ///   同输入同参数结果逐字节一致；
    /// - 空种子集退化为经典 PageRank（全体实体均勺传送）；
    /// - 图中不存在的种子被忽略；全不命中时同样退化为经典 PageRank；
    /// - 返回全部实体按分数降序、同分按实体名升序排列。
    pub fn personalized_pagerank(
        &self,
        seeds: &[&str],
        damping: f64,
        iterations: usize,
    ) -> Vec<(String, f64)> {
        let damping = damping.clamp(0.0, 1.0);
        let mut nodes: Vec<String> = self.entities.iter().cloned().collect();
        nodes.sort();
        let n = nodes.len();
        if n == 0 {
            return Vec::new();
        }
        let index: HashMap<&str, usize> = nodes
            .iter()
            .enumerate()
            .map(|(i, name)| (name.as_str(), i))
            .collect();

        // 对称加权邻接表（出/入边同权重，与 neighbors 口径一致）。
        let mut adjacency: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
        for edge in &self.edges {
            let (Some(a), Some(b)) = (index.get(edge.from.as_str()), index.get(edge.to.as_str()))
            else {
                continue;
            };
            let (a, b) = (*a, *b);
            adjacency[a].push((b, edge.weight));
            adjacency[b].push((a, edge.weight));
        }

        let seed_set: HashSet<usize> = seeds
            .iter()
            .filter_map(|s| index.get(*s).copied())
            .collect();
        // 空种子集 → 经典 PageRank：全体均勺传送。
        let use_uniform_teleport = seed_set.is_empty();

        let mut scores = vec![1.0 / n as f64; n];
        for _ in 0..iterations {
            let mut next = vec![0.0; n];
            let mut dangling_mass = 0.0;
            for (i, neighbors) in adjacency.iter().enumerate() {
                let total: f64 = neighbors.iter().map(|(_, w)| *w).sum();
                if total > 0.0 {
                    for (j, w) in neighbors {
                        next[*j] += damping * scores[i] * w / total;
                    }
                } else {
                    dangling_mass += damping * scores[i];
                }
            }
            // 传送质量：种子集（或全体实体）均勺接收 1-damping 与悬挂质量。
            let teleport_targets = if use_uniform_teleport { n } else { seed_set.len() };
            for (i, score) in next.iter_mut().enumerate() {
                let teleported = if use_uniform_teleport || seed_set.contains(&i) {
                    (1.0 - damping) / teleport_targets as f64
                } else {
                    0.0
                };
                *score += teleported + dangling_mass / n as f64;
            }
            scores = next;
        }

        let mut ranked: Vec<(String, f64)> = nodes
            .into_iter()
            .zip(scores)
            .collect();
        ranked.sort_by(|a, b| {
            b.1.partial_cmp(&a.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.0.cmp(&b.0))
        });
        ranked
    }

    /// 语义化别名。
    pub fn related(&self, entity: &str) -> Vec<String> {
        self.neighbors(entity)
    }

    pub fn entities_in_document(&self, doc_id: &str) -> Vec<String> {
        self.doc_entities
            .get(doc_id)
            .map(|s| s.iter().cloned().collect())
            .unwrap_or_default()
    }
}

// ───────────────────────────── 全局图谱 ─────────────────────────────

use std::sync::{Arc, Mutex, OnceLock};

static GLOBAL_GRAPH: OnceLock<Arc<Mutex<KnowledgeGraph>>> = OnceLock::new();

/// 进程级全局知识图谱：供网关 RPC（`kb.graph.*`）与 GUI 共享同一实例。
pub fn global_graph() -> &'static Arc<Mutex<KnowledgeGraph>> {
    GLOBAL_GRAPH.get_or_init(|| Arc::new(Mutex::new(KnowledgeGraph::new())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_capitalized_entities() {
        let ents = extract_entities("Rust and Kubernetes power cloud systems.");
        assert!(ents.contains(&"Rust".to_string()));
        assert!(ents.contains(&"Kubernetes".to_string()));
    }

    #[test]
    fn extracts_quoted_phrase_entity() {
        let ents = extract_entities("The \"Type System\" prevents data races.");
        assert!(ents.contains(&"Type System".to_string()));
    }

    #[test]
    fn co_occurrence_links_entities_in_chunk() {
        let mut g = KnowledgeGraph::new();
        g.index_document(
            "d1",
            "Rust and Kubernetes are both used for cloud native systems.",
        );
        assert!(g.entity_count() >= 2);
        let n = g.related("Rust");
        assert!(
            n.contains(&"Kubernetes".to_string()),
            "Rust↔Kubernetes co_occur, got {:?}",
            n
        );
    }

    #[test]
    fn typed_is_a_relation_extracted() {
        let mut g = KnowledgeGraph::new();
        g.index_document(
            "d2",
            "Python is a dynamic language loved by data scientists.",
        );
        let has_isa = g
            .edges()
            .iter()
            .any(|e| e.kind == RelationKind::IsA && e.from == "Python");
        assert!(
            has_isa,
            "Python is_a should be extracted, edges={:?}",
            g.edges()
        );
    }

    #[test]
    fn uses_relation_extracted() {
        let mut g = KnowledgeGraph::new();
        g.index_document("d3", "The compiler uses LLVM as its backend.");
        let has_uses = g
            .edges()
            .iter()
            .any(|e| e.kind == RelationKind::Uses && e.from == "LLVM");
        // 主语应是 The compiler 中大写的 "LLVM"? "compiler" 小写，主语抽取为空；
        // 用更明确的句子验证。
        let mut g2 = KnowledgeGraph::new();
        g2.index_document("d4", "Rust uses ownership to guarantee memory safety.");
        let u = g2
            .edges()
            .iter()
            .any(|e| e.kind == RelationKind::Uses && e.from == "Rust");
        assert!(u, "Rust uses ownership, edges={:?}", g2.edges());
        let _ = has_uses;
    }

    #[test]
    fn entities_in_document_tracked() {
        let mut g = KnowledgeGraph::new();
        g.index_document("docX", "Go and Rust are systems languages.");
        let ents = g.entities_in_document("docX");
        assert!(ents.contains(&"Go".to_string()));
        assert!(ents.contains(&"Rust".to_string()));
    }

    /// 自定义确定性抽取器：模拟「网关侧注入的 LLM」，产出自由谓词 triple。
    struct FakeLlmExtractor;

    impl TripleExtractor for FakeLlmExtractor {
        fn name(&self) -> &str {
            "fake-llm"
        }

        fn extract(&self, text: &str) -> Vec<Triple> {
            if text.contains("Kafka") {
                vec![Triple {
                    subject: "Kafka".to_string(),
                    predicate: "believes".to_string(),
                    object: "Zookeeper".to_string(),
                    origin: TripleOrigin::Llm(self.name().to_string()),
                }]
            } else {
                Vec::new()
            }
        }
    }

    #[test]
    fn llm_triples_create_edges_and_keep_their_free_predicate() {
        let mut g = KnowledgeGraph::new();
        g.index_document_with_extractor(
            "d1",
            "Kafka is a streaming platform.",
            &FakeLlmExtractor,
        );
        assert!(
            g.edges()
                .iter()
                .any(|e| e.kind == RelationKind::Llm && e.from == "Kafka" && e.to == "Zookeeper"),
            "LLM triple 应建 Llm 边：{:?}",
            g.edges()
        );
        let triples = g.triples_of("d1");
        assert_eq!(triples.len(), 1);
        assert_eq!(triples[0].predicate, "believes");
        assert_eq!(triples[0].origin.label(), "fake-llm");
    }

    #[test]
    fn removing_a_document_drops_its_llm_triples_and_edges() {
        let mut g = KnowledgeGraph::new();
        g.index_document_with_extractor("d1", "Kafka uses Kafka streams.", &FakeLlmExtractor);
        g.index_document_with_extractor(
            "d2",
            "Pulsar is a streaming platform.",
            &FakeLlmExtractor,
        );
        assert!(g.remove_document("d1"));
        assert!(
            !g.edges()
                .iter()
                .any(|e| e.from == "Kafka" || e.to == "Kafka"),
            "摘除文档后 Kafka 的悬空边必须消失：{:?}",
            g.edges()
        );
        assert!(g.triples_of("d1").is_empty());
        // 重放路径（d2 保留）与首次写入应给出同样的边集
        let mut direct = KnowledgeGraph::new();
        direct.index_document_with_extractor(
            "d2",
            "Pulsar is a streaming platform.",
            &FakeLlmExtractor,
        );
        assert_eq!(g.edge_count(), direct.edge_count());
    }

    #[test]
    fn invalid_triples_are_recorded_but_never_become_edges() {
        let mut g = KnowledgeGraph::new();
        g.index_triples(
            "d1",
            &[
                Triple {
                    subject: String::new(),
                    predicate: "p".to_string(),
                    object: "X".to_string(),
                    origin: TripleOrigin::Deterministic,
                },
                Triple {
                    subject: "Y".to_string(),
                    predicate: "p".to_string(),
                    object: "Y".to_string(),
                    origin: TripleOrigin::Deterministic,
                },
            ],
        );
        assert!(g.edges().is_empty(), "空实体/自环不得建边");
        assert_eq!(g.triples_of("d1").len(), 2, "原始 triple 保留供审计");
    }

    #[test]
    fn personalized_pagerank_ranks_seed_neighborhood_above_distant_nodes() {
        let mut g = KnowledgeGraph::new();
        // 种子团：Rust—Ownership—BorrowChecker 互相共现
        g.index_document("a1", "Rust and Ownership are core ideas.");
        g.index_document("a2", "Ownership and BorrowChecker prevent data races.");
        // 远端团：Kubernetes—Docker—Helm
        g.index_document("b1", "Kubernetes and Docker schedule containers.");
        g.index_document("b2", "Docker and Helm deploy workloads.");

        let ranked = g.personalized_pagerank(&["Rust"], 0.85, 30);
        let rank = |name: &str| {
            ranked
                .iter()
                .position(|(n, _)| n == name)
                .unwrap_or_else(|| panic!("{name} 必须在结果里"))
        };
        assert!(rank("Ownership") < rank("Docker"), "种子邻域必须排在远端团之前：{ranked:?}");
        // 无向图 PPR 的稳态按度数分配质量：Ownership 度数 2 > Rust 度数 1，
        // 邻域反超种子是幂迭代的固有性质而非缺陷；种子只承诺「远端团不得越过种子团」。
        assert!(rank("Rust") < rank("Docker"), "种子必须排在远端团之前：{ranked:?}");
    }

    #[test]
    fn personalized_pagerank_is_deterministic_and_degrades_to_pagerank() {
        let mut g = KnowledgeGraph::new();
        g.index_document("a1", "Rust and Ownership are core ideas.");
        g.index_document("b1", "Docker and Helm deploy workloads.");

        let a = g.personalized_pagerank(&["Rust"], 0.85, 20);
        let b = g.personalized_pagerank(&["Rust"], 0.85, 20);
        assert_eq!(a, b, "同输入同参数必须逐字节一致");

        // 空种子 / 不存在的种子 → 退化为经典 PageRank，两团得分对称
        let empty = g.personalized_pagerank(&[], 0.85, 20);
        let missing = g.personalized_pagerank(&["NoSuchEntity"], 0.85, 20);
        assert_eq!(empty, missing);
        let score_of = |name: &str, list: &[(String, f64)]| {
            list.iter()
                .find(|(n, _)| n == name)
                .map(|(_, s)| *s)
                .unwrap_or(0.0)
        };
        assert!(
            (score_of("Rust", &empty) - score_of("Docker", &empty)).abs() < 1e-12,
            "无种子时两团应得分对称：{empty:?}"
        );
    }
}
