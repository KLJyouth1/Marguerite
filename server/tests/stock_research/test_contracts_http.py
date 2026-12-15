from __future__ import annotations

from datetime import date
import io
import json
from urllib.error import HTTPError

import pytest

from app.stock_research.contracts import (
    Bar,
    filter_bars,
    normalize_symbol,
    parameter_hash,
    snapshot_hash,
    validate_bars,
)
from app.stock_research.errors import (
    DataSourceError,
    InvalidBar,
    InvalidDateRange,
    InvalidSymbol,
    NoData,
)
from app.stock_research.http_json import HttpJsonMarketDataSource

from .conftest import load_bars_csv


def test_symbol_normalization_and_invalid_codes() -> None:
    assert normalize_symbol(" 600000 ") == "600000.SH"
    assert normalize_symbol("000001.sz") == "000001.SZ"
    assert normalize_symbol("00700") == "00700.HK"
    assert normalize_symbol("AAPL") == "AAPL"
    with pytest.raises(InvalidSymbol):
        normalize_symbol("../../etc/passwd")
    with pytest.raises(InvalidSymbol):
        normalize_symbol("")


def test_fixed_csv_and_json_are_equivalent_and_hash_stable(bars) -> None:
    csv_bars = load_bars_csv()
    assert [bar.to_dict() for bar in csv_bars] == [bar.to_dict() for bar in bars]
    assert all(bar.source == "synthetic-fixed-v1" for bar in bars)
    assert all(bar.delayed is True and bar.as_of for bar in bars)
    assert snapshot_hash(bars) == snapshot_hash(list(reversed(bars)))
    assert len(snapshot_hash(bars)) == 64
    changed = Bar.from_mapping({**bars[0].to_dict(), "close": "10.01"})
    assert snapshot_hash(bars) != snapshot_hash([changed, *bars[1:]])
    assert parameter_hash({"b": 2, "a": 1}) == parameter_hash({"a": 1, "b": 2})


def test_date_bounds_duplicates_and_bad_ohlc(bars) -> None:
    selected = filter_bars(bars, "2026-01-06", "2026-01-07")
    assert [bar.date for bar in selected] == ["2026-01-06", "2026-01-07"]
    with pytest.raises(NoData):
        filter_bars(bars, "2026-02-01", "2026-02-02")
    with pytest.raises(InvalidDateRange):
        filter_bars(bars, "2026-01-08", "2026-01-05")
    with pytest.raises(InvalidBar):
        validate_bars([bars[1], bars[0]])
    with pytest.raises(InvalidBar):
        validate_bars([bars[0], bars[0]])
    bad = {**bars[0].to_dict(), "high": "9"}
    with pytest.raises(InvalidBar):
        Bar.from_mapping(bad)


class _Response:
    def __init__(self, body: bytes, headers=None) -> None:
        self._stream = io.BytesIO(body)
        self.headers = headers or {}

    def read(self, size: int = -1) -> bytes:
        return self._stream.read(size)

    def __enter__(self):
        return self

    def __exit__(self, *args):
        self._stream.close()


class _Opener:
    def __init__(self, body: bytes | None = None, error: Exception | None = None) -> None:
        self.body = body
        self.error = error
        self.calls: list[tuple[str, float]] = []

    def open(self, request, timeout):
        self.calls.append((request.full_url, timeout))
        if self.error:
            raise self.error
        return _Response(self.body or b"{}", {"Content-Length": str(len(self.body or b""))})


def _source(opener, max_bytes=2_000_000):
    return HttpJsonMarketDataSource(
        name="generic-json-test-double",
        url_builder=lambda symbol, start, end, adjustment: (
            f"https://data.invalid/daily?s={symbol}&from={start}&to={end}&adj={adjustment}"
        ),
        field_map={"date": "day"},
        rows_path="items",
        as_of_path="meta.as_of",
        opener=opener,
        timeout=3.5,
        max_bytes=max_bytes,
    )


def test_http_json_adapter_maps_metadata_and_dates() -> None:
    payload = {
        "meta": {"as_of": "2026-01-08T15:00:00+08:00"},
        "items": [{
            "day": "2026-01-07", "o": "11", "h": "11.8", "l": "10.7", "c": "11.5",
            "v": 13000,
        }],
    }
    # 只覆盖 date；其余字段仍用默认名，因此这里使用默认 OHLC 字段。
    payload["items"][0].update({"open": "11", "high": "11.8", "low": "10.7",
                                "close": "11.5", "volume": 13000})
    opener = _Opener(json.dumps(payload).encode("utf-8"))
    source = _source(opener)
    rows = source.fetch_daily("600000", date(2026, 1, 7), "2026-01-07")
    assert len(rows) == 1
    assert rows[0].source == "generic-json-test-double"
    assert rows[0].as_of == "2026-01-08T15:00:00+08:00"
    assert rows[0].adjustment == "qfq" and rows[0].delayed is True
    assert "600000.SH" in opener.calls[0][0]
    assert opener.calls[0][1] == 3.5


def test_http_empty_upstream_is_no_data_not_fabrication() -> None:
    opener = _Opener(b'{"items": []}')
    with pytest.raises(NoData):
        _source(opener).fetch_daily("600000.SH", "2026-01-01", "2026-01-31")


def test_http_error_bad_json_timeout_and_size_limit() -> None:
    with pytest.raises(DataSourceError) as bad_json:
        _source(_Opener(b"not-json")).fetch_daily("600000.SH", "2026-01-01", "2026-01-31")
    assert bad_json.value.code == "DATA_SOURCE_BAD_RESPONSE"

    timeout = TimeoutError("slow")
    with pytest.raises(DataSourceError) as timed_out:
        _source(_Opener(error=timeout)).fetch_daily("600000.SH", "2026-01-01", "2026-01-31")
    assert timed_out.value.code == "DATA_SOURCE_TIMEOUT"

    with pytest.raises(DataSourceError) as too_large:
        _source(_Opener(b"x" * 128), max_bytes=64).fetch_daily(
            "600000.SH", "2026-01-01", "2026-01-31"
        )
    assert too_large.value.code == "DATA_SOURCE_PAYLOAD_TOO_LARGE"

    http_error = HTTPError("https://data.invalid", 503, "unavailable", {}, io.BytesIO())
    with pytest.raises(DataSourceError) as upstream:
        _source(_Opener(error=http_error)).fetch_daily(
            "600000.SH", "2026-01-01", "2026-01-31"
        )
    assert upstream.value.code == "DATA_SOURCE_HTTP_ERROR"
    assert upstream.value.status_code == 502
