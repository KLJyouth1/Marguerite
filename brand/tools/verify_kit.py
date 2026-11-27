"""Verify the Marguerite brand kit: dimensions, alpha policy, containers, SVG sanity."""
import json, struct, sys
from pathlib import Path
from PIL import Image
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[1]
failures = []
checks = 0


def ok(cond, msg):
    global checks
    checks += 1
    if not cond:
        failures.append(msg)


def png(path, size=None, mode=None, opaque=False, alpha_extremes=False):
    p = ROOT / path
    ok(p.exists(), f"missing {path}")
    if not p.exists():
        return
    im = Image.open(p)
    if size:
        ok(im.size == size, f"{path}: size {im.size} != {size}")
    if mode:
        ok(im.mode == mode, f"{path}: mode {im.mode} != {mode}")
    if opaque:
        im2 = im.convert("RGBA")
        ok(im2.getchannel("A").getextrema() == (255, 255), f"{path}: not fully opaque")
    if alpha_extremes:
        a = im.convert("RGBA").getchannel("A")
        lo, hi = a.getextrema()
        ok(lo == 0 and hi == 255, f"{path}: alpha range {lo}-{hi}, expected 0-255")


# --- logo PNGs -------------------------------------------------------------
for variant in ("light", "dark"):
    for w in (2400, 1200, 600):
        png(f"logo/png/marguerite-logo-horizontal-{variant}-{w}.png")
    png(f"logo/png/marguerite-logo-stacked-{variant}-1200.png")
png("logo/png/marguerite-logo-horizontal-mono-1200.png")
png("logo/png/marguerite-logo-horizontal-reverse-1200.png")
png("logo/png/marguerite-wordmark-light-1200.png")
png("logo/png/marguerite-wordmark-dark-1200.png")
png("logo/png/marguerite-mark-1024.png", (1024, 1024), alpha_extremes=True)
for name in ("marguerite-mark-dark", "marguerite-mark-mono", "marguerite-mark-reverse"):
    png(f"logo/png/{name}-512.png", (512, 512), alpha_extremes=True)
png("spec/brand-sheet.png", (1600, 1200))

# --- web -------------------------------------------------------------------
png("web/favicon-16.png", (16, 16))
png("web/favicon-24.png", (24, 24))
png("web/favicon-32.png", (32, 32))
png("web/favicon-48.png", (48, 48))
png("web/apple-touch-icon-180.png", (180, 180), opaque=True)
png("web/icon-192.png", (192, 192), opaque=True)
png("web/icon-512.png", (512, 512), opaque=True)
png("web/icon-maskable-512.png", (512, 512), opaque=True)
manifest = json.loads((ROOT / "web/site.webmanifest").read_text(encoding="utf-8"))
ok(manifest["name"] == "Marguerite" and manifest["start_url"] == ".", "manifest name/start_url")
ok(sorted(i["sizes"] for i in manifest["icons"]) == ["192x192", "512x512", "512x512"], "manifest icon sizes")

# --- desktop ---------------------------------------------------------------
png("desktop/icon.png", (1024, 1024))
for s in (32, 128, 256, 512):
    png(f"desktop/{s}x{s}.png", (s, s))
png("desktop/128x128@2x.png", (256, 256))
for s in (30, 44, 71, 89, 107, 142, 150, 284, 310):
    png(f"desktop/Square{s}x{s}Logo.png", (s, s))
png("desktop/StoreLogo.png", (50, 50))

ico = ROOT / "desktop/icon.ico"
data = ico.read_bytes()
count = struct.unpack_from("<H", data, 4)[0]
frames = []
for i in range(count):
    w, h = struct.unpack_from("<BB", data, 6 + i * 16)
    frames.append((w or 256, h or 256))
ok(frames == [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)], f"ico frames {frames}")

fav = ROOT / "web/favicon.ico"
d = fav.read_bytes()
n = struct.unpack_from("<H", d, 4)[0]
ff = []
for i in range(n):
    w, h = struct.unpack_from("<BB", d, 6 + i * 16)
    ff.append((w or 256, h or 256))
ok(ff == [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64)], f"favicon frames {ff}")

icns = (ROOT / "desktop/icon.icns").read_bytes()
ok(struct.unpack_from(">I", icns, 4)[0] == len(icns), "icns total length")
types = []
pos = 8
while pos < len(icns):
    t, ln = icns[pos:pos + 4].decode(), struct.unpack_from(">I", icns, pos + 4)[0]
    types.append(t)
    pos += ln
ok(len(types) == 11, f"icns chunks {types}")

# --- android / ios ---------------------------------------------------------
for d in ("mdpi", "hdpi", "xhdpi", "xxhdpi", "xxxhdpi"):
    for f in ("ic_launcher.png", "ic_launcher_round.png", "ic_launcher_foreground.png", "ic_launcher_monochrome.png"):
        p = ROOT / f"app/android/mipmap-{d}/{f}"
        ok(p.exists(), f"missing android {d}/{f}")
for p in (ROOT / "app/android").rglob("*.png"):
    im = Image.open(p).convert("RGBA")
    lo, hi = im.getchannel("A").getextrema()
    if p.name == "ic_launcher.png":
        ok((lo, hi) == (255, 255), f"{p.name}: legacy square icon must be fully opaque")
    elif p.name == "ic_launcher_round.png":
        ok(lo == 0 and hi == 255, f"{p.name}: round icon must have transparent corners")
    else:
        ok(lo == 0 and hi == 255, f"{p.name}: adaptive layer must be transparent-backed")

ios_dir = ROOT / "app/ios"
contents = json.loads((ios_dir / "Contents.json").read_text(encoding="utf-8"))
ok(len(contents["images"]) == 18, "ios contents count")
for img in contents["images"]:
    p = ios_dir / img["filename"]
    ok(p.exists(), f"missing ios {img['filename']}")
    if p.exists():
        im = Image.open(p)
        ok(im.mode == "RGB", f"ios {p.name}: mode {im.mode} (must be RGB)")

# --- svg sanity ------------------------------------------------------------
for p in ROOT.rglob("*.svg"):
    try:
        root = ET.parse(p).getroot()
    except ET.ParseError as e:
        failures.append(f"{p.name}: XML parse error {e}")
        continue
    checks += 1
    ok(root.tag.endswith("svg"), f"{p.name}: not an svg root")

icon = (ROOT / "logo/svg/marguerite-logo-horizontal-light.svg").read_text(encoding="utf-8")
ok("<text" not in icon and "<path" in icon, "lockup must be outlined paths, no live text")

print(f"checks={checks} failures={len(failures)}")
for f in failures:
    print("FAIL", f)
sys.exit(1 if failures else 0)
