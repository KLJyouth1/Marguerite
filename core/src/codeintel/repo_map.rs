//! 预算内的仓库地图（Aider `repomap.py` 的 Rust 版思路）。
//!
//! 目标不是“把整个仓库塞进上下文”，而是先回答一件事：
//! **在给定 token 预算内，哪些文件/符号最值得模型先看？**
//!
//! 做法与 Aider 的差异：
//! - 定义来自现有 `codeintel` 的 tree-sitter 符号索引，不重新扫 AST；
//! - 引用来自已索引源码的标识符集合（**INFERRED**，不是 AST 调用边），
//!   因此结果只用于“排序/导航”，不能当作调用关系事实；
//! - 用确定性 PageRank（无 NetworkX），焦点词只提高 personalization，
//!   不改变图结构；相同输入必须产生逐字节相同的地图。
//!
//! 这是代码上下文能力，不新增页面；调用方是 `code_intel` 工具与
//! `codeintel.repo_map` RPC。

use std::collections::{BTreeMap, HashMap};
use std::time::Instant;

use serde::Serialize;

use crate::codeintel::index::{ProjectIndex, Symbol};

/// 字符到 token 的保守估算：代码以 ASCII 为主，4 字符约 1 token。
/// 预算按**字符**裁剪，宁可少放，不让地图挤掉对话正文。
pub const CHARS_PER_TOKEN: usize = 4;
/// 单文件最多列出的符号数；预算再大也不把某个大文件变成符号墙。
pub const MAX_SYMBOLS_PER_FILE: usize = 16;
/// 默认预算；与 Aider 的 1024 token 默认值对齐。
pub const DEFAULT_MAX_TOKENS: usize = 1024;
/// 单次请求的硬上限，避免误传 100 万 token 把上下文打爆。
pub const HARD_MAX_TOKENS: usize = 8192;

const DAMPING: f64 = 0.85;
const PAGERANK_ITERS: usize = 24;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RepoMapSymbol {
    pub name: String,
    pub kind: String,
    pub line: usize,
}

/// R0/R1 的来源声明（机器可核）：R0 = `ProjectIndex` 的原始文件/符号/分块，
/// R1 = 本模块的派生地图；只有 `CodeIntel::repo_map` 能把 R1 结果交给调用方。
///
/// 这不是装饰字段：工具、RPC 与会话注入都会把这份声明原样带给模型，出现
/// 第二个派生实现时 `terminalOwner` 会立刻变成两种值，回归测试即可发现。
pub const R0_OWNER: &str = "ProjectIndex(R0)";
pub const R1_OWNER: &str = "CodeIntel::repo_map(R1)";
pub const EDGE_INFERRED_IDENTIFIER: &str = "inferred_identifier";

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RepoMapProvenance {
    /// 固定的派生阶段：当前只有 R1（R0 由索引层持有）。
    pub stage: String,
    pub upstream: String,
    pub terminal_owner: String,
    /// 索引代数：同一代数内缓存可复用；refresh 后必然变化。
    pub index_generation: u64,
    /// `miss` / `hit` / `empty`；空索引不伪造缓存命中。
    pub cache: String,
    /// 本轮排序实际使用的边类型。当前只有标识符文本推断边，**不是** AST 调用图。
    pub edge_kinds: Vec<String>,
    pub structural_edges: bool,
    pub semantic_edges: bool,
}

impl Default for RepoMapProvenance {
    fn default() -> Self {
        Self {
            stage: "R1".to_string(),
            upstream: R0_OWNER.to_string(),
            terminal_owner: R1_OWNER.to_string(),
            index_generation: 0,
            cache: "miss".to_string(),
            edge_kinds: vec![EDGE_INFERRED_IDENTIFIER.to_string()],
            structural_edges: false,
            semantic_edges: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RepoMapFile {
    pub path: String,
    /// PageRank × 1000，便于人读；不是概率。
    pub rank: f64,
    pub symbols: Vec<RepoMapSymbol>,
    pub symbols_truncated: bool,
    /// 该文件在推断图里的出/入边条数：只解释排序权重，不声明调用关系。
    pub out_edges: usize,
    pub in_edges: usize,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RepoMap {
    /// 可直接注入上下文的紧凑文本。
    pub text: String,
    pub files: Vec<RepoMapFile>,
    pub total_files: usize,
    pub total_symbols: usize,
    pub estimated_tokens: usize,
    pub budget_tokens: usize,
    pub truncated: bool,
    pub focus: Vec<String>,
    pub notes: Vec<String>,
    /// 本次结果是否来自进程内缓存（索引 refresh 后自动失效）。
    pub cached: bool,
    pub elapsed_ms: u128,
    /// R0/R1 终态所有权与边类型来源；由 `CodeIntel::repo_map` 在返回前盖章。
    pub provenance: RepoMapProvenance,
}

/// 从已建立的索引生成仓库地图。
///
/// `focus` 可以是用户当前提到的文件/符号/需求词；空字符串表示均匀排序。
/// 索引为空时返回空地图，不偷偷触发全量扫描 —— 调用方应先 `refresh()`。
pub fn build(index: &ProjectIndex, focus: &str, max_tokens: usize) -> anyhow::Result<RepoMap> {
    let started = Instant::now();
    let budget_tokens = max_tokens.clamp(64, HARD_MAX_TOKENS);
    let focus_terms = focus_terms(focus);

    let (paths, symbols, chunks) = index.with_db(|conn| {
        let mut paths = Vec::new();
        let mut stmt = conn.prepare("SELECT path FROM files ORDER BY path")?;
        for row in stmt.query_map([], |r| r.get::<_, String>(0))? {
            paths.push(row?);
        }

        let mut symbols = Vec::new();
        let mut stmt =
            conn.prepare("SELECT path, name, kind, line FROM symbols ORDER BY path, line")?;
        for row in stmt.query_map([], |r| {
            Ok(Symbol {
                path: r.get(0)?,
                name: r.get(1)?,
                kind: r.get(2)?,
                line: r.get::<_, i64>(3)? as usize,
            })
        })? {
            symbols.push(row?);
        }

        let mut chunks: Vec<(String, String)> = Vec::new();
        let mut stmt = conn.prepare("SELECT path, text FROM chunks ORDER BY path, idx")?;
        for row in stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))? {
            chunks.push(row?);
        }
        Ok((paths, symbols, chunks))
    })?;

    if paths.is_empty() {
        return Ok(RepoMap {
            text: String::new(),
            files: Vec::new(),
            total_files: 0,
            total_symbols: 0,
            estimated_tokens: 0,
            budget_tokens,
            truncated: false,
            focus: focus_terms,
            notes: vec!["索引为空：先运行 codeintel.index".to_string()],
            cached: false,
            elapsed_ms: started.elapsed().as_millis(),
            provenance: RepoMapProvenance {
                cache: "empty".to_string(),
                ..RepoMapProvenance::default()
            },
        });
    }

    let mut by_file: BTreeMap<String, Vec<RepoMapSymbol>> = BTreeMap::new();
    let mut definers: HashMap<String, Vec<String>> = HashMap::new();
    for sym in symbols {
        let name = sym.name.trim();
        if name.is_empty() || name.chars().count() > 96 {
            continue;
        }
        by_file
            .entry(sym.path.clone())
            .or_default()
            .push(RepoMapSymbol {
                name: name.to_string(),
                kind: sym.kind,
                line: sym.line,
            });
        let list = definers.entry(name.to_string()).or_default();
        if !list.iter().any(|p| p == &sym.path) {
            list.push(sym.path);
        }
    }
    // 每个文件内按行号稳定排序；同名不同行保留，模型需要看到真实位置。
    for syms in by_file.values_mut() {
        syms.sort_by(|a, b| a.line.cmp(&b.line).then(a.name.cmp(&b.name)));
        syms.dedup_by(|a, b| a.line == b.line && a.name == b.name && a.kind == b.kind);
    }

    // 文件 → 标识符出现次数。只用于排序，不把“出现过”说成“调用”。
    let mut token_counts: HashMap<String, BTreeMap<String, u32>> = HashMap::new();
    for (path, text) in chunks {
        let entry = token_counts.entry(path).or_default();
        for token in text.split(|c: char| !(c.is_alphanumeric() || c == '_')) {
            if token.len() < 2 || token.len() > 96 {
                continue;
            }
            *entry.entry(token.to_string()).or_insert(0) += 1;
        }
    }

    let index_of: HashMap<&str, usize> = paths
        .iter()
        .enumerate()
        .map(|(i, p)| (p.as_str(), i))
        .collect();
    let mut out_edges: Vec<BTreeMap<usize, f64>> = vec![BTreeMap::new(); paths.len()];
    for (src_idx, path) in paths.iter().enumerate() {
        let Some(tokens) = token_counts.get(path) else {
            continue;
        };
        for (token, count) in tokens {
            let Some(defs) = definers.get(token) else {
                continue;
            };
            // 高频通用名（如 get / new / main）不能把图拉平。
            let frequency_penalty = if defs.len() > 8 { 0.25 } else { 1.0 };
            let weight = ((*count as f64).sqrt()) * frequency_penalty;
            for dst in defs {
                let Some(&dst_idx) = index_of.get(dst.as_str()) else {
                    continue;
                };
                if dst_idx == src_idx {
                    continue;
                }
                *out_edges[src_idx].entry(dst_idx).or_insert(0.0) += weight;
            }
        }
    }

    let mut personalization = vec![1.0f64; paths.len()];
    for (i, path) in paths.iter().enumerate() {
        let lower_path = path.to_lowercase();
        let file_stem = path
            .rsplit('/')
            .next()
            .unwrap_or(path)
            .split('.')
            .next()
            .unwrap_or(path)
            .to_lowercase();
        let focus_lower = focus.trim().to_lowercase();
        if !focus_lower.is_empty() && lower_path.contains(&focus_lower) {
            personalization[i] += 30.0;
        }
        for term in &focus_terms {
            if lower_path.contains(term) {
                personalization[i] += 10.0;
            }
            if file_stem == *term {
                personalization[i] += 20.0;
            }
        }
        if let Some(syms) = by_file.get(path) {
            if focus_terms
                .iter()
                .any(|term| syms.iter().any(|s| s.name.to_lowercase().contains(term)))
            {
                personalization[i] += 5.0;
            }
        }
    }
    normalize(&mut personalization);

    let mut rank = personalization.clone();
    let mut out_sum: Vec<f64> = out_edges.iter().map(|edges| edges.values().sum()).collect();
    for _ in 0..PAGERANK_ITERS {
        let mut next = vec![(1.0 - DAMPING) / paths.len() as f64; paths.len()];
        let mut dangling = 0.0;
        for i in 0..paths.len() {
            if out_sum[i] <= f64::EPSILON {
                dangling += rank[i];
                continue;
            }
            for (&j, &w) in &out_edges[i] {
                next[j] += DAMPING * rank[i] * w / out_sum[i];
            }
        }
        // 悬空节点按 personalization 分配，避免 rank 总量泄漏。
        if dangling > 0.0 {
            for i in 0..paths.len() {
                next[i] += DAMPING * dangling * personalization[i];
            }
        }
        rank = next;
        // 数值归一化，防止长迭代后和漂移影响确定性比较。
        normalize(&mut rank);
        out_sum.iter_mut().for_each(|v| {
            if !v.is_finite() {
                *v = 0.0;
            }
        });
    }

    // PageRank 只回答“结构上重要”；焦点词还要回答“这轮和谁有关”。
    // 若只把焦点塞进 personalization，`lib.rs` 这类 mod 汇总文件会靠出边数量
    // 把真正的焦点文件挤到预算外（真实 core/ 实测只出 4 个文件）。
    // 因此排序用 `rank × focus_boost`，并把 boost 写进输出 rank，便于复核。
    let mut focus_boost = vec![1.0f64; paths.len()];
    let focus_lower = focus.trim().to_lowercase();
    for (i, path) in paths.iter().enumerate() {
        let lower_path = path.to_lowercase();
        let stem = path
            .rsplit('/')
            .next()
            .unwrap_or(path)
            .split('.')
            .next()
            .unwrap_or(path)
            .to_lowercase();
        let mut boost = 1.0f64;
        if !focus_lower.is_empty() && lower_path.contains(&focus_lower) {
            boost *= 80.0;
        }
        for term in &focus_terms {
            if lower_path.contains(term) {
                boost *= 4.0;
            }
            if stem == *term {
                boost *= 8.0;
            }
        }
        if let Some(syms) = by_file.get(path) {
            if focus_terms
                .iter()
                .any(|term| syms.iter().any(|s| s.name.to_lowercase().contains(term)))
            {
                boost *= 1.5;
            }
        }
        focus_boost[i] = boost.min(1_000.0);
    }
    let scored: Vec<f64> = (0..paths.len()).map(|i| rank[i] * focus_boost[i]).collect();
    let mut order: Vec<usize> = (0..paths.len()).collect();
    order.sort_by(|&a, &b| {
        scored[b]
            .partial_cmp(&scored[a])
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| paths[a].cmp(&paths[b]))
    });

    // 入边只做解释性统计：它不影响 PageRank（PageRank 用的是出边与悬挂分配），
    // 但能让「为什么这个文件排前面」在工具输出里可核对。
    let mut in_edges = vec![0usize; paths.len()];
    for edges in &out_edges {
        for &dst in edges.keys() {
            in_edges[dst] += 1;
        }
    }

    let budget_chars = budget_tokens.saturating_mul(CHARS_PER_TOKEN);
    let mut text = String::new();
    let mut used_chars = 0usize;
    let mut files: Vec<RepoMapFile> = Vec::new();
    let mut truncated = false;
    for idx in order {
        if files.len() >= 256 {
            truncated = true;
            break;
        }
        let path = &paths[idx];
        let header = if text.is_empty() {
            format!("{path}\n")
        } else {
            format!("\n{path}\n")
        };
        if used_chars + header.chars().count() > budget_chars {
            truncated = true;
            break;
        }
        text.push_str(&header);
        used_chars += header.chars().count();

        let mut kept: Vec<RepoMapSymbol> = Vec::new();
        let mut symbols_truncated = false;
        if let Some(syms) = by_file.get(path) {
            for sym in syms.iter().take(MAX_SYMBOLS_PER_FILE) {
                let line = format!("  {} {} :{}\n", sym.kind, sym.name, sym.line);
                if used_chars + line.chars().count() > budget_chars {
                    truncated = true;
                    symbols_truncated = true;
                    break;
                }
                text.push_str(&line);
                used_chars += line.chars().count();
                kept.push(sym.clone());
            }
            if syms.len() > MAX_SYMBOLS_PER_FILE {
                symbols_truncated = true;
                truncated = true;
            }
        }
        files.push(RepoMapFile {
            path: path.clone(),
            rank: (scored[idx] * 1000.0 * 1000.0).round() / 1000.0,
            symbols: kept,
            symbols_truncated,
            out_edges: out_edges[idx].len(),
            in_edges: in_edges[idx],
        });
    }

    let total_symbols = by_file.values().map(Vec::len).sum();
    let mut notes =
        vec!["引用边来自标识符文本扫描（INFERRED），不是 AST 调用图；只用于排序".to_string()];
    if truncated {
        notes.push("预算不足，地图已截断：提高 maxTokens 或缩小 focus".to_string());
    }
    if total_symbols > 0 && files.is_empty() {
        notes.push("预算连一个文件都放不下".to_string());
    }

    Ok(RepoMap {
        text,
        files,
        total_files: paths.len(),
        total_symbols,
        estimated_tokens: used_chars.div_ceil(CHARS_PER_TOKEN),
        budget_tokens,
        truncated,
        focus: focus_terms,
        notes,
        cached: false,
        elapsed_ms: started.elapsed().as_millis(),
        provenance: RepoMapProvenance::default(),
    })
}

fn normalize(values: &mut [f64]) {
    let sum: f64 = values.iter().copied().filter(|v| v.is_finite()).sum();
    if sum <= f64::EPSILON {
        let n = values.len().max(1) as f64;
        values.iter_mut().for_each(|v| *v = 1.0 / n);
        return;
    }
    values.iter_mut().for_each(|v| {
        *v = if v.is_finite() { *v / sum } else { 0.0 };
    });
}

fn focus_terms(focus: &str) -> Vec<String> {
    // 扩展名和目录名不是“焦点”，否则 focus=src/agent/runtime.rs 会让所有文件
    // 都因为命中 `src`/`rs` 而得到同样的 personalization。
    const NOISE: &[&str] = &[
        "rs", "ts", "tsx", "js", "jsx", "vue", "py", "go", "md", "json", "toml", "yaml", "yml",
        "src", "lib", "bin", "test", "tests",
    ];
    let mut terms: Vec<String> = focus
        .split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-' || c == '/' || c == '.'))
        .map(|s| s.trim().to_lowercase())
        .filter(|s| s.chars().count() >= 2 && !NOISE.contains(&s.as_str()))
        .collect();
    terms.sort();
    terms.dedup();
    terms.truncate(12);
    terms
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn temp_workspace(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "marguerite-repo-map-{}-{}-{}",
            tag,
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        dir
    }

    fn write(root: &Path, rel: &str, text: &str) {
        let path = root.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn index(root: &Path) -> ProjectIndex {
        let db = root.join(".idx");
        let idx = ProjectIndex::open(root, &db).unwrap();
        idx.refresh().unwrap();
        idx
    }

    #[test]
    fn focus_file_and_its_referenced_definitions_rank_first() {
        let root = temp_workspace("focus");
        write(
            &root,
            "src/alpha.rs",
            "pub fn alpha() {}\npub fn shared() {}\n",
        );
        write(
            &root,
            "src/beta.rs",
            "use crate::alpha;\npub fn beta() { alpha(); shared(); }\n",
        );
        write(&root, "src/gamma.rs", "pub fn gamma() {}\n");
        let idx = index(&root);
        let map = build(&idx, "beta", 512).unwrap();
        assert!(!map.files.is_empty());
        assert_eq!(map.files[0].path, "src/beta.rs", "焦点文件必须排第一");
        assert!(
            map.files.iter().any(|f| f.path == "src/alpha.rs"),
            "被引用定义所在文件必须进入地图: {:?}",
            map.files.iter().map(|f| &f.path).collect::<Vec<_>>()
        );
        assert!(map.text.contains("beta"));
        assert!(map.text.contains("shared"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn budget_is_a_hard_character_cap_and_reports_truncation() {
        let root = temp_workspace("budget");
        for i in 0..20 {
            write(
                &root,
                &format!("src/file{i}.rs"),
                &format!("pub fn function_{i}() {{}}\n"),
            );
        }
        let idx = index(&root);
        let map = build(&idx, "", 64).unwrap();
        assert!(map.estimated_tokens <= map.budget_tokens);
        assert!(map.text.chars().count() <= map.budget_tokens * CHARS_PER_TOKEN);
        assert!(map.truncated, "20 个文件不可能在 64 token 内全放下");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn same_input_is_byte_deterministic() {
        let root = temp_workspace("determinism");
        write(&root, "src/a.rs", "pub fn a() { b(); }\n");
        write(&root, "src/b.rs", "pub fn b() {}\n");
        let idx = index(&root);
        let a = build(&idx, "a", 256).unwrap();
        let b = build(&idx, "a", 256).unwrap();
        assert_eq!(a.text, b.text);
        assert_eq!(a.files, b.files);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn empty_index_returns_empty_map_not_fake_symbols() {
        let root = temp_workspace("empty");
        let idx = ProjectIndex::open(&root, &root.join(".idx")).unwrap();
        let map = build(&idx, "", 256).unwrap();
        assert!(map.text.is_empty());
        assert!(map.files.is_empty());
        assert_eq!(map.total_files, 0);
        assert!(map.notes.iter().any(|n| n.contains("索引为空")));
        let _ = std::fs::remove_dir_all(root);
    }
}
