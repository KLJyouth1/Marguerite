from __future__ import annotations

import csv
import json
from pathlib import Path
import sqlite3
import sys

import pytest

SERVER = Path(__file__).resolve().parents[2]
if str(SERVER) not in sys.path:
    sys.path.insert(0, str(SERVER))

from app.stock_research.contracts import Bar  # noqa: E402
from app.stock_research.paper import ensure_schema  # noqa: E402

FIXTURES = Path(__file__).with_name("fixtures")


def load_bars_json() -> list[Bar]:
    payload = json.loads((FIXTURES / "bars_synthetic.json").read_text(encoding="utf-8"))
    assert payload["synthetic"] is True
    assert "NOT REAL MARKET DATA" in payload["notice"]
    return [Bar.from_mapping(row) for row in payload["bars"]]


def load_bars_csv() -> list[Bar]:
    with (FIXTURES / "bars_synthetic.csv").open(encoding="utf-8-sig", newline="") as handle:
        rows = list(csv.DictReader(handle))
    for row in rows:
        row["delayed"] = row["delayed"].strip().lower() == "true"
    return [Bar.from_mapping(row) for row in rows]


@pytest.fixture()
def bars() -> list[Bar]:
    return load_bars_json()


@pytest.fixture()
def db(tmp_path: Path):
    connection = sqlite3.connect(tmp_path / "paper.db")
    connection.row_factory = sqlite3.Row
    connection.execute("PRAGMA foreign_keys=ON")
    ensure_schema(connection)
    connection.commit()
    yield connection
    connection.close()
