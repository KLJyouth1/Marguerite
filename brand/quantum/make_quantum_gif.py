"""Assemble the 72 exported 360px frames into a 6 s, 12 fps GIF."""
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent
FRAMES = ROOT / ".frames"
OUT = ROOT / "preview" / "quantum-large-loop.gif"

files = sorted(FRAMES.glob("frame-*.png"))
if not files:
    raise SystemExit("no frames")

INK = (11, 14, 20, 255)  # #0B0E14, matches the dark-theme canvas
frames = []
for p in files:
    im = Image.open(p).convert("RGBA")
    bg = Image.new("RGBA", im.size, INK)
    frames.append(Image.alpha_composite(bg, im).convert("RGB"))
palette = frames[0].quantize(colors=128, method=Image.MEDIANCUT)
quantized = [f.quantize(palette=palette, dither=Image.FLOYDSTEINBERG) for f in frames]
OUT.parent.mkdir(parents=True, exist_ok=True)
quantized[0].save(
    OUT,
    save_all=True,
    append_images=quantized[1:],
    duration=83,
    loop=0,
    optimize=True,
    disposal=2,
)
print("gif", OUT, OUT.stat().st_size, "bytes", len(frames), "frames")
