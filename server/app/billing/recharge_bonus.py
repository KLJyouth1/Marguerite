"""充值送：按单笔实付金额匹配规则，支持叠加与单用户上限。

设计边界：
* 规则命中只看「活动窗口 + 单笔金额 + 该组织已兑换次数」，不在内存里累计；
* 每次命中先写 ``mt_recharge_bonus_redemptions``，再发星辰/重置卡，二者同一事务；
* 不叠加时只取「门槛最高、优先级最高」的一条，避免低门槛规则被大额充值顺手薅走；
* 叠加时只叠加 ``stackable=1`` 的规则，非叠加规则不会因为大额充值而全部生效。
"""
from __future__ import annotations

from typing import Any

from app import rewards
from app.multitenant.util import now_ms

BONUS_KIND = "recharge"

# HARDCODED-CONSTANTS
# 0 = 不限额（per_user_limit 的约定值）。
NO_LIMIT = 0


def _value(row: Any, key: str, default: Any = None) -> Any:
    try:
        return row[key]
    except (KeyError, IndexError, TypeError):
        return default


def _used_count(connection, rule, org_id: str) -> int:
    row = connection.execute(
        """SELECT COUNT(*) AS n FROM mt_recharge_bonus_redemptions
        WHERE bonus_id=? AND org_id=? AND created_at_ms>=? AND created_at_ms<=?""",
        (rule["id"], org_id, int(rule["starts_at_ms"]), int(rule["ends_at_ms"])),
    ).fetchone()
    return int(row["n"] if row is not None else 0)


def select_rules(connection, *, org_id: str, amount_minor: int, at_ms: int) -> list[Any]:
    """返回本次应当生效的规则列表（已按叠加与单用户上限过滤）。"""
    rows = connection.execute(
        """SELECT * FROM mt_recharge_bonuses
        WHERE active=1 AND starts_at_ms<=? AND ends_at_ms>? AND min_amount_minor<=?
        ORDER BY min_amount_minor DESC, priority DESC, id ASC""",
        (at_ms, at_ms, int(amount_minor)),
    ).fetchall()
    candidates: list[Any] = []
    for row in rows:
        limit = int(_value(row, "per_user_limit", NO_LIMIT) or NO_LIMIT)
        if limit > 0 and _used_count(connection, row, org_id) >= limit:
            continue
        candidates.append(row)
    if not candidates:
        return []
    best = candidates[0]
    if int(_value(best, "stackable", 0) or 0) == 1:
        return [row for row in candidates if int(_value(row, "stackable", 0) or 0) == 1]
    return [best]


def _rule_view(row, *, stars: int, cards: int) -> dict[str, Any]:
    return {
        "id": row["id"], "name": row["name"], "min_amount_minor": int(row["min_amount_minor"]),
        "stars": stars, "cards": cards,
        "stackable": bool(int(_value(row, "stackable", 0) or 0)),
        "per_user_limit": int(_value(row, "per_user_limit", NO_LIMIT) or NO_LIMIT),
    }


def apply(
    connection,
    *,
    org_id: str,
    user_id: str,
    amount_minor: int,
    source_key: str,
    at_ms: int | None = None,
) -> dict[str, Any]:
    """命中并发放充值送；同一 ``source_key`` 对同一规则只会入账一次。"""
    at = now_ms() if at_ms is None else int(at_ms)
    rules = select_rules(connection, org_id=org_id, amount_minor=amount_minor, at_ms=at)
    result: dict[str, Any] = {
        "rule": None, "stars": 0, "cards": 0, "rules": [], "stacked": False,
    }
    if not rules:
        return result
    total_stars = 0
    total_cards = 0
    for row in rules:
        stars = int(row["bonus_stars"] or 0)
        cards = int(row["bonus_cards"] or 0)
        source_id = f"{BONUS_KIND}:{source_key}:{row['id']}"
        cursor = connection.execute(
            """INSERT INTO mt_recharge_bonus_redemptions
            (id, bonus_id, org_id, user_id, amount_minor, bonus_stars, bonus_cards,
             source_id, created_at_ms)
            VALUES(?,?,?,?,?,?,?,?,?) ON CONFLICT(bonus_id,org_id,source_id) DO NOTHING""",
            (f"rbr_{at}_{row['id']}_{org_id}", row["id"], org_id, user_id, int(amount_minor),
             stars, cards, source_id, at),
        )
        if cursor.rowcount != 1:
            # 同一笔充值的重放：规则已记录，不再二次赠送。
            continue
        if stars > 0:
            rewards.apply(
                connection, org_id=org_id, delta=stars, kind=BONUS_KIND,
                reason=f"充值送 · {row['name']}", source_id=source_id,
                actor_type="system", actor_id="recharge", at_ms=at,
            )
        if cards > 0:
            rewards.issue_cards(
                connection, org_id=org_id, count=cards,
                reason=f"充值送 · {row['name']}", actor="system:recharge",
                source="recharge", source_id=source_id, at_ms=at,
            )
        total_stars += stars
        total_cards += cards
        result["rules"].append(_rule_view(row, stars=stars, cards=cards))
    if result["rules"]:
        result["stacked"] = len(result["rules"]) > 1
        result["rule"] = " + ".join(item["name"] for item in result["rules"])
        result["stars"] = total_stars
        result["cards"] = total_cards
    return result
