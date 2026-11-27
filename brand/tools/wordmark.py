"""Convert the bundled Space Grotesk 700 wordmark to outlines with real kerning.

The dot of the "i" is a separate component (uni0307) so it can carry the
brand strike orange without redrawing any letterform.
"""
from __future__ import annotations

from pathlib import Path
import tempfile

import uharfbuzz as hb
from fontTools.ttLib import TTFont
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.boundsPen import BoundsPen
from fontTools.misc.transform import Transform

FONT_SRC = {
    500: Path(r"D:\Downloads\Marguerite\webui\src\assets\fonts\space-grotesk-500.woff2"),
    700: Path(r"D:\Downloads\Marguerite\webui\src\assets\fonts\space-grotesk-700.woff2"),
}
TRACKING_EM = 0.04


def _ttf_path(weight: int = 700) -> Path:
    tt = TTFont(FONT_SRC[weight])
    tt.flavor = None
    tmp = Path(tempfile.gettempdir()) / f"marguerite-space-grotesk-{weight}.ttf"
    tt.save(tmp)
    return tmp


def build_wordmark(text: str = "Marguerite", *, cap_height: float = 240.0, weight: int = 700) -> dict:
    ttf = _ttf_path(weight)
    tt = TTFont(ttf)
    upem = tt["head"].unitsPerEm
    order = tt.getGlyphOrder()
    glyf = tt["glyf"]

    blob = hb.Blob.from_file_path(str(ttf))
    face = hb.Face(blob)
    font = hb.Font(face)
    font.scale = (upem, upem)
    buf = hb.Buffer()
    buf.add_str(text)
    buf.guess_segment_properties()
    hb.shape(font, buf, {"kern": True, "liga": False, "clig": False})

    scale = cap_height / tt["OS/2"].sCapHeight
    tracking = TRACKING_EM * upem
    cursor = 0.0
    ink_parts: list[str] = []
    accent_parts: list[str] = []
    bounds = BoundsPen(None)

    def emit(glyph_name: str, x: float, dx: float = 0.0, dy: float = 0.0, target: list[str] = ink_parts):
        t = Transform(scale, 0, 0, -scale, scale * (x + dx), -scale * dy)
        spen = SVGPathPen(glyf)
        glyf[glyph_name].draw(TransformPen(spen, t), glyf)
        glyf[glyph_name].draw(TransformPen(bounds, t), glyf)
        target.append(spen.getCommands())

    for info, pos in zip(buf.glyph_infos, buf.glyph_positions):
        gname = order[info.codepoint]
        x = cursor + pos.x_offset
        glyph = glyf[gname]
        if gname == "i" and glyph.isComposite():
            for comp in glyph.components:
                target = accent_parts if comp.glyphName == "uni0307" else ink_parts
                emit(comp.glyphName, x, comp.x, comp.y, target)
        else:
            emit(gname, x)
        cursor += pos.x_advance + tracking

    return {
        "ink": "".join(ink_parts),
        "accent": "".join(accent_parts),
        "bbox": bounds.bounds or (0, 0, 0, 0),
        "advance": cursor,
        "upem": upem,
        "scale": scale,
    }


if __name__ == "__main__":
    wm = build_wordmark()
    print("bbox", [round(v, 1) for v in wm["bbox"]], "advance", round(wm["advance"], 1))
    out = Path(__file__).resolve().parent / "prototypes" / "wordmark.svg"
    out.parent.mkdir(exist_ok=True)
    x0, y0, x1, y1 = wm["bbox"]
    pad = 24
    svg = f'''<svg xmlns="http://www.w3.org/2000/svg" width="{x1-x0+pad*2:.0f}" height="{y1-y0+pad*2:.0f}" viewBox="{x0-pad:.1f} {y0-pad:.1f} {x1-x0+pad*2:.1f} {y1-y0+pad*2:.1f}">
<rect x="{x0-pad:.1f}" y="{y0-pad:.1f}" width="{x1-x0+pad*2:.1f}" height="{y1-y0+pad*2:.1f}" fill="#0B0E14"/>
<path d="{wm['ink']}" fill="#E9F0FF"/>
<path d="{wm['accent']}" fill="#F56600"/>
</svg>
'''
    out.write_text(svg, encoding="utf-8")
    print(out)
