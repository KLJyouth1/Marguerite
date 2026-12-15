//! `session_refs.*` RPC 适配器：严格参数边界、稳定错误码与真实磁盘存储。

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::model::{
    now_rfc3339, render_untrusted_context, scan_package, Finding, Package, Permission, RefError,
    RefResult, Selection, Variant, REDACTION_RULES, REDACTION_RULE_VERSION, SCHEMA,
};
use super::parser::{parse_bytes, ParseOptions, ParsedImport};
use super::store::{now_ms, MaterializeRequest, Store, UseRequest};
use crate::gateway::protocol::RpcError;
use crate::persistence::config::Config;

/// WS/HTTP 已通过本地 gateway token 认证；协议中的 userId/actor 不得用于切换身份。
/// 多用户隔离由 Store 的 actor 参数与独立 grant 裁决，供未来远程身份适配和单测使用。
const LOCAL_ACTOR: &str = "local-owner";

/// Base64 的 3→4 分组与少量头部余量；用于在解码前拒绝明显超限的输入。
const BASE64_DECODED_GROUP: usize = 3;
const BASE64_ENCODED_GROUP: usize = 4;
const BASE64_INPUT_HEADROOM: usize = 16;

fn actor(_params: &Value) -> String {
    LOCAL_ACTOR.to_string()
}

fn required_string<'a>(params: &'a Value, field: &str) -> RefResult<&'a str> {
    params
        .get(field)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| RefError::invalid(field, "不可为空"))
}

fn optional_string<'a>(params: &'a Value, field: &str) -> Option<&'a str> {
    params.get(field).and_then(Value::as_str)
}

fn session_key(params: &Value) -> RefResult<&str> {
    params
        .get("sessionKey")
        .or_else(|| params.get("session_key"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| RefError::invalid("sessionKey", "不可为空"))
}

fn expected_revision(params: &Value) -> RefResult<u64> {
    params
        .get("expectedRevision")
        .and_then(Value::as_u64)
        .filter(|revision| *revision > 0)
        .ok_or_else(|| RefError::invalid("expectedRevision", "必须是当前正整数修订号"))
}

fn expected_hash(params: &Value) -> RefResult<&str> {
    required_string(params, "expectedPackageSha256")
}

fn grant_id(params: &Value) -> RefResult<&str> {
    required_string(params, "grantId")
}

fn variant(params: &Value) -> RefResult<Variant> {
    Variant::parse(optional_string(params, "variant"))
}

fn default_store_root() -> PathBuf {
    Config::data_dir().join("session-refs")
}

/// 存储根注入：仅供同进程测试/嵌入宿主隔离；WS 生产入口使用 [`dispatch`] 的固定数据目录。
pub fn dispatch_with_store(root: &Path, method: &str, params: &Value) -> Result<Value, RpcError> {
    dispatch_ref_with_store(root, method, params).map_err(RefError::to_rpc)
}

fn ok_package(package: Package) -> RefResult<Value> {
    let findings = package.redaction.findings.len();
    let secret_findings = package
        .redaction
        .findings
        .iter()
        .filter(|finding| finding.category == "secret")
        .count();
    let mut package = package;
    for artifact in &mut package.artifacts {
        artifact.data_base64 = None;
    }
    Ok(json!({
        "ok": true,
        "schema": SCHEMA,
        "package": package,
        "packageId": package.package_id,
        "revision": package.revision,
        "variant": package.variant,
        "rawSha256": package.raw_sha256,
        "packageSha256": package.package_sha256,
        "grantId": package.permission.grant_id,
        "permission": package.permission,
        "findingCount": findings,
        "secretFindingCount": secret_findings,
        "selectedMessageCount": package.selected_messages().len(),
        "selectedArtifactCount": package.selected_artifacts().len(),
    }))
}

pub fn dispatch(method: &str, params: &Value) -> Result<Value, RpcError> {
    dispatch_ref(&default_store_root(), method, params).map_err(RefError::to_rpc)
}

fn dispatch_ref(root: &Path, method: &str, params: &Value) -> RefResult<Value> {
    match method {
        "session_refs.import" => import(root, params),
        "session_refs.get" => get(root, params),
        "session_refs.list" => list(root, params),
        "session_refs.update" => update(root, params),
        "session_refs.redact" => redact(root, params),
        "session_refs.authorize" => authorize(root, params),
        "session_refs.materialize" => materialize(root, params),
        "session_refs.parse" => parse_import(params),
        "session_refs.importContent" => import_content(root, params),
        "session_refs.formats" => formats(),
        "session_refs.validate" => validate(params),
        "session_refs.render" => render(root, params),
        "session_refs.scan" => scan(params),
        _ => Err(RefError::new(
            "SESSION_REF_METHOD_UNKNOWN",
            format!("未知 session_refs 方法：{method}"),
        )),
    }
}

fn dispatch_ref_with_store(root: &Path, method: &str, params: &Value) -> RefResult<Value> {
    dispatch_ref(root, method, params)
}

fn import(root: &Path, params: &Value) -> RefResult<Value> {
    let package_value = params
        .get("package")
        .cloned()
        .or_else(|| params.get("payload").cloned())
        .ok_or_else(|| RefError::invalid("package", "必须提供 SessionRefPackage v1 JSON"))?;
    let package = Package::from_value(package_value)?;
    let workspace_id = optional_string(params, "workspaceId").map(str::to_string);
    let stored =
        Store::open(root)?.import(&actor(params), session_key(params)?, workspace_id, package)?;
    ok_package(stored)
}

fn get(root: &Path, params: &Value) -> RefResult<Value> {
    let package = Store::open(root)?.get(
        &actor(params),
        required_string(params, "packageId")?,
        variant(params)?,
        session_key(params)?,
        now_ms(),
    )?;
    ok_package(package)
}

fn list(root: &Path, params: &Value) -> RefResult<Value> {
    let items = Store::open(root)?.list(&actor(params), session_key(params)?, variant(params)?)?;
    Ok(json!({ "ok": true, "packages": items, "count": items.len() }))
}

fn update(root: &Path, params: &Value) -> RefResult<Value> {
    let selection_value = params
        .get("selection")
        .cloned()
        .ok_or_else(|| RefError::invalid("selection", "必须提供完整 selection 对象"))?;
    let selection: Selection = serde_json::from_value(selection_value).map_err(|e| {
        RefError::at(
            "SESSION_REF_SCHEMA_INVALID",
            "selection",
            format!("selection 非法：{e}"),
        )
    })?;
    let package = Store::open(root)?.update_selection(
        &actor(params),
        required_string(params, "packageId")?,
        expected_revision(params)?,
        expected_hash(params)?,
        session_key(params)?,
        selection,
    )?;
    ok_package(package)
}

fn redact(root: &Path, params: &Value) -> RefResult<Value> {
    let rules = params
        .get("rules")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect::<Vec<_>>()
        })
        .unwrap_or_else(|| REDACTION_RULES.iter().map(|r| (*r).to_string()).collect());
    let package = Store::open(root)?.redact(
        &actor(params),
        required_string(params, "packageId")?,
        expected_revision(params)?,
        expected_hash(params)?,
        session_key(params)?,
        rules,
    )?;
    ok_package(package)
}

fn authorize(root: &Path, params: &Value) -> RefResult<Value> {
    let permission_value = params
        .get("permission")
        .cloned()
        .ok_or_else(|| RefError::invalid("permission", "必须提供新的 permission 对象"))?;
    let permission: Permission = serde_json::from_value(permission_value).map_err(|e| {
        RefError::at(
            "SESSION_REF_SCHEMA_INVALID",
            "permission",
            format!("permission 非法：{e}"),
        )
    })?;
    let package = Store::open(root)?.authorize(
        &actor(params),
        required_string(params, "packageId")?,
        expected_revision(params)?,
        expected_hash(params)?,
        session_key(params)?,
        permission,
    )?;
    ok_package(package)
}

fn workspace(params: &Value) -> RefResult<(String, PathBuf)> {
    let workspace_id = required_string(params, "workspaceId")?.to_string();
    let path = crate::gateway::workspaces::workspace_path_for(&workspace_id).ok_or_else(|| {
        RefError::at(
            "SESSION_REF_WORKSPACE_UNKNOWN",
            "workspaceId",
            "workspaceId 不在当前工作区注册表中",
        )
    })?;
    Ok((workspace_id, PathBuf::from(path)))
}

fn materialize(store_root: &Path, params: &Value) -> RefResult<Value> {
    let (workspace_id, workspace_root) = workspace(params)?;
    let ids = params
        .get("artifactIds")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect::<Vec<_>>()
        });
    let actor = actor(params);
    let use_ref = UseRequest {
        actor: &actor,
        package_id: required_string(params, "packageId")?,
        variant: variant(params)?,
        expected_revision: expected_revision(params)?,
        expected_hash: expected_hash(params)?,
        grant_id: grant_id(params)?,
        session_key: session_key(params)?,
        workspace_id: &workspace_id,
        now_ms: now_ms(),
    };
    let artifacts = Store::open(store_root)?.materialize(MaterializeRequest {
        use_ref,
        workspace_root: &workspace_root,
        artifact_ids: ids.as_deref(),
    })?;
    Ok(json!({
        "ok": true,
        "packageId": required_string(params, "packageId")?,
        "workspaceId": workspace_id,
        "artifacts": artifacts,
        "count": artifacts.len(),
    }))
}

fn decode_input(params: &Value) -> RefResult<Vec<u8>> {
    if let Some(text) = params.get("text").and_then(Value::as_str) {
        if params.get("dataBase64").is_some() {
            return Err(RefError::invalid(
                "input",
                "text 与 dataBase64 只能二选一，避免歧义",
            ));
        }
        return Ok(text.as_bytes().to_vec());
    }
    let encoded = params
        .get("dataBase64")
        .and_then(Value::as_str)
        .ok_or_else(|| RefError::invalid("input", "必须提供 text 或 dataBase64"))?;
    if encoded.len()
        > super::parser::MAX_IMPORT_BYTES
            .saturating_div(BASE64_DECODED_GROUP)
            .saturating_mul(BASE64_ENCODED_GROUP)
            .saturating_add(BASE64_INPUT_HEADROOM)
    {
        return Err(RefError::at(
            "SESSION_REF_IMPORT_TOO_LARGE",
            "input",
            "base64 输入超过导入上限",
        ));
    }
    use base64::Engine as _;
    base64::engine::general_purpose::STANDARD
        .decode(encoded.trim())
        .map_err(|error| {
            RefError::at(
                "SESSION_REF_IMPORT_BASE64_INVALID",
                "dataBase64",
                format!("输入 base64 解码失败：{error}"),
            )
        })
}

fn parse_options<'a>(params: &'a Value, bytes: &'a [u8]) -> ParseOptions<'a> {
    ParseOptions {
        bytes,
        format: optional_string(params, "format"),
        filename: optional_string(params, "filename"),
        source_product: params
            .get("sourceProduct")
            .or_else(|| params.get("product"))
            .and_then(Value::as_str),
        external_id: optional_string(params, "externalId"),
        title: optional_string(params, "title"),
        now_ms: now_ms(),
    }
}

fn import_preview(parsed: ParsedImport) -> Value {
    let findings = scan_package(&parsed.package);
    let package = &parsed.package;
    let chars = package
        .messages
        .iter()
        .map(|message| message.text.chars().count())
        .sum::<usize>();
    let mut value = json!({
        "ok": true,
        "dryRun": true,
        "format": parsed.format,
        "fileCount": parsed.file_count,
        "unparsedMessageCount": parsed.unparsed_messages,
        "attachmentReferenceCount": parsed.attachment_references,
        "codeBlockCount": parsed.code_blocks,
        "toolEventCount": parsed.tool_events,
        "preview": {
            "source": package.source,
            "session": package.session,
            "messageCount": package.messages.len(),
            "selectedMessageCount": package.selected_messages().len(),
            "artifactCount": package.artifacts.len(),
            "characterCount": chars,
            "startedAt": package.session.started_at,
            "endedAt": package.session.ended_at,
            "warnings": package.provenance.warnings,
            "importSummary": package.provenance.extra.get("importSummary"),
        },
        "findings": findings,
        "findingCount": findings.len(),
        "secretFindingCount": findings.iter().filter(|f| f.category == "secret").count(),
        "package": package,
    });
    if let Some(object) = value.as_object_mut() {
        for artifact in object
            .get_mut("package")
            .and_then(|p| p.get_mut("artifacts"))
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            if let Some(item) = artifact.as_object_mut() {
                item.remove("dataBase64");
            }
        }
    }
    value
}

fn parse_import(params: &Value) -> RefResult<Value> {
    let bytes = decode_input(params)?;
    let parsed = parse_bytes(parse_options(params, &bytes))?;
    Ok(import_preview(parsed))
}

fn import_content(root: &Path, params: &Value) -> RefResult<Value> {
    if let Some(value) = params.get("reimport") {
        if !value.is_boolean() {
            return Err(RefError::invalid("reimport", "必须是布尔值"));
        }
    }
    let bytes = decode_input(params)?;
    let parsed = parse_bytes(parse_options(params, &bytes))?;
    let workspace_id = optional_string(params, "workspaceId").map(str::to_string);
    let reimport = params
        .get("reimport")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let stored = Store::open(root)?.import_with_options(
        &actor(params),
        session_key(params)?,
        workspace_id,
        parsed.package,
        reimport,
    )?;
    ok_package(stored)
}

fn formats() -> RefResult<Value> {
    Ok(json!({
        "ok": true,
        "formats": super::parser::supported_formats(),
        "inputEncodings": ["utf-8", "utf-8-bom", "base64"],
        "externalAccess": "none; filenames, links and ZIP paths are metadata only",
        "sourceProducts": super::sources::source_products(),
        "capabilityRegistry": super::sources::capability_registry(),
    }))
}

fn validate(params: &Value) -> RefResult<Value> {
    let package_value = params
        .get("package")
        .cloned()
        .ok_or_else(|| RefError::invalid("package", "不可为空"))?;
    let package = Package::from_value(package_value)?;
    let hash = super::model::verify_integrity(&package)?;
    Ok(json!({
        "ok": true,
        "valid": true,
        "packageSha256": hash,
        "revision": package.revision,
        "messageCount": package.messages.len(),
        "artifactCount": package.artifacts.len(),
    }))
}

/// 发送前校验与渲染。`session_refs.render` 仅供预览/契约测试；chat.send 复用同一入口。
fn render(root: &Path, params: &Value) -> RefResult<Value> {
    let (workspace_id, _) = workspace(params)?;
    let actor = actor(params);
    let now = now_ms();
    let use_ref = UseRequest {
        actor: &actor,
        package_id: required_string(params, "packageId")?,
        variant: variant(params)?,
        expected_revision: expected_revision(params)?,
        expected_hash: expected_hash(params)?,
        grant_id: grant_id(params)?,
        session_key: session_key(params)?,
        workspace_id: &workspace_id,
        now_ms: now,
    };
    let package = Store::open(root)?.authorize_use(use_ref, "context:use")?;
    let rendered =
        render_untrusted_context(&package, &actor, session_key(params)?, &workspace_id, now)?;
    Ok(json!({
        "ok": true,
        "packageId": package.package_id,
        "revision": package.revision,
        "packageSha256": package.package_sha256,
        "grantId": package.permission.grant_id,
        "rendered": rendered,
        "chars": rendered.chars().count(),
        "selectedMessageCount": package.selected_messages().len(),
        "omittedRanges": package.selection.omitted_ranges,
        "truncated": package.selection.truncated,
    }))
}

fn scan(params: &Value) -> RefResult<Value> {
    let package_value = params
        .get("package")
        .cloned()
        .ok_or_else(|| RefError::invalid("package", "不可为空"))?;
    let package = Package::from_value(package_value)?;
    let findings: Vec<Finding> = super::model::scan_package(&package);
    let categories: Vec<&str> = findings
        .iter()
        .map(|finding| finding.category.as_str())
        .collect();
    Ok(json!({
        "ok": true,
        "findings": findings,
        "count": findings.len(),
        "secretCount": categories.iter().filter(|c| **c == "secret").count(),
        "redactionRuleVersion": REDACTION_RULE_VERSION,
        "rules": REDACTION_RULES,
        "scannedAt": now_rfc3339(now_ms()),
    }))
}

/// 解析本轮工作区身份；不把客户端提供的任意路径当作工作区，只接受已注册 ID 或已绑定路径。
pub fn turn_workspace_id(params: &Value, session_key: &str) -> RefResult<String> {
    if let Some(id) = params.get("workspaceId").and_then(Value::as_str) {
        if crate::gateway::workspaces::workspace_path_for(id).is_some() {
            return Ok(id.to_string());
        }
        return Err(RefError::at(
            "SESSION_REF_WORKSPACE_UNKNOWN",
            "workspaceId",
            "workspaceId 不在当前工作区注册表",
        ));
    }
    if let Some(id) = params
        .get("workspaceIds")
        .and_then(Value::as_array)
        .and_then(|items| items.first())
        .and_then(Value::as_str)
    {
        if crate::gateway::workspaces::workspace_path_for(id).is_some() {
            return Ok(id.to_string());
        }
    }
    let bound = crate::gateway::chat::resolve_session_project(session_key);
    if let Some(path) = bound {
        let entries = crate::gateway::workspaces::list(&json!({}));
        if let Some(items) = entries.get("workspaces").and_then(Value::as_array) {
            let canonical = std::fs::canonicalize(&path).unwrap_or_else(|_| PathBuf::from(&path));
            for entry in items {
                let Some(id) = entry.get("id").and_then(Value::as_str) else {
                    continue;
                };
                let Some(candidate) = entry.get("path").and_then(Value::as_str) else {
                    continue;
                };
                let candidate_real =
                    std::fs::canonicalize(candidate).unwrap_or_else(|_| PathBuf::from(candidate));
                if candidate_real == canonical {
                    return Ok(id.to_string());
                }
            }
        }
    }
    Err(RefError::at(
        "SESSION_REF_WORKSPACE_REQUIRED",
        "workspaceId",
        "带会话引用发送时必须提供已注册 workspaceId，或先把当前会话绑定到项目工作区",
    ))
}

/// chat.send 的单个引用参数。字段名同时接受 camelCase 与 snake_case 摘要。
#[derive(Debug, Clone)]
pub struct TurnRef {
    pub package_id: String,
    pub variant: Variant,
    pub revision: u64,
    pub package_sha256: String,
    pub grant_id: String,
}

impl TurnRef {
    pub fn from_value(value: &Value) -> RefResult<Self> {
        let text = |camel: &str, snake: &str| {
            value
                .get(camel)
                .or_else(|| value.get(snake))
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_string()
        };
        let revision = value
            .get("revision")
            .and_then(Value::as_u64)
            .ok_or_else(|| RefError::invalid("sessionRefs[].revision", "必须提供修订号"))?;
        Ok(Self {
            package_id: text("packageId", "package_id"),
            variant: Variant::parse(Some(&text("variant", "variant")))?,
            revision,
            package_sha256: text("packageSha256", "package_sha256"),
            grant_id: text("grantId", "grant_id"),
        })
    }
}

/// 在 chat.send 的任何持久化副作用之前解析、授权并渲染全部引用。
pub fn render_turn_refs(
    params: &Value,
    session_key: &str,
    workspace_id: &str,
    actor: &str,
) -> RefResult<Option<String>> {
    let Some(raw_items) = params.get("sessionRefs") else {
        return Ok(None);
    };
    let items = raw_items
        .as_array()
        .ok_or_else(|| RefError::invalid("sessionRefs", "必须是数组；不接受单个对象或其他类型"))?;
    if items.is_empty() {
        return Ok(None);
    }
    if items.len() > 8 {
        return Err(RefError::at(
            "SESSION_REF_TOO_MANY_CARDS",
            "sessionRefs",
            "单轮最多 8 个会话引用包",
        ));
    }
    let store = Store::open(default_store_root())?;
    let now = now_ms();
    let mut blocks = Vec::new();
    for item in items {
        let reference = TurnRef::from_value(item)?;
        let package = store.authorize_use(
            UseRequest {
                actor,
                package_id: &reference.package_id,
                variant: reference.variant,
                expected_revision: reference.revision,
                expected_hash: &reference.package_sha256,
                grant_id: &reference.grant_id,
                session_key,
                workspace_id,
                now_ms: now,
            },
            "context:use",
        )?;
        blocks.push(render_untrusted_context(
            &package,
            actor,
            session_key,
            workspace_id,
            now,
        )?);
    }
    Ok(Some(blocks.join("\n\n")))
}
