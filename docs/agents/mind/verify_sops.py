#!/usr/bin/env python3
"""MIND 思维体系完整性校验。

机械判定六条：
1. SOP 总数 >= 200（当前目标 272）；
2. 编号全局唯一、每模块从 01 连续无缺号；
3. 索引（sop-index.md）登记数与正文一致、编号集合一致、名称逐条一致；
4. README 与索引中的相对链接全部可解析；
5. 每条 SOP 四段式齐全（触发/步骤/判据/反模式）；
6. 每模块文件大小 < 32768 字节（与仓库 check-doc-size.py 同口径，入仓不违规）。

用法：python verify_sops.py
"""
from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent
MODULES = [f"m{i:02d}" for i in range(1, 17)]
MODULE_FILES = {
    "m01": "m01-cognition.md",
    "m02": "m02-research.md",
    "m03": "m03-reasoning.md",
    "m04": "m04-decision.md",
    "m05": "m05-creative.md",
    "m06": "m06-engineering.md",
    "m07": "m07-debugging.md",
    "m08": "m08-verification.md",
    "m09": "m09-execution.md",
    "m10": "m10-collaboration.md",
    "m11": "m11-learning.md",
    "m12": "m12-risk.md",
    "m13": "m13-backend-dev.md",
    "m14": "m14-frontend-uiux.md",
    "m15": "m15-video-production.md",
    "m16": "m16-3d-rendering.md",
}
HEADING = re.compile(r"^###\s+SOP-(M\d\d-\d\d)\s+(.+)$")
INDEX_ROW = re.compile(r"^\|\s*(M\d\d-\d\d)\s*\|\s*([^|]+?)\s*\|")
LINK = re.compile(r"\]\(([^)#]+)(?:#[^)]*)?\)")
MIN_SOPS = 200
VOLUME_LIMIT = 32768

failures: list[str] = []


def fail(msg: str) -> None:
    failures.append(msg)


# 1/2/5/6：正文解析
sops: dict[str, str] = {}  # id -> name
module_counts: dict[str, int] = {}
for key, fname in MODULE_FILES.items():
    path = ROOT / fname
    if not path.exists():
        fail(f"模块文件缺失：{fname}")
        continue
    size = path.stat().st_size
    if size >= VOLUME_LIMIT:
        fail(f"{fname} 体积 {size} 字节 ≥ {VOLUME_LIMIT}（超卷上限）")
    text = path.read_text(encoding="utf-8")
    ids: list[str] = []
    blocks = re.split(r"^###\s+SOP-", text, flags=re.M)
    for block in blocks[1:]:
        head = block.split("\n", 1)[0]
        m = re.match(r"(M\d\d-\d\d)\s+(.+)$", head)
        if not m:
            fail(f"{fname} 存在无法解析的 SOP 头：{head!r}")
            continue
        sid, name = m.group(1), m.group(2)
        if sid in sops:
            fail(f"编号重复：{sid}（{fname}）")
        sops[sid] = name
        ids.append(sid)
        for field in ("触发", "步骤", "判据", "反模式"):
            if f"- {field}：" not in block and f"- {field}:" not in block:
                fail(f"{sid} 缺少四段式字段：{field}")
    module_counts[key] = len(ids)
    # 编号连续：从 01 到 N 逐一存在
    expect = [f"{key.upper()}-{i:02d}" for i in range(1, len(ids) + 1)]
    if ids != expect:
        missing = set(expect) - set(ids)
        extra = set(ids) - set(expect)
        fail(f"{fname} 编号不连续：缺 {sorted(missing)} / 多 {sorted(extra)}")

total = len(sops)
print(f"[CHECK] SOP 总数 = {total}（要求 ≥ {MIN_SOPS}）")
if total < MIN_SOPS:
    fail(f"SOP 总数 {total} < {MIN_SOPS}")
for key, count in sorted(module_counts.items()):
    print(f"[CHECK] {key}: {count} 条")

# 3：索引对账
index_path = ROOT / "sop-index.md"
if not index_path.exists():
    fail("索引文件缺失：sop-index.md")
else:
    index_ids: dict[str, str] = {}
    for line in index_path.read_text(encoding="utf-8").splitlines():
        m = INDEX_ROW.match(line.strip())
        if m:
            index_ids[m.group(1)] = m.group(2).strip()
    if set(index_ids) != set(sops):
        only_index = set(index_ids) - set(sops)
        only_body = set(sops) - set(index_ids)
        fail(f"索引与正文编号集合不一致：仅索引有 {sorted(only_index)} / 仅正文有 {sorted(only_body)}")
    name_mismatch = [
        sid for sid in sops if sid in index_ids and index_ids[sid] != sops[sid]
    ]
    if name_mismatch:
        fail(f"索引名称与正文不一致（{len(name_mismatch)} 条）：{name_mismatch[:6]}")
    print(f"[CHECK] 索引登记 = {len(index_ids)} 条")

# 4：相对链接解析
for fname in ["README.md", "sop-index.md"] + list(MODULE_FILES.values()):
    path = ROOT / fname
    if not path.exists():
        continue
    for target in LINK.findall(path.read_text(encoding="utf-8")):
        if target.startswith(("http://", "https://", "mailto:")):
            continue
        resolved = (path.parent / target).resolve()
        if not resolved.exists():
            fail(f"{fname} 死链：{target}")

# 汇总
print("=" * 48)
if failures:
    for msg in failures:
        print(f"[FAIL] {msg}")
    print(f"RESULT: FAIL（{len(failures)} 项）")
    sys.exit(1)
print(f"RESULT: PASS — {total} 条 SOP，编号连续、索引对账一致、四段式齐全、链接全解析、各卷 < {VOLUME_LIMIT} 字节")
sys.exit(0)
