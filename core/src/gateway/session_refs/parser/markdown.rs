//! Markdown / 纯文本 transcript 的保守启发式解析。
//!
//! 只识别显式角色标记；无法确认的段落保持 `unknown`。启发式不执行代码、
//! 不读取链接目标，也不把工具输出提升为可执行授权。

use std::sync::OnceLock;

use regex::Regex;
use serde_json::{json, Map, Value};

use super::{
    normalize_timestamp, safe_component, source_extra, Context, Document, RefResult,
    MAX_LOCATOR_CHARS,
};

#[derive(Debug, Default, Clone)]
pub(super) struct ContentAnalysis {
    pub code_blocks: Vec<Value>,
    pub tool_events: Vec<super::ToolEvent>,
    pub attachment_refs: Vec<Value>,
}

fn role_word(raw: &str) -> Option<(&'static str, String)> {
    let mut text = raw.trim();
    text = text.trim_start_matches('#').trim();
    text = text.trim_matches(|ch| {
        matches!(
            ch,
            '*' | '_' | '`' | ' ' | '\t' | ':' | '：' | '-' | '–' | '—' | '|' | '｜'
        )
    });
    let lower = text.to_ascii_lowercase();
    let candidates: &[(&[&str], &str)] = &[
        (&["user", "human", "用户", "人类", "提问者"], "user"),
        (
            &[
                "assistant",
                "model",
                "agent",
                "助手",
                "模型",
                "回答者",
                "豆包",
            ],
            "assistant",
        ),
        (&["system", "developer", "系统", "开发者"], "system"),
        (&["tool", "function", "工具", "函数"], "tool"),
        (&["unknown", "raw", "unparsed", "未知", "原文"], "unknown"),
    ];
    for (words, role) in candidates {
        for word in *words {
            let matched = if word.is_ascii() {
                lower == *word
                    || lower.starts_with(&format!("{word} "))
                    || lower.starts_with(&format!("{word}:"))
                    || lower.starts_with(&format!("{word}："))
                    || lower.starts_with(&format!("{word}·"))
                    || lower.starts_with(&format!("{word}｜"))
                    || lower.starts_with(&format!("{word}("))
                    || lower.starts_with(&format!("{word}["))
                    || lower.starts_with(&format!("{word}*"))
                    || lower.starts_with(&format!("{word}_"))
                    || lower.starts_with(&format!("{word}`"))
                    || lower.starts_with(&format!("{word}-"))
            } else {
                text.starts_with(word)
            };
            if matched {
                let detail = text[word.len()..]
                    .trim_matches(|ch| {
                        matches!(
                            ch,
                            '*' | '_' | '`' | ':' | '：' | '-' | '–' | '—' | '·' | '|' | '｜'
                        ) || ch.is_whitespace()
                    })
                    .to_string();
                return Some((role, detail));
            }
        }
    }
    None
}

fn inline_role(line: &str) -> Option<(&'static str, String)> {
    let trimmed = line.trim_start();
    let without_bullet = trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))
        .unwrap_or(trimmed);
    let prefix: String = without_bullet
        .chars()
        .take(80)
        .take_while(|ch| *ch != '\n')
        .collect();
    let has_separator = prefix.contains(':') || prefix.contains('：');
    if !has_separator {
        return None;
    }
    let (head, tail) = prefix.split_once([':', '：'])?;
    let (role, _) = role_word(head)?;
    // 避免把 `system: ...` 之类的普通正文句子误当角色；只接受短角色头。
    if head.trim().len() > 40 || head.contains(' ') && head.split_whitespace().count() > 2 {
        return None;
    }
    let mut content = tail.trim().to_string();
    if let Some(rest) = without_bullet.get(prefix.len()..) {
        content.push_str(rest);
    }
    Some((role, content))
}

fn timestamp_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"\d{4}[-/]\d{1,2}[-/]\d{1,2}(?:[T ]\d{1,2}:\d{2}(?::\d{2}(?:\.\d+)?)?(?:Z|[+-]\d{2}:?\d{2})?)?",
        )
        .expect("timestamp regex must compile")
    })
}

fn extract_timestamp(detail: &str) -> Option<String> {
    let candidate = timestamp_regex().find(detail)?.as_str();
    normalize_timestamp(candidate)
}

fn is_fence(line: &str) -> Option<(usize, char, String)> {
    let trimmed = line.trim_start();
    for (ch, marker) in [('`', "```"), ('~', "~~~")] {
        if let Some(rest) = trimmed.strip_prefix(marker) {
            let count = rest.chars().take_while(|c| *c == ch).count() + 3;
            let info = rest
                .trim_start_matches(ch)
                .trim()
                .chars()
                .take(80)
                .collect();
            return Some((count, ch, info));
        }
    }
    None
}

fn is_closing_fence(line: &str, ch: char, length: usize) -> bool {
    let trimmed = line.trim();
    let marker = ch.to_string().repeat(length);
    trimmed.starts_with(&marker) && trimmed[marker.len()..].trim().is_empty()
}

fn attachment_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"!?\[([^\]]{0,160})\]\(([^)\r\n]{1,500})\)")
            .expect("attachment regex must compile")
    })
}

fn reference_artifact(label: &str, target: &str) -> Option<Value> {
    let target = target.trim().trim_matches('<').trim_matches('>');
    if target.is_empty() || target.chars().any(char::is_control) {
        return None;
    }
    let lower = target.to_ascii_lowercase();
    let (kind, access) = if lower.starts_with("http://") || lower.starts_with("https://") {
        ("url", "not_downloaded")
    } else if lower.starts_with("data:") {
        ("data_uri", "not_decoded")
    } else if lower.starts_with("file:") || target.starts_with('/') || target.contains(":\\") {
        ("local_path", "not_read")
    } else if lower.starts_with("attachment:") {
        ("attachment", "reference_only")
    } else {
        ("relative_path", "not_read")
    };
    let name = safe_component(label, "attachment");
    let name = if name.chars().count() > 120 {
        name.chars().take(120).collect()
    } else {
        name
    };
    Some(json!({
        "name": name,
        "reference": target.chars().take(MAX_LOCATOR_CHARS).collect::<String>(),
        "referenceKind": kind,
        "access": access,
        "untrusted": true
    }))
}

pub(super) fn analyze_content(
    text: &str,
    entry: Option<usize>,
    context: &mut Context,
) -> ContentAnalysis {
    let mut analysis = ContentAnalysis::default();
    let mut fence: Option<(usize, char, String, usize, String)> = None;
    for (line_index, line) in text.lines().enumerate() {
        if let Some((length, ch, info)) = is_fence(line) {
            if let Some((open_len, open_ch, language, start, mut code)) = fence.take() {
                if open_ch == ch && is_closing_fence(line, ch, length.max(open_len)) {
                    let lang = language.split_whitespace().next().unwrap_or("").to_string();
                    context.count_code();
                    analysis.code_blocks.push(json!({
                        "language": lang,
                        "startLine": start,
                        "endLine": line_index + 1,
                        "charCount": code.chars().count(),
                        "sourceEntryIndex": entry,
                        "executed": false
                    }));
                    let lower = lang.to_ascii_lowercase();
                    if matches!(
                        lower.as_str(),
                        "tool"
                            | "tool_call"
                            | "tool-call"
                            | "function"
                            | "function_call"
                            | "function-call"
                            | "tool_result"
                            | "tool-result"
                    ) {
                        let event_name = if lower.contains("result") {
                            "unparsed_tool_result"
                        } else {
                            "unparsed_tool_call"
                        };
                        analysis.tool_events.push(tool_event(
                            event_name,
                            Value::Object(Map::new()),
                            json!({"raw": code, "language": lang, "executed": false}),
                            entry,
                            start,
                        ));
                    }
                    continue;
                }
                code.push_str(line);
                code.push('\n');
                fence = Some((open_len, open_ch, language, start, code));
                continue;
            }
            fence = Some((length, ch, info, line_index + 1, String::new()));
            continue;
        }
        if let Some((open_len, ch, language, start, mut code)) = fence.take() {
            if is_closing_fence(line, ch, open_len) {
                context.count_code();
                analysis.code_blocks.push(json!({
                    "language": language,
                    "startLine": start,
                    "endLine": line_index + 1,
                    "charCount": code.chars().count(),
                    "executed": false
                }));
                continue;
            }
            code.push_str(line);
            code.push('\n');
            fence = Some((open_len, ch, language, start, code));
        }
    }
    if let Some((_, _, language, start, code)) = fence {
        context.warn(format!(
            "{} 第 {start} 行代码围栏未闭合；内容已原样保留，未执行。",
            entry_label(entry)
        ));
        context.count_code();
        analysis.code_blocks.push(json!({
            "language": language,
            "startLine": start,
            "endLine": null,
            "charCount": code.chars().count(),
            "closed": false,
            "executed": false
        }));
    }
    for captures in attachment_regex().captures_iter(text) {
        let label = captures.get(1).map(|m| m.as_str()).unwrap_or("attachment");
        let target = captures.get(2).map(|m| m.as_str()).unwrap_or("");
        if let Some(reference) = reference_artifact(label, target) {
            context.count_attachment();
            analysis.attachment_refs.push(reference);
        }
    }
    analysis
}

fn entry_label(entry: Option<usize>) -> String {
    entry
        .map(|index| format!("ZIP 条目 #{index}"))
        .unwrap_or_else(|| "输入".to_string())
}

pub(super) fn tool_event(
    name: &str,
    input: Value,
    output: Value,
    entry: Option<usize>,
    line: usize,
) -> super::ToolEvent {
    let mut extra = source_extra(entry, Some(line), false);
    extra.insert("executed".into(), Value::Bool(false));
    super::ToolEvent {
        id: String::new(),
        name: safe_component(name, "unparsed_tool"),
        input,
        output,
        trust: super::UNTRUSTED_DATA.to_string(),
        tool_authorization: super::NO_TOOL_AUTHORIZATION.to_string(),
        extra,
    }
}

fn flush(
    document: &mut Document,
    context: &mut Context,
    state: &mut Option<(String, Option<String>, usize, String, String)>,
    entry: Option<usize>,
) {
    let Some((role, created_at, line, detail, body)) = state.take() else {
        return;
    };
    let mut text = body.trim_end().to_string();
    if text.trim().is_empty() && !detail.trim().is_empty() {
        text = detail.clone();
    }
    let analysis = analyze_content(&text, entry, context);
    let mut extra = source_extra(entry, Some(line), role == "unknown");
    if !analysis.code_blocks.is_empty() {
        extra.insert("codeBlocks".into(), Value::Array(analysis.code_blocks));
    }
    if !analysis.attachment_refs.is_empty() {
        extra.insert(
            "attachmentReferences".into(),
            Value::Array(analysis.attachment_refs),
        );
    }
    if role == "unknown" {
        extra.insert("rawPreserved".into(), Value::Bool(true));
    }
    let mut events = analysis.tool_events;
    if role == "tool" {
        events.push(tool_event(
            &detail,
            json!({"raw": text.clone()}),
            Value::Null,
            entry,
            line,
        ));
    }
    super::push_message(
        document,
        context,
        &role,
        text,
        created_at,
        entry,
        Some(line),
        role == "unknown",
        events,
        extra,
    );
}

pub(super) fn parse_text(
    text: &str,
    entry: Option<usize>,
    context: &mut Context,
    markdown: bool,
) -> RefResult<Document> {
    let mut document = Document::default();
    let mut state: Option<(String, Option<String>, usize, String, String)> = None;
    let mut fence: Option<(char, usize)> = None;
    let mut saw_role = false;
    let mut first_heading: Option<String> = None;

    for (index, line) in text.lines().enumerate() {
        let line_no = index + 1;
        if let Some((length, ch, _)) = is_fence(line) {
            match fence {
                Some((open_ch, open_len))
                    if open_ch == ch && is_closing_fence(line, open_ch, open_len) =>
                {
                    fence = None;
                }
                None => {
                    fence = Some((ch, length));
                }
                _ => {}
            }
        }
        if fence.is_none() {
            let heading_role = if markdown || line.trim_start().starts_with('#') {
                role_word(line)
            } else {
                None
            };
            let inline = inline_role(line);
            let has_inline = inline.is_some();
            let detected = heading_role.or(inline);
            if let Some((role, detail)) = detected {
                saw_role = true;
                flush(&mut document, context, &mut state, entry);
                let created_at = extract_timestamp(&detail);
                if document.started_at.is_none() {
                    document.started_at = created_at.clone();
                }
                document.ended_at = created_at.clone().or_else(|| document.ended_at.clone());
                let initial = if has_inline && !detail.is_empty() {
                    detail.clone()
                } else {
                    String::new()
                };
                state = Some((role.to_string(), created_at, line_no, detail, initial));
                continue;
            }
        }
        if state.is_none() {
            if line.trim().is_empty() {
                continue;
            }
            if markdown && first_heading.is_none() {
                if let Some(heading) = line.trim_start().strip_prefix('#') {
                    let title = heading.trim();
                    if !title.is_empty() && role_word(line).is_none() {
                        first_heading = Some(title.to_string());
                        document.title = Some(title.chars().take(240).collect());
                        continue;
                    }
                }
            }
            state = Some((
                "unknown".to_string(),
                None,
                line_no,
                String::new(),
                String::new(),
            ));
        }
        let Some(current) = state.as_mut() else {
            continue;
        };
        if !current.4.is_empty() {
            current.4.push('\n');
        }
        current.4.push_str(line);
    }
    flush(&mut document, context, &mut state, entry);
    if !saw_role && !text.trim().is_empty() {
        context.warn(format!(
            "{}未发现明确角色标记；全文按 role=unknown 的 raw/unparsed 原文保留。",
            entry_label(entry)
        ));
    }
    if text.contains("---") {
        // front matter 不单独执行；其原始文本已经在首条 unknown 消息中保留。
        for line in text.lines().take(40) {
            if let Some((key, value)) = line.split_once(':') {
                let key = key.trim().to_ascii_lowercase();
                let value = value.trim().trim_matches(['"', '\'']);
                match key.as_str() {
                    "title" if document.title.is_none() => {
                        document.title = Some(value.chars().take(240).collect());
                    }
                    "session_id" | "sessionid" | "external_id" | "externalid"
                        if document.title.is_none() =>
                    {
                        document.title =
                            Some(format!("Session {value}").chars().take(240).collect());
                    }
                    "started_at" | "created_at" | "createdat" => {
                        document.started_at = normalize_timestamp(value).or(document.started_at);
                    }
                    "ended_at" | "updated_at" => {
                        document.ended_at = normalize_timestamp(value).or(document.ended_at);
                    }
                    _ => {}
                }
            }
        }
    }
    if document.messages.is_empty() && !text.is_empty() {
        super::push_message(
            &mut document,
            context,
            "unknown",
            text,
            None,
            entry,
            Some(1),
            true,
            Vec::new(),
            source_extra(entry, Some(1), true),
        );
    }
    Ok(document)
}
