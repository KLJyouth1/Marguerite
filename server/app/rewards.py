"""星辰积分与重置卡。

设计边界：
* 星辰是**组织级**积分，只通过 ``mt_star_ledger`` 追加，余额表由账本汇总更新；
* 每条积分流水用 ``(org_id, kind, source_id)`` 幂等，套餐重复回调不会重复赠送；
* 重置卡只保存口令摘要，明文在发放响应里返回一次，后台列表只能看到尾号；
* 重置卡兑付把「本期已用」写回授予量，并追加一条 ``adjustment`` 配额流水，
  不删除历史消耗记录。
"""
from __future__ import annotations

import hashlib
import secrets
from typing import Any

from app.errors import ApiError
from app.multitenant.audit import write_audit
from app.multitenant.util import new_id, now_ms

CODE_ALPHABET = "ABCDEFGHJKLMNPQRSTUVWXYZ23456789"
CARD_PREFIX = "MG"

# HARDCODED-CONSTANTS
# 重置卡周期计算：时区固定东八区，周期步长至少 1，兑换码只展示后 4 位，原因截断 300 字。
REWARD_TZ_OFFSET_HOURS = 8
MIN_PERIOD_STEP = 1
DEFAULT_PERIOD_STEP = 1
CODE_SUFFIX_CHARS = 4
REASON_MAX_CHARS = 300


def _hash(code: str) -> str:
    return hashlib.sha256(code.strip().upper().encode("utf-8")).hexdigest()


def _new_code() -> str:
    def block(length: int = 4) -> str:
        return "".join(secrets.choice(CODE_ALPHABET) for _ in range(length))

    return f"{CARD_PREFIX}-{block()}-{block()}"


def _org_exists(connection, org_id: str) -> bool:
    return connection.execute("SELECT 1 FROM mt_orgs WHERE id=?", (org_id,)).fetchone() is not None


def _require_org(connection, org_id: str) -> None:
    if not _org_exists(connection, org_id):
        raise ApiError(404, "ORG_NOT_FOUND", f"组织 {org_id} 不存在")


def balance_of(connection, org_id: str) -> int:
    row = connection.execute(
        "SELECT balance FROM mt_star_balances WHERE org_id=?", (org_id,)
    ).fetchone()
    return int(row["balance"]) if row is not None else 0


def apply(
    connection,
    *,
    org_id: str,
    delta: int,
    kind: str,
    reason: str,
    source_id: str,
    actor_type: str,
    actor_id: str,
    at_ms: int | None = None,
) -> dict[str, Any]:
    """追加一笔星辰流水；``source_id`` 相同则幂等返回。"""
    _require_org(connection, org_id)
    delta = int(delta)
    if delta == 0:
        raise ApiError(422, "STAR_DELTA_INVALID", "星辰变动值不能为 0")
    at = now_ms() if at_ms is None else int(at_ms)
    cursor = connection.execute(
        """INSERT INTO mt_star_ledger
        (id,org_id,delta,kind,reason,source_id,actor_type,actor_id,created_at_ms)
        VALUES(?,?,?,?,?,?,?,?,?) ON CONFLICT(org_id,kind,source_id) DO NOTHING""",
        (new_id(), org_id, delta, kind, reason[:REASON_MAX_CHARS], source_id[:200], actor_type, actor_id, at),
    )
    if cursor.rowcount != 1:
        return {
            "duplicate": True,
            "org_id": org_id,
            "balance": balance_of(connection, org_id),
            "delta": 0,
        }
    # 原子增减：PostgreSQL READ COMMITTED 下先读后写会丢更新，这里用
    # ``balance=balance+?`` 并在 WHERE 里守住非负约束，再回读用于审计。
    connection.execute(
        """INSERT INTO mt_star_balances(org_id,balance,updated_at_ms)
        VALUES(?,0,?) ON CONFLICT(org_id) DO NOTHING""",
        (org_id, at),
    )
    updated = connection.execute(
        """UPDATE mt_star_balances SET balance=balance+?,updated_at_ms=?
        WHERE org_id=? AND balance+?>=0""",
        (delta, at, org_id, delta),
    )
    if updated.rowcount != 1:
        raise ApiError(409, "STAR_BALANCE_INSUFFICIENT", "星辰余额不足，不能扣成负数")
    after = balance_of(connection, org_id)
    current = after - delta
    write_audit(
        connection, org_id=org_id, actor_type=actor_type, actor_id=actor_id,
        action=f"stars.{kind}", object_type="star_ledger", object_id=source_id,
        before={"balance": current}, after={"balance": after, "delta": delta, "reason": reason[:REASON_MAX_CHARS]},
        at_ms=at,
    )
    return {"duplicate": False, "org_id": org_id, "balance": current + delta, "delta": delta}


def grant_plan_rewards(connection, *, org_id: str, plan, order_id: str, at_ms: int) -> dict[str, Any]:
    """订单支付成功后发放套餐内的月度星辰与重置卡；按订单号幂等。

    ``reset_card_period='none'`` 时订单不再附赠重置卡，避免后台关掉发卡后
    购买路径仍然发卡，造成「配置只存不生效」。
    """
    stars = int(plan["monthly_stars"] or 0) if "monthly_stars" in plan.keys() else 0
    cards = int(plan["monthly_reset_cards"] or 0) if "monthly_reset_cards" in plan.keys() else 0
    period = str(_row_get(plan, "reset_card_period", "month") or "month")
    result: dict[str, Any] = {"stars": 0, "cards": []}
    if stars > 0:
        applied = apply(
            connection, org_id=org_id, delta=stars, kind="plan",
            reason=f"套餐 {plan['code']} 月度赠送", source_id=order_id,
            actor_type="system", actor_id="payment", at_ms=at_ms,
        )
        result["stars"] = stars
        result["stars_duplicate"] = bool(applied["duplicate"])
    if cards > 0 and period != "none":
        # once = 仅首单：续费不再重复附赠；周期任务也会据已有计划卡跳过。
        if period == "once":
            existing = connection.execute(
                "SELECT COUNT(*) AS n FROM mt_reset_cards WHERE org_id=? AND source='plan'",
                (org_id,),
            ).fetchone()
            if int(existing["n"] if existing is not None else 0) > 0:
                return result
        result["cards"] = issue_cards(
            connection, org_id=org_id, count=cards, reason=f"套餐 {plan['code']} 月度赠送",
            actor="payment", source="plan", source_id=order_id, at_ms=at_ms,
        )
    return result


def _row_get(row, key: str, default=None):
    try:
        return row[key]
    except (KeyError, IndexError, TypeError):
        return default


def plan_period_key(
    period: str,
    at_ms: int,
    interval: int = 1,
    anchor_ms: int | None = None,
) -> str | None:
    """把「发放周期」折算成幂等键的一部分（东八区口径，与账期一致）。

    * day/week/month/quarter/year 是**自然周期**，``interval`` 表示每 N 个周期发一次；
    * rolling 是**滑动窗口**，``interval`` 表示窗口天数，``anchor_ms`` 是窗口起点
      （按组织首次获得该档位权益的时间，见 ``_org_anchor_ms``）；
    * once 只发一次；none 表示该档位不发放周期重置卡。
    """
    from datetime import date, datetime, timedelta, timezone

    value = str(period or "month")
    if value == "none":
        return None
    if value == "once":
        return "once"
    step = max(MIN_PERIOD_STEP, int(interval or DEFAULT_PERIOD_STEP))
    at = int(at_ms)
    if value == "rolling":
        anchor = int(anchor_ms if anchor_ms is not None else at)
        if at < anchor:
            return None
        window_ms = step * 86_400_000
        return f"rolling:{anchor}:{(at - anchor) // window_ms}"
    moment = datetime.fromtimestamp(at / 1000, tz=timezone(timedelta(hours=8)))
    today = moment.date()
    if value == "day":
        return f"day:{(today - date(2000, 1, 1)).days // step}"
    if value == "week":
        # 以 2000-01-03（周一）为周起点，避免周界随月份漂移。
        return f"week:{(today - date(2000, 1, 3)).days // 7 // step}"
    if value == "month":
        index = (moment.year - 2000) * 12 + (moment.month - 1)
        return f"month:{index // step}"
    if value == "quarter":
        index = (moment.year - 2000) * 4 + (moment.month - 1) // 3
        return f"quarter:{index // step}"
    if value == "year":
        return f"year:{(moment.year - 2000) // step}"
    return None


def period_bounds_for(
    period: str,
    at_ms: int,
    interval: int = 1,
    anchor_ms: int | None = None,
) -> tuple[int, int | None] | None:
    """返回当前发放窗口的 ``[start, end)`` 毫秒；once 返回 ``(0, None)`` 表示全时段。

    与 ``plan_period_key`` 共用同一套周期编号，保证「周期键」与「窗口」不打架：
    购买时已经发放过重置卡的周期，周期任务不再补发第二批。
    """
    from datetime import date, datetime, timedelta, timezone

    value = str(period or "month")
    if value == "none":
        return None
    if value == "once":
        return (0, None)
    step = max(MIN_PERIOD_STEP, int(interval or DEFAULT_PERIOD_STEP))
    at = int(at_ms)
    tz = timezone(timedelta(hours=REWARD_TZ_OFFSET_HOURS))
    if value == "rolling":
        anchor = int(anchor_ms if anchor_ms is not None else at)
        if at < anchor:
            return None
        window_ms = step * 86_400_000
        index = (at - anchor) // window_ms
        start = anchor + index * window_ms
        return (start, start + window_ms)
    moment = datetime.fromtimestamp(at / 1000, tz=tz)
    today = moment.date()

    def ms(day: date) -> int:
        return int(datetime(day.year, day.month, day.day, tzinfo=tz).timestamp() * 1000)

    if value == "day":
        base = date(2000, 1, 1)
        start_day = base + timedelta(days=((today - base).days // step) * step)
        return (ms(start_day), ms(start_day + timedelta(days=step)))
    if value == "week":
        base = date(2000, 1, 3)
        start_day = base + timedelta(days=(((today - base).days // 7) // step) * step * 7)
        return (ms(start_day), ms(start_day + timedelta(days=7 * step)))
    if value == "month":
        index = (((moment.year - 2000) * 12 + (moment.month - 1)) // step) * step
        year, month = 2000 + index // 12, index % 12 + 1
        end_index = index + step
        end_year, end_month = 2000 + end_index // 12, end_index % 12 + 1
        return (ms(date(year, month, 1)), ms(date(end_year, end_month, 1)))
    if value == "quarter":
        index = (((moment.year - 2000) * 4 + (moment.month - 1) // 3) // step) * step
        year, month = 2000 + index // 4, (index % 4) * 3 + 1
        end_index = index + step
        end_year, end_month = 2000 + end_index // 4, (end_index % 4) * 3 + 1
        return (ms(date(year, month, 1)), ms(date(end_year, end_month, 1)))
    if value == "year":
        index = ((moment.year - 2000) // step) * step
        return (ms(date(2000 + index, 1, 1)), ms(date(2000 + index + step, 1, 1)))
    return None


def _org_anchor_ms(connection, org_id: str, plan_code: str, at_ms: int) -> int:
    """滑动窗口起点：优先取该组织当前计划的最早有效权益，其次试用，再退到组织创建时间。"""
    for table in ("mt_entitlements", "mt_trials"):
        try:
            row = connection.execute(
                f"""SELECT MIN(starts_at_ms) AS started FROM {table}
                WHERE org_id=? AND plan_code=? AND status='active' AND starts_at_ms<=?""",
                (org_id, plan_code, at_ms),
            ).fetchone()
        except Exception:  # noqa: BLE001 - 老库没有试用表时退到下一来源
            continue
        started = _row_get(row, "started") if row is not None else None
        if started is not None:
            return int(started)
    try:
        row = connection.execute("SELECT created_at_ms AS created FROM mt_orgs WHERE id=?", (org_id,)).fetchone()
        created = _row_get(row, "created") if row is not None else None
        if created is not None:
            return int(created)
    except Exception:  # noqa: BLE001
        pass
    return int(at_ms)


def grant_period_cards(
    connection,
    *,
    org_id: str,
    plan,
    at_ms: int | None = None,
    dry_run: bool = False,
    anchor_ms: int | None = None,
) -> dict[str, Any]:
    """按档位配置给组织发放**本周期**的重置卡（可重入）。

    发放键 ``plan-period:<plan>:<period_key>`` 与 ``mt_reset_cards`` 的
    ``(org_id, source_id, source_index)`` 唯一约束共同保证同一周期只发一次；
    重复调用返回 ``duplicate=True``，不产生第二批发卡。

    ``reset_card_interval`` 同时承载两种语义：自然周期下是「每 N 个周期」，
    滑动窗口下是「窗口天数」。滑动窗口的起点取组织首次获得该档位权益的时间，
    因此同一个组织不会因为后台改配置而在同一时间被重复发卡。
    """
    _require_org(connection, org_id)
    at = now_ms() if at_ms is None else int(at_ms)
    period = str(_row_get(plan, "reset_card_period", "month") or "month")
    count = int(_row_get(plan, "monthly_reset_cards", 0) or 0)
    interval = max(MIN_PERIOD_STEP, int(_row_get(plan, "reset_card_interval", DEFAULT_PERIOD_STEP) or DEFAULT_PERIOD_STEP))
    code = str(_row_get(plan, "code", "") or "")
    anchor = None
    if period == "rolling":
        anchor = int(anchor_ms) if anchor_ms is not None else _org_anchor_ms(connection, org_id, code, at)
    key = plan_period_key(period, at, interval, anchor)
    result: dict[str, Any] = {
        "org_id": org_id, "plan_code": code, "period": period, "interval": interval,
        "anchor_ms": anchor, "period_key": key, "count": count, "dry_run": bool(dry_run),
        "issued": [], "duplicate": False, "skipped": "",
    }
    if key is None:
        result["skipped"] = "period_none"
        return result
    if count <= 0:
        result["skipped"] = "count_zero"
        return result
    # 购买套餐时已经发过本周期重置卡：周期任务不补发第二批。
    # once 表示「仅一次」，所以查全时段；其它周期只查当前窗口。
    bounds = period_bounds_for(period, at, interval, anchor)
    if bounds is not None:
        start, end = bounds
        if end is None:
            granted = connection.execute(
                "SELECT COUNT(*) AS n FROM mt_reset_cards WHERE org_id=? AND source='plan'",
                (org_id,),
            ).fetchone()
        else:
            granted = connection.execute(
                """SELECT COUNT(*) AS n FROM mt_reset_cards
                WHERE org_id=? AND source='plan' AND created_at_ms>=? AND created_at_ms<?""",
                (org_id, start, end),
            ).fetchone()
        if int(granted["n"] if granted is not None else 0) > 0:
            result["duplicate"] = True
            result["skipped"] = "already_granted_by_order"
            return result
    source_id = f"plan-period:{code}:{key}"
    existing = connection.execute(
        "SELECT COUNT(*) AS n FROM mt_reset_cards WHERE org_id=? AND source_id=?",
        (org_id, source_id),
    ).fetchone()
    if int(existing["n"] if existing is not None else 0) > 0:
        result["duplicate"] = True
        return result
    if dry_run:
        return result
    result["issued"] = issue_cards(
        connection, org_id=org_id, count=count,
        reason=f"套餐 {code} · {key} 周期发放",
        actor="system:period", source="plan-period", source_id=source_id,
        at_ms=at,
    )
    return result


def issue_cards(
    connection,
    *,
    org_id: str,
    count: int,
    reason: str,
    actor: str,
    source: str = "admin",
    source_id: str | None = None,
    expires_at_ms: int | None = None,
    at_ms: int | None = None,
) -> list[dict[str, Any]]:
    _require_org(connection, org_id)
    count = int(count)
    if count < 1 or count > 100:
        raise ApiError(422, "RESET_CARD_COUNT_INVALID", "单次发放 1–100 张重置卡")
    at = now_ms() if at_ms is None else int(at_ms)
    batch_id = source_id or f"admin-{new_id()}"
    issued: list[dict[str, Any]] = []
    for index in range(count):
        card_id = new_id()
        code = _new_code()
        connection.execute(
            """INSERT INTO mt_reset_cards
            (id,org_id,code_hash,code_hint,status,source,source_id,source_index,reason,
             created_by,created_at_ms,expires_at_ms,redeemed_at_ms,redeemed_by)
            VALUES(?,?,?,?,'issued',?,?,?,?,?,?,?,NULL,NULL)""",
            (card_id, org_id, _hash(code), code[-CODE_SUFFIX_CHARS:], source, batch_id, index, reason[:REASON_MAX_CHARS],
             actor, at, expires_at_ms),
        )
        issued.append({
            "id": card_id, "org_id": org_id, "code": code, "code_hint": code[-4:],
            "status": "issued", "created_at_ms": at, "expires_at_ms": expires_at_ms,
        })
    write_audit(
        connection, org_id=org_id, actor_type="admin", actor_id=actor,
        action="reset_card.issue", object_type="reset_card_batch", object_id=batch_id,
        after={"count": count, "reason": reason[:REASON_MAX_CHARS], "source": source},
        at_ms=at,
    )
    return issued


def card_view(row: Any) -> dict[str, Any]:
    return {
        "id": row["id"],
        "org_id": row["org_id"],
        "code_hint": row["code_hint"],
        "status": row["status"],
        "source": row["source"],
        "reason": row["reason"],
        "created_by": row["created_by"],
        "created_at_ms": int(row["created_at_ms"]),
        "expires_at_ms": int(row["expires_at_ms"]) if row["expires_at_ms"] is not None else None,
        "redeemed_at_ms": int(row["redeemed_at_ms"]) if row["redeemed_at_ms"] is not None else None,
        "redeemed_by": row["redeemed_by"],
    }


def revoke_card(connection, card_id: str, *, actor: str) -> dict[str, Any]:
    """作废一张未使用的重置卡；后台两条路由共用这一份口径。"""
    row = connection.execute("SELECT * FROM mt_reset_cards WHERE id=?", (card_id,)).fetchone()
    if row is None:
        raise ApiError(404, "RESET_CARD_NOT_FOUND", "重置卡不存在")
    if row["status"] != "issued":
        raise ApiError(409, "RESET_CARD_NOT_USABLE", "只有未使用的重置卡可以作废")
    connection.execute("UPDATE mt_reset_cards SET status='revoked' WHERE id=?", (card_id,))
    write_audit(
        connection, org_id=row["org_id"], actor_type="admin", actor_id=actor,
        action="reset_card.revoke", object_type="reset_card", object_id=card_id,
        after={"status": "revoked"},
    )
    return {"id": card_id, "status": "revoked"}


def _apply_reset(connection, *, org_id: str, card, user_id: str, at: int) -> dict[str, Any]:
    """把一张重置卡兑付：写回本期已用额度，并把卡标记为已使用。"""
    periods = connection.execute(
        """SELECT * FROM mt_quota_balances
        WHERE org_id=? AND period_start_ms<=? AND period_end_ms>?
        ORDER BY unit""",
        (org_id, at, at),
    ).fetchall()
    reset: list[dict[str, Any]] = []
    for row in periods:
        consumed = int(row["consumed"])
        if consumed <= 0:
            continue
        connection.execute(
            """INSERT INTO mt_quota_ledger
            (id,org_id,unit,period_start_ms,reason,source_type,source_id,
             granted_delta,consumed_delta,delta,created_at_ms)
            VALUES(?,?,?,?,'adjustment','admin',?,?,0,?,?) ON CONFLICT DO NOTHING""",
            (new_id(), org_id, row["unit"], row["period_start_ms"],
             f"resetcard:{card['id']}:{row['unit']}", consumed, consumed, at),
        )
        # 账本记为 granted += consumed（delta 同额），余额必须同口径：
        # 保留 consumed 历史用量、只加 granted，available=granted-consumed
        # 恰好回到重置前。若再把 consumed 清零，可用额度会多出 2×consumed，
        # 且与账本 SUM(delta) 永久不一致。
        updated = connection.execute(
            """UPDATE mt_quota_balances
            SET granted=granted+?,updated_at_ms=?
            WHERE org_id=? AND unit=? AND period_start_ms=?""",
            (consumed, at, org_id, row["unit"], row["period_start_ms"]),
        )
        if updated.rowcount != 1:
            raise ApiError(409, "RESET_CARD_CONFLICT", "重置卡兑付时额度已变化，请重试")
        reset.append({"unit": row["unit"], "restored": consumed})
    if not reset:
        raise ApiError(409, "RESET_CARD_NOTHING_TO_RESET", "本期没有可重置的已用额度")
    cursor = connection.execute(
        "UPDATE mt_reset_cards SET status='redeemed',redeemed_at_ms=?,redeemed_by=? WHERE id=? AND status='issued'",
        (at, user_id, card["id"]),
    )
    if cursor.rowcount != 1:
        raise ApiError(409, "RESET_CARD_NOT_USABLE", "重置卡已被其他请求使用")
    write_audit(
        connection, org_id=org_id, actor_type="user", actor_id=user_id,
        action="reset_card.redeem", object_type="reset_card", object_id=card["id"],
        after={"reset": reset, "code_hint": card["code_hint"]}, at_ms=at,
    )
    return {"card_id": card["id"], "org_id": org_id, "reset": reset, "redeemed_at_ms": at}


def redeem_card(connection, *, org_id: str, code: str, user_id: str, at_ms: int | None = None) -> dict[str, Any]:
    _require_org(connection, org_id)
    at = now_ms() if at_ms is None else int(at_ms)
    normalized = str(code or "").strip().upper()
    if not normalized:
        raise ApiError(422, "RESET_CARD_CODE_REQUIRED", "请输入重置卡口令")
    card = connection.execute(
        "SELECT * FROM mt_reset_cards WHERE code_hash=? AND org_id=?", (_hash(normalized), org_id),
    ).fetchone()
    if card is None:
        raise ApiError(404, "RESET_CARD_NOT_FOUND", "重置卡不存在，或不属于当前组织")
    if card["status"] != "issued":
        raise ApiError(409, "RESET_CARD_NOT_USABLE", "重置卡已使用或已作废")
    if card["expires_at_ms"] is not None and int(card["expires_at_ms"]) <= at:
        raise ApiError(409, "RESET_CARD_EXPIRED", "重置卡已过期")
    return _apply_reset(connection, org_id=org_id, card=card, user_id=user_id, at=at)


def available_cards(connection, *, org_id: str, at_ms: int | None = None) -> dict[str, Any]:
    """组织当前可用的重置卡（口令本身不可回读，只给数量与到期时间）。"""
    _require_org(connection, org_id)
    at = now_ms() if at_ms is None else int(at_ms)
    rows = connection.execute(
        """SELECT id,code_hint,source,created_at_ms,expires_at_ms
        FROM mt_reset_cards
        WHERE org_id=? AND status='issued' AND (expires_at_ms IS NULL OR expires_at_ms>?)
        ORDER BY created_at_ms ASC, id ASC""",
        (org_id, at),
    ).fetchall()
    return {
        "org_id": org_id,
        "available": len(rows),
        "next_expires_at_ms": min(
            (int(row["expires_at_ms"]) for row in rows if row["expires_at_ms"] is not None),
            default=None,
        ),
        "cards": [
            {
                "id": row["id"], "code_hint": row["code_hint"], "source": row["source"],
                "created_at_ms": int(row["created_at_ms"]),
                "expires_at_ms": int(row["expires_at_ms"]) if row["expires_at_ms"] is not None else None,
            }
            for row in rows[:50]
        ],
    }


def redeem_next_card(connection, *, org_id: str, user_id: str, at_ms: int | None = None) -> dict[str, Any]:
    """不输入口令，直接使用组织最早到账的一张可用重置卡。

    适用场景：套餐周期发放与后台定向发放的卡直接进入组织卡包，
    账户侧只需要「用一张」，不必把口令从后台再抄一遍。
    """
    _require_org(connection, org_id)
    at = now_ms() if at_ms is None else int(at_ms)
    card = connection.execute(
        """SELECT * FROM mt_reset_cards
        WHERE org_id=? AND status='issued' AND (expires_at_ms IS NULL OR expires_at_ms>?)
        ORDER BY created_at_ms ASC, id ASC LIMIT 1""",
        (org_id, at),
    ).fetchone()
    if card is None:
        raise ApiError(404, "RESET_CARD_NOT_FOUND", "当前没有可用的重置卡")
    return _apply_reset(connection, org_id=org_id, card=card, user_id=user_id, at=at)


def overview(connection, *, org_id: str | None = None) -> dict[str, Any]:
    where = " WHERE org_id=?" if org_id else ""
    params: tuple[Any, ...] = (org_id,) if org_id else ()
    balances = connection.execute(
        "SELECT org_id,balance,updated_at_ms FROM mt_star_balances" + where +
        " ORDER BY balance DESC,org_id LIMIT 200", params,
    ).fetchall()
    ledger = connection.execute(
        "SELECT * FROM mt_star_ledger" + where + " ORDER BY created_at_ms DESC,id DESC LIMIT 100", params,
    ).fetchall()
    cards = connection.execute(
        "SELECT * FROM mt_reset_cards" + where + " ORDER BY created_at_ms DESC,id DESC LIMIT 100", params,
    ).fetchall()
    plans = connection.execute(
        """SELECT code,name,price_minor,token_quota,quota_period,active,
        monthly_stars,monthly_reset_cards FROM mt_plans ORDER BY code"""
    ).fetchall()
    return {
        "org_id": org_id,
        "balances": [dict(row) for row in balances],
        "ledger": [dict(row) for row in ledger],
        "cards": [card_view(row) for row in cards],
        "plans": [dict(row) for row in plans],
        "totals": {
            "stars": sum(int(row["balance"]) for row in balances),
            "issued_cards": sum(1 for row in cards if row["status"] == "issued"),
            "redeemed_cards": sum(1 for row in cards if row["status"] == "redeemed"),
        },
        "card_rule": "重置卡把当前周期「已用」写回授予量，并追加配额调整流水；历史消耗不删除。",
    }
