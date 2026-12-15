//! 有界静态扫描：只读磁盘，**不执行任何命令、不联网**。
//!
//! 口径（必须写进产物，避免读者误读）：
//! - 上限（文件数 / 单文件字节 / 深度）全部来自 [`CollectOptions`]；
//! - 路径一律相对项目根、以 `/` 分隔记录；
//! - 统计的是「本次扫描时点磁盘上可见的文件」，**不是** `git ls-files` ——
//!   未跟踪文件也会被计入，构建产物目录按 [`SKIP_DIRS`] 跳过；
//! - 超限只截断 + 记警告，绝不因为一个坏文件中断整次生成。

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::model::{LangStat, WikiError};

/// 默认文件数上限。
pub const DEFAULT_MAX_FILES: usize = 20_000;
/// 文件数下限（再小就没有统计意义）。
pub const MIN_MAX_FILES: usize = 16;
/// 文件数上限（防止一次生成吃掉整台机器）。
pub const MAX_MAX_FILES: usize = 20_000;
/// 默认单文件读取上限：512 KiB。
pub const DEFAULT_MAX_FILE_BYTES: u64 = 512 * 1024;
/// 单文件读取下限 / 上限。
pub const MIN_MAX_FILE_BYTES: u64 = 4 * 1024;
pub const MAX_MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;
/// 相对项目根的扫描深度上限。
pub const MAX_DEPTH: usize = 12;
/// 全项目符号上限（防止巨型仓库把 manifest 撑爆）。
pub const MAX_SYMBOLS: usize = 120_000;
/// 单文件符号上限。
const MAX_SYMBOLS_PER_FILE: usize = 120;

/// 构建产物 / 依赖 / 缓存目录：一律跳过（名字匹配，不含路径）。
pub const SKIP_DIRS: &[&str] = &[
    "target",
    "node_modules",
    ".git",
    "dist",
    "build",
    ".venv",
    "venv",
    "__pycache__",
    ".next",
    ".turbo",
    "coverage",
];

/// 扫描参数（RPC 可选覆盖；全部有界钳制）。
#[derive(Debug, Clone)]
pub struct CollectOptions {
    /// 文件数上限。
    pub max_files: usize,
    /// 单文件读取上限（字节）。
    pub max_file_bytes: u64,
    /// 额外跳过的目录名（与 [`SKIP_DIRS`] 合并，按名字匹配任意层级）。
    pub exclude: Vec<String>,
}

impl Default for CollectOptions {
    fn default() -> Self {
        Self {
            max_files: DEFAULT_MAX_FILES,
            max_file_bytes: DEFAULT_MAX_FILE_BYTES,
            exclude: Vec::new(),
        }
    }
}

impl CollectOptions {
    /// 钳制到合法区间，并规整 exclude（去空白、去分隔符）。
    pub fn normalized(&self) -> Self {
        Self {
            max_files: self.max_files.clamp(MIN_MAX_FILES, MAX_MAX_FILES),
            max_file_bytes: self.max_file_bytes.clamp(MIN_MAX_FILE_BYTES, MAX_MAX_FILE_BYTES),
            exclude: self
                .exclude
                .iter()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty() && !s.contains('/') && !s.contains('\\'))
                .collect(),
        }
    }

    fn excluded(&self) -> BTreeSet<String> {
        self.normalized().exclude.into_iter().collect()
    }
}

/// 顶层目录统计（`(root)` 表示根目录下的散文件）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DirStat {
    pub name: String,
    pub files: usize,
    pub bytes: u64,
}

/// 一个符号（定义位置 + 行号）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SymbolFact {
    pub name: String,
    pub kind: String,
    pub path: String,
    pub line: usize,
}

/// 一个目录（模块）的事实：文件数 / 符号数 / 模块文档 / 符号样例。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModuleFacts {
    /// 相对项目根的目录（`.` 表示根目录）。
    pub path: String,
    pub files: usize,
    pub symbols: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub doc: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub samples: Vec<SymbolFact>,
}

/// 一份依赖清单的事实。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestFacts {
    pub file: String,
    /// `cargo` / `npm` / `python-requirements` / `python-project`
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub packages: Vec<String>,
    /// 工作区成员（仅 Cargo `[workspace] members`）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<String>,
    /// 清单声明的可执行入口（Cargo `[[bin]]` / npm `bin`）。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bins: Vec<String>,
    /// npm `scripts` 键名。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scripts: Vec<String>,
}

/// 网关方法按前缀分组（用来生成 RPC 页的分组表）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GatewayGroup {
    pub prefix: String,
    pub count: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub examples: Vec<String>,
}

/// 网关方法声明的事实（来源 + 总数 + 分组）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GatewayFacts {
    /// `文件:行号`；未检测到时为 `None`。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    pub methods: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<GatewayGroup>,
}

/// 脚本文件事实。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScriptFacts {
    pub path: String,
    pub bytes: u64,
}

/// 子目录里的清单标记（多栈识别用）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StackMarker {
    pub path: String,
    pub kind: String,
}

/// 入口点事实（可执行文件 / npm 脚本 / Python 工程）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryPoint {
    pub path: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// 一次扫描的全部事实（渲染层的唯一输入）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoFacts {
    pub project_root: String,
    pub project_name: String,
    /// RFC3339（UTC）。
    pub generated_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub git_head: Option<String>,
    pub dirs: Vec<DirStat>,
    pub langs: Vec<LangStat>,
    pub modules: Vec<ModuleFacts>,
    pub symbols: Vec<SymbolFact>,
    pub manifests: Vec<ManifestFacts>,
    /// 子目录里检测到的清单文件（多栈）。
    pub stack_markers: Vec<StackMarker>,
    pub gateway: GatewayFacts,
    pub scripts: Vec<ScriptFacts>,
    pub entry_points: Vec<EntryPoint>,
    /// 本次生效的文件数上限（页面里要写明，避免读者误读统计口径）。
    pub max_files: usize,
    /// 本次生效的单文件读取上限（字节）。
    pub max_file_bytes: u64,
    pub files_scanned: usize,
    pub bytes_scanned: u64,
    pub lines_scanned: usize,
    pub dirs_scanned: usize,
    /// 超过单文件上限 / 非文本而跳过的文件数。
    pub skipped_files: usize,
    /// 读取失败的文件数（权限 / 非 UTF-8）。
    pub unreadable_files: usize,
    /// 是否触达文件数 / 深度 / 符号上限。
    pub truncated: bool,
    pub dependencies: usize,
    pub warnings: Vec<String>,
}

/// 扫描中间态：只保留渲染需要的字段，不持有全文。
struct ScannedFile {
    rel: String,
    dir: String,
    doc: Option<String>,
}

/// 静态扫描项目目录。
///
/// `injected` 是调用方注入的符号（生产走 `codeintel` 的 tree-sitter 解析）；
/// 本函数自己的行扫描始终执行，二者按 `(path,line,name)` 去重 —— 即使注入层
/// 不可用，wiki 也仍有可回查的符号证据。
pub fn collect(
    project: &Path,
    options: &CollectOptions,
    injected: &[SymbolFact],
) -> Result<RepoFacts, WikiError> {
    let opts = options.normalized();
    let root = project
        .canonicalize()
        .map_err(|e| WikiError::invalid_project(format!("项目目录不可读：{e}")))?;
    if !root.is_dir() {
        return Err(WikiError::invalid_project(format!(
            "不是目录：{}",
            root.display()
        )));
    }

    let mut facts = RepoFacts {
        project_root: root.to_string_lossy().to_string(),
        project_name: root
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "project".to_string()),
        generated_at: chrono::Utc::now().to_rfc3339(),
        git_head: read_git_head(&root),
        max_files: opts.max_files,
        max_file_bytes: opts.max_file_bytes,
        ..Default::default()
    };

    let excluded = opts.excluded();
    let mut dir_files: BTreeMap<String, usize> = BTreeMap::new();
    let mut dir_bytes: BTreeMap<String, u64> = BTreeMap::new();
    let mut lang_map: BTreeMap<&'static str, LangStat> = BTreeMap::new();
    let mut scanned: Vec<ScannedFile> = Vec::new();
    let mut symbols: Vec<SymbolFact> = Vec::new();
    let mut stack_markers: Vec<StackMarker> = Vec::new();
    let mut dirs_scanned = 0usize;
    let mut files_truncated = false;
    let mut depth_truncated = false;

    // 手写栈 + 反向压栈：保证遍历顺序稳定（同一份源码 → 同一批被截断的文件）。
    let mut stack: Vec<(PathBuf, usize)> = vec![(root.clone(), 0)];
    'walk: while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            facts.unreadable_files += 1;
            continue;
        };
        let mut children: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        children.sort();
        let mut subdirs: Vec<PathBuf> = Vec::new();
        for path in children {
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if path.is_dir() {
                if is_skipped_dir(&name) || excluded.contains(&name) {
                    continue;
                }
                if depth >= MAX_DEPTH {
                    depth_truncated = true;
                    continue;
                }
                subdirs.push(path);
                continue;
            }
            if !path.is_file() {
                continue;
            }
            if scanned.len() >= opts.max_files {
                files_truncated = true;
                break 'walk;
            }
            let rel = rel_path(&root, &path);
            if let Some(kind) = manifest_kind(&name) {
                if stack_markers.len() < 80 {
                    stack_markers.push(StackMarker {
                        path: rel.clone(),
                        kind: kind.to_string(),
                    });
                }
            }
            let top = match rel.split_once('/') {
                Some((head, _)) => head.to_string(),
                None => "(root)".to_string(),
            };
            let bytes = path.metadata().map(|m| m.len()).unwrap_or(0);
            *dir_files.entry(top.clone()).or_insert(0) += 1;
            *dir_bytes.entry(top).or_insert(0) += bytes;
            facts.bytes_scanned += bytes;

            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let Some(lang) = lang_of(&ext) else {
                continue;
            };

            let oversized = bytes > opts.max_file_bytes;
            if oversized {
                facts.skipped_files += 1;
            }
            let text = if oversized {
                None
            } else {
                match std::fs::read_to_string(&path) {
                    Ok(t) => Some(t),
                    Err(_) => {
                        facts.unreadable_files += 1;
                        None
                    }
                }
            };
            let line_count = text.as_deref().map(|t| t.lines().count()).unwrap_or(0);
            let entry = lang_map.entry(lang).or_insert_with(|| LangStat {
                name: lang.to_string(),
                ..Default::default()
            });
            entry.files += 1;
            entry.bytes += bytes;
            entry.lines += line_count;
            facts.lines_scanned += line_count;

            let doc = text.as_deref().and_then(|t| module_doc(lang, t));
            if let Some(t) = text.as_deref() {
                scan_symbols(&rel, lang, t, &mut symbols);
            }
            scanned.push(ScannedFile {
                rel: rel.clone(),
                dir: parent_dir(&rel),
                doc,
            });
        }
        for sub in subdirs.into_iter().rev() {
            dirs_scanned += 1;
            stack.push((sub, depth + 1));
        }
    }

    facts.files_scanned = scanned.len();
    facts.dirs_scanned = dirs_scanned;
    stack_markers.sort_by(|a, b| a.path.cmp(&b.path));
    facts.stack_markers = stack_markers;

    facts.dirs = dir_files
        .iter()
        .map(|(name, files)| DirStat {
            name: name.clone(),
            files: *files,
            bytes: dir_bytes.get(name).copied().unwrap_or(0),
        })
        .collect();
    facts.dirs.sort_by(|a, b| {
        b.files
            .cmp(&a.files)
            .then_with(|| b.bytes.cmp(&a.bytes))
            .then_with(|| a.name.cmp(&b.name))
    });

    facts.langs = lang_map.into_values().collect();
    facts.langs.sort_by(|a, b| {
        b.bytes
            .cmp(&a.bytes)
            .then_with(|| b.files.cmp(&a.files))
            .then_with(|| a.name.cmp(&b.name))
    });

    // 符号：行扫描 + 注入（tree-sitter）合并去重。
    for sym in injected {
        if sym.name.trim().is_empty() || sym.path.trim().is_empty() {
            continue;
        }
        symbols.push(SymbolFact {
            name: sym.name.trim().to_string(),
            kind: sym.kind.trim().to_string(),
            path: normalize_rel(&sym.path),
            line: sym.line,
        });
    }
    symbols.sort_by(|a, b| {
        a.path
            .cmp(&b.path)
            .then_with(|| a.line.cmp(&b.line))
            .then_with(|| a.name.cmp(&b.name))
    });
    symbols.dedup_by(|a, b| a.path == b.path && a.line == b.line && a.name == b.name);
    if symbols.len() >= MAX_SYMBOLS {
        symbols.truncate(MAX_SYMBOLS);
        facts
            .warnings
            .push(format!("符号数量达到上限 {MAX_SYMBOLS}，已截断（不影响页面与统计）"));
    }
    facts.symbols = symbols;

    let modules = build_modules(&scanned, &facts.symbols);
    facts.modules = modules;
    let manifests = build_manifests(&root, &facts.stack_markers);
    facts.manifests = manifests;
    facts.gateway = parse_gateway(&root, &scanned);
    facts.scripts = build_scripts(&root, &scanned);
    facts.entry_points = build_entry_points(&scanned, &facts.manifests);
    facts.dependencies = unique_dependencies(&facts.manifests);

    if files_truncated {
        facts.truncated = true;
        facts.warnings.push(format!(
            "文件数达到上限 {}，扫描已截断，结果不完整",
            opts.max_files
        ));
    }
    if depth_truncated {
        facts.truncated = true;
        facts.warnings.push(format!(
            "存在超过深度上限 {MAX_DEPTH} 的目录，已跳过，结果可能不完整"
        ));
    }
    if facts.unreadable_files > 0 {
        facts.warnings.push(format!(
            "{} 个文件不可读或非 UTF-8，已在统计中跳过",
            facts.unreadable_files
        ));
    }
    if facts.skipped_files > 0 {
        facts.warnings.push(format!(
            "{} 个文件超过单文件上限（{} 字节），只计大小不计内容",
            facts.skipped_files, opts.max_file_bytes
        ));
    }
    if facts.git_head.is_none() {
        facts
            .warnings
            .push("未解析到 .git/HEAD，git 版本留空（不编造）".to_string());
    }
    if facts.gateway.source.is_none() {
        facts
            .warnings
            .push("未检测到 SUPPORTED_METHODS 声明，网关 RPC 页只有骨架".to_string());
    }
    if facts.manifests.is_empty() {
        facts.warnings.push(
            "根目录未检测到 Cargo.toml / package.json / requirements.txt / pyproject.toml"
                .to_string(),
        );
    }
    if facts.symbols.is_empty() {
        facts
            .warnings
            .push("未提取到任何符号（项目可能不含受支持的语言）".to_string());
    }

    Ok(facts)
}

/// 目录是否属于构建产物 / 依赖 / 缓存。
pub fn is_skipped_dir(name: &str) -> bool {
    SKIP_DIRS.contains(&name)
}

/// 清单文件名 → 栈类型。
fn manifest_kind(name: &str) -> Option<&'static str> {
    Some(match name {
        "Cargo.toml" => "cargo",
        "package.json" => "npm",
        "requirements.txt" => "python-requirements",
        "pyproject.toml" => "python-project",
        _ => return None,
    })
}

/// 相对项目根、统一 `/` 分隔。
fn rel_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| path.to_string_lossy().replace('\\', "/"))
}

/// 归一化外部注入的路径（`\` → `/`，去掉 `./`）。
fn normalize_rel(path: &str) -> String {
    path.trim()
        .replace('\\', "/")
        .trim_start_matches("./")
        .to_string()
}

/// 文件所在目录（根目录为 `.`）。
fn parent_dir(rel: &str) -> String {
    match rel.rsplit_once('/') {
        Some((dir, _)) if !dir.is_empty() => dir.to_string(),
        _ => ".".to_string(),
    }
}

/// 扩展名 → 语言名（只覆盖常见文本语言；未知扩展名返回 `None`）。
pub fn lang_of(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "rs" => "Rust",
        "ts" | "tsx" | "mts" | "cts" => "TypeScript",
        "js" | "jsx" | "mjs" | "cjs" => "JavaScript",
        "vue" => "Vue",
        "py" => "Python",
        "go" => "Go",
        "java" => "Java",
        "kt" | "kts" => "Kotlin",
        "c" | "h" => "C",
        "cc" | "cpp" | "cxx" | "hpp" => "C++",
        "cs" => "C#",
        "rb" => "Ruby",
        "php" => "PHP",
        "swift" => "Swift",
        "scala" => "Scala",
        "sh" | "bash" => "Shell",
        "sql" => "SQL",
        "md" | "mdx" => "Markdown",
        "toml" => "TOML",
        "yaml" | "yml" => "YAML",
        "json" => "JSON",
        "html" | "htm" => "HTML",
        "css" => "CSS",
        "scss" => "SCSS",
        _ => return None,
    })
}

/// 读取 `.git/HEAD`（不调用 git 命令）：`ref: refs/heads/x` 时继续读引用文件。
fn read_git_head(root: &Path) -> Option<String> {
    let head = std::fs::read_to_string(root.join(".git").join("HEAD")).ok()?;
    let head = head.trim();
    if let Some(reference) = head.strip_prefix("ref: ") {
        let path = root.join(".git").join(reference.trim());
        let sha = std::fs::read_to_string(path).ok()?;
        let sha = sha.trim();
        if sha.is_empty() {
            None
        } else {
            Some(sha.to_string())
        }
    } else if !head.is_empty() && head.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(head.to_string())
    } else {
        None
    }
}

/// 去掉可见性 / 异步 / 导出等修饰词，露出定义关键字。
fn strip_modifiers(mut s: &str) -> &str {
    const MODS: &[&str] = &[
        "pub(crate)",
        "pub(super)",
        "pub(self)",
        "pub",
        "export",
        "default",
        "declare",
        "abstract",
        "async",
        "unsafe",
        "extern",
        "inline",
    ];
    loop {
        let mut changed = false;
        for m in MODS {
            if let Some(rest) = s.strip_prefix(m) {
                if rest.starts_with(' ') || rest.starts_with('\t') {
                    s = rest.trim_start();
                    changed = true;
                    break;
                }
            }
        }
        if !changed {
            return s;
        }
    }
}

/// 定义关键字 → 符号类型（按语言选择表，避免把 JS `const` 变量当符号）。
fn symbol_keyword<'a>(line: &'a str, lang: &str) -> Option<(&'static str, &'a str)> {
    let table: &[(&str, &str)] = match lang {
        "Rust" => &[
            ("fn ", "function"),
            ("struct ", "struct"),
            ("enum ", "enum"),
            ("trait ", "trait"),
            ("type ", "type"),
            ("mod ", "module"),
            ("const ", "const"),
            ("static ", "static"),
        ],
        "Python" => &[("def ", "function"), ("class ", "class")],
        "Go" => &[
            ("func ", "function"),
            ("type ", "type"),
            ("const ", "const"),
        ],
        "Java" | "Kotlin" => &[
            ("class ", "class"),
            ("interface ", "interface"),
            ("fun ", "function"),
            ("object ", "object"),
        ],
        _ => &[
            ("function ", "function"),
            ("class ", "class"),
            ("interface ", "interface"),
            ("type ", "type"),
            ("enum ", "enum"),
        ],
    };
    for (kw, kind) in table {
        if let Some(rest) = line.strip_prefix(kw) {
            return Some((kind, rest));
        }
    }
    None
}

/// 取定义名（遇到非标识符字符即停）。
fn symbol_name(rest: &str) -> String {
    let mut out = String::new();
    for ch in rest.trim_start().chars() {
        if ch.is_alphanumeric() || ch == '_' {
            out.push(ch);
        } else {
            break;
        }
    }
    if out.chars().count() > 80 {
        out = out.chars().take(80).collect();
    }
    out
}

/// 行扫描提取定义符号（不解析语义，只认行首关键字）。
fn scan_symbols(rel: &str, lang: &'static str, text: &str, out: &mut Vec<SymbolFact>) {
    if out.len() >= MAX_SYMBOLS {
        return;
    }
    if !matches!(
        lang,
        "Rust" | "TypeScript" | "JavaScript" | "Vue" | "Python" | "Go" | "Java" | "Kotlin"
    ) {
        return;
    }
    let mut per_file = 0usize;
    for (idx, raw) in text.lines().enumerate() {
        if per_file >= MAX_SYMBOLS_PER_FILE || out.len() >= MAX_SYMBOLS {
            break;
        }
        let line = raw.trim_start();
        if line.starts_with("//")
            || line.starts_with('*')
            || line.starts_with("/*")
            || line.starts_with("--")
            || (line.starts_with('#') && !line.starts_with("#["))
        {
            continue;
        }
        let normalized = strip_modifiers(line);
        let Some((kind, rest)) = symbol_keyword(normalized, lang) else {
            continue;
        };
        let name = symbol_name(rest);
        let valid_start = name
            .chars()
            .next()
            .map(|c| c.is_alphabetic() || c == '_')
            .unwrap_or(false);
        if !valid_start {
            continue;
        }
        out.push(SymbolFact {
            name,
            kind: kind.to_string(),
            path: rel.to_string(),
            line: idx + 1,
        });
        per_file += 1;
    }
}

/// 提取模块级文档（Rust `//!` / `/** */`、Python 三引号），截断 240 字。
fn module_doc(lang: &'static str, text: &str) -> Option<String> {
    let mut out = String::new();
    let mut block_comment = false;
    for raw in text.lines().take(80) {
        let line = raw.trim();
        if block_comment {
            if let Some(idx) = line.find("*/") {
                out.push_str(line[..idx].trim_start_matches('*').trim());
                break;
            }
            out.push_str(line.trim_start_matches('*').trim());
            out.push(' ');
            continue;
        }
        if line.is_empty() {
            if out.trim().is_empty() {
                continue;
            }
            break;
        }
        if let Some(rest) = line.strip_prefix("//!") {
            out.push_str(rest.trim());
            out.push(' ');
            continue;
        }
        if line.starts_with("/**") {
            let body = line.trim_start_matches("/**");
            if let Some(idx) = body.find("*/") {
                out.push_str(&body[..idx]);
                break;
            }
            out.push_str(body);
            out.push(' ');
            block_comment = true;
            continue;
        }
        break;
    }

    if out.trim().is_empty() && lang == "Python" {
        let mut py = String::new();
        let mut started = false;
        for raw in text.lines().take(80) {
            let line = raw.trim();
            if !started {
                if line.is_empty() {
                    continue;
                }
                let body = line
                    .strip_prefix("\"\"\"")
                    .or_else(|| line.strip_prefix("'''"));
                let Some(body) = body else { break };
                started = true;
                if let Some(idx) = find_triple(body) {
                    py.push_str(&body[..idx]);
                    break;
                }
                py.push_str(body);
                py.push(' ');
                continue;
            }
            if let Some(idx) = find_triple(line) {
                py.push_str(&line[..idx]);
                break;
            }
            py.push_str(line);
            py.push(' ');
        }
        if !py.trim().is_empty() {
            out = py;
        }
    }

    let doc = out.split_whitespace().collect::<Vec<_>>().join(" ");
    let doc = doc.trim().to_string();
    if doc.is_empty() {
        None
    } else {
        Some(truncate_chars(&doc, 240))
    }
}

/// 找三引号（`"""` 或 `'''`）位置。
fn find_triple(s: &str) -> Option<usize> {
    s.find("\"\"\"").or_else(|| s.find("'''"))
}

/// 按字符数截断（不切坏 UTF-8）。
fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max).collect();
    out.push('…');
    out
}

/// 按目录聚合模块（目录即模块，语言无关）。
fn build_modules(scanned: &[ScannedFile], symbols: &[SymbolFact]) -> Vec<ModuleFacts> {
    let mut files_by_dir: BTreeMap<String, Vec<&ScannedFile>> = BTreeMap::new();
    for f in scanned {
        files_by_dir.entry(f.dir.clone()).or_default().push(f);
    }
    let mut symbols_by_dir: BTreeMap<String, Vec<&SymbolFact>> = BTreeMap::new();
    for s in symbols {
        symbols_by_dir
            .entry(parent_dir(&s.path))
            .or_default()
            .push(s);
    }

    let mut modules: Vec<ModuleFacts> = Vec::new();
    for (path, files) in &files_by_dir {
        let syms = symbols_by_dir.get(path).cloned().unwrap_or_default();
        let doc = files.iter().find_map(|f| f.doc.clone());
        let mut samples: Vec<SymbolFact> = syms.iter().take(8).map(|s| (*s).clone()).collect();
        samples.sort_by(|a, b| a.line.cmp(&b.line).then_with(|| a.name.cmp(&b.name)));
        modules.push(ModuleFacts {
            path: path.clone(),
            files: files.len(),
            symbols: syms.len(),
            doc,
            samples,
        });
    }
    modules.sort_by(|a, b| {
        b.files
            .cmp(&a.files)
            .then_with(|| b.symbols.cmp(&a.symbols))
            .then_with(|| a.path.cmp(&b.path))
    });
    modules
}

/// 读取扫描到的清单文件（根目录 + 子目录，最多 40 份）并解析。
///
/// 只认 [`manifest_kind`] 里登记的文件名；同一路径重复出现只解析一次。
fn build_manifests(root: &Path, markers: &[StackMarker]) -> Vec<ManifestFacts> {
    let mut out = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for marker in markers {
        if out.len() >= 40 {
            break;
        }
        if !seen.insert(marker.path.clone()) {
            continue;
        }
        let path = root.join(&marker.path);
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let manifest = match marker.kind.as_str() {
            "cargo" => parse_cargo(&marker.path, &text),
            "npm" => parse_package_json(&marker.path, &text),
            "python-requirements" => parse_requirements(&marker.path, &text),
            "python-project" => parse_pyproject(&marker.path, &text),
            _ => continue,
        };
        out.push(manifest);
    }
    out
}

/// 取 TOML 段落正文（到下一个 `\n[` 为止）。
fn toml_section<'a>(text: &'a str, header: &str) -> Option<&'a str> {
    let pos = if text.starts_with(header) {
        0
    } else {
        text.find(&format!("\n{header}"))? + 1
    };
    let rest = &text[pos + header.len()..];
    let end = rest.find("\n[").unwrap_or(rest.len());
    Some(&rest[..end])
}

/// 取 TOML 段落里的字符串值（`key = "value"`）。
fn toml_value(section: &str, key: &str) -> Option<String> {
    for line in section.lines() {
        let line = line.trim();
        let Some(rest) = line.strip_prefix(key) else {
            continue;
        };
        if !(rest.starts_with(' ') || rest.starts_with('\t') || rest.starts_with('=')) {
            continue;
        }
        let Some(rest) = rest.trim_start().strip_prefix('=') else {
            continue;
        };
        let value = rest.trim().trim_matches('"').trim();
        if value.is_empty() {
            return None;
        }
        return Some(value.to_string());
    }
    None
}

/// 取 TOML 数组值（`key = ["a", "b"]`，允许跨行）。
fn toml_array(text: &str, key: &str) -> Vec<String> {
    let Some(pos) = text.find(key) else {
        return Vec::new();
    };
    let rest = &text[pos + key.len()..];
    let Some(start) = rest.find('[') else {
        return Vec::new();
    };
    let body = &rest[start + 1..];
    let Some(end) = body.find(']') else {
        return Vec::new();
    };
    body[..end]
        .split(',')
        .map(|s| s.trim().trim_matches('"').trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

/// 解析 Cargo 清单：版本 / 依赖 / workspace members / `[[bin]]`。
fn parse_cargo(rel: &str, text: &str) -> ManifestFacts {
    let version = toml_section(text, "[package]").and_then(|sec| toml_value(sec, "version"));
    let mut packages = Vec::new();
    for header in ["[dependencies]", "[dev-dependencies]", "[build-dependencies]"] {
        if let Some(section) = toml_section(text, header) {
            for line in section.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                if let Some((key, _)) = line.split_once('=') {
                    let key = key.trim().trim_matches('"');
                    if !key.is_empty() {
                        packages.push(key.to_string());
                    }
                }
            }
        }
    }
    let members = toml_array(text, "members");
    let mut bins = Vec::new();
    let mut cursor = 0usize;
    while let Some(pos) = text[cursor..].find("[[bin]]") {
        let start = cursor + pos + "[[bin]]".len();
        let end = text[start..]
            .find("\n[")
            .map(|e| start + e)
            .unwrap_or(text.len());
        if let Some(name) = toml_value(&text[start..end], "name") {
            bins.push(name);
        }
        if end <= start {
            break;
        }
        cursor = end;
    }
    ManifestFacts {
        file: rel.to_string(),
        kind: "cargo".to_string(),
        version,
        packages: dedup_cap(packages, 80),
        members: dedup_cap(members, 40),
        bins: dedup_cap(bins, 20),
        scripts: Vec::new(),
    }
}

/// 解析 package.json：版本 / 依赖 / bin / scripts。
fn parse_package_json(rel: &str, text: &str) -> ManifestFacts {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return ManifestFacts {
            file: rel.to_string(),
            kind: "npm".to_string(),
            ..Default::default()
        };
    };
    let version = value
        .get("version")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let mut packages = Vec::new();
    for section in ["dependencies", "devDependencies", "peerDependencies"] {
        if let Some(map) = value.get(section).and_then(|v| v.as_object()) {
            packages.extend(map.keys().cloned());
        }
    }
    let mut bins = Vec::new();
    match value.get("bin") {
        Some(serde_json::Value::Object(map)) => bins.extend(map.keys().cloned()),
        Some(serde_json::Value::String(s)) => bins.push(s.clone()),
        _ => {}
    }
    let scripts = value
        .get("scripts")
        .and_then(|v| v.as_object())
        .map(|m| m.keys().cloned().collect())
        .unwrap_or_default();
    ManifestFacts {
        file: rel.to_string(),
        kind: "npm".to_string(),
        version,
        packages: dedup_cap(packages, 100),
        members: Vec::new(),
        bins: dedup_cap(bins, 20),
        scripts: dedup_cap(scripts, 30),
    }
}

/// 解析 requirements.txt：只取包名，忽略注释 / 选项行。
fn parse_requirements(rel: &str, text: &str) -> ManifestFacts {
    let mut packages = Vec::new();
    for line in text.lines().take(400) {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('-') {
            continue;
        }
        let name = line
            .split(|c: char| {
                !(c.is_alphanumeric() || c == '-' || c == '_' || c == '.')
            })
            .next()
            .unwrap_or("")
            .to_string();
        if !name.is_empty() {
            packages.push(name);
        }
    }
    ManifestFacts {
        file: rel.to_string(),
        kind: "python-requirements".to_string(),
        version: None,
        packages: dedup_cap(packages, 100),
        members: Vec::new(),
        bins: Vec::new(),
        scripts: Vec::new(),
    }
}

/// 解析 pyproject：`[project]` 版本 / dependencies。
fn parse_pyproject(rel: &str, text: &str) -> ManifestFacts {
    let version = toml_section(text, "[project]").and_then(|sec| toml_value(sec, "version"));
    let packages = toml_array(text, "dependencies");
    ManifestFacts {
        file: rel.to_string(),
        kind: "python-project".to_string(),
        version,
        packages: dedup_cap(packages, 100),
        members: Vec::new(),
        bins: Vec::new(),
        scripts: Vec::new(),
    }
}

/// 去重 + 排序 + 截断。
fn dedup_cap(items: Vec<String>, cap: usize) -> Vec<String> {
    let mut set: BTreeSet<String> = items.into_iter().map(|s| s.trim().to_string()).collect();
    set.remove("");
    set.into_iter().take(cap).collect()
}

/// 解析网关方法声明：定位 `SUPPORTED_METHODS` 常量并收集其中字符串字面量。
fn parse_gateway(root: &Path, scanned: &[ScannedFile]) -> GatewayFacts {
    let mut candidates: Vec<&str> = scanned
        .iter()
        .filter(|f| f.rel.ends_with("gateway/protocol.rs"))
        .map(|f| f.rel.as_str())
        .collect();
    if candidates.is_empty() {
        candidates = scanned
            .iter()
            .filter(|f| f.rel.ends_with("protocol.rs"))
            .map(|f| f.rel.as_str())
            .collect();
    }
    if candidates.is_empty() {
        candidates = scanned
            .iter()
            .filter(|f| f.rel.ends_with(".rs") && f.rel.contains("/gateway/"))
            .map(|f| f.rel.as_str())
            .collect();
    }
    for rel in candidates {
        let Ok(text) = std::fs::read_to_string(root.join(rel)) else {
            continue;
        };
        let Some((methods, line)) = parse_supported_methods(&text) else {
            continue;
        };
        return GatewayFacts {
            source: Some(format!("{rel}:{line}")),
            methods: methods.len(),
            groups: group_methods(&methods),
        };
    }
    GatewayFacts::default()
}

/// 从源码里抽 `SUPPORTED_METHODS` 的字符串字面量，返回（方法名, 常量所在行号）。
///
/// 只认声明（`const SUPPORTED_METHODS`），避免注释里提到常量名就误定位。
fn parse_supported_methods(text: &str) -> Option<(Vec<String>, usize)> {
    let pos = text.find("const SUPPORTED_METHODS")?;
    // 行号 = 该位置之前的换行数 + 1（`lines()` 会把「行首残段」也算一行，不能直接用）。
    let line = text[..pos].matches('\n').count() + 1;
    let rest = &text[pos..];
    let eq = rest.find("= &[")?;
    let body = &rest[eq + 4..];
    let end = body.find("];")?;
    let body = &body[..end];

    // 逐行收集字符串字面量：先跳过整行注释，避免把注释里的示例方法名当真声明。
    let mut methods = Vec::new();
    for line in body.lines() {
        if line.trim_start().starts_with("//") {
            continue;
        }
        let bytes = line.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i] != b'"' {
                i += 1;
                continue;
            }
            let start = i + 1;
            let mut j = start;
            while j < bytes.len() && bytes[j] != b'"' {
                j += 1;
            }
            if j >= bytes.len() {
                break;
            }
            if j > start {
                methods.push(line[start..j].to_string());
            }
            i = j + 1;
        }
    }
    if methods.is_empty() {
        None
    } else {
        Some((methods, line))
    }
}

/// 按首个 `.` 前缀分组（前缀内示例最多 4 条）。
fn group_methods(methods: &[String]) -> Vec<GatewayGroup> {
    let mut map: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for method in methods {
        let prefix = method
            .split('.')
            .next()
            .unwrap_or(method.as_str())
            .to_string();
        map.entry(prefix).or_default().push(method.clone());
    }
    let mut groups: Vec<GatewayGroup> = map
        .into_iter()
        .map(|(prefix, mut names)| {
            names.sort();
            names.dedup();
            let count = names.len();
            names.truncate(4);
            GatewayGroup {
                prefix,
                count,
                examples: names,
            }
        })
        .collect();
    groups.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.prefix.cmp(&b.prefix)));
    groups
}

/// 收集 `scripts/` 下的脚本文件（最多 150 个；字节数从磁盘实时读取）。
fn build_scripts(root: &Path, scanned: &[ScannedFile]) -> Vec<ScriptFacts> {
    let mut out: Vec<ScriptFacts> = scanned
        .iter()
        .filter(|f| f.rel.starts_with("scripts/"))
        .filter(|f| {
            let ext = f.rel.rsplit('.').next().unwrap_or("");
            matches!(
                ext,
                "sh" | "bash" | "py" | "mjs" | "cjs" | "js" | "cmd" | "ps1"
            )
        })
        .map(|f| ScriptFacts {
            path: f.rel.clone(),
            bytes: std::fs::metadata(root.join(&f.rel))
                .map(|m| m.len())
                .unwrap_or(0),
        })
        .collect();
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out.truncate(150);
    out
}

/// 入口点：`main.rs` / 清单声明的 bin / npm scripts / Python 工程。
fn build_entry_points(scanned: &[ScannedFile], manifests: &[ManifestFacts]) -> Vec<EntryPoint> {
    let mut out = Vec::new();
    for f in scanned
        .iter()
        .filter(|f| {
            f.rel == "main.rs" || f.rel == "src/main.rs" || f.rel.ends_with("/src/main.rs")
        })
        .take(12)
    {
        out.push(EntryPoint {
            path: f.rel.clone(),
            kind: "rust-main".to_string(),
            note: None,
        });
    }
    for manifest in manifests {
        // 只收「项目级」清单（根或一层子目录）：`skills/*/package.json` 这类
        // 供应商脚本会把入口表刷成噪声，它们不是本项目的入口。
        if manifest.file.matches('/').count() > 1 {
            continue;
        }
        for bin in &manifest.bins {
            out.push(EntryPoint {
                path: manifest.file.clone(),
                kind: format!("{}-bin", manifest.kind),
                note: Some(bin.clone()),
            });
        }
        for script in &manifest.scripts {
            out.push(EntryPoint {
                path: manifest.file.clone(),
                kind: "npm-script".to_string(),
                note: Some(script.clone()),
            });
        }
    }
    for manifest in manifests
        .iter()
        .filter(|m| m.kind.starts_with("python") && m.file.matches('/').count() <= 1)
    {
        out.push(EntryPoint {
            path: manifest.file.clone(),
            kind: "python-project".to_string(),
            note: None,
        });
    }
    out.sort_by(|a, b| a.kind.cmp(&b.kind).then_with(|| a.path.cmp(&b.path)));
    out.dedup_by(|a, b| a.kind == b.kind && a.path == b.path && a.note == b.note);
    out.truncate(60);
    out
}

/// 跨清单去重后的依赖条目数。
fn unique_dependencies(manifests: &[ManifestFacts]) -> usize {
    let mut set: BTreeSet<&str> = BTreeSet::new();
    for manifest in manifests {
        for package in &manifest.packages {
            set.insert(package.as_str());
        }
    }
    set.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    fn tmp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "codewiki_facts_{tag}_{}_{}",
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
        let root = tmp_dir("fixture");
        write(&root, "README.md", "# Demo 项目\n\n示例。\n");
        write(
            &root,
            "Cargo.toml",
            "[package]\nname = \"demo\"\nversion = \"0.1.0\"\n\n[dependencies]\nserde = \"1\"\n\n[[bin]]\nname = \"demo-cli\"\npath = \"src/main.rs\"\n",
        );
        write(&root, "src/main.rs", "//! 进程入口。\npub fn main() {}\nfn helper() {}\n");
        write(
            &root,
            "src/lib.rs",
            "//! 库门面。\npub struct Widget;\npub fn build() {}\n",
        );
        write(
            &root,
            "core/src/gateway/protocol.rs",
            "pub const DEFAULT_PORT: u16 = 18_790;\n\npub const SUPPORTED_METHODS: &[&str] = &[\n    \"alpha.one\",\n    \"alpha.two\",\n    \"beta.run\",\n];\n",
        );
        write(&root, "scripts/verify.sh", "#!/usr/bin/env bash\necho hi\n");
        write(
            &root,
            "package.json",
            "{\"name\":\"demo-web\",\"version\":\"1.0.0\",\"dependencies\":{\"vue\":\"^3\"},\"scripts\":{\"build\":\"vite build\"}}",
        );
        root
    }

    #[test]
    fn collects_structure_symbols_manifests_and_gateway() {
        let root = fixture();
        let facts = collect(&root, &CollectOptions::default(), &[]).unwrap();

        assert!(facts.files_scanned >= 7, "files={}", facts.files_scanned);
        assert_eq!(
            facts.project_name,
            root.file_name().unwrap().to_string_lossy().to_string()
        );
        assert!(facts.generated_at.contains('T'));

        // 符号：行扫描能拿到 build / Widget / main / helper
        let build = facts
            .symbols
            .iter()
            .find(|s| s.name == "build")
            .expect("src/lib.rs 的 build 应被提取");
        assert_eq!(build.path, "src/lib.rs");
        assert_eq!(build.line, 3);
        assert_eq!(build.kind, "function");
        assert!(facts.symbols.iter().any(|s| s.name == "Widget" && s.kind == "struct"));

        // 模块：src 目录、core/src/gateway 目录都应在
        assert!(facts.modules.iter().any(|m| m.path == "src"));
        assert!(facts.modules.iter().any(|m| m.path == "core/src/gateway"));

        // 清单：Cargo + npm
        assert_eq!(facts.manifests.len(), 2);
        let cargo = facts
            .manifests
            .iter()
            .find(|m| m.kind == "cargo")
            .expect("Cargo.toml 应被解析");
        assert_eq!(cargo.version.as_deref(), Some("0.1.0"));
        assert!(cargo.bins.contains(&"demo-cli".to_string()));
        assert!(cargo.packages.contains(&"serde".to_string()));

        // 网关：3 条方法，分组 alpha=2 / beta=1，来源带行号
        assert_eq!(facts.gateway.methods, 3);
        assert_eq!(facts.gateway.groups[0].prefix, "alpha");
        assert_eq!(facts.gateway.groups[0].count, 2);
        let source = facts.gateway.source.as_deref().unwrap();
        assert!(source.starts_with("core/src/gateway/protocol.rs:"), "{source}");

        // 脚本 + 入口
        assert!(facts.scripts.iter().any(|s| s.path == "scripts/verify.sh"));
        assert!(facts
            .entry_points
            .iter()
            .any(|e| e.kind == "cargo-bin" && e.note.as_deref() == Some("demo-cli")));
        assert!(facts.entry_points.iter().any(|e| e.kind == "rust-main"));

        // 没有 .git：必须诚实留空并记警告
        assert!(facts.git_head.is_none());
        assert!(facts.warnings.iter().any(|w| w.contains(".git/HEAD")));
    }

    #[test]
    fn respects_file_limit_and_reports_truncation() {
        let root = fixture();
        for index in 0..40 {
            write(&root, &format!("extra/f{index:02}.rs"), "pub fn extra() {}\n");
        }
        let facts = collect(
            &root,
            &CollectOptions {
                max_files: MIN_MAX_FILES,
                ..Default::default()
            },
            &[],
        )
        .unwrap();
        assert_eq!(facts.files_scanned, MIN_MAX_FILES);
        assert!(facts.truncated);
        assert!(facts.warnings.iter().any(|w| w.contains("不完整")));
    }

    #[test]
    fn injected_symbols_are_merged_and_deduplicated() {
        let root = fixture();
        let injected = vec![
            SymbolFact {
                name: "build".to_string(),
                kind: "function".to_string(),
                path: "./src/lib.rs".to_string(),
                line: 3,
            },
            SymbolFact {
                name: "from_index".to_string(),
                kind: "function".to_string(),
                path: "src/lib.rs".to_string(),
                line: 9,
            },
        ];
        let facts = collect(&root, &CollectOptions::default(), &injected).unwrap();
        assert_eq!(
            facts.symbols.iter().filter(|s| s.name == "build").count(),
            1,
            "同一 path/line/name 不应重复"
        );
        assert!(facts.symbols.iter().any(|s| s.name == "from_index"));
    }

    #[test]
    fn excluded_dir_is_skipped_by_name() {
        let root = fixture();
        write(&root, "vendor/gen.rs", "pub fn generated() {}\n");
        let facts = collect(
            &root,
            &CollectOptions {
                exclude: vec!["vendor".to_string()],
                ..Default::default()
            },
            &[],
        )
        .unwrap();
        assert!(
            !facts.dirs.iter().any(|d| d.name == "vendor"),
            "跳过目录不得计入顶层统计"
        );
        assert!(!facts.symbols.iter().any(|s| s.name == "generated"));
    }

    #[test]
    fn missing_project_is_invalid_not_panic() {
        let err = collect(
            Path::new("/definitely/not/here/codewiki"),
            &CollectOptions::default(),
            &[],
        )
        .unwrap_err();
        assert_eq!(err.code(), "INVALID_PROJECT");
    }

    #[test]
    fn parses_supported_methods_ignoring_comments() {
        let src = "// SUPPORTED_METHODS 注释里的假方法\npub const SUPPORTED_METHODS: &[&str] = &[\n    \"a.b\",\n    // \"fake.method\",\n    \"c.d\",\n];\n";
        let (methods, line) = parse_supported_methods(src).unwrap();
        assert_eq!(methods, vec!["a.b".to_string(), "c.d".to_string()]);
        assert_eq!(line, 2);
    }

    #[test]
    fn module_doc_extracts_rust_and_python() {
        assert_eq!(
            module_doc("Rust", "//! 第一行\n//! 第二行\n\npub fn x() {}\n").as_deref(),
            Some("第一行 第二行")
        );
        assert_eq!(
            module_doc("Python", "\"\"\"模块说明。\n第二行\"\"\"\n\ndef x():\n    pass\n").as_deref(),
            Some("模块说明。 第二行")
        );
        assert!(module_doc("Rust", "pub fn x() {}\n").is_none());
    }
}
