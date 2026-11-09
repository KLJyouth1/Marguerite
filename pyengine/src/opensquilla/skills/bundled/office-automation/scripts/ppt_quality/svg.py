from __future__ import annotations

import os
import re
import zipfile
from pathlib import Path
from typing import Any

from lxml import etree
from pptx.util import Emu

from ppt_quality.model import DeckSpec, Element

NS = {
    "a": "http://schemas.openxmlformats.org/drawingml/2006/main",
    "p": "http://schemas.openxmlformats.org/presentationml/2006/main",
    "r": "http://schemas.openxmlformats.org/officeDocument/2006/relationships",
    "pr": "http://schemas.openxmlformats.org/package/2006/relationships",
    "ct": "http://schemas.openxmlformats.org/package/2006/content-types",
    "asvg": "http://schemas.microsoft.com/office/drawing/2016/SVG/main",
}
IMAGE_REL = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/image"
SVG_EXT_URI = "{96DAC541-7B7A-43D3-8B79-37D633B846F1}"


def add_svg_fallback(slide: Any, element: Element) -> None:
    shape = slide.shapes.add_picture(
        element.meta["fallback_path"],
        *(Emu(value) for value in element.box),
    )
    shape.name = element.id


def _add_svg_to_slide(
    slide_xml: bytes,
    rels_xml: bytes,
    element: Element,
    svg_bytes: bytes,
    media_name: str,
) -> tuple[bytes, bytes, bytes]:
    slide = etree.fromstring(slide_xml)
    picture = next(
        item
        for item in slide.xpath("//p:pic", namespaces=NS)
        if item.xpath("./p:nvPicPr/p:cNvPr/@name", namespaces=NS) == [element.id]
    )
    blip = picture.find("p:blipFill/a:blip", namespaces=NS)
    extension_list = blip.find("a:extLst", namespaces=NS)
    if extension_list is None:
        extension_list = etree.SubElement(blip, f"{{{NS['a']}}}extLst")
    extension = etree.SubElement(extension_list, f"{{{NS['a']}}}ext")
    extension.set("uri", SVG_EXT_URI)
    relationship_id = f"rIdSvg_{re.sub(r'[^A-Za-z0-9_]', '_', element.id)}"
    svg_blip = etree.SubElement(extension, f"{{{NS['asvg']}}}svgBlip")
    svg_blip.set(f"{{{NS['r']}}}embed", relationship_id)

    relationships = etree.fromstring(rels_xml)
    relationship = etree.SubElement(relationships, f"{{{NS['pr']}}}Relationship")
    relationship.set("Id", relationship_id)
    relationship.set("Type", IMAGE_REL)
    relationship.set("Target", f"../media/{media_name}")
    return (
        etree.tostring(slide, encoding="UTF-8", xml_declaration=True, standalone=True),
        etree.tostring(relationships, encoding="UTF-8", xml_declaration=True, standalone=True),
        svg_bytes,
    )


def embed_svg_parts(pptx_path: Path, deck: DeckSpec) -> None:
    with zipfile.ZipFile(pptx_path) as archive:
        infos = archive.infolist()
        parts = {info.filename: archive.read(info.filename) for info in infos}
    for index, slide in enumerate(deck.slides, start=1):
        for element in slide.elements:
            if element.kind != "svg":
                continue
            media_name = f"vector_{re.sub(r'[^A-Za-z0-9_]', '_', element.id)}.svg"
            slide_path = f"ppt/slides/slide{index}.xml"
            rels_path = f"ppt/slides/_rels/slide{index}.xml.rels"
            slide_bytes, rels_bytes, svg_bytes = _add_svg_to_slide(
                parts[slide_path],
                parts[rels_path],
                element,
                Path(element.meta["svg_path"]).read_bytes(),
                media_name,
            )
            parts[slide_path] = slide_bytes
            parts[rels_path] = rels_bytes
            parts[f"ppt/media/{media_name}"] = svg_bytes
    content_types = etree.fromstring(parts["[Content_Types].xml"])
    if not content_types.xpath("./ct:Default[@Extension='svg']", namespaces=NS):
        default = etree.SubElement(content_types, f"{{{NS['ct']}}}Default")
        default.set("Extension", "svg")
        default.set("ContentType", "image/svg+xml")
    parts["[Content_Types].xml"] = etree.tostring(
        content_types,
        encoding="UTF-8",
        xml_declaration=True,
        standalone=True,
    )
    temporary = pptx_path.with_suffix(".svg-tmp.pptx")
    with zipfile.ZipFile(temporary, "w") as output:
        for info in infos:
            output.writestr(info, parts[info.filename])
        for name, data in parts.items():
            if name not in {info.filename for info in infos}:
                output.writestr(name, data)
    os.replace(temporary, pptx_path)
