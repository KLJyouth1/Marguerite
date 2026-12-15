"""行情纯数据契约与快照指纹。

金额/数量在不同层使用不同精度：``Bar`` 用 Decimal 保留输入精度；回测与模拟盘
的对外金额可用 Decimal。本模块不读取网络、不依赖第三方包。

``source`` 必须是可追溯的来源标识；``as_of`` 是数据所代表的交易时点/日期或来源
给出的时间（ISO-8601 字符串），``fetched_at`` 是抓取时间，二者不得混用。
``adjustment`` 可取 ``none``/``qfq``/``hfq``，``delayed`` 为 True 表示延迟行情；
未知时不得宣称实时，适配器必须显式给出延迟口径。
"""

from __future__ import annotations

from dataclasses import asdict, dataclass, fields
from datetime import date, datetime
from decimal import Decimal, InvalidOperation
import hashlib
import json
import re
from typing import Any, Iterable, Mapping, Protocol, Sequence, runtime_checkable

from .errors import InvalidArgument, InvalidBar, InvalidDateRange, InvalidSymbol, NoData

ADJUSTMENTS = frozenset({"none", "qfq", "hfq"})
_SYMBOL_RE = re.compile(r"^[0-9A-Z][0-9A-Z.\-]{0,31}$")
_DATE_RE = re.compile(r"^\d{4}-\d{2}-\d{2}$")


def normalize_symbol(raw: str) -> str:
    """归一证券代码：去空白、大写；6 位数字默认推断 .SH/.SZ。

    推断仅是代码格式归一，不代表已确认该证券存在或上市地正确。
    """
    if not isinstance(raw, str):
        raise InvalidSymbol("symbol 必须是字符串")
    value = raw.strip().upper()
    if not value:
        raise InvalidSymbol("symbol 不能为空")
    if "." in value:
        code, suffix = value.split(".", 1)
        if suffix in {"SH", "SZ"} and len(code) == 6 and code.isdigit():
            value = f"{code}.{suffix}"
        elif suffix == "HK" and len(code) == 5 and code.isdigit():
            value = f"{code}.HK"
    elif len(value) == 6 and value.isdigit():
        value = f"{value}.{'SH' if value.startswith('6') else 'SZ'}"
    elif len(value) == 5 and value.isdigit():
        value = f"{value}.HK"
    if not _SYMBOL_RE.fullmatch(value):
        raise InvalidSymbol("symbol 仅允许字母、数字、点和连字符，长度 ≤32")
    return value


def parse_iso_date(value: str | date, field_name: str = "date") -> date:
    if isinstance(value, datetime):
        return value.date()
    if isinstance(value, date):
        return value
    if not isinstance(value, str) or not _DATE_RE.fullmatch(value.strip()):
        raise InvalidDateRange(f"{field_name} 必须为 YYYY-MM-DD")
    try:
        return date.fromisoformat(value.strip())
    except ValueError as exc:
        raise InvalidDateRange(f"{field_name} 不是有效日期") from exc


def _decimal(value: Any, field_name: str) -> Decimal:
    if isinstance(value, bool) or value is None:
        raise InvalidBar(f"{field_name} 必须是数值")
    try:
        result = Decimal(str(value))
    except (InvalidOperation, ValueError) as exc:
        raise InvalidBar(f"{field_name} 不是有效数值") from exc
    if not result.is_finite():
        raise InvalidBar(f"{field_name} 必须为有限数值")
    return result


def _as_of(value: Any) -> str:
    if not isinstance(value, str) or not value.strip():
        raise InvalidBar("as_of 必须是非空 ISO-8601 字符串")
    text = value.strip()
    try:
        datetime.fromisoformat(text.replace("Z", "+00:00"))
    except ValueError as exc:
        raise InvalidBar("as_of 必须是 ISO-8601 时间") from exc
    return text


@dataclass(frozen=True, slots=True)
class Bar:
    """一根日线。``date`` 为交易日，``as_of`` 为来源数据时间。"""

    symbol: str
    date: str
    open: Decimal
    high: Decimal
    low: Decimal
    close: Decimal
    volume: Decimal
    amount: Decimal | None
    adjustment: str
    as_of: str
    source: str
    delayed: bool = True

    def __post_init__(self) -> None:
        object.__setattr__(self, "symbol", normalize_symbol(self.symbol))
        parse_iso_date(self.date)
        for name in ("open", "high", "low", "close", "volume"):
            object.__setattr__(self, name, _decimal(getattr(self, name), name))
        if self.amount is not None:
            object.__setattr__(self, "amount", _decimal(self.amount, "amount"))
        if self.adjustment not in ADJUSTMENTS:
            raise InvalidBar(f"adjustment 必须是 {sorted(ADJUSTMENTS)} 之一")
        if not isinstance(self.source, str) or not self.source.strip():
            raise InvalidBar("source 不能为空")
        _as_of(self.as_of)
        if not isinstance(self.delayed, bool):
            raise InvalidBar("delayed 必须是 bool")
        o, h, l, c = self.open, self.high, self.low, self.close
        if min(o, h, l, c) <= 0:
            raise InvalidBar("OHLC 必须为正数")
        if self.volume < 0 or (self.amount is not None and self.amount < 0):
            raise InvalidBar("volume/amount 不得为负")
        if h < max(o, c) or l > min(o, c) or h < l:
            raise InvalidBar("OHLC 关系非法：high/low 必须包住 open/close")

    def to_dict(self) -> dict[str, Any]:
        result: dict[str, Any] = {}
        for item in fields(self):
            value = getattr(self, item.name)
            result[item.name] = str(value) if isinstance(value, Decimal) else value
        return result

    @classmethod
    def from_mapping(cls, row: Mapping[str, Any]) -> "Bar":
        allowed = {item.name for item in fields(cls)}
        missing = allowed - set(row)
        if missing:
            raise InvalidBar(f"Bar 缺少字段: {','.join(sorted(missing))}")
        return cls(**{name: row[name] for name in allowed})


@runtime_checkable
class MarketDataSource(Protocol):
    """可注入行情源；实现不得在无数据时造数。"""

    name: str

    def fetch_daily(
        self,
        symbol: str,
        start: str | date,
        end: str | date,
        *,
        adjustment: str = "qfq",
    ) -> list[Bar]:
        """返回日期升序、去重且位于闭区间 [start,end] 的日线；无数据抛 NoData。"""


def validate_bars(
    bars: Iterable[Bar],
    *,
    symbol: str | None = None,
    start: str | date | None = None,
    end: str | date | None = None,
) -> list[Bar]:
    """校验排序、日期边界、重复日期及证券一致性；返回新的升序列表。"""
    result = list(bars)
    expected_symbol = normalize_symbol(symbol) if symbol else None
    start_date = parse_iso_date(start) if start else None
    end_date = parse_iso_date(end) if end else None
    if start_date and end_date and start_date > end_date:
        raise InvalidDateRange("start 不得晚于 end")
    seen: set[str] = set()
    previous: date | None = None
    for bar in result:
        if not isinstance(bar, Bar):
            raise InvalidBar("bars 中只允许 Bar")
        day = parse_iso_date(bar.date)
        if expected_symbol and bar.symbol != expected_symbol:
            raise InvalidBar(f"证券不一致：期望 {expected_symbol}，得到 {bar.symbol}")
        if start_date and day < start_date:
            raise InvalidBar(f"{bar.date} 早于请求起点")
        if end_date and day > end_date:
            raise InvalidBar(f"{bar.date} 晚于请求终点")
        if bar.date in seen:
            raise InvalidBar(f"重复交易日 {bar.date}")
        if previous is not None and day <= previous:
            raise InvalidBar("bars 必须严格按交易日升序")
        seen.add(bar.date)
        previous = day
    return result


def snapshot_payload(bars: Sequence[Bar]) -> dict[str, Any]:
    """生成确定性的快照 payload（Decimal 已转字符串，不含抓取时间/随机值）。"""
    ordered = sorted(bars, key=lambda b: (b.symbol, b.date))
    return {
        "format": "marguerite.stock.bars.v1",
        "bars": [bar.to_dict() for bar in ordered],
    }


def snapshot_hash(bars: Sequence[Bar]) -> str:
    """固定数据快照 SHA-256；同一组 Bar 的输入顺序不影响结果。"""
    payload = json.dumps(
        snapshot_payload(bars), ensure_ascii=False, sort_keys=True, separators=(",", ":")
    ).encode("utf-8")
    return hashlib.sha256(payload).hexdigest()


def parameter_hash(params: Mapping[str, Any]) -> str:
    """规范化策略/费用参数并计算 SHA-256；只接受 JSON 可序列化值。"""
    try:
        encoded = json.dumps(
            dict(params), ensure_ascii=False, sort_keys=True, separators=(",", ":"), allow_nan=False
        ).encode("utf-8")
    except (TypeError, ValueError) as exc:
        raise InvalidArgument("参数必须是有限且 JSON 可序列化的数据") from exc
    return hashlib.sha256(encoded).hexdigest()


def filter_bars(
    bars: Iterable[Bar], start: str | date, end: str | date, *, symbol: str | None = None
) -> list[Bar]:
    """按闭区间过滤并校验；空结果抛 NoData，不生成替代行情。"""
    start_date = parse_iso_date(start)
    end_date = parse_iso_date(end)
    if start_date > end_date:
        raise InvalidDateRange("start 不得晚于 end")
    selected = [
        bar for bar in bars
        if start_date <= parse_iso_date(bar.date) <= end_date
        and (symbol is None or bar.symbol == normalize_symbol(symbol))
    ]
    if not selected:
        raise NoData("指定区间没有行情", details={"start": str(start_date), "end": str(end_date)})
    return validate_bars(selected, symbol=symbol, start=start, end=end)
