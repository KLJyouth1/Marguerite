#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""relationship-coach 产品技能自检（只读）。

验证对象：`skills/relationship-coach/`（随桌面端分发的用户技能源）。
与 `scripts/check-skill-manifest.py`（只扫 `docs/agents/skills/`）互补：
本脚本核对产品技能目录的 frontmatter 必填、触发词、12 场景齐全，
以及脱敏（无本机路径/密钥/个人资料/来源技能依赖）。

断言（缺一条即红）：
  B1  frontmatter 含非空 name、description、intent，且 name 与目录名一致。
  B2  四个 references 文件存在且非空。
  B3  scenarios.md 恰好 12 个「## 场景」小节，且 12 个必需场景关键词齐全。
  B4  脱敏：整个包内无本机路径、API 密钥、来源技能/服务依赖、个人资料文件名。

退出码：0 全部通过；1 至少一条失败。
"""
from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SKILL_DIR = ROOT / "skills" / "relationship-coach"
SKILL_MD = SKILL_DIR / "SKILL.md"
REF_DIR = SKILL_DIR / "references"

REQUIRED_SCENARIOS = [
    "暧昧升温", "对方冷淡", "表白时机", "冲突", "异地",
    "礼物", "约会", "拒绝", "红旗", "复联", "误会", "分手后边界",
]

# 脱敏黑名单：命中即说明把本机路径、密钥、来源服务/技能或真实个人资料带进了仓库。
FORBIDDEN_PATTERNS = [
    r"[A-Za-z]:[\\\\/]",          # 盘符绝对路径（C:\  / D:/ 等）
    r"AppData",                   # 本机用户目录片段
    r"Program\s+Files",
    r"/Users/",
    r"Doubao|doubao|豆包",
    r"DeepSeek|deepseek|DEEPSEEK",
    r"flirt-skills|love-strategist",
    r"relationship_profile|chat_history",
    r"api_key|API_KEY|DEEPSEEK_API_KEY",
    r"sk-[A-Za-z0-9]{8,}",        # sk- 开头的密钥
    r"Bearer\s+[A-Za-z0-9]",
    r"大学|学院|中学|小学|幼儿园",   # 学校名（来源资料里的具体学校）
]


def reconfigure() -> None:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="replace")


def parse_frontmatter(text: str) -> dict[str, object]:
    lines = text.splitlines()
    if not lines or lines[0].strip() != "---":
        return {}
    end = next((i for i in range(1, len(lines)) if lines[i].strip() == "---"), None)
    if end is None:
        return {}
    fields: dict[str, object] = {}
    for raw in lines[1:end]:
        m = re.match(r"^([A-Za-z0-9_-]+):\s*(.*)$", raw)
        if m:
            fields[m.group(1)] = m.group(2).strip()
    name = fields.get("name", "")
    intent: list[str] = []
    for raw in lines[1:end]:
        m = re.match(r"^\s+-\s*(.+)$", raw)
        if m:
            intent.append(m.group(1).strip())
    fields["__intent__"] = intent
    if isinstance(name, str) and len(name) >= 2 and name[0] == name[-1] and name[0] in "\"'":
        fields["name"] = name[1:-1]
    desc = fields.get("description", "")
    if isinstance(desc, str) and len(desc) >= 2 and desc[0] == desc[-1] and desc[0] in "\"'":
        fields["description"] = desc[1:-1]
    return fields


def main() -> int:
    reconfigure()
    violations: list[str] = []

    if not SKILL_MD.is_file():
        print(f"[FAIL] 找不到 {SKILL_MD.relative_to(ROOT).as_posix()}")
        return 1

    text = SKILL_MD.read_text(encoding="utf-8-sig", errors="replace")
    fm = parse_frontmatter(text)

    name = str(fm.get("name", ""))
    description = str(fm.get("description", ""))
    intent = list(fm.get("__intent__", []))

    if not name:
        violations.append("B1 frontmatter 缺非空 name")
    elif name != SKILL_DIR.name:
        violations.append(f"B1 目录名 {SKILL_DIR.name!r} 与 name {name!r} 不一致")
    if not description:
        violations.append("B1 frontmatter 缺非空 description")
    if not intent:
        violations.append("B1 frontmatter 缺非空 intent（触发词）")

    refs = ["signal-rules.md", "reply-style.md", "date-and-gift.md", "scenarios.md"]
    for ref in refs:
        p = REF_DIR / ref
        if not p.is_file():
            violations.append(f"B2 缺 references/{ref}")
        elif p.read_text(encoding="utf-8-sig", errors="replace").strip() == "":
            violations.append(f"B2 references/{ref} 为空")

    scenarios = REF_DIR / "scenarios.md"
    if scenarios.is_file():
        body = scenarios.read_text(encoding="utf-8-sig", errors="replace")
        headings = re.findall(r"^##\s+场景\s+\d+", body, flags=re.M)
        if len(headings) != 12:
            violations.append(f"B3 场景小节数={len(headings)}，应为 12")
        for keyword in REQUIRED_SCENARIOS:
            if keyword not in body:
                violations.append(f"B3 缺必需场景关键词：{keyword}")

    # 脱敏：整个技能包内扫黑名单。
    hits: list[str] = []
    for path in sorted(SKILL_DIR.rglob("*")):
        if not path.is_file():
            continue
        for pat in FORBIDDEN_PATTERNS:
            for lineno, line in enumerate(
                path.read_text(encoding="utf-8-sig", errors="replace").splitlines(), 1
            ):
                if re.search(pat, line):
                    hits.append(f"{path.relative_to(ROOT).as_posix()}:{lineno}: {pat}")
    if hits:
        violations.append(f"B4 脱敏命中 {len(hits)} 处")
        for h in hits:
            violations.append(f"    {h}")

    # 摘要输出
    print(
        f"SKILL name={name or '-'} desc_len={len(description)} "
        f"intent={len(intent)} refs={len(refs)} scenarios={len(headings) if scenarios.is_file() else 0} "
        f"forbidden_hits={len(hits)}"
    )
    if violations:
        for line in violations:
            print(f"[FAIL] {line}")
        print("relationship-coach 技能自检未通过")
        return 1
    print(f"[PASS] relationship-coach：frontmatter 完整、触发词命中、12 场景齐全、脱敏 0 命中")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
