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

use std::io::Read;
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
/// 文本类附件内联摘录的**单文件**字符上限。
///
/// 为什么必须有界：附件本身最多 30MiB，原样塞进 prompt 会直接打爆上下文；
/// 但只给路径又会让模型"以为看过"。摘录是二者之间唯一可验证的折中。
const MAX_EXCERPT_CHARS_PER_FILE: usize = 12_000;
/// 一轮所有文本附件内联摘录的**总**字符上限（多附件时逐份扣减）。
const MAX_EXCERPT_CHARS_TOTAL: usize = 36_000;
/// 单轮最多对几张图片跑系统 OCR。
///
/// 为什么有上限：OCR 是同步的 CPU/系统组件调用，20 张 4K 截图串行识别会把一轮
/// 拖到分钟级。超出的图片**明确写进模型输入**（带「最多 5 张」字样），不静默丢弃。
const MAX_OCR_IMAGES_PER_TURN: usize = 5;
/// 单张图片参与 OCR 的字节上限。超过只给路径，并在注入块里写明实际上限。
const MAX_OCR_IMAGE_BYTES: usize = 10 * 1024 * 1024;
/// 单张图片 OCR 文本注入的字符上限。
const MAX_OCR_CHARS_PER_IMAGE: usize = 4_000;
/// 单张图片 OCR 的等待上限：超过就放弃并写明原因，不让网关线程无限等。
const OCR_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(15);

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
    /// 内容寻址 id（sha256 前 12 hex）——历史回填时用它标识同一份落盘文件。
    pub id: String,
    /// 磁盘绝对路径——这就是要交给模型的那个字符串。
    pub path: PathBuf,
}

/// 解析 `attachments` 参数。
///
/// 形状（`webui/src/utils/chat/attachments.ts:126`）：
/// `{ type, mime, name, data?, file_uuid? }`——`data` 与 `file_uuid` 互斥。
///
/// 缺少两者的条目**逐条跳过**（前端在附件仍读取时可能把半成品条目发上来），
/// 但如果**一个可用条目都没有**而客户端确实声明了附件，则返回
/// `ATTACHMENT_UNUSABLE` —— 静默返回空表会让模型只看到文字、用户却以为文件已发出。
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
        // 既无 data 也无 file_uuid 的条目：**不在这里静默跳过**（见下方整体判定）。
    }
    // 关键：客户端声明了附件，但一个都不可用（上传未完成 / 上传失败 / 字段名漂移）时，
    // 此前会返回空表 → 模型只看到文字，用户却以为文件已随消息发出（真机缺陷：
    // 「附件明明在输入框里，模型却说找不到文件」）。显式失败，让问题在当轮可见。
    if parsed.is_empty() && !items.is_empty() {
        return Err(RpcError::new(
            "ATTACHMENT_UNUSABLE",
            format!(
                "本次请求带了 {} 个附件，但没有任何一个包含可读取的数据（既没有内联数据，\
                 也没有已上传的文件 id）。请在输入框里重新附加这些文件，确认上传完成后再发送。",
                items.len()
            ),
        ));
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
    let root = session_root(session_key);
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
                let mime =
                    if item.mime == "application/octet-stream" && !mime_from_sidecar.is_empty() {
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
///
/// **文本类附件会附上有界摘录**（单文件 [`MAX_EXCERPT_CHARS_PER_FILE`]、
/// 单轮合计 [`MAX_EXCERPT_CHARS_TOTAL`]）。只给路径的时代，模型要么不读、
/// 要么读失败后编内容；摘录让"模型到底看没看到内容"在请求原文里可直接核验。
/// 超限必须写明「剩余 N 字符未注入」，二进制类型必须写明「未提供内容抽取」。
pub fn render_for_turn(items: &[MaterializedAttachment]) -> Option<String> {
    if items.is_empty() {
        return None;
    }
    let mut lines = Vec::with_capacity(items.len() * LINES_PER_ATTACHMENT + TABLE_HEADER_LINES);
    let mut budget = MAX_EXCERPT_CHARS_TOTAL;
    let mut injected_any = false;
    // 已尝试 OCR 的图片数量（含被跳过/失败的），用于「最多 5 张」的显式计数。
    let mut ocr_attempted = 0usize;
    for (index, item) in items.iter().enumerate() {
        lines.push(format!(
            "[attachment {}: {} ({}, {}) — absolute path: {}]",
            index + 1,
            item.name,
            item.mime,
            human_size(item.size),
            item.path.display()
        ));
        // Office（docx/xlsx/pptx）是二进制包，但文本层就在 XML 里：能抽就抽，
        // 抽不出来如实标注，不把「没抽到」写成「看过了」。
        if !is_text_like(&item.mime, &item.name) {
            if let Some(kind) = ooxml_kind(&item.name) {
                if budget == 0 {
                    lines.push(format!(
                        "[内容未注入：本轮文本附件摘录总额度（{MAX_EXCERPT_CHARS_TOTAL} 字符）已用尽。]"
                    ));
                    continue;
                }
                let cap = budget.min(MAX_EXCERPT_CHARS_PER_FILE);
                match extract_office_text(&item.path, kind, cap) {
                    Ok((text, remaining)) if !text.trim().is_empty() => {
                        injected_any = true;
                        budget = budget.saturating_sub(text.chars().count());
                        lines.push("--- content start (extracted from Office XML) ---".to_string());
                        lines.push(text);
                        lines.push("--- content end ---".to_string());
                        if remaining > 0 {
                            lines.push(format!("[内容已截断：剩余 {remaining} 字符未注入。]"));
                        }
                    }
                    Ok(_) => {
                        lines.push(format!("[内容为空：{} 的文本层没有任何字符。]", item.name));
                    }
                    Err(reason) => {
                        lines.push(format!("[内容未注入：Office 文本抽取失败：{reason}]"));
                    }
                }
                continue;
            }
            if is_pdf_name(&item.name) {
                if budget == 0 {
                    lines.push(format!(
                        "[内容未注入：本轮文本附件摘录总额度（{MAX_EXCERPT_CHARS_TOTAL} 字符）已用尽。]"
                    ));
                    continue;
                }
                let cap = budget.min(MAX_EXCERPT_CHARS_PER_FILE);
                match extract_pdf_text(&item.path, cap) {
                    Ok((text, remaining)) if !text.trim().is_empty() => {
                        injected_any = true;
                        budget = budget.saturating_sub(text.chars().count());
                        lines.push(
                            "--- content start (extracted from PDF text layer) ---".to_string(),
                        );
                        lines.push(text);
                        lines.push("--- content end ---".to_string());
                        if remaining > 0 {
                            lines.push(format!("[内容已截断：剩余 {remaining} 字符未注入。]"));
                        }
                    }
                    Ok(_) => {
                        lines.push(format!(
                            "[PDF 未抽到文本层：{}（可能是扫描件、加密文档，或文本存放在对象流里）。\
                             需要时请按上面的绝对路径读取。]",
                            item.name
                        ));
                    }
                    Err(reason) => {
                        lines.push(format!("[内容未注入：PDF 文本层抽取失败：{reason}]"));
                    }
                }
                continue;
            }
            // 图片：走内置 Windows 系统 OCR（Windows.Media.Ocr），零安装、离线。
            // 识别不出来也必须写明原因，绝不让模型以为「看过」。
            if is_image_like(&item.mime, &item.name) {
                ocr_attempted += 1;
                if ocr_attempted > MAX_OCR_IMAGES_PER_TURN {
                    lines.push(format!(
                        "[图片未 OCR：本轮最多识别 {MAX_OCR_IMAGES_PER_TURN} 张图片，\
                         本张是第 {ocr_attempted} 张，已跳过；需要时请按上面的绝对路径读取。]"
                    ));
                    continue;
                }
                if item.size > MAX_OCR_IMAGE_BYTES {
                    lines.push(format!(
                        "[图片未 OCR：文件 {} 超过单张 OCR 上限 {}；\
                         需要时请按上面的绝对路径读取，或先缩小图片。]",
                        human_size(item.size),
                        human_size(MAX_OCR_IMAGE_BYTES)
                    ));
                    continue;
                }
                if !crate::vision::system_ocr::enabled() {
                    lines.push(
                        "[图片未 OCR：内置 OCR 已被环境变量 MARGUERITE_OCR 关闭。\
                         需要图片文字时请按上面的绝对路径读取。]"
                            .to_string(),
                    );
                    continue;
                }
                if budget == 0 {
                    lines.push(format!(
                        "[内容未注入：本轮文本附件摘录总额度（{MAX_EXCERPT_CHARS_TOTAL} 字符）已用尽。]"
                    ));
                    continue;
                }
                match crate::vision::system_ocr::recognize_file_with_timeout(
                    &item.path,
                    OCR_TIMEOUT,
                ) {
                    Ok(out) if !out.text.trim().is_empty() => {
                        injected_any = true;
                        let total = out.text.chars().count();
                        let take = budget.min(MAX_OCR_CHARS_PER_IMAGE).min(total);
                        let slice: String = out.text.chars().take(take).collect();
                        budget = budget.saturating_sub(take);
                        lines.push(format!(
                            "--- content start (extracted by Windows system OCR, language: {}) ---",
                            if out.language.is_empty() {
                                "unknown"
                            } else {
                                out.language.as_str()
                            }
                        ));
                        lines.push(slice);
                        lines.push("--- content end ---".to_string());
                        if total > take {
                            lines.push(format!("[内容已截断：剩余 {} 字符未注入。]", total - take));
                        }
                        lines.push(
                            "[OCR 文本可能有个别识别错误；精确像素内容请按上面的绝对路径读取。]"
                                .to_string(),
                        );
                    }
                    Ok(_) => lines.push(
                        "[图片未 OCR：系统 OCR 未识别到任何文字（可能是纯图形或照片）。\
                         需要时请按上面的绝对路径读取。]"
                            .to_string(),
                    ),
                    Err(e) => {
                        lines.push(format!("[图片未 OCR（{}）：{}]", e.code(), e.message()));
                    }
                }
                continue;
            }
            lines.push(format!(
                "[该类型未提供内容抽取：{}（{}）。模型未看到文件内容，需要时请按上面的绝对路径读取。]",
                item.mime, item.name
            ));
            continue;
        }
        if budget == 0 {
            lines.push(format!(
                "[内容未注入：本轮文本附件摘录总额度（{MAX_EXCERPT_CHARS_TOTAL} 字符）已用尽。]"
            ));
            continue;
        }
        let cap = budget.min(MAX_EXCERPT_CHARS_PER_FILE);
        match read_text_excerpt(&item.path, cap) {
            Ok(excerpt) => {
                if excerpt.text.is_empty() {
                    lines.push("[内容为空：该文件没有任何字符。]".to_string());
                    continue;
                }
                injected_any = true;
                budget = budget.saturating_sub(excerpt.injected);
                lines.push("--- content start ---".to_string());
                lines.push(excerpt.text);
                lines.push("--- content end ---".to_string());
                if excerpt.remaining > 0 {
                    lines.push(format!(
                        "[内容已截断：剩余 {} 字符未注入。]",
                        excerpt.remaining
                    ));
                }
            }
            Err(reason) => lines.push(format!("[内容未注入：{reason}]")),
        }
    }
    lines.push(if injected_any {
        "The attachments above include inline extracted text (OCR / Office / PDF / plain text; \
         truncation is stated explicitly); attachments without extraction provide no content. \
         Files are also on local disk at the exact absolute paths given — read them directly by \
         those paths; do not guess or search for them."
            .to_string()
    } else {
        "The files above are already on local disk at the exact absolute paths given. \
         Read them directly by that path; do not guess or search for their location."
            .to_string()
    });
    Some(lines.join("\n"))
}

/// 只给「附件已落盘 + 绝对路径」的紧凑说明块（编排/团队用）。
///
/// 为什么编排路径不注入摘录：`orchestrate.run` 会把同一段 goal 复制给每个成员，
/// 一份 4000 字符的摘录 × N 个成员既撑大提示词，也会原样进泳道卡片事件。
/// 成员本来就有文件工具，给准路径即可；普通对话仍走 [`render_for_turn`] 的全文摘录。
pub fn render_paths_only(items: &[MaterializedAttachment]) -> Option<String> {
    if items.is_empty() {
        return None;
    }
    let mut lines = Vec::with_capacity(items.len() + 1);
    lines.push(
        "[本轮附件已落盘到本机。请直接用文件工具按下面的绝对路径读取，不要猜路径、不要在工作区里搜索文件名。]"
            .to_string(),
    );
    for (index, item) in items.iter().enumerate() {
        lines.push(format!(
            "- 附件 {}：{}（{}，{}）绝对路径：{}",
            index + 1,
            item.name,
            item.mime,
            human_size(item.size),
            item.path.display()
        ));
    }
    Some(lines.join("\n"))
}

/// 异步版附件渲染：把整段同步渲染（含可能很慢的系统 OCR）挪到阻塞线程池。
///
/// 网关的 `chat.send` 是 async 上下文，直接调 [`render_for_turn`] 会让 OCR 阻塞
/// tokio 工作线程。此包装是唯一的生产入口；同步版本保留给单测与同步上下文。
pub async fn render_for_turn_async(items: Vec<MaterializedAttachment>) -> Option<String> {
    if items.is_empty() {
        return None;
    }
    match tokio::task::spawn_blocking(move || render_for_turn(&items)).await {
        Ok(rendered) => rendered,
        Err(e) => {
            // 渲染线程 panic 不能让整轮静默丢附件：退化为只给路径的说明块。
            tracing::warn!(err = %e, "附件渲染线程异常，退化为仅路径说明");
            Some(
                "The files attached to this turn are on local disk but their content could not \
                 be prepared for this request. Ask the user for the absolute paths, or retry."
                    .to_string(),
            )
        }
    }
}

/// 文本类判定：按 MIME + 扩展名双通道。`application/octet-stream` 的 `.md`
/// 在真实浏览器里很常见，所以不能只看 MIME。
fn is_text_like(mime: &str, name: &str) -> bool {
    let mime = mime.trim().to_ascii_lowercase();
    if mime.starts_with("text/") {
        return true;
    }
    if matches!(
        mime.as_str(),
        "application/json"
            | "application/xml"
            | "application/xhtml+xml"
            | "application/javascript"
            | "application/x-javascript"
            | "application/yaml"
            | "application/x-yaml"
            | "application/sql"
            | "message/rfc822"
    ) {
        return true;
    }
    let ext = name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "txt"
            | "md"
            | "markdown"
            | "csv"
            | "tsv"
            | "json"
            | "jsonl"
            | "ndjson"
            | "yaml"
            | "yml"
            | "xml"
            | "html"
            | "htm"
            | "eml"
            | "log"
            | "toml"
            | "ini"
            | "cfg"
            | "conf"
            | "sql"
            | "sh"
            | "bat"
            | "ps1"
            | "rs"
            | "py"
            | "js"
            | "ts"
            | "vue"
            | "css"
    )
}

/// 图片判定：MIME 优先，扩展名兜底（浏览器有时把 png 标成 octet-stream）。
fn is_image_like(mime: &str, name: &str) -> bool {
    if mime.trim().to_ascii_lowercase().starts_with("image/") {
        return true;
    }
    name.rsplit_once('.')
        .map(|(_, ext)| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "tif" | "tiff"
            )
        })
        .unwrap_or(false)
}

fn is_pdf_name(name: &str) -> bool {
    name.rsplit_once('.')
        .map(|(_, ext)| ext.eq_ignore_ascii_case("pdf"))
        .unwrap_or(false)
}

/// PDF 文本层抽取：只解 FlateDecode 内容流里的字符串字面量（Tj / TJ / ' / "）。
///
/// 边界（结论里必须如实标注）：扫描件（纯图片）、加密 PDF、把文本放进对象流
/// （ObjStm）的 PDF 都抽不到；此时返回空串，由调用方标注「未抽到文本层」，
/// 绝不用「看过」冒充「抽到」。
fn extract_pdf_text(path: &Path, cap: usize) -> Result<(String, usize), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("读取失败：{e}"))?;
    let head_ok = bytes.windows(4).take(1024).any(|w| w == b"%PDF");
    if !head_ok {
        return Err("不是 PDF 文件（缺少 %PDF 头）".to_string());
    }
    let mut text = String::new();
    let mut cursor = 0usize;
    while let Some(start) = find_sub(&bytes, b"stream", cursor) {
        let mut body = start + b"stream".len();
        if bytes.get(body) == Some(&b'\r') {
            body += 1;
        }
        if bytes.get(body) == Some(&b'\n') {
            body += 1;
        }
        let Some(end) = find_sub(&bytes, b"endstream", body) else {
            break;
        };
        let decoded = inflate_stream(&bytes[body..end]);
        let piece = pdf_text_ops(&decoded);
        if !piece.trim().is_empty() {
            text.push_str(&piece);
            if !text.ends_with('\n') {
                text.push('\n');
            }
        }
        cursor = end + b"endstream".len();
    }
    let total = text.chars().count();
    if total <= cap {
        return Ok((text, 0));
    }
    let sliced: String = text.chars().take(cap).collect();
    Ok((sliced, total - cap))
}

fn find_sub(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from >= haystack.len() {
        return None;
    }
    haystack[from..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}

fn inflate_stream(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    if flate2::read::ZlibDecoder::new(raw)
        .read_to_end(&mut out)
        .is_ok()
        && !out.is_empty()
    {
        return out;
    }
    raw.to_vec()
}

/// 只保留文本操作符里的字符串；遇到定位/换段操作符补换行。
fn pdf_text_ops(data: &[u8]) -> String {
    let mut out = String::new();
    let mut i = 0usize;
    while i < data.len() {
        match data[i] {
            b'(' => {
                let (s, next) = read_pdf_literal(data, i + 1);
                out.push_str(&s);
                i = next;
            }
            b'<' if data.get(i + 1) != Some(&b'<') => {
                let mut j = i + 1;
                let mut hex = String::new();
                while j < data.len() && data[j] != b'>' {
                    hex.push(data[j] as char);
                    j += 1;
                }
                if let Some(bytes) = decode_hex(&hex) {
                    out.push_str(&String::from_utf8_lossy(&bytes));
                }
                i = j.saturating_add(1);
            }
            b'T' if matches!(data.get(i + 1), Some(&b'd') | Some(&b'D') | Some(&b'*')) => {
                out.push('\n');
                i += 2;
            }
            b'E' if data.get(i + 1) == Some(&b'T') => {
                out.push('\n');
                i += 2;
            }
            _ => i += 1,
        }
    }
    out
}

fn read_pdf_literal(data: &[u8], mut i: usize) -> (String, usize) {
    let mut depth = 1usize;
    let mut out = String::new();
    while i < data.len() {
        match data[i] {
            b'\\' => {
                if let Some(&c) = data.get(i + 1) {
                    out.push(match c {
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        other => other as char,
                    });
                    i += 2;
                } else {
                    i += 1;
                }
            }
            b'(' => {
                depth += 1;
                out.push('(');
                i += 1;
            }
            b')' => {
                depth -= 1;
                if depth == 0 {
                    return (out, i + 1);
                }
                out.push(')');
                i += 1;
            }
            other => {
                out.push(other as char);
                i += 1;
            }
        }
    }
    (out, i)
}

fn decode_hex(input: &str) -> Option<Vec<u8>> {
    let cleaned: String = input.chars().filter(|c| !c.is_whitespace()).collect();
    if !cleaned.len().is_multiple_of(2) {
        return None;
    }
    let mut out = Vec::with_capacity(cleaned.len() / HEX_PAIR_BYTES);
    let bytes = cleaned.as_bytes();
    let mut i = 0usize;
    while i + 1 < bytes.len() {
        let hi = (bytes[i] as char).to_digit(16)?;
        let lo = (bytes[i + 1] as char).to_digit(16)?;
        out.push(((hi << 4) | lo) as u8);
        i += 2;
    }
    Some(out)
}

/// Office（OOXML）扩展名判定：返回 docx / xlsx / pptx 三类之一。
fn ooxml_kind(name: &str) -> Option<&'static str> {
    let ext = name
        .rsplit_once('.')
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "docx" | "docm" => Some("docx"),
        "xlsx" | "xlsm" => Some("xlsx"),
        "pptx" | "pptm" => Some("pptx"),
        _ => None,
    }
}

fn read_zip_entry(
    archive: &mut zip::ZipArchive<std::fs::File>,
    name: &str,
) -> Result<String, String> {
    let mut entry = archive
        .by_name(name)
        .map_err(|e| format!("缺少 {name}：{e}"))?;
    let mut buf = String::new();
    entry.read_to_string(&mut buf).map_err(|e| e.to_string())?;
    Ok(buf)
}

/// 剥掉 XML 标签只留文本：段落结束转成换行，五个基本实体做最小还原。
fn strip_xml_text(xml: &str, paragraph_tag: &str) -> String {
    let normalized = xml.replace(paragraph_tag, "\n");
    let mut out = String::with_capacity(normalized.len() / UTF8_MAX_BYTES_PER_CHAR);
    let mut in_tag = false;
    for ch in normalized.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

/// 从 OOXML 包里抽文本层，按 `cap` 截断并返回（文本, 剩余字符数）。
///
/// 只读 XML、剥标签，不解析样式与版式：目标是「模型能读到内容」，
/// 不是还原排版。抽不出来时返回 Err，由调用方如实标注，绝不伪造内容。
fn extract_office_text(path: &Path, kind: &str, cap: usize) -> Result<(String, usize), String> {
    let file = std::fs::File::open(path).map_err(|e| format!("打开失败：{e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|e| format!("不是有效的 Office 压缩包：{e}"))?;

    let mut parts: Vec<(String, String)> = Vec::new();
    match kind {
        "docx" => parts.push((
            "word/document.xml".to_string(),
            read_zip_entry(&mut archive, "word/document.xml")?,
        )),
        "xlsx" => {
            // 单元格文本集中在共享字符串表；纯数值单元格不含可读文本，跳过。
            if let Ok(shared) = read_zip_entry(&mut archive, "xl/sharedStrings.xml") {
                parts.push(("xl/sharedStrings.xml".to_string(), shared));
            }
        }
        "pptx" => {
            // zip 9 的 `file_names()` 产出 `ZipResult<Cow<str>>`：坏名跳过，不整包失败。
            // 但跳过必须留痕：每个坏名单独 warn，末尾再汇总一次总数，
            // 否则「解不出来就丢掉」等于把损坏伪装成「这份 pptx 本来就没内容」。
            let mut undecodable = 0usize;
            let mut names: Vec<String> = Vec::new();
            for entry in archive.file_names() {
                match entry {
                    Ok(name) => names.push(name.into_owned()),
                    Err(error) => {
                        undecodable += 1;
                        tracing::warn!(
                            path = %path.display(),
                            error = %error,
                            "pptx 条目名无法解码，已跳过该条目"
                        );
                    }
                }
            }
            if undecodable > 0 {
                tracing::warn!(
                    path = %path.display(),
                    skipped_entries = undecodable,
                    "pptx 共 {undecodable} 个条目名无法解码，已全部跳过"
                );
            }
            names.retain(|n| n.starts_with("ppt/slides/slide") && n.ends_with(".xml"));
            names.sort_by_key(|n| slide_index(n));
            for name in names {
                let xml = read_zip_entry(&mut archive, &name)?;
                parts.push((name, xml));
            }
        }
        other => return Err(format!("未支持的 Office 类型：{other}")),
    }

    let paragraph_tag = match kind {
        "xlsx" => "</t>",
        "pptx" => "</a:p>",
        _ => "</w:p>",
    };
    let mut text = String::new();
    for (_, xml) in parts {
        let stripped = strip_xml_text(&xml, paragraph_tag);
        if !stripped.trim().is_empty() {
            text.push_str(&stripped);
            text.push('\n');
        }
    }

    let total = text.chars().count();
    if total <= cap {
        return Ok((text, 0));
    }
    let sliced: String = text.chars().take(cap).collect();
    Ok((sliced, total - cap))
}

fn slide_index(name: &str) -> u32 {
    name.rsplit('/')
        .next()
        .unwrap_or(name)
        .trim_start_matches("slide")
        .trim_end_matches(".xml")
        .parse()
        .unwrap_or(u32::MAX)
}

/// 一次文本摘录的结果：`injected` 用于扣减总预算，`remaining` 用于截断标注。
struct Excerpt {
    text: String,
    injected: usize,
    remaining: usize,
}

/// 读取有界摘录（按**字符**而不是字节切，避免截断多字节字符）。
///
/// 非 UTF-8 文件明确返回原因，由调用方写进 prompt —— 静默不注入会让模型
/// 以为文件是空的。
fn read_text_excerpt(path: &Path, cap: usize) -> Result<Excerpt, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("读取文件失败：{e}"))?;
    let content = String::from_utf8(bytes)
        .map_err(|_| "文件不是 UTF-8 文本，未注入内容（模型可尝试按路径读取）".to_string())?;
    let total = content.chars().count();
    if total <= cap {
        return Ok(Excerpt {
            text: content,
            injected: total,
            remaining: 0,
        });
    }
    let text: String = content.chars().take(cap).collect();
    Ok(Excerpt {
        text,
        injected: cap,
        remaining: total - cap,
    })
}

/// 会话附件落盘根目录（也是 B 里追加进当轮 workspace roots 的那一个）。
pub fn session_root(session_key: &str) -> PathBuf {
    Config::data_dir()
        .join("session-files")
        .join(safe_segment(session_key))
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
            if let Err(cleanup_err) = std::fs::remove_file(&staging) {
                tracing::debug!(error = %cleanup_err, path = %staging.display(), "附件暂存文件清理失败");
            }
            write_failed(e)
        })?;
    }
    Ok(MaterializedAttachment {
        name: file_name,
        mime: mime.to_string(),
        size: bytes.len(),
        id: short_hash(bytes),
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

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 渲染预算：每条附件 4 行 + 2 行表头/表尾。
const LINES_PER_ATTACHMENT: usize = 4;
const TABLE_HEADER_LINES: usize = 2;
/// 十六进制/UTF-8 解码的字节压缩比。
const HEX_PAIR_BYTES: usize = 2;
const UTF8_MAX_BYTES_PER_CHAR: usize = 3;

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
    fn session_attachment_root_reads_attachments_but_not_outside_paths() {
        let project = temp_root("bound-project");
        let session = "agent:main:webchat:attachment-root-test";
        let att_root = session_root(session);
        std::fs::create_dir_all(&att_root).unwrap();
        let att = write_one(
            &att_root,
            "notes.txt",
            "text/plain",
            b"unique-attachment-content: BOUND-ROOT-7",
        )
        .unwrap();
        let roots = crate::tools::fs_path::RootSet::new(vec![project.clone(), att_root.clone()]);

        // 绑定项目后，附件绝对路径必须能被解析并读到真实内容。
        let resolved = roots
            .resolve(&att.path.display().to_string())
            .expect("attachment path must resolve under the appended session root");
        assert_eq!(
            std::fs::read_to_string(&resolved).unwrap(),
            "unique-attachment-content: BOUND-ROOT-7"
        );

        // 没有把整个磁盘打开：根外路径仍然拒绝。
        let outside = if cfg!(windows) {
            "C:\\Windows\\win.ini"
        } else {
            "/etc/hosts"
        };
        assert!(
            roots.resolve(outside).is_err(),
            "appending the attachment root must not open arbitrary absolute paths"
        );

        // 也不能横向读到别的会话附件目录。
        let sibling = session_root("agent:main:webchat:another-session").join("secret.txt");
        assert!(
            roots.resolve(&sibling.display().to_string()).is_err(),
            "only this session's attachment directory may be reachable"
        );

        let _ = std::fs::remove_dir_all(&att_root);
        let _ = std::fs::remove_dir_all(&project);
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
    fn parse_fails_loudly_when_every_declared_attachment_is_unusable() {
        // 真机缺陷复现：上传没完成/失败时，客户端仍会带 name+mime，
        // 但没有 data / file_uuid。旧实现返回空表 → 模型只看到文字，
        // 用户却以为文件已随消息发出。
        let params = json!({
            "attachments": [
                { "mime": "application/vnd.openxmlformats-officedocument.presentationml.presentation",
                  "name": "生涯发展展示.pptx" }
            ]
        });
        let error = parse(&params).unwrap_err();
        assert_eq!(error.code, "ATTACHMENT_UNUSABLE");
        assert!(
            error.message.contains("重新附加"),
            "错误必须给出可执行的修复动作：{}",
            error.message
        );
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
        let item = write_one(
            &root,
            r"C:\fakepath\报告.pptx",
            "application/pdf",
            b"payload",
        )
        .unwrap();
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
        assert_eq!(
            files.len(),
            1,
            "identical bytes must not create a second file"
        );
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
    fn render_for_turn_extracts_docx_text_layer() {
        use std::io::Write as _;
        let root = temp_root("docx-extract");
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut writer = zip::ZipWriter::new(&mut buf);
            let options = zip::write::SimpleFileOptions::default();
            writer.start_file("word/document.xml", options).unwrap();
            writer
                .write_all(
                    b"<w:document><w:body><w:p><w:r><w:t>MARGUERITE-DOCX-42</w:t></w:r></w:p></w:body></w:document>",
                )
                .unwrap();
            writer.finish().unwrap();
        }
        let docx = write_one(
            &root,
            "brief.docx",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            buf.get_ref(),
        )
        .unwrap();
        let rendered = render_for_turn(std::slice::from_ref(&docx)).expect("非空");
        assert!(
            rendered.contains("MARGUERITE-DOCX-42"),
            "docx 文本层必须被注入：{rendered}"
        );
        assert!(
            !rendered.contains("该类型未提供内容抽取"),
            "docx 不应再被标注为无抽取：{rendered}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn render_for_turn_injects_text_content_and_labels_binary_without_extraction() {
        let root = temp_root("render");
        let text = write_one(
            &root,
            "notes.txt",
            "text/plain",
            b"unique-marker: MARGUERITE-SECRET-42",
        )
        .unwrap();
        // 2026-11-11：`.pptx/.docx/.xlsx` 与 PDF 现在都会尝试抽文本层，所以
        // 「无抽取」这条改用真正没有文本层的类型（图片）来断言；Office 损坏包与
        // 无文本层 PDF 各另有断言。
        let binary = write_one(&root, "chart.png", "image/png", &vec![0u8; 2048]).unwrap();
        let rendered = render_for_turn(&[text.clone(), binary]).expect("non-empty input renders");

        assert!(rendered.contains("notes.txt"), "{rendered}");
        assert!(rendered.contains("2.0 KB"), "{rendered}");
        assert!(
            rendered.contains(&text.path.display().to_string()),
            "absolute path must be present verbatim: {rendered}"
        );
        assert!(
            rendered.contains("MARGUERITE-SECRET-42"),
            "text content must be injected, not just the path: {rendered}"
        );
        assert!(
            rendered.contains("--- content start ---") && rendered.contains("--- content end ---"),
            "content must be delimited so the model can tell it apart from the instruction: {rendered}"
        );
        // 2026-11-11：图片现在会先尝试系统 OCR，所以「没有抽取到内容」的措辞
        // 从「该类型未提供内容抽取」变成「图片未 OCR：<具体原因>」。
        // 断言强度不变：仍要求明确写出「未抽取」的原因，而不是静默略过。
        assert!(
            rendered.contains("图片未 OCR"),
            "binary attachments must state the reason no content was extracted: {rendered}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn render_for_turn_extracts_pdf_text_layer() {
        let root = temp_root("pdf-extract");
        let pdf = b"%PDF-1.4\n1 0 obj<<>>stream\nBT /F1 12 Tf 72 712 Td (MARGUERITE-PDF-7) Tj ET\nendstream endobj\ntrailer<<>>\n%%EOF";
        let item = write_one(&root, "spec.pdf", "application/pdf", pdf).unwrap();
        let rendered = render_for_turn(std::slice::from_ref(&item)).expect("非空");
        assert!(
            rendered.contains("MARGUERITE-PDF-7"),
            "PDF 文本层必须被注入：{rendered}"
        );
        assert!(
            !rendered.contains("该类型未提供内容抽取"),
            "PDF 不再被标注为无抽取：{rendered}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn render_for_turn_inflates_flate_compressed_pdf_stream() {
        use std::io::Write as _;
        let mut encoder =
            flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(b"BT (MARGUERITE-FLATE-9) Tj ET").unwrap();
        let compressed = encoder.finish().unwrap();
        let mut pdf = Vec::new();
        pdf.extend_from_slice(b"%PDF-1.5\n1 0 obj<<>>stream\n");
        pdf.extend_from_slice(&compressed);
        pdf.extend_from_slice(b"\nendstream endobj\ntrailer<<>>\n%%EOF");

        let root = temp_root("pdf-flate");
        let item = write_one(&root, "flate.pdf", "application/pdf", &pdf).unwrap();
        let rendered = render_for_turn(std::slice::from_ref(&item)).expect("非空");
        assert!(
            rendered.contains("MARGUERITE-FLATE-9"),
            "FlateDecode 内容流必须被解压并注入：{rendered}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn render_for_turn_reports_pdf_without_text_layer_instead_of_claiming_content() {
        let root = temp_root("pdf-scan");
        // 只有图片绘制指令、没有文本操作符：必须如实说「未抽到文本层」。
        let pdf = b"%PDF-1.7\n1 0 obj<<>>stream\nq 100 0 0 100 0 0 cm /Im0 Do Q\nendstream endobj\ntrailer<<>>\n%%EOF";
        let item = write_one(&root, "scan.pdf", "application/pdf", pdf).unwrap();
        let rendered = render_for_turn(std::slice::from_ref(&item)).expect("非空");
        assert!(
            rendered.contains("PDF 未抽到文本层"),
            "扫描件必须如实标注：{rendered}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    /// 损坏的 Office 包必须报「抽取失败 + 原因」，不能退回「该类型不提供抽取」——
    /// 后者会让用户以为格式不支持，实际是文件坏了。
    #[test]
    fn render_for_turn_reports_corrupt_office_bundle_with_reason() {
        let root = temp_root("docx-corrupt");
        let broken = write_one(
            &root,
            "broken.docx",
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            b"not-a-zip-at-all",
        )
        .unwrap();
        let rendered = render_for_turn(std::slice::from_ref(&broken)).expect("non-empty input");
        assert!(
            rendered.contains("Office 文本抽取失败"),
            "损坏的包必须报抽取失败：{rendered}"
        );
        assert!(
            !rendered.contains("该类型未提供内容抽取"),
            "损坏的 Office 包不得被说成「格式不支持」：{rendered}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn render_for_turn_truncates_with_explicit_remaining_char_count() {
        let root = temp_root("truncate");
        let mut body = "a".repeat(20_000);
        body.push_str("TAIL-UNIQUE");
        let item = write_one(&root, "long.md", "text/markdown", body.as_bytes()).unwrap();
        let rendered = render_for_turn(std::slice::from_ref(&item)).expect("renders");

        assert!(
            !rendered.contains("TAIL-UNIQUE"),
            "the tail beyond the cap must not be silently included: {rendered}"
        );
        assert!(
            rendered.contains("内容已截断：剩余 8011 字符未注入"),
            "truncation must state the exact remaining character count: {rendered}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn render_for_turn_enforces_total_budget_across_files() {
        let root = temp_root("budget");
        let files: Vec<_> = (0..4)
            .map(|i| {
                write_one(
                    &root,
                    &format!("part-{i}.txt"),
                    "text/plain",
                    "b".repeat(12_000).as_bytes(),
                )
                .unwrap()
            })
            .collect();
        let rendered = render_for_turn(&files).expect("renders");
        assert!(
            rendered.contains("本轮文本附件摘录总额度（36000 字符）已用尽"),
            "files beyond the total budget must say so explicitly: {rendered}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn render_for_turn_reports_non_utf8_text_instead_of_silently_skipping() {
        let root = temp_root("non-utf8");
        let item = write_one(&root, "gbk.txt", "text/plain", &[0xff, 0xfe, 0xfd]).unwrap();
        let rendered = render_for_turn(std::slice::from_ref(&item)).expect("renders");
        assert!(
            rendered.contains("内容未注入") && rendered.contains("不是 UTF-8"),
            "non-UTF-8 text must be reported, not treated as empty: {rendered}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn paths_only_block_lists_absolute_paths_without_copying_content() {
        let root = temp_root("paths-only");
        let item = write_one(
            &root,
            "生涯发展展示.pptx",
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            b"content-should-not-appear",
        )
        .unwrap();
        let block = render_paths_only(std::slice::from_ref(&item)).expect("非空");
        assert!(block.contains("生涯发展展示.pptx"), "{block}");
        assert!(
            block.contains(&item.path.display().to_string()),
            "必须给出绝对路径：{block}"
        );
        assert!(
            !block.contains("content-should-not-appear"),
            "编排块只给路径，不复制文件内容（避免每个成员各带一份全文）: {block}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn render_for_turn_is_silent_for_empty_input() {
        assert!(render_for_turn(&[]).is_none());
    }

    #[test]
    fn image_detection_covers_mime_and_extension_channels() {
        assert!(is_image_like("image/png", "shot.bin"));
        assert!(is_image_like("IMAGE/JPEG", "shot"));
        // 浏览器常把 png 标成 octet-stream，扩展名必须兜底。
        assert!(is_image_like("application/octet-stream", "screen.PNG"));
        assert!(is_image_like("application/octet-stream", "scan.tiff"));
        assert!(!is_image_like("application/pdf", "deck.pdf"));
        assert!(!is_image_like("text/plain", "notes.txt"));
        assert!(!is_image_like("application/octet-stream", "noext"));
    }

    #[test]
    fn images_beyond_the_per_turn_cap_are_skipped_with_an_explicit_reason() {
        let root = temp_root("ocr-cap");
        // 伪造 6 张「图片」：内容不是真图片，OCR 必然失败；本用例只断言第 6 张
        // 被**计数上限**拦下（而不是被静默丢弃）。
        let files: Vec<_> = (0..MAX_OCR_IMAGES_PER_TURN + 1)
            .map(|i| write_one(&root, &format!("shot-{i}.png"), "image/png", b"not-a-png").unwrap())
            .collect();
        let rendered = render_for_turn(&files).expect("renders");
        assert!(
            rendered.contains(&format!("本轮最多识别 {MAX_OCR_IMAGES_PER_TURN} 张图片")),
            "超过上限的图片必须写明原因与上限: {rendered}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn oversize_images_are_skipped_with_the_actual_limit() {
        let root = temp_root("ocr-oversize");
        let mut item = write_one(&root, "huge.png", "image/png", b"not-a-png").unwrap();
        // 只改声明的体积：真实落盘仍是小文件，避免测试写 10MiB。
        item.size = MAX_OCR_IMAGE_BYTES + 1;
        let rendered = render_for_turn(std::slice::from_ref(&item)).expect("renders");
        assert!(
            rendered.contains("超过单张 OCR 上限"),
            "超大图片必须写明上限: {rendered}"
        );
        assert!(
            !rendered.contains("extracted by Windows system OCR"),
            "被跳过的图片绝不能出现内容块: {rendered}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn undecodable_image_never_claims_extracted_content() {
        let root = temp_root("ocr-bad-image");
        let item = write_one(&root, "fake.png", "image/png", b"this is not a png").unwrap();
        let rendered = render_for_turn(std::slice::from_ref(&item)).expect("renders");
        assert!(
            !rendered.contains("extracted by Windows system OCR"),
            "识别失败时不得出现内容块（防止把没抽到写成看过了）: {rendered}"
        );
        assert!(
            rendered.contains("图片未 OCR"),
            "识别失败必须留下可见原因: {rendered}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
