"""用量事件明细、业务分类与只读汇总。

边界：
- 本模块不替代配额账本。``usage_amount`` 来自实际上报或原计量账本，
  缺数据时为 NULL，绝不把缺失折算成 0。
- ``traffic_class`` 原样保留；业务分类是独立维度。
- 金额只接受调用方明确上报的最小货币单位；已知模型但无金额时也不估价。
- 查询先解析当前用户的有效成员关系。普通成员只看本人事件，owner/admin
  可看本组织全部事件；指定非成员 org 返回 404，不暴露组织是否存在。
"""
from __future__ import annotations

from datetime import datetime, timedelta, timezone
import re

from app.errors import ApiError

from .resources import require_membership
from .util import new_id

CATEGORIES = ("conversation", "task", "mcp", "other", "unclassified")
UNITS = ("token", "edg_cache")
MODEL_STATUSES = ("reported", "missing", "unknown")
PERIOD_RE = re.compile(r"^(\d{4})-(\d{2})$")
BUSINESS_TZ = timezone(timedelta(hours=8))
DEFAULT_EVENT_LIMIT = 50
MAX_EVENT_LIMIT = 200
MIN_EVENT_LIMIT = 1
# 多取一条用于判断 has_more；探针不是业务分页大小。
PAGE_PROBE_EXTRA = 1

_CATEGORY_RANK = {name: index for index, name in enumerate(
    ("unclassified", "other", "conversation", "mcp", "task")
)}
_CATEGORY_EXPLANATIONS = {
    "conversation": "有会话或对话上下文的模型调用",
    "task": "有关联 task/run 上下文的模型调用",
    "mcp": "有 MCP server/tool 上下文的模型调用",
    "other": "已明确不属于对话、任务或 MCP 的其他用量",
    "unclassified": "历史记录或缺少可信业务上下文，尚未归类",
}
_COMPARABLE_EVENT_FIELDS = (
    "request_id", "provider", "model", "model_status", "category", "context_source",
    "session_id", "conversation_id", "task_id", "run_id", "tool_name", "mcp_server",
    "prompt_tokens", "cached_tokens", "completion_tokens", "total_tokens",
    "credits", "amount_minor", "currency", "pricing_status",
)


def same_event_facts(row, normalized: dict, usage_amount: int | None) -> bool:
    return row["usage_amount"] == usage_amount and all(
        row[field] == normalized[field] for field in _COMPARABLE_EVENT_FIELDS
    )


def _clean(value) -> str | None:
    if value is None:
        return None
    text = str(value).strip()
    return text or None


def _nonnegative_int(value, field: str) -> int | None:
    if value is None or value == "":
        return None
    if isinstance(value, bool):
        raise ApiError(422, "USAGE_EVENT_INVALID", f"{field} 必须是非负整数")
    try:
        number = int(value)
    except (TypeError, ValueError) as exc:
        raise ApiError(422, "USAGE_EVENT_INVALID", f"{field} 必须是非负整数") from exc
    if number < 0:
        raise ApiError(422, "USAGE_EVENT_INVALID", f"{field} 不能为负")
    return number


def classify(
    requested_category: str | None = None,
    *,
    task_id: str | None = None,
    run_id: str | None = None,
    mcp_server: str | None = None,
    tool_name: str | None = None,
    session_id: str | None = None,
    conversation_id: str | None = None,
    context_source: str | None = None,
) -> tuple[str, str]:
    """按 task > mcp > conversation > other > unclassified 选择最强证据。

    ``requested_category`` 只允许来自受信服务端调用；HTTP 查询参数永远不会
    进入这里。关联 ID 是更强的证据，可纠正较弱的显式分类。
    """
    requested = _clean(requested_category)
    if requested is not None and requested not in CATEGORIES:
        raise ApiError(422, "USAGE_CATEGORY_INVALID", "未知用量分类")
    source = _clean(context_source)
    inferred: list[tuple[str, str]] = []
    if task_id or run_id or source == "task":
        inferred.append(("task", "task_or_run_context"))
    if mcp_server or source == "mcp" or (requested == "mcp" and tool_name):
        inferred.append(("mcp", "mcp_tool_context"))
    if conversation_id or session_id or source == "conversation":
        inferred.append(("conversation", "session_or_conversation_context"))
    if source == "relay_conversation":
        inferred.append(("conversation", "trusted_relay_default_conversation"))
    if requested == "conversation":
        inferred.append(("conversation", "trusted_conversation_category"))
    if requested == "other" or source == "other":
        inferred.append(("other", "trusted_other_context"))
    if requested == "task":
        inferred.append(("task", "trusted_task_category"))
    if requested == "mcp":
        inferred.append(("mcp", "trusted_mcp_category"))
    if not inferred:
        return "unclassified", "missing_business_context"
    category, reason = max(inferred, key=lambda item: _CATEGORY_RANK[item[0]])
    return category, reason


def normalize_event(event: dict | None, *, at_ms: int) -> dict:
    """校验并规范化受信写入方提供的事件元数据；缺失值保持 None。"""
    event = event or {}
    if not isinstance(event, dict):
        raise ApiError(422, "USAGE_EVENT_INVALID", "用量事件必须是对象")
    task_id = _clean(event.get("task_id"))
    run_id = _clean(event.get("run_id"))
    mcp_server = _clean(event.get("mcp_server"))
    tool_name = _clean(event.get("tool_name"))
    session_id = _clean(event.get("session_id"))
    conversation_id = _clean(event.get("conversation_id"))
    context_source = _clean(event.get("context_source"))
    category, category_reason = classify(
        event.get("category"), task_id=task_id, run_id=run_id,
        mcp_server=mcp_server, tool_name=tool_name, session_id=session_id,
        conversation_id=conversation_id, context_source=context_source,
    )
    model = _clean(event.get("model"))
    provider = _clean(event.get("provider"))
    if model is None:
        model_status, model_reason = "missing", "model_not_reported"
    else:
        # 只用于标识“是否在现有定价表内”，不据此计算或编造金额。
        try:
            from app.relay_credits import CREDIT_RATES
        except Exception:  # pragma: no cover - 纯标准库模块，正常不会发生
            CREDIT_RATES = {}
        if model in CREDIT_RATES:
            model_status, model_reason = "reported", "model_reported_and_pricing_known"
        else:
            model_status, model_reason = "unknown", "model_not_in_pricing_table"

    amount_minor = _nonnegative_int(event.get("amount_minor"), "amount_minor")
    currency = _clean(event.get("currency"))
    if amount_minor is not None and not currency:
        raise ApiError(422, "USAGE_EVENT_INVALID", "上报金额时必须同时提供 currency")
    credits = _nonnegative_int(event.get("credits"), "credits")
    if amount_minor is not None:
        pricing_status, pricing_reason = "reported", "amount_reported_by_source"
    elif model is None:
        pricing_status, pricing_reason = "missing_model", "missing_model_price_unknown"
    elif model_status == "unknown":
        pricing_status, pricing_reason = "unknown_model", "unknown_model_price_unknown"
    else:
        pricing_status, pricing_reason = "price_not_reported", "event_amount_not_reported"

    occurred_at_ms = _nonnegative_int(event.get("occurred_at_ms"), "occurred_at_ms")
    occurred_at_source = "reported" if occurred_at_ms is not None else "settlement_time"
    if occurred_at_ms is None:
        occurred_at_ms = at_ms
    return {
        "request_id": _clean(event.get("request_id")),
        "provider": provider,
        "model": model,
        "model_status": model_status,
        "model_reason": model_reason,
        "category": category,
        "category_reason": category_reason,
        "context_source": context_source,
        "session_id": session_id,
        "conversation_id": conversation_id,
        "task_id": task_id,
        "run_id": run_id,
        "tool_name": tool_name,
        "mcp_server": mcp_server,
        "occurred_at_ms": occurred_at_ms,
        "occurred_at_source": occurred_at_source,
        "prompt_tokens": _nonnegative_int(event.get("prompt_tokens"), "prompt_tokens"),
        "cached_tokens": _nonnegative_int(event.get("cached_tokens"), "cached_tokens"),
        "completion_tokens": _nonnegative_int(event.get("completion_tokens"), "completion_tokens"),
        "total_tokens": _nonnegative_int(event.get("total_tokens"), "total_tokens"),
        "credits": credits,
        "amount_minor": amount_minor,
        "currency": currency,
        "pricing_status": pricing_status,
        "pricing_reason": pricing_reason,
    }


def find_request_replay(connection, *, org_id: str, unit: str, request_id: str | None):
    if not request_id:
        return None
    return connection.execute(
        """SELECT * FROM mt_usage_events
           WHERE org_id=? AND unit=? AND request_id=? LIMIT 1""",
        (org_id, unit, request_id),
    ).fetchone()


def insert_event(
    connection,
    *,
    org_id: str,
    user_id: str | None,
    unit: str,
    traffic_class: str,
    state: str,
    usage_id: str,
    source_id: str,
    period_start_ms: int,
    usage_amount: int | None,
    at_ms: int,
    event: dict | None = None,
    metering_id: str | None = None,
    normalized: dict | None = None,
) -> None:
    """在配额事务内追加事件；冲突不覆盖旧事实（表为 append-only）。"""
    normalized = normalized or normalize_event(event, at_ms=at_ms)
    if normalized["request_id"]:
        replay = find_request_replay(
            connection, org_id=org_id, unit=unit, request_id=normalized["request_id"]
        )
        if replay is not None:
            if str(replay["usage_id"]) != usage_id:
                raise ApiError(
                    409, "REQUEST_ID_REPLAY_CONFLICT",
                    "同一 request_id 已对应不同 usage_id，拒绝重复计费与统计",
                )
            if not same_event_facts(replay, normalized, usage_amount):
                raise ApiError(409, "IDEMPOTENCY_CONFLICT", "同一 request_id 对应了不同用量、业务上下文或金额")
            # 同一 usage_id + request_id 的重试已经有可审计事件。即使本次
            # source_id/checkpoint 不同，也不能再插一行造成重复统计。
            return
    values = {
        **normalized,
        "id": new_id(),
        "org_id": org_id,
        "user_id": user_id,
        "metering_id": metering_id,
        "usage_id": usage_id,
        "source_id": source_id,
        "traffic_class": traffic_class,
        "unit": unit,
        "state": state,
        "period_start_ms": period_start_ms,
        "usage_amount": usage_amount,
        "created_at_ms": at_ms,
    }
    columns = (
        "id,org_id,user_id,metering_id,usage_id,source_id,request_id,provider,model,"
        "model_status,model_reason,category,category_reason,context_source,session_id,"
        "conversation_id,task_id,run_id,tool_name,mcp_server,traffic_class,unit,state,"
        "period_start_ms,occurred_at_ms,occurred_at_source,usage_amount,prompt_tokens,"
        "cached_tokens,completion_tokens,total_tokens,credits,amount_minor,currency,"
        "pricing_status,pricing_reason,created_at_ms"
    )
    placeholders = ",".join("?" for _ in columns.split(","))
    cursor = connection.execute(
        f"INSERT INTO mt_usage_events ({columns}) VALUES({placeholders}) "
        "ON CONFLICT(org_id,unit,traffic_class,source_id) DO NOTHING",
        tuple(values[column] for column in columns.split(",")),
    )
    if cursor.rowcount == 0:
        row = connection.execute(
            """SELECT request_id,provider,model,model_status,category,context_source,
                      session_id,conversation_id,task_id,run_id,tool_name,mcp_server,
                      usage_amount,prompt_tokens,cached_tokens,completion_tokens,total_tokens,
                      credits,amount_minor,currency,pricing_status
               FROM mt_usage_events
               WHERE org_id=? AND unit=? AND traffic_class=? AND source_id=?""",
            (org_id, unit, traffic_class, source_id),
        ).fetchone()
        if row is None:
            raise ApiError(409, "USAGE_EVENT_CONFLICT", "用量事件唯一键冲突但无法回读")
        if not same_event_facts(row, normalized, usage_amount):
            raise ApiError(409, "IDEMPOTENCY_CONFLICT", "同一用量来源对应了不同业务上下文、用量或金额")


def _month_bounds(period: str) -> tuple[int, int]:
    match = PERIOD_RE.fullmatch(period or "")
    if not match:
        raise ApiError(422, "USAGE_PERIOD_INVALID", "period 必须为 YYYY-MM（业务时区）")
    year, month = int(match.group(1)), int(match.group(2))
    if not 1 <= month <= 12:
        raise ApiError(422, "USAGE_PERIOD_INVALID", "period 月份无效")
    try:
        start = datetime(year, month, 1, tzinfo=BUSINESS_TZ)
        end = start.replace(year=year + 1, month=1) if month == 12 else start.replace(month=month + 1)
    except (ValueError, OverflowError) as exc:
        raise ApiError(422, "USAGE_PERIOD_INVALID", "period 年份超出支持范围") from exc
    return int(start.timestamp() * 1000), int(end.timestamp() * 1000)


def _datetime(ms: int | None) -> str | None:
    return None if ms is None else datetime.fromtimestamp(ms / 1000, BUSINESS_TZ).isoformat(timespec="seconds")


def _parse_cursor(cursor: str | None) -> tuple[int, str] | None:
    if not cursor:
        return None
    timestamp, separator, event_id = cursor.partition(":")
    if not separator or not timestamp.isdigit() or not event_id:
        raise ApiError(422, "USAGE_CURSOR_INVALID", "用量分页游标无效")
    return int(timestamp), event_id


def query_events(
    connection,
    *,
    user_id: str,
    org_id: str | None = None,
    period: str | None = None,
    model: str | None = None,
    model_status: str | None = None,
    category: str | None = None,
    unit: str = "token",
    start_ms: int | None = None,
    end_ms: int | None = None,
    period_start_ms: int | None = None,
    user_filter: str | None = None,
    limit: int = DEFAULT_EVENT_LIMIT,
    cursor: str | None = None,
    include_events: bool = True,
) -> dict:
    if unit not in UNITS:
        raise ApiError(422, "USAGE_UNIT_INVALID", "unit 必须为 token 或 edg_cache")
    if category is not None and category not in CATEGORIES:
        raise ApiError(422, "USAGE_CATEGORY_INVALID", "未知用量分类")
    if model_status is not None and model_status not in MODEL_STATUSES:
        raise ApiError(422, "USAGE_MODEL_STATUS_INVALID", "未知模型状态")
    if start_ms is not None and end_ms is not None and start_ms >= end_ms:
        raise ApiError(422, "USAGE_TIME_RANGE_INVALID", "start_ms 必须小于 end_ms")
    if not MIN_EVENT_LIMIT <= limit <= MAX_EVENT_LIMIT:
        raise ApiError(422, "USAGE_LIMIT_INVALID", f"limit 必须在 1..{MAX_EVENT_LIMIT}")

    memberships = connection.execute(
        """SELECT m.org_id,m.role FROM mt_memberships m
           JOIN mt_orgs o ON o.id=m.org_id AND o.status='active'
           WHERE m.user_id=? ORDER BY m.org_id""",
        (user_id,),
    ).fetchall()
    roles = {str(row["org_id"]): str(row["role"]) for row in memberships}
    if org_id is not None:
        require_membership(connection, user_id, org_id)
        roles = {org_id: roles[org_id]}
    if user_filter is not None:
        if org_id is None:
            raise ApiError(422, "USAGE_USER_FILTER_REQUIRES_ORG", "按用户筛选时必须指定 org_id")
        if roles[org_id] not in {"owner", "admin"} and user_filter != user_id:
            raise ApiError(403, "USAGE_USER_FORBIDDEN", "普通成员不能读取其他用户的用量")

    clauses = ["e.unit=?"]
    params: list[object] = [unit]
    org_clauses = []
    for allowed_org, role in roles.items():
        if role in {"owner", "admin"}:
            org_clauses.append("(e.org_id=?)")
            params.append(allowed_org)
        else:
            org_clauses.append("(e.org_id=? AND e.user_id=?)")
            params.extend([allowed_org, user_id])
    if org_clauses:
        clauses.append("(" + " OR ".join(org_clauses) + ")")
    else:
        clauses.append("1=0")
    if user_filter is not None:
        clauses.append("e.user_id=?")
        params.append(user_filter)
    if period:
        month_start, month_end = _month_bounds(period)
        clauses.append("e.period_start_ms>=? AND e.period_start_ms<?")
        params.extend([month_start, month_end])
    if period_start_ms is not None:
        clauses.append("e.period_start_ms=?")
        params.append(period_start_ms)
    if start_ms is not None:
        clauses.append("e.occurred_at_ms>=?")
        params.append(start_ms)
    if end_ms is not None:
        clauses.append("e.occurred_at_ms<?")
        params.append(end_ms)
    if model is not None:
        clauses.append("e.model=?")
        params.append(model)
    if model_status is not None:
        clauses.append("e.model_status=?")
        params.append(model_status)
    if category is not None:
        clauses.append("e.category=?")
        params.append(category)
    where = " AND ".join(clauses)

    amount_totals = _amount_breakdown(connection, where, params)
    amount_by_category = _amount_breakdown(connection, where, params, "e.category")
    amount_by_model = _amount_breakdown(connection, where, params, "e.model")
    amount_by_org = _amount_breakdown(connection, where, params, "e.org_id")

    totals_row = connection.execute(
        f"""SELECT COUNT(*) AS event_count,
                   SUM(e.usage_amount) AS known_usage_amount,
                   COUNT(e.usage_amount) AS usage_known_events,
                   SUM(e.prompt_tokens) AS prompt_tokens,
                   COUNT(e.prompt_tokens) AS prompt_tokens_known_events,
                   SUM(e.cached_tokens) AS cached_tokens,
                   COUNT(e.cached_tokens) AS cached_tokens_known_events,
                   SUM(e.completion_tokens) AS completion_tokens,
                   COUNT(e.completion_tokens) AS completion_tokens_known_events,
                   SUM(e.total_tokens) AS total_tokens,
                   COUNT(e.total_tokens) AS total_tokens_known_events,
                   SUM(e.credits) AS known_credits,
                   COUNT(e.credits) AS credits_known_events,
                   MAX(e.created_at_ms) AS updated_at_ms,
                   SUM(CASE WHEN e.category='unclassified' THEN 1 ELSE 0 END) AS unclassified_events,
                   SUM(CASE WHEN e.model_status='missing' THEN 1 ELSE 0 END) AS missing_model_events,
                   SUM(CASE WHEN e.model_status='unknown' THEN 1 ELSE 0 END) AS unknown_model_events,
                   SUM(CASE WHEN e.pricing_status<>'reported' THEN 1 ELSE 0 END) AS price_missing_events
            FROM mt_usage_events e WHERE {where}""",
        tuple(params),
    ).fetchone()
    event_count = int(totals_row["event_count"] or 0)
    totals = _metric_dict(totals_row, unit) if event_count else None
    if totals is not None:
        _attach_amounts(totals, amount_totals)

    category_rows = connection.execute(
        f"""SELECT e.category AS group_key,COUNT(*) AS event_count,
                   SUM(e.usage_amount) AS known_usage_amount,
                   COUNT(e.usage_amount) AS usage_known_events,
                   SUM(e.credits) AS known_credits,
                   COUNT(e.credits) AS credits_known_events,
                   MAX(e.created_at_ms) AS updated_at_ms
            FROM mt_usage_events e WHERE {where}
            GROUP BY e.category ORDER BY e.category""",
        tuple(params),
    ).fetchall()
    model_rows = connection.execute(
        f"""SELECT e.model AS model,e.model_status AS model_status,
                   COUNT(*) AS event_count,SUM(e.usage_amount) AS known_usage_amount,
                   COUNT(e.usage_amount) AS usage_known_events,
                   SUM(e.credits) AS known_credits,COUNT(e.credits) AS credits_known_events,
                   MAX(e.created_at_ms) AS updated_at_ms
            FROM mt_usage_events e WHERE {where}
            GROUP BY e.model,e.model_status ORDER BY e.model,e.model_status""",
        tuple(params),
    ).fetchall()
    org_rows = connection.execute(
        f"""SELECT e.org_id AS org_id,COUNT(*) AS event_count,
                   SUM(e.usage_amount) AS known_usage_amount,
                   COUNT(e.usage_amount) AS usage_known_events,
                   SUM(e.credits) AS known_credits,COUNT(e.credits) AS credits_known_events,
                   MAX(e.created_at_ms) AS updated_at_ms
            FROM mt_usage_events e WHERE {where}
            GROUP BY e.org_id ORDER BY e.org_id""",
        tuple(params),
    ).fetchall()

    denominator = totals_row["known_usage_amount"]
    categories = []
    for row in category_rows:
        item = _metric_dict(row, unit)
        item["category"] = row["group_key"]
        item["explanation"] = _CATEGORY_EXPLANATIONS[str(row["group_key"])]
        item["share"] = _share(row["known_usage_amount"], denominator, event_count=item["event_count"])
        _attach_amounts(item, amount_by_category.get(
            row["group_key"], _empty_amounts(item["event_count"])
        ))
        categories.append(item)
    models = []
    for row in model_rows:
        item = _metric_dict(row, unit)
        item["model"] = row["model"]
        item["model_status"] = row["model_status"]
        if row["model"] is None:
            item["model_reason"] = "model_not_reported"
        elif row["model_status"] == "unknown":
            item["model_reason"] = "model_not_in_pricing_table"
        _attach_amounts(item, amount_by_model.get(row["model"], _empty_amounts(item["event_count"])))
        models.append(item)
    orgs = []
    org_names = {}
    if roles:
        placeholders = ",".join("?" for _ in roles)
        for row in connection.execute(
            f"SELECT id,name FROM mt_orgs WHERE id IN ({placeholders})", tuple(roles)
        ).fetchall():
            org_names[str(row["id"])] = str(row["name"])
    for row in org_rows:
        item = _metric_dict(row, unit)
        item["org_id"] = row["org_id"]
        item["org_name"] = org_names.get(str(row["org_id"]))
        _attach_amounts(item, amount_by_org.get(str(row["org_id"]), _empty_amounts(item["event_count"])))
        orgs.append(item)

    events: list[dict] = []
    next_cursor = None
    if include_events:
        page_clauses = list(clauses)
        page_params = list(params)
        decoded = _parse_cursor(cursor)
        if decoded is not None:
            page_clauses.append("(e.occurred_at_ms<? OR (e.occurred_at_ms=? AND e.id<?))")
            page_params.extend([decoded[0], decoded[0], decoded[1]])
        page_params.append(limit + PAGE_PROBE_EXTRA)
        rows = connection.execute(
            f"""SELECT e.* FROM mt_usage_events e WHERE {' AND '.join(page_clauses)}
                ORDER BY e.occurred_at_ms DESC,e.id DESC LIMIT ?""",
            tuple(page_params),
        ).fetchall()
        for row in rows[:limit]:
            events.append(_event_dict(row))
        if len(rows) > limit and events:
            last = events[-1]
            next_cursor = f"{last['occurred_at_ms']}:{last['id']}"

    return {
        "schema_version": "usage-events/v1",
        "filters": {
            "org_id": org_id,
            "period": period,
            "period_start_ms": period_start_ms,
            "model": model,
            "model_status": model_status,
            "category": category,
            "unit": unit,
            "start_ms": start_ms,
            "end_ms": end_ms,
            "user_id": user_filter,
        },
        "scope": [{"org_id": org, "role": role} for org, role in sorted(roles.items())],
        "data_basis": {
            "source": "mt_usage_events",
            "quota_balance_endpoint": "/api/v1/account/usage",
            "amount_estimation": "not_performed",
            "missing_values": "null_with_reason",
            "period_semantics": "period filters billing period_start_ms by business month; start_ms/end_ms filter occurred_at_ms",
            "share_semantics": "only events with known usage_amount participate; null denominator means no known usage",
        },
        "totals": totals,
        "totals_reason": None if event_count else "no_matching_usage_events",
        "categories": categories,
        "models": models,
        "orgs": orgs,
        "data_quality": {
            "unclassified_events": int(totals_row["unclassified_events"] or 0),
            "missing_model_events": int(totals_row["missing_model_events"] or 0),
            "unknown_model_events": int(totals_row["unknown_model_events"] or 0),
            "price_missing_events": int(totals_row["price_missing_events"] or 0),
            "explanation": "未知用量、模型或价格均保留 null；分类占比只基于已知 usage_amount，并显式标记覆盖率。",
        },
        "events": events,
        "next_cursor": next_cursor,
    }


def _coverage(known: int, total: int) -> str:
    if total <= 0 or known <= 0:
        return "none"
    return "complete" if known >= total else "partial"


def _metric_dict(row, unit: str) -> dict:
    event_count = int(row["event_count"] or 0)
    usage_known = int(row["usage_known_events"] or 0)
    credits_known = int(row["credits_known_events"] or 0)
    known_usage = row["known_usage_amount"]
    known_credits = row["known_credits"]
    result = {
        "event_count": event_count,
        "usage_unit": "tokens" if unit == "token" else unit,
        "known_usage_amount": int(known_usage) if known_usage is not None else None,
        "usage_amount": int(known_usage) if usage_known == event_count and known_usage is not None else None,
        "usage_coverage": _coverage(usage_known, event_count),
        "usage_known_events": usage_known,
        "usage_unknown_events": event_count - usage_known,
        "credits": int(known_credits) if credits_known == event_count and known_credits is not None else None,
        "known_credits": int(known_credits) if known_credits is not None else None,
        "credits_unit": "credits",
        "credits_coverage": _coverage(credits_known, event_count),
        "updated_at_ms": row["updated_at_ms"],
        "updated_at": _datetime(row["updated_at_ms"]),
    }
    row_keys = row.keys()
    for field in ("prompt_tokens", "cached_tokens", "completion_tokens", "total_tokens"):
        if f"{field}_known_events" in row_keys:
            known = row[field]
            known_count = row[f"{field}_known_events"]
            result[field] = int(known) if known_count == event_count and known is not None else None
            result[f"known_{field}"] = int(known) if known is not None else None
            result[f"{field}_coverage"] = _coverage(int(known_count or 0), event_count)
    return result


def _attach_amounts(item: dict, amounts: dict) -> None:
    item["amounts"] = amounts
    item.update({
        "amount_minor": amounts["amount_minor"],
        "known_amount_minor": amounts["known_amount_minor"],
        "currency": amounts["currency"],
        "amount_coverage": amounts["amount_coverage"],
        "amount_reason": amounts["amount_reason"],
    })


def _empty_amounts(event_count: int) -> dict:
    return {
        "amount_minor": None,
        "known_amount_minor": None,
        "currency": None,
        "known_by_currency": [],
        "amount_coverage": "none",
        "amount_known_events": 0,
        "amount_unknown_events": event_count,
        "amount_reason": "one_or_more_events_have_no_reported_amount" if event_count else "no_matching_usage_events",
        "aggregation": "per_currency_only",
    }


def _amount_breakdown(connection, where: str, params: list[object], group_expr: str | None = None):
    """金额按币种分别 SUM，绝不把 CNY/USD 等直接相加。

    无 group_expr 时返回总额结构；有 group_expr 时返回 {分组值: 同结构}。
    只有组内所有事件都上报同一币种金额，才给顶层 ``amount_minor``；
    否则该值为 null，已知金额仍可按币种审计。
    """
    group_sql = f",{group_expr} AS group_key" if group_expr else ""
    group_by = f" GROUP BY e.currency,{group_expr}" if group_expr else " GROUP BY e.currency"
    rows = connection.execute(
        f"""SELECT e.currency AS currency,COUNT(*) AS event_count,
                   COUNT(e.amount_minor) AS amount_known_events,
                   SUM(e.amount_minor) AS known_amount_minor{group_sql}
            FROM mt_usage_events e WHERE {where}
            {group_by} ORDER BY e.currency""",
        tuple(params),
    ).fetchall()
    if group_expr is None:
        return _amount_summary(rows)
    grouped: dict[object, list] = {}
    for row in rows:
        grouped.setdefault(row["group_key"], []).append(row)
    return {key: _amount_summary(group_rows) for key, group_rows in grouped.items()}


def _amount_summary(rows) -> dict:
    event_count = sum(int(row["event_count"] or 0) for row in rows)
    known_events = sum(int(row["amount_known_events"] or 0) for row in rows)
    by_currency = [
        {
            "currency": row["currency"],
            "known_amount_minor": int(row["known_amount_minor"] or 0),
            "amount_known_events": int(row["amount_known_events"] or 0),
        }
        for row in rows if row["known_amount_minor"] is not None
    ]
    currencies = {item["currency"] for item in by_currency}
    single_currency = len(currencies) == 1 and None not in currencies
    complete = known_events == event_count and event_count > 0 and single_currency
    return {
        "amount_minor": by_currency[0]["known_amount_minor"] if complete else None,
        "known_amount_minor": by_currency[0]["known_amount_minor"] if single_currency else None,
        "currency": next(iter(currencies)) if complete else None,
        "known_by_currency": [item for item in by_currency if item["currency"] is not None],
        "amount_coverage": _coverage(known_events, event_count),
        "amount_known_events": known_events,
        "amount_unknown_events": event_count - known_events,
        "amount_reason": (
            None if complete else
            "multiple_currencies_use_known_by_currency" if len(currencies) > 1 else
            "one_or_more_events_have_no_reported_amount" if known_events < event_count else
            "no_matching_usage_events"
        ),
        "aggregation": "per_currency_only",
    }


def _share(numerator, denominator, *, event_count: int) -> dict:
    known_numerator = numerator is not None
    if denominator is None or denominator <= 0 or not known_numerator:
        return {
            "basis": "known_usage_amount",
            "numerator": int(numerator) if known_numerator else None,
            "denominator": int(denominator) if denominator is not None else None,
            "basis_points": None,
            "reason": (
                "category_usage_unknown" if not known_numerator and event_count else
                "no_known_usage_amount" if event_count else "no_matching_usage_events"
            ),
        }
    return {
        "basis": "known_usage_amount",
        "numerator": int(numerator),
        "denominator": int(denominator),
        "basis_points": int(numerator) * 10_000 // int(denominator),
        "reason": "rounded_down_to_basis_points; unknown usage events excluded from denominator",
    }


def _event_dict(row) -> dict:
    usage_amount = row["usage_amount"]
    components_reported = any(row[field] is not None for field in (
        "prompt_tokens", "cached_tokens", "completion_tokens", "total_tokens"
    ))
    if components_reported:
        usage_source = "reported_token_components"
    elif usage_amount is not None:
        usage_source = "metering_ledger"
    else:
        usage_source = "not_reported"
    missing = []
    for field in ("model", "request_id", "session_id", "task_id", "run_id", "tool_name"):
        if row[field] is None:
            missing.append(field)
    if row["amount_minor"] is None:
        missing.append("amount_minor")
    if row["credits"] is None:
        missing.append("credits")
    return {
        "id": row["id"],
        "org_id": row["org_id"],
        "user_id": row["user_id"],
        "metering_id": row["metering_id"],
        "usage_id": row["usage_id"],
        "source_id": row["source_id"],
        "request_id": row["request_id"],
        "provider": row["provider"],
        "model": row["model"],
        "model_status": row["model_status"],
        "model_reason": row["model_reason"],
        "category": row["category"],
        "category_reason": row["category_reason"],
        "category_explanation": _CATEGORY_EXPLANATIONS.get(row["category"]),
        "context_source": row["context_source"],
        "session_id": row["session_id"],
        "conversation_id": row["conversation_id"],
        "task_id": row["task_id"],
        "run_id": row["run_id"],
        "tool_name": row["tool_name"],
        "mcp_server": row["mcp_server"],
        "traffic_class": row["traffic_class"],
        "unit": row["unit"],
        "state": row["state"],
        "period_start_ms": row["period_start_ms"],
        "occurred_at_ms": row["occurred_at_ms"],
        "occurred_at": _datetime(row["occurred_at_ms"]),
        "occurred_at_source": row["occurred_at_source"],
        "usage_amount": usage_amount,
        "usage_source": usage_source,
        "prompt_tokens": row["prompt_tokens"],
        "cached_tokens": row["cached_tokens"],
        "completion_tokens": row["completion_tokens"],
        "total_tokens": row["total_tokens"],
        "credits": row["credits"],
        "amount_minor": row["amount_minor"],
        "currency": row["currency"],
        "pricing_status": row["pricing_status"],
        "pricing_reason": row["pricing_reason"],
        "missing_fields": missing,
        "updated_at_ms": row["created_at_ms"],
        "updated_at": _datetime(row["created_at_ms"]),
    }
