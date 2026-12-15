//! 三条代码生视频链路的**真实**端到端取证（默认 `#[ignore]`）。
//!
//! 为什么值得单独一个集成测试：`web_video` / `code_video` / `manim_video` 的模块单测
//! 只能断言 HTML 组装、帧文件名、参数校验这些**纯函数**，无法证明「真的会出片」。
//! 本文件让三条链路各真渲染一次 mp4，并用 **ffprobe 独立读回**容器信息
//! （编码 / 分辨率 / 帧数 / 时长），而不是只信工具自己的返回值。
//!
//! 运行方式（三条全跑）：
//! ```text
//! cargo test -p marguerite-core --test animation_pipelines_e2e -- --ignored --nocapture
//! ```
//! 单跑一条：
//! ```text
//! cargo test -p marguerite-core --test animation_pipelines_e2e -- --ignored --nocapture web_video_produces_real_mp4
//! ```
//!
//! 诚实边界：
//! - 缺 Chromium / ffmpeg / ffprobe / Manim 时，用例打印 `[E2E-SKIP]`、实际缺失项、
//!   一条本机可直接运行的命令与预期输出后**跳过**；绝不 mock、绝不用空文件冒充通过，
//!   跳过也永远不等于通过。
//! - 依赖齐全但渲染失败，一律 panic 上报 —— 真实缺陷不允许被跳过掩盖。
//! - 本文件不修改任何工具语义，也不触碰 `web_video` 的帧时钟协议
//!   （`__mqSeek` / `__seek` / `--mq-t` / `mq-frame`），只从外部调用并核验产物。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use marguerite_core::agent::tool_cycle::ToolResult;
use marguerite_core::mcp::registry::ToolExecutor;
use marguerite_core::tools::code_video::CodeVideoTool;
use marguerite_core::tools::ffmpeg_bin;
use marguerite_core::tools::manim_video::ManimVideoTool;
use marguerite_core::tools::web_video::WebVideoTool;

static SEQ: AtomicU64 = AtomicU64::new(0);

fn tmp_dir(tag: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "mq-anim-e2e-{tag}-{}-{nanos}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("建临时工作区");
    dir
}

/// ffprobe 读回的客观容器信息（不来自工具返回值）。
struct VideoInfo {
    codec: String,
    width: u32,
    height: u32,
    pix_fmt: String,
    frames: u32,
    duration_secs: f64,
}

fn ffprobe_exe() -> Option<PathBuf> {
    ffmpeg_bin::resolve("ffprobe")
}

/// 用 ffprobe 独立读回第一条视频流（`-count_frames` 会真的解一遍码数帧）。
fn probe(path: &Path) -> Result<VideoInfo, String> {
    let exe = ffprobe_exe().ok_or_else(|| ffmpeg_bin::missing_message("ffprobe"))?;
    let output = Command::new(&exe)
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-count_frames",
            "-show_entries",
            "stream=codec_name,width,height,pix_fmt,nb_read_frames,duration:format=duration",
            "-of",
            "json",
        ])
        .arg(path)
        .output()
        .map_err(|e| format!("启动 ffprobe 失败：{e}"))?;
    if !output.status.success() {
        return Err(format!(
            "ffprobe 退出码 {:?}：{}",
            output.status.code(),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let json: serde_json::Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| format!("ffprobe 输出不是 JSON：{e}"))?;
    let stream = json
        .get("streams")
        .and_then(|s| s.get(0))
        .ok_or_else(|| "ffprobe 没有读到视频流".to_string())?;

    let text = |obj: &serde_json::Value, key: &str| -> Option<String> {
        obj.get(key).and_then(|v| match v {
            serde_json::Value::String(s) => Some(s.clone()),
            serde_json::Value::Number(n) => Some(n.to_string()),
            _ => None,
        })
    };
    let number = |obj: &serde_json::Value, key: &str| -> Option<f64> {
        text(obj, key).and_then(|s| s.parse::<f64>().ok())
    };

    let duration_secs = json
        .get("format")
        .and_then(|f| number(f, "duration"))
        .or_else(|| number(stream, "duration"))
        .ok_or_else(|| "ffprobe 没有读到时长（format.duration / stream.duration）".to_string())?;

    Ok(VideoInfo {
        codec: text(stream, "codec_name").unwrap_or_else(|| "unknown".to_string()),
        width: number(stream, "width").unwrap_or(0.0) as u32,
        height: number(stream, "height").unwrap_or(0.0) as u32,
        pix_fmt: text(stream, "pix_fmt").unwrap_or_else(|| "unknown".to_string()),
        frames: number(stream, "nb_read_frames").unwrap_or(0.0) as u32,
        duration_secs,
    })
}

/// 断言产物是真 mp4：文件存在、非空，且 ffprobe 能读出视频流。
fn assert_real_mp4(path: &Path) -> (u64, VideoInfo) {
    assert!(
        path.is_file(),
        "工具报告成功但产物不存在：{}",
        path.display()
    );
    let size = std::fs::metadata(path)
        .map(|m| m.len())
        .unwrap_or_else(|e| panic!("读产物元数据失败（{}）：{e}", path.display()));
    assert!(size > 0, "产物是空文件：{}", path.display());
    let info = probe(path).unwrap_or_else(|e| panic!("ffprobe 读回 {} 失败：{e}", path.display()));
    (size, info)
}

fn expect_success(result: ToolResult, pipeline: &str) -> String {
    match result {
        ToolResult::Success { data, .. } => data,
        ToolResult::Error { code, message } => panic!("{pipeline} 渲染失败（{code}）：{message}"),
        ToolResult::Timeout { duration, .. } => panic!("{pipeline} 渲染超时：{duration:?}"),
    }
}

/// 如实打印跳过原因、可执行命令与预期输出；调用方随即 return，不做任何通过断言。
fn report_skip(pipeline: &str, test_name: &str, missing: &[String], expected: &str) {
    println!();
    println!("[E2E-SKIP] {pipeline}：环境缺少依赖，本次没有渲染 —— 跳过不是通过。");
    for item in missing {
        println!("  缺失依赖: {item}");
    }
    println!(
        "  本机可直接运行: cargo test -p marguerite-core --test animation_pipelines_e2e -- --ignored --nocapture {test_name}"
    );
    println!("  预期输出（依赖装上后）:");
    for line in expected.lines() {
        println!("    {line}");
    }
    println!();
}

const RUN_HINT: &str =
    "cargo test -p marguerite-core --test animation_pipelines_e2e -- --ignored --nocapture";

// ───────────────────────── web_video：HTML/CSS/JS → mp4 ─────────────────────────

#[tokio::test]
#[ignore = "真实启动无头 Chromium + ffmpeg；用 --ignored 显式运行"]
async fn web_video_produces_real_mp4() {
    let expected = "[E2E] web_video -> <temp>/web.mp4 size=<非零>B codec=h264 640x360 yuv420p frames=6 duration=0.600s\n\
                    test web_video_produces_real_mp4 ... ok";

    let mut missing = Vec::new();
    if marguerite_core::browser::find_chrome().is_none() {
        missing.push(format!(
            "Chromium/Chrome（网页逐帧截图的渲染器）\n{}",
            marguerite_core::browser::browser_install_guidance()
        ));
    }
    if ffmpeg_bin::resolve("ffmpeg").is_none() {
        missing.push(ffmpeg_bin::missing_message("ffmpeg"));
    }
    if ffprobe_exe().is_none() {
        missing.push(ffmpeg_bin::missing_message("ffprobe"));
    }
    if !missing.is_empty() {
        report_skip(
            "web_video",
            "web_video_produces_real_mp4",
            &missing,
            expected,
        );
        return;
    }

    let dir = tmp_dir("web");
    let tool = WebVideoTool::new(dir.clone());
    let mut args = HashMap::new();
    // 页面用工具约定的 `window.__seek(ms)` 接管帧时钟（协议不变，只做消费方）。
    // 背景用渐变而不是纯色：浏览器桥会把 <1024 字节的截图判为「空白帧」并拒收，
    // 纯色小页面会被误判 —— 这是产物一侧的复杂度问题，不是工具缺陷。
    args.insert(
        "html".to_string(),
        "<style>html,body{margin:0;height:100%}\
         body{background:linear-gradient(135deg,#123456,#e44444)}\
         #b{position:absolute;top:80px;left:0;width:200px;height:120px;\
         background:#22cc66;border-radius:16px}</style>\
         <div id=b></div><script>window.__seek=function(ms){\
           document.getElementById('b').style.left=(ms/3)+'px'}\
         </script>"
            .to_string(),
    );
    args.insert("out".to_string(), "web.mp4".to_string());
    args.insert("duration_seconds".to_string(), "0.6".to_string());
    args.insert("fps".to_string(), "10".to_string());
    args.insert("width".to_string(), "640".to_string());
    args.insert("height".to_string(), "360".to_string());
    args.insert("timeout_seconds".to_string(), "180".to_string());

    let data = expect_success(
        tool.execute(&args).await.expect("execute 不应 panic"),
        "web_video",
    );
    let (size, info) = assert_real_mp4(&dir.join("web.mp4"));
    let _ = std::fs::remove_dir_all(&dir);

    println!(
        "[E2E] web_video -> web.mp4 size={size}B codec={} {}x{} {} frames={} duration={:.3}s",
        info.codec, info.width, info.height, info.pix_fmt, info.frames, info.duration_secs
    );

    assert_eq!(info.codec, "h264", "web_video 产物编码必须是 h264");
    assert_eq!(info.pix_fmt, "yuv420p", "必须满足 libx264/yuv420p 约定");
    assert_eq!(
        (info.width, info.height),
        (640, 360),
        "分辨率必须等于请求的视口"
    );
    // 0.6s × 10fps = 6 帧。
    assert_eq!(info.frames, 6, "ffprobe 数出的帧数应等于 duration×fps");
    assert!(
        (info.duration_secs - 0.6).abs() <= 0.15,
        "时长应在 0.6s±0.15s，实际 {:.3}s",
        info.duration_secs
    );
    assert!(
        data.contains("frames") && data.contains("web.mp4"),
        "返回体应含帧数与产物路径: {data}"
    );
    println!("  运行命令: {RUN_HINT} web_video_produces_real_mp4");
}

// ───────────────────────── code_video：代码打字动画 → mp4 ─────────────────────────

#[tokio::test]
#[ignore = "真实渲染 PPM 帧序列 + ffmpeg；用 --ignored 显式运行"]
async fn code_video_produces_real_mp4() {
    let expected = "[E2E] code_video -> <temp>/code.mp4 size=<非零>B codec=h264 1280x720 yuv420p frames=8 duration=0.667s\n\
                    test code_video_produces_real_mp4 ... ok";

    let mut missing = Vec::new();
    if ffmpeg_bin::resolve("ffmpeg").is_none() {
        missing.push(ffmpeg_bin::missing_message("ffmpeg"));
    }
    if ffprobe_exe().is_none() {
        missing.push(ffmpeg_bin::missing_message("ffprobe"));
    }
    if !missing.is_empty() {
        report_skip(
            "code_video",
            "code_video_produces_real_mp4",
            &missing,
            expected,
        );
        return;
    }

    let dir = tmp_dir("code");
    let tool = CodeVideoTool::new(dir.clone());
    let mut args = HashMap::new();
    // 12 个字符、1 行 → 12 个打字步；120cps → 0.1s 打字 + 0.5s 静置 = 0.6s；12fps → ceil(7.2) = 8 帧。
    args.insert("code".to_string(), "fn main() {}".to_string());
    args.insert("language".to_string(), "rust".to_string());
    args.insert("out".to_string(), "code.mp4".to_string());
    args.insert("fps".to_string(), "12".to_string());
    args.insert("chars_per_second".to_string(), "120".to_string());
    args.insert("tail_seconds".to_string(), "0.5".to_string());

    let data = expect_success(
        tool.execute(&args).await.expect("execute 不应 panic"),
        "code_video",
    );
    let (size, info) = assert_real_mp4(&dir.join("code.mp4"));
    let _ = std::fs::remove_dir_all(&dir);

    println!(
        "[E2E] code_video -> code.mp4 size={size}B codec={} {}x{} {} frames={} duration={:.3}s",
        info.codec, info.width, info.height, info.pix_fmt, info.frames, info.duration_secs
    );

    assert_eq!(info.codec, "h264", "code_video 产物编码必须是 h264");
    assert_eq!(info.pix_fmt, "yuv420p", "必须满足 libx264/yuv420p 约定");
    assert_eq!(
        (info.width, info.height),
        (1280, 720),
        "默认分辨率应为 1280x720"
    );
    assert_eq!(
        info.frames, 8,
        "12 步 ÷ 120cps + 0.5s 静置 @12fps 应得 8 帧"
    );
    assert!(
        (info.duration_secs - 8.0 / 12.0).abs() <= 0.15,
        "时长应约为 {:.3}s，实际 {:.3}s",
        8.0 / 12.0,
        info.duration_secs
    );
    assert!(
        data.contains("\"frames\":8") || data.contains("\"frames\": 8"),
        "返回体应如实报告 8 帧: {data}"
    );
    println!("  运行命令: {RUN_HINT} code_video_produces_real_mp4");
}

// ───────────────────────── manim_video：Manim 场景 → mp4 ─────────────────────────

#[tokio::test]
#[ignore = "真实调用 Python + Manim；用 --ignored 显式运行"]
async fn manim_video_produces_real_mp4() {
    let expected = "[E2E] manim_video -> <temp>/manim.mp4 size=<非零>B codec=h264 854x480 yuv420p frames≈9 duration≈0.600s\n\
                    test manim_video_produces_real_mp4 ... ok\n\
                    （quality=low → 480p15；0.6s 动画 ≈ 9 帧）";

    if ffprobe_exe().is_none() {
        let missing = vec![ffmpeg_bin::missing_message("ffprobe")];
        report_skip(
            "manim_video",
            "manim_video_produces_real_mp4",
            &missing,
            expected,
        );
        return;
    }

    let dir = tmp_dir("manim");
    let tool = ManimVideoTool::new(dir.clone());
    let mut args = HashMap::new();
    args.insert(
        "scene".to_string(),
        "from manim import *\n\nclass Hello(Scene):\n    def construct(self):\n        \
         self.play(Write(Text(\"Hi\").scale(0.6)), run_time=0.6)\n"
            .to_string(),
    );
    args.insert("out".to_string(), "manim.mp4".to_string());
    args.insert("quality".to_string(), "low".to_string());
    args.insert("timeout_seconds".to_string(), "420".to_string());

    let result = tool.execute(&args).await.expect("execute 不应 panic");
    let data = match result {
        ToolResult::Success { data, .. } => data,
        // 工具自己已经把「缺 Python / 缺 Manim」区分成稳定错误码，这里如实跳过。
        ToolResult::Error { code, message } if code == "NO_PYTHON" || code == "NO_MANIM" => {
            let item = if code == "NO_PYTHON" {
                format!("Python 解释器（MARGUERITE_PYTHON / PATH 均未找到）\n{message}")
            } else {
                format!("Manim（python 可执行但 import manim 失败）\n{message}")
            };
            report_skip(
                "manim_video",
                "manim_video_produces_real_mp4",
                &[item],
                expected,
            );
            return;
        }
        ToolResult::Error { code, message } => panic!("manim_video 渲染失败（{code}）：{message}"),
        ToolResult::Timeout { duration, .. } => panic!("manim_video 渲染超时：{duration:?}"),
    };

    let (size, info) = assert_real_mp4(&dir.join("manim.mp4"));
    let _ = std::fs::remove_dir_all(&dir);

    println!(
        "[E2E] manim_video -> manim.mp4 size={size}B codec={} {}x{} {} frames={} duration={:.3}s",
        info.codec, info.width, info.height, info.pix_fmt, info.frames, info.duration_secs
    );

    assert_eq!(info.codec, "h264", "Manim 产物编码必须是 h264");
    assert_eq!(info.pix_fmt, "yuv420p", "必须满足 yuv420p 约定");
    assert_eq!(
        (info.width, info.height),
        (854, 480),
        "quality=low 应为 854x480"
    );
    assert!(
        (3..=45).contains(&info.frames),
        "0.6s @15fps 预期约 9 帧，实际 {} 帧（允许 3–45）",
        info.frames
    );
    assert!(
        (0.2..=3.0).contains(&info.duration_secs),
        "0.6s 场景的成片时长应在 0.2–3.0s，实际 {:.3}s",
        info.duration_secs
    );
    assert!(data.contains("Hello"), "返回体应含识别到的场景类: {data}");
    println!("  运行命令: {RUN_HINT} manim_video_produces_real_mp4");
}
