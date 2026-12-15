use std::io::Write as _;
use std::path::{Path, PathBuf};

use base64::Engine as _;
use serde_json::json;
use zip::write::SimpleFileOptions;

use marguerite_core::gateway::session_refs::parser::{
    parse_bytes, ParseOptions, MAX_ZIP_ENTRY_BYTES,
};
use marguerite_core::gateway::session_refs::rpc::dispatch_with_store;

const NOW: i64 = 1_796_390_000_000;
const SESSION: &str = "agent:main:webchat:import-test";
const WORKSPACE: &str = "ws-import";

fn options<'a>(
    bytes: &'a [u8],
    format: Option<&'a str>,
    filename: Option<&'a str>,
) -> ParseOptions<'a> {
    ParseOptions {
        bytes,
        format,
        filename,
        source_product: Some("synthetic"),
        external_id: None,
        title: None,
        now_ms: NOW,
    }
}

fn parse(text: &str, format: &str) -> marguerite_core::gateway::session_refs::parser::ParsedImport {
    parse_bytes(options(text.as_bytes(), Some(format), None)).expect("parse")
}

fn error_code(
    result: Result<
        marguerite_core::gateway::session_refs::parser::ParsedImport,
        marguerite_core::gateway::session_refs::model::RefError,
    >,
) -> String {
    result.unwrap_err().code.to_string()
}

fn parse_error(text: &str, format: &str) -> String {
    error_code(parse_bytes(options(text.as_bytes(), Some(format), None)))
}

fn temp_root(label: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "marg-session-import-{label}-{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4().simple()
    ));
    std::fs::create_dir_all(&path).unwrap();
    path
}

fn cleanup(path: &Path) {
    let _ = std::fs::remove_dir_all(path);
}

fn zip_bytes(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut cursor);
        for (name, bytes) in entries {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap();
    }
    cursor.into_inner()
}

#[test]
fn markdown_roles_timestamps_code_and_unparsed_text_are_preserved() {
    let input = r#"# Synthetic migration

**User** 2026-12-05T10:00:00Z
请分析这段代码：

```rust
fn main() { println!("hi"); }
```

[report](reports/report.md)

**Assistant** 2026-12-05T10:01:00Z
结论是保留原文。

Unknown: 无法识别的自由段落。
"#;
    let parsed = parse(input, "markdown");
    let package = &parsed.package;
    assert_eq!(parsed.format, "markdown");
    assert_eq!(parsed.file_count, 1);
    assert_eq!(package.session.title, "Synthetic migration");
    assert_eq!(
        package.session.started_at.as_deref(),
        Some("2026-12-05T10:00:00+00:00")
    );
    assert_eq!(package.messages.len(), 3);
    assert_eq!(package.messages[0].role, "user");
    assert!(package.messages[0].text.contains("fn main()"));
    let code = package.messages[0].extra["codeBlocks"][0].clone();
    assert_eq!(code["language"], "rust");
    assert_eq!(code["executed"], false);
    assert_eq!(
        package.messages[0].extra["attachmentReferences"][0]["referenceKind"],
        "relative_path"
    );
    assert_eq!(
        package.messages[0].extra["attachmentReferences"][0]["access"],
        "not_read"
    );
    assert_eq!(package.messages[1].role, "assistant");
    assert_eq!(package.messages[2].role, "unknown");
    assert!(package.messages[2].text.contains("无法识别的自由段落"));
    assert_eq!(package.messages[2].extra["unparsed"], true);
    assert!(package.messages[2].extra["rawPreserved"] == true);
    let raw_only = parse("没有任何角色标记的原始粘贴文本。", "text");
    assert_eq!(raw_only.package.messages[0].role, "unknown");
    assert!(raw_only
        .package
        .provenance
        .warnings
        .iter()
        .any(|w| w.contains("角色")));
    assert!(package
        .messages
        .iter()
        .all(|m| m.trust == "untrusted_data" && m.tool_authorization == "none"));
}

#[test]
fn json_codex_style_records_tools_and_raw_events_without_losing_content() {
    let value = json!({
        "sessionId": "codex-synthetic-1",
        "title": "Codex synthetic",
        "created_at": "2026-12-05T08:00:00Z",
        "messages": [
            {"role": "user", "content": "read this"},
            {"role": "assistant", "content": [
                {"type": "text", "text": "checking"},
                {"type": "tool_call", "name": "read_file", "arguments": "{\"path\":\"a.txt\"}"}
            ]},
            {"type": "tool_result", "name": "read_file", "content": "safe contents"},
            {"type": "event", "payload": {"kind": "custom", "opaque": {"x": 42}}}
        ]
    });
    let parsed = parse(&value.to_string(), "json");
    let package = &parsed.package;
    assert_eq!(package.session.external_id, "codex-synthetic-1");
    assert_eq!(package.session.title, "Codex synthetic");
    assert_eq!(package.messages.len(), 4);
    assert_eq!(package.messages[0].role, "user");
    assert_eq!(package.messages[1].role, "assistant");
    assert!(package.messages[1].text.contains("checking"));
    assert_eq!(package.messages[1].tool_events.len(), 1);
    let tool = &package.messages[1].tool_events[0];
    assert_eq!(tool.name, "read_file");
    assert_eq!(tool.input["path"], "a.txt");
    assert_eq!(tool.tool_authorization, "none");
    assert_eq!(package.messages[2].role, "tool");
    assert_eq!(package.messages[2].text, "safe contents");
    assert_eq!(package.messages[3].role, "unknown");
    assert!(package.messages[3].text.contains("\"opaque\""));
    assert!(package.messages[3].extra["sourceKind"] == "event");
    assert!(package.messages[3].extra["unparsed"] == true);
}

#[test]
fn jsonl_bad_line_is_retained_and_good_lines_keep_line_numbers() {
    let input = "{\"type\":\"user\",\"text\":\"first\"}\nnot-json\n{\"type\":\"assistant\",\"text\":\"last\"}\n";
    let parsed = parse(input, "jsonl");
    assert_eq!(parsed.package.messages.len(), 3);
    assert_eq!(parsed.package.messages[0].role, "user");
    assert_eq!(parsed.package.messages[1].role, "unknown");
    assert_eq!(parsed.package.messages[1].text, "not-json");
    assert_eq!(parsed.package.messages[1].extra["sourceLine"], 2);
    assert_eq!(parsed.package.messages[2].role, "assistant");
    assert_eq!(parsed.unparsed_messages, 1);
    assert!(parsed
        .package
        .provenance
        .warnings
        .iter()
        .any(|w| w.contains("第 2 行")));

    let empty = error_code(parse_bytes(options(b"\n \n", Some("jsonl"), None)));
    assert_eq!(empty, "SESSION_REF_IMPORT_EMPTY");
    let invalid = parse_error("{not json", "json");
    assert_eq!(invalid, "SESSION_REF_IMPORT_JSON_INVALID");
    let no_content = parse_error("{\"messages\":[]}", "json");
    assert_eq!(no_content, "SESSION_REF_IMPORT_NO_CONTENT");
}

#[test]
fn claude_jsonl_nested_message_and_tool_result_are_not_misclassified() {
    let input = concat!(
        "{\"type\":\"session_meta\",\"sessionId\":\"claude-synthetic-9\"}\n",
        "{\"type\":\"assistant\",\"message\":{\"id\":\"msg_1\",\"role\":\"assistant\",\"content\":[{\"type\":\"text\",\"text\":\"calling\"},{\"type\":\"tool_use\",\"name\":\"Read\",\"input\":{\"file_path\":\"a.txt\"}}]}}\n",
        "{\"type\":\"user\",\"message\":{\"role\":\"user\",\"content\":[{\"type\":\"tool_result\",\"tool_use_id\":\"tool_1\",\"content\":\"file body\"}]}}\n"
    );
    let parsed = parse(input, "jsonl");
    assert_eq!(parsed.package.session.external_id, "claude-synthetic-9");
    assert_eq!(parsed.package.messages.len(), 2);
    assert_eq!(parsed.package.messages[0].role, "assistant");
    assert_eq!(parsed.package.messages[0].tool_events.len(), 1);
    assert_eq!(parsed.package.messages[0].tool_events[0].name, "Read");
    assert_eq!(
        parsed.package.messages[0].tool_events[0].input["file_path"],
        "a.txt"
    );
    assert_eq!(parsed.package.messages[1].role, "tool");
    assert!(parsed.package.messages[1].text.contains("file body"));
    assert_eq!(parsed.package.messages[1].tool_events.len(), 1);
}

#[test]
fn inline_attachment_is_verified_and_external_paths_are_only_references() {
    let bytes = b"synthetic attachment";
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    let value = json!({
        "messages": [{"role": "user", "content": "see attachment"}],
        "attachments": [{
            "name": "note.txt",
            "mime": "text/plain",
            "sizeBytes": bytes.len(),
            "sha256": sha256_hex(bytes),
            "dataBase64": encoded
        }, {
            "name": "outside.txt",
            "path": "../../outside.txt"
        }]
    });
    let parsed = parse(&value.to_string(), "json");
    assert_eq!(parsed.package.artifacts.len(), 1);
    let artifact = &parsed.package.artifacts[0];
    assert_eq!(artifact.name, "note.txt");
    assert_eq!(artifact.size_bytes, bytes.len() as u64);
    assert_eq!(artifact.data_base64.as_deref(), Some(encoded.as_str()));
    // 外层附件数组也会计入导入摘要；路径引用不会被读取。
    let references = &parsed.package.provenance.extra["importSummary"]["attachmentReferenceCount"];
    assert!(references.as_u64().unwrap() >= 1);

    let mut bad = value.clone();
    bad["attachments"][0]["sha256"] = json!("a".repeat(64));
    assert_eq!(
        parse_error(&bad.to_string(), "json"),
        "SESSION_REF_IMPORT_ATTACHMENT_HASH_MISMATCH"
    );
}

#[test]
fn zip_parses_multiple_entries_and_rejects_traversal_symlink_and_bad_utf8() {
    let png = base64::engine::general_purpose::STANDARD
        .decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=")
        .unwrap();
    let zip = zip_bytes(&[
        ("session.md", b"# Zip session\n\nUser: hello zip\n"),
        (
            "events.jsonl",
            b"{\"role\":\"assistant\",\"text\":\"reply\"}\n",
        ),
        ("pixel.png", png.as_slice()),
    ]);
    let parsed = parse_bytes(options(&zip, Some("zip"), None)).expect("zip");
    assert_eq!(parsed.file_count, 3);
    assert!(parsed
        .package
        .messages
        .iter()
        .any(|m| m.text.contains("hello zip")));
    assert!(parsed.package.messages.iter().any(|m| m.text == "reply"));
    assert_eq!(parsed.package.artifacts.len(), 1);
    assert_eq!(parsed.package.artifacts[0].name, "pixel.png");
    assert!(parsed
        .package
        .provenance
        .warnings
        .iter()
        .any(|w| w.contains("普通文件数 3")));

    let traversal = zip_bytes(&[("../escape.txt", b"x")]);
    assert_eq!(
        error_code(parse_bytes(options(&traversal, Some("zip"), None))),
        "SESSION_REF_PATH_TRAVERSAL"
    );
    let absolute = zip_bytes(&[("/tmp/escape.txt", b"x")]);
    assert_eq!(
        error_code(parse_bytes(options(&absolute, Some("zip"), None))),
        "SESSION_REF_PATH_TRAVERSAL"
    );
    let invalid_utf8 = zip_bytes(&[("bad.md", &[0xff, 0xfe, 0xfd])]);
    assert_eq!(
        error_code(parse_bytes(options(&invalid_utf8, Some("zip"), None))),
        "SESSION_REF_IMPORT_ENCODING"
    );

    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut cursor);
        writer
            .add_symlink("link.md", "../../outside", SimpleFileOptions::default())
            .unwrap();
        writer.finish().unwrap();
    }
    assert_eq!(
        error_code(parse_bytes(options(cursor.get_ref(), Some("zip"), None))),
        "SESSION_REF_ZIP_SYMLINK_REJECTED"
    );
}

#[test]
fn zip_declared_entry_limit_and_compression_ratio_fail_closed() {
    let oversized = vec![b'a'; MAX_ZIP_ENTRY_BYTES + 1];
    let zip = zip_bytes(&[("large.txt", &oversized)]);
    assert_eq!(
        error_code(parse_bytes(options(&zip, Some("zip"), None))),
        "SESSION_REF_ZIP_ENTRY_TOO_LARGE"
    );

    let zeros = vec![0u8; 1024 * 1024];
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut cursor);
        let options =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        writer.start_file("ratio.txt", options).unwrap();
        writer.write_all(&zeros).unwrap();
        writer.finish().unwrap();
    }
    assert_eq!(
        error_code(parse_bytes(options(cursor.get_ref(), Some("zip"), None))),
        "SESSION_REF_ZIP_COMPRESSION_RATIO"
    );

    let corrupt = b"PK\x03\x04 not a real archive";
    assert_eq!(
        error_code(parse_bytes(options(corrupt, Some("zip"), None))),
        "SESSION_REF_ZIP_INVALID"
    );
}

#[test]
fn format_detection_strips_bom_and_honors_source_overrides() {
    let bytes = b"\xEF\xBB\xBF{\"role\":\"user\",\"text\":\"bom and extension\"}";
    let parsed = parse_bytes(ParseOptions {
        bytes,
        format: None,
        filename: Some("synthetic.jsonl"),
        source_product: Some("Trae"),
        external_id: Some("external-override"),
        title: Some("Title override"),
        now_ms: NOW,
    })
    .expect("detect");
    assert_eq!(parsed.format, "jsonl");
    assert_eq!(parsed.package.source.product, "Trae");
    assert_eq!(parsed.package.session.external_id, "external-override");
    assert_eq!(parsed.package.session.title, "Title override");
    assert_eq!(parsed.package.messages[0].text, "bom and extension");
}

#[test]
fn rpc_parse_preview_import_content_and_formats_are_reachable() {
    let root = temp_root("rpc");
    let store = root.join("store");
    let params = json!({
        "sessionKey": SESSION,
        "workspaceId": WORKSPACE,
        "sourceProduct": "synthetic",
        "filename": "session.md",
        "text": "User: secret token=abcdefghijklmnop\n\nAssistant: safe"
    });
    let preview = dispatch_with_store(&store, "session_refs.parse", &params).expect("preview");
    assert_eq!(preview["ok"], true);
    assert_eq!(preview["dryRun"], true);
    assert_eq!(preview["format"], "markdown");
    assert!(preview["preview"]["messageCount"].as_u64().unwrap() >= 2);
    assert!(preview["secretFindingCount"].as_u64().unwrap() >= 1);
    assert!(preview["package"]["messages"].is_array());

    let attachment_bytes = b"preview only";
    let encoded = base64::engine::general_purpose::STANDARD.encode(attachment_bytes);
    let json_input = json!({
        "messages": [{"role": "user", "content": "with attachment"}],
        "attachments": [{
            "name": "preview.txt",
            "mime": "text/plain",
            "sizeBytes": attachment_bytes.len(),
            "sha256": sha256_hex(attachment_bytes),
            "dataBase64": encoded
        }]
    })
    .to_string();
    let preview_with_blob = dispatch_with_store(
        &store,
        "session_refs.parse",
        &json!({"text": json_input, "format": "json"}),
    )
    .expect("attachment preview");
    let artifacts = preview_with_blob["package"]["artifacts"]
        .as_array()
        .unwrap();
    assert_eq!(artifacts.len(), 1);
    assert!(artifacts[0].get("dataBase64").is_none());

    let imported =
        dispatch_with_store(&store, "session_refs.importContent", &params).expect("import content");
    assert_eq!(imported["ok"], true);
    assert_eq!(
        imported["package"]["source"]["adapter"],
        "universal-session-import"
    );
    assert_eq!(imported["package"]["permission"]["owner"], "local-owner");
    let first_id = imported["packageId"].as_str().unwrap();
    assert!(first_id.starts_with("pkg-"));
    let duplicate = dispatch_with_store(&store, "session_refs.importContent", &params)
        .expect("idempotent import");
    assert_eq!(duplicate["packageId"], first_id);
    let mut other_workspace_params = params.clone();
    other_workspace_params["workspaceId"] = json!("ws-other");
    let other_workspace = dispatch_with_store(
        &store,
        "session_refs.importContent",
        &other_workspace_params,
    )
    .expect("different workspace import");
    assert_ne!(other_workspace["packageId"], first_id);
    let explicit = dispatch_with_store(
        &store,
        "session_refs.importContent",
        &json!({
            "sessionKey": SESSION,
            "sourceProduct": "synthetic",
            "text": params["text"],
            "reimport": true
        }),
    )
    .expect("explicit reimport");
    assert_ne!(explicit["packageId"], first_id);

    let formats = dispatch_with_store(&store, "session_refs.formats", &json!({})).unwrap();
    assert!(formats["formats"].as_array().unwrap().len() >= 7);
    let invalid =
        dispatch_with_store(&store, "session_refs.parse", &json!({"text": ""})).unwrap_err();
    assert_eq!(invalid.code, "SESSION_REF_IMPORT_EMPTY");

    let both = dispatch_with_store(
        &store,
        "session_refs.parse",
        &json!({"text": "a", "dataBase64": "YQ=="}),
    )
    .unwrap_err();
    assert_eq!(both.code, "SESSION_REF_INVALID_FIELD");
    cleanup(&root);
}

fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::Digest as _;
    let digest = sha2::Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}
