from __future__ import annotations

import json
import os
from pathlib import Path
import sqlite3
import tempfile


def _column(row: sqlite3.Row, name: str, default=None):
    return row[name] if name in row.keys() else default


def campaign_dict(row: sqlite3.Row) -> dict:
    pages = json.loads(row["visible_pages_json"])
    return {
        "id": row["id"], "title": row["title"], "start": row["start"], "end": row["end"],
        "page": pages[0] if pages else "", "visible_pages": pages,
        "scope": row["scope"], "note": row["note"],
        # 官网活动位（2026-11-14）：全部来自 campaigns 表，接口不做任何示例值兜底。
        "description": _column(row, "description", "") or "",
        "cta_label": _column(row, "cta_label", "") or "",
        "cta_url": _column(row, "cta_url", "") or "",
        "discount_percent": int(_column(row, "discount_percent", 0) or 0),
        "discount_code": _column(row, "discount_code", "") or "",
        "discount_note": _column(row, "discount_note", "") or "",
    }


def tier_price(cents: int | None) -> int | float | None:
    """价格真值：整元导出为 int，带分才用 float；企业待定为 None，绝不补 0。"""
    if cents is None:
        return None
    if isinstance(cents, bool) or not isinstance(cents, int):
        raise ValueError(f"price_cents 必须是整数或 None，实际为 {type(cents).__name__}")
    return cents // 100 if cents % 100 == 0 else cents / 100


def tier_dict(row: sqlite3.Row) -> dict:
    return {
        "id": row["id"], "name": row["name"], "price": tier_price(row["price_cents"]),
        "currency": row["currency"], "scope": row["scope"],
        "features": json.loads(row["features_json"]), "feature_keys": json.loads(row["feature_keys_json"]),
        # 显式「不含」：数组里没有 ≠ 漏填。
        "denied_feature_keys": json.loads(row["feature_denied_json"] or "[]"), "note": row["note"],
        "min_members": row["min_members"], "max_members": row["max_members"],
    }


def atomic_json(path: Path, value: object) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    fd, temporary_name = tempfile.mkstemp(prefix=f".{path.name}.", dir=path.parent)
    try:
        with os.fdopen(fd, "w", encoding="utf-8", newline="\n") as stream:
            json.dump(value, stream, ensure_ascii=False, indent=2)
            stream.write("\n")
        os.replace(temporary_name, path)
    finally:
        if os.path.exists(temporary_name):
            os.unlink(temporary_name)


def export_campaigns(connection: sqlite3.Connection, path: Path) -> None:
    rows = connection.execute("SELECT * FROM campaigns ORDER BY start DESC, id").fetchall()
    atomic_json(path, [campaign_dict(row) for row in rows])


# 只读导出物：server/data/license-tiers.json 由数据库唯一生成，禁止手改。
READONLY_NOTE = "只读导出物：唯一真源为数据库 license_tiers；禁止手改，下次导出会覆盖。"
EXPORTED_TIER_IDS = (
    "personal_noncommercial", "personal_commercial", "professional",
    "small_organization", "enterprise",
)


def _assert_tier_set(connection: sqlite3.Connection) -> None:
    actual = [row["id"] for row in connection.execute(
        "SELECT id FROM license_tiers ORDER BY sort_order"
    ).fetchall()]
    missing = set(EXPORTED_TIER_IDS) - set(actual)
    extra = set(actual) - set(EXPORTED_TIER_IDS)
    if missing or extra:
        raise ValueError(f"数据库档位不完整：缺 {sorted(missing)}，多 {sorted(extra)}")


def _validate_tier_export(connection: sqlite3.Connection, payload: list[dict]) -> None:
    rows = connection.execute("SELECT * FROM license_tiers ORDER BY sort_order").fetchall()
    actual = [row["id"] for row in rows]
    missing = set(EXPORTED_TIER_IDS) - set(actual)
    extra = set(actual) - set(EXPORTED_TIER_IDS)
    if missing or extra:
        raise ValueError(f"数据库档位不完整：缺 {sorted(missing)}，多 {sorted(extra)}")
    exported = [item["id"] for item in payload]
    if exported != list(EXPORTED_TIER_IDS):
        raise ValueError(f"导出的档位集合或顺序与门禁不一致：{exported}")
    by_id = {item["id"]: item for item in payload}
    for row in rows:
        item = by_id[row["id"]]
        expected = tier_price(row["price_cents"])
        if item["price"] != expected or (expected is None) != (item["price"] is None):
            raise ValueError(f"档位 {row['id']} 价格不一致：导出 {item['price']!r}，库内 {expected!r}")
        if not isinstance(item["price"], (int, float)) and item["price"] is not None:
            raise ValueError(f"档位 {row['id']} 价格类型非法：{type(item['price']).__name__}")
        for field in ("min_members", "max_members"):
            if item[field] != row[field] or (item[field] is None) != (row[field] is None):
                raise ValueError(f"档位 {row['id']} 的 {field} 不一致：导出 {item[field]!r}，库内 {row[field]!r}")
    _validate_entitlement_export(connection, by_id)


def _validate_entitlement_export(connection: sqlite3.Connection, by_id: dict[str, dict]) -> None:
    """7 项权益必须齐全且与接口投影逐字段一致；缺字段/类型不符直接报错，不补默认值。"""
    from app.tier_public import API_KEY_BY_EXPORT, EXPORT_FIELD_KEYS, public_tiers

    projection = {tier["id"]: tier for tier in public_tiers(connection)}
    for tier_id, item in by_id.items():
        source = projection[tier_id]
        for key in EXPORT_FIELD_KEYS:
            if key not in item:
                raise ValueError(f"档位 {tier_id} 缺权益字段 {key}")
            expected = source[API_KEY_BY_EXPORT.get(key, key)]
            got = item[key]
            if isinstance(expected, bool) or isinstance(got, bool) or type(got) is not type(expected):
                raise ValueError(f"档位 {tier_id} 的 {key} 类型非法：导出 {type(got).__name__}")
            if got != expected:
                raise ValueError(f"档位 {tier_id} 的 {key} 与接口投影不一致：导出 {got!r}，真值 {expected!r}")


def export_license_tiers(connection: sqlite3.Connection, path: Path) -> None:
    from app.tier_public import export_items  # 与 /api/license-tiers 共用同一组装逻辑

    _assert_tier_set(connection)  # 先判档位集合，缺档/多档在拼权益前就报错
    payload = export_items(connection)
    _validate_tier_export(connection, payload)
    encoded = json.dumps(payload, ensure_ascii=False, indent=2) + "\n"
    if path.exists() and path.read_text(encoding="utf-8") == encoded:
        return
    atomic_json(path, payload)
    if json.loads(path.read_text(encoding="utf-8")) != payload:
        path.unlink(missing_ok=True)
        raise ValueError("导出回读不一致，已删除本次写盘文件")
