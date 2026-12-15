from __future__ import annotations

import io
import json

from app.stock_research.tencent import fetch_daily, tencent_symbol


class _Response(io.BytesIO):
    def __enter__(self):
        return self

    def __exit__(self, *args):
        self.close()
        return False


class _Opener:
    def __init__(self, payload):
        self.payload = payload
        self.requests = []

    def open(self, request, timeout):
        self.requests.append((request.full_url, timeout))
        return _Response(json.dumps(self.payload, ensure_ascii=False).encode("utf-8"))


def test_tencent_row_order_and_metadata_without_network():
    payload = {"data": {"sh600519": {"qfqday": [
        ["2026-12-04", "1489.88", "1513.00", "1518.51", "1472.80", "57515.000"],
        ["2026-12-03", "1480.00", "1489.88", "1495.00", "1470.00", "41000"],
        ["2026-11-01", "1400", "1410", "1420", "1390", "30000"],
    ]}}}
    opener = _Opener(payload)
    bars = fetch_daily("600519", "2026-12-01", "2026-12-04", opener=opener)
    assert [bar.date for bar in bars] == ["2026-12-03", "2026-12-04"]
    assert str(bars[-1].close) == "1513.00"
    assert str(bars[-1].high) == "1518.51"
    assert bars[-1].source == "tencent_public_qfq"
    assert bars[-1].as_of == "2026-12-04T00:00:00+08:00"
    assert bars[-1].delayed is True
    assert "qfq" in opener.requests[0][0]


def test_tencent_symbol_mapping():
    assert tencent_symbol("600519.SH") == "sh600519"
    assert tencent_symbol("000001") == "sz000001"
    assert tencent_symbol("00700.HK") == "hk00700"
