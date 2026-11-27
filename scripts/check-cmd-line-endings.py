#!/usr/bin/env python3
"""批处理行尾门禁 —— `.cmd` / `.bat` 出现裸 LF 即判红（报 `文件:行`）。

为什么需要这道闸（2026-11-10 实测，打包链 fail-open）：
  `scripts/package_full.cmd` 的 Step 5b-3（MCP 就绪诚实性门禁）有 14 行以裸 LF 结尾。
  cmd.exe 按 CRLF 切分批处理；裸 LF 不按行切分，于是整段 `REM ... but the packaging
  path` 被当成命令执行（日志里出现 `'red'/'list'/'stead'/'sty' is not recognized`），
  门禁根本没跑，紧随其后的 `exit /b 1` 也没有执行 —— 结果是**门禁自己在格式层被注释掉**，
  而且打包照样 exit 0。这就是本脚本存在的理由：它判的正是「门禁被静默取消」这件事。

  既有的 `check-batch-parse.py` 抓不到这一类：它在 dry-run 前把文本按 `splitlines()`
  拆开再用 `"\\n".join()` 拼回去、随后 `replace("\\n", "\\r\\n")` 写临时文件
  （见 `scripts/check-batch-parse.py:73,90`），等于先把缺陷抹平再交给 cmd 解析。
  所以本门禁只判字节，不判解析结果；两者互补，谁都不替代谁。

判据（三条，全部机器可判，无人工豁免）：
  R1 bare_lf  出现不跟 CR 的 LF —— 逐个报 `文件:行`（行号按逻辑行计，CR 与 LF 都算换行）。
  R2 lone_cr  出现不跟 LF 的 CR。
  R3 bom      文件以 UTF-8 BOM 开头：cmd.exe 把 BOM 当成第一行命令的一部分，
              `@echo off` 变成 `<BOM>@echo off` 并打印错误。

范围：仓库根级 + `scripts/` + `installer/` + `gui/src-tauri/resources/scripts/` 下所有
`.cmd`/`.bat`。**扫文件系统而不是 git index** —— 双击入口 `scripts/launch/启动.bat`
与打包时生成的 `resources/scripts` 副本都不在索引里，但都会被 cmd.exe 执行。
刻意跳过 `third_party/`、`_archive/`、`.tmp/`、`artifacts/`、`qa-unzip-*/`（包体检出的临时解压树，
不是源码，也不保留为发布真源）、`node_modules/`、`.venv/`、`dist/`、`target/`、
`resources/python/`（随包 CPython 自带的上游 .bat）。跳过清单每轮
打印，不静默；被跳过的目录里若仍有裸 LF，也会打印计数作为可见的存量。

退出码：0 = 全绿；1 = 有违规；2 = 无法验证（扫描面为 0 / 文件读不了）。
`--self-test` 用临时夹具自证：裸 LF 被抓并点名行号、BOM 被抓、混合被抓、纯 CRLF 放行、
vendor 目录不被扫、空目录 exit 2。
`--fix` 就地把裸 LF / 裸 CR 归一化为 CRLF（BOM 不自动删，只报）。
`--list` 打印每个受检文件的行尾形态（盘点用，不改变退出码判定）。
"""

from __future__ import annotations

import os
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SELF = Path(__file__).resolve()

# 这些目录里的 .cmd/.bat 不归本仓管：第三方上游产物、归档、临时证据、包体运行时。
SKIP_DIR_NAMES = {
    "node_modules", ".git", ".venv", "venv", "__pycache__", "dist", "target",
    # .upgrade-backup/ 是应用自升级时写的历史快照（upgrade-<ISO>-<pid>-<n>/），
    # 里面是**上一版**的 scripts 副本，用裸 LF。它不是源码、不会被 cmd.exe 执行、
    # 也不该被本门禁修（改了等于伪造历史备份）。2026-11-14 实测：不跳过时它让
    # package_full.cmd 的 Step 0c 直接 FAIL，整个打包在 14 秒内退出。
    ".upgrade-backup",
    # 同一类历史快照的第二个落点：应用在以 `./.preview` 为配置目录启动时，
    # 把升级前的 data/resources 写在 `.preview/.marguerite-upgrade-backups/`。
    # 2026-11-15 实测：不跳过时 Step 0c 直接 FAIL（里面是旧版 `package_full.cmd`
    # 的裸 LF 副本），打包连 14 秒的清理步骤都进不去。判据同 `.upgrade-backup`：
    # 它是历史证据，不是源码，改它等于伪造备份。
    ".marguerite-upgrade-backups",
}
SKIP_REL_PREFIXES = (
    "third_party/",
    "_archive/",
    ".tmp/",
    "artifacts/",
    "gui/src-tauri/resources/python/",
)

BOM = b"\xef\xbb\xbf"


def _reconfigure() -> None:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="replace")


def is_skipped(rel: str) -> bool:
    if rel.startswith("qa-unzip-"):
        return True
    return any(rel.startswith(prefix) for prefix in SKIP_REL_PREFIXES)


def iter_batch_files(base: Path, include_skipped: bool = False) -> tuple[list[Path], list[str]]:
    """Return (in_scope_files, skipped_rel_dirs_that_hold_batch_files)."""
    keep: list[Path] = []
    skipped: list[str] = []
    for dirpath, dirnames, filenames in os.walk(base):
        rel_dir = Path(dirpath).relative_to(base).as_posix()
        rel_dir = "" if rel_dir == "." else rel_dir + "/"
        dirnames[:] = sorted(d for d in dirnames if d not in SKIP_DIR_NAMES)
        for name in sorted(filenames):
            if not name.lower().endswith((".cmd", ".bat")):
                continue
            rel = (rel_dir + name)
            if is_skipped(rel):
                if include_skipped:
                    keep.append(Path(dirpath) / name)
                else:
                    skipped.append(rel)
                continue
            keep.append(Path(dirpath) / name)
    return keep, skipped


def scan_bytes(raw: bytes) -> dict:
    """Classify one file. Returns shape, counts and per-line violation list."""
    bom = raw.startswith(BOM)
    crlf = 0
    bare_lf_lines: list[int] = []
    lone_cr_lines: list[int] = []
    line = 1
    i = 0
    n = len(raw)
    while i < n:
        byte = raw[i]
        if byte == 0x0D:
            if i + 1 < n and raw[i + 1] == 0x0A:
                crlf += 1
                i += 2
            else:
                lone_cr_lines.append(line)
                i += 1
            line += 1
            continue
        if byte == 0x0A:
            bare_lf_lines.append(line)
            i += 1
            line += 1
            continue
        i += 1
    if (bare_lf_lines or lone_cr_lines) and crlf:
        shape = "mixed"
    elif bare_lf_lines:
        shape = "LF"
    elif lone_cr_lines:
        shape = "CR"
    elif crlf:
        shape = "CRLF"
    else:
        shape = "none"
    return {
        "bom": bom,
        "shape": shape,
        "crlf": crlf,
        "bare_lf": bare_lf_lines,
        "lone_cr": lone_cr_lines,
    }


def scan(base: Path, include_skipped: bool = False) -> tuple[list[str], int, list[str], list[dict]]:
    """Return (violations, scanned, skipped, inventory)."""
    files, skipped = iter_batch_files(base, include_skipped=include_skipped)
    violations: list[str] = []
    inventory: list[dict] = []
    scanned = 0
    for path in files:
        rel = path.relative_to(base).as_posix()
        try:
            raw = path.read_bytes()
        except OSError as exc:
            raise OSError(f"{rel}: {exc}") from exc
        scanned += 1
        info = scan_bytes(raw)
        info["rel"] = rel
        inventory.append(info)
        if info["bom"]:
            violations.append(f"{rel}:1:R3 bom: 文件以 UTF-8 BOM 开头，cmd.exe 会把它当成首行命令的一部分")
        for lineno in info["bare_lf"]:
            violations.append(f"{rel}:{lineno}:R1 bare_lf: 该行以裸 LF 结尾（cmd.exe 不按行切分）")
        for lineno in info["lone_cr"]:
            violations.append(f"{rel}:{lineno}:R2 lone_cr: 该行以裸 CR 结尾")
    return violations, scanned, skipped, inventory


def fix(base: Path, quiet: bool = False) -> int:
    files, _ = iter_batch_files(base)
    changed = 0
    for path in files:
        raw = path.read_bytes()
        info = scan_bytes(raw)
        if not info["bare_lf"] and not info["lone_cr"]:
            continue
        # 只做行尾归一：LF(不跟 CR) → CRLF，裸 CR → CRLF；正文逐字节保留。
        raw = raw.replace(b"\r\n", b"\n").replace(b"\r", b"\n").replace(b"\n", b"\r\n")
        path.write_bytes(raw)
        rel = path.relative_to(base).as_posix()
        if not quiet:
            print(f"  [FIXED] {rel}: {info['shape']} -> CRLF "
                  f"(bare_lf={len(info['bare_lf'])}, lone_cr={len(info['lone_cr'])})")
        changed += 1
    if not quiet:
        print(f"FIXED={changed}")
    return 0


def run_self_test(verbose: bool = False) -> int:
    """Prove the gate cannot go blind. Runs on every invocation (see main)."""
    checks: list[tuple[str, bool]] = []
    with tempfile.TemporaryDirectory() as tmp:
        base = Path(tmp)
        (base / "scripts").mkdir()
        (base / "third_party" / "vendor").mkdir(parents=True)
        (base / "qa-unzip-fixture" / "marguerite").mkdir(parents=True)

        # 裸 LF：第 2 行是裸 LF，必须被点名到 scripts/bare-lf.cmd:2
        (base / "scripts" / "bare-lf.cmd").write_bytes(
            b"@echo off\r\nREM gate\necho ok\r\n"
        )
        # 纯 LF
        (base / "scripts" / "all-lf.cmd").write_bytes(b"@echo off\necho hi\n")
        # BOM + 全 CRLF
        (base / "scripts" / "bom.cmd").write_bytes(BOM + b"@echo off\r\necho hi\r\n")
        # 纯 CRLF 好夹具
        (base / "scripts" / "good.cmd").write_bytes(b"@echo off\r\necho hi\r\n")
        # 裸 CR
        (base / "scripts" / "lone-cr.cmd").write_bytes(b"@echo off\recho hi\r\n")
        # vendor 目录：即使裸 LF 也不许进违规清单
        (base / "third_party" / "vendor" / "upstream.bat").write_bytes(b"@echo off\necho hi\n")
        (base / "qa-unzip-fixture" / "marguerite" / "start.cmd").write_bytes(
            b"@echo off\necho staged\n"
        )

        violations, scanned, skipped, inventory = scan(base)
        joined = "\n".join(violations)

        checks.append(("mixed fixture: bare LF caught", "bare-lf.cmd" in joined))
        checks.append(("mixed fixture: violation names the line (bare-lf.cmd:2)",
                       "bare-lf.cmd:2:R1" in joined))
        checks.append(("LF-only fixture caught", "all-lf.cmd" in joined))
        checks.append(("BOM fixture caught (R3)", "bom.cmd:1:R3" in joined))
        checks.append(("lone CR fixture caught (R2)", "lone-cr.cmd" in joined))
        checks.append(("good CRLF fixture passes", "good.cmd" not in joined))
        checks.append(("vendor dir not scanned", "upstream.bat" not in joined
                       and any("upstream.bat" in rel for rel in skipped)))
        checks.append(("unzip staging dir not scanned", "start.cmd" not in joined
                       and "qa-unzip-fixture/marguerite/start.cmd" in skipped))
        checks.append(("scanned count equals in-scope files", scanned == 5))
        checks.append(("inventory reports the good file as CRLF",
                       any(row["rel"] == "scripts/good.cmd" and row["shape"] == "CRLF"
                           for row in inventory)))

        # --fix 后行尾必须全为 CRLF（BOM 不自动删，仍在 R3 里，故只断言行尾）
        fix(base, quiet=True)
        _, _, _, after_inventory = scan(base)
        checks.append(("--fix normalizes every bare LF / lone CR",
                       all(not row["bare_lf"] and not row["lone_cr"] for row in after_inventory)))

    with tempfile.TemporaryDirectory() as tmp:
        empty, scanned, _, _ = scan(Path(tmp))
        checks.append(("empty surface cannot pass (exit 2 semantics)", not empty and scanned == 0))

    failed = [name for name, ok in checks if not ok]
    if verbose:
        for name, ok in checks:
            print(f"  [{'PASS' if ok else 'FAIL'}] {name}")
    else:
        for name in failed:
            print(f"  [FAIL] {name}")
    if failed:
        print(f"[FAIL] self-test: {len(failed)} 条判据未成立：{failed}", file=sys.stderr)
        return 1
    print(f"[PASS] self-test: {len(checks)} 条判据全部成立（裸 LF/BOM/裸 CR 会红，纯 CRLF 放行，vendor 不误伤）")
    return 0


def main(argv: list[str]) -> int:
    _reconfigure()
    if "--self-test" in argv:
        return run_self_test(verbose=True)
    # 与 check-gate-coverage.py 同一纪律：门禁自身每轮先自证，静默失配比没有门禁更糟。
    if run_self_test() != 0:
        return 1
    if "--fix" in argv:
        return fix(ROOT)
    try:
        violations, scanned, skipped, inventory = scan(ROOT)
    except OSError as exc:
        print(f"[SKIP] not verified: 读不到受检文件：{exc}", file=sys.stderr)
        return 2
    if "--list" in argv:
        print(f"{'SHAPE':7} {'BOM':4} {'CRLF':>6} {'LF':>5} {'CR':>4}  PATH")
        for row in inventory:
            print(f"{row['shape']:7} {'BOM' if row['bom'] else '-':4} {row['crlf']:>6} "
                  f"{len(row['bare_lf']):>5} {len(row['lone_cr']):>4}  {row['rel']}")
    print(f"SCANNED={scanned}")
    if skipped:
        print(f"EXCLUDED={len(skipped)}（第三方/归档/包体运行时，不归本仓管；--list-excluded 看全量）")
        shown = skipped if "--list-excluded" in argv else skipped[:5]
        for rel in shown:
            print(f"  - {rel}")
        if len(shown) < len(skipped):
            print(f"  ... 其余 {len(skipped) - len(shown)} 个略")
    if scanned == 0:
        print("[FAIL] 扫描面为 0：没有任何批处理参与对账", file=sys.stderr)
        return 2
    if violations:
        for line in violations:
            print(f"  [FAIL] {line}")
        print(
            f"\n[FAIL] {len(violations)} 处行尾会骗过 cmd.exe。裸 LF 让 REM 段被当命令执行、"
            "`exit /b 1` 被跳过（门禁在格式层被注释掉）；UTF-8 BOM 让首行命令带前缀报错。"
            "改法：`python scripts/check-cmd-line-endings.py --fix`（只归一化行尾，正文不动）。",
            file=sys.stderr,
        )
        return 1
    print(f"[PASS] {scanned} 个受检批处理全为 CRLF、无 BOM、无裸 CR")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
