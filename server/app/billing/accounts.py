"""余额账户与借贷双记流水。

约定：
- 每个账户在 mt_accounts.normal_side 记录正常余额方向；
- balance_minor 以正常方向为正存储（用户余额=贷方为正，平台现金=借方为正）；
- 同一 entry_group 内借方合计必须等于贷方合计；
- idempotency_key + account_id 唯一，重复提交返回已有结果，不会二次入账。
"""
from __future__ import annotations

from app.errors import ApiError
from app.multitenant.util import new_id, now_ms

CURRENCY = "CNY"

PLATFORM_ACCOUNTS = (
    ("cash", "平台现金", "debit"),
    ("revenue", "平台收入", "credit"),
    ("marketing_expense", "营销费用", "debit"),
    ("refund_clearing", "退款待付", "credit"),
)

# HARDCODED-CONSTANTS
# 台账分页缺省：与官网/运营台的默认页大小保持一致。
DEFAULT_LEDGER_LIMIT = 200


def org_account_id(org_id: str, currency: str = CURRENCY) -> str:
    return f"org:{org_id}:{currency}"


def platform_account_id(code: str) -> str:
    return f"platform:{code}"


def _account(connection, account_id: str):
    row = connection.execute("SELECT * FROM mt_accounts WHERE id=?", (account_id,)).fetchone()
    if row is None:
        raise ApiError(500, "ACCOUNT_NOT_FOUND", f"账户不存在：{account_id}")
    return row


def ensure_platform_accounts(connection, at_ms: int | None = None) -> None:
    at = at_ms if at_ms is not None else now_ms()
    for code, name, normal_side in PLATFORM_ACCOUNTS:
        connection.execute(
            """INSERT INTO mt_accounts(id,owner_type,org_id,code,name,currency,normal_side,balance_minor,
            created_at_ms,updated_at_ms) VALUES(?,'platform',NULL,?,?,?,?,0,?,?)
            ON CONFLICT(id) DO NOTHING""",
            (platform_account_id(code), code, name, CURRENCY, normal_side, at, at),
        )


def ensure_org_account(connection, org_id: str, currency: str = CURRENCY, at_ms: int | None = None):
    at = at_ms if at_ms is not None else now_ms()
    account_id = org_account_id(org_id, currency)
    org = connection.execute("SELECT id FROM mt_orgs WHERE id=?", (org_id,)).fetchone()
    if org is None:
        raise ApiError(404, "ORG_NOT_FOUND", "组织不存在")
    connection.execute(
        """INSERT INTO mt_accounts(id,owner_type,org_id,code,name,currency,normal_side,balance_minor,
        created_at_ms,updated_at_ms) VALUES(?,'org',?,'balance',?,?, 'credit',0,?,?)
        ON CONFLICT(id) DO NOTHING""",
        (account_id, org_id, f"{org_id} 余额账户", currency, at, at),
    )
    return _account(connection, account_id)


def _normalized(row, direction: str) -> int:
    return 1 if direction == row["normal_side"] else -1


def post(connection, *, entry_group: str, idempotency_key: str, legs: list[tuple[str, str, int]],
         reason: str, source_type: str, source_id: str, actor_type: str, actor_id: str,
         memo: str = "", at_ms: int | None = None) -> dict:
    """写入一组平衡的借贷分录；返回 {entry_group, entries, balances, duplicate}。"""
    if not entry_group or not idempotency_key:
        raise ApiError(422, "LEDGER_KEY_REQUIRED", "分录组与幂等键不能为空")
    at = at_ms if at_ms is not None else now_ms()
    if not legs:
        raise ApiError(422, "LEDGER_LEGS_REQUIRED", "分录不能为空")
    for _, direction, amount in legs:
        if direction not in {"debit", "credit"} or amount <= 0:
            raise ApiError(422, "LEDGER_LEG_INVALID", "分录方向或金额无效")
    debit = sum(amount for _, direction, amount in legs if direction == "debit")
    credit = sum(amount for _, direction, amount in legs if direction == "credit")
    if debit != credit:
        raise ApiError(500, "LEDGER_UNBALANCED", f"借贷不平衡 debit={debit} credit={credit}")

    existing = connection.execute(
        "SELECT * FROM mt_ledger_entries WHERE idempotency_key=?", (idempotency_key,)
    ).fetchall()
    if existing:
        expected = {(account_id, direction, amount) for account_id, direction, amount in legs}
        actual = {(row["account_id"], row["direction"], row["amount_minor"]) for row in existing}
        if (
            expected != actual
            or any(row["entry_group"] != entry_group for row in existing)
            or any(row["source_type"] != source_type or row["source_id"] != source_id for row in existing)
        ):
            raise ApiError(409, "LEDGER_IDEMPOTENCY_CONFLICT", "同一幂等键对应了不同分录或来源")
        return {
            "entry_group": entry_group, "duplicate": True,
            "entries": [dict(row) for row in existing],
            "balances": {row["account_id"]: _account(connection, row["account_id"])["balance_minor"] for row in existing},
        }

    written = []
    for account_id, direction, amount in legs:
        account = _account(connection, account_id)
        delta = _normalized(account, direction) * amount
        if account["owner_type"] == "org":
            cursor = connection.execute(
                "UPDATE mt_accounts SET balance_minor=balance_minor+?,updated_at_ms=? WHERE id=? AND balance_minor+?>=0",
                (delta, at, account_id, delta),
            )
        else:
            cursor = connection.execute(
                "UPDATE mt_accounts SET balance_minor=balance_minor+?,updated_at_ms=? WHERE id=?",
                (delta, at, account_id),
            )
        if cursor.rowcount != 1:
            raise ApiError(409, "BALANCE_INSUFFICIENT", "余额不足，扣减未执行")
        balance_after = _account(connection, account_id)["balance_minor"]
        entry_id = new_id()
        connection.execute(
            """INSERT INTO mt_ledger_entries
            (id,entry_group,account_id,org_id,direction,amount_minor,currency,reason,source_type,
             source_id,idempotency_key,balance_after_minor,actor_type,actor_id,memo,created_at_ms)
            VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)""",
            (entry_id, entry_group, account_id, account["org_id"], direction, amount, account["currency"],
             reason, source_type, source_id, idempotency_key, balance_after, actor_type, actor_id, memo, at),
        )
        written.append({
            "id": entry_id, "account_id": account_id, "direction": direction, "amount_minor": amount,
            "balance_after_minor": balance_after,
        })
    return {
        "entry_group": entry_group, "duplicate": False, "entries": written,
        "balances": {item["account_id"]: item["balance_after_minor"] for item in written},
    }


def balance_of(connection, org_id: str, currency: str = CURRENCY) -> dict:
    account = ensure_org_account(connection, org_id, currency)
    return {
        "org_id": org_id, "currency": account["currency"],
        "balance_minor": account["balance_minor"], "available_minor": account["balance_minor"],
    }


def topup(connection, *, org_id: str, amount_minor: int, idempotency_key: str,
          actor_type: str, actor_id: str, memo: str = "", at_ms: int | None = None) -> dict:
    if amount_minor <= 0:
        raise ApiError(422, "TOPUP_AMOUNT_INVALID", "充值金额必须为正")
    at = at_ms if at_ms is not None else now_ms()
    ensure_platform_accounts(connection, at)
    ensure_org_account(connection, org_id, at_ms=at)
    return post(
        connection, entry_group=f"topup:{idempotency_key}", idempotency_key=idempotency_key,
        legs=[(platform_account_id("cash"), "debit", amount_minor), (org_account_id(org_id), "credit", amount_minor)],
        reason="topup", source_type="topup", source_id=idempotency_key,
        actor_type=actor_type, actor_id=actor_id, memo=memo, at_ms=at,
    )


def charge(connection, *, org_id: str, amount_minor: int, idempotency_key: str,
           source_type: str, source_id: str, actor_type: str, actor_id: str,
           memo: str = "", at_ms: int | None = None) -> dict:
    if amount_minor <= 0:
        raise ApiError(422, "CHARGE_AMOUNT_INVALID", "扣减金额必须为正")
    at = at_ms if at_ms is not None else now_ms()
    ensure_platform_accounts(connection, at)
    ensure_org_account(connection, org_id, at_ms=at)
    return post(
        connection, entry_group=f"charge:{idempotency_key}", idempotency_key=idempotency_key,
        legs=[(org_account_id(org_id), "debit", amount_minor), (platform_account_id("revenue"), "credit", amount_minor)],
        reason="purchase", source_type=source_type, source_id=source_id,
        actor_type=actor_type, actor_id=actor_id, memo=memo, at_ms=at,
    )


def refund_to_balance(connection, *, org_id: str, amount_minor: int, idempotency_key: str,
                      source_type: str, source_id: str, actor_type: str, actor_id: str,
                      memo: str = "", at_ms: int | None = None) -> dict:
    if amount_minor <= 0:
        raise ApiError(422, "REFUND_AMOUNT_INVALID", "退款金额必须为正")
    at = at_ms if at_ms is not None else now_ms()
    ensure_platform_accounts(connection, at)
    ensure_org_account(connection, org_id, at_ms=at)
    return post(
        connection, entry_group=f"refund:{idempotency_key}", idempotency_key=idempotency_key,
        legs=[(platform_account_id("revenue"), "debit", amount_minor), (org_account_id(org_id), "credit", amount_minor)],
        reason="refund", source_type=source_type, source_id=source_id,
        actor_type=actor_type, actor_id=actor_id, memo=memo, at_ms=at,
    )


def adjust(connection, *, org_id: str, delta_minor: int, idempotency_key: str,
           reason: str, actor_type: str, actor_id: str, memo: str = "",
           at_ms: int | None = None) -> dict:
    if delta_minor == 0:
        raise ApiError(422, "ADJUST_AMOUNT_INVALID", "调账金额不能为 0")
    at = at_ms if at_ms is not None else now_ms()
    ensure_platform_accounts(connection, at)
    ensure_org_account(connection, org_id, at_ms=at)
    amount = abs(delta_minor)
    if delta_minor > 0:
        legs = [(platform_account_id("marketing_expense"), "debit", amount), (org_account_id(org_id), "credit", amount)]
    else:
        legs = [(org_account_id(org_id), "debit", amount), (platform_account_id("marketing_expense"), "credit", amount)]
    return post(
        connection, entry_group=f"adjust:{idempotency_key}", idempotency_key=idempotency_key,
        legs=legs, reason="adjustment", source_type="admin", source_id=reason,
        actor_type=actor_type, actor_id=actor_id, memo=memo, at_ms=at,
    )


def external_payment(connection, *, org_id: str, amount_minor: int, idempotency_key: str,
                     source_id: str, actor_type: str, actor_id: str, memo: str = "",
                     at_ms: int | None = None) -> dict:
    """外部渠道（沙箱）实收：借平台现金，贷平台收入。"""
    if amount_minor <= 0:
        raise ApiError(422, "PAYMENT_AMOUNT_INVALID", "实收金额必须为正")
    at = at_ms if at_ms is not None else now_ms()
    ensure_platform_accounts(connection, at)
    return post(
        connection, entry_group=f"payment:{idempotency_key}", idempotency_key=idempotency_key,
        legs=[(platform_account_id("cash"), "debit", amount_minor), (platform_account_id("revenue"), "credit", amount_minor)],
        reason="purchase", source_type="order", source_id=source_id,
        actor_type=actor_type, actor_id=actor_id, memo=memo or "沙箱渠道实收", at_ms=at,
    )


def external_refund(connection, *, org_id: str, amount_minor: int, idempotency_key: str,
                    source_id: str, actor_type: str, actor_id: str, memo: str = "",
                    at_ms: int | None = None) -> dict:
    """外部渠道退款：借平台收入，贷平台现金。"""
    if amount_minor <= 0:
        raise ApiError(422, "REFUND_AMOUNT_INVALID", "退款金额必须为正")
    at = at_ms if at_ms is not None else now_ms()
    ensure_platform_accounts(connection, at)
    return post(
        connection, entry_group=f"refund-external:{idempotency_key}", idempotency_key=idempotency_key,
        legs=[(platform_account_id("revenue"), "debit", amount_minor), (platform_account_id("cash"), "credit", amount_minor)],
        reason="refund", source_type="order_refund", source_id=source_id,
        actor_type=actor_type, actor_id=actor_id, memo=memo or "沙箱渠道退款", at_ms=at,
    )


def referral_reward(connection, *, org_id: str, amount_minor: int, referral_id: str,
                    actor_id: str, at_ms: int | None = None) -> dict:
    if amount_minor <= 0:
        raise ApiError(422, "REWARD_AMOUNT_INVALID", "奖励金额必须为正")
    at = at_ms if at_ms is not None else now_ms()
    ensure_platform_accounts(connection, at)
    ensure_org_account(connection, org_id, at_ms=at)
    return post(
        connection, entry_group=f"referral:{referral_id}", idempotency_key=f"referral:{referral_id}",
        legs=[(platform_account_id("marketing_expense"), "debit", amount_minor), (org_account_id(org_id), "credit", amount_minor)],
        reason="referral_reward", source_type="referral", source_id=referral_id,
        actor_type="system", actor_id=actor_id, memo="推荐奖励", at_ms=at,
    )


def ledger(connection, org_id: str, limit: int = DEFAULT_LEDGER_LIMIT, offset: int = 0) -> list[dict]:
    rows = connection.execute(
        """SELECT id,entry_group,direction,amount_minor,reason,source_type,source_id,
        balance_after_minor,actor_type,actor_id,memo,created_at_ms
        FROM mt_ledger_entries WHERE org_id=? ORDER BY created_at_ms DESC,id DESC LIMIT ? OFFSET ?""",
        (org_id, limit, offset),
    ).fetchall()
    return [dict(row) for row in rows]


def ledger_count(connection, org_id: str) -> int:
    return int(connection.execute(
        "SELECT COUNT(*) AS n FROM mt_ledger_entries WHERE org_id=?", (org_id,)
    ).fetchone()["n"])


def reconcile(connection) -> dict:
    accounts = connection.execute("SELECT * FROM mt_accounts ORDER BY id").fetchall()
    issues: list[dict] = []
    account_view = []
    for account in accounts:
        totals = connection.execute(
            """SELECT COALESCE(SUM(CASE WHEN direction='debit' THEN amount_minor ELSE 0 END),0) AS debit,
            COALESCE(SUM(CASE WHEN direction='credit' THEN amount_minor ELSE 0 END),0) AS credit
            FROM mt_ledger_entries WHERE account_id=?""", (account["id"],),
        ).fetchone()
        raw = totals["debit"] - totals["credit"]
        computed = raw if account["normal_side"] == "debit" else -raw
        ok = computed == account["balance_minor"]
        account_view.append({
            "account_id": account["id"], "owner_type": account["owner_type"], "org_id": account["org_id"],
            "code": account["code"], "normal_side": account["normal_side"],
            "balance_minor": account["balance_minor"], "computed_minor": computed, "ok": ok,
        })
        if not ok:
            issues.append({"type": "account_balance", "account_id": account["id"],
                           "stored": account["balance_minor"], "computed": computed})
    groups = connection.execute(
        """SELECT entry_group,
        COALESCE(SUM(CASE WHEN direction='debit' THEN amount_minor ELSE 0 END),0) AS debit,
        COALESCE(SUM(CASE WHEN direction='credit' THEN amount_minor ELSE 0 END),0) AS credit
        FROM mt_ledger_entries GROUP BY entry_group"""
    ).fetchall()
    for group in groups:
        if group["debit"] != group["credit"]:
            issues.append({"type": "unbalanced_group", "entry_group": group["entry_group"],
                           "debit": group["debit"], "credit": group["credit"]})
    return {"ok": not issues, "accounts": account_view, "groups_checked": len(groups), "issues": issues}
