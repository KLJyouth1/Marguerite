use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use anyhow::Result;
use rusqlite::{Connection, OpenFlags};

use crate::gateway::session_read::MessageSearchIdentity;
use crate::persistence::session::MessageSearchHit;

#[derive(Clone, Debug, PartialEq, Eq)]
struct IndexFingerprint {
    max_message_id: i64,
    message_count: i64,
    max_session_update: String,
}

struct IndexedRow {
    hit: MessageSearchHit,
    identity: MessageSearchIdentity,
    search_text: String,
    content: String,
    tool_input: String,
    tool_output: String,
}

struct SearchIndex {
    fingerprint: IndexFingerprint,
    rows: Vec<IndexedRow>,
}

pub struct IndexedSearch {
    pub hits: Vec<(MessageSearchHit, MessageSearchIdentity)>,
    pub reused: bool,
    pub build_ms: f64,
    pub entries: usize,
}

static INDEX_CACHE: OnceLock<Mutex<HashMap<PathBuf, SearchIndex>>> = OnceLock::new();

fn cache() -> &'static Mutex<HashMap<PathBuf, SearchIndex>> {
    INDEX_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn read_only(db_path: &Path) -> Result<Connection> {
    Ok(Connection::open_with_flags(
        db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?)
}

fn fingerprint(conn: &Connection) -> Result<IndexFingerprint> {
    let (max_message_id, message_count) = conn.query_row(
        "SELECT COALESCE(MAX(id), 0), COUNT(*) FROM session_messages",
        [],
        |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
    )?;
    let max_session_update = conn.query_row(
        "SELECT COALESCE(MAX(updated_at), '') FROM sessions",
        [],
        |row| row.get::<_, String>(0),
    )?;
    Ok(IndexFingerprint {
        max_message_id,
        message_count,
        max_session_update,
    })
}

fn build_index(db_path: &Path) -> Result<SearchIndex> {
    let conn = read_only(db_path)?;
    let fingerprint = fingerprint(&conn)?;
    let mut stmt = conn.prepare(
        "SELECT m.session_id, m.role, m.content,
                COALESCE(m.tool_input, ''), COALESCE(m.tool_output, ''),
                m.timestamp, COALESCE(s.summary, '')
         FROM session_messages m
         LEFT JOIN sessions s ON s.session_id = m.session_id
         ORDER BY m.id",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, String>(4)?,
            row.get::<_, String>(5)?,
            row.get::<_, String>(6)?,
        ))
    })?;
    let mut source_indices: HashMap<String, i64> = HashMap::new();
    let mut indexed = Vec::new();
    for row in rows {
        let (session_id, role, content, tool_input, tool_output, timestamp, title) = row?;
        let source_index = source_indices.entry(session_id.clone()).or_insert(0);
        let message_id = if role == "tool" {
            format!("hist-tool-{source_index}")
        } else {
            format!("hist-{source_index}")
        };
        *source_index += 1;
        let created_at_ms = chrono::DateTime::parse_from_rfc3339(&timestamp)
            .map(|value| value.timestamp_millis())
            .unwrap_or(0);
        let search_text = format!(
            "{}\0{}\0{}",
            content.to_lowercase(),
            tool_input.to_lowercase(),
            tool_output.to_lowercase()
        );
        indexed.push(IndexedRow {
            hit: MessageSearchHit {
                session_id: session_id.clone(),
                role: role.clone(),
                title,
                snippet: String::new(),
                created_at_ms,
            },
            identity: MessageSearchIdentity {
                session_id,
                role,
                message_id,
            },
            search_text,
            content,
            tool_input,
            tool_output,
        });
    }
    indexed.reverse();
    Ok(SearchIndex {
        fingerprint,
        rows: indexed,
    })
}

pub fn search_messages(db_path: &Path, query: &str, limit: usize) -> Result<IndexedSearch> {
    let conn = read_only(db_path)?;
    let current = fingerprint(&conn)?;
    drop(conn);
    let mut cache = cache().lock().unwrap_or_else(|error| error.into_inner());
    let key = db_path.to_path_buf();
    let stale = cache
        .get(&key)
        .map(|index| index.fingerprint != current)
        .unwrap_or(true);
    let mut build_ms = 0.0;
    if stale {
        let started = Instant::now();
        let index = build_index(db_path)?;
        build_ms = started.elapsed().as_secs_f64() * 1_000.0;
        cache.insert(key.clone(), index);
    }
    let index = cache.get(&key).expect("index inserted or reused");
    let needle = query.to_lowercase();
    let mut hits = Vec::new();
    for row in &index.rows {
        if !row.search_text.contains(&needle) {
            continue;
        }
        let mut hit = row.hit.clone();
        hit.snippet = snippet_for_row(row, query);
        hits.push((hit, row.identity.clone()));
        if hits.len() >= limit.clamp(MIN_HITS, MAX_HITS) {
            break;
        }
    }
    Ok(IndexedSearch {
        hits,
        reused: !stale,
        build_ms,
        entries: index.rows.len(),
    })
}

fn snippet_for_row(row: &IndexedRow, query: &str) -> String {
    let mut snippet = search_snippet(&row.content, query);
    for field in [&row.tool_input, &row.tool_output] {
        if !snippet.contains(">>>") {
            snippet = search_snippet(field, query);
        }
    }
    snippet
}

fn search_snippet(content: &str, query: &str) -> String {
    const LEAD: usize = 40;
    const TAIL: usize = 80;
    let chars: Vec<char> = content.chars().collect();
    let hay: Vec<char> = chars
        .iter()
        .map(|c| c.to_lowercase().next().unwrap_or(*c))
        .collect();
    let needle: Vec<char> = query
        .chars()
        .map(|c| c.to_lowercase().next().unwrap_or(c))
        .collect();
    let hit = if needle.is_empty() || needle.len() > hay.len() {
        None
    } else {
        hay.windows(needle.len())
            .position(|window| window == needle.as_slice())
    };
    let Some(start) = hit else {
        let mut plain: String = chars.iter().take(160).collect();
        if chars.len() > 160 {
            plain.push('…');
        }
        return plain;
    };
    let end = (start + needle.len()).min(chars.len());
    let from = start.saturating_sub(LEAD);
    let to = (end + TAIL).min(chars.len());
    let mut out = String::new();
    if from > 0 {
        out.push('…');
    }
    out.extend(&chars[from..start]);
    out.push_str(">>>");
    out.extend(&chars[start..end]);
    out.push_str("<<<");
    out.extend(&chars[end..to]);
    if to < chars.len() {
        out.push('…');
    }
    out
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 会话搜索返回条数的下界与上限。
const MIN_HITS: usize = 1;
const MAX_HITS: usize = 50;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistence::session::SessionManager;

    fn temp_db(tag: &str) -> (PathBuf, SessionManager) {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "marguerite-search-index-{tag}-{}-{stamp}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let path = dir.join("sessions.db");
        let mut manager = SessionManager::new(&path);
        manager.init().expect("init db");
        (dir, manager)
    }

    #[test]
    fn supports_cjk_single_char_short_terms_and_literal_wildcards() {
        let (dir, manager) = temp_db("cjk");
        let key = "agent:main:webchat:cjk";
        manager
            .append_message(
                key,
                "user",
                "我们需要优化中文检索",
                "2026-01-01T00:00:00Z",
                None,
            )
            .expect("cjk row");
        manager
            .append_message(key, "assistant", "百分%_符号", "2026-01-01T00:00:01Z", None)
            .expect("wildcard row");
        let path = dir.join("sessions.db");
        assert_eq!(
            search_messages(&path, "中", 10)
                .expect("single char")
                .hits
                .len(),
            1
        );
        assert_eq!(
            search_messages(&path, "文检", 10)
                .expect("short term")
                .hits
                .len(),
            1
        );
        assert_eq!(
            search_messages(&path, "%", 10).expect("percent").hits.len(),
            1
        );
        assert_eq!(
            search_messages(&path, "_", 10)
                .expect("underscore")
                .hits
                .len(),
            1
        );
        let injection =
            search_messages(&path, "'; DROP TABLE sessions;--", 10).expect("literal injection");
        assert!(injection.hits.is_empty());
        assert!(manager.get_session(key).expect("table remains").is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reuses_fresh_index_and_rebuilds_after_append() {
        let (dir, manager) = temp_db("invalidate");
        let key = "agent:main:webchat:invalidate";
        let path = dir.join("sessions.db");
        manager
            .append_message(key, "user", "first", "2026-01-01T00:00:00Z", None)
            .expect("first row");
        assert!(!search_messages(&path, "first", 10).expect("build").reused);
        assert!(search_messages(&path, "first", 10).expect("reuse").reused);
        manager
            .append_message(key, "assistant", "new-needle", "2026-01-01T00:00:01Z", None)
            .expect("new row");
        let changed = search_messages(&path, "new-needle", 10).expect("changed");
        assert!(!changed.reused);
        assert_eq!(changed.hits[0].1.message_id, "hist-1");
        let _ = std::fs::remove_dir_all(dir);
    }
}
