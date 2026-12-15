//! 生视频工具（`video_generate`）：文本 / 图片 → 视频。
//!
//! # 为什么需要（2026-10-24）
//!
//! 多模态能力层早已能解析 `MediaKind::Video`（默认端点 `/v1/videos/generations`、
//! 能力位 `caps.video_output`、端点覆盖 `caps.video_endpoint`、自定义参数
//! `caps.video_params`），但**工具本体一直不存在** —— 用户在设置里勾了「视频输出」
//! 之后，主智能体仍然只能回「我无法生成视频」。
//!
//! 本工具补的正是这一段：把「档案声明的视频输出能力」变成一次真实的视频生成调用，
//! 并把结果**落盘到工作区**（而不是只回一个很快会过期的临时 URL）。
//!
//! # 诚实边界
//!
//! - 没有声明该能力的档案时**明确报错**并告诉用户去哪个页面勾哪个框，
//!   不假装成功、不返回占位文件；
//! - 视频端点形状远不如生图统一：同步形状（`data[].url` / `data[].b64_json` /
//!   `video_url` / `output.video_url`）直接落盘；**返回任务 id 的异步端点**
//!   （Sora / 可灵 / Runway 一类）走「提交 → 轮询 → 取片」：
//!   状态地址优先取 `status_url`（含 `{id}` 占位；可来自工具参数或档案
//!   `video_params`），未配置时按 OpenAI 约定把 `/generations` 换成 `/{id}` 推导；
//!   两者都推不出时**明确报错并给配置示例**，不会静默当成功；
//! - 白名单只放行视频生成常用键，模型不能借此往请求体里塞任意字段。
//!   `status_url` / `status_method` / `poll_interval_ms` / `poll_timeout_s`
//!   是**控制参数**，单独消费，不进请求体。

use std::collections::HashMap;
use std::sync::Arc;

use anyhow::Result;
use async_trait::async_trait;
use base64::Engine as _;
use serde_json::{json, Value};

use crate::agent::tool_cycle::ToolResult;
use crate::mcp::registry::ToolExecutor;
use crate::model::media_capability::{self, MediaEndpoint, MediaKind};
use crate::tools::file_change::{record_artifact, GENERATED_KIND};
use crate::tools::fs_path::RootSet;

/// 生视频 HTTP 通道（可注入：单测用 mock 断言请求体，不真的联网）。
#[async_trait]
pub trait VideoTransport: Send + Sync {
    /// 发起生成请求，返回上游 JSON。
    async fn generate(&self, ep: &MediaEndpoint, body: &Value) -> Result<Value, String>;
    /// 查询异步任务状态（GET 或 POST，由 `method` 决定）。
    async fn status(&self, ep: &MediaEndpoint, url: &str, method: &str) -> Result<Value, String>;
    /// 下载视频 URL 的字节（上游只回 URL 时用；视频链接普遍会过期）。
    async fn download(&self, url: &str) -> Result<Vec<u8>, String>;
}

/// 生产实现：reqwest。
pub struct HttpVideoTransport;

#[async_trait]
impl VideoTransport for HttpVideoTransport {
    async fn generate(&self, ep: &MediaEndpoint, body: &Value) -> Result<Value, String> {
        // 视频生成比出图慢一个量级（数十秒到数分钟），内层预算留 540s，
        // 外层工具超时 600s，保证「慢但正常」的请求不会被内层先掐断。
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(540))
            .build()
            .map_err(|e| format!("构造 HTTP 客户端失败: {e}"))?;
        let mut req = client.post(&ep.url).json(body);
        if !ep.api_key.is_empty() {
            req = req.header("Authorization", format!("Bearer {}", ep.api_key));
        }
        let resp = req.send().await.map_err(|e| format!("请求失败: {e}"))?;
        let status = resp.status();
        let text = resp
            .text()
            .await
            .map_err(|e| format!("读取响应失败: {e}"))?;
        if !status.is_success() {
            return Err(format!(
                "上游返回 {}：{}",
                status.as_u16(),
                truncate(&text, 600)
            ));
        }
        serde_json::from_str::<Value>(&text)
            .map_err(|e| format!("上游返回非 JSON（{}）：{}", e, truncate(&text, 300)))
    }

    async fn status(&self, ep: &MediaEndpoint, url: &str, method: &str) -> Result<Value, String> {
        // 单次查询给 60s：状态接口本身很轻，慢就是上游出问题，不该拖住整个轮询预算。
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(60))
            .build()
            .map_err(|e| format!("构造 HTTP 客户端失败: {e}"))?;
        let mut req = if method.eq_ignore_ascii_case("POST") {
            // 少数服务商把查询也做成 POST（要带同一个任务体），这里只发空 JSON。
            client.post(url).json(&serde_json::json!({}))
        } else {
            client.get(url)
        };
        if !ep.api_key.is_empty() {
            req = req.header("Authorization", format!("Bearer {}", ep.api_key));
        }
        let resp = req.send().await.map_err(|e| format!("状态查询失败: {e}"))?;
        let code = resp.status();
        let text = resp
            .text()
            .await
            .map_err(|e| format!("读取状态响应失败: {e}"))?;
        if !code.is_success() {
            return Err(format!(
                "状态接口返回 {}：{}",
                code.as_u16(),
                truncate(&text, 400)
            ));
        }
        serde_json::from_str::<Value>(&text)
            .map_err(|e| format!("状态接口返回非 JSON（{}）：{}", e, truncate(&text, 300)))
    }

    async fn download(&self, url: &str) -> Result<Vec<u8>, String> {
        // 视频体积远大于图片，给 300s 下载窗口。
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(300))
            .build()
            .map_err(|e| format!("构造 HTTP 客户端失败: {e}"))?;
        let resp = client
            .get(url)
            .send()
            .await
            .map_err(|e| format!("下载失败: {e}"))?;
        if !resp.status().is_success() {
            return Err(format!("下载返回 {}", resp.status().as_u16()));
        }
        resp.bytes()
            .await
            .map(|b| b.to_vec())
            .map_err(|e| format!("下载内容读取失败: {e}"))
    }
}

fn truncate(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        let head: String = s.chars().take(n).collect();
        format!("{head}…")
    }
}

/// 当前档案未声明视频输出能力时，本地可执行的替代路径。
///
/// 顺序不是随意的：先给「不需要视频模型」的确定性本地工具，再给「真正的生成式视频」
/// 的外部依赖。这样模型不会因为一次能力缺失就停住，也不会把本地动画工具冒充成
/// 文生视频。工具是否真的注册由调用方按工具清单判断；本函数只负责给出稳定的回退建议。
pub const VIDEO_FALLBACK_TOOLS: &[(&str, &str)] = &[
    (
        "code_video",
        "源码逐字打字动画；纯本地 ffmpeg，不依赖视频模型",
    ),
    (
        "web_video",
        "HTML/CSS/JS 动效逐帧渲染；适合图表、网页动画、数据故事",
    ),
    (
        "manim_video",
        "数学/算法/几何讲解；需要本机 Manim，首次渲染较慢",
    ),
    (
        "code2video",
        "脚本/文档自动讲解片；确定性 Manim，不调用 LLM，无旁白",
    ),
];

/// 把「没有视频模型」从一句报错升级成**可执行的下一步**。
///
/// 诚实边界：不承诺这些工具一定已安装；安装/模型下载属于外部依赖，必须让用户确认。
pub fn no_video_capability_message(reason: &str) -> String {
    let options = VIDEO_FALLBACK_TOOLS
        .iter()
        .map(|(tool, when)| format!("- `{tool}`：{when}"))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "{reason}\n\n\
         当前档案没有声明「视频输出」能力。不要假装生成，也不要返回占位文件。\n\
         可以按以下顺序改走：\n\
         1) 在「设置 → 模型服务 → 选中档案 → 多模态能力 → 视频输出」勾选并填写端点；\n\
         2) 如果不需要生成式视频，改用本地确定性工具：\n{options}\n\
         3) 如果确实需要文生视频/图生视频，接入本地开源栈\
         （ComfyUI + Wan2.1 / HunyuanVideo / Stable Video Diffusion）\
         或切换到已声明视频输出的云端模型；安装与模型下载属于外部依赖，需用户确认。\n\
         4) 如果只是剪辑/转码/抽帧，不要调用 `video_generate`，改用 `media` 工具。"
    )
}

/// 按文件头判定视频扩展名（上游有时不给 mime）。
///
/// 判定顺序有讲究：AVI 与 WebM 都有固定魔数，MP4 的 `ftyp` 在偏移 4
/// （前面是 box 长度），所以三者互不冲突；认不出时兜底 mp4。
fn sniff_ext(bytes: &[u8]) -> &'static str {
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"AVI " {
        "avi"
    } else if bytes.starts_with(b"\x1aE\xdf\xa3") {
        "webm"
    } else {
        // MP4 的 `ftyp` 在偏移 4（前面是 box 长度），与上面两个魔数不冲突；
        // 命中 ftyp 与认不出都归 mp4，所以合成一个兜底分支。
        "mp4"
    }
}

/// 从单个对象里取一条视频：优先 `b64_json`，其次 `url` / `video_url`。
fn pick_from(obj: &Value) -> Option<(Option<String>, Option<String>)> {
    if let Some(b64) = obj
        .get("b64_json")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some((Some(b64.to_string()), None));
    }
    for key in ["url", "video_url"] {
        if let Some(u) = obj
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some((None, Some(u.to_string())));
        }
    }
    None
}

/// 从上游 JSON 里取出第一条视频。
///
/// 视频端点形状不统一，按真实出现的四种由内到外依次尝试：
/// 1. `{"data":[{"url":…}]}` / `{"data":[{"b64_json":…}]}`（OpenAI 兼容，最常见）
/// 2. `{"data":{…}}`（把 data 写成对象的小众实现）
/// 3. `{"video_url":…}` / `{"url":…}`（扁平返回）
/// 4. `{"output":{"video_url":…}}`（套一层 output）
///
/// 都取不到时返回错误并带上截断后的原始响应 —— 用户要能看到上游到底回了什么，
/// 否则只能反复重试同一个形状问题。
fn parse_video(v: &Value) -> Result<(Option<String>, Option<String>), String> {
    if let Some(arr) = v.get("data").and_then(Value::as_array) {
        let item = arr.first().ok_or_else(|| {
            format!(
                "上游返回 data 为空数组（未生成任何视频）：{}",
                truncate(&v.to_string(), 300)
            )
        })?;
        if let Some(hit) = pick_from(item) {
            return Ok(hit);
        }
        return Err(format!(
            "上游响应 data[0] 既无 url 也无 b64_json：{}",
            truncate(&item.to_string(), 300)
        ));
    }
    if let Some(item) = v.get("data").filter(|d| d.is_object()) {
        if let Some(hit) = pick_from(item) {
            return Ok(hit);
        }
    }
    if let Some(hit) = pick_from(v) {
        return Ok(hit);
    }
    if let Some(out) = v.get("output").filter(|o| o.is_object()) {
        if let Some(hit) = pick_from(out) {
            return Ok(hit);
        }
    }
    Err(format!(
        "上游响应中找不到视频地址或 b64 数据（可能是需要轮询的异步任务端点）：{}",
        truncate(&v.to_string(), 300)
    ))
}

/// 从上游 JSON 里找出异步任务 id（找不到 = 不是异步任务，或形状不认识）。
///
/// 覆盖真实见过的四种位置：顶层 `id/task_id/request_id`、`data.id`、
/// `output.id`、`operation.name`（Google 风格长资源名）。
fn find_task_id(v: &Value) -> Option<String> {
    const TOP_KEYS: &[&str] = &[
        "id",
        "task_id",
        "taskId",
        "request_id",
        "requestId",
        "operation_name",
    ];
    for key in TOP_KEYS {
        if let Some(s) = v
            .get(*key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            return Some(s.to_string());
        }
    }
    for parent in ["data", "output", "result", "operation"] {
        let Some(obj) = v.get(parent) else { continue };
        for key in ["id", "task_id", "name", "operation_name"] {
            if let Some(s) = obj
                .get(key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                return Some(s.to_string());
            }
        }
    }
    None
}

/// 解析状态查询地址模板（未做 `{id}` 替换）。
///
/// 优先级：工具参数 `status_url` > 档案 `video_params.status_url` > OpenAI 约定推导
/// （把生成地址结尾的 `/generations` 换成 `/{id}`）。全都拿不到 → `None`。
fn status_url_template(ep: &MediaEndpoint, extra: &HashMap<String, String>) -> Option<String> {
    if let Some(t) = extra
        .get("status_url")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        return Some(t.to_string());
    }
    if let Some(t) = ep
        .params
        .as_ref()
        .and_then(|p| p.get("status_url"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(t.to_string());
    }
    let url = ep.url.trim_end_matches('/');
    url.strip_suffix("/generations")
        .map(|base| format!("{base}/{{id}}"))
}

/// 把 `{id}` 占位替换成真实任务 id。
fn expand_status_url(template: &str, id: &str) -> String {
    template.replace("{id}", id)
}

/// 异步任务状态（解析后的三态）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TaskState {
    Pending,
    Succeeded,
    Failed,
}

/// 解析状态字段。缺状态键时按「仍在进行」处理 —— 由轮询预算兜底，
/// 不把「字段缺失」当成成功或失败。
fn classify_status(v: &Value) -> TaskState {
    let mut raw = None;
    for scope in [Some(v), v.get("data"), v.get("output"), v.get("result")] {
        let Some(obj) = scope else { continue };
        for key in ["status", "state", "task_status", "taskStatus"] {
            if let Some(s) = obj.get(key).and_then(Value::as_str) {
                raw = Some(s);
                break;
            }
        }
        if raw.is_some() {
            break;
        }
    }
    let Some(status) = raw.map(|s| s.trim().to_ascii_lowercase()) else {
        return TaskState::Pending;
    };
    match status.as_str() {
        "succeeded" | "success" | "completed" | "complete" | "done" | "finished" | "ready" => {
            TaskState::Succeeded
        }
        "failed" | "failure" | "error" | "cancelled" | "canceled" | "rejected" | "expired"
        | "blocked" => TaskState::Failed,
        _ => TaskState::Pending,
    }
}

/// 失败原因（只取一小段，避免把整包响应糊到用户脸上）。
fn failure_reason(v: &Value) -> String {
    if let Some(e) = v.get("error") {
        if let Some(s) = e.as_str() {
            return truncate(s.trim(), 300);
        }
        if let Some(s) = e.get("message").and_then(Value::as_str) {
            return truncate(s.trim(), 300);
        }
    }
    for key in ["message", "detail", "failure_reason", "reason"] {
        if let Some(s) = v.get(key).and_then(Value::as_str).map(str::trim) {
            if !s.is_empty() {
                return truncate(s, 300);
            }
        }
    }
    truncate(&v.to_string(), 300)
}

/// 轮询参数（毫秒间隔、总预算秒、查询方法），全部有界，防止模型给出离谱值。
fn poll_settings(ep: &MediaEndpoint, extra: &HashMap<String, String>) -> (u64, u64, String) {
    let pick = |key: &str| -> Option<String> {
        extra
            .get(key)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                ep.params
                    .as_ref()
                    .and_then(|p| p.get(key))
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
            })
    };
    let interval = pick("poll_interval_ms")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(DEFAULT_POLL_INTERVAL_MS)
        .clamp(MIN_POLL_INTERVAL_MS, 30_000);
    let timeout = pick("poll_timeout_s")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(DEFAULT_POLL_TIMEOUT_SECS)
        .clamp(MIN_POLL_TIMEOUT_SECS, MAX_POLL_TIMEOUT_SECS);
    let method = pick("status_method")
        .map(|s| s.to_ascii_uppercase())
        .filter(|s| s == "GET" || s == "POST")
        .unwrap_or_else(|| "GET".to_string());
    (interval, timeout, method)
}

/// 把档案里的自定义参数与工具显式参数合并进请求体。
///
/// 优先级（低 → 高）：内置最简默认 < 档案自定义参数 < 本次工具调用参数。
fn build_body(ep: &MediaEndpoint, prompt: &str, extra: &HashMap<String, String>) -> Value {
    let mut body = json!({
        "model": ep.model,
        "prompt": prompt,
    });
    let merge = |body: &mut Value, src: &Value| {
        if let (Some(dst), Some(from)) = (body.as_object_mut(), src.as_object()) {
            for (k, v) in from {
                dst.insert(k.clone(), v.clone());
            }
        }
    };
    if let Some(p) = &ep.params {
        merge(&mut body, p);
    }
    // 工具显式参数：只接受白名单键，避免模型往请求体里塞任意字段。
    for key in [
        "duration",
        "size",
        "resolution",
        "aspect_ratio",
        "fps",
        "seed",
        "negative_prompt",
        "image",
        "end_image",
        "response_format",
    ] {
        if let Some(v) = extra.get(key).map(|s| s.trim()).filter(|s| !s.is_empty()) {
            // 尾帧不是所有档案都有：没声明就不发，避免上游 400 被误读成「参数没生效」。
            if key == "end_image" && !ep.supports_end_frame {
                continue;
            }
            body[key] = match key {
                "duration" | "fps" | "seed" => json_number_or_text(v),
                _ => json!(v),
            };
        }
    }
    body
}

/// 数值型参数尽量发数字（多数服务商只认数字），解析不了就原样发字符串。
fn json_number_or_text(v: &str) -> Value {
    if let Ok(n) = v.parse::<i64>() {
        json!(n)
    } else if let Ok(f) = v.parse::<f64>() {
        json!(f)
    } else {
        json!(v)
    }
}

/// 产物实测事实（只收本次要核对的三项：时长 / 帧率 / 宽高，外加帧数）。
///
/// 为什么不直接信上游回执：`job=succeeded` 只表示出片了，不表示参数被遵守。
/// 实测同一交付里 240 帧变 239 帧、9.958 s 这类差异，只有测产物才知道。
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VideoFacts {
    pub duration_s: Option<f64>,
    pub fps: Option<f64>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub frames: Option<u64>,
}

/// `ffprobe -print_format json` 输出 → 实测事实。纯函数，便于脱离 ffprobe 断言。
pub fn parse_video_facts(raw: &str) -> Option<VideoFacts> {
    let v: Value = serde_json::from_str(raw).ok()?;
    let stream = v
        .get("streams")
        .and_then(Value::as_array)?
        .iter()
        .find(|s| s.get("codec_type").and_then(Value::as_str) == Some("video"))?;
    let fps = stream
        .get("avg_frame_rate")
        .and_then(Value::as_str)
        .and_then(parse_ratio);
    let frames = stream
        .get("nb_frames")
        .and_then(Value::as_str)
        .and_then(|s| s.trim().parse::<u64>().ok());
    let duration_s = v
        .get("format")
        .and_then(|f| f.get("duration"))
        .and_then(Value::as_str)
        .and_then(|s| s.trim().parse::<f64>().ok())
        .or_else(|| {
            stream
                .get("duration")
                .and_then(Value::as_str)
                .and_then(|s| s.trim().parse::<f64>().ok())
        });
    Some(VideoFacts {
        duration_s,
        fps,
        width: stream
            .get("width")
            .and_then(Value::as_u64)
            .map(|n| n as u32),
        height: stream
            .get("height")
            .and_then(Value::as_u64)
            .map(|n| n as u32),
        frames,
    })
}

/// `"24/1"` → `24.0`（ffprobe 的帧率是分数形式）。
fn parse_ratio(raw: &str) -> Option<f64> {
    let (num, den) = raw.split_once('/')?;
    let n = num.trim().parse::<f64>().ok()?;
    let d = den.trim().parse::<f64>().ok()?;
    if d == 0.0 {
        return None;
    }
    Some(n / d)
}

/// 请求参数 vs 产物实测：返回不一致项（空 = 一致）。
///
/// 容差口径：
/// - 时长：±1 帧（按实测帧率折算，兜底 24fps）+ 50ms 封装余量；
/// - 帧率：±0.01；
/// - 宽高：必须精确相等（`size=1280x720`；`resolution=720p/1080p` 只比高度）。
pub fn compare_requested(requested: &HashMap<String, String>, facts: &VideoFacts) -> Vec<Value> {
    let mut out = Vec::new();
    let pick = |k: &str| {
        requested
            .get(k)
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    };

    if let (Some(req), Some(actual)) = (pick("duration"), facts.duration_s) {
        if let Ok(req_s) = req.parse::<f64>() {
            let tol = 1.0 / facts.fps.unwrap_or(FALLBACK_FPS) + DURATION_MUX_SLACK_S;
            if (actual - req_s).abs() > tol {
                out.push(json!({
                    "field": "duration",
                    "requested": req_s,
                    "actual": round3(actual),
                    "tolerance": round3(tol),
                    "hint": "上游可能把 duration 读成别的键名或档位；核对该档案的 videoParams",
                }));
            }
        }
    }

    if let (Some(req), Some(actual)) = (pick("fps"), facts.fps) {
        if let Ok(req_f) = req.parse::<f64>() {
            if (actual - req_f).abs() > 0.01 {
                out.push(json!({
                    "field": "fps",
                    "requested": req_f,
                    "actual": round3(actual),
                }));
            }
        }
    }

    if let (Some(req), Some(w), Some(h)) = (pick("size"), facts.width, facts.height) {
        let norm = req.to_ascii_lowercase().replace(' ', "");
        if let Some((rw, rh)) = norm.split_once('x') {
            let ok = rw.parse::<u32>().ok() == Some(w) && rh.parse::<u32>().ok() == Some(h);
            if !ok {
                out.push(json!({
                    "field": "size",
                    "requested": req,
                    "actual": format!("{w}x{h}"),
                }));
            }
        }
    }

    if let (Some(req), Some(h)) = (pick("resolution"), facts.height) {
        let want = match req.to_ascii_lowercase().as_str() {
            "720p" => Some(720),
            "1080p" => Some(1080),
            "2k" | "1440p" => Some(1440),
            "4k" | "2160p" => Some(2160),
            _ => None,
        };
        if let Some(want) = want {
            if want != h {
                out.push(json!({
                    "field": "resolution",
                    "requested": req,
                    "actual": format!("{h}p"),
                }));
            }
        }
    }

    out
}

fn round3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// 用 ffprobe 读产物。失败返回**原因**（不返回空事实，避免把「没测到」读成「一致」）。
fn probe_video_file(path: &std::path::Path) -> Result<VideoFacts, String> {
    use crate::tools::media::{MediaRunner, SystemMediaRunner};
    let args = vec![
        "-v".to_string(),
        "error".to_string(),
        "-print_format".to_string(),
        "json".to_string(),
        "-show_format".to_string(),
        "-show_streams".to_string(),
        path.display().to_string(),
    ];
    let out = SystemMediaRunner
        .run(
            "ffprobe",
            &args,
            std::time::Duration::from_secs(FFPROBE_TIMEOUT_SECS),
        )
        .map_err(|e| format!("ffprobe 不可用或超时：{e}"))?;
    if out.exit_code != 0 {
        return Err(format!(
            "ffprobe 退出码 {}：{}",
            out.exit_code,
            out.stderr.trim().chars().take(200).collect::<String>()
        ));
    }
    parse_video_facts(&out.stdout)
        .ok_or_else(|| "ffprobe 输出无法解析（不是含视频流的 JSON）".to_string())
}

/// `video_generate` 工具。
pub struct VideoGenerateTool {
    workspace: RootSet,
    transport: Arc<dyn VideoTransport>,
}

impl VideoGenerateTool {
    pub fn new(workspace: impl Into<RootSet>, transport: Arc<dyn VideoTransport>) -> Self {
        let workspace: RootSet = workspace.into();
        Self {
            workspace,
            transport,
        }
    }

    pub fn with_http(workspace: impl Into<RootSet>) -> Self {
        Self::new(workspace, Arc::new(HttpVideoTransport))
    }

    /// 异步任务轮询：上游只回任务 id 时用。
    ///
    /// 返回 `(b64, url, 查询次数)`；失败返回 `(错误码, 用户可见文案)`。
    /// 单独抽成方法是为了能**不依赖模型档案**做单测（`execute` 会先解析能力，
    /// 测试环境里没有档案就跑不到轮询）。
    async fn poll_task(
        &self,
        ep: &MediaEndpoint,
        task_id: &str,
        args: &HashMap<String, String>,
    ) -> std::result::Result<(Option<String>, Option<String>, u32), (String, String)> {
        let Some(template) = status_url_template(ep, args) else {
            return Err((
                "VIDEO_ASYNC_NO_STATUS_URL".to_string(),
                format!(
                    "上游返回了异步任务（id={task_id}），但推不出状态查询地址。\n\
                     生成地址 `{}` 不以 `/generations` 结尾，档案里也没有 `status_url`。\n\
                     修复方式：设置 → 模型服务 → 选中该档案 → 多模态能力 → 视频的额外参数填\n\
                     {{\"status_url\":\"<查询地址，用 {{id}} 占位>\",\"poll_interval_ms\":5000}}\n\
                     例如 \"https://api.example.com/v1/videos/{{id}}\"。",
                    ep.url
                ),
            ));
        };
        if !template.contains("{id}") {
            return Err((
                "VIDEO_ASYNC_BAD_STATUS_URL".to_string(),
                format!(
                    "status_url 必须包含 `{{id}}` 占位符（当前是 `{template}`），\
                     否则每次轮询都会打到同一个地址、永远拿不到这次任务的结果。"
                ),
            ));
        }
        let poll_url = expand_status_url(&template, task_id);
        let (interval_ms, timeout_s, method) = poll_settings(ep, args);
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(timeout_s);
        let mut attempts = 0u32;
        loop {
            attempts += 1;
            let state = match self.transport.status(ep, &poll_url, &method).await {
                Ok(v) => v,
                Err(e) => {
                    return Err((
                        "VIDEO_ASYNC_STATUS_FAILED".to_string(),
                        format!(
                            "异步任务已提交（id={task_id}），但第 {attempts} 次状态查询失败：{e}\n\
                             查询地址：{poll_url}\n\
                             任务可能仍在执行，可稍后用同一 id 手动查询。"
                        ),
                    ))
                }
            };
            match classify_status(&state) {
                TaskState::Succeeded => match parse_video(&state) {
                    Ok((b64, url)) => return Ok((b64, url, attempts)),
                    Err(e) => {
                        return Err((
                            "VIDEO_ASYNC_BAD_RESULT".to_string(),
                            format!(
                                "任务已标记完成，但结果里取不到视频地址：{e}\n原始响应：{}",
                                truncate(&state.to_string(), 400)
                            ),
                        ))
                    }
                },
                TaskState::Failed => {
                    return Err((
                        "VIDEO_ASYNC_TASK_FAILED".to_string(),
                        format!(
                            "视频生成任务失败（id={task_id}，第 {attempts} 次查询）：{}",
                            failure_reason(&state)
                        ),
                    ))
                }
                TaskState::Pending => {
                    if std::time::Instant::now() >= deadline {
                        return Err((
                            "VIDEO_ASYNC_TIMEOUT".to_string(),
                            format!(
                                "视频生成任务在 {timeout_s}s 内没有完成（id={task_id}，已查询 {attempts} 次）。\n\
                                 任务可能仍在执行：稍后可用同一 id 到 {poll_url} 查询，\
                                 或调大档案 video_params 的 poll_timeout_s（上限 900）。"
                            ),
                        ));
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(interval_ms)).await;
                }
            }
        }
    }
}

#[async_trait]
impl ToolExecutor for VideoGenerateTool {
    fn name(&self) -> &str {
        "video_generate"
    }

    fn description(&self) -> &str {
        "文本/图片生成视频（多模态·视频输出）。使用当前档案声明的视频模型，\
         调用 OpenAI 兼容的 videos/generations 端点，把结果保存到工作区并登记为产物。\
         prompt 必填；duration/size/resolution/aspect_ratio/fps/seed/negative_prompt/image/end_image 可选；\
         out 可指定文件名。未声明「视频输出」能力时会报错并给出配置指引（不会假装生成）。\
         \n**参数是否真的生效以产物实测为准**：落盘后会用 ffprobe 回读时长/帧率/宽高与请求比对，\
         不一致时结果里的 paramCheck.ok=false 并列出每一处差异（job 成功 ≠ 参数被遵守）。\
         \n**能力边界**：档案未声明尾帧能力时传 end_image 会直接报错；未声明主体参考能力时，\
         图生视频只锁首帧、段内运镜由上游决定（结果里会带 capabilityWarnings）。\
         \n**动态契约**：prompt 要写出主体从什么状态到什么状态的可观察变化；只写“高级/丝滑/电影感”\
         或只让整张图推拉，容易被判成静态/低能量。需要时先加载 openmotion-director 技能把气质词\
         编译成动作脚本，生成后用它的 audit 对真实帧复核。
         \n兼容同步返回与异步任务：上游只回任务 id 时自动轮询状态地址（status_url 可含 {id} 占位），\
         默认每 5s 查一次、最多 480s，可用 poll_interval_ms / poll_timeout_s 覆盖。"
    }

    fn input_schema(&self) -> Value {
        json!({"type":"object","properties":{
            "prompt":{"type":"string","description":"视频描述（主体/动作/镜头运动/风格/氛围）"},
            "image":{"type":"string","description":"图生视频的首帧图片：URL 或 data URI（部分服务商支持）"},
            "end_image":{"type":"string","description":"图生视频的尾帧图片：URL 或 data URI（仅档案声明尾帧能力时可用）"},
            "duration":{"type":"number","description":"时长（秒），如 5 / 10；上限由上游决定"},
            "size":{"type":"string","description":"画幅尺寸，如 1280x720 / 720x1280"},
            "resolution":{"type":"string","description":"分辨率档位，如 720p / 1080p（部分服务商与 size 二选一）"},
            "aspect_ratio":{"type":"string","description":"宽高比，如 16:9 / 9:16 / 1:1"},
            "fps":{"type":"number","description":"帧率，如 24 / 30"},
            "seed":{"type":"number","description":"随机种子（复现同一结果时用，部分服务商支持）"},
            "negative_prompt":{"type":"string","description":"反向提示词（部分服务商支持）"},
            "out":{"type":"string","description":"输出文件名或相对路径（默认 generated/videos/<时间戳>.mp4）"},
            "status_url":{"type":"string","description":"异步任务的状态查询地址，用 {id} 占位；留空按 /generations → /{id} 推导"},
            "status_method":{"type":"string","description":"状态查询方法：GET（默认）或 POST"},
            "poll_interval_ms":{"type":"number","description":"轮询间隔毫秒（默认 5000，范围 500–30000）"},
            "poll_timeout_s":{"type":"number","description":"轮询总预算秒（默认 480，范围 1–900）"}
        },"required":["prompt"]})
    }

    async fn execute(&self, args: &HashMap<String, String>) -> Result<ToolResult> {
        let prompt = args
            .get("prompt")
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        if prompt.is_empty() {
            return Ok(ToolResult::Error {
                message: "video_generate 需要非空的 prompt".to_string(),
                code: "INVALID_PARAMS".to_string(),
            });
        }
        let ep = match media_capability::resolve(MediaKind::Video) {
            Ok(ep) => ep,
            Err(e) => {
                return Ok(ToolResult::Error {
                    message: no_video_capability_message(&e),
                    code: "NO_VIDEO_CAPABILITY".to_string(),
                })
            }
        };

        let body = build_body(&ep, &prompt, args);
        // 尾帧能力是档案声明的事实：没声明就明确拒绝，不要悄悄丢参数
        // （丢掉之后上游照样出片，用户只会看到「尾帧没生效」）。
        let wants_end_frame = args
            .get("end_image")
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        if wants_end_frame && !ep.supports_end_frame {
            return Ok(ToolResult::Error {
                message: format!(
                    "档案「{}」未声明尾帧能力，end_image 不会被发送。\n\
                     修复方式：设置 → 模型服务 → 选中该档案 → 多模态能力 → 视频 → 勾选「支持尾帧」，\
                     或改用支持首尾帧双端锚定的模型（Kling 的 start+end frame 一类）。\n\
                     若只想约束开头，用 image（首帧）即可；注意 i2v 只锁首帧、不锁运动。",
                    ep.profile_id
                ),
                code: "VIDEO_END_FRAME_UNSUPPORTED".to_string(),
            });
        }
        let resp = match self.transport.generate(&ep, &body).await {
            Ok(v) => v,
            Err(e) => {
                return Ok(ToolResult::Error {
                    message: format!(
                        "视频生成失败（档案 {}，端点 {}）：{e}",
                        ep.profile_id, ep.url
                    ),
                    code: "VIDEO_GENERATE_FAILED".to_string(),
                })
            }
        };

        // ① 同步形状：一次就拿到片子。② 只有任务 id：走「轮询 → 取片」。
        let mut poll_info: Option<(u32, String)> = None;
        let (b64, url) = match parse_video(&resp) {
            Ok(hit) => hit,
            Err(sync_err) => {
                let Some(task_id) = find_task_id(&resp) else {
                    return Ok(ToolResult::Error {
                        message: format!("{sync_err}\n（也没有找到任务 id，无法按异步任务轮询。）"),
                        code: "VIDEO_GENERATE_BAD_RESPONSE".to_string(),
                    });
                };
                match self.poll_task(&ep, &task_id, args).await {
                    Ok((b64, url, attempts)) => {
                        poll_info = Some((attempts, task_id));
                        (b64, url)
                    }
                    Err((code, message)) => return Ok(ToolResult::Error { message, code }),
                }
            }
        };

        let bytes = if let Some(b64) = b64 {
            match base64::engine::general_purpose::STANDARD.decode(b64.trim()) {
                Ok(b) => b,
                Err(e) => {
                    return Ok(ToolResult::Error {
                        message: format!("上游 b64_json 解码失败: {e}"),
                        code: "VIDEO_GENERATE_BAD_RESPONSE".to_string(),
                    })
                }
            }
        } else {
            match self
                .transport
                .download(url.as_deref().unwrap_or_default())
                .await
            {
                Ok(b) => b,
                Err(e) => {
                    // 下载失败也要如实回传 URL，让用户至少能手动取视频。
                    return Ok(ToolResult::Error {
                        message: format!("视频已生成但下载失败（{e}）；上游 URL：{url:?}"),
                        code: "VIDEO_DOWNLOAD_FAILED".to_string(),
                    });
                }
            }
        };
        if bytes.is_empty() {
            return Ok(ToolResult::Error {
                message: "上游返回了空视频内容，未创建输出文件".to_string(),
                code: "VIDEO_GENERATE_EMPTY_RESPONSE".to_string(),
            });
        }

        let rel = args
            .get("out")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                format!(
                    "generated/videos/{}.{}",
                    chrono::Local::now().format("%Y%m%d-%H%M%S"),
                    sniff_ext(&bytes)
                )
            });
        let target = match self.workspace.resolve(&rel) {
            Ok(p) => p,
            Err(e) => {
                return Ok(ToolResult::Error {
                    message: format!("输出路径非法（必须落在工作区内）: {e}"),
                    code: "INVALID_PATH".to_string(),
                })
            }
        };
        if let Some(dir) = target.parent() {
            if let Err(e) = std::fs::create_dir_all(dir) {
                return Ok(ToolResult::Error {
                    message: format!("创建输出目录失败: {e}"),
                    code: "IO_ERROR".to_string(),
                });
            }
        }
        if let Err(e) = std::fs::write(&target, &bytes) {
            return Ok(ToolResult::Error {
                message: format!("写入视频失败: {e}"),
                code: "IO_ERROR".to_string(),
            });
        }
        record_artifact("", &target.display().to_string(), GENERATED_KIND);

        // 落盘后立刻测产物：参数是否被遵守，以这里为准而不是上游回执。
        let (probe_value, param_check) = match probe_video_file(&target) {
            Ok(facts) => {
                let mismatches = compare_requested(args, &facts);
                (
                    json!({
                        "duration_s": facts.duration_s.map(round3),
                        "fps": facts.fps.map(round3),
                        "width": facts.width,
                        "height": facts.height,
                        "frames": facts.frames,
                    }),
                    json!({
                        "ok": mismatches.is_empty(),
                        "mismatches": mismatches,
                    }),
                )
            }
            // 测不到就说测不到：`ok: null` + reason，绝不写成一致。
            Err(reason) => (Value::Null, json!({"ok": null, "reason": reason})),
        };

        let mut capability_warnings: Vec<String> = Vec::new();
        if args
            .get("image")
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false)
            && !ep.supports_reference_subject
        {
            capability_warnings.push(
                "该档案未声明主体参考能力：i2v 只锁首帧、不锁运动，段内运镜与人物身份由上游决定；\
                 验收要看段内尺度曲线/身份一致性，不看首帧是否对得上。"
                    .to_string(),
            );
        }
        if wants_end_frame {
            capability_warnings.push(
                "已按档案声明发送尾帧（end_image），是否真的锚住末端仍需对产物抽帧核对。"
                    .to_string(),
            );
        }

        Ok(ToolResult::Success {
            data: json!({
                "ok": true,
                "path": target.display().to_string(),
                "bytes": bytes.len(),
                "profile": ep.profile_id,
                "model": ep.model,
                "endpoint": ep.url,
                "prompt": prompt,
                // 异步任务：如实回传查询次数与任务 id，便于用户核对上游记录。
                "asyncTask": poll_info
                    .as_ref()
                    .map(|(attempts, id)| json!({"attempts": attempts, "taskId": id})),
                "capabilities": {
                    "endFrame": ep.supports_end_frame,
                    "referenceSubject": ep.supports_reference_subject,
                },
                "capabilityWarnings": capability_warnings,
                // 产物实测（ffprobe）与请求参数的一致性判定。
                "probe": probe_value,
                "paramCheck": param_check,
            })
            .to_string(),
            metadata: HashMap::new(),
        })
    }
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 视频生成缺省参数：5 秒、480p。
const DEFAULT_POLL_INTERVAL_MS: u64 = 5000;
const DEFAULT_POLL_TIMEOUT_SECS: u64 = 480;

/// 轮询间隔下界（毫秒）。
const MIN_POLL_INTERVAL_MS: u64 = 500;

/// 轮询超时上界（秒）。
const MAX_POLL_TIMEOUT_SECS: u64 = 900;
/// 轮询超时下界（秒）。
const MIN_POLL_TIMEOUT_SECS: u64 = 1;
/// 时长容差里实测帧率缺失时的兜底帧率（fps）。
const FALLBACK_FPS: f64 = 24.0;
/// 时长容差的封装余量（秒）：50ms。
const DURATION_MUX_SLACK_S: f64 = 0.05;
/// ffprobe 读产物的超时（秒）。
const FFPROBE_TIMEOUT_SECS: u64 = 15;

#[cfg(test)]
mod tests {
    use super::*;

    fn ep() -> MediaEndpoint {
        MediaEndpoint {
            profile_id: "p".into(),
            provider: "openai".into(),
            model: "sora-2".into(),
            url: "https://x/v1/videos/generations".into(),
            api_key: "k".into(),
            params: None,
            supports_end_frame: false,
            supports_reference_subject: false,
        }
    }

    fn facts(duration_s: f64, fps: f64, w: u32, h: u32) -> VideoFacts {
        VideoFacts {
            duration_s: Some(duration_s),
            fps: Some(fps),
            width: Some(w),
            height: Some(h),
            frames: None,
        }
    }

    fn args_of(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    #[test]
    fn no_video_capability_message_gives_actionable_fallbacks() {
        let msg = no_video_capability_message("档案未声明视频输出");
        assert!(msg.contains("档案未声明视频输出"));
        assert!(msg.contains("设置 → 模型服务"));
        for (tool, _) in VIDEO_FALLBACK_TOOLS {
            assert!(
                msg.contains(&format!("`{tool}`")),
                "回退建议缺少本地工具 {tool}：{msg}"
            );
        }
        assert!(msg.contains("ComfyUI"));
        assert!(msg.contains("不要假装生成"));
        assert!(msg.contains("`media`"));
    }

    #[test]
    fn fallback_tool_order_is_local_first() {
        let names: Vec<&str> = VIDEO_FALLBACK_TOOLS.iter().map(|(name, _)| *name).collect();
        assert_eq!(
            names,
            vec!["code_video", "web_video", "manim_video", "code2video"],
            "回退顺序必须先本地确定性工具、再外部生成式视频"
        );
        assert!(VIDEO_FALLBACK_TOOLS
            .iter()
            .all(|(name, when)| !name.trim().is_empty() && !when.trim().is_empty()));
    }

    #[test]
    fn ffprobe_json_is_parsed_into_measured_facts() {
        // 真实 ffprobe -print_format json 的形状（截取本工具用到的键）
        let raw = r#"{"streams":[
            {"codec_type":"audio","codec_name":"aac"},
            {"codec_type":"video","width":1280,"height":720,
             "avg_frame_rate":"24/1","nb_frames":"239","duration":"9.958000"}
          ],"format":{"duration":"9.958000"}}"#;
        let f = parse_video_facts(raw).expect("应能解析");
        assert_eq!(f.width, Some(1280));
        assert_eq!(f.height, Some(720));
        assert_eq!(f.fps, Some(24.0));
        assert_eq!(f.frames, Some(239));
        assert!((f.duration_s.unwrap() - 9.958).abs() < 1e-6);
        // 没有视频流时不得编出一个空事实
        assert!(parse_video_facts(r#"{"streams":[{"codec_type":"audio"}]}"#).is_none());
        assert!(parse_video_facts("<html>502</html>").is_none());
    }

    #[test]
    fn one_frame_drift_is_tolerated_but_a_real_mismatch_is_not() {
        // 请求 10s，实测 9.958s：差 0.042s < 1/24 + 0.05 ≈ 0.092s → 视为生效
        let near = compare_requested(
            &args_of(&[("duration", "10")]),
            &facts(9.958, 24.0, 1280, 720),
        );
        assert!(near.is_empty(), "1 帧以内的漂移不该报不一致：{near:?}");

        // 请求 5s，实测 10s：真的没生效
        let far = compare_requested(
            &args_of(&[("duration", "5")]),
            &facts(10.0, 24.0, 1280, 720),
        );
        assert_eq!(far.len(), 1);
        assert_eq!(far[0]["field"], "duration");
        assert_eq!(far[0]["requested"], 5.0);
        assert_eq!(far[0]["actual"], 10.0);
    }

    #[test]
    fn size_and_resolution_mismatches_are_reported() {
        let f = facts(5.0, 24.0, 1280, 720);
        let size = compare_requested(&args_of(&[("size", "1920x1080")]), &f);
        assert_eq!(size[0]["field"], "size");
        assert_eq!(size[0]["actual"], "1280x720");
        assert!(compare_requested(&args_of(&[("size", "1280x720")]), &f).is_empty());

        let res = compare_requested(&args_of(&[("resolution", "1080p")]), &f);
        assert_eq!(res[0]["field"], "resolution");
        assert_eq!(res[0]["actual"], "720p");
    }

    #[test]
    fn absent_request_keys_are_never_reported_as_mismatch() {
        let f = facts(5.0, 24.0, 1280, 720);
        assert!(compare_requested(&HashMap::new(), &f).is_empty());
    }

    #[test]
    fn end_image_is_sent_only_when_the_profile_declares_it() {
        let mut unsupported = ep();
        unsupported.supports_end_frame = false;
        let body = build_body(
            &unsupported,
            "x",
            &args_of(&[("image", "a"), ("end_image", "b")]),
        );
        assert_eq!(body["image"], "a");
        assert!(
            body.get("end_image").is_none(),
            "未声明尾帧能力时不得把 end_image 发给上游（会变成不可解释的 400）"
        );

        let mut supported = ep();
        supported.supports_end_frame = true;
        let body = build_body(&supported, "x", &args_of(&[("end_image", "b")]));
        assert_eq!(body["end_image"], "b");
    }

    #[test]
    fn body_defaults_and_whitelist() {
        let mut extra = HashMap::new();
        extra.insert("duration".to_string(), "8".to_string());
        extra.insert("evil".to_string(), "x".to_string());
        let b = build_body(&ep(), "a running cat", &extra);
        assert_eq!(b["model"], "sora-2");
        assert_eq!(b["prompt"], "a running cat");
        assert_eq!(b["duration"], 8, "数值型参数应发数字而非字符串");
        assert!(b.get("evil").is_none(), "非白名单键不得进入请求体");
        // 默认请求体只有 model + prompt，不塞任何供应商专属字段。
        let plain = build_body(&ep(), "x", &HashMap::new());
        assert_eq!(
            plain.as_object().map(|o| o.len()),
            Some(2),
            "默认请求体应只有 model 与 prompt：{plain}"
        );
    }

    #[test]
    fn profile_params_override_defaults() {
        let mut e = ep();
        e.params = Some(json!({"resolution":"1080p","seed":7,"duration":5}));
        let b = build_body(&e, "x", &HashMap::new());
        assert_eq!(b["resolution"], "1080p");
        assert_eq!(b["seed"], 7);
        assert_eq!(b["duration"], 5);
    }

    #[test]
    fn tool_args_beat_profile_params() {
        let mut e = ep();
        e.params = Some(json!({"duration":5,"aspect_ratio":"1:1"}));
        let mut extra = HashMap::new();
        extra.insert("duration".to_string(), "10".to_string());
        let b = build_body(&e, "x", &extra);
        assert_eq!(b["duration"], 10);
        assert_eq!(b["aspect_ratio"], "1:1", "未显式覆盖的档案参数应保留");
    }

    #[test]
    fn parses_all_known_response_shapes() {
        // ① OpenAI 兼容 URL
        let v = json!({"data":[{"url":"https://x/a.mp4"}]});
        assert_eq!(
            parse_video(&v).unwrap().1.as_deref(),
            Some("https://x/a.mp4")
        );
        // ② b64_json
        let v = json!({"data":[{"b64_json":"AAA"}]});
        assert_eq!(parse_video(&v).unwrap().0.as_deref(), Some("AAA"));
        // ③ 顶层 video_url
        let v = json!({"video_url":"https://x/b.mp4"});
        assert_eq!(
            parse_video(&v).unwrap().1.as_deref(),
            Some("https://x/b.mp4")
        );
        // ④ output.video_url
        let v = json!({"output":{"video_url":"https://x/c.mp4"}});
        assert_eq!(
            parse_video(&v).unwrap().1.as_deref(),
            Some("https://x/c.mp4")
        );
        // 取不到时用错误码路径，并把原始响应带出来
        let err = parse_video(&json!({"task_id":"t-1"})).unwrap_err();
        assert!(err.contains("task_id"), "错误信息应携带原始响应: {err}");
        assert!(parse_video(&json!({"data":[]})).is_err());
    }

    #[test]
    fn sniffs_video_extensions() {
        assert_eq!(sniff_ext(b"\x00\x00\x00\x18ftypisom"), "mp4");
        assert_eq!(sniff_ext(b"\x1aE\xdf\xa3\x01\x00"), "webm");
        assert_eq!(sniff_ext(b"RIFF0000AVI LIST"), "avi");
        assert_eq!(sniff_ext(b"????"), "mp4", "认不出时兜底 mp4");
    }

    /// 一旦被调用就 panic 的通道：用来证明空 prompt 不会走到网络层。
    struct PanicTransport;

    #[async_trait]
    impl VideoTransport for PanicTransport {
        async fn generate(&self, _ep: &MediaEndpoint, _body: &Value) -> Result<Value, String> {
            panic!("空 prompt 不得发起生成请求");
        }
        async fn status(&self, _ep: &MediaEndpoint, _u: &str, _m: &str) -> Result<Value, String> {
            panic!("空 prompt 不得查询状态");
        }
        async fn download(&self, _url: &str) -> Result<Vec<u8>, String> {
            panic!("空 prompt 不得下载");
        }
    }

    /// 空 prompt 必须在**解析能力 / 联网之前**被拒，绝不空跑一次生成。
    #[tokio::test]
    async fn empty_prompt_is_rejected_without_calling_upstream() {
        let tool = VideoGenerateTool::new(std::env::temp_dir(), Arc::new(PanicTransport));
        let mut args = HashMap::new();
        args.insert("prompt".to_string(), "   ".to_string());
        match tool.execute(&args).await.unwrap() {
            ToolResult::Error { code, .. } => assert_eq!(code, "INVALID_PARAMS"),
            other => panic!("空 prompt 应返回 INVALID_PARAMS，实际：{other:?}"),
        }
    }

    // ── 异步任务（提交 → 轮询 → 取片） ─────────────────────────────────────

    #[test]
    fn finds_task_ids_in_all_known_shapes() {
        assert_eq!(find_task_id(&json!({"id":"a"})).as_deref(), Some("a"));
        assert_eq!(find_task_id(&json!({"task_id":"b"})).as_deref(), Some("b"));
        assert_eq!(
            find_task_id(&json!({"requestId":"c"})).as_deref(),
            Some("c")
        );
        assert_eq!(
            find_task_id(&json!({"data":{"id":"d"}})).as_deref(),
            Some("d")
        );
        assert_eq!(
            find_task_id(&json!({"operation":{"name":"operations/e"}})).as_deref(),
            Some("operations/e")
        );
        // 空白 id 不算命中，避免拿着空串去轮询
        assert_eq!(find_task_id(&json!({"id":"   "})), None);
        assert_eq!(find_task_id(&json!({"data":[{"url":"u"}]})), None);
    }

    #[test]
    fn derives_and_overrides_status_url_template() {
        // 默认按 OpenAI 约定：/generations → /{id}
        assert_eq!(
            status_url_template(&ep(), &HashMap::new()).as_deref(),
            Some("https://x/v1/videos/{id}")
        );
        // 工具参数最优先
        let mut extra = HashMap::new();
        extra.insert(
            "status_url".to_string(),
            "https://api.example.com/tasks/{id}".to_string(),
        );
        assert_eq!(
            status_url_template(&ep(), &extra).as_deref(),
            Some("https://api.example.com/tasks/{id}")
        );
        // 档案参数次之
        let mut e = ep();
        e.params = Some(json!({"status_url":"https://p.example.com/j/{id}"}));
        assert_eq!(
            status_url_template(&e, &HashMap::new()).as_deref(),
            Some("https://p.example.com/j/{id}")
        );
        // 推不出时返回 None（不猜）
        let mut odd = ep();
        odd.url = "https://x/custom/video".into();
        assert_eq!(status_url_template(&odd, &HashMap::new()), None);
        assert_eq!(
            expand_status_url("https://x/videos/{id}", "t-9"),
            "https://x/videos/t-9"
        );
    }

    #[test]
    fn classifies_status_words_and_reasons() {
        for s in ["completed", "succeeded", "SUCCESS", "done", "ready"] {
            assert_eq!(
                classify_status(&json!({"status": s})),
                TaskState::Succeeded,
                "{s}"
            );
        }
        for s in ["failed", "error", "cancelled", "expired"] {
            assert_eq!(
                classify_status(&json!({"status": s})),
                TaskState::Failed,
                "{s}"
            );
        }
        for s in ["queued", "in_progress", "running", "pending"] {
            assert_eq!(
                classify_status(&json!({"status": s})),
                TaskState::Pending,
                "{s}"
            );
        }
        // 嵌套 data.status 也要认
        assert_eq!(
            classify_status(&json!({"data":{"status":"completed"}})),
            TaskState::Succeeded
        );
        // 没有状态键 → 仍在进行（由轮询预算兜底，不误判成功）
        assert_eq!(classify_status(&json!({"foo":1})), TaskState::Pending);
        assert!(failure_reason(&json!({"error":{"message":"额度不足"}})).contains("额度不足"));
        assert!(failure_reason(&json!({"message":"被拒"})).contains("被拒"));
    }

    #[test]
    fn poll_settings_are_bounded() {
        let mut extra = HashMap::new();
        extra.insert("poll_interval_ms".into(), "10".into());
        extra.insert("poll_timeout_s".into(), "99999".into());
        extra.insert("status_method".into(), "post".into());
        let (i, t, m) = poll_settings(&ep(), &extra);
        assert_eq!(i, 500, "间隔下限 500ms");
        assert_eq!(t, 900, "预算上限 900s");
        assert_eq!(m, "POST", "方法大小写不敏感");
        // 非法方法退回 GET，不把错误方法发出去
        let mut bad = HashMap::new();
        bad.insert("status_method".into(), "DELETE".into());
        assert_eq!(poll_settings(&ep(), &bad).2, "GET");
        assert_eq!(
            poll_settings(&ep(), &HashMap::new()),
            (5000, 480, "GET".to_string())
        );
    }

    /// 第一次 queued、第二次 completed 的假通道（同时证明「没有提前取片」）。
    struct AsyncTransport {
        polls: std::sync::atomic::AtomicU32,
    }

    #[async_trait]
    impl VideoTransport for AsyncTransport {
        async fn generate(&self, _ep: &MediaEndpoint, _body: &Value) -> Result<Value, String> {
            Ok(json!({"id":"t-1","status":"queued"}))
        }
        async fn status(&self, _ep: &MediaEndpoint, url: &str, _m: &str) -> Result<Value, String> {
            assert!(url.ends_with("/t-1"), "状态地址必须替换任务 id: {url}");
            let n = self.polls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            if n == 0 {
                Ok(json!({"status":"in_progress"}))
            } else {
                Ok(json!({"status":"completed","data":[{"url":"https://x/done.mp4"}]}))
            }
        }
        async fn download(&self, _url: &str) -> Result<Vec<u8>, String> {
            Ok(b"\x00\x00\x00\x18ftypisomfake".to_vec())
        }
    }

    #[tokio::test]
    async fn async_task_polls_until_completed() {
        let tool = VideoGenerateTool::new(
            std::env::temp_dir(),
            Arc::new(AsyncTransport {
                polls: std::sync::atomic::AtomicU32::new(0),
            }),
        );
        let mut args = HashMap::new();
        args.insert("poll_interval_ms".into(), "500".into());
        let (b64, url, attempts) = tool.poll_task(&ep(), "t-1", &args).await.unwrap();
        assert_eq!(attempts, 2, "第一次 in_progress、第二次 completed");
        assert!(b64.is_none(), "完成态给的是 URL 不是 b64");
        assert_eq!(url.as_deref(), Some("https://x/done.mp4"));
    }

    /// 永远 pending：必须在预算耗尽后如实报超时并回传任务 id。
    struct ForeverPending;

    #[async_trait]
    impl VideoTransport for ForeverPending {
        async fn generate(&self, _ep: &MediaEndpoint, _b: &Value) -> Result<Value, String> {
            Ok(json!({"task_id":"t-forever"}))
        }
        async fn status(&self, _ep: &MediaEndpoint, _u: &str, _m: &str) -> Result<Value, String> {
            Ok(json!({"status":"pending"}))
        }
        async fn download(&self, _url: &str) -> Result<Vec<u8>, String> {
            panic!("超时场景不得下载");
        }
    }

    #[tokio::test]
    async fn async_task_timeout_is_reported_with_task_id() {
        let tool = VideoGenerateTool::new(std::env::temp_dir(), Arc::new(ForeverPending));
        let mut args = HashMap::new();
        args.insert("poll_interval_ms".into(), "500".into());
        args.insert("poll_timeout_s".into(), "1".into());
        let err = tool.poll_task(&ep(), "t-forever", &args).await.unwrap_err();
        assert_eq!(err.0, "VIDEO_ASYNC_TIMEOUT");
        assert!(err.1.contains("t-forever"), "必须回传任务 id: {}", err.1);
    }

    /// 推不出状态地址时必须在提交后就停下，而不是轮询一个猜出来的地址。
    #[tokio::test]
    async fn async_task_without_status_url_is_rejected() {
        let tool = VideoGenerateTool::new(std::env::temp_dir(), Arc::new(ForeverPending));
        let mut odd = ep();
        odd.url = "https://x/custom/video".into();
        let err = tool
            .poll_task(&odd, "t-1", &HashMap::new())
            .await
            .unwrap_err();
        assert_eq!(err.0, "VIDEO_ASYNC_NO_STATUS_URL");
        assert!(
            err.1.contains("status_url"),
            "必须告诉用户配哪个字段: {}",
            err.1
        );
    }
}
