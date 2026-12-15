//! 交付回执（`task.receipt`）——「改了什么 / 产出了什么 / 验证了什么 / 花了多少」。
//!
//! ## 为什么需要它
//!
//! 此前一回合结束后，用户能看到的只有一段自然语言回复：改了哪些文件要翻「文件更改卡片」、
//! 产物要翻抽屉、工具与耗时散在复盘页、验证到底跑没跑完全没有记录。回执把这些证据
//! **按同一回合聚合成一条**，并显式区分「已验证 / 未验证」——不允许用模型自述冒充验证。
//!
//! ## 数据源（全部是既有真实台账，不新增旁路写入）
//!
//! - `session_messages`：用户/助手轮次、工具名与入参、耗时、成败（`tool_ok`）；
//! - `tools::file_change`：本会话真实落盘的文件改动（含会话键）；
//! - `tools::file_change` 产物台账：本会话登记的产物，并**回查磁盘**是否仍在；
//! - `harness::ledger`：本会话 run 的 token / 模型 / 策略（台账关闭时如实置空）。
//!
//! ## 诚实边界
//!
//! - 「验证通过」只在**确有验证命令记录且全部成功**时给出；没有验证记录就是
//!   `unverified`，绝不因为「模型说跑过了」而变成 `passed`；
//! - `delivery.status=delivered` 只在产物台账、非空合法文件、登记/当前 SHA256、
//!   以及明确的进程 `exitCode=0` 全部对齐时给出；任一缺失均为 `not_delivered` + reasons；
//! - `tool_ok` 为 NULL 的旧数据计入 `unknown`，既不算成功也不算失败；
//! - 回执按**时间窗**（本回合起始用户消息 → 本条助手消息）裁剪，窗口缺失时退化为
//!   整个会话，并在 `scope.degraded` 里如实说明。

use std::path::PathBuf;

use chrono::{DateTime, TimeZone, Utc};
use rusqlite::{Connection, OpenFlags};
use serde_json::{json, Value};

use crate::persistence::config::Config;

/// 单次回执最多列出的文件改动 / 产物条数。
const MAX_ITEMS: usize = 200;
/// 单次回执最多列出的验证命令条数。
const MAX_CHECKS: usize = 50;
/// 验证命令展示长度上限（入参在库里已被截断，这里再收一次，避免卡片被长命令撑爆）。
const MAX_COMMAND_CHARS: usize = 160;

/// 具备「可执行验证」语义的工具：只有这些工具跑的东西才算机器验证。
const VERIFY_TOOLS: &[&str] = &[
    "shell_exec",
    "shell",
    "code_exec",
    "run_command",
    "terminal",
];

/// 验证意图关键词（对工具入参做大小写不敏感匹配）。
///
/// 刻意保守：只认构建/测试/类型检查/静态检查这几类**会返回退出码**的动作。
/// `git status`、`dir`、`echo` 这类不构成验证，不能算进「已验证」。
const VERIFY_HINTS: &[&str] = &[
    "cargo test",
    "cargo build",
    "cargo check",
    "cargo clippy",
    "npm test",
    "npm run test",
    "npm run build",
    "npm run typecheck",
    "npx vitest",
    "vitest",
    "jest",
    "pytest",
    "python -m pytest",
    "python3 -m pytest",
    "go test",
    "go build",
    "dotnet test",
    "mvn test",
    "gradle test",
    "tsc",
    "eslint",
    "ruff check",
    "mypy",
];

fn db_path() -> PathBuf {
    Config::config_dir().join("sessions.db")
}

fn err(msg: impl Into<String>, code: &str) -> Value {
    json!({ "ok": false, "error": msg.into(), "code": code })
}

/// 时间窗（闭开区间：`since <= t <= until`）。
#[derive(Debug, Clone, Default)]
struct Window {
    since: Option<DateTime<Utc>>,
    until: Option<DateTime<Utc>>,
}

impl Window {
    fn contains(&self, ts: DateTime<Utc>) -> bool {
        if let Some(s) = self.since {
            if ts < s {
                return false;
            }
        }
        if let Some(u) = self.until {
            if ts >= u {
                return false;
            }
        }
        true
    }

    fn is_open(&self) -> bool {
        self.since.is_none() && self.until.is_none()
    }
}

/// 解析时间边界：接受 RFC3339 字符串或数字（≥1e12 视为毫秒，否则秒）。
fn parse_bound(raw: Option<&Value>) -> Option<DateTime<Utc>> {
    let v = raw?;
    if let Some(s) = v.as_str() {
        let s = s.trim();
        if s.is_empty() {
            return None;
        }
        if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
            return Some(dt.with_timezone(&Utc));
        }
        if let Ok(epoch) = s.parse::<i64>() {
            return from_epoch(epoch);
        }
        return None;
    }
    from_epoch(v.as_i64()?)
}

fn from_epoch(n: i64) -> Option<DateTime<Utc>> {
    if n > 1_000_000_000_000 {
        Utc.timestamp_millis_opt(n).single()
    } else {
        Utc.timestamp_opt(n, 0).single()
    }
}

/// `task.receipt`：聚合一回合（或整个会话）的交付证据。
///
/// 参数：
/// - `sessionKey`（必填）：会话 key；
/// - `since` / `until`（可选）：RFC3339 或 epoch；缺省为整个会话；
/// - `limit`（可选，1–200，默认 50）：改动 / 产物的展示上限。
pub fn task_receipt(params: &Value) -> Value {
    let session = params
        .get("sessionKey")
        .or_else(|| params.get("session_key"))
        .or_else(|| params.get("session"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let Some(session) = session else {
        return err("缺少 sessionKey", "INVALID_REQUEST");
    };
    for key in ["since", "until"] {
        if params
            .get(key)
            .is_some_and(|value| !value.is_null() && parse_bound(Some(value)).is_none())
        {
            return err(
                format!("{key} 必须是合法 RFC3339 时间或 epoch 秒/毫秒"),
                "INVALID_REQUEST",
            );
        }
    }
    let since = parse_bound(params.get("since"));
    let until = parse_bound(params.get("until"));
    if since
        .as_ref()
        .zip(until.as_ref())
        .is_some_and(|(since, until)| since > until)
    {
        return err("since 不可晚于 until", "INVALID_REQUEST");
    }
    let window = Window { since, until };
    let limit = params
        .get("limit")
        .and_then(Value::as_u64)
        .map(|v| (v as usize).clamp(1, MAX_ITEMS))
        .unwrap_or(50);

    // sessions.db 打不开不是致命错误：文件改动 / 产物 / 台账仍可给出，
    // 只是「会话元信息 + 工具行」缺失，在 gaps 里如实说明。
    let conn = Connection::open_with_flags(db_path(), OpenFlags::SQLITE_OPEN_READ_ONLY).ok();
    receipt_with(conn.as_ref(), session, &window, limit)
}

/// 回合键：把原始参数归一化成与 `session.acceptance.set` 完全一致的字符串。
///
/// 人工接受（Q2）是按回合存的，前端写和回执读必须落在同一个键上；
/// 两侧都走 `parse_bound` → RFC3339，避免 epoch 毫秒与 ISO 串各写一份。
pub(crate) fn window_key_for(params: &Value) -> String {
    window_key(
        parse_bound(params.get("since")),
        parse_bound(params.get("until")),
    )
}

fn window_key(since: Option<DateTime<Utc>>, until: Option<DateTime<Utc>>) -> String {
    crate::session::acceptance::turn_key(
        &since.map(|t| t.to_rfc3339()).unwrap_or_default(),
        &until.map(|t| t.to_rfc3339()).unwrap_or_default(),
    )
}

/// 可测形态：连接可注入（`None` 表示 sessions.db 不可用）。
fn receipt_with(conn: Option<&Connection>, session: &str, window: &Window, limit: usize) -> Value {
    let mut gaps: Vec<Value> = Vec::new();

    // ── 1) 会话元信息 ──────────────────────────────────────────────────────
    let mut session_meta = json!({ "key": session });
    let mut user_turns = 0u64;
    let mut assistant_turns = 0u64;
    let mut thinking_chars = 0u64;
    let mut tool_calls = 0u64;
    let mut tool_failures = 0u64;
    let mut tool_unknown = 0u64;
    let mut tool_ms = 0u64;
    let mut checks: Vec<Value> = Vec::new();

    match conn {
        None => gaps.push(json!({
            "code": "session_db_unavailable",
            "detail": format!("无法以只读方式打开 {}", db_path().display()),
        })),
        Some(c) => {
            match session_row(c, session) {
                Ok(meta) => session_meta = meta,
                Err(error) => gaps.push(json!({
                    "code": "session_meta_unreadable",
                    "detail": format!("读取会话元信息失败：{error}"),
                })),
            }
            match message_rows(c, session) {
                Err(e) => gaps.push(json!({
                    "code": "history_unreadable",
                    "detail": format!("读取会话消息失败：{e}"),
                })),
                Ok(rows) => {
                    for row in rows {
                        if !in_window(&row.timestamp, window) {
                            continue;
                        }
                        match row.role.as_str() {
                            "user" => user_turns += 1,
                            "assistant" => {
                                assistant_turns += 1;
                                if let Some(t) = row.thinking.as_deref() {
                                    thinking_chars += t.trim().chars().count() as u64;
                                }
                            }
                            "tool" => {
                                tool_calls += 1;
                                match row.tool_ok {
                                    Some(0) => tool_failures += 1,
                                    Some(_) => {}
                                    None => tool_unknown += 1,
                                }
                                if let Some(ms) = row.elapsed_ms.filter(|v| *v >= 0) {
                                    tool_ms += ms as u64;
                                }
                                if let Some(check) = verification_check(&row) {
                                    checks.push(check);
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
    }

    // ── 2) 文件改动（按会话精确归因，再按时间窗裁剪）─────────────────────
    let change_rows = crate::tools::file_change::list_file_changes_for(session, MAX_ITEMS);
    let changes_truncated = change_rows.len() == MAX_ITEMS;
    let changes: Vec<Value> = change_rows
        .into_iter()
        .filter(|c| window.contains(Utc.timestamp_opt(c.ts, 0).single().unwrap_or_else(Utc::now)))
        .take(limit)
        .map(|c| {
            json!({
                "path": c.path,
                "kind": c.kind,
                "tool": c.tool,
                "ts": c.ts,
                "beforeChars": c.before.chars().count(),
                "afterChars": c.after.chars().count(),
            })
        })
        .collect();

    // ── 3) 产物（回查磁盘与内容哈希——登记过 / ok:true 都不等于已交付）─────
    let (artifact_rows, artifacts_truncated, _) =
        crate::tools::file_change::list_artifacts(session, None, MAX_ITEMS);
    let mut present = 0u64;
    let mut missing_paths: Vec<String> = Vec::new();
    let artifacts: Vec<Value> = artifact_rows
        .into_iter()
        .filter(|a| window.contains(Utc.timestamp_opt(a.ts, 0).single().unwrap_or_else(Utc::now)))
        .map(|a| {
            // 展示路径相对工作区；进程 cwd 不是工作区，磁盘核验必须用登记时
            // 保存的绝对路径。旧条目没有 abs_path 时退回原路径（如实判缺失）。
            let disk = a.abs_path.as_deref().unwrap_or(&a.path);
            let path = std::path::Path::new(disk);
            let on_disk = path.is_file();
            let actual_size = std::fs::metadata(path)
                .ok()
                .filter(|metadata| metadata.is_file())
                .map(|metadata| metadata.len());
            let actual_sha256 = crate::tools::file_change::sha256_of(disk);
            let validation_error = if on_disk && actual_size.is_some_and(|size| size > 0) {
                crate::tools::ooxml::validate_office_container(path)
                    .err()
                    .map(|error| error.to_string())
            } else {
                None
            };
            let hash_matches = on_disk
                && matches!(
                    (a.sha256.as_deref(), actual_sha256.as_deref()),
                    (Some(expected), Some(actual)) if expected == actual
                );
            if on_disk {
                present += 1;
            } else {
                missing_paths.push(a.path.clone());
            }
            json!({
                "id": a.id,
                "name": a.name,
                "path": a.path,
                "kind": a.kind,
                "size": a.size,
                "ts": a.ts,
                "present": on_disk,
                "actualSize": actual_size,
                "validationError": validation_error,
                "registeredSha256": a.sha256,
                "actualSha256": actual_sha256,
                "hashMatches": hash_matches,
            })
        })
        .collect();

    // ── 4) 用量（harness 台账；关闭时不编造）──────────────────────────────
    let (ledger, ledger_available) = ledger_budget(session, window);
    if ledger
        .get("truncated")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        gaps.push(json!({
            "code": "usage_window_maybe_incomplete",
            "detail": "harness 仅扫描最近 50 条运行，更早运行未纳入，当前时间窗可能漏计",
        }));
    }
    if !ledger_available {
        gaps.push(json!({
            "code": "usage_ledger_unavailable",
            "detail": "harness 台账不可用，本回合 token / 模型无法归因",
        }));
    }

    // ── 5) 验证状态（证据优先：没有命令记录就是 unverified）────────────────
    let (status, verified_count) = verification_status(&checks);
    let acceptance =
        crate::session::acceptance::get(session, &window_key(window.since, window.until));
    let verification_attested = !checks.is_empty()
        && checks
            .iter()
            .all(|check| check["exitCode"].as_i64() == Some(0));
    let delivery = reconcile_delivery(
        &artifacts,
        artifacts_truncated,
        status,
        verification_attested,
    );
    // 终态只做「三选一」，且人工接受**永远不等于验证通过**：
    // verified 只看机器证据；accepted_unverified 单独一档；其余 unverified / failed。
    let terminal_status = if status == "passed"
        && delivery.get("status").and_then(Value::as_str) == Some("delivered")
    {
        "verified"
    } else if acceptance.is_some() {
        "accepted_unverified"
    } else if status == "failed" {
        "failed"
    } else {
        "unverified"
    };
    let artifacts: Vec<Value> = artifacts.into_iter().take(limit).collect();
    let total_checks = checks.len();
    let checks_truncated = total_checks > MAX_CHECKS;
    if checks_truncated {
        gaps.push(json!({
            "code": "verification_checks_truncated",
            "count": total_checks - MAX_CHECKS,
            "detail": "验证裁决已统计全部检查，展示列表仅保留最早 50 条",
        }));
        checks.truncate(MAX_CHECKS);
    }
    if checks.is_empty() {
        gaps.push(json!({
            "code": "no_verification",
            "detail": "本回合没有可识别的验证命令（构建 / 测试 / 类型检查），产物与改动未经机器验证",
        }));
    }
    if tool_unknown > 0 {
        gaps.push(json!({
            "code": "tool_result_unknown",
            "count": tool_unknown,
            "detail": "部分工具结果缺少成功/失败标记（旧数据），已计入 unknown，不臆测成败",
        }));
    }
    if !changes.is_empty() && checks.is_empty() {
        gaps.push(json!({
            "code": "changes_without_verification",
            "count": changes.len(),
            "detail": "改了文件但没有验证命令，改动是否可用需人工确认",
        }));
    }
    if !missing_paths.is_empty() {
        gaps.push(json!({
            "code": "artifact_missing_on_disk",
            "count": missing_paths.len(),
            "paths": missing_paths,
            "detail": "产物台账里有登记，但文件已不在磁盘（被移动 / 删除 / 由外部清理）",
        }));
    }
    if changes_truncated {
        gaps.push(json!({
            "code": "changes_maybe_truncated",
            "detail": "文件改动先按最近 200 条裁剪再套时间窗，窗口内可能存在未返回的旧改动",
        }));
    }
    if artifacts_truncated {
        gaps.push(json!({
            "code": "artifacts_maybe_truncated",
            "detail": "产物先按最近 200 条裁剪再套时间窗，窗口内可能存在未返回的旧产物",
        }));
    }
    if changes.is_empty()
        && artifacts.is_empty()
        && tool_calls == 0
        && !changes_truncated
        && !artifacts_truncated
    {
        gaps.push(json!({
            "code": "no_deliverables",
            "detail": "本回合没有文件改动、产物或工具调用（纯对话）",
        }));
    }
    if let Some(reasons) = delivery["reasons"].as_array() {
        for reason in reasons {
            let code = reason["code"].as_str().unwrap_or_default();
            let already_covered =
                matches!(code, "artifact_missing" | "artifact_evidence_truncated")
                    || (code == "verification_not_passed" && checks.is_empty());
            if !already_covered {
                gaps.push(reason.clone());
            }
        }
    }

    json!({
        "ok": true,
        "generatedAt": Utc::now().to_rfc3339(),
        "session": session_meta,
        "scope": {
            "since": window.since.map(|t| t.to_rfc3339()),
            "until": window.until.map(|t| t.to_rfc3339()),
            "degraded": window.is_open(),
            "note": if window.is_open() {
                "未提供时间窗：按整个会话聚合"
            } else {
                "按本回合时间窗聚合"
            },
        },
        "counts": {
            "userTurns": user_turns,
            "assistantTurns": assistant_turns,
            "toolCalls": tool_calls,
            "toolFailures": tool_failures,
            "toolUnknown": tool_unknown,
            "thinkingChars": thinking_chars,
            "toolMs": tool_ms,
            "changes": changes.len(),
            "changesTruncated": changes_truncated,
            "artifacts": artifacts.len(),
            "artifactsTruncated": artifacts_truncated,
            "artifactsPresent": present,
        },
        "changes": changes,
        "artifacts": artifacts,
        "delivery": delivery,
        // Q2：人工「接受（未验证）」——独立字段，绝不并入 delivery / verification。
        "acceptance": acceptance,
        "terminalStatus": terminal_status,
        "verification": {
            "status": status,
            "passedChecks": verified_count,
            "totalChecks": total_checks,
            "truncated": checks_truncated,
            "checks": checks,
        },
        "budget": ledger,
        "unattested": gaps,
    })
}

/// 会话元信息（摘要 / 状态 / 项目根 / 创建与更新时间）。
fn session_row(conn: &Connection, session: &str) -> rusqlite::Result<Value> {
    let mut stmt = conn.prepare(
        "SELECT session_id, summary, state, project_path, created_at, updated_at
         FROM sessions WHERE session_id = ?1",
    )?;
    let row = stmt.query_row([session], |r| {
        Ok(json!({
            "key": r.get::<_, String>(0)?,
            "title": r.get::<_, String>(1)?,
            "state": r.get::<_, String>(2)?,
            "projectPath": r.get::<_, Option<String>>(3)?,
            "createdAt": r.get::<_, String>(4)?,
            "updatedAt": r.get::<_, String>(5)?,
        }))
    });
    match row {
        Ok(v) => Ok(v),
        // 会话行缺失（新会话尚未落盘）不是错误：返回只有 key 的最小元信息。
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(json!({ "key": session })),
        Err(e) => Err(e),
    }
}

struct MsgRow {
    role: String,
    thinking: Option<String>,
    tool_name: Option<String>,
    tool_input: Option<String>,
    tool_output: Option<String>,
    elapsed_ms: Option<i64>,
    tool_ok: Option<i64>,
    timestamp: String,
}

fn message_rows(conn: &Connection, session: &str) -> rusqlite::Result<Vec<MsgRow>> {
    let mut stmt = conn.prepare(
        "SELECT role, thinking, tool_name, tool_input, tool_output, elapsed_ms, tool_ok, timestamp
         FROM session_messages WHERE session_id = ?1 ORDER BY id ASC",
    )?;
    let rows = stmt.query_map([session], |r| {
        Ok(MsgRow {
            role: r.get::<_, String>(0)?,
            thinking: r.get::<_, Option<String>>(1)?,
            tool_name: r.get::<_, Option<String>>(2)?,
            tool_input: r.get::<_, Option<String>>(3)?,
            tool_output: r.get::<_, Option<String>>(4)?,
            elapsed_ms: r.get::<_, Option<i64>>(5)?,
            tool_ok: r.get::<_, Option<i64>>(6)?,
            timestamp: r.get::<_, String>(7)?,
        })
    })?;
    rows.collect()
}

/// 时间戳不可解析时**保留**该行：丢掉证据比留一条不精确的证据更危险。
fn in_window(timestamp: &str, window: &Window) -> bool {
    match DateTime::parse_from_rfc3339(timestamp.trim()) {
        Ok(dt) => window.contains(dt.with_timezone(&Utc)),
        Err(_) => true,
    }
}

fn command_text(input: &str) -> String {
    if let Ok(value) = serde_json::from_str::<Value>(input) {
        for key in ["command", "cmd", "code", "data", "input"] {
            if let Some(command) = value.get(key).and_then(Value::as_str) {
                return command.to_string();
            }
        }
    }
    input.to_string()
}

fn executable_token(token: &str) -> &str {
    let token = token.trim_matches(|ch| ch == '\'' || ch == '"');
    let leaf = token.rsplit(['/', '\\']).next().unwrap_or(token);
    leaf.strip_suffix(".exe").unwrap_or(leaf)
}

fn segment_invokes_verifier(segment: &str) -> bool {
    let tokens: Vec<&str> = segment.split_whitespace().collect();
    let mut start = 0usize;
    while start < tokens.len() {
        let token = executable_token(tokens[start]);
        if matches!(token, "command" | "env" | "time" | "nohup" | "cross-env")
            || (token.contains('=') && !token.starts_with('-'))
        {
            start += 1;
            continue;
        }
        break;
    }
    let actual = &tokens[start..];
    VERIFY_HINTS.iter().any(|hint| {
        let expected: Vec<&str> = hint.split_whitespace().collect();
        actual.len() >= expected.len()
            && expected.iter().enumerate().all(|(index, expected)| {
                let token = executable_token(actual[index]);
                token == *expected || (*expected == "test" && token.starts_with("test:"))
            })
    })
}

fn has_verification_invocation(input: &str) -> bool {
    let command = command_text(input);
    let command = command.trim();
    // 管道、分号与多行脚本的进程退出码只代表末尾命令，不能给其中的验证命令背书。
    if command.contains('|') || command.contains(';') || command.contains(['\r', '\n']) {
        return false;
    }
    command.split("&&").any(segment_invokes_verifier)
}

fn process_exit_code(row: &MsgRow) -> Option<i32> {
    let output = row.tool_output.as_deref()?.trim();
    if let Some(start) = output.find("[exit ") {
        return output[start + "[exit ".len()..]
            .split(']')
            .next()?
            .trim()
            .parse::<i32>()
            .ok();
    }
    output
        .split("exitCode=")
        .nth(1)?
        .split_whitespace()
        .next()?
        .trim()
        .parse::<i32>()
        .ok()
}

fn verification_success(row: &MsgRow) -> Option<bool> {
    if row.tool_ok == Some(0) {
        return Some(false);
    }
    if let Some(exit_code) = process_exit_code(row) {
        return Some(exit_code == 0);
    }
    // terminal 的 input 成功只代表写入 PTY，不能证明命令已经跑完。
    if row.tool_name.as_deref() == Some("terminal") {
        return None;
    }
    // 兼容展示区：旧记录沿用工具成败标记；交付裁决另要求 exitCode=0，不采信该自述。
    row.tool_ok.map(|ok| ok != 0)
}

/// 一条工具行是否构成「验证命令」；构成则返回可展示的检查项。
fn verification_check(row: &MsgRow) -> Option<Value> {
    let tool = row.tool_name.as_deref().unwrap_or("");
    if !VERIFY_TOOLS.iter().any(|t| t.eq_ignore_ascii_case(tool)) {
        return None;
    }
    let input = row.tool_input.as_deref().unwrap_or("").trim();
    if input.is_empty() {
        return None;
    }
    if !has_verification_invocation(input) {
        return None;
    }
    Some(json!({
        "tool": tool,
        "command": truncate_chars(input, MAX_COMMAND_CHARS),
        "ok": verification_success(row),
        "exitCode": process_exit_code(row),
        "elapsedMs": row.elapsed_ms.filter(|v| *v >= 0).unwrap_or(0),
    }))
}

/// 验证裁决：`passed` 只在「有检查且全部明确成功」时给出。
fn verification_status(checks: &[Value]) -> (&'static str, u64) {
    if checks.is_empty() {
        return ("unverified", 0);
    }
    let mut passed = 0u64;
    let mut failed = false;
    let mut unknown = false;
    for c in checks {
        match c.get("ok") {
            Some(Value::Bool(true)) => passed += 1,
            Some(Value::Bool(false)) => failed = true,
            _ => unknown = true,
        }
    }
    if failed {
        ("failed", passed)
    } else if unknown {
        // 有检查但成败不明：不能宣称通过。
        ("unknown", passed)
    } else {
        ("passed", passed)
    }
}

fn push_delivery_reason(
    reasons: &mut Vec<Value>,
    code: &str,
    detail: impl Into<String>,
    paths: Vec<String>,
) {
    let count = paths.len();
    let mut reason = json!({ "code": code, "detail": detail.into() });
    if !paths.is_empty() {
        reason["paths"] = json!(paths);
        reason["count"] = json!(count);
    }
    reasons.push(reason);
}

/// 交付唯一裁决：登记账本、当前文件/哈希与机器验证必须同时对齐。
/// 输入只含本函数上方从台账与磁盘现算的事实，不读取 artifact.kind 或助手文本。
fn reconcile_delivery(
    artifacts: &[Value],
    artifacts_truncated: bool,
    verification_status: &str,
    verification_attested: bool,
) -> Value {
    let mut reasons = Vec::new();
    if artifacts.is_empty() {
        push_delivery_reason(
            &mut reasons,
            "artifact_ledger_missing",
            "产物台账没有记录，不能仅凭工具成功或助手自述宣布交付",
            Vec::new(),
        );
    }

    let mut missing = Vec::new();
    let mut empty = Vec::new();
    let mut invalid = Vec::new();
    let mut hash_unrecorded = Vec::new();
    let mut hash_mismatch = Vec::new();
    for artifact in artifacts {
        let path = artifact["path"].as_str().unwrap_or_default().to_string();
        if artifact["present"] != true {
            missing.push(path.clone());
        }
        if artifact["actualSize"].as_u64() == Some(0) {
            empty.push(path.clone());
        }
        if artifact["validationError"].as_str().is_some() {
            invalid.push(path.clone());
        }
        match (
            artifact["registeredSha256"].as_str(),
            artifact["actualSha256"].as_str(),
        ) {
            (None, _) => hash_unrecorded.push(path),
            (Some(_), None) => hash_mismatch.push(path),
            (Some(expected), Some(actual)) if expected != actual => hash_mismatch.push(path),
            _ => {}
        }
    }
    if !missing.is_empty() {
        push_delivery_reason(
            &mut reasons,
            "artifact_missing",
            "已登记产物未在磁盘上找到",
            missing,
        );
    }
    if !empty.is_empty() {
        push_delivery_reason(
            &mut reasons,
            "artifact_empty",
            "已登记产物是空文件，不能视为完成写入",
            empty,
        );
    }
    if !invalid.is_empty() {
        push_delivery_reason(
            &mut reasons,
            "artifact_invalid",
            "产物未通过既有 Office/PDF 容器校验，详细错误见 validationError",
            invalid,
        );
    }
    if !hash_unrecorded.is_empty() {
        push_delivery_reason(
            &mut reasons,
            "artifact_hash_unrecorded",
            "产物台账缺少登记时 SHA256，无法对账",
            hash_unrecorded,
        );
    }
    if !hash_mismatch.is_empty() {
        push_delivery_reason(
            &mut reasons,
            "artifact_hash_mismatch",
            "产物当前 SHA256 与登记值不一致，或文件不可读",
            hash_mismatch,
        );
    }
    if artifacts_truncated {
        push_delivery_reason(
            &mut reasons,
            "artifact_evidence_truncated",
            "产物证据超过读取上限，无法完整对账",
            Vec::new(),
        );
    }
    if verification_status != "passed" {
        reasons.push(json!({
            "code": "verification_not_passed",
            "detail": format!("对外验证状态为 {verification_status}，不是 passed"),
            "status": verification_status,
            "count": 1,
        }));
    } else if !verification_attested {
        reasons.push(json!({
            "code": "verification_unattested",
            "detail": "验证记录缺少明确的进程退出码 0，工具或组件自述不能作为交付证据",
            "status": verification_status,
            "count": 1,
        }));
    }

    json!({
        "status": if reasons.is_empty() { "delivered" } else { "not_delivered" },
        "reasons": reasons,
    })
}

/// 从 harness 台账取本会话（及时间窗内）的 token / 模型 / 策略。
///
/// 返回 `(json, 台账是否可用)`；台账关闭时返回全 null，绝不编造用量。
fn ledger_budget(session: &str, window: &Window) -> (Value, bool) {
    let Some(l) = crate::harness::ledger::global() else {
        return (
            json!({
                "available": false,
                "runs": 0,
                "tokensIn": Value::Null,
                "tokensOut": Value::Null,
                "model": Value::Null,
                "policy": Value::Null,
                "runsElapsedMs": Value::Null,
            }),
            false,
        );
    };
    let Ok((runs, truncated)) = l.query(Some(session), None, 50) else {
        return (
            json!({
                "available": false,
                "runs": 0,
                "tokensIn": Value::Null,
                "tokensOut": Value::Null,
                "model": Value::Null,
                "policy": Value::Null,
                "runsElapsedMs": Value::Null,
            }),
            false,
        );
    };
    let mut tokens_in = 0i64;
    let mut tokens_out = 0i64;
    let mut elapsed = 0i64;
    let mut count = 0u64;
    let mut last_model: Option<String> = None;
    let mut last_policy: Option<String> = None;
    for r in &runs {
        let ts = Utc
            .timestamp_millis_opt(r.started_at_ms)
            .single()
            .unwrap_or_else(Utc::now);
        if !window.contains(ts) {
            continue;
        }
        count += 1;
        tokens_in += r.prompt_tokens;
        tokens_out += r.output_tokens;
        elapsed += r.elapsed_ms.unwrap_or(0);
        if last_model.is_none() && !r.model.trim().is_empty() {
            last_model = Some(r.model.clone());
        }
        if last_policy.is_none() && !r.policy.trim().is_empty() {
            last_policy = Some(r.policy.clone());
        }
    }
    (
        json!({
            "available": true,
            "runs": count,
            "tokensIn": tokens_in,
            "tokensOut": tokens_out,
            "model": last_model,
            "policy": last_policy,
            "runsElapsedMs": elapsed,
            "truncated": truncated,
        }),
        true,
    )
}

fn truncate_chars(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::persistence::session::SessionManager;

    fn temp_db() -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("marg_receipt_{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        (dir.clone(), dir.join("sessions.db"))
    }

    /// 只有工具行、没有验证命令 → `unverified`，且 gaps 明确说明「未验证」。
    #[test]
    fn receipt_without_verification_is_unverified() {
        let (dir, path) = temp_db();
        let mut mgr = SessionManager::new(&path);
        mgr.init().unwrap();
        let sk = format!("rcpt-unverified-{}", uuid::Uuid::new_v4());
        mgr.append_message(&sk, "user", "改一下", "2026-10-25T10:00:00Z", None)
            .unwrap();
        mgr.append_tool_message(
            &sk,
            "read_file",
            "a.txt",
            "ok",
            Some(12),
            Some(true),
            "2026-10-25T10:00:01Z",
        )
        .unwrap();
        mgr.append_message_with(
            &sk,
            "assistant",
            "改好了",
            "2026-10-25T10:00:02Z",
            None,
            None,
        )
        .unwrap();

        let conn = Connection::open(&path).unwrap();
        let out = receipt_with(Some(&conn), &sk, &Window::default(), 50);
        assert_eq!(out["ok"], true);
        assert_eq!(out["verification"]["status"], "unverified");
        assert_eq!(out["counts"]["toolCalls"], 1);
        assert_eq!(out["counts"]["assistantTurns"], 1);
        let gaps = out["unattested"].as_array().unwrap();
        assert!(gaps.iter().any(|g| g["code"] == "no_verification"));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 有验证命令且全部成功 → `passed`；任一失败 → `failed`。
    #[test]
    fn verification_status_follows_recorded_exit_marks() {
        let (dir, path) = temp_db();
        let mut mgr = SessionManager::new(&path);
        mgr.init().unwrap();
        let ok_sk = format!("rcpt-pass-{}", uuid::Uuid::new_v4());
        mgr.append_tool_message(
            &ok_sk,
            "shell_exec",
            "cargo test",
            "ok",
            Some(900),
            Some(true),
            "2026-10-25T10:00:00Z",
        )
        .unwrap();
        let fail_sk = format!("rcpt-fail-{}", uuid::Uuid::new_v4());
        mgr.append_tool_message(
            &fail_sk,
            "shell_exec",
            "cargo test",
            "boom",
            Some(900),
            Some(false),
            "2026-10-25T10:00:00Z",
        )
        .unwrap();

        let conn = Connection::open(&path).unwrap();
        let pass = receipt_with(Some(&conn), &ok_sk, &Window::default(), 50);
        assert_eq!(pass["verification"]["status"], "passed");
        assert_eq!(pass["verification"]["checks"][0]["command"], "cargo test");

        let fail = receipt_with(Some(&conn), &fail_sk, &Window::default(), 50);
        assert_eq!(fail["verification"]["status"], "failed");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 非验证类命令（`dir` / `git status`）不得被算成验证证据。
    #[test]
    fn non_verification_shell_commands_are_ignored() {
        let (dir, path) = temp_db();
        let mut mgr = SessionManager::new(&path);
        mgr.init().unwrap();
        let sk = format!("rcpt-nonverify-{}", uuid::Uuid::new_v4());
        mgr.append_tool_message(
            &sk,
            "shell_exec",
            "dir",
            "files",
            Some(5),
            Some(true),
            "2026-10-25T10:00:00Z",
        )
        .unwrap();
        let conn = Connection::open(&path).unwrap();
        let out = receipt_with(Some(&conn), &sk, &Window::default(), 50);
        assert_eq!(out["verification"]["status"], "unverified");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 时间窗之外的证据不得计入本回合回执。
    #[test]
    fn window_excludes_earlier_turns() {
        let (dir, path) = temp_db();
        let mut mgr = SessionManager::new(&path);
        mgr.init().unwrap();
        let sk = format!("rcpt-window-{}", uuid::Uuid::new_v4());
        mgr.append_tool_message(
            &sk,
            "shell_exec",
            "cargo test",
            "ok",
            Some(900),
            Some(true),
            "2026-10-25T09:00:00Z",
        )
        .unwrap();
        mgr.append_tool_message(
            &sk,
            "shell_exec",
            "dir",
            "x",
            Some(5),
            Some(true),
            "2026-10-25T11:00:00Z",
        )
        .unwrap();
        let conn = Connection::open(&path).unwrap();
        let window = Window {
            since: parse_bound(Some(&json!("2026-10-25T10:00:00Z"))),
            until: None,
        };
        let out = receipt_with(Some(&conn), &sk, &window, 50);
        assert_eq!(out["counts"]["toolCalls"], 1, "只有 11:00 那条落在窗内");
        assert_eq!(out["verification"]["status"], "unverified");
        assert_eq!(out["scope"]["degraded"], false);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 文件改动按会话归因：其它会话的改动绝不出现在回执里。
    #[test]
    fn changes_are_scoped_to_session() {
        let (dir, path) = temp_db();
        let mut mgr = SessionManager::new(&path);
        mgr.init().unwrap();
        let sk = format!("rcpt-changes-{}", uuid::Uuid::new_v4());
        mgr.append_message(&sk, "user", "写文件", "2026-10-25T10:00:00Z", None)
            .unwrap();
        crate::tools::file_change::record_file_change_for(
            &sk,
            "mine.txt",
            "create",
            "",
            "hi",
            "write_file",
        );
        crate::tools::file_change::record_file_change_for(
            "someone-else",
            "theirs.txt",
            "create",
            "",
            "hi",
            "write_file",
        );

        let conn = Connection::open(&path).unwrap();
        let out = receipt_with(Some(&conn), &sk, &Window::default(), 50);
        let paths: Vec<&str> = out["changes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| c["path"].as_str().unwrap_or_default())
            .collect();
        assert!(paths.contains(&"mine.txt"), "{paths:?}");
        assert!(
            !paths.contains(&"theirs.txt"),
            "其它会话的改动不得混入: {paths:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn verification_uses_process_exit_and_never_drops_checks_after_display_cap() {
        let (dir, path) = temp_db();
        let mut mgr = SessionManager::new(&path);
        mgr.init().unwrap();
        let sk = format!("rcpt-many-checks-{}", uuid::Uuid::new_v4());
        for index in 0..=MAX_CHECKS {
            mgr.append_tool_message(
                &sk,
                "shell_exec",
                "cargo test",
                &if index == MAX_CHECKS {
                    "[exit 1]".to_string()
                } else {
                    "[exit 0]".to_string()
                },
                Some(5),
                Some(true),
                "2026-10-25T10:00:00Z",
            )
            .unwrap();
        }
        let conn = Connection::open(&path).unwrap();
        let out = receipt_with(Some(&conn), &sk, &Window::default(), 50);
        assert_eq!(out["verification"]["status"], "failed");
        assert_eq!(out["verification"]["passedChecks"], MAX_CHECKS);
        assert_eq!(out["verification"]["totalChecks"], MAX_CHECKS + 1);
        assert_eq!(out["verification"]["truncated"], true);
        assert_eq!(
            out["verification"]["checks"].as_array().unwrap().len(),
            MAX_CHECKS
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn verification_intent_rejects_echo_and_ambiguous_pipelines() {
        assert!(has_verification_invocation("cargo test --workspace"));
        assert!(has_verification_invocation("npm run test:unit"));
        assert!(has_verification_invocation(r#"{"command":"cargo test"}"#));
        assert!(!has_verification_invocation("echo cargo test"));
        assert!(!has_verification_invocation("printf 'cargo test'"));
        assert!(!has_verification_invocation("cargo test | tail -5"));
    }

    #[test]
    fn invalid_window_is_rejected_and_until_is_exclusive() {
        let out = task_receipt(&json!({"sessionKey":"s", "since":"not-a-time"}));
        assert_eq!(out["ok"], false);
        assert_eq!(out["code"], "INVALID_REQUEST");
        let until = parse_bound(Some(&json!("2026-10-25T10:00:00Z"))).unwrap();
        let window = Window {
            since: None,
            until: Some(until),
        };
        assert!(!window.contains(until));
    }

    #[test]
    fn delivery_requires_registered_matching_artifacts_and_passed_verification() {
        let (dir, path) = temp_db();
        let mut mgr = SessionManager::new(&path);
        mgr.init().unwrap();
        let good = format!("rcpt-delivery-good-{}", uuid::Uuid::new_v4());
        let mismatch = format!("rcpt-delivery-mismatch-{}", uuid::Uuid::new_v4());
        let unrecorded_hash = format!("rcpt-delivery-unrecorded-hash-{}", uuid::Uuid::new_v4());
        let unregistered = format!("rcpt-delivery-unregistered-{}", uuid::Uuid::new_v4());
        let unverified = format!("rcpt-delivery-unverified-{}", uuid::Uuid::new_v4());
        for sk in [&good, &mismatch, &unrecorded_hash, &unregistered] {
            mgr.append_tool_message(
                sk,
                "shell_exec",
                "cargo test",
                "[exit 0]",
                Some(5),
                Some(true),
                "2026-10-25T10:00:00Z",
            )
            .unwrap();
        }

        let good_file = dir.join("good.txt");
        std::fs::write(&good_file, "good").unwrap();
        crate::tools::file_change::record_artifact_with_session(
            &good,
            &good_file.to_string_lossy(),
            "delivered",
        );

        let mismatch_file = dir.join("mismatch.txt");
        std::fs::write(&mismatch_file, "before").unwrap();
        crate::tools::file_change::record_artifact_with_session(
            &mismatch,
            &mismatch_file.to_string_lossy(),
            "delivered",
        );
        std::fs::write(&mismatch_file, "after").unwrap();

        let unrecorded_file = dir.join("unrecorded.txt");
        crate::tools::file_change::record_artifact_with_session(
            &unrecorded_hash,
            &unrecorded_file.to_string_lossy(),
            "delivered",
        );
        std::fs::write(&unrecorded_file, "created after registration").unwrap();

        let unverified_file = dir.join("unverified.txt");
        std::fs::write(&unverified_file, "unverified").unwrap();
        crate::tools::file_change::record_artifact_with_session(
            &unverified,
            &unverified_file.to_string_lossy(),
            "delivered",
        );

        let conn = Connection::open(&path).unwrap();
        let delivered = receipt_with(Some(&conn), &good, &Window::default(), 50);
        assert_eq!(delivered["delivery"]["status"], "delivered");
        assert_eq!(delivered["delivery"]["reasons"], json!([]));
        assert_eq!(delivered["artifacts"][0]["hashMatches"], true);

        let changed = receipt_with(Some(&conn), &mismatch, &Window::default(), 50);
        assert_eq!(changed["delivery"]["status"], "not_delivered");
        assert!(changed["delivery"]["reasons"]
            .as_array()
            .unwrap()
            .iter()
            .any(|reason| reason["code"] == "artifact_hash_mismatch"));

        let no_hash = receipt_with(Some(&conn), &unrecorded_hash, &Window::default(), 50);
        assert_eq!(no_hash["delivery"]["status"], "not_delivered");
        assert!(no_hash["delivery"]["reasons"]
            .as_array()
            .unwrap()
            .iter()
            .any(|reason| reason["code"] == "artifact_hash_unrecorded"));

        let no_ledger = receipt_with(Some(&conn), &unregistered, &Window::default(), 50);
        assert_eq!(no_ledger["delivery"]["status"], "not_delivered");
        assert!(no_ledger["delivery"]["reasons"]
            .as_array()
            .unwrap()
            .iter()
            .any(|reason| reason["code"] == "artifact_ledger_missing"));

        let no_verification = receipt_with(Some(&conn), &unverified, &Window::default(), 50);
        assert_eq!(no_verification["delivery"]["status"], "not_delivered");
        assert!(no_verification["delivery"]["reasons"]
            .as_array()
            .unwrap()
            .iter()
            .any(|reason| reason["code"] == "verification_not_passed"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn delivery_rejects_self_reported_verification_without_process_exit_code() {
        let (dir, path) = temp_db();
        let mut mgr = SessionManager::new(&path);
        mgr.init().unwrap();
        let sk = format!("rcpt-delivery-self-report-{}", uuid::Uuid::new_v4());
        let artifact = dir.join("self-report.txt");
        std::fs::write(&artifact, "payload").unwrap();
        crate::tools::file_change::record_artifact_with_session(
            &sk,
            &artifact.to_string_lossy(),
            "delivered",
        );
        mgr.append_tool_message(
            &sk,
            "shell_exec",
            "cargo test",
            "ok",
            Some(5),
            Some(true),
            "2026-10-25T10:00:00Z",
        )
        .unwrap();

        let conn = Connection::open(&path).unwrap();
        let out = receipt_with(Some(&conn), &sk, &Window::default(), 50);
        assert_eq!(
            out["verification"]["status"], "passed",
            "旧记录口径保持兼容"
        );
        assert_eq!(out["delivery"]["status"], "not_delivered");
        assert!(out["delivery"]["reasons"]
            .as_array()
            .unwrap()
            .iter()
            .any(|reason| reason["code"] == "verification_unattested"));
        crate::tools::file_change::clear_artifacts(&sk);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn delivery_rejects_empty_artifact_with_matching_hash() {
        let (dir, path) = temp_db();
        let mut mgr = SessionManager::new(&path);
        mgr.init().unwrap();
        let sk = format!("rcpt-delivery-empty-{}", uuid::Uuid::new_v4());
        let artifact = dir.join("empty.txt");
        std::fs::write(&artifact, "").unwrap();
        crate::tools::file_change::record_artifact_with_session(
            &sk,
            &artifact.to_string_lossy(),
            "delivered",
        );
        mgr.append_tool_message(
            &sk,
            "shell_exec",
            "cargo test",
            "[exit 0]",
            Some(5),
            Some(true),
            "2026-10-25T10:00:00Z",
        )
        .unwrap();

        let conn = Connection::open(&path).unwrap();
        let out = receipt_with(Some(&conn), &sk, &Window::default(), 50);
        assert_eq!(out["artifacts"][0]["hashMatches"], true);
        assert_eq!(out["delivery"]["status"], "not_delivered");
        assert!(out["delivery"]["reasons"]
            .as_array()
            .unwrap()
            .iter()
            .any(|reason| reason["code"] == "artifact_empty"));
        crate::tools::file_change::clear_artifacts(&sk);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn delivery_rejects_fake_office_artifact_with_matching_hash() {
        let (dir, path) = temp_db();
        let mut mgr = SessionManager::new(&path);
        mgr.init().unwrap();
        let sk = format!("rcpt-delivery-invalid-office-{}", uuid::Uuid::new_v4());
        let artifact = dir.join("fake.pdf");
        std::fs::write(&artifact, "not a pdf").unwrap();
        crate::tools::file_change::record_artifact_with_session(
            &sk,
            &artifact.to_string_lossy(),
            "delivered",
        );
        mgr.append_tool_message(
            &sk,
            "shell_exec",
            "cargo test",
            "[exit 0]",
            Some(5),
            Some(true),
            "2026-10-25T10:00:00Z",
        )
        .unwrap();

        let conn = Connection::open(&path).unwrap();
        let out = receipt_with(Some(&conn), &sk, &Window::default(), 50);
        assert_eq!(out["artifacts"][0]["hashMatches"], true);
        assert_eq!(out["delivery"]["status"], "not_delivered");
        assert!(out["delivery"]["reasons"]
            .as_array()
            .unwrap()
            .iter()
            .any(|reason| reason["code"] == "artifact_invalid"));
        crate::tools::file_change::clear_artifacts(&sk);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn delivery_truncated_artifact_evidence_cannot_pass() {
        let (dir, path) = temp_db();
        let mut mgr = SessionManager::new(&path);
        mgr.init().unwrap();
        let sk = format!("rcpt-delivery-truncated-{}", uuid::Uuid::new_v4());
        mgr.append_tool_message(
            &sk,
            "shell_exec",
            "cargo test",
            "[exit 0]",
            Some(5),
            Some(true),
            "2026-10-25T10:00:00Z",
        )
        .unwrap();
        for index in 0..=MAX_ITEMS {
            let artifact = dir.join(format!("artifact-{index}.txt"));
            std::fs::write(&artifact, "payload").unwrap();
            crate::tools::file_change::record_artifact_with_session(
                &sk,
                &artifact.to_string_lossy(),
                "delivered",
            );
        }

        let conn = Connection::open(&path).unwrap();
        let out = receipt_with(Some(&conn), &sk, &Window::default(), 50);
        assert_eq!(out["counts"]["artifactsTruncated"], true);
        assert_eq!(out["delivery"]["status"], "not_delivered");
        assert!(out["delivery"]["reasons"]
            .as_array()
            .unwrap()
            .iter()
            .any(|reason| reason["code"] == "artifact_evidence_truncated"));
        crate::tools::file_change::clear_artifacts(&sk);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn delivery_missing_artifact_is_not_delivered_even_when_verification_passed() {
        let (dir, path) = temp_db();
        let mut mgr = SessionManager::new(&path);
        mgr.init().unwrap();
        let sk = format!("rcpt-delivery-missing-{}", uuid::Uuid::new_v4());
        let artifact = dir.join("deleted-deliverable.txt");
        std::fs::write(&artifact, "payload").unwrap();
        crate::tools::file_change::record_artifact_with_session(
            &sk,
            &artifact.to_string_lossy(),
            "delivered",
        );
        mgr.append_tool_message(
            &sk,
            "shell_exec",
            "cargo test",
            "[exit 0]",
            Some(5),
            Some(true),
            "2026-10-25T10:00:00Z",
        )
        .unwrap();
        std::fs::remove_file(&artifact).unwrap();

        let conn = Connection::open(&path).unwrap();
        let out = receipt_with(Some(&conn), &sk, &Window::default(), 50);
        assert_eq!(out["ok"], true, "RPC 读取成功不等于交付成功");
        assert_eq!(out["verification"]["status"], "passed");
        assert_eq!(out["delivery"]["status"], "not_delivered");
        let reasons = out["delivery"]["reasons"].as_array().unwrap();
        assert!(
            reasons
                .iter()
                .any(|reason| reason["code"] == "artifact_missing"),
            "必须明确指出产物缺失：{reasons:?}"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 缺 sessionKey 必须在触碰任何数据源之前拒绝。
    #[test]
    fn missing_session_key_is_invalid_request() {
        let out = task_receipt(&json!({}));
        assert_eq!(out["ok"], false);
        assert_eq!(out["code"], "INVALID_REQUEST");
    }
}
