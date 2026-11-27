"""三段式计量：reserve → settle → refund。

* reserve：只冻结，不动账；同时检查套餐 token 与钱包余额，防止超支。
* settle：按上游真实 usage 入账（token 消耗 + 钱包扣款），幂等键 = request_id。
* refund：释放未用完的冻结额度，并可冲正已结算金额；同样幂等。

金额在网关侧一律用整数微单位；钱包账本用「分」，换算向上取整。
"""
from __future__ import annotations

from typing import Any

from app.billing import accounts
from app.errors import ApiError
from app.multitenant.util import now_ms

from .pricing import to_minor, wallet_micros as _wallet_micros
from .store import reservation_for

# HARDCODED-CONSTANTS
# 余量下界：可用额度不允许为负，0 表示「已用尽」。
ZERO_TOKENS = 0


def _current_quota(connection, org_id: str, at_ms: int) -> Any:
    return connection.execute(
        """SELECT * FROM mt_quota_balances
        WHERE org_id=? AND unit='token' AND period_start_ms<=? AND period_end_ms>?
        ORDER BY period_start_ms DESC LIMIT 1""",
        (org_id, at_ms, at_ms),
    ).fetchone()


def _token_holds(connection, org_id: str, period_start_ms: int) -> int:
    row = connection.execute(
        """SELECT COALESCE(SUM(reserved_tokens-settled_tokens-refunded_tokens),0) AS held
        FROM gw_reservations WHERE org_id=? AND period_start_ms=? AND state='reserved'""",
        (org_id, period_start_ms),
    ).fetchone()
    return int(row["held"] or 0)


def _money_holds(connection, org_id: str) -> int:
    row = connection.execute(
        """SELECT COALESCE(SUM(reserved_minor-settled_minor-refunded_minor),0) AS held
        FROM gw_reservations WHERE org_id=? AND state='reserved'""",
        (org_id,),
    ).fetchone()
    return int(row["held"] or 0)


def _quota_covered_tokens(connection, row, tokens: int) -> int:
    """本次结算里由套餐额度承担的 token 数；超额部分留给钱包。"""
    if tokens <= 0 or not row["period_start_ms"]:
        return 0
    balance = connection.execute(
        """SELECT * FROM mt_quota_balances
        WHERE org_id=? AND unit='token' AND period_start_ms=?""",
        (row["org_id"], int(row["period_start_ms"])),
    ).fetchone()
    if balance is None:
        return 0
    capacity = int(balance["granted"])
    if balance["overage_policy"] == "reject":
        capacity = min(capacity, int(balance["hard_limit"]))
    return max(ZERO_TOKENS, min(tokens, capacity - int(balance["consumed"])))


def reserve(connection, *, request_id: str, org_id: str, key_id: str,
            tokens: int, micros: int, at_ms: int | None = None) -> dict[str, Any]:
    at = at_ms if at_ms is not None else now_ms()
    tokens = max(0, int(tokens))
    micros = max(0, int(micros))
    existing = reservation_for(connection, request_id)
    if existing is not None:
        # request_id 由调用方提供，必须按组织隔离：命中别的组织的预扣记录时
        # 既不能当幂等返回（会泄露他人用量），也不能静默跳过计费。
        if existing["org_id"] != org_id:
            raise ApiError(409, "IDEMPOTENCY_CONFLICT", "该 request_id 已被其他组织使用")
        if int(existing["reserved_tokens"]) != tokens:
            raise ApiError(409, "IDEMPOTENCY_CONFLICT", "同一 request_id 的预扣 token 数不一致")
        return {**dict(existing), "duplicate": True}

    quota = _current_quota(connection, org_id, at)
    period_start = int(quota["period_start_ms"]) if quota is not None else ZERO_TOKENS
    available_tokens = 0
    if quota is not None:
        held = _token_holds(connection, org_id, period_start)
        capacity = int(quota["granted"])
        if quota["overage_policy"] == "reject":
            capacity = min(capacity, int(quota["hard_limit"]))
        available_tokens = max(ZERO_TOKENS, capacity - int(quota["consumed"]) - held)

    # 先扣套餐额度，只有超出部分才需要钱包；不要求钱包覆盖全额。
    uncovered_tokens = max(ZERO_TOKENS, tokens - available_tokens)
    minor = to_minor(_wallet_micros(micros, uncovered_tokens, tokens))
    if minor > 0:
        account = accounts.ensure_org_account(connection, org_id, at_ms=at)
        held = _money_holds(connection, org_id)
        if int(account["balance_minor"]) - held < minor:
            raise ApiError(
                402, "BALANCE_INSUFFICIENT",
                f"余额不足：本次超出套餐部分需要 {minor} 分，可用 {max(0, int(account['balance_minor']) - held)} 分",
            )

    connection.execute(
        """INSERT INTO gw_reservations
        (request_id,org_id,key_id,period_start_ms,reserved_tokens,settled_tokens,refunded_tokens,
         reserved_minor,settled_minor,refunded_minor,state,created_at_ms,updated_at_ms)
        VALUES(?,?,?,?,?,0,0,?,0,0,'reserved',?,?)""",
        (request_id, org_id, key_id, period_start, tokens, minor, at, at),
    )
    return {**dict(reservation_for(connection, request_id)), "duplicate": False}


def settle(connection, *, request_id: str, tokens: int, micros: int,
           at_ms: int | None = None) -> dict[str, Any]:
    at = at_ms if at_ms is not None else now_ms()
    tokens = max(0, int(tokens))
    micros = max(0, int(micros))
    row = reservation_for(connection, request_id)
    if row is None:
        raise ApiError(409, "RESERVATION_MISSING", "缺少预扣记录，拒绝结算")
    if row["state"] in {"settled", "refunded", "released"}:
        if row["state"] == "settled" and int(row["settled_tokens"]) != tokens:
            raise ApiError(409, "SETTLE_CONFLICT", "同一 request_id 的结算 token 数不一致")
        return {**dict(row), "duplicate": True, "overage": False}

    # Database.transaction() 使用 BEGIN IMMEDIATE，结算在同一写临界区内完成；
    # 末尾的条件更新保证同一个 request_id 只会成功结算一次。
    quota_tokens = _quota_covered_tokens(connection, row, tokens)
    if quota_tokens > 0:
        period_start = int(row["period_start_ms"])
        connection.execute(
            """INSERT INTO mt_quota_ledger
            (id,org_id,unit,period_start_ms,granted_delta,consumed_delta,delta,
             reason,source_type,source_id,created_at_ms)
            VALUES(?,?, 'token', ?, 0, ?, ?, 'consumption','usage',?,?)""",
            (f"gwq_{request_id}", row["org_id"], period_start, quota_tokens, -quota_tokens, request_id, at),
        )
        cursor = connection.execute(
            """UPDATE mt_quota_balances SET consumed=consumed+?,updated_at_ms=?
            WHERE org_id=? AND unit='token' AND period_start_ms=?""",
            (quota_tokens, at, row["org_id"], period_start),
        )
        if cursor.rowcount != 1:
            raise ApiError(409, "QUOTA_BALANCE_MISSING", "结算时额度账户不存在")

    wallet_tokens = max(ZERO_TOKENS, tokens - quota_tokens)
    wallet_minor = to_minor(_wallet_micros(micros, wallet_tokens, tokens))
    if wallet_minor > 0:
        accounts.charge(
            connection, org_id=row["org_id"], amount_minor=wallet_minor,
            idempotency_key=f"gw:{request_id}", source_type="gateway_usage",
            source_id=request_id, actor_type="system", actor_id="gateway",
            memo=f"gateway usage {request_id} ({wallet_tokens} tokens overage)", at_ms=at,
        )

    # 结算只写一次：额度扣一次、钱包扣一次；重复请求在上面的 state 检查直接返回。
    settled_row = connection.execute(
        """UPDATE gw_reservations SET settled_tokens=?,settled_minor=?,state='settled',updated_at_ms=?
        WHERE request_id=? AND state='reserved'""",
        (tokens, wallet_minor, at, request_id),
    )
    if settled_row.rowcount != 1:
        raise ApiError(409, "SETTLE_CONFLICT", "结算状态已变化，请重试")
    return {**dict(reservation_for(connection, request_id)), "duplicate": False,
            "overage": wallet_tokens > 0, "quota_tokens": quota_tokens,
            "wallet_tokens": wallet_tokens, "wallet_minor": wallet_minor}


def refund(connection, *, request_id: str, reverse_tokens: int = 0, reverse_micros: int = 0,
           at_ms: int | None = None) -> dict[str, Any]:
    """释放未用完的冻结，并按需冲正已结算部分。重复调用安全。"""
    at = at_ms if at_ms is not None else now_ms()
    row = reservation_for(connection, request_id)
    if row is None:
        raise ApiError(409, "RESERVATION_MISSING", "缺少预扣记录，拒绝退款")
    if row["state"] == "refunded":
        return {**dict(row), "duplicate": True}

    settled_tokens = int(row["settled_tokens"])
    settled_minor = int(row["settled_minor"])
    reverse_tokens = min(max(0, int(reverse_tokens)), settled_tokens)
    reverse_micros = min(max(0, int(reverse_micros)), settled_minor * 10_000)

    if reverse_tokens > 0 and row["period_start_ms"]:
        period_start = int(row["period_start_ms"])
        consumed = connection.execute(
            """SELECT consumed_delta AS quota_tokens FROM mt_quota_ledger
            WHERE org_id=? AND unit='token' AND period_start_ms=?
              AND reason='consumption' AND source_type='usage' AND source_id=?""",
            (row["org_id"], period_start, request_id),
        ).fetchone()
        quota_tokens = max(ZERO_TOKENS, int(consumed["quota_tokens"])) if consumed is not None else ZERO_TOKENS
        reverse_quota = min(reverse_tokens, quota_tokens)
        if reverse_quota > 0:
            # 冲正写成「负 consumed_delta」：delta = granted_delta - consumed_delta = +R，
            # 与余额侧 consumed -= R 严格同向。迁移 005 已放开 consumed_delta 负值，
            # 因此账本 SUM(delta) 始终等于 granted - consumed。
            connection.execute(
                """INSERT INTO mt_quota_ledger
                (id,org_id,unit,period_start_ms,granted_delta,consumed_delta,delta,
                 reason,source_type,source_id,created_at_ms)
                VALUES(?,?, 'token', ?, 0, ?, ?, 'refund','refund',?,?)""",
                (f"gwqr_{request_id}", row["org_id"], period_start,
                 -reverse_quota, reverse_quota, request_id, at),
            )
            updated = connection.execute(
                """UPDATE mt_quota_balances SET consumed=consumed-?,updated_at_ms=?
                WHERE org_id=? AND unit='token' AND period_start_ms=? AND consumed>=?""",
                (reverse_quota, at, row["org_id"], period_start, reverse_quota),
            )
            if updated.rowcount != 1:
                raise ApiError(409, "REFUND_CONFLICT", "冲正时配额已变化，请走人工核对")
            reverse_tokens = reverse_quota

    reverse_minor = min(to_minor(reverse_micros), int(row["settled_minor"]))
    if reverse_minor > 0:
        accounts.refund_to_balance(
            connection, org_id=row["org_id"], amount_minor=reverse_minor,
            idempotency_key=f"gw-refund:{request_id}", source_type="gateway_refund",
            source_id=request_id, actor_type="system", actor_id="gateway",
            memo=f"gateway refund {request_id}", at_ms=at,
        )

    released_tokens = max(0, int(row["reserved_tokens"]) - int(row["settled_tokens"]))
    released_minor = max(0, int(row["reserved_minor"]) - int(row["settled_minor"]))
    connection.execute(
        """UPDATE gw_reservations SET refunded_tokens=?,refunded_minor=?,state='refunded',updated_at_ms=?
        WHERE request_id=?""",
        (released_tokens + reverse_tokens, released_minor + reverse_minor, at, request_id),
    )
    return {**dict(reservation_for(connection, request_id)), "duplicate": False}


def quota_snapshot(connection, org_id: str, at_ms: int | None = None) -> dict[str, Any]:
    at = at_ms if at_ms is not None else now_ms()
    quota = _current_quota(connection, org_id, at)
    wallet = accounts.balance_of(connection, org_id)
    holds_tokens = _token_holds(connection, org_id, int(quota["period_start_ms"])) if quota is not None else ZERO_TOKENS
    holds_minor = _money_holds(connection, org_id)
    ledger = connection.execute(
        """SELECT * FROM mt_quota_ledger WHERE org_id=? ORDER BY created_at_ms DESC LIMIT 20""",
        (org_id,),
    ).fetchall()
    wallet_ledger = connection.execute(
        """SELECT * FROM mt_ledger_entries WHERE org_id=? ORDER BY created_at_ms DESC LIMIT 20""",
        (org_id,),
    ).fetchall()
    return {
        "org_id": org_id,
        "token": None if quota is None else {
            "period_start_ms": quota["period_start_ms"],
            "period_end_ms": quota["period_end_ms"],
            "granted": quota["granted"],
            "consumed": quota["consumed"],
            "held": holds_tokens,
            "available": max(ZERO_TOKENS, int(quota["granted"]) - int(quota["consumed"]) - holds_tokens),
            "soft_limit": quota["soft_limit"],
            "hard_limit": quota["hard_limit"],
            "overage_policy": quota["overage_policy"],
        },
        "wallet": {
            "currency": wallet["currency"],
            "balance_minor": wallet["balance_minor"],
            "held_minor": holds_minor,
            "available_minor": max(0, int(wallet["balance_minor"]) - holds_minor),
        },
        "quota_ledger": [dict(row) for row in ledger],
        "wallet_ledger": [dict(row) for row in wallet_ledger],
    }
