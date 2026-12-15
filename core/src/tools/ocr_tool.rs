//! 图片文字识别工具：`ocr_image`（本地图片）与 `ocr_screen`（当前屏幕）。
//!
//! # 为什么需要
//!
//! 附件通道里的图片会由 [`crate::vision::system_ocr`] 自动识别（模型不必调工具），
//! 但 Agent 还需要两件附件通道覆盖不到的事：
//!
//! 1. 对**工作区内任意图片**按需再识别（例如自己刚截的图、生成的海报）；
//! 2. 对**当前屏幕**做识别，并把每一行文字的**屏幕坐标**带回来 —— 这是「把手伸出
//!    工作台、操控工作台外的一切」的落点：Agent 拿到 `x/y/w/h` 后可以直接调用既有的
//!    键鼠工具点击那一行字，不需要另造一套桌面控制协议。
//!
//! 引擎是系统自带的 `Windows.Media.Ocr`（零安装、离线）。不可用时返回稳定错误码 +
//! 修复指引，绝不返回空字符串冒充成功。

use std::collections::HashMap;
use std::path::PathBuf;

use serde_json::json;
use serde_json::Value;

use crate::agent::tool_cycle::ToolResult;
use crate::tools::builtin::make_local_tool;
use crate::tools::fs_path::RootSet;
use crate::vision::system_ocr::{self, OcrError, OcrOutput};

/// 工具返回文本的默认字符上限（与附件注入的 4000 字符量级一致）。
const DEFAULT_MAX_CHARS: usize = 12_000;
/// 屏幕识别的等待上限：截屏本身 + 识别，给足 30s，超时如实报 `OCR_TIMEOUT`。
const SCREEN_OCR_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

fn ok(data: String) -> Result<ToolResult, anyhow::Error> {
    Ok(ToolResult::Success {
        data,
        metadata: HashMap::new(),
    })
}

fn err(code: &str, message: String) -> Result<ToolResult, anyhow::Error> {
    Ok(ToolResult::Error {
        message,
        code: code.to_string(),
    })
}

fn max_chars_from(args: &HashMap<String, String>) -> usize {
    args.get("max_chars")
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|v| *v > 0)
        .unwrap_or(DEFAULT_MAX_CHARS)
}

/// 把识别结果转成稳定 JSON：`text` 是截断后的正文，`truncated` 明确是否截过。
fn output_json(out: &OcrOutput, max_chars: usize) -> Value {
    let total = out.text.chars().count();
    let text: String = out.text.chars().take(max_chars).collect();
    let lines: Vec<Value> = out
        .lines
        .iter()
        .map(|line| {
            json!({
                "text": line.text,
                // 几何缺失就是 null：调用方不得把 null 当 (0,0) 去点。
                "x": line.bbox.map(|b| b.x),
                "y": line.bbox.map(|b| b.y),
                "w": line.bbox.map(|b| b.w),
                "h": line.bbox.map(|b| b.h),
            })
        })
        .collect();
    json!({
        "engine": "windows.media.ocr",
        "language": out.language,
        "image": { "width": out.image_width, "height": out.image_height },
        "chars": total,
        "truncated": total > max_chars,
        "text": text,
        "lines": lines,
    })
}

fn error_result(e: &OcrError) -> Result<ToolResult, anyhow::Error> {
    // 把「当前机器到底能不能用」一并给出：用户不必猜是语言包、开关还是平台问题。
    let availability = system_ocr::availability();
    err(e.code(), format!("{}\n诊断：{availability}", e.message()))
}

/// `ocr_image`：识别工作区内一张图片。
pub fn ocr_image_tool(workspace: PathBuf) -> Box<dyn crate::mcp::registry::ToolExecutor> {
    let run: crate::tools::builtin::ToolFn = std::sync::Arc::new(
        move |args: &HashMap<String, String>| {
            let args = args.clone();
            let workspace = workspace.clone();
            Box::pin(async move {
                let raw = args.get("path").cloned().unwrap_or_default();
                if raw.trim().is_empty() {
                    return err(
                        "ARG_MISSING",
                        "缺少 path：请给出图片在工作区内的路径。".to_string(),
                    );
                }
                let roots = RootSet::single(workspace);
                let path = match roots.resolve(&raw) {
                Ok(p) => p,
                Err(e) => {
                    return err(
                        "PATH_ESCAPES_WORKSPACE",
                        format!(
                            "路径不在工作区内，已拒绝：{e}。\
                             若用户给的是工作区外的图片，请让用户把它拖进对话附件（附件会落盘到会话目录后可直接识别）。"
                        ),
                    )
                }
            };
                if !path.is_file() {
                    return err(
                        "OCR_READ_FAILED",
                        format!("不是可读取的文件：{}", path.display()),
                    );
                }
                let max_chars = max_chars_from(&args);
                let target = path.clone();
                let outcome = match tokio::task::spawn_blocking(move || {
                    system_ocr::recognize_file_with_timeout(&target, SCREEN_OCR_TIMEOUT)
                })
                .await
                {
                    Ok(v) => v,
                    Err(e) => return err("OCR_THREAD_PANIC", format!("OCR 线程异常退出：{e}")),
                };
                match outcome {
                    Ok(out) => ok(output_json(&out, max_chars).to_string()),
                    Err(e) => error_result(&e),
                }
            })
        },
    );
    make_local_tool(
        "ocr_image",
        "用系统内置 OCR（Windows.Media.Ocr，离线、零安装）识别一张图片里的文字。\
         返回整段文本与逐行文本框（图片像素坐标）；坐标为 null 表示系统未给出几何，不得猜。\
         引擎不可用时返回 OCR_* 错误码与修复指引。",
        json!({
            "type": "object",
            "properties": {
                "path": { "type": "string", "description": "图片路径（工作区内，可相对可绝对）" },
                "max_chars": { "type": "integer", "description": "返回文本的字符上限，默认 12000" }
            },
            "required": ["path"]
        }),
        run,
    )
}

/// `ocr_screen`：截屏 → 系统 OCR → 返回屏幕坐标框。
pub fn ocr_screen_tool(workspace: PathBuf) -> Box<dyn crate::mcp::registry::ToolExecutor> {
    let run: crate::tools::builtin::ToolFn = std::sync::Arc::new(
        move |args: &HashMap<String, String>| {
            let args = args.clone();
            let workspace = workspace.clone();
            Box::pin(async move {
                let max_chars = max_chars_from(&args);
                let (png, origin_x, origin_y) =
                    match crate::tools::computer_use::capture_screen_png(&workspace).await {
                        Ok(v) => v,
                        Err(e) => return err("SCREEN_CAPTURE_FAILED", format!("截屏失败：{e}")),
                    };
                let target = png.clone();
                let outcome = match tokio::task::spawn_blocking(move || {
                    system_ocr::recognize_file_with_timeout(&target, SCREEN_OCR_TIMEOUT)
                })
                .await
                {
                    Ok(v) => v,
                    Err(e) => return err("OCR_THREAD_PANIC", format!("OCR 线程异常退出：{e}")),
                };
                // 临时截图用完即删：它是中间产物，不是交付物。
                let _ = std::fs::remove_file(&png);
                let _ = std::fs::remove_file(format!("{}.dim", png.display()));
                match outcome {
                    Ok(out) => {
                        let mut payload = output_json(&out, max_chars);
                        // 把图片像素坐标平移成**屏幕坐标**：截图原点在多屏/缩放场景下不一定是 (0,0)。
                        if let Some(Value::Array(lines)) = payload.get_mut("lines") {
                            for line in lines.iter_mut() {
                                for (key, shift) in [("x", origin_x), ("y", origin_y)] {
                                    let shifted = line
                                        .get(key)
                                        .and_then(Value::as_f64)
                                        .map(|v| json!(v + shift as f64));
                                    if let Some(value) = shifted {
                                        line[key] = value;
                                    }
                                }
                            }
                        }
                        if let Some(obj) = payload.as_object_mut() {
                            obj.insert("coordinate_space".to_string(), json!("screen"));
                            obj.insert(
                                "screen_origin".to_string(),
                                json!({ "x": origin_x, "y": origin_y }),
                            );
                            obj.insert(
                            "hint".to_string(),
                            json!("把某行的 x+w/2, y+h/2 交给既有鼠标点击工具即可点到那行字；坐标为 null 的行不要点。"),
                        );
                        }
                        ok(payload.to_string())
                    }
                    Err(e) => error_result(&e),
                }
            })
        },
    );
    make_local_tool(
        "ocr_screen",
        "截取当前主屏并用系统内置 OCR 识别屏幕上的文字，返回整屏文本与逐行**屏幕坐标**\
         （coordinate_space=screen）。Agent 可据此把「屏幕上那行字」变成可点击坐标，\
         再调用既有键鼠工具完成工作台外的操作。",
        json!({
            "type": "object",
            "properties": {
                "max_chars": { "type": "integer", "description": "返回文本的字符上限，默认 12000" }
            }
        }),
        run,
    )
}
