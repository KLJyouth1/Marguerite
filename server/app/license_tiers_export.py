"""license-tiers.json 只读导出器。

用途：把数据库 `license_tiers` 的档位真值重新导出到 `data/license-tiers.json`。

约束（重要）：
- `data/license-tiers.json` 是**只读导出物**，唯一真源是数据库；**禁止手改**，
  手改会在下次导出时被覆盖。
- 导出前校验档位集合/顺序/价格/成员边界；缺档、多档、类型不符直接报错，不写盘。
- 幂等：同一数据库连续执行两次，输出字节完全一致；内容未变时跳过写盘。

用法（在 `server/` 下）：
    python -m app.license_tiers_export
"""
from __future__ import annotations

import sys
from contextlib import closing

from .config import Settings
from .db import connect
from .storage import EXPORTED_TIER_IDS, export_license_tiers, tier_price


def main() -> int:
    settings = Settings()
    if not settings.database_url.startswith("sqlite:///"):
        print("export_failed: 当前导出器只支持 sqlite:/// 数据库", file=sys.stderr)
        return 1
    path = settings.license_tiers_json_file
    try:
        with closing(connect(settings.database_url)) as connection:
            export_license_tiers(connection, path)
            rows = connection.execute(
                "SELECT id,price_cents FROM license_tiers ORDER BY sort_order"
            ).fetchall()
    except Exception as exc:
        print(f"export_failed: {exc}", file=sys.stderr)
        return 1
    ids = [row["id"] for row in rows]
    if ids != list(EXPORTED_TIER_IDS):
        print(f"export_failed: 导出后档位集合异常 {ids}", file=sys.stderr)
        return 1
    print(f"exported={path}")
    print("readonly_export=true note=只读导出物，禁止手改；唯一真源为 license_tiers")
    for row in rows:
        price = "null" if row["price_cents"] is None else tier_price(row["price_cents"])
        print(f"tier={row['id']} price={price}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
