//! 记忆召回的候选与来源台账。
//!
//! # 为什么需要这一层
//!
//! `gateway::chat` 的 `memory_stable_prefix_with_layers` 已经会在**一个回合里只发起
//! 一次**多层召回（跨项目 / 知识库 / 长短记忆 / 召回 / 经验 / 行为 / 分层并行），
//! 但它把每层直接渲染成 `String` 后立刻交给预算裁剪：裁剪之后只剩「命中几条、
//! 保留几条」，**哪一条被丢掉、为什么被丢掉、它来自哪一层**全部丢失。用户看到的
//! 是「记忆好像没起作用」，排障时却无法回答「是没召回，还是召回了被预算挤掉」。
//!
//! 这里把一次召回先物化为 [`MemoryCandidate`]（层、层内名次、稳定 id、估算 token、
//! 正文预览），再由 [`MemoryRecallLedger::record`] 写一条**单回合台账**：
//! - `kept`：进入上下文的候选；
//! - `dropped_budget`：被总预算裁掉的候选（不是没召回）；
//! - `truncated_layers`：该层有候选被单条上限截断（进了上下文但只有开头）。
//!
//! 台账只保存预览与哈希，不复制记忆正文；进程内保留最近 [`LEDGER_CAPACITY`] 条，
//! 供 `memory.inject.last` 与后续诊断使用。写入是旁路：台账失败不得阻断对话。
//!
//! 两条生产路径共用这本台账：
//! - 主对话 `gateway::chat::memory_stable_prefix_with_layers`，单位 `tokens`；
//! - 委派/角色 `agent::role_context::memory_block`，单位 `chars`（该路径按字符预算
//!   裁剪，快照用 `unit` 如实标注，禁止跨单位比较）。
//!
//! # 「单轮一次」的边界
//!
//! 一次 [`MemoryRecallLedger::record`] / `record_chars` 对应一次召回批次。主对话
//! 必须保证一个用户回合只调用一次 `memory_stable_prefix_with_layers`；委派每次
//! `role_context::build` 只调用一次 `memory_block`。该函数内部的六路是并行
//! **同批**召回，不是多次召回。台账里的 `recallId` 是批次号，可用于发现同一回合
//! 被重复召回（出现两个批次号即接线错误）。

use std::collections::{HashMap, VecDeque};
use std::hash::{Hash, Hasher};
use std::sync::{Mutex, OnceLock};

use serde_json::{json, Value};

/// 进程内台账容量。足够覆盖最近若干回合，又不把记忆正文长期留在内存里。
pub const LEDGER_CAPACITY: usize = 16;
/// 候选预览字符上限（台账是归因，不是全文备份）。
pub const PREVIEW_CHARS: usize = 80;

/// 一条候选的原始来源。合并去重后，代表候选仍保留所有来源层与层内名次。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemorySource {
    pub layer: &'static str,
    pub rank: usize,
}

/// 一次召回的候选（裁剪前）。
#[derive(Debug, Clone)]
pub struct MemoryCandidate {
    /// 记忆楼层名（与 `memory.inject.last.layers[].layer` 同一口径）。
    pub layer: &'static str,
    /// 层内名次（0 起；层内已按相关性/最近更新排序）。
    pub rank: usize,
    /// 稳定 id：同一层同一正文恒等；正文不同则不同。
    pub id: String,
    /// 估算 token（按 `llm::token_estimate`，与预算裁剪同一口径）。
    pub token_estimate: usize,
    /// 正文；只在匹配阶段使用，台账不保存全文。
    pub text: String,
    /// 合并前的全部来源。未合并时只有一条，等于 `(layer, rank)`。
    pub sources: Vec<MemorySource>,
}

/// 被跨层去重合并掉的候选。只留预览与合并去向，不复制正文。
#[derive(Debug, Clone)]
pub struct DuplicateCandidate {
    pub layer: &'static str,
    pub rank: usize,
    pub id: String,
    pub token_estimate: usize,
    pub text: String,
    /// 合并后代表候选的稳定 id。
    pub merged_into: String,
}

/// 去重后的楼层与候选。`layers` 已删除空层，可直接交给 `trim_memory_layers`。
pub struct MergedLayers {
    pub layers: Vec<(&'static str, Vec<String>)>,
    pub candidates: Vec<MemoryCandidate>,
    pub duplicates: Vec<DuplicateCandidate>,
    pub raw_hits: usize,
}

impl MemoryCandidate {
    /// 把「层 → 已渲染行」物化为候选列表（不去重）。顺序与 `trim_memory_layers` 的输入一致。
    pub fn from_layers(layers: &[(&'static str, Vec<String>)]) -> Vec<Self> {
        let mut out = Vec::new();
        for (layer, items) in layers {
            for (rank, text) in items.iter().enumerate() {
                out.push(Self {
                    layer,
                    rank,
                    id: line_id(layer, text),
                    token_estimate: crate::model::llm::token_estimate(text, 1.0),
                    text: text.clone(),
                    sources: vec![MemorySource { layer, rank }],
                });
            }
        }
        out
    }

    /// 跨层规范化去重：同一段内容只保留**层序最靠前**的一条代表，其余候选记入
    /// `duplicates` 并指向代表 id。层序即注入优先级，所以代表总是最高优先级来源。
    ///
    /// 只做「规范化后完全相等」的合并，不做模糊相似度：记忆是事实线索，误合并
    /// 两条语义相近但结论不同的记忆，比重复占用预算更危险。
    pub fn merge_layers(layers: &[(&'static str, Vec<String>)]) -> MergedLayers {
        let raw_hits = layers.iter().map(|(_, items)| items.len()).sum();
        let mut merged = MergedLayers {
            layers: Vec::with_capacity(layers.len()),
            candidates: Vec::with_capacity(raw_hits),
            duplicates: Vec::new(),
            raw_hits,
        };
        let mut seen: HashMap<String, usize> = HashMap::new();

        for (layer, items) in layers {
            let mut kept_items = Vec::with_capacity(items.len());
            for (rank, text) in items.iter().enumerate() {
                let key = canonical_memory_text(text);
                if let Some(index) = seen.get(&key).copied() {
                    let representative = &mut merged.candidates[index];
                    representative.sources.push(MemorySource { layer, rank });
                    merged.duplicates.push(DuplicateCandidate {
                        layer,
                        rank,
                        id: line_id(layer, text),
                        token_estimate: crate::model::llm::token_estimate(text, 1.0),
                        text: text.clone(),
                        merged_into: representative.id.clone(),
                    });
                    continue;
                }
                let candidate = Self {
                    layer,
                    rank,
                    id: line_id(layer, text),
                    token_estimate: crate::model::llm::token_estimate(text, 1.0),
                    text: text.clone(),
                    sources: vec![MemorySource { layer, rank }],
                };
                seen.insert(key, merged.candidates.len());
                merged.candidates.push(candidate);
                kept_items.push(text.clone());
            }
            if !kept_items.is_empty() {
                merged.layers.push((layer, kept_items));
            }
        }
        merged
    }

    fn preview(&self) -> String {
        preview_text(&self.text)
    }
}

/// 候选去重使用的规范化键。
///
/// 只消除「渲染差异」：项目符号、序号、一个层标签、行首引用符、连续空白与
/// ASCII 大小写。保留正文标点和语义词，避免把「不要用 X」与「用 X」合并。
pub fn canonical_memory_text(line: &str) -> String {
    let mut text = line.trim();
    // Markdown 列表/引用前缀可能叠两层（`- >`），逐层剥掉。
    loop {
        let before = text;
        text = text.trim_start_matches(['-', '*', '•', '·']).trim_start();
        text = text.trim_start_matches('>').trim_start();
        if text == before {
            break;
        }
    }
    // 行首序号（`1.` / `1)` / `(1)`），只剥一层。
    let numbered = text
        .trim_start_matches('(')
        .split_once(')')
        .filter(|(head, _)| head.chars().all(|c| c.is_ascii_digit()))
        .map(|(_, tail)| tail.trim_start());
    if let Some(tail) = numbered {
        text = tail;
    } else {
        let digits: String = text.chars().take_while(|c| c.is_ascii_digit()).collect();
        if !digits.is_empty() {
            let tail = text[digits.len()..].trim_start();
            if let Some(rest) = tail.strip_prefix('.').or_else(|| tail.strip_prefix(')')) {
                text = rest.trim_start();
            }
        }
    }
    // 仅剥一个行首 `[标签]`：层名不同但正文相同的跨层重复应合并。
    if text.starts_with('[') {
        if let Some(end) = text.find(']') {
            let tail = text[end + 1..].trim_start();
            if !tail.is_empty() {
                text = tail;
            }
        }
    }
    let mut out = String::with_capacity(text.len());
    let mut last_space = false;
    for ch in text.chars() {
        if ch.is_whitespace() {
            if !last_space {
                out.push(' ');
            }
            last_space = true;
        } else {
            out.extend(ch.to_lowercase());
            last_space = false;
        }
    }
    out.trim().to_string()
}

fn preview_text(text: &str) -> String {
    let flat: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let flat = flat.trim();
    if flat.chars().count() <= PREVIEW_CHARS {
        return flat.to_string();
    }
    let head: String = flat.chars().take(PREVIEW_CHARS).collect();
    format!("{head}…")
}

/// 稳定 id（同层同正文恒等）。引用块与台账共用同一算法，避免两套 id 对不上。
pub fn line_id(layer: &str, line: &str) -> String {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    layer.hash(&mut hasher);
    line.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// 单回合召回的来源台账。
#[derive(Debug, Clone)]
pub struct MemoryRecallLedger {
    pub recall_id: u64,
    pub session: String,
    pub query_hash: String,
    /// 预算/用量单位：主对话是 `tokens`，角色上下文按字符预算则是 `chars`。
    /// 两种单位不能直接比较；保留字段是为了让快照自己说清楚，而不是猜。
    pub unit: &'static str,
    pub candidates: Vec<MemoryCandidate>,
    pub outcomes: Vec<CandidateOutcome>,
    /// 合并前原始命中数（包含重复）。
    pub raw_hits: usize,
    pub duplicates: Vec<DuplicateCandidate>,
    pub kept: usize,
    pub dropped_budget: usize,
    pub dropped_duplicate: usize,
    pub truncated_layers: Vec<String>,
    pub used_tokens: usize,
    pub budget_tokens: usize,
    pub at_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandidateOutcome {
    /// 进入上下文（可能同时被单条上限截断，见 `truncated_layers`）。
    Kept,
    /// 因总预算未进入上下文。
    DroppedBudget,
}

impl MemoryRecallLedger {
    /// 记录一次召回批次。
    ///
    /// `report` 与 `memory_stable_prefix_with_layers` 的 `trim_memory_layers` 返回值
    /// 同形：`(层名, 命中数, 保留数, 本层被截断条数)`。候选按层序排列，因此每层前
    /// `kept_here` 个候选就是实际保留项——这与裁剪函数的「层内取前 N 条」语义一致。
    #[allow(clippy::too_many_arguments)]
    pub fn record(
        session: &str,
        query: &str,
        candidates: Vec<MemoryCandidate>,
        report: &[(&'static str, usize, usize, usize)],
        used_tokens: usize,
        budget_tokens: usize,
    ) -> Self {
        Self::record_with_unit(
            session,
            query,
            candidates,
            report,
            used_tokens,
            budget_tokens,
            "tokens",
            Vec::new(),
            None,
        )
    }

    /// 主对话的去重版本：`duplicates` 已从 `candidates` 移除，但仍要在台账里
    /// 如实记为 `dropped_duplicate`，否则用户会误以为这些记忆从未被召回。
    #[allow(clippy::too_many_arguments)]
    pub fn record_merged(
        session: &str,
        query: &str,
        candidates: Vec<MemoryCandidate>,
        report: &[(&'static str, usize, usize, usize)],
        used_tokens: usize,
        budget_tokens: usize,
        duplicates: Vec<DuplicateCandidate>,
        raw_hits: usize,
    ) -> Self {
        Self::record_with_unit(
            session,
            query,
            candidates,
            report,
            used_tokens,
            budget_tokens,
            "tokens",
            duplicates,
            Some(raw_hits),
        )
    }

    /// 角色上下文路径的字符预算版本。语义与 [`Self::record`] 相同，只是单位不同；
    /// 快照里的 `unit` 必须如实写 `chars`，避免把字符当 token 做跨路径比较。
    #[allow(clippy::too_many_arguments)]
    pub fn record_chars(
        session: &str,
        query: &str,
        candidates: Vec<MemoryCandidate>,
        report: &[(&'static str, usize, usize, usize)],
        used_chars: usize,
        budget_chars: usize,
    ) -> Self {
        Self::record_with_unit(
            session,
            query,
            candidates,
            report,
            used_chars,
            budget_chars,
            "chars",
            Vec::new(),
            None,
        )
    }

    /// 角色上下文的去重版本：单位仍是 `chars`，同时如实记录原始命中数与重复项。
    #[allow(clippy::too_many_arguments)]
    pub fn record_chars_merged(
        session: &str,
        query: &str,
        candidates: Vec<MemoryCandidate>,
        report: &[(&'static str, usize, usize, usize)],
        used_chars: usize,
        budget_chars: usize,
        duplicates: Vec<DuplicateCandidate>,
        raw_hits: usize,
    ) -> Self {
        Self::record_with_unit(
            session,
            query,
            candidates,
            report,
            used_chars,
            budget_chars,
            "chars",
            duplicates,
            Some(raw_hits),
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn record_with_unit(
        session: &str,
        query: &str,
        candidates: Vec<MemoryCandidate>,
        report: &[(&'static str, usize, usize, usize)],
        used_tokens: usize,
        budget_tokens: usize,
        unit: &'static str,
        duplicates: Vec<DuplicateCandidate>,
        raw_hits_override: Option<usize>,
    ) -> Self {
        let mut outcomes = Vec::with_capacity(candidates.len());
        let mut cursor = 0usize;
        for (layer, _hits, kept_here, _cut_here) in report {
            let layer_candidates = candidates
                .iter()
                .skip(cursor)
                .take_while(|c| c.layer == *layer)
                .count();
            for offset in 0..layer_candidates {
                // `kept_here` 是该层实际保留条数；层内取前 N 条。
                outcomes.push(if offset < *kept_here {
                    CandidateOutcome::Kept
                } else {
                    CandidateOutcome::DroppedBudget
                });
            }
            cursor += layer_candidates;
        }
        // 兜底：report 没覆盖到的候选一律视为预算丢弃，绝不静默变成「已保留」。
        while outcomes.len() < candidates.len() {
            outcomes.push(CandidateOutcome::DroppedBudget);
        }

        let kept = outcomes
            .iter()
            .filter(|o| **o == CandidateOutcome::Kept)
            .count();
        let dropped_budget = candidates.len().saturating_sub(kept);
        let raw_hits = raw_hits_override.unwrap_or(candidates.len() + duplicates.len());
        let dropped_duplicate = duplicates.len();
        let truncated_layers = report
            .iter()
            .filter(|(_, _, _, cut)| *cut > 0)
            .map(|(layer, _, _, _)| (*layer).to_string())
            .collect();
        let mut ledger = Self {
            // 批次号在 push_recent 内、与入队同一把锁下分配：并发记录时
            // 「先取号、后入队」会让 94 抢在 93 前面入队，台账顺序倒挂。
            recall_id: 0,
            session: session.to_string(),
            query_hash: query_hash(query),
            unit,
            candidates,
            outcomes,
            raw_hits,
            duplicates,
            kept,
            dropped_budget,
            dropped_duplicate,
            truncated_layers,
            used_tokens,
            budget_tokens,
            at_ms: crate::cache::now_ms(),
        };
        ledger.recall_id = push_recent(ledger.snapshot());
        ledger
    }

    /// 序列化为 `memory.inject.last` 可嵌入的 JSON；不含记忆正文。
    pub fn snapshot(&self) -> Value {
        let items: Vec<Value> = self
            .candidates
            .iter()
            .zip(&self.outcomes)
            .map(|(c, outcome)| {
                json!({
                    "id": c.id,
                    "layer": c.layer,
                    "rank": c.rank,
                    "sources": c.sources.iter().map(|s| json!({
                        "layer": s.layer, "rank": s.rank,
                    })).collect::<Vec<_>>(),
                    "tokens": c.token_estimate,
                    "preview": c.preview(),
                    "outcome": match outcome {
                        CandidateOutcome::Kept => "kept",
                        CandidateOutcome::DroppedBudget => "dropped_budget",
                    },
                })
            })
            .collect();
        json!({
            "recallId": self.recall_id,
            "session": self.session,
            "queryHash": self.query_hash,
            "unit": self.unit,
            "rawHits": self.raw_hits,
            "kept": self.kept,
            "droppedBudget": self.dropped_budget,
            "droppedDuplicate": self.dropped_duplicate,
            "duplicates": self.duplicates.iter().map(|d| json!({
                "id": d.id,
                "layer": d.layer,
                "rank": d.rank,
                "tokens": d.token_estimate,
                "preview": preview_text(&d.text),
                "mergedInto": d.merged_into,
                "outcome": "dropped_duplicate",
            })).collect::<Vec<_>>(),
            "truncatedLayers": self.truncated_layers,
            "usedTokens": self.used_tokens,
            "budgetTokens": self.budget_tokens,
            "atMs": self.at_ms,
            "candidates": items,
        })
    }
}

fn next_recall_id() -> u64 {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1
}

fn query_hash(query: &str) -> String {
    // 查询可能含隐私；台账只留哈希，不留原文。
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    query.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

fn recent() -> &'static Mutex<VecDeque<Value>> {
    static RECENT: OnceLock<Mutex<VecDeque<Value>>> = OnceLock::new();
    RECENT.get_or_init(|| Mutex::new(VecDeque::with_capacity(LEDGER_CAPACITY)))
}

/// 入队并返回本批次号。取号与入队必须在同一把锁内完成，否则并发召回会
/// 出现「后取的号先落队」，让 `recent_entries` 的批次序不再单调。
fn push_recent(mut entry: Value) -> u64 {
    let mut guard = recent().lock().unwrap_or_else(|e| e.into_inner());
    let recall_id = next_recall_id();
    entry["recallId"] = json!(recall_id);
    if guard.len() >= LEDGER_CAPACITY {
        guard.pop_front();
    }
    guard.push_back(entry);
    recall_id
}

/// 最近若干条召回台账（从旧到新）。空 = 本进程还没有召回。
pub fn recent_entries(limit: usize) -> Vec<Value> {
    let guard = recent().lock().unwrap_or_else(|e| e.into_inner());
    let take = limit.min(guard.len());
    guard.iter().skip(guard.len() - take).cloned().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate(layer: &'static str, rank: usize, text: &str) -> MemoryCandidate {
        MemoryCandidate {
            layer,
            rank,
            id: line_id(layer, text),
            token_estimate: crate::model::llm::token_estimate(text, 1.0),
            text: text.to_string(),
            sources: vec![MemorySource { layer, rank }],
        }
    }

    #[test]
    fn canonicalization_strips_render_prefixes_but_keeps_negation() {
        assert_eq!(
            canonical_memory_text("- [经验] 编译时用  --release"),
            "编译时用 --release"
        );
        assert_eq!(
            canonical_memory_text("1. 编译时用  --release"),
            "编译时用 --release"
        );
        assert_eq!(
            canonical_memory_text("> [偏好] 编译时用 --release"),
            "编译时用 --release"
        );
        assert_ne!(
            canonical_memory_text("不要使用全局锁"),
            canonical_memory_text("使用全局锁")
        );
    }

    #[test]
    fn merge_keeps_highest_priority_layer_and_all_sources() {
        let layers = vec![
            ("knowledge", vec!["[知识] 部署前先跑 core 门禁".to_string()]),
            (
                "long_short",
                vec![
                    "- [记忆] 部署前先跑 core 门禁".to_string(),
                    "另一条不同的记忆".to_string(),
                ],
            ),
        ];
        let merged = MemoryCandidate::merge_layers(&layers);
        assert_eq!(merged.raw_hits, 3);
        assert_eq!(merged.candidates.len(), 2);
        assert_eq!(merged.duplicates.len(), 1);
        assert_eq!(merged.layers.len(), 2, "两层都还有代表，不能被删掉");
        let rep = &merged.candidates[0];
        assert_eq!(rep.layer, "knowledge", "层序即优先级，代表必须来自高优先层");
        assert_eq!(
            rep.sources,
            vec![
                MemorySource {
                    layer: "knowledge",
                    rank: 0
                },
                MemorySource {
                    layer: "long_short",
                    rank: 0
                },
            ]
        );
        assert_eq!(merged.duplicates[0].layer, "long_short");
        assert_eq!(merged.duplicates[0].merged_into, rep.id);
    }

    #[test]
    fn ledger_reports_dropped_duplicate_separately_from_budget() {
        let merged = MemoryCandidate::merge_layers(&[
            ("a", vec!["同一条".to_string()]),
            ("b", vec!["同一条".to_string()]),
        ]);
        let report = [("a", 1, 1, 0)];
        let ledger = MemoryRecallLedger::record_merged(
            "s",
            "q",
            merged.candidates,
            &report,
            1,
            10,
            merged.duplicates,
            merged.raw_hits,
        );
        let snap = ledger.snapshot();
        assert_eq!(snap["rawHits"], 2);
        assert_eq!(snap["droppedDuplicate"], 1);
        assert_eq!(snap["droppedBudget"], 0);
        assert_eq!(snap["duplicates"][0]["outcome"], "dropped_duplicate");
        assert_eq!(
            snap["candidates"][0]["sources"].as_array().unwrap().len(),
            2
        );
    }

    #[test]
    fn ledger_marks_kept_and_budget_dropped_without_copying_full_text() {
        let candidates = vec![
            candidate("long_short", 0, "第一条长期记忆：编译错误"),
            candidate("long_short", 1, "第二条长期记忆：被预算挤掉"),
            candidate("knowledge", 0, "知识库命中"),
        ];
        let report = [("long_short", 2, 1, 0), ("knowledge", 1, 1, 1)];
        let ledger = MemoryRecallLedger::record("s-1", "编译 错误", candidates, &report, 30, 100);
        assert_eq!(ledger.kept, 2);
        assert_eq!(ledger.dropped_budget, 1);
        assert_eq!(ledger.truncated_layers, vec!["knowledge".to_string()]);
        let snap = ledger.snapshot();
        assert_eq!(snap["kept"], 2);
        assert_eq!(snap["candidates"][1]["outcome"], "dropped_budget");
        assert!(
            snap["candidates"][1]["preview"]
                .as_str()
                .unwrap_or("")
                .contains("被预算挤掉"),
            "台账必须给被丢弃条目的可读预览: {snap}"
        );
        assert_eq!(snap["queryHash"].as_str().unwrap_or("").len(), 16);
    }

    #[test]
    fn char_budget_ledger_reports_chars_not_tokens() {
        let candidates = vec![candidate("tiered", 0, "角色上下文按字符预算召回")];
        let report = [("tiered", 1, 1, 0)];
        let ledger = MemoryRecallLedger::record_chars("s", "q", candidates, &report, 32, 1200);
        let snap = ledger.snapshot();
        assert_eq!(snap["unit"], "chars");
        assert_eq!(snap["usedTokens"], 32);
        assert_eq!(snap["budgetTokens"], 1200);
    }

    #[test]
    fn report_mismatch_fails_closed_as_dropped_not_kept() {
        let candidates = vec![candidate("a", 0, "x"), candidate("b", 0, "y")];
        // report 只覆盖 a；b 不能被静默算作已保留。
        let report = [("a", 1, 1, 0)];
        let ledger = MemoryRecallLedger::record("s", "q", candidates, &report, 1, 10);
        assert_eq!(ledger.kept, 1);
        assert_eq!(ledger.dropped_budget, 1);
        assert_eq!(ledger.outcomes[1], CandidateOutcome::DroppedBudget);
    }

    #[test]
    fn recent_ledger_is_bounded_and_oldest_is_evicted() {
        for i in 0..(LEDGER_CAPACITY + 3) {
            let candidates = vec![candidate("a", 0, &format!("entry-{i}"))];
            let report = [("a", 1, 1, 0)];
            MemoryRecallLedger::record("s", "q", candidates, &report, 1, 10);
        }
        let entries = recent_entries(usize::MAX);
        assert!(entries.len() <= LEDGER_CAPACITY);
        let ids: Vec<u64> = entries
            .iter()
            .filter_map(|e| e["recallId"].as_u64())
            .collect();
        assert!(
            ids.windows(2).all(|w| w[0] < w[1]),
            "台账必须单调递增: {ids:?}"
        );
    }
}
