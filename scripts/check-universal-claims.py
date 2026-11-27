#!/usr/bin/env python3
"""全称断言边界门禁 —— 「已覆盖 / 全部 / 100%」必须附边界清单。

背景（2026-11-09）：研究稿里出现「已受控」「已覆盖」而实际扫不到 19.4% 的源码；
全称断言没有边界说明，读的人会把「没扫到」当成「没问题」。这不是措辞问题，
是结论强度超过了证据强度。

判据：
  1. 强词（本身即覆盖率结论：已覆盖/已受控/无遗漏/100%/fully covered/no gaps/all files/every file）
     出现即需边界说明；
  2. 弱词（全部/所有/一律/均已/均为）只有同一行还带覆盖语境（覆盖/受控/扫描/纳入/治理/门禁/
     接线/covered/verified/scanned/audited/checked）时才算断言 —— 否则「所有字段必填」这类
     普通散文会被误抓。
  3. 违规条件：命中上述断言，且同一行与上下 5 行内都找不到边界词（边界/不覆盖/未覆盖/除外/
     仅限/局限/部分覆盖/剩余/not covered/out of scope/except/partial/limitation）。

豁免：围栏代码块内不扫；`WALL-CLAIM-OK:<原因>` 标记可对该行显式豁免（要求写原因）。

基线棘轮：已知违规定量登记在 `scripts/universal-claims-baseline.json`（按文件计数），
只许减不许增；`--bootstrap-baseline` 仅在基线文件不存在时可用。
"""
from __future__ import annotations

import json
import re
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASELINE = ROOT / "scripts" / "universal-claims-baseline.json"

TARGETS = ("README.md", "README.zh-Hans.md", "CONTRIBUTING.md")
TARGET_DIRS = ("docs",)
EXCLUDE_DIRS = ("docs/legacy", "docs/node_modules")

# 强词：本身就是「覆盖率结论」，出现即需边界说明。
STRONG = re.compile(
    r"(已覆盖|已受控|无遗漏|零遗漏|100%"
    r"|\bfully covered\b|\bno gaps\b|\ball files\b|\bevery file\b)",
    re.IGNORECASE,
)
# 弱词：普通中文散文里也会出现（「所有字段必填」不是覆盖率结论），
# 只有同一行还带着「覆盖/受控/扫描」类语境时才算全称断言。
WEAK = re.compile(r"(全部|所有|一律|均已|均为)", re.IGNORECASE)
COVERAGE_CONTEXT = re.compile(
    r"(覆盖|受控|验证|扫描|纳入|治理|门禁|接线"
    r"|\bcovered\b|\bverified\b|\bscanned\b|\baudited\b|\bchecked\b)",
    re.IGNORECASE,
)
BOUNDARY = re.compile(
    r"(边界|不覆盖|未覆盖|除外|仅限|局限|部分覆盖|剩余|未及"
    r"|not covered|out of scope|except|partial|limitation)",
    re.IGNORECASE,
)
PROHIBITED_QUOTE = re.compile(
    r'(?:"[^"\n]*"|“[^”\n]*”|「[^」\n]*」)\s*(?:是|属于)(?:明确)?禁止的(?:表述|说法|断言)'
)
MARKER = "WALL-CLAIM-OK"
WINDOW = 5


def _reconfigure() -> None:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="replace")


def _strip_inline_code(line: str) -> str:
    return re.sub(r"`[^`]*`", "", line)


def _iter_files() -> list[Path]:
    out: list[Path] = []
    for name in TARGETS:
        path = ROOT / name
        if path.is_file():
            out.append(path)
    for top in TARGET_DIRS:
        base = ROOT / top
        if not base.is_dir():
            continue
        for path in base.rglob("*.md"):
            rel = path.relative_to(ROOT).as_posix()
            if any(rel.startswith(prefix) for prefix in EXCLUDE_DIRS):
                continue
            out.append(path)
    return sorted(set(out))


def scan_text(text: str) -> list[tuple[int, str]]:
    lines = text.splitlines()
    hits: list[tuple[int, str]] = []
    in_fence = False
    for idx, raw in enumerate(lines):
        stripped = raw.strip()
        if stripped.startswith("```"):
            in_fence = not in_fence
            continue
        if in_fence or MARKER in raw:
            continue
        line = PROHIBITED_QUOTE.sub("", _strip_inline_code(raw))
        is_claim = bool(STRONG.search(line)) or (
            bool(WEAK.search(line)) and bool(COVERAGE_CONTEXT.search(line))
        )
        if not is_claim:
            continue
        lo = max(0, idx - WINDOW)
        hi = min(len(lines), idx + WINDOW + 1)
        if BOUNDARY.search("\n".join(lines[lo:hi])):
            continue
        hits.append((idx + 1, stripped))
    return hits


def collect() -> tuple[dict[str, list[tuple[int, str]]], int, int]:
    files = _iter_files()
    found: dict[str, list[tuple[int, str]]] = {}
    decoded = 0
    for path in files:
        rel = path.relative_to(ROOT).as_posix()
        try:
            text = path.read_text(encoding="utf-8-sig", errors="strict")
        except (UnicodeDecodeError, OSError) as exc:
            print(f"[FAIL] 无法解码 {rel}: {exc}")
            continue
        decoded += 1
        hits = scan_text(text)
        if hits:
            found[rel] = hits
    return found, decoded, len(files)


def load_baseline() -> dict:
    if not BASELINE.is_file():
        return {}
    data = json.loads(BASELINE.read_text(encoding="utf-8-sig"))
    if not isinstance(data, dict) or not isinstance(data.get("files"), dict):
        raise SystemExit("[FAIL] universal-claims-baseline.json 结构损坏：需要 {files: {path: count}}")
    return data["files"]


def write_baseline(found: dict[str, list[tuple[int, str]]]) -> None:
    if BASELINE.exists():
        print("[FAIL] 基线已存在，拒绝重写。只能逐个补边界说明后手工下调计数。")
        raise SystemExit(2)
    payload = {
        "_policy": "全称断言基线：按文件记录当前缺边界说明的条数，只许减不许增。"
                   "修复方向是在断言旁写清不覆盖的情况，或把结论降级为部分/未验证；"
                   "不得删证据、改措辞糊弄或重写本文件。",
        "generated": "2026-11-09",
        "files": {path: len(hits) for path, hits in sorted(found.items())},
    }
    BASELINE.write_text(json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"[PASS] 基线已写入 {BASELINE.relative_to(ROOT).as_posix()}（{len(payload['files'])} 个文件）")


def self_test() -> int:
    checks: list[tuple[str, bool]] = []
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / "a.md").write_text("硬编码已覆盖全部生产代码。\n", encoding="utf-8")
        (root / "b.md").write_text(
            "硬编码已覆盖全部生产代码。\n\n边界：`scripts/` 与生成物不在扫描范围。\n", encoding="utf-8"
        )
        (root / "c.md").write_text(
            "```\n硬编码已覆盖全部生产代码。\n```\n", encoding="utf-8"
        )
        (root / "d.md").write_text(
            "已覆盖全部生产代码。<!-- WALL-CLAIM-OK: 该段紧随边界表 -->\n", encoding="utf-8"
        )
        checks.append(("无边界 → 违规", len(scan_text((root / "a.md").read_text(encoding="utf-8"))) == 1))
        checks.append(("有边界 → 放行", scan_text((root / "b.md").read_text(encoding="utf-8")) == []))
        checks.append(("围栏代码不扫", scan_text((root / "c.md").read_text(encoding="utf-8")) == []))
        checks.append(("显式豁免放行", scan_text((root / "d.md").read_text(encoding="utf-8")) == []))
        for quote in ['"命中率 100%"', '“命中率 100%”', '「命中率 100%」']:
            checks.append((f"禁止的引文不是结论 {quote}", scan_text(f"{quote}是明确禁止的表述。") == []))
        checks.append((
            "禁止引文不能掩盖同句断言",
            len(scan_text('"命中率 100%"是明确禁止的表述；所有文件均已扫描。')) == 1,
        ))
        checks.append(("肯定引文仍需边界", len(scan_text('"命中率 100%"是实际统计。')) == 1))
        checks.append((
            "禁止词不能豁免整行",
            len(scan_text('命中率 100%，这种表述不是禁止的表述。')) == 1,
        ))
    ok = all(passed for _, passed in checks)
    for name, passed in checks:
        print(f"[{'PASS' if passed else 'FAIL'}] self-test: {name}")
    print(f"SELF_TEST={'PASS' if ok else 'FAIL'}")
    return 0 if ok else 1


def main(argv: list[str]) -> int:
    _reconfigure()
    if "--self-test" in argv:
        return self_test()
    found, decoded, discovered = collect()
    print(f"SCANNED_FILES={decoded} TOTAL_FILES={discovered}")
    total_hits = sum(len(v) for v in found.values())
    if decoded < discovered:
        print(f"[FAIL] 仪器自检：{discovered - decoded} 个目标文件未被扫描（扫不到不算通过）")
        return 1
    if "--bootstrap-baseline" in argv:
        write_baseline(found)
        return 0
    baseline = load_baseline()
    violations: list[str] = []
    for path, hits in sorted(found.items()):
        allowed = int(baseline.get(path, 0))
        if len(hits) > allowed:
            violations.append(f"{path}: {len(hits)} 处（基线 {allowed}）")
            for lineno, text in hits[:3]:
                violations.append(f"    L{lineno}: {text[:120]}")
    if violations:
        print("[FAIL] 全称断言缺边界说明：")
        for line in violations:
            print(f"  {line}")
        print("修复方向：写清不覆盖什么，或把「已覆盖/已受控」降级为「部分验证/未验证」。")
        print("不得删掉证据句、用同义词绕开或重写 scripts/universal-claims-baseline.json。")
        return 1
    print(f"[PASS] 全称断言：{total_hits} 处已登记，无新增（基线 {len(baseline)} 个文件）")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
