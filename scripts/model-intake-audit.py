#!/usr/bin/env python3
"""模型接入就绪审计（Marguerite）。

目的：回答一个可验证的问题——当新一代模型发布时，本机模型档案是否真的接得住
它的上下文、输出上限、思考档与多模态，而不是只在标签上写了名字。

它只读：
  - core/src/model/seed_models.json（随仓库发布的模型档案）
  - scripts/model-intake-frontier.json（人工核实的前沿模型基线，带来源）

它不联网、不修改任何文件（除显式 --write 写报告），也不把 leak 当成事实。

用法：
  python scripts/model-intake-audit.py
  python scripts/model-intake-audit.py --strict
  python scripts/model-intake-audit.py --write docs/audit/2026-11-07-model-intake-audit.md
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SEED = ROOT / "core" / "src" / "model" / "seed_models.json"
FRONTIER = ROOT / "scripts" / "model-intake-frontier.json"

# 1M 上下文模型如果输出仍被压在这个值以下，视为「上下文买到了、输出没买到」。
MIN_VIABLE_OUTPUT = 32_768


def norm(value: str) -> str:
    """把 glm-5.3 / glm-5-3 / z-ai/glm-5.3 归一成 glm53，便于跨写法匹配。"""
    return re.sub(r"[^a-z0-9]", "", value.lower())


@dataclass
class Finding:
    level: str  # P0 / P1 / P2 / INFO
    code: str
    subject: str
    detail: str


def load_json(path: Path) -> dict:
    if not path.is_file():
        raise SystemExit(f"找不到文件：{path}")
    try:
        return json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        raise SystemExit(f"{path} 不是合法 JSON：{exc}") from exc


def profile_caps(profile: dict) -> dict:
    caps = profile.get("tier_caps")
    return caps if isinstance(caps, dict) else {}


def wire_name(profile: dict) -> str:
    return str(profile.get("model") or profile.get("id") or "")


def match_frontier(profiles: dict, model: dict) -> dict | None:
    patterns = [norm(p) for p in model.get("wire_patterns", []) if p]
    for profile in profiles.values():
        wire = norm(wire_name(profile))
        if any(wire.startswith(p) or p in wire for p in patterns):
            return profile
    return None


def audit(seed: dict, frontier: dict) -> tuple[list[Finding], list[dict]]:
    profiles = seed.get("profiles") or {}
    findings: list[Finding] = []
    coverage: list[dict] = []

    for model in frontier.get("models", []):
        family = model.get("family", "?")
        profile = match_frontier(profiles, model)
        coverage.append({"model": model, "profile": profile})

        if profile is None:
            findings.append(
                Finding(
                    "P1",
                    "MODEL_NOT_CONFIGURED",
                    family,
                    f"{model.get('label', family)} 未进入 seed_models.json；"
                    f"即使厂商 API 可用，工作台也选不到、路由也不会考虑它。",
                )
            )
            continue

        caps = profile_caps(profile)
        pid = profile.get("id", "?")
        declared_ctx = int(caps.get("context_window") or 0)
        expected_ctx = model.get("context_window")
        expected_out = model.get("max_output_tokens")
        max_tokens = int(profile.get("max_tokens") or 0)

        # 1) 上下文标签与档案声明不一致
        if expected_ctx and declared_ctx and declared_ctx < expected_ctx:
            findings.append(
                Finding(
                    "P1",
                    "CONTEXT_UNDERCLAIMED",
                    pid,
                    f"档案声明 {declared_ctx:,}，该型号公开口径为 {expected_ctx:,}。",
                )
            )

        # 2) 1M 上下文 + 4K 输出 = 结构性掐断
        if declared_ctx >= 1_000_000 and max_tokens < MIN_VIABLE_OUTPUT:
            findings.append(
                Finding(
                    "P0",
                    "OUTPUT_STARVATION",
                    pid,
                    f"声明 {declared_ctx:,} 上下文，但 max_tokens={max_tokens:,}；"
                    f"长上下文读得进、长答案写不出（门槛 {MIN_VIABLE_OUTPUT:,}）。",
                )
            )
        elif expected_out and expected_out >= MIN_VIABLE_OUTPUT and max_tokens < MIN_VIABLE_OUTPUT:
            findings.append(
                Finding(
                    "P0",
                    "OUTPUT_BELOW_MODEL_LIMIT",
                    pid,
                    f"该型号公开输出上限 {expected_out:,}，档案只给 {max_tokens:,}。",
                )
            )

        # 3) 标签写了版本、wire id 却不是那一代（例：label=V4.1 / model=deepseek-flash）
        # 只比较带小数点的版本号（5.5 / 4.1），并把分隔符归一：
        # claude-sonnet-5-5 与 5.5 是同一代，不能误报。
        label_versions = [re.sub(r"\D", "", v) for v in re.findall(r"\d+(?:\.\d+)+", str(model.get("label", "")))]
        wire_norm = norm(wire_name(profile))
        if label_versions and not any(v and v in wire_norm for v in label_versions):
            findings.append(
                Finding(
                    "P0",
                    "WIRE_ID_VERSION_MISMATCH",
                    pid,
                    f"标签是 {model.get('label')}，实际发送的 model id 是 "
                    f"{wire_name(profile)!r}；两者版本号对不上，API 很可能 404。",
                )
            )

        # 4) 思考档：型号有 effort，档案却没声明
        if model.get("effort_levels"):
            max_reasoning = str(caps.get("max_reasoning") or "")
            if not max_reasoning or max_reasoning.lower() == "off":
                findings.append(
                    Finding(
                        "P1",
                        "EFFORT_NOT_DECLARED",
                        pid,
                        f"该型号支持 {', '.join(model['effort_levels'])}，档案 max_reasoning="
                        f"{max_reasoning or '缺失'}；输入框的强度滑轨会被后端忽略。",
                    )
                )

        # 5) 多模态声明落后
        mm = model.get("multimodal") or {}
        cap_mm = caps.get("multimodal") or {}
        for key in ("image", "video"):
            if mm.get(key) and not cap_mm.get(key):
                findings.append(
                    Finding(
                        "P2",
                        "MULTIMODAL_UNDERCLAIMED",
                        pid,
                        f"该型号公开支持 {key}，档案未声明；选型/路由会把它当纯文本。",
                    )
                )

        # 6) 1M 上下文却没有 tier_caps（能力路由只能当未知）
        if model.get("context_window") and not caps:
            findings.append(
                Finding(
                    "P1",
                    "CAPS_MISSING",
                    pid,
                    "没有任何 tier_caps，能力路由与成本路由都只能按 Unknown 处理。",
                )
            )

    # 7) 全库共同的输出天花板（不依赖 frontier 匹配）
    for pid, profile in profiles.items():
        caps = profile_caps(profile)
        ctx = int(caps.get("context_window") or 0)
        max_tokens = int(profile.get("max_tokens") or 0)
        if ctx >= 1_000_000 and max_tokens and max_tokens < MIN_VIABLE_OUTPUT:
            # 已在前面的 frontier 检查里报过就不重复
            if not any(f.subject == pid and f.code == "OUTPUT_STARVATION" for f in findings):
                findings.append(
                    Finding(
                        "P0",
                        "OUTPUT_STARVATION",
                        pid,
                        f"声明 {ctx:,} 上下文，但 max_tokens={max_tokens:,}。",
                    )
                )

    # 8) leak 只做提示，绝不进入覆盖判定
    for leak in frontier.get("leaks", []):
        findings.append(
            Finding(
                "INFO",
                "UNVERIFIED_LEAK",
                leak.get("family", "?"),
                f"{leak.get('note', '未核实')}（不得写入能力表或对外文案）",
            )
        )

    order = {"P0": 0, "P1": 1, "P2": 2, "INFO": 3}
    findings.sort(key=lambda f: (order.get(f.level, 9), f.subject, f.code))
    return findings, coverage


def render(seed: dict, frontier: dict, findings: list[Finding], coverage: list[dict]) -> str:
    profiles = seed.get("profiles") or {}
    counts = {lvl: sum(1 for f in findings if f.level == lvl) for lvl in ("P0", "P1", "P2", "INFO")}
    lines: list[str] = []
    lines.append("# 模型接入就绪审计")
    lines.append("")
    lines.append(f"- 基线日期：{frontier.get('as_of', '?')}")
    lines.append(f"- 档案：`core/src/model/seed_models.json`（{len(profiles)} 个 profile，"
                 f"seed_revision={seed.get('seed_revision', '?')}）")
    lines.append(f"- 结论：P0={counts['P0']} · P1={counts['P1']} · P2={counts['P2']} · INFO={counts['INFO']}")
    lines.append("")
    lines.append("## 1. 覆盖矩阵")
    lines.append("")
    lines.append("| 型号 | 上下文口径 | 输出口径 | 命中档案 | 档案上下文 | 档案 max_tokens | 结论 |")
    lines.append("|---|---|---|---|---|---|---|")
    for row in coverage:
        m, p = row["model"], row["profile"]
        ctx = f"{m['context_window']:,}" if m.get("context_window") else "未公布"
        out = f"{m['max_output_tokens']:,}" if m.get("max_output_tokens") else "未公布"
        if p is None:
            lines.append(f"| {m.get('label')} | {ctx} | {out} | — | — | — | 未接入 |")
            continue
        caps = profile_caps(p)
        pc = f"{int(caps.get('context_window') or 0):,}" if caps.get("context_window") else "未声明"
        mt = f"{int(p.get('max_tokens') or 0):,}"
        verdict = "有 P0" if any(f.level == "P0" and f.subject == p.get("id") for f in findings) else "可用"
        lines.append(f"| {m.get('label')} | {ctx} | {out} | `{p.get('id')}` | {pc} | {mt} | {verdict} |")
    lines.append("")
    lines.append("## 2. 发现（按严重度）")
    lines.append("")
    if not findings:
        lines.append("无发现。")
    for f in findings:
        lines.append(f"- **{f.level} · {f.code} · `{f.subject}`** — {f.detail}")
    lines.append("")
    lines.append("## 3. 口径")
    lines.append("")
    lines.append("- 只把 `confidence=official/official-preview/reported` 的型号纳入覆盖判定；leak 单列 INFO。")
    lines.append(f"- `max_tokens < {MIN_VIABLE_OUTPUT:,}` 且上下文 ≥ 1M 判 P0：上下文与输出必须同时到位。")
    lines.append("- 本脚本不联网、不修改档案；修复后重跑即可复核。")
    return "\n".join(lines) + "\n"


def main() -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description="Marguerite 模型接入就绪审计")
    parser.add_argument("--strict", action="store_true", help="存在 P0 时退出码为 1")
    parser.add_argument("--write", metavar="PATH", help="把 Markdown 报告写入指定路径")
    parser.add_argument("--json", action="store_true", help="输出 JSON 而不是 Markdown")
    args = parser.parse_args()

    seed = load_json(SEED)
    frontier = load_json(FRONTIER)
    findings, coverage = audit(seed, frontier)

    if args.json:
        payload = {
            "as_of": frontier.get("as_of"),
            "counts": {lvl: sum(1 for f in findings if f.level == lvl) for lvl in ("P0", "P1", "P2", "INFO")},
            "findings": [f.__dict__ for f in findings],
            "coverage": [
                {
                    "model": row["model"].get("family"),
                    "profile": (row["profile"] or {}).get("id"),
                }
                for row in coverage
            ],
        }
        text = json.dumps(payload, ensure_ascii=False, indent=2)
    else:
        text = render(seed, frontier, findings, coverage)

    print(text)
    if args.write:
        out = Path(args.write)
        if not out.is_absolute():
            out = ROOT / out
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(text, encoding="utf-8")
        print(f"[written] {out}", file=sys.stderr)

    if args.strict and any(f.level == "P0" for f in findings):
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
