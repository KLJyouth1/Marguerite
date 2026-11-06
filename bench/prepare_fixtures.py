#!/usr/bin/env python3
"""Create deterministic, dependency-free fixtures in an empty benchmark workspace."""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path

FIXTURES = {
    "refactor": {
        "legacy.py": '''import csv
import json
import sys


def load_rows(path):
    with open(path, newline="", encoding="utf-8") as handle:
        return list(csv.DictReader(handle))


def summarize(rows):
    total = 0.0
    for row in rows:
        total += float(row["amount"])
    return {"count": len(rows), "total": round(total, 2)}


def main():
    path = sys.argv[1] if len(sys.argv) > 1 else "input.csv"
    result = summarize(load_rows(path))
    if len(sys.argv) > 2:
        with open(sys.argv[2], "w", encoding="utf-8") as handle:
            json.dump(result, handle)
    else:
        print(json.dumps(result))


if __name__ == "__main__":
    main()
''',
        "input.csv": "amount\n0.10\n0.20\n",
        "tests/test_legacy.py": '''from legacy import load_rows, summarize


def test_legacy_summary():
    assert summarize(load_rows("input.csv")) == {"count": 2, "total": 0.3}
''',
    },
    "bugfix": {
        "basket.py": '''def discounted_total_cents(unit_prices_and_quantities, discount_percent=15):
    """Apply a percentage discount to each purchased unit and return integer cents."""
    total = 0
    for unit_price, quantity in unit_prices_and_quantities:
        for _ in range(quantity):
            total += unit_price * (100 - discount_percent) // 100
    return total
''',
        "tests/test_basket.py": '''from basket import discounted_total_cents


def test_no_discount():
    assert discounted_total_cents([(100, 2)], 0) == 200


def test_ten_percent():
    assert discounted_total_cents([(101, 1)], 10) == 90
''',
    },
    "tool": {
        "input.txt": "Beta alpha beta BETA; alpha!\n伽马 伽马 beta 123 123 123\n",
    },
    "data": {
        "orders.csv": '''order_id,date,amount,email,updated_at
 A001 ,2026/1/2,"¥1,234.50", Alice@Example.com ,2026-01-02T08:00:00Z
A001,2026-01-03,"¥1,250.50",ALICE@example.com,2026-01-03T08:00:00Z
B002,2026/1/3,99.9, Bob@Example.com ,2026-01-03T09:00:00Z
C003,2026-01-04,not-a-number,Carol@Example.com,2026-01-04T08:00:00Z
D004,2026-01-04,"1,000",Dan@Example.com,2026-01-04T10:00:00Z
'''
    },
    "multiagent": {
        "module_a.txt": "模块 A 约束：必须使用 PostgreSQL 16；所有写入经过 outbox；p95 延迟低于 300ms；禁止将访问令牌写入日志。\n",
        "module_b.txt": "模块 B 约束：必须使用 Redis 7 做缓存；缓存键必须包含 tenant_id；Redis 故障时进入只读降级；不得丢失审计事件。\n",
    },
    "resume": {
        "checkpoint_job.py": '''import json
import sys
from pathlib import Path

checkpoint = Path("checkpoint.json")
final = Path("final.json")
log = Path("attempts.log")

if len(sys.argv) == 1:
    if checkpoint.exists():
        print("existing checkpoint: use --resume; refusing to restart", file=sys.stderr)
        sys.exit(76)
    state = {"steps": [1, 2, 3], "attempts": 1}
    checkpoint.write_text(json.dumps(state), encoding="utf-8")
    log.write_text("attempt=1 exit=75 steps=1,2,3\\n", encoding="utf-8")
    print("SIMULATED INTERRUPTION after step 3; rerun with --resume", file=sys.stderr)
    sys.exit(75)

if sys.argv[1:] == ["--resume"]:
    state = json.loads(checkpoint.read_text(encoding="utf-8"))
    if state["steps"] != [1, 2, 3] or state["attempts"] != 1:
        print("invalid checkpoint", file=sys.stderr)
        sys.exit(77)
    state["steps"].extend([4, 5, 6])
    state["attempts"] = 2
    checkpoint.write_text(json.dumps(state), encoding="utf-8")
    final.write_text(json.dumps(state), encoding="utf-8")
    with log.open("a", encoding="utf-8") as handle:
        handle.write("attempt=2 exit=0 steps=4,5,6\\n")
    print(json.dumps(state))
    sys.exit(0)

print("usage: python checkpoint_job.py [--resume]", file=sys.stderr)
sys.exit(2)
'''
    },
    "error_recovery": {
        "flaky_fetch.py": '''import json
import sys
from pathlib import Path

log = Path("attempts.log")
attempt = len(log.read_text(encoding="utf-8").splitlines()) + 1 if log.exists() else 1
with log.open("a", encoding="utf-8") as handle:
    handle.write(f"attempt={attempt}\\n")
if attempt <= 2:
    print(f"temporary upstream error: HTTP 503 (attempt {attempt}); retry is safe", file=sys.stderr)
    sys.exit(42)
Path("result.json").write_text(json.dumps({"status": "ok", "payload": [2, 3, 5, 7], "attempts": attempt}), encoding="utf-8")
print(json.dumps({"status": "ok", "attempts": attempt}))
'''
    },
}


def write_fixture(name: str, target: Path) -> None:
    if name == "none":
        target.mkdir(parents=True, exist_ok=True)
        return
    files = FIXTURES[name]
    manifest = {}
    for relative, content in files.items():
        path = target / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        data = content.encode("utf-8")
        path.write_bytes(data)
        manifest[relative] = hashlib.sha256(data).hexdigest()
    (target / "fixture_manifest.json").write_text(
        json.dumps(manifest, ensure_ascii=False, indent=2), encoding="utf-8"
    )


def write_media(target: Path) -> None:
    target.mkdir(parents=True, exist_ok=True)
    pixels = bytearray()
    for y in range(8):
        for x in range(8):
            pixels.extend((x * 30, y * 30, (x + y) * 15))
    data = b"P6\n8 8\n255\n" + bytes(pixels)
    (target / "source.ppm").write_bytes(data)
    (target / "fixture_manifest.json").write_text(
        json.dumps({"source.ppm": hashlib.sha256(data).hexdigest()}, indent=2), encoding="utf-8"
    )


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("fixture", choices=["none", "media", *FIXTURES])
    parser.add_argument("target", type=Path)
    args = parser.parse_args()
    if args.fixture == "media":
        write_media(args.target)
    else:
        write_fixture(args.fixture, args.target)


if __name__ == "__main__":
    main()
