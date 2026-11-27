"""Composite transparent quantum stills onto Ink / Paper and make a chat-sized preview."""
from pathlib import Path

from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent
PNG = ROOT / "png"
OUT = ROOT / "preview"
OUT.mkdir(parents=True, exist_ok=True)

INK = (11, 14, 20, 255)
PAPER = (247, 247, 248, 255)


def composite(src, dst, bg):
    im = Image.open(src).convert("RGBA")
    base = Image.new("RGBA", im.size, bg)
    Image.alpha_composite(base, im).convert("RGB").save(OUT / dst)


composite(PNG / "quantum-large-dark-1024.png", "quantum-large-dark-on-ink-1024.png", INK)
composite(PNG / "quantum-large-light-1024.png", "quantum-large-light-on-paper-1024.png", PAPER)
composite(PNG / "quantum-medium-dark-256.png", "quantum-medium-dark-on-ink-256.png", INK)
composite(PNG / "quantum-micro-dark-24.png", "quantum-micro-dark-on-ink-24.png", INK)

# Chat-row proof: 18 px actual, then a nearest-neighbour loupe for inspection.
W, H = 760, 260
sheet = Image.new("RGB", (W, H), INK)
d = ImageDraw.Draw(sheet)
d.text((28, 20), "MICRO / 18 px  —  chat thinking row", fill=(233, 240, 255))
micro = Image.open(PNG / "quantum-micro-dark-24.png").convert("RGBA")
actual = micro.resize((18, 18), Image.LANCZOS)
sheet.paste(Image.alpha_composite(Image.new("RGBA", actual.size, INK), actual).convert("RGB"), (30, 78))
d.text((24, 102), "18", fill=(233, 240, 255))

zoom = actual.resize((144, 144), Image.NEAREST)
zoom_bg = Image.alpha_composite(Image.new("RGBA", zoom.size, INK), zoom).convert("RGB")
sheet.paste(zoom_bg, (150, 60))
d.text((146, 212), "8x loupe", fill=(233, 240, 255))

# a mock thinking row
bubble = Image.new("RGB", (420, 64), (18, 22, 31))
bd = ImageDraw.Draw(bubble)
bd.rectangle((0, 0, 419, 63), outline=(60, 66, 80))
small = actual.resize((18, 18), Image.LANCZOS)
bubble.paste(Image.alpha_composite(Image.new("RGBA", small.size, (18, 22, 31)), small).convert("RGB"), (14, 22))
sheet.paste(bubble, (330, 78))
d.text((350, 96), "Marguerite is thinking", fill=(233, 240, 255))

sheet.save(OUT / "quantum-micro-proof.png")

grid = Image.open(OUT / "quantum-grid.png")
grid.thumbnail((1280, 1280), Image.LANCZOS)
grid.save(OUT / "quantum-grid-1280.png")
print("previews ok")
