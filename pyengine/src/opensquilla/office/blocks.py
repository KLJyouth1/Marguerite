"""块模型：段落 / 标题 / 列表 / 表格 / 图片 / 图表 / 提示 / 引言 / 指标 / 分页。

一份内容就是「有序的块数组」。docx 与 pptx 各自把这套块落到自己的版式上，
所以同一份内容可以既出 Word 又出 PPT，不需要两份素材。

行内标记（runs）支持有限的 Markdown 子集：``**粗**``、``*斜*``、``__下划线__``、
`` `代码` ``、``[文字](链接)``。解析顺序固定，不支持嵌套 —— 宁可少而确定，
也不做一个半吊子 Markdown。
"""

from __future__ import annotations

import re
from collections.abc import Iterable
from dataclasses import dataclass, field
from typing import Any

from opensquilla.office.errors import (
    CODE_CHART_INVALID,
    CODE_IMAGE_NOT_FOUND,
    CODE_INVALID_BLOCK,
    CODE_TOO_MANY_COLUMNS,
    OfficeRenderError,
    block_error,
)

#: 允许的块类型。新增类型必须同时在三处实现（docx / pptx / preview），
#: 否则生成时会被判为未知块 —— 这是有意的，避免「声明了但没人渲染」。
BLOCK_KINDS: tuple[str, ...] = (
    "heading",
    "paragraph",
    "list",
    "table",
    "image",
    "chart",
    "callout",
    "quote",
    "metric",
    "divider",
    "pagebreak",
    "toc",
)

#: 表格列数上限（再多 Warp/Word 都不好读，且会撑破版心）。
MAX_TABLE_COLUMNS = 10
#: 表格行数上限（防御性，避免一份文件几千行把 WPS 拖死）。
MAX_TABLE_ROWS = 400
#: 单块正文字数上限。超过就报错而不是静默截断。
MAX_PARAGRAPH_CHARS = 4000

# 模型按 Excel / PowerPoint 习惯用的图表类型名，统一折到三种渲染实现上。
_CHART_TYPE_ALIASES = {
    "column": "bar",
    "column_stacked": "bar",
    "col": "bar",
    "stacked_bar": "bar",
    "stackedbar": "bar",
    "histogram": "bar",
    "area": "line",
    "line_chart": "line",
    "donut": "pie",
    "doughnut": "pie",
    "linechart": "line",
    "barchart": "bar",
    "piechart": "pie",
}


@dataclass(frozen=True)
class Run:
    """一段带样式的行内文本。"""

    text: str
    bold: bool = False
    italic: bool = False
    underline: bool = False
    code: bool = False
    link: str = ""


_LINK_RE = re.compile(r"\[([^\]]+)\]\(([^)\s]+)\)")


def parse_runs(text: str) -> list[Run]:
    """把行内标记解析成 runs。未闭合的标记按字面量保留。"""

    if not text:
        return []
    runs: list[Run] = []
    buffer: list[str] = []
    i = 0
    n = len(text)

    def flush() -> None:
        if buffer:
            runs.append(Run(text="".join(buffer)))
            buffer.clear()

    while i < n:
        ch = text[i]
        if ch == "[":
            match = _LINK_RE.match(text, i)
            if match:
                flush()
                runs.append(Run(text=match.group(1), link=match.group(2), underline=True))
                i = match.end()
                continue
        if text.startswith("**", i) and text.find("**", i + 2) > i + 2:
            end = text.find("**", i + 2)
            flush()
            runs.append(Run(text=text[i + 2 : end], bold=True))
            i = end + 2
            continue
        if text.startswith("__", i) and text.find("__", i + 2) > i + 2:
            end = text.find("__", i + 2)
            flush()
            runs.append(Run(text=text[i + 2 : end], underline=True))
            i = end + 2
            continue
        if ch == "`":
            end = text.find("`", i + 1)
            if end > i + 1:
                flush()
                runs.append(Run(text=text[i + 1 : end], code=True))
                i = end + 1
                continue
        if ch == "*" and text.find("*", i + 1) > i + 1:
            end = text.find("*", i + 1)
            flush()
            runs.append(Run(text=text[i + 1 : end], italic=True))
            i = end + 1
            continue
        buffer.append(ch)
        i += 1
    flush()
    return runs


def plain_text(text: str) -> str:
    """去掉行内标记，得到纯文本（用于摘要、目录、页面标题）。"""

    return "".join(run.text for run in parse_runs(text))


@dataclass
class Block:
    """一个内容块。不同 ``kind`` 只用到其中一部分字段。"""

    kind: str
    index: int = 0
    #: 文本（heading/paragraph/quote/callout 用）；可含行内标记。
    text: str = ""
    #: 标题层级 1–4。
    level: int = 1
    #: 列表项（list 用）。
    items: list[str] = field(default_factory=list)
    #: 列表是否有序。
    ordered: bool = False
    #: 表格单元格（table 用）。第一行是表头。
    rows: list[list[str]] = field(default_factory=list)
    #: 相对列宽（table 用），长度必须等于列数。
    widths: list[float] = field(default_factory=list)
    #: 表格首行是否为表头。
    header: bool = True
    #: 图片路径（image 用）。
    path: str = ""
    #: 图片替代文本 / 图表说明。
    alt: str = ""
    #: 图注（image/chart 用）。
    caption: str = ""
    #: 图片宽度（磅，0 表示按版心自适应）。
    width_pt: float = 0.0
    #: 图表类型：bar | line | pie。
    chart_type: str = ""
    chart_title: str = ""
    categories: list[str] = field(default_factory=list)
    series: list[dict[str, Any]] = field(default_factory=list)
    stacked: bool = False
    #: 提示语气：info | success | warning | danger。
    tone: str = "info"
    #: 指标卡（metric 用）。
    metrics: list[dict[str, Any]] = field(default_factory=list)
    #: 对齐：left | center | right。
    align: str = "left"

    # -- 便捷属性 --------------------------------------------------------
    @property
    def plain(self) -> str:
        return plain_text(self.text)

    @property
    def column_count(self) -> int:
        return max((len(row) for row in self.rows), default=0)


def _as_str(value: Any) -> str:
    if value is None:
        return ""
    if isinstance(value, str):
        return value
    if isinstance(value, list):
        return "\n".join(_as_str(item) for item in value)
    if isinstance(value, bool):
        return "是" if value else "否"
    if isinstance(value, (int, float)):
        return f"{value}"
    return str(value)


def _check_image(block: Block, path: str) -> None:
    from pathlib import Path

    candidate = Path(path).expanduser()
    if not candidate.is_file():
        raise OfficeRenderError(
            CODE_IMAGE_NOT_FOUND,
            f"第 {block.index + 1} 块引用的图片不存在：{path}",
            remedy="把图片放到工作区并改成真实路径；不要引用不存在的文件",
            details={"blockIndex": block.index, "path": str(candidate)},
        )
    if candidate.stat().st_size == 0:
        raise OfficeRenderError(
            CODE_IMAGE_NOT_FOUND,
            f"第 {block.index + 1} 块的图片是空文件：{path}",
            remedy="重新导出这张图片；0 字节文件无法嵌入",
            details={"blockIndex": block.index, "path": str(candidate)},
        )


def parse_block(raw: Any, index: int) -> Block:
    """校验并构造一个块。任何不合规都抛带块序号的错误。"""

    if not isinstance(raw, dict):
        raise block_error(index, "块必须是对象（含 type 字段）", remedy="把这一项改成 {type: ...} 形式")
    kind = str(raw.get("type") or raw.get("kind") or "").strip().lower()
    if kind not in BLOCK_KINDS:
        raise block_error(
            index,
            f"未知块类型「{kind or '(空)'}」",
            remedy=f"可用类型：{', '.join(BLOCK_KINDS)}",
        )
    block = Block(kind=kind, index=index)

    if kind in {"heading", "paragraph", "callout", "quote"}:
        text = _as_str(raw.get("text", raw.get("content", "")))
        if not text.strip():
            raise block_error(index, "内容为空", remedy="给 text 一个非空值，或删掉这一块")
        if len(text) > MAX_PARAGRAPH_CHARS:
            raise block_error(
                index,
                f"文本过长（{len(text)} 字，上限 {MAX_PARAGRAPH_CHARS}）",
                remedy="拆成多段；一段只讲一件事",
            )
        block.text = text
        block.align = str(raw.get("align") or "left").lower()
        if kind == "heading":
            level = raw.get("level", 1)
            try:
                block.level = max(1, min(4, int(level)))
            except (TypeError, ValueError):
                block.level = 1
        elif kind == "callout":
            tone = str(raw.get("tone") or "info").lower()
            block.tone = tone if tone in {"info", "success", "warning", "danger"} else "info"
        return block

    if kind == "list":
        items = raw.get("items")
        if isinstance(items, str):
            items = [line.strip() for line in items.splitlines() if line.strip()]
        if not isinstance(items, Iterable) or isinstance(items, (str, bytes, dict)):
            raise block_error(index, "list 需要 items 数组", remedy="写成 items: [\"第一项\", \"第二项\"]")
        block.items = [_as_str(item) for item in items if _as_str(item).strip()]
        if not block.items:
            raise block_error(index, "列表没有任何条目", remedy="至少给一项，或删掉这一块")
        block.ordered = bool(raw.get("ordered", False))
        return block

    if kind == "table":
        rows = raw.get("rows")
        if not isinstance(rows, list) or not rows:
            raise block_error(
                index,
                "表格需要非空 rows（二维数组，第一行是表头）",
                remedy="写成 rows: [[\"列1\",\"列2\"],[\"值1\",\"值2\"]]",
            )
        if len(rows) > MAX_TABLE_ROWS:
            raise block_error(
                index,
                f"表格行数 {len(rows)} 超过上限 {MAX_TABLE_ROWS}",
                remedy="拆成多张表，或用 Excel（xlsx）承载长表",
            )
        parsed: list[list[str]] = []
        for row_index, row in enumerate(rows):
            if not isinstance(row, list):
                raise block_error(index, f"第 {row_index + 1} 行不是数组", remedy="每行都写成数组")
            parsed.append([_as_str(cell) for cell in row])
        columns = max(len(row) for row in parsed)
        if columns > MAX_TABLE_COLUMNS:
            raise OfficeRenderError(
                CODE_TOO_MANY_COLUMNS,
                f"第 {index + 1} 块表格有 {columns} 列，超过上限 {MAX_TABLE_COLUMNS}",
                remedy="减少列数（把长描述合并成一列），或改用 Excel",
                details={"blockIndex": index, "columns": columns, "limit": MAX_TABLE_COLUMNS},
            )
        # 补齐短行，避免渲染器到处判空。
        block.rows = [row + [""] * (columns - len(row)) for row in parsed]
        widths = raw.get("widths") or raw.get("columnWidths")
        if isinstance(widths, list) and len(widths) == columns:
            block.widths = [max(0.1, float(w)) for w in widths]
        block.header = bool(raw.get("header", True))
        block.caption = _as_str(raw.get("caption"))
        return block

    if kind == "image":
        path = _as_str(raw.get("path") or raw.get("imagePath"))
        if not path:
            raise block_error(index, "图片块缺 path", remedy="给出图片在工作区里的真实路径")
        block.path = path
        block.alt = _as_str(raw.get("alt"))
        block.caption = _as_str(raw.get("caption"))
        width = raw.get("width") or raw.get("widthPt") or 0
        try:
            block.width_pt = max(0.0, float(width))
        except (TypeError, ValueError):
            block.width_pt = 0.0
        _check_image(block, path)
        return block

    if kind == "chart":
        # 模型常见的两种写法都接：chartType 用 Excel 的 column/area 也叫柱状/面积。
        chart_type = str(
            raw.get("chartType") or raw.get("chart_type") or raw.get("variant") or ""
        ).strip().lower()
        chart_type = _CHART_TYPE_ALIASES.get(chart_type, chart_type)
        if chart_type not in {"bar", "line", "pie"}:
            raise OfficeRenderError(
                CODE_CHART_INVALID,
                f"第 {index + 1} 块图表类型「{chart_type or '(空)'}」不支持",
                remedy="chartType 用 bar / line / pie（column、area、donut 会自动归到这三类）",
                details={
                    "blockIndex": index,
                    "chartType": chart_type,
                    "example": {
                        "type": "chart",
                        "chartType": "bar",
                        "categories": ["Q1", "Q2"],
                        "series": [{"name": "营收", "values": [120, 180]}],
                    },
                },
            )
        categories = raw.get("categories") or raw.get("labels") or raw.get("x")
        if not isinstance(categories, list) or not categories:
            raise OfficeRenderError(
                CODE_CHART_INVALID,
                f"第 {index + 1} 块图表缺 categories",
                remedy="给一组横轴标签，例如 [\"1月\",\"2月\",\"3月\"]",
                details={"blockIndex": index},
            )
        series_raw = raw.get("series")
        if not isinstance(series_raw, list) or not series_raw:
            raise OfficeRenderError(
                CODE_CHART_INVALID,
                f"第 {index + 1} 块图表缺 series",
                remedy="至少给一个数据系列：series: [{name, values}]",
                details={"blockIndex": index},
            )
        series: list[dict[str, Any]] = []
        for series_index, item in enumerate(series_raw):
            if not isinstance(item, dict):
                raise OfficeRenderError(
                    CODE_CHART_INVALID,
                    f"第 {index + 1} 块图表的第 {series_index + 1} 个系列不是对象",
                    remedy="写成 {name: \"销售额\", values: [12, 18, 30]}",
                    details={"blockIndex": index, "seriesIndex": series_index},
                )
            values = item.get("values")
            if values is None:
                values = item.get("data")
            if values is None:
                values = item.get("points")
            if not isinstance(values, list) or len(values) != len(categories):
                raise OfficeRenderError(
                    CODE_CHART_INVALID,
                    f"第 {index + 1} 块图表系列「{item.get('name') or series_index + 1}」"
                    f"的数据点个数({len(values) if isinstance(values, list) else 0})"
                    f"与 categories({len(categories)}) 不一致",
                    remedy="每个系列的点数必须等于 categories 的个数",
                    details={"blockIndex": index, "seriesIndex": series_index},
                )
            numeric: list[float] = []
            for value in values:
                try:
                    numeric.append(float(value))
                except (TypeError, ValueError):
                    raise OfficeRenderError(
                        CODE_CHART_INVALID,
                        f"第 {index + 1} 块图表系列「{item.get('name') or series_index + 1}」"
                        f"含非数字值 {value!r}",
                        remedy="图表数据只能是数字；文字说明放 categories",
                        details={"blockIndex": index, "seriesIndex": series_index},
                    ) from None
            series.append({"name": _as_str(item.get("name")) or f"系列 {series_index + 1}", "values": numeric})
        block.chart_type = chart_type
        block.categories = [_as_str(item) for item in categories]
        block.series = series
        block.chart_title = _as_str(raw.get("title"))
        block.caption = _as_str(raw.get("caption"))
        block.stacked = bool(raw.get("stacked", chart_type == "bar"))
        return block

    if kind == "metric":
        items = raw.get("items") or raw.get("metrics")
        if not isinstance(items, list) or not items:
            # 单张指标卡的扁平写法（模型最常写的一种）也接：{label, value, delta}。
            if _as_str(raw.get("label")) and _as_str(raw.get("value")):
                items = [raw]
            else:
                raise block_error(
                    index,
                    "metric 需要 items 或单张的 label/value",
                    remedy=(
                        "多卡：{\"type\":\"metric\",\"items\":[{\"label\":\"营收\",\"value\":\"¥1.2 亿\",\"delta\":\"+8%\"}]}；"
                        "单卡：{\"type\":\"metric\",\"label\":\"营收\",\"value\":\"¥1.2 亿\",\"delta\":\"+8%\"}"
                    ),
                    example={"type": "metric", "label": "月活", "value": "18,400", "delta": "+34%"},
                )
        metrics: list[dict[str, Any]] = []
        for item in items:
            if not isinstance(item, dict):
                raise block_error(index, "metric 的每一项必须是对象", remedy="写成 {label: \"营收\", value: \"¥1.2 亿\"}")
            label = _as_str(item.get("label"))
            value = _as_str(item.get("value"))
            if not label or not value:
                raise block_error(index, "metric 项的 label 与 value 都不能为空", remedy="补齐 label 与 value")
            delta = _as_str(item.get("delta"))
            tone = str(item.get("tone") or "").lower()
            if tone not in {"", "positive", "negative", "warning"}:
                tone = ""
            metrics.append({"label": label, "value": value, "delta": delta, "tone": tone})
        block.metrics = metrics
        return block

    if kind in {"divider", "pagebreak", "toc"}:
        return block

    raise block_error(index, f"块类型「{kind}」未实现", remedy="联系维护者，或改用别的块类型")


def parse_blocks(raw_blocks: Any) -> list[Block]:
    """把外部 JSON 块数组校验为 :class:`Block` 列表。"""

    if raw_blocks is None:
        return []
    if not isinstance(raw_blocks, list):
        raise OfficeRenderError(
            CODE_INVALID_BLOCK,
            "blocks 必须是数组",
            remedy='写成 blocks: [{"type": "heading", "text": "..."}]',
        )
    return [parse_block(raw, index) for index, raw in enumerate(raw_blocks)]


__all__ = [
    "BLOCK_KINDS",
    "Block",
    "MAX_TABLE_COLUMNS",
    "MAX_TABLE_ROWS",
    "Run",
    "parse_block",
    "parse_blocks",
    "parse_runs",
    "plain_text",
]
