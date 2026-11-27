use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;
use chrono::{DateTime, Utc};
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};

use crate::persistence::session::SessionInfo;

/// 首屏只取够用的可寻址会话；不可寻址/零消息行仍在截断前过滤。
pub fn list_sessions_page(
    db_path: &Path,
    limit: usize,
    is_addressable: impl Fn(&str) -> bool,
) -> Result<Vec<SessionInfo>> {
    let conn = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let batch_size = limit.clamp(50, 200) * 2;
    let mut offset = 0usize;
    let mut out = Vec::with_capacity(limit);
    while out.len() < limit {
        let mut stmt = conn.prepare(
            "SELECT session_id, summary, message_count, state, created_at, updated_at,
                    tokens_used, project_path, reasoning_effort, context_window
             FROM sessions WHERE message_count > 0
             ORDER BY updated_at DESC LIMIT ?1 OFFSET ?2",
        )?;
        let rows = stmt.query_map(
            rusqlite::params![batch_size as i64, offset as i64],
            |row| {
                Ok(SessionInfo {
                    session_id: row.get(0)?,
                    summary: row.get(1)?,
                    message_count: row.get::<_, i32>(2)? as usize,
                    state: row.get(3)?,
                    created_at: row.get(4)?,
                    updated_at: row.get(5)?,
                    tokens_used: row.get::<_, i32>(6)? as u32,
                    project_path: row.get(7)?,
                    reasoning_effort: row.get(8)?,
                    context_window: row.get::<_, Option<i64>>(9)?.map(|v| v as u32),
                })
            },
        )?;
        let mut read = 0usize;
        for row in rows {
            let info = row?;
            read += 1;
            if is_addressable(&info.session_id) {
                out.push(info);
                if out.len() == limit {
                    break;
                }
            }
        }
        if read < batch_size {
            break;
        }
        offset += read;
    }
    Ok(out)
}

#[derive(Clone, Debug)]
pub struct MessageSearchIdentity {
    pub session_id: String,
    pub role: String,
    pub message_id: String,
}

/// 与既有 LIKE 搜索同序返回稳定历史行 ID；不改表、不改搜索语义。
pub fn search_message_identities(
    db_path: &Path,
    query: &str,
    limit: usize,
) -> Result<Vec<MessageSearchIdentity>> {
    fn escape(value: &str) -> String {
        value.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
    }

    let conn = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let pattern = format!("%{}%", escape(query));
    let mut stmt = conn.prepare(
        "SELECT m.session_id, m.role,
                (SELECT COUNT(*) FROM session_messages earlier
                 WHERE earlier.session_id = m.session_id AND earlier.id < m.id) AS source_index
         FROM session_messages m
         WHERE m.content LIKE ?1 ESCAPE '\\'
            OR m.tool_input LIKE ?1 ESCAPE '\\'
            OR m.tool_output LIKE ?1 ESCAPE '\\'
         ORDER BY m.id DESC LIMIT ?2",
    )?;
    let rows = stmt.query_map(rusqlite::params![pattern, limit.clamp(1, 50) as i64], |row| {
        let role = row.get::<_, String>(1)?;
        let source_index = row.get::<_, i64>(2)?;
        let message_id = if role == "tool" {
            format!("hist-tool-{source_index}")
        } else {
            format!("hist-{source_index}")
        };
        Ok(MessageSearchIdentity {
            session_id: row.get(0)?,
            role,
            message_id,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

pub struct HistoryPage {
    pub messages: Vec<Value>,
    pub total: usize,
    pub has_more: bool,
    pub oldest_cursor: Value,
    pub newest_cursor: Value,
}

impl HistoryPage {
    pub fn into_rpc_json(self) -> Value {
        json!({
            "messages": self.messages,
            "has_more": self.has_more,
            "hasMore": self.has_more,
            "oldest_cursor": self.oldest_cursor,
            "oldestCursor": self.oldest_cursor,
            "newest_cursor": self.newest_cursor,
            "newestCursor": self.newest_cursor,
            "canonical_available": true,
            "canonicalAvailable": true,
            "canonical_complete": true,
            "canonicalComplete": true,
            // 能读出消息页，说明该键已在 sessions 表落库（增量字段，与旧路径同形）。
            "session_exists": true,
            "sessionExists": true,
            "returned": self.messages.len(),
            "total": self.total,
        })
    }
}

#[derive(Debug)]
struct MessageMeta {
    id: i64,
    role: String,
    ts_ms: i64,
    tool_name: String,
}

#[derive(Debug)]
struct VisibleRow {
    source_index: usize,
    ts_ms: i64,
    tool_indices: Vec<usize>,
    synthetic_assistant: bool,
}

#[derive(Debug)]
struct FullRow {
    role: String,
    content: String,
    thinking: Option<String>,
    tool_name: String,
    tool_input: String,
    tool_output: String,
    elapsed_ms: Option<i64>,
    tool_ok: Option<bool>,
    /// 用户消息的附件元数据（JSON 数组文本），由 `chat.send` materialize 后补写。
    attachments: Option<String>,
}

/// 只为本页读取正文。全量扫描的是 id/role/时间戳等窄元数据，用于保持既有
/// 工具折叠规则与绝对下标游标；content/thinking/tool_input/tool_output 仅覆盖本页。
pub fn load_history_page(
    db_path: &Path,
    session: &str,
    limit: usize,
    before_index: Option<usize>,
    before_timestamp: Option<i64>,
) -> Result<Option<HistoryPage>> {
    let conn = Connection::open_with_flags(db_path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let metas = load_message_meta(&conn, session)?;
    if metas.is_empty() {
        return Ok(None);
    }
    let visible = fold_visible_rows(&metas);
    let total = visible.len();
    let upper = match (before_index, before_timestamp) {
        (Some(index), _) => index.min(total),
        (None, Some(ts)) => visible
            .iter()
            .position(|row| row.ts_ms >= ts)
            .unwrap_or(total),
        (None, None) => total,
    };
    let start = upper.saturating_sub(limit);
    let page_rows = &visible[start..upper];
    let has_more = start > 0;
    if page_rows.is_empty() {
        return Ok(Some(HistoryPage {
            messages: Vec::new(),
            total,
            has_more: false,
            oldest_cursor: Value::Null,
            newest_cursor: Value::Null,
        }));
    }

    let mut needed = vec![false; metas.len()];
    for row in page_rows {
        if !row.synthetic_assistant {
            needed[row.source_index] = true;
        }
        for &index in &row.tool_indices {
            needed[index] = true;
        }
    }
    let first_needed = needed.iter().position(|value| *value).expect("nonempty page");
    let last_needed = needed.iter().rposition(|value| *value).expect("nonempty page");
    let full_rows = load_full_rows(
        &conn,
        session,
        metas[first_needed].id,
        metas[last_needed].id,
        &needed,
        &metas,
    )?;

    let mut messages = Vec::with_capacity(page_rows.len());
    for row in page_rows {
        let mut value = if row.synthetic_assistant {
            json!({
                "role": "assistant",
                "text": "",
                "timestamp": row.ts_ms,
                "ts": row.ts_ms,
                "id": format!("hist-{}", row.source_index),
                "message_id": format!("hist-{}", row.source_index),
            })
        } else {
            let full = full_rows.get(&row.source_index).expect("page row loaded");
            let role = match full.role.as_str() {
                "user" => "user",
                "assistant" => "assistant",
                _ => "system",
            };
            let mut value = json!({
                "role": role,
                "text": full.content,
                "timestamp": row.ts_ms,
                "ts": row.ts_ms,
                "id": format!("hist-{}", row.source_index),
                "message_id": format!("hist-{}", row.source_index),
            });
            if role == "assistant" {
                if let Some(thought) = full
                    .thinking
                    .as_deref()
                    .map(str::trim)
                    .filter(|text| !text.is_empty())
                {
                    value["reasoning_content"] = json!(thought);
                }
            }
            // 附件 chip 回填：只回传元数据，不把文件内容塞回消息正文。
            if role == "user" {
                if let Some(raw) = full
                    .attachments
                    .as_deref()
                    .map(str::trim)
                    .filter(|text| !text.is_empty())
                {
                    match serde_json::from_str::<Value>(raw) {
                        Ok(parsed) if parsed.as_array().map(|a| !a.is_empty()).unwrap_or(false) => {
                            value["attachments"] = parsed;
                        }
                        _ => {
                            tracing::warn!(
                                session = %session,
                                "会话历史里的 attachments 元数据不是合法数组，已忽略"
                            );
                        }
                    }
                }
            }
            value
        };
        if !row.tool_indices.is_empty() {
            let calls: Vec<Value> = row
                .tool_indices
                .iter()
                .map(|index| {
                    let full = full_rows.get(index).expect("page tool loaded");
                    tool_call_json(*index, full)
                })
                .collect();
            value["tool_calls"] = json!(calls);
        }
        messages.push(value);
    }

    Ok(Some(HistoryPage {
        messages,
        total,
        has_more,
        oldest_cursor: json!(format!("idx:{start}")),
        newest_cursor: json!(format!("idx:{}", upper - 1)),
    }))
}

fn load_message_meta(conn: &Connection, session: &str) -> Result<Vec<MessageMeta>> {
    let mut stmt = conn.prepare(
        "SELECT id, role, timestamp, COALESCE(tool_name, '')
         FROM session_messages WHERE session_id = ?1 ORDER BY id",
    )?;
    let rows = stmt.query_map([session], |row| {
        let timestamp: String = row.get(2)?;
        Ok(MessageMeta {
            id: row.get(0)?,
            role: row.get(1)?,
            ts_ms: DateTime::parse_from_rfc3339(&timestamp)
                .map(|value| value.timestamp_millis())
                .unwrap_or_else(|_| Utc::now().timestamp_millis()),
            tool_name: row.get(3)?,
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

fn fold_visible_rows(metas: &[MessageMeta]) -> Vec<VisibleRow> {
    let mut tools_by_assistant: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut synthetic: HashMap<usize, (i64, Vec<usize>)> = HashMap::new();
    let mut cursor = 0usize;
    while cursor < metas.len() {
        if metas[cursor].role != "tool" {
            cursor += 1;
            continue;
        }
        let run_start = cursor;
        let first_ts = metas[run_start].ts_ms;
        let mut calls = Vec::new();
        while cursor < metas.len() && metas[cursor].role == "tool" {
            let name = metas[cursor].tool_name.trim();
            if !name.is_empty() && name != "router_control" {
                calls.push(cursor);
            }
            cursor += 1;
        }
        if calls.is_empty() {
            continue;
        }
        if metas
            .get(cursor)
            .map(|row| row.role == "assistant")
            .unwrap_or(false)
        {
            tools_by_assistant.entry(cursor).or_default().append(&mut calls);
            cursor += 1;
        } else {
            synthetic.insert(run_start, (first_ts, calls));
        }
    }

    let mut out = Vec::new();
    for (index, meta) in metas.iter().enumerate() {
        if let Some((ts_ms, tool_indices)) = synthetic.remove(&index) {
            out.push(VisibleRow {
                source_index: index,
                ts_ms,
                tool_indices,
                synthetic_assistant: true,
            });
            continue;
        }
        if meta.role == "tool" {
            continue;
        }
        out.push(VisibleRow {
            source_index: index,
            ts_ms: meta.ts_ms,
            tool_indices: tools_by_assistant.remove(&index).unwrap_or_default(),
            synthetic_assistant: false,
        });
    }
    out
}

fn load_full_rows(
    conn: &Connection,
    session: &str,
    first_id: i64,
    last_id: i64,
    needed: &[bool],
    metas: &[MessageMeta],
) -> Result<HashMap<usize, FullRow>> {
    let source_by_id: HashMap<i64, usize> = metas
        .iter()
        .enumerate()
        .map(|(index, meta)| (meta.id, index))
        .collect();
    let mut stmt = conn.prepare(
        "SELECT id, role, content, thinking, COALESCE(tool_name, ''),
                COALESCE(tool_input, ''), COALESCE(tool_output, ''), elapsed_ms, tool_ok,
                attachments
         FROM session_messages
         WHERE session_id = ?1 AND id BETWEEN ?2 AND ?3 ORDER BY id",
    )?;
    let rows = stmt.query_map(rusqlite::params![session, first_id, last_id], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            FullRow {
                role: row.get(1)?,
                content: row.get(2)?,
                thinking: row.get(3)?,
                tool_name: row.get(4)?,
                tool_input: row.get(5)?,
                tool_output: row.get(6)?,
                elapsed_ms: row.get(7)?,
                tool_ok: row.get::<_, Option<i64>>(8)?.map(|value| value != 0),
                attachments: row.get(9)?,
            },
        ))
    })?;
    let mut out = HashMap::new();
    for row in rows {
        let (id, full) = row?;
        if let Some(index) = source_by_id.get(&id).copied().filter(|index| needed[*index]) {
            out.insert(index, full);
        }
    }
    Ok(out)
}

fn tool_call_json(index: usize, row: &FullRow) -> Value {
    let mut call = json!({
        "type": "tool_call",
        "tool_use_id": format!("hist-tool-{index}"),
        "name": row.tool_name,
        "input": row.tool_input,
        "result": row.tool_output,
    });
    if let Some(ms) = row.elapsed_ms.and_then(|value| u64::try_from(value).ok()) {
        call["elapsedMs"] = json!(ms);
    }
    match row.tool_ok {
        Some(true) => {
            call["ok"] = json!(true);
            call["execution_status"] = json!({ "status": "success" });
        }
        Some(false) => {
            call["ok"] = json!(false);
            call["is_error"] = json!(true);
            call["execution_status"] = json!({ "status": "error" });
        }
        None => {}
    }
    call
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistence::session::SessionManager;

    fn temp_db(tag: &str) -> (std::path::PathBuf, SessionManager) {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "marguerite-session-read-{tag}-{}-{stamp}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp db dir");
        let path = dir.join("sessions.db");
        let mut manager = SessionManager::new(&path);
        manager.init().expect("init temp db");
        (dir, manager)
    }

    #[test]
    fn list_page_filters_invalid_and_empty_rows_before_limit() {
        let (dir, manager) = temp_db("list");
        for (key, updated) in [
            ("agent:main:webchat:older", "2026-01-01T00:00:00Z"),
            ("ws.probe-newest", "2026-04-01T00:00:00Z"),
            ("agent:main:webchat:newer", "2026-03-01T00:00:00Z"),
            ("agent:main:webchat:middle", "2026-02-01T00:00:00Z"),
        ] {
            manager
                .append_message(key, "user", "synthetic", "2026-01-01T00:00:00Z", None)
                .expect("append list row");
            let conn = Connection::open(dir.join("sessions.db")).expect("open db");
            conn.execute(
                "UPDATE sessions SET updated_at = ?2 WHERE session_id = ?1",
                rusqlite::params![key, updated],
            )
            .expect("set deterministic order");
        }
        manager
            .save_snapshot("agent:main:webchat:empty", "idle", &[], 0)
            .expect("empty session");

        let rows = list_sessions_page(&dir.join("sessions.db"), 2, |key| {
            key.starts_with("agent:")
        })
        .expect("list page");
        let keys: Vec<&str> = rows.iter().map(|row| row.session_id.as_str()).collect();
        assert_eq!(
            keys,
            vec!["agent:main:webchat:newer", "agent:main:webchat:middle"]
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn history_returns_persisted_attachment_metadata_for_reopened_sessions() {
        let (dir, manager) = temp_db("attachments");
        let db_path = dir.join("sessions.db");
        let key = "agent:main:webchat:attach-history";
        manager
            .append_message_with_client_id(
                key,
                "user",
                "看附件",
                "2026-01-01T00:00:00Z",
                None,
                None,
                Some("cm-attach-1"),
            )
            .expect("user row");
        let meta = r#"[{"name":"notes.txt","mime":"text/plain","size":12,"sha256_ref":"f931483574e7"}]"#;
        assert_eq!(
            manager
                .set_message_attachments(key, Some("cm-attach-1"), meta)
                .expect("补写附件元数据"),
            1,
            "必须命中刚写入的那条用户消息"
        );

        let page = load_history_page(&db_path, key, 50, None, None)
            .expect("history read")
            .expect("session exists");
        let user = page
            .messages
            .iter()
            .find(|row| row["role"] == "user")
            .expect("user row present");
        assert_eq!(user["attachments"][0]["name"], "notes.txt");
        assert_eq!(user["attachments"][0]["mime"], "text/plain");
        assert_eq!(user["attachments"][0]["size"], 12);
        assert_eq!(user["attachments"][0]["sha256_ref"], "f931483574e7");
        // 正文仍然是用户原话，附件不污染消息内容。
        assert_eq!(user["text"], "看附件");
        let _ = std::fs::remove_dir_all(dir);
    }


    #[test]
    fn history_pages_keep_ids_tools_thinking_and_dangling_runs() {
        let (dir, manager) = temp_db("history");
        let db_path = dir.join("sessions.db");
        let key = "agent:main:webchat:window";
        manager
            .append_message(key, "user", "u0", "2026-01-01T00:00:00Z", None)
            .expect("user");
        manager
            .append_tool_message(
                key,
                "shell_exec",
                "ls",
                "a.txt",
                Some(12),
                Some(true),
                "2026-01-01T00:00:01Z",
            )
            .expect("attached tool");
        manager
            .append_message_with(
                key,
                "assistant",
                "a2",
                "2026-01-01T00:00:02Z",
                None,
                Some(" think "),
            )
            .expect("assistant");
        manager
            .append_message(key, "user", "u3", "2026-01-01T00:00:03Z", None)
            .expect("next user");
        manager
            .append_tool_message(
                key,
                "shell_exec",
                "ls b",
                "b.txt",
                None,
                Some(false),
                "2026-01-01T00:00:04Z",
            )
            .expect("dangling tool");

        let latest = load_history_page(&db_path, key, 2, None, None)
            .expect("latest page")
            .expect("db history");
        assert_eq!(latest.total, 4);
        assert!(latest.has_more);
        assert_eq!(latest.oldest_cursor, json!("idx:2"));
        assert_eq!(latest.newest_cursor, json!("idx:3"));
        assert_eq!(latest.messages[0]["message_id"], "hist-3");
        assert_eq!(latest.messages[1]["message_id"], "hist-4");
        assert_eq!(latest.messages[1]["tool_calls"][0]["ok"], false);

        let earlier = load_history_page(&db_path, key, 2, Some(2), None)
            .expect("earlier page")
            .expect("db history");
        assert!(!earlier.has_more);
        assert_eq!(earlier.messages[0]["message_id"], "hist-0");
        assert_eq!(earlier.messages[1]["message_id"], "hist-2");
        assert_eq!(earlier.messages[1]["reasoning_content"], "think");
        assert_eq!(earlier.messages[1]["tool_calls"][0]["elapsedMs"], 12);
        assert_eq!(earlier.messages[1]["tool_calls"][0]["ok"], true);

        // assistant 单独成页时，前邻工具行仍必须随本页取回，不能丢卡。
        let assistant_only = load_history_page(&db_path, key, 1, Some(2), None)
            .expect("assistant page")
            .expect("db history");
        assert_eq!(assistant_only.messages.len(), 1);
        assert_eq!(assistant_only.messages[0]["tool_calls"][0]["name"], "shell_exec");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn search_identities_match_history_message_and_tool_ids() {
        let (dir, manager) = temp_db("search-identity");
        let db_path = dir.join("sessions.db");
        let key = "agent:main:webchat:search-identity";
        manager
            .append_message(key, "user", "needle-user", "2026-01-01T00:00:00Z", None)
            .expect("user");
        manager
            .append_tool_message(
                key,
                "shell_exec",
                "needle-input",
                "needle-output",
                None,
                Some(true),
                "2026-01-01T00:00:01Z",
            )
            .expect("tool");
        manager
            .append_message(key, "assistant", "needle-assistant", "2026-01-01T00:00:02Z", None)
            .expect("assistant");

        let user = search_message_identities(&db_path, "needle-user", 10).expect("user search");
        let tool = search_message_identities(&db_path, "needle-output", 10).expect("tool search");
        let assistant = search_message_identities(&db_path, "needle-assistant", 10).expect("assistant search");
        assert_eq!(user[0].message_id, "hist-0");
        assert_eq!(tool[0].message_id, "hist-tool-1");
        assert_eq!(assistant[0].message_id, "hist-2");
        let _ = std::fs::remove_dir_all(dir);
    }
}
