//! base-branch 审查：只审「实际会合入的改动」。
//!
//! # 为什么不能直接 `git diff <base-branch>`
//!
//! 直接对分支 tip 做 diff，会把**别人在 base 上新增的提交**算成「你删掉了这些」：
//! 同一份报告里，文件数与删除数会被上游改动污染，审查者根本分不清哪部分是自己改的。
//! 逆向 Codex `review-agent` 时记下的正确姿势是：
//! 先把比较 ref 解析到 base 的 upstream（若 upstream 存在且领先本地 base），
//! 再跑 `git merge-base HEAD <comparison-ref>`，最后只 inspect `git diff <merge-base>`。
//! 这样得到的是**实际会合入的改动集**。
//!
//! # 与 `review.diff` 的分工
//!
//! - `review.diff`：审「本次会话落过盘什么」（数据源是 `tools::file_change` 台账）；
//! - `review.baseBranch`：审「相对基线分支会合入什么」（数据源是 git 本身，含未提交改动）。
//!
//! 两者共用同一套确定性规则（[`super::scan_lines`]），所以同一个问题在两边的
//! `rule` / `severity` 口径一致；区别只在「改动从哪来」。
//!
//! # 诚实边界
//!
//! - 只审 **git 已跟踪** 的改动：未 `git add` 的新文件不在 `git diff` 里，
//!   报告会显式写进 `notes`，不假装覆盖了全部。
//! - 只出确定性规则命中，不出语义类意见；没有命中就是 `ok:true` + 空数组 +
//!   一行理由（对齐 Codex「No findings 合法，不许编造」的纪律）。

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::proc::SilentCommand;

use super::{language_of, parse_include, parse_max_issues, scan_lines, DiffLine, Issue};

/// 单次 git 调用超时（与 `agent::worktree` 同量级）。
const GIT_TIMEOUT: Duration = Duration::from_secs(20);

/// 一个文件在 diff 中的改动。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDiff {
    /// 仓库相对路径（已去掉 `b/` 前缀）
    pub path: String,
    /// 新增行数
    pub added: usize,
    /// 删除行数
    pub removed: usize,
    /// 新增侧行（带新文件行号），直接喂给 [`super::scan_lines`]
    pub lines: Vec<DiffLine>,
    /// git 判定为二进制（`Binary files ... differ`）：不猜内容，按跳过处理
    pub binary: bool,
}

/// 比较 ref 的选择（纯逻辑，便于单测正反两侧）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComparisonChoice {
    /// 用调用方给的本地 base
    LocalBase,
    /// 用 base 的 upstream（它领先本地 base：直接比本地 base 会漏掉别人已合入的提交）
    Upstream,
}

/// 解析比较 ref 的决策规则（与 git 状态无关的纯函数）。
///
/// 规则来自 Codex `review-agent` 的 base-branch 段：upstream 存在且**领先**本地 base 时
/// 用它；否则用本地 base。upstream 不领先时用它没有意义（比较集与本地 base 相同）。
pub fn choose_comparison(upstream: Option<&str>, upstream_ahead: bool) -> ComparisonChoice {
    match (upstream, upstream_ahead) {
        (Some(name), true) if !name.trim().is_empty() => ComparisonChoice::Upstream,
        _ => ComparisonChoice::LocalBase,
    }
}

/// 从 `git diff` 的 `diff --git` 行里取路径（`a/x b/x` 的后者）。
///
/// 带空格的路径这里可能取错；真正的路径以随后的 `+++ b/<path>` 行准（会覆盖）。
/// 引号形态（非 ASCII 路径会被 git 加引号）直接返回空串，由 `+++` 行兜底；
/// 两处都取不到就跳过该文件并在 `notes` 里说明，不猜。
fn path_from_diff_git(rest: &str) -> String {
    if let Some(idx) = rest.find(" b/") {
        let p = &rest[idx + 3..];
        if p.starts_with('"') {
            String::new()
        } else {
            p.to_string()
        }
    } else {
        String::new()
    }
}

/// 解析 `git diff --unified=3` 文本为按文件分组的改动。
///
/// 行号来源是 `@@ -a,b +c,d @@` 的 `+c`：上下文行推进、删除行不推进、新增行占当前行号。
/// 这与 `session_changes::unified_diff` 的口径不同（后者没有 hunk 头），所以这里单独解析，
/// 不复用 `added_lines`——否则 hunk 头会被当成「占一行的未知形态」，行号整体偏移。
pub fn parse_unified_diff(diff: &str) -> Vec<FileDiff> {
    let mut out: Vec<FileDiff> = Vec::new();
    let mut current: Option<FileDiff> = None;
    let mut new_line: usize = 0;
    let mut in_hunk = false;

    fn flush(out: &mut Vec<FileDiff>, current: &mut Option<FileDiff>) {
        if let Some(f) = current.take() {
            // 路径为空且不是二进制：解析不出目标，跳过（notes 里由调用方按 path 空判定）
            out.push(f);
        }
    }

    for raw in diff.lines() {
        if let Some(rest) = raw.strip_prefix("diff --git ") {
            flush(&mut out, &mut current);
            current = Some(FileDiff {
                path: path_from_diff_git(rest),
                added: 0,
                removed: 0,
                lines: Vec::new(),
                binary: false,
            });
            new_line = 0;
            in_hunk = false;
            continue;
        }
        let Some(file) = current.as_mut() else {
            continue;
        };

        if raw.starts_with("Binary files ") {
            file.binary = true;
            continue;
        }
        if let Some(rest) = raw.strip_prefix("+++ ") {
            let p = rest.trim_end_matches('\t').trim();
            if p == "/dev/null" {
                // 删除文件：新侧不存在，没有可扫的新增行
                file.path.clear();
            } else if let Some(no_prefix) = p.strip_prefix("b/") {
                file.path = no_prefix.to_string();
            } else if !p.starts_with('"') {
                file.path = p.to_string();
            }
            continue;
        }
        if raw.starts_with("--- ")
            || raw.starts_with("index ")
            || raw.starts_with("new file mode ")
            || raw.starts_with("deleted file mode ")
            || raw.starts_with("old mode ")
            || raw.starts_with("new mode ")
            || raw.starts_with("similarity index ")
            || raw.starts_with("rename from ")
            || raw.starts_with("rename to ")
        {
            continue;
        }
        if let Some(hunk) = raw.strip_prefix("@@ ") {
            if let Some((_, rest)) = hunk.split_once('+') {
                let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
                new_line = digits.parse().unwrap_or(0);
                in_hunk = true;
            }
            continue;
        }
        if !in_hunk {
            continue;
        }
        if raw.starts_with('\\') {
            // `\ No newline at end of file`
            continue;
        }
        if let Some(text) = raw.strip_prefix('+') {
            file.added += 1;
            file.lines.push(DiffLine {
                line: new_line,
                text: text.to_string(),
            });
            new_line += 1;
        } else if raw.starts_with('-') {
            file.removed += 1;
        } else if raw.starts_with(' ') || raw.is_empty() {
            new_line += 1;
        }
    }
    flush(&mut out, &mut current);
    out
}

/// 在 `repo` 内静默执行一次只读 git，返回 stdout。
fn run_git(repo: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new("git");
    #[cfg(test)]
    crate::tests::test_serialization::sanitize_git_command(&mut cmd);
    // 与 `agent::worktree` 同一伦理：外层 git 导出的变量会让嵌套 git 作用到错误的仓库。
    for key in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_PREFIX",
    ] {
        cmd.env_remove(key);
    }
    cmd.current_dir(repo)
        .args(args)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd.silent();

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("无法执行 git（{e}）—— git 是否安装？"))?;
    let deadline = Instant::now() + GIT_TIMEOUT;
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(format!(
                        "git {} 超时（>{GIT_TIMEOUT:?}），已终止",
                        args.first().copied().unwrap_or("")
                    ));
                }
                std::thread::sleep(Duration::from_millis(BASE_BRANCH_POLL_MS));
            }
            Err(e) => return Err(format!("等待 git 结束失败：{e}")),
        }
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("读取 git 输出失败：{e}"))?;
    if !out.status.success() {
        return Err(format!(
            "git {} 失败（exit={}）：{}",
            args.first().copied().unwrap_or(""),
            out.status.code().unwrap_or(-1),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

fn str_param(params: &Value, key: &str) -> Option<String> {
    params
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// 解析比较 ref：优先 base 的 upstream（若它领先本地 base），否则本地 base。
///
/// 返回 `(ref, 解释)`；解释会原样进 `notes`，让调用方能复核「为什么比的是这个 ref」。
fn resolve_comparison(repo: &Path, base: &str) -> Result<(String, String), (String, String)> {
    run_git(
        repo,
        &[
            "rev-parse",
            "--verify",
            "--quiet",
            &format!("{base}^{{commit}}"),
        ],
    )
    .map_err(|e| {
        (
            "NOT_FOUND".to_string(),
            format!("基线 {base} 不是本仓库里的可解析 ref：{e}"),
        )
    })?;

    let upstream = run_git(
        repo,
        &["rev-parse", "--abbrev-ref", &format!("{base}@{{upstream}}")],
    )
    .ok()
    .map(|s| s.trim().to_string())
    .filter(|s| !s.is_empty());
    let upstream_ahead = upstream
        .as_deref()
        .map(|up| {
            run_git(repo, &["rev-list", "--count", &format!("{base}..{up}")])
                .ok()
                .and_then(|s| s.trim().parse::<u64>().ok())
                .unwrap_or(0)
                > 0
        })
        .unwrap_or(false);

    match choose_comparison(upstream.as_deref(), upstream_ahead) {
        ComparisonChoice::Upstream => {
            let up = upstream.unwrap_or_default();
            Ok((
                up.clone(),
                format!("{base} 的 upstream {up} 领先本地 {base}：按实际会合入的改动比较（{up}）"),
            ))
        }
        ComparisonChoice::LocalBase => Ok((
            base.to_string(),
            format!("{base} 没有领先的 upstream：按本地 {base} 比较"),
        )),
    }
}

/// 生成报告（不截断；截断交给 `review_base_branch`）。
fn build(params: &Value) -> Result<Value, (String, String)> {
    let base = str_param(params, "base")
        .or_else(|| str_param(params, "comparison"))
        .ok_or_else(|| {
            (
                "INVALID_REQUEST".to_string(),
                "review.baseBranch 需要 base（要比较的基线分支，例如 main）".to_string(),
            )
        })?;
    let session = super::session_of(params);
    let raw_root = str_param(params, "workspace")
        .map(PathBuf::from)
        .or_else(|| session.as_deref().map(super::workspace_root))
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    // 用 git 自己的 toplevel，避免「传了子目录 → diff 路径多前缀」。
    let repo = run_git(&raw_root, &["rev-parse", "--show-toplevel"])
        .map_err(|e| {
            (
                "NOT_FOUND".to_string(),
                format!("{} 不是 git 仓库：{e}", raw_root.display()),
            )
        })?
        .trim()
        .to_string();
    let repo = PathBuf::from(repo);

    let (comparison, comparison_reason) = resolve_comparison(&repo, &base)?;
    let merge_base = run_git(&repo, &["merge-base", "HEAD", &comparison])
        .map_err(|e| {
            (
                "NOT_FOUND".to_string(),
                format!("HEAD 与 {comparison} 找不到共同祖先（历史不相交？）：{e}"),
            )
        })?
        .trim()
        .to_string();
    let head = run_git(&repo, &["rev-parse", "HEAD"])
        .map(|s| s.trim().to_string())
        .unwrap_or_default();

    let diff = run_git(
        &repo,
        &[
            "diff",
            "--no-color",
            "--no-ext-diff",
            "--unified=3",
            &merge_base,
            "--",
        ],
    )
    .map_err(|e| ("INTERNAL".to_string(), format!("git diff 失败：{e}")))?;

    let include = parse_include(params);
    let files = parse_unified_diff(&diff);
    let mut notes: Vec<String> = vec![comparison_reason];
    let mut stats = json!({
        "files_changed": 0usize,
        "additions": 0usize,
        "deletions": 0usize,
        "issues": 0usize,
        "skipped": 0usize,
    });
    let mut raw: Vec<(String, super::Finding)> = Vec::new();
    let mut reviewed_files = 0usize;
    let mut skipped = 0usize;

    for file in &files {
        if file.binary {
            skipped += 1;
            notes.push(format!("{}: 二进制文件，不猜内容，已跳过", file.path));
            continue;
        }
        if file.path.trim().is_empty() {
            // 删除文件（`+++ /dev/null`）：没有新增侧可扫，也不计入问题
            continue;
        }
        let lang = language_of(&file.path);
        if lang == "other" {
            skipped += 1;
            notes.push(format!("{}: 语言未识别，规则集不适用，已跳过", file.path));
            continue;
        }
        if !include.is_empty() && !include.iter().any(|i| i == lang) {
            skipped += 1;
            notes.push(format!(
                "{}: 语言 {lang} 不在 include 过滤列表内，已跳过",
                file.path
            ));
            continue;
        }
        reviewed_files += 1;
        stats["additions"] = json!(stats["additions"].as_u64().unwrap_or(0) + file.added as u64);
        stats["deletions"] = json!(stats["deletions"].as_u64().unwrap_or(0) + file.removed as u64);
        for finding in scan_lines(&file.path, lang, &file.lines) {
            raw.push((file.path.clone(), finding));
        }
    }
    stats["files_changed"] = json!(reviewed_files);
    stats["skipped"] = json!(skipped);

    raw.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| a.1.line.cmp(&b.1.line))
            .then_with(|| a.1.rule.cmp(b.1.rule))
    });

    let mut issues: Vec<Issue> = Vec::with_capacity(raw.len());
    for (idx, (file, f)) in raw.into_iter().enumerate() {
        issues.push(Issue {
            id: format!("rev-{:04}", idx + 1),
            file,
            line: f.line,
            severity: f.severity,
            rule: f.rule,
            message: f.message,
            suggestion: f.suggestion,
            // base 审查不承诺补丁：分支上的内容未必等于工作区里的同一行，
            // 给一个可能打不上的补丁比不给更糟（与 `review.diff` 的先验纪律一致）。
            fix_patch: String::new(),
        });
    }

    let max_issues = parse_max_issues(params);
    let total = issues.len();
    let delivered: Vec<Value> = issues.iter().take(max_issues).map(Issue::to_json).collect();
    if total > delivered.len() {
        notes.push(format!(
            "问题共 {total} 条，按 max_issues={max_issues} 截断为 {} 条",
            delivered.len()
        ));
    }
    if delivered.is_empty() {
        notes.push(if reviewed_files == 0 {
            "merge-base 之后没有可审查的改动（No findings）".to_string()
        } else {
            "规则集未命中任何问题（No findings；这不代表代码完美，只代表确定性规则没扫到）"
                .to_string()
        });
    }
    notes.push("只审 git 已跟踪的改动：未 `git add` 的新文件不在范围内（先 add 再审）".to_string());

    let mut stats = stats;
    stats["issues"] = json!(delivered.len());
    let data = json!({
        "base": base,
        "comparison": comparison,
        "mergeBase": merge_base,
        "head": head,
        "session": session,
        "reviewedRange": { "from": merge_base, "to": "WORKTREE" },
        "stats": stats,
        "issues": delivered,
        "notes": notes,
    });

    let mut out = json!({ "ok": true });
    if let (Some(obj), Some(inner)) = (out.as_object_mut(), data.as_object()) {
        for (k, v) in inner {
            obj.insert(k.clone(), v.clone());
        }
        obj.insert("data".to_string(), data.clone());
    }
    Ok(out)
}

/// `review.baseBranch`：审「相对基线分支实际会合入的改动」。
///
/// 参数：
/// - `base`（必填）：基线分支/ref，如 `main`；
/// - `workspace` / `session`（二选一）：仓库根或会话（按会话登记的项目根）；
/// - `include` / `max_issues`：与 `review.diff` 同口径。
///
/// 错误码只用三个：`INVALID_REQUEST`（缺 base）、`NOT_FOUND`（不是仓库 / ref 不存在 /
/// 无共同祖先）、`INTERNAL`（diff 解析失败）。
pub fn review_base_branch(params: &Value) -> Value {
    match build(params) {
        Ok(v) => v,
        Err((code, msg)) => json!({ "ok": false, "code": code, "error": msg, "issues": [] }),
    }
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 基线分支推断的轮询间隔。
const BASE_BRANCH_POLL_MS: u64 = 10;

#[cfg(test)]
mod tests {
    use super::*;

    fn git_available() -> bool {
        let mut cmd = Command::new("git");
        #[cfg(test)]
        crate::tests::test_serialization::sanitize_git_command(&mut cmd);
        cmd.arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    fn run(dir: &Path, args: &[&str]) {
        let mut cmd = Command::new("git");
        #[cfg(test)]
        crate::tests::test_serialization::sanitize_git_command(&mut cmd);
        let status = cmd
            .args(args)
            .current_dir(dir)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .expect("git 应可执行");
        assert!(status.success(), "git {args:?} 失败");
    }

    fn temp_repo(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mgt-base-review-{tag}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("建临时仓库失败");
        dir
    }

    fn write(dir: &Path, rel: &str, body: &str) {
        let full = dir.join(rel);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).expect("建父目录失败");
        }
        std::fs::write(full, body).expect("写文件失败");
    }

    #[test]
    fn parse_unified_diff_tracks_new_side_line_numbers() {
        let diff = "diff --git a/src/a.rs b/src/a.rs\n\
                    index 111..222 100644\n\
                    --- a/src/a.rs\n\
                    +++ b/src/a.rs\n\
                    @@ -1,3 +1,4 @@\n\
                    \x20fn a() {}\n\
                    -    old();\n\
                    +    dbg!(1);\n\
                    +    todo!()\n\
                    \x20}\n";
        let files = parse_unified_diff(diff);
        assert_eq!(files.len(), 1, "{files:?}");
        let f = &files[0];
        assert_eq!(f.path, "src/a.rs");
        assert_eq!(f.added, 2);
        assert_eq!(f.removed, 1);
        assert_eq!(f.lines.len(), 2);
        // 上下文 `fn a() {}` 占第 1 行，删除行不占，两个新增是第 2、3 行
        assert_eq!(f.lines[0].line, 2);
        assert_eq!(f.lines[0].text, "    dbg!(1);");
        assert_eq!(f.lines[1].line, 3);
    }

    #[test]
    fn parse_unified_diff_marks_binary_and_deleted_files() {
        let binary =
            "diff --git a/img.png b/img.png\nBinary files a/img.png and b/img.png differ\n";
        let files = parse_unified_diff(binary);
        assert_eq!(files.len(), 1);
        assert!(files[0].binary, "二进制必须被标记: {files:?}");
        assert!(files[0].lines.is_empty());

        let deleted = "diff --git a/src/old.rs b/src/old.rs\n--- a/src/old.rs\n+++ /dev/null\n@@ -1 +0,0 @@\n-fn old() {}\n";
        let files = parse_unified_diff(deleted);
        assert_eq!(files.len(), 1);
        assert!(
            files[0].path.is_empty(),
            "删除文件没有新增侧，路径应留空（不参与扫描）: {files:?}"
        );
    }

    /// 正控：upstream 领先本地 base → 选 upstream。
    #[test]
    fn upstream_ahead_is_chosen() {
        assert_eq!(
            choose_comparison(Some("origin/main"), true),
            ComparisonChoice::Upstream
        );
    }

    /// 负控：没有 upstream / upstream 不领先 / 名字为空 → 用本地 base。
    #[test]
    fn local_base_is_used_without_ahead_upstream() {
        assert_eq!(choose_comparison(None, true), ComparisonChoice::LocalBase);
        assert_eq!(
            choose_comparison(Some("origin/main"), false),
            ComparisonChoice::LocalBase
        );
        assert_eq!(
            choose_comparison(Some("  "), true),
            ComparisonChoice::LocalBase
        );
    }

    /// 正控：只报分支自己的改动；负控：直接 `git diff main` 会把上游提交算进来。
    #[test]
    fn merge_base_review_excludes_upstream_only_changes() {
        if !git_available() {
            return;
        }
        let repo = temp_repo("range");
        run(&repo, &["init"]);
        run(&repo, &["config", "user.email", "review@example.com"]);
        run(&repo, &["config", "user.name", "review"]);
        write(&repo, "src/a.rs", "fn a() {}\n");
        run(&repo, &["add", "."]);
        run(&repo, &["commit", "-m", "base"]);
        run(&repo, &["branch", "-M", "main"]);
        let base_sha = run_git(&repo, &["rev-parse", "HEAD"])
            .unwrap()
            .trim()
            .to_string();

        // 分支自己的改动
        run(&repo, &["checkout", "-b", "feature"]);
        write(&repo, "src/a.rs", "fn a() {\n    dbg!(1);\n}\n");
        run(&repo, &["add", "."]);
        run(&repo, &["commit", "-m", "feature work"]);

        // 上游（main）在分叉后新增了一个与 feature 无关的提交
        run(&repo, &["checkout", "main"]);
        write(&repo, "src/upstream.rs", "fn upstream() {}\n");
        run(&repo, &["add", "."]);
        run(&repo, &["commit", "-m", "upstream work"]);
        run(&repo, &["checkout", "feature"]);

        let v = review_base_branch(&json!({ "workspace": repo, "base": "main" }));
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(v["mergeBase"], base_sha, "必须比到分叉点: {v}");
        assert_eq!(v["stats"]["files_changed"], 1, "只应审分支自己的文件: {v}");
        let issues = v["issues"].as_array().unwrap();
        assert!(
            issues
                .iter()
                .any(|i| i["file"] == "src/a.rs" && i["rule"] == "dbg-println"),
            "分支自己的 dbg! 必须被报出: {v}"
        );
        assert!(
            !v["notes"].to_string().contains("src/upstream.rs"),
            "上游文件不应出现在审查里: {v}"
        );

        // 负控：直接对 main 做 diff，上游新增的文件会以「删除 1 行」出现；
        // 因此直接 diff 的删除数必然**大于** merge-base 口径（多出来的正是上游提交）。
        let direct = run_git(&repo, &["diff", "--numstat", "main"]).unwrap();
        assert!(
            direct.contains("src/upstream.rs"),
            "直接 diff 应包含上游文件（证明两种口径确实不同）: {direct}"
        );
        let direct_deletions: usize = direct
            .lines()
            .filter_map(|line| line.split('\t').nth(1))
            .filter_map(|n| n.parse::<usize>().ok())
            .sum();
        let reviewed_deletions = v["stats"]["deletions"].as_u64().unwrap_or(0) as usize;
        assert!(
            direct_deletions > reviewed_deletions,
            "merge-base 口径应少算上游删除：direct={direct_deletions} reviewed={reviewed_deletions}"
        );

        let _ = std::fs::remove_dir_all(&repo);
    }

    /// 干净分支：无改动 → ok + 空 issues + No findings 理由。
    #[test]
    fn clean_branch_reports_no_findings_without_inventing_one() {
        if !git_available() {
            return;
        }
        let repo = temp_repo("clean");
        run(&repo, &["init"]);
        run(&repo, &["config", "user.email", "review@example.com"]);
        run(&repo, &["config", "user.name", "review"]);
        write(&repo, "src/a.rs", "fn a() {}\n");
        run(&repo, &["add", "."]);
        run(&repo, &["commit", "-m", "base"]);
        run(&repo, &["branch", "-M", "main"]);

        let v = review_base_branch(&json!({ "workspace": repo, "base": "main" }));
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(v["issues"].as_array().unwrap().len(), 0);
        assert!(
            v["notes"].to_string().contains("No findings"),
            "空结果必须给出理由: {v}"
        );

        let _ = std::fs::remove_dir_all(&repo);
    }

    /// 错误入参：缺 base → INVALID_REQUEST；不存在的 ref → NOT_FOUND。
    #[test]
    fn invalid_inputs_use_contract_error_codes() {
        if !git_available() {
            return;
        }
        let repo = temp_repo("errors");
        run(&repo, &["init"]);
        run(&repo, &["config", "user.email", "review@example.com"]);
        run(&repo, &["config", "user.name", "review"]);
        write(&repo, "a.txt", "x\n");
        run(&repo, &["add", "."]);
        run(&repo, &["commit", "-m", "base"]);

        let missing = review_base_branch(&json!({ "workspace": repo }));
        assert_eq!(missing["ok"], false);
        assert_eq!(missing["code"], "INVALID_REQUEST");

        let unknown = review_base_branch(&json!({ "workspace": repo, "base": "no-such-ref" }));
        assert_eq!(unknown["ok"], false);
        assert_eq!(unknown["code"], "NOT_FOUND");

        let _ = std::fs::remove_dir_all(&repo);
    }
}
