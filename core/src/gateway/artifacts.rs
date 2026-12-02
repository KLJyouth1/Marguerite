//! 产物台账（Epic A）RPC：列出 / 查询 / 登记 / 系统打开 / 内联编辑。
//!
//! 与 `tools::file_change::file_change` 同数据源，面向前端「产物抽屉」：
//! `artifacts.list` 游标分页、`artifacts.get` 单条详情、`artifacts.register`
//! 显式登记、`artifacts.open_in_system` 调 OS 默认程序打开、
//! `artifacts.edit_inline` 写回文本文件内容。
//!
//! 错误码（历史固定，前端兼容）：
//! - 1401  缺少 id 或 path
//! - 1404  产物不存在 / 路径不存在
//! - 1502  系统打开失败
//! - 1503  内联编辑失败

use axum::body::Body;
use axum::body::Bytes as AxumBytes;
use axum::extract::Path as AxumPath;
use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use serde_json::{json, Value};

use crate::gateway::_helpers::{rpc_err, rpc_ok};
use crate::gateway::server::GatewayState;
use crate::tools::file_change::ArtifactEntry;

/// `artifacts.list`：返回指定会话中 Agent 生成的产物文件列表（游标分页）。
///
/// 参数：`sessionKey`/`session_key`/`session`（三选一）、`cursor`（上一页末条 ts）、`limit`（默认 50）。
/// 返回 `{artifacts, has_more, next_cursor}`，兼容既有前端调用（无 cursor/limit 时退化为全量首页）。
pub fn artifacts_list(params: &Value) -> Value {
    let session = params
        .get("sessionKey")
        .or_else(|| params.get("session_key"))
        .or_else(|| params.get("session"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let cursor = params.get("cursor").and_then(Value::as_u64);
    let limit = params
        .get("limit")
        .and_then(Value::as_u64)
        .map(|n| n as usize)
        .unwrap_or(50);
    let (items, has_more, next_cursor) = if params
        .get("allSessions")
        .and_then(Value::as_bool)
        .unwrap_or(false)
    {
        // 「我的文件」聚合面：跨会话合并（本应用只在这里读全量桶）。
        crate::tools::file_change::list_all_artifacts(cursor, limit)
    } else {
        crate::tools::file_change::list_artifacts(session, cursor, limit)
    };
    json!({
        "artifacts": items.iter().map(|a| json!({
            "id": a.id,
            "name": a.name,
            "path": a.path,
            "kind": a.kind,
            "size": a.size,
            "ts": a.ts,
            "mime": a.mime.as_deref().unwrap_or(""),
            "session_key": a.session_key,
            // 产物血缘（PRD §2.3）：展示「由哪个会话产出」。与 session_key 同源，
            // 只是给前端一个语义化字段，不造第二份事实。
            "produced_by_session": a.session_key,
            "sha256": a.sha256.as_deref().unwrap_or(""),
            // 磁盘实况：登记过不等于还在（可能被移动/删除/外部清理）。
            // 用登记时的绝对路径核验；相对路径的 cwd 不是会话工作区。
            "present": std::path::Path::new(a.abs_path.as_deref().unwrap_or(&a.path)).exists(),
        })).collect::<Vec<_>>(),
        "has_more": has_more,
        "next_cursor": next_cursor,
    })
}

fn artifact_value(a: &ArtifactEntry) -> Value {
    json!({
        "id": a.id,
        "name": a.name,
        "path": a.path,
        "kind": a.kind,
        "size": a.size,
        "ts": a.ts,
        "mime": a.mime.as_deref().unwrap_or(""),
        "session_key": a.session_key,
        // 产物血缘（PRD §2.3）：`artifacts.get` 必须能回答「由哪个会话产出」。
        "produced_by_session": a.session_key,
        "sha256": a.sha256.as_deref().unwrap_or(""),
        "present": std::path::Path::new(a.abs_path.as_deref().unwrap_or(&a.path)).is_file(),
    })
}

/// `artifacts.get`：按 id 返回完整产物条目（含 mime / session_key）。
pub fn artifacts_get(params: &Value) -> Value {
    let id = params.get("id").and_then(Value::as_str).unwrap_or("");
    if id.is_empty() {
        return rpc_err(1401, "缺少 artifact id");
    }
    match crate::tools::file_change::get_artifact(id) {
        Some(a) => rpc_ok(artifact_value(&a)),
        None => rpc_err(1404, "产物不存在"),
    }
}

/// `artifacts.register`：显式重新登记产物（R1 回退通道：调用方传入 session_key + path）。
pub fn artifacts_register(params: &Value) -> Value {
    let session_key = params
        .get("session_key")
        .and_then(Value::as_str)
        .unwrap_or("");
    let path = params.get("path").and_then(Value::as_str).unwrap_or("");
    let kind = params
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or("registered");
    if session_key.is_empty() {
        return rpc_err(1401, "缺少 session_key");
    }
    if path.is_empty() || !std::path::Path::new(path).is_file() {
        return rpc_err(1404, "路径不存在或不是文件");
    }
    crate::tools::file_change::record_artifact_with_session(session_key, path, kind);
    let id = format!("artifact:{}:{}", session_key, path);
    match crate::tools::file_change::get_artifact(&id) {
        Some(a) => rpc_ok(json!({
            "id": a.id,
            "path": a.path,
            "kind": a.kind,
            "mime": a.mime.as_deref().unwrap_or(""),
            "session_key": a.session_key,
            "sha256": a.sha256.as_deref().unwrap_or(""),
        })),
        None => rpc_err(1404, "登记失败"),
    }
}

/// `artifacts.open_in_system`：调用 OS 默认程序打开已登记产物。
///
/// 无 id 时的裸 `path` 只允许**工作区根目录内**的普通文件（W3.2）：直接
/// `cmd /c start <任意路径>` 等于给前端开一个任意文件/可执行程序的启动口。
/// 已登记产物按台账路径放行（可能在临时目录），但仍拦截可执行扩展名与控制字符。
pub fn artifacts_open_in_system(params: &Value) -> Value {
    let id = params.get("id").and_then(Value::as_str).unwrap_or("");
    let path = params.get("path").and_then(Value::as_str).unwrap_or("");
    let (target, registered) = if !id.is_empty() {
        match crate::tools::file_change::get_artifact(id) {
            Some(a) => (a.path, true),
            None => return rpc_err(1404, "产物不存在"),
        }
    } else if !path.is_empty() {
        (path.to_string(), false)
    } else {
        return rpc_err(1401, "缺少 artifact id 或 path");
    };
    let explicit = params.get("projectPath").and_then(Value::as_str);
    let roots = crate::workspace::resolve_for_session(explicit)
        .roots()
        .to_vec();
    let canonical = match crate::gateway::open_path::open_path_checked(&target, &roots, registered)
    {
        Ok(path) => path,
        Err(err) => return rpc_err(err.code(), &err.message()),
    };
    if crate::gateway::open_path::launch_checked(&canonical) {
        rpc_ok(json!({ "id": id, "path": target, "registered": registered }))
    } else {
        rpc_err(1502, "系统默认程序打开失败")
    }
}

/// `artifacts.edit_inline`：原地覆写已登记产物内容（带产物归属登记 + 竞态防护）。
///
/// 竞态防护（Epic A 前端契约）：前端在打开内联编辑器时记录文件 `sha256`，保存时通过
/// `expectedSha256` 回传。写入前比对磁盘当前内容哈希——若不一致，说明文件在用户编辑
/// 期间已被其它 turn 重新生成，直接写会静默覆盖模型新产物。此时返回可识别冲突错误
/// （code 1409，消息含 `sha256`/`conflict` 关键字），由前端提示「请重新载入」。
pub fn artifacts_edit_inline(params: &Value) -> Value {
    let id = params.get("id").and_then(Value::as_str).unwrap_or("");
    if id.is_empty() {
        return rpc_err(1401, "缺少 artifact id");
    }
    let content = match params.get("content") {
        Some(Value::String(s)) => s.clone(),
        Some(_) => return rpc_err(1401, "content 必须是字符串"),
        None => return rpc_err(1401, "缺少 content"),
    };
    // 前端回传其最后所见内容的 sha256（camelCase 或 snake_case 均可）。
    let expected_sha = params
        .get("expectedSha256")
        .or_else(|| params.get("expected_sha256"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let art = match crate::tools::file_change::get_artifact(id) {
        Some(a) => a,
        None => return rpc_err(1404, "产物不存在"),
    };
    // 竞态校验：文件在编辑期间被其它 turn 重新生成 → 拒绝静默覆盖，返回可识别冲突错误。
    if let Some(exp) = expected_sha.as_deref() {
        let current = crate::tools::file_change::sha256_of(&art.path);
        if current.as_deref() != Some(exp) {
            return rpc_err(
                1409,
                &format!(
                    "sha256 冲突（conflict）：文件 '{}' 在您编辑期间已被更新，请重新载入后再保存",
                    art.name
                ),
            );
        }
    }
    // 安全：仅允许覆写已登记产物（路径明确归属），不接收任意外部路径。
    // 仅支持 UTF-8 文本；二进制一律拒绝，避免破坏媒体产物。
    let mime = art.mime.as_deref().unwrap_or("").to_ascii_lowercase();
    let is_text = mime.starts_with("text/")
        || mime.contains("json")
        || mime.contains("xml")
        || mime.contains("javascript")
        || mime.contains("typescript")
        || art.path.ends_with(".md")
        || art.path.ends_with(".txt")
        || art.path.ends_with(".yml")
        || art.path.ends_with(".yaml")
        || art.path.ends_with(".toml")
        || art.path.ends_with(".json");
    if !is_text {
        return rpc_err(1503, "仅支持文本类产物内联编辑");
    }
    let original = match std::fs::read(&art.path) {
        Ok(bytes) => bytes,
        Err(error) => {
            return rpc_err(1503, &format!("无法读取现有产物，未执行写入: {error}"));
        }
    };
    if let Err(error) = std::fs::write(&art.path, content.as_bytes()) {
        let rollback_error = std::fs::write(&art.path, &original)
            .err()
            .map(|rollback| rollback.to_string());
        return rpc_err(
            1503,
            &format!(
                "内联编辑写入失败: {error}；恢复原内容结果: {}",
                rollback_error.as_deref().unwrap_or("已恢复")
            ),
        );
    }
    let sess = art.session_key.clone();
    crate::tools::file_change::record_artifact_with_session(&sess, &art.path, "modified");
    match crate::tools::file_change::get_artifact(id) {
        Some(a) => rpc_ok(artifact_value(&a)),
        None => {
            let rollback_error = std::fs::write(&art.path, &original)
                .err()
                .map(|rollback| rollback.to_string());
            rpc_err(
                1404,
                &format!(
                    "登记失败；恢复原内容结果: {}",
                    rollback_error.as_deref().unwrap_or("已恢复")
                ),
            )
        }
    }
}

// ---------------------------------------------------------------------------
// REST：GET /api/v1/artifacts/{id}（控制台唯一的产物取字节通道）
// ---------------------------------------------------------------------------

/// `GET /api/v1/artifacts/{id}`：把产物文件本体交给控制台。
///
/// # 为什么缺失它就是「产物下载必然坏」
///
/// 控制台的产物取字节**只有 REST 一条路**：`webui/src/utils/chat/artifacts.ts::artifactDownloadUrl`
/// 对「有 `id`、没有 `download_url`」的产物直接拼 `/api/v1/artifacts/{id}`（Rust 台账里的产物正是
/// 这个形状）。下载按钮（`useChatArtifactShareController::downloadArtifact`）与内联文本编辑
/// （`useArtifactActions::loadTextContent`）都走它。对照之下 `open_in_system` / `edit_inline`
/// 都是「RPC 优先、REST 兜底」，所以在纯 Rust 托管下只有下载这条是死的（501 → 前端弹「下载失败」）。
///
/// # 安全
///
/// API 只接受 **id**，且 id 必须命中 Rust 产物台账（`file_change::get_artifact`）——台账里的路径
/// 是 agent 真实产出并登记过的，调用方无法用它去读任意文件。换成「按 URL 里的路径读文件」就是
/// 任意文件读取漏洞，故此处绝不接受路径。会话键还必须与产物台账里的归属一致（见
/// [`requested_session_key`]），否则 404 —— 知道 id 不足以跨会话读取。
///
/// `?variant=thumb` 会被忽略（Rust 没有缩略图存储）：返回原图而不是伪造一个空图 —— 前端把它当
/// 图片显示即可，代价是缩略图网格会拉整图（已知差距，见 AGENTS.md）。
///
/// Rust 台账里查不到 id 时**兜底问侧车**（R61）：控制台展示的产物有两种来源 —— Rust
/// `artifacts.register` 登记的与侧车台账里的。Rust 若一律 404，「Python 引擎产出的产物
/// 点下载必失败」。侧车离线则保持 404（不假装成功、也不把 501 伪装成下载结果）。
pub async fn artifact_download(
    State(state): State<std::sync::Arc<GatewayState>>,
    AxumPath(id): AxumPath<String>,
    uri: axum::http::Uri,
    headers: axum::http::HeaderMap,
) -> Response {
    if !crate::gateway::approvals::origin_allowed(
        headers
            .get(header::ORIGIN)
            .and_then(|value| value.to_str().ok()),
        headers
            .get(header::HOST)
            .and_then(|value| value.to_str().ok()),
    ) {
        return (
            StatusCode::FORBIDDEN,
            axum::Json(json!({
                "error": "cross-origin requests are not allowed",
                "code": "FORBIDDEN_ORIGIN",
            })),
        )
            .into_response();
    }
    // 产物字节是本地文件内容：必须与 WS/审批同一 token，否则本机任意进程
    // 只要猜中 id 就能读走用户产物（id 含路径，容易被枚举）。
    if !crate::gateway::auth::rest_authorized(&headers, Some(&uri), &state.token) {
        return (
            StatusCode::UNAUTHORIZED,
            axum::Json(json!({
                "error": "UNAUTHORIZED",
                "code": "UNAUTHORIZED",
                "message": "缺少或错误的本地网关 token",
            })),
        )
            .into_response();
    }
    let Some(entry) = crate::tools::file_change::get_artifact(&id) else {
        return match crate::gateway::sidecar_proxy::forward_get(&state, &uri, &headers).await {
            // 侧车也没有（或其自己回 404）→ 如实把侧车的回答交给控制台
            Some(resp) if resp.status() != StatusCode::NOT_FOUND => resp,
            // 侧车 404：回本进程同形的载荷（前端只认 code=NOT_FOUND）
            Some(_) => artifact_not_found(),
            // 侧车离线：保持既有 404 语义（契约逐字不变）
            None => artifact_not_found(),
        };
    };
    // 会话归属：pyengine 的同一路由在会话键缺失/不符时回 404（`_session_id_for_download`
    // 拿不到会话即 NOT_FOUND）。Rust 若只认 id，换一个会话键（或不带）也能读走
    // 别的会话的产物 —— 与侧车契约分歧，也是越权面。回 404 而不是 403 同样是刻意的：
    // 403 会泄露「这个 id 存在」。
    if requested_session_key(&headers, &uri).as_deref() != Some(entry.session_key.as_str()) {
        return artifact_not_found();
    }
    let path = std::path::PathBuf::from(&entry.path);
    let Ok(file) = tokio::fs::File::open(&path).await else {
        return artifact_not_found();
    };
    // 目录类产物 / 已被删除的文件：都是「取不到」→ 404，而不是 500 或空响应。
    // 从同一文件句柄取长度，避免台账 size 过期，也避免 metadata/open 之间的替换竞态。
    let content_length = match file.metadata().await {
        Ok(meta) if meta.is_file() => meta.len(),
        _ => return artifact_not_found(),
    };
    // 流式返回：产物可能是几十上百 MB，整块读进内存会顶高网关占用（`Content-Length` 仍如实给出，
    // 前端据此在解码前拦掉超大文本）。
    let stream = futures_util::stream::unfold((file, false), |(mut file, failed)| async move {
        use tokio::io::AsyncReadExt;
        if failed {
            return None;
        }
        let mut buf = vec![0u8; 64 * 1024];
        match file.read(&mut buf).await {
            Ok(0) => None,
            Ok(n) => {
                buf.truncate(n);
                Some((Ok::<_, std::io::Error>(AxumBytes::from(buf)), (file, false)))
            }
            Err(error) => {
                // 把读取失败交给 HTTP body stream，不能把中途 I/O 错误伪装成正常 EOF。
                Some((Err(error), (file, true)))
            }
        }
    });
    let mime = entry
        .mime
        .clone()
        .unwrap_or_else(|| "application/octet-stream".to_string());
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CONTENT_LENGTH, content_length.to_string())
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{}\"", ascii_filename(&entry.name)),
        )
        // 产物可能在同一路径被重新生成，缓存副本会让内联编辑器读到过期内容
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from_stream(stream))
        .unwrap_or_else(|_| artifact_not_found())
}

/// 请求里的会话键（与 pyengine `session_key.request_session_key` 同优先级：
/// 品牌名头 → 旧名头 → 查询参数）。头优先是刻意的 —— URL 里的凭据会进日志与 Referer，
/// 查询参数只为兼容不能设请求头的调用方保留。
fn requested_session_key(headers: &axum::http::HeaderMap, uri: &axum::http::Uri) -> Option<String> {
    for name in ["x-marguerite-session-key", "x-opensquilla-session-key"] {
        if let Some(value) = headers.get(name).and_then(|v| v.to_str().ok()) {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    for pair in uri.query()?.split('&') {
        let Some((key, raw)) = pair.split_once('=') else {
            continue;
        };
        if key == "sessionKey" || key == "session_key" {
            let decoded = percent_decode(raw);
            let trimmed = decoded.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}

/// 只解 `%XX` 与 `+`，够查询参数用（不引入 URL 解析依赖）。
fn percent_decode(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let decoded = std::str::from_utf8(&bytes[i + 1..i + 3])
                    .ok()
                    .and_then(|hex| u8::from_str_radix(hex, 16).ok());
                match decoded {
                    Some(byte) => {
                        out.push(byte);
                        i += 3;
                    }
                    None => {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// 未登记 / 取不到的产物（载荷与 pyengine `api_artifacts` 同形）
fn artifact_not_found() -> Response {
    (
        StatusCode::NOT_FOUND,
        axum::Json(serde_json::json!({
            "error": "Artifact not found",
            "code": "NOT_FOUND",
        })),
    )
        .into_response()
}

/// `Content-Disposition` 里的文件名必须是纯 ASCII（非 ASCII 走 RFC 5987 会很啰嗦，
/// 而控制台自己用 `artifact.name` 落盘，这里只需给非浏览器客户端一个可读名字）。
fn ascii_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim().trim_start_matches('.').to_string();
    if trimmed.is_empty() {
        "artifact".to_string()
    } else {
        trimmed
    }
}

#[cfg(test)]
mod rest_tests {
    use super::*;

    #[test]
    fn inline_edit_writes_content_and_refreshes_the_registered_entry() {
        let dir = std::env::temp_dir().join(format!("mgt-inline-edit-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).expect("创建临时目录");
        let path = dir.join("note.txt");
        std::fs::write(&path, "old").expect("写入原始产物");
        let session = format!("agent:main:webchat:inline-{}", uuid::Uuid::new_v4());
        crate::tools::file_change::record_artifact_with_session(
            &session,
            path.to_str().expect("UTF-8 路径"),
            "created",
        );
        let id = format!("artifact:{}:{}", session, path.to_string_lossy());

        let out = artifacts_edit_inline(&json!({
            "id": id,
            "content": "new content",
            "expectedSha256": crate::tools::file_change::sha256_of(path.to_str().unwrap()),
        }));
        assert_eq!(out["code"], 0, "{out}");
        assert_eq!(
            std::fs::read_to_string(&path).expect("读取新内容"),
            "new content"
        );
        let entry = crate::tools::file_change::get_artifact(&id).expect("重新登记后可回读");
        assert_eq!(entry.kind, "modified");
        assert_eq!(entry.size, 11);

        crate::tools::file_change::clear_artifacts(&session);
        std::fs::remove_dir_all(dir).expect("清理临时目录");
    }

    #[test]
    fn requested_session_key_prefers_brand_header_then_legacy_then_query() {
        let mut headers = axum::http::HeaderMap::new();
        let uri: axum::http::Uri = "/api/v1/artifacts/x?sessionKey=q".parse().unwrap();
        assert_eq!(requested_session_key(&headers, &uri).as_deref(), Some("q"));
        headers.insert("x-opensquilla-session-key", "legacy".parse().unwrap());
        assert_eq!(
            requested_session_key(&headers, &uri).as_deref(),
            Some("legacy"),
            "旧名头优先于查询参数"
        );
        headers.insert("x-marguerite-session-key", "brand".parse().unwrap());
        assert_eq!(
            requested_session_key(&headers, &uri).as_deref(),
            Some("brand"),
            "品牌名头优先于旧名头"
        );
        // 空值不算来源：否则空键会匹配上「空会话」的产物
        headers.remove("x-opensquilla-session-key");
        headers.insert("x-marguerite-session-key", "  ".parse().unwrap());
        assert_eq!(requested_session_key(&headers, &uri).as_deref(), Some("q"));
    }

    #[test]
    fn percent_decode_handles_escapes_and_plus() {
        assert_eq!(percent_decode("agent%3Amain"), "agent:main");
        assert_eq!(percent_decode("a+b"), "a b");
        // 非法转义原样保留（不能吞字节，否则键会被悄悄改写成另一个值）
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%zz"), "%zz");
    }

    #[test]
    fn ascii_filename_is_header_safe() {
        assert_eq!(ascii_filename("report final.txt"), "report final.txt");
        assert_eq!(ascii_filename("产物.png"), "__.png");
        // 引号/换行不能带进头（否则可被用来注入响应头）
        assert_eq!(ascii_filename("a\"b\r\nc.txt"), "a_b__c.txt");
        // 全被剥掉的名字不能变成空串或纯点号
        assert_eq!(ascii_filename("..."), "artifact");
        assert_eq!(ascii_filename(""), "artifact");
    }
}
