#!/usr/bin/env python3
"""拒绝 HTML 中硬编码货币价格数字；商品价格只允许放在 JSON。

例外：外部竞赛 / 编辑事实（奖金、推广码、参赛费用）可以登记在
`scripts/website-prices-allowlist.json`。每条登记必须同时给出
`file + match（金额字面量）+ context（同一行必须出现的锚点短语）+ reason + source`，
三者同时命中才跳过；同一文件里出现相同金额但没有锚点短语（例如商品定价）仍会被抓。

每次运行先跑内置反例自测（`--self-test` 可单独只跑自测）：自测不过直接 exit 2，
避免判据坏死却仍报 PASS。
"""
from __future__ import annotations

import argparse
import json
import re
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SITE = ROOT / "website"
ALLOWLIST = ROOT / "scripts" / "website-prices-allowlist.json"

# 抓完整金额字面量：¥ 99 / $30,000 / $120,000+ 里的 $120,000 / 14,000 元。
PATTERN = re.compile(r"(?:¥|\$)\s*\d[\d,]*(?:\.\d+)?|\d+(?:[,.]\d+)*\s*元")
REQUIRED_KEYS = ("file", "match", "context", "reason", "source")


def load_allowlist(path: Path = ALLOWLIST) -> list[dict]:
    if not path.is_file():
        return []
    data = json.loads(path.read_text(encoding="utf-8"))
    entries = data.get("entries", [])
    for entry in entries:
        for key in REQUIRED_KEYS:
            if not str(entry.get(key, "")).strip():
                raise ValueError(f"allowlist entry missing {key}: {entry}")
    return entries


def _allowed(rel: str, token: str, line: str, entries: list[dict]) -> bool:
    for entry in entries:
        if (
            entry["file"] == rel
            and entry["match"] == token
            and entry["context"] in line
        ):
            return True
    return False


def scan(site: Path, entries: list[dict]) -> tuple[list[tuple[Path, int, str, str]], int]:
    files = sorted(site.glob("*.html")) if site.is_dir() else []
    matches: list[tuple[Path, int, str, str]] = []
    for path in files:
        for line_number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            for found in PATTERN.finditer(line):
                token = found.group(0)
                if _allowed(path.name, token, line, entries):
                    continue
                matches.append((path, line_number, line.strip(), token))
    return matches, len(files)


def self_test() -> int:
    """正例：商品价必抓；反例：登记过的编辑事实放行、缺锚点短语仍抓、未登记金额仍抓。"""
    entries = load_allowlist()
    if not entries:
        print("[FAIL] SELF_TEST allowlist missing or empty")
        return 1
    failures: list[str] = []

    def expect(label: str, html: str, expected: int) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            site = Path(tmp)
            (site / "bca.html").write_text(html, encoding="utf-8")
            matches, _ = scan(site, entries)
            if len(matches) != expected:
                failures.append(f"{label}: expected {expected} match(es), got {len(matches)}")

    expect("product-price-caught", '<p>专业版 ¥ 99 / 月，团队版 $199</p>', 2)
    expect("allowlisted-editorial-fact-skipped", '<p>奖金总计 <strong>$30,000</strong></p>', 0)
    expect("same-token-without-context-still-caught", '<p>套餐价格 $30,000</p>', 1)
    expect("context-with-unlisted-token-still-caught", '<p>奖金总计 $99</p>', 1)

    # 非 bca 文件即使出现同金额 + 同锚点短语也不放行。
    with tempfile.TemporaryDirectory() as tmp:
        site = Path(tmp)
        (site / "other.html").write_text('<p>奖金总计 $30,000</p>', encoding="utf-8")
        matches, _ = scan(site, entries)
        if len(matches) != 1:
            failures.append(f"other-file-not-allowed: expected 1 match, got {len(matches)}")

    if failures:
        for item in failures:
            print(f"[FAIL] SELF_TEST {item}")
        return 1
    print(f"SELF_TEST PASS allowlist_entries={len(entries)}")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="官网 HTML 硬编码价格门禁")
    parser.add_argument("--self-test", action="store_true", help="只跑判据自测")
    args = parser.parse_args()

    if self_test() != 0:
        return 2
    if args.self_test:
        return 0

    try:
        entries = load_allowlist()
    except (OSError, ValueError) as exc:
        print(f"[FAIL] PRICE_HARDCODE_CHECK allowlist invalid: {exc}")
        return 2

    matches, file_count = scan(SITE, entries)
    if file_count == 0:
        print(f"[FAIL] PRICE_HARDCODE_CHECK no HTML pages found under {SITE}")
        return 2
    for path, line_number, line, token in matches:
        print(f"[FAIL] HARD_CODED_PRICE {path.name}:{line_number} [{token}]: {line}")
    print(
        f"PRICE_HARDCODE_CHECK {'PASS' if not matches else 'FAIL'} "
        f"files={file_count} matches={len(matches)} allowlisted={len(entries)}"
    )
    return 1 if matches else 0


if __name__ == "__main__":
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    raise SystemExit(main())
