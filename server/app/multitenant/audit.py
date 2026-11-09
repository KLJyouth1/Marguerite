from __future__ import annotations

from .util import json_text, new_id, now_ms


def write_audit(
    connection,
    *,
    org_id: str | None,
    actor_type: str,
    actor_id: str,
    action: str,
    object_type: str,
    object_id: str,
    before: object = None,
    after: object = None,
    result: str = "ok",
    request_id: str = "",
    at_ms: int | None = None,
) -> None:
    connection.execute(
        """INSERT INTO mt_audit_log
        (id,org_id,actor_type,actor_id,action,object_type,object_id,request_id,
         before_json,after_json,result,created_at_ms)
        VALUES(?,?,?,?,?,?,?,?,?,?,?,?)""",
        (
            new_id(), org_id, actor_type, actor_id, action, object_type, object_id, request_id,
            json_text(before) if before is not None else None,
            json_text(after) if after is not None else None,
            result, at_ms if at_ms is not None else now_ms(),
        ),
    )
