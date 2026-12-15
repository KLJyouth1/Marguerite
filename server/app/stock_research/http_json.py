"""标准库 urllib 的通用 HTTP JSON 日线适配器（未绑定/未验收任何真实供应商）。

复用参考：代码归一思路只读参考本机旧 ``stock-agent`` 项目的
``backend/adapters/market_data.py``。
原项目对腾讯/雪球的判断仅作线索；本文件没有复制其请求实现、Cookie 会话或机器路径。
公开行情、低频访问、再分发/使用许可仍待核验；在主会话完成真实源实测前，不得把本类
描述成“已接通腾讯/雪球”。

适配器要求供应商返回 JSON。默认读取 ``data.bars``（也接受顶层 ``bars`` 或数组），
字段默认使用 ``date/open/high/low/close/volume/amount``。``as_of`` 优先取每行或
响应元数据；都没有时以该根最后交易日的 ``T00:00:00`` 作为数据日期（不是抓取时刻）。
调用方必须通过 ``field_map``、``rows_path``、``as_of_path`` 对实际响应做显式映射，
并确认 ``adjustment`` 与 ``delayed`` 的真实含义。网络错误/空数据不会生成行情。
"""

from __future__ import annotations

from dataclasses import dataclass
from datetime import date
import json
from typing import Any, Callable, Mapping
from urllib.error import HTTPError, URLError
from urllib.parse import urlsplit
from urllib.request import Request

from .contracts import (
    ADJUSTMENTS,
    Bar,
    normalize_symbol,
    parse_iso_date,
    validate_bars,
)
from .errors import DataSourceError, InvalidArgument, NoData

UrlBuilder = Callable[[str, str, str, str], str]
"""``(symbol, start, end, adjustment) -> URL``；供应商参数编码由调用方负责。"""

_USER_AGENT = "MargueriteStockResearch/0.1 (+low-frequency research)"
DEFAULT_TIMEOUT_SECONDS = 8.0
MAX_TIMEOUT_SECONDS = 30
DEFAULT_MAX_RESPONSE_BYTES = 2_000_000
MAX_RESPONSE_MEGABYTES = 10
BYTES_PER_MEGABYTE = 1_000_000
MAX_RESPONSE_BYTES = MAX_RESPONSE_MEGABYTES * BYTES_PER_MEGABYTE
# 比上限多读一个字节，用于区分“恰好等于上限”和“超出上限”。
RESPONSE_LIMIT_PROBE_BYTES = 1


def _walk_path(payload: Any, path: str) -> Any:
    current = payload
    if not path:
        return current
    for part in path.split("."):
        if isinstance(current, Mapping):
            if part not in current:
                return None
            current = current[part]
        elif isinstance(current, list) and part.isdigit():
            index = int(part)
            if index >= len(current):
                return None
            current = current[index]
        else:
            return None
    return current


@dataclass(slots=True)
class HttpJsonMarketDataSource:
    """可注入 opener/URL 构造器的 HTTP JSON 源。

    ``opener`` 只需实现 ``open(request, timeout=...)``，测试可注入假对象；生产默认
    使用 ``urllib.request.build_opener()``。``max_bytes`` 在读取时硬截断，避免无限
    响应体。只允许 http/https；公网部署的 SSRF 白名单应由后续 API 接线层负责。
    """

    name: str
    url_builder: UrlBuilder
    rows_path: str = "data.bars"
    as_of_path: str = "data.as_of"
    field_map: Mapping[str, str] | None = None
    timeout: float = DEFAULT_TIMEOUT_SECONDS
    max_bytes: int = DEFAULT_MAX_RESPONSE_BYTES
    delayed: bool = True
    headers: Mapping[str, str] | None = None
    opener: Any = None

    def __post_init__(self) -> None:
        if not isinstance(self.name, str) or not self.name.strip():
            raise InvalidArgument("source name 不能为空")
        if not callable(self.url_builder):
            raise InvalidArgument("url_builder 必须可调用")
        if self.timeout <= 0 or self.timeout > MAX_TIMEOUT_SECONDS:
            raise InvalidArgument("timeout 必须在 (0,30] 秒内")
        if self.max_bytes <= 0 or self.max_bytes > MAX_RESPONSE_BYTES:
            raise InvalidArgument("max_bytes 必须在 (0,10MB] 内")
        if not isinstance(self.delayed, bool):
            raise InvalidArgument("delayed 必须是 bool")
        # opener 是可注入的运行时协作者；slots 类直接复用已声明字段。

    def fetch_daily(
        self,
        symbol: str,
        start: str | date,
        end: str | date,
        *,
        adjustment: str = "qfq",
    ) -> list[Bar]:
        normalized = normalize_symbol(symbol)
        start_day = parse_iso_date(start)
        end_day = parse_iso_date(end)
        if start_day > end_day:
            raise InvalidArgument("start 不得晚于 end")
        if adjustment not in ADJUSTMENTS:
            raise InvalidArgument(f"不支持的复权方式: {adjustment}")
        start_text, end_text = start_day.isoformat(), end_day.isoformat()
        url = self.url_builder(normalized, start_text, end_text, adjustment)
        parts = urlsplit(url)
        if parts.scheme not in ("http", "https") or not parts.netloc:
            raise DataSourceError("数据源 URL 必须是绝对 http(s) URL", source=self.name, reason="BAD_RESPONSE")
        request_headers = {"User-Agent": _USER_AGENT, "Accept": "application/json"}
        if self.headers:
            request_headers.update({str(k): str(v) for k, v in self.headers.items()})
        request = Request(url, headers=request_headers, method="GET")
        raw = self._get(request)
        try:
            payload = json.loads(raw.decode("utf-8"))
        except (UnicodeDecodeError, json.JSONDecodeError) as exc:
            raise DataSourceError(
                "数据源响应不是有效 UTF-8 JSON", source=self.name, reason="BAD_RESPONSE"
            ) from exc

        rows = _walk_path(payload, self.rows_path)
        if rows is None and self.rows_path == "data.bars":
            rows = _walk_path(payload, "bars")
        if rows is None and isinstance(payload, list):
            rows = payload
        if not isinstance(rows, list):
            raise DataSourceError(
                f"响应缺少日线数组: {self.rows_path}", source=self.name, reason="BAD_RESPONSE"
            )
        if not rows:
            raise NoData("数据源返回空日线数组", details={"source": self.name, "symbol": normalized})

        metadata_as_of = _walk_path(payload, self.as_of_path)
        mapping = {
            "date": "date",
            "open": "open",
            "high": "high",
            "low": "low",
            "close": "close",
            "volume": "volume",
            "amount": "amount",
            "as_of": "as_of",
        }
        if self.field_map:
            mapping.update(dict(self.field_map))
        bars: list[Bar] = []
        for index, row in enumerate(rows):
            if not isinstance(row, Mapping):
                raise DataSourceError(
                    f"第 {index} 行不是对象", source=self.name, reason="BAD_RESPONSE"
                )
            try:
                def value(target: str, default: Any = None) -> Any:
                    return row.get(mapping[target], default)

                day = value("date")
                row_as_of = value("as_of") or metadata_as_of
                if row_as_of is None:
                    # 日线的数据时间可退化为交易日；绝不使用本机当前时间冒充来源时间。
                    row_as_of = f"{day}T00:00:00"
                bars.append(Bar(
                    symbol=normalized,
                    date=day,
                    open=value("open"),
                    high=value("high"),
                    low=value("low"),
                    close=value("close"),
                    volume=value("volume", 0),
                    amount=value("amount"),
                    adjustment=adjustment,
                    as_of=row_as_of,
                    source=self.name,
                    delayed=self.delayed,
                ))
            except Exception as exc:
                if isinstance(exc, DataSourceError):
                    raise
                raise DataSourceError(
                    f"第 {index} 行行情无效: {exc}", source=self.name, reason="BAD_RESPONSE"
                ) from exc

        selected = [
            bar for bar in bars
            if start_day <= parse_iso_date(bar.date) <= end_day
        ]
        if not selected:
            raise NoData(
                "响应中没有请求区间内的行情",
                details={"source": self.name, "symbol": normalized,
                         "start": start_text, "end": end_text},
            )
        try:
            return validate_bars(
                selected, symbol=normalized, start=start_text, end=end_text
            )
        except Exception as exc:
            raise DataSourceError(
                f"数据源日线排序/日期/重复值无效: {exc}",
                source=self.name,
                reason="BAD_RESPONSE",
            ) from exc

    def _get(self, request: Request) -> bytes:
        opener = self.opener
        if opener is None:
            from urllib.request import build_opener
            opener = build_opener()
            self.opener = opener
        try:
            response = opener.open(request, timeout=self.timeout)
            with response:
                headers = getattr(response, "headers", None)
                if headers is not None:
                    content_length = headers.get("Content-Length")
                    if content_length and int(content_length) > self.max_bytes:
                        raise DataSourceError(
                            "响应超过大小上限", source=self.name, reason="PAYLOAD_TOO_LARGE"
                        )
                body = response.read(self.max_bytes + RESPONSE_LIMIT_PROBE_BYTES)
        except DataSourceError:
            raise
        except HTTPError as exc:
            raise DataSourceError(
                f"数据源 HTTP {exc.code}",
                source=self.name,
                reason="HTTP_ERROR",
                details={"status": exc.code},
            ) from exc
        except (TimeoutError, URLError) as exc:
            reason = "TIMEOUT" if isinstance(exc, TimeoutError) else "ERROR"
            raise DataSourceError(
                f"数据源请求失败: {type(exc).__name__}", source=self.name, reason=reason
            ) from exc
        except OSError as exc:
            raise DataSourceError(
                f"数据源网络失败: {type(exc).__name__}", source=self.name, reason="ERROR"
            ) from exc
        if len(body) > self.max_bytes:
            raise DataSourceError(
                "响应超过大小上限", source=self.name, reason="PAYLOAD_TOO_LARGE"
            )
        return body
