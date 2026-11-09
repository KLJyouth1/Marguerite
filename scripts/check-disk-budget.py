#!/usr/bin/env python3
"""Fail when C: free space or observed directory growth exceeds the disk budget."""
from __future__ import annotations

import argparse
from datetime import datetime
import json
import os
from pathlib import Path
import sys

GIB = 1024**3


def parse_time(value: str) -> datetime:
    return datetime.fromisoformat(value.replace("Z", "+00:00"))


def evaluate(report: dict, minimum_free_bytes: int, maximum_growth: int) -> tuple[list[str], list[str]]:
    failures: list[str] = []
    unverified: list[str] = []
    drive = report["c_drive"]
    free_bytes = int(drive["free_bytes"])
    if free_bytes < minimum_free_bytes:
        failures.append(
            f"C: free {free_bytes / GIB:.3f} GiB < required {minimum_free_bytes / GIB:.3f} GiB"
        )

    snapshots = sorted(report.get("recent_snapshots", []), key=lambda row: row["timestamp"])
    if not snapshots:
        unverified.append("no snapshots in the 3-day window")
        return failures, unverified
    oldest = snapshots[0]
    current_time = parse_time(report["generated_at"])
    oldest_time = parse_time(oldest["timestamp"])
    elapsed_days = (current_time - oldest_time).total_seconds() / 86400
    if elapsed_days <= 0:
        unverified.append("snapshot timestamps do not define a positive measurement interval")
        return failures, unverified

    overall_growth = (int(oldest["c_free_bytes"]) - free_bytes) / elapsed_days
    if overall_growth > maximum_growth:
        failures.append(
            f"C: consumption growth {overall_growth / GIB:.3f} GiB/day > "
            f"{maximum_growth / GIB:.3f} GiB/day (snapshot {oldest['timestamp']})"
        )

    old_directories = oldest.get("directories", {})
    for directory in report.get("directories", []):
        path = directory["path"]
        if path not in old_directories:
            unverified.append(f"{path}: no matching directory in oldest snapshot")
            continue
        old_bytes = int(old_directories[path]["bytes"])
        growth = (int(directory["bytes"]) - old_bytes) / elapsed_days
        if growth > maximum_growth:
            failures.append(
                f"{path}: growth {growth / GIB:.3f} GiB/day > "
                f"{maximum_growth / GIB:.3f} GiB/day"
            )
    return failures, unverified


def default_report_path() -> Path:
    base = Path(os.environ.get("LOCALAPPDATA") or (Path.home() / ".local" / "share"))
    return base / "Marguerite" / "disk-hygiene" / "latest.json"


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--report", type=Path, default=None)
    parser.add_argument("--minimum-free-gb", type=float, default=30.0)
    parser.add_argument("--max-growth-gb", type=float, default=2.0)
    args = parser.parse_args()
    try:
        report = json.loads((args.report or default_report_path()).read_text(encoding="utf-8-sig"))
        failures, unverified = evaluate(
            report,
            int(args.minimum_free_gb * GIB),
            int(args.max_growth_gb * GIB),
        )
    except (OSError, ValueError, KeyError, TypeError) as exc:
        print(f"[FAIL] cannot verify disk budget: {exc}")
        return 2

    for message in failures:
        print(f"[FAIL] {message}")
    for message in unverified:
        print(f"[UNVERIFIED] {message}")
    if failures:
        return 1
    if unverified:
        return 2
    drive = report["c_drive"]
    print(
        f"[PASS] C: free {int(drive['free_bytes']) / GIB:.3f} GiB; "
        f"all measured growth rates <= {args.max_growth_gb:.3f} GiB/day"
    )
    return 0


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    sys.exit(main())
