//! Auto-extracted from builtin.rs — shared infrastructure for all builtin tool submodules.
//!
//! Contains: ToolFn type, LocalTool struct, boxed/make_local_tool factories,
//! ok/err result helpers, current_session, PREFLIGHT security gate,
//! walk_files, diff_lines, json_query utilities.

use super::*;

/// 工具执行闭包类型（future 生命周期绑定输入引用）
pub(crate) type ToolFn = Arc<
    dyn for<'a> Fn(
            &'a HashMap<String, String>,
        ) -> Pin<Box<dyn Future<Output = Result<ToolResult>> + Send + 'a>>
        + Send
        + Sync,
>;

/// 通用本地工具：以闭包承载实现，消除每个工具的结构体样板
pub(crate) struct LocalTool {
    pub(crate) name: &'static str,
    pub(crate) description: &'static str,
    pub(crate) schema: serde_json::Value,
    pub(crate) run: ToolFn,
}

#[async_trait]
impl ToolExecutor for LocalTool {
    fn name(&self) -> &str {
        self.name
    }
    fn description(&self) -> &str {
        self.description
    }
    fn input_schema(&self) -> serde_json::Value {
        self.schema.clone()
    }
    async fn execute(&self, args: &HashMap<String, String>) -> Result<ToolResult> {
        (self.run)(args).await
    }
}

pub(crate) fn boxed(
    name: &'static str,
    description: &'static str,
    schema: serde_json::Value,
    run: ToolFn,
) -> Box<dyn ToolExecutor> {
    Box::new(LocalTool {
        name,
        description,
        schema,
        run,
    })
}

/// 公开版 `boxed`：供其他工具模块（如 `tools::git`）构造 `LocalTool` 并注册，
/// 避免每个模块重复结构体样板。
pub fn make_local_tool(
    name: &'static str,
    description: &'static str,
    schema: serde_json::Value,
    run: ToolFn,
) -> Box<dyn ToolExecutor> {
    boxed(name, description, schema, run)
}

pub(crate) fn ok(data: String) -> Result<ToolResult> {
    Ok(ToolResult::Success {
        data,
        metadata: HashMap::new(),
    })
}

pub(crate) fn err(message: String, code: &str) -> Result<ToolResult> {
    Ok(ToolResult::Error {
        message,
        code: code.to_string(),
    })
}

/// 解析当前 task-local 会话（无 `SESSION` 上下文时返回空串；
/// `record_artifact` 会回退到默认会话并告警，满足 R1「尽量带上会话归属」）。
pub(crate) fn current_session() -> String {
    crate::usage::SESSION
        .try_with(|s| s.to_string())
        .unwrap_or_default()
}

// ---------------------------------------------------------------------------
// L2/L3 预执行安全闸口（分层护栏的运行时接入点）
// ---------------------------------------------------------------------------

/// 进程级共享的 L2+L3 闸口。
///
/// `Preflight::new()` 会编译约 20 条 L2 正则，构造开销不小，因此全进程复用一份；
/// 扫描本身是无状态纯函数，可安全并发调用。
pub(crate) static PREFLIGHT: std::sync::LazyLock<Preflight> =
    std::sync::LazyLock::new(Preflight::new);

/// 把预执行裁决转成工具错误结果；放行时返回 `None`。
///
/// 用法：`if let Some(denied) = gate(&PREFLIGHT.check_write(..)) { return denied; }`
///
/// 之所以统一走这里，是为了保证**所有**写/删/执行路径的拒绝语义、错误码、
/// 提示文案完全一致——避免各工具各写一套导致"有的拦有的漏"。
pub(crate) fn gate(decision: &PreflightDecision) -> Option<Result<ToolResult>> {
    match decision {
        PreflightDecision::Allow => None,
        PreflightDecision::Deny {
            layer,
            code,
            reason,
        } => Some(err(
            format!("[{layer}] 操作被分层安全护栏阻断: {reason}"),
            code,
        )),
    }
}

// ---------------------------------------------------------------------------
// 辅助函数
// ---------------------------------------------------------------------------

/// 多根安全裁决的根列表入参（`PREFLIGHT.check_*_multi` 需要 `&[PathBuf]`）。
///
/// 单根工作区退化为只含主根的一元素列表，与旧的单根检查等价。
pub(crate) fn guard_roots(ws: &RootSet) -> Vec<PathBuf> {
    // 与 `normalize_workspace` 同一口径：根先归一化，否则 canonicalize 过的目标
    // 与未归一的根字符串前缀对不上，会把根内写入误判为越界。
    ws.all().iter().map(|r| normalize_workspace(r)).collect()
}

/// 递归收集工作区内文件（跳过巨型无关目录）。
///
/// 安全边界（与 `tools/file_change.rs` 的扫描器同一口径）：
/// - **不跟随符号链接**：目录与文件符号链接一律跳过。`Path::is_dir()` 会跟随
///   链接，工作区里一个 `link -> .` 就能让递归无限展开；Rust 栈溢出是
///   **进程级 abort**，会把网关/CLI 一起带走。链接还会把扫描带到工作区外。
/// - **有界**：最大深度 `MAX_WALK_DEPTH`，最多收集 `MAX_WALK_FILES` 个文件，
///   避免超大目录树把内存与时间拖爆。
pub(crate) const MAX_WALK_DEPTH: usize = 32;
pub(crate) const MAX_WALK_FILES: usize = 50_000;

pub(crate) fn walk_files(root: &Path, out: &mut Vec<PathBuf>) {
    walk_files_with_limits(root, out, MAX_WALK_DEPTH, MAX_WALK_FILES);
}

/// 带显式上限的 `walk_files`，供调用方按场景收紧预算与单测注入极小上限。
pub(crate) fn walk_files_with_limits(
    root: &Path,
    out: &mut Vec<PathBuf>,
    max_depth: usize,
    max_files: usize,
) {
    walk_files_inner(root, usize::MIN, out, max_depth, max_files);
}

/// 每层递归只前进一级；命名常量避免把深度步进写成魔法数。
const WALK_DEPTH_STEP: usize = 1;

fn walk_files_inner(
    dir: &Path,
    depth: usize,
    out: &mut Vec<PathBuf>,
    max_depth: usize,
    max_files: usize,
) {
    if depth >= max_depth || out.len() >= max_files {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= max_files {
            return;
        }
        // file_type() 不跟随链接；符号链接/目录联接一律跳过。
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        if file_type.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if matches!(
                name,
                ".git" | "target" | "node_modules" | ".versions" | "build"
            ) {
                continue;
            }
            walk_files_inner(
                &path,
                depth.saturating_add(WALK_DEPTH_STEP),
                out,
                max_depth,
                max_files,
            );
        } else if file_type.is_file() {
            out.push(path);
        }
    }
}

/// 计算两段文本的行级 diff（LCS），返回类 unified 文本
/// LCS 动态规划矩阵的单元上限（`n × m`）。4M 单元 ≈ 32 MiB 的 `usize` 矩阵，
/// 再加上行索引与两份输入，单次 diff 的内存峰值控制在几十 MiB。
pub(crate) const MAX_DIFF_CELLS: usize = 4_000_000;
/// 单侧参与 LCS 的行数上限：与 `MAX_DIFF_CELLS` 互补，挡住「1 行 × 1 亿行」
/// 这种乘积不一定超限、但外层 Vec 仍然巨大的极端长宽比。
pub(crate) const MAX_DIFF_ROWS: usize = 200_000;
/// 返回给模型的 diff 文本上限（字符）。超出时截断并显式标注，不静默丢行。
pub(crate) const MAX_DIFF_OUTPUT_CHARS: usize = 120_000;

pub(crate) fn diff_lines(old: &str, new: &str) -> String {
    let a: Vec<&str> = old.lines().collect();
    let b: Vec<&str> = new.lines().collect();

    // 先剥公共前缀/后缀：真实 diff 的大部分是未变上下文，剥完后 LCS 的
    // n×m 往往从平方级降回常数级（大文件只改几行时尤其明显）。
    let prefix = a.iter().zip(b.iter()).take_while(|(x, y)| x == y).count();
    let max_suffix = a.len().min(b.len()) - prefix;
    let suffix = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take(max_suffix)
        .take_while(|(x, y)| x == y)
        .count();
    let a_mid = &a[prefix..a.len() - suffix];
    let b_mid = &b[prefix..b.len() - suffix];
    let n = a_mid.len();
    let m = b_mid.len();

    let mut out = String::new();
    for line in &a[..prefix] {
        out.push_str(&format!("  {line}\n"));
    }

    if n == 0 || m == 0 {
        for line in a_mid {
            out.push_str(&format!("- {line}\n"));
        }
        for line in b_mid {
            out.push_str(&format!("+ {line}\n"));
        }
    } else if n > MAX_DIFF_ROWS || m > MAX_DIFF_ROWS || n.saturating_mul(m) > MAX_DIFF_CELLS {
        // 有界降级：不再求 LCS，按整段替换输出，并显式标注（不静默给出错误对齐）。
        out.push_str(&format!(
            "@@ diff bounded: {n} x {m} middle lines exceeds limits (cells={MAX_DIFF_CELLS}, rows={MAX_DIFF_ROWS}); showing whole-block replace @@\n"
        ));
        for line in a_mid {
            out.push_str(&format!("- {line}\n"));
        }
        for line in b_mid {
            out.push_str(&format!("+ {line}\n"));
        }
    } else {
        let mut dp = vec![vec![0usize; m + 1]; n + 1];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                if a_mid[i] == b_mid[j] {
                    dp[i][j] = dp[i + 1][j + 1] + 1;
                } else {
                    dp[i][j] = dp[i + 1][j].max(dp[i][j + 1]);
                }
            }
        }
        let (mut i, mut j) = (0usize, 0usize);
        while i < n && j < m {
            if a_mid[i] == b_mid[j] {
                out.push_str(&format!("  {}\n", a_mid[i]));
                i += 1;
                j += 1;
            } else if dp[i + 1][j] >= dp[i][j + 1] {
                out.push_str(&format!("- {}\n", a_mid[i]));
                i += 1;
            } else {
                out.push_str(&format!("+ {}\n", b_mid[j]));
                j += 1;
            }
        }
        while i < n {
            out.push_str(&format!("- {}\n", a_mid[i]));
            i += 1;
        }
        while j < m {
            out.push_str(&format!("+ {}\n", b_mid[j]));
            j += 1;
        }
    }

    for line in &a[a.len() - suffix..] {
        out.push_str(&format!("  {line}\n"));
    }

    if out.chars().count() > MAX_DIFF_OUTPUT_CHARS {
        let truncated: String = out.chars().take(MAX_DIFF_OUTPUT_CHARS).collect();
        return format!(
            "{truncated}\n... (diff output truncated at {MAX_DIFF_OUTPUT_CHARS} chars; {n} x {m} middle lines, {prefix} common prefix, {suffix} common suffix)\n"
        );
    }
    out
}

/// 按点分路径（支持数组下标）从 JSON 提取值
pub(crate) fn json_query(json_str: &str, path: &str) -> Result<String> {
    let v: serde_json::Value =
        serde_json::from_str(json_str).with_context(|| "invalid JSON input")?;
    let mut cur = &v;
    for seg in path.split('.') {
        if seg.is_empty() {
            continue;
        }
        if let Ok(idx) = seg.parse::<usize>() {
            cur = cur
                .get(idx)
                .ok_or_else(|| anyhow!("array index out of range: {}", seg))?;
        } else {
            cur = cur
                .get(seg)
                .ok_or_else(|| anyhow!("key not found: {}", seg))?;
        }
    }
    match cur {
        serde_json::Value::String(s) => Ok(s.clone()),
        other => Ok(other.to_string()),
    }
}

#[cfg(test)]
mod walk_tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_root(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!(
            "marguerite-walk-{tag}-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&root).expect("create temp root");
        root
    }

    #[test]
    fn walk_files_is_bounded_by_depth_and_file_count() {
        let root = unique_root("bounds");
        fs::create_dir_all(root.join("a/b/c")).expect("nested dirs");
        fs::create_dir_all(root.join(".git")).expect("git dir");
        fs::write(root.join("top.txt"), "x").expect("top file");
        fs::write(root.join("a/mid.txt"), "x").expect("mid file");
        fs::write(root.join("a/b/inside.txt"), "x").expect("inside file");
        fs::write(root.join("a/b/c/deep.txt"), "x").expect("deep file");
        fs::write(root.join(".git/config"), "x").expect("git file");

        let mut bounded = Vec::new();
        walk_files_with_limits(&root, &mut bounded, 2, 100);
        assert!(bounded.iter().any(|p| p.ends_with("top.txt")));
        assert!(bounded.iter().any(|p| p.ends_with("mid.txt")));
        assert!(!bounded.iter().any(|p| p.ends_with("inside.txt")));
        assert!(!bounded.iter().any(|p| p.ends_with("deep.txt")));
        assert!(!bounded.iter().any(|p| p.ends_with("config")));

        let mut one = Vec::new();
        walk_files_with_limits(&root, &mut one, MAX_WALK_DEPTH, 1);
        assert_eq!(one.len(), 1);

        let mut all = Vec::new();
        walk_files(&root, &mut all);
        assert!(all.iter().any(|p| p.ends_with("deep.txt")));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn walk_files_terminates_on_deep_tree() {
        let root = unique_root("deep");
        let mut deepest = root.clone();
        for _ in 0..40 {
            deepest.push("d");
        }
        fs::create_dir_all(&deepest).expect("deep dirs");
        fs::write(deepest.join("leaf.txt"), "x").expect("leaf file");

        let mut out = Vec::new();
        walk_files(&root, &mut out);
        // 深度上限先于 40 层触发：函数必须返回而不是栈溢出。
        assert!(out.len() <= MAX_WALK_FILES);
        assert!(!out.iter().any(|p| p.ends_with("leaf.txt")));
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn walk_files_does_not_follow_symlinks() {
        use std::os::unix::fs::symlink;

        let root = unique_root("symlink");
        let outside = unique_root("outside");
        fs::write(root.join("real.txt"), "x").expect("real file");
        fs::write(outside.join("secret.txt"), "x").expect("secret file");
        symlink(&outside, root.join("out")).expect("outside link");
        symlink(&root, root.join("loop")).expect("loop link");

        let mut out = Vec::new();
        walk_files(&root, &mut out);
        assert!(out.iter().any(|p| p.ends_with("real.txt")));
        assert!(!out
            .iter()
            .any(|p| p.to_string_lossy().contains("secret.txt")));
        assert!(out.len() < 10);
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&outside);
    }
}

/// 审计 CTL-11：diff 必须对 O(n·m) 的 LCS 矩阵设硬上限，超限时有界降级而不是 OOM。
#[cfg(test)]
mod diff_tests {
    use super::*;

    #[test]
    fn small_diff_keeps_lcs_alignment() {
        let out = diff_lines("a\nb\nc\n", "a\nx\nc\n");
        assert!(out.contains("- b"), "被删行必须标 '-'：{out}");
        assert!(out.contains("+ x"), "新增行必须标 '+'：{out}");
        assert!(
            out.contains("  a") && out.contains("  c"),
            "公共上下文必须保留：{out}"
        );
    }

    #[test]
    fn large_input_degrades_with_explicit_marker_instead_of_allocating() {
        // 3000 × 3000 = 9M 单元 > MAX_DIFF_CELLS(4M)：必须走有界降级。
        let old = (0..3000)
            .map(|i| format!("old-{i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let new = (0..3000)
            .map(|i| format!("new-{i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let out = diff_lines(&old, &new);
        assert!(
            out.contains("@@ diff bounded:"),
            "超限必须显式标注，不得静默：{out}"
        );
        assert!(out.contains("- old-0") && out.contains("+ new-0"));
    }

    #[test]
    fn common_prefix_suffix_are_trimmed_before_lcs() {
        // 5000 行只改中间一行：剥前后缀后 n×m 很小，输出也只含一处改动。
        let mut lines: Vec<String> = (0..5000).map(|i| format!("line-{i}")).collect();
        let old = lines.join("\n");
        lines[2500] = "line-CHANGED".to_string();
        let new = lines.join("\n");
        let out = diff_lines(&old, &new);
        assert!(out.contains("- line-2500") && out.contains("+ line-CHANGED"));
        assert!(
            !out.contains("@@ diff bounded:"),
            "剥前后缀后不应触发降级：{out}"
        );
    }

    #[test]
    fn output_is_capped_with_explicit_marker() {
        // 两侧完全不同且规模在 LCS 上限内，但输出会超过 MAX_DIFF_OUTPUT_CHARS。
        let old = (0..20_000)
            .map(|i| format!("o{i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let new = (0..20_000)
            .map(|i| format!("n{i}"))
            .collect::<Vec<_>>()
            .join("\n");
        // 20000 × 20000 = 400M > 4M → 先降级；降级输出约 40k 行，必然超过字符上限。
        let out = diff_lines(&old, &new);
        assert!(
            out.contains("diff output truncated at"),
            "超长输出必须显式截断：len={}",
            out.len()
        );
    }
}
