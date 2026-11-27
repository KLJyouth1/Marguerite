//! `sessions.timeline` / `sessions.timeline.revert`：按真实时间排开的会话执行时间轴。
//!
//! ## 为什么需要它
//!
//! 「本回合改了什么」只能回答一个回合；用户还需要看到整段会话里**按时间发生**的
//! 工具调用、编排节点、审批与失败，并能框选一段时间只对那一段动手。
//!
//! ## 数据源（全部是既有真实台账，不新增旁路写入）
//!
//! - `sessions.db` 的 `session_messages`：工具行（工具名 / 入参 / 耗时 / `tool_ok`）；
//! - `sessions.db` 的 `turn_attempts`：失败轮次（错误码 / 起止时间）；
//! - `tools::file_change` 文件变更台账：`(path, kind, tool, ts)`；
//! - `tools::file_change` 产物台账：`(path, kind, size, sha256, ts)`；
//! - 网关事件总线最近 2000 条：`approval` / `progress(kind=orchestration)` /
//!   `step_start` / `step_finish` / `error` / 进行中的 `tool_call`。
//!
//! 事件总线是**有界内存缓冲**，daemon 重启后历史审批/编排帧会消失；返回体里的
//! `sources` 与 `degraded` 如实说明这一点，不拿「空」冒充「从未发生」。
//!
//! ## 范围必须真的缩小执行集合
//!
//! - `sessions.timeline { since, until }` 由后端按时间窗裁剪事件，并在 `scope`
//!   里回传「范围内 N / 全会话 M」；
//! - `sessions.timeline.revert { since, until }` 只回退窗内的文件改动；窗外的
//!   改动**不进入执行集合**，返回 `excludedByRange` 计数；
//! - 任意「只重跑选中的失败节点」当前**没有**执行器（`chat.retry` 只能重跑最后一条
//!   未回答的用户消息），返回体的 `capabilities.rerun=false` + `rerunReason` 如实声明，
//!   前端据此退到「只读查看该段」，不假装能执行。

use std::path::{Path, PathBuf};

use chrono::{DateTime, TimeZone, Utc};
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};

use crate::events::{Envelope, EventBus, EventType};
use crate::persistence::config::Config;
use crate::tools::file_change::{list_artifacts, list_file_changes_for, ArtifactEntry, FileChange};

/// 单次响应最多返回的事件数（范围内事件过多时保留最近的一段）。
const MAX_EVENTS: usize = 500;
/// 进行中的工具调用与落盘工具行的去重窗口（事件总线帧与 DB 行来自不同时钟）。
const TOOL_DEDUPE_MS: i64 = 3_000;
/// 文件改动 / 产物读取上限（与 `sessions.fileChanges` 同口径）。
const MAX_ROWS: usize = 200;

fn db_path() -> PathBuf {
    Config::config_dir().join("sessions.db")
}

/// 时间窗（闭区间，毫秒）。缺省边界表示不限制。
#[derive(Debug, Clone, Copy, Default)]
struct Window {
    since_ms: Option<i64>,
    until_ms: Option<i64>,
}

impl Window {
    fn contains(&self, ts_ms: i64) -> bool {
        if let Some(since) = self.since_ms {
            if ts_ms < since {
                return false;
            }
        }
        if let Some(until) = self.until_ms {
            if ts_ms > until {
                return false;
            }
        }
        true
    }

    fn is_scoped(&self) -> bool {
        self.since_ms.is_some() || self.until_ms.is_some()
    }
}

/// 解析时间边界：RFC3339 字符串或数字（≥1e12 视为毫秒，否则秒）。
fn parse_bound(raw: Option<&Value>) -> Option<i64> {
    let value = raw?;
    if let Some(text) = value.as_str() {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        if let Ok(dt) = DateTime::parse_from_rfc3339(text) {
            return Some(dt.timestamp_millis());
        }
        return text.parse::<i64>().ok().map(epoch_to_ms);
    }
    value.as_i64().map(epoch_to_ms)
}

fn epoch_to_ms(n: i64) -> i64 {
    if n >= 1_000_000_000_000 {
        n
    } else {
        n.saturating_mul(1000)
    }
}

fn rfc3339(ts_ms: i64) -> String {
    Utc.timestamp_millis_opt(ts_ms)
        .single()
        .unwrap_or_else(Utc::now)
        .to_rfc3339()
}

/// 一条统一的时间轴事件。
#[derive(Debug, Clone)]
struct TimelineEvent {
    id: String,
    kind: &'static str,
    lane: &'static str,
    ts_ms: i64,
    label: String,
    status: String,
    detail: String,
    source: &'static str,
    tool: Option<String>,
    path: Option<String>,
    elapsed_ms: Option<i64>,
    run_id: Option<String>,
    node_id: Option<String>,
}

impl TimelineEvent {
    fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "kind": self.kind,
            "lane": self.lane,
            "ts": self.ts_ms,
            "at": rfc3339(self.ts_ms),
            "label": self.label,
            "status": self.status,
            "detail": self.detail,
            "source": self.source,
            "tool": self.tool,
            "path": self.path,
            "elapsedMs": self.elapsed_ms,
            "runId": self.run_id,
            "nodeId": self.node_id,
        })
    }
}

#[derive(Debug, Clone)]
struct ToolRow {
    ts_ms: i64,
    name: String,
    input: String,
    ok: Option<bool>,
    elapsed_ms: Option<i64>,
}

#[derive(Debug, Clone)]
struct AttemptRow {
    attempt: i64,
    status: String,
    error_code: Option<String>,
    error_class: Option<String>,
    started_ms: i64,
    finished_ms: Option<i64>,
}

fn load_tool_rows(session: &str) -> anyhow::Result<Vec<ToolRow>> {
    let conn = Connection::open_with_flags(
        db_path(),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    let with_ok = conn.prepare(
        "SELECT tool_name, tool_input, elapsed_ms, tool_ok, timestamp
         FROM session_messages WHERE session_id = ?1 AND role = 'tool' ORDER BY id",
    );
    match with_ok {
        Ok(mut stmt) => {
            let rows = stmt.query_map([session], |row| {
                let ts: String = row.get(4)?;
                Ok(ToolRow {
                    name: row.get::<_, Option<String>>(0)?.unwrap_or_default(),
                    input: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    elapsed_ms: row.get::<_, Option<i64>>(2)?,
                    ok: row.get::<_, Option<i64>>(3)?.map(|value| value != 0),
                    ts_ms: parse_db_ts(&ts),
                })
            })?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        }
        Err(_) => {
            // 旧库可能还没迁移出 `tool_ok` 列：退回「成败未知」，不臆测成功。
            let mut stmt = conn.prepare(
                "SELECT tool_name, tool_input, elapsed_ms, timestamp
                 FROM session_messages WHERE session_id = ?1 AND role = 'tool' ORDER BY id",
            )?;
            let rows = stmt.query_map([session], |row| {
                let ts: String = row.get(3)?;
                Ok(ToolRow {
                    name: row.get::<_, Option<String>>(0)?.unwrap_or_default(),
                    input: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    elapsed_ms: row.get::<_, Option<i64>>(2)?,
                    ok: None,
                    ts_ms: parse_db_ts(&ts),
                })
            })?;
            let mut out = Vec::new();
            for row in rows {
                out.push(row?);
            }
            Ok(out)
        }
    }
}

fn parse_db_ts(raw: &str) -> i64 {
    DateTime::parse_from_rfc3339(raw.trim())
        .map(|dt| dt.timestamp_millis())
        .ok()
        .or_else(|| raw.trim().parse::<i64>().ok().map(epoch_to_ms))
        .unwrap_or(0)
}

fn load_attempts(session: &str) -> anyhow::Result<Vec<AttemptRow>> {
    let conn = Connection::open_with_flags(
        db_path(),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    let mut stmt = conn.prepare(
        "SELECT attempt, status, error_code, error_class, started_at, finished_at
         FROM turn_attempts WHERE session_id = ?1 ORDER BY id",
    )?;
    let rows = stmt.query_map([session], |row| {
        let started: String = row.get(4)?;
        let finished: Option<String> = row.get(5)?;
        Ok(AttemptRow {
            attempt: row.get(COL_ATTEMPT)?,
            status: row.get::<_, String>(1)?,
            error_code: row.get(2)?,
            error_class: row.get(3)?,
            started_ms: parse_db_ts(&started),
            finished_ms: finished.as_deref().map(parse_db_ts),
        })
    })?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row?);
    }
    Ok(out)
}

fn tool_event(row: &ToolRow) -> TimelineEvent {
    let status = match row.ok {
        Some(true) => "ok",
        Some(false) => "error",
        None => "unknown",
    };
    TimelineEvent {
        id: format!("tool:{}:{}", row.ts_ms, row.name),
        kind: "tool",
        lane: "tool",
        ts_ms: row.ts_ms,
        label: row.name.clone(),
        status: status.to_string(),
        detail: truncate(&row.input, 160),
        source: "session_messages",
        tool: Some(row.name.clone()),
        path: None,
        elapsed_ms: row.elapsed_ms.filter(|v| *v >= 0),
        run_id: None,
        node_id: None,
    }
}

fn attempt_event(row: &AttemptRow) -> Option<TimelineEvent> {
    if row.status == "running" {
        return None;
    }
    let failed = row.status != "ok" && row.status != "success" && row.status != "completed";
    if !failed {
        return None;
    }
    let ts = row.finished_ms.unwrap_or(row.started_ms);
    let code = row
        .error_code
        .clone()
        .or_else(|| row.error_class.clone())
        .unwrap_or_else(|| row.status.clone());
    Some(TimelineEvent {
        id: format!("attempt:{}:{}", row.attempt, ts),
        kind: "failure",
        lane: "failure",
        ts_ms: ts,
        label: format!("第 {} 次尝试失败", row.attempt),
        status: "error".to_string(),
        detail: code,
        source: "turn_attempts",
        tool: None,
        path: None,
        elapsed_ms: None,
        run_id: None,
        node_id: None,
    })
}

fn is_config_path(path: &str) -> bool {
    let normalized = path.replace('\\', "/").to_ascii_lowercase();
    let name = normalized.rsplit('/').next().unwrap_or("");
    if matches!(
        name,
        "config.yaml" | "config.yml" | "config.toml" | "config.json" | ".env"
    ) {
        return true;
    }
    // `settings/*.json` / `config/*.yaml` 这类目录约定：父目录必须是
    // settings/config/configs，不能凭文件名含 "settings" 就误判。
    let segments: Vec<&str> = normalized.split('/').filter(|s| !s.is_empty()).collect();
    let parent = if segments.len() >= 2 {
        segments[segments.len() - 2]
    } else {
        ""
    };
    let config_dir = matches!(parent, "settings" | "config" | "configs");
    config_dir
        && [".json", ".yaml", ".yml", ".toml"]
            .iter()
            .any(|ext| name.ends_with(ext))
}

fn file_change_event(change: &FileChange) -> TimelineEvent {
    let config = is_config_path(&change.path);
    TimelineEvent {
        id: format!("change:{}:{}:{}", change.ts, change.kind, change.path),
        kind: if config { "config" } else { "change" },
        lane: if config { "config" } else { "change" },
        ts_ms: change.ts.saturating_mul(1000),
        label: change.path.clone(),
        status: change.kind.clone(),
        detail: format!("{} · {}", change.tool, change.kind),
        source: "file_ledger",
        tool: Some(change.tool.clone()),
        path: Some(change.path.clone()),
        elapsed_ms: None,
        run_id: None,
        node_id: None,
    }
}

fn artifact_event(artifact: &ArtifactEntry) -> TimelineEvent {
    let sha = artifact
        .sha256
        .as_deref()
        .filter(|value| !value.is_empty())
        .map(|value| value.chars().take(10).collect::<String>())
        .unwrap_or_default();
    TimelineEvent {
        id: format!("artifact:{}:{}", artifact.ts, artifact.path),
        kind: "artifact",
        lane: "change",
        ts_ms: artifact.ts.saturating_mul(1000),
        label: artifact.name.clone(),
        status: artifact.kind.clone(),
        detail: if sha.is_empty() {
            format_bytes(artifact.size)
        } else {
            format!("{} · {}", format_bytes(artifact.size), sha)
        },
        source: "artifact_ledger",
        tool: None,
        path: Some(artifact.path.clone()),
        elapsed_ms: None,
        run_id: None,
        node_id: None,
    }
}

fn format_bytes(size: u64) -> String {
    if size < 1024 {
        format!("{size} B")
    } else if size < 1024 * 1024 {
        format!("{:.1} KB", size as f64 / 1024.0)
    } else {
        format!("{:.1} MB", size as f64 / (1024.0 * 1024.0))
    }
}

fn truncate(text: &str, max: usize) -> String {
    let flat = text.replace(['\r', '\n'], " ").trim().to_string();
    if flat.chars().count() <= max {
        return flat;
    }
    let mut out: String = flat.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn bus_event(env: &Envelope) -> Option<TimelineEvent> {
    let payload = env.payload.as_object()?;
    let ts_ms = env.ts.timestamp_millis();
    match env.r#type {
        EventType::Approval => {
            let id = payload
                .get("approval_id")
                .or_else(|| payload.get("id"))
                .and_then(Value::as_str)
                .unwrap_or("approval");
            let tool = payload
                .get("tool")
                .or_else(|| payload.get("tool_name"))
                .and_then(Value::as_str)
                .unwrap_or("approval");
            let resolution = payload.get("resolution").and_then(Value::as_str);
            let approved = payload.get("approved").and_then(Value::as_bool);
            let elevated_skip = payload
                .get("elevated_skip")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let status = if elevated_skip {
                "skipped"
            } else {
                match (resolution, approved) {
                    (Some("approved"), _) | (None, Some(true)) => "approved",
                    (Some("denied"), _) | (None, Some(false)) => "denied",
                    _ => "pending",
                }
            };
            let risk = payload.get("risk").and_then(Value::as_str).unwrap_or("");
            let reason = payload.get("reason").and_then(Value::as_str).unwrap_or("");
            Some(TimelineEvent {
                id: format!("approval:{id}:{status}:{ts_ms}"),
                kind: "approval",
                lane: "approval",
                ts_ms,
                label: format!("审批 · {tool}"),
                status: status.to_string(),
                detail: truncate(
                    &[risk.to_string(), reason.to_string()]
                        .into_iter()
                        .filter(|part| !part.is_empty())
                        .collect::<Vec<_>>()
                        .join(" · "),
                    160,
                ),
                source: "event_bus",
                tool: Some(tool.to_string()),
                path: None,
                elapsed_ms: None,
                run_id: None,
                node_id: Some(id.to_string()),
            })
        }
        EventType::Progress => {
            if payload.get("kind").and_then(Value::as_str) != Some("orchestration") {
                return None;
            }
            let phase = payload
                .get("phase")
                .and_then(Value::as_str)
                .unwrap_or("progress");
            let run_id = payload
                .get("runId")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let member_id = payload
                .get("memberId")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let role = payload.get("role").and_then(Value::as_str).unwrap_or("");
            let tool = payload.get("tool").and_then(Value::as_str).unwrap_or("");
            let error = payload.get("error").and_then(Value::as_str).unwrap_or("");
            let (label, status) = match phase {
                "run_started" => ("编排开始".to_string(), "running"),
                "run_completed" => ("编排完成".to_string(), "ok"),
                "run_failed" => (
                    if error.is_empty() {
                        "编排失败".to_string()
                    } else {
                        format!("编排失败 · {}", truncate(error, 100))
                    },
                    "error",
                ),
                "lead_synthesizing" => ("主智能体综合成员结果".to_string(), "running"),
                "member_started" => (
                    if role.is_empty() {
                        "成员开始".to_string()
                    } else {
                        format!("成员开始 · {role}")
                    },
                    "running",
                ),
                "member_completed" => (
                    if role.is_empty() {
                        "成员完成".to_string()
                    } else {
                        format!("成员完成 · {role}")
                    },
                    "ok",
                ),
                "tool_call" => (
                    if tool.is_empty() {
                        "成员调用工具".to_string()
                    } else {
                        format!("调用 {tool}")
                    },
                    "running",
                ),
                "tool_result" => (
                    if tool.is_empty() {
                        "成员工具返回".to_string()
                    } else {
                        format!("{tool} 返回")
                    },
                    "ok",
                ),
                _ => (format!("编排进度 · {phase}"), "running"),
            };
            Some(TimelineEvent {
                id: format!("orch:{run_id}:{member_id}:{phase}:{ts_ms}"),
                kind: "orchestration",
                lane: "orchestration",
                ts_ms,
                label,
                status: status.to_string(),
                detail: truncate(&format!("{phase} {run_id}"), 160),
                source: "event_bus",
                tool: if tool.is_empty() {
                    None
                } else {
                    Some(tool.to_string())
                },
                path: None,
                elapsed_ms: None,
                run_id: if run_id.is_empty() {
                    None
                } else {
                    Some(run_id)
                },
                node_id: if member_id.is_empty() {
                    None
                } else {
                    Some(member_id)
                },
            })
        }
        EventType::StepStart | EventType::StepFinish => {
            let step = payload
                .get("title")
                .or_else(|| payload.get("step"))
                .or_else(|| payload.get("name"))
                .and_then(Value::as_str)
                .unwrap_or("步骤");
            let running = env.r#type == EventType::StepStart;
            Some(TimelineEvent {
                id: format!("step:{ts_ms}:{}", truncate(step, 60)),
                kind: "step",
                lane: "orchestration",
                ts_ms,
                label: truncate(step, 120),
                status: if running { "running" } else { "ok" }.to_string(),
                detail: "step".to_string(),
                source: "event_bus",
                tool: None,
                path: None,
                elapsed_ms: None,
                run_id: None,
                node_id: None,
            })
        }
        EventType::Error => {
            let label = payload
                .get("title")
                .or_else(|| payload.get("message"))
                .or_else(|| payload.get("error"))
                .and_then(Value::as_str)
                .unwrap_or("错误");
            Some(TimelineEvent {
                id: format!("error:{ts_ms}"),
                kind: "failure",
                lane: "failure",
                ts_ms,
                label: truncate(label, 120),
                status: "error".to_string(),
                detail: truncate(
                    payload
                        .get("code")
                        .and_then(Value::as_str)
                        .unwrap_or("error"),
                    160,
                ),
                source: "event_bus",
                tool: None,
                path: None,
                elapsed_ms: None,
                run_id: None,
                node_id: None,
            })
        }
        EventType::ToolCall => {
            let tool = payload
                .get("tool")
                .or_else(|| payload.get("name"))
                .or_else(|| payload.get("tool_name"))
                .and_then(Value::as_str)
                .unwrap_or("tool");
            Some(TimelineEvent {
                id: format!("live-tool:{ts_ms}:{tool}"),
                kind: "tool",
                lane: "tool",
                ts_ms,
                label: tool.to_string(),
                status: "running".to_string(),
                detail: truncate(
                    payload
                        .get("input")
                        .map(|value| value.to_string())
                        .unwrap_or_default()
                        .as_str(),
                    160,
                ),
                source: "event_bus",
                tool: Some(tool.to_string()),
                path: None,
                elapsed_ms: None,
                run_id: None,
                node_id: None,
            })
        }
        _ => None,
    }
}

fn assemble_events(
    tools: &[ToolRow],
    attempts: &[AttemptRow],
    changes: &[FileChange],
    artifacts: &[ArtifactEntry],
    bus: &[Envelope],
) -> Vec<TimelineEvent> {
    let mut events: Vec<TimelineEvent> = Vec::new();
    for row in tools {
        events.push(tool_event(row));
    }
    for row in attempts {
        if let Some(event) = attempt_event(row) {
            events.push(event);
        }
    }
    for change in changes {
        events.push(file_change_event(change));
    }
    for artifact in artifacts {
        events.push(artifact_event(artifact));
    }
    for env in bus {
        if let Some(event) = bus_event(env) {
            events.push(event);
        }
    }

    // 事件总线里的「进行中工具调用」与已落盘的工具行会重复：同一工具名、
    // 时间相差 ≤3s 视为同一次调用，保留落盘行（它有真实成败与耗时）。
    events.retain(|event| {
        if event.source != "event_bus" || event.kind != "tool" {
            return true;
        }
        let Some(tool) = event.tool.as_deref() else {
            return true;
        };
        !tools
            .iter()
            .any(|row| row.name == tool && (row.ts_ms - event.ts_ms).abs() <= TOOL_DEDUPE_MS)
    });

    events.sort_by(|left, right| {
        left.ts_ms
            .cmp(&right.ts_ms)
            .then_with(|| left.id.cmp(&right.id))
    });
    events
}

fn count_by_kind<'a>(
    events: impl IntoIterator<Item = &'a TimelineEvent>,
) -> serde_json::Map<String, Value> {
    let mut counts = serde_json::Map::new();
    for event in events {
        let key = event.kind.to_string();
        let next = counts.get(&key).and_then(Value::as_u64).unwrap_or(0) + 1;
        counts.insert(key, json!(next));
    }
    counts
}

/// `sessions.timeline { session|sessionKey, since?, until?, limit? }`
pub fn timeline(params: &Value, bus: &EventBus) -> Value {
    let session = params
        .get("session")
        .or_else(|| params.get("sessionKey"))
        .or_else(|| params.get("session_key"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let Some(session) = session else {
        return json!({
            "ok": false,
            "code": "INVALID_REQUEST",
            "error": "sessions.timeline 需要 session（会话键）",
            "events": [],
        });
    };
    let window = Window {
        since_ms: parse_bound(params.get("since")),
        until_ms: parse_bound(params.get("until")),
    };
    let limit = params
        .get("limit")
        .and_then(Value::as_u64)
        .map(|value| (value as usize).clamp(MIN_EVENTS, MAX_EVENTS))
        .unwrap_or(MAX_EVENTS);

    let tools = match load_tool_rows(session) {
        Ok(rows) => rows,
        Err(error) => {
            return json!({
                "ok": false,
                "code": "SESSION_DB_UNAVAILABLE",
                "error": format!("读取时间轴工具记录失败：{error}"),
                "events": [],
            });
        }
    };
    let attempts = match load_attempts(session) {
        Ok(rows) => rows,
        Err(error) => {
            return json!({
                "ok": false,
                "code": "SESSION_DB_UNAVAILABLE",
                "error": format!("读取时间轴轮次记录失败：{error}"),
                "events": [],
            });
        }
    };
    let changes = list_file_changes_for(session, MAX_ROWS);
    let (artifacts, _has_more, _cursor) = list_artifacts(session, None, MAX_ROWS);
    let bus_frames: Vec<Envelope> = bus
        .history_all()
        .into_iter()
        .filter(|env| env.session == session)
        .collect();
    let all = assemble_events(&tools, &attempts, &changes, &artifacts, &bus_frames);

    let in_scope: Vec<&TimelineEvent> = all
        .iter()
        .filter(|event| window.contains(event.ts_ms))
        .collect();
    let mut selected: Vec<&TimelineEvent> = in_scope.clone();
    let mut truncated = false;
    if selected.len() > limit {
        selected = selected.split_off(selected.len() - limit);
        truncated = true;
    }

    let scope_counts = count_by_kind(in_scope.iter().copied());
    let total_counts = count_by_kind(all.iter());
    // 能力由整个时间窗决定，而不是由当前 limit 截断后恰好展示的几行决定。
    let change_in_scope = in_scope
        .iter()
        .any(|event| event.kind == "change" || event.kind == "config");
    let rerun_reason = "后端没有按节点重跑的执行器：chat.retry 只能重跑最后一条未回答的用户消息，\
         不能只重跑框选范围内的某个失败工具节点。请改用「只看该段」或「回退该段改动」。";

    json!({
        "ok": true,
        "session": session,
        "scope": {
            "since": window.since_ms.map(rfc3339),
            "until": window.until_ms.map(rfc3339),
            "sinceMs": window.since_ms,
            "untilMs": window.until_ms,
            "scoped": window.is_scoped(),
        },
        "totals": {
            "events": all.len(),
            "byKind": total_counts,
        },
        "scopeTotals": {
            "events": in_scope.len(),
            "returned": selected.len(),
            "byKind": scope_counts,
            "truncated": truncated,
            "excludedByRange": all.len().saturating_sub(in_scope.len()),
        },
        "events": selected.iter().map(|event| event.to_json()).collect::<Vec<_>>(),
        "capabilities": {
            "view": true,
            "revert": change_in_scope,
            "rerun": false,
            "rerunReason": rerun_reason,
        },
        "sources": {
            "sessionMessages": "sessions.db/session_messages",
            "turnAttempts": "sessions.db/turn_attempts",
            "fileChanges": "tools::file_change ledger",
            "artifacts": "tools::file_change artifact ledger",
            "eventBus": "gateway EventBus（有界内存，最近 2000 条）",
            "busEvents": bus_frames.len(),
        },
        "empty": all.is_empty(),
    })
}

// ── 范围回退 ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
struct PathGroup {
    path: String,
    earliest_kind: String,
    earliest_before: String,
    latest_kind: String,
    latest_after: String,
    rows: usize,
    last_ts: i64,
}

fn group_changes(
    changes: &[FileChange],
    window: &Window,
    paths: Option<&[String]>,
) -> Vec<PathGroup> {
    let mut ordered: Vec<&FileChange> = changes
        .iter()
        .filter(|change| window.contains(change.ts.saturating_mul(1000)))
        .filter(|change| {
            paths
                .map(|list| list.iter().any(|path| path == &change.path))
                .unwrap_or(true)
        })
        .collect();
    ordered.sort_by_key(|change| change.ts);

    let mut groups: Vec<PathGroup> = Vec::new();
    for change in ordered {
        if let Some(group) = groups.iter_mut().find(|group| group.path == change.path) {
            group.latest_kind = change.kind.clone();
            group.latest_after = change.after.clone();
            group.rows += 1;
            group.last_ts = change.ts;
            continue;
        }
        groups.push(PathGroup {
            path: change.path.clone(),
            earliest_kind: change.kind.clone(),
            earliest_before: change.before.clone(),
            latest_kind: change.kind.clone(),
            latest_after: change.after.clone(),
            rows: 1,
            last_ts: change.ts,
        });
    }
    groups
}

fn net_kind(group: &PathGroup) -> &'static str {
    if group.earliest_kind == "create" && group.latest_kind == "delete" {
        // 窗前不存在、窗后也不存在：净变更为空，不能按 delete 恢复出空文件。
        "noop"
    } else if group.earliest_kind == "create" {
        "create"
    } else if group.latest_kind == "delete" {
        "delete"
    } else {
        "modify"
    }
}

/// 可注入根目录的回退核心（单测用临时目录；RPC 用进程 cwd，与既有
/// `workspace.file_changes.revert` 同一口径）。
fn revert_groups_at(root: &Path, groups: &[PathGroup]) -> Value {
    let mut reverted = 0usize;
    let mut already = 0usize;
    let mut failures: Vec<Value> = Vec::new();

    for group in groups {
        let abs = match crate::tools::fs_path::safe_resolve(root, &group.path) {
            Ok(path) => path,
            Err(error) => {
                failures.push(json!({
                    "path": group.path,
                    "code": "path_escape",
                    "error": error.to_string(),
                }));
                continue;
            }
        };
        let kind = net_kind(group);
        match kind {
            "noop" => {
                if abs.exists() {
                    failures.push(json!({
                        "path": group.path,
                        "code": "stale_content",
                        "error": "窗内创建并删除的净变更为空，但目标现已存在；拒绝触碰后续文件",
                    }));
                } else {
                    already += 1;
                }
            }
            "create" => {
                if !abs.exists() {
                    already += 1;
                    continue;
                }
                let current = match std::fs::read_to_string(&abs) {
                    Ok(content) => content,
                    Err(error) => {
                        failures.push(json!({
                            "path": group.path,
                            "code": "read_failed",
                            "error": format!("无法读取当前文件，拒绝删除：{error}"),
                        }));
                        continue;
                    }
                };
                if current != group.latest_after {
                    failures.push(json!({
                        "path": group.path,
                        "code": "stale_content",
                        "error": "文件内容已被后续改动覆盖，拒绝删除（避免误删）",
                    }));
                    continue;
                }
                match std::fs::remove_file(&abs) {
                    Ok(()) => reverted += 1,
                    Err(error) => failures.push(json!({
                        "path": group.path,
                        "code": "revert_failed",
                        "error": error.to_string(),
                    })),
                }
            }
            "delete" => {
                if abs.exists() {
                    failures.push(json!({
                        "path": group.path,
                        "code": "stale_content",
                        "error": "文件已被重新创建，拒绝覆盖",
                    }));
                    continue;
                }
                if let Some(parent) = abs.parent() {
                    if let Err(error) = std::fs::create_dir_all(parent) {
                        failures.push(json!({
                            "path": group.path,
                            "code": "create_parent_failed",
                            "error": format!("无法创建父目录：{error}"),
                        }));
                        continue;
                    }
                }
                match std::fs::write(&abs, &group.earliest_before) {
                    Ok(()) => reverted += 1,
                    Err(error) => {
                        // 新建文件写失败时尽力恢复到写前的不存在状态，避免留下半截文件。
                        let rollback_error = if abs.exists() {
                            std::fs::remove_file(&abs)
                                .err()
                                .map(|rollback| rollback.to_string())
                        } else {
                            None
                        };
                        failures.push(json!({
                            "path": group.path,
                            "code": "revert_failed",
                            "error": error.to_string(),
                            "rollbackError": rollback_error,
                        }));
                    }
                }
            }
            _ => {
                if !abs.exists() {
                    failures.push(json!({
                        "path": group.path,
                        "code": "stale_content",
                        "error": "文件已不存在，缺少可覆盖的目标",
                    }));
                    continue;
                }
                let current = match std::fs::read_to_string(&abs) {
                    Ok(content) => content,
                    Err(error) => {
                        failures.push(json!({
                            "path": group.path,
                            "code": "read_failed",
                            "error": format!("无法读取当前文件，拒绝回退：{error}"),
                        }));
                        continue;
                    }
                };
                if current != group.latest_after {
                    failures.push(json!({
                        "path": group.path,
                        "code": "stale_content",
                        "error": "文件内容已被后续改动覆盖，拒绝回退（避免丢失新改动）",
                    }));
                    continue;
                }
                match std::fs::write(&abs, &group.earliest_before) {
                    Ok(()) => reverted += 1,
                    Err(error) => {
                        let rollback_error = std::fs::write(&abs, &current)
                            .err()
                            .map(|rollback| rollback.to_string());
                        failures.push(json!({
                            "path": group.path,
                            "code": "revert_failed",
                            "error": error.to_string(),
                            "rollbackError": rollback_error,
                        }));
                    }
                }
            }
        }
    }

    let ok = failures.is_empty();
    json!({
        "ok": ok,
        "reverted": reverted,
        "alreadyReverted": already,
        "failed": failures.len(),
        "failures": failures,
        "paths": groups.len(),
        "lastTs": groups.iter().map(|group| group.last_ts).max().unwrap_or(0),
    })
}

/// `sessions.timeline.revert { session, since, until, paths? }`
///
/// 时间窗**必填**：没有窗就等于「回退整段会话」，这是不可接受的默认值。
pub fn revert_range(params: &Value) -> Value {
    let session = params
        .get("session")
        .or_else(|| params.get("sessionKey"))
        .or_else(|| params.get("session_key"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let Some(session) = session else {
        return json!({
            "ok": false,
            "code": "INVALID_REQUEST",
            "error": "sessions.timeline.revert 需要 session（会话键）",
        });
    };
    let since_ms = parse_bound(params.get("since"));
    let until_ms = parse_bound(params.get("until"));
    if since_ms.is_none() || until_ms.is_none() {
        return json!({
            "ok": false,
            "code": "SCOPE_REQUIRED",
            "error": "范围回退必须同时提供 since 与 until；拒绝把「无范围」解释成整段会话",
        });
    }
    let window = Window { since_ms, until_ms };
    if let (Some(since), Some(until)) = (window.since_ms, window.until_ms) {
        if since > until {
            return json!({
                "ok": false,
                "code": "INVALID_RANGE",
                "error": "since 必须早于 until",
            });
        }
    }
    let paths: Option<Vec<String>> = params.get("paths").and_then(Value::as_array).map(|items| {
        items
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .collect()
    });

    let all_changes = list_file_changes_for(session, MAX_ROWS);
    let total_session_changes = all_changes.len();
    let groups = group_changes(&all_changes, &window, paths.as_deref());
    let candidates: usize = groups.iter().map(|group| group.rows).sum();
    let root = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut result = revert_groups_at(&root, &groups);
    if let Some(obj) = result.as_object_mut() {
        obj.insert("session".to_string(), json!(session));
        obj.insert("since".to_string(), json!(window.since_ms.map(rfc3339)));
        obj.insert("until".to_string(), json!(window.until_ms.map(rfc3339)));
        obj.insert("sinceMs".to_string(), json!(window.since_ms));
        obj.insert("untilMs".to_string(), json!(window.until_ms));
        obj.insert("candidates".to_string(), json!(candidates));
        obj.insert(
            "totalSessionChanges".to_string(),
            json!(total_session_changes),
        );
        obj.insert(
            "excludedByRange".to_string(),
            json!(total_session_changes.saturating_sub(candidates)),
        );
    }
    result
}


// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 事件表的列下标与返回条数上下界。
const COL_ATTEMPT: usize = 0;
const MIN_EVENTS: usize = 1;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::file_change::FileChange;

    fn change(path: &str, kind: &str, before: &str, after: &str, ts: i64) -> FileChange {
        FileChange {
            path: path.to_string(),
            kind: kind.to_string(),
            before: before.to_string(),
            after: after.to_string(),
            tool: "write_file".to_string(),
            ts,
            session_key: "timeline-test".to_string(),
        }
    }

    fn tmp_root(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mgt-timeline-{tag}-{}-{}",
            std::process::id(),
            uuid::Uuid::new_v4()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn timeline_window_filters_only_in_range_events() {
        let tools = vec![
            ToolRow {
                ts_ms: 1000,
                name: "read_file".to_string(),
                input: "a.txt".to_string(),
                ok: Some(true),
                elapsed_ms: Some(5),
            },
            ToolRow {
                ts_ms: 5000,
                name: "write_file".to_string(),
                input: "b.txt".to_string(),
                ok: Some(false),
                elapsed_ms: Some(7),
            },
        ];
        let changes = vec![change("c.txt", "modify", "old", "new", 3)];
        let window = Window {
            since_ms: Some(2_000),
            until_ms: Some(6_000),
        };
        let all = assemble_events(&tools, &[], &changes, &[], &[]);
        assert_eq!(all.len(), 3);
        let in_scope: Vec<_> = all
            .iter()
            .filter(|event| window.contains(event.ts_ms))
            .collect();
        assert_eq!(in_scope.len(), 2, "只有 5000ms 工具行与 3000ms 改动在窗内");
        assert!(
            !in_scope.iter().any(|event| event.label == "read_file"),
            "窗外事件不得混入"
        );
    }

    #[test]
    fn orchestration_and_approval_bus_frames_become_timeline_events() {
        let env = Envelope::new(
            EventType::Progress,
            json!({
                "kind": "orchestration",
                "phase": "member_started",
                "runId": "run-1",
                "memberId": "m-1",
                "role": "reviewer",
            }),
            "s1",
        );
        let event = bus_event(&env).expect("编排进度应映射为事件");
        assert_eq!(event.kind, "orchestration");
        assert_eq!(event.lane, "orchestration");
        assert_eq!(event.run_id.as_deref(), Some("run-1"));
        assert_eq!(event.node_id.as_deref(), Some("m-1"));

        let env = Envelope::new(
            EventType::Approval,
            json!({
                "approval_id": "a-1",
                "tool": "shell_exec",
                "risk": "high",
                "resolution": "approved",
                "approved": true,
            }),
            "s1",
        );
        let event = bus_event(&env).expect("审批帧应映射为事件");
        assert_eq!(event.kind, "approval");
        assert_eq!(event.status, "approved");
    }

    #[test]
    fn revert_range_never_touches_changes_outside_the_window() {
        let root = tmp_root("range");
        std::fs::write(root.join("in.txt"), "v3").unwrap();
        std::fs::write(root.join("out.txt"), "b2").unwrap();

        let groups = group_changes(
            &[
                // 窗外：先写入 v1
                change("in.txt", "create", "", "v1", 100),
                // 窗内：v2 → v3
                change("in.txt", "modify", "v2", "v3", 200),
                change("in.txt", "modify", "v3", "v3", 300),
                // 窗外：b2
                change("out.txt", "modify", "b1", "b2", 50),
            ],
            &Window {
                since_ms: Some(150_000),
                until_ms: Some(350_000),
            },
            None,
        );
        let result = revert_groups_at(&root, &groups);
        assert_eq!(result["reverted"], 1, "{result}");
        assert_eq!(result["failed"], 0, "{result}");
        assert_eq!(
            std::fs::read_to_string(root.join("in.txt")).unwrap(),
            "v2",
            "只回退窗内改动：窗前的 v1→v2 仍保留"
        );
        assert_eq!(
            std::fs::read_to_string(root.join("out.txt")).unwrap(),
            "b2",
            "窗外文件不得被改动"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn revert_range_refuses_to_clobber_later_edits() {
        let root = tmp_root("stale");
        std::fs::write(root.join("a.txt"), "v4").unwrap();
        let groups = group_changes(
            &[change("a.txt", "modify", "v2", "v3", 200)],
            &Window {
                since_ms: Some(150_000),
                until_ms: Some(350_000),
            },
            None,
        );
        let result = revert_groups_at(&root, &groups);
        assert_eq!(result["reverted"], 0, "{result}");
        assert_eq!(result["failed"], 1, "{result}");
        assert_eq!(result["failures"][0]["code"], "stale_content");
        assert_eq!(
            std::fs::read_to_string(root.join("a.txt")).unwrap(),
            "v4",
            "后续改动必须原样保留"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn revert_requires_explicit_range() {
        let out = revert_range(&json!({ "session": "s1" }));
        assert_eq!(out["ok"], false);
        assert_eq!(out["code"], "SCOPE_REQUIRED");
    }

    #[test]
    fn create_then_delete_in_the_same_window_does_not_resurrect_an_empty_file() {
        let root = tmp_root("create-delete-noop");
        let groups = group_changes(
            &[
                change("gone.txt", "create", "", "v1", 200),
                change("gone.txt", "delete", "v1", "", 300),
            ],
            &Window {
                since_ms: Some(150_000),
                until_ms: Some(350_000),
            },
            None,
        );
        let result = revert_groups_at(&root, &groups);
        assert_eq!(result["ok"], true, "{result}");
        assert_eq!(result["alreadyReverted"], 1, "{result}");
        assert_eq!(result["reverted"], 0, "{result}");
        assert!(!root.join("gone.txt").exists(), "净变更为空时不得创建文件");
        std::fs::remove_dir_all(root).expect("清理临时目录");
    }

    #[test]
    fn revert_failures_make_the_overall_result_unsuccessful() {
        let root = tmp_root("failure-status");
        let groups = group_changes(
            &[change("../escape.txt", "modify", "old", "new", 200)],
            &Window {
                since_ms: Some(150_000),
                until_ms: Some(350_000),
            },
            None,
        );
        let result = revert_groups_at(&root, &groups);
        assert_eq!(result["ok"], false, "{result}");
        assert_eq!(result["failed"], 1, "{result}");
        assert_eq!(result["failures"][0]["code"], "path_escape");
        std::fs::remove_dir_all(root).expect("清理临时目录");
    }

    #[test]
    fn epoch_boundary_treats_one_trillion_as_milliseconds() {
        assert_eq!(epoch_to_ms(1_000_000_000_000), 1_000_000_000_000);
        assert_eq!(epoch_to_ms(999_999_999_999), 999_999_999_999_000);
    }

    #[test]
    fn config_paths_are_classified_as_config_changes() {
        for path in [
            "config.yaml",
            ".env",
            "settings/app.json",
            "configs/config.toml",
        ] {
            let event = file_change_event(&change(path, "modify", "", "", 1));
            assert_eq!(event.kind, "config", "{path} 应识别为配置项");
        }
    }
}
