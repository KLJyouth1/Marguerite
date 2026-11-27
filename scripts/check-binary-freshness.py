#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""二进制新鲜度检查：二进制比对应源码旧 → 结果不可信。

为什么需要它
------------
本仓已经真实踩过「旧二进制骗过验证」：core 构建因文件占用（os error 5）失败，
校验步骤却继续拿**上一次构建的 exe** 跑，于是断言的是旧行为（见 verify.sh
`check_webui_e2e` 里的注释与 2026-10-26 W0 记录）。这类假证据的共性是：
二进制存在、能跑、退出码正常，只是**它不对应当前源码**。

本脚本只做一件事：把二进制 mtime 与对应源码的最新 mtime 比一比。
落后就明确报「二进制过期，结果不可信」，让人先重建再谈结论。

**只报不改**：不触发编译、不复制、不删除任何产物。是否重建由调用方决定。

用法
----
    python scripts/check-binary-freshness.py                    # 自动定位 core 二进制
    python scripts/check-binary-freshness.py --binary <路径>    # 指定二进制
    python scripts/check-binary-freshness.py --report-only      # 只报告，退出码恒 0

退出码
------
    0 = 新鲜 / 二进制不存在 / --report-only（仅报告）
    1 = 二进制过期
    2 = 参数错误
"""
from __future__ import annotations

import argparse
import os
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

# 与 marguerite-core 二进制对应的源码面：core/src 整棵树 + 两个会改变编译产物的
# 清单文件（workspace 根 Cargo.toml 的 profile/依赖、Cargo.lock 的依赖版本）。
DEFAULT_SOURCES = (
    "core/src",
    "core/Cargo.toml",
    "Cargo.toml",
    "Cargo.lock",
    "core/build.rs",
)
BIN_NAME = "marguerite-core"


def _configure_stdout() -> None:
    # Windows 控制台代码页是 cp936：不重配置时重定向到文件的中文会按 GBK 落盘。
    try:
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
        if hasattr(sys.stderr, "reconfigure"):
            # 失败原因走 stderr；只配 stdout 时 Windows 按 cp936 落盘，读回来是乱码。
            sys.stderr.reconfigure(encoding="utf-8", errors="replace")
    except Exception as exc:  # 不让编码重配置失败变成静默的「已处理」
        print(f"[WARN] stdout UTF-8 重配置失败：{exc}", file=sys.stderr)


def _fmt_time(ts: float) -> str:
    return time.strftime("%Y-%m-%d %H:%M:%S", time.localtime(ts))


def _candidate_target_dirs() -> list[Path]:
    dirs: list[Path] = []
    env = os.environ.get("CARGO_TARGET_DIR")
    if env:
        dirs.append(Path(env))
    dirs.append(ROOT / "target")
    return dirs


def find_default_binary() -> Path | None:
    suffixes = [""] + ([".exe"] if os.name == "nt" else [])
    for target in _candidate_target_dirs():
        for profile in ("debug", "release"):
            for suffix in suffixes:
                candidate = target / profile / f"{BIN_NAME}{suffix}"
                if candidate.is_file():
                    return candidate
    return None


def newest_source(paths: list[str]) -> tuple[float, Path | None]:
    newest_ts, newest_path = 0.0, None
    for raw in paths:
        base = ROOT / raw
        if base.is_file():
            ts = base.stat().st_mtime
            if ts > newest_ts:
                newest_ts, newest_path = ts, base
            continue
        if not base.is_dir():
            continue
        for path in base.rglob("*"):
            if not path.is_file():
                continue
            try:
                ts = path.stat().st_mtime
            except OSError:
                continue
            if ts > newest_ts:
                newest_ts, newest_path = ts, path
    return newest_ts, newest_path


def sources_newer_than(paths: list[str], ts: float, limit: int = 5) -> list[Path]:
    out: list[Path] = []
    for raw in paths:
        base = ROOT / raw
        if base.is_file():
            if base.stat().st_mtime > ts:
                out.append(base)
            continue
        if not base.is_dir():
            continue
        for path in base.rglob("*"):
            if path.is_file() and path.stat().st_mtime > ts:
                out.append(path)
    return sorted(out, key=lambda p: p.stat().st_mtime, reverse=True)[:limit]


def main() -> int:
    _configure_stdout()
    ap = argparse.ArgumentParser(add_help=True)
    ap.add_argument("--binary", help="待检查的二进制路径（默认自动定位 core 二进制）")
    ap.add_argument("--source", action="append", default=[], help="源码路径/目录（可重复，默认 core/src 等）")
    ap.add_argument("--report-only", action="store_true", help="只报告不阻断：过期也返回 0")
    args = ap.parse_args()

    binary = Path(args.binary) if args.binary else find_default_binary()
    if binary is None or not binary.is_file():
        where = str(binary) if binary else "未找到（CARGO_TARGET_DIR/target 下无 debug/release 产物）"
        print(f"[SKIP] 二进制不存在，无法核对新鲜度：{where}")
        return 0

    sources = args.source or list(DEFAULT_SOURCES)
    newest_ts, newest_path = newest_source(sources)
    if newest_path is None or newest_ts == 0.0:
        print(f"[SKIP] 源码路径均不存在，无法核对新鲜度：{', '.join(sources)}")
        return 0

    binary_ts = binary.stat().st_mtime
    if binary_ts >= newest_ts:
        print(
            f"[PASS] 二进制新鲜：{binary}（{_fmt_time(binary_ts)}）"
            f" 不旧于最新源码 {newest_path}（{_fmt_time(newest_ts)}）"
        )
        return 0

    newer = sources_newer_than(sources, binary_ts)
    print(
        f"[STALE] 二进制过期，结果不可信：{binary}（{_fmt_time(binary_ts)}）"
        f" 落后于源码 {newest_path}（{_fmt_time(newest_ts)}）"
    )
    for path in newer:
        rel = path.relative_to(ROOT) if path.is_relative_to(ROOT) else path
        print(f"        更新于 {_fmt_time(path.stat().st_mtime)}: {rel}")
    print("        本检查只报告、不重建；请先重新构建该二进制，再采信任何运行结果。")
    return 0 if args.report_only else 1


if __name__ == "__main__":
    sys.exit(main())
