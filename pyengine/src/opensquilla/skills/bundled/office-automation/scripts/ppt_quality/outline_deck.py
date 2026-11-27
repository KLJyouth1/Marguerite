"""Outline to deck: compiles a structured JSON outline into integer-EMU DrawingML.

The three scene builders (academic/product/retro) are hand-written decks with fixed
copy. This module is the general path: the agent supplies only content and a theme,
the layout engine owns geometry, typography and page rhythm. Anything that does not
fit is rejected at build time (``OUTLINE_TEXT_OVERFLOW``) instead of being written
into a file someone has to discover visually later.
"""

from __future__ import annotations

import random
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Callable

from PIL import Image, ImageDraw, ImageFilter

from errors import OfficeError
from ppt_quality.model import DeckSpec, Element, SlideSpec

PAGE_W = 12_192_000
PAGE_H = 6_858_000
MARGIN = 731_520
CONTENT_W = PAGE_W - 2 * MARGIN
KICKER_Y = 411_480
TITLE_Y = 640_080
TITLE_H = 740_410
RULE_Y = 1_447_800
LEAD_Y = 1_549_400
LEAD_H = 463_550
BODY_Y = 2_108_200
BODY_H = 4_064_000
BODY_BOTTOM = BODY_Y + BODY_H
FOOTER_RULE_Y = 6_286_500
FOOTER_TEXT_Y = 6_400_800

TITLE_FONT = "Microsoft YaHei"
BODY_FONT = "Microsoft YaHei"

THEMES: dict[str, dict[str, Any]] = {
    "research": {
        "scene": "research_review",
        "label": "研究评审",
        "bg": "#F4F6F9",
        "surface": "#FFFFFF",
        "ink": "#111B2E",
        "muted": "#5B677A",
        "primary": "#17365D",
        "accent": "#B23B00",
        "accent_on_primary": "#FF9A4D",
        "accent_text": "#FFFFFF",
        "on_primary": "#FFFFFF",
        "on_primary_muted": "#C9D6E4",
        "cover_bg": "#101E33",
        "cover_ink": "#FFFFFF",
        "cover_muted": "#B9CBDE",
        "cover_accent": "#FF9A4D",
        "rule": "#D8E0E9",
        "chart_ink": "#243247",
        "chart_colors": ["#17365D", "#B23B00", "#7E93AC"],
        "art": True,
        "art_colors": ["#0E1B2E", "#1F3A5C", "#E8730C", "#3E7CB1"],
    },
    "pitch": {
        "scene": "product_pitch",
        "label": "产品发布",
        "bg": "#0A0A0F",
        "surface": "#16161F",
        "ink": "#F5F6FA",
        "muted": "#A3A9BD",
        "primary": "#4F3FE0",
        "accent": "#3DDC97",
        "accent_on_primary": "#3DDC97",
        "accent_text": "#0A0A0F",
        "on_primary": "#FFFFFF",
        "on_primary_muted": "#D6D2FF",
        "cover_bg": "#0A0A0F",
        "cover_ink": "#FFFFFF",
        "cover_muted": "#A3A9BD",
        "cover_accent": "#3DDC97",
        "rule": "#26263A",
        "chart_ink": "#F5F6FA",
        "chart_colors": ["#6D5DFB", "#3DDC97", "#9AA0B4"],
        "art": True,
        "art_colors": ["#0A0A0F", "#1B1636", "#6D5DFB", "#3DDC97"],
    },
    "retro": {
        "scene": "project_retro",
        "label": "项目复盘",
        "bg": "#EDF1F3",
        "surface": "#FFFFFF",
        "ink": "#1E282D",
        "muted": "#55636A",
        "primary": "#263238",
        "accent": "#00695C",
        "accent_on_primary": "#5FD3C4",
        "accent_text": "#FFFFFF",
        "on_primary": "#FFFFFF",
        "on_primary_muted": "#CBD8DA",
        "cover_bg": "#263238",
        "cover_ink": "#FFFFFF",
        "cover_muted": "#C3D0D3",
        "cover_accent": "#5FD3C4",
        "rule": "#D2DBDE",
        "chart_ink": "#263238",
        "chart_colors": ["#00695C", "#B26A00", "#B3261E"],
        "art": False,
        "art_colors": ["#263238", "#2F3E44", "#00897B", "#FFB300"],
    },
}

LIMITS = {
    "title": 40,
    "lead": 90,
    "bullet": 80,
    "card_title": 16,
    "card_body": 110,
    "metric": 14,
    "table_cell": 22,
    "point": 60,
    "quote": 120,
    "note": 140,
}


class OutlineError(OfficeError):
    def __init__(self, message: str, **details: Any) -> None:
        super().__init__("OUTLINE_INVALID", message, details=details or None)


@dataclass(frozen=True)
class _Ctx:
    theme: dict[str, Any]
    theme_key: str
    page_no: int
    total: int
    deck_title: str
    footer: str
    art: Path | None


def _text(
    element_id: str,
    text: str,
    box: tuple[int, int, int, int],
    *,
    size: float,
    color: str,
    background: str,
    family: str = BODY_FONT,
    bold: bool = False,
    align: str = "left",
    valign: str = "top",
    z: int = 10,
    min_size: float = 11,
) -> Element:
    return Element(
        id=element_id,
        kind="text",
        box=box,
        z=z,
        text=text,
        font_family=family,
        font_size=size,
        font_color=color,
        background=background,
        bold=bold,
        align=align,
        valign=valign,
        meta={"min_font_size": min_size, "fit_strategy": "shrink"},
    )


def _shape(
    element_id: str,
    box: tuple[int, int, int, int],
    fill: str,
    *,
    shape: str = "rect",
    z: int = 1,
) -> Element:
    return Element(id=element_id, kind="shape", box=box, z=z, fill=fill, meta={"shape": shape})


def _require_str(page: dict[str, Any], key: str, *, limit: int, path: str) -> str:
    value = page.get(key)
    if not isinstance(value, str) or not value.strip():
        raise OutlineError(f"{path}.{key} 必须是非空字符串", field=f"{path}.{key}")
    if len(value) > limit:
        raise OutlineError(
            f"{path}.{key} 超过 {limit} 字（实际 {len(value)}）：内容请拆页或精简",
            field=f"{path}.{key}",
            limit=limit,
            actual=len(value),
        )
    return value


def _require_list(page: dict[str, Any], key: str, *, low: int, high: int, path: str) -> list:
    value = page.get(key)
    if not isinstance(value, list) or not low <= len(value) <= high:
        raise OutlineError(
            f"{path}.{key} 必须是 {low}..{high} 项的数组",
            field=f"{path}.{key}",
            actual=len(value) if isinstance(value, list) else None,
        )
    return value


def _validate_page(page: Any, index: int) -> dict[str, Any]:
    path = f"slides[{index}]"
    if not isinstance(page, dict):
        raise OutlineError(f"{path} 必须是对象", field=path)
    page_type = page.get("type")
    if page_type not in BUILDERS:
        raise OutlineError(
            f"{path}.type 不支持：{page_type!r}",
            field=f"{path}.type",
            supported=sorted(BUILDERS),
        )
    normalized = dict(page)
    if page_type not in {"section", "quote"}:
        normalized["title"] = _require_str(page, "title", limit=LIMITS["title"], path=path)
    if "lead" in page and page["lead"] is not None:
        normalized["lead"] = _require_str(page, "lead", limit=LIMITS["lead"], path=path)
    for key in ("subtitle", "meta", "kicker", "number", "quote", "attribution", "note", "label"):
        value = page.get(key)
        if value is not None and not isinstance(value, str):
            raise OutlineError(f"{path}.{key} 必须是字符串", field=f"{path}.{key}")

    if page_type == "agenda" or page_type == "bullets":
        items = _require_list(page, "items" if page_type == "agenda" else "bullets", low=2, high=6, path=path)
        for item_index, item in enumerate(items):
            if not isinstance(item, str) or not item.strip() or len(item) > LIMITS["bullet"]:
                raise OutlineError(
                    f"{path}[{item_index}] 必须是 1..{LIMITS['bullet']} 字的非空字符串",
                    field=f"{path}[{item_index}]",
                )
    if page_type == "cards":
        cards = _require_list(page, "cards", low=2, high=4, path=path)
        for card_index, card in enumerate(cards):
            if not isinstance(card, dict):
                raise OutlineError(f"{path}.cards[{card_index}] 必须是对象", field=f"{path}.cards[{card_index}]")
            card_path = f"{path}.cards[{card_index}]"
            _require_str(card, "title", limit=LIMITS["card_title"], path=card_path)
            _require_str(card, "body", limit=LIMITS["card_body"], path=card_path)
            if card.get("metric") is not None:
                _require_str(card, "metric", limit=LIMITS["metric"], path=card_path)
    if page_type == "data":
        chart = page.get("chart")
        if not isinstance(chart, dict):
            raise OutlineError(f"{path}.chart 必须是对象", field=f"{path}.chart")
        categories = chart.get("categories")
        series = chart.get("series")
        if not isinstance(categories, list) or not 2 <= len(categories) <= 8:
            raise OutlineError(f"{path}.chart.categories 必须是 2..8 项数组", field=f"{path}.chart.categories")
        if not isinstance(series, list) or not 1 <= len(series) <= 3:
            raise OutlineError(f"{path}.chart.series 必须是 1..3 项数组", field=f"{path}.chart.series")
        for series_index, item in enumerate(series):
            if not isinstance(item, dict) or not isinstance(item.get("values"), list):
                raise OutlineError(f"{path}.chart.series[{series_index}] 缺少 values 数组", field=f"{path}.chart.series[{series_index}]")
            if len(item["values"]) != len(categories):
                raise OutlineError(
                    f"{path}.chart.series[{series_index}].values 长度必须等于 categories 长度",
                    field=f"{path}.chart.series[{series_index}].values",
                )
            for value in item["values"]:
                if not isinstance(value, (int, float)) or isinstance(value, bool):
                    raise OutlineError(f"{path}.chart.series[{series_index}] 只接受数值", field=f"{path}.chart.series[{series_index}]")
    if page_type == "table":
        table = page.get("table")
        if not isinstance(table, dict):
            raise OutlineError(f"{path}.table 必须是对象", field=f"{path}.table")
        headers = table.get("headers")
        rows = table.get("rows")
        if not isinstance(headers, list) or not 2 <= len(headers) <= 6:
            raise OutlineError(f"{path}.table.headers 必须是 2..6 项数组", field=f"{path}.table.headers")
        if not isinstance(rows, list) or not 2 <= len(rows) <= 8:
            raise OutlineError(f"{path}.table.rows 必须是 2..8 行", field=f"{path}.table.rows")
        for row_index, row in enumerate(rows):
            if not isinstance(row, list) or len(row) != len(headers):
                raise OutlineError(f"{path}.table.rows[{row_index}] 列数必须等于 headers", field=f"{path}.table.rows[{row_index}]")
            for cell in row:
                cell_text = str(cell)
                if len(cell_text) > LIMITS["table_cell"]:
                    raise OutlineError(
                        f"{path}.table.rows[{row_index}] 单元格超过 {LIMITS['table_cell']} 字",
                        field=f"{path}.table.rows[{row_index}]",
                    )
    if page_type == "comparison":
        sides = []
        for side in ("left", "right"):
            panel = page.get(side)
            if not isinstance(panel, dict):
                raise OutlineError(f"{path}.{side} 必须是对象", field=f"{path}.{side}")
            _require_str(panel, "label", limit=20, path=f"{path}.{side}")
            points = _require_list(panel, "points", low=2, high=4, path=f"{path}.{side}")
            for point_index, point in enumerate(points):
                if not isinstance(point, str) or not point.strip() or len(point) > LIMITS["point"]:
                    raise OutlineError(
                        f"{path}.{side}.points[{point_index}] 必须是 1..{LIMITS['point']} 字",
                        field=f"{path}.{side}.points[{point_index}]",
                    )
            sides.append(panel)
    if page_type == "quote":
        quote = _require_str(page, "quote", limit=LIMITS["quote"], path=path)
        normalized["quote"] = quote
    if "note" in page and page["note"] is not None and len(str(page["note"])) > LIMITS["note"]:
        raise OutlineError(f"{path}.note 超过 {LIMITS['note']} 字", field=f"{path}.note")
    return normalized


def normalize_outline(outline: Any) -> dict[str, Any]:
    if not isinstance(outline, dict):
        raise OutlineError("大纲必须是 JSON 对象", field="<root>")
    title = _require_str(outline, "title", limit=120, path="<root>")
    theme_key = outline.get("theme", "research")
    if theme_key not in THEMES:
        raise OutlineError(
            f"theme 不支持：{theme_key!r}", field="theme", supported=sorted(THEMES)
        )
    slides = outline.get("slides")
    if not isinstance(slides, list) or not 3 <= len(slides) <= 24:
        raise OutlineError(
            "slides 必须是 3..24 页的数组",
            field="slides",
            actual=len(slides) if isinstance(slides, list) else None,
        )
    pages = [_validate_page(page, index) for index, page in enumerate(slides)]
    if pages[0]["type"] != "cover":
        raise OutlineError("第一页必须是 cover", field="slides[0].type")
    if pages[-1]["type"] not in {"closing", "quote"}:
        raise OutlineError("最后一页必须是 closing 或 quote", field=f"slides[{len(pages) - 1}].type")
    return {
        "title": title,
        "theme": theme_key,
        "subtitle": str(outline.get("subtitle") or ""),
        "meta": str(outline.get("meta") or ""),
        "footer": str(outline.get("footer") or title),
        "slides": pages,
    }


def _gradient(size: tuple[int, int], top: tuple[int, int, int], bottom: tuple[int, int, int]) -> Image.Image:
    width, height = size
    image = Image.new("RGB", size)
    draw = ImageDraw.Draw(image)
    for y in range(height):
        ratio = y / max(1, height - 1)
        color = tuple(round(top[i] + (bottom[i] - top[i]) * ratio) for i in range(3))
        draw.line((0, y, width, y), fill=color)
    return image


def _rgb(value: str) -> tuple[int, int, int]:
    value = value.lstrip("#")
    return tuple(int(value[index : index + 2], 16) for index in (0, 2, 4))


def _render_artwork(path: Path, colors: list[str]) -> Path:
    """Deterministic abstract artwork so a cover never depends on a stock photo."""
    width, height = 1600, 1800
    base = _gradient((width, height), _rgb(colors[0]), _rgb(colors[1]))
    overlay = Image.new("RGBA", (width, height), (0, 0, 0, 0))
    draw = ImageDraw.Draw(overlay)
    randomizer = random.Random(f"{colors[0]}-{colors[2]}")
    for index in range(7):
        radius = randomizer.randint(280, 720)
        center = (randomizer.randint(-100, width + 100), randomizer.randint(0, height))
        tint = _rgb(colors[2] if index % 2 else colors[3])
        alpha = randomizer.randint(60, 120)
        draw.ellipse(
            (
                center[0] - radius,
                center[1] - radius,
                center[0] + radius,
                center[1] + radius,
            ),
            fill=(*tint, alpha),
        )
    overlay = overlay.filter(ImageFilter.GaussianBlur(140))
    image = Image.alpha_composite(base.convert("RGBA"), overlay)
    grid = Image.new("RGBA", (width, height), (0, 0, 0, 0))
    grid_draw = ImageDraw.Draw(grid)
    for x in range(0, width, 80):
        grid_draw.line((x, 0, x, height), fill=(255, 255, 255, 16))
    for y in range(0, height, 80):
        grid_draw.line((0, y, width, y), fill=(255, 255, 255, 16))
    image = Image.alpha_composite(image, grid).convert("RGB")
    geometry = Image.new("RGBA", (width, height), (0, 0, 0, 0))
    geometry_draw = ImageDraw.Draw(geometry)
    center = (width * 0.62, height * 0.40)
    for radius in (260, 420, 580, 760):
        geometry_draw.ellipse(
            (center[0] - radius, center[1] - radius, center[0] + radius, center[1] + radius),
            outline=(255, 255, 255, 30),
            width=3,
        )
    accent = _rgb(colors[2])
    geometry_draw.arc(
        (center[0] - 580, center[1] - 580, center[0] + 580, center[1] + 580),
        start=196,
        end=344,
        fill=(*accent, 150),
        width=12,
    )
    for offset in range(0, width, 200):
        geometry_draw.line((offset, 0, offset, height), fill=(255, 255, 255, 10), width=1)
    image = Image.alpha_composite(image.convert("RGBA"), geometry).convert("RGB")
    path.parent.mkdir(parents=True, exist_ok=True)
    image.save(path)
    return path


def _artwork(theme_key: str, theme: dict[str, Any], assets_dir: Path) -> Path:
    return _render_artwork(assets_dir / f"artwork-{theme_key}.png", theme["art_colors"])


def _footer(ctx: _Ctx, background: str) -> list[Element]:
    theme = ctx.theme
    return [
        _shape("footer_rule", (MARGIN, FOOTER_RULE_Y, CONTENT_W, 12_700), theme["rule"], z=1),
        _text(
            "footer_left",
            ctx.footer,
            (MARGIN, FOOTER_TEXT_Y, 7_200_000, 220_000),
            size=9.5,
            color=theme["muted"],
            background=background,
        ),
        _text(
            "footer_page",
            f"{ctx.page_no:02d} / {ctx.total:02d}",
            (PAGE_W - MARGIN - 900_000, FOOTER_TEXT_Y, 900_000, 220_000),
            size=9.5,
            color=theme["muted"],
            background=background,
            align="right",
        ),
    ]


def _heading(page: dict[str, Any], ctx: _Ctx, *, accent: str | None = None) -> list[Element]:
    theme = ctx.theme
    background = theme["bg"]
    elements = [
        _text(
            "kicker",
            str(page.get("kicker") or theme["label"]),
            (MARGIN, KICKER_Y, 8_000_000, 240_000),
            size=10.5,
            color=accent or theme["accent"],
            background=background,
            bold=True,
        ),
        _text(
            "title",
            str(page["title"]),
            (MARGIN, TITLE_Y, CONTENT_W, TITLE_H),
            size=30,
            color=theme["ink"],
            background=background,
            bold=True,
        ),
        _shape("title_rule", (MARGIN, RULE_Y, 800_100, 50_800), accent or theme["accent"], z=2),
    ]
    lead = page.get("lead")
    if lead:
        elements.append(
            _text(
                "lead",
                str(lead),
                (MARGIN, LEAD_Y, CONTENT_W - 508_000, LEAD_H),
                size=14.5,
                color=theme["muted"],
                background=background,
            )
        )
    return elements


def _page_cover(page: dict[str, Any], ctx: _Ctx) -> SlideSpec:
    theme = ctx.theme
    background = theme["cover_bg"]
    elements = [
        _text(
            "cover_kicker",
            str(page.get("kicker") or "MARGUERITE · 2026"),
            (MARGIN, 1_066_800, 5_200_000, 260_000),
            size=10.5,
            color=theme["cover_accent"],
            background=background,
            bold=True,
        ),
        _text(
            "cover_title",
            str(page["title"]),
            (MARGIN, 1_501_650, 5_950_000, 1_828_800),
            size=42,
            color=theme["cover_ink"],
            background=background,
            family=TITLE_FONT,
            bold=True,
        ),
        _shape("cover_rule", (MARGIN, 3_467_100, 914_400, 76_200), theme["accent"], z=2),
        _text(
            "cover_subtitle",
            str(page.get("subtitle") or ""),
            (MARGIN, 3_695_700, 5_950_000, 762_000),
            size=16,
            color=theme["cover_muted"],
            background=background,
        ),
        _text(
            "cover_meta",
            str(page.get("meta") or ""),
            (MARGIN, 5_334_900, 5_200_000, 304_800),
            size=11.5,
            color=theme["cover_muted"],
            background=background,
        ),
    ]
    if ctx.art is not None:
        elements.append(
            _shape("art_rule", (7_055_000, 1_066_800, 38_100, 4_724_400), theme["accent"], z=2)
        )
        elements.append(
            Element(
                id="cover_art",
                kind="image",
                box=(7_170_720, 1_066_800, 4_191_840, 4_724_400),
                z=1,
                meta={"path": str(ctx.art), "mode": "cover", "focus_x": 0.5, "focus_y": 0.5},
            )
        )
    return SlideSpec(name=f"cover-{ctx.page_no:02d}", elements=elements, background=background)


def _page_agenda(page: dict[str, Any], ctx: _Ctx) -> SlideSpec:
    theme = ctx.theme
    background = theme["bg"]
    elements = _heading(page, ctx)
    items = [str(item) for item in page["items"]]
    column_width = (CONTENT_W - 508_000) // 2
    row_height = min(1_066_800, BODY_H // 3)
    for index, item in enumerate(items):
        column = index % 2
        row = index // 2
        x = MARGIN + column * (column_width + 508_000)
        y = BODY_Y + row * row_height
        elements.append(
            _text(
                f"agenda_no_{index}",
                f"{index + 1:02d}",
                (x, y + 38_100, 800_100, 457_200),
                size=20,
                color=theme["accent"],
                background=background,
                bold=True,
            )
        )
        elements.append(
            _text(
                f"agenda_item_{index}",
                item,
                (x + 812_800, y + 50_800, column_width - 812_800, 508_000),
                size=16.5,
                color=theme["ink"],
                background=background,
            )
        )
        elements.append(
            _shape(f"agenda_rule_{index}", (x, y + 660_400, column_width, 12_700), theme["rule"], z=1)
        )
    elements.extend(_footer(ctx, background))
    return SlideSpec(name=f"agenda-{ctx.page_no:02d}", elements=elements, background=background)


def _page_section(page: dict[str, Any], ctx: _Ctx) -> SlideSpec:
    theme = ctx.theme
    background = theme["primary"]
    number = str(page.get("number") or f"{ctx.page_no:02d}")
    elements = [
        _text(
            "section_no",
            number,
            (MARGIN, 1_600_200, 3_200_000, 2_032_000),
            size=96,
            color=theme["accent_on_primary"],
            background=background,
            family=TITLE_FONT,
            bold=True,
            min_size=48,
        ),
        _text(
            "section_title",
            str(page["title"]),
            (MARGIN, 3_657_600, CONTENT_W - 1_016_000, 914_400),
            size=34,
            color=theme["on_primary"],
            background=background,
            family=TITLE_FONT,
            bold=True,
        ),
        _shape("section_rule", (MARGIN, 4_749_300, 1_016_000, 63_500), theme["accent_on_primary"], z=2),
    ]
    lead = page.get("lead")
    if lead:
        elements.append(
            _text(
                "section_lead",
                str(lead),
                (MARGIN, 4_953_100, CONTENT_W - 2_032_000, 609_600),
                size=15,
                color=theme["on_primary_muted"],
                background=background,
            )
        )
    elements.append(
        _text(
            "section_page",
            f"{ctx.page_no:02d} / {ctx.total:02d}",
            (PAGE_W - MARGIN - 900_000, FOOTER_TEXT_Y, 900_000, 220_000),
            size=9.5,
            color=theme["on_primary_muted"],
            background=background,
            align="right",
        )
    )
    return SlideSpec(name=f"section-{ctx.page_no:02d}", elements=elements, background=background)


def _page_bullets(page: dict[str, Any], ctx: _Ctx) -> SlideSpec:
    theme = ctx.theme
    background = theme["bg"]
    elements = _heading(page, ctx)
    bullets = [str(item) for item in page["bullets"]]
    top = BODY_Y + (304_800 if page.get("lead") else 0)
    row_height = (BODY_BOTTOM - top) // len(bullets)
    text_height = row_height - 76_200
    for index, bullet in enumerate(bullets):
        y = top + index * row_height
        elements.append(
            _shape(f"bullet_dot_{index}", (MARGIN, y + 177_800, 114_300, 114_300), theme["accent"], z=2)
        )
        elements.append(
            _text(
                f"bullet_{index}",
                bullet,
                (MARGIN + 381_000, y + 50_800, CONTENT_W - 381_000, text_height),
                size=17,
                color=theme["ink"],
                background=background,
            )
        )
    elements.extend(_footer(ctx, background))
    return SlideSpec(name=f"bullets-{ctx.page_no:02d}", elements=elements, background=background)


def _page_cards(page: dict[str, Any], ctx: _Ctx) -> SlideSpec:
    theme = ctx.theme
    background = theme["bg"]
    elements = _heading(page, ctx)
    cards = page["cards"]
    gap = 254_000
    card_width = (CONTENT_W - (len(cards) - 1) * gap) // len(cards)
    card_height = 3_302_000
    for index, card in enumerate(cards):
        x = MARGIN + index * (card_width + gap)
        prefix = f"card_{index}"
        elements.append(_shape(f"{prefix}_bg", (x, BODY_Y, card_width, card_height), theme["surface"], z=1))
        elements.append(_shape(f"{prefix}_rule", (x, BODY_Y, card_width, 63_500), theme["accent"], z=2))
        inner_x = x + 304_800
        inner_width = card_width - 609_600
        y = BODY_Y + 355_600
        if card.get("metric"):
            elements.append(
                _text(
                    f"{prefix}_metric",
                    str(card["metric"]),
                    (inner_x, y, inner_width, 711_200),
                    size=34,
                    color=theme["accent"],
                    background=theme["surface"],
                    bold=True,
                    min_size=20,
                )
            )
            y += 787_400
        elements.append(
            _text(
                f"{prefix}_title",
                str(card["title"]),
                (inner_x, y, inner_width, 457_200),
                size=16.5,
                color=theme["ink"],
                background=theme["surface"],
                bold=True,
            )
        )
        elements.append(
            _text(
                f"{prefix}_body",
                str(card["body"]),
                (inner_x, y + 533_400, inner_width, BODY_Y + card_height - 304_800 - (y + 533_400)),
                size=12.5,
                color=theme["muted"],
                background=theme["surface"],
            )
        )
    elements.extend(_footer(ctx, background))
    return SlideSpec(name=f"cards-{ctx.page_no:02d}", elements=elements, background=background)


def _page_data(page: dict[str, Any], ctx: _Ctx) -> SlideSpec:
    theme = ctx.theme
    background = theme["bg"]
    elements = _heading(page, ctx)
    chart = page["chart"]
    chart_width = 6_400_800
    chart_height = 3_302_000
    series = []
    for index, item in enumerate(chart["series"]):
        series.append(
            {
                "name": str(item.get("name") or f"序列 {index + 1}"),
                "values": [float(value) for value in item["values"]],
                "color": str(item.get("color") or theme["chart_colors"][index % len(theme["chart_colors"])]),
            }
        )
    chart_element = Element(
        id="chart",
        kind="chart",
        box=(MARGIN, BODY_Y, chart_width, chart_height),
        z=3,
        font_family=BODY_FONT,
        font_color=theme["chart_ink"],
        background=background,
        meta={
            "categories": [str(item) for item in chart["categories"]],
            "series": series,
            "chart_type": str(chart.get("type") or "column"),
            "legend": bool(chart.get("legend", len(series) > 1)),
            "chart_ink": theme["chart_ink"],
            "data_labels": bool(chart.get("data_labels", True)),
            "number_format": str(chart.get("number_format") or "General"),
            "gap_width": int(chart.get("gap_width") or 60),
        },
    )
    elements.append(chart_element)
    note = page.get("note") or chart.get("note")
    if note:
        elements.append(
            _text(
                "chart_note",
                str(note),
                (MARGIN, BODY_Y + chart_height + 50_800, chart_width, 457_200),
                size=9.5,
                color=theme["muted"],
                background=background,
                min_size=9,
            )
        )
    insights = page.get("insights") or []
    if not isinstance(insights, list):
        raise OutlineError("insights 必须是数组", field=f"slides[{ctx.page_no - 1}].insights")
    x = MARGIN + chart_width + 508_000
    width = PAGE_W - MARGIN - x
    slot = (BODY_BOTTOM - BODY_Y) // max(1, len(insights) or 1)
    for index, insight in enumerate(insights[:3]):
        if not isinstance(insight, dict):
            raise OutlineError("insights 的每一项必须是对象", field=f"slides[{ctx.page_no - 1}].insights[{index}]")
        y = BODY_Y + index * slot
        elements.append(
            _text(
                f"insight_value_{index}",
                str(insight.get("value") or ""),
                (x, y, width, 609_600),
                size=27,
                color=theme["accent"],
                background=background,
                bold=True,
                min_size=16,
            )
        )
        elements.append(
            _text(
                f"insight_label_{index}",
                str(insight.get("label") or ""),
                (x, y + 660_400, width, 558_800),
                size=11.5,
                color=theme["muted"],
                background=background,
                min_size=9,
            )
        )
    elements.extend(_footer(ctx, background))
    return SlideSpec(name=f"data-{ctx.page_no:02d}", elements=elements, background=background)


def _page_comparison(page: dict[str, Any], ctx: _Ctx) -> SlideSpec:
    theme = ctx.theme
    background = theme["bg"]
    elements = _heading(page, ctx)
    gap = 254_000
    panel_width = (CONTENT_W - gap) // 2
    panel_height = 3_048_000
    for side_index, side in enumerate(("left", "right")):
        panel = page[side]
        x = MARGIN + side_index * (panel_width + gap)
        fill = theme["primary"] if side_index == 0 else theme["accent"]
        elements.append(
            _shape(f"{side}_header", (x, BODY_Y, panel_width, 609_600), fill, z=2)
        )
        elements.append(
            _text(
                f"{side}_label",
                str(panel["label"]),
                (x + 228_600, BODY_Y + 101_600, panel_width - 457_200, 406_400),
                size=15,
                color=theme["on_primary"] if side_index == 0 else theme["accent_text"],
                background=fill,
                bold=True,
                valign="middle",
            )
        )
        elements.append(
            _shape(
                f"{side}_body",
                (x, BODY_Y + 609_600, panel_width, panel_height - 609_600),
                theme["surface"],
                z=1,
            )
        )
        points = [str(point) for point in panel["points"]]
        for point_index, point in enumerate(points):
            y = BODY_Y + 800_100 + point_index * 558_800
            elements.append(
                _shape(
                    f"{side}_dot_{point_index}",
                    (x + 228_600, y + 152_400, 76_200, 76_200),
                    theme["accent"] if side_index == 0 else theme["primary"],
                    z=3,
                )
            )
            elements.append(
                _text(
                    f"{side}_point_{point_index}",
                    point,
                    (x + 431_800, y, panel_width - 660_400, 508_000),
                    size=13,
                    color=theme["ink"],
                    background=theme["surface"],
                )
            )
    elements.extend(_footer(ctx, background))
    return SlideSpec(name=f"comparison-{ctx.page_no:02d}", elements=elements, background=background)


def _page_table(page: dict[str, Any], ctx: _Ctx) -> SlideSpec:
    theme = ctx.theme
    background = theme["bg"]
    elements = _heading(page, ctx)
    table = page["table"]
    row_count = len(table["rows"]) + 1
    height = min(3_302_000, row_count * 457_200)
    elements.append(
        Element(
            id="table",
            kind="table",
            box=(MARGIN, BODY_Y, CONTENT_W, height),
            z=3,
            font_family=BODY_FONT,
            font_size=12,
            font_color=theme["ink"],
            background=theme["surface"],
            align="left",
            meta={
                "rows": [[str(cell) for cell in table["headers"]]]
                + [[str(cell) for cell in row] for row in table["rows"]],
                "header_fill": theme["primary"],
                "cell_fill": theme["surface"],
                "font_size": 11,
            },
        )
    )
    note = page.get("note") or table.get("note")
    if note:
        elements.append(
            _text(
                "table_note",
                str(note),
                (MARGIN, BODY_Y + height + 76_200, CONTENT_W, 355_600),
                size=9.5,
                color=theme["muted"],
                background=background,
                min_size=9,
            )
        )
    elements.extend(_footer(ctx, background))
    return SlideSpec(name=f"table-{ctx.page_no:02d}", elements=elements, background=background)


def _page_quote(page: dict[str, Any], ctx: _Ctx) -> SlideSpec:
    theme = ctx.theme
    background = theme["primary"]
    elements = [
        _shape("quote_rule", (MARGIN, 1_905_000, 1_143_000, 76_200), theme["accent_on_primary"], z=2),
        _text(
            "quote_text",
            str(page["quote"]),
            (MARGIN, 2_184_400, CONTENT_W - 1_016_000, 1_981_200),
            size=28,
            color=theme["on_primary"],
            background=background,
            family=TITLE_FONT,
            bold=True,
            min_size=18,
        ),
    ]
    attribution = page.get("attribution")
    if attribution:
        elements.append(
            _text(
                "quote_attribution",
                str(attribution),
                (MARGIN, 4_445_000, CONTENT_W - 1_016_000, 355_600),
                size=12.5,
                color=theme["on_primary_muted"],
                background=background,
            )
        )
    elements.append(
        _text(
            "quote_page",
            f"{ctx.page_no:02d} / {ctx.total:02d}",
            (PAGE_W - MARGIN - 900_000, FOOTER_TEXT_Y, 900_000, 220_000),
            size=9.5,
            color=theme["on_primary_muted"],
            background=background,
            align="right",
        )
    )
    return SlideSpec(name=f"quote-{ctx.page_no:02d}", elements=elements, background=background)


def _page_closing(page: dict[str, Any], ctx: _Ctx) -> SlideSpec:
    theme = ctx.theme
    background = theme["primary"]
    elements = [
        _text(
            "closing_kicker",
            str(page.get("kicker") or theme["label"]),
            (MARGIN, 1_828_800, 6_000_000, 260_000),
            size=10.5,
            color=theme["accent_on_primary"],
            background=background,
            bold=True,
        ),
        _text(
            "closing_title",
            str(page["title"]),
            (MARGIN, 2_209_800, CONTENT_W - 1_016_000, 1_219_200),
            size=38,
            color=theme["on_primary"],
            background=background,
            family=TITLE_FONT,
            bold=True,
        ),
        _shape("closing_rule", (MARGIN, 3_530_600, 1_016_000, 63_500), theme["accent"], z=2),
    ]
    subtitle = page.get("subtitle")
    if subtitle:
        elements.append(
            _text(
                "closing_subtitle",
                str(subtitle),
                (MARGIN, 3_733_900, CONTENT_W - 1_524_000, 609_600),
                size=15,
                color=theme["on_primary_muted"],
                background=background,
            )
        )
    meta = page.get("meta")
    if meta:
        elements.append(
            _text(
                "closing_meta",
                str(meta),
                (MARGIN, 5_334_900, 6_096_000, 304_800),
                size=11,
                color=theme["on_primary_muted"],
                background=background,
            )
        )
    return SlideSpec(name=f"closing-{ctx.page_no:02d}", elements=elements, background=background)


BUILDERS: dict[str, Callable[[dict[str, Any], _Ctx], SlideSpec]] = {
    "cover": _page_cover,
    "agenda": _page_agenda,
    "section": _page_section,
    "bullets": _page_bullets,
    "cards": _page_cards,
    "data": _page_data,
    "comparison": _page_comparison,
    "table": _page_table,
    "quote": _page_quote,
    "closing": _page_closing,
}

PAGE_TYPES = sorted(BUILDERS)


def build_outline_deck(outline: Any, assets_dir: Path) -> DeckSpec:
    meta = normalize_outline(outline)
    theme_key = meta["theme"]
    theme = THEMES[theme_key]
    art = _artwork(theme_key, theme, Path(assets_dir)) if theme["art"] else None
    slides: list[SlideSpec] = []
    total = len(meta["slides"])
    for index, page in enumerate(meta["slides"]):
        ctx = _Ctx(
            theme=theme,
            theme_key=theme_key,
            page_no=index + 1,
            total=total,
            deck_title=meta["title"],
            footer=meta["footer"],
            art=art,
        )
        slides.append(BUILDERS[page["type"]](page, ctx))
    return DeckSpec(scene=theme["scene"], title=meta["title"], slides=slides)


def assert_text_fits(deck: DeckSpec) -> None:
    """Fail the build instead of shipping a slide whose text leaves its box."""
    problems: list[dict[str, Any]] = []
    for index, slide in enumerate(deck.slides):
        for element in slide.elements:
            if element.kind != "text":
                continue
            overflow = float(element.meta.get("overflow_px") or 0.0)
            clipped = bool(element.meta.get("clipped"))
            if overflow > 0.5 or clipped:
                problems.append(
                    {
                        "slide_index": index,
                        "slide": slide.name,
                        "element_id": element.id,
                        "overflow_px": round(overflow, 2),
                        "text": (element.text or "")[:60],
                    }
                )
    if problems:
        raise OfficeError(
            "OUTLINE_TEXT_OVERFLOW",
            "内容在最小字号下仍溢出文本框：请拆页或删减文字（不要改小 min_font_size）",
            details={"problems": problems[:10], "count": len(problems)},
        )


def summarize_outline(outline: Any) -> dict[str, Any]:
    meta = normalize_outline(outline)
    return {
        "title": meta["title"],
        "theme": meta["theme"],
        "page_count": len(meta["slides"]),
        "page_types": [page["type"] for page in meta["slides"]],
        "themes": sorted(THEMES),
        "page_type_schema": {
            "cover": ["title", "subtitle", "meta", "kicker"],
            "agenda": ["title", "items[2..6]"],
            "section": ["number", "title", "lead"],
            "bullets": ["title", "lead", "bullets[2..6]"],
            "cards": ["title", "cards[2..4]{title,body,metric?}"],
            "data": ["title", "chart{categories,series,type}", "insights[{value,label}]", "note"],
            "comparison": ["title", "left{label,points[2..4]}", "right{...}"],
            "table": ["title", "table{headers,rows}", "note"],
            "quote": ["quote", "attribution"],
            "closing": ["title", "subtitle", "meta"],
        },
        "text_limits": LIMITS,
    }
