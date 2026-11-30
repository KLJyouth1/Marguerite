"""生态市场核心逻辑：协议同意、数字商品、订单/权益、积分经济与反作弊结算。

不变量：
* 余额支付统一扣站点组织余额（mt_accounts），不再维护第二套可消费余额；
* 积分账本只记录积分增减，兑换金额由 `amount_minor` 留痕；
* 购买必须先通过 `accept_agreements` 留下当前版协议证据；
* 免费内容使用外部链接；收费应用、设计稿与作品使用权益保护的私有包；
* 所有金额为分，积分为整数，兑换比例读取 eco_settings 单一真源。
"""
from __future__ import annotations

from datetime import datetime, timedelta, timezone
import hashlib
import hmac
import json
import re
import secrets
import sqlite3
from pathlib import Path
from typing import Any
from urllib.parse import urlparse

from ..billing import accounts as billing_accounts
from ..config import Settings, production_mode
from ..errors import ApiError

TZ = timezone(timedelta(hours=8))
AGREEMENT_CONTEXTS: dict[str, tuple[str, ...]] = {
    "register": ("user", "privacy"),
    "purchase": ("user", "buyer", "license", "refund", "ip"),
    "publish": ("user", "seller", "ip"),
    "game": ("user", "game", "buyer", "refund"),
}
LISTING_KINDS = (
    "skill", "tool", "plugin", "prompt", "theme", "agent",
    "workflow", "design", "game", "work", "app",
)
APP_REPOSITORY_HOSTS = frozenset({"github.com", "gitee.com", "gitlab.com"})
PRICING_MODELS = ("free", "one_time", "subscription", "iap")
KIND_LABELS = {
    "skill": "技能", "tool": "工具", "plugin": "插件", "prompt": "提示词",
    "theme": "桌面主题", "agent": "智能体", "workflow": "工作流",
    "design": "设计稿", "game": "游戏", "work": "作品", "app": "应用",
}
INSTALLABLE_KINDS = {"skill", "tool", "plugin", "prompt", "theme", "agent", "workflow", "design"}
PRIVATE_PACKAGE_KINDS = {"app", "design", "work"}
MAX_PAGE_SIZE = 60


def now_iso() -> str:
    return datetime.now(TZ).isoformat(timespec="seconds")


def new_id(prefix: str) -> str:
    return f"{prefix}_{secrets.token_hex(10)}"


def sha256_text(value: str) -> str:
    return hashlib.sha256(value.encode("utf-8")).hexdigest()


def _json(value: Any, fallback: Any) -> Any:
    if isinstance(value, (dict, list)):
        return value
    if not value:
        return fallback
    try:
        parsed = json.loads(value)
    except (TypeError, ValueError):
        return fallback
    return parsed


def _dumps(value: Any) -> str:
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"), sort_keys=True)


def _row(row: sqlite3.Row | None) -> dict | None:
    return dict(row) if row is not None else None


def _actor(identity: dict) -> tuple[str, str, str]:
    user = identity.get("user") or {}
    user_id = str(user.get("id") or "")
    email = str(user.get("email") or "")
    display = str(user.get("display_name") or "")
    if not user_id or not email:
        raise ApiError(401, "ECO_AUTH_REQUIRED", "请先登录后再继续")
    return user_id, email, display


def _org_id(connection: sqlite3.Connection, identity: dict) -> str:
    """余额支付的唯一扣款账户：当前登录用户的首个组织。

    官网、个人中心与套餐下单都用同一个「首个 membership」约定；这里保持一致，
    避免生态钱包与站点余额各记一套、前端出现两个互相矛盾的余额。
    """
    for membership in identity.get("memberships") or []:
        org_id = str(membership.get("org_id") or membership.get("id") or "")
        if org_id:
            return org_id
    user_id, _, _ = _actor(identity)
    row = connection.execute(
        "SELECT org_id FROM mt_memberships WHERE user_id=? ORDER BY created_at_ms ASC, org_id ASC LIMIT 1",
        (user_id,),
    ).fetchone()
    if row is None:
        raise ApiError(409, "ECO_ORG_REQUIRED", "当前账户没有可扣款的组织")
    return str(row["org_id"])


def _settings_value(connection: sqlite3.Connection, key: str, fallback: dict) -> dict:
    row = connection.execute(
        "SELECT value_json FROM eco_settings WHERE key=?", (key,)
    ).fetchone()
    if row is None:
        return dict(fallback)
    value = _json(row["value_json"], fallback)
    return value if isinstance(value, dict) else dict(fallback)


DEFAULT_ECONOMY = {
    "points_per_cny": 100,
    # 单向经济：余额/直接支付可以购买积分，积分永远不能换回余额或现金。
    "credit_to_points_bps": 10000,
    "daily_exchange_cap_credits_cents": 50000,
    "game_daily_earn_cap_points": 3000,
    "refund_window_days": 7,
    "refund_usage_seconds": 7200,
    "platform_commission_bps": 2000,
    "creator_share_bps": 8000,
    "settlement_days": 7,
    # 单向兑换防护：只允许余额→积分；最小笔、每日上限与操作次数由后台写入时强制。
    "exchange_min_credits_cents": 100,
    "exchange_daily_operations": 20,
    # 游戏结算防护：单局收益、时长与异常阈值全部可调，不再散落在代码里。
    "game_max_points_per_run_multiplier": 1,
    "game_max_points_per_run_flat": 200,
    "game_credit_award_bps": 0,
    "game_min_duration_seconds": 60,
    "game_max_kill_rate_per_min": 10,
    "game_max_loot_per_kill": 100_000,
    "game_max_kills": 40,
    "game_max_duration_seconds": 7200,
    "game_max_loot_value": 2_000_000,
}


def economy_settings(connection: sqlite3.Connection) -> dict:
    """读取单一真源，并把旧库缺失的新防护键补成默认值。

    旧版本写入过 points_to_credit_bps / exchange_min_points / daily_exchange_cap_points；
    这些键已从 DEFAULT_ECONOMY 移除，不再参与任何计算，历史值只留在数据库里备查。
    """
    value = _settings_value(connection, "economy", DEFAULT_ECONOMY)
    return {**DEFAULT_ECONOMY, **{key: value[key] for key in DEFAULT_ECONOMY if key in value}}


def credits_to_points(credits_cents: int, economy: dict) -> int:
    """余额/直接支付 → 积分；单向函数，不存在反向折算。"""
    per_cny = max(1, int(economy["points_per_cny"]))
    bps = max(0, min(10_000, int(economy["credit_to_points_bps"])))
    return int(credits_cents) * per_cny * bps // 1_000_000


def validate_economy(economy: dict) -> None:
    """校验单向经济参数；积分不可兑回余额，因此不存在反向套利价差。"""
    if int(economy["points_per_cny"]) <= 0:
        raise ApiError(422, "ECO_ECONOMY_INVALID", "points_per_cny 必须大于 0")
    c2p = int(economy["credit_to_points_bps"])
    if not 0 <= c2p <= 10_000:
        raise ApiError(422, "ECO_ECONOMY_INVALID", "余额→积分 bp 必须在 0–10000 之间")
    if int(economy["exchange_min_credits_cents"]) <= 0:
        raise ApiError(422, "ECO_ECONOMY_INVALID", "最小兑换额必须大于 0")
    if int(economy["exchange_min_credits_cents"]) > int(economy["daily_exchange_cap_credits_cents"]):
        raise ApiError(422, "ECO_ECONOMY_INVALID", "余额最小兑换额不能大于每日上限")
    if int(economy["exchange_daily_operations"]) <= 0:
        raise ApiError(422, "ECO_ECONOMY_INVALID", "每日兑换次数必须大于 0")
    if int(economy["game_max_points_per_run_multiplier"]) < 0 or int(economy["game_max_points_per_run_flat"]) < 0:
        raise ApiError(422, "ECO_ECONOMY_INVALID", "单局收益上限不能为负")
    if int(economy["game_daily_earn_cap_points"]) < 0:
        raise ApiError(422, "ECO_ECONOMY_INVALID", "每日游戏收益上限不能为负")
    if not 0 <= int(economy["game_credit_award_bps"]) <= 10_000:
        raise ApiError(422, "ECO_ECONOMY_INVALID", "游戏余额赠送 bp 必须在 0–10000 之间")
    if int(economy["game_min_duration_seconds"]) < 0 or int(economy["game_max_duration_seconds"]) < int(economy["game_min_duration_seconds"]):
        raise ApiError(422, "ECO_ECONOMY_INVALID", "游戏时长上下限不合法")
    if int(economy["game_max_kill_rate_per_min"]) <= 0 or int(economy["game_max_kills"]) <= 0:
        raise ApiError(422, "ECO_ECONOMY_INVALID", "游戏击杀阈值必须大于 0")
    if int(economy["game_max_loot_per_kill"]) <= 0 or int(economy["game_max_loot_value"]) <= 0:
        raise ApiError(422, "ECO_ECONOMY_INVALID", "游戏战利品阈值必须大于 0")


# ---------------------------------------------------------------------------
# 协议
# ---------------------------------------------------------------------------

def current_agreements(connection: sqlite3.Connection, context: str) -> list[dict]:
    if context not in AGREEMENT_CONTEXTS:
        raise ApiError(422, "ECO_CONTEXT_INVALID", "未知的协议上下文")
    required = set(AGREEMENT_CONTEXTS[context])
    rows = connection.execute(
        "SELECT * FROM eco_agreements WHERE retired_at IS NULL ORDER BY code"
    ).fetchall()
    result = []
    for row in rows:
        contexts = _json(row["context_json"], [])
        if row["code"] not in required or context not in contexts:
            continue
        result.append({
            "code": row["code"],
            "version": row["version"],
            "title": row["title"],
            "summary": row["summary"],
            "body": row["body"],
            "body_sha256": row["body_sha256"],
            "contexts": contexts,
            "effective_at": row["effective_at"],
        })
    return result


def agreement_index(connection: sqlite3.Connection, context: str) -> dict[str, dict]:
    return {item["code"]: item for item in current_agreements(connection, context)}


def accept_agreements(
    connection: sqlite3.Connection,
    settings: Settings,
    identity: dict,
    context: str,
    accepted: list[dict] | list[str],
    *,
    evidence: dict | None = None,
) -> list[dict]:
    """校验并落库协议同意证据；缺任何一项直接 428，不允许“先买后补”。"""
    user_id, email, _ = _actor(identity)
    return accept_agreements_for_user(
        connection,
        user_id=user_id,
        email=email,
        salt=settings.privacy_salt or settings.session_secret or "eco",
        context=context,
        accepted=accepted,
        evidence=evidence,
    )


def accept_agreements_for_user(
    connection: sqlite3.Connection,
    *,
    user_id: str,
    email: str,
    salt: str,
    context: str,
    accepted: list[dict] | list[str],
    evidence: dict | None = None,
) -> list[dict]:
    """与 accept_agreements 同一套校验；注册事务用它在建用户时原子写入证据。"""
    required = agreement_index(connection, context)
    if not required:
        raise ApiError(500, "ECO_AGREEMENTS_MISSING", "协议种子缺失，拒绝继续交易")
    provided: dict[str, str] = {}
    for item in accepted:
        if isinstance(item, str):
            provided[item] = ""
        elif isinstance(item, dict) and item.get("code"):
            provided[str(item["code"])] = str(item.get("version") or "")
    missing = [code for code in required if code not in provided]
    if missing:
        raise ApiError(
            428,
            "ECO_AGREEMENTS_REQUIRED",
            "以下协议必须同意后才能继续：" + "、".join(required[code]["title"] for code in missing),
        )
    records = []
    at = now_iso()
    request_evidence = {
        "ip_hash": hashlib.sha256(
            f"{salt or 'eco'}:{evidence.get('ip', '') if evidence else ''}".encode("utf-8")
        ).hexdigest()[:32],
        "user_agent": (evidence or {}).get("user_agent", "")[:300],
        "request_id": (evidence or {}).get("request_id", ""),
        "surface": (evidence or {}).get("surface", "web"),
    }
    for code, agreement in required.items():
        supplied_version = provided[code]
        if supplied_version and supplied_version != agreement["version"]:
            raise ApiError(
                409,
                "ECO_AGREEMENT_VERSION_STALE",
                f"《{agreement['title']}》已更新，请刷新后重新阅读并同意",
            )
        record_id = new_id("eacc")
        connection.execute(
            """INSERT INTO eco_agreement_acceptances
            (id, user_id, email, agreement_code, agreement_version, body_sha256,
             context, evidence_json, accepted_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)""",
            (
                record_id, user_id, email, code, agreement["version"],
                agreement["body_sha256"], context, _dumps(request_evidence), at,
            ),
        )
        records.append({
            "id": record_id, "code": code, "version": agreement["version"],
            "title": agreement["title"], "body_sha256": agreement["body_sha256"],
            "accepted_at": at, "context": context,
        })
    return records


def agreement_status(connection: sqlite3.Connection, identity: dict, context: str) -> dict:
    user_id, _, _ = _actor(identity)
    required = current_agreements(connection, context)
    accepted = {
        row["agreement_code"]: row["agreement_version"]
        for row in connection.execute(
            """SELECT agreement_code, agreement_version FROM eco_agreement_acceptances
            WHERE user_id=? AND context=? ORDER BY accepted_at DESC""",
            (user_id, context),
        ).fetchall()
    }
    items = []
    for agreement in required:
        items.append({
            "code": agreement["code"], "title": agreement["title"],
            "version": agreement["version"], "body_sha256": agreement["body_sha256"],
            "accepted": accepted.get(agreement["code"]) == agreement["version"],
        })
    return {
        "context": context,
        "complete": all(item["accepted"] for item in items),
        "items": items,
    }


# ---------------------------------------------------------------------------
# 余额与账本
# ---------------------------------------------------------------------------

def _wallet_row(connection: sqlite3.Connection, user_id: str) -> sqlite3.Row:
    row = connection.execute("SELECT * FROM eco_wallets WHERE user_id=?", (user_id,)).fetchone()
    if row is None:
        connection.execute(
            """INSERT INTO eco_wallets
            (user_id, email, points, credits_cents, lifetime_points, lifetime_credits_cents, updated_at)
            VALUES (?, '', 0, 0, 0, 0, ?)""",
            (user_id, now_iso()),
        )
        row = connection.execute("SELECT * FROM eco_wallets WHERE user_id=?", (user_id,)).fetchone()
    return row


def wallet_view(connection: sqlite3.Connection, identity: dict) -> dict:
    user_id, email, _ = _actor(identity)
    row = _wallet_row(connection, user_id)
    if email and row["email"] != email:
        connection.execute("UPDATE eco_wallets SET email=? WHERE user_id=?", (email, user_id))
    economy = economy_settings(connection)
    ledger = connection.execute(
        "SELECT * FROM eco_wallet_ledger WHERE user_id=? ORDER BY created_at DESC, id DESC LIMIT 30",
        (user_id,),
    ).fetchall()
    today = datetime.now(TZ).date().isoformat()
    today_points = connection.execute(
        "SELECT COALESCE(SUM(points_delta), 0) FROM eco_wallet_ledger WHERE user_id=? AND kind='game_reward' AND created_at LIKE ?",
        (user_id, f"{today}%"),
    ).fetchone()[0]
    # 对外只有一个余额：站点组织账户。生态钱包的 credits_cents 只保留为历史字段，
    # 不再单独消费，否则个人中心会出现两个互相矛盾的“余额”。
    org_id = _org_id(connection, identity)
    payment_balance = int(billing_accounts.balance_of(connection, org_id)["balance_minor"])
    return {
        "points": int(row["points"]),
        "credits_cents": payment_balance,
        "credits": round(payment_balance / 100, 2),
        "payment_balance_cents": payment_balance,
        "payment_balance": round(payment_balance / 100, 2),
        "eco_credits_cents": int(row["credits_cents"]),
        "lifetime_points": int(row["lifetime_points"]),
        "lifetime_credits_cents": int(row["lifetime_credits_cents"]),
        "today_game_points": int(today_points or 0),
        "daily_game_cap": int(economy["game_daily_earn_cap_points"]),
        "rates": {
            "points_per_cny": economy["points_per_cny"],
            "credits_to_points": economy["credit_to_points_bps"] / 10000,
            "exchange_min_credits_cents": economy["exchange_min_credits_cents"],
            "exchange_daily_operations": economy["exchange_daily_operations"],
            "daily_exchange_cap_credits_cents": economy["daily_exchange_cap_credits_cents"],
            "points_redeemable": False,
        },
        "ledger": [
            {
                "id": item["id"], "kind": item["kind"],
                "points_delta": item["points_delta"],
                "credits_delta_cents": item["credits_delta_cents"],
                "ref": item["ref"], "note": item["note"], "created_at": item["created_at"],
            }
            for item in ledger
        ],
        "source": "ledger-derived",
    }


def wallet_apply(
    connection: sqlite3.Connection,
    identity: dict,
    *,
    kind: str,
    points_delta: int = 0,
    credits_delta_cents: int = 0,
    ref: str = "",
    note: str = "",
) -> dict:
    user_id, email, _ = _actor(identity)
    row = _wallet_row(connection, user_id)
    next_points = int(row["points"]) + int(points_delta)
    next_credits = int(row["credits_cents"]) + int(credits_delta_cents)
    if next_points < 0:
        raise ApiError(402, "ECO_POINTS_INSUFFICIENT", "积分不足")
    if next_credits < 0:
        raise ApiError(402, "ECO_CREDITS_INSUFFICIENT", "余额不足")
    updated = connection.execute(
        """UPDATE eco_wallets SET email=?, points=?, credits_cents=?,
        lifetime_points=lifetime_points+?, lifetime_credits_cents=lifetime_credits_cents+?, updated_at=?
        WHERE user_id=? AND points + ? >= 0 AND credits_cents + ? >= 0""",
        (
            email, next_points, next_credits,
            max(0, points_delta), max(0, credits_delta_cents), now_iso(), user_id,
            int(points_delta), int(credits_delta_cents),
        ),
    )
    if updated.rowcount != 1:
        raise ApiError(409, "ECO_WALLET_CONFLICT", "余额已变化，请刷新后重试")
    ledger_id = new_id("eled")
    connection.execute(
        """INSERT INTO eco_wallet_ledger
        (id, user_id, kind, points_delta, credits_delta_cents, ref, note, created_at)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?)""",
        (ledger_id, user_id, kind, int(points_delta), int(credits_delta_cents), ref, note[:300], now_iso()),
    )
    return {
        "id": ledger_id, "points": next_points, "credits_cents": next_credits,
        "points_delta": int(points_delta), "credits_delta_cents": int(credits_delta_cents),
        "kind": kind,
    }


def exchange_wallet(
    connection: sqlite3.Connection, identity: dict, direction: str, amount: int,
    idempotency_key: str = "",
) -> dict:
    if amount <= 0:
        raise ApiError(422, "ECO_EXCHANGE_AMOUNT_INVALID", "兑换数量必须为正整数")
    economy = economy_settings(connection)
    validate_economy(economy)
    if direction != "credits_to_points":
        raise ApiError(403, "ECO_EXCHANGE_DIRECTION_RETIRED", "积分不能兑换余额或现金；仅支持余额/直接支付购买积分")
    user_id, email, _ = _actor(identity)
    today = datetime.now(TZ).date().isoformat()
    # SQLite 写锁：把“查上限 → 扣余额”收进同一事务，避免并发请求各自读到旧余额。
    if not connection.in_transaction:
        connection.execute("BEGIN IMMEDIATE")

    key = (idempotency_key or "").strip()
    ref = f"exchange:{user_id}:{key}" if key else f"exchange:{user_id}:{new_id('ex')}"
    if key:
        prior = connection.execute(
            "SELECT * FROM eco_wallet_ledger WHERE user_id=? AND ref=? AND kind='exchange_credits' ORDER BY created_at DESC, id DESC LIMIT 1",
            (user_id, ref),
        ).fetchone()
        if prior is not None:
            prior_amount = int(prior["amount_minor"] or abs(int(prior["credits_delta_cents"])))
            if prior_amount != amount:
                raise ApiError(409, "ECO_EXCHANGE_IDEMPOTENCY_CONFLICT", "同一幂等键不能用于不同金额")
            return {
                "direction": "credits_to_points",
                "spent_credits_cents": prior_amount,
                "received_points": int(prior["points_delta"]),
                "idempotent": True,
            }

    operations_today = connection.execute(
        "SELECT COUNT(*) FROM eco_wallet_ledger WHERE user_id=? AND kind='exchange_credits' AND created_at LIKE ?",
        (user_id, f"{today}%"),
    ).fetchone()[0]
    if int(operations_today or 0) >= int(economy["exchange_daily_operations"]):
        raise ApiError(429, "ECO_EXCHANGE_RATE_LIMITED", "今日兑换次数已达上限，请明天再试")

    if amount < int(economy["exchange_min_credits_cents"]):
        raise ApiError(422, "ECO_EXCHANGE_TOO_SMALL", f"余额兑换至少 {economy['exchange_min_credits_cents'] / 100:.2f} 元")
    cap = int(economy["daily_exchange_cap_credits_cents"])
    used = connection.execute(
        "SELECT COALESCE(SUM(amount_minor), 0) FROM eco_wallet_ledger WHERE user_id=? AND kind='exchange_credits' AND created_at LIKE ?",
        (user_id, f"{today}%"),
    ).fetchone()[0]
    if int(used or 0) + amount > cap:
        raise ApiError(429, "ECO_EXCHANGE_DAILY_CAP", f"今日余额兑换上限 {cap / 100:.2f} 元")
    points = credits_to_points(amount, economy)
    if points <= 0:
        raise ApiError(422, "ECO_EXCHANGE_TOO_SMALL", "兑换数量太小")

    # 真正的扣款发生在站点组织余额：生态表只记录积分与兑换金额，
    # 避免维护第二套“生态余额”而与个人中心余额不一致。
    org_id = _org_id(connection, identity)
    balance = int(billing_accounts.balance_of(connection, org_id)["balance_minor"])
    if balance < amount:
        raise ApiError(402, "ECO_CREDITS_INSUFFICIENT", "余额不足，请先充值")
    try:
        billing_accounts.charge(
            connection, org_id=org_id, amount_minor=amount,
            idempotency_key=f"eco-points:{user_id}:{key or ref}",
            source_type="eco_points", source_id=ref,
            actor_type="user", actor_id=user_id,
            memo=f"购买 {points} 积分",
        )
    except ApiError as exc:
        if exc.code in {"BALANCE_INSUFFICIENT"}:
            raise ApiError(402, "ECO_CREDITS_INSUFFICIENT", "余额不足，请先充值") from exc
        raise

    at = now_iso()
    updated = connection.execute(
        """UPDATE eco_wallets SET email=?, points=points+?, lifetime_points=lifetime_points+?, updated_at=?
        WHERE user_id=?""",
        (email, points, points, at, user_id),
    )
    if updated.rowcount != 1:
        raise ApiError(409, "ECO_WALLET_CONFLICT", "余额已变化，请刷新后重试")
    connection.execute(
        """INSERT INTO eco_wallet_ledger
        (id, user_id, kind, points_delta, credits_delta_cents, amount_minor, ref, note, created_at)
        VALUES (?, ?, 'exchange_credits', ?, 0, ?, ?, ?, ?)""",
        (new_id("eled"), user_id, points, amount, ref,
         f"{amount / 100:.2f} 元 → {points} 积分", at),
    )
    return {"direction": direction, "spent_credits_cents": amount, "received_points": points, "idempotent": False}


# ---------------------------------------------------------------------------
# 商品目录
# ---------------------------------------------------------------------------

def _visible_sql(settings: Settings) -> tuple[str, tuple]:
    # 演示种子已从迁移中移除；历史库若残留 is_demo=1 的行也不得进入货架。
    return " AND is_demo=0", ()


def _listing_view(row: sqlite3.Row, *, detail: bool = False) -> dict:
    price = int(row["price_cents"])
    data = {
        "id": row["id"],
        "creator_id": row["creator_id"],
        "creator_name": row["creator_name"] if "creator_name" in row.keys() else "",
        "kind": row["kind"],
        "kind_label": KIND_LABELS.get(row["kind"], row["kind"]),
        "title": row["title"],
        "slug": row["slug"],
        "summary": row["summary"],
        "cover_style": row["cover_style"],
        "tags": _json(row["tags_json"], []),
        "external_url": row["external_url"] if detail else "",
        "preview_url": row["preview_url"],
        "license_terms": row["license_terms"],
        "pricing_model": row["pricing_model"],
        "price_cents": price,
        "price": round(price / 100, 2),
        "currency": row["currency"],
        "iap": _json(row["iap_json"], {}),
        "game": _json(row["game_json"], {}),
        "work": _json(row["work_json"], {}),
        "status": row["status"],
        "featured": bool(row["featured"]),
        "rating": float(row["rating"] or 0),
        "rating_count": int(row["rating_count"] or 0),
        "sales_count": int(row["sales_count"] or 0),
        "version": row["version"],
        "min_client": row["min_client"],
        "sha256": row["sha256"],
        "size_bytes": int(row["size_bytes"] or 0),
        "published_at": row["published_at"],
        "created_at": row["created_at"],
        "is_demo": bool(row["is_demo"]),
    }
    if detail:
        data["description"] = row["description"]
    return data


def catalog(
    connection: sqlite3.Connection,
    settings: Settings,
    *,
    kind: str = "",
    q: str = "",
    pricing: str = "",
    featured: bool = False,
    sort: str = "featured",
    page: int = 1,
    page_size: int = 24,
) -> dict:
    page = max(1, page)
    page_size = min(MAX_PAGE_SIZE, max(1, page_size))
    extra, params = _visible_sql(settings)
    where = ["l.status='active'" + extra.replace("is_demo", "l.is_demo")]
    values: list[Any] = list(params)
    if kind:
        if kind not in LISTING_KINDS:
            raise ApiError(422, "ECO_KIND_INVALID", "未知的商品类型")
        where.append("l.kind=?")
        values.append(kind)
    if pricing:
        if pricing not in PRICING_MODELS:
            raise ApiError(422, "ECO_PRICING_INVALID", "未知的定价模式")
        where.append("l.pricing_model=?")
        values.append(pricing)
    if featured:
        where.append("l.featured=1")
    if q:
        where.append("(l.title LIKE ? OR l.summary LIKE ? OR l.tags_json LIKE ?)")
        needle = f"%{q.strip()[:80]}%"
        values.extend([needle, needle, needle])
    order = {
        "featured": "l.featured DESC, l.sales_count DESC, l.published_at DESC",
        "newest": "l.published_at DESC, l.id DESC",
        "price_asc": "l.price_cents ASC, l.published_at DESC",
        "price_desc": "l.price_cents DESC, l.published_at DESC",
        "rating": "l.rating DESC, l.rating_count DESC",
        "sales": "l.sales_count DESC, l.published_at DESC",
    }.get(sort, "l.featured DESC, l.sales_count DESC, l.published_at DESC")
    clause = " AND ".join(where)
    total = connection.execute(
        f"SELECT COUNT(*) FROM eco_listings l WHERE {clause}", values
    ).fetchone()[0]
    rows = connection.execute(
        f"""SELECT l.*, c.display_name AS creator_name
        FROM eco_listings l LEFT JOIN eco_creators c ON c.id=l.creator_id
        WHERE {clause} ORDER BY {order} LIMIT ? OFFSET ?""",
        [*values, page_size, (page - 1) * page_size],
    ).fetchall()
    return {
        "items": [_listing_view(row) for row in rows],
        "total": int(total),
        "page": page,
        "page_size": page_size,
        "has_more": page * page_size < int(total),
        "kinds": [{"code": code, "label": KIND_LABELS[code]} for code in LISTING_KINDS],
        "source": "ecosystem-catalog",
    }


def listing_detail(connection: sqlite3.Connection, settings: Settings, listing_id: str) -> dict:
    extra, params = _visible_sql(settings)
    row = connection.execute(
        f"""SELECT l.*, c.display_name AS creator_name
        FROM eco_listings l LEFT JOIN eco_creators c ON c.id=l.creator_id
        WHERE l.id=? AND l.status='active'{extra}""",
        (listing_id, *params),
    ).fetchone()
    if row is None:
        raise ApiError(404, "ECO_LISTING_NOT_FOUND", "商品不存在或已下架")
    data = _listing_view(row, detail=True)
    if data["pricing_model"] != "free":
        data["external_url"] = ""
    data["versions"] = [
        {
            "id": item["id"], "version": item["version"], "changelog": item["changelog"],
            "sha256": item["sha256"], "size_bytes": item["size_bytes"],
            "min_client": item["min_client"], "created_at": item["created_at"],
        }
        for item in connection.execute(
            "SELECT * FROM eco_listing_versions WHERE listing_id=? ORDER BY created_at DESC",
            (listing_id,),
        ).fetchall()
    ]
    data["reviews"] = [
        {
            "id": item["id"], "rating": item["rating"], "body": item["body"],
            "display_name": item["display_name"], "created_at": item["created_at"],
        }
        for item in connection.execute(
            "SELECT * FROM eco_reviews WHERE listing_id=? AND status='published' ORDER BY created_at DESC LIMIT 20",
            (listing_id,),
        ).fetchall()
    ]
    data["seller"] = {
        "id": row["creator_id"],
        "name": row["creator_name"] or "",
    }
    return data


def bootstrap(connection: sqlite3.Connection, settings: Settings) -> dict:
    extra, params = _visible_sql(settings)
    stats = connection.execute(
        f"""SELECT COUNT(*) AS listings,
        COALESCE(SUM(sales_count), 0) AS sales,
        COALESCE(AVG(NULLIF(rating, 0)), 0) AS rating
        FROM eco_listings WHERE status='active'{extra}""",
        params,
    ).fetchone()
    kinds = connection.execute(
        f"""SELECT kind, COUNT(*) AS count FROM eco_listings
        WHERE status='active'{extra} GROUP BY kind""",
        params,
    ).fetchall()
    featured = connection.execute(
        f"""SELECT l.*, c.display_name AS creator_name FROM eco_listings l
        LEFT JOIN eco_creators c ON c.id=l.creator_id
        WHERE l.status='active' AND l.featured=1{extra}
        ORDER BY l.sales_count DESC LIMIT 6""",
        params,
    ).fetchall()
    economy = economy_settings(connection)
    return {
        "brand": {"name": "Marguerite", "tagline": "把创作变成可持续的生意"},
        "stats": {
            "listings": int(stats["listings"] or 0),
            "sales": int(stats["sales"] or 0),
            "rating": round(float(stats["rating"] or 0), 2),
        },
        "kinds": [
            {"code": item["kind"], "label": KIND_LABELS.get(item["kind"], item["kind"]), "count": int(item["count"])}
            for item in kinds
        ],
        "featured": [_listing_view(row) for row in featured],
        "economy": {
            "points_per_cny": economy["points_per_cny"],
            "credits_to_points": economy["credit_to_points_bps"] / 10000,
            "exchange_min_credits_cents": economy["exchange_min_credits_cents"],
            "daily_exchange_cap_credits_cents": economy["daily_exchange_cap_credits_cents"],
            "points_redeemable": False,
            "exchange_daily_operations": economy["exchange_daily_operations"],
            "game_daily_earn_cap_points": economy["game_daily_earn_cap_points"],
            "game_max_points_per_run_multiplier": economy["game_max_points_per_run_multiplier"],
            "game_max_points_per_run_flat": economy["game_max_points_per_run_flat"],
            "game_credit_award_bps": economy["game_credit_award_bps"],
            "game_min_duration_seconds": economy["game_min_duration_seconds"],
            "game_max_kill_rate_per_min": economy["game_max_kill_rate_per_min"],
            "game_max_loot_per_kill": economy["game_max_loot_per_kill"],
            "platform_commission_bps": economy["platform_commission_bps"],
            "creator_share_bps": economy["creator_share_bps"],
        },
        "rights": {
            "refund_window_days": economy["refund_window_days"],
            "refund_usage_seconds": economy["refund_usage_seconds"],
            "settlement_days": economy["settlement_days"],
            "default_devices": 3,
        "storage_policy": "免费内容由作者外部托管；收费应用、设计稿与作品使用权益保护的私有包交付。",
        },
        "agreements": {
            context: [
                {"code": item["code"], "title": item["title"], "version": item["version"]}
                for item in current_agreements(connection, context)
            ]
            for context in AGREEMENT_CONTEXTS
        },
        "source": "ecosystem-bootstrap",
    }


# ---------------------------------------------------------------------------
# 创作者与发布
# ---------------------------------------------------------------------------

def _validate_external_url(url: str) -> str:
    value = (url or "").strip()
    parsed = urlparse(value)
    if parsed.scheme not in {"https", "http"} or not parsed.netloc:
        raise ApiError(422, "ECO_LINK_INVALID", "外部链接必须是完整的 http(s) 地址")
    if parsed.scheme == "http" and production_mode():
        raise ApiError(422, "ECO_LINK_INSECURE", "生产环境只接受 https 外部链接")
    host = (parsed.hostname or "").lower()
    if host in {"localhost", "127.0.0.1", "0.0.0.0", "::1"} or host.endswith(".local"):
        raise ApiError(422, "ECO_LINK_PRIVATE", "外部链接不得指向本机或私有地址")
    return value


def creator_apply(connection: sqlite3.Connection, identity: dict, payload: dict) -> dict:
    user_id, email, display = _actor(identity)
    row = connection.execute("SELECT * FROM eco_creators WHERE email=?", (email,)).fetchone()
    kind = str(payload.get("kind") or "individual")
    if kind not in {"individual", "studio", "company"}:
        raise ApiError(422, "ECO_CREATOR_KIND_INVALID", "创作者类型必须为 individual/studio/company")
    at = now_iso()
    if row is None:
        creator_id = new_id("ecr")
        connection.execute(
            """INSERT INTO eco_creators
            (id, user_id, email, display_name, kind, status, country, payout_method,
             payout_account_masked, tax_id_masked, commission_bps, created_at)
            VALUES (?, ?, ?, ?, ?, 'pending', ?, ?, ?, ?, ?, ?)""",
            (
                creator_id, user_id, email,
                str(payload.get("display_name") or display or email)[:80],
                kind, str(payload.get("country") or "CN")[:8],
                str(payload.get("payout_method") or "")[:40],
                str(payload.get("payout_account_masked") or "")[:60],
                str(payload.get("tax_id_masked") or "")[:60],
                int(payload.get("commission_bps") or 2000), at,
            ),
        )
    else:
        creator_id = row["id"]
        connection.execute(
            """UPDATE eco_creators SET user_id=?, display_name=?, kind=?, country=?,
            payout_method=?, payout_account_masked=?, tax_id_masked=? WHERE id=?""",
            (
                user_id, str(payload.get("display_name") or row["display_name"])[:80], kind,
                str(payload.get("country") or row["country"])[:8],
                str(payload.get("payout_method") or row["payout_method"])[:40],
                str(payload.get("payout_account_masked") or row["payout_account_masked"])[:60],
                str(payload.get("tax_id_masked") or row["tax_id_masked"])[:60], creator_id,
            ),
        )
    return creator_view(connection, creator_id)


def creator_view(connection: sqlite3.Connection, creator_id: str) -> dict:
    row = connection.execute("SELECT * FROM eco_creators WHERE id=?", (creator_id,)).fetchone()
    if row is None:
        raise ApiError(404, "ECO_CREATOR_NOT_FOUND", "创作者不存在")
    return {
        "id": row["id"], "display_name": row["display_name"], "kind": row["kind"],
        "status": row["status"], "country": row["country"],
        "commission_bps": row["commission_bps"],
        "share_bps": 10000 - int(row["commission_bps"]),
        "rating": float(row["rating"] or 0), "sales_count": int(row["sales_count"] or 0),
        "verified_at": row["verified_at"], "created_at": row["created_at"],
        "payout_method": row["payout_method"],
        "payout_account_masked": row["payout_account_masked"],
    }


def creator_me(connection: sqlite3.Connection, identity: dict) -> dict:
    _, email, _ = _actor(identity)
    row = connection.execute("SELECT * FROM eco_creators WHERE email=?", (email,)).fetchone()
    if row is None:
        return {"creator": None, "listings": [], "source": "unregistered"}
    listings = connection.execute(
        "SELECT * FROM eco_listings WHERE creator_id=? ORDER BY created_at DESC", (row["id"],)
    ).fetchall()
    return {
        "creator": creator_view(connection, row["id"]),
        "listings": [_listing_view(item, detail=False) for item in listings],
        "source": "creator-dashboard",
    }


def _slug(value: str) -> str:
    cleaned = "".join(ch.lower() if ch.isalnum() else "-" for ch in value.strip())
    cleaned = "-".join(part for part in cleaned.split("-") if part)
    return (cleaned or secrets.token_hex(4))[:80]


def create_listing(
    connection: sqlite3.Connection,
    settings: Settings,
    identity: dict,
    payload: dict,
    *,
    evidence: dict | None = None,
) -> dict:
    user_id, email, display = _actor(identity)
    accept_agreements(connection, settings, identity, "publish", payload.get("agreements") or [], evidence=evidence)
    creator = connection.execute("SELECT * FROM eco_creators WHERE email=?", (email,)).fetchone()
    if creator is None:
        creator_apply(connection, identity, {"display_name": display or email, "kind": "individual"})
        creator = connection.execute("SELECT * FROM eco_creators WHERE email=?", (email,)).fetchone()
    kind = str(payload.get("kind") or "")
    if kind not in LISTING_KINDS:
        raise ApiError(422, "ECO_KIND_INVALID", "未知的商品类型")
    pricing = str(payload.get("pricing_model") or "one_time")
    if pricing not in PRICING_MODELS:
        raise ApiError(422, "ECO_PRICING_INVALID", "未知的定价模式")
    price = int(payload.get("price_cents") or 0)
    if price < 0 or price > 100_000_000:
        raise ApiError(422, "ECO_PRICE_INVALID", "价格超出允许范围")
    if pricing == "free" and price != 0:
        raise ApiError(422, "ECO_PRICE_INVALID", "免费商品的定价必须为 0")
    if kind in PRIVATE_PACKAGE_KINDS and pricing != "free":
        if pricing != "one_time" or not price:
            raise ApiError(422, "ECO_PRIVATE_PACKAGE_PRICE", "收费应用、设计稿与作品须使用正数买断价")
        url = ""
    else:
        url = _validate_external_url(str(payload.get("external_url") or ""))
        if kind == "app":
            repo = urlparse(url)
            if not (
                repo.scheme == "https"
                and repo.netloc in APP_REPOSITORY_HOSTS
                and re.fullmatch(r"/[\w.-]+/[\w.-]+/?", repo.path, re.ASCII)
                and url == f"{repo.scheme}://{repo.netloc}{repo.path}"
            ):
                raise ApiError(422, "ECO_APP_REPOSITORY", "请填写 HTTPS 开源仓库主页")
    title = str(payload.get("title") or "").strip()
    if not (1 <= len(title) <= 160):
        raise ApiError(422, "ECO_TITLE_INVALID", "标题长度为 1-160 字")
    listing_id = new_id("eitem")
    slug_base = _slug(payload.get("slug") or title)
    slug = slug_base
    suffix = 1
    while connection.execute("SELECT 1 FROM eco_listings WHERE slug=?", (slug,)).fetchone():
        suffix += 1
        slug = f"{slug_base}-{suffix}"
    at = now_iso()
    connection.execute(
        """INSERT INTO eco_listings
        (id, creator_id, kind, title, slug, summary, description, cover_style, tags_json,
         external_url, preview_url, license_terms, pricing_model, price_cents, currency,
         iap_json, game_json, work_json, status, featured, is_demo, rating, rating_count,
         sales_count, version, min_client, sha256, size_bytes, published_at, created_at, updated_at)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'pending_review',
                0, 0, 0, 0, 0, ?, ?, ?, ?, NULL, ?, ?)""",
        (
            listing_id, creator["id"], kind, title, slug,
            str(payload.get("summary") or "")[:2000],
            str(payload.get("description") or "")[:20000],
            str(payload.get("cover_style") or "aurora")[:24],
            _dumps([str(tag)[:24] for tag in (payload.get("tags") or []) if str(tag).strip()][:12]),
            url, str(payload.get("preview_url") or "")[:500],
            str(payload.get("license_terms") or "personal")[:40], pricing, price,
            str(payload.get("currency") or "CNY")[:8],
            _dumps(payload.get("iap") or {}), _dumps(payload.get("game") or {}),
            _dumps(payload.get("work") or {}),
            str(payload.get("version") or "1.0.0")[:40],
            str(payload.get("min_client") or "0.0.0")[:40],
            str(payload.get("sha256") or "")[:64],
            int(payload.get("size_bytes") or 0),
            at, at,
        ),
    )
    if payload.get("changelog"):
        connection.execute(
            """INSERT INTO eco_listing_versions
            (id, listing_id, version, changelog, external_url, sha256, size_bytes, min_client, created_at)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)""",
            (
                new_id("evers"), listing_id, str(payload.get("version") or "1.0.0"),
                str(payload.get("changelog"))[:4000], url, str(payload.get("sha256") or "")[:64],
                int(payload.get("size_bytes") or 0), str(payload.get("min_client") or "0.0.0"), at,
            ),
        )
    row = connection.execute(
        "SELECT l.*, c.display_name AS creator_name FROM eco_listings l "
        "LEFT JOIN eco_creators c ON c.id=l.creator_id WHERE l.id=?", (listing_id,)
    ).fetchone()
    return _listing_view(row, detail=True)


def submit_listing(connection: sqlite3.Connection, identity: dict, listing_id: str) -> dict:
    _, email, _ = _actor(identity)
    creator = connection.execute("SELECT * FROM eco_creators WHERE email=?", (email,)).fetchone()
    if creator is None:
        raise ApiError(403, "ECO_CREATOR_REQUIRED", "请先申请成为创作者")
    row = connection.execute(
        "SELECT * FROM eco_listings WHERE id=? AND creator_id=?", (listing_id, creator["id"])
    ).fetchone()
    if row is None:
        raise ApiError(404, "ECO_LISTING_NOT_FOUND", "商品不存在或不属于你")
    connection.execute(
        "UPDATE eco_listings SET status='pending_review', updated_at=? WHERE id=?",
        (now_iso(), listing_id),
    )
    return {"id": listing_id, "status": "pending_review"}


# ---------------------------------------------------------------------------
# 订单、许可与桌面同步
# ---------------------------------------------------------------------------

def _entitlement_view(row: sqlite3.Row) -> dict:
    return {
        "id": row["id"],
        "order_id": row["order_id"],
        "listing_id": row["listing_id"],
        "license_key": row["license_key"],
        "license_scope": row["license_scope"],
        "seats": int(row["seats"]),
        "max_devices": int(row["max_devices"]),
        "status": row["status"],
        "install_plan": _json(row["install_plan_json"], {}),
        "issued_at": row["issued_at"],
        "revoked_at": row["revoked_at"],
        "used_seconds": int(row["used_seconds"] or 0),
    }


def _license_key(settings: Settings, order_id: str, listing_id: str, user_id: str) -> str:
    body = f"{order_id}.{listing_id}.{user_id}.{secrets.token_urlsafe(9)}"
    signature = hmac.new(
        (settings.session_secret or settings.privacy_salt or "marguerite-eco").encode("utf-8"),
        body.encode("utf-8"),
        hashlib.sha256,
    ).hexdigest()[:32]
    return f"MGECO-{secrets.token_hex(8).upper()}-{signature.upper()}"


def _install_plan(listing: sqlite3.Row, entitlement_id: str, license_key: str, order_id: str) -> dict:
    kind = listing["kind"]
    plan = {
        "schema": "marguerite.install-plan/v1",
        "entitlement_id": entitlement_id,
        "order_id": order_id,
        "listing_id": listing["id"],
        "kind": kind,
        "title": listing["title"],
        "version": listing["version"],
        "auto_enable": True,
        "license_key": license_key,
        "source": {
            "url": listing["external_url"],
            "sha256": listing["sha256"],
            "size_bytes": int(listing["size_bytes"] or 0),
            "hosted_by": "creator",
        },
        "target": {"scope": "user", "channel": kind},
        "actions": [],
    }
    if kind in PRIVATE_PACKAGE_KINDS and listing["pricing_model"] != "free":
        plan.update(mode="download", auto_enable=False, desktop_command="")
        plan["source"].update(
            url=f"/api/eco/listings/{listing['id']}/download",
            hosted_by="marketplace",
        )
    elif kind == "app":
        url = listing["external_url"] if listing["pricing_model"] == "free" else f"/api/eco/listings/{listing['id']}/download"
        plan.update(mode="repository" if listing["pricing_model"] == "free" else "download", auto_enable=False, desktop_command="")
        plan["source"].update(url=url, hosted_by="repository" if listing["pricing_model"] == "free" else "marketplace")
    elif kind in INSTALLABLE_KINDS:
        plan["mode"] = "install"
        plan["desktop_command"] = "market.install_url"
        plan["actions"] = [
            {"step": "download", "url": listing["external_url"], "verify_sha256": listing["sha256"]},
            {"step": "install", "command": "market.install_url", "auto_enable": True},
            {"step": "activate", "license_key": license_key},
        ]
    else:
        plan["mode"] = "library"
        plan["desktop_command"] = "market.library.add"
        plan["actions"] = [
            {"step": "add_to_library", "launch_url": listing["external_url"]},
            {"step": "activate", "license_key": license_key},
        ]
    return plan


def private_package_path(settings: Settings, filename: str) -> Path:
    """私有交付包的唯一路径规则：`<market_upload_dir>/eco-apps/<filename>`。

    `filename` 只能来自后台配置（见 PackageConfig 的文件名正则），这里再做一次
    resolve + 父目录相等校验，防止 `..`、符号链接或绝对路径穿越出私有目录。
    """
    root = (settings.market_upload_dir / "eco-apps").resolve()
    path = (root / (filename or "")).resolve()
    if path.parent != root or not path.is_file():
        raise ApiError(404, "ECO_PACKAGE_MISSING", "私有存储中没有应用包")
    return path


def _order_view(row: sqlite3.Row) -> dict:
    return {
        "id": row["id"], "listing_id": row["listing_id"], "buyer_email": row["buyer_email"],
        "quantity": int(row["quantity"]), "list_price_cents": int(row["list_price_cents"]),
        "amount_cents": int(row["amount_cents"]), "currency": row["currency"],
        "status": row["status"], "payment_provider": row["payment_provider"],
        "created_at": row["created_at"], "paid_at": row["paid_at"],
        "refunded_at": row["refunded_at"],
        "consent": _json(row["consent_json"], []),
    }


def create_order(
    connection: sqlite3.Connection,
    settings: Settings,
    identity: dict,
    payload: dict,
    *,
    evidence: dict | None = None,
) -> dict:
    user_id, email, _ = _actor(identity)
    listing_id = str(payload.get("listing_id") or "")
    extra, params = _visible_sql(settings)
    listing = connection.execute(
        f"SELECT * FROM eco_listings WHERE id=? AND status='active'{extra}",
        (listing_id, *params),
    ).fetchone()
    if listing is None:
        raise ApiError(404, "ECO_LISTING_NOT_FOUND", "商品不存在或未上架")
    if connection.execute(
        "SELECT 1 FROM eco_creators WHERE id=? AND email=?", (listing["creator_id"], email)
    ).fetchone():
        raise ApiError(403, "ECO_SELF_PURCHASE_FORBIDDEN", "不能购买自己发布的商品")
    if listing["kind"] in PRIVATE_PACKAGE_KINDS:
        if listing["kind"] == "app" and listing["pricing_model"] == "free":
            raise ApiError(409, "ECO_APP_REPOSITORY_ONLY", "请直接访问开源仓库")
        if listing["pricing_model"] != "free" and not listing["package_name"]:
            raise ApiError(409, "ECO_PACKAGE_UNCONFIGURED", "管理员尚未配置私有交付包")
    quantity = max(1, min(10, int(payload.get("quantity") or 1)))
    idempotency = str(payload.get("idempotency_key") or "")[:120]
    if idempotency:
        existing = connection.execute(
            "SELECT * FROM eco_orders WHERE buyer_user_id=? AND idempotency_key=?",
            (user_id, idempotency),
        ).fetchone()
        if existing is not None:
            return {"order": _order_view(existing), "reused": True}
    consent = accept_agreements(
        connection, settings, identity, "purchase",
        payload.get("agreements") or [], evidence=evidence,
    )
    list_price = int(listing["price_cents"]) * quantity
    amount = list_price
    order_id = new_id("eord")
    connection.execute(
        """INSERT INTO eco_orders
        (id, listing_id, buyer_user_id, buyer_email, quantity, list_price_cents,
         amount_cents, currency, status, payment_provider, idempotency_key, consent_json, created_at)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, 'created', '', ?, ?, ?)""",
        (
            order_id, listing_id, user_id, email, quantity, list_price, amount,
            listing["currency"], idempotency, _dumps(consent), now_iso(),
        ),
    )
    order = connection.execute("SELECT * FROM eco_orders WHERE id=?", (order_id,)).fetchone()
    if amount == 0:
        paid = _finalize_order(connection, settings, identity, order, "free")
        return {"order": paid["order"], "entitlement": paid["entitlement"], "reused": False}
    return {"order": _order_view(order), "reused": False}


def _finalize_order(
    connection: sqlite3.Connection,
    settings: Settings,
    identity: dict,
    order: sqlite3.Row,
    provider: str,
) -> dict:
    if order["status"] == "paid":
        entitlement = connection.execute(
            "SELECT * FROM eco_entitlements WHERE order_id=?", (order["id"],)
        ).fetchone()
        return {"order": _order_view(order), "entitlement": _entitlement_view(entitlement)}
    user_id, email, _ = _actor(identity)
    listing = connection.execute(
        "SELECT * FROM eco_listings WHERE id=?", (order["listing_id"],)
    ).fetchone()
    if listing is None:
        raise ApiError(409, "ECO_LISTING_GONE", "商品已被移除，无法交付")
    entitlement_id = new_id("eent")
    license_key = _license_key(settings, order["id"], listing["id"], user_id)
    plan = _install_plan(listing, entitlement_id, license_key, order["id"])
    at = now_iso()
    connection.execute(
        """INSERT INTO eco_entitlements
        (id, order_id, listing_id, buyer_user_id, buyer_email, license_key,
         license_scope, seats, max_devices, status, install_plan_json, issued_at)
        VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, 'active', ?, ?)""",
        (
            entitlement_id, order["id"], listing["id"], user_id, email, license_key,
            listing["license_terms"], 1, 3, _dumps(plan), at,
        ),
    )
    commission = connection.execute('SELECT commission_bps FROM eco_creators WHERE id=?', (listing['creator_id'],)).fetchone()[0]
    if commission is None:
        commission = economy_settings(connection)['platform_commission_bps']
    share = order['amount_cents'] * (10000 - commission) // 10000
    connection.execute(
        "UPDATE eco_orders SET status='paid', payment_provider=?, paid_at=?, author_share_cents=? WHERE id=?",
        (provider, at, share, order["id"]),
    )
    connection.execute(
        "UPDATE eco_listings SET sales_count=sales_count+1, updated_at=? WHERE id=?",
        (at, listing["id"]),
    )
    connection.execute(
        "UPDATE eco_creators SET sales_count=sales_count+1 WHERE id=?",
        (listing["creator_id"],),
    )
    order = connection.execute("SELECT * FROM eco_orders WHERE id=?", (order["id"],)).fetchone()
    entitlement = connection.execute(
        "SELECT * FROM eco_entitlements WHERE id=?", (entitlement_id,)
    ).fetchone()
    return {"order": _order_view(order), "entitlement": _entitlement_view(entitlement)}


def pay_order(
    connection: sqlite3.Connection,
    settings: Settings,
    identity: dict,
    order_id: str,
    provider: str,
) -> dict:
    user_id, _, _ = _actor(identity)
    order = connection.execute(
        "SELECT * FROM eco_orders WHERE id=? AND buyer_user_id=?", (order_id, user_id)
    ).fetchone()
    if order is None:
        raise ApiError(404, "ECO_ORDER_NOT_FOUND", "订单不存在")
    if order["status"] == "paid":
        return _finalize_order(connection, settings, identity, order, order["payment_provider"])
    if order["status"] != "created":
        raise ApiError(409, "ECO_ORDER_STATE_INVALID", "订单当前状态不可支付")
    listing = connection.execute(
        "SELECT status FROM eco_listings WHERE id=?", (order["listing_id"],)
    ).fetchone()
    if listing is None or listing["status"] != "active":
        raise ApiError(409, "ECO_LISTING_UNAVAILABLE", "商品已停止销售，订单无法继续支付")
    if provider == "wallet":
        org_id = _org_id(connection, identity)
        amount = int(order["amount_cents"])
        balance = int(billing_accounts.balance_of(connection, org_id)["balance_minor"])
        if balance < amount:
            raise ApiError(402, "ECO_CREDITS_INSUFFICIENT", "余额不足，请先充值")
        try:
            if amount > 0:
                billing_accounts.charge(
                    connection, org_id=org_id, amount_minor=amount,
                    idempotency_key=f"eco-order:{order_id}", source_type="eco_order", source_id=order_id,
                    actor_type="user", actor_id=user_id, memo=f"购买订单 {order_id}",
                )
        except ApiError as exc:
            if exc.code == "BALANCE_INSUFFICIENT":
                raise ApiError(402, "ECO_CREDITS_INSUFFICIENT", "余额不足，请先充值") from exc
            raise
    elif provider == "sandbox":
        # 生产环境只允许演示商品的沙箱支付；is_demo 行会被迁移清理，
        # 因此生产态等价于「全拒绝」。旧条件 `not order_id.startswith("eord_")`
        # 恒为 False（订单号一律以 eord_ 开头），是无效守卫，已删除。
        listing = connection.execute(
            "SELECT is_demo FROM eco_listings WHERE id=?", (order["listing_id"],)
        ).fetchone()
        if production_mode() and (listing is None or not listing["is_demo"]):
            raise ApiError(403, "ECO_SANDBOX_FORBIDDEN", "生产环境禁止沙箱支付")
    else:
        raise ApiError(422, "ECO_PAYMENT_PROVIDER_INVALID", "不支持的支付渠道")
    return _finalize_order(connection, settings, identity, order, provider)


def my_entitlements(connection: sqlite3.Connection, settings: Settings, identity: dict) -> dict:
    user_id, _, _ = _actor(identity)
    rows = connection.execute(
        """SELECT e.*, l.title, l.kind, l.cover_style, l.external_url, l.version,
        l.status AS listing_status
        FROM eco_entitlements e JOIN eco_listings l ON l.id=e.listing_id
        WHERE e.buyer_user_id=? ORDER BY e.issued_at DESC""",
        (user_id,),
    ).fetchall()
    items = []
    for row in rows:
        withdrawn = row["listing_status"] == "withdrawn"
        entitlement = _entitlement_view(row)
        if withdrawn:
            entitlement["install_plan"] = {}
        items.append({
            **entitlement,
            "title": row["title"], "kind": row["kind"], "cover_style": row["cover_style"],
            "external_url": "" if withdrawn else row["external_url"],
            "version": row["version"], "listing_status": row["listing_status"],
            "delivery_available": not withdrawn,
        })
    return {"items": items, "source": "entitlement-ledger"}


def desktop_sync(connection: sqlite3.Connection, settings: Settings, identity: dict) -> dict:
    data = my_entitlements(connection, settings, identity)
    wallet = wallet_view(connection, identity)
    queue = []
    for item in data["items"]:
        if item["status"] != "active" or not item["delivery_available"]:
            continue
        plan = item.get("install_plan") or {}
        queue.append({
            "entitlement_id": item["id"],
            "listing_id": item["listing_id"],
            "title": item["title"],
            "kind": item["kind"],
            "mode": plan.get("mode", "library"),
            "desktop_command": plan.get("desktop_command", ""),
            "actions": plan.get("actions", []),
            "license_key": item["license_key"],
            "auto_enable": bool(plan.get("auto_enable", True)),
            "source_url": plan.get("source", {}).get("url", ""),
        })
    return {
        "schema": "marguerite.desktop-sync/v1",
        "entitlements": data["items"],
        "install_queue": queue,
        "wallet": wallet,
        "generated_at": now_iso(),
        "note": "桌面端按 install_queue 逐项执行；平台不代管文件，只签发许可与安装指令。",
    }


def refund_order(
    connection: sqlite3.Connection,
    settings: Settings,
    identity: dict,
    order_id: str,
    reason: str,
) -> dict:
    user_id, _, _ = _actor(identity)
    order = connection.execute(
        "SELECT * FROM eco_orders WHERE id=? AND buyer_user_id=?", (order_id, user_id)
    ).fetchone()
    if order is None:
        raise ApiError(404, "ECO_ORDER_NOT_FOUND", "订单不存在")
    if order["status"] != "paid":
        raise ApiError(409, "ECO_REFUND_STATE_INVALID", "只有已支付订单可以申请退款")
    economy = economy_settings(connection)
    paid_at = datetime.fromisoformat(order["paid_at"]) if order["paid_at"] else None
    if paid_at and datetime.now(TZ) - paid_at > timedelta(days=int(economy["refund_window_days"])):
        raise ApiError(409, "ECO_REFUND_WINDOW_CLOSED", "已超过无理由退款窗口")
    entitlement = connection.execute(
        "SELECT * FROM eco_entitlements WHERE order_id=?", (order_id,)
    ).fetchone()
    if entitlement and int(entitlement["used_seconds"] or 0) > int(economy["refund_usage_seconds"]):
        raise ApiError(409, "ECO_REFUND_USED", "该商品已产生实质使用，不支持无理由退款")
    at = now_iso()
    connection.execute(
        "UPDATE eco_orders SET status='refunded', refunded_at=?, revoked_reason=? WHERE id=?",
        (at, reason[:300], order_id),
    )
    if entitlement is not None:
        connection.execute(
            "UPDATE eco_entitlements SET status='revoked', revoked_at=? WHERE id=?",
            (at, entitlement["id"]),
        )
    if order["payment_provider"] == "wallet":
        amount = int(order["amount_cents"])
        if amount > 0:
            org_id = _org_id(connection, identity)
            billing_accounts.refund_to_balance(
                connection, org_id=org_id, amount_minor=amount,
                idempotency_key=f"eco-refund:{order_id}", source_type="eco_order_refund", source_id=order_id,
                actor_type="user", actor_id=user_id, memo="订单退款",
            )
    connection.execute(
        "UPDATE eco_listings SET sales_count=MAX(0, sales_count-1) WHERE id=?", (order["listing_id"],)
    )
    connection.execute(
        """UPDATE eco_creators SET sales_count=MAX(0, sales_count-1)
        WHERE id=(SELECT creator_id FROM eco_listings WHERE id=?)""",
        (order["listing_id"],),
    )
    return {"order_id": order_id, "status": "refunded", "refunded_at": at, "reason": reason[:300]}


# ---------------------------------------------------------------------------
# 游戏专区：地图层级、积分入场、结算与反作弊
# ---------------------------------------------------------------------------

def game_maps(connection: sqlite3.Connection) -> dict:
    data = _settings_value(connection, "game_maps", {"maps": []})
    maps = data.get("maps") if isinstance(data.get("maps"), list) else []
    return {"maps": maps, "source": "eco_settings.game_maps"}


def _map_rule(connection: sqlite3.Connection, map_code: str, tier: str) -> dict:
    for item in game_maps(connection)["maps"]:
        if item.get("code") != map_code:
            continue
        for rule in item.get("tiers") or []:
            if rule.get("tier") == tier:
                return {
                    "code": map_code, "map_name": item.get("name", map_code),
                    "tier": tier, "tier_name": rule.get("name", tier),
                    "entry_points": int(rule.get("entry_points") or 0),
                    "bot_damage_bp": int(rule.get("bot_damage_bp") or 10000),
                    "payout_bp": int(rule.get("payout_bp") or 10000),
                    "max_players": int(rule.get("max_players") or 12),
                }
    raise ApiError(422, "ECO_GAME_MAP_INVALID", "未知的地图或难度层级")


def game_enter(
    connection: sqlite3.Connection,
    settings: Settings,
    identity: dict,
    payload: dict,
    *,
    evidence: dict | None = None,
) -> dict:
    accept_agreements(connection, settings, identity, "game", payload.get("agreements") or [], evidence=evidence)
    rule = _map_rule(connection, str(payload.get("map") or ""), str(payload.get("tier") or ""))
    economy = economy_settings(connection)
    user_id, _, _ = _actor(identity)
    entry = int(rule["entry_points"])
    if entry > 0:
        wallet_apply(
            connection, identity, kind="game_entry", points_delta=-entry,
            ref=f"{rule['code']}:{rule['tier']}", note="游戏入场消耗",
        )
    run_id = new_id("erun")
    proof = hmac.new(
        (settings.session_secret or "eco-game").encode("utf-8"),
        f"{run_id}:{user_id}:{rule['code']}:{rule['tier']}".encode("utf-8"),
        hashlib.sha256,
    ).hexdigest()
    connection.execute(
        """INSERT INTO eco_game_runs
        (id, user_id, listing_id, map_code, tier, entry_points, result, proof_hash, created_at)
        VALUES (?, ?, ?, ?, ?, ?, 'pending', ?, ?)""",
        (
            run_id, user_id, str(payload.get("listing_id") or ""), rule["code"],
            rule["tier"], entry, proof, now_iso(),
        ),
    )
    return {
        "run_id": run_id,
        "proof": proof,
        "rule": rule,
        "entry_points": entry,
        "caps": {
            "max_kills": int(economy["game_max_kills"]),
            "max_duration_seconds": int(economy["game_max_duration_seconds"]),
            "max_loot_value": int(economy["game_max_loot_value"]),
            "max_points_per_run": entry * int(economy["game_max_points_per_run_multiplier"]) + int(economy["game_max_points_per_run_flat"]),
        },
        "anti_cheat": {
            "server_capped": True,
            "duplicate_run_rejected": True,
            "requires_client_integrity": True,
            "requires_run_proof": True,
        },
    }


def _ac_flags(payload: dict, rule: dict, economy: dict | None = None) -> list[str]:
    eco = economy or DEFAULT_ECONOMY
    flags = []
    kills = int(payload.get("kills") or 0)
    headshots = int(payload.get("headshots") or 0)
    loot = int(payload.get("loot_value") or 0)
    duration = int(payload.get("duration_seconds") or 0)
    if duration < int(eco["game_min_duration_seconds"]) and kills > 0:
        flags.append("DURATION_TOO_SHORT")
    if duration > 0 and kills / max(1, duration / 60) > int(eco["game_max_kill_rate_per_min"]):
        flags.append("KILL_RATE_IMPLAUSIBLE")
    if kills > 0 and loot / kills > int(eco["game_max_loot_per_kill"]):
        flags.append("LOOT_PER_KILL_IMPLAUSIBLE")
    if kills >= 10 and headshots / max(1, kills) > 0.95:
        flags.append("HEADSHOT_RATIO_IMPLAUSIBLE")
    integrity = int(payload.get("integrity_score") or 100)
    if integrity < 60:
        flags.append("CLIENT_INTEGRITY_LOW")
    if payload.get("client_hash") and payload.get("expected_client_hash"):
        if payload["client_hash"] != payload["expected_client_hash"]:
            flags.append("CLIENT_HASH_MISMATCH")
    if int(rule["bot_damage_bp"]) < 8000:
        flags.append("RULE_TAMPERED")
    return flags


def game_settle(
    connection: sqlite3.Connection,
    settings: Settings,
    identity: dict,
    payload: dict,
) -> dict:
    user_id, _, _ = _actor(identity)
    run_id = str(payload.get("run_id") or "")
    # 同一对局的并发结算只能有一个赢家。
    if not connection.in_transaction:
        connection.execute("BEGIN IMMEDIATE")
    run = connection.execute(
        "SELECT * FROM eco_game_runs WHERE id=? AND user_id=?", (run_id, user_id)
    ).fetchone()
    if run is None:
        raise ApiError(404, "ECO_GAME_RUN_NOT_FOUND", "对局不存在")
    if run["result"] != "pending":
        raise ApiError(409, "ECO_GAME_RUN_SETTLED", "该对局已结算，禁止重复领取")
    proof = str(payload.get("proof") or "")
    if not proof or not hmac.compare_digest(str(run["proof_hash"]), proof):
        raise ApiError(403, "ECO_GAME_PROOF_INVALID", "对局令牌无效或不属于本次行动")
    rule = _map_rule(connection, run["map_code"], run["tier"])
    economy = economy_settings(connection)
    kills = max(0, min(int(economy["game_max_kills"]), int(payload.get("kills") or 0)))
    headshots = max(0, min(kills, int(payload.get("headshots") or 0)))
    loot = max(0, min(int(economy["game_max_loot_value"]), int(payload.get("loot_value") or 0)))
    duration = max(0, min(int(economy["game_max_duration_seconds"]), int(payload.get("duration_seconds") or 0)))
    extracted = 1 if payload.get("extracted") else 0
    integrity = max(0, min(100, int(payload.get("integrity_score") or 100)))
    flags = _ac_flags(
        {**payload, "kills": kills, "headshots": headshots, "loot_value": loot,
         "duration_seconds": duration, "integrity_score": integrity},
        rule, economy,
    )
    if flags:
        points = 0
        credits = 0
        result = "flagged"
    else:
        # 游戏只提供适量玩法奖励：基础值远低于后台单局/每日上限，
        # 真正的大额积分必须由余额或直接支付购买。
        base = 10 + kills * 3 + loot // 500 + (20 if extracted else 0)
        points = base * int(rule["payout_bp"]) // 10000
        cap = (int(run["entry_points"]) * int(economy["game_max_points_per_run_multiplier"])
               + int(economy["game_max_points_per_run_flat"]))
        points = min(points, cap)
        today = datetime.now(TZ).date().isoformat()
        earned_today = connection.execute(
            "SELECT COALESCE(SUM(points_awarded), 0) FROM eco_game_runs WHERE user_id=? AND result='settled' AND created_at LIKE ?",
            (user_id, f"{today}%"),
        ).fetchone()[0]
        remaining = max(0, int(economy["game_daily_earn_cap_points"]) - int(earned_today or 0))
        if points > remaining:
            flags.append("DAILY_CAP_CLAMPED")
            points = remaining
        # 默认只发积分；余额必须由用户按公开比例兑换，避免结算时二次铸币。
        credits = points * int(economy["game_credit_award_bps"]) // 10000
        result = "settled"
    at = now_iso()
    connection.execute(
        """UPDATE eco_game_runs SET result=?, extracted=?, kills=?, headshots=?, loot_value=?,
        duration_seconds=?, points_awarded=?, credits_awarded_cents=?, integrity_score=?,
        flags_json=?, settled_at=? WHERE id=?""",
        (
            result, extracted, kills, headshots, loot, duration, points, credits,
            integrity, _dumps(flags), at, run_id,
        ),
    )
    if points or credits:
        wallet_apply(
            connection, identity, kind="game_reward", points_delta=points,
            credits_delta_cents=credits, ref=run_id,
            note=f"{rule['map_name']}·{rule['tier_name']} 结算",
        )
    return {
        "run_id": run_id,
        "result": result,
        "points_awarded": points,
        "credits_awarded_cents": credits,
        "integrity_score": integrity,
        "flags": flags,
        "rule": rule,
        "settled_at": at,
        "note": "异常对局不计收益；收益上限由单局与每日双重约束。",
    }


def game_history(connection: sqlite3.Connection, identity: dict) -> dict:
    user_id, _, _ = _actor(identity)
    rows = connection.execute(
        "SELECT * FROM eco_game_runs WHERE user_id=? ORDER BY created_at DESC LIMIT 50",
        (user_id,),
    ).fetchall()
    return {
        "items": [
            {
                "id": item["id"], "map": item["map_code"], "tier": item["tier"],
                "entry_points": item["entry_points"], "result": item["result"],
                "kills": item["kills"], "loot_value": item["loot_value"],
                "points_awarded": item["points_awarded"],
                "credits_awarded_cents": item["credits_awarded_cents"],
                "flags": _json(item["flags_json"], []), "created_at": item["created_at"],
            }
            for item in rows
        ]
    }


# ---------------------------------------------------------------------------
# 评价与后台
# ---------------------------------------------------------------------------

def create_review(connection: sqlite3.Connection, identity: dict, payload: dict) -> dict:
    user_id, email, display = _actor(identity)
    listing_id = str(payload.get("listing_id") or "")
    rating = int(payload.get("rating") or 0)
    if rating < 1 or rating > 5:
        raise ApiError(422, "ECO_REVIEW_RATING_INVALID", "评分必须为 1-5")
    listing = connection.execute(
        "SELECT id, creator_id FROM eco_listings WHERE id=?", (listing_id,)
    ).fetchone()
    if listing is None:
        raise ApiError(404, "ECO_LISTING_NOT_FOUND", "商品不存在或未上架")
    if connection.execute(
        "SELECT 1 FROM eco_creators WHERE id=? AND email=?", (listing["creator_id"], email)
    ).fetchone():
        raise ApiError(403, "ECO_SELF_REVIEW_FORBIDDEN", "不能评价自己发布的商品")
    # 评价必须挂在买家自己的已支付订单上：既挡住「只凭 entitlement 就刷评价」，
    # 也让「一单一评」有稳定的 (order_id, user_id) 去重键。
    order_id = str(payload.get("order_id") or "")
    if order_id:
        order = connection.execute(
            "SELECT id FROM eco_orders WHERE id=? AND buyer_user_id=? AND listing_id=? AND status='paid'",
            (order_id, user_id, listing_id),
        ).fetchone()
    else:
        order = connection.execute(
            """SELECT id FROM eco_orders
            WHERE buyer_user_id=? AND listing_id=? AND status='paid'
            ORDER BY paid_at DESC, created_at DESC LIMIT 1""",
            (user_id, listing_id),
        ).fetchone()
    if order is None:
        raise ApiError(403, "ECO_REVIEW_PURCHASE_REQUIRED", "只有已购买用户可以评价")
    order_id = order["id"]
    if connection.execute(
        "SELECT 1 FROM eco_reviews WHERE order_id=? AND user_id=?", (order_id, user_id)
    ).fetchone():
        raise ApiError(409, "ECO_REVIEW_DUPLICATE", "该订单已评价过，不能重复评分")
    at = now_iso()
    review_id = new_id("erev")
    connection.execute(
        """INSERT INTO eco_reviews
        (id, listing_id, order_id, user_id, display_name, rating, body, status, created_at)
        VALUES (?, ?, ?, ?, ?, ?, ?, 'pending', ?)""",
        (
            review_id, listing_id, order_id, user_id,
            display[:80] or "匿名用户", rating, str(payload.get("body") or "")[:2000], at,
        ),
    )
    return {"id": review_id, "status": "pending", "created_at": at}


def moderate_review(connection: sqlite3.Connection, review_id: str, decision: str) -> dict:
    transitions = {"approve": ("pending", "published"), "reject": ("pending", "rejected"),
                   "withdraw": ("published", "withdrawn")}
    previous, status = transitions[decision]
    changed = connection.execute(
        "UPDATE eco_reviews SET status=? WHERE id=? AND status=?", (status, review_id, previous)
    ).rowcount
    row = connection.execute("SELECT listing_id FROM eco_reviews WHERE id=?", (review_id,)).fetchone()
    if row is None:
        raise ApiError(404, "ECO_REVIEW_NOT_FOUND", "评价不存在")
    if not changed:
        raise ApiError(409, "ECO_REVIEW_STATE_CONFLICT", "评价当前状态不允许此操作")
    listing_id = row["listing_id"]
    aggregate = connection.execute(
        "SELECT AVG(rating), COUNT(*) FROM eco_reviews WHERE listing_id=? AND status='published'",
        (listing_id,),
    ).fetchone()
    connection.execute(
        "UPDATE eco_listings SET rating=?, rating_count=? WHERE id=?",
        (round(float(aggregate[0] or 0), 2), int(aggregate[1] or 0), listing_id),
    )
    return {"id": review_id, "listing_id": listing_id, "previous_status": previous, "status": status}


def admin_summary(connection: sqlite3.Connection) -> dict:
    paid = connection.execute(
        "SELECT COUNT(*) AS orders, COALESCE(SUM(amount_cents), 0) AS gmv FROM eco_orders WHERE status='paid'"
    ).fetchone()
    pending = connection.execute(
        "SELECT COUNT(*) FROM eco_listings WHERE status='pending_review'"
    ).fetchone()[0]
    creators = connection.execute(
        "SELECT COUNT(*) FROM eco_creators WHERE status='verified'"
    ).fetchone()[0]
    listings = connection.execute(
        "SELECT COUNT(*) FROM eco_listings WHERE status='active'"
    ).fetchone()[0]
    flagged = connection.execute(
        "SELECT COUNT(*) FROM eco_game_runs WHERE result='flagged'"
    ).fetchone()[0]
    return {
        "orders": int(paid["orders"] or 0),
        "gmv_cents": int(paid["gmv"] or 0),
        "gmv": round(int(paid["gmv"] or 0) / 100, 2),
        "pending_review": int(pending or 0),
        "verified_creators": int(creators or 0),
        "active_listings": int(listings or 0),
        "flagged_runs": int(flagged or 0),
        "commission_bps": economy_settings(connection)["platform_commission_bps"],
    }


def admin_queue(connection: sqlite3.Connection, status: str = "pending_review") -> dict:
    rows = connection.execute(
        """SELECT l.*, c.display_name AS creator_name FROM eco_listings l
        LEFT JOIN eco_creators c ON c.id=l.creator_id
        WHERE l.status=? ORDER BY l.created_at ASC LIMIT 100""",
        (status,),
    ).fetchall()
    return {"items": [_listing_view(row, detail=True) for row in rows], "status": status}


def admin_review(connection: sqlite3.Connection, actor: str, listing_id: str, decision: str, reason: str,
                 *, settings: Settings, license_id: str = "", license_url: str = "") -> dict:
    if decision not in {"approve", "reject", "delist", "withdraw"}:
        raise ApiError(422, "ECO_REVIEW_DECISION_INVALID", "未知的审核动作")
    row = connection.execute("SELECT * FROM eco_listings WHERE id=?", (listing_id,)).fetchone()
    if row is None:
        raise ApiError(404, "ECO_LISTING_NOT_FOUND", "商品不存在")
    at = now_iso()
    if decision == "approve":
        if row['kind'] == 'app' and row['pricing_model'] == 'free':
            repo = row['external_url'].rstrip('/')
            if (license_id not in {'MIT', 'Apache-2.0', 'BSD-2-Clause', 'BSD-3-Clause', 'GPL-2.0-only', 'GPL-3.0-only', 'MPL-2.0', 'ISC'}
                    or not re.fullmatch(re.escape(repo) + r'/(?:-/)?blob/[0-9a-f]{40}/(?:LICENSE|COPYING)(?:\.(?:md|txt))?', license_url)):
                raise ApiError(422, 'ECO_LICENSE_EVIDENCE', '须人工核对开源许可，并提供同仓库固定提交的许可文件链接')
            reason = f'{license_id} {license_url} {reason}'
            connection.execute('UPDATE eco_listings SET license_terms=? WHERE id=?', (license_id, listing_id))
        if row['kind'] in PRIVATE_PACKAGE_KINDS and row['pricing_model'] != 'free':
            if not row['package_name']:
                raise ApiError(409, 'ECO_PACKAGE_REQUIRED', '请先配置私有交付包')
            if row['delivery_mode'] != 'local':
                raise ApiError(409, 'ECO_DELIVERY_MODE_UNSUPPORTED', '该商品使用已停用的交付模式，请重新配置本地私有包')
            # 本机直发必须在审批前确认包已落盘且非空，否则上架后买家付款也拿不到文件。
            try:
                package = private_package_path(settings, row['package_name'])
            except ApiError as exc:
                raise ApiError(409, 'ECO_PACKAGE_MISSING',
                               '本地交付包缺失，请先在后台配置包文件再上架') from exc
            if package.stat().st_size <= 0:
                raise ApiError(409, 'ECO_PACKAGE_EMPTY', '本地交付包为空，请重新上传后再上架')
        status = "active"
        published = row["published_at"] or at
    elif decision == "reject":
        status = "rejected"
        published = row["published_at"]
    elif decision == "delist":
        status = "delisted"
        published = row["published_at"]
    else:
        if not reason.strip():
            raise ApiError(422, "ECO_WITHDRAW_REASON_REQUIRED", "紧急撤回必须填写原因")
        status = "withdrawn"
        published = row["published_at"]
    connection.execute(
        "UPDATE eco_listings SET status=?, published_at=?, updated_at=? WHERE id=?",
        (status, published, at, listing_id),
    )
    connection.execute(
        """INSERT INTO eco_moderation_events (id, listing_id, actor, action, reason, created_at)
        VALUES (?, ?, ?, ?, ?, ?)""",
        (new_id("emod"), listing_id, actor, decision, reason[:500], at),
    )
    return {"id": listing_id, "status": status, "decision": decision, "at": at}


def admin_runs(connection: sqlite3.Connection, status: str = "flagged") -> dict:
    rows = connection.execute(
        """SELECT * FROM eco_game_runs WHERE result=? ORDER BY created_at DESC LIMIT 100""",
        (status,),
    ).fetchall()
    return {
        "status": status,
        "items": [
            {
                "id": row["id"], "user_id": row["user_id"], "listing_id": row["listing_id"],
                "map": row["map_code"], "tier": row["tier"], "entry_points": row["entry_points"],
                "result": row["result"], "kills": row["kills"], "headshots": row["headshots"],
                "loot_value": row["loot_value"], "duration_seconds": row["duration_seconds"],
                "points_awarded": row["points_awarded"], "integrity_score": row["integrity_score"],
                "flags": _json(row["flags_json"], []), "created_at": row["created_at"],
            }
            for row in rows
        ],
    }


def admin_payouts(connection: sqlite3.Connection) -> dict:
    economy = economy_settings(connection)
    rows = connection.execute(
        """SELECT c.id, c.display_name, c.commission_bps,
        COALESCE(SUM(o.amount_cents), 0) AS gross,
        SUM(COALESCE(o.author_share_cents, o.amount_cents * (10000 - COALESCE(c.commission_bps, ?)) / 10000, 0)) AS net,
        COUNT(o.id) AS orders
        FROM eco_creators c
        LEFT JOIN eco_listings l ON l.creator_id=c.id
        LEFT JOIN eco_orders o ON o.listing_id=l.id AND o.status='paid'
            AND o.buyer_email<>c.email
        GROUP BY c.id ORDER BY gross DESC""", (economy['platform_commission_bps'],)
    ).fetchall()
    items = []
    for row in rows:
        gross = int(row["gross"] or 0)
        commission = row['commission_bps'] if row['commission_bps'] is not None else economy['platform_commission_bps']
        net = int(row['net'])
        items.append({
            "creator_id": row["id"], "display_name": row["display_name"],
            "orders": int(row["orders"] or 0), "gross_cents": gross,
            "commission_bps": commission, "net_cents": net,
            "settlement_days": int(economy["settlement_days"]),
        })
    return {"items": items, "source": "paid-orders-derived"}
