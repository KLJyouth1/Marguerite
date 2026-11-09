from __future__ import annotations

import json
import os
from collections.abc import Callable
from pathlib import Path
from typing import Any

from errors import OfficeError
from ooxml_common import artifact

from ppt_quality.academic_deck import build_academic_deck
from ppt_quality.audit import audit_manifest
from ppt_quality.corrections import correct_deck
from ppt_quality.drawing import build_presentation
from ppt_quality.model import DeckSpec
from ppt_quality.product_deck import build_product_deck
from ppt_quality.render import render_presentation_with_wps
from ppt_quality.render_corrections import compensate_from_audit
from ppt_quality.retro_deck import build_retro_deck

BUILDERS: dict[str, Callable[..., DeckSpec]] = {
    "academic_competition": build_academic_deck,
    "product_launch": build_product_deck,
    "project_retro": build_retro_deck,
}


def _build(builder: Callable[..., DeckSpec], scene: str, defective: bool) -> DeckSpec:
    if scene == "academic_competition":
        return builder(defective=defective)
    return builder(defective=defective)


def _render_and_audit(
    deck: DeckSpec,
    output: Path,
    qa_dir: Path,
    report_name: str,
    render_dir_name: str = "render",
) -> dict[str, Any]:
    deck.write_manifest(qa_dir / "manifest.json")
    pdf, images = render_presentation_with_wps(output, qa_dir / render_dir_name)
    manifest = deck.to_manifest()
    manifest["pptx_path"] = str(output)
    report = audit_manifest(manifest, pdf, qa_dir / report_name)
    report["rendered_slide_paths"] = [str(path) for path in images]
    return report


def build_quality_deck(
    scene: str,
    output_path: Path | str,
    *,
    allow_overwrite: bool = False,
    render: bool = True,
    refine: bool = True,
    defective: bool = False,
) -> dict[str, Any]:
    if scene not in BUILDERS:
        raise OfficeError(
            "SCENE_NOT_IMPLEMENTED", "该场景尚未实现", details={"supported": sorted(BUILDERS)}
        )
    output = Path(output_path).expanduser().resolve()
    if output.suffix.lower() != ".pptx":
        raise OfficeError("UNSUPPORTED_FORMAT", "高质量演示输出必须为 .pptx")
    if output.exists() and not allow_overwrite:
        raise OfficeError("OUTPUT_EXISTS", "输出已存在；覆盖须显式设置 allow_overwrite=true")
    output.parent.mkdir(parents=True, exist_ok=True)
    qa_dir = output.parent / f"{output.stem}_qa"
    qa_dir.mkdir(parents=True, exist_ok=True)
    builder = BUILDERS[scene]
    initial_deck = _build(builder, scene, defective)
    temporary = output.with_suffix(".quality-tmp.pptx")
    try:
        if defective and render:
            build_presentation(initial_deck, qa_dir / "before.pptx", qa_dir / "before-processed")
            before_report = _render_and_audit(
                initial_deck,
                qa_dir / "before.pptx",
                qa_dir,
                "before-audit.json",
                "before-render",
            )
            (qa_dir / "before-summary.json").write_text(
                json.dumps(before_report["summary"], ensure_ascii=False, indent=2),
                encoding="utf-8",
            )
        correction = correct_deck(initial_deck)
        deck = correction.deck
        actions = list(correction.actions)
        report: dict[str, Any] | None = None
        images: list[str] = []
        if render:
            build_presentation(deck, temporary, qa_dir / "processed")
            os.replace(temporary, output)
            report = _render_and_audit(deck, output, qa_dir, "audit-round1.json")
            images = report["rendered_slide_paths"]
            if refine:
                for round_number in range(2, 5):
                    if report["summary"]["passed"]:
                        break
                    compensation = compensate_from_audit(deck, report)
                    if not compensation.actions:
                        break
                    refined = correct_deck(compensation.deck)
                    deck = refined.deck
                    actions.extend(compensation.actions)
                    actions.extend(refined.actions)
                    build_presentation(deck, temporary, qa_dir / "processed")
                    os.replace(temporary, output)
                    report = _render_and_audit(
                        deck, output, qa_dir, f"audit-round{round_number}.json"
                    )
                    images = report["rendered_slide_paths"]
        else:
            build_presentation(deck, temporary, qa_dir / "processed")
            os.replace(temporary, output)
        (qa_dir / "corrections.json").write_text(
            json.dumps(actions, ensure_ascii=False, indent=2),
            encoding="utf-8",
        )
        if report is not None:
            (qa_dir / "audit-report.json").write_text(
                json.dumps(report, ensure_ascii=False, indent=2),
                encoding="utf-8",
            )
    except Exception:
        temporary.unlink(missing_ok=True)
        raise
    return {
        "scene": scene,
        "backend": "ooxml",
        "rendered": render,
        "output": artifact(output),
        "qa_dir": str(qa_dir),
        "report_path": str(qa_dir / "audit-report.json") if report is not None else None,
        "rendered_slides": images,
        "correction_count": len(actions),
        "summary": report["summary"] if report is not None else None,
    }
