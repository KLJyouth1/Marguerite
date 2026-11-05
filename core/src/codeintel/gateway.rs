//! 代码智能网关 RPC（`codeintel.status` / `.index` / `.search` / `.symbols`）
//!
//! 把 codeintel（项目索引 + 混合检索）暴露给 Web UI / 工具链。
//! workspace 缺省回落当前工作目录；全部路径离线、不触网。

use std::path::PathBuf;

use serde_json::{json, Value};

use crate::codeintel::CodeIntel;

fn workspace_from(params: &Value) -> PathBuf {
    params
        .get("workspace")
        .and_then(Value::as_str)
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
}

/// `codeintel.status`：索引健康视图（未索引时返回 0 计数，不报错）
pub fn status(params: &Value) -> Value {
    match CodeIntel::stats(&workspace_from(params)) {
        Ok((files, symbols, chunks)) => json!({
            "files": files,
            "symbols": symbols,
            "chunks": chunks,
        }),
        Err(e) => json!({ "files": 0, "symbols": 0, "chunks": 0, "error": e.to_string() }),
    }
}

/// `codeintel.index`：增量刷新索引
pub fn index(params: &Value) -> Value {
    match CodeIntel::index(&workspace_from(params)) {
        Ok(report) => json!({ "ok": true, "report": report }),
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
}

/// `codeintel.search`：混合检索
pub fn search(params: &Value) -> Value {
    let query = params.get("query").and_then(Value::as_str).unwrap_or("");
    if query.trim().is_empty() {
        return json!({ "items": [] });
    }
    let top_k = params
        .get("topK")
        .and_then(Value::as_u64)
        .or_else(|| params.get("top_k").and_then(Value::as_u64))
        .unwrap_or(10) as usize;
    match CodeIntel::search(&workspace_from(params), query, top_k) {
        Ok(items) => json!({ "items": items }),
        Err(e) => json!({ "items": [], "error": e.to_string() }),
    }
}

/// `codeintel.symbols`：按名称查询符号
pub fn symbols(params: &Value) -> Value {
    let query = params.get("query").and_then(Value::as_str).unwrap_or("");
    let limit = params.get("limit").and_then(Value::as_u64).unwrap_or(20) as usize;
    match CodeIntel::symbols(&workspace_from(params), query, limit) {
        Ok(items) => json!({ "items": items }),
        Err(e) => json!({ "items": [], "error": e.to_string() }),
    }
}

/* ── 复用清单（code.reuse.*）：UI 生成 / 新建组件类技能的前置检查底座 ── */

/// `code.reuse.rebuild`：增量重建复用清单（Vue 组件 / token / Rust 公共项 / RPC）
pub fn reuse_rebuild(params: &Value) -> Value {
    match CodeIntel::reuse_rebuild(&workspace_from(params)) {
        Ok(report) => json!({ "ok": true, "report": report }),
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
}

/// `code.reuse.search`：检索复用清单。**每次检索都写审计**（关键词/命中数/命中名），
/// 这是 `use_skill` 前置检查的取证来源；查空才允许新建。
pub fn reuse_search(params: &Value) -> Value {
    let query = params.get("query").and_then(Value::as_str).unwrap_or("");
    if query.trim().is_empty() {
        return json!({ "items": [], "error": "query 不可为空（前置检查需要可审计的检索关键词）" });
    }
    let kind = params
        .get("kind")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|k| !k.is_empty());
    let limit = params
        .get("topK")
        .and_then(Value::as_u64)
        .or_else(|| params.get("top_k").and_then(Value::as_u64))
        .or_else(|| params.get("limit").and_then(Value::as_u64))
        .unwrap_or(10) as usize;
    match CodeIntel::reuse_search(&workspace_from(params), query, kind, limit) {
        Ok(items) => json!({
            "items": items,
            "count": items.len(),
            "query": query,
            "keywords": crate::codeintel::reuse::keywords(query),
            "recorded": true,
        }),
        Err(e) => json!({ "items": [], "count": 0, "recorded": false, "error": e.to_string() }),
    }
}

/// `code.reuse.stats`：分类计数（组件 / token / 函数 / trait / RPC）
pub fn reuse_stats(params: &Value) -> Value {
    match CodeIntel::reuse_stats(&workspace_from(params)) {
        Ok(stats) => json!({ "ok": true, "stats": stats }),
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
}

/// `code.reuse.decisions`：查询 use_skill 前置检查的裁决记录（含被拦截的尝试与豁免理由）
pub fn reuse_decisions(params: &Value) -> Value {
    let limit = params.get("limit").and_then(Value::as_u64).unwrap_or(20) as usize;
    match CodeIntel::reuse_decisions(&workspace_from(params), limit) {
        Ok(items) => json!({ "items": items, "count": items.len() }),
        Err(e) => json!({ "items": [], "count": 0, "error": e.to_string() }),
    }
}
