"""配额授予的账本写入（试用等无订单来源的权益使用）。"""
from __future__ import annotations

from app.multitenant.quota import period_bounds
from app.multitenant.util import new_id


def ensure_period(connection, org_id: str, unit: str, plan, at_ms: int):
    start, end = period_bounds(plan["quota_period"], at_ms)
    prefix = "token" if unit == "token" else "edg"
    connection.execute(
        """INSERT INTO mt_quota_balances
        (org_id,unit,period_start_ms,period_end_ms,granted,consumed,soft_limit,hard_limit,overage_policy,updated_at_ms)
        VALUES(?,?,?,?,0,0,?,?,?,?) ON CONFLICT DO NOTHING""",
        (org_id, unit, start, end, plan[f"{prefix}_soft_limit"], plan[f"{prefix}_hard_limit"],
         plan[f"{prefix}_overage_policy"], at_ms),
    )
    return connection.execute(
        "SELECT * FROM mt_quota_balances WHERE org_id=? AND unit=? AND period_start_ms=?",
        (org_id, unit, start),
    ).fetchone()


def grant_plan(connection, *, org_id: str, plan, source_type: str, source_id: str,
               at_ms: int) -> dict[str, int]:
    result: dict[str, int] = {}
    for unit, prefix in (("token", "token"), ("edg_cache", "edg")):
        amount = int(plan[f"{prefix}_quota"])
        if amount <= 0:
            result[unit] = 0
            continue
        balance = ensure_period(connection, org_id, unit, plan, at_ms)
        ledger_source = source_type if source_type in {"period", "usage", "refund", "admin"} else "admin"
        cursor = connection.execute(
            """INSERT INTO mt_quota_ledger
            (id,org_id,unit,period_start_ms,reason,source_type,source_id,
             granted_delta,consumed_delta,delta,created_at_ms)
            VALUES(?,?,?,?, 'grant',?,?,?,0,?,?) ON CONFLICT DO NOTHING""",
            (new_id(), org_id, unit, balance["period_start_ms"], ledger_source, source_id, amount, amount, at_ms),
        )
        if cursor.rowcount == 1:
            connection.execute(
                """UPDATE mt_quota_balances SET granted=granted+?,updated_at_ms=?
                WHERE org_id=? AND unit=? AND period_start_ms=?""",
                (amount, at_ms, org_id, unit, balance["period_start_ms"]),
            )
            # 上限必须覆盖总额度：先建行的上限来自第一条权益（如注册试用 300_000），
            # 后续购买只加 granted 不抬上限，额度会消费不到。只抬不降；单权益时
            # granted 与 hard_limit 本就相等，是空操作。
            row = connection.execute(
                "SELECT granted,hard_limit FROM mt_quota_balances WHERE org_id=? AND unit=? AND period_start_ms=?",
                (org_id, unit, balance["period_start_ms"]),
            ).fetchone()
            if row is not None and int(row["hard_limit"]) < int(row["granted"]):
                connection.execute(
                    """UPDATE mt_quota_balances SET hard_limit=?,updated_at_ms=?
                    WHERE org_id=? AND unit=? AND period_start_ms=?""",
                    (int(row["granted"]), at_ms, org_id, unit, balance["period_start_ms"]),
                )
        result[unit] = amount
    return result
