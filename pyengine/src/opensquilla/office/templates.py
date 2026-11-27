"""三套模板：正式汇报 / 产品发布 / 数据报表。

模板 = 一套设计令牌 + 一份可编辑的示例内容。示例内容不是 lorem，而是「真能被拿去改」
的业务骨架，这样用户点开模板就知道每块该填什么。

对外只暴露两个东西：:data:`TEMPLATES`（id → 模板）与 :func:`template_catalog`
（给前端的纯 JSON 目录，含配色/字阶/支持格式）。
"""

from __future__ import annotations

from typing import Any

from opensquilla.office.tokens import DesignTokens, default_tokens

#: 每个模板支持哪些格式。
_SUPPORTED = ("docx", "pptx", "xlsx")


def _deck(product: str) -> list[dict[str, Any]]:
    """12 页宣传演示的骨架（封面/目录/章节/要点/引言/指标/图表/表格/结尾）。"""

    return [
        {
            "layout": "cover",
            "eyebrow": "PRODUCT LAUNCH · 2026",
            "title": product,
            "subtitle": "把「想做的事」变成「已经做完的文件」：一份从需求到产物的完整链路",
            "author": "玛格丽特产品团队",
            "department": "工作台",
            "notes": "开场 30 秒：只讲一件事 —— 这次发布把办公产出从「一段文字」变成了「可直接交付的文件」。",
        },
        {"layout": "toc", "title": "本次发布讲什么"},
        {
            "layout": "section",
            "eyebrow": "SECTION 01",
            "title": "为什么还要再做一次办公生成",
            "subtitle": "过去一年，工作台生成的文件有 6 成需要人工返工排版",
        },
        {
            "layout": "bullets",
            "eyebrow": "问题",
            "title": "三个反复出现的返工场景",
            "blocks": [
                {
                    "type": "list",
                    "items": [
                        "**只有纯文本**：导出的 PPT 是「标题 + 一段话」，字号、留白、层级全靠用户手动调",
                        "**风格不统一**：同一份周报，这周和上周的标题颜色、表格线都不一样",
                        "**数据进不去**：图表要么让用户自己截，要么只能放一张静态图，改数就要重做",
                    ],
                },
                {
                    "type": "callout",
                    "tone": "warning",
                    "text": "结论：能生成文件 ≠ 能交付文件。缺的是版式、令牌和块模型这三层。",
                },
            ],
        },
        {
            "layout": "quote",
            "eyebrow": "用户原话",
            "blocks": [
                {"type": "quote", "text": "“我不是要一份能打开的 PPT，我是要一份明天能直接投屏的 PPT。”"},
                {"type": "paragraph", "text": "—— 某制造业客户，内测反馈 #218"},
            ],
        },
        {
            "layout": "section",
            "eyebrow": "SECTION 02",
            "title": "这次补上的三层能力",
            "subtitle": "块模型 → 设计令牌 → 三种母版版式",
        },
        {
            "layout": "bullets",
            "eyebrow": "能力",
            "title": "一块内容，三种出口",
            "blocks": [
                {
                    "type": "list",
                    "items": [
                        "**块模型**：段落/标题/列表/表格/图片/图表/提示/引言/指标，同一份内容可出 Word 也可出 PPT",
                        "**设计令牌**：颜色、字阶、间距、圆角集中定义，换模板只换令牌",
                        "**真母版**：PPT 的主题色与中西文字体写进 theme 部件，用户新增形状也继承同一套视觉",
                        "**原生公式与图表**：Excel 里是真公式、真图表，改输入就重算",
                    ],
                }
            ],
        },
        {
            "layout": "metrics",
            "eyebrow": "内测读数",
            "title": "首批 120 份文档的实测",
            "blocks": [
                {
                    "type": "metric",
                    "items": [
                        {"label": "平均生成耗时", "value": "1.8 s", "delta": "较上一版 -62%", "tone": "positive"},
                        {"label": "排版返工率", "value": "7%", "delta": "较上一版 -48pp", "tone": "positive"},
                        {"label": "可编辑率", "value": "100%", "delta": "原生 OOXML", "tone": "positive"},
                        {"label": "字体回退", "value": "2 例", "delta": "已定位，缺字库", "tone": "warning"},
                    ],
                },
                {
                    "type": "paragraph",
                    "text": "读数口径：120 份由 32 位内测用户真实提交，返工按「打开后改过版式」计。",
                },
            ],
        },
        {
            "layout": "chart",
            "eyebrow": "数据",
            "title": "返工率随版本下降",
            "blocks": [
                {
                    "type": "chart",
                    "chartType": "line",
                    "title": "排版返工率（%）",
                    "categories": ["v0.21", "v0.22", "v0.23", "v0.24", "本版"],
                    "series": [{"name": "返工率", "values": [55, 42, 31, 19, 7]}],
                },
                {
                    "type": "callout",
                    "tone": "info",
                    "text": "关键拐点在 v0.23：引入设计令牌后，同一模板的文档不再出现「同一个人两次做出来不一样」。",
                },
            ],
        },
        {
            "layout": "table",
            "eyebrow": "对比",
            "title": "与「纯文本导出」的差异",
            "blocks": [
                {
                    "type": "table",
                    "header": True,
                    "widths": [2.2, 2.6, 2.6],
                    "rows": [
                        ["维度", "纯文本导出", "本次块模型"],
                        ["标题层级", "无，靠字号手调", "绑定 Heading 1–4，导航窗格可跳"],
                        ["表格", "制表符对齐的纯文本", "真表格：表头重复、斑马纹、列宽"],
                        ["图表", "截图或没有", "柱/折线/饼，数据驱动可重出"],
                        ["Excel", "一堆数字", "多表 + 公式 + 条件格式 + 原生图表"],
                    ],
                }
            ],
        },
        {
            "layout": "two-column",
            "eyebrow": "怎么用",
            "title": "三步走，不离开对话",
            "blocks": [
                {
                    "type": "list",
                    "items": [
                        "**选模板**：正式汇报 / 产品发布 / 数据报表",
                        "**填内容**：自己写块，或让智能体按大纲填",
                        "**预览后生成**：预览只给结构，生成才落盘",
                    ],
                },
                {
                    "type": "table",
                    "widths": [1.4, 2.0],
                    "rows": [
                        ["格式", "典型用途"],
                        ["pptx", "投屏汇报、发布会"],
                        ["docx", "周报、方案、纪要"],
                        ["xlsx", "预算、明细、看板底表"],
                    ],
                    "header": True,
                },
            ],
        },
        {
            "layout": "end",
            "title": "开始做第一份",
            "subtitle": "在对话里说「用产品发布模板做一份 12 页的发布会 PPT」，剩下的交给工作台。",
            "author": "玛格丽特",
            "contact": "workbench@marguerite.local",
        },
    ]


def _report() -> dict[str, Any]:
    return {
        "eyebrow": "季度经营分析",
        "title": "2026 年第三季度\n经营分析报告",
        "subtitle": "收入结构、成本变化与四季度行动项",
        "author": "经营分析组",
        "department": "战略与运营",
        "blocks": [
            {"type": "toc"},
            {"type": "heading", "level": 1, "text": "一、季度总览"},
            {
                "type": "paragraph",
                "text": "本季度实现营业收入 **1.24 亿元**，同比增长 **18.6%**；经营性现金流净额 2,180 万元，"
                "连续第三个季度为正。收入增长主要来自企业版续费与新签，两者合计贡献增量的 82%。",
            },
            {
                "type": "metric",
                "items": [
                    {"label": "营业收入", "value": "¥1.24 亿", "delta": "同比 +18.6%", "tone": "positive"},
                    {"label": "毛利率", "value": "63.4%", "delta": "环比 +1.2pp", "tone": "positive"},
                    {"label": "净现金", "value": "¥2,180 万", "delta": "连续 3 季为正", "tone": "positive"},
                ],
            },
            {"type": "heading", "level": 2, "text": "1.1 关键结论"},
            {
                "type": "list",
                "ordered": True,
                "items": [
                    "企业版续费率 91.4%，高于年度目标 3.4 个百分点，是收入质量的压舱石。",
                    "客单价提升 11%，但新增客户数同比下降 6%，增长对老客的依赖在加重。",
                    "云资源成本环比上升 9.8%，主要来自视频生成任务，需要在四季度做配额治理。",
                ],
            },
            {"type": "callout", "tone": "warning", "text": "**需要决策**：四季度是否把视频生成配额从「不限」改为「按档位分配」，直接影响 3 个大客户的续约谈判。"},
            {"type": "heading", "level": 1, "text": "二、收入结构"},
            {"type": "paragraph", "text": "按产品线拆分，工作台订阅、企业版授权与增值服务三条线的占比进一步向订阅倾斜。"},
            {
                "type": "table",
                "caption": "表 1　分产品线收入（单位：万元）",
                "widths": [2.4, 1.3, 1.3, 1.2],
                "rows": [
                    ["产品线", "本季收入", "上季收入", "环比"],
                    ["工作台订阅", "6,240", "5,510", "+13.2%"],
                    ["企业版授权", "4,180", "3,960", "+5.6%"],
                    ["增值服务", "1,980", "1,640", "+20.7%"],
                    ["合计", "12,400", "11,110", "+11.6%"],
                ],
            },
            {
                "type": "chart",
                "chartType": "bar",
                "title": "分产品线收入（万元）",
                "caption": "图 1　分产品线收入对比（数据来源：财务系统 2026-10 导出）",
                "categories": ["工作台订阅", "企业版授权", "增值服务"],
                "series": [
                    {"name": "上季度", "values": [5510, 3960, 1640]},
                    {"name": "本季度", "values": [6240, 4180, 1980]},
                ],
            },
            {"type": "heading", "level": 1, "text": "三、成本与效率"},
            {"type": "paragraph", "text": "总体成本 4,540 万元，其中云资源 1,260 万元、人力 2,680 万元、市场 600 万元。"},
            {
                "type": "chart",
                "chartType": "pie",
                "title": "成本结构",
                "categories": ["人力", "云资源", "市场", "其他"],
                "series": [{"name": "成本", "values": [2680, 1260, 600, 300]}],
            },
            {"type": "heading", "level": 2, "text": "3.1 效率读数"},
            {
                "type": "list",
                "items": [
                    "单客户服务成本 3,120 元/月，环比下降 4.1%。",
                    "人均创收 41.3 万元/季，同比提升 9.2%。",
                    "视频任务占云资源成本 46%，但只贡献 9% 的收入。",
                ],
            },
            {
                "type": "quote",
                "text": "成本问题的本质不是花得多，而是花的钱和收入结构不匹配。",
            },
            {"type": "heading", "level": 1, "text": "四、四季度行动项"},
            {
                "type": "table",
                "widths": [0.8, 3.2, 1.4, 1.0],
                "rows": [
                    ["序号", "行动", "负责人", "截止"],
                    ["1", "视频生成配额按档位分配，先灰度 3 家客户", "产品", "10/31"],
                    ["2", "企业版续费提前 60 天触达，覆盖 92% 到期客户", "客户成功", "11/15"],
                    ["3", "云资源按任务类型做成本归因，周报化", "平台", "11/30"],
                ],
            },
            {
                "type": "callout",
                "tone": "success",
                "text": "三项行动全部完成的前提下，四季度收入目标 1.38 亿元、毛利率 64.5% 可达。",
            },
        ],
    }


def _workbook() -> dict[str, Any]:
    return {
        "title": "2026 Q3 经营数据",
        "subtitle": "由工作台自动生成：多表 + 公式 + 条件格式 + 图表",
        "sheets": [
            {
                "name": "分产品线",
                "title": "2026 Q3 分产品线收入",
                "subtitle": "单位：万元；合计与占比为公式，改数字会自动重算",
                "columns": [
                    {"title": "产品线", "width": 18},
                    {"title": "上季度", "width": 13, "format": "#,##0"},
                    {"title": "本季度", "width": 13, "format": "#,##0"},
                    {"title": "环比", "width": 11, "format": "0.0%"},
                    {"title": "占比", "width": 11, "format": "0.0%"},
                ],
                "rows": [
                    ["工作台订阅", 5510, 6240, {"formula": "=C5/B5-1", "format": "0.0%"}, {"formula": "=C5/$C$8", "format": "0.0%"}],
                    ["企业版授权", 3960, 4180, {"formula": "=C6/B6-1", "format": "0.0%"}, {"formula": "=C6/$C$8", "format": "0.0%"}],
                    ["增值服务", 1640, 1980, {"formula": "=C7/B7-1", "format": "0.0%"}, {"formula": "=C7/$C$8", "format": "0.0%"}],
                    ["合计", {"formula": "=SUM(B5:B7)", "format": "#,##0"}, {"formula": "=SUM(C5:C7)", "format": "#,##0"}, {"formula": "=C8/B8-1", "format": "0.0%"}, {"formula": "=C8/$C$8", "format": "0.0%"}],
                ],
                "conditionalFormats": [
                    {"range": "D5:D7", "type": "dataBar", "color": "1F6FEB"},
                    {"range": "E5:E7", "type": "colorScale", "colors": ["FFFFFF", "BDD7F8", "1F6FEB"]},
                    {"range": "D8", "type": "cellIs", "operator": "greaterThan", "formula": ["0"], "fill": "E6F5EE", "font": "1E9E6A"},
                ],
                "charts": [
                    {
                        "type": "bar",
                        "title": "上季度 vs 本季度（万元）",
                        "dataRange": "B4:C7",
                        "categoriesRange": "A5:A7",
                        "anchor": "G4",
                        "width": 17,
                        "height": 9,
                    }
                ],
            },
            {
                "name": "月度明细",
                "title": "月度明细（含累计）",
                "columns": [
                    {"title": "月份", "width": 12},
                    {"title": "新增合同", "width": 12, "format": "#,##0"},
                    {"title": "续费合同", "width": 12, "format": "#,##0"},
                    {"title": "收入", "width": 14, "format": "#,##0"},
                    {"title": "累计收入", "width": 14, "format": "#,##0"},
                    {"title": "目标", "width": 13, "format": "#,##0"},
                    {"title": "达成率", "width": 11, "format": "0.0%"},
                ],
                "rows": [
                    ["7 月", 42, 118, 3860, {"formula": "=SUM($D$4:D4)", "format": "#,##0"}, 3800, {"formula": "=D4/F4", "format": "0.0%"}],
                    ["8 月", 39, 124, 4110, {"formula": "=SUM($D$4:D5)", "format": "#,##0"}, 4000, {"formula": "=D5/F5", "format": "0.0%"}],
                    ["9 月", 47, 131, 4430, {"formula": "=SUM($D$4:D6)", "format": "#,##0"}, 4200, {"formula": "=D6/F6", "format": "0.0%"}],
                    ["合计", {"formula": "=SUM(B4:B6)", "format": "#,##0"}, {"formula": "=SUM(C4:C6)", "format": "#,##0"}, {"formula": "=SUM(D4:D6)", "format": "#,##0"}, {"formula": "=D7", "format": "#,##0"}, {"formula": "=SUM(F4:F6)", "format": "#,##0"}, {"formula": "=D7/F7", "format": "0.0%"}],
                ],
                "conditionalFormats": [
                    {"range": "G4:G6", "type": "cellIs", "operator": "lessThan", "formula": ["1"], "fill": "FDE7E7", "font": "B3261E"},
                    {"range": "G4:G6", "type": "colorScale", "colors": ["FDE7E7", "FFF4D6", "E6F5EE"]},
                ],
                "charts": [
                    {
                        "type": "line",
                        "title": "月度收入与累计",
                        "dataRange": "D3:E6",
                        "categoriesRange": "A4:A6",
                        "anchor": "J4",
                        "width": 16,
                        "height": 9,
                    }
                ],
            },
            {
                "name": "假设与口径",
                "title": "口径说明",
                "columns": [{"title": "项", "width": 22}, {"title": "说明", "width": 62}],
                "rows": [
                    ["收入口径", "含税、按权责发生制确认；企业版授权按交付验收确认。"],
                    ["环比", "（本季度 − 上季度）/ 上季度。"],
                    ["目标", "Q3 期初预算目标，未做期中调整。"],
                    ["数据来源", "财务系统 2026-10-08 导出（报表版本 r1182）。"],
                    ["免责", "本表为内部管理口径，未经审计。"],
                ],
            },
        ],
    }


_TEMPLATE_CONTENT: dict[str, dict[str, Any]] = {
    "formal-report": {"docx": _report(), "pptx": {"slides": _deck("玛格丽特工作台")}, "xlsx": _workbook()},
    "product-launch": {"docx": _report(), "pptx": {"slides": _deck("玛格丽特工作台 v0.2.24")}, "xlsx": _workbook()},
    "data-report": {"docx": _report(), "pptx": {"slides": _deck("Q3 经营数据")}, "xlsx": _workbook()},
}


def _template(tokens: DesignTokens, description: str, formats: tuple[str, ...]) -> dict[str, Any]:
    return {
        "id": tokens.id,
        "label": tokens.label,
        "description": description,
        "tokens": tokens,
        "formats": list(formats),
        "content": _TEMPLATE_CONTENT[tokens.id],
    }


_TOKENS = default_tokens()

TEMPLATES: dict[str, dict[str, Any]] = {
    "formal-report": _template(
        _TOKENS["formal-report"],
        "深蓝 + 金，衬线中文，无圆角。适合对外汇报、季度经营分析、正式方案。",
        _SUPPORTED,
    ),
    "product-launch": _template(
        _TOKENS["product-launch"],
        "深色封面 + 高饱和强调色，无衬线，圆角卡片。适合发布会、产品介绍、对外宣传。",
        _SUPPORTED,
    ),
    "data-report": _template(
        _TOKENS["data-report"],
        "高密度、小字阶、细边框，表格与图表优先。适合周报、看板底表、数据复盘。",
        _SUPPORTED,
    ),
}

DEFAULT_TEMPLATE_ID = "formal-report"


def resolve_template(template_id: str | None) -> dict[str, Any]:
    """按 id 取模板；未知 id 明确报错（不做静默回退到默认模板）。"""

    from opensquilla.office.errors import CODE_INVALID_SPEC, OfficeRenderError

    key = (template_id or DEFAULT_TEMPLATE_ID).strip()
    template = TEMPLATES.get(key)
    if template is None:
        raise OfficeRenderError(
            CODE_INVALID_SPEC,
            f"模板「{key}」不存在",
            remedy=f"可用模板：{', '.join(TEMPLATES)}",
            details={"requested": key, "available": list(TEMPLATES)},
        )
    return template


def template_catalog() -> list[dict[str, Any]]:
    """给前端的模板目录（纯 JSON 可序列化）。"""

    catalog: list[dict[str, Any]] = []
    for template in TEMPLATES.values():
        tokens: DesignTokens = template["tokens"]
        catalog.append(
            {
                "id": template["id"],
                "label": template["label"],
                "description": template["description"],
                "formats": template["formats"],
                "palette": {
                    "bg": tokens.palette.bg,
                    "surface": tokens.palette.surface,
                    "ink": tokens.palette.ink,
                    "inkMuted": tokens.palette.ink_muted,
                    "primary": tokens.palette.primary,
                    "accent": tokens.palette.accent,
                    "border": tokens.palette.border,
                    "darkBg": tokens.palette.dark_bg,
                    "darkInk": tokens.palette.dark_ink,
                    "series": list(tokens.palette.series),
                },
                "typeScale": {
                    "latin": tokens.type_scale.latin,
                    "cjk": tokens.type_scale.cjk,
                    "title": tokens.type_scale.title,
                    "h1": tokens.type_scale.h1,
                    "h2": tokens.type_scale.h2,
                    "body": tokens.type_scale.body,
                    "small": tokens.type_scale.small,
                },
                "rounded": tokens.rounded,
                "page": {
                    "widthIn": tokens.page.width_in,
                    "heightIn": tokens.page.height_in,
                    "marginIn": tokens.page.margin_in,
                },
            }
        )
    return catalog


__all__ = [
    "DEFAULT_TEMPLATE_ID",
    "TEMPLATES",
    "resolve_template",
    "template_catalog",
]
