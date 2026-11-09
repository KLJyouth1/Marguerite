//! `chat.send` 的附件通道：把用户拖进输入框的文件变成磁盘上的**真实绝对路径**。
//!
//! 历史缺陷（实测）：前端 `useChatSend` 早就把 `attachments` 与 `displayText` 一起
//! 塞进了 `chat.send` 的参数（`webui/src/composables/chat/useChatSend.ts:1721`），
//! 但 Rust 侧从未读取这两个字段。于是用户上传一份 PPT 后，模型只看到一句文本，
//! 既不知道文件在哪也不知道多大，只能去猜路径、反复找文件——真实发生过子代理去
//! 猜 `D:/Downloads/聊天`、撞满轮次上限、烧掉 80 万 token、工具调用 0 次。
//!
//! 两条来源通道，由前端按体积决定：
//!
//! - **inline**：`<= 2MB`，浏览器读成 base64 随消息直接发来（`data` 字段）；
//! - **staged**：`> 2MB`，前端先 `POST /api/v1/files/upload` 到 Python 侧车，
//!   只带 `file_uuid`。引擎必须回头 `GET /api/v1/files/<uuid>` 取回字节，
//!   否则这份附件在本进程里**根本不存在**。
//!
//! 落盘是**内容寻址**的：`<data_dir>/session-files/<session>/<sha12>-<name>`。
//! 同一份文件重复发送不会重复写盘，重试轮次也不会堆垃圾。

use std::path::{Path, PathBuf};

use base64::Engine as _;
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::gateway::methods::GatewayContext;
use crate::gateway::protocol::RpcError;
use crate::persistence::config::Config;

/// 单附件上限：与侧车 `uploads._DEFAULT_MAX_FILE_BYTES`（30MiB）对齐。
/// 放开这个值没有意义——侧车会先一步用 413 拒掉。
const MAX_ATTACHMENT_BYTES: usize = 30 * 1024 * 1024;
/// 单轮附件数量上限。超过就明确报错，不做静默截断：
/// 用户以为自己发了 30 张图、模型只看到 20 张，比直接失败更难排查。
const MAX_ATTACHMENTS_PER_TURN: usize = 20;
/// 从侧车取回暂存字节的超时。loopback + 最大 30MiB，60s 足够且不会拖死整轮。
const STAGED_FETCH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(60);

/// 附件字节的来源。
#[derive(Debug)]
enum Payload {
    /// 前端内联的 base64（已经解码）。
    Inline(Vec<u8>),
    /// 侧车暂存的 uuid，需要 HTTP 取回。
    Staged(String),
}

/// 从 `chat.send` 参数解析出来的单个附件（尚未落盘）。
#[derive(Debug)]
pub struct IncomingAttachment {
    name: String,
    mime: String,
    payload: Payload,
}

/// 已经落到磁盘、可以写进模型输入的附件。
#[derive(Debug, Clone)]
pub struct MaterializedAttachment {
    pub name: String,
    pub mime: String,
    pub size: usize,
    /// 磁盘绝对路径——这就是要交给模型的那个字符串。
    pub path: PathBuf,
}

/// 解析 `attachments` 参数。
///
/// 形状（`webui/src/utils/chat/attachments.ts:126`）：
/// `{ type, mime, name, data?, file_uuid? }`——`data` 与 `file_uuid` 互斥。
///
/// 缺少两者的条目**跳过**而不是报错：前端在附件还在读取（`inline_pending`）时
/// 也可能把半成品条目发上来，此时应当按"没有这个附件"处理，而不是整条消息失败。
pub fn parse(params: &Value) -> Result<Vec<IncomingAttachment>, RpcError> {
    let Some(items) = params.get("attachments").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    if items.len() > MAX_ATTACHMENTS_PER_TURN {
        return Err(RpcError::new(
            "ATTACHMENT_TOO_MANY",
            format!(
                "单轮最多附加 {MAX_ATTACHMENTS_PER_TURN} 个文件，本次收到 {} 个。",
                items.len()
            ),
        ));
    }
    let mut parsed = Vec::with_capacity(items.len());
    for item in items {
        let name = item
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("attachment")
            .to_string();
        let mime = item
            .get("mime")
            .and_then(Value::as_str)
            .or_else(|| item.get("type").and_then(Value::as_str))
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("application/octet-stream")
            .to_string();

        if let Some(encoded) = item.get("data").and_then(Value::as_str) {
            let trimmed = encoded.trim();
            if trimmed.is_empty() {
                continue;
            }
            // `data:` URL 前缀在部分浏览器路径里会残留，剥掉再解码。
            let raw = trimmed
                .split_once("base64,")
                .map(|(_, tail)| tail)
                .unwrap_or(trimmed);
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(raw)
                .map_err(|e| {
                    RpcError::new(
                        "ATTACHMENT_DECODE_FAILED",
                        format!("附件「{name}」的内联数据无法解码：{e}"),
                    )
                })?;
            if bytes.len() > MAX_ATTACHMENT_BYTES {
                return Err(RpcError::new(
                    "ATTACHMENT_TOO_LARGE",
                    format!(
                        "附件「{name}」为 {}，超过 {} 的上限，请压缩后重试。",
                        human_size(bytes.len()),
                        human_size(MAX_ATTACHMENT_BYTES)
                    ),
                ));
            }
            parsed.push(IncomingAttachment {
                name,
                mime,
                payload: Payload::Inline(bytes),
            });
        } else if let Some(file_uuid) = item
            .get("file_uuid")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            parsed.push(IncomingAttachment {
                name,
                mime,
                payload: Payload::Staged(file_uuid.to_string()),
            });
        }
    }
    Ok(parsed)
}

/// 把所有附件落盘，返回带绝对路径的清单。
///
/// 空输入直接返回空表，不产生任何目录（绝大多数轮次没有附件）。
pub async fn materialize(
    ctx: &GatewayContext,
    session_key: &str,
    incoming: Vec<IncomingAttachment>,
) -> Result<Vec<MaterializedAttachment>, RpcError> {
    if incoming.is_empty() {
        return Ok(Vec::new());
    }
    let root = Config::data_dir()
        .join("session-files")
        .join(safe_segment(session_key));
    std::fs::create_dir_all(&root).map_err(|e| {
        RpcError::new(
            "ATTACHMENT_WRITE_FAILED",
            format!("无法创建附件目录 {}：{e}", root.display()),
        )
    })?;

    let mut out = Vec::with_capacity(incoming.len());
    for item in incoming {
        let (bytes, resolved_mime) = match item.payload {
            Payload::Inline(bytes) => (bytes, item.mime),
            Payload::Staged(uuid) => {
                let (bytes, mime_from_sidecar) = fetch_staged(ctx, &uuid).await?;
                let mime = if item.mime == "application/octet-stream" && !mime_from_sidecar.is_empty()
                {
                    mime_from_sidecar
                } else {
                    item.mime
                };
                (bytes, mime)
            }
        };
        out.push(write_one(&root, &item.name, &resolved_mime, &bytes)?);
    }
    Ok(out)
}

/// 把一轮附件渲染成模型输入尾部的说明块。
///
/// 格式刻意贴近 pyengine 既有的 `render_attachment_material_marker`
/// （`attachment_workspace.py:69`）——模型对这种 marker 已经有效果，
/// 不需要自创第三种写法。
pub fn render_for_turn(items: &[MaterializedAttachment]) -> Option<String> {
    if items.is_empty() {
        return None;
    }
    let mut lines = Vec::with_capacity(items.len() + 1);
    for (index, item) in items.iter().enumerate() {
        lines.push(format!(
            "[attachment {}: {} ({}, {}) — absolute path: {}]",
            index + 1,
            item.name,
            item.mime,
            human_size(item.size),
            item.path.display()
        ));
    }
    lines.push(
        "The files above are already on local disk at the exact absolute paths given. \
         Read them directly by that path; do not guess or search for their location."
            .to_string(),
    );
    Some(lines.join("\n"))
}

// ---------------------------------------------------------------------------
// 内部实现
// ---------------------------------------------------------------------------

/// 落盘单个附件（内容寻址；已存在且大小一致则直接复用）。
fn write_one(
    root: &Path,
    name: &str,
    mime: &str,
    bytes: &[u8],
) -> Result<MaterializedAttachment, RpcError> {
    if bytes.len() > MAX_ATTACHMENT_BYTES {
        return Err(RpcError::new(
            "ATTACHMENT_TOO_LARGE",
            format!(
                "附件「{name}」为 {}，超过 {} 的上限。",
                human_size(bytes.len()),
                human_size(MAX_ATTACHMENT_BYTES)
            ),
        ));
    }
    let file_name = safe_file_name(name);
    let target = root.join(format!("{}-{}", short_hash(bytes), file_name));
    let write_failed = |e: std::io::Error| {
        RpcError::new(
            "ATTACHMENT_WRITE_FAILED",
            format!("附件「{name}」写入失败（{}）：{e}", target.display()),
        )
    };
    let reuse = std::fs::metadata(&target)
        .map(|meta| meta.is_file() && meta.len() == bytes.len() as u64)
        .unwrap_or(false);
    if !reuse {
        // 原子写：先 `.part` 再 rename，避免并发读到半份文件。
        // 名字带 pid + 纳秒，同进程内并发写同一份内容也不会互相踩。
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let staging = root.join(format!(
            ".{}-{}-{nanos}.part",
            short_hash(bytes),
            std::process::id()
        ));
        std::fs::write(&staging, bytes).map_err(write_failed)?;
        std::fs::rename(&staging, &target).map_err(|e| {
            let _ = std::fs::remove_file(&staging);
            write_failed(e)
        })?;
    }
    Ok(MaterializedAttachment {
        name: file_name,
        mime: mime.to_string(),
        size: bytes.len(),
        path: target,
    })
}

/// 从侧车取回暂存字节（`>2MB` 附件的唯一来源）。
async fn fetch_staged(
    ctx: &GatewayContext,
    file_uuid: &str,
) -> Result<(Vec<u8>, String), RpcError> {
    let base = crate::gateway::server::py_sidecar()
        .map(|sidecar| sidecar.base_url())
        .ok_or_else(|| {
            RpcError::new(
                "ATTACHMENT_SIDECAR_OFFLINE",
                "超过 2MB 的附件需要由 Python 侧车取回字节，但侧车当前未运行。\
                 请重启应用后再重新发送这个附件。"
                    .to_string(),
            )
        })?;
    let url = format!("{}/api/v1/files/{}", base.trim_end_matches('/'), file_uuid);
    let client = reqwest::Client::builder()
        .timeout(STAGED_FETCH_TIMEOUT)
        .build()
        .map_err(|e| {
            RpcError::new(
                "ATTACHMENT_FETCH_FAILED",
                format!("无法创建取回附件的请求：{e}"),
            )
        })?;
    let response = client
        .get(&url)
        .bearer_auth(&ctx.token)
        .send()
        .await
        .map_err(|e| {
            RpcError::new(
                "ATTACHMENT_FETCH_FAILED",
                format!("取回附件失败（{file_uuid}）：{e}。请重新附加该文件后再发送。"),
            )
        })?;
    let status = response.status();
    if !status.is_success() {
        let hint = match status.as_u16() {
            404 => "附件已过期或不存在",
            410 => "附件在服务重启后已丢失",
            _ => "取回附件失败",
        };
        return Err(RpcError::new(
            "ATTACHMENT_FETCH_FAILED",
            format!("{hint}（HTTP {status}），请在输入框里重新附加该文件后再发送。"),
        ));
    }
    let mime = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_string();
    let bytes = response.bytes().await.map_err(|e| {
        RpcError::new(
            "ATTACHMENT_FETCH_FAILED",
            format!("读取附件字节失败：{e}。请重新附加该文件后再发送。"),
        )
    })?;
    Ok((bytes.to_vec(), mime))
}

/// 会话键 → 安全目录名。
fn safe_segment(raw: &str) -> String {
    let mapped: String = raw
        .trim()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.' {
                c
            } else {
                '_'
            }
        })
        .collect();
    // 只由点构成的段会被文件系统解释成 `.` / `..`
    if mapped.is_empty() || mapped.chars().all(|c| c == '.') {
        return "session".to_string();
    }
    mapped.chars().take(80).collect()
}

/// 用户给的文件名 → 安全文件名（保留中文，去掉任何目录成分）。
///
/// 前端可能传来 Chrome 的 `C:\fakepath\报告.pptx`；直接拼接会穿越目录。
fn safe_file_name(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or(raw).trim();
    let mapped: String = base
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '_',
            c if (c as u32) < 0x20 => '_',
            c => c,
        })
        .collect();
    let mapped = mapped.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if mapped.is_empty() {
        return "attachment".to_string();
    }
    mapped.chars().take(120).collect()
}

/// sha256 前 6 字节（12 hex）：足够区分一轮内的不同文件，又不至于让路径难读。
fn short_hash(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().take(6).map(|b| format!("{b:02x}")).collect()
}

fn human_size(bytes: usize) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    let value = bytes as f64;
    if value >= MB {
        format!("{:.1} MB", value / MB)
    } else if value >= KB {
        format!("{:.1} KB", value / KB)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn temp_root(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "marguerite-attachments-{}-{label}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parse_decodes_inline_base64_and_keeps_mime() {
        let params = json!({
            "attachments": [
                { "type": "image/png", "mime": "image/png", "name": "shot.png", "data": "aGVsbG8=" }
            ]
        });
        let parsed = parse(&params).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].name, "shot.png");
        assert_eq!(parsed[0].mime, "image/png");
        match &parsed[0].payload {
            Payload::Inline(bytes) => assert_eq!(bytes, b"hello"),
            Payload::Staged(_) => panic!("expected inline payload"),
        }
    }

    #[test]
    fn parse_accepts_staged_uuid_and_skips_pending_entries() {
        let params = json!({
            "attachments": [
                { "type": "application/pdf", "mime": "application/pdf", "name": "deck.pdf", "file_uuid": "u-abc" },
                // 附件仍在浏览器里读取（inline_pending）：既无 data 也无 uuid
                { "type": "image/png", "mime": "image/png", "name": "reading.png" }
            ]
        });
        let parsed = parse(&params).unwrap();
        assert_eq!(parsed.len(), 1);
        match &parsed[0].payload {
            Payload::Staged(uuid) => assert_eq!(uuid, "u-abc"),
            Payload::Inline(_) => panic!("expected staged payload"),
        }
    }

    #[test]
    fn parse_rejects_invalid_base64_instead_of_silently_dropping() {
        let params = json!({
            "attachments": [{ "mime": "image/png", "name": "bad.png", "data": "!!!not-base64!!!" }]
        });
        let error = parse(&params).unwrap_err();
        assert_eq!(error.code, "ATTACHMENT_DECODE_FAILED");
    }

    #[test]
    fn parse_rejects_more_than_the_per_turn_cap() {
        let items: Vec<Value> = (0..MAX_ATTACHMENTS_PER_TURN + 1)
            .map(|i| json!({ "mime": "image/png", "name": format!("{i}.png"), "data": "aGk=" }))
            .collect();
        let params = json!({ "attachments": items });
        let error = parse(&params).unwrap_err();
        assert_eq!(error.code, "ATTACHMENT_TOO_MANY");
    }

    #[test]
    fn write_one_strips_directory_components_from_untrusted_names() {
        let root = temp_root("strip");
        let item = write_one(&root, r"C:\fakepath\报告.pptx", "application/pdf", b"payload").unwrap();
        assert_eq!(item.name, "报告.pptx");
        assert_eq!(item.path.parent().unwrap(), root.as_path());
        assert_eq!(std::fs::read(&item.path).unwrap(), b"payload");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn write_one_is_content_addressed_and_reuses_existing_file() {
        let root = temp_root("reuse");
        let first = write_one(&root, "a.pdf", "application/pdf", b"same-bytes").unwrap();
        let second = write_one(&root, "a.pdf", "application/pdf", b"same-bytes").unwrap();
        assert_eq!(first.path, second.path);
        let files: Vec<_> = std::fs::read_dir(&root).unwrap().flatten().collect();
        assert_eq!(files.len(), 1, "identical bytes must not create a second file");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn safe_segment_neutralises_dot_only_and_empty_sessions() {
        assert_eq!(safe_segment(""), "session");
        assert_eq!(safe_segment(".."), "session");
        // 斜杠被抹成下划线：任何输入都不可能逃逸出附件根目录。
        assert_eq!(safe_segment("./../etc"), "._.._etc");
        assert_eq!(safe_segment("ws.1234-abcd"), "ws.1234-abcd");
    }

    #[test]
    fn render_for_turn_states_absolute_path_and_size() {
        let root = temp_root("render");
        let item = write_one(&root, "deck.pptx", "application/vnd.ms-powerpoint", &vec![0u8; 2048])
            .unwrap();
        let rendered =
            render_for_turn(std::slice::from_ref(&item)).expect("non-empty input must render");
        assert!(rendered.contains("deck.pptx"), "{rendered}");
        assert!(rendered.contains("2.0 KB"), "{rendered}");
        assert!(
            rendered.contains(&item.path.display().to_string()),
            "absolute path must be present verbatim: {rendered}"
        );
        assert!(rendered.contains("absolute path"), "{rendered}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn render_for_turn_is_silent_for_empty_input() {
        assert!(render_for_turn(&[]).is_none());
    }
}
