"""腾讯公开日线适配器（低频、只读、qfq）。

数据来源与可用性线索来自用户旧 stock-agent 的实测；本实现按当前真实响应
独立编写。公开行情的使用/再分发许可仍需运营核实；不保证 SLA，不用于高频。
"""
from __future__ import annotations

import json
import urllib.request
from datetime import date
from typing import Any

from .contracts import Bar, normalize_symbol, parse_iso_date, validate_bars
from .errors import DataSourceError, InvalidArgument, NoData

SOURCE_NAME = "tencent_public_qfq"
DAILY_ENDPOINT = "https://web.ifzq.gtimg.cn/appstock/app/fqkline/get?"
DEFAULT_COUNT = 800
REQUEST_TIMEOUT_SECONDS = 15
MAX_RESPONSE_BYTES = 8_000_000


def tencent_symbol(symbol: str) -> str:
    value = normalize_symbol(symbol)
    if value.endswith(".SH"):
        return "sh" + value[:6]
    if value.endswith(".SZ"):
        return "sz" + value[:6]
    if value.endswith(".HK"):
        return "hk" + value[:5]
    if value.isalpha():
        return "us" + value
    raise InvalidArgument("腾讯适配器支持 SH/SZ/HK 与美股代码")


def fetch_daily(
    symbol: str,
    start: str | date,
    end: str | date,
    *,
    adjustment: str = "qfq",
    opener: Any = None,
) -> list[Bar]:
    if adjustment != "qfq":
        raise InvalidArgument("腾讯适配器当前只声明 qfq 前复权口径")
    normalized = normalize_symbol(symbol)
    start_day = parse_iso_date(start)
    end_day = parse_iso_date(end)
    if start_day > end_day:
        raise InvalidArgument("start 不得晚于 end")
    code = tencent_symbol(normalized)
    url = (
        f"{DAILY_ENDPOINT}"
        f"param={code},day,,,{DEFAULT_COUNT},qfq"
    )
    request = urllib.request.Request(url, headers={
        "User-Agent": "MargueriteResearch/0.1 (+low-frequency public quote)",
    })
    try:
        response = (opener or urllib.request.build_opener()).open(
            request, timeout=REQUEST_TIMEOUT_SECONDS
        )
        raw = response.read(MAX_RESPONSE_BYTES + 1)
        if len(raw) > MAX_RESPONSE_BYTES:
            raise DataSourceError("行情响应超过大小上限", source=SOURCE_NAME, reason="PAYLOAD_TOO_LARGE")
        payload = json.loads(raw.decode("utf-8"))
    except DataSourceError:
        raise
    except Exception as exc:
        raise DataSourceError(
            f"腾讯行情请求失败：{type(exc).__name__}", source=SOURCE_NAME, reason="REQUEST_FAILED"
        ) from exc
    node = ((payload.get("data") or {}).get(code) or {}) if isinstance(payload, dict) else {}
    rows = node.get("qfqday") or node.get("day") or []
    bars: list[Bar] = []
    for row in rows:
        try:
            day = str(row[0])[:10]
            if not (start_day <= date.fromisoformat(day) <= end_day):
                continue
            bars.append(Bar(
                symbol=normalized, date=day,
                open=row[1], close=row[2], high=row[3], low=row[4], volume=row[5],
                amount=None, adjustment="qfq",
                # 数据日期不是抓取时刻；as_of 标为该交易日，fetched_at 不混入。
                as_of=f"{day}T00:00:00+08:00", source=SOURCE_NAME, delayed=True,
            ))
        except (ValueError, TypeError, IndexError):
            # 畸形/停牌扩展行跳过，但不能把缺行伪装成完整交易日历。
            continue
    if not bars:
        raise NoData(f"{normalized} 在指定区间没有可用日线")
    bars.sort(key=lambda bar: bar.date)
    validate_bars(bars)
    return bars
