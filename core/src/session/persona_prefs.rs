//! 会话级动态人格覆盖：只保存用户选择，不保存聊天内容。
//!
//! 每个 sessionKey 对应一个独立 JSON 文件。读取失败（包括损坏与非法画像/维度）
//! 必须显式呈现为错误；调用方不得把损坏当成「用户未设置」。

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::persona::dynamic::{PersonaError, PersonaOverride};

const VERSION: u32 = 1;
static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionPersonaPrefs {
    pub session_key: String,
    pub updated_at: i64,
    pub version: u32,
    #[serde(flatten)]
    pub selection: PersonaOverride,
}

#[derive(Debug)]
pub enum PersonaPrefsError {
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    Corrupt {
        path: PathBuf,
        reason: String,
    },
    Invalid(PersonaError),
}

impl std::fmt::Display for PersonaPrefsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io { path, source } => {
                write!(f, "人格偏好文件读写失败（{}）：{source}", path.display())
            }
            Self::Corrupt { path, reason } => {
                write!(f, "人格偏好文件损坏或非法（{}）：{reason}", path.display())
            }
            Self::Invalid(error) => write!(f, "{error}"),
        }
    }
}

impl std::error::Error for PersonaPrefsError {}

impl From<PersonaError> for PersonaPrefsError {
    fn from(value: PersonaError) -> Self {
        Self::Invalid(value)
    }
}

fn now_ts() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

fn persona_dir() -> PathBuf {
    #[cfg(test)]
    if let Some(dir) = TEST_DIR_OVERRIDE.get() {
        return dir.clone();
    }
    crate::persistence::config::Config::data_dir().join("session_persona")
}

fn path_for(dir: &Path, session: &str) -> PathBuf {
    // 只使用完整哈希作为文件名：既避免 sessionKey 中的分隔符/超长路径问题，
    // 也不把会话标识直接暴露在文件名里。文件内部仍保留 session_key 供错配检测。
    let digest = crate::context::prefix_guard::sha256_hex(session);
    dir.join(format!("{digest}.json"))
}

fn validate(session: &str, selection: &PersonaOverride) -> Result<(), PersonaError> {
    let _ = crate::persona::dynamic::select_persona(session, Some(selection))?;
    Ok(())
}

/// 从指定目录读取；供生产默认目录与单测共用。
pub fn load_from(
    dir: &Path,
    session: &str,
) -> Result<Option<SessionPersonaPrefs>, PersonaPrefsError> {
    let path = path_for(dir, session);
    let raw = match std::fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(PersonaPrefsError::Io { path, source }),
    };
    let prefs: SessionPersonaPrefs =
        serde_json::from_str(&raw).map_err(|source| PersonaPrefsError::Corrupt {
            path: path.clone(),
            reason: format!("JSON 解析失败：{source}"),
        })?;
    if prefs.session_key != session {
        return Err(PersonaPrefsError::Corrupt {
            path,
            reason: "文件内 sessionKey 与请求会话不一致，拒绝跨会话使用".into(),
        });
    }
    validate(session, &prefs.selection).map_err(|error| PersonaPrefsError::Corrupt {
        path,
        reason: error.to_string(),
    })?;
    Ok(Some(prefs))
}

pub fn load(session: &str) -> Result<Option<SessionPersonaPrefs>, PersonaPrefsError> {
    load_from(&persona_dir(), session)
}

fn save_to(
    dir: &Path,
    session: &str,
    selection: PersonaOverride,
) -> Result<SessionPersonaPrefs, PersonaPrefsError> {
    validate(session, &selection)?;
    let prefs = SessionPersonaPrefs {
        session_key: session.to_string(),
        updated_at: now_ts(),
        version: VERSION,
        selection,
    };
    std::fs::create_dir_all(dir).map_err(|source| PersonaPrefsError::Io {
        path: dir.to_path_buf(),
        source,
    })?;
    let path = path_for(dir, session);
    let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let temp = path.with_extension(format!("tmp.{}.{}", std::process::id(), sequence));
    let raw = serde_json::to_vec_pretty(&prefs).map_err(|source| PersonaPrefsError::Corrupt {
        path: path.clone(),
        reason: format!("序列化失败：{source}"),
    })?;
    std::fs::write(&temp, raw).map_err(|source| PersonaPrefsError::Io {
        path: temp.clone(),
        source,
    })?;
    if let Err(source) = std::fs::rename(&temp, &path) {
        // 清理失败不覆盖原始 rename 错误；但必须留下可见告警，避免静默遗留临时文件。
        if let Err(cleanup) = std::fs::remove_file(&temp) {
            tracing::warn!(path = %temp.display(), %cleanup, "failed to remove persona temp file");
        }
        return Err(PersonaPrefsError::Io { path, source });
    }
    Ok(prefs)
}

pub fn set(
    session: &str,
    selection: PersonaOverride,
) -> Result<SessionPersonaPrefs, PersonaPrefsError> {
    save_to(&persona_dir(), session, selection)
}

fn clear_from(dir: &Path, session: &str) -> Result<bool, PersonaPrefsError> {
    let path = path_for(dir, session);
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(true),
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(source) => Err(PersonaPrefsError::Io { path, source }),
    }
}

/// 删除覆盖而不解析旧文件：损坏文件也必须能通过 clear 恢复。
pub fn clear(session: &str) -> Result<bool, PersonaPrefsError> {
    clear_from(&persona_dir(), session)
}

#[cfg(test)]
static TEST_DIR_OVERRIDE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

#[cfg(test)]
pub(crate) fn test_guard() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
    LOCK.get_or_init(|| std::sync::Mutex::new(()))
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
pub(crate) fn ensure_test_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mgt_persona_prefs_{}", std::process::id()));
    let _ = TEST_DIR_OVERRIDE.set(dir.clone());
    std::fs::create_dir_all(&dir).expect("create persona test dir");
    dir
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persona::dynamic::{PersonaDimensions, PROFILE_CODER};

    fn session(tag: &str) -> String {
        format!("agent:main:webchat:persona-{tag}-{}", uuid::Uuid::new_v4())
    }

    #[test]
    fn set_load_clear_roundtrip_and_session_isolation() {
        let _guard = test_guard();
        let dir = ensure_test_dir();
        let key = session("roundtrip");
        let other = session("other");
        let selection = PersonaOverride {
            locked_profile: Some(PROFILE_CODER.into()),
            dimensions: Some(PersonaDimensions {
                empathy: 42,
                ..PersonaDimensions::GENERAL
            }),
        };

        assert!(load_from(&dir, &key).unwrap().is_none());
        save_to(&dir, &key, selection.clone()).unwrap();
        let loaded = load_from(&dir, &key).unwrap().expect("覆盖必须落盘并读回");
        assert_eq!(loaded.selection, selection);
        assert_eq!(loaded.session_key, key);
        assert!(
            load_from(&dir, &other).unwrap().is_none(),
            "不同 session 不得共享覆盖"
        );

        let raw = std::fs::read_to_string(path_for(&dir, &key)).unwrap();
        assert!(!raw.contains("聊天正文"), "测试夹具不得包含聊天内容");
        assert!(!raw.contains("今天天气"), "人格偏好不得保存消息文本");

        assert!(clear_from(&dir, &key).unwrap());
        assert!(load_from(&dir, &key).unwrap().is_none());
        assert!(!clear_from(&dir, &key).unwrap(), "重复清除应为幂等 no-op");
    }

    #[test]
    fn corrupted_and_invalid_persisted_values_are_explicit_errors() {
        let _guard = test_guard();
        let dir = ensure_test_dir();
        let key = session("corrupt");
        let path = path_for(&dir, &key);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(&path, "{not json").unwrap();
        let error = load_from(&dir, &key).expect_err("损坏 JSON 不得降级成 None");
        assert!(matches!(error, PersonaPrefsError::Corrupt { .. }));
        assert!(error.to_string().contains("JSON"));

        // clear 不解析损坏内容，必须能恢复。
        assert!(clear_from(&dir, &key).unwrap());
        assert!(load_from(&dir, &key).unwrap().is_none());

        save_to(
            &dir,
            &key,
            PersonaOverride {
                locked_profile: Some("not_a_persona".into()),
                dimensions: None,
            },
        )
        .expect_err("非法画像不得作为有效配置写入");
    }

    #[test]
    fn mismatched_session_key_is_rejected() {
        let _guard = test_guard();
        let dir = ensure_test_dir();
        let key = session("owner");
        save_to(
            &dir,
            &key,
            PersonaOverride {
                locked_profile: None,
                dimensions: None,
            },
        )
        .unwrap();
        let path = path_for(&dir, &key);
        let mut prefs: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        prefs["session_key"] = serde_json::json!("another-session");
        std::fs::write(&path, serde_json::to_vec(&prefs).unwrap()).unwrap();
        let error = load_from(&dir, &key).expect_err("跨会话错配必须拒绝");
        assert!(matches!(error, PersonaPrefsError::Corrupt { .. }));
    }
}
