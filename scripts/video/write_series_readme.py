#!/usr/bin/env python3
"""Write the human-readable README and shot list from the real manifest/evidence."""
from __future__ import annotations

import csv
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "deliverables" / "media-1116" / "ai-series"
MANIFEST = ROOT / "scripts" / "video" / "series_manifest.json"


def main() -> int:
    data = json.loads(MANIFEST.read_text(encoding="utf-8"))
    shots = data["shots"]
    evidence_path = OUT / "30集概念总览_evidence.json"
    evidence = (
        json.loads(evidence_path.read_text(encoding="utf-8"))
        if evidence_path.is_file()
        else {}
    )

    with (OUT / "shotlist.csv").open("w", encoding="utf-8-sig", newline="") as fh:
        writer = csv.writer(fh)
        writer.writerow(["集", "标题", "文件", "秒", "seed", "prompt"])
        for shot in shots:
            writer.writerow(
                [
                    shot["id"],
                    shot["title"],
                    f"shots/{shot['id']}.mp4",
                    2,
                    shot["seed"],
                    shot["prompt"],
                ]
            )

    rows = "\n".join(
        f"| {s['id']} | {s['title']} | `shots/{s['id']}.mp4` | 2 s | {s['seed']} |"
        for s in shots
    )
    video = evidence.get("video", {})
    duration = evidence.get("duration_seconds", "待实测")
    size = evidence.get("size_bytes", 0)
    readme = f"""# 《雾港来信》30 集概念镜头总览

> 这是 **30 个真实 AI 视频镜头**，每集一个 2 秒概念镜头，合成一支约 65 秒的总览片。
> **不是 30 集正片**：没有 30 集剧本、对白、配音、口型或 30×20 分钟的正片渲染。
> 也没有制作 **1:1 数字人**：仓库里只有一张正面参考图，没有可核验的身份素材、授权与音频，
> 本机 4 GB 显存也不足以训练/推理人脸身份保持模型。以下边界逐条写清，不用图片轮播或 3D 预览冒充视频。

## 交付物

| 文件 | 内容 |
|---|---|
| `雾港来信_30集概念总览_65s.mp4` | 成片：标题卡 + 30 个生成镜头 + 结尾卡 + 合成环境声 |
| `shots/EP01.mp4` … `shots/EP30.mp4` | 30 个独立镜头，每个 2 秒、16 帧、8 fps、H.264 |
| `shots/EPxx.json` | 每个镜头的完整 prompt、seed、步数、分辨率、耗时 |
| `雾港来信_30集概念总览_contact.png` | 30 帧接触表（5×6） |
| `30集概念总览_evidence.json` | ffprobe 实测的时长、大小、编码、帧数 |
| `shotlist.csv` | 30 集镜头清单与完整 prompt |
| `README-30集概念总览.md` | 本文件 |

## 实测

- 成片时长：**{duration} 秒**
- 成片大小：**{size} 字节**
- 视频：`{video.get('codec_name', 'h264')}` / `{video.get('width', 640)}×{video.get('height', 360)}` / `{video.get('r_frame_rate', '8/1')}`
- 音频：AAC 128 kbps，**合成雨声 + 低频 drone 环境声**（不是模型生成音乐/配音）
- 镜头：30 个；每镜头 16 帧，8 fps，即 2.0 秒；**帧是生成的，不是插帧或静帧平移**
- 标题卡/结尾卡：各 2.5 秒，静态字幕卡，不计入 30 个生成镜头

## 生成方式（本机真实跑通）

- 引擎：`AnimateDiff-Lightning`（4-step 蒸馏运动模块）
- 底模：`emilianJR/epiCRealism`
- 运动适配器：`guoyww/animatediff-motion-adapter-v1-5-2`
- 推理：4 steps，guidance 1.0，640×360，16 frames，8 fps
- 硬件：本机 `NVIDIA GeForce RTX 3050 Ti Laptop GPU`，4 GB 显存；`enable_model_cpu_offload()` + VAE slicing/tiling
- 模型镜像：`HF_ENDPOINT=https://hf-mirror.com`（HuggingFace 直连 DNS 不可用）
- 每镜头实测约 92–176 秒；30 镜头合计约 60 分钟（批次实测 3592 秒）
- 脚本：`scripts/video/local_animatediff.py`、`build_series.py`、`assemble_series.py`
- 清单：`scripts/video/series_manifest.json`

## 30 集镜头清单

| 集 | 标题 | 文件 | 时长 | seed |
|---|---|---|---|---|
{rows}

## 为什么没有做 30 集正片 / 1:1 数字人 / 云端 Seedance

1. **30 集正片**需要 30 集剧本、分场、对白、配音、剪辑与至少数十分钟成片；当前仓库没有这些内容，
   4 GB 本机 GPU 按每 2 秒约 100 秒计算，30 集正片是数十小时级渲染，不是本轮可诚实交付的范围。
2. **1:1 数字人**需要同一人的多角度/视频/音频素材与明确授权，并需要人脸身份保持、口型驱动、
   TTS/克隆音色；仓库只有一张风格化正面参考图。用 AnimateDiff 生成“长得像”的人再自称 1:1 是造假。
3. **云端 Seedance/ARK**：本机只有 DeepSeek 绑定的 `MARGUERITE_API_KEY`，没有 `ARK_API_KEY`；
   不能把 DeepSeek 的 key 发给 ARK。SCNet 账号虽能看到 GPU 资源，但可用队列为 0，远程提交被拒。
4. 因此本轮选择 **本机可复现的真实视频链路**，交付 30 个真实生成镜头；边界写在文件名、README 和
   证据 JSON 里，不把概念镜头说成正片。

## 复现

```powershell
# 1) 依赖（Python 3.14，继承本机 CUDA torch）
.\\.venv-video14\\Scripts\\python.exe -m pip install --no-deps `
  "huggingface-hub==0.36.0" "transformers==4.57.1" "diffusers==0.35.2" imageio imageio-ffmpeg

# 2) 下载模型（约 5 GB，写入 .cache/animatediff-models）
$env:HF_ENDPOINT='https://hf-mirror.com'
.\\.venv-video14\\Scripts\\python.exe scripts\\video\\local_animatediff.py `
  --prompt "test" --output outputs\\video-test\\test.mp4 --download-only

# 3) 生成 30 镜头（可断点续跑，已存在的非空 MP4 会跳过）
.\\.venv-video14\\Scripts\\python.exe scripts\\video\\build_series.py --start 1 --end 30

# 4) 合成成片 + 接触表 + 证据
.\\.venv-video14\\Scripts\\python.exe scripts\\video\\assemble_series.py
```

## 验收命令

```powershell
ffprobe -v error -show_entries format=duration,size `
  -show_entries stream=codec_name,width,height,r_frame_rate,nb_frames `
  -of json deliverables\\media-1116\\ai-series\\雾港来信_30集概念总览_65s.mp4
```

逐镜头核验：`shots/EPxx.json` 记录 `frames_are_generated_not_interpolated: true`、实际步数、
分辨率、seed 与耗时；`30集概念总览_evidence.json` 记录成片 ffprobe 结果。

## 已知限制

- 角色一致性是 **prompt/底模级近似**，不是身份锁定；不同镜头之间服装、发型、脸型会有漂移。
- 每镜头只有 2 秒，动作幅度有限；没有对白、口型、配乐或音效设计。
- 640×360 是原生生成分辨率，未做“AI 超分”冒充高分辨率。
- 成片环境声是 ffmpeg 合成，不是模型生成；标题卡/结尾卡是静态字幕卡。
"""
    (OUT / "README-30集概念总览.md").write_text(readme, encoding="utf-8")
    print("[OK] README-30集概念总览.md + shotlist.csv")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
