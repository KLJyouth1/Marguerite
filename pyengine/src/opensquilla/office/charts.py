"""图表渲染：柱状 / 折线 / 饼图 → PNG。

为什么自己画而不装 matplotlib：本机 venv 没有 matplotlib，而装一个新依赖会让
打包体积和内测版离线约束都变差。PIL 是本机已有依赖（Pillow），画柱/线/饼足够。

所有颜色、字号、留白都来自设计令牌，所以同一模板下图表与正文是一套视觉语言。
坐标轴不做「美化性」截断（纵轴不从非零起点偷偷开始），避免夸大数据。
"""

from __future__ import annotations

import math
from pathlib import Path
from typing import Any

from opensquilla.office.blocks import Block
from opensquilla.office.errors import CODE_CHART_INVALID, OfficeRenderError
from opensquilla.office.tokens import DesignTokens, font_file

#: 超采样倍数：先按 2 倍画，再 LANCZOS 缩到目标尺寸，边缘才不毛刺。
_SUPERSAMPLE = 2


def _hex(value: str) -> tuple[int, int, int]:
    raw = value.lstrip("#")
    if len(raw) == 3:
        raw = "".join(ch * 2 for ch in raw)
    if len(raw) != 6:
        raise ValueError(f"非法颜色 {value!r}")
    return tuple(int(raw[i : i + 2], 16) for i in (0, 2, 4))  # type: ignore[return-value]


def _blend(fg: tuple[int, int, int], bg: tuple[int, int, int], alpha: float) -> tuple[int, int, int]:
    alpha = max(0.0, min(1.0, alpha))
    return tuple(round(f * alpha + b * (1 - alpha)) for f, b in zip(fg, bg))  # type: ignore[return-value]


def _load_font(family: str, size: int) -> Any:
    from PIL import ImageFont

    path = font_file(family)
    if path is not None:
        try:
            return ImageFont.truetype(str(path), size=max(8, size))
        except OSError:
            pass
    return ImageFont.load_default()


def _nice_ticks(lo: float, hi: float, count: int = 5) -> list[float]:
    """生成「好看」的刻度（1/2/5 × 10^n 步长）。"""

    if math.isclose(lo, hi):
        hi = lo + 1.0
    raw_step = (hi - lo) / max(1, count - 1)
    magnitude = 10 ** math.floor(math.log10(abs(raw_step))) if raw_step else 1
    for multiplier in (1, 2, 2.5, 5, 10):
        step = multiplier * magnitude
        if step >= raw_step:
            break
    start = math.floor(lo / step) * step
    ticks: list[float] = []
    value = start
    while value <= hi + step * 0.5:
        ticks.append(round(value, 10))
        value += step
    if ticks and ticks[0] > lo:
        ticks.insert(0, ticks[0] - step)
    return ticks


def _fmt_number(value: float) -> str:
    if abs(value) >= 1000:
        return f"{value:,.0f}"
    if math.isclose(value, round(value), abs_tol=1e-9):
        return f"{int(round(value))}"
    return f"{value:.2f}".rstrip("0").rstrip(".")


def render_chart(
    block: Block,
    tokens: DesignTokens,
    out_path: Path,
    *,
    width_px: int = 1600,
    height_px: int = 860,
) -> Path:
    """把图表块渲染成 PNG，返回落盘路径。"""

    from PIL import Image, ImageDraw

    palette = tokens.palette
    scale = _SUPERSAMPLE
    width = width_px * scale
    height = height_px * scale
    bg = _hex(palette.bg)
    ink = _hex(palette.ink)
    ink_muted = _hex(palette.ink_muted)
    border = _hex(palette.border)
    series_colors = [_hex(color) for color in palette.series] or [_hex(palette.primary)]

    image = Image.new("RGB", (width, height), bg)
    draw = ImageDraw.Draw(image)

    title_font = _load_font(tokens.type_scale.cjk if _has_cjk(block) else tokens.type_scale.latin, 30 * scale)
    label_font = _load_font(tokens.type_scale.cjk if _has_cjk(block) else tokens.type_scale.latin, 21 * scale)
    value_font = _load_font(tokens.type_scale.latin, 20 * scale)

    title = block.chart_title or ""
    has_title = bool(title.strip())
    pad = 44 * scale
    if has_title:
        draw.text((pad, 26 * scale), title, font=title_font, fill=ink)

    # 图例占一行（柱/折线）或右侧一列（饼图）。
    legend_items = [item["name"] for item in block.series]
    if block.chart_type == "pie":
        legend_items = list(block.categories)

    if block.chart_type == "pie":
        _draw_pie(image, draw, block, tokens, scale, legend_items, series_colors)
    else:
        top = (26 + 34) * scale if has_title else pad
        _draw_axes_chart(
            image,
            draw,
            block,
            scale,
            palette_colors=(ink, ink_muted, border, bg),
            series_colors=series_colors,
            font_label=label_font,
            font_value=value_font,
            top=top,
        )

    target = out_path
    target.parent.mkdir(parents=True, exist_ok=True)
    # compress_level=6 + optimize=False：PNG 里这几张图会立刻嵌进 OOXML，
    # 再花时间做 zlib 试压换那几 KB 不值得（实测慢 3–5 倍）。
    image.resize((width_px, height_px), Image.LANCZOS).save(
        target, format="PNG", compress_level=6, optimize=False
    )
    return target


def _has_cjk(block: Block) -> bool:
    text = " ".join([block.chart_title, block.caption, *block.categories])
    return any("\u3400" <= ch <= "\u9fff" for ch in text)


def _draw_axes_chart(
    image: Any,
    draw: Any,
    block: Block,
    scale: int,
    *,
    palette_colors: tuple[tuple[int, int, int], tuple[int, int, int], tuple[int, int, int], tuple[int, int, int]],
    series_colors: list[tuple[int, int, int]],
    font_label: Any,
    font_value: Any,
    top: float,
) -> None:
    ink, ink_muted, border, bg = palette_colors
    width, height = image.size

    values = [value for series in block.series for value in series["values"]]
    lo = min(values + [0.0])
    hi = max(values + [0.0])
    if math.isclose(lo, hi):
        hi = lo + 1 if lo >= 0 else lo
        lo = lo - 1 if lo >= 0 else lo
    ticks = _nice_ticks(lo, hi, 5)
    axis_lo, axis_hi = ticks[0], ticks[-1]

    pad_left = 96 * scale
    pad_right = 40 * scale
    pad_bottom = 74 * scale
    pad_top = int(top) + 26 * scale
    plot_left = pad_left
    plot_right = width - pad_right
    plot_top = pad_top
    plot_bottom = height - pad_bottom
    plot_w = max(1, plot_right - plot_left)
    plot_h = max(1, plot_bottom - plot_top)

    def y_of(value: float) -> float:
        span = axis_hi - axis_lo or 1.0
        return plot_bottom - (value - axis_lo) / span * plot_h

    # 网格线 + 纵轴刻度
    for tick in ticks:
        y = y_of(tick)
        draw.line([(plot_left, y), (plot_right, y)], fill=border, width=max(1, scale))
        text = _fmt_number(tick)
        box = draw.textbbox((0, 0), text, font=font_value)
        draw.text(
            (plot_left - 14 * scale - (box[2] - box[0]), y - (box[3] - box[1]) / 2),
            text,
            font=font_value,
            fill=ink_muted,
        )

    # 零线加粗
    if axis_lo < 0 < axis_hi:
        zero_y = y_of(0)
        draw.line([(plot_left, zero_y), (plot_right, zero_y)], fill=ink_muted, width=max(1, scale))

    categories = block.categories
    count = len(categories)
    slot_w = plot_w / max(1, count)

    if block.chart_type == "bar":
        group_count = len(block.series)
        bar_slot = slot_w * 0.68
        bar_w = bar_slot / max(1, group_count)
        base_y = y_of(0)
        for cat_index in range(count):
            group_left = plot_left + slot_w * cat_index + (slot_w - bar_slot) / 2
            for series_index, series in enumerate(block.series):
                value = series["values"][cat_index]
                y = y_of(value)
                x0 = group_left + bar_w * series_index
                x1 = x0 + bar_w * 0.88
                color = series_colors[series_index % len(series_colors)]
                draw.rectangle([x0, min(y, base_y), x1, max(y, base_y)], fill=color)
                label = _fmt_number(value)
                box = draw.textbbox((0, 0), label, font=font_value)
                label_w = box[2] - box[0]
                if bar_w > label_w + 4 * scale:
                    draw.text(
                        (x0 + (x1 - x0 - label_w) / 2, min(y, base_y) - (box[3] - box[1]) - 8 * scale),
                        label,
                        font=font_value,
                        fill=ink,
                    )
    else:
        # 折线：每个系列折线 + 半透明面积 + 圆点 + 数值标签（点少时才标，避免糊成一片）
        show_labels = count <= 8 and len(block.series) <= 2
        for series_index, series in enumerate(block.series):
            color = series_colors[series_index % len(series_colors)]
            points: list[tuple[float, float]] = []
            for cat_index, value in enumerate(series["values"]):
                x = plot_left + slot_w * (cat_index + 0.5)
                points.append((x, y_of(value)))
            base_y = y_of(max(axis_lo, 0.0))
            if len(points) > 1:
                poly = [*points, (points[-1][0], base_y), (points[0][0], base_y)]
                draw.polygon(poly, fill=_blend(color, bg, 0.12))
                draw.line(points, fill=color, width=max(2, 3 * scale), joint="curve")
            for (x, y), value in zip(points, series["values"]):
                r = 7 * scale
                draw.ellipse([x - r, y - r, x + r, y + r], fill=color, outline=bg, width=2 * scale)
                if show_labels:
                    label = _fmt_number(value)
                    box = draw.textbbox((0, 0), label, font=font_value)
                    draw.text(
                        (x - (box[2] - box[0]) / 2, y - (box[3] - box[1]) - 16 * scale),
                        label,
                        font=font_value,
                        fill=ink,
                    )

    # 横轴标签
    for cat_index, category in enumerate(categories):
        x = plot_left + slot_w * (cat_index + 0.5)
        box = draw.textbbox((0, 0), category, font=font_label)
        text_w = box[2] - box[0]
        draw.text(
            (x - text_w / 2, plot_bottom + 14 * scale),
            category,
            font=font_label,
            fill=ink_muted,
        )
    draw.line([(plot_left, plot_bottom), (plot_right, plot_bottom)], fill=ink_muted, width=max(1, scale))

    # 图例（右上角一行）
    if len(block.series) > 1:
        legend_y = 26 * scale if top < 70 * scale else plot_top - 26 * scale
        cursor = plot_left
        for series_index, series in enumerate(block.series):
            color = series_colors[series_index % len(series_colors)]
            draw.rectangle(
                [cursor, legend_y, cursor + 14 * scale, legend_y + 14 * scale], fill=color
            )
            cursor += 22 * scale
            box = draw.textbbox((0, 0), series["name"], font=font_value)
            draw.text((cursor, legend_y - 3 * scale), series["name"], font=font_value, fill=ink_muted)
            cursor += (box[2] - box[0]) + 30 * scale


def _draw_pie(
    image: Any,
    draw: Any,
    block: Block,
    tokens: DesignTokens,
    scale: int,
    legend_items: list[str],
    series_colors: list[tuple[int, int, int]],
) -> None:
    ink = _hex(tokens.palette.ink)
    ink_muted = _hex(tokens.palette.ink_muted)
    bg = _hex(tokens.palette.bg)
    width, height = image.size

    series = block.series[0]
    values = [max(0.0, float(value)) for value in series["values"]]
    total = sum(values)
    if total <= 0:
        raise OfficeRenderError(
            CODE_CHART_INVALID,
            f"第 {block.index + 1} 块饼图的数据全为 0，无法绘图",
            remedy="饼图至少需要一个大于 0 的值",
            details={"blockIndex": block.index},
        )

    diameter = int(min(width, height) * 0.6)
    box_left = int(width * 0.08)
    box_top = int((height - diameter) / 2 + 12 * scale)
    box = [box_left, box_top, box_left + diameter, box_top + diameter]

    font_pct = _load_font(tokens.type_scale.latin, 22 * scale)
    font_label = _load_font(tokens.type_scale.cjk, 21 * scale)

    start = -90.0
    for index, value in enumerate(values):
        sweep = 360.0 * value / total
        color = series_colors[index % len(series_colors)]
        draw.pieslice(box, start, start + sweep, fill=color, outline=bg, width=3 * scale)
        if sweep > 22:
            mid = math.radians(start + sweep / 2)
            radius = diameter / 2 * 0.62
            cx = box_left + diameter / 2 + math.cos(mid) * radius
            cy = box_top + diameter / 2 + math.sin(mid) * radius
            label = f"{value / total:.0%}"
            text_box = draw.textbbox((0, 0), label, font=font_pct)
            draw.text(
                (cx - (text_box[2] - text_box[0]) / 2, cy - (text_box[3] - text_box[1]) / 2),
                label,
                font=font_pct,
                fill=(255, 255, 255),
            )
        start += sweep

    # 右侧图例
    legend_x = box_left + diameter + int(56 * scale)
    cursor_y = box_top + int(diameter * 0.15)
    for index, label in enumerate(legend_items):
        color = series_colors[index % len(series_colors)]
        draw.rounded_rectangle(
            [legend_x, cursor_y, legend_x + 16 * scale, cursor_y + 16 * scale],
            radius=3 * scale,
            fill=color,
        )
        value = values[index] if index < len(values) else 0.0
        text = f"{label}  {_fmt_number(value)}"
        draw.text((legend_x + 26 * scale, cursor_y - 3 * scale), text, font=font_label, fill=ink_muted)
        cursor_y += 34 * scale
    del ink


__all__ = ["render_chart"]
