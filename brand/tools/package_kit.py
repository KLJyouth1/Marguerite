"""Package the brand kit as a reproducible ZIP with a single top-level folder."""
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "Marguerite-brand-kit-v1.1.zip"
PREFIX = "Marguerite-brand-kit-v1.1"

files = sorted(
    p for p in ROOT.rglob("*")
    if p.is_file() and p != OUT
    and not p.name.startswith("_")
    and p.suffix not in {".log", ".pyc"}
)
with zipfile.ZipFile(OUT, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
    for p in files:
        z.write(p, f"{PREFIX}/{p.relative_to(ROOT).as_posix()}")
with zipfile.ZipFile(OUT) as z:
    bad = z.testzip()
    if bad:
        raise SystemExit(f"bad zip member: {bad}")
    print(f"zip={OUT.name} files={len(z.namelist())} bytes={OUT.stat().st_size}")
