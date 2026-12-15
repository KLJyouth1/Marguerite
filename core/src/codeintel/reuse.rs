//! 复用清单（Reuse Catalog）：生成前「先查已有组件」的可检索底座。
//!
//! 借鉴 Ponytail 的纪律但不抄它的实现（2026-11-03 调研：它的 2KB 正则地图
//! 只有名字+目录，代码量/成本减半未被复现）。这里直接复用仓库自有的
//! tree-sitter + SQLite：从真实源码扫描五类可复用对象，落库可增量重建：
//!
//! - `component`：`webui/src/**/*.vue` 的文件名（或 `defineOptions({name})`）、
//!   `defineProps` 属性与 `defineEmits` 事件；
//! - `token`：`webui/src/**/*.css|scss` 里的 CSS 自定义属性（`--name: value`）；
//! - `function` / `trait`：`core/src`、`tui/src`、`gui/src-tauri/src` 里带
//!   `pub` 可见性的函数与 trait（签名含参数与返回类型）；
//! - `rpc`：`core/src/gateway/protocol.rs::SUPPORTED_METHODS` 的真实方法名，
//!   签名取 `methods.rs` 分派臂（无分派臂时标 `declared`）。
//!
//! `refs` 的口径是**被引用文件数**：目标源码根里出现过该标识符的文件数，
//! 不含定义文件本身（注释与字符串也会计入，这是有意的保守口径——宁可高估
//! 复用价值，也不漏掉模板里的引用）。
//!
//! 增量：`reuse_files(path, mtime, size)` 指纹决定是否重解析条目；
//! 引用计数每轮重建都重算（读文件比维护反向索引便宜，且不会因漏更新而漂移）。

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use regex::Regex;
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use tree_sitter::{Node, Parser};

pub const KIND_COMPONENT: &str = "component";
pub const KIND_TOKEN: &str = "token";
pub const KIND_FUNCTION: &str = "function";
pub const KIND_TRAIT: &str = "trait";
pub const KIND_RPC: &str = "rpc";

/// 单文件进入清单的体积上限：超大生成物不参与（避免把 dist/压缩产物当组件）。
pub const MAX_REUSE_FILE_BYTES: u64 = 2_097_152;

/// 清单新鲜度窗口：超过它，下一次检索/前置检查自动做一次增量重建。
/// 这样「不手工维护」不只是有重建按钮，而是默认就会跟上源码变化。
pub const REUSE_CATALOG_TTL_SECS: u64 = 300;

/// 参与扫描的源码根（相对 workspace）。不存在就跳过，绝不臆造条目。
const SOURCE_ROOTS: &[&str] = &["webui/src", "core/src", "tui/src", "gui/src-tauri/src"];

/// 复用清单条目
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReuseEntry {
    /// workspace 相对路径（统一 `/` 分隔）
    pub path: String,
    /// 组件名 / token 名 / 函数名 / trait 名 / RPC 方法名
    pub name: String,
    /// component | token | function | trait | rpc
    pub kind: String,
    /// props/events、token 值、函数签名、RPC 分派目标
    pub signature: String,
    /// 被引用文件数（不含定义文件）
    pub refs: usize,
    /// 文件最后修改时间（epoch 秒）
    pub mtime: u64,
    /// 定义所在行（1 基）
    pub line: usize,
}

/// 清单重建报告
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReuseReport {
    pub files_total: usize,
    pub files_updated: usize,
    pub files_unchanged: usize,
    pub files_removed: usize,
    pub files_skipped: usize,
    pub entries_total: usize,
    pub by_kind: BTreeMap<String, usize>,
    pub roots: Vec<String>,
    pub elapsed_ms: u64,
}

/// 清单统计（供 `code.reuse.stats`）
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReuseStats {
    pub entries_total: usize,
    pub distinct_names: usize,
    pub files_indexed: usize,
    pub by_kind: BTreeMap<String, usize>,
    /// 最近一次重建时间（epoch 秒；0 = 从未重建）
    pub built_at: u64,
}

/// 一次复用检索的审计记录
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReuseSearchAudit {
    pub id: i64,
    pub query: String,
    pub keywords: Vec<String>,
    pub hit_count: usize,
    pub top_hits: Vec<String>,
    pub created_at: i64,
}

/// 一次 use_skill 前置检查的审计记录
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReuseDecisionAudit {
    pub id: i64,
    pub skill: String,
    /// reuse | new | blocked
    pub decision: String,
    /// none | search_empty | catalog_empty | user_request
    pub exemption: String,
    pub reason: String,
    pub query: String,
    pub keywords: Vec<String>,
    pub hit_count: usize,
    pub top_hits: Vec<String>,
    pub created_at: i64,
}

/// 建表（幂等）。由 `ProjectIndex::open` 调用，旧库自动获得新表。
pub fn ensure_schema(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS reuse_files(
            path TEXT PRIMARY KEY,
            mtime INTEGER NOT NULL,
            size INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS reuse_entries(
            path TEXT NOT NULL,
            name TEXT NOT NULL,
            kind TEXT NOT NULL,
            signature TEXT NOT NULL DEFAULT '',
            refs INTEGER NOT NULL DEFAULT 0,
            mtime INTEGER NOT NULL DEFAULT 0,
            line INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY(path, kind, name)
         );
         CREATE INDEX IF NOT EXISTS idx_reuse_name ON reuse_entries(name);
         CREATE INDEX IF NOT EXISTS idx_reuse_kind ON reuse_entries(kind);
         CREATE TABLE IF NOT EXISTS reuse_meta(
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
         );
         CREATE TABLE IF NOT EXISTS reuse_searches(
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            workspace TEXT NOT NULL,
            query TEXT NOT NULL,
            keywords TEXT NOT NULL,
            hit_count INTEGER NOT NULL,
            top_hits TEXT NOT NULL,
            created_at INTEGER NOT NULL
         );
         CREATE TABLE IF NOT EXISTS reuse_decisions(
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            workspace TEXT NOT NULL,
            skill TEXT NOT NULL,
            decision TEXT NOT NULL,
            exemption TEXT NOT NULL,
            reason TEXT NOT NULL,
            query TEXT NOT NULL,
            keywords TEXT NOT NULL,
            hit_count INTEGER NOT NULL,
            top_hits TEXT NOT NULL,
            created_at INTEGER NOT NULL
         );",
    )
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn mtime_secs(path: &Path) -> u64 {
    path.metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 与 `codeintel::acquire` 一致的 workspace 键（审计记录按它归属）。
pub fn workspace_key(workspace: &Path) -> String {
    workspace
        .canonicalize()
        .unwrap_or_else(|_| workspace.to_path_buf())
        .to_string_lossy()
        .to_string()
}

fn identifier_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        // 允许 `--token` 前缀与点分 RPC 名（`codeintel.search`）；这样同一套
        // 词法就能同时服务组件名、token、函数名与 RPC 方法名。
        Regex::new(r"(?:--)?[A-Za-z_][A-Za-z0-9_-]*(?:\.[A-Za-z_][A-Za-z0-9_-]*)*")
            .expect("复用清单标识符正则必须可编译")
    })
}

fn compact_ws(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn truncate(text: &str, max: usize) -> String {
    let mut out: String = text.chars().take(max).collect();
    if text.chars().count() > max {
        out.push('…');
    }
    out
}

fn is_skipped_dir(name: &str) -> bool {
    matches!(
        name,
        ".git"
            | "node_modules"
            | "target"
            | "dist"
            | "build"
            | "out"
            | ".next"
            | "coverage"
            | "__snapshots__"
            | ".versions"
    )
}

fn is_catalog_ext(ext: &str) -> bool {
    matches!(ext, "vue" | "css" | "scss" | "rs")
}

/// 目录遍历上限：防止符号链接环与超深目录造成无界递归。
const MAX_WALK_DEPTH: usize = 32;
const MAX_WALK_FILES: usize = 50_000;

fn walk_sources(root: &Path, out: &mut Vec<PathBuf>) {
    walk_sources_inner(root, out, 0);
}

fn walk_sources_inner(dir: &Path, out: &mut Vec<PathBuf>, depth: usize) {
    if depth >= MAX_WALK_DEPTH || out.len() >= MAX_WALK_FILES {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        // 不跟随符号链接，避免链接环；深度与文件数双重上限。
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        if file_type.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if !is_skipped_dir(name) {
                walk_sources_inner(&path, out, depth + 1);
            }
        } else if file_type.is_file() {
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
            if is_catalog_ext(ext) {
                out.push(path);
                if out.len() >= MAX_WALK_FILES {
                    return;
                }
            }
        }
    }
}

fn existing_roots(workspace: &Path) -> Vec<PathBuf> {
    SOURCE_ROOTS
        .iter()
        .map(|rel| workspace.join(rel))
        .filter(|p| p.is_dir())
        .collect()
}

/* ── Vue 组件 ─────────────────────────────────────────────────────────── */

fn push_unique(out: &mut Vec<String>, name: &str) {
    if !out.iter().any(|n| n == name) {
        out.push(name.to_string());
    }
}

/// 取同文件里 `interface X {...}` / `type X = {...}` 的正文（props/emits 类型常单独声明）。
fn local_type_body(content: &str, name: &str) -> Option<String> {
    let pattern = format!(
        r"(?:interface|type)\s+{}\s*(?:=\s*)?(?:[^{{]*)?\{{([\s\S]*?)\}}",
        regex::escape(name)
    );
    let re = Regex::new(&pattern).ok()?;
    re.captures(content).map(|caps| caps[1].to_string())
}

/// 从类型正文里提炼属性名（`foo: string; bar?: number`）。
fn prop_names(body: &str, out: &mut Vec<String>) {
    let Ok(name_re) = Regex::new(r"([A-Za-z_][A-Za-z0-9_]*)\s*(?:\?|:)") else {
        return;
    };
    for caps in name_re.captures_iter(body) {
        push_unique(out, &caps[1]);
    }
}

/// 从 `defineProps` 的泛型/对象/数组/命名类型四种写法里取属性名。
fn extract_props(content: &str) -> Vec<String> {
    let mut out = Vec::new();
    for pattern in [
        r"defineProps\s*<\s*\{([\s\S]*?)\}\s*>",
        r"defineProps\s*\(\s*\{([\s\S]*?)\}\s*\)",
    ] {
        let Ok(re) = Regex::new(pattern) else {
            continue;
        };
        if let Some(caps) = re.captures(content) {
            prop_names(&caps[1], &mut out);
            if !out.is_empty() {
                return out;
            }
        }
    }
    // `defineProps<Props>()`：Props 在同文件 interface/type 里声明（常见于大组件）。
    if let Ok(re) = Regex::new(r"defineProps\s*<\s*([A-Za-z_][A-Za-z0-9_]*)\s*>") {
        if let Some(caps) = re.captures(content) {
            if let Some(body) = local_type_body(content, &caps[1]) {
                prop_names(&body, &mut out);
                if !out.is_empty() {
                    return out;
                }
            }
        }
    }
    if let Ok(re) = Regex::new(r"defineProps\s*\(\s*\[([\s\S]*?)\]\s*\)") {
        if let Some(caps) = re.captures(content) {
            if let Ok(quoted) = Regex::new(r#"['"]([^'"]+)['"]"#) {
                for caps in quoted.captures_iter(&caps[1]) {
                    push_unique(&mut out, &caps[1]);
                }
            }
        }
    }
    out
}

/// 从 `defineEmits` 的类型/数组/对象写法里取事件名。
fn extract_emits(content: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if let Ok(re) = Regex::new(r"defineEmits\s*<\s*\{([\s\S]*?)\}\s*>") {
        if let Some(caps) = re.captures(content) {
            collect_quoted(&mut out, &caps[1]);
        }
    }
    if out.is_empty() {
        for pattern in [
            r"defineEmits\s*\(\s*\[([\s\S]*?)\]\s*\)",
            r"defineEmits\s*\(\s*\{([\s\S]*?)\}\s*\)",
        ] {
            let Ok(re) = Regex::new(pattern) else {
                continue;
            };
            if let Some(caps) = re.captures(content) {
                collect_quoted(&mut out, &caps[1]);
                break;
            }
        }
    }
    // `defineEmits<Emits>()`：事件类型在同文件 interface/type 里声明。
    if out.is_empty() {
        if let Ok(re) = Regex::new(r"defineEmits\s*<\s*([A-Za-z_][A-Za-z0-9_]*)\s*>") {
            if let Some(caps) = re.captures(content) {
                if let Some(body) = local_type_body(content, &caps[1]) {
                    collect_quoted(&mut out, &body);
                }
            }
        }
    }
    out
}

fn collect_quoted(out: &mut Vec<String>, body: &str) {
    if let Ok(re) = Regex::new(r#"['"]([^'"]+)['"]"#) {
        for caps in re.captures_iter(body) {
            push_unique(out, &caps[1]);
        }
    }
}

fn vue_component_name(content: &str, path: &Path) -> String {
    // defineOptions({ name: 'X' }) 是显式组件名；没有就退回文件名。
    let explicit = Regex::new(r#"defineOptions\s*\(\s*\{[\s\S]*?name\s*:\s*['"]([^'"]+)['"]"#)
        .ok()
        .and_then(|re| re.captures(content))
        .map(|caps| caps[1].to_string())
        .filter(|n| !n.trim().is_empty());
    explicit.unwrap_or_else(|| {
        path.file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown")
            .to_string()
    })
}

fn extract_component(content: &str, path: &Path, rel: &str, mtime: u64) -> ReuseEntry {
    let name = vue_component_name(content, path);
    let props = extract_props(content);
    let emits = extract_emits(content);
    let mut parts = Vec::new();
    if !props.is_empty() {
        parts.push(format!("props: {}", props.join(", ")));
    }
    if !emits.is_empty() {
        parts.push(format!("emits: {}", emits.join(", ")));
    }
    let signature = truncate(&parts.join("; "), 240);
    let line = content
        .find(&name)
        .map(|i| content[..i].matches('\n').count() + 1)
        .unwrap_or(1);
    ReuseEntry {
        path: rel.to_string(),
        name,
        kind: KIND_COMPONENT.to_string(),
        signature,
        refs: 0,
        mtime,
        line,
    }
}

/* ── CSS token ────────────────────────────────────────────────────────── */

fn extract_tokens(content: &str, rel: &str, mtime: u64) -> Vec<ReuseEntry> {
    let Ok(re) = Regex::new(r"(?m)^\s*--([A-Za-z0-9_-]+)\s*:\s*([^;{}]+);") else {
        return Vec::new();
    };
    let mut seen: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for caps in re.captures_iter(content) {
        let name = format!("--{}", &caps[1]);
        if !seen.insert(name.clone()) {
            continue;
        }
        let start = caps.get(0).map(|m| m.start()).unwrap_or(0);
        out.push(ReuseEntry {
            path: rel.to_string(),
            name,
            kind: KIND_TOKEN.to_string(),
            signature: truncate(&compact_ws(&caps[2]), 120),
            refs: 0,
            mtime,
            line: content[..start].matches('\n').count() + 1,
        });
    }
    out
}

/* ── Rust 公共函数 / trait ────────────────────────────────────────────── */

fn is_public_item(node: Node, code: &str) -> bool {
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if child.kind() == "visibility_modifier"
            && code[child.start_byte()..child.end_byte()]
                .trim_start()
                .starts_with("pub")
        {
            return true;
        }
    }
    false
}

fn rust_signature(node: Node, code: &str) -> String {
    let start = node.start_byte();
    let end = node
        .child_by_field_name("body")
        .map(|body| body.start_byte())
        .unwrap_or_else(|| node.end_byte());
    let raw = &code[start..end.min(code.len())];
    let cut = raw.find(['{', ';']).unwrap_or(raw.len());
    truncate(&compact_ws(&raw[..cut]), 240)
}

fn is_cfg_test_module(node: Node, code: &str) -> bool {
    // tree-sitter-rust 的 `#[cfg(test)]` 是 `mod_item` 的**前置兄弟节点**，
    // 不是子节点（2026-11-03 实测：按 children 查永远为 false）。
    let mut prev = node.prev_sibling();
    while let Some(item) = prev {
        if item.kind() != "attribute_item" {
            break;
        }
        let text = &code[item.start_byte()..item.end_byte()];
        if text.contains("cfg(test)") || text.contains("cfg(all(test") {
            return true;
        }
        prev = item.prev_sibling();
    }
    false
}

fn walk_rust(node: Node, code: &str, rel: &str, mtime: u64, out: &mut Vec<ReuseEntry>) {
    // `#[cfg(test)] mod tests` 里的 pub 辅助函数不是产品复用对象：跳过整棵子树。
    if node.kind() == "mod_item" && is_cfg_test_module(node, code) {
        return;
    }
    let kind = match node.kind() {
        "function_item" => Some(KIND_FUNCTION),
        "trait_item" => Some(KIND_TRAIT),
        _ => None,
    };
    if let Some(kind) = kind {
        if is_public_item(node, code) {
            if let Some(name_node) = node.child_by_field_name("name") {
                if let Ok(name) = name_node.utf8_text(code.as_bytes()) {
                    if !name.trim().is_empty() {
                        out.push(ReuseEntry {
                            path: rel.to_string(),
                            name: name.to_string(),
                            kind: kind.to_string(),
                            signature: rust_signature(node, code),
                            refs: 0,
                            mtime,
                            line: name_node.start_position().row + 1,
                        });
                    }
                }
            }
        }
    }
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        walk_rust(child, code, rel, mtime, out);
    }
}

fn extract_rust(content: &str, rel: &str, mtime: u64) -> Vec<ReuseEntry> {
    let mut parser = Parser::new();
    if parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .is_err()
    {
        return Vec::new();
    }
    let Some(tree) = parser.parse(content, None) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    walk_rust(tree.root_node(), content, rel, mtime, &mut out);
    out
}

/* ── RPC 方法 ─────────────────────────────────────────────────────────── */

fn parse_supported_methods(text: &str) -> Vec<String> {
    let Some(start) = text.find("pub const SUPPORTED_METHODS") else {
        return Vec::new();
    };
    let Some(open) = text[start..].find("&[") else {
        return Vec::new();
    };
    let open = start + open;
    let Some(close) = text[open..].find("];") else {
        return Vec::new();
    };
    let body = &text[open..open + close];
    // 先剥行注释，否则注释里的示例方法名会混进清单。
    let body = body
        .lines()
        .map(|line| {
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") {
                ""
            } else {
                match line.find("//") {
                    Some(i) => &line[..i],
                    None => line,
                }
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let Ok(re) = Regex::new(r#""([^"]+)""#) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for caps in re.captures_iter(&body) {
        let name = caps[1].to_string();
        if !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

fn parse_dispatch_arms(text: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let Ok(re) = Regex::new(r#"(?m)^[ \t]{4,}"([A-Za-z0-9_.]+)"\s*(?:\|\s*"[^"]+"\s*)*=>\s*(.+)$"#)
    else {
        return out;
    };
    for caps in re.captures_iter(text) {
        let name = caps[1].to_string();
        let target = truncate(&compact_ws(&caps[2]), 200);
        out.entry(name).or_insert(target);
    }
    out
}

fn rpc_entries(workspace: &Path, seen: &mut HashSet<String>) -> Vec<ReuseEntry> {
    let protocol_rel = "core/src/gateway/protocol.rs";
    let protocol_path = workspace.join(protocol_rel);
    let Ok(protocol) = std::fs::read_to_string(&protocol_path) else {
        return Vec::new();
    };
    let names = parse_supported_methods(&protocol);
    if names.is_empty() {
        return Vec::new();
    }
    // 签名取真实分派臂；文件缺失时退回 `declared`，绝不编造实现。
    let arms = std::fs::read_to_string(workspace.join("core/src/gateway/methods.rs"))
        .map(|text| parse_dispatch_arms(&text))
        .unwrap_or_default();
    let mtime = mtime_secs(&protocol_path);
    let mut out = Vec::new();
    for name in names {
        let needle = format!("\"{name}\"");
        let line = protocol
            .find(&needle)
            .map(|i| protocol[..i].matches('\n').count() + 1)
            .unwrap_or(1);
        let signature = arms
            .get(&name)
            .cloned()
            .unwrap_or_else(|| "declared".to_string());
        // `SUPPORTED_METHODS` 是权威清单，但同名重复（历史登记）只保留一条。
        if !seen.insert(format!("{protocol_rel}|{KIND_RPC}|{name}")) {
            continue;
        }
        out.push(ReuseEntry {
            path: protocol_rel.to_string(),
            name,
            kind: KIND_RPC.to_string(),
            signature,
            refs: 0,
            mtime,
            line,
        });
    }
    out
}

/* ── 重建 ─────────────────────────────────────────────────────────────── */

fn entries_total(conn: &Connection) -> rusqlite::Result<usize> {
    let count: i64 = conn.query_row("SELECT COUNT(*) FROM reuse_entries", [], |r| r.get(0))?;
    Ok(count as usize)
}

fn by_kind(conn: &Connection) -> rusqlite::Result<BTreeMap<String, usize>> {
    let mut stmt = conn.prepare("SELECT kind, COUNT(*) FROM reuse_entries GROUP BY kind")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
    let mut out = BTreeMap::new();
    for row in rows.flatten() {
        out.insert(row.0, row.1 as usize);
    }
    Ok(out)
}

/// 是否已经建过清单（`reuse_meta.built_at` 存在）。
pub fn built_at(conn: &Connection) -> anyhow::Result<Option<u64>> {
    let value: Option<String> = conn
        .query_row(
            "SELECT value FROM reuse_meta WHERE key = 'built_at'",
            [],
            |r| r.get(0),
        )
        .optional()?;
    Ok(value.and_then(|v| v.parse::<u64>().ok()))
}

/// 首次使用时懒建；超过 [`REUSE_CATALOG_TTL_SECS`] 自动做一次增量重建。
pub fn ensure_built(conn: &Connection, workspace: &Path) -> anyhow::Result<()> {
    let built = built_at(conn)?;
    let stale = match built {
        Some(at) => now_secs() as u64 > at.saturating_add(REUSE_CATALOG_TTL_SECS),
        None => true,
    };
    if stale {
        rebuild(conn, workspace)?;
    }
    Ok(())
}

/// 增量重建：只重解析 (mtime,size) 变化的文件；条目按路径整体替换，删除文件同步清理。
pub fn rebuild(conn: &Connection, workspace: &Path) -> anyhow::Result<ReuseReport> {
    let started = Instant::now();
    let roots = existing_roots(workspace);
    let mut files: Vec<PathBuf> = Vec::new();
    for root in &roots {
        walk_sources(root, &mut files);
    }
    files.sort();
    files.dedup();

    let mut report = ReuseReport {
        files_total: files.len(),
        roots: roots
            .iter()
            .filter_map(|p| p.strip_prefix(workspace).ok())
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .collect(),
        ..Default::default()
    };

    let mut known: HashMap<String, (u64, u64)> = HashMap::new();
    {
        let mut stmt = conn.prepare("SELECT path, mtime, size FROM reuse_files")?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, u64>(1)?,
                r.get::<_, u64>(2)?,
            ))
        })?;
        for row in rows.flatten() {
            known.insert(row.0, (row.1, row.2));
        }
    }

    // 读取全部目标文件（引用计数需要全文）；条目只对变更文件重新解析。
    // 所有写操作共用**一个事务**：逐文件提交在 Windows 上每次 fsync 约几十毫秒，
    // 1000+ 文件会把首次扫描拖到 90 秒（2026-11-03 实测 92.7s）——批量提交是必要的。
    let tx = conn.unchecked_transaction()?;
    let mut contents: Vec<(String, String)> = Vec::new();
    let mut seen: Vec<String> = Vec::with_capacity(files.len());
    for abs in &files {
        let Ok(rel) = abs.strip_prefix(workspace) else {
            continue;
        };
        let rel = rel.to_string_lossy().replace('\\', "/");
        seen.push(rel.clone());

        let size = abs.metadata().map(|m| m.len()).unwrap_or(0);
        let mtime = mtime_secs(abs);
        if size > MAX_REUSE_FILE_BYTES {
            report.files_skipped += 1;
            tx.execute("DELETE FROM reuse_entries WHERE path = ?1", params![rel])?;
            tx.execute("DELETE FROM reuse_files WHERE path = ?1", params![rel])?;
            continue;
        }
        let Ok(content) = std::fs::read_to_string(abs) else {
            report.files_skipped += 1;
            continue;
        };

        let unchanged = known
            .get(&rel)
            .map(|&(m, s)| m == mtime && s == size)
            .unwrap_or(false);
        if unchanged {
            report.files_unchanged += 1;
        } else {
            let ext = abs.extension().and_then(|e| e.to_str()).unwrap_or("");
            let entries = match ext {
                "vue" => vec![extract_component(&content, abs, &rel, mtime)],
                "css" | "scss" => extract_tokens(&content, &rel, mtime),
                "rs" => extract_rust(&content, &rel, mtime),
                _ => Vec::new(),
            };
            // RPC 条目全局重建，这里只清非 RPC 条目，避免把 protocol.rs 的 RPC
            // 条目当成普通 Rust 文件清掉。
            tx.execute(
                "DELETE FROM reuse_entries WHERE path = ?1 AND kind != ?2",
                params![rel, KIND_RPC],
            )?;
            for entry in &entries {
                tx.execute(
                    "INSERT OR REPLACE INTO reuse_entries(path, name, kind, signature, refs, mtime, line)
                     VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6)",
                    params![
                        entry.path,
                        entry.name,
                        entry.kind,
                        entry.signature,
                        entry.mtime as i64,
                        entry.line as i64
                    ],
                )?;
            }
            tx.execute(
                "INSERT OR REPLACE INTO reuse_files(path, mtime, size) VALUES (?1, ?2, ?3)",
                params![rel, mtime, size as i64],
            )?;
            report.files_updated += 1;
        }
        contents.push((rel, content));
    }

    // 删除已不存在的文件
    for old in known.keys() {
        if !seen.iter().any(|s| s == old) {
            tx.execute("DELETE FROM reuse_files WHERE path = ?1", params![old])?;
            tx.execute("DELETE FROM reuse_entries WHERE path = ?1", params![old])?;
            report.files_removed += 1;
        }
    }

    // RPC 清单：权威 `SUPPORTED_METHODS` + 分派臂签名，每次重建都刷新（两个文件，成本可忽略）。
    tx.execute(
        "DELETE FROM reuse_entries WHERE kind = ?1",
        params![KIND_RPC],
    )?;
    let mut rpc_seen = HashSet::new();
    for entry in rpc_entries(workspace, &mut rpc_seen) {
        tx.execute(
            "INSERT OR REPLACE INTO reuse_entries(path, name, kind, signature, refs, mtime, line)
             VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6)",
            params![
                entry.path,
                entry.name,
                entry.kind,
                entry.signature,
                entry.mtime as i64,
                entry.line as i64
            ],
        )?;
    }

    // 引用计数（被引用文件数，不含定义文件）。
    let mut entries = all_entries(conn)?;
    let entry_names: HashSet<String> = entries.iter().map(|e| e.name.clone()).collect();
    let mut defs_per_file: HashMap<String, HashSet<String>> = HashMap::new();
    for entry in &entries {
        defs_per_file
            .entry(entry.path.clone())
            .or_default()
            .insert(entry.name.clone());
    }
    let mut counts: HashMap<String, usize> = HashMap::new();
    for (rel, content) in &contents {
        let mut seen_here: HashSet<&str> = HashSet::new();
        for m in identifier_re().find_iter(content) {
            let token = m.as_str();
            if !entry_names.contains(token) || !seen_here.insert(token) {
                continue;
            }
            let is_definition = defs_per_file
                .get(rel)
                .map(|names| names.contains(token))
                .unwrap_or(false);
            if !is_definition {
                *counts.entry(token.to_string()).or_insert(0) += 1;
            }
        }
    }
    for entry in &mut entries {
        entry.refs = counts.get(&entry.name).copied().unwrap_or(0);
        tx.execute(
            "UPDATE reuse_entries SET refs = ?1 WHERE path = ?2 AND kind = ?3 AND name = ?4",
            params![entry.refs as i64, entry.path, entry.kind, entry.name],
        )?;
    }
    tx.execute(
        "INSERT OR REPLACE INTO reuse_meta(key, value) VALUES ('built_at', ?1)",
        params![now_secs().to_string()],
    )?;
    tx.commit()?;

    report.entries_total = entries_total(conn)?;
    report.by_kind = by_kind(conn)?;
    report.elapsed_ms = started.elapsed().as_millis() as u64;
    Ok(report)
}

fn all_entries(conn: &Connection) -> anyhow::Result<Vec<ReuseEntry>> {
    let mut stmt = conn.prepare(
        "SELECT path, name, kind, signature, refs, mtime, line FROM reuse_entries
         ORDER BY kind, name, path",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(ReuseEntry {
            path: r.get(0)?,
            name: r.get(1)?,
            kind: r.get(2)?,
            signature: r.get(3)?,
            refs: r.get::<_, i64>(4)? as usize,
            mtime: r.get::<_, i64>(5)? as u64,
            line: r.get::<_, i64>(6)? as usize,
        })
    })?;
    Ok(rows.flatten().collect())
}

/// 清单统计（未建清单时返回全 0，不报错）。
pub fn stats(conn: &Connection) -> anyhow::Result<ReuseStats> {
    let files: i64 = conn.query_row("SELECT COUNT(*) FROM reuse_files", [], |r| r.get(0))?;
    let names: i64 = conn.query_row("SELECT COUNT(DISTINCT name) FROM reuse_entries", [], |r| {
        r.get(0)
    })?;
    Ok(ReuseStats {
        entries_total: entries_total(conn)?,
        distinct_names: names as usize,
        files_indexed: files as usize,
        by_kind: by_kind(conn)?,
        built_at: built_at(conn)?.unwrap_or(0),
    })
}

/* ── 检索 ─────────────────────────────────────────────────────────────── */

/// 关键词切分：空白与常见标点分隔；中文整词保留。
pub fn keywords(query: &str) -> Vec<String> {
    query
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | ';' | '，' | '；' | '、'))
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// 检索清单：名称/签名/路径多字段打分，refs 作为同分次序。
pub fn search(
    conn: &Connection,
    query: &str,
    kind: Option<&str>,
    limit: usize,
) -> anyhow::Result<Vec<ReuseEntry>> {
    let limit = limit.max(1);
    let keywords = keywords(query);
    if keywords.is_empty() {
        return Ok(Vec::new());
    }
    let entries = all_entries(conn)?;
    let mut scored: Vec<(f64, ReuseEntry)> = Vec::new();
    for entry in entries {
        let keep = kind.map(|k| entry.kind == k).unwrap_or(true);
        if !keep {
            continue;
        }
        let name = entry.name.to_lowercase();
        let signature = entry.signature.to_lowercase();
        let path = entry.path.to_lowercase();
        let mut score = 0.0f64;
        let mut hit = false;
        for keyword in &keywords {
            if name == *keyword {
                score += 1.0;
                hit = true;
            } else if name.contains(keyword) {
                score += 0.7;
                hit = true;
            }
            if signature.contains(keyword) {
                score += 0.4;
                hit = true;
            }
            if path.contains(keyword) {
                score += 0.2;
                hit = true;
            }
        }
        if hit {
            score += (entry.refs as f64).min(50.0) / 1000.0;
            scored.push((score, entry));
        }
    }
    scored.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.1.refs.cmp(&a.1.refs))
            .then_with(|| a.1.name.cmp(&b.1.name))
            .then_with(|| a.1.path.cmp(&b.1.path))
    });
    Ok(scored.into_iter().take(limit).map(|(_, e)| e).collect())
}

/// 记录一次检索（关键词 + 命中数 + top 命中），供前置检查取证与事后审计。
pub fn record_search(
    conn: &Connection,
    workspace: &str,
    query: &str,
    keywords: &[String],
    hits: &[ReuseEntry],
) -> anyhow::Result<i64> {
    let top: Vec<String> = hits.iter().take(5).map(|h| h.name.clone()).collect();
    conn.execute(
        "INSERT INTO reuse_searches(workspace, query, keywords, hit_count, top_hits, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            workspace,
            query,
            serde_json::to_string(keywords)?,
            hits.len() as i64,
            serde_json::to_string(&top)?,
            now_secs()
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

/// 最近一次检索（`max_age_secs` 内），没有则返回 None。
pub fn latest_search(
    conn: &Connection,
    workspace: &str,
    max_age_secs: i64,
) -> anyhow::Result<Option<ReuseSearchAudit>> {
    let cutoff = now_secs() - max_age_secs;
    let row = conn
        .query_row(
            "SELECT id, query, keywords, hit_count, top_hits, created_at
             FROM reuse_searches
             WHERE workspace = ?1 AND created_at >= ?2
             ORDER BY id DESC LIMIT 1",
            params![workspace, cutoff],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, i64>(5)?,
                ))
            },
        )
        .optional()?;
    let Some((id, query, keywords, hit_count, top_hits, created_at)) = row else {
        return Ok(None);
    };
    Ok(Some(ReuseSearchAudit {
        id,
        query,
        keywords: serde_json::from_str(&keywords)?,
        hit_count: hit_count.max(0) as usize,
        top_hits: serde_json::from_str(&top_hits)?,
        created_at,
    }))
}

/// 记录一次前置检查裁决（含被拦截的尝试）。
#[allow(clippy::too_many_arguments)]
pub fn record_decision(
    conn: &Connection,
    workspace: &str,
    skill: &str,
    decision: &str,
    exemption: &str,
    reason: &str,
    query: &str,
    keywords: &[String],
    hit_count: usize,
    top_hits: &[String],
) -> anyhow::Result<i64> {
    conn.execute(
        "INSERT INTO reuse_decisions(workspace, skill, decision, exemption, reason, query, keywords, hit_count, top_hits, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            workspace,
            skill,
            decision,
            exemption,
            reason,
            query,
            serde_json::to_string(keywords)?,
            hit_count as i64,
            serde_json::to_string(top_hits)?,
            now_secs()
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

/// 最近 N 条裁决记录（可查询审计）。
pub fn decisions(
    conn: &Connection,
    workspace: &str,
    limit: usize,
) -> anyhow::Result<Vec<ReuseDecisionAudit>> {
    let mut stmt = conn.prepare(
        "SELECT id, skill, decision, exemption, reason, query, keywords, hit_count, top_hits, created_at
         FROM reuse_decisions WHERE workspace = ?1 ORDER BY id DESC LIMIT ?2",
    )?;
    let rows = stmt.query_map(params![workspace, limit.max(1) as i64], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
            r.get::<_, String>(5)?,
            r.get::<_, String>(6)?,
            r.get::<_, i64>(7)?,
            r.get::<_, String>(8)?,
            r.get::<_, i64>(9)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows.flatten() {
        out.push(ReuseDecisionAudit {
            id: row.0,
            skill: row.1,
            decision: row.2,
            exemption: row.3,
            reason: row.4,
            query: row.5,
            keywords: serde_json::from_str(&row.6)?,
            hit_count: row.7.max(0) as usize,
            top_hits: serde_json::from_str(&row.8)?,
            created_at: row.9,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "codeintel_reuse_{tag}_{}_{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(ws: &Path, rel: &str, content: &str) {
        let path = ws.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&path, content).unwrap();
    }

    fn open(_ws: &Path, dbd: &Path) -> Connection {
        let conn = Connection::open(dbd.join("reuse_test.db")).unwrap();
        ensure_schema(&conn).unwrap();
        conn
    }

    fn fixture(ws: &Path) {
        write(
            ws,
            "webui/src/components/Button.vue",
            r#"<script setup lang="ts">
const props = defineProps<{ label: string; tone?: 'primary' | 'ghost' }>()
const emit = defineEmits<{ (e: 'click', id: number): void; (e: 'hover'): void }>()
</script>
<template><button class="btn">{{ props.label }}</button></template>
"#,
        );
        write(
            ws,
            "webui/src/components/Card.vue",
            r#"<script setup lang="ts">
defineOptions({ name: 'AppCard' })
defineProps(['title', 'dense'])
defineEmits(['open'])
</script>
"#,
        );
        write(
            ws,
            "webui/src/components/Panel.vue",
            r#"<script setup lang="ts">
interface PanelProps { title: string; collapsible?: boolean }
type PanelEmits = { (e: 'toggle', open: boolean): void }
const props = defineProps<PanelProps>()
const emit = defineEmits<PanelEmits>()
</script>
"#,
        );
        write(
            ws,
            "webui/src/styles/tokens.css",
            ":root {\n  --bg-surface: #0d1430;\n  --accent: #a8c7ff;\n}\n",
        );
        write(
            ws,
            "webui/src/views/HomeView.vue",
            "<template><Button label=\"x\" /><Card title=\"y\" /></template>\n",
        );
        write(
            ws,
            "core/src/lib.rs",
            "pub trait Store { fn get(&self); }\npub fn load_config() -> u32 { 1 }\nfn private_helper() {}\n",
        );
        write(
            ws,
            "core/src/gateway/protocol.rs",
            "pub const SUPPORTED_METHODS: &[&str] = &[\n    \"health\",\n    \"codeintel.search\",\n];\n",
        );
        write(
            ws,
            "core/src/gateway/methods.rs",
            "fn dispatch_rust(ctx: &Ctx, method: &str, params: &Value) -> Value {\n        match method {\n        \"codeintel.search\" => crate::codeintel::gateway::search(params),\n        _ => json!({}),\n    }\n}\n",
        );
    }

    #[test]
    fn extracts_components_tokens_public_rust_and_rpc() {
        let ws = tmp_dir("extract");
        let dbd = tmp_dir("extract_db");
        fixture(&ws);
        let conn = open(&ws, &dbd);
        let report = rebuild(&conn, &ws).unwrap();
        assert_eq!(report.files_total, 8, "{report:?}");
        assert_eq!(report.by_kind.get(KIND_COMPONENT), Some(&4), "{report:?}");
        assert_eq!(report.by_kind.get(KIND_TOKEN), Some(&2), "{report:?}");
        assert_eq!(report.by_kind.get(KIND_FUNCTION), Some(&1), "{report:?}");
        assert_eq!(report.by_kind.get(KIND_TRAIT), Some(&1), "{report:?}");
        assert_eq!(report.by_kind.get(KIND_RPC), Some(&2), "{report:?}");

        let entries = all_entries(&conn).unwrap();
        let button = entries
            .iter()
            .find(|e| e.kind == KIND_COMPONENT && e.name == "Button")
            .unwrap();
        assert!(button.signature.contains("label"), "{}", button.signature);
        assert_vec_contains(&button.signature, "click");
        let card = entries
            .iter()
            .find(|e| e.kind == KIND_COMPONENT && e.name == "AppCard")
            .unwrap();
        assert_eq!(card.path, "webui/src/components/Card.vue");
        assert!(card.signature.contains("title"));
        assert_vec_contains(&card.signature, "open");
        let panel = entries
            .iter()
            .find(|e| e.kind == KIND_COMPONENT && e.name == "Panel")
            .unwrap();
        assert!(panel.signature.contains("title"), "{}", panel.signature);
        assert_vec_contains(&panel.signature, "collapsible");
        assert_vec_contains(&panel.signature, "toggle");

        assert!(entries.iter().any(|e| e.kind == KIND_TOKEN
            && e.name == "--bg-surface"
            && e.signature.contains("#0d1430")));
        let func = entries
            .iter()
            .find(|e| e.kind == KIND_FUNCTION && e.name == "load_config")
            .unwrap();
        assert!(
            func.signature.contains("pub fn load_config"),
            "{}",
            func.signature
        );
        assert!(
            !entries.iter().any(|e| e.name == "private_helper"),
            "非 pub 函数不得进入清单"
        );
        let rpc = entries
            .iter()
            .find(|e| e.kind == KIND_RPC && e.name == "codeintel.search")
            .unwrap();
        assert!(
            rpc.signature.contains("gateway::search"),
            "{}",
            rpc.signature
        );

        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_dir_all(&dbd);
    }

    fn assert_vec_contains(haystack: &str, needle: &str) {
        assert!(haystack.contains(needle), "{haystack} 不含 {needle}");
    }

    #[test]
    fn refs_count_referencing_files_and_exclude_definition() {
        let ws = tmp_dir("refs");
        let dbd = tmp_dir("refs_db");
        fixture(&ws);
        let conn = open(&ws, &dbd);
        rebuild(&conn, &ws).unwrap();
        let entries = all_entries(&conn).unwrap();
        let button = entries
            .iter()
            .find(|e| e.kind == KIND_COMPONENT && e.name == "Button")
            .unwrap();
        assert_eq!(button.refs, 1, "HomeView.vue 引用了 Button");
        let accent = entries
            .iter()
            .find(|e| e.kind == KIND_TOKEN && e.name == "--accent")
            .unwrap();
        assert_eq!(accent.refs, 0, "没有其它文件引用 --accent");
        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_dir_all(&dbd);
    }

    #[test]
    fn incremental_rebuild_updates_only_changed_entries() {
        let ws = tmp_dir("incr");
        let dbd = tmp_dir("incr_db");
        fixture(&ws);
        let conn = open(&ws, &dbd);
        let r1 = rebuild(&conn, &ws).unwrap();
        assert_eq!(r1.files_updated, 8, "{r1:?}");
        let r2 = rebuild(&conn, &ws).unwrap();
        assert_eq!(r2.files_updated, 0, "{r2:?}");
        assert_eq!(r2.files_unchanged, 8, "{r2:?}");

        std::thread::sleep(std::time::Duration::from_millis(20));
        write(
            &ws,
            "webui/src/components/Button.vue",
            "<script setup>const props = defineProps(['label', 'size'])</script>\n",
        );
        let r3 = rebuild(&conn, &ws).unwrap();
        assert_eq!(r3.files_updated, 1, "{r3:?}");
        assert_eq!(r3.files_unchanged, 7, "{r3:?}");
        let entries = all_entries(&conn).unwrap();
        let button = entries
            .iter()
            .find(|e| e.kind == KIND_COMPONENT && e.name == "Button")
            .unwrap();
        assert!(button.signature.contains("size"), "{}", button.signature);
        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_dir_all(&dbd);
    }

    #[test]
    fn search_ranks_exact_name_and_records_audit() {
        let ws = tmp_dir("search");
        let dbd = tmp_dir("search_db");
        fixture(&ws);
        let conn = open(&ws, &dbd);
        rebuild(&conn, &ws).unwrap();

        let hits = search(&conn, "Button", None, 10).unwrap();
        assert!(!hits.is_empty());
        assert_eq!(hits[0].name, "Button");
        assert_eq!(hits[0].kind, KIND_COMPONENT);

        let only_rpc = search(&conn, "codeintel", Some(KIND_RPC), 10).unwrap();
        assert!(only_rpc.iter().all(|h| h.kind == KIND_RPC), "{only_rpc:?}");

        let empty = search(&conn, "ZebraWidget", None, 10).unwrap();
        assert!(empty.is_empty());

        let ws_key = workspace_key(&ws);
        let id = record_search(
            &conn,
            &ws_key,
            "ZebraWidget",
            &keywords("ZebraWidget"),
            &empty,
        )
        .unwrap();
        assert!(id > 0);
        let latest = latest_search(&conn, &ws_key, 3600).unwrap().unwrap();
        assert_eq!(latest.query, "ZebraWidget");
        assert_eq!(latest.hit_count, 0);
        assert!(latest.top_hits.is_empty());

        let hit_id = record_search(&conn, &ws_key, "Button", &keywords("Button"), &hits).unwrap();
        let latest = latest_search(&conn, &ws_key, 3600).unwrap().unwrap();
        assert!(hit_id > id);
        assert_eq!(latest.hit_count, hits.len());
        assert_eq!(latest.top_hits[0], "Button");

        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_dir_all(&dbd);
    }

    #[test]
    fn decisions_are_queryable_with_exemption_and_reason() {
        let ws = tmp_dir("decisions");
        let dbd = tmp_dir("decisions_db");
        fixture(&ws);
        let conn = open(&ws, &dbd);
        rebuild(&conn, &ws).unwrap();
        let ws_key = workspace_key(&ws);
        record_decision(
            &conn,
            &ws_key,
            "new-vue-component",
            "new",
            "user_request",
            "用户明确要求新建 Banner 组件",
            "Button",
            &keywords("Button"),
            1,
            &["Button".to_string()],
        )
        .unwrap();
        let rows = decisions(&conn, &ws_key, 10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].decision, "new");
        assert_eq!(rows[0].exemption, "user_request");
        assert!(rows[0].reason.contains("明确要求"));
        assert_eq!(rows[0].hit_count, 1);
        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_dir_all(&dbd);
    }

    /// 真实仓库计数：需要显式设置 `MARGUERITE_REPO_ROOT`。
    /// 这是验证证据用例，不进入日常全量（避免每次测试都扫全仓）。
    #[test]
    #[ignore = "证据用例：设置 MARGUERITE_REPO_ROOT 后手动运行"]
    fn real_repo_catalog_counts() {
        let Ok(root) = std::env::var("MARGUERITE_REPO_ROOT") else {
            return;
        };
        let ws = PathBuf::from(root);
        let dbd = tmp_dir("real_db");
        let conn = open(&ws, &dbd);
        let report = rebuild(&conn, &ws).unwrap();
        let stats = stats(&conn).unwrap();
        println!(
            "REUSE_REAL_COUNTS {}",
            serde_json::json!({
                "entries": report.entries_total,
                "byKind": report.by_kind,
                "distinctNames": stats.distinct_names,
                "filesIndexed": stats.files_indexed,
                "filesTotal": report.files_total,
                "roots": report.roots,
                "elapsedMs": report.elapsed_ms,
            })
        );
        let _ = std::fs::remove_dir_all(&dbd);
    }
}
