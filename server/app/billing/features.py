"""能力开关：按用户/组织下发、撤销、解析与变更留痕。

前端隐藏不属于控制；客户端必须调用 check/effective 接口自行校验。
"""
from __future__ import annotations

import json

from app.errors import ApiError
from app.multitenant.util import new_id, now_ms

SUBJECTS = {"org": "mt_orgs", "user": "mt_users"}
SOURCES = {"plan", "trial", "order", "admin", "manual"}


def catalog(connection) -> list[dict]:
    rows = connection.execute(
        "SELECT key,name,category,description,default_enabled,always_disabled FROM mt_feature_catalog "
        "ORDER BY category,key"
    ).fetchall()
    return [dict(row) for row in rows]


def always_disabled_keys(connection) -> set[str]:
    """恒禁用的保留键由 ``mt_feature_catalog.always_disabled`` 决定，不在代码里写死。

    放开某个保留键只需改一行数据，官网读同一个字段即可同步，不会出现
    「后端已放开、前端还写着未启用」。
    """
    return {
        row["key"]
        for row in connection.execute(
            "SELECT key FROM mt_feature_catalog WHERE always_disabled=1"
        ).fetchall()
    }


def _decode(value: str | None) -> dict:
    if not value:
        return {}
    try:
        loaded = json.loads(value)
        return loaded if isinstance(loaded, dict) else {}
    except ValueError:
        return {}


def _subject_exists(connection, subject_type: str, subject_id: str) -> None:
    table = SUBJECTS.get(subject_type)
    if table is None:
        raise ApiError(422, "FEATURE_SUBJECT_INVALID", "subject_type 只能是 org 或 user")
    if connection.execute(f"SELECT 1 FROM {table} WHERE id=?", (subject_id,)).fetchone() is None:
        raise ApiError(404, "FEATURE_SUBJECT_NOT_FOUND", "目标用户或组织不存在")


def _feature_exists(connection, feature_key: str) -> None:
    if connection.execute("SELECT 1 FROM mt_feature_catalog WHERE key=?", (feature_key,)).fetchone() is None:
        raise ApiError(404, "FEATURE_NOT_FOUND", f"能力未登记：{feature_key}")


def _record_change(connection, *, subject_type: str, subject_id: str, feature_key: str, action: str,
                   before, after, actor_type: str, actor_id: str, reason: str, at_ms: int) -> None:
    connection.execute(
        """INSERT INTO mt_feature_changes
        (id,subject_type,subject_id,feature_key,action,before_json,after_json,actor_type,actor_id,reason,created_at_ms)
        VALUES(?,?,?,?,?,?,?,?,?,?,?)""",
        (new_id(), subject_type, subject_id, feature_key, action,
         json.dumps(before, ensure_ascii=False, sort_keys=True) if before is not None else None,
         json.dumps(after, ensure_ascii=False, sort_keys=True) if after is not None else None,
         actor_type, actor_id, reason, at_ms),
    )


def grant(connection, *, subject_type: str, subject_id: str, feature_key: str, value: dict | None,
          source_type: str = "admin", source_id: str = "", ends_at_ms: int | None = None,
          granted_by: str, actor_type: str = "admin", actor_id: str, reason: str = "",
          at_ms: int | None = None) -> dict:
    at = at_ms if at_ms is not None else now_ms()
    _subject_exists(connection, subject_type, subject_id)
    _feature_exists(connection, feature_key)
    if source_type not in SOURCES:
        raise ApiError(422, "FEATURE_SOURCE_INVALID", "未知权益来源")
    value = value or {"enabled": True}
    existing = connection.execute(
        """SELECT * FROM mt_feature_grants WHERE subject_type=? AND subject_id=? AND feature_key=?
        AND source_type=? AND source_id=? AND status='active'""",
        (subject_type, subject_id, feature_key, source_type, source_id),
    ).fetchone()
    before = dict(existing) if existing else None
    if existing is not None:
        connection.execute(
            "UPDATE mt_feature_grants SET value_json=?,starts_at_ms=?,ends_at_ms=?,created_at_ms=? WHERE id=?",
            (json.dumps(value, ensure_ascii=False, sort_keys=True), at, ends_at_ms, at, existing["id"]),
        )
        grant_id = existing["id"]
    else:
        grant_id = new_id()
        connection.execute(
            """INSERT INTO mt_feature_grants
            (id,subject_type,subject_id,feature_key,value_json,source_type,source_id,status,starts_at_ms,
             ends_at_ms,revoked_at_ms,granted_by,created_at_ms)
            VALUES(?,?,?,?,?,?,?,'active',?,?,NULL,?,?)""",
            (grant_id, subject_type, subject_id, feature_key,
             json.dumps(value, ensure_ascii=False, sort_keys=True), source_type, source_id, at, ends_at_ms,
             granted_by, at),
        )
    after = dict(connection.execute("SELECT * FROM mt_feature_grants WHERE id=?", (grant_id,)).fetchone())
    _record_change(connection, subject_type=subject_type, subject_id=subject_id, feature_key=feature_key,
                   action="grant", before=before, after=after, actor_type=actor_type, actor_id=actor_id,
                   reason=reason, at_ms=at)
    return after


def revoke(connection, *, subject_type: str, subject_id: str, feature_key: str,
           source_type: str | None = None, source_id: str | None = None,
           granted_by: str, actor_type: str = "admin", actor_id: str, reason: str = "",
           at_ms: int | None = None) -> dict:
    at = at_ms if at_ms is not None else now_ms()
    _subject_exists(connection, subject_type, subject_id)
    _feature_exists(connection, feature_key)
    clauses = ["subject_type=?", "subject_id=?", "feature_key=?", "status='active'"]
    params: list[object] = [subject_type, subject_id, feature_key]
    if source_type is not None:
        clauses.append("source_type=?")
        params.append(source_type)
    if source_id is not None:
        clauses.append("source_id=?")
        params.append(source_id)
    rows = connection.execute(
        "SELECT * FROM mt_feature_grants WHERE " + " AND ".join(clauses), tuple(params),
    ).fetchall()
    if not rows:
        raise ApiError(404, "FEATURE_GRANT_NOT_FOUND", "没有可撤销的能力授权")
    for row in rows:
        connection.execute(
            "UPDATE mt_feature_grants SET status='revoked',revoked_at_ms=?,granted_by=? WHERE id=?",
            (at, granted_by, row["id"]),
        )
        after = dict(connection.execute("SELECT * FROM mt_feature_grants WHERE id=?", (row["id"],)).fetchone())
        _record_change(connection, subject_type=subject_type, subject_id=subject_id, feature_key=feature_key,
                       action="revoke", before=dict(row), after=after, actor_type=actor_type, actor_id=actor_id,
                       reason=reason, at_ms=at)
    return {"revoked": len(rows), "feature_key": feature_key, "subject_id": subject_id}


def revoke_source(connection, *, source_type: str, source_id: str, actor_id: str,
                  reason: str, at_ms: int | None = None) -> int:
    at = at_ms if at_ms is not None else now_ms()
    rows = connection.execute(
        "SELECT * FROM mt_feature_grants WHERE source_type=? AND source_id=? AND status='active'",
        (source_type, source_id),
    ).fetchall()
    for row in rows:
        connection.execute(
            "UPDATE mt_feature_grants SET status='revoked',revoked_at_ms=?,granted_by=? WHERE id=?",
            (at, actor_id, row["id"]),
        )
        after = dict(connection.execute("SELECT * FROM mt_feature_grants WHERE id=?", (row["id"],)).fetchone())
        _record_change(connection, subject_type=row["subject_type"], subject_id=row["subject_id"],
                       feature_key=row["feature_key"], action="revoke", before=dict(row), after=after,
                       actor_type="system", actor_id=actor_id, reason=reason, at_ms=at)
    return len(rows)


def _keys_from_json(value: str | None) -> list[str]:
    if not value:
        return []
    try:
        loaded = json.loads(value)
    except ValueError:
        return []
    return [item for item in loaded if isinstance(item, str)] if isinstance(loaded, list) else []


def _plan_features(plan) -> list[str]:
    """权益真源是 ``license_tiers.feature_keys_json``。

    查询里带 ``tier_feature_keys_json`` 时直接用它；``mt_plans.features_json``
    只是同一份数据的缓存投影，只在没有关联授权档时兜底。
    """
    keys = plan.keys() if hasattr(plan, "keys") else ()
    if "tier_feature_keys_json" in keys:
        return _keys_from_json(plan["tier_feature_keys_json"])
    return _keys_from_json(plan["features_json"] if "features_json" in keys else None)


def plan_feature_keys(connection, plan) -> list[str]:
    """按 plan 的 tier_id 读授权档门禁键；无档位时退回缓存列。"""
    keys = plan.keys() if hasattr(plan, "keys") else ()
    tier_id = plan["tier_id"] if "tier_id" in keys else None
    if tier_id:
        row = connection.execute(
            "SELECT feature_keys_json FROM license_tiers WHERE id=?", (tier_id,),
        ).fetchone()
        if row is not None:
            return _keys_from_json(row["feature_keys_json"])
    return _keys_from_json(plan["features_json"] if "features_json" in keys else None)


def sync_plan_features(connection, tier_id: str) -> int:
    """把授权档的门禁键回写到 mt_plans.features_json 缓存（派生列，不参与判定）。"""
    row = connection.execute(
        "SELECT feature_keys_json FROM license_tiers WHERE id=?", (tier_id,),
    ).fetchone()
    if row is None:
        return 0
    payload = json.dumps(_keys_from_json(row["feature_keys_json"]), ensure_ascii=False)
    return connection.execute(
        "UPDATE mt_plans SET features_json=? WHERE tier_id=?", (payload, tier_id),
    ).rowcount


def set_tier_features(connection, tier_id: str, keys: list[str]) -> None:
    """写档位权益的唯一入口。

    同时把刚放开的键从 ``feature_denied_json`` 里移走，避免同一档既允许又拒绝；
    写完立刻同步计划缓存。恒禁用键只登记、不签发，写进来直接拒绝。
    """
    blocked = sorted(always_disabled_keys(connection) & set(keys))
    if blocked:
        raise ApiError(
            422, "FEATURE_ALWAYS_DISABLED",
            f"这些权益当前恒为未启用，不能写进档位：{', '.join(blocked)}",
        )
    row = connection.execute(
        "SELECT feature_denied_json FROM license_tiers WHERE id=?", (tier_id,),
    ).fetchone()
    denied = [
        key for key in _keys_from_json(row["feature_denied_json"] if row is not None else None)
        if key not in keys
    ]
    connection.execute(
        "UPDATE license_tiers SET feature_keys_json=?,feature_denied_json=? WHERE id=?",
        (json.dumps(keys, ensure_ascii=False), json.dumps(denied, ensure_ascii=False), tier_id),
    )
    sync_plan_features(connection, tier_id)


def tier_ladder(connection) -> list:
    """按对外档位顺序（sort_order）返回授权档，用于单调性校验。"""
    return connection.execute(
        "SELECT id,sort_order,feature_keys_json,feature_denied_json FROM license_tiers "
        "ORDER BY sort_order,id"
    ).fetchall()


def assert_tier_monotonic(connection) -> None:
    """档位阶梯校验：高档必须包含低档的全部权益。

    规则（任一不满足即报错，并指出具体键）：
    1. ``allowed(low) ⊆ allowed(high)``：升档不能掉能力；
    2. ``denied(high) ⊆ denied(low)``：高档不能新增低档没有的否定；
    3. 同一档 ``allowed ∩ denied = ∅``：不能既允许又拒绝。
    """
    previous = None
    for tier in tier_ladder(connection):
        allowed = set(_keys_from_json(tier["feature_keys_json"]))
        denied = set(_keys_from_json(tier["feature_denied_json"]))
        overlap = sorted(allowed & denied)
        if overlap:
            raise ApiError(
                409, "TIER_LADDER_INVALID",
                f"档位 {tier['id']} 同时允许并拒绝：{', '.join(overlap)}",
            )
        if previous is not None:
            missing = sorted(previous["allowed"] - allowed)
            if missing:
                raise ApiError(
                    409, "TIER_LADDER_INVALID",
                    f"高档 {tier['id']} 缺少低档 {previous['id']} 的权益：{', '.join(missing)}",
                )
            added_denials = sorted(denied - previous["denied"])
            if added_denials:
                raise ApiError(
                    409, "TIER_LADDER_INVALID",
                    f"高档 {tier['id']} 新增了低档 {previous['id']} 未拒绝的权益："
                    f"{', '.join(added_denials)}",
                )
        previous = {"id": tier["id"], "allowed": allowed, "denied": denied}


def grant_plan_features(connection, *, org_id: str, plan, source_type: str, source_id: str,
                        granted_by: str, ends_at_ms: int | None = None, at_ms: int | None = None) -> list[str]:
    at = at_ms if at_ms is not None else now_ms()
    keys = plan_feature_keys(connection, plan)
    for key in keys:
        if connection.execute("SELECT 1 FROM mt_feature_catalog WHERE key=?", (key,)).fetchone() is None:
            continue
        exists = connection.execute(
            """SELECT 1 FROM mt_feature_grants WHERE subject_type='org' AND subject_id=? AND feature_key=?
            AND source_type=? AND source_id=? AND status='active'""",
            (org_id, key, source_type, source_id),
        ).fetchone()
        if exists:
            continue
        grant(connection, subject_type="org", subject_id=org_id, feature_key=key,
              value={"enabled": True}, source_type=source_type, source_id=source_id,
              ends_at_ms=ends_at_ms, granted_by=granted_by, actor_type="system", actor_id=granted_by,
              reason="plan-grant", at_ms=at)
    return keys


def resolve(connection, *, org_id: str, user_id: str | None = None, at_ms: int | None = None) -> dict[str, dict]:
    at = at_ms if at_ms is not None else now_ms()
    result: dict[str, dict] = {}
    for item in catalog(connection):
        result[item["key"]] = {
            "feature_key": item["key"], "name": item["name"], "category": item["category"],
            "enabled": bool(item["default_enabled"]), "explicit": False,
            "sources": [], "ends_at_ms": None, "value": {},
            "always_disabled": bool(item["always_disabled"]),
        }

    def apply(key: str, *, enabled: bool, source: str, ends_at_ms: int | None, value: dict,
              explicit: bool) -> None:
        entry = result.get(key)
        if entry is None:
            return
        if explicit:
            entry["enabled"] = enabled
            entry["explicit"] = True
            entry["value"] = value
            entry["ends_at_ms"] = ends_at_ms
        elif not entry["explicit"] and enabled:
            entry["enabled"] = True
        entry["sources"].append({"source": source, "enabled": enabled, "ends_at_ms": ends_at_ms})

    entitlements = connection.execute(
        """SELECT e.*,p.features_json,lt.feature_keys_json AS tier_feature_keys_json
        FROM mt_entitlements e
        JOIN mt_plans p ON p.code=e.plan_code AND p.version=e.plan_version
        LEFT JOIN license_tiers lt ON lt.id=p.tier_id
        WHERE e.org_id=? AND e.status='active' AND e.starts_at_ms<=?
          AND (e.ends_at_ms IS NULL OR e.ends_at_ms>?)""", (org_id, at, at),
    ).fetchall()
    for entitlement in entitlements:
        for key in _plan_features(entitlement):
            apply(key, enabled=True, source="plan", ends_at_ms=entitlement["ends_at_ms"],
                  value={"plan_code": entitlement["plan_code"]}, explicit=False)

    trials = connection.execute(
        """SELECT t.*,p.features_json,lt.feature_keys_json AS tier_feature_keys_json
        FROM mt_trials t
        JOIN mt_plans p ON p.code=t.plan_code AND p.version=t.plan_version
        LEFT JOIN license_tiers lt ON lt.id=p.tier_id
        WHERE t.org_id=? AND t.status='active' AND t.starts_at_ms<=? AND t.ends_at_ms>?""", (org_id, at, at),
    ).fetchall()
    for trial in trials:
        for key in _plan_features(trial):
            apply(key, enabled=True, source="trial", ends_at_ms=trial["ends_at_ms"],
                  value={"trial_id": trial["id"]}, explicit=False)

    subjects = [("org", org_id)]
    if user_id:
        subjects.append(("user", user_id))
    for subject_type, subject_id in subjects:
        grants = connection.execute(
            """SELECT * FROM mt_feature_grants WHERE subject_type=? AND subject_id=? AND status='active'
            AND starts_at_ms<=? AND (ends_at_ms IS NULL OR ends_at_ms>?) ORDER BY created_at_ms,id""",
            (subject_type, subject_id, at, at),
        ).fetchall()
        for item in grants:
            value = _decode(item["value_json"])
            enabled = bool(value.get("enabled", True))
            apply(item["feature_key"], enabled=enabled, source=item["source_type"],
                  ends_at_ms=item["ends_at_ms"], value=value, explicit=item["source_type"] in {"admin", "manual"})
    for key in always_disabled_keys(connection):
        entry = result.get(key)
        if entry is not None:
            entry["enabled"] = False
            entry["semantics"] = "未启用"
    return result


def effective(connection, *, org_id: str, user_id: str | None = None, at_ms: int | None = None) -> list[dict]:
    resolved = resolve(connection, org_id=org_id, user_id=user_id, at_ms=at_ms)
    return [resolved[key] for key in sorted(resolved)]


def check(connection, *, org_id: str, user_id: str | None, feature_key: str,
          at_ms: int | None = None) -> dict:
    resolved = resolve(connection, org_id=org_id, user_id=user_id, at_ms=at_ms)
    if feature_key not in resolved:
        raise ApiError(404, "FEATURE_NOT_FOUND", f"能力未登记：{feature_key}")
    return resolved[feature_key]
