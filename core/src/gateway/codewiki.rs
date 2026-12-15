//! Code Wiki 网关 RPC（`codewiki.generate` / `.status` / `.pages` / `.page`）。
//!
//! 默认只做**行扫描**（零依赖、快、离线）；只有把 `symbols` 显式设为 `codeintel`
//! 才会额外走 tree-sitter 索引补符号（代价：首次索引较慢，且会写
//! `config_dir/codeintel` 的索引库）。失败只降级 + 记警告，不让整次生成失败。
//!
//! 输出目录默认 `data_dir/codewiki`（可用 `output` 覆盖），项目根默认当前工作目录
//! （可用 `project` 覆盖）—— 两处都不写死仓库内固定路径。

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::codewiki::{self, CollectOptions, SymbolFact, WIKI_DIR_NAME};
use crate::gateway::_helpers::{param_i64, param_str};
use crate::persistence::config::Config;

/// 符号注入上限（与 `codewiki::facts::MAX_SYMBOLS` 同量级）。
const MAX_INJECTED_SYMBOLS: usize = 5_000;

/// 项目根：`project` 参数优先，缺省当前工作目录。
fn project_from(params: &Value) -> PathBuf {
    let project = param_str(params, "project", "project", "");
    if project.trim().is_empty() {
        return std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    }
    PathBuf::from(project)
}

/// 输出根目录：`output` 参数优先，缺省 `data_dir/codewiki`。
fn output_root(params: &Value) -> PathBuf {
    let custom = param_str(params, "output", "output", "");
    if custom.trim().is_empty() {
        Config::data_dir().join(WIKI_DIR_NAME)
    } else {
        PathBuf::from(custom)
    }
}

/// 扫描参数（有界钳制发生在 `CollectOptions::normalized`）。
fn options_from(params: &Value) -> CollectOptions {
    let defaults = CollectOptions::default();
    let exclude = params
        .get("exclude")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    CollectOptions {
        max_files: param_i64(params, "maxFiles", "max_files", defaults.max_files as i64) as usize,
        max_file_bytes: param_i64(
            params,
            "maxFileBytes",
            "max_file_bytes",
            defaults.max_file_bytes as i64,
        ) as u64,
        exclude,
    }
    .normalized()
}

/// 可选符号注入：只有 `symbols=codeintel` 才启用。
fn symbols_for(params: &Value, project: &Path) -> (Vec<SymbolFact>, Option<String>) {
    let mode = param_str(params, "symbols", "symbols", "scan");
    if mode != "codeintel" {
        return (Vec::new(), None);
    }
    if let Err(e) = crate::codeintel::CodeIntel::index(project) {
        return (
            Vec::new(),
            Some(format!("codeintel 索引失败，已回退行扫描：{e}")),
        );
    }
    match crate::codeintel::CodeIntel::all_symbols(project, MAX_INJECTED_SYMBOLS) {
        Ok(items) => (
            items
                .into_iter()
                .map(|s| SymbolFact {
                    name: s.name,
                    kind: s.kind,
                    path: s.path,
                    line: s.line,
                })
                .collect(),
            None,
        ),
        Err(e) => (
            Vec::new(),
            Some(format!("codeintel 符号读取失败，已回退行扫描：{e}")),
        ),
    }
}

/// 统一失败信封（与网关其余方法一致：`{ok:false, code, error}`）。
fn error_json(err: &codewiki::WikiError) -> Value {
    json!({ "ok": false, "code": err.code(), "error": err.message() })
}

/// `codewiki.generate`：扫描项目并生成 9 篇 Code Wiki。
pub fn generate(params: &Value) -> Value {
    let project = project_from(params);
    let options = options_from(params);
    let (symbols, warning) = symbols_for(params, &project);
    match codewiki::generate(&project, &options, &symbols, &output_root(params)) {
        Ok(outcome) => {
            let output_dir = outcome.output_dir.to_string_lossy().to_string();
            let mut wiki = outcome.wiki;
            if let Some(warning) = warning {
                wiki.warnings.push(warning);
            }
            json!({
                "ok": true,
                "project": wiki.project_root,
                "outputDir": output_dir,
                "wiki": wiki,
            })
        }
        Err(e) => error_json(&e),
    }
}

/// `codewiki.status`：给了 `project` 返回该项目的清单，否则列出全部已生成项目。
pub fn status(params: &Value) -> Value {
    let root = output_root(params);
    let project = param_str(params, "project", "project", "");
    if project.trim().is_empty() {
        let items = codewiki::list(&root);
        let total = items.len();
        return json!({ "ok": true, "items": items, "total": total });
    }
    match codewiki::load(Path::new(project), &root) {
        Ok(wiki) => json!({ "ok": true, "wiki": wiki }),
        Err(e) => error_json(&e),
    }
}

/// `codewiki.pages`：页面元信息列表（不含正文）。
pub fn pages(params: &Value) -> Value {
    let project = project_from(params);
    match codewiki::pages(&project, &output_root(params)) {
        Ok(items) => {
            let total = items.len();
            json!({ "ok": true, "pages": items, "total": total })
        }
        Err(e) => error_json(&e),
    }
}

/// `codewiki.page`：读取单篇正文（slug 白名单校验）。
pub fn page(params: &Value) -> Value {
    let project = project_from(params);
    let slug = param_str(params, "slug", "slug", "");
    if slug.trim().is_empty() {
        return json!({
            "ok": false,
            "code": "INVALID_PARAMS",
            "error": "codewiki.page 需要 slug（如 01-architecture）",
        });
    }
    match codewiki::page(&project, slug, &output_root(params)) {
        Ok(content) => json!({
            "ok": true,
            "page": {
                "slug": content.slug,
                "title": content.title,
                "status": content.status,
                "markdown": content.markdown,
            }
        }),
        Err(e) => error_json(&e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_are_clamped_to_safe_range() {
        let huge = options_from(&json!({ "maxFiles": 10_000_000, "maxFileBytes": -1 }));
        assert_eq!(
            huge.max_files,
            crate::codewiki::facts::MAX_MAX_FILES,
            "超大文件数必须钳制"
        );
        // 负数字节数按 u64 解释后仍被钳到上限
        assert!(huge.max_file_bytes <= crate::codewiki::facts::MAX_MAX_FILE_BYTES);

        let tiny = options_from(&json!({ "maxFiles": 1 }));
        assert_eq!(tiny.max_files, crate::codewiki::facts::MIN_MAX_FILES);
    }

    #[test]
    fn exclude_is_normalized_and_rejects_paths() {
        let opts = options_from(&json!({ "exclude": ["vendor", "  ", "/abs"] }));
        assert_eq!(opts.exclude, vec!["vendor".to_string()]);
    }

    #[test]
    fn output_root_honors_override() {
        let custom = output_root(&json!({ "output": "/tmp/custom-wiki" }));
        assert_eq!(custom, PathBuf::from("/tmp/custom-wiki"));
    }

    #[test]
    fn missing_slug_is_invalid_params() {
        let value = page(&json!({ "project": "/tmp" }));
        assert_eq!(value["ok"], json!(false));
        assert_eq!(value["code"], json!("INVALID_PARAMS"));
    }
}
