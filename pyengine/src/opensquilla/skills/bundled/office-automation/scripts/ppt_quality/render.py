from __future__ import annotations

from pathlib import Path

import pymupdf
from com_provider import export_pdf


def render_pdf_pages(pdf_path: Path, output_dir: Path, *, dpi: int = 144) -> list[Path]:
    output_dir.mkdir(parents=True, exist_ok=True)
    scale = dpi / 72
    paths: list[Path] = []
    with pymupdf.open(pdf_path) as document:
        for index, page in enumerate(document):
            output = output_dir / f"slide-{index + 1:02d}.png"
            page.get_pixmap(matrix=pymupdf.Matrix(scale, scale), alpha=False).save(output)
            paths.append(output)
    return paths


def render_presentation_with_wps(pptx_path: Path, output_dir: Path) -> tuple[Path, list[Path]]:
    output_dir.mkdir(parents=True, exist_ok=True)
    pdf_path = output_dir / f"{pptx_path.stem}.pdf"
    export_pdf(
        {
            "input_path": str(pptx_path),
            "output_path": str(pdf_path),
            "allow_overwrite": True,
            "application": "wps",
            "timeout_seconds": 120,
        },
        "ppt",
    )
    return pdf_path, render_pdf_pages(pdf_path, output_dir / "slides", dpi=144)
