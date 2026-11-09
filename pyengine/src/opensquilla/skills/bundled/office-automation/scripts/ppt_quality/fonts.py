from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path

from PIL import ImageFont


@dataclass(frozen=True)
class FontChoice:
    requested: str
    family: str
    path: str
    pdf_names: tuple[str, ...]
    fell_back: bool


class FontResolver:
    def __init__(self, windows_fonts: Path | None = None) -> None:
        root = windows_fonts or Path("C:/Windows/Fonts")
        self._fonts = {
            "microsoft yahei": ("Microsoft YaHei", root / "msyh.ttc", ("MicrosoftYaHei",)),
            "simhei": ("SimHei", root / "simhei.ttf", ("SimHei",)),
            "simsun": ("SimSun", root / "simsun.ttc", ("SimSun",)),
            "georgia": ("Georgia", root / "georgia.ttf", ("Georgia",)),
            "arial": ("Arial", root / "arial.ttf", ("Arial",)),
        }

    def resolve(self, requested: str) -> FontChoice:
        key = requested.strip().casefold()
        aliases = {
            "微软雅黑": "microsoft yahei",
            "黑体": "simhei",
            "宋体": "simsun",
        }
        key = aliases.get(key, key)
        if key in self._fonts:
            family, path, pdf_names = self._fonts[key]
            if path.is_file():
                return FontChoice(requested, family, str(path), pdf_names, False)
        family, path, pdf_names = self._fonts["microsoft yahei"]
        if not path.is_file():
            raise FileNotFoundError("Microsoft YaHei is required as the explicit final fallback")
        return FontChoice(requested, family, str(path), pdf_names, True)

    def load(self, choice: FontChoice, size_px: int) -> ImageFont.FreeTypeFont:
        return ImageFont.truetype(choice.path, size_px)
