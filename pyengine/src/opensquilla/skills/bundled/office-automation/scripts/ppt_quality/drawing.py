from __future__ import annotations

from pathlib import Path
from typing import Any

from PIL import Image
from pptx import Presentation
from pptx.chart.data import CategoryChartData
from pptx.dml.color import RGBColor
from pptx.enum.chart import XL_CHART_TYPE, XL_LEGEND_POSITION
from pptx.enum.shapes import MSO_CONNECTOR, MSO_SHAPE
from pptx.enum.text import MSO_ANCHOR, MSO_AUTO_SIZE, PP_ALIGN
from pptx.oxml.ns import qn
from pptx.oxml.xmlchemy import OxmlElement
from pptx.util import Emu, Pt

from ppt_quality.metrics import emu_box_to_pixel
from ppt_quality.model import DeckSpec, Element
from ppt_quality.svg import add_svg_fallback, embed_svg_parts
from ppt_quality.text_layout import image_contain_plan, image_cover_plan

SHAPES = {
    "rect": MSO_SHAPE.RECTANGLE,
    "rounded": MSO_SHAPE.ROUNDED_RECTANGLE,
    "oval": MSO_SHAPE.OVAL,
    "chevron": MSO_SHAPE.CHEVRON,
    "triangle": MSO_SHAPE.ISOSCELES_TRIANGLE,
    "hexagon": MSO_SHAPE.HEXAGON,
}
CHARTS = {
    "column": XL_CHART_TYPE.COLUMN_CLUSTERED,
    "bar": XL_CHART_TYPE.BAR_CLUSTERED,
    "line": XL_CHART_TYPE.LINE_MARKERS,
    "pie": XL_CHART_TYPE.PIE,
}
ALIGN = {"left": PP_ALIGN.LEFT, "center": PP_ALIGN.CENTER, "right": PP_ALIGN.RIGHT}
VALIGN = {"top": MSO_ANCHOR.TOP, "middle": MSO_ANCHOR.MIDDLE, "bottom": MSO_ANCHOR.BOTTOM}


def _rgb(value: str) -> RGBColor:
    value = value.lstrip("#")
    return RGBColor.from_string(value.upper())


def _name(shape: Any, element: Element) -> None:
    shape.name = element.id


def _set_run(run: Any, element: Element) -> None:
    run.font.name = element.font_family
    run.font.size = Pt(element.font_size)
    run.font.bold = element.bold
    run.font.color.rgb = _rgb(element.font_color)
    properties = run._r.get_or_add_rPr()
    east_asian = properties.find(qn("a:ea"))
    if east_asian is None:
        east_asian = OxmlElement("a:ea")
        properties.append(east_asian)
    east_asian.set("typeface", element.font_family)
    properties.set("lang", "zh-CN")


def _add_text(slide: Any, element: Element) -> None:
    shape = slide.shapes.add_textbox(*(Emu(value) for value in element.box))
    _name(shape, element)
    frame = shape.text_frame
    frame.clear()
    frame.word_wrap = True
    frame.auto_size = MSO_AUTO_SIZE.NONE
    frame.margin_left = frame.margin_right = frame.margin_top = frame.margin_bottom = 0
    frame.vertical_anchor = VALIGN[element.valign]
    lines = element.meta.get("lines") or (element.text or "").split("\n")
    line_height = element.meta.get("line_height_px", element.font_size * 2.4)
    for index, line in enumerate(lines):
        paragraph = frame.paragraphs[0] if index == 0 else frame.add_paragraph()
        paragraph.alignment = ALIGN[element.align]
        paragraph.space_before = paragraph.space_after = Pt(0)
        paragraph.line_spacing = Pt(line_height / 2)
        run = paragraph.add_run()
        run.text = line
        _set_run(run, element)


def _add_shape(slide: Any, element: Element) -> None:
    shape = slide.shapes.add_shape(
        SHAPES[element.meta.get("shape", "rect")],
        *(Emu(value) for value in element.box),
    )
    _name(shape, element)
    if element.fill:
        shape.fill.solid()
        shape.fill.fore_color.rgb = _rgb(element.fill)
    else:
        shape.fill.background()
    if element.meta.get("line_color"):
        shape.line.color.rgb = _rgb(element.meta["line_color"])
        shape.line.width = Pt(element.meta.get("line_width", 1))
    else:
        shape.line.fill.background()


def _add_line(slide: Any, element: Element) -> None:
    x, y, width, height = element.box
    shape = slide.shapes.add_connector(
        MSO_CONNECTOR.STRAIGHT,
        Emu(x),
        Emu(y),
        Emu(x + width),
        Emu(y + height),
    )
    _name(shape, element)
    shape.line.color.rgb = _rgb(element.meta.get("line_color", element.fill or "#17233D"))
    shape.line.width = Pt(element.meta.get("line_width", 1))


def _add_chart(slide: Any, element: Element) -> None:
    data = CategoryChartData()
    data.categories = element.meta["categories"]
    for series in element.meta["series"]:
        data.add_series(series["name"], series["values"])
    frame = slide.shapes.add_chart(
        CHARTS[element.meta.get("chart_type", "column")],
        *(Emu(value) for value in element.box),
        data,
    )
    _name(frame, element)
    chart = frame.chart
    chart.has_title = False
    chart.has_legend = element.meta.get("legend", True)
    if chart.has_legend:
        chart.legend.position = XL_LEGEND_POSITION.BOTTOM
        chart.legend.include_in_layout = False
        chart.legend.font.size = Pt(10)
    chart.font.size = Pt(10)
    chart.font.name = element.font_family
    if element.meta.get("chart_ink"):
        chart.font.color.rgb = _rgb(element.meta["chart_ink"])
        chart.category_axis.tick_labels.font.color.rgb = _rgb(element.meta["chart_ink"])
        chart.value_axis.tick_labels.font.color.rgb = _rgb(element.meta["chart_ink"])
    for series, definition in zip(chart.series, element.meta["series"], strict=True):
        color = _rgb(definition.get("color", "#2E75B6"))
        series.format.fill.solid()
        series.format.fill.fore_color.rgb = color
        series.format.line.color.rgb = color
    if element.meta.get("data_labels"):
        plot = chart.plots[0]
        plot.has_data_labels = True
        plot.gap_width = int(element.meta.get("gap_width") or 60)
        labels = plot.data_labels
        labels.font.size = Pt(10)
        labels.font.bold = True
        labels.font.color.rgb = _rgb(element.meta.get("chart_ink") or "#17233D")
        labels.number_format = str(element.meta.get("number_format") or "General")
        labels.number_format_is_linked = False
    chart.value_axis.has_major_gridlines = False
    values = [float(value) for definition in element.meta["series"] for value in definition["values"]]
    if values and all(value.is_integer() for value in values) and max(values) <= 12:
        chart.value_axis.minimum_scale = 0
        chart.value_axis.maximum_scale = max(values) + 1
        chart.value_axis.major_unit = 1 if max(values) <= 6 else 2
        chart.value_axis.tick_labels.number_format = "0"
        chart.value_axis.tick_labels.number_format_is_linked = False
    chart.value_axis.tick_labels.font.size = Pt(10)
    chart.category_axis.tick_labels.font.size = Pt(10)


def _add_table(slide: Any, element: Element) -> None:
    rows = element.meta["rows"]
    frame = slide.shapes.add_table(
        len(rows),
        len(rows[0]),
        *(Emu(value) for value in element.box),
    )
    _name(frame, element)
    table = frame.table
    for row_index, values in enumerate(rows):
        for column_index, value in enumerate(values):
            cell = table.cell(row_index, column_index)
            cell.margin_left = cell.margin_right = Emu(70_000)
            cell.margin_top = cell.margin_bottom = Emu(45_000)
            cell.fill.solid()
            cell.fill.fore_color.rgb = _rgb(
                element.meta.get("header_fill", "#17365D")
                if row_index == 0
                else element.meta.get("cell_fill", "#F7F9FC")
            )
            cell.text = str(value)
            for paragraph in cell.text_frame.paragraphs:
                paragraph.alignment = ALIGN[element.align]
                for run in paragraph.runs:
                    _set_run(run, element)
                    run.font.size = Pt(element.meta.get("font_size", 12))
                    run.font.color.rgb = _rgb("#FFFFFF" if row_index == 0 else element.font_color)


def _prepare_image(element: Element, assets_dir: Path) -> Path:
    source = Path(element.meta["path"])
    x, y, x2, y2 = emu_box_to_pixel(element.box, dpi=144)
    width, height = max(1, x2 - x), max(1, y2 - y)
    mode = element.meta.get("mode", "cover")
    with Image.open(source) as opened:
        image = opened.convert("RGB")
        if mode == "cover":
            plan = image_cover_plan(
                source_width=image.width,
                source_height=image.height,
                target_width_px=width,
                target_height_px=height,
                focus_x=element.meta.get("focus_x", 0.5),
                focus_y=element.meta.get("focus_y", 0.5),
            )
            image = image.crop(plan["crop_box"]).resize((width, height), Image.Resampling.LANCZOS)
        else:
            plan = image_contain_plan(
                source_width=image.width,
                source_height=image.height,
                target_width_px=width,
                target_height_px=height,
            )
            resized = image.resize(tuple(plan["resize_px"]), Image.Resampling.LANCZOS)
            canvas = Image.new("RGB", (width, height), element.meta.get("letterbox", "#FFFFFF"))
            canvas.paste(resized, tuple(plan["offset_px"]))
            image = canvas
        element.meta["upscale_factor"] = plan["upscale_factor"]
        element.meta["image_plan"] = plan
        assets_dir.mkdir(parents=True, exist_ok=True)
        output = assets_dir / f"{source.stem}_{mode}_{width}x{height}.png"
        image.save(output)
    return output


def _add_image(slide: Any, element: Element, assets_dir: Path) -> None:
    path = _prepare_image(element, assets_dir)
    shape = slide.shapes.add_picture(str(path), *(Emu(value) for value in element.box))
    _name(shape, element)


def _add_element(slide: Any, element: Element, assets_dir: Path) -> None:
    if element.kind == "text":
        _add_text(slide, element)
    elif element.kind == "shape":
        _add_shape(slide, element)
    elif element.kind == "line":
        _add_line(slide, element)
    elif element.kind == "chart":
        _add_chart(slide, element)
    elif element.kind == "table":
        _add_table(slide, element)
    elif element.kind == "image":
        _add_image(slide, element, assets_dir)
    elif element.kind == "svg":
        add_svg_fallback(slide, element)
    else:
        raise ValueError(f"unsupported element kind {element.kind}")


def build_presentation(deck: DeckSpec, output: Path, assets_dir: Path) -> None:
    presentation = Presentation()
    presentation.slide_width, presentation.slide_height = deck.width, deck.height
    for slide_spec in deck.slides:
        slide = presentation.slides.add_slide(presentation.slide_layouts[6])
        slide.background.fill.solid()
        slide.background.fill.fore_color.rgb = _rgb(slide_spec.background)
        for element in sorted(slide_spec.elements, key=lambda item: item.z):
            _add_element(slide, element, assets_dir)
    output.parent.mkdir(parents=True, exist_ok=True)
    presentation.save(output)
    if any(element.kind == "svg" for slide in deck.slides for element in slide.elements):
        embed_svg_parts(output, deck)
