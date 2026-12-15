//! Repo Wiki 生成：codeintel 索引 → 确定性 wiki 页 → PageStore（知识页消费面）。
//!
//! 对标 Qoder Repo Wiki（2026-11-22 实测：其为该平台核心卖点；调研见
//! `docs/prd/2026-11-22-memory-kb-context-research.md`）：为代码库自动生成可导航
//! 文档。本实现是**确定性、离线**的：数据源 = `CodeIntel::repo_map`（PageRank
//! 排序，同输入逐字节相同）+ `CodeIntel::stats`（真实总量），不调 LLM、不触网。
//! LLM 摘要增强是后续注入点（`generate` 的签名不变，页面渲染层可替换）。
//!
//! # 三条诚实边界
//!
//! 1. **覆盖面受 repo_map 预算约束**（`HARD_MAX_TOKENS`）：wiki 只收录排序靠前的
//!    文件；总览页如实标注索引总量 vs 收录量与 `truncated` 标志，不冒充全量。
//! 2. **符号边是推断标识符边，不是 AST 调用边**（repo_map provenance 原样带上），
//!    页面里写明「只用于导航/权重」。
//! 3. **空索引 → 报错**并提示先跑 `codeintel.index`，不偷偷触发全量扫描
//!    （与 `repo_map::build` 的约定一致）。
//!
//! # 幂等
//!
//! 页面打两个 tag：族标签 [`WIKI_TAG`] + 项目标签 `repo-wiki:<name>`。重复生成时
//! 只摘除**本项目**的旧页（按项目标签匹配），手写页与其他项目的 wiki 页不动。

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{bail, Result};
use chrono::TimeZone;
use serde::Serialize;

use crate::codeintel::repo_map::{RepoMap, HARD_MAX_TOKENS};
use crate::codeintel::CodeIntel;
use crate::memory::PageStore;

/// 页面族标签（所有 repo-wiki 页共有）。
pub const WIKI_TAG: &str = "repo-wiki";
/// 模块页数量上限：再大的仓库也不无限出页（总览页恒有，模块页取权重最高的前 N 组）。
pub const MAX_MODULE_PAGES: usize = 40;
/// 总览页「高权重文件」表的行数上限。
const OVERVIEW_TOP_FILES: usize = 30;
/// 模块页内单文件列出的符号上限（与 repo_map 的口径一致，防符号墙）。
const MODULE_SYMBOLS_PER_FILE: usize = 16;

/// 一次生成的结果报告（RPC 原样返回，UI 可直接展示）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WikiReport {
    /// 本次写入的页面总数（总览 1 + 模块页）。
    pub pages_created: usize,
    /// 幂等清理掉的旧页数（同项目标签）。
    pub removed_stale: usize,
    pub overview_title: String,
    pub module_pages: usize,
    /// 地图收录的文件数（受预算约束，≤ total_files）。
    pub files_in_map: usize,
    /// 地图收录的符号数。
    pub symbols_in_map: usize,
    /// 索引真实总量（`CodeIntel::stats`）。
    pub total_files: usize,
    pub total_symbols: usize,
    /// 地图是否被预算截断（true 时页面里如实标注）。
    pub truncated: bool,
}

/// 页面项目标签：幂等清理的匹配依据。
fn project_tag(workspace: &Path) -> String {
    format!("{WIKI_TAG}:{}", workspace_name(workspace))
}

/// wiki 页标题里的项目名：canonicalize 后取目录名（与索引缓存键同口径）。
pub fn workspace_name(workspace: &Path) -> String {
    let canonical = workspace
        .canonicalize()
        .unwrap_or_else(|_| workspace.to_path_buf());
    canonical
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "workspace".to_string())
}

/// 文件的父目录（模块分组键）；根目录文件归入 `(root)`。
fn module_of(path: &str) -> &str {
    match path.rsplit_once('/') {
        Some((dir, _)) if !dir.is_empty() => dir,
        _ => "(root)",
    }
}

fn iso_utc(at_ms: u64) -> String {
    chrono::Utc
        .timestamp_millis_opt(at_ms as i64)
        .single()
        .map(|dt| dt.format("%Y-%m-%d %H:%M:%S UTC").to_string())
        .unwrap_or_else(|| format!("at_ms={at_ms}"))
}

/// 生成（或刷新）workspace 的 Repo Wiki 页面。
///
/// `store` 由调用方注入（RPC 用 `open_default`，单测用 `open_at` 隔离目录）；
/// `at_ms` 显式传入而非内部取钟——同输入同 `at_ms` 必须产出逐字节相同的页面。
pub fn generate(workspace: &Path, store: &mut PageStore, at_ms: u64) -> Result<WikiReport> {
    let (files_total, symbols_total, _chunks) = CodeIntel::stats(workspace)?;
    if files_total == 0 {
        bail!("索引为空：请先对该 workspace 执行 codeintel.index，再生成 Repo Wiki");
    }
    let map = CodeIntel::repo_map(workspace, "", HARD_MAX_TOKENS)?;
    let name = workspace_name(workspace);
    let ptag = project_tag(workspace);
    let symbols_in_map: usize = map.files.iter().map(|f| f.symbols.len()).sum();

    // 幂等：先摘除本项目旧页。list → 收集 id → remove，避开借用冲突。
    let stale: Vec<String> = store
        .list()
        .iter()
        .filter(|p| p.tags.iter().any(|t| t == &ptag))
        .map(|p| p.id.clone())
        .collect();
    let removed_stale = stale.len();
    for id in stale {
        store.remove(&id)?;
    }

    let overview_title = format!("Repo Wiki · {name}");
    let overview = render_overview(
        &name,
        at_ms,
        files_total,
        symbols_total,
        symbols_in_map,
        &map,
    );
    let mut pages_created = 1;
    store.create(&overview_title, &overview, &[WIKI_TAG, ptag.as_str()])?;

    // 模块页：按文件父目录分组，组内权重求和降序（同分按目录名字典序，保证确定性），
    // 取前 MAX_MODULE_PAGES 组。
    let mut groups: BTreeMap<&str, (f64, usize)> = BTreeMap::new();
    for f in &map.files {
        let entry = groups.entry(module_of(&f.path)).or_insert((0.0, 0));
        entry.0 += f.rank;
        entry.1 += 1;
    }
    let mut dirs: Vec<(&str, f64)> = groups.iter().map(|(d, (r, _))| (*d, *r)).collect();
    dirs.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(b.0)));

    let mut module_pages = 0usize;
    for (dir, _) in dirs.iter().take(MAX_MODULE_PAGES) {
        let title = format!("Repo Wiki · {name} · {dir}");
        let content = render_module(&name, dir, at_ms, &map);
        store.create(&title, &content, &[WIKI_TAG, ptag.as_str()])?;
        pages_created += 1;
        module_pages += 1;
    }

    Ok(WikiReport {
        pages_created,
        removed_stale,
        overview_title,
        module_pages,
        files_in_map: map.files.len(),
        symbols_in_map,
        total_files: files_total,
        total_symbols: symbols_total,
        truncated: map.truncated,
    })
}

/// 声明段：所有页面共用，把「推断边」边界写在每一页上（单页被摘出引用时也不失真）。
fn provenance_note(map: &RepoMap) -> String {
    format!(
        "> 排序来自 {}（标识符推断边 + PageRank，代数 {}），**不是 AST 调用关系**；只用于导航与权重。",
        map.provenance.terminal_owner, map.provenance.index_generation
    )
}

fn render_overview(
    name: &str,
    at_ms: u64,
    files_total: usize,
    symbols_total: usize,
    symbols_in_map: usize,
    map: &RepoMap,
) -> String {
    let mut out = String::new();
    out.push_str(&format!("# Repo Wiki · {name}\n\n"));
    out.push_str(&format!(
        "> 由 codeintel 索引确定性生成（无 LLM、不联网）；重新生成即刷新。生成时间：{}。\n\n",
        iso_utc(at_ms)
    ));
    out.push_str(&provenance_note(map));
    out.push_str("\n\n## 规模\n\n");
    out.push_str(&format!(
        "- 索引总量：{files_total} 文件 / {symbols_total} 符号\n"
    ));
    out.push_str(&format!(
        "- 本图收录：{} 文件 / {symbols_in_map} 符号（预算 {} tokens{}）\n",
        map.files.len(),
        map.budget_tokens,
        if map.truncated {
            "，已截断：未收录文件不在下列页面中"
        } else {
            ""
        }
    ));
    out.push_str("\n## 高权重文件\n\n");
    out.push_str("| 文件 | 权重 | 符号 |\n|---|---|---|\n");
    for f in map.files.iter().take(OVERVIEW_TOP_FILES) {
        let syms: Vec<String> = f
            .symbols
            .iter()
            .take(6)
            .map(|s| format!("`{}` {}", s.name, s.kind))
            .collect();
        let more = if f.symbols.len() > 6 {
            format!(" 等 {} 个", f.symbols.len())
        } else {
            String::new()
        };
        out.push_str(&format!(
            "| `{}` | {:.1} | {}{more} |\n",
            f.path,
            f.rank,
            syms.join("、")
        ));
    }
    out
}

fn render_module(name: &str, dir: &str, at_ms: u64, map: &RepoMap) -> String {
    let mut out = String::new();
    out.push_str(&format!("# Repo Wiki · {name} · {dir}\n\n"));
    out.push_str(&format!(
        "> 生成时间：{}。本组权重和为组内文件 rank 之和（越大越应先看）。\n\n",
        iso_utc(at_ms)
    ));
    out.push_str(&provenance_note(map));
    out.push_str("\n\n## 文件\n");
    let mut files: Vec<&_> = map
        .files
        .iter()
        .filter(|f| module_of(&f.path) == dir)
        .collect();
    // map.files 已按 rank 降序；filter 保序，无需再排。
    for f in files.drain(..) {
        out.push_str(&format!("\n### `{}`（权重 {:.1}）\n\n", f.path, f.rank));
        if f.symbols.is_empty() {
            out.push_str("- （无定义类符号；可能是纯数据/配置文件）\n");
            continue;
        }
        for s in f.symbols.iter().take(MODULE_SYMBOLS_PER_FILE) {
            out.push_str(&format!("- `{}` **{}**（L{}）\n", s.kind, s.name, s.line));
        }
        if f.symbols_truncated || f.symbols.len() > MODULE_SYMBOLS_PER_FILE {
            out.push_str(&format!(
                "- …（其余 {} 个符号从略）\n",
                f.symbols.len().saturating_sub(MODULE_SYMBOLS_PER_FILE)
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistence::config::Config;
    use std::path::PathBuf;

    fn tmp_root(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "marguerite-wiki-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    fn write(p: &Path, content: &str) {
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(p, content).unwrap();
    }

    #[test]
    fn generates_overview_and_module_pages_and_is_idempotent() {
        let root = tmp_root("gen");
        let ws = root.join("ws");
        write(
            &ws.join("src/lib.rs"),
            "pub fn alpha() {}\npub struct Beta;\n",
        );
        write(&ws.join("src/util.rs"), "pub fn gamma() { alpha(); }\n");
        // 索引库落 config_dir/codeintel：override 到 temp，绝不污染真实数据目录。
        Config::set_config_dir_override(root.join("config"));
        CodeIntel::index(&ws).expect("测试 workspace 应可索引");

        let mut store = PageStore::open_at(root.join("pages.json")).unwrap();
        let r1 = generate(&ws, &mut store, 1_700_000_000_000).expect("首次生成应成功");
        assert!(r1.pages_created >= 2, "总览 + 至少一个模块页：{r1:?}");
        assert_eq!(r1.module_pages, r1.pages_created - 1);
        assert_eq!(r1.removed_stale, 0);
        assert_eq!(store.len(), r1.pages_created);
        assert!(
            r1.total_files >= 2 && r1.total_symbols >= 3,
            "stats 必须来自真实索引：{r1:?}"
        );

        // list() 借用 store：先克隆出 owned 内容，再进入下一次 &mut generate。
        let overview_content = store
            .list()
            .into_iter()
            .find(|p| p.title == r1.overview_title)
            .map(|p| {
                let content = p.content.clone();
                let tagged = p.tags.iter().any(|t| t == WIKI_TAG);
                (content, tagged)
            })
            .expect("总览页必须存在");
        assert!(overview_content.0.contains("alpha"), "高权重文件表应含符号");
        assert!(
            overview_content.0.contains("不是 AST 调用关系"),
            "诚实边界声明不可缺"
        );
        assert!(overview_content.1, "页面必须带族标签");

        // 幂等：再生成不堆积，旧页全部被摘除后重建。
        let r2 = generate(&ws, &mut store, 1_700_000_000_000).expect("二次生成应成功");
        assert_eq!(r2.removed_stale, r1.pages_created);
        assert_eq!(store.len(), r2.pages_created, "重复生成不得堆积页面");

        // 确定性：同 at_ms → 总览内容逐字节相同。
        let overview_content2 = store
            .list()
            .into_iter()
            .find(|p| p.title == r2.overview_title)
            .map(|p| p.content.clone())
            .unwrap();
        assert_eq!(
            overview_content.0, overview_content2,
            "同输入同 at_ms 必须逐字节一致"
        );

        // 测试临时目录清理失败可忽略（.ok() 显式弃果，不用 let-discard 形态）。
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn empty_index_reports_actionable_error() {
        let root = tmp_root("empty");
        let ws = root.join("ws-empty");
        std::fs::create_dir_all(&ws).unwrap();
        Config::set_config_dir_override(root.join("config"));
        let mut store = PageStore::open_at(root.join("pages.json")).unwrap();
        let err = generate(&ws, &mut store, 1).expect_err("空索引必须报错而非静默出空页");
        let msg = err.to_string();
        assert!(
            msg.contains("codeintel.index"),
            "错误信息必须给出下一步动作：{msg}"
        );
        assert_eq!(store.len(), 0, "报错路径不得写任何页面");
        // 测试临时目录清理失败可忽略（.ok() 显式弃果，不用 let-discard 形态）。
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn module_grouping_is_deterministic_and_capped() {
        // module_of 的分组口径：目录路径 / 根文件归 (root)。
        assert_eq!(module_of("core/src/context/session.rs"), "core/src/context");
        assert_eq!(module_of("README.md"), "(root)");
        assert_eq!(module_of("/leading.rs"), "(root)");
        // 排序确定性：同权重按目录名字典序。
        let mut dirs = [("b", 1.0f64), ("a", 1.0), ("c", 2.0)];
        dirs.sort_by(|x, y| y.1.total_cmp(&x.1).then_with(|| x.0.cmp(y.0)));
        assert_eq!(
            dirs.iter().map(|d| d.0).collect::<Vec<_>>(),
            vec!["c", "a", "b"]
        );
    }
}
