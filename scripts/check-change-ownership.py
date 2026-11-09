#!/usr/bin/env python3
"""改动归属标记校验（本轮每个文件必须标「本路修复 / 他人改动未动 / 已读无问题」）。

**为什么要这个检查**：`docs/audit/2026-11-06-manual-sweep-gateway-tui.md` 起，汇报要求
逐文件标归属，但那段是自由文本，没有任何机器校验 —— 忘标、标错、把「我改的」写成
「他人改动」都不会被拦，规则事实上不存在。这里把归属表变成可执行契约。

**判据**（`scripts/change-ownership.json` + 真实工作区）：
  - 表头 schema：`schema` / `base_ref` / `scope` / `files` 字段齐全，标签只允许三种；
  - 每条路径必须真实存在，且落在 `scope` 声明范围内，不允许重复；
  - `本路修复` ⇒ 必须在 `git diff <base_ref>` 或未跟踪集合里，且必须写证据；
  - `已读无问题` ⇒ 必须**不**在改动集合里（说只读却改了 = 撒谎）；
  - `他人改动未动` ⇒ 必须在改动集合里（说明确有他人改动）。

⚠️ 诚实边界：**「是否漏标某个文件」机械上不可判定** —— 工作区同时有多个会话的未提交改动
（本仓实测 1000+ 文件），git 无法区分「谁改的」。本检查保证的是「**标注与现实一致**」，
不是「穷尽」。所以它拦得住撒谎与错标，拦不住故意漏标；漏标仍需人工评审兜底。

退出码：0 = 全部一致（含「工作区干净、无需清单」）；1 = 有违规（逐条打印）；2 = 清单缺失但工作区有改动 / 无法取证。

⚠️ 本清单是**每轮工作区产物，不纳入版本控制**：它断言的是「相对 base_ref 的未提交改动」，
一旦被提交，这些改动就进了 base_ref，清单自己必然变成假的（`本路修复` 找不到 diff）。
所以干净 clone 里没有它是正常状态 —— 此时工作区无改动，本检查直接判 PASS；
有改动却没有清单，才判 exit 2（fail-closed）。
"""

from __future__ import annotations

import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MANIFEST = ROOT / "scripts" / "change-ownership.json"
LABELS = ("本路修复", "他人改动未动", "已读无问题")


def git(*args: str) -> str:
    completed = subprocess.run(
        ["git", "-c", "core.quotepath=false", *args],
        cwd=str(ROOT),
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    if completed.returncode != 0:
        raise RuntimeError(completed.stderr.strip() or f"git {' '.join(args)} 失败")
    return completed.stdout


def changed_files(base_ref: str) -> set[str]:
    tracked = [line.strip() for line in git("diff", "--name-only", base_ref).splitlines() if line.strip()]
    untracked = [
        line.strip()
        for line in git("ls-files", "--others", "--exclude-standard").splitlines()
        if line.strip()
    ]
    return {path.replace("\\", "/") for path in tracked + untracked}


def main() -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    if not MANIFEST.is_file():
        # 清单是每轮工作区产物（见模块说明）。干净 clone 里没有清单是正常的：
        # 没有改动就没有归属要声明；此时判 PASS 而不是 exit 2，否则内测包的
        # 干净机验证会被一个「本就不该提交」的文件卡死。
        try:
            dirty = changed_files("HEAD")
        except RuntimeError as exc:
            print(f"[FAIL] 无归属清单，且无法用 git 判定工作区是否有改动：{exc}")
            return 2
        if not dirty:
            print(
                "[PASS] 改动归属标记：工作区相对 HEAD 无改动，本轮无需归属清单"
                "（scripts/change-ownership.json 是每轮工作区产物，不随仓库提交）"
            )
            return 0
        print(f"[FAIL] 缺本轮归属清单：scripts/change-ownership.json（工作区有 {len(dirty)} 个改动文件）")
        print("       每一轮改动都要在该文件里逐条登记「本路修复 / 他人改动未动 / 已读无问题」。")
        for path in sorted(dirty)[:10]:
            print(f"  - {path}")
        if len(dirty) > 10:
            print(f"  ... 另有 {len(dirty) - 10} 个改动文件")
        return 2
    try:
        data = json.loads(MANIFEST.read_text(encoding="utf-8-sig"))
    except (OSError, json.JSONDecodeError) as exc:
        print(f"[FAIL] 归属清单无法解析：{exc}")
        return 2

    errors: list[str] = []
    if data.get("schema") != 1:
        errors.append(f"schema 必须是 1，实际 {data.get('schema')!r}")
    base_ref = str(data.get("base_ref") or "").strip()
    if not base_ref:
        errors.append("base_ref 不能为空")
    scope = data.get("scope")
    if not isinstance(scope, list) or not scope:
        errors.append("scope 必须是非空数组（本轮声明允许改动的路径前缀）")
        scope = []
    files = data.get("files")
    if not isinstance(files, list) or not files:
        errors.append("files 必须是非空数组")
        files = []

    changed: set[str] = set()
    if base_ref and not errors:
        try:
            git("rev-parse", "--verify", f"{base_ref}^{{commit}}")
            changed = changed_files(base_ref)
        except RuntimeError as exc:
            errors.append(f"base_ref {base_ref!r} 无法解析或 diff 失败：{exc}")

    seen: set[str] = set()
    stats = {label: 0 for label in LABELS}
    for index, entry in enumerate(files, 1):
        if not isinstance(entry, dict):
            errors.append(f"files[{index}] 不是对象")
            continue
        path = str(entry.get("path") or "").replace("\\", "/").strip()
        label = str(entry.get("ownership") or "").strip()
        evidence = str(entry.get("evidence") or "").strip()
        where = path or f"files[{index}]"
        if not path:
            errors.append(f"files[{index}] 缺 path")
            continue
        if path in seen:
            errors.append(f"{where}: 重复登记")
            continue
        seen.add(path)
        if label not in LABELS:
            errors.append(f"{where}: 归属 {label!r} 不在 {list(LABELS)} 内")
            continue
        stats[label] += 1
        if not (ROOT / path).exists():
            errors.append(f"{where}: 文件不存在（归属 {label}）")
            continue
        if scope and not any(path == prefix or path.startswith(prefix.rstrip("/") + "/") for prefix in scope):
            errors.append(f"{where}: 不在本轮 scope {scope} 内")
        if label == "本路修复":
            if not evidence:
                errors.append(f"{where}: 标了「本路修复」但没写 evidence")
            if base_ref and path not in changed:
                errors.append(f"{where}: 标了「本路修复」但相对 {base_ref} 没有改动（标错或文件未落盘）")
        elif label == "已读无问题":
            if base_ref and path in changed:
                errors.append(f"{where}: 标了「已读无问题」但文件确实有改动（说只读却改了）")
        elif label == "他人改动未动" and base_ref and path not in changed:
            errors.append(f"{where}: 标了「他人改动未动」但文件没有改动，应改标「已读无问题」")

    total = len(files)
    if errors:
        print(f"[FAIL] 改动归属标记：{len(errors)} 处违规（共登记 {total} 个文件）")
        for item in errors[:60]:
            print(f"  - {item}")
        if len(errors) > 60:
            print(f"  ... 另有 {len(errors) - 60} 处")
        print("      清单：scripts/change-ownership.json；口径见 docs/agents/05-contributing-workflow.md")
        return 1

    print(
        "[PASS] 改动归属标记："
        f"{total} 个文件全部标注且与现实一致（"
        + " / ".join(f"{label} {count}" for label, count in stats.items())
        + f"；base_ref={base_ref}）"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
