from __future__ import annotations

from pathlib import Path

from .db import SCHEMA


def assert_sql_has_single_budget_family(sql: str) -> None:
    normalized = sql.lower()
    has_quality = "mtq_" in normalized
    has_commerce = "mt_quota_" in normalized or "mt_metering_" in normalized
    if has_quality and has_commerce:
        raise RuntimeError("禁止跨 mtq_ 质量预算与 mt_ 交易配额进行 JOIN/UNION/合并计算")


def assert_quality_boundary() -> None:
    schema = SCHEMA.read_text(encoding="utf-8")
    for chunk in schema.split("CREATE TABLE IF NOT EXISTS mtq_")[1:]:
        definition = chunk.split(";", 1)[0]
        if "REFERENCES" in definition.upper():
            raise RuntimeError("mtq_ 表不得持有跨族外键")
    root = Path(__file__).resolve().parent
    for path in root.glob("*.py"):
        if path.name in {"db.py", "postgres_verify.py", "quality_boundary.py"}:
            continue
        source = path.read_text(encoding="utf-8")
        if "mtq_" in source and ("mt_quota_ledger" in source or "mt_metering_ledger" in source):
            raise RuntimeError(f"{path.name} 不得混用质量预算与交易配额")
