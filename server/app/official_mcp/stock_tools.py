"""把股票研究/模拟盘服务注册为官方 MCP 工具。

工具处理器由 protocol.dispatch_message 以 ``(arguments, context)`` 调用；
context 中的 ``connection`` 是当前请求的事务连接，``key`` 提供用户/组织。
本模块不直接监听网络、不接券商，也不提供真实下单。
"""
from __future__ import annotations

from datetime import date, timedelta
import os
from typing import Any, Mapping

from app.stock_research import (
    HttpJsonMarketDataSource,
    normalize_symbol,
    run_sma_backtest,
)
from app.stock_research import paper
from app.stock_research.contracts import Bar
from app.stock_research.indicators import sma

from .errors import MCPError
from .protocol import Tool, ToolRegistry

MAX_RANGE_DAYS = 730
DEFAULT_RANGE_DAYS = 365
DEFAULT_LIMIT = 120
MAX_BAR_LIMIT = 500
# SMA 窗口必须至少覆盖 short+long 两根，且 1 根不足以形成均线。
MIN_SMA_WINDOW = 1


def _args(arguments: Mapping[str, Any]) -> dict[str, Any]:
    return dict(arguments or {})


def _required(data: Mapping[str, Any], name: str) -> Any:
    value = data.get(name)
    if value is None or value == "":
        raise MCPError(422, "INVALID_PARAMS", f"缺少参数 {name}")
    return value


def _dates(data: Mapping[str, Any]) -> tuple[str, str]:
    end = str(data.get("end") or date.today().isoformat())
    start = str(data.get("start") or (date.fromisoformat(end) - timedelta(days=DEFAULT_RANGE_DAYS)).isoformat())
    if start > end:
        raise MCPError(422, "INVALID_DATE_RANGE", "start 不得晚于 end")
    if (date.fromisoformat(end) - date.fromisoformat(start)).days > MAX_RANGE_DAYS:
        raise MCPError(422, "DATE_RANGE_TOO_LARGE", f"单次最多 {MAX_RANGE_DAYS} 天")
    return start, end


def _source():
    """默认腾讯公开延迟日线；只有显式配置其他 URL 模板时才替换。

    该默认源的再分发许可尚未核实（合规清单 L-1），因此响应只按
    「公开、延迟、带 source/as_of 标记」口径返回，不得对外宣称已验收数据源。
    """
    if not os.environ.get("MARGUERITE_MARKET_DAILY_URL", "").strip():
        from app.stock_research import tencent
        return tencent
    return _configured_http_source()


def _configured_http_source() -> HttpJsonMarketDataSource:
    """真实供应商必须显式配置 URL 模板；未配置时 fail-closed，不返回假行情。

    URL 模板支持 {symbol}/{start}/{end}/{adjustment}，由运营在服务端配置。
    默认腾讯公开接口许可未核实，仅按延迟公开源标记返回，不算已验收数据源；
    本路径同时避免 SSRF 由调用方控制。
    """
    template = os.environ.get("MARGUERITE_MARKET_DAILY_URL", "").strip()
    if not template:
        raise MCPError(
            503, "MARKET_DATA_NOT_CONFIGURED",
            "行情数据源尚未配置；请由运营设置已授权的 MARGUERITE_MARKET_DAILY_URL",
        )
    rows_path = os.environ.get("MARGUERITE_MARKET_ROWS_PATH", "data.bars")
    as_of_path = os.environ.get("MARGUERITE_MARKET_AS_OF_PATH", "data.as_of")
    source_name = os.environ.get("MARGUERITE_MARKET_SOURCE", "configured_provider")

    def build_url(symbol: str, start: str, end: str, adjustment: str) -> str:
        return template.format(symbol=symbol, start=start, end=end, adjustment=adjustment)

    return HttpJsonMarketDataSource(
        name=source_name, url_builder=build_url, rows_path=rows_path, as_of_path=as_of_path,
        delayed=True,
    )


def _bars(arguments: Mapping[str, Any]) -> list[Bar]:
    data = _args(arguments)
    symbol = normalize_symbol(str(_required(data, "symbol")))
    start, end = _dates(data)
    return _source().fetch_daily(symbol, start, end, adjustment=str(data.get("adjustment") or "qfq"))


def market_daily_bars(arguments, context):
    bars = _bars(arguments)
    limit = min(int(arguments.get("limit") or DEFAULT_LIMIT), MAX_BAR_LIMIT)
    selected = bars[-limit:]
    return {
        "symbol": selected[-1].symbol if selected else arguments.get("symbol"),
        "count": len(selected),
        "bars": [bar.to_dict() for bar in selected],
        "source": sorted({bar.source for bar in selected}),
        "as_of": sorted({bar.as_of for bar in selected}),
        "adjustment": selected[-1].adjustment if selected else arguments.get("adjustment", "qfq"),
        "delayed": any(bar.delayed for bar in selected),
    }


def market_indicators(arguments, context):
    bars = _bars(arguments)
    closes = [bar.close for bar in bars]
    short = int(arguments.get("short_window") or 5)
    long = int(arguments.get("long_window") or 20)
    if (short < MIN_SMA_WINDOW or long < MIN_SMA_WINDOW
            or short >= long or long > len(closes)):
        raise MCPError(422, "INVALID_WINDOW", "窗口必须为正、short<long 且不超过 bar 数")
    last_index = len(closes) - 1
    last_bar = bars[last_index]
    short_sma = sma(closes, short)
    long_sma = sma(closes, long)
    return {
        "symbol": last_bar.symbol,
        "as_of": last_bar.as_of,
        "close": str(closes[last_index]),
        f"sma_{short}": str(short_sma[last_index]),
        f"sma_{long}": str(long_sma[last_index]),
        "source": last_bar.source,
        "delayed": last_bar.delayed,
    }


def backtest_sma(arguments, context):
    data = _args(arguments)
    bars = _bars(data)
    result = run_sma_backtest(
        bars,
        short_window=int(data.get("short_window") or 5),
        long_window=int(data.get("long_window") or 20),
        initial_capital=str(data.get("initial_capital") or "100000"),
        commission_bps=int(data.get("commission_bps") or 0),
        slippage_bps=int(data.get("slippage_bps") or 0),
    )
    # STK-03：MCP 面免责文本统一为协议层注入的 RESEARCH_DISCLAIMER，不再叠加第二套。
    result.pop("risk_disclosure", None)
    return result


def _paper_identity(context: Mapping[str, Any]) -> tuple[Any, str, str]:
    key = context.get("key") or {}
    connection = context.get("connection")
    if connection is None:
        raise MCPError(503, "PAPER_DB_UNAVAILABLE", "模拟盘数据库连接不可用")
    org_id = str(key.get("org_id") or "")
    user_id = str(key.get("user_id") or "")
    if not org_id or not user_id:
        raise MCPError(409, "PAPER_ORG_REQUIRED", "Key 未绑定用户组织，无法操作模拟盘")
    return connection, org_id, user_id


def paper_create_account(arguments, context):
    connection, org_id, user_id = _paper_identity(context)
    data = _args(arguments)
    return paper.create_account(
        connection, org_id=org_id, user_id=user_id,
        name=str(data.get("name") or "MCP 模拟组合"),
        initial_cash=str(data.get("initial_cash") or "100000.00"),
    )


def paper_snapshot(arguments, context):
    connection, org_id, user_id = _paper_identity(context)
    data = _args(arguments)
    account_id = str(_required(data, "account_id"))
    snapshot = paper.account_snapshot(
        connection, org_id=org_id, user_id=user_id, account_id=account_id,
    )
    # STK-03：模拟盘快照的估值口径说明保留在 totals 字段本身；免责文本统一走协议层。
    snapshot.pop("risk_disclosure", None)
    return snapshot


def paper_place_order(arguments, context):
    connection, org_id, user_id = _paper_identity(context)
    data = _args(arguments)
    return paper.place_order(
        connection, org_id=org_id, user_id=user_id,
        account_id=str(_required(data, "account_id")),
        symbol=normalize_symbol(str(_required(data, "symbol"))),
        side=str(_required(data, "side")),
        quantity=str(_required(data, "quantity")),
        order_type=str(data.get("order_type") or "limit"),
        limit_price=data.get("limit_price"),
        idempotency_key=str(_required(data, "idempotency_key")),
    )


def paper_cancel_order(arguments, context):
    connection, org_id, user_id = _paper_identity(context)
    data = _args(arguments)
    return paper.cancel_order(
        connection, org_id=org_id, user_id=user_id, order_id=str(_required(data, "order_id")),
    )


def paper_fill_order(arguments, context):
    """按调用方给出的显式价格成交（模拟盘没有自动撮合，价格必须来自调用方标注的报价）。"""
    connection, org_id, user_id = _paper_identity(context)
    data = _args(arguments)
    quote_source = str(data.get("quote_source") or "").strip() or None
    quote_as_of = str(data.get("quote_as_of") or "").strip() or None
    return paper.fill_order(
        connection, org_id=org_id, user_id=user_id,
        order_id=str(_required(data, "order_id")),
        quantity=str(_required(data, "quantity")),
        price=str(_required(data, "price")),
        idempotency_key=str(_required(data, "idempotency_key")),
        quote_source=quote_source,
        quote_as_of=quote_as_of,
    )


def register_stock_tools(registry: ToolRegistry) -> ToolRegistry:
    tools = [
        ("market.daily_bars", "market.read", market_daily_bars,
         "读取日线 OHLCV：默认公开延迟源（许可待运营核实），可配置运营授权源替换；不编造行情。"),
        ("market.indicators", "market.read", market_indicators,
         "计算 SMA 与最新收盘，返回来源、as_of、延迟标记与统一免责声明。"),
        ("backtest.sma", "backtest.run", backtest_sma,
         "SMA 策略回测：T 信号、T+1 开盘、手续费/滑点、基准、最大回撤与快照哈希。"),
        ("paper.account.create", "paper.trade", paper_create_account,
         "创建虚拟资金模拟组合；不接券商、不产生真实委托。"),
        ("paper.account.snapshot", "paper.trade", paper_snapshot,
         "回读模拟组合资金、持仓、订单与盈亏。"),
        ("paper.order.place", "paper.trade", paper_place_order,
         "提交模拟市价/限价单；必须带幂等键，不产生真实交易。"),
        ("paper.order.cancel", "paper.trade", paper_cancel_order,
         "撤销尚未成交的模拟委托。"),
        ("paper.order.fill", "paper.trade", paper_fill_order,
         "按调用方给出的显式价格对剩余数量成交（可多次部分成交）；必须带幂等键，"
         "不自动取价、不产生真实交易。"),
    ]
    for name, scope, handler, description in tools:
        registry.register(Tool(
            name=name, scope=scope, handler=handler, description=description,
            read_only=name.startswith(("market.", "backtest.") ) or name.endswith("snapshot"),
            open_world=name.startswith("market."),
            input_schema={"type": "object", "properties": {}, "additionalProperties": True},
        ))
    return registry
