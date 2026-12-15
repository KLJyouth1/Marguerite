from __future__ import annotations

import asyncio
import sqlite3
from datetime import date, timedelta
from decimal import Decimal

import pytest

from app.official_mcp import stock_tools
from app.official_mcp.errors import MCPError
from app.official_mcp.protocol import (
    RESEARCH_DISCLAIMER,
    ToolRegistry,
    builtin_tools,
    dispatch_message,
)
from app.official_mcp.stock_tools import register_stock_tools
from app.stock_research import paper
from app.stock_research.contracts import Bar


def _conn():
    conn = sqlite3.connect(":memory:")
    conn.row_factory = sqlite3.Row
    paper.ensure_schema(conn)
    return conn


def _registry(conn=None):
    registry = register_stock_tools(ToolRegistry())
    registry.connection = conn
    return registry


def test_all_stock_tools_require_their_declared_scopes():
    registry = _registry()
    assert registry.get("market.daily_bars").scope == "market.read"
    assert registry.get("backtest.sma").scope == "backtest.run"
    assert registry.get("paper.order.place").scope == "paper.trade"
    assert registry.get("paper.order.place").read_only is False
    assert registry.get("paper.order.fill").scope == "paper.trade"
    assert registry.get("paper.order.fill").read_only is False


def test_paper_fill_tool_closes_the_trade_loop():
    """没有成交入口＝用户永远看不到持仓变化；fill 必须真的改持仓且幂等重放不重复记账。"""
    conn = _conn()
    registry = _registry(conn)
    ctx = {"key": {"org_id": "o1", "user_id": "u1"}, "connection": conn}
    account = registry.get("paper.account.create").handler(
        {"name": "fill loop", "initial_cash": "10000"}, ctx,
    )
    order = registry.get("paper.order.place").handler({
        "account_id": account["id"], "symbol": "600519.SH", "side": "buy",
        "quantity": "100", "order_type": "limit", "limit_price": "10.00",
        "idempotency_key": "fill-place-1",
    }, ctx)
    fill_args = {
        "order_id": order["id"], "quantity": "100", "price": "10.00",
        "idempotency_key": "fill-1", "quote_source": "test-stub",
        "quote_as_of": "2026-12-10",
    }
    fill = registry.get("paper.order.fill").handler(fill_args, ctx)
    assert int(fill["quantity"]) == 100
    assert fill["quote_source"] == "test-stub"

    replay = registry.get("paper.order.fill").handler(dict(fill_args), ctx)
    assert replay["id"] == fill["id"], "同一幂等键重放必须返回原成交"

    snapshot = registry.get("paper.account.snapshot").handler({"account_id": account["id"]}, ctx)
    positions = {p["symbol"]: p for p in snapshot["positions"]}
    assert positions["600519.SH"]["quantity"] == 100
    assert snapshot["totals"]["identity_ok"] is True


def test_market_source_network_failure_is_explicit(monkeypatch):
    monkeypatch.delenv("MARGUERITE_MARKET_DAILY_URL", raising=False)
    monkeypatch.setattr("app.stock_research.tencent.fetch_daily", lambda *a, **k: (_ for _ in ()).throw(
        __import__("app.stock_research.errors", fromlist=["DataSourceError"]).DataSourceError(
            "probe failed", source="tencent_public_qfq", reason="REQUEST_FAILED"
        )
    ))
    tool = _registry().get("market.daily_bars")
    with pytest.raises(Exception) as exc:
        tool.handler({"symbol": "600519.SH", "start": "2025-01-01", "end": "2025-01-31"}, {"key": {}})
    assert getattr(exc.value, "code", "").startswith("DATA_SOURCE_")


def test_paper_tools_share_request_transaction_and_enforce_identity():
    conn = _conn()
    registry = _registry(conn)
    tool = registry.get("paper.account.create")
    owner_context = {"key": {"org_id": "o1", "user_id": "u1"}, "connection": conn}
    account = tool.handler(
        {"name": "MCP test", "initial_cash": "10000"},
        owner_context,
    )
    account_id = account["id"]
    assert account_id
    snapshot = registry.get("paper.account.snapshot").handler(
        {"account_id": account_id},
        owner_context,
    )
    assert float(snapshot["totals"]["cash_available"]) == 10000
    assert snapshot["totals"]["identity_ok"] is True
    with pytest.raises(Exception) as exc:
        registry.get("paper.account.snapshot").handler(
            {"account_id": account_id},
            {"key": {"org_id": "other", "user_id": "u2"}, "connection": conn},
        )
    assert getattr(exc.value, "code", "") in {"PAPER_FORBIDDEN", "PAPER_ACCOUNT_NOT_FOUND"}


# --- STK-03 合规红线：任何工具响应必须带 RESEARCH_DISCLAIMER，且免责文本单一真源 ---

_DISCLAIMER_SCOPES = ["market.read", "account.read", "backtest.run", "paper.trade"]


def _full_registry(conn=None):
    registry = register_stock_tools(builtin_tools())
    registry.connection = conn
    return registry


def _dispatch(registry, name: str, arguments: dict) -> dict:
    message = {"jsonrpc": "2.0", "id": 1, "method": "tools/call",
               "params": {"name": name, "arguments": arguments}}
    key = {"scopes": _DISCLAIMER_SCOPES, "org_id": "o1", "user_id": "u1",
           "id": "k-disc", "prefix": "mgmcp_disc"}
    response = asyncio.run(dispatch_message(
        message, registry=registry, key=key, request_id="disc-test-1",
    ))
    assert response["result"]["isError"] is False, response
    return response["result"]["structuredContent"]


class _StubSource:
    def fetch_daily(self, symbol, start, end, adjustment):
        closes = [Decimal(100 + index) for index in range(60)]
        bars = []
        day = date(2025, 1, 2)
        for close in closes:
            bars.append(Bar(
                symbol=symbol, date=day.isoformat(), open=close, high=close + 1,
                low=close - 1, close=close, volume=Decimal(1000), amount=None,
                adjustment=adjustment, as_of=day.isoformat(), source="stub", delayed=True,
            ))
            day += timedelta(days=1)
        return bars


def _paper_flow(registry):
    created = _dispatch(registry, "paper.account.create",
                        {"name": "Disc E2E", "initial_cash": "10000"})
    placed = _dispatch(registry, "paper.order.place", {
        "account_id": created["id"], "symbol": "600519.SH", "side": "buy",
        "quantity": "100", "order_type": "limit", "limit_price": "10.00",
        "idempotency_key": "disc-place-1",
    })
    return created, placed


def test_paper_write_tools_and_whoami_responses_carry_research_disclaimer():
    conn = _conn()
    registry = _full_registry(conn)
    created, placed = _paper_flow(registry)
    cancelled = _dispatch(registry, "paper.order.cancel", {"order_id": placed["id"]})
    whoami = _dispatch(registry, "account.whoami", {})
    for payload in (created, placed, cancelled, whoami):
        assert payload["disclaimer"] == RESEARCH_DISCLAIMER


def test_all_stock_tool_responses_unified_to_single_disclaimer_text():
    """红线判据：经 MCP 面的响应只保留 RESEARCH_DISCLAIMER 一套免责文本。"""
    conn = _conn()
    registry = _full_registry(conn)
    created, _ = _paper_flow(registry)
    snapshot = _dispatch(registry, "paper.account.snapshot", {"account_id": created["id"]})
    assert snapshot["disclaimer"] == RESEARCH_DISCLAIMER
    assert "risk_disclosure" not in snapshot

    monkey_registry = _full_registry()
    original_source = stock_tools._source
    stock_tools._source = lambda: _StubSource()
    try:
        bars = _dispatch(monkey_registry, "market.daily_bars", {
            "symbol": "600519.SH", "start": "2025-01-02", "end": "2025-03-02",
        })
        indicators = _dispatch(monkey_registry, "market.indicators", {
            "symbol": "600519.SH", "start": "2025-01-02", "end": "2025-03-02",
        })
        backtest = _dispatch(monkey_registry, "backtest.sma", {
            "symbol": "600519.SH", "start": "2025-01-02", "end": "2025-03-02",
        })
    finally:
        stock_tools._source = original_source
    for payload in (bars, indicators, backtest):
        assert payload["disclaimer"] == RESEARCH_DISCLAIMER
        assert "risk_disclosure" not in payload
