"""Request-level entry points for outline decks and manifest-free deck checks."""

from __future__ import annotations

import json
import os
from pathlib import Path
from typing import Any

from errors import OfficeError
from ooxml_common import artifact

from ppt_quality.corrections import correct_deck
from ppt_quality.deck_check import check_pptx
from ppt_quality.drawing import build_presentation
from ppt_quality.outline_deck import assert_text_fits, build_outline_deck


def _load_outline(outline: dict[str, Any] | None, outline_path: str | None) -> dict[str, Any]:
    if (outline is None) == (outline_path is None):
        raise OfficeError(
            "INVALID_PARAMS", "outline 与 outline_path 必须二选一（且只能给一个）"
        )
    if outline is not None:
        return outline
    path = Path(str(outline_path)).expanduser().resolve()
    if not path.is_file():
        raise OfficeError("INPUT_NOT_FOUND", f"大纲文件不存在：{path}")
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except (json.JSONDecodeError, UnicodeDecodeError) as exc:
        raise OfficeError("INVALID_JSON", "大纲文件必须是 UTF-8 JSON", details={"error": str(exc)}) from exc


def build_deck_from_outline(
    outline: dict[str, Any] | None,
    output_path: Path | str,
    *,
    outline_path: str | None = None,
    allow_overwrite: bool = False,
    render: bool = True,
    check: bool = True,
    strict: bool = True,
) -> dict[str, Any]:
    """Compile an outline into a .pptx, then prove it with the deck gate.

    ``strict`` (default) refuses to return success when the gate fails, so a caller
    cannot mistake "a file exists" for "a deliverable exists".
    """
    data = _load_outline(outline, outline_path)
    output = Path(output_path).expanduser().resolve()
    if output.suffix.lower() != ".pptx":
        raise OfficeError("UNSUPPORTED_FORMAT", "大纲生成仅输出 .pptx")
    if output.exists() and not allow_overwrite:
        raise OfficeError("OUTPUT_EXISTS", "输出已存在；覆盖须显式设置 allow_overwrite=true")
    output.parent.mkdir(parents=True, exist_ok=True)
    qa_dir = output.parent / f"{output.stem}_qa"
    qa_dir.mkdir(parents=True, exist_ok=True)
    (qa_dir / "outline.json").write_text(
        json.dumps(data, ensure_ascii=False, indent=2), encoding="utf-8"
    )

    deck = build_outline_deck(data, qa_dir / "assets")
    correction = correct_deck(deck)
    assert_text_fits(correction.deck)
    (qa_dir / "corrections.json").write_text(
        json.dumps(correction.actions, ensure_ascii=False, indent=2), encoding="utf-8"
    )

    temporary = output.with_suffix(".outline-tmp.pptx")
    try:
        build_presentation(correction.deck, temporary, qa_dir / "processed")
        os.replace(temporary, output)
    except Exception:
        temporary.unlink(missing_ok=True)
        raise

    report: dict[str, Any] | None = None
    if check:
        report = check_pptx(output, render=render, output_dir=qa_dir)
    summary = report["summary"] if report else None
    result = {
        "backend": "ooxml",
        "scene": correction.deck.scene,
        "output": artifact(output),
        "qa_dir": str(qa_dir),
        "check_path": str(qa_dir / "check.json") if report else None,
        "rendered": bool(render),
        "checked": bool(check),
        "correction_count": len(correction.actions),
        "summary": summary,
        "issues": (report["issues"] if report else [])[:10],
    }
    if strict and summary is not None and not summary["passed"]:
        raise OfficeError(
            "DECK_CHECK_FAILED",
            "产物未通过验收检查；先修内容或版式，不要交付",
            details={
                "summary": summary,
                "issues": (report["issues"] if report else [])[:12],
                "check_path": str(qa_dir / "check.json"),
            },
        )
    return result


def check_deck(
    input_path: Path | str,
    *,
    output_dir: Path | str | None = None,
    render: bool = True,
) -> dict[str, Any]:
    path = Path(input_path).expanduser().resolve()
    if path.suffix.lower() != ".pptx":
        raise OfficeError("UNSUPPORTED_FORMAT", "验收检查仅接受 .pptx")
    target = (
        Path(output_dir).expanduser().resolve()
        if output_dir
        else path.parent / f"{path.stem}_qa"
    )
    report = check_pptx(path, render=render, output_dir=target)
    return {
        "input": artifact(path),
        "qa_dir": str(target),
        "check_path": str(target / "check.json"),
        "rendered": bool(render),
        "summary": report["summary"],
        "issues": report["issues"][:12],
    }
