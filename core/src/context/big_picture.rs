//! BIG-PICTURE：每个项目一份常驻记忆文件。
//!
//! 解决「换会话就失忆」：Agent 每会话先读现状总览再动手。
//!
//! 文件位置：`<项目根>/BIG-PICTURE.md`（仓库根，随 git 走、人类可直接编辑）。
//! 候选更新写在 `<项目根>/.marguerite/BIG-PICTURE.pending.md`，**绝不自动覆盖正式文件**；
//! 只有用户显式确认（`bigPicture.apply`）才原子替换。
//!
//! 纪律：
//!  · 读不到/不存在时返回**显式提示**，不返回空串静默跳过（规则等于从未生效）；
//!  · 写入一律 tmp + rename 原子替换 + 进程内串行锁；
//!  · 任何工作区写必须经调用方的 `safe_resolve` 路径校验，本模块只做文件层操作。

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// 正式文件名（项目根下）。
pub const BIG_PICTURE_FILE: &str = "BIG-PICTURE.md";
/// 候选更新文件名（`.marguerite/` 下）。
pub const BIG_PICTURE_PENDING_FILE: &str = "BIG-PICTURE.pending.md";
/// 单文件读取上限：32 KiB（四节内容必然超过 project_docs 的 8 KiB 档）。
pub const BIG_PICTURE_MAX_BYTES: usize = 32 * 1024;
/// 截断标记。
pub const TRUNCATED_MARK: &str = "…[已截断]";

/// 四节固定骨架（缺节即视为未初始化，不静默补造结论）。
pub const BIG_PICTURE_SKELETON: &str = "# BIG-PICTURE\n\n\
> 由 Marguerite 维护的项目现状总览。每会话开始自动读取；每会话结束按确认更新。\n\n\
## 产品是什么\n\n待补充\n\n\
## 每个功能做到哪\n\n待补充\n\n\
## 哪些没人用了\n\n待补充\n\n\
## 排队事项\n\n待补充\n";

/// 文件不存在时注入的显式提示（不返回空串）。
pub const NO_BIG_PICTURE_HINT: &str = "【项目现状总览 BIG-PICTURE（强制）】\n\
     本项目尚无 BIG-PICTURE.md，本轮结束必须创建（产品是什么 / 每个功能做到哪 / 哪些没人用了 / 排队事项）。";

/// 正式文件路径。
pub fn path(root: &Path) -> PathBuf {
    root.join(BIG_PICTURE_FILE)
}

/// 候选更新文件路径。
pub fn pending_path(root: &Path) -> PathBuf {
    root.join(".marguerite").join(BIG_PICTURE_PENDING_FILE)
}

/// 进程内串行锁：读写同一项目根时避免并发写坏文件。
fn write_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

/// 按字节截断到 UTF-8 字符边界并标注。
fn truncate_utf8(raw: &str, limit: usize) -> (String, bool) {
    if raw.len() <= limit {
        return (raw.to_string(), false);
    }
    let mut end = limit;
    while end > 0 && !raw.is_char_boundary(end) {
        end -= 1;
    }
    (format!("{}{}", &raw[..end], TRUNCATED_MARK), true)
}

/// 读取注入块。
///
/// 返回 `(块, 是否截断, 是否存在)`；文件不存在时块为 [`NO_BIG_PICTURE_HINT`]，
/// 调用方据此提示创建，**不得**当作「没有内容」静默跳过。
pub fn read_block(root: &Path) -> (String, bool, bool) {
    let file = path(root);
    let Ok(raw) = std::fs::read_to_string(&file) else {
        return (NO_BIG_PICTURE_HINT.to_string(), false, false);
    };
    if raw.trim().is_empty() {
        return (NO_BIG_PICTURE_HINT.to_string(), false, false);
    }
    let (body, truncated) = truncate_utf8(&raw, BIG_PICTURE_MAX_BYTES);
    let block = format!(
        "【项目现状总览 BIG-PICTURE（强制）】\n\
         本次任务必须先按这份总览理解项目现状：产品是什么、每个功能做到哪、哪些没人用了、排队事项是什么。\n\
         不要重复已完成的工作；与你的计划冲突时以总览为准。\n\n### {}\n{}",
        file.display(),
        body
    );
    (block, truncated, true)
}

/// 原子写：tmp + rename，父目录自动创建。
fn write_atomic(target: &Path, content: &str) -> io::Result<()> {
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = target.with_extension("tmp");
    std::fs::write(&tmp, content)?;
    std::fs::rename(&tmp, target)?;
    Ok(())
}

/// 写候选更新（**不触碰正式文件**）。
pub fn write_pending(root: &Path, proposal: &str) -> io::Result<()> {
    let _guard = write_lock().lock().unwrap_or_else(|e| e.into_inner());
    let target = pending_path(root);
    let body = format!(
        "# BIG-PICTURE 候选更新\n\n> 由 Marguerite 在回合结束生成；用户确认前不会覆盖正式文件。\n\n{proposal}\n"
    );
    write_atomic(&target, &body)
}

/// 用户确认后把候选原子覆盖到正式文件。
///
/// 返回 `Ok(true)` 表示确实应用了候选；`Ok(false)` 表示没有候选可应用。
pub fn apply_pending(root: &Path) -> io::Result<bool> {
    let _guard = write_lock().lock().unwrap_or_else(|e| e.into_inner());
    let pending = pending_path(root);
    let Ok(raw) = std::fs::read_to_string(&pending) else {
        return Ok(false);
    };
    if raw.trim().is_empty() {
        return Ok(false);
    }
    write_atomic(&path(root), &raw)?;
    let _ = std::fs::remove_file(&pending);
    Ok(true)
}

/// 正式文件不存在时创建骨架（已存在时不动）。返回 `true` 表示本次新建。
pub fn ensure_skeleton(root: &Path) -> io::Result<bool> {
    let _guard = write_lock().lock().unwrap_or_else(|e| e.into_inner());
    let target = path(root);
    if target.exists() {
        return Ok(false);
    }
    write_atomic(&target, BIG_PICTURE_SKELETON)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!("marguerite-big-picture-{tag}"));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).expect("create temp root");
        base
    }

    #[test]
    fn missing_file_returns_explicit_hint_not_empty() {
        let root = temp_root("missing");
        let (block, truncated, exists) = read_block(&root);
        assert!(!exists);
        assert!(!truncated);
        assert!(!block.is_empty(), "缺失时必须给显式提示，不能静默跳过");
        assert!(block.contains("BIG-PICTURE"));
    }

    #[test]
    fn read_block_marks_truncation() {
        let root = temp_root("truncate");
        let body = "x".repeat(BIG_PICTURE_MAX_BYTES + 64);
        std::fs::write(path(&root), body).expect("write");
        let (block, truncated, exists) = read_block(&root);
        assert!(exists);
        assert!(truncated);
        assert!(block.contains(TRUNCATED_MARK));
    }

    #[test]
    fn pending_never_touches_official_file() {
        let root = temp_root("pending");
        assert!(ensure_skeleton(&root).expect("skeleton"));
        let before = std::fs::read_to_string(path(&root)).expect("read official");
        write_pending(&root, "## 产品是什么\n\n新内容").expect("write pending");
        let after = std::fs::read_to_string(path(&root)).expect("read official again");
        assert_eq!(before, after, "写候选不得改动正式文件");
        assert!(pending_path(&root).exists());
    }

    #[test]
    fn apply_pending_replaces_official_and_clears_pending() {
        let root = temp_root("apply");
        ensure_skeleton(&root).expect("skeleton");
        write_pending(&root, "## 产品是什么\n\n已确认内容").expect("write pending");
        assert!(apply_pending(&root).expect("apply"));
        let official = std::fs::read_to_string(path(&root)).expect("read official");
        assert!(official.contains("已确认内容"));
        assert!(!pending_path(&root).exists(), "应用后候选必须消失");
        assert!(
            !apply_pending(&root).expect("second apply"),
            "没有候选时返回 false"
        );
    }

    #[test]
    fn skeleton_has_four_sections() {
        for section in ["产品是什么", "每个功能做到哪", "哪些没人用了", "排队事项"]
        {
            assert!(
                BIG_PICTURE_SKELETON.contains(section),
                "骨架缺节：{section}"
            );
        }
    }
}
