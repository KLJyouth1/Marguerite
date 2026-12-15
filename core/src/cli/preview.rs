//! 审批预览：把待批准的写类工具调用渲染成 unified diff。
//!
//! 为什么需要：CLI 的工具回路在此之前**没有任何审批宿主**（非 TTY 下 ask 级工具
//! 直接 fail-closed），用户永远看不到「模型到底要改哪几行」。审批的意义在于
//! 「先看见再同意」，只弹一个工具名等于让人盲签。
//!
//! 这里的 diff 不是完整 LCS：只剥离公共前后缀，把中间变化块按 `-`/`+` 输出，
//! 并对齐 `context` 行上下文。写类工具的实际形态（整文件覆盖 / 单点替换 / 补丁）
//! 都只有一处变化区，因此输出与原意一致；同时避免 O(n·m) 的表在长文件上把内存打爆。
//! 边界：多段不连续的小改动会被合并成一个变化块（不拆分成多个 hunk）。

use std::path::{Path, PathBuf};

/// 预览最多输出的行数（超过则截断并标注）。防止 `write_file` 整文件覆盖刷屏。
const MAX_PREVIEW_LINES: usize = 240;

/// 生成 unified diff 文本；内容相同返回空串。
///
/// `path` 只用于 `---` / `+++` 头（展示用，不做路径解析）。
pub fn unified_diff(path: &str, before: &str, after: &str, context: usize) -> String {
    if before == after {
        return String::new();
    }
    let a: Vec<&str> = before.lines().collect();
    let b: Vec<&str> = after.lines().collect();

    let mut prefix = 0usize;
    while prefix < a.len() && prefix < b.len() && a[prefix] == b[prefix] {
        prefix += 1;
    }
    let mut suffix = 0usize;
    while suffix < a.len() - prefix
        && suffix < b.len() - prefix
        && a[a.len() - 1 - suffix] == b[b.len() - 1 - suffix]
    {
        suffix += 1;
    }

    let old_start = prefix.saturating_sub(context);
    let new_start = old_start;
    let old_end = (a.len() - suffix + context).min(a.len());
    let new_end = (b.len() - suffix + context).min(b.len());
    let old_count = old_end - old_start;
    let new_count = new_end - new_start;

    let mut out = String::new();
    out.push_str(&format!("--- a/{path}\n+++ b/{path}\n"));
    out.push_str(&format!(
        "@@ -{},{} +{},{} @@\n",
        hunk_start(old_start, old_count),
        old_count,
        hunk_start(new_start, new_count),
        new_count
    ));

    let mut emitted = 0usize;
    let mut push = |out: &mut String, line: String| -> bool {
        if emitted >= MAX_PREVIEW_LINES {
            return false;
        }
        out.push_str(&line);
        out.push('\n');
        emitted += 1;
        true
    };

    for line in &a[old_start..prefix] {
        if !push(&mut out, format!(" {line}")) {
            break;
        }
    }
    for line in &a[prefix..a.len() - suffix] {
        if !push(&mut out, format!("-{line}")) {
            break;
        }
    }
    for line in &b[prefix..b.len() - suffix] {
        if !push(&mut out, format!("+{line}")) {
            break;
        }
    }
    for line in &a[a.len() - suffix..old_end] {
        if !push(&mut out, format!(" {line}")) {
            break;
        }
    }
    if emitted >= MAX_PREVIEW_LINES {
        out.push_str(&format!("… （预览已截断，上限 {MAX_PREVIEW_LINES} 行）\n"));
    }
    out
}

/// unified diff 头里单侧的起始行号：计数为 0 时用 0 基起点，否则用 1 基首行。
fn hunk_start(start: usize, count: usize) -> usize {
    if count == 0 {
        start
    } else {
        start + 1
    }
}

/// 把绝对/相对路径解析到工作区根下（只用于读旧内容做预览）。
fn resolve_path(workspace: &Path, raw: &str) -> PathBuf {
    let p = Path::new(raw);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        workspace.join(p)
    }
}

/// 读取旧文件内容；不存在按空文件处理（新建场景）。
fn read_old(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// 渲染一次待批准调用的预览正文（不含工具名/风险行，由宿主统一加框）。
///
/// 纯函数之外只做一次文件读取；参数缺失或不是写类工具时降级为「参数摘要」，
/// 不返回空串 —— 空预览会让用户以为「什么都没变」。
pub fn render_approval_preview(tool: &str, args_json: &str, workspace: &Path) -> String {
    let args: serde_json::Value =
        serde_json::from_str(args_json).unwrap_or(serde_json::Value::Null);
    let get = |key: &str| -> Option<&str> { args.get(key).and_then(|v| v.as_str()) };

    match tool {
        "write_file" | "append_file" => {
            let (Some(raw_path), Some(content)) = (get("path"), get("content")) else {
                return summarize_args(&args);
            };
            let abs = resolve_path(workspace, raw_path);
            let before = read_old(&abs);
            let after = if tool == "append_file" {
                format!("{before}{content}")
            } else {
                content.to_string()
            };
            let diff = unified_diff(raw_path, &before, &after, 3);
            if diff.is_empty() {
                format!("（{raw_path} 内容无变化）")
            } else {
                diff
            }
        }
        "edit_file" => {
            let (Some(raw_path), Some(old), Some(new)) =
                (get("path"), get("old_string"), get("new_string"))
            else {
                return summarize_args(&args);
            };
            let abs = resolve_path(workspace, raw_path);
            let before = read_old(&abs);
            let all = matches!(get("all"), Some("true") | Some("1"));
            let after = if all {
                before.replace(old, new)
            } else {
                before.replacen(old, new, 1)
            };
            if after == before {
                // 替换目标没命中：真实执行会报错，预览要提前说清楚。
                return format!("（{raw_path} 中未找到待替换的 old_string，执行将失败）");
            }
            unified_diff(raw_path, &before, &after, 3)
        }
        "apply_patch" => match get("patch") {
            Some(patch) => truncate(patch),
            None => summarize_args(&args),
        },
        "delete_file" | "delete_file_permanent" => match get("path") {
            Some(path) => format!("将删除文件：{path}"),
            None => summarize_args(&args),
        },
        _ => summarize_args(&args),
    }
}

/// 非写类工具或参数缺失时的兜底展示。
fn summarize_args(args: &serde_json::Value) -> String {
    if args.is_null() {
        return "（无参数）".to_string();
    }
    truncate(&serde_json::to_string_pretty(args).unwrap_or_else(|_| args.to_string()))
}

/// 按行截断长文本，保留尾部标注。
fn truncate(text: &str) -> String {
    let mut out = String::new();
    for (idx, line) in text.lines().enumerate() {
        if idx >= MAX_PREVIEW_LINES {
            out.push_str(&format!("… （已截断，上限 {MAX_PREVIEW_LINES} 行）\n"));
            return out;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_content_yields_empty_diff() {
        assert!(unified_diff("a.rs", "x\ny\n", "x\ny\n", 3).is_empty());
    }

    #[test]
    fn single_line_replacement_shows_minus_and_plus_with_context() {
        let before = "fn main() {\n    let a = 1;\n    println!(\"{a}\");\n}\n";
        let after = "fn main() {\n    let a = 2;\n    println!(\"{a}\");\n}\n";
        let diff = unified_diff("src/main.rs", before, after, 3);
        assert!(
            diff.starts_with("--- a/src/main.rs\n+++ b/src/main.rs\n"),
            "{diff}"
        );
        assert!(diff.contains("-    let a = 1;"), "{diff}");
        assert!(diff.contains("+    let a = 2;"), "{diff}");
        // 上下文行必须带一个前导空格，且未变化的行不得出现在 -/+ 里
        assert!(diff.contains(" fn main() {"), "{diff}");
        assert!(diff.contains("@@ -1,4 +1,4 @@"), "{diff}");
    }

    #[test]
    fn new_file_is_all_additions() {
        let diff = unified_diff("new.txt", "", "alpha\nbeta\n", 3);
        assert!(diff.contains("@@ -0,0 +1,2 @@"), "{diff}");
        assert!(diff.contains("+alpha"), "{diff}");
        assert!(!diff.contains("-alpha"), "{diff}");
    }

    #[test]
    fn deleted_file_is_all_removals() {
        let diff = unified_diff("gone.txt", "a\nb\n", "", 3);
        assert!(diff.contains("@@ -1,2 +0,0 @@"), "{diff}");
        assert!(diff.contains("-a"), "{diff}");
    }

    #[test]
    fn preview_write_file_new_path_reads_as_creation() {
        let ws = crate::tests::test_serialization::unique_temp_path("cli-preview-write");
        let body = render_approval_preview(
            "write_file",
            r#"{"path":"hello.txt","content":"hi\n"}"#,
            &ws,
        );
        assert!(body.contains("+++ b/hello.txt"), "{body}");
        assert!(body.contains("+hi"), "{body}");
    }

    #[test]
    fn preview_edit_file_renders_replacement() {
        let ws = crate::tests::test_serialization::unique_temp_path("cli-preview-edit");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::write(ws.join("a.txt"), "one\ntwo\nthree\n").unwrap();
        let body = render_approval_preview(
            "edit_file",
            r#"{"path":"a.txt","old_string":"two","new_string":"TWO"}"#,
            &ws,
        );
        assert!(body.contains("-two"), "{body}");
        assert!(body.contains("+TWO"), "{body}");
    }

    #[test]
    fn preview_reports_unmatched_old_string_instead_of_empty_success() {
        let ws = crate::tests::test_serialization::unique_temp_path("cli-preview-nomatch");
        std::fs::create_dir_all(&ws).unwrap();
        std::fs::write(ws.join("a.txt"), "one\n").unwrap();
        let body = render_approval_preview(
            "edit_file",
            r#"{"path":"a.txt","old_string":"absent","new_string":"x"}"#,
            &ws,
        );
        assert!(body.contains("未找到待替换的 old_string"), "{body}");
    }

    #[test]
    fn preview_never_returns_empty_for_unknown_tool() {
        let ws = std::env::temp_dir();
        let body = render_approval_preview("shell_exec", r#"{"command":"ls"}"#, &ws);
        assert!(
            body.contains("shell_exec") || body.contains("command"),
            "{body}"
        );
    }
}
