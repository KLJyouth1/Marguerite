#!/usr/bin/env python3
"""C1–C10 财务一致性校验任务（CLI 入口，只读）。

跑数据模型 §3.2 的十条一致性校验，输出报告式结果（每条一行
``Cn PASS/FAIL/SKIP 名称 —— 原因``）并对空库 / 沙箱数据安全：
无数据的检查按口径给 PASS（约束类）或 SKIP（数据类，带原因），
绝不静默变绿、绝不写账。

用法（server/ 依赖环境）：
    cd server
    python scripts/finance_consistency_check.py [--database-url ...]
默认读 DATABASE_URL，缺省 sqlite:///data/site.db（与 scripts/migrate.py
同口径）。库未迁移时各检查按「表未建」SKIP，并提示先跑迁移。
"""
from __future__ import annotations

import argparse
import os
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

from app import finance_consistency  # noqa: E402
from app.db import connect  # noqa: E402


def main() -> int:
    if hasattr(sys.stdout, "reconfigure"):
        # Windows 控制台代码页是 cp936：结论行含中文，重定向前先转 UTF-8
        # （仓库铁律：新脚本必须自带重配置，否则失败原因会按 GBK 落盘）。
        sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description="C1–C10 财务一致性校验（只读，报告式输出）")
    parser.add_argument(
        "--database-url",
        default=os.environ.get("DATABASE_URL", f"sqlite:///{(ROOT / 'data' / 'site.db').as_posix()}"),
        help="数据库地址（默认 DATABASE_URL 或 sqlite:///data/site.db）",
    )
    args = parser.parse_args()
    connection = connect(args.database_url)
    try:
        report = finance_consistency.run_consistency_checks(connection)
    finally:
        connection.close()
    print(finance_consistency.format_report(report))
    # FAIL 视为任务失败（退出码 1）；PASS/SKIP 都是诚实的终态。
    return 1 if report["summary"]["fail"] else 0


if __name__ == "__main__":
    raise SystemExit(main())
