"""Verify the Gaussian quantum mark exports: sizes, alpha, GIF loop, previews, API surface."""
from pathlib import Path
from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
Q = ROOT / "quantum"
failures = []
checks = 0


def ok(cond, msg):
    global checks
    checks += 1
    if not cond:
        failures.append(msg)


def png(path, size):
    p = Q / path
    ok(p.exists(), f"missing {path}")
    if not p.exists():
        return
    im = Image.open(p)
    ok(im.size == size, f"{path}: size {im.size} != {size}")
    if im.mode == "RGBA":
        lo, hi = im.getchannel("A").getextrema()
        ok(lo <= 20 and hi >= 180, f"{path}: alpha range {lo}-{hi}")


for name, size in [
    ("large", 1024), ("medium", 256), ("small", 64), ("micro", 24), ("micro", 16)
]:
    png(f"png/quantum-{name}-dark-{size}.png", (size, size))
    if name != "micro" or size != 16:
        png(f"png/quantum-{name}-light-{size}.png", (size, size))

gif = Q / "preview/quantum-large-loop.gif"
ok(gif.exists(), "missing GIF")
if gif.exists():
    im = Image.open(gif)
    ok(im.size == (360, 360), f"gif size {im.size}")
    ok(getattr(im, "n_frames", 1) == 72, f"gif frames {getattr(im, 'n_frames', 1)}")
    ok(im.info.get("loop") == 0, "gif does not loop forever")
    im.seek(0)
    rgb = im.convert("RGB")
    pix = rgb.load()
    xs, ys = [], []
    for y in range(360):
        for x in range(360):
            r, g, b = pix[x, y]
            if r > 200 and 60 < g < 160 and b < 60:
                xs.append(x); ys.append(y)
    ok(xs and 40 <= max(xs) - min(xs) <= 90, "gif core looks cropped/oversized")
    ok(xs and 140 <= (min(xs) + max(xs)) / 2 <= 220, "gif core not horizontally centered")
    ok(ys and 140 <= (min(ys) + max(ys)) / 2 <= 220, "gif core not vertically centered")

for name, size in [
    ("quantum-grid.png", (1600, 1200)),
    ("quantum-grid-1280.png", (1280, 960)),
    ("quantum-large-dark-on-ink-1024.png", (1024, 1024)),
    ("quantum-large-light-on-paper-1024.png", (1024, 1024)),
    ("quantum-medium-dark-on-ink-256.png", (256, 256)),
    ("quantum-micro-dark-on-ink-24.png", (24, 24)),
    ("quantum-micro-proof.png", (760, 260)),
]:
    p = Q / "preview" / name
    ok(p.exists(), f"missing preview {name}")
    if p.exists():
        ok(Image.open(p).size == size, f"{name}: wrong size {Image.open(p).size}")

js = (Q / "quantum-mark.js").read_text(encoding="utf-8")
for token in ("PRESETS", "CYCLE = 6.0", "COLLAPSE_T = 5.28", "createQuantumMark"):
    ok(token in js, f"quantum-mark.js missing {token}")
ok((Q / "QuantumMarguerite.vue").exists(), "missing Vue wrapper")

print(f"checks={checks} failures={len(failures)}")
for failure in failures:
    print("FAIL", failure)
raise SystemExit(1 if failures else 0)
