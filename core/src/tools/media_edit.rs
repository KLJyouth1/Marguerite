//! 对话式剪辑（conversational cut）：素材分析 → 编辑计划 → 真渲染 → 段级重渲 → 版本回退
//!
//! # 为什么放在 `media` 之上而不是另起一套
//!
//! `media.rs` 已经有**真 ffmpeg 桥**（`slideshow` / `concat` 真产出 mp4）与路径收口
//! （[`RootSet`]）、超时、产物校验。本模块复用同一个 [`MediaRunner`] 与同一套
//! 「产物必须真实落盘」判据，只补三层状态：
//!
//! 1. **素材理解**：ffprobe 元数据 + ffmpeg 场景切点；没有能力的维度如实标「未检测」；
//! 2. **编辑计划**：把「剪成 60 秒精华」变成可读的段表（选段 / 顺序 / 时长 / 字幕来源 /
//!    配乐轨道），计划可被修改；
//! 3. **段级渲染**：每段独立编码到内容寻址缓存（`segments/<spec-hash>.mp4`），
//!    改一段只重渲那一段，再 `-c copy` 拼接。版本与回退只是「换一组缓存文件 + 再拼一次」。
//!
//! # 诚实边界（写进返回值，不是写进文档就完）
//!
//! - **语音识别**：本机没有可用的本地 ASR。`speech.state` 永远是 `undetected`（有音轨）
//!   或 `absent`（无音轨），并附原因；**绝不**根据音量/波形猜「检测到语音」。
//! - **自动配乐匹配**：没有情绪/内容匹配模型。只支持「用户指定曲目」或「不动音轨」。
//! - **镜头切点**：由 ffmpeg 场景分数真实计算；二进制缺失/超时时标 `unavailable`。
//! - **字幕**：只烧录用户提供的 SRT；没有转写就不生成字幕（不编字幕文本）。
//!
//! # 产物归属
//!
//! 每次成片都写新路径（`out/cut-vN.mp4`）并 [`record_artifact`]，因此会自然进入
//! `artifacts.list`——即 `turn-changeset` 已在消费的同一份台账（不另造一套字段）。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::agent::tool_cycle::ToolResult;
use crate::tools::file_change::{record_artifact, sha256_of, GENERATED_KIND};
use crate::tools::fs_path::RootSet;
use crate::tools::media::{
    concat_manifest, list_material_files, manifest_path_text, map_runner_err, ManifestEntry,
    MediaOutput, MediaRunner, MediaTool, MATERIAL_VIDEO_EXTS,
};

/// 对话式剪辑的动作白名单（由 `media` 工具分派，见 `MediaTool::execute`）。
pub const EDIT_ACTIONS: &[&str] = &[
    "analyze", "plan", "cut", "render", "revise", "rollback", "state",
];

const EDIT_ROOT: &str = ".marguerite/media-edit";
const DEFAULT_CANVAS: (u32, u32) = (1280, 720);
const DEFAULT_FPS: f64 = 30.0;
const DEFAULT_CRF: u32 = 20;
const DEFAULT_MUSIC_VOLUME: f64 = 0.35;
const DEFAULT_SCENE_THRESHOLD: f64 = 0.35;
const MIN_SEGMENT_SECONDS: f64 = 2.0;
const MIN_SEGMENT_SECONDS_TINY: f64 = 0.3;
const MAX_PLAN_SEGMENTS: usize = 48;
const SEGMENT_TIMEOUT: Duration = Duration::from_secs(540);
const CONCAT_TIMEOUT: Duration = Duration::from_secs(180);
const PROBE_TIMEOUT: Duration = Duration::from_secs(30);
const MUSIC_BED_TIMEOUT: Duration = Duration::from_secs(300);

const MUSIC_EXTS: &[&str] = &["mp3", "wav", "m4a", "aac", "flac", "ogg", "opus"];

/// 对话式剪辑的结构化错误：code 供前端分支，message 直接可读。
#[derive(Debug, Clone)]
pub struct EditError {
    pub code: String,
    pub message: String,
}

impl EditError {
    fn new(code: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            message: message.into(),
        }
    }
}

type EditResult<T> = Result<T, EditError>;

fn fail<T>(code: &str, message: impl Into<String>) -> EditResult<T> {
    Err(EditError::new(code, message))
}

// ===========================================================================
// 持久化结构（camelCase：前端直接消费，不再做第二套映射）
// ===========================================================================

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Canvas {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShotAnalysis {
    /// `detected` / `unavailable`
    pub state: String,
    pub cuts_s: Vec<f64>,
    pub shot_count: usize,
    pub method: String,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityState {
    /// `detected` / `undetected` / `absent` / `unavailable` / `user_provided`
    pub state: String,
    pub method: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MaterialInfo {
    pub path: String,
    pub name: String,
    pub duration_s: f64,
    pub width: u32,
    pub height: u32,
    pub fps: Option<f64>,
    pub video_codec: String,
    pub has_audio: bool,
    pub audio_streams: usize,
    pub audio_codec: Option<String>,
    pub shots: ShotAnalysis,
    pub speech: CapabilityState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlaySource {
    /// `none` / `srt` / `user`
    pub mode: String,
    pub path: Option<String>,
    pub volume: Option<f64>,
    pub looped: Option<bool>,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Degradation {
    pub capability: String,
    pub state: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanSegment {
    pub id: String,
    pub order: usize,
    pub material_index: usize,
    pub source: String,
    pub source_in_s: f64,
    pub source_out_s: f64,
    pub duration_s: f64,
    pub speed: f64,
    pub volume: f64,
    pub timeline_start_s: f64,
    pub timeline_end_s: f64,
    pub rationale: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditPlan {
    pub plan_id: String,
    pub intent: String,
    pub target_duration_s: f64,
    pub actual_duration_s: f64,
    pub canvas: Canvas,
    pub fps: f64,
    pub crf: u32,
    pub segments: Vec<PlanSegment>,
    pub subtitles: OverlaySource,
    pub music: OverlaySource,
    /// `keep` / `mute`
    pub original_audio: String,
    pub degradations: Vec<Degradation>,
    pub notes: Vec<String>,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutputRecord {
    pub path: String,
    pub bytes: u64,
    pub duration_s: Option<f64>,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SegmentRender {
    pub id: String,
    pub spec_hash: String,
    pub file: String,
    pub sha256: String,
    pub duration_s: f64,
    pub rendered_ms: u64,
    pub reused: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SegmentTiming {
    pub id: String,
    pub ms: u64,
    pub reused: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FullControlStats {
    pub segment_render_ms: Vec<SegmentTiming>,
    pub concat_ms: u64,
    pub total_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderStats {
    /// `full`（首版/全部重渲）或 `segment`（只重渲受影响段）
    pub mode: String,
    pub segment_render_ms: Vec<SegmentTiming>,
    pub concat_ms: u64,
    pub music_bed_ms: u64,
    pub total_ms: u64,
    pub full_control_ms: Option<u64>,
    pub full_control_detail: Option<FullControlStats>,
    pub full_control_error: Option<String>,
    pub saved_ms: Option<i64>,
    pub saved_ratio: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionRecord {
    pub version: u32,
    pub created_at: String,
    pub parent_version: Option<u32>,
    /// `initial` / `revise` / `rollback`
    pub action: String,
    pub instruction: String,
    pub plan: EditPlan,
    pub segments: Vec<SegmentRender>,
    pub output: OutputRecord,
    pub render: RenderStats,
    pub changed_segments: Vec<String>,
    pub reused_segments: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditProject {
    pub schema_version: u32,
    pub project_id: String,
    pub session_key: String,
    pub workspace: String,
    pub created_at: String,
    pub updated_at: String,
    pub intent: String,
    pub materials: Vec<MaterialInfo>,
    pub plan: EditPlan,
    pub current_version: u32,
    pub versions: Vec<VersionRecord>,
    /// 计划阶段（尚未渲染）：`plan` 动作产出，`render` 动作消费。
    pub draft: bool,
}

// ===========================================================================
// 入口
// ===========================================================================

/// `media` 工具把新动作分派到这里。
pub fn dispatch(
    action: &str,
    args: &HashMap<String, String>,
    workspace: &RootSet,
    runner: &dyn MediaRunner,
) -> ToolResult {
    let result = match action {
        "analyze" => analyze_action(args, workspace, runner),
        "plan" => plan_action(args, workspace, runner, false),
        "cut" => plan_action(args, workspace, runner, true),
        "render" => render_action(args, workspace, runner),
        "revise" => revise_action(args, workspace, runner),
        "rollback" => rollback_action(args, workspace, runner),
        "state" => state_action(args, workspace),
        other => fail(
            "EDIT_UNSUPPORTED_ACTION",
            format!(
                "不支持的对话式剪辑动作「{other}」；可用：{}",
                EDIT_ACTIONS.join(" / ")
            ),
        ),
    };
    match result {
        Ok(value) => ToolResult::Success {
            data: value.to_string(),
            metadata: HashMap::new(),
        },
        Err(e) => ToolResult::Error {
            message: e.message,
            code: e.code,
        },
    }
}

// ===========================================================================
// 素材分析
// ===========================================================================

fn analyze_action(
    args: &HashMap<String, String>,
    workspace: &RootSet,
    runner: &dyn MediaRunner,
) -> EditResult<Value> {
    let paths = collect_paths(args, workspace)?;
    if paths.is_empty() {
        return fail(
            "EDIT_NO_MATERIALS",
            "对话式剪辑需要素材：请传 `inputs`（多段视频路径）或 `input`（视频/素材目录）。",
        );
    }
    let threshold = number_arg(args, "scene_threshold")?.unwrap_or(DEFAULT_SCENE_THRESHOLD);
    let threshold = threshold.clamp(0.1, 0.9);
    let mut materials = Vec::with_capacity(paths.len());
    for path in &paths {
        materials.push(analyze_material(path, runner, threshold)?);
    }
    Ok(json!({
        "ok": true,
        "materials": materials,
        "capabilities": capabilities_json(),
        "summary": materials_summary(&materials),
    }))
}

fn materials_summary(materials: &[MaterialInfo]) -> String {
    let mut lines = Vec::new();
    for (i, m) in materials.iter().enumerate() {
        let audio = if m.has_audio {
            format!(
                "有音轨（{} 路，{}）",
                m.audio_streams,
                m.audio_codec.as_deref().unwrap_or("未知编码")
            )
        } else {
            "无音轨".to_string()
        };
        let cuts = if m.shots.state == "detected" {
            format!("{} 个镜头切点", m.shots.cuts_s.len())
        } else {
            "镜头切点未检测".to_string()
        };
        lines.push(format!(
            "{}. {}：{:.2}s · {}×{} · {} · {} · 语音{}",
            i + 1,
            m.name,
            m.duration_s,
            m.width,
            m.height,
            audio,
            cuts,
            match m.speech.state.as_str() {
                "undetected" => "未检测（无本地 ASR）",
                "absent" => "无音轨，不适用",
                _ => "未检测",
            }
        ));
    }
    lines.join("\n")
}

fn capabilities_json() -> Value {
    json!({
        "speechDetection": {
            "available": false,
            "reason": "本地未接入语音识别（ASR）：不生成转写，也不根据音量猜测「检测到语音」。"
        },
        "autoMusicMatch": {
            "available": false,
            "reason": "未接入自动配乐匹配：只能按用户指令指定曲目；未指定时不动原音轨。"
        },
        "shotDetection": {
            "available": true,
            "method": "ffmpeg scene score（真实解码计算）"
        },
        "subtitleBurn": {
            "available": true,
            "input": "用户提供的 SRT；不提供则不生成字幕"
        },
        "segmentRerender": {
            "available": true,
            "method": "内容寻址分段缓存 + concat copy；只重渲受影响段"
        }
    })
}

fn analyze_material(
    path: &Path,
    runner: &dyn MediaRunner,
    threshold: f64,
) -> EditResult<MaterialInfo> {
    let probe = probe_json(path, runner)?;
    let format = probe.get("format").cloned().unwrap_or(json!({}));
    let streams = probe
        .get("streams")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let video = streams
        .iter()
        .find(|s| s.get("codec_type").and_then(Value::as_str) == Some("video"));
    let audio: Vec<&Value> = streams
        .iter()
        .filter(|s| s.get("codec_type").and_then(Value::as_str) == Some("audio"))
        .collect();

    let duration = format
        .get("duration")
        .and_then(Value::as_str)
        .and_then(|s| s.parse::<f64>().ok())
        .or_else(|| {
            video
                .and_then(|v| v.get("duration"))
                .and_then(Value::as_str)
                .and_then(|s| s.parse::<f64>().ok())
        })
        .ok_or_else(|| {
            EditError::new(
                "EDIT_PROBE_NO_DURATION",
                format!(
                    "ffprobe 读不到时长：{}（无法做剪辑计划，不猜时长）",
                    path.display()
                ),
            )
        })?;
    let width = video
        .and_then(|v| v.get("width"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    let height = video
        .and_then(|v| v.get("height"))
        .and_then(Value::as_u64)
        .unwrap_or(0) as u32;
    let fps = video
        .and_then(|v| v.get("avg_frame_rate").or_else(|| v.get("r_frame_rate")))
        .and_then(Value::as_str)
        .and_then(parse_fraction);
    let video_codec = video
        .and_then(|v| v.get("codec_name"))
        .and_then(Value::as_str)
        .unwrap_or("unknown")
        .to_string();
    let audio_codec = audio
        .first()
        .and_then(|a| a.get("codec_name"))
        .and_then(Value::as_str)
        .map(str::to_string);

    let has_audio = !audio.is_empty();
    let shots = detect_shots(path, duration, runner, threshold);
    let speech = if has_audio {
        CapabilityState {
            state: "undetected".into(),
            method: "none".into(),
            reason: "本地未接入语音识别（ASR）；音轨存在不等于检测到语音，故作「未检测」。".into(),
        }
    } else {
        CapabilityState {
            state: "absent".into(),
            method: "none".into(),
            reason: "该素材没有音轨，语音检测不适用。".into(),
        }
    };

    Ok(MaterialInfo {
        path: path.to_string_lossy().into_owned(),
        name: path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string_lossy().into_owned()),
        duration_s: duration,
        width,
        height,
        fps,
        video_codec,
        has_audio,
        audio_streams: audio.len(),
        audio_codec,
        shots,
        speech,
    })
}

fn parse_fraction(raw: &str) -> Option<f64> {
    if let Some((a, b)) = raw.split_once('/') {
        let a = a.parse::<f64>().ok()?;
        let b = b.parse::<f64>().ok()?;
        if b > 0.0 {
            return Some(a / b);
        }
    }
    raw.parse::<f64>().ok()
}

fn probe_json(path: &Path, runner: &dyn MediaRunner) -> EditResult<Value> {
    let args = vec![
        "-v".to_string(),
        "error".to_string(),
        "-print_format".to_string(),
        "json".to_string(),
        "-show_format".to_string(),
        "-show_streams".to_string(),
        path.to_string_lossy().into_owned(),
    ];
    let out = run_command(runner, "ffprobe", &args, PROBE_TIMEOUT, "EDIT_PROBE_FAILED")?;
    if out.exit_code != 0 {
        return fail(
            "EDIT_PROBE_FAILED",
            format!(
                "ffprobe 失败（exit {}）：{}",
                out.exit_code,
                tail(&out.stderr, 600)
            ),
        );
    }
    serde_json::from_str::<Value>(&out.stdout).map_err(|e| {
        EditError::new(
            "EDIT_PROBE_BAD_JSON",
            format!("ffprobe 输出不是 JSON（{e}）：{}", tail(&out.stdout, 300)),
        )
    })
}

fn detect_shots(
    path: &Path,
    duration: f64,
    runner: &dyn MediaRunner,
    threshold: f64,
) -> ShotAnalysis {
    let args = vec![
        "-hide_banner".to_string(),
        "-nostats".to_string(),
        "-i".to_string(),
        path.to_string_lossy().into_owned(),
        "-vf".to_string(),
        format!("scale=320:-2,select='gt(scene,{threshold})',showinfo"),
        "-an".to_string(),
        "-f".to_string(),
        "null".to_string(),
        "-".to_string(),
    ];
    let timeout = Duration::from_secs(300);
    match runner.run("ffmpeg", &args, timeout) {
        Ok(out) if out.exit_code == 0 => {
            let mut cuts: Vec<f64> = out
                .stderr
                .split("pts_time:")
                .skip(1)
                .filter_map(|rest| {
                    let end = rest
                        .find(|c: char| !c.is_ascii_digit() && c != '.' && c != '-')
                        .unwrap_or(rest.len());
                    rest[..end].trim().parse::<f64>().ok()
                })
                .filter(|t| t.is_finite() && *t > 0.05 && *t < duration - 0.05)
                .collect();
            cuts.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            cuts.dedup_by(|a, b| (*a - *b).abs() < 0.15);
            ShotAnalysis {
                state: "detected".into(),
                shot_count: cuts.len() + 1,
                cuts_s: cuts
                    .into_iter()
                    .map(|v| (v * 1000.0).round() / 1000.0)
                    .collect(),
                method: format!("ffmpeg scene>{threshold}"),
                note: "镜头切点由 ffmpeg 场景分数真实解码计算。".into(),
            }
        }
        Ok(out) => ShotAnalysis {
            state: "unavailable".into(),
            cuts_s: Vec::new(),
            shot_count: 1,
            method: format!("ffmpeg scene>{threshold}"),
            note: format!(
                "镜头切点未检测：ffmpeg exit {}（{}）。不影响剪辑，计划按整段取用。",
                out.exit_code,
                tail(&out.stderr, 240)
            ),
        },
        Err(e) => ShotAnalysis {
            state: "unavailable".into(),
            cuts_s: Vec::new(),
            shot_count: 1,
            method: format!("ffmpeg scene>{threshold}"),
            note: format!("镜头切点未检测：{}。不影响剪辑，计划按整段取用。", e),
        },
    }
}

/// 素材路径收口：`inputs`（JSON 数组/多行）优先，否则 `input`（文件或目录）。
fn collect_paths(args: &HashMap<String, String>, workspace: &RootSet) -> EditResult<Vec<PathBuf>> {
    let listed =
        MediaTool::parse_inputs(args.get("inputs").map(String::as_str).unwrap_or_default());
    let mut paths = Vec::new();
    if !listed.is_empty() {
        for raw in listed {
            let p = workspace.resolve(&raw).map_err(|e| {
                EditError::new(
                    "EDIT_BAD_PATH",
                    format!("inputs 中的路径无法收口到工作区：{raw}（{e}）"),
                )
            })?;
            if !p.is_file() {
                return fail(
                    "EDIT_MATERIAL_MISSING",
                    format!("inputs 中的素材不存在或不是文件：{}", p.display()),
                );
            }
            paths.push(p);
        }
    } else if let Some(raw) = args
        .get("input")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        let p = workspace.resolve(raw).map_err(|e| {
            EditError::new("EDIT_BAD_PATH", format!("素材路径无法收口到工作区：{e}"))
        })?;
        if p.is_dir() {
            paths = list_material_files(&p, MATERIAL_VIDEO_EXTS);
            if paths.is_empty() {
                return fail(
                    "EDIT_NO_MATERIALS",
                    format!(
                        "目录里没有可用的视频素材：{}（只认 {}）",
                        p.display(),
                        MATERIAL_VIDEO_EXTS.join(" / ")
                    ),
                );
            }
        } else if p.is_file() {
            paths.push(p);
        } else {
            return fail(
                "EDIT_MATERIAL_MISSING",
                format!("素材不存在：{}", p.display()),
            );
        }
    }
    for p in &paths {
        let ext_ok = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| {
                MATERIAL_VIDEO_EXTS
                    .iter()
                    .any(|x| x.eq_ignore_ascii_case(e))
            })
            .unwrap_or(false);
        if !ext_ok {
            return fail(
                "EDIT_UNSUPPORTED_MATERIAL",
                format!(
                    "对话式剪辑只接受视频素材（{}）：{}\n\
                     可以换成视频文件，或先用 media 工具的 convert 动作把素材转成 mp4 再剪辑。",
                    MATERIAL_VIDEO_EXTS.join(" / "),
                    p.display()
                ),
            );
        }
    }
    if paths.len() > 120 {
        return fail(
            "EDIT_TOO_MANY_MATERIALS",
            format!("一次最多处理 120 段素材，实际 {} 段", paths.len()),
        );
    }
    Ok(paths)
}

// ===========================================================================
// 计划
// ===========================================================================

fn plan_action(
    args: &HashMap<String, String>,
    workspace: &RootSet,
    runner: &dyn MediaRunner,
    render_now: bool,
) -> EditResult<Value> {
    let paths = collect_paths(args, workspace)?;
    if paths.is_empty() {
        return fail("EDIT_NO_MATERIALS", "对话式剪辑至少需要一段视频素材。");
    }
    let threshold = number_arg(args, "scene_threshold")?.unwrap_or(DEFAULT_SCENE_THRESHOLD);
    let threshold = threshold.clamp(0.1, 0.9);
    let mut materials = Vec::with_capacity(paths.len());
    for path in &paths {
        materials.push(analyze_material(path, runner, threshold)?);
    }

    let intent = args
        .get("intent")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "按素材自动剪出精华".to_string());
    let target = number_arg(args, "target_duration")?
        .or(number_arg(args, "duration")?)
        .or_else(|| parse_target_from_intent(&intent))
        .unwrap_or(60.0);
    let canvas = canvas_arg(args)?;
    let fps = number_arg(args, "fps")?
        .unwrap_or(DEFAULT_FPS)
        .clamp(12.0, 60.0);
    let crf = number_arg(args, "crf")?
        .unwrap_or(DEFAULT_CRF as f64)
        .clamp(0.0, 51.0) as u32;

    let subtitles = subtitle_source(args, workspace)?;
    let music = music_source(args, workspace)?;
    let mute_original = bool_arg(args, "mute_original");
    let plan = build_plan(
        &materials,
        &intent,
        target,
        Canvas {
            width: canvas.0,
            height: canvas.1,
        },
        fps,
        crf,
        OverlayOptions {
            subtitles,
            music,
            mute_original,
        },
    )?;

    let session = current_session(args);
    let project_id = args
        .get("project")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(new_project_id);
    validate_project_id(&project_id)?;

    let project_dir = edit_root(workspace).join(&project_id);
    if project_dir.join("project.json").exists() {
        return fail(
            "EDIT_PROJECT_EXISTS",
            format!("剪辑项目已存在：{project_id}（换一个 `project` 或直接 revise）。"),
        );
    }
    ensure_project_dirs(&project_dir)?;

    let now = now_rfc3339();
    let mut project = EditProject {
        schema_version: 1,
        project_id: project_id.clone(),
        session_key: session.clone(),
        workspace: primary_dir(workspace).to_string_lossy().into_owned(),
        created_at: now.clone(),
        updated_at: now.clone(),
        intent: intent.clone(),
        materials,
        plan,
        current_version: 0,
        versions: Vec::new(),
        draft: true,
    };

    if render_now {
        let version = render_new_version(
            &mut project,
            runner,
            &project_dir,
            "initial",
            &intent,
            false,
        )?;
        project.versions.push(version);
        project.current_version = 1;
        project.draft = false;
    }

    project.updated_at = now_rfc3339();
    save_project(&project_dir, &project)?;

    Ok(json!({
        "ok": true,
        "projectId": project.project_id,
        "sessionKey": project.session_key,
        "draft": project.draft,
        "plan": project.plan,
        "planSummary": plan_summary(&project.plan),
        "materials": project.materials,
        "capabilities": capabilities_json(),
        "projectPath": project_dir.to_string_lossy(),
        "version": project.versions.last(),
    }))
}

fn canvas_arg(args: &HashMap<String, String>) -> EditResult<(u32, u32)> {
    let w = number_arg(args, "width")?;
    let h = number_arg(args, "height")?;
    match (w, h) {
        (None, None) => Ok(DEFAULT_CANVAS),
        (Some(w), Some(h)) if w >= 2.0 && h >= 2.0 => Ok((w as u32, h as u32)),
        _ => fail(
            "EDIT_INVALID_PARAMS",
            "width 与 height 必须同时给出且为正整数（缺省 1280×720）",
        ),
    }
}

fn subtitle_source(
    args: &HashMap<String, String>,
    workspace: &RootSet,
) -> EditResult<OverlaySource> {
    let raw = args
        .get("subtitles")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    if raw.is_empty() || matches!(raw.as_str(), "none" | "off" | "no") {
        return Ok(OverlaySource {
            mode: "none".into(),
            path: None,
            volume: None,
            looped: None,
            note:
                "未提供字幕源：本地没有可用的语音识别（ASR），因此不生成字幕。可提供 SRT 后重渲染。"
                    .into(),
        });
    }
    let p = workspace
        .resolve(&raw)
        .map_err(|e| EditError::new("EDIT_BAD_PATH", format!("字幕路径无法收口到工作区：{e}")))?;
    if !p.is_file() {
        return fail(
            "EDIT_SUBTITLE_INVALID",
            format!("字幕文件不存在：{}", p.display()),
        );
    }
    let ext_ok = p
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("srt"))
        .unwrap_or(false);
    if !ext_ok {
        return fail(
            "EDIT_SUBTITLE_INVALID",
            format!("只支持 SRT 字幕（当前：{}）", p.display()),
        );
    }
    parse_srt(&std::fs::read_to_string(&p).map_err(|e| {
        EditError::new(
            "EDIT_SUBTITLE_INVALID",
            format!("读不到字幕文件 {}：{e}", p.display()),
        )
    })?)?;
    Ok(OverlaySource {
        mode: "srt".into(),
        path: Some(p.to_string_lossy().into_owned()),
        volume: None,
        looped: None,
        note: "字幕来自用户提供的 SRT；逐段烧录，未做语音识别。".into(),
    })
}

fn music_source(args: &HashMap<String, String>, workspace: &RootSet) -> EditResult<OverlaySource> {
    let raw = args
        .get("music")
        .map(|s| s.trim().to_string())
        .unwrap_or_default();
    if raw.is_empty() || matches!(raw.as_str(), "none" | "off" | "no") {
        return Ok(OverlaySource {
            mode: "none".into(),
            path: None,
            volume: None,
            looped: None,
            note: "未指定配乐：没有自动配乐匹配能力，因此保持原音轨不动。".into(),
        });
    }
    let p = workspace
        .resolve(&raw)
        .map_err(|e| EditError::new("EDIT_BAD_PATH", format!("配乐路径无法收口到工作区：{e}")))?;
    if !p.is_file() {
        return fail(
            "EDIT_MUSIC_INVALID",
            format!("配乐文件不存在：{}", p.display()),
        );
    }
    let ext_ok = p
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| MUSIC_EXTS.iter().any(|x| x.eq_ignore_ascii_case(e)))
        .unwrap_or(false);
    if !ext_ok {
        return fail(
            "EDIT_MUSIC_INVALID",
            format!(
                "配乐只支持 {}（当前：{}）",
                MUSIC_EXTS.join(" / "),
                p.display()
            ),
        );
    }
    let volume = number_arg(args, "music_volume")?.unwrap_or(DEFAULT_MUSIC_VOLUME);
    if !(0.0..=1.0).contains(&volume) {
        return fail(
            "EDIT_INVALID_PARAMS",
            format!("music_volume 必须在 0–1，实际：{volume}"),
        );
    }
    Ok(OverlaySource {
        mode: "user".into(),
        path: Some(p.to_string_lossy().into_owned()),
        volume: Some(volume),
        looped: Some(true),
        note: "配乐由用户指定曲目循环铺底；没有自动内容匹配。".into(),
    })
}

struct OverlayOptions {
    subtitles: OverlaySource,
    music: OverlaySource,
    mute_original: bool,
}

fn build_plan(
    materials: &[MaterialInfo],
    intent: &str,
    target: f64,
    canvas: Canvas,
    fps: f64,
    crf: u32,
    overlays: OverlayOptions,
) -> EditResult<EditPlan> {
    let OverlayOptions {
        subtitles,
        music,
        mute_original,
    } = overlays;
    if target <= 0.0 || !target.is_finite() {
        return fail(
            "EDIT_TARGET_REQUIRED",
            "目标时长必须是正数（秒）；可在 intent 里写「剪成 60 秒」，或显式传 target_duration。",
        );
    }
    let available: f64 = materials.iter().map(|m| m.duration_s).sum();
    let mut notes = Vec::new();
    if available <= 0.0 {
        return fail("EDIT_NO_MATERIALS", "素材总时长为 0，无法剪辑。");
    }
    let mut target = target;
    if target > available {
        notes.push(format!(
            "目标 {:.1}s 超过素材总时长 {:.1}s，已按素材总长产出。",
            target, available
        ));
        target = available;
    }

    // 按素材时长比例分配预算；预算过小的素材跳过并把剩余预算按比例还给其他素材。
    let mut budgets: Vec<f64> = materials
        .iter()
        .map(|m| target * m.duration_s / available)
        .collect();
    let min_budget = if target >= MIN_SEGMENT_SECONDS * materials.len() as f64 {
        MIN_SEGMENT_SECONDS
    } else {
        MIN_SEGMENT_SECONDS_TINY
    };
    for _ in 0..2 {
        let skipped: Vec<usize> = budgets
            .iter()
            .enumerate()
            .filter(|(_, &b)| b > 0.0 && b < min_budget)
            .map(|(i, _)| i)
            .collect();
        if skipped.is_empty() {
            break;
        }
        let freed: f64 = skipped.iter().map(|i| budgets[*i]).sum();
        for i in &skipped {
            budgets[*i] = 0.0;
        }
        let remaining: f64 = budgets.iter().sum();
        if remaining <= 0.0 {
            break;
        }
        for (i, b) in budgets.iter_mut().enumerate() {
            if *b > 0.0 {
                *b += freed * *b / remaining;
            }
            let _ = i;
        }
    }

    let mut per_material: Vec<Vec<(f64, f64, String)>> = Vec::with_capacity(materials.len());
    for (idx, material) in materials.iter().enumerate() {
        let budget = budgets[idx];
        if budget < MIN_SEGMENT_SECONDS_TINY {
            per_material.push(Vec::new());
            continue;
        }
        let shots = shots_of(material);
        // 长镜头优先：没有内容语义模型时，「较长且完整的镜头」比「零碎片段」更可能可用。
        let mut ordered: Vec<(usize, f64, f64)> = shots
            .iter()
            .enumerate()
            .map(|(i, (a, b))| (i, *a, *b))
            .collect();
        ordered.sort_by(|a, b| {
            let la = a.2 - a.1;
            let lb = b.2 - b.1;
            lb.partial_cmp(&la)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal))
        });
        let mut remaining = budget;
        let mut slices = Vec::new();
        for (shot_index, start, end) in ordered {
            if remaining < MIN_SEGMENT_SECONDS_TINY {
                break;
            }
            let len = end - start;
            let mut take = len.min(remaining);
            // 最后一段允许小于 MIN_SEGMENT_SECONDS，否则配额永远填不满。
            if remaining - take < MIN_SEGMENT_SECONDS && take > MIN_SEGMENT_SECONDS {
                take = remaining;
            }
            let in_s = start + (len - take) / 2.0;
            let out_s = in_s + take;
            slices.push((
                (in_s * 1000.0).round() / 1000.0,
                (out_s * 1000.0).round() / 1000.0,
                format!(
                    "素材 {} 第 {} 个镜头（{:.2}s–{:.2}s），取中段 {:.2}s",
                    idx + 1,
                    shot_index + 1,
                    start,
                    end,
                    take
                ),
            ));
            remaining -= take;
            if slices.len() >= MAX_PLAN_SEGMENTS {
                notes.push(format!(
                    "素材 {} 的镜头数超过上限，计划只取前 {} 段。",
                    idx + 1,
                    MAX_PLAN_SEGMENTS
                ));
                break;
            }
        }
        if remaining > 0.05 {
            notes.push(format!(
                "素材 {} 的可用镜头不足以填满配额，少取 {:.2}s。",
                idx + 1,
                remaining
            ));
        }
        per_material.push(slices);
    }

    // 轮转编排：m1[0], m2[0], m3[0], m1[1]…（比「先放完素材 1 再放素材 2」更像成片）。
    let mut ordered_segments: Vec<(usize, f64, f64, String)> = Vec::new();
    let max_len = per_material.iter().map(Vec::len).max().unwrap_or(0);
    for round in 0..max_len {
        for (idx, slices) in per_material.iter().enumerate() {
            if let Some((a, b, why)) = slices.get(round) {
                ordered_segments.push((idx, *a, *b, why.clone()));
            }
        }
    }
    if ordered_segments.is_empty() {
        return fail(
            "EDIT_TARGET_TOO_SHORT",
            "目标时长太短，无法从素材里取出一段有效镜头（至少 0.3s）。",
        );
    }

    let total: f64 = ordered_segments.iter().map(|(_, a, b, _)| b - a).sum();
    let mut actual = total;
    if (actual - target).abs() > 0.05 {
        notes.push(format!(
            "计划实际时长 {:.2}s（目标 {:.2}s）：受镜头边界限制，差额已如实标注。",
            actual, target
        ));
    }
    if (actual - target).abs() > 1.0 && actual < target {
        // 镜头边界用尽：把最后一段从同一素材向后扩到配额。这里不扩，保持「镜头内取用」的诚实。
        let _ = actual;
    }
    actual = (actual * 1000.0).round() / 1000.0;

    let now = now_rfc3339();
    let mut plan = EditPlan {
        plan_id: format!("plan-{}", short_hash(&now)),
        intent: intent.to_string(),
        target_duration_s: target,
        actual_duration_s: actual,
        canvas,
        fps,
        crf,
        segments: Vec::new(),
        subtitles,
        music,
        original_audio: if mute_original {
            "mute".into()
        } else {
            "keep".into()
        },
        degradations: default_degradations(),
        notes: notes.clone(),
        created_at: now,
    };
    plan.segments = ordered_segments
        .into_iter()
        .enumerate()
        .map(
            |(i, (material_index, in_s, out_s, rationale))| PlanSegment {
                id: format!("seg-{:02}", i + 1),
                order: i + 1,
                material_index,
                source: materials[material_index].path.clone(),
                source_in_s: in_s,
                source_out_s: out_s,
                duration_s: ((out_s - in_s) * 1000.0).round() / 1000.0,
                speed: 1.0,
                volume: 1.0,
                timeline_start_s: 0.0,
                timeline_end_s: 0.0,
                rationale,
            },
        )
        .collect();
    recompute_timeline(&mut plan);
    plan.actual_duration_s =
        ((plan.segments.iter().map(|s| s.duration_s).sum::<f64>()) * 1000.0).round() / 1000.0;
    if plan.actual_duration_s < target - 0.05 {
        plan.notes.push(format!(
            "成片实际 {:.2}s，比目标 {:.2}s 短：按真实镜头边界取用，不拉伸素材凑数。",
            plan.actual_duration_s, target
        ));
    }
    Ok(plan)
}

fn default_degradations() -> Vec<Degradation> {
    vec![
        Degradation {
            capability: "speech_detection".into(),
            state: "unavailable".into(),
            reason: "本地未接入语音识别（ASR）；不生成转写，也不猜测字幕内容。".into(),
        },
        Degradation {
            capability: "auto_music_match".into(),
            state: "unavailable".into(),
            reason: "未接入自动配乐匹配；未指定曲目时不动原音轨。".into(),
        },
    ]
}

fn shots_of(material: &MaterialInfo) -> Vec<(f64, f64)> {
    let mut shots = Vec::new();
    let mut start = 0.0;
    for cut in &material.shots.cuts_s {
        if *cut - start >= 0.15 {
            shots.push((start, *cut));
        }
        start = *cut;
    }
    if material.duration_s - start >= 0.15 {
        shots.push((start, material.duration_s));
    }
    if shots.is_empty() {
        shots.push((0.0, material.duration_s));
    }
    shots
}

fn plan_summary(plan: &EditPlan) -> String {
    let mut lines = Vec::new();
    lines.push(format!(
        "编辑计划 {}：目标 {:.1}s，实际 {:.2}s，画布 {}×{}@{}fps。",
        plan.plan_id,
        plan.target_duration_s,
        plan.actual_duration_s,
        plan.canvas.width,
        plan.canvas.height,
        plan.fps
    ));
    for seg in &plan.segments {
        lines.push(format!(
            "  {}. {}（素材 {}，源 {:.2}–{:.2}s，成片 {:.2}–{:.2}s，{:.2}s）",
            seg.order,
            seg.id,
            seg.material_index + 1,
            seg.source_in_s,
            seg.source_out_s,
            seg.timeline_start_s,
            seg.timeline_end_s,
            seg.duration_s
        ));
    }
    lines.push(format!(
        "字幕：{}；配乐：{}；原音轨：{}。",
        if plan.subtitles.mode == "srt" {
            "用户 SRT"
        } else {
            "未生成（无 ASR）"
        },
        if plan.music.mode == "user" {
            "用户指定曲目"
        } else {
            "不动音轨"
        },
        if plan.original_audio == "mute" {
            "静音"
        } else {
            "保留"
        }
    ));
    if !plan.notes.is_empty() {
        lines.push(format!("说明：{}", plan.notes.join("；")));
    }
    lines.join("\n")
}

fn recompute_timeline(plan: &mut EditPlan) {
    let mut cursor: f64 = 0.0;
    for (i, seg) in plan.segments.iter_mut().enumerate() {
        seg.order = i + 1;
        seg.timeline_start_s = (cursor * 1000.0).round() / 1000.0;
        cursor += seg.duration_s;
        seg.timeline_end_s = (cursor * 1000.0).round() / 1000.0;
    }
    plan.actual_duration_s = (cursor * 1000.0).round() / 1000.0;
}

fn parse_target_from_intent(intent: &str) -> Option<f64> {
    static NUM_UNIT: OnceLock<Regex> = OnceLock::new();
    let re = NUM_UNIT.get_or_init(|| {
        Regex::new(
            r"(\d+(?:\.\d+)?)\s*(秒|s|sec|secs|second|seconds|分钟|分|min|mins|minute|minutes)",
        )
        .expect("时长正则")
    });
    let lower = intent.to_ascii_lowercase();
    if let Some(caps) = re.captures(&lower) {
        let value = caps.get(1)?.as_str().parse::<f64>().ok()?;
        let unit = caps.get(2)?.as_str();
        return Some(if unit.starts_with("分") || unit.starts_with("min") {
            value * 60.0
        } else {
            value
        });
    }
    for (word, seconds) in [
        ("半小时", 1800.0),
        ("半分钟", 30.0),
        ("一分钟", 60.0),
        ("两分钟", 120.0),
        ("三分钟", 180.0),
        ("五分钟", 300.0),
    ] {
        if intent.contains(word) {
            return Some(seconds);
        }
    }
    None
}

// ===========================================================================
// 渲染
// ===========================================================================

fn render_action(
    args: &HashMap<String, String>,
    workspace: &RootSet,
    runner: &dyn MediaRunner,
) -> EditResult<Value> {
    let project_id = required_project(args)?;
    let project_dir = edit_root(workspace).join(&project_id);
    let mut project = load_project(&project_dir)?;
    if !project.draft || project.current_version != 0 {
        return fail(
            "EDIT_PLAN_NOT_DRAFT",
            format!(
                "项目 {project_id} 已经渲染过（当前 v{}）。要改内容请用 revise；要重出成片请新建项目。",
                project.current_version
            ),
        );
    }
    let intent = project.intent.clone();
    let version = render_new_version(
        &mut project,
        runner,
        &project_dir,
        "initial",
        &intent,
        false,
    )?;
    project.versions.push(version);
    project.current_version = 1;
    project.draft = false;
    project.updated_at = now_rfc3339();
    save_project(&project_dir, &project)?;
    Ok(json!({
        "ok": true,
        "projectId": project.project_id,
        "version": project.versions.last(),
        "planSummary": plan_summary(&project.plan),
    }))
}

fn render_new_version(
    project: &mut EditProject,
    runner: &dyn MediaRunner,
    project_dir: &Path,
    action: &str,
    instruction: &str,
    compare_full: bool,
) -> EditResult<VersionRecord> {
    ensure_project_dirs(project_dir)?;
    let plan = project.plan.clone();
    let materials = project.materials.clone();
    if plan.segments.is_empty() {
        return fail("EDIT_PLAN_EMPTY", "编辑计划里没有可渲染的段。");
    }
    let total = plan
        .segments
        .iter()
        .map(|s| s.duration_s)
        .sum::<f64>()
        .max(0.1);
    let started = Instant::now();
    let (music_bed, music_bed_ms) = ensure_music_bed(runner, project_dir, &plan, total)?;

    let previous: HashMap<String, String> = project
        .versions
        .last()
        .map(|v| {
            v.segments
                .iter()
                .map(|s| (s.id.clone(), s.spec_hash.clone()))
                .collect()
        })
        .unwrap_or_default();

    let mut renders: Vec<SegmentRender> = Vec::with_capacity(plan.segments.len());
    let mut timings: Vec<SegmentTiming> = Vec::with_capacity(plan.segments.len());
    for seg in &plan.segments {
        let material = materials.get(seg.material_index).ok_or_else(|| {
            EditError::new(
                "EDIT_MATERIAL_MISSING",
                format!(
                    "段 {} 引用了不存在的素材 #{}",
                    seg.id,
                    seg.material_index + 1
                ),
            )
        })?;
        let (local_srt, srt_content) = ensure_local_srt(project_dir, &plan, seg)?;
        let spec_hash = segment_spec_hash(
            &plan,
            seg,
            material,
            srt_content.as_deref(),
            music_bed.as_deref(),
        );
        let cache = project_dir
            .join("segments")
            .join(format!("{}.mp4", &spec_hash[..16]));
        let reused = cache.is_file() && std::fs::metadata(&cache).map(|m| m.len()).unwrap_or(0) > 0;
        let rendered_ms = if reused {
            0
        } else {
            let t0 = Instant::now();
            render_segment(
                runner,
                project_dir,
                &plan,
                seg,
                material,
                SegmentAudio {
                    local_srt: local_srt.as_deref(),
                    music_bed: music_bed.as_deref(),
                },
                &cache,
            )?;
            t0.elapsed().as_millis() as u64
        };
        let sha = sha256_of(&cache.to_string_lossy()).unwrap_or_default();
        let size = std::fs::metadata(&cache).map(|m| m.len()).unwrap_or(0);
        if size == 0 {
            return fail(
                "EDIT_OUTPUT_EMPTY",
                format!("段 {} 的产物为空：{}", seg.id, cache.display()),
            );
        }
        renders.push(SegmentRender {
            id: seg.id.clone(),
            spec_hash: spec_hash.clone(),
            file: cache.to_string_lossy().into_owned(),
            sha256: sha,
            duration_s: seg.duration_s,
            rendered_ms,
            reused,
        });
        timings.push(SegmentTiming {
            id: seg.id.clone(),
            ms: rendered_ms,
            reused,
        });
    }

    let version_no = project.versions.len() as u32 + 1;
    let output = project_dir
        .join("out")
        .join(format!("cut-v{version_no}.mp4"));
    let concat_ms = concat_segments(
        runner,
        &renders
            .iter()
            .map(|r| PathBuf::from(&r.file))
            .collect::<Vec<_>>(),
        &output,
    )?;
    let output_meta = probe_output(&output, runner)?;
    let bytes = std::fs::metadata(&output).map(|m| m.len()).unwrap_or(0);
    if bytes == 0 {
        return fail(
            "EDIT_OUTPUT_EMPTY",
            format!("拼接后的成片为空：{}", output.display()),
        );
    }
    let output_sha = sha256_of(&output.to_string_lossy()).unwrap_or_default();
    // 新版本的成片是**新路径**：登记进产物台账后，`turn-changeset` 的
    // `artifacts.list` 来源就能看到这一版（ts / size / sha256 均为真实值）。
    record_artifact("", &output.to_string_lossy(), GENERATED_KIND);

    // 「整条重渲」对照：只有在需要对比且不是首版时才跑。它是真实渲染，不是估算。
    let mut full_control_ms = None;
    let mut full_control_detail = None;
    let mut full_control_error = None;
    if compare_full && action != "initial" {
        match measure_full_render(
            runner,
            project_dir,
            &plan,
            &materials,
            music_bed.as_deref(),
            version_no,
        ) {
            Ok(stats) => {
                full_control_ms = Some(stats.total_ms);
                full_control_detail = Some(stats);
            }
            Err(e) => {
                full_control_error = Some(e.message);
            }
        }
    }

    let rendered_ms: u64 = timings.iter().map(|t| t.ms).sum();
    let total_ms = rendered_ms + music_bed_ms + concat_ms;
    let _ = started;
    let saved_ms = full_control_ms.map(|full| full as i64 - total_ms as i64);
    let saved_ratio = match (full_control_ms, total_ms) {
        (Some(full), total) if full > 0 => Some((full as f64 - total as f64) / full as f64),
        _ => None,
    };

    let changed_segments: Vec<String> = renders
        .iter()
        .filter(|r| {
            previous
                .get(&r.id)
                .map(|h| h != &r.spec_hash)
                .unwrap_or(true)
        })
        .map(|r| r.id.clone())
        .collect();
    let reused_segments: Vec<String> = renders
        .iter()
        .filter(|r| r.reused)
        .map(|r| r.id.clone())
        .collect();

    let render_count = renders.len();
    Ok(VersionRecord {
        version: version_no,
        created_at: now_rfc3339(),
        parent_version: project.versions.last().map(|v| v.version),
        action: action.to_string(),
        instruction: instruction.to_string(),
        plan,
        segments: renders,
        output: OutputRecord {
            path: output.to_string_lossy().into_owned(),
            bytes,
            duration_s: output_meta,
            sha256: output_sha,
        },
        render: RenderStats {
            mode: if action == "initial"
                || (timings.iter().all(|t| !t.reused) && changed_segments.len() == render_count)
            {
                "full".into()
            } else if timings.iter().all(|t| t.reused) {
                "reuse".into()
            } else {
                "segment".into()
            },
            segment_render_ms: timings,
            concat_ms,
            music_bed_ms,
            total_ms,
            full_control_ms,
            full_control_detail,
            full_control_error,
            saved_ms,
            saved_ratio,
        },
        changed_segments,
        reused_segments,
    })
}

fn measure_full_render(
    runner: &dyn MediaRunner,
    project_dir: &Path,
    plan: &EditPlan,
    materials: &[MaterialInfo],
    music_bed: Option<&Path>,
    version_no: u32,
) -> EditResult<FullControlStats> {
    let control_dir = project_dir.join("control").join(format!("v{version_no}"));
    if control_dir.exists() {
        let _ = std::fs::remove_dir_all(&control_dir);
    }
    std::fs::create_dir_all(&control_dir).map_err(|e| {
        EditError::new(
            "EDIT_IO_ERROR",
            format!("创建对照渲染目录失败 {}：{e}", control_dir.display()),
        )
    })?;
    let mut files = Vec::new();
    let mut timings = Vec::new();
    for seg in &plan.segments {
        let material = materials.get(seg.material_index).ok_or_else(|| {
            EditError::new(
                "EDIT_MATERIAL_MISSING",
                format!(
                    "段 {} 引用了不存在的素材 #{}",
                    seg.id,
                    seg.material_index + 1
                ),
            )
        })?;
        let (local_srt, _) = ensure_local_srt(project_dir, plan, seg)?;
        let target = control_dir.join(format!("{}.mp4", seg.id));
        let t0 = Instant::now();
        render_segment(
            runner,
            project_dir,
            plan,
            seg,
            material,
            SegmentAudio {
                local_srt: local_srt.as_deref(),
                music_bed,
            },
            &target,
        )?;
        let ms = t0.elapsed().as_millis() as u64;
        timings.push(SegmentTiming {
            id: seg.id.clone(),
            ms,
            reused: false,
        });
        files.push(target);
    }
    let control_output = control_dir.join("control.mp4");
    let concat_ms = concat_segments(runner, &files, &control_output)?;
    let total_ms = timings.iter().map(|t| t.ms).sum::<u64>() + concat_ms;
    let _ = std::fs::remove_dir_all(&control_dir);
    Ok(FullControlStats {
        segment_render_ms: timings,
        concat_ms,
        total_ms,
    })
}

fn segment_spec_hash(
    plan: &EditPlan,
    seg: &PlanSegment,
    material: &MaterialInfo,
    srt_content: Option<&str>,
    music_bed: Option<&Path>,
) -> String {
    let music = match music_bed {
        Some(bed) => format!(
            "{}|{:.3}|{:.3}|{:.3}",
            bed.to_string_lossy(),
            seg.timeline_start_s,
            seg.timeline_end_s,
            plan.music.volume.unwrap_or(DEFAULT_MUSIC_VOLUME)
        ),
        None => "none".to_string(),
    };
    let spec = format!(
        "v1|{}|{:.3}|{:.3}|{:.4}|{:.4}|{}x{}|{:.3}fps|crf{}|{}|{}|{}|{}|{}",
        material.path,
        seg.source_in_s,
        seg.source_out_s,
        seg.speed,
        seg.volume,
        plan.canvas.width,
        plan.canvas.height,
        plan.fps,
        plan.crf,
        plan.original_audio,
        srt_content.unwrap_or(""),
        music,
        seg.timeline_start_s,
        seg.timeline_end_s
    );
    short_hash(&spec)
}

struct SegmentAudio<'a> {
    local_srt: Option<&'a Path>,
    music_bed: Option<&'a Path>,
}

fn render_segment(
    runner: &dyn MediaRunner,
    project_dir: &Path,
    plan: &EditPlan,
    seg: &PlanSegment,
    material: &MaterialInfo,
    audio: SegmentAudio<'_>,
    output: &Path,
) -> EditResult<()> {
    let SegmentAudio {
        local_srt,
        music_bed,
    } = audio;
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            EditError::new(
                "EDIT_IO_ERROR",
                format!("创建分段目录失败 {}：{e}", parent.display()),
            )
        })?;
    }
    let (w, h) = (plan.canvas.width.max(2), plan.canvas.height.max(2));
    let in_s = seg.source_in_s.max(0.0);
    let out_s = seg.source_out_s.max(in_s + 0.05);
    let dur = seg.duration_s.max(0.05);
    let speed = seg.speed.clamp(0.5, 2.0);
    let mut video = format!(
        "[0:v]trim=start={in_s:.3}:end={out_s:.3},setpts=PTS-STARTPTS,scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2,setsar=1,fps={:.3},format=yuv420p",
        plan.fps
    );
    if (speed - 1.0).abs() > 0.001 {
        video.push_str(&format!(",setpts=PTS/{speed:.4}"));
    }
    if let Some(srt) = local_srt {
        video.push_str(&format!(
            ",subtitles=filename='{}'",
            escape_filter_path(srt)
        ));
    }
    video.push_str(",format=yuv420p[sv]");

    let mut chains = vec![video];
    let use_original = material.has_audio && plan.original_audio != "mute" && seg.volume > 0.0;
    if use_original {
        let mut chain = format!(
            "[0:a]atrim=start={in_s:.3}:end={out_s:.3},asetpts=PTS-STARTPTS,volume={:.4}",
            seg.volume
        );
        if (speed - 1.0).abs() > 0.001 {
            chain.push_str(&format!(",atempo={speed:.4}"));
        }
        chain.push_str(",aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=stereo[sa]");
        chains.push(chain);
    } else {
        chains.push(format!(
            "anullsrc=r=48000:cl=stereo,atrim=duration={dur:.3},asetpts=PTS-STARTPTS,aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=stereo[sa]"
        ));
    }
    let mut audio_out = "[sa]".to_string();
    if music_bed.is_some() {
        let vol = plan.music.volume.unwrap_or(DEFAULT_MUSIC_VOLUME);
        chains.push(format!(
            "[1:a]atrim=start={:.3}:end={:.3},asetpts=PTS-STARTPTS,volume={vol:.4},aformat=sample_fmts=fltp:sample_rates=48000:channel_layouts=stereo[ma]",
            seg.timeline_start_s, seg.timeline_end_s
        ));
        chains.push("[sa][ma]amix=inputs=2:duration=first:dropout_transition=0[aout]".to_string());
        audio_out = "[aout]".to_string();
    }
    let filter = chains.join(";");

    let mut args: Vec<String> = vec!["-y".into(), "-i".into(), material.path.clone()];
    if let Some(bed) = music_bed {
        args.push("-i".into());
        args.push(bed.to_string_lossy().into_owned());
    }
    args.push("-filter_complex".into());
    args.push(filter);
    args.push("-map".into());
    args.push("[sv]".into());
    args.push("-map".into());
    args.push(audio_out);
    args.push("-c:v".into());
    args.push("libx264".into());
    args.push("-preset".into());
    args.push("veryfast".into());
    args.push("-crf".into());
    args.push(format!("{}", plan.crf));
    args.push("-pix_fmt".into());
    args.push("yuv420p".into());
    args.push("-c:a".into());
    args.push("aac".into());
    args.push("-b:a".into());
    args.push("160k".into());
    args.push("-ar".into());
    args.push("48000".into());
    args.push("-ac".into());
    args.push("2".into());
    args.push("-movflags".into());
    args.push("+faststart".into());
    args.push("-t".into());
    args.push(format!("{dur:.3}"));
    args.push(output.to_string_lossy().into_owned());
    let _ = project_dir;
    let out = run_command(
        runner,
        "ffmpeg",
        &args,
        SEGMENT_TIMEOUT,
        "EDIT_SEGMENT_RENDER_FAILED",
    )?;
    if out.exit_code != 0 {
        return fail(
            "EDIT_SEGMENT_RENDER_FAILED",
            format!(
                "段 {} 渲染失败（exit {}）：{}",
                seg.id,
                out.exit_code,
                tail(&out.stderr, 900)
            ),
        );
    }
    let size = std::fs::metadata(output).map(|m| m.len()).unwrap_or(0);
    if size == 0 {
        return fail(
            "EDIT_OUTPUT_EMPTY",
            format!(
                "段 {} 渲染命令 exit 0，但产物为空：{}",
                seg.id,
                output.display()
            ),
        );
    }
    Ok(())
}

fn escape_filter_path(path: &Path) -> String {
    // Windows 盘符的冒号必须写成 `\:`：即使包在单引号里，ffmpeg 的滤镜选项解析器
    // 仍会把 `D:` 当成「选项名」而拒绝整条 filtergraph（实测报
    // `No option name near '/Downloads/...'`）。路径由本模块生成（无引号/换行），
    // 但仍按滤镜语法转义冒号、反斜杠与单引号。
    manifest_path_text(path)
        .replace('\\', "/")
        .replace(':', "\\:")
        .replace('\'', "\\'")
}

fn ensure_music_bed(
    runner: &dyn MediaRunner,
    project_dir: &Path,
    plan: &EditPlan,
    total: f64,
) -> EditResult<(Option<PathBuf>, u64)> {
    if plan.music.mode != "user" {
        return Ok((None, 0));
    }
    let Some(path) = plan.music.path.as_deref() else {
        return Ok((None, 0));
    };
    let key = short_hash(&format!(
        "{}|{}|{:.3}|48000|2",
        path,
        plan.music.looped.unwrap_or(true),
        total
    ));
    let bed = project_dir
        .join("music")
        .join(format!("bed-{}.wav", &key[..12]));
    if bed.is_file() && std::fs::metadata(&bed).map(|m| m.len()).unwrap_or(0) > 0 {
        return Ok((Some(bed), 0));
    }
    if let Some(parent) = bed.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            EditError::new(
                "EDIT_IO_ERROR",
                format!("创建配乐目录失败 {}：{e}", parent.display()),
            )
        })?;
    }
    let mut args: Vec<String> = vec!["-y".into()];
    if plan.music.looped.unwrap_or(true) {
        args.push("-stream_loop".into());
        args.push("-1".into());
    }
    args.push("-i".into());
    args.push(path.to_string());
    args.push("-t".into());
    args.push(format!("{total:.3}"));
    args.push("-vn".into());
    args.push("-c:a".into());
    args.push("pcm_s16le".into());
    args.push("-ar".into());
    args.push("48000".into());
    args.push("-ac".into());
    args.push("2".into());
    args.push(bed.to_string_lossy().into_owned());
    let t0 = Instant::now();
    let out = run_command(
        runner,
        "ffmpeg",
        &args,
        MUSIC_BED_TIMEOUT,
        "EDIT_MUSIC_BED_FAILED",
    )?;
    if out.exit_code != 0 {
        return fail(
            "EDIT_MUSIC_BED_FAILED",
            format!(
                "配乐铺底失败（exit {}）：{}",
                out.exit_code,
                tail(&out.stderr, 600)
            ),
        );
    }
    Ok((Some(bed), t0.elapsed().as_millis() as u64))
}

fn concat_segments(runner: &dyn MediaRunner, files: &[PathBuf], output: &Path) -> EditResult<u64> {
    if files.is_empty() {
        return fail("EDIT_PLAN_EMPTY", "没有可拼接的分段。");
    }
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent).map_err(|e| {
            EditError::new(
                "EDIT_IO_ERROR",
                format!("创建成片目录失败 {}：{e}", parent.display()),
            )
        })?;
    }
    let entries: Vec<ManifestEntry> = files
        .iter()
        .map(|p| ManifestEntry {
            path: p.clone(),
            duration: None,
        })
        .collect();
    let text = concat_manifest(&entries, false).map_err(|e| EditError::new(&e.code, e.message))?;
    let manifest = output
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(format!(
            "{}.concat-list.txt",
            output
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| "cut".into())
        ));
    std::fs::write(&manifest, text).map_err(|e| {
        EditError::new(
            "EDIT_IO_ERROR",
            format!("写拼接清单失败 {}：{e}", manifest.display()),
        )
    })?;
    let args = vec![
        "-y".into(),
        "-f".into(),
        "concat".into(),
        "-safe".into(),
        "0".into(),
        "-i".into(),
        manifest_path_text(&manifest),
        "-c".into(),
        "copy".into(),
        "-movflags".into(),
        "+faststart".into(),
        output.to_string_lossy().into_owned(),
    ];
    let t0 = Instant::now();
    let out = run_command(
        runner,
        "ffmpeg",
        &args,
        CONCAT_TIMEOUT,
        "EDIT_CONCAT_FAILED",
    )?;
    if out.exit_code != 0 {
        return fail(
            "EDIT_CONCAT_FAILED",
            format!(
                "拼接失败（exit {}）：{}",
                out.exit_code,
                tail(&out.stderr, 900)
            ),
        );
    }
    let size = std::fs::metadata(output).map(|m| m.len()).unwrap_or(0);
    if size == 0 {
        return fail(
            "EDIT_OUTPUT_EMPTY",
            format!("拼接命令 exit 0，但成片为空：{}", output.display()),
        );
    }
    Ok(t0.elapsed().as_millis() as u64)
}

fn probe_output(path: &Path, runner: &dyn MediaRunner) -> EditResult<Option<f64>> {
    let probe = probe_json(path, runner)?;
    Ok(probe
        .get("format")
        .and_then(|f| f.get("duration"))
        .and_then(Value::as_str)
        .and_then(|s| s.parse::<f64>().ok()))
}

fn run_command(
    runner: &dyn MediaRunner,
    program: &str,
    args: &[String],
    timeout: Duration,
    code: &str,
) -> EditResult<MediaOutput> {
    runner.run(program, args, timeout).map_err(|e| {
        let mapped = map_runner_err(e);
        match mapped {
            ToolResult::Error {
                message,
                code: mapped_code,
            } => {
                // 二进制缺失是环境问题，保留 MEDIA_BINARY_MISSING 让上层能区分；
                // 其余按本动作的 code 归一。
                if mapped_code == "MEDIA_BINARY_MISSING" || mapped_code == "MEDIA_TIMEOUT" {
                    EditError::new(&mapped_code, message)
                } else {
                    EditError::new(code, message)
                }
            }
            _ => EditError::new(code, "媒体命令执行失败"),
        }
    })
}

// ===========================================================================
// 段级修改
// ===========================================================================

fn revise_action(
    args: &HashMap<String, String>,
    workspace: &RootSet,
    runner: &dyn MediaRunner,
) -> EditResult<Value> {
    let project_id = required_project(args)?;
    let project_dir = edit_root(workspace).join(&project_id);
    let mut project = load_project(&project_dir)?;
    if project.versions.is_empty() {
        return fail(
            "EDIT_PLAN_NOT_RENDERED",
            "项目还没有成片（先 render 或 cut），没有可修改的版本。",
        );
    }
    let raw_segment = args
        .get("segment")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            EditError::new(
                "EDIT_SEGMENT_REQUIRED",
                "请用 `segment` 指出要改的段（seg-02 / 序号 2 / 时间码 0:12.5）。",
            )
        })?;
    let index = locate_segment(&project.plan, raw_segment)?;
    let before = project.plan.segments[index].clone();
    let segment_id = before.id.clone();
    let speed = optional_number(args, "speed")?;
    let start = optional_number(args, "start")?;
    let end = optional_number(args, "end")?;
    let duration = optional_number(args, "duration")?;
    let volume = optional_number(args, "volume")?;
    let position = optional_number(args, "position")?;
    let material_index = optional_number(args, "material_index")?;

    apply_patch(
        &mut project.plan,
        &project.materials,
        index,
        start,
        end,
        duration,
        speed,
        volume,
        material_index,
        position,
    )?;
    recompute_timeline(&mut project.plan);
    if project.plan.segments.is_empty() {
        return fail("EDIT_PLAN_EMPTY", "修改后计划里没有段。");
    }
    let after = project
        .plan
        .segments
        .iter()
        .find(|s| s.id == segment_id)
        .cloned()
        .unwrap_or_else(|| before.clone());

    let compare_full = args
        .get("compare_full")
        .map(|v| !matches!(v.trim(), "0" | "false" | "off" | "no"))
        .unwrap_or(true);
    let instruction = args
        .get("instruction")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| format!("修改 {}：{before:?} → {after:?}", raw_segment));
    let version = render_new_version(
        &mut project,
        runner,
        &project_dir,
        "revise",
        &instruction,
        compare_full,
    )?;
    project.versions.push(version);
    project.current_version = project.versions.len() as u32;
    project.updated_at = now_rfc3339();
    project.draft = false;
    save_project(&project_dir, &project)?;
    let last = project.versions.last().cloned();
    Ok(json!({
        "ok": true,
        "projectId": project.project_id,
        "version": last,
        "plan": project.plan,
        "planSummary": plan_summary(&project.plan),
        "instruction": instruction,
    }))
}

#[allow(clippy::too_many_arguments)]
fn apply_patch(
    plan: &mut EditPlan,
    materials: &[MaterialInfo],
    index: usize,
    start: Option<f64>,
    end: Option<f64>,
    duration: Option<f64>,
    speed: Option<f64>,
    volume: Option<f64>,
    material_index: Option<f64>,
    position: Option<f64>,
) -> EditResult<()> {
    if start.is_none()
        && end.is_none()
        && duration.is_none()
        && speed.is_none()
        && volume.is_none()
        && material_index.is_none()
        && position.is_none()
    {
        return fail(
            "EDIT_PATCH_EMPTY",
            "没有可应用的改动：请给 start/end/duration/speed/volume/material_index/position 之一。",
        );
    }
    if start.is_some() && end.is_some() && duration.is_some() {
        return fail(
            "EDIT_PATCH_CONFLICT",
            "start、end 与 duration 不能同时给：时长由源区间与 speed 决定，或由 duration 反推。",
        );
    }
    let fields_changed = start.is_some()
        || end.is_some()
        || duration.is_some()
        || speed.is_some()
        || volume.is_some()
        || material_index.is_some();
    let seg = &mut plan.segments[index];
    if !fields_changed {
        // 只换顺序：不碰段内容，直接重排后返回（拼接阶段会自然复用全部分段）。
        if let Some(pos) = position {
            let pos = pos.round() as usize;
            if pos == 0 || pos > plan.segments.len() {
                return fail(
                    "EDIT_INVALID_PARAMS",
                    format!("position 必须在 1–{}，实际：{pos}", plan.segments.len()),
                );
            }
            let item = plan.segments.remove(index);
            plan.segments.insert(pos - 1, item);
        }
        return Ok(());
    }
    let old_duration = seg.duration_s;
    let old_span = seg.source_out_s - seg.source_in_s;
    let new_speed = speed.unwrap_or(seg.speed);
    if !(0.5..=2.0).contains(&new_speed) {
        return fail(
            "EDIT_INVALID_PARAMS",
            format!("speed 必须在 0.5–2.0，实际：{new_speed}"),
        );
    }
    let target_material = match material_index {
        Some(v) if v >= 0.0 && (v as usize) < materials.len() => v as usize,
        Some(v) => {
            return fail(
                "EDIT_INVALID_PARAMS",
                format!(
                    "material_index 越界：{v}；共有 {} 份素材。",
                    materials.len()
                ),
            )
        }
        None => seg.material_index,
    };
    let material = &materials[target_material];
    let material_changed = target_material != seg.material_index;

    let mut new_in = start.unwrap_or(seg.source_in_s);
    let mut new_out = end.unwrap_or(seg.source_out_s);
    if material_changed {
        // 换素材时默认从新素材开头取同样长度的区间；显式 start/end/duration 优先。
        if start.is_none() {
            new_in = 0.0;
        }
        if end.is_none() && duration.is_none() {
            new_out = new_in + old_span;
        }
    }
    if let Some(d) = duration {
        if !(MIN_SEGMENT_SECONDS_TINY..=600.0).contains(&d) {
            return fail(
                "EDIT_INVALID_PARAMS",
                format!("duration 必须在 0.3–600s，实际：{d}"),
            );
        }
        new_out = new_in + d * new_speed;
    } else if speed.is_some() && start.is_none() && end.is_none() && !material_changed {
        new_out = new_in + old_span;
    }
    if end.is_some() && start.is_none() && duration.is_none() {
        // 只给 end：保持原持续时长（在源上向左挪）。
        new_in = new_out - old_duration * new_speed;
    }
    if start.is_some() && end.is_none() && duration.is_none() {
        // 只给 start：保持原源区间长度。
        new_out = new_in + old_span;
    }
    if new_in < 0.0 {
        new_in = 0.0;
    }
    if new_out > material.duration_s + 0.05 {
        return fail(
            "EDIT_PATCH_OUT_OF_RANGE",
            format!(
                "改动后的源区间 {:.3}–{:.3}s 超出素材时长 {:.3}s",
                new_in, new_out, material.duration_s
            ),
        );
    }
    if new_out - new_in < MIN_SEGMENT_SECONDS_TINY {
        return fail(
            "EDIT_PATCH_OUT_OF_RANGE",
            format!(
                "改动后的源区间只有 {:.3}s（至少 {:.1}s）",
                new_out - new_in,
                MIN_SEGMENT_SECONDS_TINY
            ),
        );
    }
    let new_duration = (new_out - new_in) / new_speed;
    if !(MIN_SEGMENT_SECONDS_TINY..=600.0).contains(&new_duration) {
        return fail(
            "EDIT_PATCH_OUT_OF_RANGE",
            format!("改动后的段时长 {new_duration:.3}s 不可用"),
        );
    }
    if let Some(v) = volume {
        if !(0.0..=2.0).contains(&v) {
            return fail(
                "EDIT_INVALID_PARAMS",
                format!("volume 必须在 0–2，实际：{v}"),
            );
        }
        seg.volume = v;
    }
    seg.material_index = target_material;
    seg.source = material.path.clone();
    seg.source_in_s = (new_in * 1000.0).round() / 1000.0;
    seg.source_out_s = (new_out * 1000.0).round() / 1000.0;
    seg.duration_s = (new_duration * 1000.0).round() / 1000.0;
    seg.speed = new_speed;
    seg.rationale = format!(
        "{}；段级修改：源 {:.2}–{:.2}s，速度 {:.2}×",
        seg.rationale, seg.source_in_s, seg.source_out_s, seg.speed
    );
    if let Some(pos) = position {
        let pos = pos.round() as usize;
        if pos == 0 || pos > plan.segments.len() {
            return fail(
                "EDIT_INVALID_PARAMS",
                format!("position 必须在 1–{}，实际：{pos}", plan.segments.len()),
            );
        }
        let item = plan.segments.remove(index);
        plan.segments.insert(pos - 1, item);
    }
    Ok(())
}

fn locate_segment(plan: &EditPlan, raw: &str) -> EditResult<usize> {
    let raw = raw.trim();
    for (i, seg) in plan.segments.iter().enumerate() {
        if seg.id.eq_ignore_ascii_case(raw) {
            return Ok(i);
        }
    }
    if let Ok(n) = raw.parse::<usize>() {
        if n >= 1 && n <= plan.segments.len() {
            return Ok(n - 1);
        }
    }
    if let Some(seconds) = parse_timecode(raw) {
        for (i, seg) in plan.segments.iter().enumerate() {
            if seconds >= seg.timeline_start_s - 0.001 && seconds < seg.timeline_end_s + 0.001 {
                return Ok(i);
            }
        }
        return fail(
            "EDIT_SEGMENT_NOT_FOUND",
            format!(
                "时间码 {seconds:.2}s 不在任何段内（成片总长 {:.2}s）",
                plan.actual_duration_s
            ),
        );
    }
    fail(
        "EDIT_SEGMENT_NOT_FOUND",
        format!(
            "找不到段「{raw}」；可用 seg-01…seg-{:02}、序号 1–{}，或时间码 0:12.5。",
            plan.segments.len(),
            plan.segments.len()
        ),
    )
}

fn parse_timecode(raw: &str) -> Option<f64> {
    let raw = raw.trim().trim_end_matches('s');
    if raw.contains(':') {
        let parts: Vec<&str> = raw.split(':').collect();
        if parts.len() == 3 {
            let h = parts[0].parse::<f64>().ok()?;
            let m = parts[1].parse::<f64>().ok()?;
            let s = parts[2].parse::<f64>().ok()?;
            return Some(h * 3600.0 + m * 60.0 + s);
        }
        if parts.len() == 2 {
            let m = parts[0].parse::<f64>().ok()?;
            let s = parts[1].parse::<f64>().ok()?;
            return Some(m * 60.0 + s);
        }
        return None;
    }
    raw.parse::<f64>().ok()
}

// ===========================================================================
// 回退
// ===========================================================================

fn rollback_action(
    args: &HashMap<String, String>,
    workspace: &RootSet,
    runner: &dyn MediaRunner,
) -> EditResult<Value> {
    let project_id = required_project(args)?;
    let version = number_arg(args, "version")?.ok_or_else(|| {
        EditError::new(
            "EDIT_INVALID_PARAMS",
            "rollback 需要 `version`（要回退到哪一版）。",
        )
    })?;
    let target = version.round() as u32;
    let project_dir = edit_root(workspace).join(&project_id);
    let mut project = load_project(&project_dir)?;
    let target_version = project
        .versions
        .iter()
        .find(|v| v.version == target)
        .cloned()
        .ok_or_else(|| {
            EditError::new(
                "EDIT_VERSION_NOT_FOUND",
                format!(
                    "版本 v{target} 不存在；当前有 v1–v{}。",
                    project.current_version
                ),
            )
        })?;
    if target == project.current_version {
        return fail(
            "EDIT_VERSION_CURRENT",
            format!("v{target} 就是当前版本，无需回退。"),
        );
    }
    let plan = target_version.plan.clone();
    project.plan = plan;
    recompute_timeline(&mut project.plan);
    let version = render_new_version(
        &mut project,
        runner,
        &project_dir,
        "rollback",
        &format!("回退到 v{target}"),
        false,
    )?;
    project.versions.push(version);
    project.current_version = project.versions.len() as u32;
    project.updated_at = now_rfc3339();
    save_project(&project_dir, &project)?;
    Ok(json!({
        "ok": true,
        "projectId": project.project_id,
        "version": project.versions.last(),
        "plan": project.plan,
        "planSummary": plan_summary(&project.plan),
    }))
}

// ===========================================================================
// 状态查询（工具动作 + RPC 共用）
// ===========================================================================

fn state_action(args: &HashMap<String, String>, workspace: &RootSet) -> EditResult<Value> {
    let project_id = args
        .get("project")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let session = args
        .get("session")
        .or_else(|| args.get("session_key"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(current_session_opt);
    let project = find_project(workspace, project_id.as_deref(), session.as_deref())?;
    Ok(json!({
        "ok": true,
        "project": project,
        "capabilities": capabilities_json(),
    }))
}

/// RPC 入口：按 projectId 或 sessionKey 返回项目状态。
pub fn rpc_state(
    project_id: Option<&str>,
    session_key: Option<&str>,
    workspace: &RootSet,
) -> Value {
    match find_project(workspace, project_id, session_key) {
        Ok(project) => json!({
            "ok": true,
            "project": project.as_ref().map(project_json),
            "capabilities": capabilities_json(),
        }),
        Err(e) => json!({ "ok": false, "error": e.message, "code": e.code }),
    }
}

/// RPC 入口：回退到指定版本（同步执行；只做 `concat -c copy` 或缺失段的重渲）。
pub fn rpc_rollback(
    project_id: &str,
    version: u32,
    workspace: &RootSet,
    runner: &dyn MediaRunner,
) -> Value {
    let project_dir = edit_root(workspace).join(project_id);
    match rollback_to(&project_dir, runner, project_id, version) {
        Ok(project) => json!({
            "ok": true,
            "project": project_json(&project),
        }),
        Err(e) => json!({ "ok": false, "error": e.message, "code": e.code }),
    }
}

fn rollback_to(
    project_dir: &Path,
    runner: &dyn MediaRunner,
    project_id: &str,
    target: u32,
) -> EditResult<EditProject> {
    let mut project = load_project(project_dir)?;
    let target_version = project
        .versions
        .iter()
        .find(|v| v.version == target)
        .cloned()
        .ok_or_else(|| {
            EditError::new(
                "EDIT_VERSION_NOT_FOUND",
                format!(
                    "版本 v{target} 不存在；当前有 v1–v{}。",
                    project.current_version
                ),
            )
        })?;
    if target == project.current_version {
        return fail(
            "EDIT_VERSION_CURRENT",
            format!("v{target} 就是当前版本，无需回退。"),
        );
    }
    project.plan = target_version.plan.clone();
    recompute_timeline(&mut project.plan);
    let version = render_new_version(
        &mut project,
        runner,
        project_dir,
        "rollback",
        &format!("回退到 v{target}（项目 {project_id}）"),
        false,
    )?;
    project.versions.push(version);
    project.current_version = project.versions.len() as u32;
    project.updated_at = now_rfc3339();
    save_project(project_dir, &project)?;
    Ok(project)
}

fn project_json(project: &EditProject) -> Value {
    let mut value = serde_json::to_value(project).unwrap_or(json!({}));
    if let Some(versions) = value.get_mut("versions").and_then(Value::as_array_mut) {
        for version in versions {
            if let Some(output) = version.get_mut("output") {
                let path = output.get("path").and_then(Value::as_str).unwrap_or("");
                let present = !path.is_empty() && Path::new(path).is_file();
                if let Some(obj) = output.as_object_mut() {
                    obj.insert("present".into(), Value::Bool(present));
                }
            }
        }
    }
    value
}

// ===========================================================================
// 项目读写
// ===========================================================================

fn primary_dir(workspace: &RootSet) -> PathBuf {
    let primary = workspace.primary();
    std::fs::canonicalize(primary).unwrap_or_else(|_| primary.to_path_buf())
}

fn edit_root(workspace: &RootSet) -> PathBuf {
    primary_dir(workspace).join(EDIT_ROOT)
}

fn ensure_project_dirs(dir: &Path) -> EditResult<()> {
    for sub in ["segments", "subs", "music", "out"] {
        std::fs::create_dir_all(dir.join(sub)).map_err(|e| {
            EditError::new(
                "EDIT_IO_ERROR",
                format!("创建剪辑目录失败 {}：{e}", dir.join(sub).display()),
            )
        })?;
    }
    Ok(())
}

fn save_project(dir: &Path, project: &EditProject) -> EditResult<()> {
    let raw = serde_json::to_string_pretty(project)
        .map_err(|e| EditError::new("EDIT_IO_ERROR", format!("序列化项目失败：{e}")))?;
    crate::persistence::write_json_atomic(&dir.join("project.json"), &raw).map_err(|e| {
        EditError::new(
            "EDIT_IO_ERROR",
            format!("写项目文件失败 {}：{e}", dir.join("project.json").display()),
        )
    })
}

fn load_project(dir: &Path) -> EditResult<EditProject> {
    let path = dir.join("project.json");
    let raw = std::fs::read_to_string(&path).map_err(|e| {
        EditError::new(
            "EDIT_PROJECT_NOT_FOUND",
            format!("读不到剪辑项目 {}：{e}", path.display()),
        )
    })?;
    serde_json::from_str::<EditProject>(&raw).map_err(|e| {
        EditError::new(
            "EDIT_PROJECT_CORRUPT",
            format!("剪辑项目 JSON 损坏 {}：{e}", path.display()),
        )
    })
}

fn find_project(
    workspace: &RootSet,
    project_id: Option<&str>,
    session_key: Option<&str>,
) -> EditResult<Option<EditProject>> {
    if let Some(id) = project_id {
        validate_project_id(id)?;
        let dir = edit_root(workspace).join(id);
        return load_project(&dir).map(Some);
    }
    let root = edit_root(workspace);
    let Ok(rd) = std::fs::read_dir(&root) else {
        return Ok(None);
    };
    let mut best: Option<EditProject> = None;
    for entry in rd.flatten() {
        let path = entry.path().join("project.json");
        if !path.is_file() {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(project) = serde_json::from_str::<EditProject>(&raw) else {
            continue;
        };
        if let Some(session) = session_key {
            if !session.is_empty() && project.session_key != session {
                continue;
            }
        }
        let newer = best
            .as_ref()
            .map(|b| project.updated_at > b.updated_at)
            .unwrap_or(true);
        if newer {
            best = Some(project);
        }
    }
    Ok(best)
}

fn validate_project_id(id: &str) -> EditResult<()> {
    let ok = !id.is_empty()
        && id.len() <= 80
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    if ok {
        Ok(())
    } else {
        fail(
            "EDIT_INVALID_PARAMS",
            format!("project id 只允许字母/数字/._-（≤80 字符），实际：{id}"),
        )
    }
}

fn new_project_id() -> String {
    format!(
        "edit-{}-{}",
        chrono::Utc::now().format("%Y%m%d-%H%M%S"),
        &uuid::Uuid::new_v4().simple().to_string()[..6]
    )
}

fn required_project(args: &HashMap<String, String>) -> EditResult<String> {
    let id = args
        .get("project")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            EditError::new(
                "EDIT_INVALID_PARAMS",
                "缺少 `project`：先用 plan/cut 得到 projectId，再把它带回来。",
            )
        })?;
    validate_project_id(&id)?;
    Ok(id)
}

// ===========================================================================
// 参数
// ===========================================================================

fn number_arg(args: &HashMap<String, String>, key: &str) -> EditResult<Option<f64>> {
    match args.get(key).map(|s| s.trim()).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(raw) => raw.parse::<f64>().map(Some).map_err(|_| {
            EditError::new(
                "EDIT_INVALID_PARAMS",
                format!("参数 `{key}` 必须是数字，实际：{raw}"),
            )
        }),
    }
}

fn optional_number(args: &HashMap<String, String>, key: &str) -> EditResult<Option<f64>> {
    number_arg(args, key)
}

fn bool_arg(args: &HashMap<String, String>, key: &str) -> bool {
    args.get(key)
        .map(|v| matches!(v.trim(), "1" | "true" | "on" | "yes"))
        .unwrap_or(false)
}

fn current_session(args: &HashMap<String, String>) -> String {
    args.get("session")
        .or_else(|| args.get("session_key"))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .or_else(current_session_opt)
        .unwrap_or_default()
}

fn current_session_opt() -> Option<String> {
    crate::usage::SESSION
        .try_with(|s| s.to_string())
        .ok()
        .filter(|s| !s.is_empty())
}

// ===========================================================================
// 字幕
// ===========================================================================

#[derive(Debug, Clone)]
struct Cue {
    start: f64,
    end: f64,
    text: String,
}

fn parse_srt(raw: &str) -> EditResult<Vec<Cue>> {
    let mut cues = Vec::new();
    for (block_index, block) in raw.replace("\r\n", "\n").split("\n\n").enumerate() {
        let block = block.trim();
        if block.is_empty() {
            continue;
        }
        let lines: Vec<&str> = block.lines().collect();
        let time_line = lines
            .iter()
            .position(|l| l.contains("-->"))
            .ok_or_else(|| {
                EditError::new(
                    "EDIT_SUBTITLE_INVALID",
                    format!("SRT 第 {} 块没有时间行（-->）", block_index + 1),
                )
            })?;
        let (start_raw, end_raw) = lines[time_line].split_once("-->").ok_or_else(|| {
            EditError::new(
                "EDIT_SUBTITLE_INVALID",
                format!("SRT 第 {} 块时间行格式错误", block_index + 1),
            )
        })?;
        let start = parse_srt_time(start_raw.trim()).ok_or_else(|| {
            EditError::new(
                "EDIT_SUBTITLE_INVALID",
                format!(
                    "SRT 第 {} 块开始时间无法解析：{}",
                    block_index + 1,
                    start_raw.trim()
                ),
            )
        })?;
        let end = parse_srt_time(end_raw.trim()).ok_or_else(|| {
            EditError::new(
                "EDIT_SUBTITLE_INVALID",
                format!(
                    "SRT 第 {} 块结束时间无法解析：{}",
                    block_index + 1,
                    end_raw.trim()
                ),
            )
        })?;
        if end <= start {
            return fail(
                "EDIT_SUBTITLE_INVALID",
                format!("SRT 第 {} 块结束时间不晚于开始时间", block_index + 1),
            );
        }
        let text = lines[time_line + 1..].join("\n").trim().to_string();
        if text.is_empty() {
            continue;
        }
        cues.push(Cue { start, end, text });
    }
    if cues.is_empty() {
        return fail(
            "EDIT_SUBTITLE_INVALID",
            "SRT 里没有有效字幕条目（检查空块或时间格式）。",
        );
    }
    Ok(cues)
}

fn parse_srt_time(raw: &str) -> Option<f64> {
    let raw = raw.replace(',', ".");
    let parts: Vec<&str> = raw.split(':').collect();
    if parts.len() != 3 {
        return None;
    }
    let h = parts[0].parse::<f64>().ok()?;
    let m = parts[1].parse::<f64>().ok()?;
    let s = parts[2].parse::<f64>().ok()?;
    Some(h * 3600.0 + m * 60.0 + s)
}

fn ensure_local_srt(
    project_dir: &Path,
    plan: &EditPlan,
    seg: &PlanSegment,
) -> EditResult<(Option<PathBuf>, Option<String>)> {
    if plan.subtitles.mode != "srt" {
        return Ok((None, None));
    }
    let Some(path) = plan.subtitles.path.as_deref() else {
        return Ok((None, None));
    };
    let raw = std::fs::read_to_string(path).map_err(|e| {
        EditError::new(
            "EDIT_SUBTITLE_INVALID",
            format!("读不到字幕文件 {path}：{e}"),
        )
    })?;
    let cues = parse_srt(&raw)?;
    let content = local_srt(&cues, seg.timeline_start_s, seg.duration_s);
    let Some(content) = content else {
        return Ok((None, None));
    };
    let key = short_hash(&content);
    let dir = project_dir.join("subs");
    std::fs::create_dir_all(&dir).map_err(|e| {
        EditError::new(
            "EDIT_IO_ERROR",
            format!("创建字幕目录失败 {}：{e}", dir.display()),
        )
    })?;
    let file = dir.join(format!("{}.srt", &key[..12]));
    if !file.is_file() {
        std::fs::write(&file, &content).map_err(|e| {
            EditError::new(
                "EDIT_IO_ERROR",
                format!("写分段字幕失败 {}：{e}", file.display()),
            )
        })?;
    }
    Ok((Some(file), Some(content)))
}

fn local_srt(cues: &[Cue], offset: f64, duration: f64) -> Option<String> {
    let mut out = String::new();
    let mut index = 1;
    for cue in cues {
        let start = cue.start.max(offset);
        let end = cue.end.min(offset + duration);
        if end - start < 0.05 {
            continue;
        }
        out.push_str(&format!(
            "{index}\n{} --> {}\n{}\n\n",
            format_srt_time(start - offset),
            format_srt_time(end - offset),
            cue.text
        ));
        index += 1;
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

fn format_srt_time(seconds: f64) -> String {
    let total_ms = (seconds.max(0.0) * 1000.0).round() as u64;
    let h = total_ms / 3_600_000;
    let m = (total_ms / 60_000) % 60;
    let s = (total_ms / 1000) % 60;
    let ms = total_ms % 1000;
    format!("{h:02}:{m:02}:{s:02},{ms:03}")
}

// ===========================================================================
// 小工具
// ===========================================================================

fn short_hash(raw: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(raw.as_bytes());
    let digest = hasher.finalize();
    let hex = format!("{digest:x}");
    hex[..32.min(hex.len())].to_string()
}

fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339()
}

fn tail(s: &str, max_chars: usize) -> String {
    let n = s.chars().count();
    if n <= max_chars {
        return s.trim().to_string();
    }
    let skip = n - max_chars;
    format!("…{}", s.chars().skip(skip).collect::<String>().trim())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::registry::ToolExecutor;
    use crate::tools::media::MediaTool;

    fn args_of(pairs: &[(&str, &str)]) -> HashMap<String, String> {
        pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    }

    fn material(name: &str, duration: f64, cuts: &[f64]) -> MaterialInfo {
        MaterialInfo {
            path: name.to_string(),
            name: name.to_string(),
            duration_s: duration,
            width: 640,
            height: 360,
            fps: Some(24.0),
            video_codec: "h264".into(),
            has_audio: true,
            audio_streams: 1,
            audio_codec: Some("aac".into()),
            shots: ShotAnalysis {
                state: "detected".into(),
                cuts_s: cuts.to_vec(),
                shot_count: cuts.len() + 1,
                method: "test".into(),
                note: String::new(),
            },
            speech: CapabilityState {
                state: "undetected".into(),
                method: "none".into(),
                reason: "test".into(),
            },
        }
    }

    #[test]
    fn intent_duration_parsing_is_deterministic() {
        assert_eq!(
            parse_target_from_intent("把这段口播剪成 60 秒精华"),
            Some(60.0)
        );
        assert_eq!(parse_target_from_intent("剪成 90s"), Some(90.0));
        assert_eq!(parse_target_from_intent("做成两分钟"), Some(120.0));
        assert_eq!(parse_target_from_intent("压缩到 1.5 分钟"), Some(90.0));
        assert_eq!(parse_target_from_intent("随便剪"), None);
    }

    #[test]
    fn build_plan_uses_shot_boundaries_and_hits_target() {
        let materials = vec![
            material("a.mp4", 20.0, &[7.0, 14.0]),
            material("b.mp4", 20.0, &[6.0, 13.0]),
            material("c.mp4", 20.0, &[5.0, 15.0]),
        ];
        let plan = build_plan(
            &materials,
            "剪成 60 秒精华",
            60.0,
            Canvas {
                width: 640,
                height: 360,
            },
            24.0,
            23,
            OverlayOptions {
                subtitles: OverlaySource {
                    mode: "none".into(),
                    path: None,
                    volume: None,
                    looped: None,
                    note: String::new(),
                },
                music: OverlaySource {
                    mode: "none".into(),
                    path: None,
                    volume: None,
                    looped: None,
                    note: String::new(),
                },
                mute_original: false,
            },
        )
        .expect("计划应成功");
        assert!(!plan.segments.is_empty());
        assert!(
            (plan.actual_duration_s - 60.0).abs() < 0.2,
            "实际时长应接近目标：{}",
            plan.actual_duration_s
        );
        // 轮转编排：前三段的素材索引应各不相同。
        let first_three: Vec<usize> = plan
            .segments
            .iter()
            .take(3)
            .map(|s| s.material_index)
            .collect();
        assert_eq!(
            first_three,
            vec![0, 1, 2],
            "应按素材轮转编排：{first_three:?}"
        );
        // 每段都应落在某个镜头边界内，而不是凭空生成。
        for seg in &plan.segments {
            let m = &materials[seg.material_index];
            let shots = shots_of(m);
            let inside = shots
                .iter()
                .any(|(a, b)| seg.source_in_s >= *a - 0.01 && seg.source_out_s <= *b + 0.01);
            assert!(
                inside,
                "段 {} 不在镜头边界内：{}–{}",
                seg.id, seg.source_in_s, seg.source_out_s
            );
        }
    }

    #[test]
    fn local_srt_clips_and_shifts_cues() {
        let cues = vec![
            Cue {
                start: 0.0,
                end: 2.0,
                text: "one".into(),
            },
            Cue {
                start: 2.0,
                end: 5.0,
                text: "two".into(),
            },
            Cue {
                start: 9.0,
                end: 11.0,
                text: "three".into(),
            },
        ];
        let out = local_srt(&cues, 2.0, 3.0).expect("应有段内字幕");
        assert_eq!(out, "1\n00:00:00,000 --> 00:00:03,000\ntwo\n\n");
        assert!(out.contains("two"), "{out}");
        assert!(!out.contains("one"), "段外字幕不应出现：{out}");
        assert!(!out.contains("three"), "段外字幕不应出现：{out}");
    }

    #[test]
    fn patch_rejects_out_of_range_source_range() {
        let materials = vec![material("a.mp4", 10.0, &[])];
        let mut plan = build_plan(
            &materials,
            "剪 5 秒",
            5.0,
            Canvas {
                width: 640,
                height: 360,
            },
            24.0,
            23,
            OverlayOptions {
                subtitles: OverlaySource {
                    mode: "none".into(),
                    path: None,
                    volume: None,
                    looped: None,
                    note: String::new(),
                },
                music: OverlaySource {
                    mode: "none".into(),
                    path: None,
                    volume: None,
                    looped: None,
                    note: String::new(),
                },
                mute_original: false,
            },
        )
        .unwrap();
        let error = apply_patch(
            &mut plan,
            &materials,
            0,
            Some(9.0),
            None,
            None,
            None,
            None,
            None,
            None,
        )
        .expect_err("超出素材时长必须拒绝");
        assert_eq!(error.code, "EDIT_PATCH_OUT_OF_RANGE", "{error:?}");
    }

    /// 真实 ffmpeg 端到端 demo（默认忽略：CI/他机未必装 ffmpeg）。
    ///
    /// 运行：
    /// `$env:CARGO_TARGET_DIR='target-media-edit'; cargo test -p marguerite-core --lib real_ffmpeg_cut_revise_and_rollback_end_to_end -- --ignored --nocapture`
    ///
    /// 产物刻意保留：交付证据需要可直接打开的真实路径。
    #[tokio::test]
    #[ignore = "需要本机 ffmpeg；用 --ignored 显式运行"]
    async fn real_ffmpeg_cut_revise_and_rollback_end_to_end() {
        use crate::proc::SilentCommand;
        use std::process::Command;

        let demo_root = std::env::var("MARGUERITE_MEDIA_EDIT_DEMO_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                std::env::temp_dir().join(format!("marg_media_edit_demo_{}", std::process::id()))
            });
        let workspace_dir = demo_root.join("workspace");
        let _ = std::fs::remove_dir_all(&workspace_dir);
        std::fs::create_dir_all(workspace_dir.join("subs")).unwrap();
        std::fs::create_dir_all(workspace_dir.join("audio")).unwrap();

        fn gen(args: &[&str]) {
            let out = Command::new("ffmpeg")
                .silent()
                .args(args)
                .output()
                .expect("启动 ffmpeg 生成素材");
            assert!(
                out.status.success(),
                "生成素材失败：{:?}",
                String::from_utf8_lossy(&out.stderr)
            );
        }

        // 三段素材：每段 20s，由 3 个不同画面组成（给场景检测真实切点）。
        for (index, (name, scenes, freq)) in [
            ("clip-a.mp4", ["red", "testsrc", "blue"], "440"),
            ("clip-b.mp4", ["green", "testsrc2", "yellow"], "523"),
            ("clip-c.mp4", ["magenta", "smptebars", "cyan"], "659"),
        ]
        .iter()
        .enumerate()
        {
            let out = workspace_dir.join(*name);
            let out_s = out.to_string_lossy().into_owned();
            let mut cmd = Command::new("ffmpeg");
            cmd.silent();
            cmd.args(["-y"]);
            for (i, scene) in scenes.iter().enumerate() {
                let duration = if i == 2 { "6" } else { "7" };
                if matches!(*scene, "testsrc" | "testsrc2" | "smptebars") {
                    let spec = format!("{scene}=size=640x360:rate=24:duration={duration}");
                    cmd.args(["-f", "lavfi", "-i", spec.as_str()]);
                } else {
                    let spec = format!("color=c={scene}:s=640x360:d={duration}:r=24");
                    cmd.args(["-f", "lavfi", "-i", spec.as_str()]);
                }
            }
            let sine = format!("sine=frequency={freq}:duration=20");
            cmd.args(["-f", "lavfi", "-i", sine.as_str()]);
            cmd.args([
                "-filter_complex",
                "[0:v]format=yuv420p[v0];[1:v]format=yuv420p[v1];[2:v]format=yuv420p[v2];[v0][v1][v2]concat=n=3:v=1:a=0[v]",
                "-map",
                "[v]",
                "-map",
                "3:a",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-crf",
                "23",
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-shortest",
                "-movflags",
                "+faststart",
                &out_s,
            ]);
            let out = cmd.output().expect("生成素材");
            assert!(
                out.status.success(),
                "素材 {} 生成失败：{:?}",
                index,
                String::from_utf8_lossy(&out.stderr)
            );
        }

        // 用户提供的 SRT（20 条 3 秒字幕覆盖 60 秒）。
        let mut srt = String::new();
        for i in 0..20 {
            let start = i as f64 * 3.0;
            let end = start + 2.5;
            srt.push_str(&format!(
                "{}\n{} --> {}\nDemo subtitle {:02}\n\n",
                i + 1,
                format_srt_time(start),
                format_srt_time(end),
                i + 1
            ));
        }
        std::fs::write(workspace_dir.join("subs/demo.srt"), srt).unwrap();

        // 用户指定配乐（5 秒，循环铺底）。
        gen(&[
            "-y",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=220:duration=5",
            "-c:a",
            "pcm_s16le",
            "-ar",
            "48000",
            "-ac",
            "2",
            workspace_dir
                .join("audio/music.wav")
                .to_string_lossy()
                .as_ref(),
        ]);

        let tool = MediaTool::with_system_runner(workspace_dir.clone());
        let cut = tool
            .execute(&args_of(&[
                ("action", "cut"),
                ("project", "demo-cut"),
                ("session", "web.demo-media-edit"),
                ("inputs", "[\"clip-a.mp4\",\"clip-b.mp4\",\"clip-c.mp4\"]"),
                ("intent", "把这三段素材剪成 60 秒精华"),
                ("target_duration", "60"),
                ("subtitles", "subs/demo.srt"),
                ("music", "audio/music.wav"),
                ("music_volume", "0.25"),
                ("width", "640"),
                ("height", "360"),
                ("fps", "24"),
                ("crf", "23"),
            ]))
            .await
            .unwrap();
        let cut_data = cut.data().unwrap_or_else(|| panic!("cut 失败：{cut:?}"));
        let cut_json: Value = serde_json::from_str(cut_data).expect("cut 返回 JSON");
        println!(
            "CUT_OK {}",
            serde_json::to_string_pretty(&cut_json).unwrap()
        );
        let project_id = cut_json["projectId"].as_str().unwrap().to_string();
        let plan = cut_json["plan"].clone();
        let segments = plan["segments"].as_array().unwrap();
        assert_eq!(project_id, "demo-cut");
        assert!(segments.len() >= 3, "应至少从三份素材各取一段");
        let first_version = cut_json["version"].clone();
        assert_eq!(first_version["action"], "initial");
        assert_eq!(first_version["render"]["mode"], "full");
        let out1 = first_version["output"]["path"].as_str().unwrap();
        assert!(Path::new(out1).is_file(), "v1 成片应真实落盘：{out1}");
        assert!(first_version["output"]["bytes"].as_u64().unwrap() > 0);
        let dur1 = first_version["output"]["durationS"].as_f64().unwrap_or(0.0);
        assert!((dur1 - 60.0).abs() < 1.5, "v1 时长应接近 60s：{dur1}");

        // 段级修改：第 2 段源内起点后移 1s，时长不变（因此后续段的时间线不变，
        // 字幕/配乐切片也不需要重算 —— 这是「只重渲受影响区间」的最干净形态）。
        let seg2 = segments
            .iter()
            .find(|s| s["id"] == "seg-02")
            .expect("应有 seg-02");
        let old_in = seg2["sourceInS"].as_f64().unwrap();
        let new_start = old_in + 1.0;
        let revise = tool
            .execute(&args_of(&[
                ("action", "revise"),
                ("project", &project_id),
                ("segment", "seg-02"),
                ("start", &format!("{new_start}")),
                ("instruction", "第 2 段换成更靠后的同长度镜头"),
                ("compare_full", "1"),
            ]))
            .await
            .unwrap();
        let revise_data = revise
            .data()
            .unwrap_or_else(|| panic!("revise 失败：{revise:?}"));
        let revise_json: Value = serde_json::from_str(revise_data).expect("revise 返回 JSON");
        println!(
            "REVISE_OK {}",
            serde_json::to_string_pretty(&revise_json).unwrap()
        );
        let v2 = revise_json["version"].clone();
        assert_eq!(v2["action"], "revise");
        assert_eq!(
            v2["changedSegments"].as_array().unwrap().len(),
            1,
            "同长度改源区间只应改一段：{}",
            v2["changedSegments"]
        );
        let v2_total = v2["render"]["totalMs"].as_u64().unwrap_or(0);
        let v2_full = v2["render"]["fullControlMs"].as_u64().unwrap_or(0);
        assert!(v2_full > 0, "整条重渲对照必须是实测值");
        assert!(
            v2_total < v2_full,
            "段级重渲应快于整条重渲：segment={v2_total}ms full={v2_full}ms"
        );
        let out2 = v2["output"]["path"].as_str().unwrap();
        assert!(Path::new(out2).is_file(), "v2 成片应真实落盘：{out2}");

        // 回退到 v1：必须是新版本（版本链保留），且也真实产出文件。
        let rollback = tool
            .execute(&args_of(&[
                ("action", "rollback"),
                ("project", &project_id),
                ("version", "1"),
            ]))
            .await
            .unwrap();
        let rollback_data = rollback
            .data()
            .unwrap_or_else(|| panic!("rollback 失败：{rollback:?}"));
        let rollback_json: Value = serde_json::from_str(rollback_data).expect("rollback 返回 JSON");
        println!(
            "ROLLBACK_OK {}",
            serde_json::to_string_pretty(&rollback_json).unwrap()
        );
        let v3 = rollback_json["version"].clone();
        assert_eq!(v3["version"], 3);
        assert_eq!(v3["action"], "rollback");
        let out3 = v3["output"]["path"].as_str().unwrap();
        assert!(Path::new(out3).is_file(), "回退版成片应真实落盘：{out3}");

        println!("DEMO_ROOT={}", demo_root.display());
        println!(
            "PROJECT_JSON={}",
            demo_root
                .join("workspace/.marguerite/media-edit/demo-cut/project.json")
                .display()
        );
        println!("V1={out1}");
        println!("V2={out2}");
        println!("V3={out3}");
    }
}
