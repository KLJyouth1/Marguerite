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

/// `codeintel.repo_map`：预算内的仓库符号地图（不新增页面）
///
/// 入参：`workspace?` / `focus?`（当前文件、符号或需求词）/ `maxTokens?`（默认 1024）。
/// 输出里的 `text` 可直接注入上下文；`files[].rank` 只用于排序。
pub fn repo_map(params: &Value) -> Value {
    let focus = params.get("focus").and_then(Value::as_str).unwrap_or("");
    let max_tokens = params
        .get("maxTokens")
        .and_then(Value::as_u64)
        .or_else(|| params.get("max_tokens").and_then(Value::as_u64))
        .unwrap_or(crate::codeintel::repo_map::DEFAULT_MAX_TOKENS as u64)
        .min(crate::codeintel::repo_map::HARD_MAX_TOKENS as u64) as usize;
    match CodeIntel::repo_map(&workspace_from(params), focus, max_tokens) {
        Ok(map) => json!({ "ok": true, "repoMap": map }),
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistence::config::Config;

    #[test]
    fn repo_map_rpc_returns_budgeted_text() {
        let root = std::env::temp_dir().join(format!(
            "marguerite-repo-map-rpc-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(
            root.join("src/alpha.rs"),
            "pub fn alpha() {}\npub fn beta() { alpha(); }\n",
        )
        .unwrap();
        Config::set_config_dir_override(root.join("config"));
        let params = json!({
            "workspace": root.to_string_lossy(),
            "focus": "alpha",
            "maxTokens": 256
        });
        let value = repo_map(&params);
        assert_eq!(value["ok"], true, "RPC 不得静默失败: {value}");
        let map = &value["repoMap"];
        assert!(map["text"].as_str().unwrap_or("").contains("alpha"));
        assert!(map["estimatedTokens"].as_u64().unwrap_or(u64::MAX) <= 256);
        assert_eq!(map["cached"], false, "首次构建不应冒充缓存");
        assert_eq!(
            map["provenance"]["terminalOwner"],
            crate::codeintel::repo_map::R1_OWNER,
            "R1 终态只能由 CodeIntel::repo_map 盖章: {map}"
        );
        assert_eq!(
            map["provenance"]["upstream"],
            crate::codeintel::repo_map::R0_OWNER
        );
        assert_eq!(map["provenance"]["cache"], "miss");
        assert_eq!(map["provenance"]["semanticEdges"], false);
        assert_eq!(
            map["provenance"]["edgeKinds"][0],
            crate::codeintel::repo_map::EDGE_INFERRED_IDENTIFIER,
            "当前只有推断边，不得冒充语义边"
        );

        let again = repo_map(&params);
        assert_eq!(again["repoMap"]["cached"], true, "同参数应命中索引代数缓存");
        assert_eq!(again["repoMap"]["text"], map["text"]);
        assert_eq!(again["repoMap"]["provenance"]["cache"], "hit");

        crate::codeintel::CodeIntel::index(&root).unwrap();
        let refreshed = repo_map(&params);
        assert_eq!(
            refreshed["repoMap"]["cached"], false,
            "索引 refresh 后旧 repo map 必须失效"
        );
        let _ = std::fs::remove_dir_all(root);
    }
}
