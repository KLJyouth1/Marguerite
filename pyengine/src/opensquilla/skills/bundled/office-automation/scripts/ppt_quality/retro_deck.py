from __future__ import annotations

import tempfile
from pathlib import Path
from typing import Any

from PIL import Image, ImageDraw

from ppt_quality.grid import Grid
from ppt_quality.model import DeckSpec, Element, SlideSpec

BG = "#ECEFF1"
DARK = "#263238"
TEAL = "#00897B"
AMBER = "#FFB300"
RED = "#D32F2F"
WHITE = "#FFFFFF"
TITLE_FONT = "SimSun"
BODY_FONT = "Microsoft YaHei"
TITLE = "统一网关稳定性专项复盘"


def _text(
    element_id: str,
    box: tuple[int, int, int, int],
    text: str,
    *,
    size: float = 18,
    color: str = DARK,
    family: str = BODY_FONT,
    background: str = BG,
    bold: bool = False,
    align: str = "left",
    role: str = "body",
    group: str | None = None,
    meta: dict[str, Any] | None = None,
) -> Element:
    metadata = dict(meta or {})
    if group:
        metadata["group"] = group
    return Element(
        id=element_id,
        kind="text",
        box=box,
        z=2,
        text=text,
        font_family=family,
        font_size=size,
        font_color=color,
        background=background,
        bold=bold,
        align=align,
        valign="middle",
        role=role,
        meta=metadata,
    )


def _shape(
    element_id: str,
    box: tuple[int, int, int, int],
    fill: str,
    *,
    shape: str = "rect",
    role: str = "decoration",
    group: str | None = None,
    z: int = 1,
) -> Element:
    meta: dict[str, Any] = {"shape": shape}
    if group:
        meta["group"] = group
    return Element(id=element_id, kind="shape", box=box, z=z, fill=fill, role=role, meta=meta)


def _card(
    element_id: str, box: tuple[int, int, int, int], group: str, fill: str = WHITE
) -> Element:
    return _shape(element_id, box, fill, role="background", group=group)


def _line(
    element_id: str,
    box: tuple[int, int, int, int],
    color: str = TEAL,
    *,
    width: float = 1.5,
    role: str = "decoration",
) -> Element:
    return Element(
        id=element_id,
        kind="line",
        box=box,
        fill=color,
        role=role,
        meta={"line_color": color, "line_width": width},
    )


def _header(grid: Grid, label: str, title: str) -> list[Element]:
    full_width = grid.span(0, 12)
    return [
        _text(
            "section-label",
            (grid.margin, 457_200, full_width, 254_000),
            label,
            size=12,
            bold=True,
        ),
        _text(
            "slide-title",
            (grid.margin, 762_000, full_width, 635_000),
            title,
            size=30,
            family=TITLE_FONT,
            bold=True,
            role="title",
        ),
        _line("header-rule", (grid.margin, 1_473_200, full_width, 0)),
    ]


def _footer(grid: Grid, number: int) -> list[Element]:
    return [
        _line(
            "footer-rule",
            (grid.margin, 6_096_000, grid.span(0, 12), 0),
            color=DARK,
            width=0.75,
        ),
        _text(
            "footer-label",
            (grid.margin, 6_146_800, grid.span(0, 4), 254_000),
            "统一网关稳定性专项复盘 · 内部复盘",
            size=9,
        ),
        _text(
            "page-number",
            (grid.column(10), 6_146_800, grid.span(10, 2), 254_000),
            f"{number} / 7",
            size=10,
            align="right",
        ),
    ]


def _generate_gateway_images() -> tuple[str, str]:
    asset_dir = Path(tempfile.mkdtemp(prefix="marguerite-retro-"))
    high_path = asset_dir / "gateway.png"
    low_path = asset_dir / "gateway-low.png"
    image = Image.new("RGB", (1200, 900), BG)
    draw = ImageDraw.Draw(image)
    draw.rounded_rectangle((90, 90, 1110, 810), radius=52, fill=WHITE)
    draw.rounded_rectangle((420, 270, 780, 630), radius=42, fill=DARK)
    draw.rounded_rectangle((485, 340, 715, 560), radius=28, fill=TEAL)
    for y in (250, 450, 650):
        draw.line((190, y, 420, 450), fill=TEAL, width=22)
        draw.line((780, 450, 1010, y), fill=TEAL, width=22)
        draw.ellipse((130, y - 60, 250, y + 60), fill=AMBER if y == 450 else DARK)
        draw.ellipse((950, y - 60, 1070, y + 60), fill=TEAL)
    draw.ellipse((710, 235, 805, 330), fill=RED)
    draw.arc((455, 305, 745, 595), start=205, end=335, fill=WHITE, width=18)
    image.save(high_path, format="PNG")
    image.resize((96, 72), Image.Resampling.LANCZOS).save(low_path, format="PNG")
    return str(low_path), str(high_path)


def _cover(grid: Grid, defective: bool, low_path: str, high_path: str) -> SlideSpec:
    subtitle_box = (762_000, 2_413_000, 5_842_000, 889_000)
    subtitle = "从重复告警到可验证恢复"
    subtitle_color = DARK
    subtitle_meta: dict[str, Any] = {}
    if defective:
        subtitle = (
            "本次复盘沿请求入口、网关路由、服务探针与恢复记录逐段核对，确认真正拖慢恢复的不是单一组件，"
            "而是告警确认、切换审批和业务验证之间缺少统一时间线与明确负责人。"
        )
        subtitle_color = BG
        subtitle_meta = {
            "correction_box": subtitle_box,
            "min_font_size": 12,
        }
        subtitle_box = (762_000, 6_477_000, 5_842_000, 889_000)

    elements = [
        _shape(
            "cover-accent",
            (grid.margin, grid.margin, 127_000, 5_943_600),
            TEAL,
            role="background",
            z=0,
        ),
        _text(
            "cover-kicker",
            (762_000, 762_000, 5_842_000, 381_000),
            "稳定性工程组 · 内部复盘",
            size=14,
            bold=True,
        ),
        _text(
            "cover-title",
            (762_000, 1_397_000, 6_350_000, 889_000),
            TITLE,
            size=36,
            family=TITLE_FONT,
            bold=True,
            role="title",
        ),
        _text(
            "cover-subtitle",
            subtitle_box,
            subtitle,
            size=20,
            color=subtitle_color,
            meta=subtitle_meta,
        ),
        _text(
            "cover-period",
            (762_000, 3_429_000, 5_842_000, 381_000),
            "复盘周期：九月十五日至十月十五日",
            size=13,
        ),
        _card("cover-chip", (762_000, 4_191_000, 2_032_000, 635_000), "cover-chip", DARK),
        _text(
            "cover-chip-text",
            (889_000, 4_318_000, 1_778_000, 381_000),
            "聚焦恢复，不追责",
            size=14,
            color=WHITE,
            background=DARK,
            align="center",
            group="cover-chip",
        ),
        _card(
            "cover-chip-two", (2_921_000, 4_191_000, 2_286_000, 635_000), "cover-chip-two", AMBER
        ),
        _text(
            "cover-chip-two-text",
            (3_048_000, 4_318_000, 2_032_000, 381_000),
            "证据驱动改进",
            size=14,
            background=AMBER,
            align="center",
            group="cover-chip-two",
        ),
        Element(
            id="cover-gateway-image",
            kind="image",
            box=(7_366_000, 1_143_000, 4_368_800, 4_826_000),
            z=1,
            role="content",
            meta={
                "path": low_path if defective else high_path,
                "high_dpi_path": high_path,
                "mode": "cover",
                "focus_x": 0.5,
                "focus_y": 0.5,
                "group": "cover-visual",
            },
        ),
    ]
    elements.extend(_footer(grid, 1))
    return SlideSpec(name="cover", elements=elements, background=BG)


def _agenda(grid: Grid) -> SlideSpec:
    elements = _header(grid, "议程 · 九十分钟", "把故障时间留给事实，把改进落到负责人")
    rows = [
        ("一", "事实基线", "统一事故窗口、影响范围与指标口径，先对齐事实，再讨论判断。", TEAL),
        ("二", "恢复链路", "沿发现、定位、切换、验证四个环节，找出等待与重复操作。", AMBER),
        ("三", "行动闭环", "明确保持、停止、启动三类动作，并为每项动作指定验收信号。", RED),
    ]
    for index, (number, heading, body, accent) in enumerate(rows, start=1):
        y = 1_778_000 + (index - 1) * 1_397_000
        group = f"agenda-item-{index}"
        card_box = (grid.margin, y, grid.span(0, 12), 1_143_000)
        elements.extend(
            [
                _card(f"agenda-card-{index}", card_box, group),
                _shape(
                    f"agenda-accent-{index}",
                    (grid.margin, y, 127_000, 1_143_000),
                    accent,
                    group=group,
                ),
                _text(
                    f"agenda-number-{index}",
                    (762_000, y + 254_000, 762_000, 635_000),
                    number,
                    size=26,
                    color=TEAL,
                    family=TITLE_FONT,
                    background=WHITE,
                    align="center",
                    role="title",
                    group=group,
                ),
                _text(
                    f"agenda-heading-{index}",
                    (1_651_000, y + 190_500, 3_302_000, 508_000),
                    heading,
                    size=20,
                    family=TITLE_FONT,
                    background=WHITE,
                    bold=True,
                    role="title",
                    group=group,
                ),
                _text(
                    f"agenda-body-{index}",
                    (5_207_000, y + 190_500, 6_146_800, 762_000),
                    body,
                    size=15,
                    background=WHITE,
                    group=group,
                ),
            ]
        )
    elements.extend(_footer(grid, 2))
    return SlideSpec(name="agenda", elements=elements, background=BG)


def _section(grid: Grid) -> SlideSpec:
    elements = _header(grid, "事故链路 · 原生形状时间轴", "四次交接，暴露了恢复路径的三个断点")
    elements.append(
        _line(
            "timeline-axis",
            (1_651_000, 3_238_500, 8_509_000, 0),
            width=2,
            role="background",
        )
    )
    stages = [
        ("一", "发现", "告警出现后\n十二分钟才确认", TEAL),
        ("二", "定位", "三套看板口径\n增加交叉核对", AMBER),
        ("三", "切换", "预案可执行\n审批等待九分钟", RED),
        ("四", "验证", "恢复后缺少\n统一业务探针", TEAL),
    ]
    xs = [457_200, 3_302_000, 6_146_800, 8_991_600]
    for index, ((number, heading, body, accent), x) in enumerate(
        zip(stages, xs, strict=True), start=1
    ):
        group = f"timeline-stage-{index}"
        circle_box = (x + 825_500, 2_413_000, 635_000, 635_000)
        elements.extend(
            [
                _card(f"timeline-card-{index}", (x, 2_159_000, 2_286_000, 2_286_000), group),
                _shape(
                    f"timeline-node-{index}",
                    circle_box,
                    accent,
                    shape="oval",
                    group=group,
                ),
                _text(
                    f"timeline-number-{index}",
                    circle_box,
                    number,
                    size=24,
                    color=DARK if accent == AMBER else WHITE,
                    family=TITLE_FONT,
                    background=accent,
                    align="center",
                    role="title",
                    group=group,
                ),
                _text(
                    f"timeline-heading-{index}",
                    (x + 254_000, 3_175_000, 1_778_000, 381_000),
                    heading,
                    size=20,
                    family=TITLE_FONT,
                    background=WHITE,
                    align="center",
                    role="title",
                    group=group,
                ),
                _text(
                    f"timeline-body-{index}",
                    (x + 254_000, 3_683_000, 1_778_000, 635_000),
                    body,
                    size=13,
                    background=WHITE,
                    align="center",
                    group=group,
                ),
            ]
        )
    for index, x in enumerate((2_870_000, 5_714_500, 8_559_000), start=1):
        elements.append(
            _shape(
                f"timeline-chevron-{index}",
                (x, 2_984_500, 381_000, 508_000),
                AMBER,
                shape="chevron",
                group="timeline-links",
            )
        )
    elements.extend(
        [
            _card(
                "cause-card",
                (grid.margin, 4_826_000, grid.span(0, 12), 889_000),
                "cause-summary",
                DARK,
            ),
            _text(
                "cause-text",
                (762_000, 5_080_000, 10_668_000, 381_000),
                "共同根因：告警、预案与验证分散在不同系统，恢复依赖个人经验。",
                size=18,
                color=WHITE,
                background=DARK,
                align="center",
                group="cause-summary",
            ),
        ]
    )
    elements.extend(_footer(grid, 3))
    return SlideSpec(name="section", elements=elements, background=BG)


def _data(grid: Grid) -> SlideSpec:
    elements = _header(grid, "数据证据 · 目标与实际", "三项指标未同时达标，恢复验证是最大缺口")
    metrics = [
        ("请求成功率 · 实际 / 目标", "99.90% / 99.95%", TEAL),
        ("五分钟恢复率 · 实际 / 目标", "82% / 95%", RED),
        ("告警确认率 · 实际 / 目标", "75% / 90%", AMBER),
    ]
    for index, (label, value, accent) in enumerate(metrics):
        x = grid.column(index * 4)
        width = grid.span(index * 4, 4)
        group = f"metric-{index + 1}"
        elements.extend(
            [
                _card(f"metric-card-{index + 1}", (x, 1_778_000, width, 1_016_000), group),
                _shape(
                    f"metric-accent-{index + 1}",
                    (x, 1_778_000, width, 127_000),
                    accent,
                    role="decoration",
                    group=group,
                ),
                _text(
                    f"metric-label-{index + 1}",
                    (x + 254_000, 1_905_000, width - 508_000, 254_000),
                    label,
                    size=12,
                    background=WHITE,
                    group=group,
                ),
                _text(
                    f"metric-value-{index + 1}",
                    (x + 254_000, 2_222_500, width - 508_000, 444_500),
                    value,
                    size=24,
                    family=TITLE_FONT,
                    background=WHITE,
                    bold=True,
                    role="title",
                    group=group,
                ),
            ]
        )
    elements.extend(
        [
            Element(
                id="target-actual-chart",
                kind="chart",
                box=(grid.margin, 3_048_000, grid.span(0, 8), 2_667_000),
                font_family=BODY_FONT,
                font_color=DARK,
                background=WHITE,
                meta={
                    "chart_type": "column",
                    "categories": ["请求成功率", "五分钟恢复率", "告警确认率"],
                    "series": [
                        {"name": "目标", "values": [99.95, 95, 90], "color": DARK},
                        {"name": "实际", "values": [99.90, 82, 75], "color": TEAL},
                    ],
                    "legend": True,
                },
            ),
            _shape(
                "data-insight-card",
                (grid.column(8), 3_048_000, grid.span(8, 4), 2_667_000),
                DARK,
                role="content",
                group="data-insight",
            ),
            _text(
                "data-insight-title",
                (grid.column(8) + 254_000, 3_302_000, grid.span(8, 4) - 508_000, 381_000),
                "差距不在请求入口",
                size=20,
                color=WHITE,
                family=TITLE_FONT,
                background=DARK,
                role="title",
                group="data-insight",
            ),
            _text(
                "data-insight-body",
                (grid.column(8) + 254_000, 3_810_000, grid.span(8, 4) - 508_000, 1_270_000),
                "实际值与目标值的差距集中在恢复和确认环节。\n下周先把业务探针纳入切换验收。",
                size=14,
                color=WHITE,
                background=DARK,
                group="data-insight",
            ),
            _text(
                "data-insight-action",
                (grid.column(8) + 254_000, 5_207_000, grid.span(8, 4) - 508_000, 381_000),
                "优先补验证，不再加看板",
                size=14,
                color=AMBER,
                background=DARK,
                bold=True,
                group="data-insight",
            ),
            _text(
                "data-disclaimer",
                (grid.margin, 5_842_000, 3_810_000, 254_000),
                "演示数据，仅用于版式验收",
                size=10,
                color=DARK,
            ),
        ]
    )
    elements.extend(_footer(grid, 4))
    return SlideSpec(name="data", elements=elements, background=BG)


def _comparison(grid: Grid) -> SlideSpec:
    elements = _header(grid, "行动对照 · 保持、停止、启动", "把复盘结论转成可检查的工作方式")
    elements.append(
        Element(
            id="retro-action-table",
            kind="table",
            box=(grid.margin, 1_778_000, grid.span(0, 12), 3_556_000),
            font_family=BODY_FONT,
            font_color=DARK,
            background=WHITE,
            meta={
                "rows": [
                    ["类型", "具体动作", "负责人", "验收信号"],
                    ["保持", "每日合并告警复盘，保留同一时间线", "值班经理", "交接记录无重复事件"],
                    ["停止", "停止多群同步截图与口头确认", "所有值班人员", "统一入口完成确认"],
                    [
                        "开始",
                        "切换前自动运行网关与业务探针",
                        "稳定性工程组",
                        "探针结果进入恢复记录",
                    ],
                ],
                "header_fill": DARK,
                "cell_fill": WHITE,
                "font_size": 13,
            },
        )
    )
    summaries = [
        ("保持：已有证据", TEAL),
        ("停止：低效交接", RED),
        ("启动：自动验收", AMBER),
    ]
    for index, (label, accent) in enumerate(summaries):
        x = grid.column(index * 4)
        width = grid.span(index * 4, 4)
        group = f"comparison-{index + 1}"
        elements.extend(
            [
                _card(f"comparison-card-{index + 1}", (x, 5_461_000, width, 381_000), group),
                _shape(
                    f"comparison-accent-{index + 1}",
                    (x, 5_461_000, 127_000, 381_000),
                    accent,
                    group=group,
                ),
                _text(
                    f"comparison-text-{index + 1}",
                    (x + 254_000, 5_461_000, width - 508_000, 381_000),
                    label,
                    size=14,
                    background=WHITE,
                    bold=True,
                    align="center",
                    group=group,
                ),
            ]
        )
    elements.extend(_footer(grid, 5))
    return SlideSpec(name="comparison", elements=elements, background=BG)


def _conclusion(grid: Grid) -> SlideSpec:
    elements = _header(
        grid, "结论与承诺 · 三十天闭环", "稳定性不靠英雄值守，而靠每次都能执行的默认路径"
    )
    actions = [
        (
            "七天内",
            "值班经理",
            "统一事故时间线\n并封存复盘证据",
            "验收：每场事故只有一份事实底稿",
            TEAL,
        ),
        (
            "三十天内",
            "稳定性工程组",
            "把业务探针接入\n切换与恢复验收",
            "验收：恢复记录自动附带探针结果",
            AMBER,
        ),
        (
            "九十天内",
            "服务负责人",
            "完成两次无预告\n跨机房切换演练",
            "验收：五分钟恢复率达到百分之九十五",
            TEAL,
        ),
    ]
    for index, (period, owner, action, acceptance, accent) in enumerate(actions):
        x = grid.column(index * 4)
        width = grid.span(index * 4, 4)
        group = f"conclusion-{index + 1}"
        elements.extend(
            [
                _card(f"conclusion-card-{index + 1}", (x, 1_905_000, width, 3_302_000), group),
                _shape(
                    f"conclusion-accent-{index + 1}",
                    (x, 1_905_000, width, 127_000),
                    accent,
                    group=group,
                ),
                _text(
                    f"conclusion-period-{index + 1}",
                    (x + 254_000, 2_159_000, width - 508_000, 444_500),
                    period,
                    size=24,
                    color=TEAL,
                    family=TITLE_FONT,
                    background=WHITE,
                    role="title",
                    group=group,
                ),
                _text(
                    f"conclusion-owner-{index + 1}",
                    (x + 254_000, 2_794_000, width - 508_000, 381_000),
                    f"负责人：{owner}",
                    size=13,
                    background=WHITE,
                    group=group,
                ),
                _text(
                    f"conclusion-action-{index + 1}",
                    (x + 254_000, 3_302_000, width - 508_000, 889_000),
                    action,
                    size=17,
                    background=WHITE,
                    bold=True,
                    group=group,
                ),
                _text(
                    f"conclusion-acceptance-{index + 1}",
                    (x + 254_000, 4_445_000, width - 508_000, 508_000),
                    acceptance,
                    size=13,
                    background=WHITE,
                    group=group,
                ),
            ]
        )
    elements.append(
        _text(
            "conclusion-quote",
            (grid.margin, 5_461_000, grid.span(0, 12), 381_000),
            "下一次故障，用同一条时间线、同一套探针、同一份恢复记录。",
            size=18,
            bold=True,
            align="center",
        )
    )
    elements.extend(_footer(grid, 6))
    return SlideSpec(name="conclusion", elements=elements, background=BG)


def _thanks(grid: Grid) -> SlideSpec:
    elements = [
        _shape(
            "thanks-accent",
            (grid.margin, grid.margin, 127_000, 5_943_600),
            TEAL,
            role="background",
            z=0,
        ),
        _text(
            "thanks-kicker",
            (762_000, 1_143_000, 10_668_000, 381_000),
            "复盘结束 · 改进开始",
            size=14,
            bold=True,
        ),
        _text(
            "thanks-title",
            (762_000, 1_778_000, 10_668_000, 889_000),
            "谢谢，下一步按验收信号见面。",
            size=40,
            family=TITLE_FONT,
            bold=True,
            role="title",
        ),
        _text(
            "thanks-subtitle",
            (762_000, 2_921_000, 9_652_000, 635_000),
            "让每一次故障，都成为下一次稳定性的证据。",
            size=20,
        ),
        _card("thanks-next-card", (762_000, 4_064_000, 10_668_000, 1_143_000), "thanks-next", DARK),
        _text(
            "thanks-next-text",
            (1_016_000, 4_318_000, 10_160_000, 508_000),
            "下次检查：十月二十二日，只看探针覆盖率与恢复达标率",
            size=18,
            color=WHITE,
            background=DARK,
            align="center",
            group="thanks-next",
        ),
    ]
    elements.extend(_footer(grid, 7))
    return SlideSpec(name="thanks", elements=elements, background=BG)


def build_retro_deck(defective: bool = False) -> DeckSpec:
    grid = Grid()
    low_path, high_path = _generate_gateway_images()
    slides = [
        _cover(grid, defective, low_path, high_path),
        _agenda(grid),
        _section(grid),
        _data(grid),
        _comparison(grid),
        _conclusion(grid),
        _thanks(grid),
    ]
    return DeckSpec(scene="project_retro", title=TITLE, slides=slides)
