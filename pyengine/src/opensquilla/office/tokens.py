"""设计令牌：颜色、字阶、间距、圆角 + 字体可用性探测。

三套模板（正式汇报 / 产品发布 / 数据报表）只在令牌上不同，生成器读令牌，
所以「同一模板出来的文档风格统一」是结构保证，而不是每处手写常量。

字体处理的两条硬规则：

1. **先探测再声明**。令牌里写的是「想要的字体」，实际字体会经
   :func:`resolve_typography` 换成机器上真的有的字体，并把替换记进 warnings；
   这样不会出现「文件里写了微软雅黑、打开却回退成宋体」的静默事故。
2. **CJK 必须有落点**。一个中文字体都找不到时直接报 ``MISSING_FONT``，
   而不是生成一堆豆腐块。
"""

from __future__ import annotations

import os
import sys
from dataclasses import dataclass
from pathlib import Path

from opensquilla.office.errors import CODE_MISSING_FONT, OfficeRenderError

# ---------------------------------------------------------------------------
# 字体探测
# ---------------------------------------------------------------------------

#: 家族名 → 该家族在磁盘上可能的文件名（小写比较）。
_FONT_FILES: dict[str, tuple[str, ...]] = {
    "microsoft yahei": ("msyh.ttc", "msyh.ttf"),
    "microsoft yahei light": ("msyhl.ttc",),
    "dengxian": ("deng.ttf",),
    "simhei": ("simhei.ttf",),
    "simsun": ("simsun.ttc",),
    "kaiti": ("simkai.ttf",),
    "fangsong": ("simfang.ttf",),
    "noto sans sc": ("notosanssc-vf.ttf", "notosanssc-regular.otf"),
    "source han sans sc": ("sourcehansanssc-regular.otf", "notosanssc-vf.ttf"),
    "pingfang sc": ("pingfang.ttc",),
    "segoe ui": ("segoeui.ttf",),
    "segoe ui semibold": ("seguisb.ttf",),
    "arial": ("arial.ttf",),
    "arial black": ("ariblk.ttf",),
    "calibri": ("calibri.ttf",),
    "cambria": ("cambria.ttc",),
    "georgia": ("georgia.ttf",),
    "times new roman": ("times.ttf",),
    "consolas": ("consola.ttf",),
    "cascadia code": ("cascadiacode.ttf", "cascadia.ttf"),
}

#: 拉丁字体回退链。
_LATIN_FALLBACK: tuple[str, ...] = ("Segoe UI", "Arial", "Helvetica", "DejaVu Sans")
#: 中文字体回退链。顺序按 Windows/WPS 上的实际观感排。
_CJK_FALLBACK: tuple[str, ...] = (
    "Microsoft YaHei",
    "DengXian",
    "Noto Sans SC",
    "Source Han Sans SC",
    "SimHei",
    "PingFang SC",
    "SimSun",
)


def font_dirs() -> tuple[Path, ...]:
    """返回本机字体目录（按平台）。"""

    dirs: list[Path] = []
    if sys.platform == "win32":
        windir = os.environ.get("WINDIR") or "C:\\Windows"
        dirs.append(Path(windir) / "Fonts")
        local = os.environ.get("LOCALAPPDATA")
        if local:
            dirs.append(Path(local) / "Microsoft" / "Windows" / "Fonts")
    elif sys.platform == "darwin":
        dirs.extend([Path("/System/Library/Fonts"), Path("/Library/Fonts")])
        dirs.append(Path.home() / "Library" / "Fonts")
    else:
        dirs.extend([Path("/usr/share/fonts"), Path("/usr/local/share/fonts")])
        dirs.append(Path.home() / ".fonts")
    return tuple(d for d in dirs if d.is_dir())


def font_file(family: str) -> Path | None:
    """家族名 → 本机字体文件路径；找不到返回 ``None``。"""

    names = _FONT_FILES.get(family.strip().lower())
    if not names:
        # 允许直接传文件名（例如 "msyhbd.ttc"）
        direct = family.strip().lower()
        for directory in font_dirs():
            candidate = directory / direct
            if candidate.is_file():
                return candidate
        return None
    for directory in font_dirs():
        for name in names:
            candidate = directory / name
            if candidate.is_file():
                return candidate
    return None


def is_font_available(family: str) -> bool:
    """本机是否有这个字体家族。"""

    return font_file(family) is not None


def resolve_font(family: str, *, chain: tuple[str, ...]) -> tuple[str, str | None]:
    """在回退链里找第一个可用字体。

    Returns:
        ``(实际使用的家族名, 警告文本或 None)``。请求的字体可用时警告为 ``None``。
    """

    requested = family.strip()
    if requested and is_font_available(requested):
        return requested, None
    for candidate in chain:
        if is_font_available(candidate):
            if not requested:
                return candidate, None
            return candidate, f"字体「{requested}」在本机不存在，已改用「{candidate}」"
    return "", f"字体「{requested}」与回退链都不可用"


# ---------------------------------------------------------------------------
# 令牌结构
# ---------------------------------------------------------------------------


@dataclass(frozen=True)
class Palette:
    """一套颜色。命名沿用界面令牌（bg/surface/ink/...），文档与 UI 同源。"""

    bg: str
    surface: str
    ink: str
    ink_muted: str
    primary: str
    primary_soft: str
    accent: str
    accent_soft: str
    border: str
    positive: str
    negative: str
    warning: str
    #: 图表系列色，按顺序取。
    series: tuple[str, ...]
    #: 深色版面（封面/章节页）的底色与前景色。
    dark_bg: str
    dark_ink: str
    dark_ink_muted: str


@dataclass(frozen=True)
class TypeScale:
    """字阶（磅值）。同一套模板的所有文字都从这里取。"""

    latin: str
    cjk: str
    mono: str
    title: float
    h1: float
    h2: float
    h3: float
    body: float
    small: float
    caption: float
    eyebrow: float
    line_spacing: float


@dataclass(frozen=True)
class Spacing:
    """间距与圆角（磅）。``base`` 是 4 磅栅格。"""

    xs: float = 3
    sm: float = 6
    md: float = 12
    lg: float = 20
    xl: float = 30
    xxl: float = 44
    radius_sm: float = 2
    radius_md: float = 6
    radius_lg: float = 12


@dataclass(frozen=True)
class PageTokens:
    """页面几何（英寸）。"""

    width_in: float
    height_in: float
    margin_in: float
    gutter_in: float


@dataclass(frozen=True)
class DesignTokens:
    """一整套设计令牌。"""

    id: str
    label: str
    palette: Palette
    type_scale: TypeScale
    spacing: Spacing
    page: PageTokens
    #: 表格斑马纹透明度（0–1，1=完全不透明）。
    band_alpha: float = 0.35
    #: 是否使用圆角卡片（产品发布用得多，正式汇报不用）。
    rounded: bool = False
    #: 额外警告（字体替换等运行期信息），由 :func:`resolve_typography` 填充。
    warnings: tuple[str, ...] = ()

    def with_warnings(self, warnings: list[str]) -> DesignTokens:
        if not warnings:
            return self
        return DesignTokens(
            id=self.id,
            label=self.label,
            palette=self.palette,
            type_scale=self.type_scale,
            spacing=self.spacing,
            page=self.page,
            band_alpha=self.band_alpha,
            rounded=self.rounded,
            warnings=tuple([*self.warnings, *warnings]),
        )


def resolve_typography(tokens: DesignTokens) -> DesignTokens:
    """把令牌里的字体换成机器上真实存在的字体，替换写进 warnings。

    Raises:
        OfficeRenderError: 中文字体一个都找不到（``MISSING_FONT``）。
    """

    latin, latin_note = resolve_font(tokens.type_scale.latin, chain=_LATIN_FALLBACK)
    cjk, cjk_note = resolve_font(tokens.type_scale.cjk, chain=_CJK_FALLBACK)
    mono, mono_note = resolve_font(tokens.type_scale.mono, chain=(*_LATIN_FALLBACK, "Consolas"))
    warnings = [note for note in (latin_note, cjk_note, mono_note) if note]
    if not cjk:
        raise OfficeRenderError(
            CODE_MISSING_FONT,
            "本机找不到任何可用的中文字体，无法生成中文文档",
            remedy="安装微软雅黑/等线/思源黑体之一，或把内容改成纯英文",
            details={"requested": tokens.type_scale.cjk, "searched": list(font_dirs_str())},
        )
    if not latin:
        latin = cjk
        warnings.append("本机没有拉丁字体，西文将用中文字体的西文字形")
    if not mono:
        mono = latin

    base = tokens.type_scale
    return DesignTokens(
        id=tokens.id,
        label=tokens.label,
        palette=tokens.palette,
        type_scale=TypeScale(
            latin=latin,
            cjk=cjk,
            mono=mono,
            title=base.title,
            h1=base.h1,
            h2=base.h2,
            h3=base.h3,
            body=base.body,
            small=base.small,
            caption=base.caption,
            eyebrow=base.eyebrow,
            line_spacing=base.line_spacing,
        ),
        spacing=tokens.spacing,
        page=tokens.page,
        band_alpha=tokens.band_alpha,
        rounded=tokens.rounded,
        warnings=tokens.warnings,
    ).with_warnings(warnings)


def font_dirs_str() -> tuple[str, ...]:
    return tuple(str(d) for d in font_dirs())


# ---------------------------------------------------------------------------
# 三套模板的令牌
# ---------------------------------------------------------------------------

_FORMAL = DesignTokens(
    id="formal-report",
    label="正式汇报",
    palette=Palette(
        bg="FFFFFF",
        surface="F4F6F9",
        ink="1B2430",
        ink_muted="5A6675",
        primary="123B6D",
        primary_soft="E7EDF5",
        accent="B08A3E",
        accent_soft="F6EFDF",
        border="D5DCE5",
        positive="2E7D53",
        negative="B3261E",
        warning="A05A00",
        series=("123B6D", "B08A3E", "2F7E7A", "7A8CA3", "9C5A3C", "4B6B8A"),
        dark_bg="0F2A4A",
        dark_ink="FFFFFF",
        dark_ink_muted="C6D2E0",
    ),
    type_scale=TypeScale(
        latin="Georgia",
        cjk="SimSun",
        mono="Consolas",
        title=40,
        h1=26,
        h2=19,
        h3=14,
        body=11,
        small=9.5,
        caption=8.5,
        eyebrow=9,
        line_spacing=1.45,
    ),
    spacing=Spacing(),
    page=PageTokens(width_in=13.333, height_in=7.5, margin_in=0.92, gutter_in=0.35),
    band_alpha=0.5,
    rounded=False,
)

_PRODUCT = DesignTokens(
    id="product-launch",
    label="产品发布",
    palette=Palette(
        bg="FFFFFF",
        surface="F5F7FF",
        ink="111420",
        ink_muted="5C6478",
        primary="3A5BFF",
        primary_soft="E8EDFF",
        accent="00C2A8",
        accent_soft="DFF8F4",
        border="DCE2F2",
        positive="12B76A",
        negative="E5484D",
        warning="D97706",
        series=("3A5BFF", "00C2A8", "8B5CF6", "F59E0B", "EC4899", "0EA5E9"),
        dark_bg="0B0F1F",
        dark_ink="FFFFFF",
        dark_ink_muted="A9B2C8",
    ),
    type_scale=TypeScale(
        latin="Segoe UI",
        cjk="Microsoft YaHei",
        mono="Cascadia Code",
        title=54,
        h1=32,
        h2=22,
        h3=15,
        body=12.5,
        small=10.5,
        caption=9,
        eyebrow=10,
        line_spacing=1.32,
    ),
    spacing=Spacing(radius_sm=4, radius_md=10, radius_lg=18),
    page=PageTokens(width_in=13.333, height_in=7.5, margin_in=0.85, gutter_in=0.32),
    band_alpha=0.28,
    rounded=True,
)

_DATA = DesignTokens(
    id="data-report",
    label="数据报表",
    palette=Palette(
        bg="FFFFFF",
        surface="F7F9FC",
        ink="1A1F29",
        ink_muted="616B7C",
        primary="1F6FEB",
        primary_soft="E9F1FE",
        accent="F2994A",
        accent_soft="FDF0E3",
        border="E1E6EF",
        positive="1E9E6A",
        negative="D64545",
        warning="B7791F",
        series=("1F6FEB", "F2994A", "2CB1A6", "7C6BE8", "D64545", "8C9AAF"),
        dark_bg="101828",
        dark_ink="FFFFFF",
        dark_ink_muted="B9C2D0",
    ),
    type_scale=TypeScale(
        latin="Segoe UI",
        cjk="Microsoft YaHei",
        mono="Consolas",
        title=34,
        h1=22,
        h2=16,
        h3=12.5,
        body=10,
        small=8.5,
        caption=7.5,
        eyebrow=8.5,
        line_spacing=1.35,
    ),
    spacing=Spacing(radius_sm=2, radius_md=4, radius_lg=8),
    page=PageTokens(width_in=13.333, height_in=7.5, margin_in=0.8, gutter_in=0.3),
    band_alpha=0.22,
    rounded=False,
)


def default_tokens() -> dict[str, DesignTokens]:
    """模板 id → 令牌。"""

    return {t.id: t for t in (_FORMAL, _PRODUCT, _DATA)}


__all__ = [
    "DesignTokens",
    "PageTokens",
    "Palette",
    "Spacing",
    "TypeScale",
    "default_tokens",
    "font_dirs",
    "font_dirs_str",
    "font_file",
    "is_font_available",
    "resolve_font",
    "resolve_typography",
]
