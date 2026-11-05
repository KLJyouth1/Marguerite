//! Code2Video 讲解视频生成器适配器（`code2video`）：脚本/文档 → mp4。
//!
//! # 来源与许可结论（2026-11-02 采集）
//!
//! - 上游：<https://github.com/showlab/Code2Video>（论文 <https://arxiv.org/abs/2510.01174>）
//! - 许可证：MIT（仓库根 `LICENSE`，Copyright (c) 2025 Anno Yanzhe Chen）
//! - **一行结论：MIT 许可清晰，可自托管与再分发；本仓不复制上游源码，
//!   只把「文档/代码 → Manim 场景 → mp4」这条链实现为本地生成器。**
//!
//! # 为什么默认关闭
//!
//! 上游是研究代码，真实链路需要 LLM 生成 Manim 代码 + Manim + ffmpeg，依赖重。
//! 因此：
//!
//! - Cargo feature `external-code2video` **默认不启用**，工具不进注册表；
//! - 依赖装在独立 venv（默认 `%LOCALAPPDATA%\Marguerite\python\code2video`），
//!   不污染项目依赖；
//! - 本模块默认走**确定性场景规划**（不调用任何 LLM）：文档按段落切成幻灯片，
//!   代码按行切块；渲染复用既有 `manim_video` 工具，不写第二套进程管理。
//!
//! # 诚实边界
//!
//! - 缺 Python / Manim 返回 `NO_PYTHON` / `NO_MANIM`，缺 ffmpeg 返回 `NO_FFMPEG`，
//!   超时返回 `TIMEOUT`，渲染无产物返回 `OUTPUT_MISSING` —— 全部带可读原因；
//! - 场景是**确定性**的：不做语义理解、不自动配乐、不生成旁白；
//! - 段落数 / 代码块数超过 `max_slides` 时**明确报错**，不静默丢弃内容；
//! - 过长的单行会截断到 `MAX_LINE_CHARS` 并计入 `plan.json` 的 `truncatedLines`，
//!   不假装完整；
//! - CJK 依赖系统字体：默认在 Windows 使用 Microsoft YaHei，其它平台用 Manim 默认字体，
//!   缺字时会显示方框（不谎称支持）。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use anyhow::Result;
use async_trait::async_trait;
use serde_json::{json, Value};

use crate::agent::tool_cycle::ToolResult;
use crate::mcp::registry::ToolExecutor;
use crate::tools::file_change::{record_artifact, GENERATED_KIND};
use crate::tools::fs_path::RootSet;
use crate::tools::manim_video::ManimVideoTool;

/// 工具名（与注册表 / 模型可见名一致）。
pub const TOOL_NAME: &str = "code2video";
/// 上游项目名（用于描述与错误文案，避免与本地 `code_video` 混淆）。
const UPSTREAM: &str = "showlab/Code2Video";

const MAX_SOURCE_CHARS: usize = 60_000;
const DEFAULT_MAX_SLIDES: usize = 12;
const MAX_MAX_SLIDES: usize = 40;
const MAX_LINES_PER_SLIDE: usize = 18;
const MAX_LINE_CHARS: usize = 56;
const MAX_CODE_LINE_CHARS: usize = 80;
const DEFAULT_TIMEOUT_SECONDS: u64 = 600;
const MAX_TIMEOUT_SECONDS: u64 = 3600;
const MIN_SECONDS_PER_SLIDE: f64 = 0.5;
const MAX_SECONDS_PER_SLIDE: f64 = 10.0;
/// 本模块生成的 Manim 场景类名（固定，`manim_video` 用它定位渲染目标）。
const SCENE_CLASS: &str = "Code2Video";
/// 自定义解释器路径的环境变量。
const ENV_PYTHON: &str = "MARGUERITE_CODE2VIDEO_PYTHON";

/// 输入类型：代码片段 / 文档。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    Code,
    Document,
}

impl SourceKind {
    fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "code" | "script" | "源码" | "代码" => Some(Self::Code),
            "document" | "doc" | "markdown" | "md" | "文档" => Some(Self::Document),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Code => "code",
            Self::Document => "document",
        }
    }
}

/// 配色主题。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Dark,
    Light,
}

impl Theme {
    fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "dark" => Some(Self::Dark),
            "light" => Some(Self::Light),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
        }
    }

    fn background(self) -> &'static str {
        match self {
            Self::Dark => "#0F1218",
            Self::Light => "#FAFAFC",
        }
    }

    fn body_color(self) -> &'static str {
        match self {
            Self::Dark => "#D0D6E0",
            Self::Light => "#2A2E36",
        }
    }

    fn accent_color(self) -> &'static str {
        match self {
            Self::Dark => "#61AFEF",
            Self::Light => "#005CC5",
        }
    }
}

/// 风格参数（用户可调）。
#[derive(Debug, Clone, PartialEq)]
pub struct VideoStyle {
    pub theme: Theme,
    pub seconds_per_slide: f64,
    pub max_slides: usize,
    pub font: Option<String>,
}

impl Default for VideoStyle {
    fn default() -> Self {
        Self {
            theme: Theme::Dark,
            seconds_per_slide: 2.5,
            max_slides: DEFAULT_MAX_SLIDES,
            font: default_font(),
        }
    }
}

/// 一次生成请求（已解析、已校验）。
#[derive(Debug, Clone, PartialEq)]
pub struct Code2VideoRequest {
    pub source: String,
    pub kind: SourceKind,
    pub title: String,
    pub language: String,
    pub style: VideoStyle,
    pub out: Option<String>,
    pub timeout_seconds: u64,
    pub python: Option<PathBuf>,
}

/// 生成成功后的产物描述：与用户要求的三个字段一一对应。
#[derive(Debug, Clone, PartialEq)]
pub struct Code2VideoArtifact {
    pub mp4_path: PathBuf,
    pub intermediate_dir: PathBuf,
    pub elapsed_ms: u64,
}

/// 适配器错误：稳定错误码 + 可读原因。
#[derive(Debug, Clone, PartialEq)]
pub struct Code2VideoError {
    pub code: String,
    pub message: String,
}

impl Code2VideoError {
    fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
        }
    }
}

type Outcome<T> = std::result::Result<T, Code2VideoError>;

/// 产物生成器接口（可注入 stub，便于失败路径单测）。
#[async_trait]
pub trait Code2VideoGenerator: Send + Sync {
    async fn generate(
        &self,
        request: &Code2VideoRequest,
        workspace: &RootSet,
    ) -> Outcome<Code2VideoArtifact>;
}

/// 生产实现：确定性规划 + 复用 `manim_video` 渲染。
pub struct ManimCode2VideoGenerator {
    default_python: Option<PathBuf>,
}

impl ManimCode2VideoGenerator {
    pub fn new(default_python: Option<PathBuf>) -> Self {
        Self { default_python }
    }
}

impl Default for ManimCode2VideoGenerator {
    fn default() -> Self {
        Self::new(None)
    }
}

#[async_trait]
impl Code2VideoGenerator for ManimCode2VideoGenerator {
    async fn generate(
        &self,
        request: &Code2VideoRequest,
        workspace: &RootSet,
    ) -> Outcome<Code2VideoArtifact> {
        let started = Instant::now();
        let plan = build_plan(request)?;

        // 先做能力前置检查：缺依赖时不要先写一堆中间文件再报错。
        let env_code2video = std::env::var_os(ENV_PYTHON).map(PathBuf::from);
        let env_shared = std::env::var_os("MARGUERITE_PYTHON").map(PathBuf::from);
        let managed = managed_python();
        let dirs = path_dirs();
        let python = resolve_python(
            request.python.as_deref(),
            self.default_python.as_deref(),
            env_code2video.as_deref(),
            env_shared.as_deref(),
            managed.as_deref(),
            &dirs,
        )
        .ok_or_else(|| Code2VideoError::new("NO_PYTHON", no_python_message()))?;
        crate::tools::ffmpeg_bin::resolve_or_error("ffmpeg")
            .map_err(|m| Code2VideoError::new("NO_FFMPEG", m))?;

        let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S-%f");
        let rel_dir = format!("generated/videos/code2video-{stamp}");
        let dir = workspace.resolve(&rel_dir).map_err(|e| {
            Code2VideoError::new("INVALID_PATH", format!("中间产物目录必须落在工作区内：{e}"))
        })?;
        std::fs::create_dir_all(&dir).map_err(|e| {
            Code2VideoError::new(
                "IO_ERROR",
                format!("创建中间产物目录失败（{}）：{e}", dir.display()),
            )
        })?;

        let scene_py = render_scene_py(&plan, request);
        let scene_path = dir.join("scene.py");
        std::fs::write(&scene_path, scene_py.as_bytes()).map_err(|e| {
            Code2VideoError::new(
                "IO_ERROR",
                format!("写入场景源码失败（{}）：{e}", scene_path.display()),
            )
        })?;
        let plan_json = json!({
            "upstream": UPSTREAM,
            "kind": request.kind.as_str(),
            "title": request.title,
            "theme": request.style.theme.as_str(),
            "slides": plan.iter().map(|s| json!({
                "heading": s.heading,
                "lines": s.body,
                "truncatedLines": s.truncated,
            })).collect::<Vec<_>>(),
        });
        let plan_text = serde_json::to_string_pretty(&plan_json)
            .map_err(|e| Code2VideoError::new("IO_ERROR", format!("序列化 plan.json 失败：{e}")))?;
        std::fs::write(dir.join("plan.json"), plan_text)
            .map_err(|e| Code2VideoError::new("IO_ERROR", format!("写入 plan.json 失败：{e}")))?;

        let out = request
            .out
            .clone()
            .unwrap_or_else(|| format!("{rel_dir}/video.mp4"));

        let mut args: HashMap<String, String> = HashMap::new();
        args.insert("scene".to_string(), scene_py);
        args.insert("scene_class".to_string(), SCENE_CLASS.to_string());
        args.insert("quality".to_string(), "low".to_string());
        args.insert("out".to_string(), out);
        args.insert(
            "timeout_seconds".to_string(),
            request.timeout_seconds.to_string(),
        );
        args.insert("python".to_string(), python.to_string_lossy().into_owned());

        let rendered = ManimVideoTool::new(workspace.clone())
            .execute(&args)
            .await
            .map_err(|e| {
                Code2VideoError::new("RENDER_FAILED", format!("调用 Manim 渲染器失败：{e}"))
            })?;

        match rendered {
            ToolResult::Success { data, .. } => {
                let mp4 = parse_render_output(&data)?;
                let bytes = std::fs::metadata(&mp4).map(|m| m.len()).unwrap_or(0);
                if bytes == 0 {
                    return Err(Code2VideoError::new(
                        "OUTPUT_MISSING",
                        format!("渲染报告成功，但 mp4 为空或不存在：{}", mp4.display()),
                    ));
                }
                record_artifact("", &mp4.display().to_string(), GENERATED_KIND);
                Ok(Code2VideoArtifact {
                    mp4_path: mp4,
                    intermediate_dir: dir,
                    elapsed_ms: started.elapsed().as_millis() as u64,
                })
            }
            ToolResult::Error { code, message } => Err(map_manim_error(&code, message)),
            other => Err(Code2VideoError::new(
                "RENDER_FAILED",
                format!("Manim 渲染器返回了非预期结果：{other:?}"),
            )),
        }
    }
}

/// `code2video` 工具。
pub struct Code2VideoTool {
    workspace: RootSet,
    generator: Arc<dyn Code2VideoGenerator>,
}

impl Code2VideoTool {
    /// 生产构造：确定性规划 + Manim 渲染。
    pub fn new(workspace: impl Into<RootSet>) -> Self {
        Self {
            workspace: workspace.into(),
            generator: Arc::new(ManimCode2VideoGenerator::default()),
        }
    }

    /// 测试 / 替换构造：注入 stub 生成器。
    pub fn with_generator(
        workspace: impl Into<RootSet>,
        generator: Arc<dyn Code2VideoGenerator>,
    ) -> Self {
        Self {
            workspace: workspace.into(),
            generator,
        }
    }
}

#[async_trait]
impl ToolExecutor for Code2VideoTool {
    fn name(&self) -> &str {
        TOOL_NAME
    }

    fn description(&self) -> &str {
        "把脚本/文档生成一段讲解 mp4（确定性 Manim 场景，不调用 LLM，无旁白/配乐）。\
         source 必填（最多 60000 字符）；kind 可选 code/document（默认 document）；\
         code 类按每 18 行一块、document 类按空行分段，段落数不得超过 max_slides（超出明确报错，\
         不静默丢内容）。风格参数：theme=dark/light、seconds_per_slide（默认 2.5）、\
         max_slides（默认 12）、font。返回 {mp4Path, intermediateDir, elapsedMs}，\
         中间产物目录含 plan.json 与 scene.py。\
         缺 Python / Manim / ffmpeg 或渲染超时会返回明确错误码（NO_PYTHON / NO_MANIM / \
         NO_FFMPEG / TIMEOUT / OUTPUT_MISSING），不会返回占位视频。\
         依赖装在独立 venv（默认 %LOCALAPPDATA%\\Marguerite\\python\\code2video）。"
    }

    fn input_schema(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "source": {
                    "type": "string",
                    "description": "要讲解的脚本或文档正文（最多 60000 字符）"
                },
                "kind": {
                    "type": "string",
                    "enum": ["code", "document"],
                    "description": "输入类型：code=代码按行切块；document=按空行分段（默认）"
                },
                "title": {
                    "type": "string",
                    "description": "视频标题；不填时取文档首个标题/首行"
                },
                "language": {
                    "type": "string",
                    "description": "code 类的 Pygments 语言名（默认 text，如 python/rust/javascript）"
                },
                "theme": {
                    "type": "string",
                    "enum": ["dark", "light"],
                    "description": "配色主题，默认 dark"
                },
                "seconds_per_slide": {
                    "type": "number",
                    "description": "每页停留秒数，默认 2.5（0.5–10）"
                },
                "max_slides": {
                    "type": "integer",
                    "description": "最大页数，默认 12（1–40）；内容超出时报错而不是丢弃"
                },
                "font": {
                    "type": "string",
                    "description": "字体族名；Windows 默认 Microsoft YaHei，其它平台用 Manim 默认字体"
                },
                "out": {
                    "type": "string",
                    "description": "输出 mp4 的工作区相对路径；默认 generated/videos/code2video-<时间戳>/video.mp4"
                },
                "timeout_seconds": {
                    "type": "integer",
                    "description": "渲染超时秒数，默认 600（上限 3600）"
                },
                "python": {
                    "type": "string",
                    "description": "Python 解释器绝对路径；不填时依次读 MARGUERITE_CODE2VIDEO_PYTHON、托管 venv、PATH"
                }
            },
            "required": ["source"]
        })
    }

    async fn execute(&self, args: &HashMap<String, String>) -> Result<ToolResult> {
        let request = match parse_request(args) {
            Ok(r) => r,
            Err(e) => {
                return Ok(ToolResult::Error {
                    message: e.message,
                    code: e.code,
                })
            }
        };

        match self.generator.generate(&request, &self.workspace).await {
            Ok(artifact) => Ok(ToolResult::Success {
                data: json!({
                    "mp4Path": artifact.mp4_path.display().to_string(),
                    "intermediateDir": artifact.intermediate_dir.display().to_string(),
                    "elapsedMs": artifact.elapsed_ms,
                })
                .to_string(),
                metadata: HashMap::new(),
            }),
            Err(e) => Ok(ToolResult::Error {
                message: e.message,
                code: e.code,
            }),
        }
    }
}

// ───────────────────────────── 参数解析（纯函数） ─────────────────────────────

fn parse_request(args: &HashMap<String, String>) -> Outcome<Code2VideoRequest> {
    let source = args.get("source").cloned().unwrap_or_default();
    if source.trim().is_empty() {
        return Err(Code2VideoError::new(
            "INVALID_PARAMS",
            "code2video 需要非空的 source（脚本或文档正文）",
        ));
    }
    let chars = source.chars().count();
    if chars > MAX_SOURCE_CHARS {
        return Err(Code2VideoError::new(
            "INVALID_PARAMS",
            format!(
                "source 过长（{chars} 字符），上限 {MAX_SOURCE_CHARS}。\
                 请拆分后分多次生成；本工具不做静默截断。"
            ),
        ));
    }

    let kind_raw = arg_value(args, "kind").unwrap_or("document");
    let kind = SourceKind::parse(kind_raw).ok_or_else(|| {
        Code2VideoError::new(
            "INVALID_PARAMS",
            format!("kind 只能是 code 或 document，实际：{kind_raw}"),
        )
    })?;

    let title = arg_value(args, "title")
        .map(str::to_string)
        .unwrap_or_else(|| derive_title(&source, kind));
    let language = arg_value(args, "language").unwrap_or("text").to_string();

    let theme_raw = arg_value(args, "theme").unwrap_or("dark");
    let theme = Theme::parse(theme_raw).ok_or_else(|| {
        Code2VideoError::new(
            "INVALID_PARAMS",
            format!("theme 只能是 dark 或 light，实际：{theme_raw}"),
        )
    })?;

    let seconds_per_slide = match arg_value(args, "seconds_per_slide") {
        None => 2.5,
        Some(raw) => match raw.parse::<f64>() {
            Ok(v)
                if v.is_finite() && (MIN_SECONDS_PER_SLIDE..=MAX_SECONDS_PER_SLIDE).contains(&v) =>
            {
                v
            }
            _ => {
                return Err(Code2VideoError::new(
                    "INVALID_PARAMS",
                    format!(
                        "seconds_per_slide 必须在 {MIN_SECONDS_PER_SLIDE}–{MAX_SECONDS_PER_SLIDE} 秒之间，\
                         实际：{raw}"
                    ),
                ))
            }
        },
    };

    let max_slides = match arg_value(args, "max_slides") {
        None => DEFAULT_MAX_SLIDES,
        Some(raw) => match raw.parse::<usize>() {
            Ok(v) if (1..=MAX_MAX_SLIDES).contains(&v) => v,
            _ => {
                return Err(Code2VideoError::new(
                    "INVALID_PARAMS",
                    format!("max_slides 必须是 1–{MAX_MAX_SLIDES} 的整数，实际：{raw}"),
                ))
            }
        },
    };

    let font = match arg_value(args, "font") {
        Some(raw) => Some(raw.to_string()),
        None => default_font(),
    };

    let timeout_seconds = match arg_value(args, "timeout_seconds") {
        None => DEFAULT_TIMEOUT_SECONDS,
        Some(raw) => match raw.parse::<u64>() {
            Ok(v) if v > 0 && v <= MAX_TIMEOUT_SECONDS => v,
            _ => {
                return Err(Code2VideoError::new(
                    "INVALID_PARAMS",
                    format!("timeout_seconds 必须是 1–{MAX_TIMEOUT_SECONDS} 的整数秒，实际：{raw}"),
                ))
            }
        },
    };

    let python = arg_value(args, "python").map(PathBuf::from);
    if let Some(p) = &python {
        if !p.is_file() {
            return Err(Code2VideoError::new(
                "NO_PYTHON",
                format!(
                    "参数 python 指定的解释器不存在：{}。请传入 python.exe 的绝对路径。",
                    p.display()
                ),
            ));
        }
    }

    let out = arg_value(args, "out").map(str::to_string);

    Ok(Code2VideoRequest {
        source,
        kind,
        title,
        language,
        style: VideoStyle {
            theme,
            seconds_per_slide,
            max_slides,
            font,
        },
        out,
        timeout_seconds,
        python,
    })
}

fn arg_value<'a>(args: &'a HashMap<String, String>, key: &str) -> Option<&'a str> {
    args.get(key).map(|s| s.trim()).filter(|s| !s.is_empty())
}

fn default_font() -> Option<String> {
    if cfg!(windows) {
        Some("Microsoft YaHei".to_string())
    } else {
        None
    }
}

fn derive_title(source: &str, kind: SourceKind) -> String {
    let first = source
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or("");
    let cleaned = if kind == SourceKind::Document {
        first.trim_start_matches('#').trim()
    } else {
        first
    };
    if cleaned.is_empty() {
        "Code2Video".to_string()
    } else {
        truncate_line(cleaned, MAX_LINE_CHARS).0
    }
}

// ───────────────────────────── 场景规划（纯函数） ─────────────────────────────

/// 一页幻灯片。
#[derive(Debug, Clone, PartialEq)]
struct Slide {
    heading: String,
    body: Vec<String>,
    /// 本页被截断的行数（写进 plan.json，不静默）。
    truncated: usize,
}

fn build_plan(request: &Code2VideoRequest) -> Outcome<Vec<Slide>> {
    match request.kind {
        SourceKind::Document => {
            plan_document(&request.source, &request.title, request.style.max_slides)
        }
        SourceKind::Code => plan_code(&request.source, &request.title, request.style.max_slides),
    }
}

fn plan_document(source: &str, title: &str, max_slides: usize) -> Outcome<Vec<Slide>> {
    let mut blocks: Vec<Vec<&str>> = Vec::new();
    let mut current: Vec<&str> = Vec::new();
    for line in source.lines() {
        if line.trim().is_empty() {
            if !current.is_empty() {
                blocks.push(std::mem::take(&mut current));
            }
        } else {
            current.push(line);
        }
    }
    if !current.is_empty() {
        blocks.push(current);
    }
    if blocks.is_empty() {
        return Err(Code2VideoError::new(
            "INVALID_PARAMS",
            "源代码里没有任何非空段落，无法生成幻灯片",
        ));
    }

    let mut slides: Vec<Slide> = Vec::new();
    for (index, block) in blocks.iter().enumerate() {
        let first = block[0].trim();
        let (heading, body_lines) = if let Some(rest) = first.strip_prefix('#') {
            let heading = if rest.trim().is_empty() {
                title.to_string()
            } else {
                rest.trim().to_string()
            };
            (heading, &block[1..])
        } else if index == 0 {
            (title.to_string(), &block[..])
        } else {
            (format!("要点 {}", index + 1), &block[..])
        };

        let lines: Vec<(String, bool)> = body_lines
            .iter()
            .map(|line| line.trim())
            .filter(|line| !line.is_empty())
            .map(|line| truncate_line(line, MAX_LINE_CHARS))
            .collect();

        if lines.is_empty() {
            slides.push(Slide {
                heading: truncate_line(&heading, MAX_LINE_CHARS).0,
                body: Vec::new(),
                truncated: 0,
            });
            continue;
        }

        // 一段超过每页行数时**继续分页**，而不是丢掉后面的行。
        for (chunk_index, chunk) in lines.chunks(MAX_LINES_PER_SLIDE).enumerate() {
            let page_heading = if chunk_index == 0 {
                heading.clone()
            } else {
                format!("{heading}（续 {}）", chunk_index + 1)
            };
            slides.push(Slide {
                heading: truncate_line(&page_heading, MAX_LINE_CHARS).0,
                body: chunk.iter().map(|(text, _)| text.clone()).collect(),
                truncated: chunk.iter().filter(|(_, cut)| *cut).count(),
            });
        }
    }

    if slides.len() > max_slides {
        return Err(Code2VideoError::new(
            "SOURCE_TOO_LONG",
            format!(
                "文档切分后共 {} 页（{} 个段落），超过 max_slides={max_slides}。\
                 请把 max_slides 调大（上限 {MAX_MAX_SLIDES}）或先精简文档；\
                 本工具不会静默丢弃后面的内容。",
                slides.len(),
                blocks.len()
            ),
        ));
    }
    Ok(slides)
}

fn plan_code(source: &str, title: &str, max_slides: usize) -> Outcome<Vec<Slide>> {
    let all: Vec<&str> = source.lines().collect();
    let start = all.iter().position(|l| !l.trim().is_empty());
    let end = all.iter().rposition(|l| !l.trim().is_empty());
    let lines: &[&str] = match (start, end) {
        (Some(s), Some(e)) => &all[s..=e],
        _ => &[],
    };
    if lines.is_empty() {
        return Err(Code2VideoError::new(
            "INVALID_PARAMS",
            "源代码里没有任何非空行，无法生成代码块",
        ));
    }
    let chunks: Vec<Vec<&str>> = lines
        .chunks(MAX_LINES_PER_SLIDE)
        .map(|c| c.to_vec())
        .collect();
    if chunks.len() > max_slides {
        return Err(Code2VideoError::new(
            "SOURCE_TOO_LONG",
            format!(
                "代码共 {} 行，按每页 {MAX_LINES_PER_SLIDE} 行切分需要 {} 页，超过 max_slides={max_slides}。\
                 请把 max_slides 调大（上限 {MAX_MAX_SLIDES}）或先精简代码；本工具不会静默丢弃。",
                lines.len(),
                chunks.len()
            ),
        ));
    }

    let mut slides = Vec::with_capacity(chunks.len());
    for (index, chunk) in chunks.iter().enumerate() {
        let heading = if index == 0 {
            title.to_string()
        } else {
            format!("{title}（续 {}）", index + 1)
        };
        let mut truncated = 0usize;
        let body: Vec<String> = chunk
            .iter()
            .map(|line| {
                let (text, cut) = truncate_line(line.trim_end(), MAX_CODE_LINE_CHARS);
                if cut {
                    truncated += 1;
                }
                text
            })
            .collect();
        slides.push(Slide {
            heading: truncate_line(&heading, MAX_LINE_CHARS).0,
            body,
            truncated,
        });
    }
    Ok(slides)
}

/// 按字符截断（不是按字节，避免把 UTF-8 切坏）；返回 `(文本, 是否截断)`。
fn truncate_line(line: &str, max_chars: usize) -> (String, bool) {
    let count = line.chars().count();
    if count <= max_chars {
        return (line.to_string(), false);
    }
    let mut text: String = line.chars().take(max_chars.saturating_sub(1)).collect();
    text.push('…');
    (text, true)
}

// ───────────────────────────── 场景源码生成（纯函数） ─────────────────────────────

fn render_scene_py(plan: &[Slide], request: &Code2VideoRequest) -> String {
    let style = &request.style;
    let wait = (style.seconds_per_slide - 1.6).max(0.3);
    let font_arg = style
        .font
        .as_deref()
        .filter(|f| !f.trim().is_empty())
        .map(|f| format!(", font={}", json_str(f)))
        .unwrap_or_default();

    let mut out = String::new();
    out.push_str("from manim import *\n\n\n");
    out.push_str(&format!("class {SCENE_CLASS}(Scene):\n"));
    out.push_str("    def construct(self):\n");
    out.push_str(&format!(
        "        self.camera.background_color = {}\n",
        json_str(style.theme.background())
    ));

    for (index, slide) in plan.iter().enumerate() {
        out.push('\n');
        out.push_str(&format!(
            "        heading_{index} = Text({}, font_size=36, weight=BOLD, color={}{})\n",
            json_str(&slide.heading),
            json_str(style.theme.accent_color()),
            font_arg
        ));
        out.push_str(&format!(
            "        self.play(Write(heading_{index}), run_time=0.8)\n"
        ));

        if !slide.body.is_empty() {
            match request.kind {
                SourceKind::Code => {
                    let code = slide.body.join("\n");
                    let paragraph = match style.font.as_deref().filter(|f| !f.trim().is_empty()) {
                        Some(f) => format!(
                            "{{\"font_size\": 20, \"line_spacing\": 0.55, \"font\": {}}}",
                            json_str(f)
                        ),
                        None => "{\"font_size\": 20, \"line_spacing\": 0.55}".to_string(),
                    };
                    out.push_str(&format!(
                        "        body_{index} = Code(code_string={}, language={}, paragraph_config={})\n",
                        json_str(&code),
                        json_str(&request.language),
                        paragraph
                    ));
                }
                SourceKind::Document => {
                    out.push_str(&format!("        body_{index} = VGroup(\n"));
                    for line in &slide.body {
                        out.push_str(&format!(
                            "            Text({}, font_size=24, color={}{}),\n",
                            json_str(line),
                            json_str(style.theme.body_color()),
                            font_arg
                        ));
                    }
                    out.push_str("        ).arrange(DOWN, aligned_edge=LEFT, buff=0.25)\n");
                    out.push_str(&format!(
                        "        body_{index}.scale_to_fit_width(min(body_{index}.width, config.frame_width - 1.0))\n"
                    ));
                }
            }
            out.push_str(&format!(
                "        self.play(FadeIn(body_{index}, shift=DOWN * 0.2), run_time=0.8)\n"
            ));
        }

        out.push_str(&format!("        self.wait({wait:.2})\n"));
        if slide.body.is_empty() {
            out.push_str(&format!(
                "        self.play(FadeOut(heading_{index}), run_time=0.4)\n"
            ));
        } else {
            out.push_str(&format!(
                "        self.play(FadeOut(VGroup(heading_{index}, body_{index})), run_time=0.4)\n"
            ));
        }
    }

    out
}

/// JSON 字符串字面量同时是合法的 Python 字符串字面量（转义规则兼容）。
fn json_str(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string())
}

// ───────────────────────────── 解释器发现 ─────────────────────────────

/// 按优先级挑选解释器：请求参数 → 生成器默认 → 专用环境变量 → `MARGUERITE_PYTHON`
/// → 托管 venv → PATH。只接受真实存在的文件。
fn resolve_python(
    request: Option<&Path>,
    default: Option<&Path>,
    env_code2video: Option<&Path>,
    env_shared: Option<&Path>,
    managed: Option<&Path>,
    path_dirs: &[PathBuf],
) -> Option<PathBuf> {
    for candidate in [request, default, env_code2video, env_shared, managed] {
        if let Some(p) = candidate.filter(|p| p.is_file()) {
            return Some(p.to_path_buf());
        }
    }
    for dir in path_dirs {
        for name in python_candidates().iter().copied() {
            let cand = dir.join(name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

fn managed_python() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(dirs::data_local_dir)?;
    let cand = if cfg!(windows) {
        base.join("Marguerite")
            .join("python")
            .join("code2video")
            .join("Scripts")
            .join("python.exe")
    } else {
        base.join("Marguerite")
            .join("python")
            .join("code2video")
            .join("bin")
            .join("python")
    };
    cand.is_file().then_some(cand)
}

fn python_candidates() -> &'static [&'static str] {
    if cfg!(windows) {
        &["python.exe", "python3.exe"]
    } else {
        &["python", "python3"]
    }
}

fn path_dirs() -> Vec<PathBuf> {
    std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default()
}

fn no_python_message() -> String {
    format!(
        "找不到可用的 Python 解释器，无法渲染 Code2Video。\n\
         修复方式（任选其一）：\n\
         ① 把依赖装进独立 venv：\n\
         python -m venv \"%LOCALAPPDATA%\\Marguerite\\python\\code2video\"\n\
         \"%LOCALAPPDATA%\\Marguerite\\python\\code2video\\Scripts\\pip\" install \
         -i https://pypi.tuna.tsinghua.edu.cn/simple manim\n\
         ② 用参数 python 或环境变量 {ENV_PYTHON} 指定解释器绝对路径；\n\
         ③ 确认 PATH 中有 python.exe。\n\
         自检：python -c \"import manim\""
    )
}

/// 把 `manim_video` 的错误码映射到本适配器的稳定错误码。
fn map_manim_error(code: &str, message: String) -> Code2VideoError {
    let mapped = match code {
        "NO_MANIM" => "NO_MANIM",
        "MANIM_TIMEOUT" | "MANIM_PROBE_TIMEOUT" => "TIMEOUT",
        "NO_PYTHON" => "NO_PYTHON",
        "MANIM_NO_OUTPUT" | "MANIM_EMPTY_OUTPUT" => "OUTPUT_MISSING",
        "INVALID_PARAMS" | "INVALID_PATH" => "INVALID_PARAMS",
        _ => "RENDER_FAILED",
    };
    Code2VideoError::new(mapped, message)
}

/// 严格解析 `manim_video` 的成功返回体：非 JSON / 缺 path / path 为空一律 `BAD_OUTPUT`。
fn parse_render_output(data: &str) -> Outcome<PathBuf> {
    let value: Value = serde_json::from_str(data).map_err(|e| {
        Code2VideoError::new(
            "BAD_OUTPUT",
            format!("Manim 渲染器返回了非 JSON 结果（{e}）：{}", tail(data, 400)),
        )
    })?;
    let path = value
        .get("path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .ok_or_else(|| {
            Code2VideoError::new(
                "BAD_OUTPUT",
                format!("Manim 渲染器未返回可用的 path 字段：{}", tail(data, 400)),
            )
        })?;
    Ok(PathBuf::from(path))
}

/// 取字符串尾部（错误信息通常在末尾，且整段可能极长）。
fn tail(text: &str, max_chars: usize) -> String {
    let n = text.chars().count();
    if n <= max_chars {
        return text.trim().to_string();
    }
    let skip = n - max_chars;
    format!("…{}", text.chars().skip(skip).collect::<String>().trim())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// stub：记录请求并按预置结果返回，不启动任何子进程。
    struct StubGenerator {
        requests: Mutex<Vec<Code2VideoRequest>>,
        outcome: StubOutcome,
    }

    enum StubOutcome {
        Ok(PathBuf),
        Err(Code2VideoError),
    }

    impl StubGenerator {
        fn ok(mp4: &str) -> Arc<Self> {
            Arc::new(Self {
                requests: Mutex::new(Vec::new()),
                outcome: StubOutcome::Ok(PathBuf::from(mp4)),
            })
        }

        fn err(code: &str, message: &str) -> Arc<Self> {
            Arc::new(Self {
                requests: Mutex::new(Vec::new()),
                outcome: StubOutcome::Err(Code2VideoError::new(code, message)),
            })
        }

        fn last_request(&self) -> Code2VideoRequest {
            self.requests
                .lock()
                .unwrap()
                .last()
                .cloned()
                .expect("应记录一次请求")
        }
    }

    #[async_trait]
    impl Code2VideoGenerator for StubGenerator {
        async fn generate(
            &self,
            request: &Code2VideoRequest,
            _workspace: &RootSet,
        ) -> Outcome<Code2VideoArtifact> {
            self.requests.lock().unwrap().push(request.clone());
            match &self.outcome {
                StubOutcome::Ok(mp4) => Ok(Code2VideoArtifact {
                    mp4_path: mp4.clone(),
                    intermediate_dir: PathBuf::from("/tmp/code2video"),
                    elapsed_ms: 1234,
                }),
                StubOutcome::Err(e) => Err(e.clone()),
            }
        }
    }

    fn args_of(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn ws(tag: &str) -> RootSet {
        let dir = std::env::temp_dir().join(format!("mq-code2video-{}-{tag}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("建工作区");
        RootSet::single(dir)
    }

    fn sample_request() -> Code2VideoRequest {
        parse_request(&args_of(&[
            ("source", "# 标题\n第一段第一行\n第一段第二行\n\n第二段"),
            ("kind", "document"),
        ]))
        .expect("样例必须可解析")
    }

    #[tokio::test]
    async fn tool_returns_exact_artifact_contract() {
        let generator = StubGenerator::ok("/ws/generated/video.mp4");
        let tool = Code2VideoTool::with_generator(ws("contract"), generator.clone());
        let result = tool
            .execute(&args_of(&[
                ("source", "# 标题\n第一段\n\n第二段"),
                ("kind", "document"),
                ("theme", "light"),
                ("seconds_per_slide", "3"),
                ("max_slides", "20"),
            ]))
            .await
            .expect("execute 不应 panic");

        let ToolResult::Success { data, .. } = result else {
            panic!("成功路径必须返回 Success：{result:?}");
        };
        let value: Value = serde_json::from_str(&data).expect("必须是 JSON");
        let mut keys: Vec<&str> = value
            .as_object()
            .expect("必须是对象")
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            vec!["elapsedMs", "intermediateDir", "mp4Path"],
            "契约字段不得增删：{data}"
        );
        assert_eq!(value["mp4Path"], json!("/ws/generated/video.mp4"));
        assert_eq!(value["elapsedMs"], json!(1234));

        let seen = generator.last_request();
        assert_eq!(seen.kind, SourceKind::Document);
        assert_eq!(seen.style.theme, Theme::Light);
        assert_eq!(seen.style.seconds_per_slide, 3.0);
        assert_eq!(seen.style.max_slides, 20);
        assert_eq!(seen.title, "标题");
    }

    #[tokio::test]
    async fn invalid_inputs_are_rejected_without_calling_generator() {
        let generator = StubGenerator::ok("/ws/x.mp4");
        let tool = Code2VideoTool::with_generator(ws("invalid"), generator.clone());
        let cases: Vec<Vec<(&str, &str)>> = vec![
            vec![("source", "   ")],
            vec![("source", "x"), ("kind", "video")],
            vec![("source", "x"), ("theme", "neon")],
            vec![("source", "x"), ("seconds_per_slide", "0.1")],
            vec![("source", "x"), ("seconds_per_slide", "99")],
            vec![("source", "x"), ("max_slides", "0")],
            vec![("source", "x"), ("max_slides", "999")],
            vec![("source", "x"), ("timeout_seconds", "0")],
        ];
        for case in cases {
            let result = tool.execute(&args_of(&case)).await.unwrap();
            match result {
                ToolResult::Error { code, .. } => assert_eq!(code, "INVALID_PARAMS"),
                other => panic!("{case:?} 必须报错：{other:?}"),
            }
        }
        let too_long = "a".repeat(MAX_SOURCE_CHARS + 1);
        let result = tool
            .execute(&args_of(&[("source", &too_long)]))
            .await
            .unwrap();
        match result {
            ToolResult::Error { code, message } => {
                assert_eq!(code, "INVALID_PARAMS");
                assert!(message.contains("截断"), "{message}");
            }
            other => panic!("超长 source 必须报错：{other:?}"),
        }
        assert!(
            generator.requests.lock().unwrap().is_empty(),
            "非法参数不得启动生成"
        );
    }

    #[tokio::test]
    async fn generator_failures_keep_readable_codes() {
        for (code, needle) in [
            ("NO_PYTHON", "Python"),
            ("NO_MANIM", "Manim"),
            ("NO_FFMPEG", "ffmpeg"),
            ("TIMEOUT", "超时"),
            ("OUTPUT_MISSING", "mp4"),
            ("RENDER_FAILED", "渲染"),
        ] {
            let generator = StubGenerator::err(code, needle);
            let tool = Code2VideoTool::with_generator(ws("failing"), generator);
            let result = tool
                .execute(&args_of(&[("source", "# 标题\n内容")]))
                .await
                .unwrap();
            match result {
                ToolResult::Error { code: got, message } => {
                    assert_eq!(got, code);
                    assert!(message.contains(needle), "{code} 文案缺关键字：{message}");
                }
                other => panic!("{code} 必须返回 Error：{other:?}"),
            }
        }
    }

    #[test]
    fn document_plan_splits_blocks_and_reads_markdown_headings() {
        let req = sample_request();
        let plan = build_plan(&req).expect("应能规划");
        assert_eq!(plan.len(), 2, "两个空行分隔的段落应生成两页");
        assert_eq!(plan[0].heading, "标题");
        assert_eq!(plan[0].body, vec!["第一段第一行", "第一段第二行"]);
        assert_eq!(plan[1].heading, "要点 2");
        assert_eq!(plan[1].body, vec!["第二段"]);
        assert_eq!(plan[0].truncated, 0);
    }

    #[test]
    fn long_paragraph_is_split_across_slides_not_dropped() {
        let source = (1..=25)
            .map(|i| format!("第 {i} 行"))
            .collect::<Vec<_>>()
            .join("\n");
        let req = parse_request(&args_of(&[
            ("source", source.as_str()),
            ("title", "长段落"),
            ("max_slides", "3"),
        ]))
        .expect("应可解析");
        let plan = build_plan(&req).expect("25 行应切成 2 页");
        assert_eq!(plan.len(), 2, "长段落必须续页而不是丢弃");
        assert_eq!(plan[0].body.len(), MAX_LINES_PER_SLIDE);
        assert_eq!(plan[1].body.len(), 25 - MAX_LINES_PER_SLIDE);
        assert_eq!(plan[1].heading, "长段落（续 2）");
        assert_eq!(plan[1].body.last().map(String::as_str), Some("第 25 行"));
    }

    #[test]
    fn code_plan_chunks_every_eighteen_lines() {
        let source = (1..=37)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let req = parse_request(&args_of(&[
            ("source", source.as_str()),
            ("kind", "code"),
            ("title", "demo.py"),
            ("language", "python"),
        ]))
        .expect("应可解析");
        let plan = build_plan(&req).expect("应能规划");
        assert_eq!(plan.len(), 3, "37 行应切成 18+18+1");
        assert_eq!(plan[0].heading, "demo.py");
        assert_eq!(plan[1].heading, "demo.py（续 2）");
        assert_eq!(plan[0].body.len(), 18);
        assert_eq!(plan[2].body, vec!["line 37"]);
        assert_eq!(plan[0].body[0], "line 1");
    }

    #[test]
    fn too_many_sections_are_rejected_not_dropped() {
        let source = (0..5)
            .map(|i| format!("段 {i}"))
            .collect::<Vec<_>>()
            .join("\n\n");
        let req = parse_request(&args_of(&[
            ("source", source.as_str()),
            ("max_slides", "3"),
        ]))
        .expect("应可解析");
        let err = build_plan(&req).expect_err("5 段 > 3 页必须报错");
        assert_eq!(err.code, "SOURCE_TOO_LONG");
        assert!(err.message.contains("不会静默丢弃"), "{}", err.message);
    }

    #[test]
    fn long_lines_are_truncated_and_counted() {
        let long = "中".repeat(MAX_LINE_CHARS + 10);
        let req = parse_request(&args_of(&[("source", long.as_str())])).expect("应可解析");
        let plan = build_plan(&req).expect("应能规划");
        assert_eq!(plan[0].truncated, 1, "截断必须计数");
        let rendered: String = plan[0].body[0].chars().collect();
        assert!(rendered.ends_with('…'), "截断应有省略号：{rendered}");
        assert!(
            rendered.chars().count() <= MAX_LINE_CHARS,
            "截断后不得超过上限"
        );
    }

    #[test]
    fn scene_source_is_valid_python_shape_and_escapes_strings() {
        let req = parse_request(&args_of(&[
            (
                "source",
                "# 标题 \"带引号\"\n第一行有 \\ 反斜杠\n第二行\n\n第二段",
            ),
            ("theme", "light"),
        ]))
        .expect("应可解析");
        let plan = build_plan(&req).expect("应能规划");
        let scene = render_scene_py(&plan, &req);

        assert!(scene.starts_with("from manim import *"), "{scene}");
        assert!(
            scene.contains(&format!("class {SCENE_CLASS}(Scene):")),
            "{scene}"
        );
        assert!(scene.contains("def construct(self):"));
        assert!(scene.contains("self.camera.background_color = \"#FAFAFC\""));
        assert!(scene.contains("heading_0"), "每页变量名必须唯一");
        assert!(scene.contains("body_0"));
        assert!(
            scene.contains(r#"\"带引号\""#),
            "引号必须转义，否则生成的 Python 会语法错误：{scene}"
        );
        assert!(scene.contains(r"\\ 反斜杠"), "反斜杠必须转义：{scene}");
        assert!(
            !scene.contains("\n第一行"),
            "正文不得以裸换行注入到 Python 字符串：{scene}"
        );
        assert!(scene.contains("self.wait("), "每页必须有停留时间");
    }

    #[test]
    fn scene_uses_code_object_for_code_input() {
        let req = parse_request(&args_of(&[
            ("source", "fn main() { println!(\"hi\"); }"),
            ("kind", "code"),
            ("language", "rust"),
        ]))
        .expect("应可解析");
        let plan = build_plan(&req).expect("应能规划");
        let scene = render_scene_py(&plan, &req);
        assert!(scene.contains("Code(code_string="), "{scene}");
        assert!(scene.contains("language=\"rust\""), "{scene}");
        assert!(scene.contains("paragraph_config="), "{scene}");
        assert!(
            !scene.contains("VGroup(\n"),
            "代码页不应走 Text 分支: {scene}"
        );
    }

    #[test]
    fn resolve_python_priority_is_explicit_first() {
        let root = std::env::temp_dir().join(format!(
            "mq-code2video-pick-{}-{}",
            std::process::id(),
            chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&root).unwrap();
        let files = [
            "request.exe",
            "default.exe",
            "env1.exe",
            "env2.exe",
            "managed.exe",
        ];
        for name in files {
            std::fs::write(root.join(name), b"x").unwrap();
        }
        let path_dir = root.join("path");
        std::fs::create_dir_all(&path_dir).unwrap();
        for name in python_candidates().iter().copied() {
            std::fs::write(path_dir.join(name), b"x").unwrap();
        }
        let dirs = std::slice::from_ref(&path_dir);

        let request = root.join("request.exe");
        let default = root.join("default.exe");
        let env1 = root.join("env1.exe");
        let env2 = root.join("env2.exe");
        let managed = root.join("managed.exe");

        assert_eq!(
            resolve_python(
                Some(&request),
                Some(&default),
                Some(&env1),
                Some(&env2),
                Some(&managed),
                dirs
            ),
            Some(request),
            "显式请求必须最优先"
        );
        assert_eq!(
            resolve_python(
                None,
                Some(&default),
                Some(&env1),
                Some(&env2),
                Some(&managed),
                dirs
            ),
            Some(default),
            "生成器默认次优先"
        );
        assert_eq!(
            resolve_python(None, None, Some(&env1), Some(&env2), Some(&managed), dirs),
            Some(env1)
        );
        assert_eq!(
            resolve_python(None, None, None, Some(&env2), Some(&managed), dirs),
            Some(env2)
        );
        assert_eq!(
            resolve_python(None, None, None, None, Some(&managed), dirs),
            Some(managed)
        );
        assert_eq!(
            resolve_python(None, None, None, None, None, dirs),
            Some(path_dir.join(python_candidates()[0]))
        );
        assert_eq!(
            resolve_python(None, None, None, None, None, &[root.join("absent")]),
            None
        );

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn manim_error_codes_are_mapped_to_readable_codes() {
        for (upstream, expected) in [
            ("NO_MANIM", "NO_MANIM"),
            ("MANIM_TIMEOUT", "TIMEOUT"),
            ("MANIM_PROBE_TIMEOUT", "TIMEOUT"),
            ("NO_PYTHON", "NO_PYTHON"),
            ("MANIM_NO_OUTPUT", "OUTPUT_MISSING"),
            ("MANIM_EMPTY_OUTPUT", "OUTPUT_MISSING"),
            ("MANIM_RENDER_FAILED", "RENDER_FAILED"),
            ("SOMETHING_NEW", "RENDER_FAILED"),
        ] {
            let mapped = map_manim_error(upstream, "detail".to_string());
            assert_eq!(mapped.code, expected, "上游 {upstream}");
            assert_eq!(mapped.message, "detail");
        }
    }

    #[test]
    fn render_output_requires_structured_json_path() {
        for raw in [
            "not json",
            "{}",
            "{\"path\": \"\"}",
            "{\"path\": 1}",
            "{\"path\": \"   \"}",
        ] {
            let err = parse_render_output(raw).expect_err("必须拒绝");
            assert_eq!(err.code, "BAD_OUTPUT", "输入 {raw}");
        }
        assert_eq!(
            parse_render_output("{\"path\": \"C:/out/video.mp4\"}").unwrap(),
            PathBuf::from("C:/out/video.mp4")
        );
    }

    #[test]
    fn missing_python_message_has_independent_venv_commands() {
        let msg = no_python_message();
        assert!(msg.contains("manim"), "{msg}");
        assert!(msg.contains("code2video"), "{msg}");
        assert!(msg.contains(ENV_PYTHON), "{msg}");
        assert!(msg.contains("独立"), "必须说明不污染项目依赖：{msg}");
    }

    /// 端到端：真跑 Manim 渲染（默认忽略，需要独立 venv 与 ffmpeg）。
    ///
    /// `cargo test --lib -- --ignored code2video::tests::real_code2video_end_to_end`
    #[tokio::test]
    #[ignore = "需要 Python+Manim+ffmpeg；用 --ignored 显式运行"]
    async fn real_code2video_end_to_end() {
        let dir = std::env::temp_dir().join(format!(
            "mq-code2video-e2e-{}-{}",
            std::process::id(),
            chrono::Local::now().timestamp_nanos_opt().unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("建工作区");
        let workspace = RootSet::single(dir.clone());
        let tool = Code2VideoTool::new(workspace);
        let mut args = HashMap::new();
        args.insert(
            "source".to_string(),
            "# 演示\nCode2Video 最短样例\n\n第二段\n只有一行".to_string(),
        );
        args.insert("out".to_string(), "e2e.mp4".to_string());
        args.insert("seconds_per_slide".to_string(), "1.2".to_string());
        args.insert("timeout_seconds".to_string(), "600".to_string());

        let result = tool.execute(&args).await.expect("execute 不应 panic");
        let out = dir.join("e2e.mp4");
        let bytes = std::fs::read(&out).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&dir);

        match result {
            ToolResult::Success { data, .. } => {
                assert!(
                    bytes.len() > 1024,
                    "mp4 太小，疑似空壳: {} 字节",
                    bytes.len()
                );
                assert!(
                    bytes.len() >= 8 && &bytes[4..8] == b"ftyp",
                    "不是合法 mp4 容器（缺 ftyp）"
                );
                assert!(data.contains("elapsedMs"), "返回体应含耗时: {data}");
                println!("real code2video output: {data}");
            }
            ToolResult::Error { code, message } => {
                panic!("Code2Video 端到端失败（{code}）：{message}")
            }
            other => panic!("非预期结果：{other:?}"),
        }
    }
}
