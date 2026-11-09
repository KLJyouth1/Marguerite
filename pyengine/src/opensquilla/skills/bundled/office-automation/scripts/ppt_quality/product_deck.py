from __future__ import annotations

import tempfile
from pathlib import Path
from typing import Any

from PIL import Image, ImageDraw

from ppt_quality.grid import Grid
from ppt_quality.model import DeckSpec, Element, SlideSpec

PAGE_WIDTH = 12_192_000
PAGE_HEIGHT = 6_858_000
SAFE_MARGIN = 457_200
BLACK = "#050505"
PANEL = "#101216"
PANEL_LIGHT = "#181C22"
BLUE = "#0A84FF"
GREEN = "#B7FF2E"
WHITE = "#FFFFFF"
MUTED = "#AAB2BC"
TITLE_FONT = "SimSun"
BODY_FONT = "Microsoft YaHei"

Box = tuple[int, int, int, int]


def _region(grid: Grid, start: int, y: int, columns: int, height: int) -> Box:
    return (
        grid.column(start),
        grid.snap_vertical(y),
        grid.span(start, columns),
        grid.snap(height),
    )


def _text(
    element_id: str,
    box: Box,
    text: str,
    *,
    size: float = 18,
    color: str = WHITE,
    bold: bool = False,
    align: str = "left",
    valign: str = "top",
    role: str = "content",
    font: str = BODY_FONT,
    background: str = BLACK,
    group: str | None = None,
    z: int = 2,
) -> Element:
    meta: dict[str, Any] = {"min_font_size": 12}
    if group is not None:
        meta["group"] = group
    return Element(
        id=element_id,
        kind="text",
        box=box,
        z=z,
        text=text,
        font_family=font,
        font_size=size,
        font_color=color,
        background=background,
        bold=bold,
        align=align,
        valign=valign,
        role=role,
        meta=meta,
    )


def _title(element_id: str, box: Box, text: str, *, size: float = 36) -> Element:
    return _text(
        element_id,
        box,
        text,
        size=size,
        bold=True,
        role="title",
        font=TITLE_FONT,
    )


def _shape(
    element_id: str,
    box: Box,
    fill: str,
    *,
    shape: str = "rect",
    line_color: str | None = None,
    line_width: float = 1,
    role: str = "content",
    group: str | None = None,
    illustration: bool = False,
    z: int = 0,
) -> Element:
    meta: dict[str, Any] = {"shape": shape}
    if line_color is not None:
        meta.update({"line_color": line_color, "line_width": line_width})
    if group is not None:
        meta["group"] = group
    if illustration:
        meta["illustration"] = "product-device"
    return Element(
        id=element_id,
        kind="shape",
        box=box,
        z=z,
        fill=fill,
        role=role,
        meta=meta,
    )


def _chrome(number: int, footer: str, footer_id: str = "footer") -> list[Element]:
    grid = Grid(width=PAGE_WIDTH, height=PAGE_HEIGHT, margin=SAFE_MARGIN)
    return [
        _text(
            footer_id,
            _region(grid, 0, 6_096_000, 7, 254_000),
            footer,
            size=10,
            color=MUTED,
            valign="middle",
        ),
        _text(
            "page-number",
            _region(grid, 10, 6_096_000, 2, 254_000),
            f"{number:02d} / 07",
            size=10,
            color=WHITE,
            align="right",
            valign="middle",
        ),
    ]


def _generate_artwork() -> tuple[Path, Path]:
    directory = Path(tempfile.mkdtemp(prefix="marguerite-canvas-deck-"))
    high_path = directory / "canvas-artwork-high.png"
    low_path = directory / "canvas-artwork-low.png"
    image = Image.new("RGB", (1600, 1000), BLACK)
    draw = ImageDraw.Draw(image)
    for x in range(0, 1600, 80):
        draw.line((x, 0, x, 1000), fill="#0C1118", width=1)
    for y in range(0, 1000, 80):
        draw.line((0, y, 1600, y), fill="#0C1118", width=1)
    draw.rounded_rectangle((70, 60, 1530, 940), radius=42, fill="#0B0E13", outline=BLUE, width=5)
    draw.rounded_rectangle((105, 100, 1495, 190), radius=18, fill=PANEL_LIGHT)
    for x, color in ((145, GREEN), (195, BLUE), (245, WHITE)):
        draw.ellipse((x, 132, x + 24, 156), fill=color)
    draw.rounded_rectangle((110, 230, 400, 875), radius=24, fill=PANEL)
    for index, width in enumerate((190, 230, 160, 210)):
        top = 290 + index * 105
        draw.rounded_rectangle((155, top, 155 + width, top + 32), radius=12, fill="#27303A")
    draw.rounded_rectangle((450, 230, 1485, 875), radius=24, fill="#070A0F")
    points = [(565, 655), (770, 405), (1010, 610), (1300, 350)]
    draw.line(points, fill=BLUE, width=16, joint="curve")
    for index, (x, y) in enumerate(points):
        color = GREEN if index in {0, 3} else BLUE
        draw.ellipse((x - 35, y - 35, x + 35, y + 35), fill=color, outline=WHITE, width=4)
    draw.rounded_rectangle((620, 735, 1260, 805), radius=25, fill=PANEL_LIGHT)
    draw.rounded_rectangle((665, 760, 990, 782), radius=10, fill=GREEN)
    image.save(high_path, format="PNG")
    image.resize((160, 100), Image.Resampling.LANCZOS).save(low_path, format="PNG")
    return high_path, low_path


def _cover(grid: Grid, high_path: Path) -> SlideSpec:
    group = "cover-device"
    shell = _region(grid, 7, 889_000, 5, 4_572_000)
    x, y, width, _ = shell
    image_box = (x + 127_000, y + 254_000, width - 254_000, 3_302_000)
    elements = [
        _text(
            "cover-kicker",
            _region(grid, 0, 457_200, 6, 254_000),
            "智能体创作工作台 · 产品发布",
            size=12,
            color=GREEN,
            bold=True,
        ),
        _title(
            "cover-title",
            _region(grid, 0, 1_016_000, 7, 889_000),
            "Marguerite Canvas 1.0",
            size=40,
        ),
        _text(
            "cover-subtitle",
            _region(grid, 0, 2_159_000, 6, 635_000),
            "让智能体创作，在一块画布上发生",
            size=24,
            color=WHITE,
        ),
        _shape(
            "cover-rule",
            _region(grid, 0, 3_048_000, 2, 50_800),
            BLUE,
            role="decoration",
        ),
        _text(
            "cover-release",
            _region(grid, 0, 3_429_000, 6, 508_000),
            "灵感、工具与交付，从此同屏协作",
            size=17,
            color=MUTED,
        ),
        _text(
            "cover-date",
            _region(grid, 0, 4_445_000, 5, 381_000),
            "二〇二六年十一月 · 正式发布",
            size=13,
            color=GREEN,
        ),
        _shape(
            "device-shell",
            shell,
            "#0B0E13",
            role="background",
            shape="rounded",
            line_color=BLUE,
            line_width=2,
            group=group,
            illustration=True,
        ),
        Element(
            id="canvas-artwork",
            kind="image",
            box=image_box,
            z=1,
            role="content",
            meta={
                "path": str(high_path),
                "high_dpi_path": str(high_path),
                "mode": "cover",
                "focus_x": 0.58,
                "focus_y": 0.5,
                "group": group,
            },
        ),
        _shape(
            "device-camera",
            (x + width // 2 - 25_400, y + 76_200, 50_800, 50_800),
            GREEN,
            role="decoration",
            shape="oval",
            group=group,
            illustration=True,
            z=2,
        ),
        _text(
            "device-caption",
            (x + 254_000, y + 3_810_000, width - 508_000, 381_000),
            "实时画布 · 智能体协同 · 一路交付",
            size=11,
            color=WHITE,
            align="center",
            group=group,
            z=2,
        ),
        _shape(
            "device-dock",
            (x + 1_397_000, 5_588_000, width - 2_794_000, 127_000),
            PANEL_LIGHT,
            shape="rounded",
            group=group,
            illustration=True,
        ),
        _shape(
            "device-signal",
            (x + width - 381_000, y + 76_200, 127_000, 50_800),
            BLUE,
            role="decoration",
            shape="rounded",
            group=group,
            illustration=True,
            z=2,
        ),
    ]
    elements.extend(_chrome(1, "Marguerite Canvas 1.0 · 产品发布"))
    return SlideSpec(name="cover", elements=elements, background=BLACK)


def _agenda(grid: Grid) -> SlideSpec:
    elements = [
        _text(
            "agenda-kicker",
            _region(grid, 0, 457_200, 5, 254_000),
            "发布议程",
            size=12,
            color=BLUE,
            bold=True,
        ),
        _title(
            "agenda-title",
            _region(grid, 0, 762_000, 7, 762_000),
            "今天，只讲三件事",
        ),
    ]
    rows = (
        (1_778_000, "01", "一块新画布", "从灵感发起到最终交付，不再割裂。"),
        (3_048_000, "02", "一条协同链", "智能体接力，创作过程始终可见。"),
        (4_318_000, "03", "一种新节奏", "把每一次实践，沉淀成团队能力。"),
    )
    for index, (y, number, heading, detail) in enumerate(rows):
        detail_id = "agenda-detail" if index == 0 else f"agenda-detail-{index + 1}"
        elements.extend(
            [
                _text(
                    f"agenda-number-{index + 1}",
                    _region(grid, 0, y, 1, 635_000),
                    number,
                    size=28,
                    color=GREEN if index != 1 else BLUE,
                    bold=True,
                ),
                _text(
                    f"agenda-heading-{index + 1}",
                    _region(grid, 1, y, 4, 635_000),
                    heading,
                    size=23,
                    bold=True,
                ),
                _text(
                    detail_id,
                    _region(grid, 6, y, 6, 1_016_000),
                    detail,
                    size=16,
                    color=MUTED,
                ),
            ]
        )
    elements.extend(_chrome(2, "三个议题 · 一条完整创作路径"))
    return SlideSpec(name="agenda", elements=elements, background=BLACK)


def _section(grid: Grid) -> SlideSpec:
    group = "section-interface"
    shell = _region(grid, 5, 1_397_000, 7, 4_318_000)
    x, y, width, _ = shell
    elements = [
        _text(
            "section-kicker",
            _region(grid, 0, 457_200, 5, 254_000),
            "核心体验",
            size=12,
            color=GREEN,
            bold=True,
        ),
        _title(
            "section-title",
            _region(grid, 0, 762_000, 5, 1_143_000),
            "一块画布\n完整工作流",
            size=30,
        ),
        _text(
            "section-statement",
            _region(grid, 0, 1_905_000, 4, 1_143_000),
            "从指令到交付\n不再切换上下文",
            size=25,
            bold=True,
        ),
        _text(
            "section-points",
            _region(grid, 0, 3_302_000, 4, 1_524_000),
            "素材同屏沉淀\n智能体接力执行\n过程随时回看",
            size=17,
            color=MUTED,
        ),
        _shape(
            "interface-shell",
            shell,
            "#0A0D12",
            role="background",
            shape="rounded",
            line_color=BLUE,
            line_width=2,
            group=group,
            illustration=True,
        ),
        _shape(
            "interface-topbar",
            (x + 127_000, y + 127_000, width - 254_000, 254_000),
            PANEL_LIGHT,
            shape="rounded",
            group=group,
            illustration=True,
            z=1,
        ),
        _shape(
            "interface-sidebar",
            (x + 127_000, y + 508_000, 889_000, 3_302_000),
            PANEL,
            shape="rounded",
            group=group,
            illustration=True,
            z=1,
        ),
        _shape(
            "interface-canvas",
            (x + 1_143_000, y + 508_000, width - 1_397_000, 3_302_000),
            "#07090D",
            role="background",
            shape="rounded",
            group=group,
            illustration=True,
            z=1,
        ),
        _shape(
            "interface-link-one",
            (x + 2_032_000, y + 1_524_000, 1_397_000, 50_800),
            BLUE,
            role="decoration",
            group=group,
            illustration=True,
            z=2,
        ),
        _shape(
            "interface-link-two",
            (x + 3_302_000, y + 1_524_000, 50_800, 889_000),
            GREEN,
            role="decoration",
            group=group,
            illustration=True,
            z=2,
        ),
        _text(
            "interface-node-one",
            (x + 1_524_000, y + 1_143_000, 1_016_000, 635_000),
            "素材",
            size=18,
            color=BLUE,
            bold=True,
            align="center",
            valign="middle",
            background="#07090D",
            group=group,
            z=3,
        ),
        _text(
            "interface-node-two",
            (x + 3_302_000, y + 1_143_000, 1_016_000, 635_000),
            "交付",
            size=18,
            color=GREEN,
            bold=True,
            align="center",
            valign="middle",
            background="#07090D",
            group=group,
            z=3,
        ),
        _shape(
            "interface-node-three",
            (x + 2_794_000, y + 2_413_000, 1_778_000, 762_000),
            PANEL_LIGHT,
            shape="rounded",
            line_color=WHITE,
            group=group,
            illustration=True,
            z=3,
        ),
        _text(
            "interface-node-label",
            (x + 2_921_000, y + 2_616_000, 1_524_000, 254_000),
            "智能体正在接力",
            size=12,
            align="center",
            group=group,
            z=4,
        ),
        _text(
            "interface-caption",
            (x + 254_000, y + 635_000, 635_000, 2_794_000),
            "素材\n指令\n工具\n交付",
            size=13,
            color=MUTED,
            align="center",
            group=group,
            z=2,
        ),
    ]
    elements.extend(_chrome(3, "原生画布 · 连接每一步创作"))
    return SlideSpec(name="section", elements=elements, background=BLACK)


def _data(grid: Grid) -> SlideSpec:
    chart_group = "data-chart"
    kpi_group = "data-kpi"
    elements = [
        _text(
            "data-kicker",
            _region(grid, 0, 457_200, 5, 254_000),
            "产品活力",
            size=12,
            color=BLUE,
            bold=True,
        ),
        _title(
            "data-title",
            _region(grid, 0, 762_000, 9, 762_000),
            "越用越顺手的创作节奏",
        ),
        _shape(
            "kpi-card",
            _region(grid, 0, 1_651_000, 3, 4_064_000),
            PANEL,
            shape="rounded",
            group=kpi_group,
        ),
        _text(
            "kpi-value",
            _region(grid, 0, 2_159_000, 3, 1_016_000),
            "96",
            size=48,
            color=GREEN,
            bold=True,
            group=kpi_group,
            z=1,
        ),
        _text(
            "kpi-label",
            _region(grid, 0, 3_175_000, 3, 508_000),
            "六月活跃画布",
            size=18,
            bold=True,
            group=kpi_group,
            z=1,
        ),
        _text(
            "kpi-note",
            _region(grid, 0, 4_064_000, 3, 762_000),
            "持续增长的创作\n清晰可见的协同",
            size=15,
            color=MUTED,
            group=kpi_group,
            z=1,
        ),
        _shape(
            "chart-card",
            _region(grid, 4, 1_651_000, 8, 4_064_000),
            "#090C11",
            shape="rounded",
            line_color="#263140",
            group=chart_group,
        ),
        Element(
            id="launch-chart",
            kind="chart",
            box=_region(grid, 4, 1_778_000, 8, 3_683_000),
            z=1,
            font_family=BODY_FONT,
            font_color=WHITE,
            background="#090C11",
            meta={
                "group": chart_group,
                "chart_type": "column",
                "categories": ["一月", "二月", "三月", "四月", "五月", "六月"],
                "series": [
                    {
                        "name": "画布创作",
                        "values": [32, 45, 51, 68, 82, 96],
                        "color": BLUE,
                    },
                    {
                        "name": "协同交付",
                        "values": [18, 26, 39, 47, 63, 78],
                        "color": GREEN,
                    },
                ],
                "legend": True,
            },
        ),
    ]
    elements.extend(_chrome(4, "演示数据，仅用于版式验收", footer_id="data-footer"))
    return SlideSpec(name="data", elements=elements, background=BLACK)


def _comparison(grid: Grid) -> SlideSpec:
    group = "comparison-table"
    elements = [
        _text(
            "comparison-kicker",
            _region(grid, 0, 457_200, 5, 254_000),
            "方式革新",
            size=12,
            color=GREEN,
            bold=True,
        ),
        _title(
            "comparison-title",
            _region(grid, 0, 762_000, 9, 762_000),
            "从分散工具，到一体画布",
        ),
        _text(
            "comparison-subtitle",
            _region(grid, 0, 1_651_000, 10, 381_000),
            "减少切换，不是减少能力；让每一步都留在同一条创作路径上。",
            size=15,
            color=MUTED,
        ),
        _shape(
            "comparison-backdrop",
            _region(grid, 0, 2_159_000, 12, 3_429_000),
            PANEL,
            shape="rounded",
            role="background",
            group=group,
        ),
        Element(
            id="comparison-table",
            kind="table",
            box=_region(grid, 0, 2_159_000, 12, 3_429_000),
            z=1,
            font_family=BODY_FONT,
            font_size=14,
            font_color=WHITE,
            background=PANEL,
            meta={
                "group": group,
                "rows": [
                    ["创作环节", "传统工具链", "Marguerite Canvas"],
                    ["灵感整理", "多个文档来回切换", "素材与指令同屏沉淀"],
                    ["工具协同", "手动复制与重复配置", "智能体在画布内接力"],
                    ["交付复盘", "过程散落难以追踪", "路径可回看、可复用"],
                ],
                "header_fill": BLUE,
                "cell_fill": PANEL,
                "font_size": 14,
            },
        ),
    ]
    elements.extend(_chrome(5, "同一画布 · 更少切换 · 更完整交付"))
    return SlideSpec(name="comparison", elements=elements, background=BLACK)


def _conclusion(grid: Grid) -> SlideSpec:
    elements = [
        _text(
            "conclusion-kicker",
            _region(grid, 0, 457_200, 5, 254_000),
            "现在出发",
            size=12,
            color=BLUE,
            bold=True,
        ),
        _title(
            "conclusion-title",
            _region(grid, 0, 889_000, 9, 889_000),
            "今天发布，明天开始创作",
            size=40,
        ),
        _text(
            "conclusion-statement",
            _region(grid, 0, 2_159_000, 8, 1_524_000),
            "把复杂留给智能体\n把创作还给每一个人",
            size=28,
            bold=True,
        ),
    ]
    pills = (
        (0, "即时上手", BLUE, WHITE),
        (4, "全程协同", GREEN, BLACK),
        (8, "持续进化", PANEL_LIGHT, WHITE),
    )
    for start, label, fill, color in pills:
        group = f"conclusion-{start}"
        elements.extend(
            [
                _shape(
                    f"conclusion-pill-{start}",
                    _region(grid, start, 4_445_000, 4, 762_000),
                    fill,
                    shape="rounded",
                    group=group,
                ),
                _text(
                    f"conclusion-label-{start}",
                    _region(grid, start, 4_445_000, 4, 762_000),
                    label,
                    size=24,
                    color=color,
                    background=fill,
                    bold=True,
                    align="center",
                    valign="middle",
                    group=group,
                    z=1,
                ),
            ]
        )
    elements.extend(_chrome(6, "一块画布 · 让创作自然发生"))
    return SlideSpec(name="conclusion", elements=elements, background=BLACK)


def _thanks(grid: Grid) -> SlideSpec:
    beam_box = _region(grid, 8, 1_016_000, 4, 127_000)
    elements = [
        _text(
            "thanks-kicker",
            _region(grid, 0, 457_200, 5, 254_000),
            "感谢相遇",
            size=12,
            color=GREEN,
            bold=True,
        ),
        _shape("thanks-beam", beam_box, BLUE, role="decoration"),
        _title(
            "thanks-title",
            _region(grid, 0, 1_397_000, 8, 889_000),
            "让下一次灵感，即刻发生",
            size=42,
        ),
        _text(
            "thanks-subtitle",
            _region(grid, 0, 2_667_000, 7, 508_000),
            "谢谢观看 · 欢迎进入画布",
            size=20,
            color=MUTED,
        ),
        _shape(
            "thanks-orbit",
            _region(grid, 8, 3_302_000, 3, 1_397_000),
            BLACK,
            role="decoration",
            shape="oval",
            line_color=GREEN,
            line_width=3,
            group="thanks-orbit",
            illustration=True,
        ),
        _shape(
            "thanks-core",
            _region(grid, 9, 3_683_000, 1, 635_000),
            GREEN,
            role="decoration",
            shape="oval",
            group="thanks-orbit",
            illustration=True,
            z=1,
        ),
        _text(
            "thanks-brand",
            _region(grid, 0, 4_699_000, 6, 508_000),
            "Marguerite Canvas 1.0",
            size=18,
            color=WHITE,
            bold=True,
        ),
    ]
    elements.extend(_chrome(7, "创作无界 · 协同有序"))
    return SlideSpec(name="thanks", elements=elements, background=BLACK)


def build_product_deck(defective: bool = False) -> DeckSpec:
    grid = Grid(width=PAGE_WIDTH, height=PAGE_HEIGHT, margin=SAFE_MARGIN)
    high_path, low_path = _generate_artwork()
    deck = DeckSpec(
        scene="产品发布",
        title="Marguerite Canvas 1.0 产品发布",
        width=PAGE_WIDTH,
        height=PAGE_HEIGHT,
        dpi=144,
        slides=[
            _cover(grid, high_path),
            _agenda(grid),
            _section(grid),
            _data(grid),
            _comparison(grid),
            _conclusion(grid),
            _thanks(grid),
        ],
    )
    if not defective:
        return deck

    agenda_detail = next(
        element for element in deck.slides[1].elements if element.id == "agenda-detail"
    )
    agenda_detail.text = (
        "从灵感发起到工具协同，再到最终交付，所有步骤都在同一画布中清晰呈现，"
        "团队可以随时回看每一次决策，并把复杂流程沉淀为可复用的创作路径。"
    )
    agenda_detail.font_size = 30
    agenda_detail.font_color = "#333333"

    thanks_beam = next(
        element for element in deck.slides[6].elements if element.id == "thanks-beam"
    )
    thanks_beam.meta["correction_box"] = thanks_beam.box
    thanks_beam.box = (PAGE_WIDTH, thanks_beam.box[1], thanks_beam.box[2], thanks_beam.box[3])

    artwork = next(element for element in deck.slides[0].elements if element.id == "canvas-artwork")
    artwork.meta["path"] = str(low_path)
    return deck
