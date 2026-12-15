//! 越界路径守卫：命令文本中的路径字面量必须落在白名单根内。
//!
//! # 这是哪一层护栏
//!
//! 现有执行链只有「进程 cwd 限定工作区」——命令本身仍可写 `..\..\outside.txt`、
//! `D:\elsewhere\x` 或先 `cd` 再写。本模块在 **spawn 之前** 解析命令文本里的路径
//! 字面量并逐项判定，补齐「越界写拒绝」这一层。
//!
//! # 真实强度（诚实边界）
//!
//! 能拒绝的：
//! - 相对路径逃逸（`..` / `.\..` / `sub\..\..`）；
//! - 盘符跳转（`D:\x`、盘符相对 `C:foo`）；
//! - UNC / 根相对路径（`\\server\share`、`\Windows\x`）；
//! - 符号链接 / 目录联接跳转（用「最长已存在祖先」`canonicalize` 解析，
//!   `ws\link\out.txt` 中 `link` 指向工作区外时会解析到外部真实路径）。
//!
//! **不能保证的**：
//! - 运行期动态拼出的路径（`$env:TEMP\x`、变量拼接、脚本内部计算）；
//! - 通过其他进程/服务间接写入的外部路径。
//!
//! 因此它是「进程级受限执行」，**不是**内核/容器隔离；能力报告里
//! `isolated=false` 必须如实反映这一点。

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};

/// cwd 必须在任一允许根内；返回规范化后的绝对路径。
pub fn ensure_cwd(cwd: &Path, roots: &[PathBuf]) -> Result<PathBuf, String> {
    let canonical = std::fs::canonicalize(cwd)
        .map_err(|e| format!("工作目录不存在或不可访问：{}（{e}）", cwd.display()))?;
    let canonical_roots = canonical_roots(roots);
    if !within_any(&canonical, &canonical_roots) {
        return Err(format!(
            "工作目录越界：{} 不在允许根内（roots={:?}）",
            canonical.display(),
            canonical_roots
        ));
    }
    Ok(canonical)
}

/// 扫描命令文本中的路径字面量；任一越界即返回拒绝原因。
///
/// 注意：这是静态文本判定。带 `%` / `$` / 反引号的动态路径按 fail-closed 拒绝，
/// 因为无法静态证明它最终落在工作区内。
pub fn check_command(command: &str, cwd: &Path, roots: &[PathBuf]) -> Result<(), String> {
    let canonical_cwd = std::fs::canonicalize(cwd)
        .map_err(|e| format!("cwd 不可规范化：{}（{e}）", cwd.display()))?;
    let canonical_roots = canonical_roots(roots);
    if !within_any(&canonical_cwd, &canonical_roots) {
        return Err(format!("cwd 越界：{}", canonical_cwd.display()));
    }

    for token in tokenize(command) {
        let Some(raw) = extract_path_candidate(&token) else {
            continue;
        };
        if raw.trim().is_empty() {
            continue;
        }
        // URL 不是文件系统路径（且 curl/wget 另由 CommandGuard 拦截）。
        if raw.contains("://") {
            continue;
        }
        // 动态构造路径：静态判定不可证明，fail-closed。
        if raw.contains('%') || raw.contains('$') || raw.contains('`') {
            return Err(format!(
                "拒绝动态路径字面量 `{raw}`：无法静态证明它落在工作区内"
            ));
        }

        let resolved = resolve_token(&raw, &canonical_cwd)?;
        if !within_any(&resolved, &canonical_roots) {
            return Err(format!(
                "路径越界拒绝：`{raw}` → {} 不在允许根内（roots={:?}）",
                resolved.display(),
                canonical_roots
            ));
        }
    }
    Ok(())
}

/// 路径是否位于任一根内（组件级前缀，Windows 大小写不敏感）。
pub fn within_any(path: &Path, roots: &[PathBuf]) -> bool {
    roots
        .iter()
        .any(|root| crate::sandbox::policy::path_is_within(path, root))
}

/// 规范化所有根（失败时退回词法路径，不因此放宽判定）。
pub fn canonical_roots(roots: &[PathBuf]) -> Vec<PathBuf> {
    roots
        .iter()
        .map(|r| {
            std::fs::canonicalize(r)
                .map(|p| canonicalize_best_effort(&p))
                .unwrap_or_else(|_| canonicalize_best_effort(r))
        })
        .collect()
}

/// 把命令文本拆成 token（尊重单/双引号；不处理 cmd 的 `^` 转义）。
pub fn tokenize(command: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    for ch in command.chars() {
        match quote {
            Some(q) => {
                if ch == q {
                    quote = None;
                } else {
                    cur.push(ch);
                }
                started = true;
            }
            None => match ch {
                '"' | '\'' => {
                    quote = Some(ch);
                    started = true;
                }
                c if c.is_whitespace() => {
                    if started || !cur.is_empty() {
                        out.push(std::mem::take(&mut cur));
                        started = false;
                    }
                }
                c => {
                    cur.push(c);
                    started = true;
                }
            },
        }
    }
    if started || !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// 从一个 token 中取出可能代表文件路径的部分；不是路径则返回 `None`。
fn extract_path_candidate(token: &str) -> Option<String> {
    let mut t = token.trim();
    // 重定向符号可能粘连：`>out.txt`、`>>C:\x`、`<in.txt`、`2>err.txt`、`2>&1`。
    t = strip_redirect_prefix(t);
    // 选项赋值：`--output=out\x`、`-o=...`。
    if let Some((head, value)) = t.split_once('=') {
        if head.starts_with('-') && !value.trim().is_empty() {
            t = value.trim();
        }
    }
    // shell 分隔符（`;`、`)` 等）可能粘连在尾部。
    t = t.trim_end_matches([';', ',']);
    if t.is_empty() {
        return None;
    }
    // 纯选项/旗标不是路径（但 `C:` 这种盘符要保留判定）。
    if t.starts_with('-') && !t[1..].contains(['/', '\\']) {
        return None;
    }
    let has_sep = t.contains('/') || t.contains('\\');
    let is_dot = t == "." || t == "..";
    let drive_like = is_drive_prefixed(t);
    let root_relative = t.starts_with('\\') || t.starts_with('/');
    if has_sep || is_dot || drive_like || root_relative {
        // Windows 上 `/C`、`/L`、`/S`、`/A:D` 这类是命令开关，不是路径。
        // 判据刻意收紧（≤4 字节、只含字母数字/冒号/问号），避免把 `/Windows`
        // 这种根相对路径误当开关放行。
        #[cfg(windows)]
        if looks_like_windows_switch(t) {
            return None;
        }
        // URL（`http://…`）由 `check_command` 的 `://` 判定跳过，这里照常返回候选。
        return Some(t.to_string());
    }
    None
}

/// 去掉重定向前缀：`>x` / `>>x` / `<x` / `2>x` / `2>&1`。
fn strip_redirect_prefix(token: &str) -> &str {
    let mut s = token;
    loop {
        let bytes = s.as_bytes();
        let mut i = 0;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i < bytes.len() && (bytes[i] == b'>' || bytes[i] == b'<') {
            s = &s[i + 1..];
            if let Some(rest) = s.strip_prefix('&') {
                s = rest;
            }
            continue;
        }
        break;
    }
    s
}

/// Windows 命令开关形态（`/C`、`/L`、`/A:D`），不是文件路径。
#[cfg(windows)]
fn looks_like_windows_switch(token: &str) -> bool {
    let Some(rest) = token.strip_prefix('/') else {
        return false;
    };
    !rest.is_empty()
        && rest.len() <= 4
        && rest
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == ':' || c == '?')
}

/// Windows 盘符前缀（`C:` / `C:\` / `C:/`）；Unix 上恒 false。
fn is_drive_prefixed(s: &str) -> bool {
    #[cfg(windows)]
    {
        let bytes = s.as_bytes();
        bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':'
    }
    #[cfg(not(windows))]
    {
        let _ = s;
        false
    }
}

/// 把路径字面量解析成绝对路径（词法归一 + 最长已存在祖先 canonicalize）。
fn resolve_token(raw: &str, cwd: &Path) -> Result<PathBuf, String> {
    let p = Path::new(raw);

    // 盘符相对路径（`C:foo`）语义依赖每个进程的「当前盘目录」，无法静态判定 → 拒绝。
    #[cfg(windows)]
    if is_drive_prefixed(raw) && !raw[2..].starts_with(['\\', '/']) && raw.len() > 2 {
        return Err(format!(
            "拒绝盘符相对路径 `{raw}`：其解析依赖进程的当前盘目录，无法静态证明落在工作区内"
        ));
    }

    let joined = if p.is_absolute() || p.has_root() {
        p.to_path_buf()
    } else {
        cwd.join(p)
    };
    let lexical = lexical_normalize(&joined);
    // 最长已存在祖先 canonicalize：解析符号链接 / 目录联接；不存在部分按词法拼接。
    Ok(canonicalize_best_effort(&lexical))
}

/// 词法归一：消解 `.` / `..`，保留盘符与根。
pub fn lexical_normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Prefix(p) => out.push(p.as_os_str()),
            Component::RootDir => out.push(std::path::MAIN_SEPARATOR.to_string()),
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(n) => out.push(n),
        }
    }
    out
}

/// 最长已存在祖先 `canonicalize` 后拼回不存在的尾部。
///
/// 为什么不用对整条路径 `canonicalize`：目标文件通常尚不存在（写操作之前），
/// 但它的父目录/符号链接已经存在——只有解析这一段才能发现「链接指向工作区外」。
pub fn canonicalize_best_effort(path: &Path) -> PathBuf {
    let mut suffix: Vec<OsString> = Vec::new();
    let mut current = path.to_path_buf();
    loop {
        if let Ok(canonical) = std::fs::canonicalize(&current) {
            let mut out = canonical;
            for part in suffix.iter().rev() {
                out.push(part);
            }
            return out;
        }
        let Some(name) = current.file_name().map(|n| n.to_os_string()) else {
            return path.to_path_buf();
        };
        suffix.push(name);
        let Some(parent) = current.parent() else {
            return path.to_path_buf();
        };
        current = parent.to_path_buf();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("mgt-pathguard-{tag}-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&p).unwrap();
        std::fs::canonicalize(p).unwrap()
    }

    #[test]
    fn lexical_normalize_collapses_dotdot() {
        let p = Path::new("C:\\ws\\sub\\..\\..\\outside.txt");
        assert!(lexical_normalize(p).ends_with("outside.txt"));
        let p2 = Path::new("/ws/sub/../../outside.txt");
        assert_eq!(lexical_normalize(p2), PathBuf::from("/outside.txt"));
    }

    #[test]
    fn tokenizer_respects_quotes() {
        let toks = tokenize(r#"copy "a b.txt" C:\dst\x.txt"#);
        assert_eq!(toks, vec!["copy", "a b.txt", "C:\\dst\\x.txt"]);
    }

    #[test]
    fn relative_escape_is_rejected() {
        let ws = temp_root("rel");
        let sub = ws.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        let root = ws.clone();
        // `sub\..\outside.txt` 实际落在工作区内（= ws/outside.txt），必须放行——
        // 守卫按解析后的真实落点判定，不做「见 .. 就拒」的粗暴匹配。
        check_command(
            r"echo hi > ..\outside.txt",
            &sub,
            std::slice::from_ref(&root),
        )
        .expect("sub\\.. 仍落在工作区内，应放行");
        // 两级 `..` 才真正逃出工作区。
        let err = check_command(
            r"echo hi > ..\..\outside.txt",
            &sub,
            std::slice::from_ref(&root),
        )
        .unwrap_err();
        assert!(err.contains("越界"), "{err}");
        // `2>` 这类 fd 重定向前缀必须剥掉后再判定。
        let err_fd = check_command(
            r"echo hi 2>..\..\outside.txt",
            &sub,
            std::slice::from_ref(&root),
        )
        .unwrap_err();
        assert!(err_fd.contains("越界"), "{err_fd}");
        let err2 = check_command("echo hi > ../../outside.txt", &sub, &[root]).unwrap_err();
        assert!(err2.contains("越界"), "{err2}");
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn in_workspace_relative_paths_pass() {
        let ws = temp_root("ok");
        let sub = ws.join("sub");
        std::fs::create_dir_all(&sub).unwrap();
        for cmd in [
            r"echo hi > out.txt",
            r"echo hi > sub\inner.txt",
            r"echo hi > .\out.txt",
        ] {
            check_command(cmd, &ws, std::slice::from_ref(&ws)).unwrap_or_else(|e| {
                panic!("应放行 {cmd}: {e}");
            });
        }
        // 括号里的绝对路径落在工作区内也必须放行。
        let inside = ws.join("inside.txt");
        check_command(
            &format!(r#"echo hi > "{}""#, inside.display()),
            &sub,
            std::slice::from_ref(&ws),
        )
        .expect("工作区内绝对路径应放行");
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[cfg(windows)]
    #[test]
    fn drive_jump_is_rejected() {
        let ws = temp_root("drive");
        let other_drive = if ws.to_string_lossy().to_ascii_lowercase().starts_with("c:") {
            "D:\\marguerite-escape.txt"
        } else {
            "C:\\marguerite-escape.txt"
        };
        let err = check_command(
            &format!("echo hi > {other_drive}"),
            &ws,
            std::slice::from_ref(&ws),
        )
        .unwrap_err();
        assert!(err.contains("越界"), "{err}");

        // 盘符相对 `C:foo` 依赖进程当前盘目录 → 拒绝。
        let err2 = check_command("echo hi > C:foo", &ws, std::slice::from_ref(&ws)).unwrap_err();
        assert!(err2.contains("盘符相对"), "{err2}");
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[cfg(windows)]
    #[test]
    fn junction_escape_is_rejected() {
        use crate::proc::SilentCommand;
        let ws = temp_root("junction");
        let outside = temp_root("junction-outside");
        let link = ws.join("link");
        let status = std::process::Command::new("cmd")
            .silent()
            .args([
                "/C",
                "mklink",
                "/J",
                &link.to_string_lossy(),
                &outside.to_string_lossy(),
            ])
            .status()
            .expect("mklink /J 应能启动");
        assert!(status.success(), "无法创建目录联接，测试前提不成立");
        let cmd = r"echo hi > link\escape.txt";
        let err = check_command(cmd, &ws, std::slice::from_ref(&ws)).unwrap_err();
        assert!(err.contains("越界"), "目录联接跳转必须被拒绝: {err}");
        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[cfg(unix)]
    #[test]
    fn symlink_escape_is_rejected() {
        let ws = temp_root("symlink");
        let outside = temp_root("symlink-outside");
        std::os::unix::fs::symlink(&outside, ws.join("link")).unwrap();
        let err =
            check_command("echo hi > link/escape.txt", &ws, std::slice::from_ref(&ws)).unwrap_err();
        assert!(err.contains("越界"), "{err}");
        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_dir_all(&outside);
    }

    #[test]
    fn dynamic_paths_fail_closed() {
        let ws = temp_root("dyn");
        let err =
            check_command(r"echo hi > %TEMP%\x.txt", &ws, std::slice::from_ref(&ws)).unwrap_err();
        assert!(err.contains("动态路径"), "{err}");
        let _ = std::fs::remove_dir_all(&ws);
    }

    #[test]
    fn cwd_outside_root_is_rejected() {
        let ws = temp_root("cwd-in");
        let outside = temp_root("cwd-out");
        let err = ensure_cwd(&outside, std::slice::from_ref(&ws)).unwrap_err();
        assert!(err.contains("越界"), "{err}");
        let _ = std::fs::remove_dir_all(&ws);
        let _ = std::fs::remove_dir_all(&outside);
    }
}
