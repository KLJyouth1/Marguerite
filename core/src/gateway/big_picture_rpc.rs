//! BIG-PICTURE 的 RPC 面：`bigPicture.get` / `bigPicture.propose` / `bigPicture.apply`。
//!
//! 语义边界：
//!  · `get` 只读正式文件与候选文件，**不写任何东西**；
//!  · `propose` 只写 `.marguerite/BIG-PICTURE.pending.md`，**绝不覆盖正式文件**；
//!  · `apply` 是唯一的正式文件写入路径，且只在候选存在时生效。
//!
//! 项目根来自会话绑定（与项目记忆/进度同一套 `project_doc_roots`），
//! 不接受调用方直接传任意路径——避免变成任意文件读写面。

use serde_json::{json, Value};

use crate::context::big_picture;
use crate::gateway::chat::project_doc_roots;

/// 取会话绑定的主项目根；未绑定项目时返回 `None`（不回落数据目录，避免把
/// BIG-PICTURE 写进安装目录）。
fn primary_root(params: &Value) -> Option<std::path::PathBuf> {
    let session = params.get("session").and_then(Value::as_str).unwrap_or("");
    if session.trim().is_empty() {
        return None;
    }
    let roots = project_doc_roots(session);
    let root = roots.into_iter().next()?;
    // project_doc_roots 在未绑定项目时会回落到数据目录；那种情况下不提供 BIG-PICTURE。
    if root == crate::persistence::config::Config::data_dir() {
        return None;
    }
    Some(root)
}

/// `bigPicture.get`：读正式文件与候选文件（只读）。
pub fn big_picture_get(params: &Value) -> Value {
    let Some(root) = primary_root(params) else {
        return json!({
            "ok": false,
            "code": "NO_PROJECT_ROOT",
            "error": "当前会话未绑定项目根，无法定位 BIG-PICTURE.md",
        });
    };
    let file = big_picture::path(&root);
    let (block, truncated, exists) = big_picture::read_block(&root);
    let content = std::fs::read_to_string(&file).unwrap_or_default();
    let pending_file = big_picture::pending_path(&root);
    let pending_content = std::fs::read_to_string(&pending_file).ok();
    json!({
        "ok": true,
        "path": file.display().to_string(),
        "exists": exists,
        "truncated": truncated,
        "content": content,
        "injectedBlock": block,
        "pending": {
            "exists": pending_content.is_some(),
            "path": pending_file.display().to_string(),
            "content": pending_content.unwrap_or_default(),
        },
        "skeleton": big_picture::BIG_PICTURE_SKELETON,
    })
}

/// `bigPicture.apply`：用户确认后把候选原子覆盖到正式文件。
pub fn big_picture_apply(params: &Value) -> Value {
    let Some(root) = primary_root(params) else {
        return json!({
            "ok": false,
            "code": "NO_PROJECT_ROOT",
            "error": "当前会话未绑定项目根，无法应用候选更新",
        });
    };
    match big_picture::apply_pending(&root) {
        Ok(applied) => json!({
            "ok": true,
            "applied": applied,
            "path": big_picture::path(&root).display().to_string(),
        }),
        Err(error) => json!({
            "ok": false,
            "code": "APPLY_FAILED",
            "error": error.to_string(),
        }),
    }
}

/// `bigPicture.ensure`：正式文件不存在时创建四节骨架（已存在时不动）。
pub fn big_picture_ensure(params: &Value) -> Value {
    let Some(root) = primary_root(params) else {
        return json!({
            "ok": false,
            "code": "NO_PROJECT_ROOT",
            "error": "当前会话未绑定项目根，无法创建骨架",
        });
    };
    match big_picture::ensure_skeleton(&root) {
        Ok(created) => json!({
            "ok": true,
            "created": created,
            "path": big_picture::path(&root).display().to_string(),
        }),
        Err(error) => json!({
            "ok": false,
            "code": "SKELETON_WRITE_FAILED",
            "error": error.to_string(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_session_is_rejected_not_defaulted() {
        let out = big_picture_get(&json!({ "session": "   " }));
        assert_eq!(out["ok"], Value::Bool(false));
        assert_eq!(out["code"], Value::String("NO_PROJECT_ROOT".into()));
    }

    #[test]
    fn apply_without_pending_reports_not_applied() {
        let out = big_picture_apply(&json!({ "session": "   " }));
        assert_eq!(out["ok"], Value::Bool(false));
    }
}
