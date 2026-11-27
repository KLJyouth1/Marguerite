"""按档位配置发放「当前周期」重置卡的定时任务入口。

用法（建议每小时执行一次，幂等；同一周期不会重复发卡）：

    cd server && .venv/Scripts/python scripts/run_tier_grants.py

也可用系统计划任务 / cron 调用：

    0 * * * * cd /srv/marguerite/server && .venv/bin/python scripts/run_tier_grants.py

输出 JSON，便于接入监控；失败返回非 0 退出码。
"""
from __future__ import annotations

import json
import sys
from pathlib import Path

SERVER = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SERVER))

from app import rewards  # noqa: E402
from app.config import Settings  # noqa: E402
from app.multitenant.db import Database  # noqa: E402
from app.multitenant.util import now_ms  # noqa: E402

# HARDCODED-CONSTANTS
# 批处理脚本的库连接上限与重置卡缺省间隔。
BUSY_TIMEOUT_MS = 30_000
DEFAULT_RESET_INTERVAL = 1


def _active_org_ids(connection, plan_code: str, at_ms: int) -> list[str]:
    rows = connection.execute(
        """SELECT DISTINCT o.id AS id FROM mt_orgs o
        JOIN mt_entitlements e ON e.org_id=o.id
        WHERE o.status='active' AND e.status='active' AND e.plan_code=?
          AND e.starts_at_ms<=? AND (e.ends_at_ms IS NULL OR e.ends_at_ms>?)
        UNION
        SELECT DISTINCT o.id AS id FROM mt_orgs o
        JOIN mt_trials tr ON tr.org_id=o.id
        WHERE o.status='active' AND tr.status='active' AND tr.plan_code=?
          AND tr.starts_at_ms<=? AND tr.ends_at_ms>?
        ORDER BY id""",
        (plan_code, at_ms, at_ms, plan_code, at_ms, at_ms),
    ).fetchall()
    return [row["id"] for row in rows]


def run() -> dict:
    settings = Settings()
    database = Database(settings.database_url, busy_timeout_ms=BUSY_TIMEOUT_MS)
    database.migrate()
    at = now_ms()
    summary: list[dict] = []
    with database.transaction() as connection:
        plans = connection.execute(
            """SELECT * FROM mt_plans
            WHERE active=1 AND reset_card_period!='none' AND monthly_reset_cards>0
            ORDER BY code"""
        ).fetchall()
        for plan in plans:
            org_ids = _active_org_ids(connection, plan["code"], at)
            issued = 0
            duplicates = 0
            failures = 0
            for index, org_id in enumerate(org_ids):
                savepoint = f"due_{index}"
                connection.execute(f"SAVEPOINT {savepoint}")
                try:
                    result = rewards.grant_period_cards(connection, org_id=org_id, plan=plan, at_ms=at)
                    connection.execute(f"RELEASE SAVEPOINT {savepoint}")
                    issued += len(result["issued"])
                    duplicates += 1 if result["duplicate"] else 0
                except Exception:  # noqa: BLE001 - 单组织失败不影响整轮
                    connection.execute(f"ROLLBACK TO SAVEPOINT {savepoint}")
                    connection.execute(f"RELEASE SAVEPOINT {savepoint}")
                    failures += 1
            summary.append({
                "plan_code": plan["code"],
                "period": plan["reset_card_period"],
                "interval": int(plan["reset_card_interval"] or DEFAULT_RESET_INTERVAL),
                "orgs": len(org_ids),
                "cards": issued,
                "duplicates": duplicates,
                "failures": failures,
            })
    return {"at_ms": at, "plans": summary, "cards": sum(item["cards"] for item in summary)}


def main() -> int:
    try:
        print(json.dumps(run(), ensure_ascii=False))
        return 0
    except Exception as exc:  # noqa: BLE001 - CLI 必须给出可读失败原因
        print(json.dumps({"ok": False, "error": str(exc)}, ensure_ascii=False), file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
