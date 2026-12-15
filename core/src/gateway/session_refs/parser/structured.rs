//! 常见 JSON / JSONL 会话导出的保守归一化。
//!
//! 不执行工具参数、不读取附件路径、不请求 URL。识别不了的记录以完整 JSON
//! 原文保存为 `role=unknown`，避免只抽取聊天气泡而丢失事件与元数据。

use serde_json::{json, Value};

use super::markdown::{analyze_content, tool_event};
use super::{
    push_message, source_extra, timestamp_from_value, Context, Document, RefError, RefResult,
    MAX_INLINE_ARTIFACT_BYTES,
};

const MESSAGE_KEYS: &[&str] = &["messages", "items", "entries", "turns", "records", "events"];
const ATTACHMENT_KEYS: &[&str] = &["attachments", "artifacts", "files", "images"];
const TOOL_ARRAY_KEYS: &[&str] = &["toolEvents", "toolCalls", "tool_calls", "functionCalls"];

fn lower(value: &str) -> String {
    value.trim().to_ascii_lowercase()
}

fn first_string<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .find_map(|key| value.get(*key))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

fn update_time(document: &mut Document, value: Option<String>) {
    let Some(value) = value else {
        return;
    };
    if document
        .started_at
        .as_deref()
        .is_none_or(|current| value.as_str() < current)
    {
        document.started_at = Some(value.clone());
    }
    if document
        .ended_at
        .as_deref()
        .is_none_or(|current| value.as_str() > current)
    {
        document.ended_at = Some(value);
    }
}

fn update_metadata(document: &mut Document, value: &Value, allow_identity: bool) {
    if !value.is_object() {
        return;
    }
    if allow_identity && document.title.is_none() {
        document.title = first_string(value, &["title", "sessionTitle", "session_title", "name"])
            .map(ToString::to_string);
    }
    if allow_identity && document.external_id.is_none() {
        document.external_id = first_string(
            value,
            &[
                "sessionId",
                "session_id",
                "externalId",
                "external_id",
                "conversationId",
                "conversation_id",
            ],
        )
        .map(ToString::to_string);
    }
    for key in [
        "createdAt",
        "created_at",
        "startTime",
        "startedAt",
        "timestamp",
        "time",
        "date",
        "updatedAt",
        "endedAt",
    ] {
        if let Some(time) = value.get(key).and_then(timestamp_from_value) {
            update_time(document, Some(time));
        }
    }
}

fn normalized_role(value: &Value, data: &Value) -> Option<String> {
    let role = first_string(data, &["role", "sender", "authorType", "type"])
        .or_else(|| first_string(value, &["role", "sender", "authorType"]))
        .or_else(|| {
            value
                .get("author")
                .and_then(|author| first_string(author, &["role", "name"]))
        })
        .or_else(|| {
            data.get("author")
                .and_then(|author| first_string(author, &["role", "name"]))
        });
    let raw = lower(role?);
    let role = match raw.as_str() {
        "user" | "human" | "prompt" | "input" => "user",
        "assistant" | "agent" | "model" | "ai" | "bot" => "assistant",
        "system" | "developer" => "system",
        "tool" | "function" | "tool_result" | "tool_output" => "tool",
        "unknown" | "raw" | "unparsed" => "unknown",
        _ => return None,
    };
    Some(role.to_string())
}

fn content_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(items) => items
            .iter()
            .map(content_text)
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Object(object) => {
            for key in ["text", "output_text", "input_text", "content", "parts"] {
                if let Some(child) = object.get(key) {
                    let text = content_text(child);
                    if !text.is_empty() {
                        return text;
                    }
                }
            }
            if object
                .get("type")
                .and_then(Value::as_str)
                .is_some_and(|kind| {
                    matches!(
                        lower(kind).as_str(),
                        "function_call"
                            | "tool_call"
                            | "tool_use"
                            | "tool_result"
                            | "function_call_output"
                            | "tool_output"
                    )
                })
            {
                return String::new();
            }
            // 未识别的结构化内容不能被静默丢弃；保留该节点的 JSON 原文。
            serde_json::to_string(value).unwrap_or_default()
        }
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn record_text(value: &Value, data: &Value) -> String {
    for source in [data, value] {
        for key in ["text", "content", "message", "parts", "output", "result"] {
            if let Some(child) = source.get(key) {
                let text = content_text(child);
                if !text.trim().is_empty() {
                    return text;
                }
            }
        }
    }
    String::new()
}

fn parse_arguments(value: &Value) -> Value {
    match value {
        Value::String(raw) => {
            serde_json::from_str(raw).unwrap_or_else(|_| Value::String(raw.clone()))
        }
        other => other.clone(),
    }
}

fn tool_name(value: &Value) -> String {
    first_string(value, &["name", "toolName", "tool_name", "functionName"])
        .or_else(|| {
            value
                .get("function")
                .and_then(|f| first_string(f, &["name"]))
        })
        .unwrap_or("unparsed_tool")
        .to_string()
}

fn tool_from_value(value: &Value, entry: Option<usize>, line: usize) -> super::ToolEvent {
    let name = tool_name(value);
    let function = value.get("function").unwrap_or(&Value::Null);
    let input = ["arguments", "args", "input", "params", "parameters"]
        .iter()
        .find_map(|key| value.get(*key))
        .or_else(|| {
            ["arguments", "input"]
                .iter()
                .find_map(|key| function.get(*key))
        })
        .map(parse_arguments)
        .unwrap_or(Value::Null);
    let output = ["output", "result", "response", "content"]
        .iter()
        .find_map(|key| value.get(*key))
        .cloned()
        .unwrap_or(Value::Null);
    tool_event(&name, input, output, entry, line)
}

fn extract_tools(
    value: &Value,
    data: &Value,
    entry: Option<usize>,
    line: usize,
) -> Vec<super::ToolEvent> {
    let mut out = Vec::new();
    let sources: Vec<&Value> = if std::ptr::eq(value, data) {
        vec![value]
    } else {
        vec![value, data]
    };
    for source in sources {
        if let Some(items) = source.get("content").and_then(Value::as_array) {
            for item in items {
                let kind = first_string(item, &["type"]).unwrap_or("");
                if matches!(
                    lower(kind).as_str(),
                    "tool_use"
                        | "tool_call"
                        | "function_call"
                        | "tool_result"
                        | "function_call_output"
                ) {
                    out.push(tool_from_value(item, entry, line));
                }
            }
        }
        for key in TOOL_ARRAY_KEYS {
            if let Some(items) = source.get(*key).and_then(Value::as_array) {
                for item in items {
                    out.push(tool_from_value(item, entry, line));
                }
            }
        }
        for key in [
            "toolCall",
            "tool_call",
            "function_call",
            "functionCall",
            "toolUse",
            "tool_use",
        ] {
            if let Some(item) = source.get(key) {
                out.push(tool_from_value(item, entry, line));
            }
        }
    }
    out
}

fn attachment_reference(value: &Value) -> Value {
    let target = first_string(
        value,
        &[
            "path",
            "relativePath",
            "relative_path",
            "url",
            "href",
            "target",
            "source",
            "image_url",
            "file_url",
            "download_url",
        ],
    )
    .or_else(|| {
        value
            .get("source")
            .and_then(|source| first_string(source, &["path", "url", "file_id"]))
    })
    .or_else(|| {
        value
            .get("image_url")
            .and_then(|image| first_string(image, &["url"]))
    })
    .unwrap_or("");
    let name =
        first_string(value, &["name", "fileName", "file_name", "label"]).unwrap_or("attachment");
    json!({
        "name": name.chars().take(120).collect::<String>(),
        "reference": target.chars().take(320).collect::<String>(),
        "access": "reference_only_not_read",
        "untrusted": true
    })
}

fn decode_inline_attachment(
    value: &Value,
    context: &mut Context,
    entry: Option<usize>,
) -> RefResult<Option<super::Artifact>> {
    let encoded = first_string(
        value,
        &[
            "dataBase64",
            "data_base64",
            "contentBase64",
            "content_base64",
            "base64",
        ],
    )
    .or_else(|| {
        first_string(value, &["data"]).and_then(|data| {
            data.strip_prefix("data:")
                .and_then(|uri| uri.split_once(','))
                .filter(|(meta, _)| meta.contains(";base64"))
                .map(|(_, payload)| payload)
        })
    });
    let Some(encoded) = encoded else {
        return Ok(None);
    };
    use base64::Engine as _;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(encoded.trim())
        .map_err(|error| {
            RefError::at(
                "SESSION_REF_IMPORT_ATTACHMENT_DECODE_FAILED",
                "attachments.dataBase64",
                format!("附件 base64 解码失败：{error}"),
            )
        })?;
    if bytes.len() > MAX_INLINE_ARTIFACT_BYTES {
        return Err(RefError::at(
            "SESSION_REF_IMPORT_ATTACHMENT_TOO_LARGE",
            "attachments",
            format!("单个内联附件超过 {MAX_INLINE_ARTIFACT_BYTES} 字节"),
        ));
    }
    context.add_inline_artifact(bytes.len())?;
    let name = first_string(value, &["name", "fileName", "file_name"])
        .unwrap_or("attachment")
        .to_string();
    if let Some(expected_size) = value.get("sizeBytes").and_then(Value::as_u64) {
        if expected_size != bytes.len() as u64 {
            return Err(RefError::at(
                "SESSION_REF_IMPORT_ATTACHMENT_SIZE_MISMATCH",
                "attachments.sizeBytes",
                "附件声明大小与内联字节不一致",
            ));
        }
    }
    if let Some(expected_hash) = first_string(value, &["sha256", "sha256Hash", "sha256_hash"]) {
        let actual = super::sha256_hex(&bytes);
        if !expected_hash.eq_ignore_ascii_case(&actual) {
            return Err(RefError::at(
                "SESSION_REF_IMPORT_ATTACHMENT_HASH_MISMATCH",
                "attachments.sha256",
                "附件声明 SHA-256 与内联字节不一致",
            ));
        }
    }
    let mut artifact = super::artifact_from_bytes(name, &bytes, entry);
    if let Some(mime) = first_string(value, &["mime", "mimeType", "mime_type"]) {
        artifact.mime = Some(mime.to_string());
    }
    Ok(Some(artifact))
}

fn extract_attachments(
    value: &Value,
    context: &mut Context,
    entry: Option<usize>,
    references: &mut Vec<Value>,
    artifacts: &mut Vec<super::Artifact>,
) -> RefResult<()> {
    let mut content_items: Vec<Value> = Vec::new();
    if let Some(items) = value.get("content").and_then(Value::as_array) {
        content_items = items
            .iter()
            .filter(|item| {
                first_string(item, &["type"]).is_some_and(|kind| {
                    matches!(lower(kind).as_str(), "image" | "file" | "attachment")
                })
            })
            .cloned()
            .collect();
    }
    for key in ATTACHMENT_KEYS {
        if let Some(items) = value.get(*key).and_then(Value::as_array) {
            content_items.extend(items.iter().cloned());
        }
    }
    for item in &content_items {
        match item {
            Value::String(target) => references.push(json!({
                "name": "attachment",
                "reference": target.chars().take(320).collect::<String>(),
                "access": "reference_only_not_read",
                "untrusted": true
            })),
            Value::Object(_) => {
                if let Some(artifact) = decode_inline_attachment(item, context, entry)? {
                    artifacts.push(artifact);
                } else {
                    references.push(attachment_reference(item));
                }
            }
            _ => references.push(json!({
                "reference": item.to_string(),
                "access": "reference_only_not_read"
            })),
        }
        context.count_attachment();
    }
    Ok(())
}

fn recognized_metadata(kind: &str, value: &Value) -> bool {
    matches!(
        kind,
        "session" | "session_meta" | "session_metadata" | "metadata" | "init" | "system"
    ) && value.get("messages").is_none()
        && value.get("content").is_none()
        && value.get("text").is_none()
}

fn import_record(
    document: &mut Document,
    context: &mut Context,
    value: &Value,
    entry: Option<usize>,
    line: usize,
) -> RefResult<()> {
    update_metadata(document, value, false);
    let payload = value.get("payload");
    let nested_message = value.get("message");
    let data = if payload.is_some_and(Value::is_object) {
        payload.unwrap_or(value)
    } else if nested_message.is_some_and(Value::is_object) {
        nested_message.unwrap_or(value)
    } else {
        value
    };
    let kind = lower(
        first_string(value, &["type", "event", "kind"])
            .or_else(|| first_string(data, &["type", "event", "kind"]))
            .unwrap_or(""),
    );
    let created_at = [value, data].into_iter().find_map(|source| {
        ["timestamp", "createdAt", "created_at", "time", "date"]
            .iter()
            .find_map(|key| source.get(*key))
            .and_then(timestamp_from_value)
    });
    update_time(document, created_at.clone());

    let mut role = normalized_role(value, data);
    let tool_result_content = data
        .get("content")
        .and_then(Value::as_array)
        .is_some_and(|items| {
            items.iter().any(|item| {
                first_string(item, &["type"]).is_some_and(|kind| {
                    matches!(lower(kind).as_str(), "tool_result" | "function_call_output")
                })
            })
        });
    if tool_result_content {
        role = Some("tool".to_string());
    }
    let text = record_text(value, data);
    let mut tools = if std::ptr::eq(value, data) {
        extract_tools(value, data, entry, line)
    } else {
        let mut combined = extract_tools(value, value, entry, line);
        combined.extend(extract_tools(data, data, entry, line));
        combined
    };
    let mut references = Vec::new();
    let mut artifacts = Vec::new();
    if std::ptr::eq(value, data) {
        extract_attachments(value, context, entry, &mut references, &mut artifacts)?;
    } else {
        extract_attachments(value, context, entry, &mut references, &mut artifacts)?;
        extract_attachments(data, context, entry, &mut references, &mut artifacts)?;
    }
    document.artifacts.append(&mut artifacts);

    if text.trim().is_empty() && tools.is_empty() && references.is_empty() {
        if recognized_metadata(&kind, value) || recognized_metadata(&kind, data) {
            return Ok(());
        }
        let raw = serde_json::to_string(value).unwrap_or_else(|_| value.to_string());
        let mut extra = source_extra(entry, Some(line), true);
        extra.insert("rawPreserved".into(), Value::Bool(true));
        if !kind.is_empty() {
            extra.insert("sourceKind".into(), json!(kind));
        }
        push_message(
            document,
            context,
            "unknown",
            raw,
            created_at,
            entry,
            Some(line),
            true,
            Vec::new(),
            extra,
        );
        return Ok(());
    }

    let analysis = analyze_content(&text, entry, context);
    tools.extend(analysis.tool_events);
    if !analysis.attachment_refs.is_empty() {
        references.extend(analysis.attachment_refs);
    }
    let mut extra = source_extra(entry, Some(line), false);
    if !analysis.code_blocks.is_empty() {
        extra.insert("codeBlocks".into(), Value::Array(analysis.code_blocks));
    }
    if !references.is_empty() {
        extra.insert("attachmentReferences".into(), Value::Array(references));
    }
    if !kind.is_empty() {
        extra.insert("sourceKind".into(), json!(kind));
    }
    let role = role.unwrap_or_else(|| {
        if kind.contains("tool") || kind.contains("function") {
            "tool".to_string()
        } else if kind.contains("assistant") || kind.contains("agent") {
            "assistant".to_string()
        } else if kind.contains("user") {
            "user".to_string()
        } else {
            "unknown".to_string()
        }
    });
    let unparsed = role == "unknown";
    push_message(
        document,
        context,
        &role,
        text,
        created_at,
        entry,
        Some(line),
        unparsed,
        tools,
        extra,
    );
    Ok(())
}

fn import_value(
    document: &mut Document,
    context: &mut Context,
    value: &Value,
    entry: Option<usize>,
    line: usize,
    depth: usize,
) -> RefResult<()> {
    if depth > 8 {
        return Err(RefError::at(
            "SESSION_REF_IMPORT_JSON_NESTING",
            "input",
            "会话容器嵌套超过 8 层；请导出为消息数组或 JSONL",
        ));
    }
    if let Some(items) = value.as_array() {
        for item in items {
            import_value(document, context, item, entry, line, depth + 1)?;
        }
        return Ok(());
    }
    let Some(object) = value.as_object() else {
        let raw = value.to_string();
        push_message(
            document,
            context,
            "unknown",
            raw,
            None,
            entry,
            Some(line),
            true,
            Vec::new(),
            source_extra(entry, Some(line), true),
        );
        return Ok(());
    };
    update_metadata(document, value, true);
    for key in MESSAGE_KEYS {
        if let Some(items) = object.get(*key).and_then(Value::as_array) {
            let first_new_message = document.messages.len();
            for item in items {
                import_value(document, context, item, entry, line, depth + 1)?;
            }
            let mut references = Vec::new();
            let mut artifacts = Vec::new();
            extract_attachments(value, context, entry, &mut references, &mut artifacts)?;
            document.artifacts.append(&mut artifacts);
            if !references.is_empty() {
                if let Some(message) = document.messages.get_mut(first_new_message) {
                    let mut attached = message
                        .extra
                        .get("attachmentReferences")
                        .and_then(Value::as_array)
                        .cloned()
                        .unwrap_or_default();
                    attached.extend(references);
                    message
                        .extra
                        .insert("attachmentReferences".into(), Value::Array(attached));
                } else {
                    context.warn("会话级附件引用没有可关联的消息；仅保留在计数中，未读取路径。");
                }
            }
            return Ok(());
        }
    }
    if let Some(sessions) = object.get("sessions").and_then(Value::as_array) {
        for session in sessions {
            import_value(document, context, session, entry, line, depth + 1)?;
        }
        return Ok(());
    }
    import_record(document, context, value, entry, line)
}

fn ensure_nonempty(document: &Document) -> RefResult<()> {
    if document.messages.is_empty() {
        return Err(RefError::at(
            "SESSION_REF_IMPORT_NO_CONTENT",
            "input",
            "未发现可导入的消息、工具事件或原始记录；不生成空会话包",
        ));
    }
    Ok(())
}

pub(super) fn parse_json(
    text: &str,
    entry: Option<usize>,
    context: &mut Context,
) -> RefResult<Document> {
    let value = serde_json::from_str::<Value>(text).map_err(|error| {
        RefError::at(
            "SESSION_REF_IMPORT_JSON_INVALID",
            "input",
            format!("JSON 解析失败：{error}"),
        )
    })?;
    let mut document = Document::default();
    import_value(&mut document, context, &value, entry, 1, 0)?;
    ensure_nonempty(&document)?;
    Ok(document)
}

pub(super) fn parse_jsonl(
    text: &str,
    entry: Option<usize>,
    context: &mut Context,
) -> RefResult<Document> {
    let mut document = Document::default();
    let mut nonempty = 0usize;
    for (index, line) in text.lines().enumerate() {
        let line_no = index + 1;
        if line.trim().is_empty() {
            continue;
        }
        nonempty += 1;
        match serde_json::from_str::<Value>(line) {
            Ok(value) => import_value(&mut document, context, &value, entry, line_no, 0)?,
            Err(error) => {
                context.warn(format!(
                    "{}第 {line_no} 行不是合法 JSON（{error}）；该行已按原文保留为 unknown。",
                    entry.map(|i| format!("ZIP 条目 #{i} ")).unwrap_or_default()
                ));
                push_message(
                    &mut document,
                    context,
                    "unknown",
                    line,
                    None,
                    entry,
                    Some(line_no),
                    true,
                    Vec::new(),
                    source_extra(entry, Some(line_no), true),
                );
            }
        }
    }
    if nonempty == 0 {
        return Err(RefError::at(
            "SESSION_REF_IMPORT_EMPTY",
            "input",
            "JSONL 没有非空记录",
        ));
    }
    ensure_nonempty(&document)?;
    Ok(document)
}
