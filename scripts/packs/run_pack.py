#!/usr/bin/env python3
"""能力包执行器（Capability Pack runner）。

这是「真实产出」的那一层：Rust 网关的 `packs.execute` 解析参数、准备输出目录，
然后调用本脚本；脚本只做两件事 —— **真的执行**，并把结果如实打印成一行 JSON。

支持的包 / 动作：
  audio-editing  trim / concat / denoise / generate
  office-docs    pptx / xlsx
  three-d-gaussian plan / export     （无本地引擎 → 只给参数、计划与外部工具桥）
  其余包         显式返回 PACK_NOT_WIRED（不假装执行）

约定：
  - 请求文件是 UTF-8 JSON：{packId, action, params, outputDir, sessionKey}
  - 标准输出**只有**一行 JSON；诊断信息一律 stderr
  - 任何依赖缺失都返回结构化错误码（PACK_DEPENDENCY_MISSING / PACK_BAD_INPUT），
    不允许「成功但文件是空的」这种伪交付
"""

from __future__ import annotations

import html
import json
import re
import os
import shutil
import subprocess
import sys
import tempfile
import time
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


def text_field(params, key, limit):
    value = params.get(key)
    if not isinstance(value, str) or not 0 < len(value.strip()) <= limit:
        raise ValueError(f"{key} 必须为 1–{limit} 字符的文本")
    value = value.strip()
    if re.search(r"[\x00-\x08\x0b\x0c\x0e-\x1f\ud800-\udfff\ufffe\uffff]", value):
        raise ValueError(f"{key} 含无效字符")
    return value


def title_card(params):
    title = html.escape(text_field(params, 'title', 48))
    size = params.get('size', '1024x1024')
    if size not in ('1024x1024', '1536x1024', '1024x1536'):
        raise ValueError('不支持的画布尺寸')
    w, h = size.split('x')
    svg = (f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}">'
           f'<title>{title}</title><rect width="100%" height="100%" fill="midnightblue"/>'
           f'<text x="50%" y="52%" text-anchor="middle" font-family="sans-serif" '
           f'font-size="{min(84, int(w) // (len(params["title"].strip()) + 2))}" fill="white">{title}</text></svg>')
    return 'cover.svg', 'image/svg+xml', svg


def sqlite_schema(params):
    table = text_field(params, 'table', 64)
    columns = text_field(params, 'columns', 2048).splitlines()
    identifier = r'[A-Za-z_][A-Za-z0-9_]{0,63}'
    if not re.fullmatch(identifier, table) or table.lower().startswith('sqlite_'):
        raise ValueError('无效的 SQLite 表名')
    fields = []
    seen = set()
    for line in columns:
        match = re.fullmatch(fr'({identifier})\s+(INTEGER|TEXT|REAL|BLOB|NUMERIC)', line.strip(), re.I | re.ASCII)
        if not match or match[1].lower() in seen:
            raise ValueError('每行填写唯一列名和 SQLite 类型，例如 name TEXT')
        seen.add(match[1].lower())
        fields.append(f'  "{match[1]}" {match[2].upper()}')
    return 'schema.sql', 'application/sql', f'CREATE TABLE "{table}" (\n' + ',\n'.join(fields) + '\n);\n'


def api_contract(params):
    path = text_field(params, 'path', 256)
    if not re.fullmatch(r'/(?:[A-Za-z0-9_-]+(?:/[A-Za-z0-9_-]+)*)?', path):
        raise ValueError('请输入静态端点路径，例如 /items')
    title = text_field(params, 'title', 128)
    contract = {'openapi': '3.1.0', 'info': {'title': title, 'version': '1.0.0'},
                'paths': {path: {'get': {'responses': {'200': {'description': 'OK'}}}}}}
    return 'openapi.json', 'application/json', json.dumps(contract, ensure_ascii=False, indent=2)


def static_page(params):
    title = html.escape(text_field(params, 'title', 128))
    paragraphs = ''.join(f'<p>{html.escape(line)}</p>' for line in text_field(params, 'content', 8192).splitlines() if line.strip())
    page = (f'<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" '
            f'content="width=device-width,initial-scale=1"><title>{title}</title></head>'
            f'<body><main><h1>{title}</h1>{paragraphs}</main></body></html>')
    return 'index.html', 'text/html', page


OFFLINE_ACTIONS = {
    'image-design': ('design', title_card), 'database-design': ('schema', sqlite_schema),
    'backend-dev': ('openapi', api_contract), 'frontend-dev': ('page', static_page),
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
        if pack_id in OFFLINE_ACTIONS:
            expected, generate = OFFLINE_ACTIONS[pack_id]
            if action != expected:
                raise ValueError(f"未知动作 {action}，可选 {expected}")
            name, mime, content = generate(params)
            out = output_dir / name
            with out.open('x', encoding='utf-8', newline='\n') as stream:
                stream.write(content)
            result = {'ok': True, 'files': [{'name': name, 'path': str(out), 'mime': mime}],
                      'preview': {'kind': 'none'}, 'summary': f'已生成 {name}'}
        elif pack_id == "audio-editing":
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
