#!/usr/bin/env python3
"""E 盘构建盘门禁 —— 生效指引把 target / 产物 / 缓存默认指向 E 时告警（2026-11-12 起不再判红）。

**2026-11-12 05:51 复测：原判据已过期。** 同一台机器、同一块 E 盘（USB，JMicron）3 轮实测全部正常：
顺序读 64 MB **124.3 / 1535.3 / 1515.2 MB/s**；随机读 200×4 KB 的 p50 **0.373 / 0.007 / 0.006 ms**、
max 2.176 ms；写入 32 MB + fsync **314.8 / 321.0 / 299.4 MB/s**；回读 **1611.2 / 1510.2 / 1659.2 MB/s**；
根目录枚举 517 项 **0.5 ms**、目标目录 18 项 **2.2 ms**；**3 轮 0 错误码、0 超时**。
因此本门禁对 E 盘从「判红禁用」**降级为告警**：违规照旧逐条打印，但 exit 0（`--strict` 恢复判红）。
**默认构建盘仍为 D**；**C 盘全量构建由 `scripts/check-build-disk.py` 永久拒绝**，不受本降级影响。

背景（2026-11-10 实测，保留为历史证据）：E 盘（USB，JMicron）当时处于**硬件层读不返回**状态 ——
原始读 `4 MB @offset 0` 300 s 不返回（探测进程只能被杀），根目录枚举 1–7 s/次
（`E:\\.ollama` 7621 ms），而 `DriveInfo` 仍报 931.5 GB / 可用 2.54 GB。
`docs/agents/02-build-and-test.md` 里「统一 `CARGO_TARGET_DIR=E:\\cargo-target`」的
旧策略因此是错指引：照它执行会让每一次 cargo 构建挂死在锁上。该段已于 2026-11-10
改为 D 盘。本门禁负责「不许改回去」。

判据（三条，全部机器可判，无人工豁免）：
  R1 target_env_on_e  同一行同时出现 target 类环境变量与 `E:\\` / `E:/` 路径。
                      覆盖 `CARGO_TARGET_DIR`、`MARGUERITE_CARGO_TARGET_ROOT`、
                      `MARGUERITE_PACKAGE_TARGET`、`MARGUERITE_FULL_TARGET`。
  R2 policy_path_on_e 出现 E 盘上的产物/缓存/临时根：`E:\\agent-work`、`E:\\caches`、
                      `E:\\temp`（含正斜杠与 Git-Bash 的 `/e/...` 写法）。
  R3 drives_default_e `*.ps1` 里 `$Drives = @(...)` 的默认集合重新含 `E`。

范围（「生效指引」，即会被人/agent 照着做、照着跑的位置）：
  `AGENTS.md` / `README*.md` / `CONTRIBUTING*.md`、`docs/agents/**`、`docs/*.md`（仅顶层）、
  `scripts/**`、`installer/**`、仓库根级 `*.cmd|*.ps1|*.sh|*.bat`。
**刻意不含**两类历史证据：
  1. `docs/audit|docs/design|docs/research|docs/agent|docs/legacy` 与 `artifacts/` 整目录；
  2. `docs/*.md` 里带会话横幅 `> **Workspace:**` 的会话记录（`docs/` 顶层大量文件是历史会话
     转写，里面出现 `E:\\temp\\...` 是当时真实路径，属证据）。跳过清单会打印出来，不静默。
门禁只约束「以后怎么写」，不改历史记录。

退出码：0 = 全绿；1 = 有违规（逐条打印 file:line:rule）；2 = 无法验证（扫描面为 0 /
文件读不了）—— 绝不把「没扫到」冒充成「没问题」。

`--self-test` 在临时目录自证判据会咬人：坏 fixture 必须被抓、好 fixture 必须放行、
空目录必须 exit 2。
"""
from __future__ import annotations

import re
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SELF = Path(__file__).resolve()

TARGET_ENVS = (
    "CARGO_TARGET_DIR",
    "MARGUERITE_CARGO_TARGET_ROOT",
    "MARGUERITE_PACKAGE_TARGET",
    "MARGUERITE_FULL_TARGET",
)
TARGET_ENV_RE = re.compile("|".join(TARGET_ENVS))
E_ABS_RE = re.compile(r"(?<![A-Za-z0-9])E:[\\/]", re.IGNORECASE)
E_BASH_RE = re.compile(r"(?<![A-Za-z0-9])/e/[A-Za-z]", re.IGNORECASE)
POLICY_PATH_RE = re.compile(
    r"(E:[\\/](?:cargo-target|agent-work|caches|temp)(?![A-Za-z0-9_-])"
    r"|/e/(?:cargo-target|agent-work|caches|temp)(?![A-Za-z0-9_-]))",
    re.IGNORECASE,
)
DRIVES_DEFAULT_RE = re.compile(r"\$Drives\s*=\s*@\(([^)]*)\)")
DRIVE_E_RE = re.compile(r"""['"]E['"]""", re.IGNORECASE)
# 2026-11-12 05:51 复测通过 → E 盘违规只告警、不判红；--strict 恢复旧行为。
# 原始读数见模块 docstring；降级理由写在这里，避免以后有人以为「门禁坏了」。
E_DRIVE_STATUS = "warning"
E_RETEST = "2026-11-12T05:51+08:00 3 轮顺序/随机/写入 0 错误"
# `docs/` 顶层的会话转写都带这一行；手册/规范没有。用它把「记录」与「生效指引」分开。
RECORD_MARKER = re.compile(r"^\s*>\s*\*\*Workspace:\*\*", re.IGNORECASE)

ROOT_DOCS = ("AGENTS.md", "README.md", "README.zh-Hans.md", "CONTRIBUTING.md")
CODE_SUFFIXES = {".py", ".ps1", ".cmd", ".bat", ".sh", ".mjs", ".cjs"}
ROOT_CODE_SUFFIXES = {".cmd", ".ps1", ".sh", ".bat"}


def _reconfigure() -> None:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="replace")


def iter_targets(base: Path) -> list[Path]:
    """Enumerate the "effective guidance" surface under *base* (repo root or fixture root)."""
    out: list[Path] = []
    for name in ROOT_DOCS:
        path = base / name
        if path.is_file():
            out.append(path)
    top_docs = base / "docs"
    if top_docs.is_dir():
        for path in sorted(top_docs.glob("*.md")):
            out.append(path)
        agents = top_docs / "agents"
        if agents.is_dir():
            out.extend(sorted(agents.rglob("*.md")))
    for sub in ("scripts", "installer"):
        directory = base / sub
        if not directory.is_dir():
            continue
        for path in sorted(directory.rglob("*")):
            if path.is_file() and path.suffix.lower() in CODE_SUFFIXES:
                out.append(path)
    for path in sorted(base.glob("*")):
        if path.is_file() and path.suffix.lower() in ROOT_CODE_SUFFIXES:
            out.append(path)
    return [p for p in dict.fromkeys(out) if p.resolve() != SELF]


def scan(base: Path) -> tuple[list[str], int, list[str]]:
    """Return (violations, files_scanned, skipped_records). Unreadable file raises OSError."""
    violations: list[str] = []
    skipped: list[str] = []
    targets = iter_targets(base)
    scanned = 0
    for path in targets:
        try:
            text = path.read_text(encoding="utf-8", errors="replace")
        except OSError as exc:
            raise OSError(f"{path}: {exc}") from exc
        rel = path.relative_to(base).as_posix()
        head = text.splitlines()[:10]
        if path.parent == base / "docs" and any(RECORD_MARKER.match(line) for line in head):
            skipped.append(rel)
            continue
        scanned += 1
        for lineno, line in enumerate(text.splitlines(), 1):
            if TARGET_ENV_RE.search(line) and (E_ABS_RE.search(line) or E_BASH_RE.search(line)):
                violations.append(f"{rel}:{lineno}:R1 target_env_on_e: {line.strip()}")
                continue
            match = POLICY_PATH_RE.search(line)
            if match:
                violations.append(f"{rel}:{lineno}:R2 policy_path_on_e: {line.strip()}")
                continue
            if path.suffix.lower() == ".ps1":
                drives = DRIVES_DEFAULT_RE.search(line)
                if drives and DRIVE_E_RE.search(drives.group(1)):
                    violations.append(f"{rel}:{lineno}:R3 drives_default_e: {line.strip()}")
    return violations, scanned, skipped


def run_self_test() -> int:
    checks: list[tuple[str, bool]] = []
    with tempfile.TemporaryDirectory() as tmp:
        base = Path(tmp)
        (base / "scripts").mkdir()
        (base / "docs" / "agents").mkdir(parents=True)

        (base / "scripts" / "bad-target.ps1").write_text(
            "$env:CARGO_TARGET_DIR = 'E:\\cargo-target\\probe'\n", encoding="utf-8"
        )
        (base / "scripts" / "bad-drives.ps1").write_text(
            "[string[]]$Drives = @('C', 'D', 'E')\n", encoding="utf-8"
        )
        (base / "AGENTS.md").write_text(
            "任务产物写到 `E:\\agent-work\\<task-slug>\\`\n", encoding="utf-8"
        )
        (base / "docs" / "agents" / "02-clean.md").write_text(
            "缓存统一 `D:\\caches\\...`，构建用 `CARGO_TARGET_DIR=D:\\cargo-target`。\n",
            encoding="utf-8",
        )
        # 历史快照不在范围内：即使写了 E 盘旧策略也不许误判。
        (base / "docs" / "audit").mkdir()
        (base / "docs" / "audit" / "2026-11-01-old.md").write_text(
            "`CARGO_TARGET_DIR=E:\\cargo-target`\n", encoding="utf-8"
        )
        # 会话记录（带 Workspace 横幅）也不在范围内：那是当时的真实路径取证。
        (base / "docs" / "任务记录.md").write_text(
            "# 某次会话\n\n> **Workspace:** d:\\Downloads\\Marguerite\n\n"
            "落盘 `E:\\temp\\_evidence.md`\n",
            encoding="utf-8",
        )

        violations, scanned, skipped = scan(base)
        joined = "\n".join(violations)
        checks.append(("bad fixture: target env on E is caught", "bad-target.ps1" in joined))
        checks.append(("bad fixture: Drives default containing E is caught", "bad-drives.ps1" in joined))
        checks.append(("bad fixture: agent-work path on E is caught", "AGENTS.md" in joined))
        checks.append(("good fixture: D-drive guidance passes", "02-clean.md" not in joined))
        checks.append(("scope: historical docs/audit is not scanned", "2026-11-01-old.md" not in joined))
        checks.append(("scope: session record with Workspace banner is skipped",
                       any("任务记录.md" in rel for rel in skipped)))
        checks.append(("scope: that record is not reported as a violation", "任务记录.md" not in joined))
        checks.append(("all three rules fire (R1/R2/R3)", len(violations) == 3))
        checks.append(("scanned surface is non-empty", scanned >= 4))

    with tempfile.TemporaryDirectory() as tmp:
        empty, scanned, skipped = scan(Path(tmp))
        checks.append(("empty surface cannot pass (violations empty + count 0)", not empty and scanned == 0))

    failed = [name for name, ok in checks if not ok]
    for name, ok in checks:
        print(f"  [{'PASS' if ok else 'FAIL'}] {name}")
    if failed:
        print(f"[FAIL] self-test: {len(failed)} 条判据未成立：{failed}", file=sys.stderr)
        return 1
    print(f"[PASS] self-test: {len(checks)} 条判据全部成立（坏 fixture 红、好 fixture 绿、历史快照不误伤）")
    return 0


def main(argv: list[str]) -> int:
    _reconfigure()
    if "--self-test" in argv:
        return run_self_test()
    try:
        violations, scanned, skipped = scan(ROOT)
    except OSError as exc:
        print(f"[SKIP] not verified: 读不到受检文件：{exc}", file=sys.stderr)
        return 2
    print(f"SCANNED={scanned}")
    if skipped:
        print(f"SKIPPED_RECORDS={len(skipped)}（会话记录，历史证据不扫）：")
        for rel in skipped:
            print(f"  - {rel}")
    if scanned == 0:
        print("[FAIL] 扫描面为 0：没有任何生效指引文件参与对账", file=sys.stderr)
        return 2
    if violations:
        strict = "--strict" in argv
        blocking = strict or E_DRIVE_STATUS == "block"
        tag = "[FAIL]" if blocking else "[WARN]"
        for line in violations:
            print(f"  {tag} {line}")
        if blocking:
            print(
                f"\n[FAIL] {len(violations)} 处生效指引仍把构建盘/产物盘/缓存指向 E 盘。"
                "改为 D 盘（见 docs/agents/02b-build-and-disk.md）。",
                file=sys.stderr,
            )
            return 1
        print(
            f"\n[WARN] {len(violations)} 处生效指引仍把构建盘/产物盘/缓存指向 E 盘；"
            f"但 E 盘已于 {E_RETEST} 复测通过，原「硬件层读不返回」判据过期，故只告警、不判红。"
            "默认构建盘仍应为 D；C 盘全量构建由 check-build-disk.py 永久拒绝。"
            "--strict 可恢复判红。",
            file=sys.stderr,
        )
        return 0
    print(
        f"[PASS] {scanned} 个生效文件均未把 CARGO_TARGET_DIR / 产物 / 缓存默认指向 E 盘，"
        "disk-hygiene 的 -Drives 默认集合也不含 E"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
