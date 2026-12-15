from __future__ import annotations

from datetime import datetime, timedelta, timezone

from app.errors import ApiError

from .resources import require_membership
from .usage_events import find_request_replay, insert_event, normalize_event, same_event_facts
from .util import new_id, now_ms


# 业务时区：配额周期与重置卡周期统一按 Asia/Shanghai（UTC+8）切分。
# 中国大陆无夏令时，固定偏移即可与 rewards.period_bounds_for 保持完全一致；
# 周期起点是北京时间自然日/周/月 00:00，对应 UTC 前一日 16:00。
BUSINESS_TIMEZONE = "Asia/Shanghai"
BUSINESS_TZ = timezone(timedelta(hours=8))
# 配额数值的单位：mt_plans.token_quota 存的是原始 token 个数，不是「万/百万 token」。
# 所有对外接口都必须带回这个字段，前端不得自行假设量级。
TOKEN_QUOTA_UNIT = "token"


def _datetime(at_ms: int) -> datetime:
    return datetime.fromtimestamp(at_ms / 1000, BUSINESS_TZ)


def _ms(value: datetime) -> int:
    return int(value.timestamp() * 1000)


def period_bounds(period: str, at_ms: int) -> tuple[int, int]:
    current = _datetime(at_ms)
    if period == "day":
        start = current.replace(hour=0, minute=0, second=0, microsecond=0)
        end = start + timedelta(days=1)
    elif period == "week":
        midnight = current.replace(hour=0, minute=0, second=0, microsecond=0)
        start = midnight - timedelta(days=midnight.weekday())
        end = start + timedelta(days=7)
    elif period == "month":
        start = current.replace(day=1, hour=0, minute=0, second=0, microsecond=0)
        end = start.replace(year=start.year + 1, month=1) if start.month == 12 else start.replace(month=start.month + 1)
    else:
        raise ValueError("未知配额周期")
    return _ms(start), _ms(end)


def _balance_dict(row) -> dict:
    result = dict(row)
    result["available"] = row["granted"] - row["consumed"]
    return result


class QuotaService:
    def __init__(self, db) -> None:
        self.db = db

    @staticmethod
    def ensure_period(connection, org_id: str, unit: str, at_ms: int) -> dict:
        entitlements = connection.execute(
            """SELECT e.id AS entitlement_id,e.source_order_id,p.* FROM mt_entitlements e
            JOIN mt_plans p ON p.code=e.plan_code AND p.version=e.plan_version
            WHERE e.org_id=? AND e.status='active' AND e.starts_at_ms<=?
              AND (e.ends_at_ms IS NULL OR e.ends_at_ms>?)
            ORDER BY e.created_at_ms DESC,e.id DESC""",
            (org_id, at_ms, at_ms),
        ).fetchall()
        if not entitlements:
            raise ApiError(409, "QUOTA_NOT_CONFIGURED", "当前周期没有有效配额权益")
        period = entitlements[0]["quota_period"]
        start, end = period_bounds(period, at_ms)
        prefix = "token" if unit == "token" else "edg"
        connection.execute(
            """INSERT INTO mt_quota_balances
            (org_id,unit,period_start_ms,period_end_ms,granted,consumed,soft_limit,hard_limit,overage_policy,updated_at_ms)
            VALUES(?,?,?,?,0,0,?,?,?,?) ON CONFLICT DO NOTHING""",
            (org_id, unit, start, end, entitlements[0][f"{prefix}_soft_limit"],
             entitlements[0][f"{prefix}_hard_limit"], entitlements[0][f"{prefix}_overage_policy"], at_ms),
        )
        for entitlement in entitlements:
            amount = entitlement[f"{prefix}_quota"]
            source_id = f"{entitlement['source_order_id']}:{start}"
            cursor = connection.execute(
                """INSERT INTO mt_quota_ledger
                (id,org_id,unit,period_start_ms,reason,source_type,source_id,
                 granted_delta,consumed_delta,delta,created_at_ms)
                VALUES(?,?,?,?, 'grant','period',?,?,0,?,?) ON CONFLICT DO NOTHING""",
                (new_id(), org_id, unit, start, source_id, amount, amount, at_ms),
            )
            if cursor.rowcount == 1:
                connection.execute(
                    """UPDATE mt_quota_balances SET granted=granted+?,updated_at_ms=?
                    WHERE org_id=? AND unit=? AND period_start_ms=?""",
                    (amount, at_ms, org_id, unit, start),
                )
        # 多权益叠加：同一周期可能同时有试用与购买两条有效权益（注册试用 +
        # 首月购买）。余额行的 soft/hard 上限必须覆盖总额度，否则 granted 已到
        # 3_300_000、hard_limit 仍钉在先建行的 300_000，购买额度消费不到。
        # 单权益时求和结果就是该权益自身的上限，行为与原来一字不差。
        soft_total = sum(int(item[f"{prefix}_soft_limit"]) for item in entitlements)
        hard_total = sum(int(item[f"{prefix}_hard_limit"]) for item in entitlements)
        policies = {item[f"{prefix}_overage_policy"] for item in entitlements}
        if len(policies) == 1:
            connection.execute(
                """UPDATE mt_quota_balances SET soft_limit=?,hard_limit=?,overage_policy=?,updated_at_ms=?
                WHERE org_id=? AND unit=? AND period_start_ms=?""",
                (soft_total, hard_total, policies.pop(), at_ms, org_id, unit, start),
            )
        else:
            connection.execute(
                """UPDATE mt_quota_balances SET soft_limit=?,hard_limit=?,updated_at_ms=?
                WHERE org_id=? AND unit=? AND period_start_ms=?""",
                (soft_total, hard_total, at_ms, org_id, unit, start),
            )
        row = connection.execute(
            "SELECT * FROM mt_quota_balances WHERE org_id=? AND unit=? AND period_start_ms=?",
            (org_id, unit, start),
        ).fetchone()
        return _balance_dict(row)

    @staticmethod
    def _record_metering(connection, *, org_id: str, unit: str, period_start_ms: int,
                         state: str, traffic_class: str, source_id: str, usage_amount: int | None,
                         saved_amount: int | None, host_rounds: int | None, at_ms: int) -> str:
        metering_id = new_id()
        cursor = connection.execute(
            """INSERT INTO mt_metering_ledger
            (id,org_id,unit,period_start_ms,state,traffic_class,source_id,
             usage_amount,saved_amount,host_known_model_tool_rounds,created_at_ms)
            VALUES(?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT DO NOTHING""",
            (metering_id, org_id, unit, period_start_ms, state, traffic_class, source_id,
             usage_amount, saved_amount, host_rounds, at_ms),
        )
        if cursor.rowcount == 0:
            row = connection.execute(
                """SELECT * FROM mt_metering_ledger WHERE org_id=? AND unit=? AND traffic_class=? AND source_id=?""",
                (org_id, unit, traffic_class, source_id),
            ).fetchone()
            actual = (row["state"], row["usage_amount"], row["saved_amount"], row["host_known_model_tool_rounds"])
            expected = (state, usage_amount, saved_amount, host_rounds)
            if actual != expected:
                raise ApiError(409, "IDEMPOTENCY_CONFLICT", "同一计量来源对应了不同事实")
            metering_id = str(row["id"])
        return metering_id

    def consume(self, user_id: str, org_id: str, unit: str, amount: int | None, usage_id: str, *,
                now_ms: int | None = None, metering_state: str = "METERED",
                saved_amount: int | None = None, host_known_model_tool_rounds: int | None = None,
                traffic_class: str = "production", checkpoint_id: str | None = None,
                event: dict | None = None) -> dict:
        if unit not in {"token", "edg_cache"} or not usage_id:
            raise ApiError(422, "QUOTA_USAGE_INVALID", "计费单元与 usage_id 必须有效")
        if metering_state not in {"METERED", "NOT_EVALUATED", "NATIVE_NO_DECISION", "UNMETERED"}:
            raise ApiError(422, "METERING_STATE_INVALID", "未知计量状态")
        if traffic_class not in {"production", "asset_download", "public_race"}:
            raise ApiError(422, "TRAFFIC_CLASS_INVALID", "未知流量类型")
        if traffic_class != "production" and (saved_amount is not None or host_known_model_tool_rounds is not None):
            raise ApiError(422, "PRODUCTION_METRIC_FORBIDDEN", "非生产流量不得携带生产节省或覆盖分母")
        if saved_amount is not None and saved_amount < 0:
            raise ApiError(422, "SAVED_AMOUNT_INVALID", "节省量不能为负")
        if host_known_model_tool_rounds is not None and host_known_model_tool_rounds < 0:
            raise ApiError(422, "HOST_ROUNDS_INVALID", "宿主已知轮次不能为负")
        at = now_ms if now_ms is not None else globals()["now_ms"]()
        source_id = checkpoint_id or usage_id
        with self.db.transaction() as connection:
            require_membership(connection, user_id, org_id)
            normalized_event = normalize_event(event, at_ms=at)
            if metering_state != "METERED":
                if amount is not None:
                    raise ApiError(422, "UNMETERED_AMOUNT_FORBIDDEN", "非计量状态不得把未知用量写成数字")
                entitlement = connection.execute(
                    """SELECT p.quota_period FROM mt_entitlements e JOIN mt_plans p ON p.code=e.plan_code
                    WHERE e.org_id=? ORDER BY e.created_at_ms DESC LIMIT 1""", (org_id,),
                ).fetchone()
                start, _ = period_bounds(entitlement["quota_period"] if entitlement else "month", at)
                previous = connection.execute(
                    "SELECT * FROM mt_metering_ledger WHERE org_id=? AND unit=? AND traffic_class=? AND source_id=?",
                    (org_id, unit, traffic_class, source_id),
                ).fetchone()
                if previous is not None:
                    if previous["state"] != metering_state:
                        raise ApiError(409, "IDEMPOTENCY_CONFLICT", "同一计量来源对应了不同状态")
                    insert_event(
                        connection, org_id=org_id, user_id=user_id, unit=unit,
                        traffic_class=traffic_class, state=metering_state, usage_id=usage_id,
                        source_id=source_id, period_start_ms=previous["period_start_ms"],
                        usage_amount=None, at_ms=at, normalized=normalized_event,
                        metering_id=previous["id"],
                    )
                    return {**dict(previous), "effect": metering_state, "billed": False, "duplicate": True}
                if normalized_event["request_id"]:
                    replay = find_request_replay(
                        connection, org_id=org_id, unit=unit,
                        request_id=normalized_event["request_id"],
                    )
                    if replay is not None:
                        if (
                            str(replay["usage_id"]) != usage_id or replay["state"] != metering_state
                            or replay["user_id"] != user_id or replay["traffic_class"] != traffic_class
                            or not same_event_facts(replay, normalized_event, None)
                        ):
                            raise ApiError(409, "IDEMPOTENCY_CONFLICT", "同一 request_id 对应了不同非计量事实或业务上下文")
                        return {
                            "effect": metering_state, "billed": False, "duplicate": True,
                            "period_start_ms": replay["period_start_ms"],
                            "usage_amount": None, "saved_amount": None,
                        }
                metering_id = self._record_metering(
                    connection, org_id=org_id, unit=unit, period_start_ms=start, state=metering_state,
                    traffic_class=traffic_class, source_id=source_id, usage_amount=None,
                    saved_amount=None, host_rounds=None, at_ms=at,
                )
                insert_event(
                    connection, org_id=org_id, user_id=user_id, unit=unit,
                    traffic_class=traffic_class, state=metering_state, usage_id=usage_id,
                    source_id=source_id, period_start_ms=start, usage_amount=None, at_ms=at,
                    normalized=normalized_event, metering_id=metering_id,
                )
                return {"effect": metering_state, "billed": False, "duplicate": False,
                        "period_start_ms": start, "usage_amount": None, "saved_amount": None}
            if amount is None or amount <= 0:
                raise ApiError(422, "QUOTA_USAGE_INVALID", "正常计量的用量必须为正整数")
            # usage_id 的唯一键包含账期；request_id 是上游重放键，必须在
            # 可能进入新账期扣减前先跨账期查重，否则同一上游请求会重复扣
            # 配额、重复统计。旧调用没有 request_id 时仍走原有 usage_id 语义。
            if normalized_event["request_id"]:
                replay = find_request_replay(
                    connection, org_id=org_id, unit=unit,
                    request_id=normalized_event["request_id"],
                )
                if replay is not None:
                    if str(replay["usage_id"]) != usage_id:
                        raise ApiError(
                            409, "REQUEST_ID_REPLAY_CONFLICT",
                            "同一 request_id 已对应不同 usage_id，拒绝重复计费与统计",
                        )
                    measurement = connection.execute(
                        """SELECT state,usage_amount,saved_amount,host_known_model_tool_rounds
                           FROM mt_metering_ledger WHERE id=?""",
                        (replay["metering_id"],),
                    ).fetchone()
                    expected = ("METERED", amount, saved_amount, host_known_model_tool_rounds)
                    if (
                        replay["user_id"] != user_id or replay["traffic_class"] != traffic_class
                        or measurement is None
                        or (measurement["state"], measurement["usage_amount"],
                            measurement["saved_amount"], measurement["host_known_model_tool_rounds"]) != expected
                        or not same_event_facts(replay, normalized_event, amount)
                    ):
                        raise ApiError(409, "IDEMPOTENCY_CONFLICT", "同一 request_id 对应了不同用户、计量事实、用量、业务上下文或金额")
                    return {
                        "org_id": org_id, "unit": unit,
                        "period_start_ms": replay["period_start_ms"],
                        "period_end_ms": None, "granted": None, "consumed": None,
                        "soft_limit": None, "hard_limit": None, "overage_policy": None,
                        "available": None, "effect": "allow", "billed": True,
                        "duplicate": True, "usage_event_id": replay["id"],
                    }
            balance = self.ensure_period(connection, org_id, unit, at)
            previous = connection.execute(
                """SELECT consumed_delta,period_start_ms FROM mt_quota_ledger
                WHERE org_id=? AND unit=? AND period_start_ms=? AND source_type='usage' AND source_id=?""",
                (org_id, unit, balance["period_start_ms"], usage_id),
            ).fetchone()
            if previous is not None:
                if previous["consumed_delta"] != amount:
                    raise ApiError(409, "IDEMPOTENCY_CONFLICT", "同一 usage_id 对应了不同用量")
                measurement = connection.execute(
                    """SELECT id,period_start_ms,state,usage_amount,saved_amount,host_known_model_tool_rounds
                    FROM mt_metering_ledger
                    WHERE org_id=? AND unit=? AND traffic_class=? AND source_id=?""",
                    (org_id, unit, traffic_class, source_id),
                ).fetchone()
                expected = ("METERED", amount, saved_amount, host_known_model_tool_rounds)
                if measurement is None or (
                    measurement["state"], measurement["usage_amount"], measurement["saved_amount"],
                    measurement["host_known_model_tool_rounds"],
                ) != expected:
                    raise ApiError(409, "IDEMPOTENCY_CONFLICT", "同一 usage_id 对应了不同计量事实")
                insert_event(
                    connection, org_id=org_id, user_id=user_id, unit=unit,
                    traffic_class=traffic_class, state=metering_state, usage_id=usage_id,
                    source_id=source_id, period_start_ms=measurement["period_start_ms"],
                    usage_amount=amount, at_ms=at, normalized=normalized_event,
                    metering_id=measurement["id"],
                )
                return {**balance, "effect": "allow", "billed": True, "duplicate": True}
            enough = balance["available"] >= amount and balance["consumed"] + amount <= balance["hard_limit"]
            if not enough:
                policy = balance["overage_policy"]
                if policy == "reject":
                    raise ApiError(409, "QUOTA_EXCEEDED", "配额不足，未执行也未扣减")
                if policy == "throttle":
                    return {**balance, "effect": "throttle", "billed": False, "retry_after_ms": balance["period_end_ms"] - at}
                return {**balance, "effect": "degrade", "billed": False, "route": "local"}
            cursor = connection.execute(
                """UPDATE mt_quota_balances SET consumed=consumed+?,updated_at_ms=?
                WHERE org_id=? AND unit=? AND period_start_ms=?
                  AND granted-consumed>=? AND consumed+?<=hard_limit""",
                (amount, at, org_id, unit, balance["period_start_ms"], amount, amount),
            )
            if cursor.rowcount != 1:
                raise ApiError(409, "QUOTA_EXCEEDED", "并发扣减后配额不足")
            connection.execute(
                """INSERT INTO mt_quota_ledger
                (id,org_id,unit,period_start_ms,reason,source_type,source_id,
                 granted_delta,consumed_delta,delta,created_at_ms)
                VALUES(?,?,?,?, 'consumption','usage',?,0,?,?,?)""",
                (new_id(), org_id, unit, balance["period_start_ms"], usage_id, amount, -amount, at),
            )
            metering_id = self._record_metering(
                connection, org_id=org_id, unit=unit, period_start_ms=balance["period_start_ms"],
                state=metering_state, traffic_class=traffic_class, source_id=source_id,
                usage_amount=amount, saved_amount=saved_amount,
                host_rounds=host_known_model_tool_rounds, at_ms=at,
            )
            insert_event(
                connection, org_id=org_id, user_id=user_id, unit=unit,
                traffic_class=traffic_class, state=metering_state, usage_id=usage_id,
                source_id=source_id, period_start_ms=balance["period_start_ms"],
                usage_amount=amount, at_ms=at, normalized=normalized_event,
                metering_id=metering_id,
            )
            updated = connection.execute(
                "SELECT * FROM mt_quota_balances WHERE org_id=? AND unit=? AND period_start_ms=?",
                (org_id, unit, balance["period_start_ms"]),
            ).fetchone()
            return {**_balance_dict(updated), "effect": "allow", "billed": True, "duplicate": False,
                    "soft_limit_exceeded": updated["consumed"] > updated["soft_limit"]}

    def report(self, org_id: str, unit: str) -> dict:
        with self.db.connection() as connection:
            row = connection.execute(
                """SELECT * FROM mt_metering_report WHERE org_id=? AND unit=?
                ORDER BY period_start_ms DESC LIMIT 1""", (org_id, unit),
            ).fetchone()
        if row is None:
            return {"usage_amount": None, "saved_amount": None, "savings_display": "NO_DATA",
                    "host_known_model_tool_rounds": 0, "unmetered_events": 0}
        result = dict(row)
        result["savings_display"] = (
            "UNKNOWN_PARTIAL_COVERAGE" if row["unmetered_events"] else (row["saved_amount"] or 0)
        )
        return result

    @staticmethod
    def recover_grant(connection, order, plan, at_ms: int) -> None:
        for unit, prefix in (("token", "token"), ("edg_cache", "edg")):
            start, _ = period_bounds(plan["quota_period"], at_ms)
            balance = connection.execute(
                "SELECT * FROM mt_quota_balances WHERE org_id=? AND unit=? AND period_start_ms=?",
                (order["org_id"], unit, start),
            ).fetchone()
            if balance is None:
                continue
            # 退款只回收「未使用」的额度：按 granted 全量扣减会让 granted < consumed，
            # 余额变负并吞掉下一次购买的额度。已消耗部分无法追回，只能留在账上。
            unused = max(int(balance["granted"]) - int(balance["consumed"]), 0)
            amount = min(int(plan[f"{prefix}_quota"]), unused)
            if amount <= 0:
                continue
            cursor = connection.execute(
                """INSERT INTO mt_quota_ledger
                (id,org_id,unit,period_start_ms,reason,source_type,source_id,
                 granted_delta,consumed_delta,delta,created_at_ms)
                VALUES(?,?,?,?, 'refund','refund',?,?,0,?,?) ON CONFLICT DO NOTHING""",
                (new_id(), order["org_id"], unit, start, order["id"], -amount, -amount, at_ms),
            )
            if cursor.rowcount == 1:
                updated = connection.execute(
                    """UPDATE mt_quota_balances SET granted=granted-?,updated_at_ms=?
                    WHERE org_id=? AND unit=? AND period_start_ms=? AND granted-consumed>=?""",
                    (amount, at_ms, order["org_id"], unit, start, amount),
                )
                if updated.rowcount != 1:
                    raise ApiError(409, "QUOTA_REFUND_CONFLICT", "退款回收会破坏账本，请走人工冲正")
