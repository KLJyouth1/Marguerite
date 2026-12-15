"""裂隙行动（RIFT STRIKE）箱体/开箱经济 API（挂载于 /api/v1/rift/economy）。

契约：
* 箱体目录与物品表由代码内常量种子提供（无密钥、无外部依赖）；
* 开箱必须登录并携带 Idempotency-Key，同一用户同一键重放返回同一结果且不重复扣费；
* 扣费走既有生态积分钱包（eco_wallets + eco_wallet_ledger，经 ecosystem.service.wallet_apply），
  积分不足按既有口径返回 402 ECO_POINTS_INSUFFICIENT；
* 随机物品使用 ``secrets`` 系统级随机源，按权重累计区间抽取；
* 每次成功开箱在同一事务内写入 ``rift_inventory``（物品发放）、``rift_crate_opens``（幂等与
  开箱结果快照）以及既有 ``rift_audit`` 审计表（action=crate_opened）；
* 所有响应带 Cache-Control: no-store。

表结构只用 TEXT/INTEGER 与表级 UNIQUE 约束，便于 SQLite 与 app.sqlcompat 的 MySQL 方言翻译。
事务提交由调用方（HTTP 层）负责；抛错时不提交，连接关闭即回滚。
"""
from __future__ import annotations

from contextlib import closing
from datetime import datetime, timedelta, timezone
import json
import secrets
from typing import Any

from fastapi import APIRouter, Header, Request, Response
from pydantic import BaseModel, Field, StrictInt

from .db import connect
from .ecosystem import service as eco_service
from .errors import ApiError
from .multitenant.api import current_identity, writable_identity
from .rift_control import service as rift_control_service

router = APIRouter()

TZ = timezone(timedelta(hours=8))
CURRENCY = "AP"
IDEM_KEY_MAX_LENGTH = rift_control_service.IDEM_KEY_MAX_LENGTH
INVENTORY_LIST_LIMIT = 200
MARKET_LIST_LIMIT = 200
MARKET_PRICE_MAX = 100_000
CATALOG_SOURCE = "rift_economy.catalog"

RARITY_LABELS: dict[str, str] = {
    "common": "普通",
    "rare": "稀有",
    "epic": "史诗",
    "legendary": "传说",
}

# 箱体目录（代码种子，权重为整数相对权重；每箱权重之和必须为正）。
CRATE_CATALOG: tuple[dict[str, Any], ...] = (
    {
        "id": "supply",
        "name": "补给箱",
        "description": "基础消耗品与低阶配件，适合日常补给。",
        "price_points": 100,
        "items": (
            {"id": "medkit", "name": "急救包", "rarity": "common", "weight": 45},
            {"id": "ammo_box", "name": "弹药盒", "rarity": "common", "weight": 30},
            {"id": "tactical_light", "name": "战术手电", "rarity": "rare", "weight": 18},
            {"id": "plate_carrier", "name": "防弹插板", "rarity": "epic", "weight": 7},
        ),
    },
    {
        "id": "armory",
        "name": "军械箱",
        "description": "武器配件与稀有战术装备，适合进阶行动。",
        "price_points": 300,
        "items": (
            {"id": "reflex_sight", "name": "红点瞄具", "rarity": "common", "weight": 40},
            {"id": "suppressor", "name": "消音器", "rarity": "rare", "weight": 35},
            {"id": "extended_mag", "name": "扩容弹匣", "rarity": "rare", "weight": 20},
            {"id": "recon_drone", "name": "侦察无人机", "rarity": "legendary", "weight": 5},
        ),
    },
    {
        "id": "prototype",
        "name": "原型箱",
        "description": "试验型装备与传说级原型蓝图，高风险高回报。",
        "price_points": 800,
        "items": (
            {"id": "proto_barrel", "name": "原型枪管", "rarity": "rare", "weight": 50},
            {"id": "exo_servo", "name": "外骨骼伺服", "rarity": "epic", "weight": 30},
            {"id": "phase_shield", "name": "相位护盾", "rarity": "epic", "weight": 15},
            {"id": "rift_core", "name": "裂隙核心", "rarity": "legendary", "weight": 5},
        ),
    },
)

_CRATES_BY_ID: dict[str, dict[str, Any]] = {crate["id"]: crate for crate in CRATE_CATALOG}

SCHEMA_STATEMENTS: tuple[str, ...] = (
    """CREATE TABLE IF NOT EXISTS rift_crate_opens (
        id TEXT PRIMARY KEY,
        user_id TEXT NOT NULL,
        idem_key TEXT NOT NULL,
        crate_id TEXT NOT NULL,
        crate_name TEXT NOT NULL,
        price_points INTEGER NOT NULL,
        item_id TEXT NOT NULL,
        item_name TEXT NOT NULL,
        item_rarity TEXT NOT NULL,
        grant_id TEXT NOT NULL,
        ledger_id TEXT NOT NULL,
        points_after INTEGER NOT NULL,
        created_at TEXT NOT NULL,
        UNIQUE (user_id, idem_key)
    )""",
    """CREATE TABLE IF NOT EXISTS rift_inventory (
        id TEXT PRIMARY KEY,
        user_id TEXT NOT NULL,
        crate_id TEXT NOT NULL,
        item_id TEXT NOT NULL,
        item_name TEXT NOT NULL,
        rarity TEXT NOT NULL,
        open_id TEXT NOT NULL,
        idem_key TEXT NOT NULL,
        created_at TEXT NOT NULL,
        UNIQUE (user_id, idem_key)
    )""",
    """CREATE INDEX IF NOT EXISTS idx_rift_inventory_user
        ON rift_inventory (user_id, created_at DESC, id)""",
    """CREATE TABLE IF NOT EXISTS rift_market_listings (
        id TEXT PRIMARY KEY,
        inventory_id TEXT NOT NULL,
        seller_user_id TEXT NOT NULL,
        seller_email TEXT NOT NULL DEFAULT '',
        seller_name TEXT NOT NULL DEFAULT '',
        seller_org_id TEXT NOT NULL DEFAULT '',
        item_id TEXT NOT NULL,
        item_name TEXT NOT NULL,
        rarity TEXT NOT NULL,
        price_points INTEGER NOT NULL,
        status TEXT NOT NULL DEFAULT 'active',
        buyer_user_id TEXT NOT NULL DEFAULT '',
        active_inventory_id TEXT,
        created_at TEXT NOT NULL,
        sold_at TEXT NOT NULL DEFAULT '',
        cancelled_at TEXT NOT NULL DEFAULT ''
    )""",
    """CREATE UNIQUE INDEX IF NOT EXISTS idx_rift_market_active_item
        ON rift_market_listings (active_inventory_id)""",
    """CREATE INDEX IF NOT EXISTS idx_rift_market_status
        ON rift_market_listings (status, created_at DESC, id)""",
    """CREATE TABLE IF NOT EXISTS rift_market_actions (
        id TEXT PRIMARY KEY,
        user_id TEXT NOT NULL,
        action TEXT NOT NULL,
        idem_key TEXT NOT NULL,
        request_json TEXT NOT NULL,
        result_json TEXT NOT NULL,
        created_at TEXT NOT NULL,
        UNIQUE (user_id, action, idem_key)
    )""",
)


def _validate_catalog() -> None:
    seen_crates: set[str] = set()
    for crate in CRATE_CATALOG:
        crate_id = str(crate["id"])
        if not crate_id or crate_id in seen_crates:
            raise RuntimeError(f"rift_economy: 箱体 id 重复或为空: {crate_id!r}")
        seen_crates.add(crate_id)
        if int(crate["price_points"]) <= 0:
            raise RuntimeError(f"rift_economy: 箱体价格必须为正: {crate_id}")
        items = crate["items"]
        if not items:
            raise RuntimeError(f"rift_economy: 箱体物品表为空: {crate_id}")
        seen_items: set[str] = set()
        for item in items:
            item_id = str(item["id"])
            if not item_id or item_id in seen_items:
                raise RuntimeError(f"rift_economy: 物品 id 重复或为空: {crate_id}/{item_id!r}")
            seen_items.add(item_id)
            if int(item["weight"]) <= 0:
                raise RuntimeError(f"rift_economy: 物品权重必须为正: {crate_id}/{item_id}")
            if str(item["rarity"]) not in RARITY_LABELS:
                raise RuntimeError(f"rift_economy: 未知稀有度: {crate_id}/{item_id}")


_validate_catalog()


def now_iso() -> str:
    return datetime.now(TZ).isoformat(timespec="seconds")


def new_id(prefix: str) -> str:
    return f"{prefix}_{secrets.token_hex(10)}"


def _dumps(value: Any) -> str:
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"), sort_keys=True)


def ensure_schema(connection) -> None:
    """惰性建表（幂等）；sqlite3 与 app.sqlcompat 连接均可用。"""
    try:
        connection.execute(
            "SELECT (SELECT COUNT(*) FROM rift_crate_opens), "
            "(SELECT COUNT(*) FROM rift_inventory), "
            "(SELECT COUNT(*) FROM rift_market_listings), "
            "(SELECT COUNT(*) FROM rift_market_actions)"
        ).fetchone()
        return
    except Exception:
        pass
    for statement in SCHEMA_STATEMENTS:
        connection.execute(statement)


# ---------------------------------------------------------------------------
# 目录与抽取
# ---------------------------------------------------------------------------

def _item_view(item: dict[str, Any]) -> dict[str, Any]:
    return {
        "id": item["id"],
        "name": item["name"],
        "rarity": item["rarity"],
        "rarity_label": RARITY_LABELS[item["rarity"]],
        "weight": int(item["weight"]),
    }


def _crate_view(crate: dict[str, Any]) -> dict[str, Any]:
    return {
        "id": crate["id"],
        "name": crate["name"],
        "description": crate["description"],
        "price_points": int(crate["price_points"]),
        "currency": CURRENCY,
        "items": [_item_view(item) for item in crate["items"]],
    }


def catalog_view() -> dict[str, Any]:
    return {
        "crates": [_crate_view(crate) for crate in CRATE_CATALOG],
        "count": len(CRATE_CATALOG),
        "currency": CURRENCY,
        "source": CATALOG_SOURCE,
    }


def find_crate(crate_id: str) -> dict[str, Any] | None:
    return _CRATES_BY_ID.get(crate_id)


def roll_item(crate: dict[str, Any], randbelow=secrets.randbelow) -> dict[str, Any]:
    """按累计权重抽取一件物品；ticket ∈ [0, total_weight)。"""
    items = crate["items"]
    total = sum(int(item["weight"]) for item in items)
    if total <= 0:
        raise ApiError(500, "RIFT_CRATE_CATALOG_INVALID", "补给箱物品权重配置无效")
    ticket = int(randbelow(total))
    if not 0 <= ticket < total:
        raise ApiError(500, "RIFT_CRATE_RNG_INVALID", "随机数超出权重区间")
    upto = 0
    for item in items:
        upto += int(item["weight"])
        if ticket < upto:
            return item
    return items[-1]


# ---------------------------------------------------------------------------
# 身份
# ---------------------------------------------------------------------------

def _identity_profile(identity: dict) -> tuple[str, str, str, str]:
    user = identity.get("user") or {}
    user_id = str(user.get("id") or "")
    if not user_id:
        raise ApiError(401, "RIFT_AUTH_REQUIRED", "请先登录后再继续")
    org_id = ""
    for membership in identity.get("memberships") or []:
        candidate = str(membership.get("org_id") or membership.get("id") or "")
        if candidate:
            org_id = candidate
            break
    email = str(user.get("email") or "").strip()
    display_name = str(user.get("display_name") or "").strip()
    return user_id, org_id, email, display_name


def _identity_parts(identity: dict) -> tuple[str, str]:
    user_id, org_id, _, _ = _identity_profile(identity)
    return user_id, org_id


def _seller_name(user_id: str, email: str, display_name: str) -> str:
    """公开挂单展示名：优先展示名，其次邮箱前缀，绝不直接暴露完整邮箱。"""
    name = display_name.strip()
    if not name and email:
        name = email.split("@", 1)[0]
    name = name[:40]
    return name or f"玩家{user_id[-4:]}"


# ---------------------------------------------------------------------------
# 开箱与库存
# ---------------------------------------------------------------------------

def _open_view(row, *, duplicate: bool) -> dict[str, Any]:
    rarity = str(row["item_rarity"])
    return {
        "open_id": row["id"],
        "duplicate": duplicate,
        "crate_id": row["crate_id"],
        "crate_name": row["crate_name"],
        "price_points": int(row["price_points"]),
        "currency": CURRENCY,
        "item": {
            "id": row["item_id"],
            "name": row["item_name"],
            "rarity": rarity,
            "rarity_label": RARITY_LABELS.get(rarity, ""),
        },
        "grant": {
            "id": row["grant_id"],
            "crate_id": row["crate_id"],
            "item_id": row["item_id"],
            "item_name": row["item_name"],
            "rarity": rarity,
            "acquired_at": row["created_at"],
        },
        "wallet": {
            "points": int(row["points_after"]),
            "points_spent": int(row["price_points"]),
            "currency": CURRENCY,
        },
        "ledger_id": row["ledger_id"],
        "created_at": row["created_at"],
    }


def _write_open_audit(
    connection,
    *,
    user_id: str,
    org_id: str,
    open_id: str,
    crate: dict[str, Any],
    item: dict[str, Any],
    price: int,
    grant_id: str,
    ledger_id: str,
    points_after: int,
    at: str,
) -> None:
    """在既有 rift_audit 表记录一次开箱（action=crate_opened）。"""
    rift_control_service.ensure_schema(connection)
    detail = {
        "open_id": open_id,
        "crate_id": crate["id"],
        "crate_name": crate["name"],
        "price_points": price,
        "item_id": item["id"],
        "item_name": item["name"],
        "rarity": item["rarity"],
        "grant_id": grant_id,
        "ledger_id": ledger_id,
        "points_after": points_after,
    }
    connection.execute(
        """INSERT INTO rift_audit
        (id, user_id, org_id, action, run_id, detail_json, idem_key, created_at)
        VALUES (?, ?, ?, 'crate_opened', '', ?, ?, ?)""",
        (
            rift_control_service.new_id("raud"), user_id, org_id, _dumps(detail),
            f"crate-open:{open_id}", at,
        ),
    )


def open_crate(
    connection,
    identity: dict,
    crate_id: str,
    idem_key: str,
) -> dict[str, Any]:
    """原子开箱：幂等检查 → 抽取 → 扣积分 → 发放物品 → 审计。"""
    user_id, org_id = _identity_parts(identity)
    ensure_schema(connection)
    crate = find_crate(crate_id)
    if crate is None:
        raise ApiError(404, "RIFT_CRATE_NOT_FOUND", "未知的补给箱")
    # SQLite 写锁：把「幂等查重 → 扣钱包 → 发放」收进同一事务，避免并发重复扣费。
    if not getattr(connection, "in_transaction", False):
        connection.execute("BEGIN IMMEDIATE")

    existing = connection.execute(
        "SELECT * FROM rift_crate_opens WHERE user_id=? AND idem_key=?",
        (user_id, idem_key),
    ).fetchone()
    if existing is not None:
        if existing["crate_id"] != crate["id"]:
            raise ApiError(409, "RIFT_CRATE_IDEMPOTENCY_CONFLICT", "同一幂等键不能用于不同补给箱")
        return _open_view(existing, duplicate=True)

    item = roll_item(crate)
    price = int(crate["price_points"])
    at = now_iso()
    open_id = new_id("ropen")
    grant_id = new_id("rgrant")

    ledger = eco_service.wallet_apply(
        connection,
        identity,
        kind="crate_open",
        points_delta=-price,
        ref=f"crate:{crate['id']}:{idem_key}",
        note=f"开启{crate['name']}：{item['name']}",
    )
    points_after = int(ledger["points"])

    connection.execute(
        """INSERT INTO rift_inventory
        (id, user_id, crate_id, item_id, item_name, rarity, open_id, idem_key, created_at)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)""",
        (
            grant_id, user_id, crate["id"], item["id"], item["name"],
            item["rarity"], open_id, idem_key, at,
        ),
    )
    connection.execute(
        """INSERT INTO rift_crate_opens
        (id, user_id, idem_key, crate_id, crate_name, price_points,
         item_id, item_name, item_rarity, grant_id, ledger_id, points_after, created_at)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)""",
        (
            open_id, user_id, idem_key, crate["id"], crate["name"], price,
            item["id"], item["name"], item["rarity"], grant_id, ledger["id"],
            points_after, at,
        ),
    )
    _write_open_audit(
        connection,
        user_id=user_id,
        org_id=org_id,
        open_id=open_id,
        crate=crate,
        item=item,
        price=price,
        grant_id=grant_id,
        ledger_id=ledger["id"],
        points_after=points_after,
        at=at,
    )
    row = connection.execute(
        "SELECT * FROM rift_crate_opens WHERE id=?", (open_id,)
    ).fetchone()
    return _open_view(row, duplicate=False)


def inventory_list(connection, identity: dict) -> dict[str, Any]:
    user_id, _ = _identity_parts(identity)
    ensure_schema(connection)
    rows = connection.execute(
        """SELECT * FROM rift_inventory WHERE user_id=?
        ORDER BY created_at DESC, id DESC LIMIT ?""",
        (user_id, int(INVENTORY_LIST_LIMIT)),
    ).fetchall()
    active_ids = {
        str(row["inventory_id"])
        for row in connection.execute(
            "SELECT inventory_id FROM rift_market_listings WHERE status='active'"
        ).fetchall()
    }
    items = [
        {
            "id": row["id"],
            "crate_id": row["crate_id"],
            "item_id": row["item_id"],
            "item_name": row["item_name"],
            "rarity": row["rarity"],
            "rarity_label": RARITY_LABELS.get(str(row["rarity"]), ""),
            "open_id": row["open_id"],
            "acquired_at": row["created_at"],
            "listed": row["id"] in active_ids,
        }
        for row in rows
    ]
    return {"items": items, "count": len(items), "limit": int(INVENTORY_LIST_LIMIT)}


# ---------------------------------------------------------------------------
# 玩家间市场 / 交易
# ---------------------------------------------------------------------------

def _begin_immediate(connection) -> None:
    if not getattr(connection, "in_transaction", False):
        connection.execute("BEGIN IMMEDIATE")


def _write_market_audit(
    connection,
    *,
    user_id: str,
    org_id: str,
    action: str,
    idem_key: str,
    detail: dict[str, Any],
    at: str,
) -> None:
    """在既有 rift_audit 表记录市场事件（market_listed/bought/sold/cancelled）。"""
    rift_control_service.ensure_schema(connection)
    connection.execute(
        """INSERT INTO rift_audit
        (id, user_id, org_id, action, run_id, detail_json, idem_key, created_at)
        VALUES (?, ?, ?, ?, '', ?, ?, ?)""",
        (
            rift_control_service.new_id("raud"), user_id, org_id, action,
            _dumps(detail), idem_key, at,
        ),
    )


def _market_action_row(connection, user_id: str, action: str, idem_key: str):
    return connection.execute(
        "SELECT * FROM rift_market_actions WHERE user_id=? AND action=? AND idem_key=?",
        (user_id, action, idem_key),
    ).fetchone()


def _replay_market_action(row, request_fingerprint: str) -> dict[str, Any]:
    if row["request_json"] != request_fingerprint:
        raise ApiError(409, "RIFT_MARKET_IDEMPOTENCY_CONFLICT", "同一幂等键不能用于不同请求")
    parsed = json.loads(row["result_json"])
    return parsed if isinstance(parsed, dict) else {}


def _record_market_action(
    connection,
    *,
    user_id: str,
    action: str,
    idem_key: str,
    request_fingerprint: str,
    result: dict[str, Any],
    at: str,
) -> None:
    connection.execute(
        """INSERT INTO rift_market_actions
        (id, user_id, action, idem_key, request_json, result_json, created_at)
        VALUES (?, ?, ?, ?, ?, ?, ?)""",
        (
            new_id("rmact"), user_id, action, idem_key,
            request_fingerprint, _dumps(result), at,
        ),
    )


def _market_listing_view(row) -> dict[str, Any]:
    return {
        "id": row["id"],
        "seller_name": row["seller_name"],
        "item_id": row["item_id"],
        "item_name": row["item_name"],
        "rarity": row["rarity"],
        "price_points": int(row["price_points"]),
        "created_at": row["created_at"],
    }


def market_listings(connection) -> dict[str, Any]:
    ensure_schema(connection)
    rows = connection.execute(
        """SELECT * FROM rift_market_listings WHERE status='active'
        ORDER BY created_at DESC, id DESC LIMIT ?""",
        (int(MARKET_LIST_LIMIT),),
    ).fetchall()
    return {"listings": [_market_listing_view(row) for row in rows]}


def list_inventory_item(
    connection,
    identity: dict,
    inventory_id: str,
    price_points: int,
    idem_key: str,
) -> dict[str, Any]:
    user_id, org_id, email, display_name = _identity_profile(identity)
    if not email:
        raise ApiError(401, "RIFT_AUTH_REQUIRED", "请先登录后再继续")
    price = int(price_points)
    if price < 1 or price > MARKET_PRICE_MAX:
        raise ApiError(422, "RIFT_MARKET_PRICE_INVALID", f"价格必须为 1-{MARKET_PRICE_MAX} 的整数")
    ensure_schema(connection)
    fingerprint = _dumps({"inventory_id": inventory_id, "price_points": price})
    _begin_immediate(connection)

    existing = _market_action_row(connection, user_id, "list", idem_key)
    if existing is not None:
        return _replay_market_action(existing, fingerprint)

    inventory = connection.execute(
        "SELECT * FROM rift_inventory WHERE id=? AND user_id=?",
        (inventory_id, user_id),
    ).fetchone()
    if inventory is None:
        raise ApiError(404, "RIFT_MARKET_INVENTORY_NOT_FOUND", "库存物品不存在或不属于当前账户")
    already = connection.execute(
        "SELECT id FROM rift_market_listings WHERE inventory_id=? AND status='active'",
        (inventory_id,),
    ).fetchone()
    if already is not None:
        raise ApiError(409, "RIFT_MARKET_ALREADY_LISTED", "该物品已在挂单中")

    at = now_iso()
    listing_id = new_id("rlist")
    seller_name = _seller_name(user_id, email, display_name)
    result = {
        "listing_id": listing_id,
        "inventory_id": inventory_id,
        "price_points": price,
        "status": "active",
    }
    connection.execute(
        """INSERT INTO rift_market_listings
        (id, inventory_id, seller_user_id, seller_email, seller_name, seller_org_id,
         item_id, item_name, rarity, price_points, status, active_inventory_id, created_at)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'active', ?, ?)""",
        (
            listing_id, inventory_id, user_id, email, seller_name, org_id,
            inventory["item_id"], inventory["item_name"], inventory["rarity"],
            price, inventory_id, at,
        ),
    )
    _write_market_audit(
        connection,
        user_id=user_id,
        org_id=org_id,
        action="market_listed",
        idem_key=f"market-list:{listing_id}",
        detail={
            "listing_id": listing_id,
            "inventory_id": inventory_id,
            "item_id": inventory["item_id"],
            "item_name": inventory["item_name"],
            "rarity": inventory["rarity"],
            "price_points": price,
            "seller_name": seller_name,
        },
        at=at,
    )
    _record_market_action(
        connection,
        user_id=user_id,
        action="list",
        idem_key=idem_key,
        request_fingerprint=fingerprint,
        result=result,
        at=at,
    )
    return result


def buy_listing(
    connection,
    identity: dict,
    listing_id: str,
    idem_key: str,
) -> dict[str, Any]:
    buyer_id, buyer_org, buyer_email, _ = _identity_profile(identity)
    if not buyer_email:
        raise ApiError(401, "RIFT_AUTH_REQUIRED", "请先登录后再继续")
    ensure_schema(connection)
    fingerprint = _dumps({"listing_id": listing_id})
    _begin_immediate(connection)

    existing = _market_action_row(connection, buyer_id, "buy", idem_key)
    if existing is not None:
        return _replay_market_action(existing, fingerprint)

    listing = connection.execute(
        "SELECT * FROM rift_market_listings WHERE id=?", (listing_id,)
    ).fetchone()
    if listing is None:
        raise ApiError(404, "RIFT_MARKET_LISTING_NOT_FOUND", "挂单不存在")
    if listing["status"] != "active":
        raise ApiError(409, "RIFT_MARKET_LISTING_INACTIVE", "该挂单已结束")
    if listing["seller_user_id"] == buyer_id:
        raise ApiError(409, "RIFT_MARKET_SELF_BUY", "不能购买自己的挂单")

    price = int(listing["price_points"])
    at = now_iso()
    buyer_ledger = eco_service.wallet_apply(
        connection,
        identity,
        kind="market_buy",
        points_delta=-price,
        ref=f"market:{listing_id}:buyer",
        note=f"购买{listing['item_name']}",
    )
    seller_identity = {
        "user": {
            "id": listing["seller_user_id"],
            "email": listing["seller_email"],
            "display_name": listing["seller_name"],
        }
    }
    seller_ledger = eco_service.wallet_apply(
        connection,
        seller_identity,
        kind="market_sell",
        points_delta=price,
        ref=f"market:{listing_id}:seller",
        note=f"出售{listing['item_name']}",
    )
    updated_listing = connection.execute(
        """UPDATE rift_market_listings
        SET status='sold', buyer_user_id=?, sold_at=?, active_inventory_id=NULL
        WHERE id=? AND status='active'""",
        (buyer_id, at, listing_id),
    )
    if getattr(updated_listing, "rowcount", 0) != 1:
        raise ApiError(409, "RIFT_MARKET_LISTING_INACTIVE", "该挂单已结束")
    transferred = connection.execute(
        """UPDATE rift_inventory SET user_id=?, idem_key=?, created_at=?
        WHERE id=? AND user_id=?""",
        (
            buyer_id, f"market:{listing_id}", at,
            listing["inventory_id"], listing["seller_user_id"],
        ),
    )
    if getattr(transferred, "rowcount", 0) != 1:
        raise ApiError(409, "RIFT_MARKET_INVENTORY_CONFLICT", "库存归属已变化，请刷新后重试")

    _write_market_audit(
        connection,
        user_id=buyer_id,
        org_id=buyer_org,
        action="market_bought",
        idem_key=f"market-buy:{listing_id}",
        detail={
            "listing_id": listing_id,
            "inventory_id": listing["inventory_id"],
            "seller_user_id": listing["seller_user_id"],
            "item_id": listing["item_id"],
            "item_name": listing["item_name"],
            "rarity": listing["rarity"],
            "price_points": price,
            "ledger_id": buyer_ledger["id"],
            "wallet_points": int(buyer_ledger["points"]),
        },
        at=at,
    )
    _write_market_audit(
        connection,
        user_id=listing["seller_user_id"],
        org_id=listing["seller_org_id"],
        action="market_sold",
        idem_key=f"market-sell:{listing_id}",
        detail={
            "listing_id": listing_id,
            "inventory_id": listing["inventory_id"],
            "buyer_user_id": buyer_id,
            "item_id": listing["item_id"],
            "item_name": listing["item_name"],
            "rarity": listing["rarity"],
            "price_points": price,
            "ledger_id": seller_ledger["id"],
            "wallet_points": int(seller_ledger["points"]),
        },
        at=at,
    )

    result = {
        "listing_id": listing_id,
        "item_id": listing["item_id"],
        "item_name": listing["item_name"],
        "price_points": price,
        "wallet_points": int(buyer_ledger["points"]),
    }
    _record_market_action(
        connection,
        user_id=buyer_id,
        action="buy",
        idem_key=idem_key,
        request_fingerprint=fingerprint,
        result=result,
        at=at,
    )
    return result


def cancel_listing(
    connection,
    identity: dict,
    listing_id: str,
    idem_key: str,
) -> dict[str, Any]:
    user_id, org_id, _, _ = _identity_profile(identity)
    ensure_schema(connection)
    fingerprint = _dumps({"listing_id": listing_id})
    _begin_immediate(connection)

    existing = _market_action_row(connection, user_id, "cancel", idem_key)
    if existing is not None:
        return _replay_market_action(existing, fingerprint)

    listing = connection.execute(
        "SELECT * FROM rift_market_listings WHERE id=?", (listing_id,)
    ).fetchone()
    if listing is None:
        raise ApiError(404, "RIFT_MARKET_LISTING_NOT_FOUND", "挂单不存在")
    if listing["seller_user_id"] != user_id:
        raise ApiError(403, "RIFT_MARKET_NOT_SELLER", "只有卖家可以取消挂单")
    if listing["status"] != "active":
        raise ApiError(409, "RIFT_MARKET_LISTING_INACTIVE", "该挂单已结束")

    at = now_iso()
    updated = connection.execute(
        """UPDATE rift_market_listings
        SET status='cancelled', cancelled_at=?, active_inventory_id=NULL
        WHERE id=? AND status='active'""",
        (at, listing_id),
    )
    if getattr(updated, "rowcount", 0) != 1:
        raise ApiError(409, "RIFT_MARKET_LISTING_INACTIVE", "该挂单已结束")
    result = {"listing_id": listing_id, "status": "cancelled"}
    _write_market_audit(
        connection,
        user_id=user_id,
        org_id=org_id,
        action="market_cancelled",
        idem_key=f"market-cancel:{listing_id}",
        detail={
            "listing_id": listing_id,
            "inventory_id": listing["inventory_id"],
            "item_id": listing["item_id"],
            "item_name": listing["item_name"],
            "rarity": listing["rarity"],
            "price_points": int(listing["price_points"]),
        },
        at=at,
    )
    _record_market_action(
        connection,
        user_id=user_id,
        action="cancel",
        idem_key=idem_key,
        request_fingerprint=fingerprint,
        result=result,
        at=at,
    )
    return result


# ---------------------------------------------------------------------------
# HTTP 接口
# ---------------------------------------------------------------------------

def _conn(request: Request):
    return connect(request.app.state.settings.database_url)


def _no_store(response: Response) -> None:
    response.headers["Cache-Control"] = "no-store"


def _identity(request: Request) -> dict:
    try:
        return current_identity(request)
    except ApiError as exc:
        if exc.status_code in {401, 403}:
            raise ApiError(401, "RIFT_AUTH_REQUIRED", "请先登录后再继续") from exc
        raise


def _write_identity(request: Request) -> dict:
    """写操作身份：Cookie 会话必须带 X-CSRF-Token，Bearer 客户端不适用 CSRF。"""
    try:
        return writable_identity(request)
    except ApiError as exc:
        if exc.status_code == 401:
            raise ApiError(401, "RIFT_AUTH_REQUIRED", "请先登录后再继续") from exc
        raise


def _require_idempotency_key(raw: str | None) -> str:
    key = (raw or "").strip()
    if not key or len(key) > IDEM_KEY_MAX_LENGTH:
        raise ApiError(
            400, "RIFT_IDEMPOTENCY_REQUIRED",
            f"请求头 Idempotency-Key 必填，长度 1-{IDEM_KEY_MAX_LENGTH} 字符",
        )
    return key


class CrateOpenInput(BaseModel):
    crate_id: str = Field(min_length=1, max_length=60)


class MarketListInput(BaseModel):
    inventory_id: str = Field(min_length=1, max_length=80)
    price_points: StrictInt = Field(ge=1, le=MARKET_PRICE_MAX)


class MarketListingInput(BaseModel):
    listing_id: str = Field(min_length=1, max_length=80)


@router.get("/crates")
def crates(response: Response):
    _no_store(response)
    return catalog_view()


@router.post("/crates/open")
def crate_open(
    payload: CrateOpenInput,
    request: Request,
    response: Response,
    idempotency_key: str | None = Header(default=None, alias="Idempotency-Key"),
):
    _no_store(response)
    identity = _write_identity(request)
    key = _require_idempotency_key(idempotency_key)
    with closing(_conn(request)) as connection:
        data = open_crate(connection, identity, payload.crate_id, key)
        connection.commit()
        return data


@router.get("/inventory")
def inventory(request: Request, response: Response):
    _no_store(response)
    identity = _identity(request)
    with closing(_conn(request)) as connection:
        data = inventory_list(connection, identity)
        connection.commit()
        return data


@router.get("/market")
def market(request: Request, response: Response):
    _no_store(response)
    with closing(_conn(request)) as connection:
        data = market_listings(connection)
        connection.commit()
        return data


@router.post("/market/list")
def market_list(
    payload: MarketListInput,
    request: Request,
    response: Response,
    idempotency_key: str | None = Header(default=None, alias="Idempotency-Key"),
):
    _no_store(response)
    identity = _write_identity(request)
    key = _require_idempotency_key(idempotency_key)
    with closing(_conn(request)) as connection:
        data = list_inventory_item(
            connection, identity, payload.inventory_id, payload.price_points, key,
        )
        connection.commit()
        return data


@router.post("/market/buy")
def market_buy(
    payload: MarketListingInput,
    request: Request,
    response: Response,
    idempotency_key: str | None = Header(default=None, alias="Idempotency-Key"),
):
    _no_store(response)
    identity = _write_identity(request)
    key = _require_idempotency_key(idempotency_key)
    with closing(_conn(request)) as connection:
        data = buy_listing(connection, identity, payload.listing_id, key)
        connection.commit()
        return data


@router.post("/market/cancel")
def market_cancel(
    payload: MarketListingInput,
    request: Request,
    response: Response,
    idempotency_key: str | None = Header(default=None, alias="Idempotency-Key"),
):
    _no_store(response)
    identity = _write_identity(request)
    key = _require_idempotency_key(idempotency_key)
    with closing(_conn(request)) as connection:
        data = cancel_listing(connection, identity, payload.listing_id, key)
        connection.commit()
        return data
