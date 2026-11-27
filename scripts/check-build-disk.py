#!/usr/bin/env python3
"""构建前磁盘闸（fail-closed）。

为什么有它：2026-11-12 05:10，`D:\\cargo-target` 涨到 75.87 GB，D 盘可用归零，
写入报 `os error 112`（磁盘空间不足），`core/src/gateway/chat.rs` 被截断成 0 字节。
构建产物把磁盘吃满 → 源码被写坏，这条路必须机械拦住，不能靠人记得看剩余空间。

判据（任一成立即拒绝，exit 1）：
  1. 构建目标盘可用空间 < 阈值（默认 30 GB，可用 MARGUERITE_BUILD_MIN_FREE_GB 覆盖）；
  2. 构建目标落在 C 盘（任何线都不许在 C 盘做全量构建）。

通过时只读一次卷信息，**不做目录遍历**（快）；拒绝时才统计目标根下各子目录体积并打印前 N 名，
避免「拦住了却看不出是谁吃的」。

退出码：0 = 放行；1 = 拒绝（磁盘不足 / 落在 C 盘）；2 = 参数或环境错误（也按拒绝处理）。

用法：
  python scripts/check-build-disk.py                     # 检查 CARGO_TARGET_DIR（未设则默认根）
  python scripts/check-build-disk.py --path D:\\cargo-target\\guard-internal
  python scripts/check-build-disk.py --threshold-gb 200  # 负控：必须拒绝并 exit 1
  python scripts/check-build-disk.py --print-usage        # 只出占用表，不判定

诚实边界：可用空间是采样值，检查与真正写入之间有窗口；本闸降低「明知道快满了还开工」
的概率，不承诺「检查通过就一定不会写满」。所以 os error 112 仍必须立即停写并上报
（见 docs/agents/02-build-and-test.md「构建磁盘闸」）。
"""

from __future__ import annotations

import argparse
import os
import shutil
import sys
from pathlib import Path

EXIT_OK = 0
EXIT_REFUSE = 1
EXIT_ERROR = 2

DEFAULT_MIN_FREE_GB = 30.0
DEFAULT_ROOT = r"D:\cargo-target"
FORBIDDEN_DRIVE = "C:"

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")
    # stderr 也要配：失败原因走 stderr，只配 stdout 时 Windows 按 cp936 落盘，
    # 父进程用 utf-8 读回来是乱码，靠消息子串断言的自测会永久失配（判据坏死）。
    if hasattr(sys.stderr, "reconfigure"):
        sys.stderr.reconfigure(encoding="utf-8")


def human(gb: float) -> str:
    return f"{gb:.2f} GB"


def dir_size(path: Path) -> tuple[int, int]:
    """返回 (字节数, 文件数)；跳过符号链接/联接点，读不到的文件按 0 计。"""
    total = 0
    count = 0
    stack = [path]
    while stack:
        current = stack.pop()
        try:
            entries = list(os.scandir(current))
        except (OSError, PermissionError):
            continue
        for entry in entries:
            try:
                if entry.is_symlink():
                    continue
                if entry.is_dir(follow_symlinks=False):
                    stack.append(Path(entry.path))
                elif entry.is_file(follow_symlinks=False):
                    try:
                        total += entry.stat(follow_symlinks=False).st_size
                        count += 1
                    except OSError as exc:
                        # 单文件 stat 失败不阻断统计，但必须留痕（门禁不允许静默吞错）。
                        print(f"[check-build-disk] stat 失败，跳过 {entry.path}: {exc}", file=sys.stderr)
            except OSError:
                continue
    return total, count


def top_children(root: Path, limit: int) -> list[tuple[str, float, int]]:
    if not root.is_dir():
        return []
    rows: list[tuple[str, float, int]] = []
    try:
        children = sorted(p for p in root.iterdir() if p.is_dir())
    except OSError:
        return []
    for child in children:
        size, count = dir_size(child)
        rows.append((child.name, size / (1024 ** 3), count))
    rows.sort(key=lambda row: row[1], reverse=True)
    return rows[:limit]


def volume_of(path: Path) -> tuple[str, float, float]:
    """返回 (盘符, 可用 GB, 总容量 GB)。"""
    anchor = path
    while not anchor.exists() and anchor.parent != anchor:
        anchor = anchor.parent
    usage = shutil.disk_usage(str(anchor))
    drive = os.path.splitdrive(str(path.resolve()))[0] or os.path.splitdrive(str(anchor))[0]
    return drive.upper(), usage.free / (1024 ** 3), usage.total / (1024 ** 3)


def pick_scan_root(target: Path) -> tuple[Path, str]:
    """决定占用表的扫描根，并返回诚实的标签。

    指向「叶子 target 目录」（含 debug/release/.cargo-lock）时扫它的父目录，
    才能看出是哪几个构建目录在吃盘；指向构建根时扫它自己的子目录。
    """
    is_leaf = (target / ".cargo-lock").exists() or (target / "debug").is_dir() or (target / "release").is_dir()
    if is_leaf and target.parent != target:
        return target.parent, "相邻构建目录"
    return target, "目标目录内"


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description="构建前磁盘闸")
    parser.add_argument("--path", default=os.environ.get("CARGO_TARGET_DIR") or DEFAULT_ROOT,
                        help="构建目标目录（默认取 CARGO_TARGET_DIR，未设则用 %s）" % DEFAULT_ROOT)
    parser.add_argument("--threshold-gb", type=float, default=None,
                        help=f"可用空间下限，单位 GB（默认 {DEFAULT_MIN_FREE_GB:g}，或环境变量 MARGUERITE_BUILD_MIN_FREE_GB）")
    parser.add_argument("--top", type=int, default=10, help="拒绝时打印的占用前 N 名（默认 10）")
    parser.add_argument("--print-usage", action="store_true", help="只打印占用表，不判定、不 exit 1")
    args = parser.parse_args(argv)

    threshold = args.threshold_gb
    if threshold is None:
        raw = os.environ.get("MARGUERITE_BUILD_MIN_FREE_GB")
        try:
            threshold = float(raw) if raw else DEFAULT_MIN_FREE_GB
        except ValueError:
            print(f"[ERROR] MARGUERITE_BUILD_MIN_FREE_GB={raw!r} 不是数字", file=sys.stderr)
            return EXIT_ERROR
    if threshold < 0:
        print(f"[ERROR] --threshold-gb 不能为负：{threshold}", file=sys.stderr)
        return EXIT_ERROR

    target = Path(args.path)
    try:
        drive, free_gb, total_gb = volume_of(target)
    except OSError as exc:
        print(f"[ERROR] 无法读取目标盘信息（{target}）：{exc}", file=sys.stderr)
        return EXIT_ERROR

    print(f"构建目标: {target}")
    print(f"目标盘: {drive or '?'}  可用 {human(free_gb)} / 总计 {human(total_gb)}  阈值 {human(threshold)}")

    if args.print_usage:
        scan_root, label = pick_scan_root(target)
        for name, size_gb, count in top_children(scan_root, args.top):
            print(f"  {human(size_gb):>10}  {count:>7} files  {name}")
        return EXIT_OK

    reasons: list[str] = []
    if drive == FORBIDDEN_DRIVE:
        reasons.append(f"构建目标落在 {FORBIDDEN_DRIVE} —— 任何线都不许在 C 盘做全量构建")
    if free_gb < threshold:
        reasons.append(f"可用空间 {human(free_gb)} < 阈值 {human(threshold)}")

    if not reasons:
        print(f"BUILD-DISK: PASS  {drive} 可用 {human(free_gb)} >= {human(threshold)}")
        return EXIT_OK

    print("BUILD-DISK: REFUSE  —— 拒绝开始全量构建")
    for reason in reasons:
        print(f"  - {reason}")
    scan_root, scan_label = pick_scan_root(target)
    rows = top_children(scan_root, args.top)
    if rows:
        print(f"  {scan_label}占用前 {len(rows)} 名（扫描根：{scan_root}）：")
        for name, size_gb, count in rows:
            print(f"    {human(size_gb):>10}  {count:>7} files  {name}")
    else:
        print(f"  （扫描根 {scan_root} 不存在或不可读，无可列占用项）")
    print("  处置：清理最久未用的构建目录（构建产物可永久删），或把 CARGO_TARGET_DIR 指到空间充足的盘；")
    print("        不要靠删源码腾空间。若已见 os error 112，立即停写并上报。")
    return EXIT_REFUSE


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
