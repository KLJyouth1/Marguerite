#!/usr/bin/env python3
"""门禁探针：证明一道门禁真的会红，而不是永远绿。

背景（2026-11-11，来自《11 月提示词汇编 + 执行门禁》附录 G3.3）
---------------------------------------------------------------
「一道没红过的门禁，不能证明它有效。」工程要求每条门禁声明附
`probe_exit` 与 `clean_exit` 两个真实数字；没有这对数字的门禁声明
一律按「未证明」处理。仓库此前只有手工日志（`artifacts/gate-probe-mini.log`），
没有任何可重复执行的探针工具。

它做什么
--------
1. 记录目标文件字节与 sha256；
2. 注入一处**最小故障**（追加一行，或把 A 替换成 B），只改这一个文件；
3. 跑门禁命令，要求退出码非 0（否则说明门禁不会红）；
4. 用备份**逐字节还原**并复核 sha256（不依赖 git，绝不 `git checkout --`，
   避免销毁工作区里用户尚未提交的改动）；
5. 再跑同一条门禁命令，要求退出码为 0；
6. 打印 `probe_exit` / `clean_exit` / `restore_sha_ok` 三项判据。

退出码
------
0  三项判据全部成立（探针红、还原后绿、还原字节一致）
1  任一判据不成立（门禁不会红 / 还原后仍红 / 还原字节不一致）
2  用法错误或环境不满足（文件不存在、备份失败、命令为空）

自证
----
`--self-check` 会在临时目录里造一道「读到 PROBE 就红」的假门禁，
先证明它能在注入后变红、还原后变绿；再把假门禁改成永绿，
证明本工具会判红。自检不通过时本工具自身退出 1。

不覆盖
------
- 只做「单文件 + 单次注入」，不覆盖跨文件/跨服务门禁；
- 只证明门禁**会红**，不证明它覆盖了所有该拦的情形；
- 对门禁命令本身是否正确（是否真的在必经路径上）不作判断，
  该判据由 `scripts/check-gate-coverage.py` 负责。
"""
from __future__ import annotations

import argparse
import hashlib
import subprocess
import sys
import tempfile
from pathlib import Path


def reconfigure() -> None:
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8", errors="replace")


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def run_gate(command: str, cwd: Path) -> int:
    """运行门禁命令，返回其真实退出码（不经管道，避免取到管道尾部的状态）。"""
    completed = subprocess.run(
        command,
        cwd=str(cwd),
        shell=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
    )
    tail = completed.stdout.decode("utf-8", errors="replace").strip().splitlines()
    for line in tail[-3:]:
        print(f"  | {line}")
    return completed.returncode


def probe(
    gate: str,
    target: Path,
    append: str | None,
    replace: str | None,
    with_text: str | None,
    cwd: Path,
) -> int:
    if not target.is_file():
        print(f"[FAIL] 目标文件不存在: {target}")
        return 2
    original = target.read_bytes()
    original_sha = sha256_bytes(original)
    print(f"[INFO] target={target} sha256={original_sha[:16]} bytes={len(original)}")

    mutated = original
    if append is not None:
        suffix = append.encode("utf-8")
        mutated = original + (b"" if original.endswith(b"\n") else b"\n") + suffix + b"\n"
    elif replace is not None and with_text is not None:
        needle = replace.encode("utf-8")
        if original.count(needle) != 1:
            print(f"[FAIL] 替换锚点必须恰好出现 1 次，实际 {original.count(needle)} 次")
            return 2
        mutated = original.replace(needle, with_text.encode("utf-8"))
    else:
        print("[FAIL] 必须给出 --append 或 --replace/--with")
        return 2

    with tempfile.NamedTemporaryFile(delete=False, suffix=".probe-backup") as backup:
        backup.write(original)
        backup_path = Path(backup.name)

    try:
        target.write_bytes(mutated)
        print("[STEP] 注入故障后运行门禁（期望非 0）")
        probe_exit = run_gate(gate, cwd)
    finally:
        target.write_bytes(backup_path.read_bytes())
        backup_path.unlink(missing_ok=True)

    restored = target.read_bytes()
    restore_sha_ok = sha256_bytes(restored) == original_sha and restored == original
    print(f"[STEP] 还原 sha256={sha256_bytes(restored)[:16]} 一致={restore_sha_ok}")
    print("[STEP] 还原后运行门禁（期望 0）")
    clean_exit = run_gate(gate, cwd)

    ok = probe_exit != 0 and clean_exit == 0 and restore_sha_ok
    print(
        f"PROBE probe_exit={probe_exit} clean_exit={clean_exit} "
        f"restore_sha_ok={restore_sha_ok} verdict={'PASS' if ok else 'FAIL'}"
    )
    if not restore_sha_ok:
        print("[FAIL] 还原字节不一致：目标文件可能已被破坏，请立即从备份/版本库恢复")
    if probe_exit == 0:
        print("[FAIL] 门禁在注入故障后仍然通过：这道门禁等于不存在")
    if clean_exit != 0:
        print("[FAIL] 还原后门禁仍失败：不是探针问题，是门禁本身红了")
    return 0 if ok else 1


def self_check() -> int:
    """证明本工具会判红，也会放行。"""
    failures: list[str] = []
    with tempfile.TemporaryDirectory(prefix="probe-gate-selfcheck-") as tmp:
        root = Path(tmp)
        guarded = root / "guarded.txt"
        guarded.write_text("hello\n", encoding="utf-8")
        gate_script = root / "gate.py"
        gate_script.write_text(
            "import pathlib, sys\n"
            "text = pathlib.Path('guarded.txt').read_text(encoding='utf-8')\n"
            "sys.exit(1 if 'PROBE_MARKER' in text else 0)\n",
            encoding="utf-8",
        )
        gate_cmd = f'"{sys.executable}" "{gate_script}"'

        print("[SELF] 1) 会红的门禁：注入后应 PASS")
        rc = probe(
            gate=gate_cmd,
            target=guarded,
            append="PROBE_MARKER",
            replace=None,
            with_text=None,
            cwd=root,
        )
        if rc != 0:
            failures.append("会红的门禁未被判 PASS")

        print("[SELF] 2) 永绿的门禁：注入后应 FAIL")
        gate_script.write_text("import sys\nsys.exit(0)\n", encoding="utf-8")
        rc = probe(
            gate=gate_cmd,
            target=guarded,
            append="PROBE_MARKER",
            replace=None,
            with_text=None,
            cwd=root,
        )
        if rc != 1:
            failures.append("永绿门禁未被判 FAIL")

        if guarded.read_text(encoding="utf-8") != "hello\n":
            failures.append("自检后目标文件未被逐字节还原")

    print(f"SELF_CHECK={'PASS' if not failures else 'FAIL'} ({3 - len(failures)}/3)")
    for item in failures:
        print(f"[FAIL] {item}")
    return 0 if not failures else 1


def main() -> int:
    reconfigure()
    parser = argparse.ArgumentParser(description="门禁探针：证明门禁会红")
    parser.add_argument("--gate", help="门禁命令（完整、可直接执行）")
    parser.add_argument("--file", help="被守护的目标文件（相对仓库根或绝对路径）")
    parser.add_argument("--append", help="在文件末尾追加一行作为故障注入")
    parser.add_argument("--replace", help="把这段文本替换掉（必须恰好出现一次）")
    parser.add_argument("--with", dest="with_text", help="替换成这段文本")
    parser.add_argument("--cwd", default=".", help="运行门禁的工作目录（默认当前目录）")
    parser.add_argument("--self-check", action="store_true", help="只跑自检")
    args = parser.parse_args()

    if args.self_check:
        return self_check()
    if not args.gate or not args.file:
        parser.print_help()
        return 2
    return probe(
        gate=args.gate,
        target=Path(args.file),
        append=args.append,
        replace=args.replace,
        with_text=args.with_text,
        cwd=Path(args.cwd),
    )


if __name__ == "__main__":
    sys.exit(main())
