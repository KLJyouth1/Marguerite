"""Marguerite mark geometry — parametric daisy-engine SVG generator.

Concept: a marguerite flower whose petals are delegated agents around a
hexagonal engine core; the core carries the brand's "strike" orange.
Everything is a pure vector so it survives 16 px favicons and 1024 px icons.
"""
from __future__ import annotations

import math
from pathlib import Path

SIZE = 1024.0
CENTER = SIZE / 2

INK = "#0B0E14"
BLUE = "#1A56DB"
BLUE_LIGHT = "#60A5FA"
PETAL_DARK = "#E9F0FF"
PETAL_LIGHT = BLUE
STRIKE = "#F56600"
PAPER = "#F7F7F8"


def polar(r: float, deg: float) -> tuple[float, float]:
    rad = math.radians(deg)
    return CENTER + r * math.cos(rad), CENTER + r * math.sin(rad)


def fmt(p: tuple[float, float]) -> str:
    return f"{p[0]:.2f} {p[1]:.2f}"


def petal_path(theta: float, *, inner: float, outer: float, w_in: float, w_out: float,
               tip: str = "flat") -> str:
    """One stylised daisy ray petal, centred on angle theta (0 = right)."""
    a_in_l = polar(inner, theta - w_in)
    a_in_r = polar(inner, theta + w_in)
    side_l = polar(outer - 38, theta - w_out)
    side_r = polar(outer - 38, theta + w_out)

    c1_l = polar(inner + 88, theta - w_in * 1.06)
    c2_l = polar(outer - 136, theta - w_out * 1.22)
    c1_r = polar(inner + 88, theta + w_in * 1.06)
    c2_r = polar(outer - 136, theta + w_out * 1.22)

    if tip == "flat":
        # flat daisy ray with softly rounded corners
        cap_l = polar(outer - 9, theta - w_out * 0.80)
        cap_r = polar(outer - 9, theta + w_out * 0.80)
        tip_l = polar(outer, theta - w_out * 0.46)
        tip_r = polar(outer, theta + w_out * 0.46)
    elif tip == "round":
        cap_l = polar(outer - 22, theta - w_out * 0.82)
        cap_r = polar(outer - 22, theta + w_out * 0.82)
        tip_l = polar(outer, theta - w_out * 0.34)
        tip_r = polar(outer, theta + w_out * 0.34)
    elif tip == "notch":
        cap_l = polar(outer - 14, theta - w_out * 0.95)
        cap_r = polar(outer - 14, theta + w_out * 0.95)
        tip_l = polar(outer, theta - w_out * 0.40)
        tip_r = polar(outer, theta + w_out * 0.40)
        notch_p = polar(outer - 26, theta)
    else:
        raise ValueError(tip)

    if tip == "notch":
        return (
            f"M {fmt(a_in_l)} C {fmt(c1_l)} {fmt(c2_l)} {fmt(side_l)} "
            f"C {fmt(cap_l)} {fmt(tip_l)} {fmt(tip_l)} "
            f"C {fmt(polar(outer - 6, theta - w_out * 0.6))} "
            f"{fmt(polar(outer - 15, theta - 1.0))} {fmt(notch_p)} "
            f"C {fmt(polar(outer - 15, theta + 1.0))} "
            f"{fmt(polar(outer - 6, theta + w_out * 0.6))} {fmt(tip_r)} "
            f"C {fmt(tip_r)} {fmt(cap_r)} {fmt(side_r)} "
            f"C {fmt(c2_r)} {fmt(c1_r)} {fmt(a_in_r)} "
            f"A {inner} {inner} 0 0 0 {fmt(a_in_l)} Z"
        )

    return (
        f"M {fmt(a_in_l)} C {fmt(c1_l)} {fmt(c2_l)} {fmt(side_l)} "
        f"C {fmt(cap_l)} {fmt(tip_l)} {fmt(tip_l)} "
        f"C {fmt(polar(outer, theta - w_out * 0.28))} {fmt(polar(outer, theta + w_out * 0.28))} {fmt(tip_r)} "
        f"C {fmt(tip_r)} {fmt(cap_r)} {fmt(side_r)} "
        f"C {fmt(c2_r)} {fmt(c1_r)} {fmt(a_in_r)} "
        f"A {inner} {inner} 0 0 0 {fmt(a_in_l)} Z"
    )


def daisy(*, petals: int, inner: float = 160, outer: float = 376, w_in: float = 17,
          w_out: float = 12.5, tip: str = "flat",
          color: str, rotate: float = -90) -> str:
    paths = [
        petal_path(rotate + i * 360.0 / petals, inner=inner, outer=outer,
                   w_in=w_in, w_out=w_out, tip=tip)
        for i in range(petals)
    ]
    return f'<g fill="{color}">' + "".join(f'<path d="{p}"/>' for p in paths) + "</g>"


def hexagon(radius: float, color: str, *, pointy: bool = True, corner: float = 18) -> str:
    """Rounded hexagon — machined engine core, not a hard nut."""
    start = -90 if pointy else -60
    verts = [polar(radius, start + i * 60) for i in range(6)]
    pts = []
    for i, v in enumerate(verts):
        prev_v = verts[i - 1]
        next_v = verts[(i + 1) % 6]
        # unit vectors from the vertex toward its two neighbours
        px, py = prev_v[0] - v[0], prev_v[1] - v[1]
        nx, ny = next_v[0] - v[0], next_v[1] - v[1]
        pl = math.hypot(px, py)
        nl = math.hypot(nx, ny)
        pts.append((v, (v[0] + px / pl * corner, v[1] + py / pl * corner),
                    (v[0] + nx / nl * corner, v[1] + ny / nl * corner)))
    d = f"M {fmt(pts[0][1])} "
    for i, (v, a, b) in enumerate(pts):
        d += f"Q {fmt(v)} {fmt(b)} "
        nxt = pts[(i + 1) % 6]
        d += f"L {fmt(nxt[1])} "
    d += "Z"
    return f'<path d="{d}" fill="{color}"/>'


def rounded_bg(fill: str, radius: float = 228) -> str:
    return (
        f'<rect x="0" y="0" width="{SIZE:.0f}" height="{SIZE:.0f}" '
        f'rx="{radius:.0f}" ry="{radius:.0f}" fill="{fill}"/>'
    )


def mark_svg(*, petals: int = 6, petal_color: str = PETAL_DARK, core: str = "hex",
             core_color: str = STRIKE, bg: str | None = INK, chevron: bool = False,
             tip: str = "flat", outer: float = 400, inner: float = 168,
             w_in: float = 17, w_out: float = 12.5) -> str:
    core_svg = ""
    if core == "hex":
        core_svg = hexagon(100, core_color)
    elif core == "circle":
        core_svg = f'<circle cx="{CENTER}" cy="{CENTER}" r="96" fill="{core_color}"/>'
    if chevron:
        # terminal prompt inside the core — ink cut, only meaningful >= 128 px
        core_svg += (
            f'<g fill="{INK}">'
            f'<path d="M 468 464 L 556 512 L 468 560 L 468 534 L 512 512 L 468 490 Z"/>'
            f'</g>'
        )
    bg_svg = rounded_bg(bg) if bg else ""
    return f'''<svg xmlns="http://www.w3.org/2000/svg" width="{SIZE:.0f}" height="{SIZE:.0f}" viewBox="0 0 {SIZE:.0f} {SIZE:.0f}">
{bg_svg}
{daisy(petals=petals, color=petal_color, tip=tip, inner=inner, outer=outer, w_in=w_in, w_out=w_out)}
{core_svg}
</svg>
'''


if __name__ == "__main__":
    out = Path(__file__).resolve().parent / "prototypes"
    out.mkdir(exist_ok=True)
    variants = {
        "b1-8-white": mark_svg(petals=8, tip="flat"),
        "b2-8-blue": mark_svg(petals=8, tip="flat", petal_color=BLUE_LIGHT),
        "b3-7-white": mark_svg(petals=7, tip="flat"),
        "b4-8-round": mark_svg(petals=8, tip="round"),
        "b5-8-lightground": mark_svg(petals=8, tip="flat", petal_color=PETAL_LIGHT, bg=PAPER),
        "b6-8-ivory": mark_svg(petals=8, tip="flat", petal_color="#F4F1EA"),
    }
    for name, svg in variants.items():
        (out / f"{name}.svg").write_text(svg, encoding="utf-8")
    print("prototypes:", ", ".join(variants))
