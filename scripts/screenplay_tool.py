#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""剧本（screenplay）结构化工具：YAML 真源 ⇄ Fountain 交换格式。

为什么需要它
------------
剧本改稿最怕两件事：① 场景/对白散落在聊天记录里，改一处漏三处；② 交给外部工具后
无法回读。本工具用 YAML 做**唯一真源**（可 diff、可版本化），Fountain 做**交换格式**
（编剧软件/预览器通用纯文本），并提供结构校验——标题格式、角色提示、空对白等。

用法
----
  python scripts/screenplay_tool.py --spec script.yaml --validate
  python scripts/screenplay_tool.py --spec script.yaml --out script.fountain
  python scripts/screenplay_tool.py --spec script.fountain --from-fountain --out script.yaml
  python scripts/screenplay_tool.py --selftest
"""
import argparse
import re
import sys
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8")

try:
    import yaml
except Exception:
    yaml = None

HEADING_RE = re.compile(
    r"^\s*(INT\.|EXT\.|INT\./EXT\.|I/E\.|内景|外景|内/外景)\s*[.、:：]?\s*(.+?)\s*[-－—]\s*(日|夜|晨|黄昏|白天|晚上|清晨|DUSK|DAWN|DAY|NIGHT)\s*$",
    re.IGNORECASE,
)


def load(path: str):
    text = Path(path).read_text(encoding="utf-8")
    if path.lower().endswith((".yaml", ".yml")):
        if yaml is None:
            raise SystemExit("需要 PyYAML")
        return yaml.safe_load(text)
    return text


def validate(spec: dict) -> list:
    """返回问题清单（空 = 通过）。只报结构问题，不改写内容。"""
    issues = []
    if not str(spec.get("title", "")).strip():
        issues.append("缺少 title")
    scenes = spec.get("scenes") or []
    if not scenes:
        issues.append("scenes 为空")
    for i, sc in enumerate(scenes):
        sid = sc.get("id") or f"#{i+1}"
        heading = str(sc.get("heading", "")).strip()
        if not heading:
            issues.append(f"{sid}: 缺少 heading")
        elif not HEADING_RE.match(heading):
            issues.append(f"{sid}: 场景标题不合规（需 INT./EXT./内景/外景 + 地点 + - 时间）：{heading}")
        beats = sc.get("beats") or []
        if not beats:
            issues.append(f"{sid}: beats 为空")
        for j, b in enumerate(beats):
            kind = b.get("type")
            if kind not in ("action", "dialogue", "transition", "parenthetical"):
                issues.append(f"{sid}.{j+1}: 未知 beat 类型 {kind!r}")
                continue
            if kind == "dialogue":
                if not str(b.get("character", "")).strip():
                    issues.append(f"{sid}.{j+1}: 对白缺 character")
                if not str(b.get("text", "")).strip():
                    issues.append(f"{sid}.{j+1}: 对白正文为空")
            elif kind == "action" and not str(b.get("text", "")).strip():
                issues.append(f"{sid}.{j+1}: 动作行为空")
    return issues


def to_fountain(spec: dict) -> str:
    lines = []
    title = str(spec.get("title", "")).strip()
    if title:
        lines.append(f"Title: {title}")
    author = str(spec.get("author", "")).strip()
    if author:
        lines.append(f"Author: {author}")
    logline = str(spec.get("logline", "")).strip()
    if logline:
        lines.append(f"Notes: {logline}")
    lines.append("")
    for sc in spec.get("scenes", []):
        lines.append(str(sc.get("heading", "")).strip())
        lines.append("")
        for b in sc.get("beats", []):
            kind = b.get("type")
            if kind == "action":
                lines.append(str(b.get("text", "")).strip())
                lines.append("")
            elif kind == "dialogue":
                lines.append(str(b.get("character", "")).strip().upper())
                pa = str(b.get("parenthetical", "")).strip()
                if pa:
                    lines.append(f"({pa})")
                lines.append(str(b.get("text", "")).strip())
                lines.append("")
            elif kind == "parenthetical":
                lines.append(f"({str(b.get('text', '')).strip()})")
                lines.append("")
            elif kind == "transition":
                txt = str(b.get("text", "")).strip()
                lines.append(txt if txt.endswith(":") else f"{txt}:")
                lines.append("")
    return "\n".join(lines).rstrip() + "\n"


def from_fountain(text: str) -> dict:
    """最小可靠解析：标题页 + 场景标题 + 动作 + 角色/对白。"""
    spec = {"title": "", "author": "", "logline": "", "scenes": []}
    lines = text.splitlines()
    cur = None
    i = 0
    # 标题页
    while i < len(lines):
        line = lines[i].strip()
        if not line:
            i += 1
            continue
        m = re.match(r"^(Title|Author|Notes|Draft date|Contact):\s*(.*)$", line, re.IGNORECASE)
        if m:
            key, val = m.group(1).lower(), m.group(2).strip()
            if key == "title":
                spec["title"] = val
            elif key == "author":
                spec["author"] = val
            elif key == "notes":
                spec["logline"] = val
            i += 1
            continue
        break
    pending_character = None
    while i < len(lines):
        raw = lines[i]
        line = raw.strip()
        if not line:
            i += 1
            continue
        if HEADING_RE.match(line):
            cur = {"id": f"S{len(spec['scenes']) + 1}", "heading": line, "beats": []}
            spec["scenes"].append(cur)
            pending_character = None
            i += 1
            continue
        if cur is None:
            i += 1
            continue
        if line.startswith("(") and line.endswith(")"):
            cur["beats"].append({"type": "parenthetical", "text": line[1:-1]})
            i += 1
            continue
        if line.isupper() and len(line) <= 40 and not line.endswith(":"):
            pending_character = line
            i += 1
            continue
        # CJK 角色名没有大小写（“林”.isupper() == False）。Fountain 的角色提示
        # 有一个可用的结构特征：上一行为空行、本行短且不带句末/停顿标点、
        # 下一行是正文。三者同时成立才当角色，避免把短动作行误判成角色。
        prev_blank = i == 0 or not lines[i - 1].strip()
        has_punct = any(ch in line for ch in "。！？，；：,.!?;:")
        nxt = next((ln.strip() for ln in lines[i + 1:] if ln.strip()), "")
        if prev_blank and len(line) <= 24 and not has_punct and nxt:
            pending_character = line
            i += 1
            continue
        if line.endswith(":") and line.isupper():
            cur["beats"].append({"type": "transition", "text": line})
            pending_character = None
            i += 1
            continue
        if pending_character:
            cur["beats"].append({"type": "dialogue", "character": pending_character, "text": line})
            pending_character = None
        else:
            cur["beats"].append({"type": "action", "text": line})
        i += 1
    return spec


SAMPLE = {
    "title": "夜航",
    "author": "Marguerite",
    "logline": "一次返航，把两个人的旧账翻了出来。",
    "scenes": [
        {"id": "S1", "heading": "INT. 驾驶舱 - 夜", "beats": [
            {"type": "action", "text": "仪表灯把两人的影子压在舱壁上。"},
            {"type": "dialogue", "character": "林", "parenthetical": "低声", "text": "还有四十分钟。"},
        ]},
        {"id": "S2", "heading": "EXT. 跑道 - 夜", "beats": [
            {"type": "action", "text": "雨线斜切过灯柱。"},
            {"type": "transition", "text": "CUT TO"},
        ]},
    ],
}


def selftest() -> int:
    ok = True
    issues = validate(SAMPLE)
    print(f"[1] 样例校验 issues={issues}")
    if issues:
        print("[FAIL] 合法样例被判有问题")
        ok = False
    else:
        print("[PASS] 合法剧本零问题")

    bad = {"title": "", "scenes": [{"id": "S1", "heading": "驾驶舱 晚上", "beats": [{"type": "dialogue", "character": "", "text": ""}]}]}
    bad_issues = validate(bad)
    print(f"[2] 反例 issues={len(bad_issues)} -> {bad_issues[:2]}")
    if len(bad_issues) < 3:
        print("[FAIL] 反例未被拦下（缺 title/标题不合规/对白缺角色与正文）")
        ok = False
    else:
        print("[PASS] 反例被逐条拦下")

    fountain = to_fountain(SAMPLE)
    print(f"[3] fountain 行数={len(fountain.splitlines())} 首行={fountain.splitlines()[0]!r}")
    if "INT. 驾驶舱 - 夜" not in fountain or "林" not in fountain:
        print("[FAIL] Fountain 导出丢内容")
        ok = False
    else:
        print("[PASS] Fountain 导出含场景标题与角色")

    back = from_fountain(fountain)
    same_scenes = len(back["scenes"]) == len(SAMPLE["scenes"])
    dlg = [b for s in back["scenes"] for b in s["beats"] if b["type"] == "dialogue"]
    print(f"[4] 回读 scenes={len(back['scenes'])} dialogue={len(dlg)} title={back['title']!r}")
    if not same_scenes or len(dlg) != 1 or back["title"] != "夜航":
        print("[FAIL] Fountain 回读不一致")
        ok = False
    else:
        print("[PASS] YAML→Fountain→YAML 往返一致（场景数/对白/标题）")

    print("SELFTEST_RESULT=" + ("PASS" if ok else "FAIL"))
    return 0 if ok else 1


def main() -> int:
    ap = argparse.ArgumentParser(description="剧本 YAML ⇄ Fountain")
    ap.add_argument("--spec")
    ap.add_argument("--out")
    ap.add_argument("--validate", action="store_true")
    ap.add_argument("--from-fountain", action="store_true")
    ap.add_argument("--selftest", action="store_true")
    args = ap.parse_args()
    if args.selftest:
        return selftest()
    if not args.spec:
        ap.error("需要 --spec（或 --selftest）")
    data = load(args.spec)
    if args.from_fountain:
        spec = from_fountain(data if isinstance(data, str) else str(data))
    else:
        spec = data
        issues = validate(spec)
        for it in issues:
            print("ISSUE " + it)
        if args.validate or not args.out:
            print("VALIDATE=" + ("PASS" if not issues else "FAIL"))
            if not args.out:
                return 0 if not issues else 1
    if args.out:
        out = Path(args.out)
        out.parent.mkdir(parents=True, exist_ok=True)
        if out.suffix.lower() in (".yaml", ".yml"):
            if yaml is None:
                raise SystemExit("需要 PyYAML")
            out.write_text(yaml.safe_dump(spec, allow_unicode=True, sort_keys=False), encoding="utf-8")
        else:
            out.write_text(to_fountain(spec), encoding="utf-8")
        print(f"WROTE {out} bytes={out.stat().st_size}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
