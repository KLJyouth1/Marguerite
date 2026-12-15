"""可独立测试的股票研究领域层（行情、回测、模拟盘）。

后续 official_mcp agent 可直接调用本包 service 函数；本包不导入 FastAPI、
app.main、multitenant.db 或 gateway.auth。公开签名与错误码见各模块 docstring。
"""

from .backtest import RISK_DISCLOSURE, run_backtest, run_sma_backtest
from .contracts import (
    Bar,
    MarketDataSource,
    normalize_symbol,
    parameter_hash,
    snapshot_hash,
    validate_bars,
)
from .errors import DataSourceError, NoData, ResearchError
from pathlib import Path
import sqlite3

from .http_json import HttpJsonMarketDataSource

__all__ = [
    "Bar",
    "MarketDataSource",
    "HttpJsonMarketDataSource",
    "DataSourceError",
    "NoData",
    "ResearchError",
    "normalize_symbol",
    "validate_bars",
    "snapshot_hash",
    "parameter_hash",
    "run_backtest",
    "run_sma_backtest",
    "RISK_DISCLOSURE",
    "migrate",
]


def migrate(database) -> None:
    """幂等创建模拟盘表；方言验收边界与 official_mcp.migrate 相同。"""
    ddl = (Path(__file__).resolve().parent / "schema.sql").read_text(encoding="utf-8")
    with database.transaction() as connection:
        buffer = ""
        for line in ddl.splitlines(keepends=True):
            buffer += line
            if sqlite3.complete_statement(buffer):
                if buffer.strip():
                    connection.execute(buffer.strip())
                buffer = ""
        if buffer.strip():
            raise RuntimeError("stock_research schema.sql contains an incomplete statement")
