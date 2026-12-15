//! `session.persona.*`：读取、锁定/调维、清除会话级动态人格覆盖。
//!
//! 这些方法只操作人格偏好；不修改思考档位、模式、工作区或其他会话设置。

use serde_json::{json, Value};

use crate::gateway::protocol::RpcError;
use crate::persona::dynamic::{PersonaDimensions, PersonaOverride};
use crate::session::persona_prefs::{PersonaPrefsError, SessionPersonaPrefs};

fn invalid(message: impl Into<String>) -> RpcError {
    RpcError::new("INVALID_REQUEST", message)
}

fn prefs_error(error: PersonaPrefsError) -> RpcError {
    match error {
        PersonaPrefsError::Invalid(error) => invalid(error.to_string()),
        PersonaPrefsError::Corrupt { .. } => {
            RpcError::new("PERSONA_PREFS_CORRUPT", error.to_string())
        }
        PersonaPrefsError::Io { .. } => RpcError::new("PERSONA_PREFS_IO", error.to_string()),
    }
}

fn request_session(params: &Value) -> Result<String, RpcError> {
    super::methods::session_key_param(params)
}

fn selection_source(params: &Value) -> &Value {
    params
        .get("override")
        .filter(|value| value.is_object())
        .unwrap_or(params)
}

fn optional_string(
    source: &Value,
    camel: &str,
    snake: &str,
) -> Result<Option<Option<String>>, RpcError> {
    let camel_value = source.get(camel);
    let snake_value = source.get(snake);
    if camel_value.is_some() && snake_value.is_some() && camel_value != snake_value {
        return Err(invalid(format!("{camel} 与 {snake} 不能同时提供不同值")));
    }
    let Some(value) = camel_value.or(snake_value) else {
        return Ok(None);
    };
    if value.is_null() {
        return Ok(Some(None));
    }
    let text = value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| invalid(format!("{camel} 必须是非空字符串或 null")))?;
    Ok(Some(Some(text.to_string())))
}

const DIMENSION_FIELDS: [&str; 5] = ["empathy", "rigor", "aesthetics", "agency", "structure"];

fn parse_dimensions(
    source: &Value,
    locked_profile: Option<&str>,
) -> Result<Option<PersonaDimensions>, RpcError> {
    let Some(value) = source.get("dimensions") else {
        return Ok(None);
    };
    if value.is_null() {
        return Ok(None);
    }
    let object = value
        .as_object()
        .ok_or_else(|| invalid("dimensions 必须是对象或 null"))?;
    for key in object.keys() {
        if !DIMENSION_FIELDS.contains(&key.as_str()) {
            return Err(invalid(format!(
                "未知人格维度 '{key}'；合法维度: {}",
                DIMENSION_FIELDS.join(" / ")
            )));
        }
    }

    // 部分维度更新时，未提供项使用锁定画像的默认值；未锁定则用通用基线。
    let baseline_override = PersonaOverride {
        locked_profile: locked_profile.map(str::to_string),
        dimensions: None,
    };
    let baseline = crate::persona::dynamic::select_persona("", Some(&baseline_override))
        .map(|decision| decision.dimensions)
        .map_err(|error| invalid(error.to_string()))?;
    let mut dimensions = baseline;
    for field in DIMENSION_FIELDS {
        let Some(raw) = object.get(field) else {
            continue;
        };
        let number = raw
            .as_u64()
            .filter(|number| *number <= 100)
            .ok_or_else(|| invalid(format!("人格维度 {field} 必须是 0–100 的整数")))?;
        let value = number as u8;
        match field {
            "empathy" => dimensions.empathy = value,
            "rigor" => dimensions.rigor = value,
            "aesthetics" => dimensions.aesthetics = value,
            "agency" => dimensions.agency = value,
            "structure" => dimensions.structure = value,
            _ => unreachable!("DIMENSION_FIELDS 已穷举"),
        }
    }
    dimensions
        .validate()
        .map_err(|error| invalid(error.to_string()))?;
    Ok(Some(dimensions))
}

fn selection_json(selection: &PersonaOverride) -> Value {
    json!({
        "lockedProfile": selection.locked_profile,
        "dimensions": selection.dimensions,
    })
}

fn decision_json(text: &str, selection: Option<&PersonaOverride>) -> Result<Value, RpcError> {
    let decision = crate::persona::dynamic::select_persona(text, selection)
        .map_err(|error| invalid(error.to_string()))?;
    Ok(json!({
        "profileId": decision.profile_id,
        "profileLabel": decision.profile_label,
        "dimensions": decision.dimensions,
        "confidence": decision.confidence,
        "reasons": decision.reasons,
        "source": decision.source,
        "toolHints": decision.tool_hints,
    }))
}

fn request_text(params: &Value) -> &str {
    ["text", "message", "taskText"]
        .into_iter()
        .find_map(|field| params.get(field).and_then(Value::as_str))
        .unwrap_or("")
}

fn read_prefs(session: &str) -> Result<Option<SessionPersonaPrefs>, RpcError> {
    crate::session::persona_prefs::load(session).map_err(prefs_error)
}

/// 读取持久覆盖，并用与聊天注入相同的纯规则计算当前画像及原因。
pub fn get(params: &Value) -> Result<Value, RpcError> {
    let session = request_session(params)?;
    let prefs = read_prefs(&session)?;
    let selection = prefs.as_ref().map(|prefs| &prefs.selection);
    let decision = decision_json(request_text(params), selection)?;
    Ok(json!({
        "ok": true,
        "sessionKey": session,
        "override": selection.map(selection_json),
        "updatedAt": prefs.as_ref().map(|prefs| prefs.updated_at),
        "decision": decision,
    }))
}

/// 替换该会话的人格覆盖。未提供 `lockedProfile` / `dimensions` 时对应部分为 None；
/// 所有校验在写盘前完成，因此非法请求不会改动已保存配置。
pub fn set(params: &Value) -> Result<Value, RpcError> {
    let session = request_session(params)?;
    let source = selection_source(params);
    let locked_profile = optional_string(source, "lockedProfile", "locked_profile")?.flatten();
    let dimensions = parse_dimensions(source, locked_profile.as_deref())?;

    if locked_profile.is_none() && dimensions.is_none() {
        let removed = crate::session::persona_prefs::clear(&session).map_err(prefs_error)?;
        return Ok(json!({
            "ok": true,
            "sessionKey": session,
            "cleared": removed,
            "override": null,
            "decision": decision_json(request_text(params), None)?,
        }));
    }

    // 先完整校验未知画像，再碰文件系统。
    let selection = PersonaOverride {
        locked_profile,
        dimensions,
    };
    let _ = crate::persona::dynamic::select_persona("", Some(&selection))
        .map_err(|error| invalid(error.to_string()))?;
    let prefs =
        crate::session::persona_prefs::set(&session, selection.clone()).map_err(prefs_error)?;
    Ok(json!({
        "ok": true,
        "sessionKey": session,
        "updatedAt": prefs.updated_at,
        "override": selection_json(&selection),
        "decision": decision_json(request_text(params), Some(&selection))?,
    }))
}

/// 删除整份覆盖，恢复自动路由；损坏文件不参与解析，因此也可被清除。
pub fn clear(params: &Value) -> Result<Value, RpcError> {
    let session = request_session(params)?;
    let removed = crate::session::persona_prefs::clear(&session).map_err(prefs_error)?;
    Ok(json!({
        "ok": true,
        "sessionKey": session,
        "cleared": removed,
        "override": null,
        "decision": decision_json(request_text(params), None)?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persona::dynamic::PROFILE_DESIGNER;

    fn session(tag: &str) -> String {
        format!(
            "agent:main:webchat:persona-rpc-{tag}-{}",
            uuid::Uuid::new_v4()
        )
    }

    #[test]
    fn set_get_clear_and_invalid_values_do_not_replace_saved_override() {
        let _guard = crate::session::persona_prefs::test_guard();
        let _dir = crate::session::persona_prefs::ensure_test_dir();
        let key = session("roundtrip");
        let params = json!({ "sessionKey": key });

        let fresh = get(&params).unwrap();
        assert!(fresh["override"].is_null());
        assert_eq!(fresh["decision"]["profileId"], "general");

        let saved = set(&json!({
            "sessionKey": key,
            "lockedProfile": PROFILE_DESIGNER,
            "dimensions": { "empathy": 81 },
        }))
        .unwrap();
        assert_eq!(saved["decision"]["profileId"], PROFILE_DESIGNER);
        assert_eq!(saved["decision"]["source"], "user_locked");
        assert_eq!(saved["decision"]["dimensions"]["empathy"], 81);
        assert_eq!(saved["decision"]["dimensions"]["rigor"], 70);

        let read = get(&json!({ "sessionKey": key, "text": "随便聊聊" })).unwrap();
        assert_eq!(read["override"]["lockedProfile"], PROFILE_DESIGNER);
        assert_eq!(read["decision"]["profileId"], PROFILE_DESIGNER);

        for invalid_params in [
            json!({ "sessionKey": key, "lockedProfile": "unknown" }),
            json!({ "sessionKey": key, "dimensions": { "rigor": 101 } }),
            json!({ "sessionKey": key, "dimensions": { "mystery": 50 } }),
            json!({ "sessionKey": key, "dimensions": { "rigor": -1 } }),
        ] {
            let error = set(&invalid_params).expect_err("非法配置必须拒绝");
            assert_eq!(error.code, "INVALID_REQUEST", "{error:?}");
            let after = get(&params).unwrap();
            assert_eq!(
                after["override"]["lockedProfile"], PROFILE_DESIGNER,
                "非法请求不得改动已保存 override"
            );
            assert_eq!(after["override"]["dimensions"]["empathy"], 81);
        }

        let cleared = clear(&params).unwrap();
        assert_eq!(cleared["override"], Value::Null);
        let after = get(&params).unwrap();
        assert!(after["override"].is_null());
    }

    #[test]
    fn nested_snake_case_override_and_missing_session_are_rejected_cleanly() {
        let _guard = crate::session::persona_prefs::test_guard();
        let _dir = crate::session::persona_prefs::ensure_test_dir();
        let key = session("snake");
        let saved = set(&json!({
            "session_key": key,
            "override": {
                "locked_profile": "coder",
                "dimensions": { "structure": 90 }
            }
        }))
        .unwrap();
        assert_eq!(saved["override"]["lockedProfile"], "coder");
        let error = get(&json!({})).unwrap_err();
        assert_eq!(error.code, "INVALID_REQUEST");
    }
}
