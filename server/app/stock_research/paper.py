"""不依赖 FastAPI/mt_* 的模拟盘服务与 SQLite 存储。

公开 API（均以 ``connection`` 为第一个参数；连接可为 sqlite3.Connection 或主会话
的事务包装，服务只使用 ``?`` 参数与通用 SQL）：

- ``ensure_schema(connection) -> None``：执行同目录 schema.sql，幂等建新表/索引。
  注意：SQLite 的 CREATE TABLE IF NOT EXISTS 不会修改已存在表的 CHECK；2026-12-05
  之前的早期临时库若含旧“撤单后 filled+remaining=quantity”约束，需由接线迁移一次性
  重建 mcp_paper_orders（保留数据），不能把本函数当成结构升级。
- ``create_account(connection, *, org_id, user_id, account_id=None, name='默认组合',
  initial_cash='100000', at_ms=None) -> dict``：创建账户与初始资金流水。
- ``get_account(connection, *, org_id, user_id, account_id) -> dict``：读取并鉴权；
  跨组织/不存在统一 404，非属主同组织用户 403。
- ``place_order(connection, *, org_id, user_id, account_id, symbol, side, quantity,
  order_type='limit', limit_price=None, reserve_cash=None, idempotency_key, fee_bps=0,
  at_ms=None) -> dict``：限价/市价下单并冻结资金或持仓。限价单必须给 limit_price；
  市价买单可用 reserve_cash 指定冻结上限，缺省保守冻结全部可用资金，市价卖单冻结持仓。
  相同幂等键与相同请求返回原订单（不新增委托），请求内容不同抛 409 IDEMPOTENCY_CONFLICT。
- ``cancel_order(connection, *, org_id, user_id, order_id, at_ms=None) -> dict``：
  撤销剩余数量并释放对应冻结；已成交部分保留。
- ``fill_order(connection, *, org_id, user_id, order_id, quantity, price,
  idempotency_key, quote_source=None, quote_as_of=None, at_ms=None) -> dict``：
  对剩余数量成交（可多次部分成交）；校验限价、资金/持仓、成本与已实现盈亏。
- ``get_order(...) -> dict``、``list_orders(...)``、``list_fills(...)``、
  ``list_positions(..., mark_prices=None)``、``list_ledger(...)``：回读。
- ``account_snapshot(..., mark_prices=None) -> dict``：账户、订单、持仓、流水与
  会计对账；无 mark price 时 unrelized/unrealized_pnl 为 None，不编造市值。
- ``reset_account(..., idempotency_key, at_ms=None) -> dict``：取消未完成订单、
  清空成交/持仓/流水并恢复初始虚拟资金；保留账户与重置审计，不删除其他账户。

错误码见 ``errors.py``。金额内部为 Decimal，落库统一到分（ROUND_HALF_UP）；
数量为正整数股，不支持碎股、融资、做空、真实券商或 T+0 持仓（买入当日可由
后续显式成交使用；A 股 T+1 可由接线层在传入 quote/日期时加限制，v1 不推断交易日）。

重要边界：本模块不自动获取行情、不自动撮合。后续 agent 必须把真实/明确标注的
快照价格传给 ``fill_order``；市价单也不会用本机时间或随机价格成交。并发说明：
SQLite 调用方应使用短事务与写锁（``BEGIN IMMEDIATE``）；主会话接入 MySQL 时需用
``SELECT ... FOR UPDATE`` 或等价原子更新。当前测试覆盖同一连接重复请求及多连接
串行竞争，不声称已验证 MySQL/PostgreSQL 并发。
"""

from __future__ import annotations

from decimal import Decimal, ROUND_HALF_UP
import json
from pathlib import Path
import sqlite3
import uuid
from typing import Any, Mapping

from .contracts import normalize_symbol
from .errors import (
    IdempotencyConflict,
    IdempotencyKeyRequired,
    InsufficientFunds,
    InsufficientPosition,
    LimitPriceViolation,
    PaperAccountExists,
    PaperForbidden,
    PaperNotFound,
    PaperOrderNotCancellable,
    PaperOrderNotFound,
    InvalidArgument,
)

SCHEMA_PATH = Path(__file__).with_name("schema.sql")
CENT = Decimal("0.01")
ZERO = Decimal("0.00")
MILLISECONDS_PER_SECOND = 1000
BPS_DENOMINATOR = Decimal("10000")
MAX_FEE_BPS = 10_000
DEFAULT_INITIAL_CASH = "100000.00"
DEFAULT_ORDER_LIST_LIMIT = 200
DEFAULT_LEDGER_LIST_LIMIT = 500
MIN_LIST_LIMIT = 1
MAX_ORDER_LIST_LIMIT = 1000
MAX_LEDGER_LIST_LIMIT = 2000


def _now(at_ms: int | None) -> int:
    if at_ms is not None:
        if isinstance(at_ms, bool) or not isinstance(at_ms, int) or at_ms < 0:
            raise InvalidArgument("at_ms 必须是非负整数毫秒")
        return at_ms
    import time
    return int(time.time() * MILLISECONDS_PER_SECOND)


def _new_id(prefix: str) -> str:
    return f"{prefix}_{uuid.uuid4().hex}"


def _money(value: Any, field: str = "amount") -> Decimal:
    if isinstance(value, bool) or value is None:
        raise InvalidArgument(f"{field} 必须是金额")
    try:
        result = Decimal(str(value))
    except Exception as exc:
        raise InvalidArgument(f"{field} 不是有效金额") from exc
    if not result.is_finite():
        raise InvalidArgument(f"{field} 必须为有限金额")
    return result.quantize(CENT, rounding=ROUND_HALF_UP)


def _money_text(value: Decimal | str | int) -> str:
    return format(_money(value), ".2f")


def _positive_int(value: Any, field: str) -> int:
    if isinstance(value, bool):
        raise InvalidArgument(f"{field} 必须是正整数")
    try:
        result = int(value)
    except (TypeError, ValueError) as exc:
        raise InvalidArgument(f"{field} 必须是正整数") from exc
    if str(value).strip() not in {str(result), f"{result}.0"} or result <= 0:
        raise InvalidArgument(f"{field} 必须是正整数")
    return result


def _row_dict(row: Any) -> dict[str, Any]:
    return dict(row)


def ensure_schema(connection: Any) -> None:
    """幂等执行独立模拟盘 DDL；调用方负责事务提交。"""
    script = SCHEMA_PATH.read_text(encoding="utf-8")
    executescript = getattr(connection, "executescript", None)
    if callable(executescript):
        executescript(script)
        return
    # 主会话的 Connection 也提供 executescript；此分支只兼容极简 DB-API 包装。
    statement = ""
    for line in script.splitlines(keepends=True):
        if line.lstrip().startswith("--"):
            continue
        statement += line
        if sqlite3.complete_statement(statement):
            if statement.strip():
                connection.execute(statement)
            statement = ""


def create_account(
    connection: Any,
    *,
    org_id: str,
    user_id: str,
    account_id: str | None = None,
    name: str = "默认组合",
    initial_cash: Any = DEFAULT_INITIAL_CASH,
    at_ms: int | None = None,
) -> dict[str, Any]:
    if not org_id or not user_id:
        raise InvalidArgument("org_id/user_id 不能为空；鉴权由调用方完成")
    if not isinstance(name, str) or not name.strip() or len(name) > 80:
        raise InvalidArgument("name 必须是 1–80 字符")
    initial = _money(initial_cash, "initial_cash")
    if initial <= 0:
        raise InvalidArgument("initial_cash 必须为正")
    aid = account_id or _new_id("pac")
    now = _now(at_ms)
    existing = connection.execute(
        "SELECT id FROM mcp_paper_accounts WHERE org_id=? AND owner_user_id=? AND name=?",
        (org_id, user_id, name.strip()),
    ).fetchone()
    if existing is not None:
        raise PaperAccountExists("同一用户下账户名称已存在")
    connection.execute(
        """INSERT INTO mcp_paper_accounts
        (id,org_id,owner_user_id,name,base_currency,initial_cash,cash_available,cash_frozen,
         realized_pnl,status,created_at_ms,updated_at_ms)
        VALUES(?,?,?,?,'CNY',?,?,?,'0.00','active',?,?)""",
        (aid, org_id, user_id, name.strip(), _money_text(initial), _money_text(initial),
         "0.00", now, now),
    )
    _ledger(
        connection, account_id=aid, org_id=org_id, entry_type="deposit",
        available_delta=initial, available_after=initial, frozen_after=ZERO,
        memo="初始虚拟资金", at_ms=now,
    )
    return get_account(connection, org_id=org_id, user_id=user_id, account_id=aid)


def _get_account_row(connection: Any, *, org_id: str, user_id: str, account_id: str,
                     allow_other_user: bool = False) -> Any:
    row = connection.execute(
        "SELECT * FROM mcp_paper_accounts WHERE id=? AND org_id=?", (account_id, org_id)
    ).fetchone()
    if row is None:
        raise PaperNotFound("模拟账户不存在或不属于该组织")
    if not allow_other_user and row["owner_user_id"] != user_id:
        # 同组织其他用户不默认共享个人模拟组合；跨组织已在上面统一 404。
        raise PaperForbidden("无权访问该模拟账户")
    if row["status"] != "active":
        raise PaperOrderNotCancellable("账户状态不可写")
    return row


def get_account(connection: Any, *, org_id: str, user_id: str, account_id: str) -> dict[str, Any]:
    row = _get_account_row(
        connection, org_id=org_id, user_id=user_id, account_id=account_id,
        allow_other_user=False,
    )
    result = _row_dict(row)
    for key in ("initial_cash", "cash_available", "cash_frozen", "realized_pnl"):
        result[key] = _money_text(result[key])
    return result


def _order_request_hash(payload: Mapping[str, Any]) -> str:
    import hashlib
    canonical = json.dumps(payload, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
    return hashlib.sha256(canonical.encode("utf-8")).hexdigest()


def place_order(
    connection: Any,
    *,
    org_id: str,
    user_id: str,
    account_id: str,
    symbol: str,
    side: str,
    quantity: Any,
    order_type: str = "limit",
    limit_price: Any = None,
    reserve_cash: Any = None,
    idempotency_key: str,
    fee_bps: int = 0,
    at_ms: int | None = None,
) -> dict[str, Any]:
    if not isinstance(idempotency_key, str) or not idempotency_key.strip():
        raise IdempotencyKeyRequired("写操作必须提供非空 idempotency_key")
    idem = idempotency_key.strip()
    if len(idem) > 128:
        raise InvalidArgument("idempotency_key 长度 ≤128")
    if side not in ("buy", "sell"):
        raise InvalidArgument("side 必须是 buy/sell")
    if order_type not in ("market", "limit"):
        raise InvalidArgument("order_type 必须是 market/limit")
    qty = _positive_int(quantity, "quantity")
    normalized_symbol = normalize_symbol(symbol)
    if isinstance(fee_bps, bool) or not isinstance(fee_bps, int) or not 0 <= fee_bps <= MAX_FEE_BPS:
        raise InvalidArgument(f"fee_bps 必须是 [0,{MAX_FEE_BPS}] 的整数")
    limit = None
    if order_type == "limit":
        limit = _money(limit_price, "limit_price")
        if limit <= 0:
            raise InvalidArgument("limit_price 必须为正")
    elif limit_price is not None:
        raise InvalidArgument("市价单不得提供 limit_price；用 reserve_cash 控制冻结上限")
    reserve_override = None
    if reserve_cash is not None:
        reserve_override = _money(reserve_cash, "reserve_cash")
        if reserve_override <= 0:
            raise InvalidArgument("reserve_cash 必须为正")

    account = _get_account_row(
        connection, org_id=org_id, user_id=user_id, account_id=account_id
    )
    request_payload = {
        "account_id": account_id, "symbol": normalized_symbol, "side": side,
        "quantity": qty, "order_type": order_type,
        "limit_price": _money_text(limit) if limit is not None else None,
        "reserve_cash": _money_text(reserve_override) if reserve_override is not None else None,
        "fee_bps": fee_bps,
    }
    request_hash = _order_request_hash(request_payload)
    existing = connection.execute(
        "SELECT * FROM mcp_paper_orders WHERE account_id=? AND idempotency_key=?",
        (account_id, idem),
    ).fetchone()
    if existing is not None:
        if existing["request_hash"] != request_hash or existing["user_id"] != user_id:
            raise IdempotencyConflict("同一 idempotency_key 不能对应不同下单请求")
        return _order_dict(existing)

    now = _now(at_ms)
    order_id = _new_id("pord")
    if side == "buy":
        if limit is not None:
            gross = limit * qty
            fee = (gross * Decimal(fee_bps) / BPS_DENOMINATOR).quantize(CENT, ROUND_HALF_UP)
            reserve = gross + fee
            if reserve_override is not None and reserve_override < reserve:
                raise InvalidArgument("reserve_cash 不得低于限价单预计成交额与费用")
        elif reserve_override is not None:
            reserve = reserve_override
        else:
            # 无价格上限的市价买单无法预估所需资金；保守冻结全部可用资金，
            # 成交后退回未使用部分。这里没有生成或假设任何市场价格。
            reserve = _money(account["cash_available"])
        available = _money(account["cash_available"])
        if reserve > available:
            raise InsufficientFunds(
                "可用虚拟资金不足",
                details={"required": _money_text(reserve), "available": _money_text(available)},
            )
        new_available = available - reserve
        new_frozen = _money(account["cash_frozen"]) + reserve
        _update_account_cash(connection, account, new_available, new_frozen, now)
        _ledger(
            connection, account_id=account_id, org_id=org_id, order_id=order_id,
            entry_type="buy_reserve", available_delta=-reserve, frozen_delta=reserve,
            available_after=new_available, frozen_after=new_frozen,
            idempotency_key=f"{idem}:reserve", at_ms=now,
        )
        reserved = reserve
    else:
        position = _get_or_create_position(connection, account, normalized_symbol, now)
        available_qty = int(position["available_quantity"])
        if qty > available_qty:
            raise InsufficientPosition(
                "可卖持仓不足（持仓已冻结或数量不足）",
                details={"required": qty, "available": available_qty},
            )
        new_available_qty = available_qty - qty
        new_frozen_qty = int(position["frozen_quantity"]) + qty
        connection.execute(
            """UPDATE mcp_paper_positions SET available_quantity=?, frozen_quantity=?,
               updated_at_ms=? WHERE account_id=? AND symbol=?""",
            (new_available_qty, new_frozen_qty, now, account_id, normalized_symbol),
        )
        reserved = ZERO
        _ledger(
            connection, account_id=account_id, org_id=org_id, order_id=order_id,
            entry_type="sell_reserve_freeze", position_symbol=normalized_symbol,
            position_qty_delta=0, position_qty_after=int(position["quantity"]),
            available_after=_money(account["cash_available"]),
            frozen_after=_money(account["cash_frozen"]),
            memo=f"冻结待卖 {qty} 股；可用 {new_available_qty}，冻结 {new_frozen_qty}",
            idempotency_key=f"{idem}:position-freeze", at_ms=now,
        )

    connection.execute(
        """INSERT INTO mcp_paper_orders
        (id,account_id,org_id,user_id,symbol,side,order_type,quantity,limit_price,status,
         filled_quantity,remaining_quantity,reserved_cash,consumed_reserved_cash,
         released_reserved_cash,fee_bps,idempotency_key,request_hash,created_at_ms,updated_at_ms)
        VALUES(?,?,?,?,?,?,?,?,?,'new',0,?,?,'0.00','0.00',?,?,?,?,?)""",
        (order_id, account_id, org_id, user_id, normalized_symbol, side, order_type, qty,
         _money_text(limit) if limit is not None else None, qty, _money_text(reserved),
         fee_bps, idem, request_hash, now, now),
    )
    row = connection.execute("SELECT * FROM mcp_paper_orders WHERE id=?", (order_id,)).fetchone()
    return _order_dict(row)


def _update_account_cash(connection: Any, account: Any, available: Decimal, frozen: Decimal,
                         now: int, realized_delta: Decimal = ZERO) -> None:
    connection.execute(
        """UPDATE mcp_paper_accounts SET cash_available=?, cash_frozen=?,
           realized_pnl=?, updated_at_ms=? WHERE id=?""",
        (_money_text(available), _money_text(frozen),
         _money_text(_money(account["realized_pnl"]) + realized_delta), now, account["id"]),
    )


def _get_order_row(connection: Any, order_id: str) -> Any:
    row = connection.execute("SELECT * FROM mcp_paper_orders WHERE id=?", (order_id,)).fetchone()
    if row is None:
        raise PaperOrderNotFound("模拟订单不存在")
    return row


def get_order(connection: Any, *, org_id: str, user_id: str, order_id: str) -> dict[str, Any]:
    row = _get_order_row(connection, order_id)
    _get_account_row(connection, org_id=org_id, user_id=user_id,
                    account_id=row["account_id"], allow_other_user=False)
    if row["org_id"] != org_id:
        raise PaperOrderNotFound("模拟订单不存在")
    return _order_dict(row)


def list_orders(connection: Any, *, org_id: str, user_id: str, account_id: str,
                status: str | None = None, limit: int = DEFAULT_ORDER_LIST_LIMIT) -> list[dict[str, Any]]:
    _get_account_row(connection, org_id=org_id, user_id=user_id, account_id=account_id,
                     allow_other_user=False)
    if (
        isinstance(limit, bool)
        or not isinstance(limit, int)
        or not MIN_LIST_LIMIT <= limit <= MAX_ORDER_LIST_LIMIT
    ):
        raise InvalidArgument(f"limit 必须在 [{MIN_LIST_LIMIT},{MAX_ORDER_LIST_LIMIT}]")
    sql = "SELECT * FROM mcp_paper_orders WHERE account_id=? AND org_id=?"
    params: list[Any] = [account_id, org_id]
    if status:
        if status not in ("new", "partially_filled", "filled", "cancelled"):
            raise InvalidArgument("status 非法")
        sql += " AND status=?"
        params.append(status)
    sql += " ORDER BY created_at_ms DESC, id DESC LIMIT ?"
    params.append(limit)
    return [_order_dict(row) for row in connection.execute(sql, tuple(params)).fetchall()]


def cancel_order(connection: Any, *, org_id: str, user_id: str, order_id: str,
                 at_ms: int | None = None) -> dict[str, Any]:
    order = _get_order_row(connection, order_id)
    account = _get_account_row(connection, org_id=org_id, user_id=user_id,
                               account_id=order["account_id"])
    if order["org_id"] != org_id:
        raise PaperOrderNotFound("模拟订单不存在")
    if order["status"] in ("filled", "cancelled"):
        raise PaperOrderNotCancellable(f"订单状态 {order['status']} 不可撤销")
    remaining = int(order["remaining_quantity"])
    if remaining <= 0:
        raise PaperOrderNotCancellable("订单没有可撤剩余数量")
    now = _now(at_ms)
    if order["side"] == "buy":
        reserved_total = _money(order["reserved_cash"])
        consumed = _money(order["consumed_reserved_cash"])
        released_before = _money(order["released_reserved_cash"])
        # 撤销剩余数量：释放本单尚未消费/退还的全部预留，避免分币尾差滞留。
        release = reserved_total - consumed - released_before
        if release < ZERO:
            raise InsufficientFunds("订单预留现金账目为负，拒绝撤销")
        available = _money(account["cash_available"]) + release
        frozen = _money(account["cash_frozen"]) - release
        if frozen < ZERO:
            frozen = ZERO
            release = _money(account["cash_frozen"])
        _update_account_cash(connection, account, available, frozen, now)
        connection.execute(
            """UPDATE mcp_paper_orders SET status='cancelled',remaining_quantity=0,
               released_reserved_cash=?,updated_at_ms=?,cancelled_at_ms=? WHERE id=?""",
            (_money_text(released_before + release), now, now, order_id),
        )
        _ledger(
            connection, account_id=account["id"], org_id=org_id, order_id=order_id,
            entry_type="release", available_delta=release, frozen_delta=-release,
            available_after=available, frozen_after=frozen,
            idempotency_key=f"{order['idempotency_key']}:cancel", at_ms=now,
        )
    else:
        position = _get_or_create_position(connection, account, order["symbol"], now)
        available_qty = int(position["available_quantity"])
        frozen_qty = int(position["frozen_quantity"])
        if remaining > frozen_qty:
            raise InsufficientPosition("订单冻结持仓与撤单数量不一致，拒绝破坏会计恒等式")
        connection.execute(
            """UPDATE mcp_paper_positions SET available_quantity=?, frozen_quantity=?,
               updated_at_ms=? WHERE account_id=? AND symbol=?""",
            (available_qty + remaining, frozen_qty - remaining, now,
             account["id"], order["symbol"]),
        )
        connection.execute(
            """UPDATE mcp_paper_orders SET status='cancelled',remaining_quantity=0,
               updated_at_ms=?,cancelled_at_ms=? WHERE id=?""",
            (now, now, order_id),
        )
        _ledger(
            connection, account_id=account["id"], org_id=org_id, order_id=order_id,
            entry_type="sell_reserve_release", position_symbol=order["symbol"],
            position_qty_delta=0, position_qty_after=int(position["quantity"]),
            available_after=_money(account["cash_available"]),
            frozen_after=_money(account["cash_frozen"]),
            memo=f"撤单释放 {remaining} 股冻结",
            idempotency_key=f"{order['idempotency_key']}:cancel-position", at_ms=now,
        )
    return get_order(connection, org_id=org_id, user_id=user_id, order_id=order_id)


def fill_order(
    connection: Any,
    *,
    org_id: str,
    user_id: str,
    order_id: str,
    quantity: Any,
    price: Any,
    idempotency_key: str,
    quote_source: str | None = None,
    quote_as_of: str | None = None,
    at_ms: int | None = None,
) -> dict[str, Any]:
    """显式成交；同一 ``(order_id,idempotency_key)`` 重放只返回原成交。"""
    if not isinstance(idempotency_key, str) or not idempotency_key.strip():
        raise IdempotencyKeyRequired("成交必须提供 idempotency_key")
    idem = idempotency_key.strip()
    order = _get_order_row(connection, order_id)
    account = _get_account_row(connection, org_id=org_id, user_id=user_id,
                               account_id=order["account_id"])
    if order["org_id"] != org_id:
        raise PaperOrderNotFound("模拟订单不存在")
    qty = _positive_int(quantity, "quantity")
    fill_price = _money(price, "price")
    if fill_price <= 0:
        raise InvalidArgument("price 必须为正")

    # 必须先查幂等记录：订单 filled/cancelled 后，原键重放仍应返回原成交。
    existing = connection.execute(
        "SELECT * FROM mcp_paper_fills WHERE order_id=? AND idempotency_key=?",
        (order_id, idem),
    ).fetchone()
    if existing is not None:
        if int(existing["quantity"]) != qty or _money(existing["price"]) != fill_price:
            raise IdempotencyConflict("同一成交幂等键对应不同成交内容")
        return _fill_dict(existing)

    if order["status"] in ("filled", "cancelled"):
        raise PaperOrderNotCancellable(f"订单状态 {order['status']} 不能继续成交")
    if order["order_type"] == "limit":
        limit = _money(order["limit_price"])
        if order["side"] == "buy" and fill_price > limit:
            raise LimitPriceViolation("买入成交价不得高于限价")
        if order["side"] == "sell" and fill_price < limit:
            raise LimitPriceViolation("卖出成交价不得低于限价")
    if qty > int(order["remaining_quantity"]):
        raise InvalidArgument("成交数量超过订单剩余数量")

    now = _now(at_ms)
    gross = (fill_price * qty).quantize(CENT, rounding=ROUND_HALF_UP)
    fee = (gross * Decimal(int(order["fee_bps"])) / BPS_DENOMINATOR).quantize(
        CENT, rounding=ROUND_HALF_UP
    )
    fill_id = _new_id("pfil")
    realized = ZERO
    available = _money(account["cash_available"])
    frozen = _money(account["cash_frozen"])
    realized_total = _money(account["realized_pnl"])
    position = _get_or_create_position(connection, account, order["symbol"], now)

    if order["side"] == "buy":
        # 释放该笔数量对应的冻结（含预估费用）；实际成交额+费用从冻结中消费，
        # 差额退回可用。最后一笔把该单剩余预留全部结清，避免分币尾差滞留。
        remaining_before = int(order["remaining_quantity"])
        remaining_after = remaining_before - qty
        total_reserved = _money(order["reserved_cash"])
        already_consumed = _money(order["consumed_reserved_cash"])
        already_released = _money(order["released_reserved_cash"])
        reserved_left = total_reserved - already_consumed - already_released
        if reserved_left < ZERO:
            raise InsufficientFunds("订单预留现金账目为负")
        if remaining_after == 0:
            reserved_part = reserved_left
        else:
            # 按本次成交占剩余数量的比例释放预留；分位四舍五入，且不超过剩余预留。
            reserved_part = (reserved_left * Decimal(qty) / Decimal(remaining_before)).quantize(
                CENT, rounding=ROUND_HALF_UP
            )
            reserved_part = min(reserved_part, reserved_left)
        actual_debit = gross + fee
        extra = ZERO
        if actual_debit > reserved_part:
            extra = actual_debit - reserved_part
            if extra > available:
                raise InsufficientFunds("成交实际金额超过冻结与可用资金")
            available -= extra
        frozen -= reserved_part
        if frozen < ZERO:
            raise InsufficientFunds("冻结资金不足，拒绝破坏会计恒等式")
        # reserved_part 中未被实际消费的部分回到可用；若实际支出超过该笔预留，
        # extra 已从可用资金扣除，不能再计入订单的 released_reserved_cash。
        refund = max(reserved_part - actual_debit, ZERO)
        consumed_part = min(actual_debit, reserved_part)
        available += refund
        old_qty = int(position["quantity"])
        old_cost = _money(position["total_cost"])
        new_qty = old_qty + qty
        new_cost = old_cost + actual_debit
        connection.execute(
            """UPDATE mcp_paper_positions SET quantity=?, available_quantity=available_quantity+?,
               total_cost=?,updated_at_ms=? WHERE account_id=? AND symbol=?""",
            (new_qty, qty, _money_text(new_cost), now, account["id"], order["symbol"]),
        )
        position_after = new_qty
        cash_delta = -actual_debit
        realized_delta = ZERO
        consumed_total = already_consumed + consumed_part
        released_total = already_released + refund
        _update_account_cash(connection, account, available, frozen, now)
        connection.execute(
            """UPDATE mcp_paper_orders SET filled_quantity=filled_quantity+?,remaining_quantity=?,
               consumed_reserved_cash=?,released_reserved_cash=?,updated_at_ms=?,
               filled_at_ms=CASE WHEN ?=0 THEN ? ELSE filled_at_ms END WHERE id=?""",
            (qty, remaining_after, _money_text(consumed_total), _money_text(released_total),
             now, remaining_after, now, order_id),
        )
    else:
        if qty > int(position["frozen_quantity"]):
            raise InsufficientPosition("冻结持仓不足，拒绝成交")
        old_qty = int(position["quantity"])
        old_cost = _money(position["total_cost"])
        cost_released = ZERO if old_qty == 0 else (old_cost * Decimal(qty) / Decimal(old_qty)).quantize(
            CENT, rounding=ROUND_HALF_UP
        )
        proceeds = gross - fee
        realized = proceeds - cost_released
        new_qty = old_qty - qty
        new_cost = old_cost - cost_released
        if new_qty == 0:
            new_cost = ZERO
        connection.execute(
            """UPDATE mcp_paper_positions SET quantity=?, frozen_quantity=frozen_quantity-?,
               total_cost=?,realized_pnl=realized_pnl+?,updated_at_ms=?
               WHERE account_id=? AND symbol=?""",
            (new_qty, qty, _money_text(new_cost), _money_text(realized), now,
             account["id"], order["symbol"]),
        )
        position_after = new_qty
        available += proceeds
        realized_total += realized
        cash_delta = proceeds
        realized_delta = realized
        _update_account_cash(connection, account, available, frozen, now, realized_delta=realized)
        connection.execute(
            """UPDATE mcp_paper_orders SET filled_quantity=filled_quantity+?,remaining_quantity=?,
               updated_at_ms=?,filled_at_ms=CASE WHEN ?=0 THEN ? ELSE filled_at_ms END WHERE id=?""",
            (qty, int(order["remaining_quantity"]) - qty, now,
             int(order["remaining_quantity"]) - qty, now, order_id),
        )

    new_status = "filled" if int(order["remaining_quantity"]) - qty == 0 else "partially_filled"
    connection.execute("UPDATE mcp_paper_orders SET status=? WHERE id=?", (new_status, order_id))
    connection.execute(
        """INSERT INTO mcp_paper_fills
        (id,order_id,account_id,org_id,user_id,symbol,side,quantity,price,gross_amount,fee,
         cash_delta,realized_pnl,idempotency_key,quote_as_of,quote_source,created_at_ms)
        VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)""",
        (fill_id, order_id, account["id"], org_id, user_id, order["symbol"], order["side"], qty,
         _money_text(fill_price), _money_text(gross), _money_text(fee), _money_text(cash_delta),
         _money_text(realized), idem, quote_as_of, quote_source, now),
    )
    _ledger(
        connection, account_id=account["id"], org_id=org_id, order_id=order_id, fill_id=fill_id,
        entry_type=f"{order['side']}_fill",
        available_delta=((refund - extra) if order["side"] == "buy" else proceeds),
        frozen_delta=(-reserved_part if order["side"] == "buy" else ZERO),
        available_after=available, frozen_after=frozen,
        position_symbol=order["symbol"], position_qty_delta=(qty if order["side"] == "buy" else -qty),
        position_qty_after=position_after, realized_pnl_delta=realized_delta,
        memo=f"{order['side']} {qty} @ {_money_text(fill_price)}, fee={_money_text(fee)}",
        idempotency_key=f"fill:{idem}", at_ms=now,
    )
    row = connection.execute("SELECT * FROM mcp_paper_fills WHERE id=?", (fill_id,)).fetchone()
    return _fill_dict(row)


def _get_or_create_position(connection: Any, account: Any, symbol: str, now: int) -> Any:
    row = connection.execute(
        "SELECT * FROM mcp_paper_positions WHERE account_id=? AND symbol=?",
        (account["id"], symbol),
    ).fetchone()
    if row is not None:
        return row
    connection.execute(
        """INSERT INTO mcp_paper_positions
        (account_id,org_id,symbol,quantity,available_quantity,frozen_quantity,total_cost,
         realized_pnl,updated_at_ms) VALUES(?,?,?,0,0,0,'0.00','0.00',?)""",
        (account["id"], account["org_id"], symbol, now),
    )
    return connection.execute(
        "SELECT * FROM mcp_paper_positions WHERE account_id=? AND symbol=?",
        (account["id"], symbol),
    ).fetchone()


def _ledger(connection: Any, *, account_id: str, org_id: str, entry_type: str,
            available_after: Decimal, frozen_after: Decimal,
            available_delta: Decimal = ZERO, frozen_delta: Decimal = ZERO,
            order_id: str | None = None, fill_id: str | None = None,
            position_symbol: str | None = None, position_qty_delta: int = 0,
            position_qty_after: int | None = None, realized_pnl_delta: Decimal = ZERO,
            memo: str = "", idempotency_key: str | None = None, at_ms: int) -> None:
    connection.execute(
        """INSERT INTO mcp_paper_ledger
        (id,account_id,org_id,order_id,fill_id,entry_type,cash_available_delta,cash_frozen_delta,
         cash_available_after,cash_frozen_after,position_symbol,position_qty_delta,
         position_qty_after,realized_pnl_delta,memo,idempotency_key,created_at_ms)
        VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)""",
        (_new_id("pled"), account_id, org_id, order_id, fill_id, entry_type,
         _money_text(available_delta), _money_text(frozen_delta),
         _money_text(available_after), _money_text(frozen_after), position_symbol,
         position_qty_delta, position_qty_after, _money_text(realized_pnl_delta),
         memo, idempotency_key, at_ms),
    )


def _order_dict(row: Any) -> dict[str, Any]:
    result = _row_dict(row)
    for key in ("limit_price", "reserved_cash", "consumed_reserved_cash", "released_reserved_cash"):
        if result.get(key) is not None:
            result[key] = _money_text(result[key])
    return result


def _fill_dict(row: Any) -> dict[str, Any]:
    result = _row_dict(row)
    for key in ("price", "gross_amount", "fee", "cash_delta", "realized_pnl"):
        result[key] = _money_text(result[key])
    return result


def list_fills(connection: Any, *, org_id: str, user_id: str, order_id: str) -> list[dict[str, Any]]:
    order = _get_order_row(connection, order_id)
    _get_account_row(connection, org_id=org_id, user_id=user_id,
                     account_id=order["account_id"], allow_other_user=False)
    rows = connection.execute(
        "SELECT * FROM mcp_paper_fills WHERE order_id=? AND org_id=? ORDER BY created_at_ms,id",
        (order_id, org_id),
    ).fetchall()
    return [_fill_dict(row) for row in rows]


def list_positions(connection: Any, *, org_id: str, user_id: str, account_id: str,
                   mark_prices: Mapping[str, Any] | None = None) -> list[dict[str, Any]]:
    _get_account_row(connection, org_id=org_id, user_id=user_id, account_id=account_id,
                     allow_other_user=False)
    rows = connection.execute(
        "SELECT * FROM mcp_paper_positions WHERE account_id=? AND org_id=? ORDER BY symbol",
        (account_id, org_id),
    ).fetchall()
    result = []
    marks = {normalize_symbol(key): value for key, value in (mark_prices or {}).items()}
    for row in rows:
        item = _row_dict(row)
        item["total_cost"] = _money_text(item["total_cost"])
        item["realized_pnl"] = _money_text(item["realized_pnl"])
        mark = marks.get(row["symbol"])
        if mark is None:
            item["mark_price"] = None
            item["market_value"] = None
            item["unrealized_pnl"] = None
        else:
            price = _money(mark, "mark_price")
            if price <= 0:
                raise InvalidArgument("mark price 必须为正")
            market_value = (price * int(row["quantity"])).quantize(CENT, rounding=ROUND_HALF_UP)
            unrealized = market_value - _money(row["total_cost"])
            item["mark_price"] = _money_text(price)
            item["market_value"] = _money_text(market_value)
            item["unrealized_pnl"] = _money_text(unrealized)
        result.append(item)
    return result


def list_ledger(connection: Any, *, org_id: str, user_id: str, account_id: str,
                limit: int = DEFAULT_LEDGER_LIST_LIMIT) -> list[dict[str, Any]]:
    _get_account_row(connection, org_id=org_id, user_id=user_id, account_id=account_id,
                     allow_other_user=False)
    if (
        isinstance(limit, bool)
        or not isinstance(limit, int)
        or not MIN_LIST_LIMIT <= limit <= MAX_LEDGER_LIST_LIMIT
    ):
        raise InvalidArgument(f"limit 必须在 [{MIN_LIST_LIMIT},{MAX_LEDGER_LIST_LIMIT}]")
    rows = connection.execute(
        """SELECT * FROM mcp_paper_ledger WHERE account_id=? AND org_id=?
           ORDER BY created_at_ms,id LIMIT ?""",
        (account_id, org_id, limit),
    ).fetchall()
    result = []
    for row in rows:
        item = _row_dict(row)
        for key in ("cash_available_delta", "cash_frozen_delta", "cash_available_after",
                    "cash_frozen_after", "realized_pnl_delta"):
            item[key] = _money_text(item[key])
        result.append(item)
    return result


def account_snapshot(connection: Any, *, org_id: str, user_id: str, account_id: str,
                    mark_prices: Mapping[str, Any] | None = None) -> dict[str, Any]:
    account = get_account(connection, org_id=org_id, user_id=user_id, account_id=account_id)
    orders = list_orders(connection, org_id=org_id, user_id=user_id, account_id=account_id)
    positions = list_positions(connection, org_id=org_id, user_id=user_id,
                              account_id=account_id, mark_prices=mark_prices)
    ledger = list_ledger(connection, org_id=org_id, user_id=user_id, account_id=account_id)
    initial = _money(account["initial_cash"])
    available = _money(account["cash_available"])
    frozen = _money(account["cash_frozen"])
    realized = _money(account["realized_pnl"])
    # 会计恒等式（无市值时）：初始现金 + 已实现盈亏 = 可用 + 冻结 + 持仓成本。
    # 买入成本含费用，卖出成本释放与已实现盈亏按同一成本口径计算，故恒等式成立。
    cost = sum((_money(position["total_cost"]) for position in positions), ZERO)
    accounting_equity = available + frozen + cost
    expected = initial + realized
    difference = accounting_equity - expected
    market_value = None
    unrealized = None
    if positions:
        if all(position["market_value"] is not None for position in positions):
            market_value = sum((_money(position["market_value"]) for position in positions), ZERO)
            unrealized = market_value - cost
    elif mark_prices is not None:
        # 显式请求估值且确无持仓：市值和未实现盈亏均为 0；
        # 未传 mark_prices 的空账户仍保持 None，不把“无数据”误报成估值完成。
        market_value = ZERO
        unrealized = ZERO
    return {
        "account": account,
        "orders": orders,
        "positions": positions,
        "ledger": ledger,
        "totals": {
            "initial_cash": _money_text(initial),
            "cash_available": _money_text(available),
            "cash_frozen": _money_text(frozen),
            "position_cost": _money_text(cost),
            "realized_pnl": _money_text(realized),
            "unrealized_pnl": None if unrealized is None else _money_text(unrealized),
            "market_value": None if market_value is None else _money_text(market_value),
            "accounting_equity_at_cost": _money_text(accounting_equity),
            "identity_expected": _money_text(expected),
            "identity_difference": _money_text(difference),
            "identity_ok": difference == ZERO,
            "valuation_complete": market_value is not None,
        },
        "risk_disclosure": "虚拟资金模拟盘，不连接券商或真实交易；不构成投资建议。无 mark_prices 时不提供未实现盈亏/市值。",
    }


def reset_account(connection: Any, *, org_id: str, user_id: str, account_id: str,
                  idempotency_key: str, at_ms: int | None = None) -> dict[str, Any]:
    """重置账户；同一 ``idempotency_key`` 重放不再次清空其后的新交易。

    幂等键保存在账户行（重置会清空旧流水）。重置物理删除该账户的 orders/fills/
    positions 与旧 ledger，再写一条 reset 流水。仅删除本账户数据；调用方必须在
    事务中执行，失败回滚可恢复重置前状态。
    """
    if not isinstance(idempotency_key, str) or not idempotency_key.strip():
        raise IdempotencyKeyRequired("reset 需要 idempotency_key")
    account = _get_account_row(connection, org_id=org_id, user_id=user_id,
                               account_id=account_id)
    idem = idempotency_key.strip()
    if account["last_reset_idempotency_key"] == idem:
        return account_snapshot(connection, org_id=org_id, user_id=user_id,
                                account_id=account_id)
    now = _now(at_ms)
    initial = _money(account["initial_cash"])
    connection.execute("DELETE FROM mcp_paper_fills WHERE account_id=?", (account_id,))
    connection.execute("DELETE FROM mcp_paper_orders WHERE account_id=?", (account_id,))
    connection.execute("DELETE FROM mcp_paper_positions WHERE account_id=?", (account_id,))
    connection.execute("DELETE FROM mcp_paper_ledger WHERE account_id=?", (account_id,))
    connection.execute(
        """UPDATE mcp_paper_accounts SET cash_available=?,cash_frozen='0.00',
           realized_pnl='0.00',updated_at_ms=?,reset_at_ms=?,last_reset_idempotency_key=?
           WHERE id=?""",
        (_money_text(initial), now, now, idem, account_id),
    )
    _ledger(
        connection, account_id=account_id, org_id=org_id, entry_type="reset",
        available_delta=initial, available_after=initial, frozen_after=ZERO,
        memo="账户已重置为初始虚拟资金；旧委托/成交/持仓已清除",
        idempotency_key=idem, at_ms=now,
    )
    return account_snapshot(connection, org_id=org_id, user_id=user_id, account_id=account_id)
