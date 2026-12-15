//! 生成流水线 + 落盘存储。
//!
//! 目录布局（`output_root` 由调用方给定 —— 生产是 `data_dir/codewiki`）：
//!
//! ```text
//! <output_root>/<project-key>/
//!   manifest.json     # CodeWiki：页面元信息 + 统计 + 警告
//!   README.md         # 导览副本，便于直接打开
//!   pages/<slug>.md   # 9 篇正文
//! ```
//!
//! 纪律：
//! - 全部原子写（临时文件 + rename），生成中断不会留下半份 manifest；
//! - `slug` 一律走白名单校验，`codewiki.page` 读不到就返回 `NOT_FOUND`，不拼任意路径；
//! - 同一份源码重复生成，正文逐字节一致（时间戳除外），可直接 diff 审计。

use std::path::{Path, PathBuf};

use super::facts::{collect, CollectOptions, RepoFacts, SymbolFact};
use super::model::{CodeWiki, PageStatus, WikiError, WikiPageMeta, WikiStats, SCHEMA_VERSION};
use super::render::{is_valid_slug, render_all};

/// 目录名（`<data_dir>/codewiki`）。
pub const WIKI_DIR_NAME: &str = "codewiki";

/// 一次生成的结果。
#[derive(Debug, Clone)]
pub struct GenerationOutcome {
    /// 本次生成的清单。
    pub wiki: CodeWiki,
    /// 落盘目录。
    pub output_dir: PathBuf,
}

/// 单篇页面内容（`codewiki.page` 的返回体）。
#[derive(Debug, Clone)]
pub struct PageContent {
    pub slug: String,
    pub title: String,
    pub status: PageStatus,
    pub markdown: String,
}

/// 生成 Code Wiki：扫描 → 渲染 → 原子落盘。
pub fn generate(
    project: &Path,
    options: &CollectOptions,
    symbols: &[SymbolFact],
    output_root: &Path,
) -> Result<GenerationOutcome, WikiError> {
    let facts = collect(project, options, symbols)?;
    let pages = render_all(&facts);
    let dir = project_dir(&facts.project_root, output_root);
    let pages_dir = dir.join("pages");
    std::fs::create_dir_all(&pages_dir)
        .map_err(|e| WikiError::io(format!("创建 {} 失败：{e}", pages_dir.display())))?;

    let mut metas: Vec<WikiPageMeta> = Vec::with_capacity(pages.len());
    for page in &pages {
        let path = pages_dir.join(format!("{}.md", page.meta.slug));
        write_atomic(&path, page.markdown.as_bytes())?;
        metas.push(page.meta.clone());
    }
    if let Some(readme) = pages.iter().find(|p| p.meta.slug == "README") {
        write_atomic(&dir.join("README.md"), readme.markdown.as_bytes())?;
    }

    let wiki = CodeWiki {
        schema_version: SCHEMA_VERSION,
        project_root: facts.project_root.clone(),
        project_name: facts.project_name.clone(),
        generated_at: facts.generated_at.clone(),
        git_head: facts.git_head.clone(),
        pages: metas,
        stats: build_stats(&facts, pages.len()),
        warnings: facts.warnings.clone(),
        verified: false,
        verification_note:
            "生成器未运行构建 / 测试 / 类型检查 / 门禁；页面数字为扫描时点，不作为质量结论"
                .to_string(),
    };
    let manifest = serde_json::to_string_pretty(&wiki)
        .map_err(|e| WikiError::io(format!("序列化 manifest 失败：{e}")))?;
    write_atomic(&dir.join("manifest.json"), manifest.as_bytes())?;

    Ok(GenerationOutcome {
        wiki,
        output_dir: dir,
    })
}

/// 读取某项目最近一次生成的清单。
pub fn load(project: &Path, output_root: &Path) -> Result<CodeWiki, WikiError> {
    let dir = project_dir(&canonical_key(project)?, output_root);
    let path = dir.join("manifest.json");
    if !path.is_file() {
        return Err(WikiError::not_found(format!(
            "该项目尚未生成 Code Wiki：{}",
            project.display()
        )));
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|e| WikiError::io(format!("读取 {} 失败：{e}", path.display())))?;
    serde_json::from_str(&text).map_err(|e| WikiError::io(format!("解析 manifest 失败：{e}")))
}

/// 列出全部已生成项目（按项目根排序）。
pub fn list(output_root: &Path) -> Vec<CodeWiki> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(output_root) else {
        return out;
    };
    for entry in entries.flatten() {
        let manifest = entry.path().join("manifest.json");
        if !manifest.is_file() {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&manifest) else {
            continue;
        };
        if let Ok(wiki) = serde_json::from_str::<CodeWiki>(&text) {
            out.push(wiki);
        }
    }
    out.sort_by(|a, b| a.project_root.cmp(&b.project_root));
    out
}

/// 页面元信息列表。
pub fn pages(project: &Path, output_root: &Path) -> Result<Vec<WikiPageMeta>, WikiError> {
    Ok(load(project, output_root)?.pages)
}

/// 读取单篇正文（slug 白名单校验后再拼路径）。
pub fn page(project: &Path, slug: &str, output_root: &Path) -> Result<PageContent, WikiError> {
    if !is_valid_slug(slug) {
        return Err(WikiError::invalid_params(format!(
            "slug 非法（只允许字母数字与 . _ -）：{slug}"
        )));
    }
    let wiki = load(project, output_root)?;
    let meta = wiki
        .pages
        .iter()
        .find(|p| p.slug == slug)
        .ok_or_else(|| WikiError::not_found(format!("页面不存在：{slug}")))?;
    let dir = project_dir(&wiki.project_root, output_root);
    let path = dir.join("pages").join(format!("{slug}.md"));
    let markdown = std::fs::read_to_string(&path)
        .map_err(|e| WikiError::io(format!("读取页面 {} 失败：{e}", path.display())))?;
    Ok(PageContent {
        slug: meta.slug.clone(),
        title: meta.title.clone(),
        status: meta.status,
        markdown,
    })
}

/// 项目对应的落盘目录：`<output_root>/<key>`。
fn project_dir(project_root: &str, output_root: &Path) -> PathBuf {
    output_root.join(stable_key(project_root))
}

/// 规范化项目路径后求稳定键（与 `kb::project_graph::key_for` 同一口径：
/// 分隔符归一 + std `DefaultHasher` 固定种子）。
fn canonical_key(project: &Path) -> Result<String, WikiError> {
    let root = project
        .canonicalize()
        .map_err(|e| WikiError::invalid_project(format!("项目目录不可读：{e}")))?;
    Ok(root.to_string_lossy().to_string())
}

/// 路径 → 16 位十六进制键。
fn stable_key(project_root: &str) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    project_root
        .replace(&std::path::MAIN_SEPARATOR.to_string(), "/")
        .hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// 原子写：先写 `.name.tmp`，再 rename 覆盖。
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), WikiError> {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return Err(WikiError::io(format!("输出路径非法：{}", path.display())));
    };
    let tmp = path.with_file_name(format!(".{name}.tmp"));
    std::fs::write(&tmp, bytes)
        .map_err(|e| WikiError::io(format!("写入 {} 失败：{e}", tmp.display())))?;
    std::fs::rename(&tmp, path)
        .map_err(|e| WikiError::io(format!("原子替换 {} 失败：{e}", path.display())))
}

/// 统计口径：全部来自本次扫描事实。
fn build_stats(facts: &RepoFacts, pages: usize) -> WikiStats {
    WikiStats {
        files_scanned: facts.files_scanned,
        bytes_scanned: facts.bytes_scanned,
        lines_scanned: facts.lines_scanned,
        dirs_scanned: facts.dirs_scanned,
        symbols: facts.symbols.len(),
        gateway_methods: facts.gateway.methods,
        dependencies: facts.dependencies,
        scripts: facts.scripts.len(),
        pages,
        truncated: facts.truncated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    fn tmp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "codewiki_store_{tag}_{}_{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(root: &Path, rel: &str, content: &str) {
        let path = root.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, content).unwrap();
    }

    fn fixture() -> PathBuf {
        let root = tmp_dir("project");
        write(&root, "Cargo.toml", "[package]\nname = \"demo\"\nversion = \"0.3.0\"\n");
        write(&root, "src/lib.rs", "//! 库门面。\npub fn build() {}\n");
        write(
            &root,
            "core/src/gateway/protocol.rs",
            "pub const SUPPORTED_METHODS: &[&str] = &[\n    \"alpha.one\",\n];\n",
        );
        write(&root, "scripts/verify.sh", "#!/usr/bin/env bash\ntrue\n");
        root
    }

    #[test]
    fn generates_nine_pages_and_manifest() {
        let project = fixture();
        let project_name = project
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_string();
        let out = tmp_dir("out");
        let outcome = generate(
            &project,
            &CollectOptions::default(),
            &[SymbolFact {
                name: "injected".to_string(),
                kind: "function".to_string(),
                path: "src/lib.rs".to_string(),
                line: 2,
            }],
            &out,
        )
        .unwrap();

        assert_eq!(outcome.wiki.pages.len(), 9);
        assert!(!outcome.wiki.verified);
        assert!(outcome.output_dir.join("manifest.json").is_file());
        assert!(outcome.output_dir.join("README.md").is_file());
        assert!(outcome.output_dir.join("pages/README.md").is_file());
        assert!(outcome.output_dir.join("pages/08-business-cards.md").is_file());

        // 注入符号进入了页面证据
        let modules = std::fs::read_to_string(outcome.output_dir.join("pages/03-modules.md")).unwrap();
        assert!(modules.contains("injected"));

        // 重新读回
        let loaded = load(&project, &out).unwrap();
        assert_eq!(loaded.project_name, project_name);
        assert_eq!(outcome.wiki.project_name, project_name);
        assert_eq!(loaded.pages.len(), 9);
        assert_eq!(loaded.stats.pages, 9);
        assert_eq!(loaded.stats.gateway_methods, 1);
        assert!(loaded.warnings.iter().any(|w| w.contains(".git/HEAD")));
    }

    #[test]
    fn regenerate_is_byte_identical_except_timestamp() {
        let project = fixture();
        let out = tmp_dir("out");
        let first = generate(&project, &CollectOptions::default(), &[], &out).unwrap();
        let first_md = strip_timestamp(
            &std::fs::read_to_string(first.output_dir.join("pages/04-gateway-rpc.md")).unwrap(),
        );
        let second = generate(&project, &CollectOptions::default(), &[], &out).unwrap();
        let second_md = strip_timestamp(
            &std::fs::read_to_string(second.output_dir.join("pages/04-gateway-rpc.md")).unwrap(),
        );
        assert_eq!(first_md, second_md, "同一份源码的正文必须可重放");
    }

    /// 去掉生成时间行（唯一允许变化的字段）。
    fn strip_timestamp(markdown: &str) -> String {
        markdown
            .lines()
            .filter(|line| !line.starts_with("> 生成时间："))
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn page_and_pages_are_guarded() {
        let project = fixture();
        let out = tmp_dir("out");
        generate(&project, &CollectOptions::default(), &[], &out).unwrap();

        let metas = pages(&project, &out).unwrap();
        assert_eq!(metas.len(), 9);
        assert_eq!(metas[0].slug, "README");

        let content = page(&project, "01-architecture", &out).unwrap();
        assert_eq!(content.status, PageStatus::Generated);
        assert!(content.markdown.contains("# 架构"));

        let err = page(&project, "../manifest", &out).unwrap_err();
        assert_eq!(err.code(), "INVALID_PARAMS");
        let err = page(&project, "99-missing", &out).unwrap_err();
        assert_eq!(err.code(), "NOT_FOUND");
    }

    #[test]
    fn load_without_generation_is_not_found() {
        let project = fixture();
        let out = tmp_dir("empty_out");
        let err = load(&project, &out).unwrap_err();
        assert_eq!(err.code(), "NOT_FOUND");
        assert!(list(&out).is_empty());
    }

    #[test]
    fn invalid_project_surfaces_stable_code() {
        let out = tmp_dir("out");
        let err = generate(
            Path::new("/definitely/not/here/codewiki"),
            &CollectOptions::default(),
            &[],
            &out,
        )
        .unwrap_err();
        assert_eq!(err.code(), "INVALID_PROJECT");
    }

    #[test]
    fn list_returns_generated_projects() {
        let project = fixture();
        let project_name = project
            .file_name()
            .unwrap()
            .to_string_lossy()
            .to_string();
        let out = tmp_dir("out");
        generate(&project, &CollectOptions::default(), &[], &out).unwrap();
        let items = list(&out);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].project_name, project_name);
    }
}
