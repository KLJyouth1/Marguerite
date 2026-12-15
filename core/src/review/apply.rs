//! `review.applyFix`：把能**机械改写**的补丁真实落到工作区，并逐条回传结果。
//!
//! # 三条铁律
//!
//! 1. **先验后落盘**：任何补丁在计入 `applied` 之前，必须先在临时目录过
//!    `git apply --check`。过不了 → `skipped{reason:"patch-not-appliable"}`，
//!    绝不「先写了再说」。这是 PRD 风险 R1 的唯一硬约束 —— 坏补丁打进用户工作区
//!    是不可撤销的伤害。
//! 2. **零副作用失败**：请求里只要有一个 `id` 不存在，整次调用回
//!    `ok:false / code:"NOT_FOUND"`，且**一个字节都不写**。先全量校验，再动手。
//! 3. **三分不变式**：`applied.len() + skipped.len() + failed.len() == ids.len()`。
//!    丢一条就是吞掉用户的信任；重复 `id` 也必须落在 `skipped` 里显式交代。
//!
//! # 补丁格式
//!
//! 生成的是**真 unified diff**（`--- a/<path>` / `+++ b/<path>` / `@@ -l,c +l,c @@`），
//! 而不是 `sessions.fileChanges` 那种两字符前缀的展示用伪 diff —— 后者喂给
//! `git apply` 只会报「corrupt patch」。补丁的基准是**当前磁盘文件**（台账 `after`
//! 侧），因为修复动作发生在改动已经落盘之后。
//!
//! # 为什么用 `git apply` 而不是自己拼字符串写回
//!
//! 自己写回只能证明「我按自己的理解改了文件」，证明不了「这个补丁是合法且可应用的」。
//! 用 `git apply` 落盘，则 `applied` 的语义与 `git apply --check` 的语义是**同一个工具**
//! 给的 —— 验收断言与实现走同一条路径，不存在两套解释。

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};

use crate::proc::SilentCommand;

use super::{build_report, session_of, Issue, Report};

/// 补丁上下文行数（与 `git diff -U2` 对齐：够定位、又不至于把补丁撑大）。
const CONTEXT_LINES: usize = 2;

/// 机械改写动作。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rewrite {
    /// 整行删除（调试打印）
    Delete,
    /// 用新文本替换整行
    Replace(String),
}

/// 规则 → 机械改写动作（**纯函数**）。
///
/// 只对「语义无损」的改写给动作：
/// - `dbg-println`：删掉调试打印，行为不变（副作用仅剩日志）；
/// - `todo-macro`：`todo!` → `unimplemented!`，两者都 panic，但语义从「忘了写」
///   变成「明确未实现」，且能被 `grep unimplemented` 的发布检查扫出来。
///
/// `unwrap-in-lib` / `panic-in-lib` / `hardcoded-secret` / `oversized-fn` 一律返回 `None`：
/// 它们的修法需要知道业务语义（改成什么错误、密钥从哪读、函数怎么拆），
/// 机械改写只会把「能跑的坏代码」变成「不能编译的坏代码」。
pub fn rewrite_line(rule: &str, text: &str) -> Option<Rewrite> {
    match rule {
        // 只在**该行确实还是调试打印**时才给「整行删除」：
        // 若工作区已被改动、第 line 行换成了别的内容，删掉它就是凭空删用户代码。
        "dbg-println" if text.contains("dbg!(") || text.contains("println!(") => {
            Some(Rewrite::Delete)
        }
        "todo-macro" if text.contains("todo!") => {
            Some(Rewrite::Replace(text.replace("todo!", "unimplemented!")))
        }
        _ => None,
    }
}

/// 该规则是否有机械改写动作（== `rewrite_line` 有定义）。
///
/// 用「按规则名判定」而不是拿样例文本试探 `rewrite_line`：后者对
/// `todo-macro` 会因样例文本不含 `todo!` 而误判为不可修。
pub fn is_fixable_rule(rule: &str) -> bool {
    matches!(rule, "dbg-println" | "todo-macro")
}

/// 路径是否可以作为补丁目标（相对路径、不含 `..` 上跳）。
fn is_safe_rel_path(path: &str) -> bool {
    let p = Path::new(path);
    if p.is_absolute() || path.trim().is_empty() {
        return false;
    }
    !path.split(['/', '\\']).any(|seg| seg == "..")
}

/// 由**当前文件内容**生成针对单行的 unified diff（纯函数，不碰文件系统）。
///
/// 返回 `None` 表示这一行没法做补丁（行号越界 / 路径不安全 / 规则无改写动作）。
pub fn generate_patch(rel_path: &str, line: usize, rule: &str, current: &str) -> Option<String> {
    if !is_safe_rel_path(rel_path) || line == 0 {
        return None;
    }
    let lines: Vec<&str> = current.lines().collect();
    if line > lines.len() {
        return None;
    }
    let target = lines[line - 1];
    let action = rewrite_line(rule, target)?;

    let start = line.saturating_sub(CONTEXT_LINES).max(1);
    let end = (line + CONTEXT_LINES).min(lines.len());
    let old_count = end - start + 1;
    let new_count = match &action {
        Rewrite::Delete => old_count.saturating_sub(1),
        Rewrite::Replace(_) => old_count,
    };

    let mut out = String::new();
    let path = rel_path.replace('\\', "/");
    out.push_str(&format!("--- a/{path}\n"));
    out.push_str(&format!("+++ b/{path}\n"));
    out.push_str(&format!(
        "@@ -{start},{old_count} +{start},{new_count} @@\n"
    ));
    for i in start..=end {
        let text = lines[i - 1];
        if i == line {
            out.push('-');
            out.push_str(text);
            out.push('\n');
            if let Rewrite::Replace(new_text) = &action {
                out.push('+');
                out.push_str(new_text);
                out.push('\n');
            }
        } else {
            out.push(' ');
            out.push_str(text);
            out.push('\n');
        }
    }
    Some(out)
}

/// 从补丁头解析目标相对路径（`+++ b/<path>`）。
pub fn patch_target(patch: &str) -> Option<String> {
    for raw in patch.lines() {
        if let Some(rest) = raw.strip_prefix("+++ b/") {
            let p = rest.trim();
            if !p.is_empty() && p != "/dev/null" {
                return Some(p.to_string());
            }
        }
    }
    None
}

/// 唯一临时目录（进程内递增 + pid，避免并行用例撞名）。
fn new_temp_dir(tag: &str) -> PathBuf {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let dir = std::env::temp_dir().join(format!(
        "mgt-review-{tag}-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    dir
}

/// 在 `dir` 内静默执行 git（`GIT_CEILING_DIRECTORIES` 阻止向上发现真实仓库）。
fn run_git(dir: &Path, args: &[&str]) -> Result<std::process::Output, String> {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir)
        .args(args)
        .env("GIT_CEILING_DIRECTORIES", dir.to_string_lossy().to_string())
        .env("GIT_TERMINAL_PROMPT", "0");
    // Windows GUI 宿主没有控制台：不加 CREATE_NO_WINDOW 会闪黑窗（见 `crate::proc`）。
    cmd.silent()
        .output()
        .map_err(|e| format!("无法执行 git（{e}）—— 补丁校验不可用"))
}

/// 补丁先验：在临时目录复制一份目标文件，过 `git apply --check`。
///
/// 为什么在临时目录而不是原地：原地校验对「恰好能应用」和「已经能应用」没有区别，
/// 但**校验过程本身绝不能动用户的文件**。复制 + 只读检查是最低风险的做法。
pub fn verify_patch(root: &Path, patch: &str) -> bool {
    let Some(rel) = patch_target(patch) else {
        return false;
    };
    if !is_safe_rel_path(&rel) {
        return false;
    }
    let Ok(current) = std::fs::read(root.join(&rel)) else {
        return false;
    };
    let tmp = new_temp_dir("verify");
    let target = tmp.join(&rel);
    if let Some(parent) = target.parent() {
        if std::fs::create_dir_all(parent).is_err() {
            let _ = std::fs::remove_dir_all(&tmp);
            return false;
        }
    }
    if std::fs::write(&target, current).is_err() {
        let _ = std::fs::remove_dir_all(&tmp);
        return false;
    }
    if std::fs::write(tmp.join("fix.diff"), patch).is_err() {
        let _ = std::fs::remove_dir_all(&tmp);
        return false;
    }
    let ok =
        matches!(run_git(&tmp, &["apply", "--check", "fix.diff"]), Ok(o) if o.status.success());
    let _ = std::fs::remove_dir_all(&tmp);
    ok
}

/// 生成并先验补丁；任一步失败都降级为空串并记一行 `notes`。
///
/// `notes` 是契约 §2 的必填语义通道 —— 「为什么这条问题没有补丁」必须能查到，
/// 否则前端只能显示一个空的修复按钮，用户以为功能坏了。
pub fn build_fix_patch(
    root: &Path,
    rel_path: &str,
    line: usize,
    rule: &'static str,
    notes: &mut Vec<String>,
) -> Option<String> {
    // 该规则本就没有机械改写动作 → 静默返回（「没补丁」不是失败，不需要 notes 噪声）
    if !is_fixable_rule(rule) {
        return None;
    }
    if !is_safe_rel_path(rel_path) {
        notes.push(format!(
            "{rel_path}: 路径不安全（绝对路径或含 ..），不生成补丁"
        ));
        return None;
    }
    let full = root.join(rel_path);
    let current = match std::fs::read_to_string(&full) {
        Ok(s) => s,
        Err(e) => {
            notes.push(format!(
                "{rel_path}: 第 {line} 行（{rule}）读不到工作区文件（{e}），补丁置空"
            ));
            return None;
        }
    };
    let Some(patch) = generate_patch(rel_path, line, rule, &current) else {
        notes.push(format!(
            "{rel_path}: 第 {line} 行（{rule}）在当前工作区已不存在或不再命中该规则（台账与文件不一致？），补丁置空"
        ));
        return None;
    };
    if verify_patch(root, &patch) {
        Some(patch)
    } else {
        notes.push(format!(
            "{rel_path}: 第 {line} 行（{rule}）的补丁未通过 git apply --check（工作区已与台账不一致？），补丁置空"
        ));
        None
    }
}

/// 工作区是否有未提交改动（`git status --porcelain` 非空）。
///
/// 返回 `(dirty, known)`：`known=false` 表示 git 在此目录不可用（非仓库 / 无 git），
/// 此时 `dirty` 恒为 `false`，由调用方在 `notes` 里如实交代 —— 不能把「不知道」
/// 说成「干净」。
fn workspace_dirty(root: &Path) -> (bool, bool) {
    match run_git(root, &["status", "--porcelain"]) {
        Ok(o) if o.status.success() => {
            let out = String::from_utf8_lossy(&o.stdout);
            (!out.trim().is_empty(), true)
        }
        _ => (false, false),
    }
}

/// 对某会话跑一次审查，并按 `data` 契约回传逐条修复结果。
pub fn apply_fixes(params: &Value) -> Value {
    apply_fixes_in_root(params, None)
}

/// [`apply_fixes`] 的可注入版本（单测把根钉到临时工作区，绝不写真实仓库）。
pub fn apply_fixes_in_root(params: &Value, root_override: Option<&Path>) -> Value {
    if session_of(params).is_none() {
        return json!({
            "ok": false,
            "code": "INVALID_REQUEST",
            "error": "review.applyFix 需要 session（会话键）",
        });
    }
    let Some(ids_value) = params.get("ids").and_then(Value::as_array) else {
        return json!({
            "ok": false,
            "code": "INVALID_REQUEST",
            "error": "review.applyFix 需要 ids（issue id 数组）",
        });
    };
    let mut ids: Vec<String> = Vec::with_capacity(ids_value.len());
    for v in ids_value {
        match v.as_str().map(str::trim).filter(|s| !s.is_empty()) {
            Some(s) => ids.push(s.to_string()),
            None => {
                return json!({
                    "ok": false,
                    "code": "INVALID_REQUEST",
                    "error": "ids 里存在非字符串或空 id",
                })
            }
        }
    }
    let dry_run = params
        .get("dry_run")
        .and_then(Value::as_bool)
        .unwrap_or(false);

    // 先算报告（只读），拿到 id → issue 的映射。
    let report: Report = match build_report(params) {
        Ok(r) => r,
        Err((code, msg)) => {
            return json!({ "ok": false, "code": code, "error": msg });
        }
    };

    // ① 全量校验：任一 id 不存在 → 整体 NOT_FOUND，且此刻**尚未写任何东西**。
    let missing: Vec<String> = ids
        .iter()
        .filter(|id| !report.issues.iter().any(|i| &i.id == *id))
        .cloned()
        .collect();
    if !missing.is_empty() {
        return json!({
            "ok": false,
            "code": "NOT_FOUND",
            "error": format!("找不到这些 issue id：{}（审查结果可能已因新改动而重算）", missing.join(", ")),
            "missing": missing,
        });
    }

    let root: PathBuf = root_override
        .map(Path::to_path_buf)
        .unwrap_or_else(|| super::workspace_root(&report.session));
    let (dirty_before, dirty_known) = workspace_dirty(&root);

    let mut applied: Vec<String> = Vec::new();
    let mut skipped: Vec<Value> = Vec::new();
    let mut failed: Vec<Value> = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    if !dirty_known {
        notes.push(
            "git status 在审查工作区不可用（非 git 仓库或未安装 git）：workspace_dirty_* 如实置 false"
                .to_string(),
        );
    }

    let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for id in &ids {
        if !seen.insert(id.as_str()) {
            skipped.push(json!({ "id": id, "reason": "duplicate-id" }));
            continue;
        }
        let issue: &Issue = report
            .issues
            .iter()
            .find(|i| &i.id == id)
            .expect("已在上面全量校验过，不可能缺失");
        if issue.fix_patch.is_empty() {
            // 可机械改写的规则却没有补丁 ⇒ 只可能是「生成时先验失败」（工作区已漂移）；
            // 与「本规则就没有机械改法」必须给出不同的 reason，否则用户没法判断该不该重跑审查。
            let reason = if is_fixable_rule(issue.rule) {
                "patch-not-appliable"
            } else {
                "no-fix-patch"
            };
            skipped.push(json!({ "id": id, "reason": reason }));
            continue;
        }
        // ② 先验：不过就 skipped，绝不写盘
        if !verify_patch(&root, &issue.fix_patch) {
            skipped.push(json!({ "id": id, "reason": "patch-not-appliable" }));
            continue;
        }
        if dry_run {
            applied.push(id.clone());
            continue;
        }
        // ③ 落盘：用与 `--check` 同一个工具、同一份补丁
        match apply_patch_to_workspace(&root, &issue.fix_patch) {
            Ok(()) => applied.push(id.clone()),
            Err(e) => failed.push(json!({ "id": id, "error": e })),
        }
    }

    let (dirty_after, _) = workspace_dirty(&root);

    // 三分不变式：不允许丢条，也不允许重复计数。
    debug_assert_eq!(
        applied.len() + skipped.len() + failed.len(),
        ids.len(),
        "applied/skipped/failed 之和必须等于请求 ids 数"
    );

    let data = json!({
        "session": report.session,
        "applied": applied,
        "skipped": skipped,
        "failed": failed,
        "workspace_dirty_before": dirty_before,
        "workspace_dirty_after": dirty_after,
        "dry_run": dry_run,
        "notes": notes,
    });

    let mut out = json!({ "ok": true });
    if let (Some(obj), Some(inner)) = (out.as_object_mut(), data.as_object()) {
        for (k, v) in inner {
            obj.insert(k.clone(), v.clone());
        }
        obj.insert("data".to_string(), data.clone());
    }
    out
}

/// 把补丁真实应用到工作区（写盘唯一入口）。
///
/// 调用前必须已通过 [`verify_patch`]；这里再走一次 `git apply`（不带 `--check`），
/// 让「通过校验」与「真的落盘」用同一条命令路径。
fn apply_patch_to_workspace(root: &Path, patch: &str) -> Result<(), String> {
    let tmp = new_temp_dir("apply");
    let patch_file = tmp.join("fix.diff");
    if let Err(e) = std::fs::write(&patch_file, patch) {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(format!("写临时补丁失败：{e}"));
    }
    let result = run_git(
        root,
        &[
            "apply",
            "--whitespace=nowarn",
            &patch_file.to_string_lossy(),
        ],
    );
    let _ = std::fs::remove_dir_all(&tmp);
    match result {
        Ok(o) if o.status.success() => Ok(()),
        Ok(o) => Err(format!(
            "git apply 失败（exit {:?}）：{}",
            o.status.code(),
            String::from_utf8_lossy(&o.stderr).trim()
        )),
        Err(e) => Err(e),
    }
}

/// 目标行在磁盘文件里的实际文本（供诊断 / 测试断言）。
pub fn line_at(root: &Path, rel_path: &str, line: usize) -> Option<String> {
    let text = std::fs::read_to_string(root.join(rel_path)).ok()?;
    text.lines().nth(line.checked_sub(1)?).map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistence::config::Config;
    use std::sync::{Mutex, MutexGuard, OnceLock};

    fn gate() -> MutexGuard<'static, ()> {
        static G: OnceLock<Mutex<()>> = OnceLock::new();
        G.get_or_init(|| Mutex::new(()))
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    }

    fn temp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mgt-apply-{tag}-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("建临时目录失败");
        dir
    }

    fn env(tag: &str) -> PathBuf {
        let cfg = temp_root(&format!("cfg-{tag}"));
        let ws = temp_root(&format!("ws-{tag}"));
        Config::set_config_dir_override(cfg);
        crate::review::set_workspace_root_override(Some(ws.clone()));
        ws
    }

    fn write(ws: &Path, rel: &str, body: &str) {
        let full = ws.join(rel);
        if let Some(p) = full.parent() {
            std::fs::create_dir_all(p).expect("建父目录失败");
        }
        std::fs::write(full, body).expect("写文件失败");
    }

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

    // ── 纯函数：改写动作 ────────────────────────────────────────────────

    #[test]
    fn rewrite_actions_are_limited_to_lossless_ones() {
        assert_eq!(
            rewrite_line("dbg-println", "    dbg!(x);"),
            Some(Rewrite::Delete)
        );
        assert_eq!(
            rewrite_line("todo-macro", "    let v = todo!(\"later\");"),
            Some(Rewrite::Replace(
                "    let v = unimplemented!(\"later\");".to_string()
            ))
        );
        for rule in [
            "unwrap-in-lib",
            "panic-in-lib",
            "hardcoded-secret",
            "oversized-fn",
        ] {
            assert_eq!(
                rewrite_line(rule, "    let v = x.unwrap();"),
                None,
                "{rule} 没有机械改法，不得假装能修"
            );
        }
    }

    #[test]
    fn generate_patch_builds_a_real_unified_diff() {
        let current = "fn a() {\n    let v = 1;\n    dbg!(v);\n    v\n}\n";
        let patch = generate_patch("core/src/a.rs", 3, "dbg-println", current).expect("应生成补丁");
        assert!(
            patch.starts_with("--- a/core/src/a.rs\n+++ b/core/src/a.rs\n"),
            "{patch}"
        );
        assert!(
            patch.contains("@@ -1,5 +1,4 @@"),
            "块头必须给出真实计数: {patch}"
        );
        assert!(patch.contains("\n-    dbg!(v);\n"), "{patch}");
        assert_eq!(patch_target(&patch).as_deref(), Some("core/src/a.rs"));
    }

    #[test]
    fn generate_patch_refuses_out_of_range_and_unsafe_paths() {
        let current = "fn a() {}\n";
        assert!(generate_patch("core/src/a.rs", 9, "dbg-println", current).is_none());
        assert!(generate_patch("../etc/passwd", 1, "dbg-println", "dbg!(1);\n").is_none());
        assert!(generate_patch("C:/windows/x.rs", 1, "dbg-println", "dbg!(1);\n").is_none());
        assert!(generate_patch("core/src/a.rs", 1, "unwrap-in-lib", current).is_none());
    }

    #[test]
    fn verify_patch_rejects_patch_that_does_not_match_the_file() {
        let _g = gate();
        let ws = env("verify");
        write(&ws, "core/src/v.rs", "fn v() {\n    dbg!(1);\n}\n");
        let good = generate_patch(
            "core/src/v.rs",
            2,
            "dbg-println",
            "fn v() {\n    dbg!(1);\n}\n",
        )
        .unwrap();
        assert!(verify_patch(&ws, &good), "与文件一致的补丁应通过");

        // 「文件漂移」的形态：补丁按**另一版**内容生成（多了一行），块头计数与上下文
        // 都与工作区对不上 → `git apply --check` 必须拒绝。
        let stale = generate_patch(
            "core/src/v.rs",
            2,
            "dbg-println",
            "fn v() {\n    dbg!(1);\n    额外行;\n}\n",
        )
        .unwrap();
        assert!(!verify_patch(&ws, &stale), "与文件不一致的补丁必须被拒");
        assert!(
            !verify_patch(&ws, "这不是补丁"),
            "畸形补丁必须被拒而不是 panic"
        );
    }

    // ── applyFix：三分不变式 ───────────────────────────────────────────

    fn session_with_dbg(tag: &str) -> (PathBuf, String) {
        let ws = env(tag);
        let body = "fn c() {\n    let v = 1;\n    dbg!(v);\n}\n";
        write(&ws, "core/src/fix.rs", body);
        let session = format!("rev-apply-{tag}-{}", std::process::id());
        seed(&session, "core/src/fix.rs", "fn c() {}\n", body);
        (ws, session)
    }

    #[test]
    fn apply_fix_reports_three_way_split_that_sums_to_request_count() {
        let _g = gate();
        let (ws, session) = session_with_dbg("split");
        let report = crate::review::build_report(&json!({ "session": session })).unwrap();
        let dbg_id = report
            .issues
            .iter()
            .find(|i| i.rule == "dbg-println")
            .unwrap()
            .id
            .clone();
        let unwrap_id: Option<String> = None;

        let ids = vec![dbg_id.clone(), dbg_id.clone()]; // 含重复 id，也必须被交代
        let v = apply_fixes_in_root(
            &json!({ "session": session, "ids": ids, "dry_run": true }),
            Some(&ws),
        );
        assert_eq!(v["ok"], true, "{v}");
        let n = |k: &str| v[k].as_array().unwrap().len();
        assert_eq!(
            n("applied") + n("skipped") + n("failed"),
            ids.len(),
            "三分之和必须等于请求数: {v}"
        );
        assert_eq!(n("applied"), 1, "可应用的应当进 applied: {v}");
        assert_eq!(n("skipped"), 1, "重复 id 必须显式 skipped: {v}");
        assert!(v["skipped"][0]["reason"] == "duplicate-id", "{v}");
        assert!(unwrap_id.is_none());
    }

    #[test]
    fn apply_fix_dry_run_does_not_touch_disk() {
        let _g = gate();
        let (ws, session) = session_with_dbg("dry");
        let before = std::fs::read_to_string(ws.join("core/src/fix.rs")).unwrap();
        let report = crate::review::build_report(&json!({ "session": session })).unwrap();
        let id = report
            .issues
            .iter()
            .find(|i| i.rule == "dbg-println")
            .unwrap()
            .id
            .clone();

        let v = apply_fixes_in_root(
            &json!({ "session": session, "ids": [id], "dry_run": true }),
            Some(&ws),
        );
        assert_eq!(v["applied"].as_array().unwrap().len(), 1, "{v}");
        assert_eq!(v["dry_run"], true);
        let after = std::fs::read_to_string(ws.join("core/src/fix.rs")).unwrap();
        assert_eq!(before, after, "dry_run 绝不能写盘");
    }

    #[test]
    fn apply_fix_really_removes_the_debug_line_when_not_dry_run() {
        let _g = gate();
        let (ws, session) = session_with_dbg("real");
        let report = crate::review::build_report(&json!({ "session": session })).unwrap();
        let id = report
            .issues
            .iter()
            .find(|i| i.rule == "dbg-println")
            .unwrap()
            .id
            .clone();

        let v = apply_fixes_in_root(&json!({ "session": session, "ids": [id] }), Some(&ws));
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(v["applied"].as_array().unwrap().len(), 1, "{v}");
        let text = std::fs::read_to_string(ws.join("core/src/fix.rs")).unwrap();
        assert!(!text.contains("dbg!(v)"), "调试行应被删除: {text}");
        assert!(text.contains("let v = 1;"), "无关行必须保留: {text}");
    }

    #[test]
    fn apply_fix_skips_rule_without_mechanical_patch() {
        let _g = gate();
        let ws = env("nopatch");
        let body = "fn c() {\n    let v = x.unwrap();\n}\n";
        write(&ws, "core/src/np.rs", body);
        let session = format!("rev-apply-np-{}", std::process::id());
        seed(&session, "core/src/np.rs", "fn c() {}\n", body);
        let report = crate::review::build_report(&json!({ "session": session })).unwrap();
        let id = report
            .issues
            .iter()
            .find(|i| i.rule == "unwrap-in-lib")
            .unwrap()
            .id
            .clone();

        let v = apply_fixes_in_root(&json!({ "session": session, "ids": [id] }), Some(&ws));
        assert_eq!(v["ok"], true, "语义类失败不是 error: {v}");
        assert_eq!(v["applied"].as_array().unwrap().len(), 0);
        assert_eq!(v["skipped"][0]["reason"], "no-fix-patch", "{v}");
    }

    #[test]
    fn apply_fix_degrades_to_skip_when_patch_no_longer_applies() {
        let _g = gate();
        let ws = env("stale2");
        let body = "fn c() {\n    dbg!(1);\n}\n";
        write(&ws, "core/src/s.rs", body);
        let session = format!("rev-apply-stale-{}", std::process::id());
        seed(&session, "core/src/s.rs", "fn c() {}\n", body);
        // 报告生成后文件被改（模拟用户/Agent 又动了一次）
        let report = crate::review::build_report(&json!({ "session": session })).unwrap();
        let id = report
            .issues
            .iter()
            .find(|i| i.rule == "dbg-println")
            .unwrap()
            .id
            .clone();
        write(&ws, "core/src/s.rs", "fn c() {\n    // 全变了\n}\n");

        let v = apply_fixes_in_root(&json!({ "session": session, "ids": [id] }), Some(&ws));
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(v["applied"].as_array().unwrap().len(), 0, "{v}");
        assert_eq!(v["skipped"][0]["reason"], "patch-not-appliable", "{v}");
        let text = std::fs::read_to_string(ws.join("core/src/s.rs")).unwrap();
        assert_eq!(text, "fn c() {\n    // 全变了\n}\n", "跳过的补丁绝不能写盘");
    }

    // ── NOT_FOUND：整体失败 + 零写盘 ────────────────────────────────────

    #[test]
    fn unknown_id_is_not_found_and_writes_nothing() {
        let _g = gate();
        let (ws, session) = session_with_dbg("notfound");
        let before = std::fs::read_to_string(ws.join("core/src/fix.rs")).unwrap();
        let report = crate::review::build_report(&json!({ "session": session })).unwrap();
        let good = report
            .issues
            .iter()
            .find(|i| i.rule == "dbg-println")
            .unwrap()
            .id
            .clone();

        // 混合请求：一个合法 id + 一个不存在的 id → 整体 NOT_FOUND，合法的那条也不许被应用
        let v = apply_fixes_in_root(
            &json!({ "session": session.clone(), "ids": [good, "rev-9999"] }),
            Some(&ws),
        );
        assert_eq!(v["ok"], false, "{v}");
        assert_eq!(v["code"], "NOT_FOUND", "{v}");
        assert!(
            v.get("applied").is_none(),
            "整体失败时不该给出 applied: {v}"
        );
        let after = std::fs::read_to_string(ws.join("core/src/fix.rs")).unwrap();
        assert_eq!(before, after, "NOT_FOUND 必须零写盘");
    }

    #[test]
    fn missing_id_list_is_invalid_request() {
        let _g = gate();
        let (ws, session) = session_with_dbg("noids");
        let v = apply_fixes_in_root(&json!({ "session": session }), Some(&ws));
        assert_eq!(v["ok"], false);
        assert_eq!(v["code"], "INVALID_REQUEST");
        let bad = apply_fixes_in_root(&json!({ "session": session, "ids": [1, 2] }), Some(&ws));
        assert_eq!(bad["code"], "INVALID_REQUEST", "{bad}");
    }

    #[test]
    fn missing_session_is_invalid_request() {
        let _g = gate();
        let ws = env("nosess");
        let v = apply_fixes_in_root(&json!({ "ids": ["rev-0001"] }), Some(&ws));
        assert_eq!(v["ok"], false);
        assert_eq!(v["code"], "INVALID_REQUEST");
    }

    #[test]
    fn empty_id_list_is_ok_with_empty_split() {
        let _g = gate();
        let (ws, session) = session_with_dbg("emptyids");
        let v = apply_fixes_in_root(&json!({ "session": session, "ids": [] }), Some(&ws));
        assert_eq!(v["ok"], true, "{v}");
        assert_eq!(v["applied"].as_array().unwrap().len(), 0);
        assert_eq!(v["skipped"].as_array().unwrap().len(), 0);
        assert_eq!(v["failed"].as_array().unwrap().len(), 0);
    }

    // ── 工作区脏标记：真实 git 仓库里 before=false → after=true ──────────

    #[test]
    fn workspace_dirty_flips_after_a_real_apply() {
        let _g = gate();
        let ws = env("dirty");
        let body = "fn c() {\n    dbg!(1);\n}\n";
        write(&ws, "core/src/d.rs", body);
        // 真仓库 + 真提交：否则 `git status` 一开始就是脏的，测不出翻转
        for args in [
            vec!["init", "-q", "."],
            vec!["add", "core/src/d.rs"],
            vec![
                "-c",
                "user.name=marguerite-test",
                "-c",
                "user.email=test@example.invalid",
                "commit",
                "-q",
                "-m",
                "init",
            ],
        ] {
            let out = run_git(&ws, &args).expect("git 应可执行（本功能依赖 git）");
            assert!(
                out.status.success(),
                "git {:?} 失败：{}",
                args,
                String::from_utf8_lossy(&out.stderr)
            );
        }
        // 注意：`run_git` 设了 GIT_CEILING_DIRECTORIES=<ws>，它只挡「向上发现仓库」，
        // 不挡 cwd 自身就是仓库，故上面的 init 仍然生效。
        let (dirty_before, known) = workspace_dirty(&ws);
        assert!(known, "初始化后的仓库应被识别");
        assert!(!dirty_before, "刚提交完的工作区应是干净的");

        let session = format!("rev-dirty-{}", std::process::id());
        seed(&session, "core/src/d.rs", "fn c() {}\n", body);
        let report = crate::review::build_report(&json!({ "session": session })).unwrap();
        let id = report
            .issues
            .iter()
            .find(|i| i.rule == "dbg-println")
            .unwrap()
            .id
            .clone();
        let v = apply_fixes_in_root(&json!({ "session": session, "ids": [id] }), Some(&ws));
        assert_eq!(v["applied"].as_array().unwrap().len(), 1, "{v}");
        assert_eq!(v["workspace_dirty_before"], false, "{v}");
        assert_eq!(v["workspace_dirty_after"], true, "{v}");
    }

    #[test]
    fn line_at_reads_the_expected_line() {
        let _g = gate();
        let ws = env("lineat");
        write(&ws, "a/b.rs", "one\ntwo\nthree\n");
        assert_eq!(line_at(&ws, "a/b.rs", 2).as_deref(), Some("two"));
        assert!(line_at(&ws, "a/b.rs", 9).is_none());
        assert!(line_at(&ws, "a/missing.rs", 1).is_none());
    }
}
