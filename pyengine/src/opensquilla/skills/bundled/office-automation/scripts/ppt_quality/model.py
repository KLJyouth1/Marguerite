from __future__ import annotations

import json
from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Any


@dataclass
class Element:
    id: str
    kind: str
    box: tuple[int, int, int, int]
    z: int = 0
    fill: str | None = None
    text: str | None = None
    font_family: str = "Microsoft YaHei"
    font_size: float = 18
    font_color: str = "#17233D"
    background: str = "#FFFFFF"
    bold: bool = False
    align: str = "left"
    valign: str = "top"
    role: str = "content"
    meta: dict[str, Any] = field(default_factory=dict)

    def to_dict(self) -> dict[str, Any]:
        result = asdict(self)
        result["box"] = list(self.box)
        return result


@dataclass
class SlideSpec:
    name: str
    elements: list[Element]
    background: str = "#FFFFFF"

    def to_dict(self) -> dict[str, Any]:
        return {
            "name": self.name,
            "background": self.background,
            "elements": [element.to_dict() for element in self.elements],
        }


@dataclass
class DeckSpec:
    scene: str
    title: str
    slides: list[SlideSpec]
    width: int = 12_192_000
    height: int = 6_858_000
    dpi: int = 144

    def to_manifest(self) -> dict[str, Any]:
        return {
            "scene": self.scene,
            "title": self.title,
            "dpi": self.dpi,
            "page": {"width": self.width, "height": self.height},
            "slides": [slide.to_dict() for slide in self.slides],
        }

    def write_manifest(self, path: Path) -> None:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(
            json.dumps(self.to_manifest(), ensure_ascii=False, indent=2), encoding="utf-8"
        )
