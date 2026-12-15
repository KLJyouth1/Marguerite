//! Task20：九产品来源归属、通用轻量适配、能力注册表与敏感文件边界。
//!
//! 夹具来源：全部为本次手写的明确 synthetic 数据，不是官方真实导出，
//! 不含真实账号、密钥或私有路径。它们只验证通用解析和元数据，不证明
//! 厂商完整格式兼容，也不证明任何第三方 CLI/ACP/API 已实测可用。

use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde_json::json;

use sha2::{Digest as _, Sha256};
use zip::write::SimpleFileOptions;

use marguerite_core::gateway::session_refs::parser::{parse_bytes, ParseOptions};
use marguerite_core::gateway::session_refs::rpc::dispatch_with_store;
use marguerite_core::gateway::session_refs::sources::{
    capability_registry, source_products, validate_selected_filename,
};

const NOW: i64 = 1_796_390_000_000;

#[derive(Clone)]
struct Case {
    id: &'static str,
    file: &'static str,
    format: &'static str,
    marker: &'static str,
    messages: usize,
    user: usize,
    assistant: usize,
    unknown: usize,
    tools: usize,
    started: &'static str,
    ended: &'static str,
}

fn cases() -> Vec<Case> {
    vec![
        Case {
            id: "workbuddy",
            file: "workbuddy-synthetic.md",
            format: "markdown",
            marker: "SYNTHETIC_WORKBUDDY",
            messages: 2,
            user: 1,
            assistant: 1,
            unknown: 0,
            tools: 0,
            started: "2026-12-05T01:00:00+00:00",
            ended: "2026-12-05T01:01:00+00:00",
        },
        Case {
            id: "antigravity",
            file: "antigravity-synthetic.json",
            format: "json",
            marker: "SYNTHETIC_ANTIGRAVITY",
            messages: 3,
            user: 1,
            assistant: 1,
            unknown: 1,
            tools: 1,
            started: "2026-12-05T02:00:00+00:00",
            ended: "2026-12-05T02:02:00+00:00",
        },
        Case {
            id: "codex",
            file: "codex-synthetic.jsonl",
            format: "jsonl",
            marker: "SYNTHETIC_CODEX",
            messages: 3,
            user: 1,
            assistant: 1,
            unknown: 1,
            tools: 1,
            started: "2026-12-05T03:00:00+00:00",
            ended: "2026-12-05T03:03:00+00:00",
        },
        Case {
            id: "claude-code",
            file: "claude-code-synthetic.jsonl",
            format: "jsonl",
            marker: "SYNTHETIC_CLAUDE",
            messages: 3,
            user: 0,
            assistant: 1,
            unknown: 1,
            tools: 2,
            started: "2026-12-05T04:00:00+00:00",
            ended: "2026-12-05T04:03:00+00:00",
        },
        Case {
            id: "cursor",
            file: "cursor-synthetic.json",
            format: "json",
            marker: "SYNTHETIC_CURSOR",
            messages: 3,
            user: 1,
            assistant: 1,
            unknown: 1,
            tools: 0,
            started: "2026-12-05T05:00:00+00:00",
            ended: "2026-12-05T05:02:00+00:00",
        },
        Case {
            id: "grok",
            file: "grok-synthetic.md",
            format: "markdown",
            marker: "SYNTHETIC_GROK",
            messages: 3,
            user: 1,
            assistant: 1,
            unknown: 1,
            tools: 0,
            started: "2026-12-05T06:00:00+00:00",
            ended: "2026-12-05T06:01:00+00:00",
        },
        Case {
            id: "codebuddy",
            file: "codebuddy-synthetic.jsonl",
            format: "jsonl",
            marker: "SYNTHETIC_CODEBUDDY",
            messages: 3,
            user: 1,
            assistant: 1,
            unknown: 1,
            tools: 1,
            started: "2026-12-05T07:00:00+00:00",
            ended: "2026-12-05T07:03:00+00:00",
        },
        Case {
            id: "doubao",
            file: "doubao-synthetic.txt",
            format: "text",
            marker: "SYNTHETIC_DOUBAO",
            messages: 3,
            user: 1,
            assistant: 1,
            unknown: 1,
            tools: 0,
            started: "2026-12-05T08:00:00+00:00",
            ended: "2026-12-05T08:01:00+00:00",
        },
        Case {
            id: "trae",
            file: "trae-synthetic.json",
            format: "json",
            marker: "SYNTHETIC_TRAE",
            messages: 3,
            user: 1,
            assistant: 1,
            unknown: 1,
            tools: 0,
            started: "2026-12-05T09:00:00+00:00",
            ended: "2026-12-05T09:03:00+00:00",
        },
    ]
}

fn fixture_path(file: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("session_adapters")
        .join("task20")
        .join(file)
}

fn sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn nine_synthetic_sources_create_auditable_packages_without_losing_markers() {
    let mut observed = Vec::new();
    for case in cases() {
        let path = fixture_path(case.file);
        let bytes =
            std::fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()));
        let input_text = std::str::from_utf8(&bytes).expect("synthetic fixture must be UTF-8");
        assert!(input_text.contains("synthetic"), "{}", case.id);
        assert!(input_text.contains(case.marker), "{}", case.id);
        let input_chars = input_text.chars().count();

        let parsed = parse_bytes(ParseOptions {
            bytes: &bytes,
            format: Some(case.format),
            filename: None,
            // 显式产品模拟用户在导入预览中确认来源；自动识别另测。
            source_product: Some(case.id),
            external_id: None,
            title: None,
            now_ms: NOW,
        })
        .unwrap_or_else(|error| panic!("parse {}: {} ({})", case.id, error.message, error.code));
        let package = &parsed.package;
        assert_eq!(parsed.format, case.format, "{}", case.id);
        assert_eq!(package.source.extra["sourceId"], case.id, "{}", case.id);
        assert_eq!(package.source.extra["detection"], "explicit", "{}", case.id);
        assert_eq!(package.source.adapter, "universal-session-import");
        assert_eq!(package.source.adapter_version, "task20-v1");
        assert_eq!(
            package.source.extra["formatCompatibility"],
            "generic-parser-not-vendor-schema-certified"
        );
        let roles = package
            .messages
            .iter()
            .map(|message| message.role.as_str())
            .collect::<Vec<_>>()
            .join(",");
        let actual_user = package.messages.iter().filter(|m| m.role == "user").count();
        let actual_assistant = package
            .messages
            .iter()
            .filter(|m| m.role == "assistant")
            .count();
        let actual_unknown = package
            .messages
            .iter()
            .filter(|m| m.role == "unknown")
            .count();
        let behavior = format!(
            "{} messages={} roles=[{}] user={} assistant={} unknown={} tools={} started={:?} ended={:?}",
            case.id,
            package.messages.len(),
            roles,
            actual_user,
            actual_assistant,
            actual_unknown,
            parsed.tool_events,
            package.session.started_at,
            package.session.ended_at
        );
        assert_eq!(package.messages.len(), case.messages, "{behavior}");
        assert_eq!(actual_user, case.user, "{behavior}");
        assert_eq!(actual_assistant, case.assistant, "{behavior}");
        assert_eq!(actual_unknown, case.unknown, "{behavior}");
        assert_eq!(parsed.tool_events, case.tools, "{behavior}");
        let expected_started = if case.started.is_empty() {
            None
        } else {
            Some(case.started)
        };
        let expected_ended = if case.ended.is_empty() {
            None
        } else {
            Some(case.ended)
        };
        assert_eq!(
            package.session.started_at.as_deref(),
            expected_started,
            "{behavior}"
        );
        assert_eq!(
            package.session.ended_at.as_deref(),
            expected_ended,
            "{behavior}"
        );

        let all_text = package
            .messages
            .iter()
            .map(|message| message.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(all_text.contains(case.marker), "{} marker missing", case.id);
        assert!(
            all_text.matches(case.marker).count() >= 2,
            "user/assistant/raw markers should remain: {}",
            case.id
        );
        assert!(
            package.messages.iter().all(|message| {
                message.trust == "untrusted_data" && message.tool_authorization == "none"
            }),
            "{}",
            case.id
        );
        for message in package
            .messages
            .iter()
            .filter(|message| message.role == "unknown")
        {
            assert!(
                !message.text.is_empty(),
                "{} unknown message must retain text",
                case.id
            );
            assert_eq!(message.extra["rawPreserved"], true, "{}", case.id);
            assert_eq!(message.extra["unparsed"], true, "{}", case.id);
        }
        assert_eq!(
            package.provenance.source_sha256.as_deref(),
            Some(sha256(&bytes).as_str())
        );
        let summary = &package.provenance.extra["importSummary"];
        assert_eq!(summary["inputChars"], input_chars, "{}", case.id);
        let message_chars = package
            .messages
            .iter()
            .map(|message| message.text.chars().count())
            .sum::<usize>();
        assert_eq!(summary["messageChars"], message_chars, "{}", case.id);
        let unparsed_chars = package
            .messages
            .iter()
            .filter(|message| {
                message
                    .extra
                    .get("unparsed")
                    .and_then(serde_json::Value::as_bool)
                    == Some(true)
            })
            .map(|message| message.text.chars().count())
            .sum::<usize>();
        assert_eq!(
            summary["unparsedMessageChars"], unparsed_chars,
            "{}",
            case.id
        );
        assert!(
            package.provenance.warnings.is_empty(),
            "{} explicit clean fixture should have no warnings: {:?}",
            case.id,
            package.provenance.warnings
        );
        assert_eq!(summary["warningCount"], 0, "{}", case.id);
        assert!(summary["characterCountBoundary"]
            .as_str()
            .unwrap()
            .contains("not a byte-for-byte preservation ratio"));
        observed.push((
            case.id,
            package.messages.len(),
            message_chars,
            package.provenance.warnings.len(),
        ));
        println!(
            "TASK20_SOURCE id={} messages={} chars={} warnings={} unparsedChars={} sha256={}",
            case.id,
            package.messages.len(),
            message_chars,
            package.provenance.warnings.len(),
            unparsed_chars,
            package.provenance.source_sha256.as_deref().unwrap_or("")
        );

        let auto = parse_bytes(ParseOptions {
            bytes: &bytes,
            format: Some(case.format),
            filename: Some(case.file),
            source_product: None,
            external_id: None,
            title: None,
            now_ms: NOW,
        })
        .unwrap_or_else(|error| panic!("auto source {}: {}", case.id, error.message));
        assert_eq!(
            auto.package.source.extra["sourceId"], case.id,
            "{}",
            case.id
        );
        assert_eq!(
            auto.package.source.extra["detection"], "filename",
            "{}",
            case.id
        );
        assert_eq!(auto.package.provenance.warnings.len(), 1, "{}", case.id);
        assert!(auto.package.provenance.warnings[0].contains("文件名推断"));
        assert_eq!(
            auto.package.provenance.extra["importSummary"]["warningCount"], 1,
            "{}",
            case.id
        );
    }
    assert_eq!(observed.len(), 9);
}

#[test]
fn filename_and_structure_detection_are_visible_and_never_guess_from_prose() {
    let bytes = br#"{"synthetic":true,"role":"user","content":"SYNTHETIC_AUTO"}"#;
    let parsed = parse_bytes(ParseOptions {
        bytes,
        format: Some("json"),
        filename: Some("C:\\selected\\trae-synthetic.json"),
        source_product: None,
        external_id: None,
        title: None,
        now_ms: NOW,
    })
    .expect("filename detection");
    assert_eq!(parsed.package.source.extra["sourceId"], "trae");
    assert_eq!(parsed.package.source.extra["detection"], "filename");
    assert_eq!(parsed.package.source.product, "Trae");
    assert!(parsed
        .package
        .provenance
        .warnings
        .iter()
        .any(|warning| warning.contains("文件名推断")));

    let claude = parse_bytes(ParseOptions {
        bytes: br#"{"type":"user","parentUuid":"synthetic-parent","message":{"role":"user","content":"SYNTHETIC_CLAUDE_AUTO"}}"#,
        format: Some("jsonl"),
        filename: None,
        source_product: None,
        external_id: None,
        title: None,
        now_ms: NOW,
    })
    .expect("structural detection");
    assert_eq!(claude.package.source.extra["sourceId"], "claude-code");
    assert_eq!(
        claude.package.source.extra["detection"],
        "claude-transcript-fields"
    );

    let generic = parse_bytes(ParseOptions {
        bytes: br#"{"role":"user","content":"I mention Cursor and Trae but no identity field"}"#,
        format: Some("json"),
        filename: None,
        source_product: None,
        external_id: None,
        title: None,
        now_ms: NOW,
    })
    .expect("generic import");
    assert!(generic.package.source.extra["sourceId"].is_null());
    assert_eq!(generic.package.source.product, "generic");
}

#[test]
fn capability_registry_is_machine_readable_and_does_not_enable_delegation() {
    let registry = capability_registry();
    assert_eq!(registry["schema"], "AgentCapabilityRegistry/v1");
    assert_eq!(registry["reviewedAt"], "2026-12-05");
    let products = registry["products"].as_array().unwrap();
    assert_eq!(products.len(), 9);
    let evidence = registry["evidence"].as_object().unwrap();
    let keys = registry["capabilityKeys"].as_array().unwrap();
    for product in products {
        let id = product["id"].as_str().unwrap();
        assert!(product["lastReviewedAt"].is_string());
        assert!(product["lastRuntimeVerifiedAt"].is_null());
        assert!(product["testedVersion"].is_null());
        assert!(product["verifiedVersion"].is_null());
        assert_eq!(product["delegation"]["enabled"], false);
        assert!(product["evidenceGaps"]
            .as_array()
            .is_some_and(|g| !g.is_empty()));
        let capabilities = product["capabilities"].as_object().unwrap();
        assert_eq!(capabilities.len(), keys.len());
        for key in keys {
            let key = key.as_str().unwrap();
            let capability = &capabilities[key];
            let status = capability["status"].as_str().unwrap();
            assert!(
                matches!(
                    status,
                    "verified" | "official-beta" | "import-only" | "unavailable"
                ),
                "{id}/{key}: {status}"
            );
            assert!(!capability["reason"].as_str().unwrap().is_empty());
            assert!(!capability["integration"].as_str().unwrap().is_empty());
            let refs = capability["evidence"].as_array().unwrap();
            assert!(!refs.is_empty(), "{id}/{key} lacks evidence");
            for reference in refs {
                let reference = reference.as_str().unwrap();
                assert!(evidence.contains_key(reference), "{id}/{key}: {reference}");
                let item = &evidence[reference];
                assert!(item["kind"].is_string());
                assert_eq!(item["checkedAt"], "2026-12-05");
                if item["kind"].as_str() == Some("official-doc") {
                    assert!(item["url"].as_str().unwrap().starts_with("https://"));
                }
                if capability["evidenceRole"] == "search-gap-not-capability-proof" {
                    assert_eq!(item["kind"], "official-search-gap");
                    assert_ne!(status, "verified", "{id}/{key}");
                    assert_ne!(status, "official-beta", "{id}/{key}");
                    assert_eq!(status, "unavailable", "{id}/{key}");
                }
            }
            let enabled = capability["margueriteEnabled"].as_bool().unwrap();
            let expected = matches!(key, "importFile" | "importPaste");
            assert_eq!(enabled, expected, "{id}/{key}");
            if key != "importFile" && key != "importPaste" {
                assert!(status != "verified", "no runtime verification: {id}/{key}");
            }
        }
    }
    let grok = products.iter().find(|p| p["id"] == "grok").unwrap();
    assert_eq!(grok["capabilities"]["delegate"]["status"], "unavailable");
    assert_eq!(
        grok["capabilities"]["pluginsSkills"]["status"],
        "unavailable"
    );
    let doubao = products.iter().find(|p| p["id"] == "doubao").unwrap();
    assert_eq!(
        doubao["capabilities"]["importShare"]["status"],
        "official-beta"
    );
    assert_eq!(
        doubao["capabilities"]["importShare"]["integration"],
        "manual-copy-only"
    );
    assert_eq!(
        doubao["capabilities"]["delegate"]["margueriteEnabled"],
        false
    );

    let summary = source_products();
    assert_eq!(summary["products"].as_array().unwrap().len(), 9);
    assert!(summary["externalAccess"]
        .as_str()
        .unwrap()
        .contains("no directory, Cookie, database or URL access"));
}

#[test]
fn formats_rpc_returns_the_same_nine_product_registry() {
    let root = std::env::temp_dir().join(format!(
        "marg-task20-rpc-{}-{}",
        std::process::id(),
        uuid::Uuid::new_v4().simple()
    ));
    let response = dispatch_with_store(&root, "session_refs.formats", &json!({}))
        .expect("formats RPC must remain reachable");
    assert_eq!(response["ok"], true);
    assert_eq!(
        response["sourceProducts"]["products"]
            .as_array()
            .unwrap()
            .len(),
        9
    );
    assert_eq!(
        response["capabilityRegistry"]["products"],
        capability_registry()["products"]
    );
    assert!(response["formats"].as_array().unwrap().len() >= 7);
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn zip_sensitive_entries_are_rejected_before_entry_bytes_are_read() {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut writer = zip::ZipWriter::new(&mut cursor);
        writer
            .start_file("Default/Network/Cookies", SimpleFileOptions::default())
            .unwrap();
        writer
            .write_all(b"SYNTHETIC_COOKIE_MUST_NOT_BE_READ")
            .unwrap();
        writer
            .start_file("conversation.md", SimpleFileOptions::default())
            .unwrap();
        writer.write_all(b"User: SYNTHETIC_ZIP_SAFE").unwrap();
        writer.finish().unwrap();
    }
    let error = parse_bytes(ParseOptions {
        bytes: cursor.get_ref(),
        format: Some("zip"),
        filename: Some("synthetic-selection.zip"),
        source_product: Some("generic"),
        external_id: None,
        title: None,
        now_ms: NOW,
    })
    .expect_err("sensitive ZIP entry must fail closed");
    assert_eq!(error.code, "SESSION_REF_SENSITIVE_FILE_REJECTED");
    assert!(error.field.as_deref().unwrap().contains("zip.entries"));
}

#[test]
fn filename_is_metadata_only_and_never_a_read_path_or_url() {
    let parsed = parse_bytes(ParseOptions {
        bytes: b"User: SYNTHETIC_MEMORY_ONLY\n\nAssistant: retained",
        format: Some("text"),
        filename: Some("C:\\definitely\\not\\read\\by\\parser\\trae-synthetic.jsonl"),
        source_product: None,
        external_id: None,
        title: None,
        now_ms: NOW,
    })
    .expect("absolute filename must not be opened");
    assert_eq!(parsed.package.source.extra["sourceId"], "trae");
    assert!(parsed
        .package
        .messages
        .iter()
        .any(|message| { message.text.contains("SYNTHETIC_MEMORY_ONLY") }));

    let url = parse_bytes(ParseOptions {
        bytes: b"User: SYNTHETIC_URL_NOT_FETCHED",
        format: Some("text"),
        filename: Some("https://example.invalid/never-fetched/codex-session.md"),
        source_product: None,
        external_id: None,
        title: None,
        now_ms: NOW,
    })
    .expect("URL-shaped filename must remain metadata");
    assert_eq!(url.package.source.extra["sourceId"], "codex");
    assert!(url
        .package
        .messages
        .iter()
        .any(|message| message.text.contains("SYNTHETIC_URL_NOT_FETCHED")));
}

#[test]
fn sensitive_selected_files_and_database_names_fail_before_content_parsing() {
    for name in [
        "C:\\Users\\synthetic\\AppData\\Local\\Browser\\User Data\\Default\\Network\\Cookies",
        "Login Data",
        "state.vscdb",
        "encrypted-private/database.db",
        ".env",
        "credentials.json",
        "id_ed25519",
        "session.sqlite-wal",
    ] {
        let error = validate_selected_filename(Some(name)).expect_err(name);
        assert_eq!(error.code, "SESSION_REF_SENSITIVE_FILE_REJECTED");
    }
    let parsed = parse_bytes(ParseOptions {
        bytes: b"User: SYNTHETIC_SENSITIVE_FILE_SHOULD_NOT_PARSE",
        format: Some("text"),
        filename: Some("C:\\selected\\state.vscdb"),
        source_product: Some("trae"),
        external_id: None,
        title: None,
        now_ms: NOW,
    });
    assert_eq!(
        parsed.unwrap_err().code,
        "SESSION_REF_SENSITIVE_FILE_REJECTED"
    );
    assert!(validate_selected_filename(Some("C:\\selected\\claude-synthetic.jsonl")).is_ok());
}
