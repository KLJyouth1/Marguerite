//! 通用外部会话导入：Markdown / JSON / JSONL / ZIP / 纯文本粘贴。
//!
//! 输入只来自调用方提供的内存字节。解析器不读取 `path`、不下载 URL、不执行
//! 代码或工具调用，也不把 ZIP 解压到文件系统。无法结构化的内容以
//! `role=unknown` 的原始消息保留，并产生显式 warning；不会静默丢弃。

use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use super::model::{
    now_rfc3339, Artifact, Message, Package, Permission, Provenance, Redaction, Selection, Session,
    Source, ToolEvent, MAX_MESSAGE_CHARS, NO_TOOL_AUTHORIZATION, SCHEMA, SCHEMA_VERSION,
    UNTRUSTED_DATA,
};
use super::model::{RefError, RefResult};
use super::sources::{
    resolve_source, validate_selected_filename, SourceResolution, SOURCE_ADAPTER_VERSION,
};

mod archive;
mod markdown;
mod structured;

pub const PARSER_NAME: &str = "universal-session-import";
pub const PARSER_VERSION: &str = SOURCE_ADAPTER_VERSION;
pub const MAX_IMPORT_BYTES: usize = 12 * 1024 * 1024;
pub const MAX_ZIP_ENTRIES: usize = 128;
pub const MAX_ZIP_ENTRY_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_ZIP_UNCOMPRESSED_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_ZIP_COMPRESSION_RATIO: u64 = 200;
pub const MAX_INLINE_ARTIFACT_BYTES: usize = 1024 * 1024;
pub const MAX_INLINE_ARTIFACT_TOTAL: usize = 4 * 1024 * 1024;
const MAX_WARNING_CHARS: usize = 900;
const MAX_LOCATOR_CHARS: usize = 160;

#[derive(Debug, Clone, Copy)]
pub struct ParseOptions<'a> {
    pub bytes: &'a [u8],
    pub format: Option<&'a str>,
    pub filename: Option<&'a str>,
    pub source_product: Option<&'a str>,
    pub external_id: Option<&'a str>,
    pub title: Option<&'a str>,
    pub now_ms: i64,
}

#[derive(Debug, Clone)]
pub struct ParsedImport {
    pub package: Package,
    pub format: &'static str,
    pub file_count: usize,
    pub unparsed_messages: usize,
    pub attachment_references: usize,
    pub code_blocks: usize,
    pub tool_events: usize,
}

#[derive(Debug, Default)]
pub(super) struct Document {
    title: Option<String>,
    external_id: Option<String>,
    file_count: usize,
    started_at: Option<String>,
    ended_at: Option<String>,
    messages: Vec<Message>,
    artifacts: Vec<Artifact>,
}

impl Document {
    fn merge(&mut self, mut other: Document) {
        if self.title.is_none() {
            self.title = other.title.take();
        }
        if self.external_id.is_none() {
            self.external_id = other.external_id.take();
        }
        self.file_count += other.file_count;
        if let Some(started) = other.started_at.take() {
            if self
                .started_at
                .as_deref()
                .is_none_or(|current| started.as_str() < current)
            {
                self.started_at = Some(started);
            }
        }
        if let Some(ended) = other.ended_at.take() {
            if self
                .ended_at
                .as_deref()
                .is_none_or(|current| ended.as_str() > current)
            {
                self.ended_at = Some(ended);
            }
        }
        self.messages.append(&mut other.messages);
        self.artifacts.append(&mut other.artifacts);
    }
}

#[derive(Debug, Default)]
pub(super) struct Context {
    warnings: Vec<String>,
    unparsed_messages: usize,
    attachment_references: usize,
    code_blocks: usize,
    tool_events: usize,
    inline_artifact_bytes: usize,
}

impl Context {
    fn warn(&mut self, message: impl Into<String>) {
        if self.warnings.len() < 100 {
            let mut text = message.into();
            if text.chars().count() > MAX_WARNING_CHARS {
                text = text.chars().take(MAX_WARNING_CHARS).collect();
            }
            self.warnings.push(text);
        }
    }

    fn count_unparsed(&mut self) {
        self.unparsed_messages = self.unparsed_messages.saturating_add(1);
    }

    fn count_attachment(&mut self) {
        self.attachment_references = self.attachment_references.saturating_add(1);
    }

    fn count_code(&mut self) {
        self.code_blocks = self.code_blocks.saturating_add(1);
    }

    fn count_tool(&mut self, count: usize) {
        self.tool_events = self.tool_events.saturating_add(count);
    }

    fn add_inline_artifact(&mut self, bytes: usize) -> RefResult<()> {
        self.inline_artifact_bytes = self.inline_artifact_bytes.saturating_add(bytes);
        if self.inline_artifact_bytes > MAX_INLINE_ARTIFACT_TOTAL {
            return Err(RefError::at(
                "SESSION_REF_IMPORT_ATTACHMENT_TOTAL_TOO_LARGE",
                "attachments",
                format!("内联附件合计超过 {MAX_INLINE_ARTIFACT_TOTAL} 字节"),
            ));
        }
        Ok(())
    }
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn safe_component(value: &str, fallback: &str) -> String {
    let cleaned: String = value
        .chars()
        .filter(|ch| !ch.is_control())
        .take(MAX_LOCATOR_CHARS)
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}

fn normalize_title(value: &str) -> String {
    value
        .chars()
        .filter(|ch| !ch.is_control())
        .take(240)
        .collect::<String>()
        .trim()
        .to_string()
}

pub(super) fn normalize_timestamp(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(raw) {
        return Some(dt.to_utc().to_rfc3339());
    }
    if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(raw, "%Y-%m-%d %H:%M:%S%.f") {
        return Some(naive.and_utc().to_rfc3339());
    }
    for format in ["%Y/%m/%d %H:%M:%S%.f", "%Y-%m-%d", "%Y/%m/%d"] {
        if let Ok(naive) = chrono::NaiveDateTime::parse_from_str(raw, format) {
            return Some(naive.and_utc().to_rfc3339());
        }
    }
    let digits = raw
        .trim_matches(|ch: char| !ch.is_ascii_digit() && ch != '.' && ch != '-')
        .parse::<f64>()
        .ok()?;
    if !digits.is_finite() || digits < 0.0 {
        return None;
    }
    let millis = if digits >= 1e17 {
        (digits / 1e6) as i64
    } else if digits >= 1e14 {
        (digits / 1e3) as i64
    } else if digits >= 1e11 {
        digits as i64
    } else {
        (digits * 1000.0) as i64
    };
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(millis).map(|dt| dt.to_rfc3339())
}

pub(super) fn timestamp_from_value(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => normalize_timestamp(text),
        Value::Number(number) => normalize_timestamp(&number.to_string()),
        _ => None,
    }
}

fn source_extra(entry: Option<usize>, line: Option<usize>, unparsed: bool) -> Map<String, Value> {
    let mut extra = Map::new();
    if let Some(index) = entry {
        extra.insert("sourceEntryIndex".into(), json!(index));
    }
    if let Some(line) = line {
        extra.insert("sourceLine".into(), json!(line));
    }
    if unparsed {
        extra.insert("unparsed".into(), Value::Bool(true));
    }
    extra
}

fn split_text(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= MAX_MESSAGE_CHARS {
        return vec![text.to_string()];
    }
    chars
        .chunks(MAX_MESSAGE_CHARS)
        .map(|chunk| chunk.iter().collect())
        .collect()
}

#[allow(clippy::too_many_arguments)] // 解析器内部装配点；拆结构体会让 4 个调用方同步改签名，收益小于风险
pub(super) fn push_message(
    document: &mut Document,
    context: &mut Context,
    role: &str,
    text: impl AsRef<str>,
    created_at: Option<String>,
    _entry: Option<usize>,
    _line: Option<usize>,
    unparsed: bool,
    tool_events: Vec<ToolEvent>,
    extra: Map<String, Value>,
) {
    let text = text.as_ref();
    let parts = split_text(text);
    if parts.len() > 1 {
        context.warn(format!(
            "消息超过单条 {} 字符，已无损拆成 {} 个连续片段；不是省略。",
            MAX_MESSAGE_CHARS,
            parts.len()
        ));
    }
    let part_count = parts.len();
    for (index, part) in parts.into_iter().enumerate() {
        let mut message_extra = extra.clone();
        if part_count > 1 {
            message_extra.insert("continuationPart".into(), json!(index + 1));
            message_extra.insert("continuationTotal".into(), json!(part_count));
        }
        if unparsed {
            context.count_unparsed();
        }
        let events = if index == 0 {
            tool_events.clone()
        } else {
            Vec::new()
        };
        context.count_tool(events.len());
        document.messages.push(Message {
            id: String::new(),
            role: role.to_string(),
            created_at: created_at.clone(),
            text: part,
            tool_events: events,
            trust: UNTRUSTED_DATA.to_string(),
            tool_authorization: NO_TOOL_AUTHORIZATION.to_string(),
            extra: message_extra,
        });
    }
}

fn resolve_format(format: Option<&str>, filename: Option<&str>, bytes: &[u8]) -> &'static str {
    let explicit = format
        .map(str::trim)
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    match explicit.as_str() {
        "session-ref-package" | "package" | "v1" => return "session-ref-package",
        "markdown" | "md" => return "markdown",
        "json" => return "json",
        "jsonl" | "ndjson" => return "jsonl",
        "zip" => return "zip",
        "text" | "txt" | "plain" => return "text",
        "paste" | "auto" | "" => {}
        _ => {}
    }
    let extension = filename
        .and_then(|name| name.rsplit(['/', '\\']).next())
        .and_then(|name| name.rsplit_once('.'))
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "md" | "markdown" => return "markdown",
        "jsonl" | "ndjson" => return "jsonl",
        "json" => return "json",
        "zip" => return "zip",
        "txt" | "log" => return "text",
        _ => {}
    }
    let trimmed = bytes
        .iter()
        .position(|byte| !byte.is_ascii_whitespace())
        .map(|start| &bytes[start..])
        .unwrap_or(bytes);
    if trimmed.starts_with(b"PK\x03\x04") || trimmed.starts_with(b"PK\x05\x06") {
        "zip"
    } else if trimmed.starts_with(b"{") || trimmed.starts_with(b"[") {
        "json"
    } else {
        "markdown"
    }
}

fn decode_utf8(bytes: &[u8]) -> RefResult<String> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    String::from_utf8(bytes.to_vec()).map_err(|_| {
        RefError::at(
            "SESSION_REF_IMPORT_ENCODING",
            "input",
            "文本输入必须是 UTF-8（可带 BOM）；非 UTF-8 二进制请放入 ZIP 附件",
        )
    })
}

fn parse_document(
    bytes: &[u8],
    format: &str,
    entry: Option<usize>,
    context: &mut Context,
) -> RefResult<Document> {
    match format {
        "zip" => archive::parse_zip(bytes, context),
        "session-ref-package" => Err(RefError::new(
            "SESSION_REF_PACKAGE_HANDLED_AT_TOP_LEVEL",
            "内部解析错误：v1 包应在顶层处理",
        )),
        _ => {
            let text = decode_utf8(bytes)?;
            let mut document = match format {
                "json" => structured::parse_json(&text, entry, context)?,
                "jsonl" => structured::parse_jsonl(&text, entry, context)?,
                "text" => markdown::parse_text(&text, entry, context, false)?,
                _ => markdown::parse_text(&text, entry, context, true)?,
            };
            document.file_count = 1;
            Ok(document)
        }
    }
}

#[allow(clippy::too_many_arguments)] // 解析收口点：8 个参数分别来自解析器上下文与来源判定，拆结构体收益低于改动面
fn finalize_package(
    options: &ParseOptions<'_>,
    format: &'static str,
    source_sha256: String,
    document: Document,
    mut context: Context,
    file_count: usize,
    resolution: SourceResolution,
    input_chars: Option<usize>,
) -> RefResult<ParsedImport> {
    if let Some(warning) = resolution.warning.clone() {
        context.warn(warning);
    }
    let warning_count = context.warnings.len();
    let mut messages = document.messages;
    for (index, message) in messages.iter_mut().enumerate() {
        message.id = format!("msg-{index:04}");
        for (tool_index, event) in message.tool_events.iter_mut().enumerate() {
            event.id = format!("tool-{index:04}-{tool_index:03}");
            event.trust = UNTRUSTED_DATA.to_string();
            event.tool_authorization = NO_TOOL_AUTHORIZATION.to_string();
        }
    }
    let mut artifacts = document.artifacts;
    for (index, artifact) in artifacts.iter_mut().enumerate() {
        artifact.id = format!("artifact-{index:04}");
        artifact.trust = UNTRUSTED_DATA.to_string();
    }
    let declared_product = options
        .source_product
        .map(|value| safe_component(value, ""))
        .filter(|value| !value.is_empty());
    let product = declared_product
        .clone()
        .or_else(|| {
            resolution
                .source_id
                .map(super::sources::product_display_name)
                .map(str::to_string)
        })
        .unwrap_or_else(|| "generic".to_string());
    let external_id = options
        .external_id
        .map(|value| safe_component(value, ""))
        .filter(|value| !value.is_empty())
        .or(document.external_id)
        .unwrap_or_else(|| format!("import-{}", &source_sha256[..16]));
    let title = options
        .title
        .map(normalize_title)
        .filter(|title| !title.is_empty())
        .or_else(|| document.title.as_deref().map(normalize_title))
        .filter(|title| !title.is_empty())
        .unwrap_or_else(|| "Imported external session".to_string());
    let message_chars = messages
        .iter()
        .map(|message| message.text.chars().count())
        .sum::<usize>();
    let unparsed_message_chars = messages
        .iter()
        .filter(|message| message.extra.get("unparsed").and_then(Value::as_bool) == Some(true))
        .map(|message| message.text.chars().count())
        .sum::<usize>();
    let source_extra = Map::from_iter([
        ("sourceId".to_string(), json!(resolution.source_id)),
        ("displayProduct".to_string(), json!(product)),
        ("detection".to_string(), json!(resolution.detection)),
        ("detectionConfidence".to_string(), json!(resolution.confidence)),
        (
            "formatCompatibility".to_string(),
            json!("generic-parser-not-vendor-schema-certified"),
        ),
        (
            "selectionBoundary".to_string(),
            json!("only caller-provided bytes/metadata; no directory scan, cookie/database read, URL fetch or CLI execution"),
        ),
    ]);
    let now = now_rfc3339(options.now_ms);
    let package = Package {
        schema: SCHEMA.to_string(),
        schema_version: SCHEMA_VERSION,
        source: Source {
            product,
            adapter: PARSER_NAME.to_string(),
            adapter_version: PARSER_VERSION.to_string(),
            import_format: Some(format.to_string()),
            extra: source_extra,
        },
        session: Session {
            external_id,
            title,
            started_at: document.started_at,
            ended_at: document.ended_at,
            extra: Map::new(),
        },
        selection: Selection {
            include_tool_events: false,
            ..Selection::default()
        },
        messages,
        artifacts,
        redaction: Redaction {
            status: "none".to_string(),
            ..Redaction::default()
        },
        permission: Permission {
            owner: String::new(),
            subjects: Vec::new(),
            scopes: Vec::new(),
            read_only: true,
            session_key: String::new(),
            workspace_id: None,
            not_before: None,
            expires_at: None,
            grant_id: String::new(),
            authorized_at: None,
            raw: None,
            redacted: None,
            extra: Map::new(),
        },
        provenance: Provenance {
            imported_at: now,
            exported_at: None,
            parser: PARSER_NAME.to_string(),
            parser_version: PARSER_VERSION.to_string(),
            warnings: context.warnings,
            source_sha256: Some(source_sha256),
            extra: Map::from_iter([(
                "importSummary".to_string(),
                json!({
                    "fileCount": file_count,
                    "unparsedMessageCount": context.unparsed_messages,
                    "attachmentReferenceCount": context.attachment_references,
                    "codeBlockCount": context.code_blocks,
                    "toolEventCount": context.tool_events,
                    "inputChars": input_chars,
                    "messageChars": message_chars,
                    "unparsedMessageChars": unparsed_message_chars,
                    "warningCount": warning_count,
                    "rawPreservation": "unrecognized JSON values are retained as compact JSON text; malformed JSONL lines and Markdown paragraphs retain source text, but original whitespace/key order is not guaranteed",
                    "characterCountBoundary": "inputChars counts decoded UTF-8 chars for one text/JSON input and is null for ZIP; messageChars counts stored message text after normalization and long-message splitting, not a byte-for-byte preservation ratio",
                    "externalAccess": "none; paths and URLs are references only and were not read or downloaded"
                }),
            )]),
        },
        ..Package::default()
    };
    // 复用 Task18 的 v1 结构、消息/产物数量、时间、路径与信任校验。
    let package = Package::from_value(serde_json::to_value(package).map_err(|error| {
        RefError::new(
            "SESSION_REF_IMPORT_SERIALIZE",
            format!("生成包失败：{error}"),
        )
    })?)?;
    let tool_events = package
        .messages
        .iter()
        .map(|message| message.tool_events.len())
        .sum();
    Ok(ParsedImport {
        package,
        format,
        file_count,
        unparsed_messages: context.unparsed_messages,
        attachment_references: context.attachment_references,
        code_blocks: context.code_blocks,
        tool_events,
    })
}

/// 解析一段内联字节并返回未入库的 v1 草稿。
pub fn parse_bytes(options: ParseOptions<'_>) -> RefResult<ParsedImport> {
    if options.bytes.is_empty() {
        return Err(RefError::at(
            "SESSION_REF_IMPORT_EMPTY",
            "input",
            "输入为空",
        ));
    }
    if options.bytes.len() > MAX_IMPORT_BYTES {
        return Err(RefError::at(
            "SESSION_REF_IMPORT_TOO_LARGE",
            "input",
            format!(
                "导入原始输入 {} 字节，超过 {} 字节；请显式拆分，不能静默截断",
                options.bytes.len(),
                MAX_IMPORT_BYTES
            ),
        ));
    }
    validate_selected_filename(options.filename)?;
    let source_sha256 = sha256_hex(options.bytes);
    let format = resolve_format(options.format, options.filename, options.bytes);
    if format == "session-ref-package" {
        let value = serde_json::from_slice::<Value>(options.bytes).map_err(|error| {
            RefError::at(
                "SESSION_REF_JSON_INVALID",
                "input",
                format!("SessionRefPackage JSON 无效：{error}"),
            )
        })?;
        let package = Package::from_value(value)?;
        let tool_events = package
            .messages
            .iter()
            .map(|message| message.tool_events.len())
            .sum();
        let attachment_references = package.artifacts.len();
        return Ok(ParsedImport {
            package,
            format,
            file_count: 1,
            unparsed_messages: 0,
            attachment_references,
            code_blocks: 0,
            tool_events,
        });
    }
    let mut context = Context::default();
    let document = parse_document(options.bytes, format, None, &mut context)?;
    let file_count = document.file_count;
    let resolution = resolve_source(
        options.source_product,
        options.filename,
        options.bytes,
        format,
    );
    let input_chars = if format == "zip" {
        None
    } else {
        Some(
            std::str::from_utf8(options.bytes)
                .map(|text| text.chars().count())
                .unwrap_or(0),
        )
    };
    finalize_package(
        &options,
        format,
        source_sha256,
        document,
        context,
        file_count,
        resolution,
        input_chars,
    )
}

/// 解析粘贴文本；不接受文件系统路径或 URL 作为输入。
pub fn parse_paste(
    text: &str,
    source_product: Option<&str>,
    now_ms: i64,
) -> RefResult<ParsedImport> {
    parse_bytes(ParseOptions {
        bytes: text.as_bytes(),
        format: Some("paste"),
        filename: None,
        source_product,
        external_id: None,
        title: None,
        now_ms,
    })
}

/// 供 ZIP 模块创建附件时使用的确定性 MIME 推断；不读取外部路径。
pub(super) fn mime_for_name(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    let extension = lower.rsplit('.').next().unwrap_or("");
    Some(match extension {
        "txt" | "log" => "text/plain",
        "md" | "markdown" => "text/markdown",
        "csv" => "text/csv",
        "json" | "jsonl" => "application/json",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => return None,
    })
}

pub(super) fn artifact_from_bytes(name: String, bytes: &[u8], entry: Option<usize>) -> Artifact {
    let size_bytes = bytes.len() as u64;
    let sha256 = sha256_hex(bytes);
    let mime = mime_for_name(&name).map(str::to_string);
    Artifact {
        id: String::new(),
        name,
        mime,
        size_bytes,
        sha256,
        data_base64: Some(base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            bytes,
        )),
        relative_path: None,
        trust: UNTRUSTED_DATA.to_string(),
        extra: source_extra(entry, None, false),
    }
}

/// 仅用于测试/诊断的稳定格式列表，避免 RPC 与测试各写一份字符串。
pub fn supported_formats() -> &'static [&'static str] {
    &[
        "markdown",
        "json",
        "jsonl",
        "zip",
        "text",
        "paste",
        "session-ref-package",
    ]
}
