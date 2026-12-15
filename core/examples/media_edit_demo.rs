//! 对话式剪辑的真实 demo 驱动（不是测试：不依赖 `#[cfg(test)]` 编译单元）。
//!
//! 用途：在没有 LLM、没有 UI 的情况下，用真实 ffmpeg 跑完整闭环：
//! 3 段素材 → 60 秒成片 → 段级修改 → 回退，输出证据 JSON + 每版首帧 PNG。
//!
//! 运行（target 必须在 E 盘，见仓库约束）：
//! ```powershell
//! $env:CARGO_TARGET_DIR='E:\marguerite-media-edit-target'
//! $env:MARGUERITE_MEDIA_EDIT_DEMO_DIR='D:\Downloads\Marguerite\artifacts\media-edit-demo'
//! cargo run -p marguerite-core --example media_edit_demo
//! ```

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use marguerite_core::mcp::registry::ToolExecutor;
use marguerite_core::proc::SilentCommand;
use marguerite_core::tools::media::MediaTool;
use serde_json::{json, Value};

fn args_of(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn run_ffmpeg(args: &[&str]) {
    let out = Command::new("ffmpeg")
        .silent()
        .args(args)
        .output()
        .expect("启动 ffmpeg");
    assert!(
        out.status.success(),
        "ffmpeg 失败：{:?}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn format_srt_time(seconds: f64) -> String {
    let total_ms = (seconds.max(0.0) * 1000.0).round() as u64;
    let h = total_ms / 3_600_000;
    let m = (total_ms / 60_000) % 60;
    let s = (total_ms / 1000) % 60;
    let ms = total_ms % 1000;
    format!("{h:02}:{m:02}:{s:02},{ms:03}")
}

fn first_frame(mp4: &Path, png: &Path) {
    run_ffmpeg(&[
        "-y",
        "-i",
        mp4.to_string_lossy().as_ref(),
        "-frames:v",
        "1",
        "-q:v",
        "2",
        png.to_string_lossy().as_ref(),
    ]);
}

fn version_summary(v: &Value) -> Value {
    json!({
        "version": v["version"],
        "action": v["action"],
        "instruction": v["instruction"],
        "output": v["output"],
        "render": {
            "mode": v["render"]["mode"],
            "segmentRenderMs": v["render"]["segmentRenderMs"],
            "concatMs": v["render"]["concatMs"],
            "musicBedMs": v["render"]["musicBedMs"],
            "totalMs": v["render"]["totalMs"],
            "fullControlMs": v["render"]["fullControlMs"],
            "savedMs": v["render"]["savedMs"],
            "savedRatio": v["render"]["savedRatio"],
        },
        "changedSegments": v["changedSegments"],
        "reusedSegments": v["reusedSegments"],
        "segmentFiles": v["segments"],
    })
}

#[tokio::main]
async fn main() {
    let demo_root = std::env::var("MARGUERITE_MEDIA_EDIT_DEMO_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir().join("marguerite-media-edit-demo"));
    let workspace_dir = demo_root.join("workspace");
    let _ = std::fs::remove_dir_all(&workspace_dir);
    std::fs::create_dir_all(workspace_dir.join("subs")).unwrap();
    std::fs::create_dir_all(workspace_dir.join("audio")).unwrap();

    for (name, scenes, freq) in [
        ("clip-a.mp4", ["red", "testsrc", "blue"], "440"),
        ("clip-b.mp4", ["green", "testsrc2", "yellow"], "523"),
        ("clip-c.mp4", ["magenta", "smptebars", "cyan"], "659"),
    ] {
        let out = workspace_dir.join(name);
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
            "素材生成失败：{:?}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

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

    run_ffmpeg(&[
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

    let analyze = tool
        .execute(&args_of(&[
            ("action", "analyze"),
            ("inputs", "[\"clip-a.mp4\",\"clip-b.mp4\",\"clip-c.mp4\"]"),
        ]))
        .await
        .unwrap();
    let analyze_json: Value = serde_json::from_str(analyze.data().unwrap()).unwrap();
    println!(
        "ANALYZE_OK {}",
        serde_json::to_string_pretty(&analyze_json).unwrap()
    );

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
    let cut_json: Value = serde_json::from_str(cut.data().unwrap()).unwrap();
    println!(
        "CUT_OK {}",
        serde_json::to_string_pretty(&cut_json).unwrap()
    );
    let project_id = cut_json["projectId"].as_str().unwrap().to_string();
    let plan = cut_json["plan"].clone();
    let segments = plan["segments"].as_array().unwrap();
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
    let revise_json: Value = serde_json::from_str(revise.data().unwrap()).unwrap();
    println!(
        "REVISE_OK {}",
        serde_json::to_string_pretty(&revise_json).unwrap()
    );

    let rollback = tool
        .execute(&args_of(&[
            ("action", "rollback"),
            ("project", &project_id),
            ("version", "1"),
        ]))
        .await
        .unwrap();
    let rollback_json: Value = serde_json::from_str(rollback.data().unwrap()).unwrap();
    println!(
        "ROLLBACK_OK {}",
        serde_json::to_string_pretty(&rollback_json).unwrap()
    );

    let project_json_path = workspace_dir
        .join(".marguerite/media-edit")
        .join(&project_id)
        .join("project.json");
    let project: Value =
        serde_json::from_str(&std::fs::read_to_string(&project_json_path).unwrap()).unwrap();

    let versions = project["versions"].as_array().cloned().unwrap_or_default();
    let mut frames = Vec::new();
    for version in &versions {
        let path = version["output"]["path"].as_str().unwrap_or("");
        if path.is_empty() || !Path::new(path).is_file() {
            continue;
        }
        let png = demo_root.join(format!("cut-v{}.first-frame.png", version["version"]));
        first_frame(Path::new(path), &png);
        frames.push(json!({
            "version": version["version"],
            "mp4": path,
            "png": png.to_string_lossy(),
        }));
    }

    let evidence = json!({
        "generatedAt": chrono::Utc::now().to_rfc3339(),
        "demoRoot": demo_root.to_string_lossy(),
        "workspace": workspace_dir.to_string_lossy(),
        "projectJson": project_json_path.to_string_lossy(),
        "projectId": project_id,
        "materials": analyze_json["materials"],
        "plan": plan,
        "planSummary": cut_json["planSummary"],
        "versions": versions.iter().map(version_summary).collect::<Vec<_>>(),
        "firstFrames": frames,
        "capabilities": analyze_json["capabilities"],
    });
    let evidence_path = demo_root.join("demo-evidence.json");
    std::fs::write(
        &evidence_path,
        serde_json::to_string_pretty(&evidence).unwrap(),
    )
    .unwrap();
    println!("EVIDENCE_JSON={}", evidence_path.display());
    println!("DEMO_ROOT={}", demo_root.display());
}
