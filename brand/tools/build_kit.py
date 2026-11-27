"""Build every Marguerite brand asset: SVG masters -> PNG renders -> platform icons."""
from __future__ import annotations

import json
import os
import subprocess
from pathlib import Path

from compose import (horizontal, stacked, mark_only, app_icon, favicon_svg, wordmark_only,
                     INK, BLUE, BLUE_LIGHT, STRIKE, PAPER, PETAL_LIGHT)

ROOT = Path(__file__).resolve().parents[1]
TOOLS = ROOT / "tools"
LOGO = ROOT / "logo"
WEB = ROOT / "web"
DESKTOP = ROOT / "desktop"
APP = ROOT / "app"
SOURCE = ROOT / "source"
SPEC = ROOT / "spec"

for d in (LOGO / "svg", LOGO / "png", WEB, DESKTOP, APP, SOURCE, SPEC):
    d.mkdir(parents=True, exist_ok=True)


def put(path: Path, content: str) -> Path:
    path.write_text(content, encoding="utf-8")
    return path


def svg(name: str, content: str) -> Path:
    return put(LOGO / "svg" / name, content)


def src(name: str, content: str) -> Path:
    return put(SOURCE / name, content)


# ── 1. Vector masters ────────────────────────────────────────────────────────
horizontal_light = svg("marguerite-logo-horizontal-light.svg", horizontal(
    petal_color=BLUE, core_color=STRIKE, text_color=INK, dot_color=STRIKE))
horizontal_dark = svg("marguerite-logo-horizontal-dark.svg", horizontal(
    petal_color=PETAL_LIGHT, core_color=STRIKE, text_color=PETAL_LIGHT, dot_color=STRIKE))
horizontal_mono = svg("marguerite-logo-horizontal-mono.svg", horizontal(
    petal_color=INK, core_color=INK, text_color=INK, dot_color=INK))
horizontal_reverse = svg("marguerite-logo-horizontal-reverse.svg", horizontal(
    petal_color="#FFFFFF", core_color="#FFFFFF", text_color="#FFFFFF", dot_color="#FFFFFF"))
horizontal_light_paper = svg("marguerite-logo-horizontal-light-on-paper.svg", horizontal(
    petal_color=BLUE, core_color=STRIKE, text_color=INK, dot_color=STRIKE, bg=PAPER))
horizontal_dark_ink = svg("marguerite-logo-horizontal-dark-on-ink.svg", horizontal(
    petal_color=PETAL_LIGHT, core_color=STRIKE, text_color=PETAL_LIGHT, dot_color=STRIKE, bg=INK))

stacked_light = svg("marguerite-logo-stacked-light.svg", stacked(
    petal_color=BLUE, core_color=STRIKE, text_color=INK, dot_color=STRIKE))
stacked_dark = svg("marguerite-logo-stacked-dark.svg", stacked(
    petal_color=PETAL_LIGHT, core_color=STRIKE, text_color=PETAL_LIGHT, dot_color=STRIKE))

mark_brand = svg("marguerite-mark.svg", mark_only(petal_color=BLUE, core_color=STRIKE))
mark_dark = svg("marguerite-mark-dark.svg", mark_only(petal_color=BLUE_LIGHT, core_color=STRIKE))
mark_mono = svg("marguerite-mark-mono.svg", mark_only(petal_color=INK, core_color=INK))
mark_reverse = svg("marguerite-mark-reverse.svg", mark_only(petal_color="#FFFFFF", core_color="#FFFFFF"))
mark_small = svg("marguerite-mark-small.svg", mark_only(petal_color=BLUE, core_color=STRIKE, small=True))
wordmark_light = svg("marguerite-wordmark-light.svg", wordmark_only(text_color=INK, dot_color=STRIKE))
wordmark_dark = svg("marguerite-wordmark-dark.svg", wordmark_only(text_color=PETAL_LIGHT, dot_color=STRIKE))

app_rounded = src("app-icon-rounded.svg", app_icon())
app_rounded_small = src("app-icon-rounded-small.svg", app_icon(size=800, small=True))
app_rounded_solid = src("app-icon-solid-16.svg", app_icon(size=800, solid=True))
app_square = src("app-icon-square.svg", app_icon(shape="square"))
app_circle = src("app-icon-circle.svg", app_icon(shape="circle"))
app_foreground = src("app-icon-foreground.svg", app_icon(transparent=True, size=660))
app_mono = src("app-icon-monochrome.svg", app_icon(petal_color="#FFFFFF", core_color="#FFFFFF",
                                                  transparent=True, size=660))

fav_svg = put(WEB / "favicon.svg", favicon_svg())

# ── 2. Raster jobs ───────────────────────────────────────────────────────────
jobs: list[dict] = []


def job(svg_path: Path, out: Path, width: int) -> None:
    jobs.append({"svg": str(svg_path.resolve()), "out": str(out.resolve()), "width": width})


# Horizontal lockups
for w in (2400, 1200, 600):
    job(horizontal_light, LOGO / "png" / f"marguerite-logo-horizontal-light-{w}.png", w)
for w in (2400, 1200, 600):
    job(horizontal_dark, LOGO / "png" / f"marguerite-logo-horizontal-dark-{w}.png", w)
for w in (2400, 1200):
    job(horizontal_light_paper, LOGO / "png" / f"marguerite-logo-horizontal-light-on-paper-{w}.png", w)
    job(horizontal_dark_ink, LOGO / "png" / f"marguerite-logo-horizontal-dark-on-ink-{w}.png", w)
job(horizontal_mono, LOGO / "png" / "marguerite-logo-horizontal-mono-1200.png", 1200)
job(horizontal_reverse, LOGO / "png" / "marguerite-logo-horizontal-reverse-1200.png", 1200)
for w in (1200, 600):
    job(wordmark_light, LOGO / "png" / f"marguerite-wordmark-light-{w}.png", w)
    job(wordmark_dark, LOGO / "png" / f"marguerite-wordmark-dark-{w}.png", w)

# Stacked lockups
for w in (1200, 600):
    job(stacked_light, LOGO / "png" / f"marguerite-logo-stacked-light-{w}.png", w)
    job(stacked_dark, LOGO / "png" / f"marguerite-logo-stacked-dark-{w}.png", w)

# Marks
for size in (1024, 512, 256, 128, 64):
    job(mark_brand, LOGO / "png" / f"marguerite-mark-{size}.png", size)
for size in (32, 16):
    job(mark_small, LOGO / "png" / f"marguerite-mark-{size}.png", size)
for size in (512, 256, 128, 64, 32):
    job(mark_dark, LOGO / "png" / f"marguerite-mark-dark-{size}.png", size)
for size in (512, 128, 32):
    job(mark_mono, LOGO / "png" / f"marguerite-mark-mono-{size}.png", size)
    job(mark_reverse, LOGO / "png" / f"marguerite-mark-reverse-{size}.png", size)

# App tiles
for size in (1024, 512, 256, 128, 64, 48):
    job(app_rounded, APP / f"app-icon-{size}.png", size)
for size in (32, 24):
    job(app_rounded_small, APP / f"app-icon-{size}.png", size)
job(app_rounded_solid, APP / "app-icon-16.png", 16)
job(app_square, APP / "app-icon-square-1024.png", 1024)
job(app_square, APP / "app-icon-playstore-512.png", 512)
job(app_circle, APP / "app-icon-circle-1024.png", 1024)
job(app_circle, APP / "app-icon-circle-512.png", 512)
job(app_foreground, APP / "app-icon-foreground-1024.png", 1024)
job(app_mono, APP / "app-icon-monochrome-1024.png", 1024)

# Web
job(app_rounded_solid, WEB / "favicon-16.png", 16)
job(fav_svg, WEB / "favicon-24.png", 24)
job(fav_svg, WEB / "favicon-32.png", 32)
job(app_rounded, WEB / "favicon-48.png", 48)
job(app_square, WEB / "apple-touch-icon-180.png", 180)
job(app_square, WEB / "icon-192.png", 192)
job(app_square, WEB / "icon-512.png", 512)
job(app_square, WEB / "icon-maskable-512.png", 512)

# Desktop (Tauri icon naming)
job(app_rounded, DESKTOP / "icon.png", 1024)
job(app_rounded_small, DESKTOP / "32x32.png", 32)
job(app_rounded, DESKTOP / "128x128.png", 128)
job(app_rounded, DESKTOP / "128x128@2x.png", 256)
job(app_rounded, DESKTOP / "icon-256.png", 256)
job(app_rounded, DESKTOP / "256x256.png", 256)
job(app_rounded, DESKTOP / "512x512.png", 512)
for s in (30, 44, 71, 89, 107, 142, 150, 284, 310):
    job(app_rounded, DESKTOP / f"Square{s}x{s}Logo.png", s)
job(app_rounded, DESKTOP / "StoreLogo.png", 50)

# Remove unused helper leftovers (none)

# ── 3. Render ───────────────────────────────────────────────────────────────
jobs_path = TOOLS / "raster-jobs.json"
jobs_path.write_text(json.dumps(jobs, indent=2), encoding="utf-8")
env = dict(os.environ)
env["NODE_PATH"] = str(Path(r"D:\Downloads\Marguerite\webui\node_modules"))
subprocess.run(["node", str(TOOLS / "raster_batch.cjs"), str(jobs_path)], check=True, env=env)

# Copy masters
app_rounded_png = APP / "app-icon-1024.png"
(SOURCE / "app-icon-rounded-1024.png").write_bytes(app_rounded_png.read_bytes())
(SOURCE / "mark-1024.png").write_bytes((LOGO / "png" / "marguerite-mark-1024.png").read_bytes())

print(f"built {len(jobs)} PNGs")
