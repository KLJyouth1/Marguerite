"""Compose the Marguerite logo system from the vector mark + outlined wordmark."""
from __future__ import annotations

from pathlib import Path

from mark_geometry import daisy, hexagon, INK, BLUE, BLUE_LIGHT, STRIKE, PAPER
from wordmark import build_wordmark

PETAL_LIGHT = "#E9F0FF"
CORE_R = 100
# Optical cut for 16–32 px: thicker rays, larger core, tighter gap.
SMALL = dict(petals=6, inner=156, w_in=23, w_out=13, core_r=118, tip="round")
# 16 px only: petals fuse into a solid scalloped daisy silhouette so the mark
# survives the 16×16 grid instead of dissolving into a white blob.
SOLID = dict(petals=6, inner=130, w_in=31, w_out=22, core_r=120, tip="round")


def mark_elements(petal_color: str, core_color: str, *, petals: int = 6, tip: str = "round",
                  outer: float = 400, inner: float = 168, w_in: float = 20,
                  w_out: float = 11, core_r: float = CORE_R) -> str:
    return (
        daisy(petals=petals, color=petal_color, tip=tip, inner=inner, outer=outer,
              w_in=w_in, w_out=w_out)
        + hexagon(core_r, core_color, corner=core_r * 0.2)
    )


def _view(w: float, h: float, x0: float = 0, y0: float = 0) -> tuple[str, str, str]:
    return (f"{w:.2f}", f"{h:.2f}", f"{x0:.2f} {y0:.2f} {w:.2f} {h:.2f}")


def horizontal(*, petal_color: str, core_color: str, text_color: str, dot_color: str,
               bg: str | None = None, mark_size: float = 380, cap: float = 220,
               gap: float = 60, pad: float = 44, weight: int = 500) -> str:
    wm = build_wordmark(cap_height=cap, weight=weight)
    wxb0, wyb0, wxb1, wyb1 = wm["bbox"]
    s = mark_size / 800.0
    mark_left = pad
    baseline = pad + mark_size
    y_top = min(baseline - mark_size, baseline + wyb0) - pad
    word_x = mark_left + mark_size + gap
    x1 = word_x + (wxb1 - wxb0) + pad
    y1 = max(baseline, baseline + wyb1) + pad
    w, h, vb = _view(x1, y1 - y_top, 0, y_top)
    bg_rect = (f'<rect x="0" y="{y_top:.2f}" width="{x1:.2f}" height="{y1-y_top:.2f}" fill="{bg}"/>'
               if bg else "")
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" viewBox="{vb}">
{bg_rect}
<g transform="translate({mark_left - 112*s:.2f} {baseline - mark_size - 112*s:.2f}) scale({s:.4f})">
{mark_elements(petal_color, core_color)}
</g>
<g transform="translate({word_x - wxb0:.2f} {baseline:.2f})">
<path d="{wm['ink']}" fill="{text_color}"/>
<path d="{wm['accent']}" fill="{dot_color}"/>
</g>
</svg>
'''


def stacked(*, petal_color: str, core_color: str, text_color: str, dot_color: str,
            bg: str | None = None, mark_size: float = 460, cap: float = 190,
            gap: float = 72, pad: float = 60, weight: int = 500) -> str:
    wm = build_wordmark(cap_height=cap, weight=weight)
    wxb0, wyb0, wxb1, wyb1 = wm["bbox"]
    word_w = wxb1 - wxb0
    s = mark_size / 800.0
    width = max(mark_size, word_w) + pad * 2
    mark_left = (width - mark_size) / 2
    word_left = (width - word_w) / 2 - wxb0
    baseline = pad + mark_size + gap - wyb0
    y1 = baseline + wyb1 + pad
    _, h, vb = _view(width, y1)
    bg_rect = f'<rect x="0" y="0" width="{width:.2f}" height="{y1:.2f}" fill="{bg}"/>' if bg else ""
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="{width:.2f}" height="{y1:.2f}" viewBox="{vb}">
{bg_rect}
<g transform="translate({mark_left - 112*s:.2f} {pad - 112*s:.2f}) scale({s:.4f})">
{mark_elements(petal_color, core_color)}
</g>
<g transform="translate({word_left:.2f} {baseline:.2f})">
<path d="{wm['ink']}" fill="{text_color}"/>
<path d="{wm['accent']}" fill="{dot_color}"/>
</g>
</svg>
'''


def wordmark_only(*, text_color: str, dot_color: str, cap: float = 220,
                  weight: int = 500) -> str:
    wm = build_wordmark(cap_height=cap, weight=weight)
    x0, y0, x1, y1 = wm["bbox"]
    w, h = x1 - x0, y1 - y0
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="{w:.2f}" height="{h:.2f}" viewBox="{x0:.2f} {y0:.2f} {w:.2f} {h:.2f}">
<path d="{wm['ink']}" fill="{text_color}"/>
<path d="{wm['accent']}" fill="{dot_color}"/>
</svg>
'''


def _centered(elements: str, size: float, canvas: float = 1024.0) -> str:
    s = size / 800.0
    off = canvas / 2 * (1 - s)
    return f'<g transform="translate({off:.3f} {off:.3f}) scale({s:.5f})">\n{elements}\n</g>'


def mark_only(*, petal_color: str, core_color: str, bg: str | None = None,
              small: bool = False, size: float = 800) -> str:
    bg_rect = f'<rect x="0" y="0" width="1024" height="1024" rx="228" ry="228" fill="{bg}"/>' if bg else ""
    if small:
        elements = mark_elements(petal_color, core_color, **SMALL)
    else:
        elements = mark_elements(petal_color, core_color)
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">
{bg_rect}
{_centered(elements, size)}
</svg>
'''


def app_icon(*, petal_color: str = PETAL_LIGHT, core_color: str = STRIKE,
             bg: str = INK, radius: float = 228, shape: str = "rounded",
             size: float = 800, small: bool = False, solid: bool = False,
             transparent: bool = False) -> str:
    if transparent:
        bg_rect = ""
    elif shape == "rounded":
        bg_rect = f'<rect x="0" y="0" width="1024" height="1024" rx="{radius}" ry="{radius}" fill="{bg}"/>'
    elif shape == "circle":
        bg_rect = f'<circle cx="512" cy="512" r="512" fill="{bg}"/>'
    elif shape == "square":
        bg_rect = f'<rect x="0" y="0" width="1024" height="1024" fill="{bg}"/>'
    else:
        raise ValueError(shape)
    if solid:
        elements = mark_elements(petal_color, core_color, **SOLID)
    elif small:
        elements = mark_elements(petal_color, core_color, **SMALL)
    else:
        elements = mark_elements(petal_color, core_color)
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="1024" viewBox="0 0 1024 1024">
{bg_rect}
{_centered(elements, size)}
</svg>
'''


def favicon_svg() -> str:
    return app_icon(size=800, small=True)


if __name__ == "__main__":
    out = Path(__file__).resolve().parent / "prototypes"
    out.mkdir(exist_ok=True)
    files = {
        "final-lockup-light": horizontal(petal_color=BLUE, core_color=STRIKE, text_color=INK, dot_color=STRIKE),
        "final-lockup-dark": horizontal(petal_color=PETAL_LIGHT, core_color=STRIKE, text_color=PETAL_LIGHT, dot_color=STRIKE),
        "final-stacked-dark": stacked(petal_color=PETAL_LIGHT, core_color=STRIKE, text_color=PETAL_LIGHT, dot_color=STRIKE),
        "final-mark": mark_only(petal_color=BLUE, core_color=STRIKE),
        "final-app": app_icon(),
        "final-favicon": favicon_svg(),
    }
    for name, svg in files.items():
        (out / f"{name}.svg").write_text(svg, encoding="utf-8")
    print("composed:", ", ".join(files))
