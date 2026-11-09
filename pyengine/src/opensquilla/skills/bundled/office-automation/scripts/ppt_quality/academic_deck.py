from __future__ import annotations

import tempfile
from pathlib import Path
from typing import Any

from PIL import Image, ImageDraw

from ppt_quality.model import DeckSpec, Element, SlideSpec

NAVY = "#17365D"
BLUE = "#2E75B6"
BG = "#F7F9FC"
ACCENT = "#E67E22"
WHITE = "#FFFFFF"
INK = "#17233D"
TITLE_FONT = "SimSun"
BODY_FONT = "Microsoft YaHei"


def _text(
    element_id: str,
    text: str,
    box: tuple[int, int, int, int],
    *,
    size: float = 18,
    color: str = INK,
    background: str = BG,
    family: str = BODY_FONT,
    bold: bool = False,
    align: str = "left",
    z: int = 10,
    group: str | None = None,
) -> Element:
    meta: dict[str, Any] = {"min_font_size": 11}
    if group:
        meta["group"] = group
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
        meta=meta,
    )


def _shape(
    element_id: str,
    box: tuple[int, int, int, int],
    fill: str,
    *,
    shape: str = "rect",
    z: int = 1,
    role: str = "content",
    group: str | None = None,
) -> Element:
    meta: dict[str, Any] = {"shape": shape}
    if group:
        meta["group"] = group
    return Element(id=element_id, kind="shape", box=box, z=z, fill=fill, role=role, meta=meta)


def _footer(page: int, background: str) -> list[Element]:
    color = WHITE if background == NAVY else "#5B677A"
    return [
        _text(
            f"footer_{page}",
            f"{page:02d} / 07",
            (10_900_000, 6_420_000, 800_000, 220_000),
            size=10,
            color=color,
            background=background,
            align="right",
        )
    ]


def _card(
    prefix: str,
    box: tuple[int, int, int, int],
    title: str,
    body: str,
    *,
    background: str = WHITE,
    title_color: str = NAVY,
    body_color: str = INK,
    title_size: float = 20,
    body_size: float = 14,
) -> list[Element]:
    x, y, width, height = box
    return [
        _shape(f"{prefix}_bg", box, background, shape="rounded", group=prefix),
        _text(
            f"{prefix}_title",
            title,
            (x + 180_000, y + 150_000, width - 360_000, 450_000),
            size=title_size,
            color=title_color,
            background=background,
            bold=True,
            group=prefix,
        ),
        _text(
            f"{prefix}_body",
            body,
            (x + 180_000, y + 680_000, width - 360_000, height - 800_000),
            size=body_size,
            color=body_color,
            background=background,
            group=prefix,
        ),
    ]


def _make_assets(assets_dir: Path) -> tuple[Path, Path]:
    assets_dir.mkdir(parents=True, exist_ok=True)
    high = assets_dir / "factory_1200x900.png"
    low = assets_dir / "factory_160x120.png"
    image = Image.new("RGB", (1200, 900), (12, 31, 54))
    draw = ImageDraw.Draw(image)
    for x in range(0, 1200, 80):
        draw.line((x, 0, x, 900), fill=(24, 57, 85), width=1)
    for y in range(0, 900, 80):
        draw.line((0, y, 1200, y), fill=(24, 57, 85), width=1)
    draw.polygon([(120, 640), (850, 640), (1030, 790), (260, 790)], fill=(33, 74, 105))
    for index in range(4):
        x = 230 + index * 175
        draw.rectangle((x, 560, x + 120, 675), fill=(64, 106, 137), outline=(78, 183, 217), width=3)
        draw.line((x + 20, 585, x + 95, 645), fill=(106, 211, 235), width=4)
    draw.line((740, 170, 580, 360, 700, 545), fill=(230, 126, 34), width=34)
    draw.ellipse((680, 105, 810, 235), outline=(244, 166, 74), width=16)
    draw.ellipse((505, 290, 625, 410), outline=(244, 166, 74), width=16)
    draw.rectangle((655, 480, 760, 555), fill=(46, 117, 182), outline=(142, 218, 239), width=4)
    draw.rectangle((120, 90, 410, 250), outline=(42, 200, 180), width=6)
    draw.line((140, 270, 390, 270), fill=(42, 200, 180), width=4)
    image.save(high)
    image.resize((160, 120), Image.Resampling.LANCZOS).save(low)
    return high, low


def _cover(assets: tuple[Path, Path], defective: bool) -> SlideSpec:
    high, low = assets
    image_path = low if defective else high
    elements = [
        _shape("cover_rule", (560_000, 620_000, 95_000, 4_950_000), ACCENT),
        _text(
            "cover_kicker",
            "2026 国家赛事 · 技术赛道",
            (850_000, 680_000, 5_500_000, 360_000),
            size=15,
            color="#B8D8F0",
            background=NAVY,
            bold=True,
        ),
        _text(
            "cover_title",
            "多模态工业质检\n小模型",
            (850_000, 1_250_000, 5_700_000, 1_750_000),
            size=40,
            color=WHITE,
            background=NAVY,
            family=TITLE_FONT,
            bold=True,
        ),
        _text(
            "cover_subtitle",
            "以可解释证据链提升缺陷识别可信度",
            (850_000, 3_350_000, 5_500_000, 520_000),
            size=19,
            color="#D7E8F5",
            background=NAVY,
        ),
        _text(
            "cover_meta",
            "精度 94.2%   ·   延迟 56 ms   ·   端侧部署",
            (850_000, 4_250_000, 5_600_000, 400_000),
            size=15,
            color="#9FC3DE",
            background=NAVY,
        ),
        _shape(
            "hero_frame",
            (6_850_000, 690_000, 4_820_000, 5_350_000),
            "#102A46",
            shape="rounded",
            group="hero",
        ),
        Element(
            id="hero_image",
            kind="image",
            box=(7_020_000, 860_000, 4_480_000, 4_680_000),
            z=2,
            meta={
                "path": str(image_path),
                "high_dpi_path": str(high),
                "mode": "cover",
                "focus_x": 0.55,
                "focus_y": 0.5,
                "group": "hero",
            },
        ),
        _text(
            "hero_caption",
            "视觉缺陷定位 + 工艺参数 + 检测证据",
            (7_050_000, 5_650_000, 4_400_000, 300_000),
            size=12,
            color="#B8D8F0",
            background="#102A46",
            align="center",
            z=3,
        ),
    ]
    elements.extend(_footer(1, NAVY))
    return SlideSpec(name="cover", background=NAVY, elements=elements)


def _agenda() -> SlideSpec:
    elements = [
        _text(
            "agenda_kicker",
            "REVIEW MAP",
            (600_000, 520_000, 3_000_000, 300_000),
            size=12,
            color=BLUE,
            bold=True,
        ),
        _text(
            "agenda_title",
            "目录对应评审的四个问题",
            (600_000, 900_000, 8_500_000, 620_000),
            size=30,
            family=TITLE_FONT,
            bold=True,
        ),
    ]
    items = [
        ("01", "研究缺口与方法", "以多模态证据链兼顾精度、延迟与解释"),
        ("02", "实验验证", "同一数据集、同一指标、同一硬件口径"),
        ("03", "部署决策", "比较精度、节拍与复核成本，选择端侧路径"),
        ("04", "创新与计划", "创新点如何映射到实测证据与落地路径"),
    ]
    for index, (number, title, body) in enumerate(items):
        y = 1_750_000 + index * 1_050_000
        elements.extend(
            [
                _shape(
                    f"agenda_{number}_badge", (650_000, y, 620_000, 620_000), BLUE, shape="oval"
                ),
                _text(
                    f"agenda_{number}_number",
                    number,
                    (650_000, y + 120_000, 620_000, 330_000),
                    size=18,
                    color=WHITE,
                    background=BLUE,
                    align="center",
                    bold=True,
                    z=2,
                ),
                _text(
                    f"agenda_{number}_title",
                    title,
                    (1_550_000, y - 10_000, 2_600_000, 420_000),
                    size=21,
                    bold=True,
                ),
                _text(
                    f"agenda_{number}_body",
                    body,
                    (4_200_000, y + 20_000, 7_200_000, 460_000),
                    size=15,
                    color="#4B5B70",
                ),
            ]
        )
    elements.extend(_footer(2, BG))
    return SlideSpec(name="agenda", background=BG, elements=elements)


def _section(defective: bool) -> SlideSpec:
    title = (
        "研究缺口、方法设计与评测口径"
        if not defective
        else "研究缺口、方法设计、评测口径与实验可复现性要求"
    )
    elements = [
        _text(
            "section_number",
            "01",
            (560_000, 780_000, 3_200_000, 1_600_000),
            size=78,
            color="#244A70",
            background=NAVY,
            family=TITLE_FONT,
            bold=True,
        ),
        _text(
            "section_title",
            title,
            (650_000, 2_050_000, 10_900_000, 820_000),
            size=36,
            color=WHITE,
            background=NAVY,
            family=TITLE_FONT,
            bold=True,
        ),
        _text(
            "section_subtitle",
            "先统一问题，再统一数据与指标；结论必须能回到证据。",
            (650_000, 3_000_000, 10_200_000, 460_000),
            size=18,
            color="#C5DCEC",
            background=NAVY,
        ),
    ]
    elements[0].role = "background"
    cards = [
        ("gap_accuracy", "精度边界", "小目标与弱纹理缺陷容易漏检"),
        ("gap_latency", "端侧约束", "大模型难以满足产线实时节拍"),
        ("gap_evidence", "解释缺口", "只有标签，没有可复核的判定依据"),
    ]
    for index, (prefix, title, body) in enumerate(cards):
        x = 650_000 + index * 3_850_000
        elements.extend(
            _card(
                prefix,
                (x, 4_050_000, 3_450_000, 1_650_000),
                title,
                body,
                background="#214463",
                title_color=WHITE,
                body_color="#C5DCEC",
                title_size=18,
                body_size=13,
            )
        )
    elements.extend(_footer(3, NAVY))
    return SlideSpec(name="section", background=NAVY, elements=elements)


def _data(defective: bool) -> SlideSpec:
    title = "量化模型将端侧延迟降低 44%，精度仅下降 0.6 个百分点"
    color = "#A9B6C6" if defective else NAVY
    elements = [
        _text(
            "data_kicker",
            "02 / EXPERIMENT",
            (600_000, 480_000, 4_000_000, 300_000),
            size=12,
            color=BLUE,
            bold=True,
        ),
        _text(
            "data_title",
            title,
            (600_000, 850_000, 10_900_000, 700_000),
            size=28,
            color=color,
            family=TITLE_FONT,
            bold=True,
        ),
        Element(
            id="latency_chart",
            kind="chart",
            box=(600_000, 1_750_000, 7_200_000, 3_750_000),
            meta={
                "chart_type": "column",
                "categories": ["基线", "剪枝", "量化", "端侧优化"],
                "series": [{"name": "单帧延迟（ms）", "values": [100, 88, 64, 56], "color": BLUE}],
                "legend": False,
            },
        ),
    ]
    metrics = [
        ("accuracy", "94.2%", "验证集 mAP@0.5"),
        ("latency", "56 ms", "同一端侧硬件"),
        ("evidence", "3 类", "定位 / 参数 / 图像证据"),
    ]
    for index, (prefix, value, label) in enumerate(metrics):
        y = 1_750_000 + index * 1_300_000
        elements.extend(
            [
                _shape(
                    f"{prefix}_bg",
                    (8_200_000, y, 3_350_000, 1_100_000),
                    WHITE,
                    shape="rounded",
                    group=prefix,
                ),
                _text(
                    f"{prefix}_value",
                    value,
                    (8_450_000, y + 100_000, 2_850_000, 530_000),
                    size=28,
                    color=BLUE,
                    background=WHITE,
                    bold=True,
                    group=prefix,
                ),
                _text(
                    f"{prefix}_label",
                    label,
                    (8_450_000, y + 700_000, 2_850_000, 280_000),
                    size=12,
                    color="#5B677A",
                    background=WHITE,
                    group=prefix,
                ),
            ]
        )
    elements.append(
        _text(
            "data_source",
            "演示数据，仅用于版式验收；指标口径：同一验证集、同一端侧硬件。",
            (650_000, 5_750_000, 9_500_000, 280_000),
            size=10,
            color="#5B677A",
        )
    )
    if defective:
        elements.append(
            _shape(
                "defect_overlap",
                (500_000, 700_000, 4_000_000, 900_000),
                ACCENT,
                group=None,
            )
        )
        elements[-1].meta["correction_box"] = (11_050_000, 5_800_000, 350_000, 350_000)
    elements.extend(_footer(4, BG))
    return SlideSpec(name="data", background=BG, elements=elements)


def _comparison(defective: bool) -> SlideSpec:
    elements = [
        _text(
            "comparison_kicker",
            "03 / DEPLOYMENT DECISION",
            (600_000, 480_000, 4_500_000, 300_000),
            size=12,
            color=BLUE,
            bold=True,
        ),
        _text(
            "comparison_title",
            "三种部署路线：端侧量化在精度、节拍与复核成本之间最优",
            (600_000, 850_000, 11_000_000, 700_000),
            size=27,
            family=TITLE_FONT,
            bold=True,
        ),
        Element(
            id="deployment_table",
            kind="table",
            box=(600_000, 1_750_000, 11_000_000, 3_550_000),
            font_family=BODY_FONT,
            font_size=12,
            meta={
                "rows": [
                    ["部署路线", "mAP@0.5", "单帧延迟", "复核方式"],
                    ["云端大模型", "95.1%", "180 ms", "云端抽检"],
                    ["端侧剪枝", "94.8%", "88 ms", "本地图像"],
                    ["端侧量化 + 证据链", "94.2%", "56 ms", "三类证据联动"],
                ],
                "header_fill": NAVY,
                "cell_fill": "#EAF1F8",
                "font_size": 12,
            },
        ),
        _text(
            "comparison_decision",
            "决策：牺牲 0.6 个百分点精度，换取 44% 延迟下降与可追溯复核。",
            (700_000, 5_550_000, 10_500_000, 400_000),
            size=16,
            color=NAVY,
            bold=True,
        ),
        _text(
            "comparison_source",
            "演示数据，仅用于版式验收。",
            (700_000, 6_000_000, 4_000_000, 250_000),
            size=10,
            color="#5B677A",
        ),
    ]
    if defective:
        defect = _shape("defect_bounds", (-250_000, 900_000, 500_000, 500_000), ACCENT)
        defect.meta["correction_box"] = (11_100_000, 5_950_000, 320_000, 320_000)
        elements.append(defect)
    elements.extend(_footer(5, BG))
    return SlideSpec(name="comparison", background=BG, elements=elements)


def _conclusion() -> SlideSpec:
    elements = [
        _text(
            "conclusion_kicker",
            "04 / INNOVATION → EVIDENCE",
            (600_000, 480_000, 4_500_000, 300_000),
            size=12,
            color=BLUE,
            bold=True,
        ),
        _text(
            "conclusion_title",
            "创新点必须逐项映射到可复核证据",
            (600_000, 850_000, 10_500_000, 650_000),
            size=30,
            family=TITLE_FONT,
            bold=True,
        ),
    ]
    rows = [
        ("多模态对齐", "定位图与工艺参数共同进入判定", "消融实验 + 误判复核"),
        ("端侧量化", "精度损失被限制在 0.6 个百分点", "同硬件延迟与精度实测"),
        ("证据链输出", "每个结论都有定位、参数、图像依据", "复核路径与留档样本"),
    ]
    for index, (title, body, evidence) in enumerate(rows):
        y = 1_750_000 + index * 1_300_000
        prefix = f"innovation_{index}"
        elements.extend(
            [
                _shape(f"{prefix}_index", (650_000, y, 520_000, 520_000), BLUE, shape="oval"),
                _text(
                    f"{prefix}_number",
                    f"0{index + 1}",
                    (650_000, y + 110_000, 520_000, 260_000),
                    size=15,
                    color=WHITE,
                    background=BLUE,
                    align="center",
                    bold=True,
                    z=2,
                ),
                _text(
                    f"{prefix}_title",
                    title,
                    (1_450_000, y - 20_000, 2_500_000, 420_000),
                    size=20,
                    bold=True,
                ),
                _text(
                    f"{prefix}_body",
                    body,
                    (4_000_000, y - 20_000, 4_400_000, 520_000),
                    size=14,
                    color="#4B5B70",
                ),
                _text(
                    f"{prefix}_evidence",
                    evidence,
                    (8_500_000, y - 20_000, 3_000_000, 520_000),
                    size=13,
                    color=BLUE,
                    bold=True,
                ),
            ]
        )
    elements.extend(_footer(6, BG))
    return SlideSpec(name="conclusion", background=BG, elements=elements)


def _thanks() -> SlideSpec:
    elements = [
        _text(
            "thanks_title",
            "请各位专家指正",
            (2_500_000, 2_050_000, 7_200_000, 850_000),
            size=40,
            color=WHITE,
            background=NAVY,
            family=TITLE_FONT,
            bold=True,
            align="center",
        ),
        _text(
            "thanks_question",
            "Q & A",
            (4_500_000, 3_250_000, 3_200_000, 600_000),
            size=28,
            color="#B8D8F0",
            background=NAVY,
            align="center",
            bold=True,
        ),
        _text(
            "thanks_meta",
            "团队：工业智能联合实验室   ·   附录：模型卡 / 数据口径 / 误判样本",
            (2_000_000, 4_550_000, 8_200_000, 450_000),
            size=14,
            color="#C5DCEC",
            background=NAVY,
            align="center",
        ),
    ]
    elements.extend(_footer(7, NAVY))
    return SlideSpec(name="thanks", background=NAVY, elements=elements)


def build_academic_deck(defective: bool = False, assets_dir: Path | None = None) -> DeckSpec:
    assets_dir = assets_dir or Path(tempfile.mkdtemp(prefix="academic-ppt-"))
    assets = _make_assets(assets_dir)
    return DeckSpec(
        scene="academic_competition",
        title="多模态工业质检小模型",
        slides=[
            _cover(assets, defective),
            _agenda(),
            _section(defective),
            _data(defective),
            _comparison(defective),
            _conclusion(),
            _thanks(),
        ],
    )
