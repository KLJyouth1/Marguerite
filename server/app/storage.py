from __future__ import annotations

import json
import os
from pathlib import Path
import sqlite3
import tempfile


def campaign_dict(row: sqlite3.Row) -> dict:
    pages = json.loads(row["visible_pages_json"])
    return {
        "id": row["id"], "title": row["title"], "start": row["start"], "end": row["end"],
        "page": pages[0] if pages else "", "visible_pages": pages,
        "scope": row["scope"], "note": row["note"],
    }


def tier_dict(row: sqlite3.Row) -> dict:
    cents = row["price_cents"]
    return {
        "id": row["id"], "name": row["name"], "price": None if cents is None else cents / 100,
        "currency": row["currency"], "scope": row["scope"],
        "features": json.loads(row["features_json"]), "feature_keys": json.loads(row["feature_keys_json"]), "note": row["note"],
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


def export_license_tiers(connection: sqlite3.Connection, path: Path) -> None:
    rows = connection.execute("SELECT * FROM license_tiers ORDER BY sort_order").fetchall()
    atomic_json(path, [tier_dict(row) for row in rows])
