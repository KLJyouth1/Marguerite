"""Package platform icon containers: ICO, ICNS, Android mipmaps, iOS AppIcon."""
from __future__ import annotations

import json
import struct
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
APP = ROOT / "app"
WEB = ROOT / "web"
DESKTOP = ROOT / "desktop"
APP / "android" / "mipmap-mdpi"
APP / "ios"

INK = "#0B0E14"


def load(path: Path) -> Image.Image:
    return Image.open(path).convert("RGBA")


def png_bytes(img: Image.Image) -> bytes:
    from io import BytesIO
    buf = BytesIO()
    img.save(buf, format="PNG", optimize=True)
    return buf.getvalue()


def write_ico(items: list[Image.Image], out: Path) -> None:
    n = len(items)
    header = struct.pack("<HHH", 0, 1, n)
    offset = 6 + 16 * n
    entries = b""
    data = b""
    for img in items:
        w, h = img.size
        png = png_bytes(img)
        entries += struct.pack("<BBBBHHII", 0 if w >= 256 else w, 0 if h >= 256 else h,
                               0, 0, 1, 32, len(png), offset)
        offset += len(png)
        data += png
    out.write_bytes(header + entries + data)


def write_icns(items: list[tuple[bytes, Image.Image]], out: Path) -> None:
    body = b""
    for typ, img in items:
        png = png_bytes(img)
        body += typ + struct.pack(">I", len(png) + 8) + png
    out.write_bytes(b"icns" + struct.pack(">I", len(body) + 8) + body)


def icon(size: int, small: bool = False, square: bool = False) -> Image.Image:
    if square:
        return load(APP / "app-icon-square-1024.png").resize((size, size), Image.LANCZOS)
    if small:
        return load(APP / "app-icon-32.png" if size <= 32 else APP / "app-icon-48.png").resize((size, size), Image.LANCZOS)
    return load(APP / f"app-icon-{size}.png") if (APP / f"app-icon-{size}.png").exists() \
        else load(APP / "app-icon-1024.png").resize((size, size), Image.LANCZOS)


def tile(size: int) -> Image.Image:
    path = APP / f"app-icon-{size}.png"
    if path.exists():
        return load(path)
    base = 16 if size <= 32 else 48
    return load(APP / f"app-icon-{base}.png").resize((size, size), Image.LANCZOS)


# ── Favicon + desktop ICO ───────────────────────────────────────────────────
web_ico = [tile(s) for s in (16, 24, 32, 48, 64)]
write_ico(web_ico, WEB / "favicon.ico")

desktop_ico = [tile(s) for s in (16, 24, 32, 48, 64, 128, 256)]
write_ico(desktop_ico, DESKTOP / "icon.ico")

# ── ICNS ────────────────────────────────────────────────────────────────────
icns_items = [
    (b"icp4", tile(16)), (b"icp5", tile(32)), (b"icp6", tile(64)),
    (b"ic07", tile(128)), (b"ic08", tile(256)), (b"ic09", tile(512)), (b"ic10", tile(1024)),
    (b"ic11", tile(32)), (b"ic12", tile(64)), (b"ic13", tile(256)), (b"ic14", tile(512)),
]
write_icns(icns_items, DESKTOP / "icon.icns")

# ── Android ─────────────────────────────────────────────────────────────────
densities = {"mdpi": (48, 108), "hdpi": (72, 162), "xhdpi": (96, 216),
             "xxhdpi": (144, 324), "xxxhdpi": (192, 432)}
square = load(APP / "app-icon-square-1024.png")
circle = load(APP / "app-icon-circle-1024.png")
foreground = load(APP / "app-icon-foreground-1024.png")
monochrome = load(APP / "app-icon-monochrome-1024.png")
for density, (legacy, fg) in densities.items():
    d = APP / "android" / f"mipmap-{density}"
    d.mkdir(parents=True, exist_ok=True)
    square.resize((legacy, legacy), Image.LANCZOS).save(d / "ic_launcher.png")
    circle.resize((legacy, legacy), Image.LANCZOS).save(d / "ic_launcher_round.png")
    foreground.resize((fg, fg), Image.LANCZOS).save(d / "ic_launcher_foreground.png")
    monochrome.resize((fg, fg), Image.LANCZOS).save(d / "ic_launcher_monochrome.png")

anydpi = APP / "android" / "mipmap-anydpi-v26"
anydpi.mkdir(parents=True, exist_ok=True)
adaptive = '''<?xml version="1.0" encoding="utf-8"?>
<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">
    <background android:drawable="@color/ic_launcher_background"/>
    <foreground android:drawable="@mipmap/ic_launcher_foreground"/>
    <monochrome android:drawable="@mipmap/ic_launcher_monochrome"/>
</adaptive-icon>
'''
(anydpi / "ic_launcher.xml").write_text(adaptive, encoding="utf-8")
(anydpi / "ic_launcher_round.xml").write_text(adaptive, encoding="utf-8")
values = APP / "android" / "values"
values.mkdir(parents=True, exist_ok=True)
(values / "ic_launcher_background.xml").write_text(
    '<?xml version="1.0" encoding="utf-8"?>\n<resources>\n'
    '    <color name="ic_launcher_background">#0B0E14</color>\n</resources>\n',
    encoding="utf-8")

# ── iOS ─────────────────────────────────────────────────────────────────────
ios_sizes = {
    "AppIcon-20x20@1x.png": 20, "AppIcon-20x20@2x.png": 40, "AppIcon-20x20@2x-1.png": 40,
    "AppIcon-20x20@3x.png": 60,
    "AppIcon-29x29@1x.png": 29, "AppIcon-29x29@2x.png": 58, "AppIcon-29x29@2x-1.png": 58,
    "AppIcon-29x29@3x.png": 87,
    "AppIcon-40x40@1x.png": 40, "AppIcon-40x40@2x.png": 80, "AppIcon-40x40@2x-1.png": 80,
    "AppIcon-40x40@3x.png": 120,
    "AppIcon-60x60@2x.png": 120, "AppIcon-60x60@3x.png": 180,
    "AppIcon-76x76@1x.png": 76, "AppIcon-76x76@2x.png": 152,
    "AppIcon-83.5x83.5@2x.png": 167,
    "AppIcon-512@2x.png": 1024,
}
ios_dir = APP / "ios"
ios_dir.mkdir(parents=True, exist_ok=True)
for name, size in ios_sizes.items():
    img = square.resize((size, size), Image.LANCZOS).convert("RGB")
    img.save(ios_dir / name)

contents = {
    "images": [
        {"size": "20x20", "idiom": "iphone", "filename": "AppIcon-20x20@2x.png", "scale": "2x"},
        {"size": "20x20", "idiom": "iphone", "filename": "AppIcon-20x20@3x.png", "scale": "3x"},
        {"size": "29x29", "idiom": "iphone", "filename": "AppIcon-29x29@2x.png", "scale": "2x"},
        {"size": "29x29", "idiom": "iphone", "filename": "AppIcon-29x29@3x.png", "scale": "3x"},
        {"size": "40x40", "idiom": "iphone", "filename": "AppIcon-40x40@2x.png", "scale": "2x"},
        {"size": "40x40", "idiom": "iphone", "filename": "AppIcon-40x40@3x.png", "scale": "3x"},
        {"size": "60x60", "idiom": "iphone", "filename": "AppIcon-60x60@2x.png", "scale": "2x"},
        {"size": "60x60", "idiom": "iphone", "filename": "AppIcon-60x60@3x.png", "scale": "3x"},
        {"size": "20x20", "idiom": "ipad", "filename": "AppIcon-20x20@1x.png", "scale": "1x"},
        {"size": "20x20", "idiom": "ipad", "filename": "AppIcon-20x20@2x-1.png", "scale": "2x"},
        {"size": "29x29", "idiom": "ipad", "filename": "AppIcon-29x29@1x.png", "scale": "1x"},
        {"size": "29x29", "idiom": "ipad", "filename": "AppIcon-29x29@2x-1.png", "scale": "2x"},
        {"size": "40x40", "idiom": "ipad", "filename": "AppIcon-40x40@1x.png", "scale": "1x"},
        {"size": "40x40", "idiom": "ipad", "filename": "AppIcon-40x40@2x-1.png", "scale": "2x"},
        {"size": "76x76", "idiom": "ipad", "filename": "AppIcon-76x76@1x.png", "scale": "1x"},
        {"size": "76x76", "idiom": "ipad", "filename": "AppIcon-76x76@2x.png", "scale": "2x"},
        {"size": "83.5x83.5", "idiom": "ipad", "filename": "AppIcon-83.5x83.5@2x.png", "scale": "2x"},
        {"size": "1024x1024", "idiom": "ios-marketing", "filename": "AppIcon-512@2x.png", "scale": "1x"},
    ],
    "info": {"version": 1, "author": "xcode"},
}
(ios_dir / "Contents.json").write_text(json.dumps(contents, ensure_ascii=False, indent=2), encoding="utf-8")

# ── Store / web remainders ─────────────────────────────────────────────────
square.resize((512, 512), Image.LANCZOS).convert("RGB").save(APP / "app-icon-playstore-512.png")

manifest = {
    "name": "Marguerite",
    "short_name": "Marguerite",
    "description": "Marguerite — 双引擎 Agent 工作台控制台",
    "start_url": ".",
    "display": "standalone",
    "background_color": INK,
    "theme_color": INK,
    "icons": [
        {"src": "./icon-192.png", "sizes": "192x192", "type": "image/png", "purpose": "any"},
        {"src": "./icon-512.png", "sizes": "512x512", "type": "image/png", "purpose": "any"},
        {"src": "./icon-maskable-512.png", "sizes": "512x512", "type": "image/png", "purpose": "maskable"},
    ],
}
(WEB / "site.webmanifest").write_text(json.dumps(manifest, ensure_ascii=False, indent=2), encoding="utf-8")
(WEB / "head-snippet.html").write_text(
    '<link rel="icon" href="./favicon.ico" sizes="any">\n'
    '<link rel="icon" type="image/svg+xml" href="./favicon.svg">\n'
    '<link rel="apple-touch-icon" href="./apple-touch-icon-180.png">\n'
    '<link rel="manifest" href="./site.webmanifest">\n'
    '<meta name="theme-color" content="#0B0E14">\n',
    encoding="utf-8")

print("favicon.ico", [im.size for im in web_ico])
print("icon.ico", [im.size for im in desktop_ico])
print("icon.icns", len(icns_items), "frames")
print("android", len(list((APP / 'android').rglob('*.png')), ), "pngs")
print("ios", len(ios_sizes), "pngs")
