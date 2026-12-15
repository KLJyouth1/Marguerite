//! 代码审查报告（线 A · `review.diff` / `review.applyFix` 的确定性命中面）
//!
//! # 数据源唯一：`sessions.fileChanges`
//!
//! 本模块**不自己读 git、不自己算 diff**。改动正文只从
//! [`crate::gateway::session_changes::file_changes`] 取 —— 那是
//! `tools::file_change` 台账（Agent 真实落盘过的每一笔改动）的服务端 diff 出口。
//!
//! 为什么必须同源：前端「文件更改卡片」与「审查报告」是同一件事的两种呈现。
//! 若审查模块另开一条读取路径（git 工作区 / 再扫一遍磁盘），两份真相会分家：
//! 卡片说改了 3 个文件、报告说 5 个，用户没有任何办法判断谁对。
//! 因此 [`Stats::files_changed`] 直接等于同一次 `file_changes` 调用的 `changes.len()`。
//!
//! # 为什么问题识别必须是**规则**而不是模型
//!
//! `fix_patch` 会被真的 `git apply`。让模型来判「这一行能不能机械改写」，
//! 输出的补丁会在用户工作区里打出坏改动 —— 那是不可撤销的伤害。
//! 所以：
//! - 命中只由**确定性规则**产生（同一 diff 文本 → 同一 issues、同一 `id`）；
//! - 只有**能机械改写**的规则才产出 `fix_patch`（见 [`apply::rewrite_line`]）；
//! - 生成的补丁必须先在临时目录过 `git apply --check`，过不了就降级为 `""` 并记 `notes`。
//!
//! 语义类问题（命名、设计、可读性）本轮**不出** —— PRD 风险 R1 的裁定是
//! 「本轮只出 warn/info，不出 error」，而规则类才可以 error。

pub mod apply;
/// base-branch 审查：用 `git merge-base` 只审「实际会合入的改动」。
pub mod base_branch;

use serde_json::{json, Value};

use crate::gateway::session_changes;

/// 单次审查最多产出的问题条数（`max_issues` 的缺省值与硬上限）。
///
/// 硬上限的意义：`issues` 要经 WS 帧下发，无上限时一个巨型 diff 能把帧撑到
/// 客户端解析超时。截断后 `stats.issues` 如实反映**已下发**条数，并在 `notes` 记一行。
pub const MAX_ISSUES_DEFAULT: usize = 200;
/// `max_issues` 的硬上限（前端传更大值也按此截断）。
pub const MAX_ISSUES_HARD: usize = 1_000;

/// 超长函数阈值：单段连续新增超过这个行数即报 `oversized-fn`。
pub const OVERSIZED_FN_LINES: usize = 80;

/// 一条确定性命中（纯数据，不含 `id` / `fix_patch`）。
///
/// `severity` 用 `&'static str` 而不是枚举：它只在本模块内被赋值，取值恒为
/// `error` / `warn` / `info` 三者之一（契约 §2 只允许这三个），用枚举会引入
/// 一层与线格式无益的映射，而 `&'static str` 让「字面量即契约」一目了然。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// 稳定规则名（kebab-case），如 `unwrap-in-lib`
    pub rule: &'static str,
    /// 新增侧行号（1 起，且 > 0）
    pub line: usize,
    /// `error` | `warn` | `info`
    pub severity: &'static str,
    /// 人类可读说明
    pub message: String,
    /// 修法建议
    pub suggestion: String,
}

/// diff 里的一行**新增侧**（`+ ` 行），带新增侧行号。
///
/// `session_changes::unified_diff` 产出的文本没有 `@@` 块头，前缀是两字符
/// （`"+ "` / `"- "` / `"  "`），所以行号必须由遍历推出：它从第 1 行开始覆盖
/// 整个文件，上下文行与新增行各自占一个新增侧行号，删除行不占。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    /// 新增侧行号（1 起）
    pub line: usize,
    /// 行正文（已去掉两字符前缀）
    pub text: String,
}

/// 从 `session_changes` 的伪 unified diff 里抽出**新增侧**行及其行号。
///
/// 纯函数：只吃 diff 文本，不碰文件系统、不看全局状态 —— 因此可以逐行断言。
///
/// 三种前缀的语义（与 `session_changes::unified_diff` 严格对齐）：
/// - `"+ "` → 新增行，占一个新行号；
/// - `"  "` → 上下文行（未变），占一个新行号；
/// - `"- "` → 删除行，**不占**新行号。
pub fn added_lines(diff: &str) -> Vec<DiffLine> {
    let mut out: Vec<DiffLine> = Vec::new();
    let mut new_line = 1usize;
    for raw in diff.lines() {
        if let Some(text) = raw.strip_prefix("+ ") {
            out.push(DiffLine {
                line: new_line,
                text: text.to_string(),
            });
            new_line += 1;
        } else if raw.starts_with("  ") {
            new_line += 1;
        } else if raw.starts_with("- ") {
            // 删除行只影响旧侧
        } else if raw.is_empty() {
            // 空行（尾部换行被 lines() 吃掉时不会出现；防御性跳过，不推进行号）
        } else {
            // 未知形态（例如未来加了 `@@` 块头）：保守地当成占一行，宁可错位也不漏行。
            new_line += 1;
        }
    }
    out
}

/// 由文件路径推断语言标签（`review.diff` 的 `include` 过滤器口径）。
pub fn language_of(path: &str) -> &'static str {
    let ext = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "rs" => "rust",
        "ts" | "tsx" | "mts" | "cts" => "ts",
        "js" | "jsx" | "mjs" | "cjs" => "js",
        "vue" => "ts",
        "py" => "python",
        "go" => "go",
        "java" | "kt" => "java",
        "json" => "json",
        "md" | "markdown" => "markdown",
        _ => "other",
    }
}

/// 路径是否属于测试代码（`unwrap-in-lib` / `panic-in-lib` 只对**非**测试代码报）。
///
/// 判据取「排除法不可行时的最保守集合」：测试文件里 `unwrap()` 是常规写法，
/// 报出来只会训练用户忽略告警。
pub fn is_test_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    let file = lower.rsplit('/').next().unwrap_or(lower.as_str());
    lower.contains("/tests/")
        || lower.starts_with("tests/")
        || lower.contains("/test/")
        || file.starts_with("test_")
        || file.ends_with("_test.rs")
        || file.ends_with("_test.py")
        || file.ends_with(".test.ts")
        || file.ends_with(".test.tsx")
        || file.ends_with(".spec.ts")
        || file.ends_with(".spec.tsx")
        || file.contains(".test.")
        || file.contains(".spec.")
}

/// 该规则对该语言是否适用。
///
/// Rust 专属宏（`unwrap` / `panic!` / `todo!` / `dbg!` / `println!`）套到别的语言上
/// 只会产生假命中 —— 例如 Python 里的 `.unwrap()` 并不存在，而 JS 的 `console.log`
/// 也不叫 `println!`。宁可少报，不可错报：错报会直接毁掉「一键修复」的可信度。
fn rule_applies(rule: &str, lang: &str) -> bool {
    match rule {
        "unwrap-in-lib" | "panic-in-lib" | "todo-macro" | "dbg-println" => lang == "rust",
        "hardcoded-secret" => matches!(lang, "rust" | "ts" | "js" | "python" | "go" | "java"),
        "oversized-fn" => matches!(lang, "rust" | "ts" | "js" | "python" | "go" | "java"),
        _ => false,
    }
}

/// 全部规则名（含顺序即报告内的稳定次序口径之一）。
pub const RULES: &[&str] = &[
    "unwrap-in-lib",
    "panic-in-lib",
    "todo-macro",
    "hardcoded-secret",
    "dbg-println",
    "oversized-fn",
];

/// 硬编码密钥前缀（大小写敏感：`sk-` / `AKIA` 是平台固定写法）。
const SECRET_PREFIXES: &[&str] = &["sk-", "AKIA", "ghp_", "xoxb-"];
/// 硬编码密钥的赋值式片段（大小写不敏感匹配）。
const SECRET_ASSIGNMENTS: &[&str] = &[
    "password=",
    "password =",
    "passwd=",
    "secret=",
    "secret =",
    "api_key=",
    "api_key =",
    "apikey=",
    "access_key=",
    "token=",
    "token =",
];

/// 单行是否像硬编码密钥。
///
/// 刻意排除两类常见噪声：注释（`// password=` 只是文档）与已经走环境变量的写法
/// （`std::env::var("TOKEN")` / `process.env.TOKEN` 不含 `token=`）。
fn looks_like_secret(text: &str) -> bool {
    let trimmed = text.trim_start();
    let is_comment =
        trimmed.starts_with("//") || trimmed.starts_with('#') || trimmed.starts_with('*');
    if is_comment {
        return false;
    }
    // 形如 `let token = std::env::var(...)` 的取值式不是硬编码
    if trimmed.contains("env::var")
        || trimmed.contains("process.env")
        || trimmed.contains("os.environ")
    {
        return false;
    }
    if SECRET_PREFIXES.iter().any(|p| text.contains(p)) {
        return true;
    }
    let lower = text.to_ascii_lowercase();
    SECRET_ASSIGNMENTS
        .iter()
        .any(|a| lower.contains(&a.to_ascii_lowercase()))
        // 赋值式还需右侧真有一个字面量，否则 `let token = get_token();` 会被误伤
        && (text.contains('"') || text.contains('\''))
}

/// 对单个文件的新增侧行跑规则集（纯函数）。
///
/// 入参是**已经算好行号**的新增侧行，出参是按 `(line, rule)` 升序的命中列表。
/// 纯函数带来两个好处：规则可以逐条单测；`review.diff` 与 `review.applyFix`
/// 用同一函数算，`id` 才可能稳定（`applyFix` 靠 `id` 找回补丁）。
pub fn scan_lines(path: &str, lang: &str, lines: &[DiffLine]) -> Vec<Finding> {
    let is_test = is_test_path(path);
    let mut out: Vec<Finding> = Vec::new();

    for dl in lines {
        let text = dl.text.as_str();

        if rule_applies("unwrap-in-lib", lang) && !is_test && text.contains(".unwrap()") {
            out.push(Finding {
                rule: "unwrap-in-lib",
                line: dl.line,
                severity: "error",
                message: "库代码里 unwrap() 会在 None/Err 上 panic".to_string(),
                suggestion: "改用 ? 传播，或 unwrap_or_default() / expect(\"<不变量>\")"
                    .to_string(),
            });
        }

        if rule_applies("panic-in-lib", lang) && !is_test && text.contains("panic!(") {
            out.push(Finding {
                rule: "panic-in-lib",
                line: dl.line,
                severity: "error",
                message: "库代码里 panic! 会让调用方进程崩溃".to_string(),
                suggestion: "返回 Result / anyhow::bail!，把决定权交给调用方".to_string(),
            });
        }

        if rule_applies("todo-macro", lang) && (text.contains("todo!(") || text.contains("todo!()"))
        {
            out.push(Finding {
                rule: "todo-macro",
                line: dl.line,
                severity: "warn",
                message: "todo!() 在运行到这一行时 panic（发布版本里等于埋雷）".to_string(),
                suggestion: "机械改写为 unimplemented!()，或补上真实实现".to_string(),
            });
        }

        if rule_applies("hardcoded-secret", lang) && looks_like_secret(text) {
            out.push(Finding {
                rule: "hardcoded-secret",
                line: dl.line,
                severity: "error",
                message: "疑似硬编码密钥/口令（会随仓库一起泄露）".to_string(),
                suggestion: "改从环境变量或凭据库读取（env::var / process.env / secrets.*）"
                    .to_string(),
            });
        }

        if rule_applies("dbg-println", lang)
            && (text.contains("dbg!(") || text.contains("println!("))
        {
            out.push(Finding {
                rule: "dbg-println",
                line: dl.line,
                severity: "warn",
                message: "调试输出进了库代码（污染 stdout / 泄露内部状态）".to_string(),
                suggestion: "改用 tracing 宏，或删掉这行调试打印".to_string(),
            });
        }
    }

    // 超长函数：连续的**相邻新增行**算一段，超阈值报在该段第一行。
    if rule_applies("oversized-fn", lang) {
        let mut run_start: Option<&DiffLine> = None;
        let mut run_len = 0usize;
        let mut prev_line = 0usize;
        for dl in lines {
            let contiguous = run_len == 0 || dl.line == prev_line + 1;
            if contiguous {
                if run_len == 0 {
                    run_start = Some(dl);
                }
                run_len += 1;
            } else {
                if run_len > OVERSIZED_FN_LINES {
                    if let Some(start) = run_start {
                        out.push(oversized_finding(start.line, run_len));
                    }
                }
                run_start = Some(dl);
                run_len = 1;
            }
            prev_line = dl.line;
        }
        if run_len > OVERSIZED_FN_LINES {
            if let Some(start) = run_start {
                out.push(oversized_finding(start.line, run_len));
            }
        }
    }

    out.sort_by(|a, b| a.line.cmp(&b.line).then_with(|| a.rule.cmp(b.rule)));
    out
}

fn oversized_finding(line: usize, run_len: usize) -> Finding {
    Finding {
        rule: "oversized-fn",
        line,
        severity: "warn",
        message: format!(
            "单段连续新增 {run_len} 行，超过 {OVERSIZED_FN_LINES} 行阈值（函数过长、难复核）"
        ),
        suggestion: "拆成若干职责单一的函数，让复核者能一次读完".to_string(),
    }
}

/// 一条对外下发的问题（含稳定 `id` 与 `fix_patch`）。
#[derive(Debug, Clone)]
pub struct Issue {
    pub id: String,
    pub file: String,
    pub line: usize,
    pub severity: &'static str,
    pub rule: &'static str,
    pub message: String,
    pub suggestion: String,
    pub fix_patch: String,
}

impl Issue {
    /// 线格式（契约 §2 的 `issues[]` 元素）。
    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "file": self.file,
            "line": self.line,
            "severity": self.severity,
            "rule": self.rule,
            "message": self.message,
            "suggestion": self.suggestion,
            "fix_patch": self.fix_patch,
        })
    }
}

/// 审查统计（契约 §2 的 `stats`）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Stats {
    pub files_changed: usize,
    pub additions: usize,
    pub deletions: usize,
    pub issues: usize,
    pub skipped: usize,
}

/// 一次审查的完整产物（`review.diff` 与 `review.applyFix` 共用）。
#[derive(Debug, Clone, Default)]
pub struct Report {
    pub session: String,
    /// **未截断**的问题全集（`applyFix` 按 id 查补丁时用这一份）
    pub issues: Vec<Issue>,
    pub stats: Stats,
    pub notes: Vec<String>,
}

/// 会话工作区根：审查补丁落盘 / 先验校验的基准目录。
///
/// 解析顺序（先命中先返回）：
/// 1. `#[cfg(test)]` 的线程局部覆盖（单测必须能把根指到临时目录，绝不写真实仓库）；
/// 2. 环境变量 `MARGUERITE_REVIEW_ROOT`（宿主在启动网关前注入工作区根）；
/// 3. 该会话在 context 台账里登记的项目路径（最贴近用户意图的那个根）；
/// 4. 进程当前目录。
///
/// 刻意**不去猜** git 仓库根：`git rev-parse --show-toplevel` 在多根工作区里
/// 会返回与用户认知不同的目录，而补丁打错目录比拒绝服务更难排查。
pub fn workspace_root(session: &str) -> std::path::PathBuf {
    #[cfg(test)]
    if let Some(p) = test_root_override() {
        return p;
    }
    if let Ok(v) = std::env::var("MARGUERITE_REVIEW_ROOT") {
        let v = v.trim();
        if !v.is_empty() {
            return std::path::PathBuf::from(v);
        }
    }
    if !session.is_empty() {
        for cs in crate::context::session::context_sessions() {
            if cs.session != session {
                continue;
            }
            let first = cs
                .project_paths
                .first()
                .cloned()
                .or_else(|| cs.project_path.clone());
            if let Some(p) = first.filter(|p| !p.trim().is_empty()) {
                return std::path::PathBuf::from(p);
            }
        }
    }
    std::env::current_dir().unwrap_or_else(|_| std::path::PathBuf::from("."))
}

#[cfg(test)]
thread_local! {
    /// 单测专用：把 [`workspace_root`] 钉到临时目录。
    ///
    /// 用**线程局部**而不是环境变量：`cargo test` 同进程多线程并行，
    /// 环境变量是全局的，会把兄弟用例一起改掉（`Config::set_config_dir_override`
    /// 踩过同一个坑，见其注释）。
    static TEST_ROOT: std::cell::RefCell<Option<std::path::PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn test_root_override() -> Option<std::path::PathBuf> {
    TEST_ROOT.with(|c| c.borrow().clone())
}

#[cfg(test)]
/// 设置 / 清除单测的工作区根覆盖（`None` = 清除）。
pub fn set_workspace_root_override(path: Option<std::path::PathBuf>) {
    TEST_ROOT.with(|c| *c.borrow_mut() = path);
}

/// 解析 `include` 过滤列表（缺省 / 空数组 = 不过滤）。
fn parse_include(params: &Value) -> Vec<String> {
    params
        .get("include")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// 解析 `max_issues`（缺省 [`MAX_ISSUES_DEFAULT`]，硬上限 [`MAX_ISSUES_HARD`]）。
pub fn parse_max_issues(params: &Value) -> usize {
    params
        .get("max_issues")
        .and_then(Value::as_u64)
        .map(|n| n as usize)
        .filter(|n| *n > 0)
        .unwrap_or(MAX_ISSUES_DEFAULT)
        .min(MAX_ISSUES_HARD)
}

/// 会话键（`session` 优先，兼容旧的 `sessionKey` 写法）。
pub fn session_of(params: &Value) -> Option<String> {
    params
        .get("session")
        .or_else(|| params.get("sessionKey"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// 生成一次审查报告（不截断；截断交给调用方）。
///
/// 错误码只三选一：`INVALID_REQUEST`（缺 session / 数据源拒绝）、
/// `INTERNAL`（数据源返回了畸形载荷）。**没有**语义类失败码 ——
/// 「没有可修项」是 `ok:true` + 空数组，理由写进 `notes`（契约 §1）。
pub fn build_report(params: &Value) -> Result<Report, (String, String)> {
    let session = session_of(params).ok_or_else(|| {
        (
            "INVALID_REQUEST".to_string(),
            "review 需要 session（会话键）".to_string(),
        )
    })?;

    // 唯一数据源：同一次调用，绝不二次读取。
    let changes_value = session_changes::file_changes(&json!({ "session": session }));
    if changes_value["ok"] != true {
        let code = changes_value["code"]
            .as_str()
            .unwrap_or("INVALID_REQUEST")
            .to_string();
        let msg = changes_value["error"]
            .as_str()
            .unwrap_or("sessions.fileChanges 拒绝了本次审查请求")
            .to_string();
        return Err((code, msg));
    }
    let changes = changes_value["changes"]
        .as_array()
        .ok_or_else(|| {
            (
                "INTERNAL".to_string(),
                "sessions.fileChanges 未返回 changes 数组（数据源形状异常）".to_string(),
            )
        })?
        .clone();

    let include = parse_include(params);
    let root = workspace_root(&session);
    let mut notes: Vec<String> = Vec::new();
    let mut stats = Stats {
        files_changed: changes.len(),
        ..Stats::default()
    };

    // (file, line, rule) 排序后再编号 → 同一输入必得同一份 id。
    let mut raw: Vec<(String, Finding)> = Vec::new();

    for ch in &changes {
        let path = ch["path"].as_str().unwrap_or("").trim().to_string();
        stats.additions += ch["added"].as_u64().unwrap_or(0) as usize;
        stats.deletions += ch["removed"].as_u64().unwrap_or(0) as usize;

        if path.is_empty() {
            stats.skipped += 1;
            notes.push("有一条改动没有路径（台账形状异常），已跳过".to_string());
            continue;
        }
        let lang = language_of(&path);
        if lang == "other" {
            stats.skipped += 1;
            notes.push(format!("{path}: 语言未识别，规则集不适用，已跳过"));
            continue;
        }
        if !include.is_empty() && !include.iter().any(|i| i == lang) {
            stats.skipped += 1;
            notes.push(format!(
                "{path}: 语言 {lang} 不在 include 过滤列表内，已跳过"
            ));
            continue;
        }
        if ch["mode"].as_str() == Some("block") {
            notes.push(format!(
                "{path}: 文件过大退化为块级 diff，行号按新文件整体计，上下文缺失"
            ));
        }

        let diff = ch["diff"].as_str().unwrap_or("");
        let lines = added_lines(diff);
        for f in scan_lines(&path, lang, &lines) {
            raw.push((path.clone(), f));
        }
    }

    raw.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.line.cmp(&b.1.line))
            .then_with(|| a.1.rule.cmp(b.1.rule))
    });

    let mut issues: Vec<Issue> = Vec::with_capacity(raw.len());
    for (idx, (file, f)) in raw.into_iter().enumerate() {
        let id = format!("rev-{:04}", idx + 1);
        // `build_fix_patch` 返回 None 有两种语义（规则本就无机械改法 / 生成后先验失败），
        // 两者对外都是「这条没有补丁」，线格式统一为 `""`；差异已经写进 `notes`。
        let fix_patch =
            apply::build_fix_patch(&root, &file, f.line, f.rule, &mut notes).unwrap_or_default();
        issues.push(Issue {
            id,
            file,
            line: f.line,
            severity: f.severity,
            rule: f.rule,
            message: f.message,
            suggestion: f.suggestion,
            fix_patch,
        });
    }

    stats.issues = issues.len();
    if issues.is_empty() {
        notes.push(if stats.files_changed == 0 {
            "本会话还没有文件改动记录，没有可审查的内容".to_string()
        } else {
            "规则集未命中任何问题（这不代表代码完美，只代表确定性规则没扫到）".to_string()
        });
    }

    Ok(Report {
        session,
        issues,
        stats,
        notes,
    })
}

/// `review.diff`：审查某会话的改动。
///
/// 出参同时给出**顶层字段**与 `data` 别名（同一 `Value` 的克隆，不是二次计算）：
/// 契约 §2 把出参称作 `data`，而本仓库既有的 `sessions.fileChanges` / `pet.status`
/// 都是扁平下发。两种读法都给，是为了让消费方不必猜，而不是留两套真相 ——
/// `data` 就是顶层字段的镜像，任何一处改动都会同时反映到两处。
pub fn review_diff(params: &Value) -> Value {
    let report = match build_report(params) {
        Ok(r) => r,
        Err((code, msg)) => {
            return json!({ "ok": false, "code": code, "error": msg, "issues": [] });
        }
    };

    let max_issues = parse_max_issues(params);
    let mut notes = report.notes.clone();
    let total = report.issues.len();
    let issues: Vec<Value> = report
        .issues
        .iter()
        .take(max_issues)
        .map(Issue::to_json)
        .collect();
    if total > issues.len() {
        notes.push(format!(
            "问题共 {total} 条，按 max_issues={max_issues} 截断为 {} 条（调大 max_issues 可看全量）",
            issues.len()
        ));
    }

    let mut stats = report.stats.clone();
    stats.issues = issues.len();

    let data = json!({
        "session": report.session,
        "stats": {
            "files_changed": stats.files_changed,
            "additions": stats.additions,
            "deletions": stats.deletions,
            "issues": stats.issues,
            "skipped": stats.skipped,
        },
        "issues": issues,
        "notes": notes,
    });

    publish_review_done(&report.session, &data);

    let mut out = json!({ "ok": true });
    if let (Some(obj), Some(inner)) = (out.as_object_mut(), data.as_object()) {
        for (k, v) in inner {
            obj.insert(k.clone(), v.clone());
        }
        obj.insert("data".to_string(), data.clone());
    }
    out
}

/// 广播审查完成（契约 §4，线格式 `session.event.review_done`）。
///
/// 2026-11-01 修正：初版把事件名塞进 `Status` 载荷的 `event` 字段，然而
/// `SessionEvent` 只序列化信封、`EventType` 只序列化自己的 `evt` 段 —— 那个名字
/// 对客户端**不可见**，实际收到的永远是 `session.event.status`。现在用真正的
/// `EventType::ReviewDone` 变体，帧名与声明一致。
pub fn publish_review_done(session: &str, data: &Value) {
    let Some(bus) = crate::events::global_bus() else {
        return; // 未启动网关（CLI / 单测）：no-op，不 panic
    };
    let env = crate::events::Envelope::new(
        crate::events::EventType::ReviewDone,
        json!({
            "session": session,
            "issues": data["stats"]["issues"],
            "stats": data["stats"],
        }),
        session,
    );
    bus.publish(env);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistence::config::Config;
    use std::sync::{Mutex, MutexGuard, OnceLock};

    /// 审查用例串行闸：`tools::file_change` 台账与 `workspace_root` 覆盖都是
    /// 进程级 / 线程级可变状态，并行跑会互相污染（同 `local_hub_contract_tests` 的教训）。
    fn gate() -> MutexGuard<'static, ()> {
        static G: OnceLock<Mutex<()>> = OnceLock::new();
        G.get_or_init(|| Mutex::new(()))
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    fn temp_root(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mgt-review-{tag}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("创建临时工作区失败");
        dir
    }

    /// 准备一个隔离环境：临时配置目录（台账落盘不写用户库）+ 临时工作区根。
    fn env(tag: &str) -> (std::path::PathBuf, std::path::PathBuf) {
        let cfg = temp_root(&format!("cfg-{tag}"));
        let ws = temp_root(&format!("ws-{tag}"));
        Config::set_config_dir_override(cfg.clone());
        set_workspace_root_override(Some(ws.clone()));
        (cfg, ws)
    }

    fn write_ws_file(ws: &std::path::Path, rel: &str, body: &str) {
        let full = ws.join(rel);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).expect("建父目录失败");
        }
        std::fs::write(&full, body).expect("写文件失败");
    }

    // ── 规则：命中 / 不命中 ──────────────────────────────────────────────

    #[test]
    fn added_lines_numbers_only_the_new_side() {
        // 1 上下文 / 1 删除 / 2 新增 / 1 上下文。
        // 前缀口径与 `session_changes::unified_diff` 一致：标记符 + **一个空格** + 原始行
        // （所以 4 空格缩进的新增行在这里是 `"+ "` 后面再跟 4 个空格）。
        let diff = "  fn main() {\n-     old();\n+     a();\n+     b();\n  }\n";
        let lines = added_lines(diff);
        assert_eq!(lines.len(), 2, "只有两行新增: {lines:?}");
        // `fn main()` 占 1；删除行不占；两个新增是 2、3
        assert_eq!(lines[0].line, 2);
        assert_eq!(lines[1].line, 3);
        assert_eq!(lines[0].text, "    a();");
    }

    #[test]
    fn added_lines_context_shifts_line_numbers() {
        let diff = "  // 1\n  // 2\n  // 3\n+    let x = v.unwrap();\n";
        let lines = added_lines(diff);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].line, 4, "三行上下文之后的新增行是第 4 行");
    }

    #[test]
    fn unwrap_is_an_error_but_not_in_test_files() {
        let lines = vec![DiffLine {
            line: 7,
            text: "    let v = m.get(k).unwrap();".to_string(),
        }];
        let lib = scan_lines("core/src/x.rs", "rust", &lines);
        assert_eq!(lib.len(), 1, "库代码应命中: {lib:?}");
        assert_eq!(lib[0].rule, "unwrap-in-lib");
        assert_eq!(lib[0].severity, "error");
        assert_eq!(lib[0].line, 7);

        let test = scan_lines("core/src/x_test.rs", "rust", &lines);
        assert!(test.is_empty(), "测试文件里 unwrap 不该报: {test:?}");
        let tests_dir = scan_lines("core/tests/it.rs", "rust", &lines);
        assert!(tests_dir.is_empty(), "tests/ 目录下不该报: {tests_dir:?}");
    }

    #[test]
    fn panic_todo_secret_dbg_each_hit_their_own_rule() {
        let lines = vec![
            DiffLine {
                line: 1,
                text: "    panic!(\"boom\");".to_string(),
            },
            DiffLine {
                line: 2,
                text: "    todo!(\"later\")".to_string(),
            },
            DiffLine {
                line: 3,
                text: "    let key = \"sk-live-abcdef0123456789\";".to_string(),
            },
            DiffLine {
                line: 4,
                text: "    dbg!(payload);".to_string(),
            },
        ];
        let hits = scan_lines("core/src/y.rs", "rust", &lines);
        let rules: Vec<&str> = hits.iter().map(|h| h.rule).collect();
        assert_eq!(
            rules,
            vec![
                "panic-in-lib",
                "todo-macro",
                "hardcoded-secret",
                "dbg-println"
            ],
            "{hits:?}"
        );
        assert_eq!(hits[0].severity, "error", "panic 是确定性的，可 error");
        assert_eq!(
            hits[1].severity, "warn",
            "todo 可机械改写，但语义上仍是未完成"
        );
    }

    #[test]
    fn clean_lines_produce_no_issue() {
        let lines = vec![
            DiffLine {
                line: 1,
                text: "    let v = m.get(k).ok_or(Missing)?;".to_string(),
            },
            DiffLine {
                line: 2,
                text: "    tracing::warn!(?payload, \"x\");".to_string(),
            },
        ];
        assert!(scan_lines("core/src/z.rs", "rust", &lines).is_empty());
    }

    #[test]
    fn secret_rule_ignores_comments_and_env_reads() {
        assert!(!looks_like_secret("// password=admin"));
        assert!(!looks_like_secret("    let t = std::env::var(\"TOKEN\")?;"));
        assert!(!looks_like_secret("    let token = get_token();"));
        assert!(looks_like_secret("    let s = \"AKIAIOSFODNN7EXAMPLE\";"));
        assert!(looks_like_secret("    password=\"hunter2\","));
    }

    #[test]
    fn rust_only_rules_do_not_fire_on_typescript() {
        let lines = vec![DiffLine {
            line: 1,
            text: "    const x = maybe.unwrap()".to_string(),
        }];
        let hits = scan_lines("webui/src/a.ts", "ts", &lines);
        assert!(
            hits.iter().all(|h| h.rule != "unwrap-in-lib"),
            "TS 里没有 unwrap() 语义，不该误报: {hits:?}"
        );
    }

    #[test]
    fn oversized_run_is_reported_at_its_first_line() {
        let lines: Vec<DiffLine> = (1..=(OVERSIZED_FN_LINES + 5))
            .map(|i| DiffLine {
                line: i + 10,
                text: format!("    let v{i} = {i};"),
            })
            .collect();
        let hits = scan_lines("core/src/big.rs", "rust", &lines);
        let big: Vec<&Finding> = hits.iter().filter(|h| h.rule == "oversized-fn").collect();
        assert_eq!(big.len(), 1, "一段连续新增只报一次: {hits:?}");
        assert_eq!(big[0].line, 11, "报在整段的第一行");
    }

    #[test]
    fn short_burst_is_not_oversized() {
        let lines: Vec<DiffLine> = (1..=5)
            .map(|i| DiffLine {
                line: i,
                text: format!("    let v{i} = {i};"),
            })
            .collect();
        let hits = scan_lines("core/src/small.rs", "rust", &lines);
        assert!(hits.iter().all(|h| h.rule != "oversized-fn"), "{hits:?}");
    }

    #[test]
    fn language_and_test_path_classification() {
        assert_eq!(language_of("a/b.rs"), "rust");
        assert_eq!(language_of("a/b.TS"), "ts");
        assert_eq!(language_of("a/b.vue"), "ts");
        assert_eq!(language_of("a/README"), "other");
        assert!(is_test_path("core/src/x_test.rs"));
        assert!(is_test_path("webui/src/a.test.ts"));
        assert!(!is_test_path("core/src/testing.rs"));
    }

    // ── 端到端（经 dispatch_sync 口径的数据源）────────────────────────────

    fn seed(session: &str, path: &str, before: &str, after: &str) {
        crate::tools::file_change::record_file_change_for(
            session,
            path,
            "modify",
            before,
            after,
            "write_file",
        );
    }

    #[test]
    fn review_diff_stats_files_changed_match_the_same_data_source() {
        let _g = gate();
        let (_cfg, ws) = env("stats");
        write_ws_file(&ws, "core/src/a.rs", "fn a() {}\n");
        let session = format!("rev-stats-{}", std::process::id());
        seed(
            &session,
            "core/src/a.rs",
            "fn a() {}\n",
            "fn a() { let v = x.unwrap(); }\n",
        );
        seed(
            &session,
            "core/src/b.rs",
            "fn b() {}\n",
            "fn b() { let w = y.unwrap(); }\n",
        );

        let v = review_diff(&json!({ "session": session }));
        assert_eq!(v["ok"], true, "{v}");

        // 铁律：与 `sessions.fileChanges` 同源同数
        let changes = session_changes::file_changes(&json!({ "session": session }));
        let expected = changes["changes"].as_array().unwrap().len();
        assert_eq!(
            v["stats"]["files_changed"].as_u64().unwrap() as usize,
            expected,
            "stats.files_changed 必须等于 sessions.fileChanges 的条数: {v}"
        );
        assert_eq!(
            v["data"]["stats"]["files_changed"],
            v["stats"]["files_changed"]
        );
        // 顶层与 data 是同一份内容（别名，不是二次计算）
        assert_eq!(v["issues"], v["data"]["issues"]);
    }

    #[test]
    fn review_diff_issues_are_contract_shaped() {
        let _g = gate();
        let (_cfg, ws) = env("shape");
        write_ws_file(&ws, "core/src/c.rs", "fn c() {}\n");
        let session = format!("rev-shape-{}", std::process::id());
        seed(
            &session,
            "core/src/c.rs",
            "fn c() {}\n",
            "fn c() {\n    let v = x.unwrap();\n}\n",
        );

        let v = review_diff(&json!({ "session": session }));
        let issues = v["issues"].as_array().unwrap();
        assert!(!issues.is_empty(), "应至少命中一条: {v}");
        for i in issues {
            assert!(!i["file"].as_str().unwrap().is_empty(), "{i}");
            assert!(i["line"].as_u64().unwrap() > 0, "行号必须 > 0: {i}");
            assert!(
                matches!(i["severity"].as_str(), Some("error" | "warn" | "info")),
                "severity 只许三值: {i}"
            );
            assert!(!i["rule"].as_str().unwrap().is_empty());
            assert!(!i["message"].as_str().unwrap().is_empty());
            assert!(!i["suggestion"].as_str().unwrap().is_empty());
            assert!(i["fix_patch"].is_string(), "fix_patch 必须是字符串: {i}");
            assert!(i["id"].as_str().unwrap().starts_with("rev-"));
        }
    }

    #[test]
    fn review_diff_ids_are_stable_across_repeated_calls() {
        let _g = gate();
        let (_cfg, ws) = env("idem");
        write_ws_file(&ws, "core/src/d.rs", "fn d() {}\n");
        let session = format!("rev-idem-{}", std::process::id());
        seed(
            &session,
            "core/src/d.rs",
            "fn d() {}\n",
            "fn d() {\n    a.unwrap();\n    b.unwrap();\n}\n",
        );

        let one = review_diff(&json!({ "session": session }));
        let two = review_diff(&json!({ "session": session }));
        let ids = |v: &Value| -> Vec<String> {
            v["issues"]
                .as_array()
                .unwrap()
                .iter()
                .map(|i| i["id"].as_str().unwrap().to_string())
                .collect()
        };
        assert_eq!(ids(&one), ids(&two), "同一输入重复调用必须给同一批 id");
        assert_eq!(
            ids(&one),
            vec!["rev-0001".to_string(), "rev-0002".to_string()]
        );
    }

    #[test]
    fn review_diff_rejects_missing_session() {
        let _g = gate();
        let (_cfg, _ws) = env("nosession");
        let v = review_diff(&json!({}));
        assert_eq!(v["ok"], false);
        assert_eq!(v["code"], "INVALID_REQUEST");
        assert_eq!(v["issues"].as_array().unwrap().len(), 0);
    }

    #[test]
    fn review_diff_empty_session_is_ok_with_note_not_error() {
        let _g = gate();
        let (_cfg, _ws) = env("empty");
        let v = review_diff(&json!({ "session": "rev-nothing-here" }));
        assert_eq!(v["ok"], true, "没有改动是语义结果，不是错误: {v}");
        assert_eq!(v["stats"]["files_changed"], 0);
        assert_eq!(v["issues"].as_array().unwrap().len(), 0);
        assert!(!v["notes"].as_array().unwrap().is_empty(), "必须给出理由");
    }

    #[test]
    fn include_filter_skips_other_languages_with_a_note() {
        let _g = gate();
        let (_cfg, ws) = env("include");
        write_ws_file(&ws, "core/src/e.rs", "fn e() {}\n");
        write_ws_file(&ws, "webui/src/e.ts", "export const e = 1\n");
        let session = format!("rev-include-{}", std::process::id());
        seed(
            &session,
            "core/src/e.rs",
            "fn e() {}\n",
            "fn e() { a.unwrap(); }\n",
        );
        seed(
            &session,
            "webui/src/e.ts",
            "export const e = 1\n",
            "export const e = 2\n",
        );

        let v = review_diff(&json!({ "session": session.clone(), "include": ["rust"] }));
        assert_eq!(
            v["stats"]["files_changed"], 2,
            "数据源条数不受过滤器影响: {v}"
        );
        assert_eq!(v["stats"]["skipped"], 1, "TS 文件应被跳过并计数: {v}");
        assert_eq!(v["stats"]["issues"], 1, "只应报 rust 那条: {v}");
        let notes = v["notes"].as_array().unwrap();
        assert!(
            notes
                .iter()
                .any(|n| n.as_str().unwrap().contains("include")),
            "跳过必须留痕: {v}"
        );
    }

    #[test]
    fn max_issues_truncates_and_says_so() {
        let _g = gate();
        let (_cfg, ws) = env("max");
        write_ws_file(&ws, "core/src/f.rs", "fn f() {}\n");
        let session = format!("rev-max-{}", std::process::id());
        seed(
            &session,
            "core/src/f.rs",
            "fn f() {}\n",
            "fn f() {\n    a.unwrap();\n    b.unwrap();\n    c.unwrap();\n}\n",
        );
        let v = review_diff(&json!({ "session": session, "max_issues": 2 }));
        assert_eq!(v["issues"].as_array().unwrap().len(), 2, "{v}");
        assert_eq!(v["stats"]["issues"], 2, "stats 反映已下发条数");
        assert!(
            v["notes"]
                .as_array()
                .unwrap()
                .iter()
                .any(|n| n.as_str().unwrap().contains("截断")),
            "截断必须留痕: {v}"
        );
    }

    #[test]
    fn workspace_root_prefers_explicit_override() {
        let _g = gate();
        let (_cfg, ws) = env("root");
        assert_eq!(workspace_root("any"), ws);
        set_workspace_root_override(None);
    }

    // ── fix_patch：先验通过 / 降级 ───────────────────────────────────────

    #[test]
    fn fix_patch_is_generated_for_mechanical_rule_and_passes_git_apply_check() {
        let _g = gate();
        let (_cfg, ws) = env("patch");
        let body = "fn c() {\n    let v = x.unwrap();\n    dbg!(v);\n}\n";
        write_ws_file(&ws, "core/src/g.rs", body);
        let session = format!("rev-patch-{}", std::process::id());
        seed(&session, "core/src/g.rs", "fn c() {}\n", body);

        let v = review_diff(&json!({ "session": session }));
        let issues = v["issues"].as_array().unwrap();
        let dbg = issues
            .iter()
            .find(|i| i["rule"] == "dbg-println")
            .unwrap_or_else(|| panic!("应命中 dbg-println: {v}"));
        let patch = dbg["fix_patch"].as_str().unwrap();
        assert!(!patch.is_empty(), "可机械改写的规则必须给出补丁: {dbg}");
        assert!(patch.contains("--- a/core/src/g.rs"), "{patch}");
        assert!(patch.contains("+++ b/core/src/g.rs"), "{patch}");
        assert!(apply::verify_patch(&ws, patch), "补丁必须先验通过: {patch}");

        // 不可机械改写的规则不给补丁，但仍要留一句说明
        let unwrap = issues
            .iter()
            .find(|i| i["rule"] == "unwrap-in-lib")
            .unwrap();
        assert_eq!(unwrap["fix_patch"], "", "unwrap 没有机械改法");
    }

    #[test]
    fn fix_patch_degrades_to_empty_when_file_no_longer_matches() {
        let _g = gate();
        let (_cfg, ws) = env("stale");
        let body = "fn c() {\n    dbg!(1);\n}\n";
        write_ws_file(&ws, "core/src/h.rs", body);
        let session = format!("rev-stale-{}", std::process::id());
        seed(&session, "core/src/h.rs", "fn c() {}\n", body);
        // 台账记下后，用户又改了文件 → 补丁已不可能应用
        write_ws_file(&ws, "core/src/h.rs", "fn c() {\n    // 完全不同\n}\n");

        let v = review_diff(&json!({ "session": session }));
        let dbg = v["issues"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["rule"] == "dbg-println")
            .unwrap()
            .clone();
        assert_eq!(dbg["fix_patch"], "", "先验失败的补丁必须降级为空: {dbg}");
        assert!(
            v["notes"]
                .as_array()
                .unwrap()
                .iter()
                .any(|n| n.as_str().unwrap().contains("core/src/h.rs")),
            "降级必须留痕: {v}"
        );
    }

    #[test]
    fn missing_workspace_file_degrades_instead_of_fabricating_a_patch() {
        let _g = gate();
        let (_cfg, ws) = env("absent");
        // 刻意不落盘：台账有记录、磁盘没有这个文件
        let session = format!("rev-absent-{}", std::process::id());
        seed(
            &session,
            "core/src/ghost.rs",
            "",
            "fn g() {\n    todo!()\n}\n",
        );
        let v = review_diff(&json!({ "session": session }));
        let todo = v["issues"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["rule"] == "todo-macro")
            .unwrap()
            .clone();
        assert_eq!(todo["fix_patch"], "", "读不到文件就不能编补丁: {todo}");
        assert!(!ws.join("core/src/ghost.rs").exists());
    }
}
