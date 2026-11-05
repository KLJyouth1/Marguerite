//! 每个 bot 的独立工作目录：`data_dir/workspaces/<bot>`。
//!
//! 与 `workspaces.create` 共用同一个根目录约定（`data_dir/workspaces`），但这里
//! 的目录名来自 **bot id**，因此必须先做白名单校验，再复用
//! [`crate::tools::fs_path::safe_resolve`] 做组件级逃逸检查：
//! - 校验层挡掉 `../`、路径分隔符、盘符/ADS 的 `:`、控制字符、Windows 保留名；
//! - 解析层挡掉「已存在软链指向根外」与绝对路径逃逸。
//!
//! 两层都必要：只做字符串替换会漏掉软链，只做 canonicalize 会让 `../b` 在
//! 目录尚未创建时先落到根外再被静默忽略。

use std::path::{Path, PathBuf};

use crate::persistence::config::Config;

/// bot 工作区的公共根：`<data_dir>/workspaces`。
pub fn bot_workspace_root() -> PathBuf {
    Config::data_dir().join("workspaces")
}

/// bot id 白名单校验。
///
/// 允许：Unicode 字母数字、`-`、`_`；长度 ≤ 64 字符。
/// 拒绝：空串、路径分隔符、`:`（Windows 盘符/ADS）、控制字符、`.` 开头或包含 `.`、
/// Windows 设备保留名（`CON`/`PRN`/`AUX`/`NUL`/`COM1..9`/`LPT1..9`）。
///
/// 拒绝 `.` 是刻意的：`.`/`..` 是路径穿越的语法基元，bot id 没有合法理由包含它。
pub fn validate_bot_id(agent_id: &str) -> Result<(), String> {
    let id = agent_id.trim();
    if id.is_empty() {
        return Err("bot id 不可为空".to_string());
    }
    if id.chars().count() > 64 {
        return Err("bot id 超过 64 字符".to_string());
    }
    if id.starts_with('.') {
        return Err("bot id 不得以 . 开头（路径穿越基元）".to_string());
    }
    for ch in id.chars() {
        if ch == '/' || ch == '\\' || ch == ':' || ch.is_control() {
            return Err(format!("bot id 含非法字符 {ch:?}"));
        }
        if !(ch.is_alphanumeric() || ch == '-' || ch == '_') {
            return Err(format!("bot id 含非法字符 {ch:?}"));
        }
    }
    let upper = id.to_ascii_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"];
    let is_reserved = reserved.contains(&upper.as_str())
        || ((upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.get(3..).is_some_and(|n| {
                n.len() == 1 && matches!(n, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9")
            }));
    if is_reserved {
        return Err(format!("bot id {id:?} 是 Windows 设备保留名"));
    }
    Ok(())
}

/// 在指定根目录下确保 bot 工作目录存在并返回其绝对路径（可测试的纯路径版本）。
///
/// 创建后再 canonicalize 并复核「仍在根内」：防止根内预先埋一个指向根外的软链。
pub fn ensure_bot_workspace_at(root: &Path, agent_id: &str) -> Result<PathBuf, String> {
    validate_bot_id(agent_id)?;
    std::fs::create_dir_all(root)
        .map_err(|e| format!("创建 bot 工作区根失败({}): {e}", root.display()))?;
    let dir = root.join(agent_id.trim());
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("创建 bot 工作区失败({}): {e}", dir.display()))?;
    let root_can = std::fs::canonicalize(root).map_err(|e| e.to_string())?;
    let dir_can = std::fs::canonicalize(&dir).map_err(|e| e.to_string())?;
    if !crate::tools::fs_path::is_within(&root_can, &dir_can) {
        return Err(format!(
            "bot 工作区逃逸出根目录（{} 不在 {} 内）",
            dir_can.display(),
            root_can.display()
        ));
    }
    Ok(dir_can)
}

/// 确保 bot 的工作目录存在并返回其绝对路径（生产入口，根 = [`bot_workspace_root`]）。
pub fn ensure_bot_workspace(agent_id: &str) -> Result<PathBuf, String> {
    ensure_bot_workspace_at(&bot_workspace_root(), agent_id)
}

/// 在指定根下把相对路径解析到 bot 工作区；任何逃逸（`..`/绝对路径/软链）都返回 Err。
pub fn resolve_in_bot_workspace_at(
    root: &Path,
    agent_id: &str,
    rel: &str,
) -> Result<PathBuf, String> {
    let bot_root = ensure_bot_workspace_at(root, agent_id)?;
    crate::tools::fs_path::safe_resolve(&bot_root, rel).map_err(|e| e.to_string())
}

/// 把相对路径解析到某个 bot 的工作区内（生产入口）。
pub fn resolve_in_bot_workspace(agent_id: &str, rel: &str) -> Result<PathBuf, String> {
    resolve_in_bot_workspace_at(&bot_workspace_root(), agent_id, rel)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn isolated_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mgt_bot_ws_{tag}_{}_{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn ids_with_traversal_are_rejected() {
        for bad in [
            "../b", "a/b", "a\\b", "..", ".", "", "C:\\x", "CON", "com1", "a:b",
        ] {
            assert!(
                validate_bot_id(bad).is_err(),
                "{bad:?} 必须被拒绝（路径穿越/设备名）"
            );
        }
        for good in ["main", "code-engineer", "bot_01", "研究助手"] {
            assert!(validate_bot_id(good).is_ok(), "{good:?} 应通过白名单");
        }
    }

    #[test]
    fn each_bot_gets_an_isolated_directory() {
        let root = isolated_root("isolated");
        let a = ensure_bot_workspace_at(&root, "bot-a").expect("bot-a 工作区");
        let b = ensure_bot_workspace_at(&root, "bot-b").expect("bot-b 工作区");
        assert!(a.exists() && b.exists());
        assert_ne!(a, b, "不同 bot 不得共用同一目录");
        assert!(a.ends_with("bot-a") && b.ends_with("bot-b"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn traversal_out_of_bot_workspace_is_rejected() {
        let root = isolated_root("traversal");
        let a = ensure_bot_workspace_at(&root, "bot-a").expect("bot-a 工作区");
        let b = ensure_bot_workspace_at(&root, "bot-b").expect("bot-b 工作区");
        assert!(resolve_in_bot_workspace_at(&root, "bot-a", "notes/a.md").is_ok());
        for escape in [
            "../bot-b/steal.txt",
            "sub/../../bot-b/steal.txt",
            "..",
            "C:\\Windows\\x.txt",
        ] {
            let err = resolve_in_bot_workspace_at(&root, "bot-a", escape)
                .expect_err("逃逸路径必须被拒绝");
            assert!(!err.is_empty(), "{escape} 的错误必须可读");
        }
        // 落盘验证：A 目录没有越界文件，B 目录也没有被写入。
        assert!(!a.join("steal.txt").exists());
        assert!(!b.join("steal.txt").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}
