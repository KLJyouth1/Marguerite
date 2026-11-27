#!/usr/bin/env python3
"""档位数据的三个来源（供 check-tier-consistency.py / gen-website-tiers.py 共用）。

只做「读」，不做判定；判定留在门禁里，生成留在生成器里。
真值：SQLite（license_tiers + mt_plans.token_quota）优先，其次 /api/license-tiers。

每个来源统一返回同一形状：
  {id, name, price_cents, price_raw, price_is_float, min_members, max_members,
   present: {字段键: bool}, fields: {字段键: 值}}

`present` 只回答「这个来源有没有这个字段」，`fields` 给出门禁做取值比对。
"""
from __future__ import annotations

import json
import sqlite3
import urllib.request
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_DB = ROOT / "server" / "data" / "site.db"
DEFAULT_EXPORT = ROOT / "server" / "data" / "license-tiers.json"
DEFAULT_WEBSITE = ROOT / "website" / "license-tiers.json"

# 逐档逐字段核对的字段全集：(中文名, 统一键名)。
# 前 7 项是权益语义（与数据库 features / feature_keys 同源），后 7 项是后台身份与边界字段。
FIELDS = [
    ("档位名", "name"),
    ("价格", "price"),
    ("币种", "currency"),
    ("适用对象", "scope"),
    ("权益文案", "features"),
    ("权益键", "feature_keys"),
    ("成员下限", "min_members"),
    ("成员上限", "max_members"),
    ("含额度", "quota"),
    ("速率上限", "rpm"),
    ("并发", "max_concurrency"),
    ("模型白名单", "allowed_models"),
    ("资产可见性", "asset_visibility"),
    ("渠道类型", "channel_scope"),
    ("密钥上限", "key_limit"),
]

# 同一个语义在不同来源里的键名：额度在接口里是 token_quota，在库里来自 mt_plans.token_quota。
FIELD_ALIASES = {
    "quota": ("quota", "token_quota", "plan_token_quota"),
}


def _boundary(item):
    boundary = item.get("member_boundary")
    return boundary if isinstance(boundary, dict) else {}


def field_present(item, key):
    if key in ("min_members", "max_members"):
        short = key.split("_")[0]
        return key in item or short in _boundary(item)
    return any(name in item for name in FIELD_ALIASES.get(key, (key,)))


def field_value(item, key):
    if key in ("min_members", "max_members"):
        short = key.split("_")[0]
        if key in item:
            return item[key]
        return _boundary(item).get(short)
    for name in FIELD_ALIASES.get(key, (key,)):
        if name in item:
            return item[name]
    return None


class Blocked(Exception):
    """取不到数据源时抛出：调用方必须按「不通过」处理，不得当作一致。"""


def load_db(path: Path):
    if not path.is_file():
        raise Blocked(f"数据库不存在：{path}")
    db = sqlite3.connect(f"file:{path.as_posix()}?mode=ro", uri=True)
    db.row_factory = sqlite3.Row
    try:
        rows = db.execute(
            "SELECT id, name, price_cents, currency, scope, features_json, feature_keys_json, "
            "rpm, max_concurrency, allowed_models_json, asset_visibility_json, channel_scope, "
            "key_limit, note, min_members, max_members, sort_order "
            "FROM license_tiers ORDER BY sort_order"
        ).fetchall()
        plans = db.execute(
            "SELECT tier_id, token_quota FROM mt_plans WHERE tier_id IS NOT NULL ORDER BY code"
        ).fetchall()
    except sqlite3.Error as exc:
        raise Blocked(f"读库失败（{path}）：{exc}") from exc

    quota = {}
    for plan in plans:
        quota.setdefault(plan["tier_id"], []).append(plan["token_quota"])

    tiers = []
    for row in rows:
        quotas = quota.get(row["id"], [])
        fields = {
            "name": row["name"],
            "price": row["price_cents"],
            "currency": row["currency"],
            "scope": row["scope"],
            "features": json.loads(row["features_json"]),
            "feature_keys": json.loads(row["feature_keys_json"]),
            "min_members": row["min_members"],
            "max_members": row["max_members"],
            # 一个档位挂多个套餐时无法判定「哪个才是这一档的额度」，原样给出列表，让门禁显式报差异。
            "quota": quotas[0] if len(quotas) == 1 else (None if not quotas else quotas),
            "rpm": row["rpm"],
            "max_concurrency": row["max_concurrency"],
            "allowed_models": json.loads(row["allowed_models_json"]),
            "asset_visibility": json.loads(row["asset_visibility_json"]),
            "channel_scope": row["channel_scope"],
            "key_limit": row["key_limit"],
            "note": row["note"],
        }
        tiers.append({
            "id": row["id"],
            "name": row["name"],
            "price_cents": row["price_cents"],
            "price_raw": row["price_cents"],
            "price_is_float": False,
            "min_members": row["min_members"],
            "max_members": row["max_members"],
            "present": {key: True for _, key in FIELDS},
            "fields": fields,
        })
    return tiers


def load_api(url: str):
    try:
        with urllib.request.urlopen(url, timeout=10) as resp:
            payload = json.loads(resp.read().decode("utf-8"))
    except Exception as exc:  # noqa: BLE001 - 取不到真值就是 BLOCKED
        raise Blocked(f"接口取数失败（{url}）：{exc}") from exc
    if not isinstance(payload, list):
        raise Blocked(f"接口返回不是数组（{url}）")

    tiers = []
    for item in payload:
        price = item.get("price")
        tiers.append({
            "id": item.get("id"),
            "name": item.get("name"),
            "price_cents": None if price is None else int(round(float(price) * 100)),
            "price_raw": price,
            "price_is_float": isinstance(price, float),
            "min_members": item.get("min_members"),
            "max_members": item.get("max_members"),
            "present": {key: field_present(item, key) for _, key in FIELDS},
            "fields": {**{key: field_value(item, key) for _, key in FIELDS},
                       "note": item.get("note")},
        })
    return tiers


def load_file(path: Path, label: str):
    if not path.is_file():
        raise Blocked(f"{label}不存在：{path}")
    try:
        payload = json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        raise Blocked(f"{label}不是合法 JSON（{path}）：{exc}") from exc
    if not isinstance(payload, list):
        raise Blocked(f"{label}顶层必须是数组（{path}）")

    tiers = []
    for item in payload:
        price = item.get("price")
        if price is None:
            price_cents = None
        elif isinstance(price, bool) or not isinstance(price, (int, float)):
            price_cents = "INVALID"
        else:
            price_cents = int(round(float(price) * 100))

        # 官网文件用 member_boundary{min,max} 表达成员区间（它还要写包含关系与说明）；
        # 两个键都没有才算缺省，不用 0 / 默认区间兜底。
        min_members = field_value(item, "min_members")
        max_members = field_value(item, "max_members")

        tiers.append({
            "id": item.get("id"),
            "name": item.get("name"),
            "price_cents": price_cents,
            "price_raw": price,
            "price_is_float": isinstance(price, float),
            "min_members": min_members,
            "max_members": max_members,
            "present": {key: field_present(item, key) for _, key in FIELDS},
            "fields": {**{key: field_value(item, key) for _, key in FIELDS},
                       "note": item.get("note")},
            "raw": item,
        })
    return tiers
