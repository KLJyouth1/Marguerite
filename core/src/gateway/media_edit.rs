//! 对话式剪辑 RPC：`media.edit.state` / `media.edit.rollback`。
//!
//! 数据源是工作区里的 `.marguerite/media-edit/<project>/project.json`（由
//! `tools::media_edit` 在每次计划/渲染/修改/回退时写入）。这里不另存一份状态，
//! 也不从模型文本推断「改了什么」——前端看到的版本/耗时/SHA 全部来自那份项目文件
//! 与真实产物。
//!
//! 回退是**真实操作**：优先复用分段缓存 `concat -c copy`；缓存缺失时才重渲。
//! 它不会假装「删掉版本」——回退本身产生一个新版本，版本链保持可审计。

use serde_json::{json, Value};

use crate::tools::fs_path::RootSet;
use crate::tools::media::SystemMediaRunner;
use crate::tools::media_edit as engine;

fn workspace_from(params: &Value) -> RootSet {
    let explicit = params
        .get("projectPath")
        .or_else(|| params.get("workspace"))
        .or_else(|| params.get("root"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let ws = crate::workspace::resolve_for_session(explicit);
    RootSet::new(ws.roots().to_vec())
}

fn string_param<'a>(params: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .find_map(|k| params.get(*k).and_then(Value::as_str))
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

/// `media.edit.state`：按 projectId 或 sessionKey 返回项目（含计划/版本/渲染证据）。
///
/// 没有项目时返回 `{ok:true, project:null}`——前端据此**隐藏面板**，不渲染空壳。
pub fn state(params: &Value) -> Value {
    let workspace = workspace_from(params);
    let project_id = string_param(params, &["projectId", "project_id", "project"]);
    let session = string_param(params, &["sessionKey", "session_key", "session"]);
    engine::rpc_state(project_id, session, &workspace)
}

fn rollback_version(params: &Value) -> Result<u32, &'static str> {
    let version = params
        .get("version")
        .and_then(Value::as_u64)
        .or_else(|| {
            params
                .get("version")
                .and_then(Value::as_str)
                .and_then(|s| s.trim().parse::<u64>().ok())
        })
        .filter(|version| *version > 0)
        .ok_or("缺少 version（要回退到哪一版，从 1 起）")?;
    u32::try_from(version).map_err(|_| "version 超出支持的 u32 范围")
}

/// `media.edit.rollback`：回退到指定版本，并产出**新版本**（不删除历史）。
pub fn rollback(params: &Value) -> Value {
    let workspace = workspace_from(params);
    let project_id = match string_param(params, &["projectId", "project_id", "project"]) {
        Some(v) => v,
        None => {
            return json!({
                "ok": false,
                "code": "EDIT_INVALID_PARAMS",
                "error": "缺少 projectId",
            })
        }
    };
    let version = match rollback_version(params) {
        Ok(version) => version,
        Err(error) => {
            return json!({
                "ok": false,
                "code": "EDIT_INVALID_PARAMS",
                "error": error,
            })
        }
    };
    let runner = SystemMediaRunner;
    engine::rpc_rollback(project_id, version, &workspace, &runner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rollback_version_rejects_u32_overflow_instead_of_truncating() {
        let overflow = u64::from(u32::MAX) + 1;
        assert_eq!(
            rollback_version(&json!({ "version": overflow })),
            Err("version 超出支持的 u32 范围")
        );
        assert_eq!(
            rollback_version(&json!({ "version": overflow.to_string() })),
            Err("version 超出支持的 u32 范围")
        );
        assert_eq!(
            rollback_version(&json!({ "version": u32::MAX })),
            Ok(u32::MAX)
        );
    }
}
