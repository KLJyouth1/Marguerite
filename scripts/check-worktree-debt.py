#!/usr/bin/env python3
"""worktree 欠账棘轮（机器守，不是文档守）。

判据（三条同时成立才算一条欠账）：
  1. 该 worktree 的 HEAD 已并入 master（``git merge-base --is-ancestor HEAD master``）；
  2. 存在未提交改动（含未跟踪文件，``status --porcelain --untracked-files=all`` 非空）；
  3. 最老的未提交改动 mtime 距今超过 14 天。

为什么要它：50 份 worktree 带未提交改动，但没有任何机器判据。人工清单会过期，
「只改数字不改理由」也不会被拦。这里把判据、台账与棘轮都做成可执行契约：

  * 台账 ``scripts/worktree-debt-ledger.json`` 里的条目是 ``[PINNED]`` 基线：
    **不计入 PASS、不改变总 exit**，只在报告里逐条列出；
  * 基线之外**新增**任何一条欠账 → exit 1 并点名（这是棘轮唯一收紧的方向）；
  * 欠账减少时**必须从台账删除**该条（``[FIXED]`` 留在台账里同样 exit 1），
    不许只把 ``baseline.pinned`` 数字改小 —— ``pinned`` 必须等于条目数，否则 exit 2。

退出码：
  0 = 无新增、无残留（PINNED 条目存在也返回 0，它们不是 PASS，只是已知欠账）；
  1 = 基线外新增欠账，或台账里残留已修复条目（``[FIXED]``）；
  2 = 取证失败（git 不可用 / master 缺失 / 台账格式非法 / 判据被改松）；
  3 = 本机不适用（台账属于别的主机，或本机没有 linked worktree）——``[SKIP]``，
      不等于通过；verify.sh 据此走 skip_check，绝不记 PASS。

诚实边界：判据只看「HEAD 已并入 master + 未提交改动 mtime」。它答不了
「这份 worktree 还有没有人用」——句柄/进程归属需要 Sysinternals handle64 之类的
内核句柄表，本脚本不采集。所以 ``[PINNED]`` 永远不等于「可以删」。
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import time
from datetime import date, datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_LEDGER = ROOT / "scripts" / "worktree-debt-ledger.json"
MASTER_REF = "master"
MIN_AGE_DAYS = 14
PINNED_REASON = (
    "基线登记：只读清单实测 HEAD 已并入 master、存在未提交改动且最老改动超过 14 天；"
    "登记仅用于棘轮对账，不代表可以删除；是否可清理由人工判断，本次不清理、不移动任何文件"
)

EXIT_OK = 0
EXIT_RED = 1
EXIT_ERROR = 2
EXIT_NOT_APPLICABLE = 3

CHILD_ENV = dict(os.environ, GIT_OPTIONAL_LOCKS="0")

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")
# stderr 必须一起重配置：本脚本的「为什么红」全部经 `print(..., file=sys.stderr)` 输出，
# 只配 stdout 时 Windows 控制台按 cp936 落盘，父进程用 utf-8 读回来就是乱码。
# 后果不是「难看」而是**判据坏死**：`--self-test` 的负控 5/6 靠消息子串断言，
# 乱码让它们永远失配 → 自测常红 → 真出问题时没人再当回事。
if hasattr(sys.stderr, "reconfigure"):
    sys.stderr.reconfigure(encoding="utf-8")


class ProbeError(RuntimeError):
    """取证失败：不能把「读不到」当成「没有」。"""


def _run(cmd: list[str], cwd: Path | None = None, check: bool = True) -> subprocess.CompletedProcess:
    try:
        proc = subprocess.run(
            cmd,
            cwd=str(cwd) if cwd else None,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            env=CHILD_ENV,
        )
    except OSError as exc:  # git 不存在 / 无法执行
        raise ProbeError(f"无法执行 {' '.join(cmd)}: {exc}") from exc
    if check and proc.returncode != 0:
        raise ProbeError(
            f"命令失败 rc={proc.returncode}: {' '.join(cmd)}\n{proc.stderr.strip()}"
        )
    return proc


def git(wt: Path, *args: str, check: bool = True) -> subprocess.CompletedProcess:
    return _run(
        ["git", "--no-optional-locks", "-c", "core.quotepath=false", "-C", str(wt), *args],
        check=check,
    )


def norm(path: str) -> str:
    """路径比较口径：正反斜杠归一 + 大小写不敏感（Windows）。"""
    return str(path).replace("\\", "/").rstrip("/").casefold()


def unquote_c(value: str) -> str:
    """还原 porcelain 的 C 风格引号路径（quotepath=false 已关掉非 ASCII 转义）。"""
    if len(value) < 2 or not (value.startswith('"') and value.endswith('"')):
        return value
    body = value[1:-1]
    out: list[str] = []
    index = 0
    escapes = {"n": "\n", "t": "\t", "r": "\r", '"': '"', "\\": "\\"}
    while index < len(body):
        char = body[index]
        if char == "\\" and index + 1 < len(body):
            nxt = body[index + 1]
            if nxt in escapes:
                out.append(escapes[nxt])
                index += 2
                continue
            octal = re.match(r"[0-7]{3}", body[index + 1 : index + 4])
            if octal:
                out.append(chr(int(octal.group(0), 8)))
                index += 4
                continue
        out.append(char)
        index += 1
    return "".join(out)


def list_worktrees(repo: Path) -> list[dict]:
    """解析 ``git worktree list --porcelain``；第一块是主工作区。"""
    out = git(repo, "worktree", "list", "--porcelain").stdout
    blocks: list[dict] = []
    current: dict = {}
    for line in out.splitlines():
        if not line.strip():
            if current:
                blocks.append(current)
                current = {}
            continue
        key, _, value = line.partition(" ")
        if key == "worktree":
            current["path"] = value
        elif key == "HEAD":
            current["head"] = value
        elif key == "branch":
            current["branch"] = value.removeprefix("refs/heads/")
        elif key == "detached":
            current["detached"] = True
        elif key == "bare":
            current["bare"] = True
        elif key == "prunable":
            # porcelain 的 prunable 行可能带原因文本（`prunable gitdir file points to
            # non-existent location`），也可能只有裸键 —— 两者都要留痕，不能丢。
            current["prunable"] = value.strip() or "prunable"
    if current:
        blocks.append(current)
    if not blocks:
        raise ProbeError("git worktree list 返回空列表 —— 取证面为 0，不能当作没有欠账")
    for block in blocks:
        block.setdefault("branch", None)
        block.setdefault("detached", False)
        block.setdefault("prunable", None)
    return blocks


def parse_status(wt: Path) -> list[str]:
    """返回未提交改动的相对路径（含未跟踪文件，重命名取新路径）。"""
    out = git(wt, "status", "--porcelain=v1", "--untracked-files=all").stdout
    paths: list[str] = []
    for line in out.splitlines():
        if len(line) < 4:
            continue
        rest = line[3:]
        if " -> " in rest:
            rest = rest.split(" -> ", 1)[1]
        paths.append(unquote_c(rest))
    return paths


def index_path(wt: Path) -> Path | None:
    proc = git(wt, "rev-parse", "--git-dir", check=False)
    if proc.returncode != 0:
        return None
    gitdir = Path(proc.stdout.strip())
    if not gitdir.is_absolute():
        gitdir = wt / gitdir
    candidate = gitdir / "index"
    return candidate if candidate.is_file() else None


def oldest_change(wt: Path, paths: list[str]) -> tuple[float | None, int, str]:
    """返回 (最老 mtime, 可测量文件数, 来源)。删除类改动没有 mtime，跳过。"""
    oldest: float | None = None
    measurable = 0
    for rel in paths:
        target = wt / rel
        try:
            stat = target.stat()
        except (OSError, ValueError):
            continue
        measurable += 1
        if oldest is None or stat.st_mtime < oldest:
            oldest = stat.st_mtime
    if oldest is not None:
        return oldest, measurable, "file"
    # 只有删除类改动时退回 index mtime：宁可报「用 index 估的」，也不静默放行。
    idx = index_path(wt)
    if idx is not None:
        return idx.stat().st_mtime, 0, "index"
    return None, 0, "none"


def last_commit(wt: Path) -> str:
    proc = git(wt, "log", "-1", "--format=%h %ad %s", "--date=short", check=False)
    return proc.stdout.strip() if proc.returncode == 0 else ""


def probe(repo: Path) -> dict:
    """采集仓库事实；不做任何写操作。"""
    blocks = list_worktrees(repo)
    top = git(repo, "rev-parse", "--show-toplevel", check=False)
    main_path = top.stdout.strip() if top.returncode == 0 else blocks[0]["path"]
    if git(repo, "rev-parse", "--verify", f"{MASTER_REF}^{{commit}}", check=False).returncode != 0:
        raise ProbeError(f"master 引用不存在（{MASTER_REF}）—— 无法判定「已并入 master」")

    main_block = blocks[0]
    copies = blocks[1:]
    dirty_copies = 0
    items: list[dict] = []
    missing: list[dict] = []
    for block in copies:
        wt = Path(block["path"])
        if not wt.exists():
            # 目录已不存在的副本没有任何「未提交改动」可保护：它的改动随目录一起没了，
            # 棘轮无法挽回，所以不计入欠账是正确的。但**必须可见**（静默跳过 = 伪通过）：
            # 记进 missing 列表并显式报告，绝不对它发起任何必然失败的 git 调用
            # （status / log / merge-base 在 rc=128 时会让整档守卫崩掉）。
            missing.append(
                {
                    "path": wt.as_posix(),
                    "branch": block.get("branch") or "(detached)",
                    "detached": bool(block.get("detached")),
                    "prunable": block.get("prunable"),
                }
            )
            items.append(
                {
                    "path": wt.as_posix(),
                    "branch": block.get("branch") or "(detached)",
                    "detached": bool(block.get("detached")),
                    "uncommitted_files": 0,
                    "measurable_files": 0,
                    "oldest_mtime": "—",
                    "oldest_source": "none",
                    "age_days": 0.0,
                    "last_commit": "",
                    "merged_into_master": False,
                    "is_debt": False,
                    "missing": True,
                }
            )
            continue
        paths = parse_status(wt)
        if paths:
            dirty_copies += 1
        merged = git(wt, "merge-base", "--is-ancestor", "HEAD", MASTER_REF, check=False).returncode == 0
        oldest, measurable, source = oldest_change(wt, paths)
        age_days = 0.0
        oldest_text = "—"
        if oldest is not None:
            age_days = max(0.0, (time.time() - oldest) / 86400.0)
            oldest_text = datetime.fromtimestamp(oldest).strftime("%Y-%m-%d %H:%M")
        items.append(
            {
                "path": wt.as_posix(),
                "branch": block.get("branch") or "(detached)",
                "detached": bool(block.get("detached")),
                "uncommitted_files": len(paths),
                "measurable_files": measurable,
                "oldest_mtime": oldest_text,
                "oldest_source": source,
                "age_days": round(age_days, 1),
                "last_commit": last_commit(wt),
                "merged_into_master": merged,
                "is_debt": bool(paths) and merged and age_days > MIN_AGE_DAYS,
                "missing": False,
            }
        )
    return {
        "repo": repo.as_posix(),
        "main": {
            "path": str(main_path).replace("\\", "/"),
            "branch": main_block.get("branch") or "(detached)",
        },
        "copies": len(copies),
        "dirty_copies": dirty_copies,
        "items": items,
        "debt": [item for item in items if item["is_debt"]],
        "missing": missing,
    }


def load_ledger(path: Path) -> dict:
    if not path.is_file():
        raise ProbeError(f"台账不存在: {path} —— fail-closed，缺台账不得当作无欠账")
    try:
        data = json.loads(path.read_text(encoding="utf-8-sig"))
    except (OSError, json.JSONDecodeError) as exc:
        raise ProbeError(f"台账不是合法 JSON: {exc}") from exc
    if not isinstance(data, dict):
        raise ProbeError("台账必须是 JSON 对象")
    if data.get("schema") != 1:
        raise ProbeError(f"台账 schema 必须为 1，实际 {data.get('schema')!r}")
    criteria = data.get("criteria")
    if not isinstance(criteria, dict) or criteria.get("min_age_days") != MIN_AGE_DAYS:
        raise ProbeError(
            f"台账判据被改松：criteria.min_age_days 必须为 {MIN_AGE_DAYS:g}，"
            f"实际 {None if not isinstance(criteria, dict) else criteria.get('min_age_days')!r}"
        )
    entries = data.get("entries")
    baseline = data.get("baseline")
    if not isinstance(entries, list) or not isinstance(baseline, dict):
        raise ProbeError("台账必须含 entries 数组与 baseline 对象")
    pinned = baseline.get("pinned")
    if pinned != len(entries):
        raise ProbeError(
            f"baseline.pinned={pinned!r} 与条目数 {len(entries)} 不一致 —— "
            "不许只改数字不改理由/条目"
        )
    captured = baseline.get("captured_at")
    if not isinstance(captured, str) or not re.fullmatch(r"\d{4}-\d{2}-\d{2}", captured):
        raise ProbeError("baseline.captured_at 必须是 YYYY-MM-DD")
    seen: set[str] = set()
    for index, entry in enumerate(entries):
        if not isinstance(entry, dict):
            raise ProbeError(f"台账条目 #{index + 1} 必须是对象")
        missing = [
            key
            for key in ("path", "reason", "changedAt")
            if not isinstance(entry.get(key), str) or not entry[key].strip()
        ]
        if missing:
            raise ProbeError(f"台账条目 #{index + 1} 缺少必填字段: {', '.join(missing)}")
        if not re.fullmatch(r"\d{4}-\d{2}-\d{2}", entry["changedAt"]):
            raise ProbeError(f"台账条目 #{index + 1} 的 changedAt 必须是 YYYY-MM-DD")
        key = norm(entry["path"])
        if key in seen:
            raise ProbeError(f"台账重复条目: {entry['path']}")
        seen.add(key)
    return data


def format_item(tag: str, item: dict, extra: str = "") -> str:
    detached = "detached" if item.get("detached") else (item.get("branch") or "?")
    print(
        f"  [{tag}] age={item.get('age_days', 0):>5.1f}d files={item.get('uncommitted_files', 0):>4} "
        f"branch={detached} oldest={item.get('oldest_mtime', '—')} "
        f"last={item.get('last_commit', '—')} {extra}".rstrip()
    )
    print(f"          {item['path']}")


def evaluate(repo: Path, ledger_path: Path) -> int:
    ledger = load_ledger(ledger_path)
    machine = ledger.get("machine")
    host = socket.gethostname()
    if isinstance(machine, str) and machine.strip() and machine.casefold() != host.casefold():
        print(f"[SKIP] 台账属于主机 {machine}，本机 {host} 不参与棘轮（[SKIP] 不等于通过）")
        return EXIT_NOT_APPLICABLE
    state = probe(repo)
    pinned_by_path = {norm(entry["path"]): entry for entry in ledger["entries"]}
    debt_by_path = {norm(item["path"]): item for item in state["debt"]}

    print(
        f"WORKTREES copies={state['copies']} dirty={state['dirty_copies']} "
        f"repo={state['repo']}"
    )
    print(f"MAIN {state['main']['path']} branch={state['main']['branch']}")
    # 目录已不存在的残留注册：它们的未提交改动已经随目录丢失，棘轮无法挽回，
    # 所以不计入欠账（is_debt=False）；但必须显式可见 —— 静默跳过等于伪通过。
    missing_list = state["missing"]
    print(f"MISSING_WORKTREES={len(missing_list)}")
    for entry in missing_list:
        reason = entry.get("prunable") or "目录不存在"
        print(f"  [MISSING] {entry['path']}  (prunable: {reason})")
    if missing_list:
        print(
            "  建议：这些注册的目录已不存在（残留注册，非代码缺陷）；"
            "确认无人需要后由人工执行 `git worktree prune` 清理 —— 本守卫只报告，不代为清理"
        )
    if state["copies"] == 0:
        print("[SKIP] 本机没有 linked worktree，欠账棘轮不适用（[SKIP] 不等于通过）")
        return EXIT_NOT_APPLICABLE
    print(
        "DEBT criteria=merged-into-master && uncommitted && oldest>"
        f"{MIN_AGE_DAYS:g}d total={len(debt_by_path)} pinned={len(pinned_by_path)} "
        f"new={len(set(debt_by_path) - set(pinned_by_path))} "
        f"fixed={len(set(pinned_by_path) - set(debt_by_path))}"
    )

    for key in debt_by_path:
        if key in pinned_by_path:
            format_item("PINNED", debt_by_path[key], "(已知欠账，不计 PASS、不改变 exit)")

    # 让「还没到 14 天」的脏副本也每次可见：它们跨过阈值后会变成 [NEW]，
    # 这不是隐藏数字，而是提前把下一批欠账的数量与最老年龄摆在报告里。
    watch = [
        item
        for item in state["items"]
        if item["uncommitted_files"] and item["merged_into_master"] and not item["is_debt"]
    ]
    if watch:
        oldest_watch = max(watch, key=lambda item: item["age_days"])
        print(
            f"WATCH merged-dirty-but-under-{MIN_AGE_DAYS:g}d={len(watch)} "
            f"oldest={oldest_watch['age_days']:.1f}d （跨过阈值后会变成 [NEW]）"
        )

    new_keys = [key for key in debt_by_path if key not in pinned_by_path]
    fixed_keys = [key for key in pinned_by_path if key not in debt_by_path]
    for key in new_keys:
        format_item("NEW", debt_by_path[key], "(基线外新增欠账)")
    for key in fixed_keys:
        missing = dict(pinned_by_path[key])
        missing.setdefault("age_days", 0)
        missing.setdefault("uncommitted_files", 0)
        stale = next(
            (item for item in state["items"] if norm(item["path"]) == key),
            None,
        )
        if stale is not None and stale.get("missing"):
            reason = "目录已不存在（残留 worktree 注册，未提交改动已随之丢失）"
        elif stale is not None and not stale["is_debt"]:
            reason = "已不满足判据"
        else:
            reason = "路径已不存在（worktree 已被移除？）"
        format_item("FIXED", missing, f"({reason}；必须从台账删除该条，不许只改 pinned 数字)")

    if new_keys:
        print("[FAIL] 基线外新增 worktree 欠账 —— 先处理，或把新条目连同 reason/changedAt 登记进台账")
        return EXIT_RED
    if fixed_keys:
        print("[FAIL] 台账残留已修复条目 —— 欠账减少必须从台账删除该条（[FIXED] 不得留在台账）")
        return EXIT_RED
    if pinned_by_path:
        print(
            f"[OK] 无新增欠账；{len(pinned_by_path)} 条 [PINNED] 为基线已知欠账，"
            "不计入 PASS、不改变 exit"
        )
    else:
        print("[OK] 无欠账，台账为空")
    return EXIT_OK


def emit_ledger(repo: Path, ledger_path: Path) -> int:
    state = probe(repo)
    entries = []
    for item in state["debt"]:
        entries.append(
            {
                "path": item["path"],
                "branch": item["branch"],
                "detached": item["detached"],
                "uncommitted_files": item["uncommitted_files"],
                "oldest_mtime": item["oldest_mtime"],
                "age_days": item["age_days"],
                "last_commit": item["last_commit"],
                "reason": PINNED_REASON,
                "changedAt": date.today().isoformat(),
            }
        )
    payload = {
        "schema": 1,
        "policy": (
            "worktree 欠账棘轮台账。[PINNED] 是已知欠账基线：不计 PASS、不改变 exit；"
            "基线之外新增即 exit 1；欠账减少必须删除对应条目（[FIXED] 留在台账同样 exit 1）；"
            "baseline.pinned 必须等于 entries 长度。判据：HEAD 已并入 master + 存在未提交改动 + "
            "最老未提交改动 mtime > 14 天。"
        ),
        "machine": socket.gethostname(),
        "criteria": {
            "merged_into": MASTER_REF,
            "require_uncommitted": True,
            "min_age_days": MIN_AGE_DAYS,
        },
        "baseline": {
            "pinned": len(entries),
            "captured_at": date.today().isoformat(),
            "observed": {
                "copies": state["copies"],
                "dirty_copies": state["dirty_copies"],
                "debt": len(entries),
            },
            "note": (
                "本台账绑定采集主机；换机器时主机名不符会显式 SKIP（exit 3），不冒充通过。"
                "observed 只是采集时的读数：副本数与脏副本数不等于欠账数 —— "
                "只有「已并入 master + 有未提交改动 + 最老改动 >14 天」三条同时成立才登记。"
            ),
        },
        "entries": entries,
    }
    ledger_path.write_text(
        json.dumps(payload, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    print(
        f"WORKTREES copies={state['copies']} dirty={state['dirty_copies']} "
        f"repo={state['repo']}"
    )
    print(f"LEDGER wrote {ledger_path} entries={len(entries)} pinned={len(entries)}")
    return EXIT_OK


def applicable(repo: Path, ledger_path: Path) -> int:
    if not ledger_path.is_file():
        return EXIT_OK  # 台账缺失由正式运行 fail-closed 报错，不在探测阶段吞掉
    try:
        data = json.loads(ledger_path.read_text(encoding="utf-8-sig"))
    except (OSError, json.JSONDecodeError):
        return EXIT_OK  # 同上：让正式运行报具体错误
    machine = data.get("machine") if isinstance(data, dict) else None
    host = socket.gethostname()
    if isinstance(machine, str) and machine.strip() and machine.casefold() != host.casefold():
        print(f"[SKIP] 台账属于主机 {machine}，本机 {host} 不参与棘轮")
        return EXIT_NOT_APPLICABLE
    try:
        blocks = list_worktrees(repo)
    except ProbeError as exc:
        print(f"[ERROR] {exc}")
        return EXIT_ERROR
    if len(blocks) <= 1:
        print(f"[SKIP] 本机没有 linked worktree（只有主工作区 {blocks[0]['path']}），欠账棘轮不适用")
        return EXIT_NOT_APPLICABLE
    return EXIT_OK


# ---------------------------------------------------------------------------
# 负控：证明判据会咬人，也证明它不会把所有 worktree 一律判红
# ---------------------------------------------------------------------------
def _selftest_git(repo: Path, *args: str) -> subprocess.CompletedProcess:
    return _run(["git", "-C", str(repo), *args])


def _commit_all(repo: Path, message: str) -> None:
    _selftest_git(repo, "add", "-A")
    _selftest_git(
        repo,
        "-c",
        "user.name=selftest",
        "-c",
        "user.email=selftest@example.invalid",
        "commit",
        "-m",
        message,
    )


def _age_file(path: Path, days: float) -> None:
    path.write_text(path.read_text(encoding="utf-8") + f"\ndirty {time.time()}\n", encoding="utf-8")
    stamp = time.time() - days * 86400.0
    os.utime(path, (stamp, stamp))


def _run_checker(repo: Path, ledger: Path, *extra: str) -> tuple[int, str]:
    proc = _run(
        [
            sys.executable,
            str(Path(__file__).resolve()),
            "--repo",
            str(repo),
            "--ledger",
            str(ledger),
            *extra,
        ],
        check=False,
    )
    return proc.returncode, proc.stdout + proc.stderr


def _write_fixture_ledger(path: Path, entries: list[dict]) -> None:
    payload = {
        "schema": 1,
        "machine": socket.gethostname(),
        "criteria": {
            "merged_into": MASTER_REF,
            "require_uncommitted": True,
            "min_age_days": MIN_AGE_DAYS,
        },
        "baseline": {
            "pinned": len(entries),
            "captured_at": date.today().isoformat(),
        },
        "entries": entries,
    }
    path.write_text(json.dumps(payload, ensure_ascii=False, indent=2), encoding="utf-8")


def _fixture_entry(item_path: Path, age_days: float) -> dict:
    return {
        "path": item_path.as_posix(),
        "branch": "(detached)",
        "detached": True,
        "uncommitted_files": 1,
        "oldest_mtime": datetime.now().strftime("%Y-%m-%d %H:%M"),
        "age_days": age_days,
        "last_commit": "selftest",
        "reason": "selftest fixture",
        "changedAt": date.today().isoformat(),
    }


def self_test() -> int:
    checks: list[tuple[str, bool, str]] = []

    def record(name: str, ok: bool, detail: str = "") -> None:
        checks.append((name, ok, detail))
        print(f"[SELFTEST] {'ok  ' if ok else 'FAIL'} {name}" + (f"  ({detail})" if detail else ""))

    with tempfile.TemporaryDirectory(prefix="wtdebt-selftest-") as tmp:
        tmp_dir = Path(tmp)
        repo = tmp_dir / "repo"
        repo.mkdir()
        init = _run(["git", "init", "-b", MASTER_REF, str(repo)], check=False)
        if init.returncode != 0:
            _run(["git", "init", str(repo)])
            _selftest_git(repo, "checkout", "-b", MASTER_REF)
        (repo / "README.md").write_text("seed\n", encoding="utf-8")
        _commit_all(repo, "seed")

        def add_worktree(name: str, branch: str | None) -> Path:
            target = tmp_dir / name
            args = ["worktree", "add"]
            if branch is None:
                args += ["--detach", str(target), MASTER_REF]
            else:
                args += ["-b", branch, str(target)]
            _selftest_git(repo, *args)
            return target

        dirty_old = add_worktree("wt-dirty-old", "fixture/dirty-old")
        _age_file(dirty_old / "README.md", 20)
        clean = add_worktree("wt-clean", "fixture/clean")
        dirty_young = add_worktree("wt-dirty-young", "fixture/dirty-young")
        _age_file(dirty_young / "README.md", 2)
        detached_old = add_worktree("wt-detached-old", None)
        _age_file(detached_old / "README.md", 20)
        unmerged = add_worktree("wt-unmerged", "fixture/unmerged")
        (unmerged / "committed.txt").write_text("advanced\n", encoding="utf-8")
        _commit_all(unmerged, "advance unmerged branch")
        _age_file(unmerged / "committed.txt", 20)

        ledger = tmp_dir / "ledger.json"

        # 负控 1：基线为空 → 20 天前的未提交改动必须 exit 1 且点名该路径。
        _write_fixture_ledger(ledger, [])
        rc, out = _run_checker(repo, ledger)
        record(
            "负控1 新增欠账真红并点名",
            rc == EXIT_RED and "[NEW]" in out and "wt-dirty-old" in out,
            f"rc={rc}",
        )
        record(
            "负控1 只点名欠账，不点名干净/年轻/未合并副本",
            "wt-clean" not in out and "wt-dirty-young" not in out and "wt-unmerged" not in out,
            "clean/young/unmerged 未出现在 NEW",
        )
        record(
            "副本/脏数量进入报告",
            "WORKTREES copies=5 dirty=4" in out,
            "copies=5 dirty=4",
        )
        record(
            "detached 且满 14 天的未提交改动同样判欠账",
            "wt-detached-old" in out and "[NEW]" in out,
            "detached 已覆盖",
        )

        # 负控 2：把两条已知欠账（分支 + detached）登记进台账 → 必须 exit 0
        # （PINNED 不计 PASS、不改变 exit）。
        pinned_entry = _fixture_entry(dirty_old, 20)
        pinned_entry2 = _fixture_entry(detached_old, 20)
        _write_fixture_ledger(ledger, [pinned_entry, pinned_entry2])
        rc, out = _run_checker(repo, ledger)
        record(
            "负控2 PINNED 存在时 exit 0",
            rc == EXIT_OK and "[PINNED]" in out,
            f"rc={rc}",
        )
        record(
            "PINNED 不冒充 PASS",
            "不计入 PASS" in out and "不计 PASS" in out,
            "报告明确标注",
        )

        # 负控 3：再新增一条 → 只点名新条目，PINNED 仍不改变 exit 归属。
        dirty_old2 = add_worktree("wt-dirty-old2", "fixture/dirty-old2")
        _age_file(dirty_old2 / "README.md", 20)
        rc, out = _run_checker(repo, ledger)
        new_section = out.split("[NEW]", 1)[1] if "[NEW]" in out else ""
        record(
            "负控3 基线外新增 → exit 1",
            rc == EXIT_RED and "wt-dirty-old2" in out,
            f"rc={rc}",
        )
        record(
            "负控3 只点名新增那一条",
            # 行级匹配：wt-dirty-old2 的路径里包含 wt-dirty-old，不能用子串判断。
            "wt-dirty-old2" in new_section and "wt-dirty-old\n" not in new_section,
            "PINNED 未被误报为 NEW",
        )

        # 负控 4：台账残留已修复条目 → exit 1，并要求移出台账（不许只改数字）。
        # dirty_old2 也登记为 PINNED，让这一条只可能因 [FIXED] 而红。
        _write_fixture_ledger(
            ledger,
            [
                pinned_entry,
                pinned_entry2,
                _fixture_entry(dirty_old2, 20),
                _fixture_entry(clean, 0),
            ],
        )
        rc, out = _run_checker(repo, ledger)
        record(
            "负控4 [FIXED] 残留台账 → exit 1",
            rc == EXIT_RED and "[FIXED]" in out and "必须从台账删除" in out,
            f"rc={rc}",
        )

        # 负控 5：只改 pinned 数字不改条目 → exit 2（台账自相矛盾）。
        payload = json.loads(ledger.read_text(encoding="utf-8"))
        payload["baseline"]["pinned"] = 99
        ledger.write_text(json.dumps(payload, ensure_ascii=False), encoding="utf-8")
        rc, out = _run_checker(repo, ledger)
        record(
            "负控5 pinned 与条目数不符 → exit 2",
            rc == EXIT_ERROR and "不许只改数字" in out,
            f"rc={rc}",
        )

        # 负控 6：判据被改松（min_age_days 改成 0）→ exit 2。
        _write_fixture_ledger(ledger, [])
        payload = json.loads(ledger.read_text(encoding="utf-8"))
        payload["criteria"]["min_age_days"] = 0
        ledger.write_text(json.dumps(payload, ensure_ascii=False), encoding="utf-8")
        rc, out = _run_checker(repo, ledger)
        record(
            "负控6 判据被改松 → exit 2",
            rc == EXIT_ERROR and "判据被改松" in out,
            f"rc={rc}",
        )

        # 负控 7：worktree 目录被删除（残留注册）→ 必须归为 missing、**不判红**、
        # 且输出里出现 MISSING_WORKTREES。理由：目录已不存在的副本没有「未提交改动」
        # 可保护，棘轮无法挽回，不计入欠账是正确的；但静默跳过等于伪通过，必须可见。
        gone = add_worktree("wt-gone", "fixture/gone")
        _age_file(gone / "README.md", 20)
        shutil.rmtree(gone)
        # 台账登记现有两条欠账，让本条只可能因 missing 而变化（其余红因已被 PINNED 吸收）。
        _write_fixture_ledger(
            ledger,
            [pinned_entry, pinned_entry2, _fixture_entry(dirty_old2, 20)],
        )
        rc, out = _run_checker(repo, ledger)
        record(
            "负控7 目录已删除的 worktree 归为 missing 且不判红",
            rc == EXIT_OK and "MISSING_WORKTREES=1" in out and "wt-gone" in out,
            f"rc={rc}",
        )
        record(
            "负控7 missing 显式可见并给出 prune 建议",
            "[MISSING]" in out and "git worktree prune" in out and "[FAIL]" not in out,
            "missing 可见且未判红",
        )
        record(
            "负控7 missing 不计入 dirty/欠账",
            # 注意：WATCH 提示行本身就含字面量「[NEW]」，不能用裸子串判「无新增」。
            "WORKTREES copies=7 dirty=5" in out
            and "基线外新增欠账" not in out
            and "必须从台账删除" not in out,
            "copies=7 dirty=5（missing 不进 dirty、不进 debt）",
        )
        # --json 也要带上 missing，且 missing 条目 is_debt 恒为 False。
        rc_json, out_json = _run_checker(repo, ledger, "--json")
        try:
            payload_json = json.loads(out_json)
        except json.JSONDecodeError:
            payload_json = {}
        missing_json = payload_json.get("missing") or []
        gone_item = next(
            (item for item in payload_json.get("items", []) if "wt-gone" in item["path"]),
            None,
        )
        record(
            "负控7 --json 带上 missing 且不判欠账",
            rc_json == EXIT_OK
            and len(missing_json) == 1
            and "wt-gone" in missing_json[0]["path"]
            and gone_item is not None
            and gone_item["missing"] is True
            and gone_item["is_debt"] is False,
            f"rc={rc_json}",
        )

    failed = [name for name, ok, _ in checks if not ok]
    print(f"[SELFTEST] summary checks={len(checks)} failed={len(failed)}")
    if failed:
        for name in failed:
            print(f"[SELFTEST][FAIL] {name}")
        return EXIT_RED
    return EXIT_OK


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description="worktree 欠账棘轮")
    parser.add_argument("--repo", default=None, help="仓库根（默认本脚本所在仓库）")
    parser.add_argument("--ledger", default=None, help="台账路径（默认 scripts/worktree-debt-ledger.json）")
    parser.add_argument("--emit-ledger", action="store_true", help="按当前欠账重写台账（人工确认后使用）")
    parser.add_argument("--applicable", action="store_true", help="只探测本机是否适用（exit 3 = 不适用）")
    parser.add_argument("--self-test", action="store_true", help="负控：证明判据会咬人且不误伤")
    parser.add_argument("--json", action="store_true", help="只输出采集事实（含 missing），不做判定")
    args = parser.parse_args(argv)

    if args.self_test:
        return self_test()
    repo = Path(args.repo).resolve() if args.repo else ROOT
    ledger_path = Path(args.ledger).resolve() if args.ledger else DEFAULT_LEDGER
    try:
        if args.json:
            print(json.dumps(probe(repo), ensure_ascii=False, indent=2))
            return EXIT_OK
        if args.applicable:
            return applicable(repo, ledger_path)
        if args.emit_ledger:
            return emit_ledger(repo, ledger_path)
        return evaluate(repo, ledger_path)
    except ProbeError as exc:
        print(f"[ERROR] {exc}", file=sys.stderr)
        return EXIT_ERROR


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
