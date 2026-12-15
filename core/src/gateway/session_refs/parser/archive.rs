//! 内存 ZIP 解析：不解压到文件系统，不读取链接目标。
//! 路径、符号链接、加密、条目数、实际大小、总量和压缩比均受限。

use std::collections::HashSet;
use std::io::{Cursor, Read};

use super::super::sources::validate_zip_entry_name;
use super::{
    artifact_from_bytes, mime_for_name, parse_document, Context, Document, RefError, RefResult,
    MAX_INLINE_ARTIFACT_BYTES, MAX_INLINE_ARTIFACT_TOTAL, MAX_ZIP_COMPRESSION_RATIO,
    MAX_ZIP_ENTRIES, MAX_ZIP_ENTRY_BYTES, MAX_ZIP_UNCOMPRESSED_BYTES,
};

fn entry_error(
    index: usize,
    name: &str,
    code: &'static str,
    message: impl Into<String>,
) -> RefError {
    RefError::at(
        code,
        format!("zip.entries[{index}].name"),
        format!("ZIP 条目 {name:?}：{}", message.into()),
    )
}

fn validate_name(index: usize, name: &str) -> RefResult<()> {
    if name.is_empty()
        || name.len() > 640
        || name.contains('\0')
        || name.chars().any(char::is_control)
    {
        return Err(entry_error(
            index,
            name,
            "SESSION_REF_ZIP_ENTRY_INVALID",
            "名称为空、过长或含控制字符/NUL",
        ));
    }
    let normalized = name.replace('\\', "/");
    let relative = normalized.strip_suffix('/').unwrap_or(&normalized);
    if normalized.starts_with('/')
        || relative
            .split('/')
            .any(|part| part == ".." || part == "." || part.is_empty())
        || normalized.chars().nth(1) == Some(':')
    {
        return Err(entry_error(
            index,
            name,
            "SESSION_REF_PATH_TRAVERSAL",
            "必须是规范相对路径；拒绝绝对路径、盘符、. 或 .. 段，未写出任何文件",
        ));
    }
    Ok(())
}

fn extension(name: &str) -> String {
    name.rsplit(['/', '\\'])
        .next()
        .and_then(|base| base.rsplit_once('.'))
        .map(|(_, ext)| ext.to_ascii_lowercase())
        .unwrap_or_default()
}

fn is_text(name: &str) -> bool {
    matches!(
        extension(name).as_str(),
        "md" | "markdown" | "json" | "jsonl" | "ndjson" | "txt" | "log"
    )
}

/// 多读 1 字节用于判定「超过上限」，不把整段无界读入内存。
const READ_LIMIT_PROBE_BYTES: usize = 1;

fn read_limited(reader: &mut impl Read, limit: usize) -> std::io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader
        .take(limit.saturating_add(READ_LIMIT_PROBE_BYTES) as u64)
        .read_to_end(&mut bytes)?;
    Ok(bytes)
}

pub(super) fn parse_zip(bytes: &[u8], context: &mut Context) -> RefResult<Document> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|error| {
        RefError::at(
            "SESSION_REF_ZIP_INVALID",
            "input",
            format!("损坏或无法读取的 ZIP：{error}"),
        )
    })?;
    if archive.len() > MAX_ZIP_ENTRIES {
        return Err(RefError::at(
            "SESSION_REF_ZIP_TOO_MANY_ENTRIES",
            "input",
            format!("ZIP 最多 {MAX_ZIP_ENTRIES} 个条目，收到 {}", archive.len()),
        ));
    }
    let mut document = Document::default();
    let mut declared_total = 0u64;
    let mut actual_total = 0u64;
    let mut inline_total = 0usize;
    let mut names = HashSet::new();

    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|error| {
            RefError::at(
                "SESSION_REF_ZIP_ENTRY_INVALID",
                format!("zip.entries[{index}]"),
                format!("无法读取条目：{error}"),
            )
        })?;
        let name = entry
            .name()
            .map_err(|error| {
                entry_error(
                    index,
                    "<undecodable>",
                    "SESSION_REF_ZIP_ENTRY_INVALID",
                    format!("名称解码失败：{error}"),
                )
            })?
            .to_string();
        validate_name(index, &name)?;
        validate_zip_entry_name(&name).map_err(|mut error| {
            error.field = Some(format!("zip.entries[{index}].name"));
            error.message = format!("ZIP 条目 {name:?}：{}", error.message);
            error
        })?;
        if !names.insert(name.clone()) {
            return Err(entry_error(
                index,
                &name,
                "SESSION_REF_ZIP_ENTRY_INVALID",
                "重复条目名称",
            ));
        }
        if entry.is_dir() {
            continue;
        }
        if entry.is_symlink() {
            return Err(entry_error(
                index,
                &name,
                "SESSION_REF_ZIP_SYMLINK_REJECTED",
                "符号链接一律拒绝，不读取链接目标",
            ));
        }
        if entry.encrypted() {
            return Err(entry_error(
                index,
                &name,
                "SESSION_REF_ZIP_ENCRYPTED",
                "加密条目不能在无凭据导入流程中读取",
            ));
        }
        let declared = entry.size();
        if declared > MAX_ZIP_ENTRY_BYTES as u64 {
            return Err(entry_error(
                index,
                &name,
                "SESSION_REF_ZIP_ENTRY_TOO_LARGE",
                format!("单条目上限 {MAX_ZIP_ENTRY_BYTES} 字节"),
            ));
        }
        declared_total = declared_total.saturating_add(declared);
        if declared_total > MAX_ZIP_UNCOMPRESSED_BYTES {
            return Err(RefError::at(
                "SESSION_REF_ZIP_TOTAL_TOO_LARGE",
                "input",
                format!("声明解压总量超过 {MAX_ZIP_UNCOMPRESSED_BYTES} 字节"),
            ));
        }
        let compressed = entry.compressed_size();
        let ratio = if declared == 0 {
            0
        } else {
            declared.checked_div(compressed).unwrap_or(u64::MAX)
        };
        if ratio > MAX_ZIP_COMPRESSION_RATIO {
            return Err(entry_error(
                index,
                &name,
                "SESSION_REF_ZIP_COMPRESSION_RATIO",
                format!("声明压缩比 {ratio}，超过 {MAX_ZIP_COMPRESSION_RATIO}"),
            ));
        }
        let raw = read_limited(&mut entry, MAX_ZIP_ENTRY_BYTES).map_err(|error| {
            entry_error(
                index,
                &name,
                "SESSION_REF_ZIP_READ_FAILED",
                format!("读取失败：{error}"),
            )
        })?;
        if raw.len() > MAX_ZIP_ENTRY_BYTES || raw.len() as u64 != declared {
            return Err(entry_error(
                index,
                &name,
                "SESSION_REF_ZIP_SIZE_MISMATCH",
                format!("实际 {} 字节，声明 {declared} 字节", raw.len()),
            ));
        }
        actual_total = actual_total.saturating_add(raw.len() as u64);
        if actual_total > MAX_ZIP_UNCOMPRESSED_BYTES {
            return Err(RefError::at(
                "SESSION_REF_ZIP_TOTAL_TOO_LARGE",
                format!("zip.entries[{index}]"),
                format!("实际解压总量超过 {MAX_ZIP_UNCOMPRESSED_BYTES} 字节"),
            ));
        }

        if !is_text(&name) {
            context.count_attachment();
            if mime_for_name(&name).is_none() {
                context.warn(format!(
                    "ZIP 条目 {name} 不是可解析文本或受支持附件；原始字节未嵌入、未写出。"
                ));
                document.file_count += 1;
                continue;
            }
            if raw.len() <= MAX_INLINE_ARTIFACT_BYTES
                && inline_total.saturating_add(raw.len()) <= MAX_INLINE_ARTIFACT_TOTAL
            {
                inline_total += raw.len();
                context.add_inline_artifact(raw.len())?;
                let mut artifact = artifact_from_bytes(name.clone(), &raw, Some(index));
                artifact
                    .extra
                    .insert("sourceFile".into(), serde_json::Value::String(name.clone()));
                document.artifacts.push(artifact);
            } else {
                context.warn(format!(
                    "ZIP 附件 {name} 超过内联上限或合计预算，未嵌入包内；未读取其原始路径。"
                ));
            }
            document.file_count += 1;
            continue;
        }

        let format = match extension(&name).as_str() {
            "json" => "json",
            "jsonl" | "ndjson" => "jsonl",
            "txt" | "log" => "text",
            _ => "markdown",
        };
        match parse_document(&raw, format, Some(index), context) {
            Ok(mut parsed) => {
                parsed.file_count = 0;
                for message in &mut parsed.messages {
                    message
                        .extra
                        .insert("sourceFile".into(), serde_json::Value::String(name.clone()));
                }
                document.merge(parsed);
            }
            Err(mut error) => {
                let field = error.field.take().unwrap_or_else(|| "content".into());
                error.field = Some(format!("zip.entries[{index}]:{name}:{field}"));
                error.message = format!("ZIP 条目 {name} 解析失败：{}", error.message);
                return Err(error);
            }
        }
        document.file_count += 1;
    }
    if document.file_count == 0 {
        return Err(RefError::at(
            "SESSION_REF_ZIP_EMPTY",
            "input",
            "ZIP 中没有可导入的普通文件",
        ));
    }
    if document.messages.is_empty() && document.artifacts.is_empty() {
        return Err(RefError::at(
            "SESSION_REF_IMPORT_NO_CONTENT",
            "input",
            "ZIP 中没有可保留的消息或可识别附件，不生成空成功包",
        ));
    }
    context.warn(format!(
        "ZIP 已按内存条目解析；普通文件数 {}，未写出到暂存目录。",
        document.file_count
    ));
    Ok(document)
}
