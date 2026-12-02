#!/usr/bin/env python3
"""能力包执行器（Capability Pack runner）。

这是「真实产出」的那一层：Rust 网关的 `packs.execute` 解析参数、准备输出目录，
然后调用本脚本；脚本只做两件事 —— **真的执行**，并把结果如实打印成一行 JSON。

支持的包 / 动作：
  audio-editing  trim / concat / denoise / generate
  office-docs    pptx / xlsx
  three-d-gaussian plan / export     （无本地引擎 → 只给参数、计划与外部工具桥）
  image-design   design              （OpenAI 兼容 /images/generations，密钥只经环境变量注入）
  其余包         显式返回 PACK_NOT_WIRED（不假装执行）

约定：
  - 请求文件是 UTF-8 JSON：{packId, action, params, outputDir, sessionKey}
  - 标准输出**只有**一行 JSON；诊断信息一律 stderr
  - 任何依赖缺失都返回结构化错误码（PACK_DEPENDENCY_MISSING / PACK_BAD_INPUT），
    不允许「成功但文件是空的」这种伪交付
"""

from __future__ import annotations

import base64
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.error
import urllib.request
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8")
sys.stderr.reconfigure(encoding="utf-8")

AUDIO_FORMATS = {
    "mp3": ("audio/mpeg", ["-c:a", "libmp3lame", "-q:a", "2"]),
    "wav": ("audio/wav", ["-c:a", "pcm_s16le"]),
    "m4a": ("audio/mp4", ["-c:a", "aac", "-b:a", "192k"]),
}
AUDIO_EXTS = {".mp3", ".wav", ".m4a", ".aac", ".flac", ".ogg", ".oga", ".opus", ".wma", ".aiff"}


def fail(code: str, message: str, **extra) -> dict:
    payload = {"ok": False, "code": code, "error": message, "files": [], "preview": {"kind": "none"}}
    payload.update(extra)
    return payload


def emit(payload: dict) -> None:
    sys.stdout.write(json.dumps(payload, ensure_ascii=False) + "\n")
    sys.stdout.flush()


def run(
    cmd: list[str], cwd: Path, timeout: int = 300, env: dict[str, str] | None = None
) -> subprocess.CompletedProcess:
    return subprocess.run(
        cmd,
        cwd=str(cwd),
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=timeout,
        env=env,
    )


def ffmpeg_bin() -> str | None:
    return shutil.which("ffmpeg")


def ffprobe_duration(path: Path) -> float | None:
    probe = shutil.which("ffprobe")
    if not probe:
        return None
    try:
        out = run(
            [
                probe,
                "-v",
                "error",
                "-show_entries",
                "format=duration",
                "-of",
                "default=noprint_wrappers=1:nokey=1",
                str(path),
            ],
            path.parent,
            timeout=60,
        )
    except (OSError, subprocess.TimeoutExpired):
        return None
    if out.returncode != 0:
        return None
    try:
        duration = float((out.stdout or "").strip())
    except ValueError:
        return None
    return duration if duration >= 0 else None


def resolve_source(raw: str, output_dir: Path) -> Path:
    if not raw.strip():
        raise ValueError("缺少源文件路径")
    candidate = Path(raw).expanduser()
    if not candidate.is_absolute():
        candidate = output_dir / candidate
    candidate = candidate.resolve()
    if not candidate.is_file():
        raise ValueError(f"源文件不存在：{candidate}")
    return candidate


def audio_preview(path: Path, fmt: str) -> dict:
    duration = ffprobe_duration(path)
    return {
        "kind": "audio",
        "name": path.name,
        "format": fmt,
        "durationSec": round(duration, 3) if duration is not None else None,
        "bytes": path.stat().st_size,
    }


def audio_format(raw: object, default: str) -> tuple[str, str, list[str]]:
    fmt = str(raw or default).lower()
    if fmt not in AUDIO_FORMATS:
        raise ValueError(f"不支持的音频格式：{fmt}；可选 {', '.join(sorted(AUDIO_FORMATS))}")
    mime, codec = AUDIO_FORMATS[fmt]
    return fmt, mime, codec


def ensure_new(path: Path) -> None:
    if path.exists():
        raise FileExistsError(f"输出已存在，拒绝覆盖：{path}")


# ── audio ────────────────────────────────────────────────────────────────────


def audio_trim(params: dict, output_dir: Path) -> dict:
    ffmpeg = ffmpeg_bin()
    if not ffmpeg:
        return fail("PACK_DEPENDENCY_MISSING", "本机未找到 ffmpeg，无法切分音频。")
    source = resolve_source(str(params.get("source", "")), output_dir)
    if source.suffix.lower() not in AUDIO_EXTS:
        return fail("PACK_BAD_INPUT", f"不是受支持的音频扩展名：{source.suffix}")
    duration = float(params.get("durationSec") or 30)
    start = float(params.get("startSec") or 0)
    if duration <= 0:
        return fail("PACK_BAD_INPUT", "durationSec 必须为正数")
    if start < 0:
        return fail("PACK_BAD_INPUT", "startSec 不能为负数")
    fmt, mime, codec = audio_format(params.get("format"), "mp3")
    out = output_dir / f"{source.stem}-trim-{int(duration)}s.{fmt}"
    ensure_new(out)
    cmd = [ffmpeg, "-nostdin", "-n", "-ss", f"{start}", "-t", f"{duration}", "-i", str(source)]
    cmd += codec + [str(out)]
    res = run(cmd, output_dir)
    if res.returncode != 0 or not out.is_file() or out.stat().st_size == 0:
        return fail("PACK_EXEC_FAILED", (res.stderr or "ffmpeg 失败")[-800:])
    return {
        "ok": True,
        "files": [{"name": out.name, "path": str(out), "mime": mime, "bytes": out.stat().st_size}],
        "preview": audio_preview(out, fmt),
        "summary": f"已切分 {source.name} → {out.name}（{start}s 起，{duration}s）",
        "evidence": {"ffmpeg": ffmpeg, "startSec": start, "durationSec": duration},
    }


def audio_concat(params: dict, output_dir: Path) -> dict:
    ffmpeg = ffmpeg_bin()
    if not ffmpeg:
        return fail("PACK_DEPENDENCY_MISSING", "本机未找到 ffmpeg，无法拼接音频。")
    raw = str(params.get("sources", "")).replace("；", ",").replace(";", ",")
    parts = [item.strip() for item in raw.split(",") if item.strip()]
    if len(parts) < 2:
        return fail("PACK_BAD_INPUT", "拼接至少需要两个源文件（逗号分隔）。")
    sources = [resolve_source(item, output_dir) for item in parts]
    fmt, mime, codec = audio_format(params.get("format"), "mp3")
    out = output_dir / f"concat-{len(sources)}-parts.{fmt}"
    ensure_new(out)
    with tempfile.NamedTemporaryFile(
        "w", encoding="utf-8", dir=output_dir, prefix="concat-list-", suffix=".txt", delete=False
    ) as listing:
        list_file = Path(listing.name)
        for source in sources:
            escaped = source.as_posix().replace("'", "'\\''")
            listing.write(f"file '{escaped}'\n")
    cmd = [
        ffmpeg, "-nostdin", "-n",
        "-f", "concat", "-safe", "0", "-i", str(list_file),
    ] + codec + [str(out)]
    try:
        res = run(cmd, output_dir)
    finally:
        list_file.unlink()
    if res.returncode != 0 or not out.is_file() or out.stat().st_size == 0:
        return fail("PACK_EXEC_FAILED", (res.stderr or "ffmpeg 失败")[-800:])
    return {
        "ok": True,
        "files": [{"name": out.name, "path": str(out), "mime": mime, "bytes": out.stat().st_size}],
        "preview": audio_preview(out, fmt),
        "summary": f"已拼接 {len(sources)} 段音频 → {out.name}",
        "evidence": {"ffmpeg": ffmpeg, "parts": len(sources)},
    }


def audio_denoise(params: dict, output_dir: Path) -> dict:
    ffmpeg = ffmpeg_bin()
    if not ffmpeg:
        return fail("PACK_DEPENDENCY_MISSING", "本机未找到 ffmpeg，无法降噪。")
    source = resolve_source(str(params.get("source", "")), output_dir)
    fmt, mime, codec = audio_format(params.get("format"), "wav")
    out = output_dir / f"{source.stem}-denoised.{fmt}"
    ensure_new(out)
    cmd = [ffmpeg, "-nostdin", "-n", "-i", str(source), "-af", "afftdn"]
    cmd += codec + [str(out)]
    res = run(cmd, output_dir)
    if res.returncode != 0 or not out.is_file() or out.stat().st_size == 0:
        return fail("PACK_EXEC_FAILED", (res.stderr or "ffmpeg 失败")[-800:])
    return {
        "ok": True,
        "files": [{"name": out.name, "path": str(out), "mime": mime, "bytes": out.stat().st_size}],
        "preview": audio_preview(out, fmt),
        "summary": f"已降噪 {source.name} → {out.name}（afftdn）",
        "evidence": {"ffmpeg": ffmpeg, "filter": "afftdn"},
    }


def audio_generate(params: dict, output_dir: Path) -> dict:
    """本机语音合成（Windows SAPI）。

    这是**真实产出**的降级路径：不依赖云端 provider、不联网；非 Windows 或
    SAPI 不可用时明确报错，不返回空文件。
    """
    text = str(params.get("text", "")).strip()
    if not text:
        return fail("PACK_BAD_INPUT", "生成语音需要非空 text。")
    if os.name != "nt":
        return fail("PACK_DEPENDENCY_MISSING", "本机语音合成仅支持 Windows SAPI。")
    fmt, _mime, _codec = audio_format(params.get("format"), "wav")
    wav_path = output_dir / "speech.wav"
    ensure_new(wav_path)
    env = dict(os.environ)
    env["MARGUERITE_PACK_WAV"] = str(wav_path)
    env["MARGUERITE_PACK_TEXT"] = text
    ps = (
        "Add-Type -AssemblyName System.Speech;"
        "$s = New-Object System.Speech.Synthesis.SpeechSynthesizer;"
        "$s.SetOutputToWaveFile($env:MARGUERITE_PACK_WAV);"
        "$s.Speak($env:MARGUERITE_PACK_TEXT);"
        "$s.Dispose()"
    )
    try:
        res = run(
            ["powershell", "-NoProfile", "-NonInteractive", "-Command", ps],
            output_dir,
            timeout=180,
            env=env,
        )
    except OSError as exc:
        return fail("PACK_EXEC_FAILED", f"调用 SAPI 失败：{exc}")
    if res.returncode != 0 or not wav_path.is_file() or wav_path.stat().st_size == 0:
        return fail("PACK_EXEC_FAILED", (res.stderr or "SAPI 未产出音频")[-800:])
    out = wav_path
    if fmt != "wav":
        ffmpeg = ffmpeg_bin()
        if not ffmpeg:
            return fail("PACK_DEPENDENCY_MISSING", "缺少 ffmpeg，无法把 wav 转成目标格式。")
        mime, codec = AUDIO_FORMATS[fmt]
        out = output_dir / f"speech.{fmt}"
        ensure_new(out)
        conv = run([ffmpeg, "-nostdin", "-n", "-i", str(wav_path)] + codec + [str(out)], output_dir)
        if conv.returncode != 0 or not out.is_file() or out.stat().st_size == 0:
            return fail("PACK_EXEC_FAILED", (conv.stderr or "ffmpeg 转码失败")[-800:])
        mime_used = mime
    else:
        mime_used = AUDIO_FORMATS["wav"][0]
    return {
        "ok": True,
        "files": [{"name": out.name, "path": str(out), "mime": mime_used, "bytes": out.stat().st_size}],
        "preview": audio_preview(out, fmt),
        "summary": f"已用本机 SAPI 生成 {out.name}（{len(text)} 字）",
        "evidence": {"backend": "windows-sapi", "command": "System.Speech.Synthesis"},
    }


# ── office ───────────────────────────────────────────────────────────────────


def parse_outline(content: str, fallback_title: str) -> list[dict]:
    """把「# 标题 / - 要点」的大纲解析成 slide 列表。"""
    slides: list[dict] = []
    current = {"title": fallback_title or "Slide 1", "bullets": []}
    started = False
    for raw_line in content.splitlines():
        line = raw_line.strip()
        if not line:
            continue
        if line.startswith("#"):
            if started:
                slides.append(current)
            current = {"title": line.lstrip("#").strip() or fallback_title, "bullets": []}
            started = True
            continue
        bullet = line.lstrip("-*•").strip()
        if bullet:
            current["bullets"].append(bullet)
            started = True
    if started or current["bullets"]:
        slides.append(current)
    if not slides:
        slides = [{"title": fallback_title or "Slide 1", "bullets": [content.strip() or "—"]}]
    return slides


def parse_rows(content: str) -> list[list[str]]:
    lines = [line for line in content.splitlines() if line.strip()]
    if not lines:
        return []
    delimiter = "\t" if "\t" in lines[0] else ","
    return [[cell.strip() for cell in line.split(delimiter)] for line in lines]


def office_pptx(params: dict, output_dir: Path) -> dict:
    try:
        from pptx import Presentation
        from pptx.util import Pt
    except ImportError:
        return fail("PACK_DEPENDENCY_MISSING", "缺少 python-pptx，无法生成 .pptx。")
    content = str(params.get("content", ""))
    title = str(params.get("title", "")).strip() or "Marguerite Deck"
    slides = parse_outline(content, title)
    deck = Presentation()
    cover = deck.slides.add_slide(deck.slide_layouts[0])
    cover.shapes.title.text = title
    if len(cover.placeholders) > 1:
        cover.placeholders[1].text = f"{len(slides)} slides · generated by Marguerite"
    for slide in slides:
        page = deck.slides.add_slide(deck.slide_layouts[1])
        page.shapes.title.text = slide["title"]
        body = page.placeholders[1].text_frame
        body.clear()
        for index, bullet in enumerate(slide["bullets"] or ["—"]):
            paragraph = body.paragraphs[0] if index == 0 else body.add_paragraph()
            paragraph.text = bullet
            paragraph.font.size = Pt(18)
    out = output_dir / f"{safe_name(title)}.pptx"
    ensure_new(out)
    deck.save(str(out))
    if not out.is_file() or out.stat().st_size == 0:
        return fail("PACK_EXEC_FAILED", "python-pptx 未产出文件。")
    return {
        "ok": True,
        "files": [{"name": out.name, "path": str(out), "mime": "application/vnd.openxmlformats-officedocument.presentationml.presentation", "bytes": out.stat().st_size}],
        "preview": {"kind": "slides", "title": title, "slides": slides},
        "summary": f"已生成 {out.name}（{len(slides)} 页内容 + 封面）",
        "evidence": {"backend": "python-pptx", "slides": len(slides)},
    }


def safe_name(raw: str) -> str:
    cleaned = "".join(ch if ch.isalnum() or ch in "-_" else "-" for ch in raw).strip("-_")
    return cleaned or "marguerite"


def office_xlsx(params: dict, output_dir: Path) -> dict:
    try:
        from openpyxl import Workbook
        from openpyxl.styles import Font
        from openpyxl.utils import get_column_letter
    except ImportError:
        return fail("PACK_DEPENDENCY_MISSING", "缺少 openpyxl，无法生成 .xlsx。")
    rows = parse_rows(str(params.get("content", "")))
    if not rows:
        return fail("PACK_BAD_INPUT", "表格内容为空：首行是表头，其余行是数据。")
    title = str(params.get("title", "")).strip() or "Sheet1"
    book = Workbook()
    sheet = book.active
    sheet.title = "".join("-" if ch in "[]:*?/\\" else ch for ch in title)[:31].strip() or "Sheet1"
    for row in rows:
        sheet.append(row)
    for cell in sheet[1]:
        cell.font = Font(bold=True)
    for index, _ in enumerate(rows[0], start=1):
        sheet.column_dimensions[get_column_letter(index)].width = 22
    out = output_dir / f"{safe_name(title)}.xlsx"
    ensure_new(out)
    book.save(str(out))
    if not out.is_file() or out.stat().st_size == 0:
        return fail("PACK_EXEC_FAILED", "openpyxl 未产出文件。")
    return {
        "ok": True,
        "files": [{"name": out.name, "path": str(out), "mime": "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet", "bytes": out.stat().st_size}],
        "preview": {"kind": "sheet", "name": title, "rows": rows},
        "summary": f"已生成 {out.name}（{len(rows)} 行 × {len(rows[0])} 列）",
        "evidence": {"backend": "openpyxl", "rows": len(rows)},
    }


# ── 3D / 高斯泼溅 ──────────────────────────────────────────────────────────


def three_d_plan(params: dict, output_dir: Path, action: str) -> dict:
    source = str(params.get("source", "")).strip()
    target_faces = int(params.get("targetFaces") or 200000)
    export_format = str(params.get("format") or "ply")
    engine = str(params.get("engine") or "auto")
    blender = shutil.which("blender")
    available_engine = "blender" if (engine in ("auto", "blender") and blender) else "external"
    steps = [
        f"1. 校验输入：{'已提供 ' + source if source else '未提供源文件（可先用外部工具采集）'}",
        f"2. 采集/重建：{'Blender 无头 bpy' if available_engine == 'blender' else '外部工具桥（Nerfstudio / gsplat / COLMAP）'}",
        f"3. 简化到目标面数：{target_faces}",
        f"4. 导出格式：{export_format}",
        "5. 校验产物：非空 + 可被 3D 查看器打开（本机无引擎时不做渲染）",
    ]
    bridge = (
        f"nerfstudio export --load-config <config> --output-dir {output_dir.as_posix()} --export-format {export_format}"
        if available_engine == "external"
        else f"blender -b -P <script> -- --target-faces {target_faces} --format {export_format}"
    )
    plan = {
        "pack": "three-d-gaussian",
        "action": action,
        "engine": available_engine,
        "source": source,
        "targetFaces": target_faces,
        "format": export_format,
        "steps": steps,
        "bridgeCommand": bridge,
        "note": "本机无 3D/泼溅引擎：这里只给参数、计划与外部工具桥，不渲染、不产出网格文件。",
    }
    out = output_dir / "plan.json"
    ensure_new(out)
    out.write_text(json.dumps(plan, ensure_ascii=False, indent=2), encoding="utf-8")
    return {
        "ok": True,
        "degraded": True,
        "degradationReason": "packs.threeD.degraded",
        "files": [{"name": out.name, "path": str(out), "mime": "application/json", "bytes": out.stat().st_size}],
        "preview": {"kind": "plan", "steps": steps},
        "summary": f"3D 计划已生成（引擎：{available_engine}，导出：{export_format}）",
        "evidence": {"blender": blender or None, "bridgeCommand": bridge},
    }


# ── 图像设计（image-design / design）─────────────────────────────────────
# 服务商解析在 Rust 侧（core/src/gateway/packs.rs）：本函数只做 HTTP 调用与
# 落盘。密钥只从进程环境变量 MARGUERITE_PACK_IMAGE_API_KEY 读（由 Rust 网关
# 在 spawn 时注入，绝不进 request.json）；密钥绝不进任何错误文本与日志：
# HTTP 报错只报状态码，不回显错误体；本函数不打印任何环境变量。

IMAGE_ALLOWED_SIZES = {"1024x1024", "1536x1024", "1024x1536"}
IMAGE_API_KEY_ENV = "MARGUERITE_PACK_IMAGE_API_KEY"
IMAGE_HTTP_TIMEOUT_SECONDS = 120
IMAGE_MIME = {"png": "image/png", "jpg": "image/jpeg", "webp": "image/webp"}


def image_extension_for_bytes(data: bytes) -> str | None:
    """按魔数认图片类型：只认 PNG / JPEG / WebP；其余一律拒收（不落盘）。"""
    if data.startswith(b"\x89PNG\r\n\x1a\n"):
        return "png"
    if data.startswith(b"\xff\xd8\xff"):
        return "jpg"
    if data.startswith(b"RIFF") and len(data) >= 12 and data[8:12] == b"WEBP":
        return "webp"
    return None


def image_design(params: dict, output_dir: Path, image_cfg: dict | None) -> dict:
    """调 OpenAI 兼容 /images/generations 生成一张图并落盘。

    文件名取节点 id（`params.nodeId`，前端 useVideoGeneration 传入），
    经 `safe_name` 清洗后加扩展名；魔数决定扩展名（PNG/JPEG/WebP），
    缺省 nodeId 时用 `shot`。只用标准库 urllib，不新增依赖。
    """
    if not isinstance(image_cfg, dict) or not str(image_cfg.get("imageEndpoint", "")).strip():
        return fail(
            "IMAGE_PROVIDER_UNRESOLVED",
            "没有可用的图像模型档案：未解析出图像服务商（Rust 侧应在调 runner 前解析）。"
            "去设置页添加一个出图模型档案后再重试。",
        )
    prompt = str(params.get("prompt", "")).strip()
    if not prompt:
        return fail("IMAGE_BAD_PARAMS", "图像提示词（prompt）不可为空。")
    size = str(params.get("size", "1024x1024")).strip()
    if size not in IMAGE_ALLOWED_SIZES:
        return fail(
            "IMAGE_BAD_SIZE",
            f"不支持的图像尺寸：{size}（只支持 1024x1024 / 1536x1024 / 1024x1536）。",
        )
    node_id = safe_name(str(params.get("nodeId", "shot") or "shot"))
    model = str(image_cfg.get("model", "")).strip()
    endpoint = str(image_cfg.get("imageEndpoint", "")).strip()
    if not model or not endpoint:
        return fail("IMAGE_PROVIDER_UNRESOLVED", "图像服务商配置不完整（缺 model 或 imageEndpoint）。")
    api_key = os.environ.get(IMAGE_API_KEY_ENV, "")
    body = json.dumps({"model": model, "prompt": prompt, "size": size, "n": 1}).encode("utf-8")
    headers = {"Content-Type": "application/json", "Accept": "application/json"}
    if api_key:
        headers["Authorization"] = f"Bearer {api_key}"
    request = urllib.request.Request(endpoint, data=body, headers=headers, method="POST")
    try:
        with urllib.request.urlopen(request, timeout=IMAGE_HTTP_TIMEOUT_SECONDS) as response:
            payload = json.loads(response.read().decode("utf-8"))
    except urllib.error.HTTPError as exc:
        # 只报状态码与原因短语：错误体不回显（不把上游诊断原文原样带回）；
        # 密钥只在请求头里，绝不在此出现。
        if exc.code in (401, 403):
            return fail(
                "IMAGE_AUTH_FAILED",
                f"图像服务商鉴权失败（HTTP {exc.code}）。",
                remedy="去设置页重新为该图像档案配置密钥，或检查绑定后重试。",
            )
        if exc.code == 429:
            return fail(
                "IMAGE_QUOTA_EXCEEDED",
                f"图像服务商额度不足或被限流（HTTP {exc.code}）。",
                remedy="稍后重试，或更换有额度的图像档案。",
            )
        return fail("IMAGE_GENERATE_FAILED", f"图像服务商返回 HTTP {exc.code}。")
    except urllib.error.URLError as exc:
        return fail("IMAGE_GENERATE_FAILED", f"无法连接图像服务商：{exc.reason}。")
    except TimeoutError:
        return fail("IMAGE_TIMEOUT", f"图像生成超时（>{IMAGE_HTTP_TIMEOUT_SECONDS}s）。")
    except (ValueError, UnicodeDecodeError) as exc:
        return fail("IMAGE_GENERATE_FAILED", f"图像服务商响应不可解析：{exc}。")

    first = {}
    try:
        data = payload.get("data") or []
        first = data[0] if data else {}
    except (IndexError, AttributeError, TypeError):
        first = {}
    if not isinstance(first, dict):
        return fail("IMAGE_GENERATE_FAILED", "图像服务商未返回可用图片数据。")
    image_bytes: bytes | None = None
    if isinstance(first.get("b64_json"), str) and first["b64_json"]:
        try:
            image_bytes = base64.b64decode(first["b64_json"], validate=True)
        except (ValueError, base64.binascii.Error):
            return fail("IMAGE_GENERATE_FAILED", "图像服务商返回的 base64 图片无法解码。")
    elif isinstance(first.get("url"), str) and first["url"]:
        try:
            with urllib.request.urlopen(first["url"], timeout=IMAGE_HTTP_TIMEOUT_SECONDS) as response:
                image_bytes = response.read()
        except urllib.error.HTTPError as exc:
            return fail("IMAGE_GENERATE_FAILED", f"图片下载失败（HTTP {exc.code}）。")
        except (urllib.error.URLError, TimeoutError) as exc:
            return fail("IMAGE_GENERATE_FAILED", f"图片下载失败：{exc}。")
    else:
        return fail("IMAGE_GENERATE_FAILED", "图像服务商未返回图片（data[0] 既无 b64_json 也无 url）。")
    if not image_bytes:
        return fail("IMAGE_GENERATE_FAILED", "图像服务商返回了空图片数据。")
    ext = image_extension_for_bytes(image_bytes)
    if ext is None:
        return fail("IMAGE_GENERATE_FAILED", "图像服务商返回的不是 PNG/JPEG/WebP 图片。")
    out = output_dir / f"{node_id}.{ext}"
    ensure_new(out)
    out.write_bytes(image_bytes)
    return {
        "ok": True,
        "files": [{"name": out.name, "path": str(out), "mime": IMAGE_MIME[ext], "bytes": out.stat().st_size}],
        "preview": {"kind": "none"},
        "summary": f"图片已生成（{model}，{size}）",
        "evidence": {"model": model, "size": size},
    }


# ── 入口 ────────────────────────────────────────────────────────────────────


def main() -> int:
    args = sys.argv[1:]
    if "--status" in args:
        emit(
            {
                "ok": True,
                "ffmpeg": ffmpeg_bin(),
                "python": sys.executable,
                "pptx": bool(__import__("importlib").util.find_spec("pptx")),
                "openpyxl": bool(__import__("importlib").util.find_spec("openpyxl")),
            }
        )
        return 0
    if "--request" not in args:
        emit(fail("PACK_BAD_INPUT", "缺少 --request <path>"))
        return 2
    request_index = args.index("--request")
    if request_index + 1 >= len(args):
        emit(fail("PACK_BAD_INPUT", "--request 缺少文件路径"))
        return 2
    request_path = Path(args[request_index + 1])
    try:
        # utf-8-sig：调用方可能用带 BOM 的编辑器/脚本写请求文件（实测 PowerShell
        # 的 UTF8 编码就带 BOM），BOM 不该让整次执行失败。
        request = json.loads(request_path.read_text(encoding="utf-8-sig"))
    except Exception as exc:  # noqa: BLE001
        emit(fail("PACK_BAD_INPUT", f"请求文件不可解析：{exc}"))
        return 2

    if not isinstance(request, dict):
        emit(fail("PACK_BAD_INPUT", "请求 JSON 顶层必须是对象"))
        return 2
    pack_id = str(request.get("packId", ""))
    action = str(request.get("action", ""))
    params = request.get("params") or {}
    if not isinstance(params, dict):
        emit(fail("PACK_BAD_INPUT", "params 必须是对象"))
        return 2
    try:
        output_dir = Path(str(request.get("outputDir", "."))).resolve()
        output_dir.mkdir(parents=True, exist_ok=True)
    except OSError as exc:
        emit(fail("PACK_EXEC_FAILED", f"输出目录不可用：{exc}"))
        return 1
    started = time.time()

    try:
        if pack_id == "audio-editing":
            handler = {
                "trim": audio_trim,
                "concat": audio_concat,
                "denoise": audio_denoise,
                "generate": audio_generate,
            }.get(action)
            result = handler(params, output_dir) if handler else fail("PACK_BAD_INPUT", f"未知音频动作：{action}")
        elif pack_id == "office-docs":
            handler = {"pptx": office_pptx, "xlsx": office_xlsx}.get(action)
            result = handler(params, output_dir) if handler else fail("PACK_BAD_INPUT", f"未知办公动作：{action}")
        elif pack_id == "three-d-gaussian":
            result = three_d_plan(params, output_dir, action) if action in ("plan", "export") else fail(
                "PACK_BAD_INPUT", f"未知 3D 动作：{action}"
            )
        elif pack_id == "image-design":
            image_cfg = request.get("image") if isinstance(request.get("image"), dict) else None
            result = (
                image_design(params, output_dir, image_cfg)
                if action == "design"
                else fail("PACK_BAD_INPUT", f"未知图像动作：{action}")
            )
        else:
            result = fail(
                "PACK_NOT_WIRED",
                f"能力包 {pack_id} 仅声明、尚未接线；不执行、不产出占位文件。",
            )
    except subprocess.TimeoutExpired:
        result = fail("PACK_TIMEOUT", "执行超时（>300s）。")
    except ValueError as exc:
        result = fail("PACK_BAD_INPUT", str(exc))
    except Exception as exc:  # noqa: BLE001
        result = fail("PACK_EXEC_FAILED", f"{type(exc).__name__}: {exc}")

    # 只登记真实存在且非空的文件；空文件一律不报成功。
    files = []
    for item in result.get("files") or []:
        path = Path(str(item.get("path", "")))
        if path.is_file() and path.stat().st_size > 0:
            item["bytes"] = path.stat().st_size
            files.append(item)
    result["files"] = files
    if result.get("ok") and not files and action not in ("plan",):
        result = fail("PACK_EMPTY_OUTPUT", "执行成功但没有任何非空文件产出。")
    result["packId"] = pack_id
    result["action"] = action
    result["durationMs"] = int((time.time() - started) * 1000)
    emit(result)
    return 0 if result.get("ok") else 1


if __name__ == "__main__":
    raise SystemExit(main())

