//! 九个外部智能体产品的来源识别与能力注册表。
//!
//! 这里只处理调用方已经提供的文件名和内存字节：不遍历目录、不读取默认
//! 配置/会话路径、不请求分享 URL，也不启动第三方 CLI。`official-beta`
//! 仅表示官方资料可核验，绝不表示 Marguerite 已接通或实测该能力。

use std::sync::OnceLock;

use serde_json::{json, Value};

use super::model::{RefError, RefResult};

pub const SOURCE_ADAPTER_VERSION: &str = "task20-v1";
pub const CAPABILITIES_SCHEMA: &str = "AgentCapabilityRegistry/v1";

const CAPABILITIES_JSON: &str = include_str!("capabilities.json");
/// 本地覆盖环境文件：导入扫描按敏感文件名拦截。
const ENV_LOCAL_FILE: &str = ".env.local";
#[cfg(test)]
const PRODUCT_IDS: &[&str] = &[
    "workbuddy",
    "antigravity",
    "codex",
    "claude-code",
    "cursor",
    "grok",
    "codebuddy",
    "doubao",
    "trae",
];

const FILENAME_MARKERS: &[(&str, &[&str])] = &[
    ("workbuddy", &["workbuddy", "work-buddy"]),
    ("antigravity", &["antigravity"]),
    ("codex", &["codex"]),
    (
        "claude-code",
        &["claude-code", "claude_code", "claude code", "claude"],
    ),
    ("cursor", &["cursor"]),
    ("grok", &["grok"]),
    ("codebuddy", &["codebuddy", "code-buddy"]),
    ("doubao", &["doubao", "豆包"]),
    ("trae", &["trae"]),
];

const ALIASES: &[(&str, &str)] = &[
    ("workbuddy", "workbuddy"),
    ("work-buddy", "workbuddy"),
    ("antigravity", "antigravity"),
    ("agy", "antigravity"),
    ("codex", "codex"),
    ("openai-codex", "codex"),
    ("claude", "claude-code"),
    ("claude-code", "claude-code"),
    ("claude_code", "claude-code"),
    ("claudecode", "claude-code"),
    ("cursor", "cursor"),
    ("grok", "grok"),
    ("grok-build", "grok"),
    ("codebuddy", "codebuddy"),
    ("code-buddy", "codebuddy"),
    ("doubao", "doubao"),
    ("豆包", "doubao"),
    ("trae", "trae"),
    ("trae-cn", "trae"),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceResolution {
    pub source_id: Option<&'static str>,
    pub detection: &'static str,
    pub confidence: &'static str,
    pub format: &'static str,
    pub warning: Option<String>,
}

impl SourceResolution {
    fn generic(detection: &'static str, format: &'static str) -> Self {
        Self {
            source_id: None,
            detection,
            confidence: "not-applicable",
            format,
            warning: None,
        }
    }
}

fn canonical_product(raw: &str) -> Option<&'static str> {
    let trimmed = raw.trim();
    let folded = trimmed.to_ascii_lowercase();
    ALIASES
        .iter()
        .find(|(alias, _)| alias.eq_ignore_ascii_case(trimmed) || *alias == folded)
        .map(|(_, id)| *id)
}

pub fn product_display_name(id: &str) -> &'static str {
    match id {
        "workbuddy" => "WorkBuddy",
        "antigravity" => "Antigravity",
        "codex" => "Codex",
        "claude-code" => "Claude Code",
        "cursor" => "Cursor",
        "grok" => "Grok",
        "codebuddy" => "CodeBuddy",
        "doubao" => "豆包",
        "trae" => "Trae",
        _ => "Generic",
    }
}

fn filename_matches(filename: &str) -> Vec<&'static str> {
    let normalized = filename.replace('\\', "/").to_ascii_lowercase();
    FILENAME_MARKERS
        .iter()
        .filter(|(_, markers)| markers.iter().any(|marker| normalized.contains(marker)))
        .map(|(id, _)| *id)
        .collect()
}

fn top_level_product(value: &Value) -> Option<String> {
    let object = value.as_object()?;
    for key in ["sourceProduct", "source_product", "product", "productId"] {
        if let Some(text) = object.get(key).and_then(Value::as_str) {
            return Some(text.to_string());
        }
    }
    match object.get("source") {
        Some(Value::String(text)) => Some(text.clone()),
        Some(Value::Object(source)) => source
            .get("product")
            .or_else(|| source.get("productId"))
            .and_then(Value::as_str)
            .map(ToString::to_string),
        _ => None,
    }
}

fn detect_document_product(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    let text = std::str::from_utf8(bytes).ok()?;
    // 只检查开头的有限窗口，避免为了来源猜测再次解析完整输入。
    let prefix: String = text.chars().take(65_536).collect();
    let mut candidates = Vec::new();

    if let Ok(value) = serde_json::from_str::<Value>(&prefix) {
        if let Some(product) = top_level_product(&value) {
            if let Some(id) = canonical_product(&product) {
                candidates.push((id, "document-product-field"));
            }
        }
    }
    for line in prefix.lines().take(64) {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        if let Some(product) = top_level_product(&value) {
            if let Some(id) = canonical_product(&product) {
                candidates.push((id, "document-product-field"));
            }
        }
        let Some(object) = value.as_object() else {
            continue;
        };
        let has = |key: &str| object.contains_key(key);
        if has("parentUuid") || has("isSidechain") || has("toolUseResult") {
            candidates.push(("claude-code", "claude-transcript-fields"));
        }
        if object.get("type").and_then(Value::as_str) == Some("response_item")
            || object
                .get("payload")
                .and_then(|p| p.get("originator"))
                .and_then(Value::as_str)
                .is_some_and(|originator| originator.contains("codex"))
            || object
                .get("originator")
                .and_then(Value::as_str)
                .is_some_and(|originator| originator.contains("codex"))
        {
            candidates.push(("codex", "codex-response-or-originator"));
        }
        if has("composerId") || has("bubbleId") || has("bubbles") {
            candidates.push(("cursor", "cursor-composer-fields"));
        }
        for (id, keys) in [
            (
                "codebuddy",
                &["codebuddySessionId", "codeBuddySessionId"][..],
            ),
            ("doubao", &["doubaoConversationId", "doubao_session_id"][..]),
            ("trae", &["traeSessionId", "trae_session_id"][..]),
            ("grok", &["grokConversationId", "grok_session_id"][..]),
            (
                "workbuddy",
                &["workbuddyTaskId", "workbuddy_session_id"][..],
            ),
            ("antigravity", &["antigravityConversationId"][..]),
        ] {
            if keys.iter().any(|key| has(key)) {
                candidates.push((id, "product-specific-identity-field"));
            }
        }
    }

    let first = candidates.first().copied();
    if let Some((id, _)) = first {
        if candidates.iter().any(|(other, _)| *other != id) {
            return None;
        }
    }
    first
}

/// 显式 sourceProduct 优先；否则使用文件名，再其次是有限的结构特征。
/// 多个产品特征冲突时不猜来源，并保留 warning 供导入预览核对。
pub fn resolve_source(
    explicit_product: Option<&str>,
    filename: Option<&str>,
    bytes: &[u8],
    format: &'static str,
) -> SourceResolution {
    if let Some(raw) = explicit_product.map(str::trim).filter(|v| !v.is_empty()) {
        if let Some(id) = canonical_product(raw) {
            return SourceResolution {
                source_id: Some(id),
                detection: "explicit",
                confidence: "user-declared",
                format,
                warning: None,
            };
        }
        return SourceResolution {
            source_id: None,
            detection: "explicit-custom",
            confidence: "user-declared",
            format,
            warning: None,
        };
    }

    if let Some(name) = filename {
        let matches = filename_matches(name);
        if matches.len() == 1 {
            return SourceResolution {
                source_id: Some(matches[0]),
                detection: "filename",
                confidence: "filename-only-not-format-verified",
                format,
                warning: Some(format!(
                    "来源仅由文件名推断为 {}；尚未用真实官方导出逐字段验证，无法识别部分按原文保留。",
                    product_display_name(matches[0])
                )),
            };
        }
        if matches.len() > 1 {
            return SourceResolution {
                source_id: None,
                detection: "ambiguous",
                confidence: "conflicting-filename-markers",
                format,
                warning: Some(
                    "文件名同时包含多个产品标记；未强行归属，请显式提供 sourceProduct。"
                        .to_string(),
                ),
            };
        }
    }

    if let Some((id, evidence)) = detect_document_product(bytes) {
        return SourceResolution {
            source_id: Some(id),
            detection: evidence,
            confidence: "structural-hint-not-official-schema",
            format,
            warning: Some(format!(
                "来源由结构字段推断为 {}（{evidence}）；这不代表官方完整格式已认证。",
                product_display_name(id)
            )),
        };
    }
    SourceResolution::generic("generic", format)
}

fn sensitive_name(name: &str) -> bool {
    let normalized = name.replace('\\', "/");
    let lower = normalized.to_ascii_lowercase();
    let basename = lower.rsplit('/').next().unwrap_or(&lower);
    let path_parts = lower.split('/').collect::<Vec<_>>();

    if path_parts.iter().any(|part| {
        matches!(
            *part,
            "network" | "cookies" | "login data" | "key4.db" | "key3.db" | "logins.json"
        )
    }) && (basename.contains("cookie")
        || basename == "login data"
        || matches!(
            basename,
            "key4.db" | "key3.db" | "logins.json" | "local state"
        ))
    {
        return true;
    }

    let sensitive_exact = [
        ".env",
        ENV_LOCAL_FILE,
        ".env.production",
        "credentials",
        "credentials.json",
        "secrets.json",
        "cookies",
        "cookies.sqlite",
        "login data",
        "logins.json",
        "key4.db",
        "key3.db",
        "local state",
        "state.vscdb",
        "database.db",
        "id_rsa",
        "id_ed25519",
        ".netrc",
    ];
    if sensitive_exact.contains(&basename) {
        return true;
    }
    if basename.starts_with(".env.")
        || basename.contains("credential")
        || basename.contains("access_token")
        || basename.contains("refresh_token")
        || basename.contains("client_secret")
        || basename.starts_with("cookies.")
        || basename.ends_with(".cookie")
    {
        return true;
    }
    if std::path::Path::new(basename)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "db" | "sqlite" | "sqlite3" | "ldb" | "leveldb" | "pem" | "p12" | "pfx" | "key"
            )
        })
    {
        return true;
    }
    matches!(basename, "wal" | "shm") && normalized.ends_with(".db-wal")
        || normalized.ends_with(".db-wal")
        || normalized.ends_with(".db-shm")
        || normalized.ends_with(".sqlite-wal")
        || normalized.ends_with(".sqlite-shm")
}

/// 即使调用方传入的是完整文件选择路径，也只检查名称，不访问该路径。
pub fn validate_selected_filename(filename: Option<&str>) -> RefResult<()> {
    let Some(name) = filename else {
        return Ok(());
    };
    if sensitive_name(name) {
        return Err(RefError::at(
            "SESSION_REF_SENSITIVE_FILE_REJECTED",
            "filename",
            "拒绝导入 Cookie、登录数据库、凭据/密钥或私有数据库文件；请只选择用户主动导出的会话文本/JSON/ZIP",
        ));
    }
    Ok(())
}

pub fn validate_zip_entry_name(name: &str) -> RefResult<()> {
    if sensitive_name(name) {
        return Err(RefError::at(
            "SESSION_REF_SENSITIVE_FILE_REJECTED",
            "zip.entries.name",
            format!("ZIP 条目 {name:?} 属于 Cookie/凭据/密钥/数据库等敏感文件，未读取其内容"),
        ));
    }
    Ok(())
}

fn registry_value() -> &'static Value {
    static REGISTRY: OnceLock<Value> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        let mut value: Value = serde_json::from_str(CAPABILITIES_JSON)
            .expect("embedded Task20 capability registry must be valid JSON");
        let review_by_product = value
            .get("reviewEvidenceByProduct")
            .cloned()
            .unwrap_or(Value::Null);
        let products = value
            .get_mut("products")
            .and_then(Value::as_array_mut)
            .expect("registry products");
        let mut evidence_gaps: Vec<(String, Value)> = Vec::new();
        for product in products {
            let id = product
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let review_ids = review_by_product
                .get(&id)
                .cloned()
                .unwrap_or_else(|| json!([]));
            product
                .as_object_mut()
                .expect("product object")
                .insert("reviewEvidence".into(), review_ids.clone());
            let capabilities = product
                .get_mut("capabilities")
                .and_then(Value::as_object_mut)
                .expect("product capabilities");
            for (key, capability) in capabilities.iter_mut() {
                let object = capability.as_object_mut().expect("capability object");
                let evidence_ids = object
                    .get("evidence")
                    .and_then(Value::as_array)
                    .cloned()
                    .unwrap_or_default();
                if evidence_ids.is_empty() {
                    let gap_id = format!("{id}-{key}-doc-gap");
                    let reviewed = review_ids.clone();
                    evidence_gaps.push((
                        gap_id.clone(),
                        json!({
                            "kind": "official-search-gap",
                            "url": Value::Null,
                            "reviewedEvidence": reviewed,
                            "checkedAt": "2026-12-05",
                            "note": "本轮复核未找到该单项能力的一手直接证据；reviewedEvidence 是产品级复核资料，不是该能力的直接证明。此记录只登记缺口，不证明功能不存在，也不得用于提升状态。"
                        }),
                    ));
                    object.insert("evidence".into(), json!([gap_id]));
                    object.insert(
                        "evidenceRole".into(),
                        json!("search-gap-not-capability-proof"),
                    );
                } else {
                    object.insert(
                        "evidenceRole".into(),
                        json!("listed-reference; exact scope is recorded in evidence.note"),
                    );
                }
                let integration = object
                    .get("integration")
                    .and_then(Value::as_str)
                    .unwrap_or("not-confirmed");
                let enabled = match key.as_str() {
                    "importFile" | "importPaste" => integration == "generic-parser",
                    _ => false,
                };
                object.insert("margueriteEnabled".into(), Value::Bool(enabled));
                if key == "delegate" {
                    object.insert("margueriteEnabled".into(), Value::Bool(false));
                }
            }
            if let Some(delegation) = product.get_mut("delegation") {
                if let Some(object) = delegation.as_object_mut() {
                    object.insert("enabled".into(), Value::Bool(false));
                }
            }
        }
        let evidence = value
            .get_mut("evidence")
            .and_then(Value::as_object_mut)
            .expect("registry evidence");
        for (id, record) in evidence_gaps {
            evidence.insert(id, record);
        }
        value
    })
}

pub fn capability_registry() -> Value {
    registry_value().clone()
}

pub fn source_products() -> Value {
    let registry = registry_value();
    let products = registry
        .get("products")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|product| {
            json!({
                "id": product.get("id"),
                "displayName": product.get("displayName"),
                "overallStatus": product.get("overallStatus"),
                "lastReviewedAt": product.get("lastReviewedAt"),
                "lastRuntimeVerifiedAt": product.get("lastRuntimeVerifiedAt"),
                "testedVersion": product.get("testedVersion"),
                "verifiedVersion": product.get("verifiedVersion"),
                "importAdapter": product.get("importAdapter"),
                "evidenceGaps": product.get("evidenceGaps"),
            })
        })
        .collect::<Vec<_>>();
    json!({
        "schema": CAPABILITIES_SCHEMA,
        "adapterVersion": SOURCE_ADAPTER_VERSION,
        "products": products,
        "aliases": ALIASES.iter().map(|(alias, id)| json!({"alias": alias, "sourceId": id})).collect::<Vec<_>>(),
        "detection": "explicit sourceProduct > unambiguous filename hint > limited structural hint > generic",
        "externalAccess": "none; only caller-provided bytes and metadata are inspected; no directory, Cookie, database or URL access",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn registry_has_nine_products_and_traceable_evidence() {
        let registry = capability_registry();
        assert_eq!(registry["schema"], CAPABILITIES_SCHEMA);
        let products = registry["products"].as_array().unwrap();
        assert_eq!(products.len(), 9);
        let ids = products
            .iter()
            .map(|p| p["id"].as_str().unwrap())
            .collect::<Vec<_>>();
        for expected in PRODUCT_IDS {
            assert!(ids.contains(expected), "missing {expected}");
        }
        let evidence = registry["evidence"].as_object().unwrap();
        let allowed = ["verified", "official-beta", "import-only", "unavailable"];
        let keys = registry["capabilityKeys"].as_array().unwrap();
        for product in products {
            assert_eq!(product["delegation"]["enabled"], false);
            let capabilities = product["capabilities"].as_object().unwrap();
            assert_eq!(capabilities.len(), keys.len());
            for key in keys {
                let key = key.as_str().unwrap();
                let capability = &capabilities[key];
                assert!(allowed.contains(&capability["status"].as_str().unwrap()));
                assert!(!capability["reason"].as_str().unwrap().trim().is_empty());
                let refs = capability["evidence"].as_array().unwrap();
                assert!(
                    !refs.is_empty(),
                    "empty evidence: {}/{}",
                    product["id"],
                    key
                );
                for reference in refs {
                    let id = reference.as_str().unwrap();
                    assert!(evidence.contains_key(id), "missing evidence {id}");
                }
                let expected_enabled = matches!(key, "importFile" | "importPaste");
                assert_eq!(
                    capability["margueriteEnabled"], expected_enabled,
                    "{} {}",
                    product["id"], key
                );
            }
            assert_eq!(
                product["capabilities"]["importFile"]["margueriteEnabled"],
                true
            );
            assert_eq!(
                product["capabilities"]["importPaste"]["margueriteEnabled"],
                true
            );
        }
    }

    #[test]
    fn source_resolution_does_not_guess_from_message_text() {
        let explicit = resolve_source(Some("Claude_Code"), None, b"{}", "json");
        assert_eq!(explicit.source_id, Some("claude-code"));
        let filename = resolve_source(
            None,
            Some("C:\\selected\\codex-session.jsonl"),
            b"{}",
            "jsonl",
        );
        assert_eq!(filename.source_id, Some("codex"));
        let generic = resolve_source(
            None,
            None,
            br#"{"role":"user","content":"I use trae and cursor but no product field"}"#,
            "json",
        );
        assert_eq!(generic.source_id, None);
        let claude = resolve_source(
            None,
            None,
            br#"{"type":"user","message":{"role":"user","content":"x"},"parentUuid":"synthetic"}"#,
            "jsonl",
        );
        assert_eq!(claude.source_id, Some("claude-code"));
        let ambiguous = resolve_source(None, Some("trae-cursor-export.json"), b"{}", "json");
        assert_eq!(ambiguous.detection, "ambiguous");
        assert!(ambiguous.warning.is_some());
    }

    #[test]
    fn sensitive_names_are_rejected_without_path_access() {
        for name in [
            "C:\\Users\\synthetic\\AppData\\Local\\Google\\Chrome\\User Data\\Default\\Network\\Cookies",
            "Login Data",
            "state.vscdb",
            "database.db",
            ".env",
            "credentials.json",
            "id_ed25519",
            "session.sqlite-wal",
        ] {
            assert!(sensitive_name(name), "should reject {name}");
        }
        for name in [
            "claude-session.jsonl",
            "shared-chat.md",
            "report.json",
            "notes.txt",
        ] {
            assert!(!sensitive_name(name), "should allow {name}");
        }
    }

    #[test]
    fn display_names_are_stable() {
        let names = PRODUCT_IDS
            .iter()
            .map(|id| product_display_name(id))
            .collect::<Vec<_>>();
        assert_eq!(names.len(), 9);
        assert!(names.contains(&"豆包"));
    }

    #[allow(dead_code)]
    fn _json_object_guard(object: &serde_json::Map<String, Value>) -> usize {
        object.len()
    }
}
