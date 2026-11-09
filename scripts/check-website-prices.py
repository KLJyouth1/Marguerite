#!/usr/bin/env python3
"""拒绝 HTML 中硬编码货币价格数字；价格只允许放在 JSON。"""
from pathlib import Path
import re
import sys

SITE = Path(__file__).resolve().parent.parent / "website"
PATTERN = re.compile(r"¥\s*\d|\$\s*\d|\d+(?:[,.]\d+)*\s*元")

def main():
    matches = []
    files = sorted(SITE.glob("*.html")) if SITE.is_dir() else []
    if not files:
        print(f"[FAIL] PRICE_HARDCODE_CHECK no HTML pages found under {SITE}")
        return 2
    for path in files:
        for line_number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            if PATTERN.search(line):
                matches.append((path, line_number, line.strip()))
                print(f"[FAIL] HARD_CODED_PRICE {path.name}:{line_number}: {line.strip()}")
    print(f"PRICE_HARDCODE_CHECK {'PASS' if not matches else 'FAIL'} files={len(files)} matches={len(matches)}")
    return 1 if matches else 0

if __name__ == "__main__":
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    raise SystemExit(main())
