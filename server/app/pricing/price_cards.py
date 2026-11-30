"""价格卡 schema、校验与注册表（纯标准库）。

价格卡是一条上游定价记录：某个 provider 的某个模型在某个版本下的
美元（默认）单价。引擎的一切成本/换算都从卡上读价，绝不硬编码价格。

价格字段（input_miss / input_hit / output，单位：美元/每百万 token）：
- flat 卡：单个数字，如 ``0.40``；
- 峰谷卡：``{"peak": x, "offpeak": y}``，如 DeepSeek-V4.1-Flash。
- input_hit 缺失时按 hit = miss 算（无单独缓存价的模型）。
- 无峰谷字段时按 flat 算。

峰谷时间规则（只对峰谷卡有意义）：
- ``peak_timezone``：窗口所在的时区名，如 ``"UTC"``（默认 ``"UTC"``）。
- ``peak_windows``：窗口列表，每项 ``{"weekdays": [0..4],
  "start": "01:00", "end": "04:00"}``，weekday 按 ``datetime.weekday()``
  （周一=0 … 周日=6）；窗口为左闭右开 ``[start, end)``，不支持跨午夜
  窗口（end 必须晚于 start，否则拒绝入库）。
- ``weekend_offpeak``：为 true 时周六、周日全天低谷（即使落在窗口内）。
- ``holidays``：日期列表 ``YYYY-MM-DD``（按卡声明时区的日期判定），
  当天全天低谷。中国节假日按此字段维护，须随官方放假安排更新。

版本化：
- 同一 ``(provider, model)`` 可有多张卡，以 ``effective_from`` 区分版本；
- 查卡时按请求时间取当时有效的版本（``effective_from <= 当天
  <= effective_to``，``effective_to`` 为空表示长期有效）；多张同时有效时
  取 ``effective_from`` 最晚的一张；
- 旧版本保留备查，不删除、不覆盖，供审计与历史请求重算使用。

校验规则（入库即拒绝，不留坏卡）：
- 必填字段缺失（provider / model / input_miss / output）拒绝入库；
- 价格必须 > 0（flat 数与 peak/offpeak 均为此限）；
- currency 不是 USD 时须给出 fx（1 美元 = ? 单位该货币，与 fx.py 的
  元/美元同口径；美元价 = 该货币价 / fx），否则拒绝；
- effective_to 早于 effective_from 拒绝；
- holidays 日期格式非法、peak_windows 格式非法拒绝入库。

查不到的模型抛 ``UnknownModelError``——绝不猜一个价。
"""

from __future__ import annotations

import json
from dataclasses import dataclass, field
from datetime import date, datetime
from pathlib import Path


class UnknownModelError(ValueError):
    """模型未定价：注册表里查不到该 (provider, model)，绝不猜价。"""


class InvalidPriceCardError(ValueError):
    """价格卡校验失败：缺字段、价格非法、日期非法等，拒绝入库。"""


# weekday 编号：datetime.weekday()，周一=0 … 周日=6。
WEEKEND_WEEKDAYS = frozenset((5, 6))


def _parse_date(value, field_name: str) -> date | None:
    if value is None or value == "":
        return None
    if isinstance(value, date) and not isinstance(value, datetime):
        return value
    if isinstance(value, datetime):
        return value.date()
    try:
        return date.fromisoformat(str(value))
    except ValueError as exc:
        raise InvalidPriceCardError(
            f"价格卡字段 {field_name} 日期格式非法（须 YYYY-MM-DD）：{value!r}"
        ) from exc


def _parse_hhmm(value, field_name: str) -> tuple[int, int]:
    """解析 "HH:MM" 为 (时, 分)，非法则拒绝入库。"""
    if not isinstance(value, str):
        raise InvalidPriceCardError(f"价格卡字段 {field_name} 须为 HH:MM 字符串：{value!r}")
    parts = value.split(":")
    if len(parts) != 2:
        raise InvalidPriceCardError(f"价格卡字段 {field_name} 须为 HH:MM 字符串：{value!r}")
    try:
        hour, minute = int(parts[0]), int(parts[1])
    except ValueError as exc:
        raise InvalidPriceCardError(f"价格卡字段 {field_name} 须为 HH:MM 字符串：{value!r}") from exc
    if not (0 <= hour <= 23 and 0 <= minute <= 59):
        raise InvalidPriceCardError(f"价格卡字段 {field_name} 时间超出范围：{value!r}")
    return hour, minute


def _validate_price(value, field_name: str) -> float | dict[str, float]:
    """校验单个价格字段：flat 数或 {"peak": x, "offpeak": y}，价格必须 > 0。"""
    if isinstance(value, bool):
        raise InvalidPriceCardError(f"价格卡字段 {field_name} 价格非法：{value!r}")
    if isinstance(value, (int, float)):
        if value <= 0:
            raise InvalidPriceCardError(f"价格卡字段 {field_name} 价格必须 > 0：{value!r}")
        return float(value)
    if isinstance(value, dict):
        if set(value) != {"peak", "offpeak"}:
            raise InvalidPriceCardError(
                f"价格卡字段 {field_name} 峰谷价须恰为 peak/offpeak 两键：{sorted(value)!r}"
            )
        out = {}
        for tier in ("peak", "offpeak"):
            price = value[tier]
            if isinstance(price, bool) or not isinstance(price, (int, float)) or price <= 0:
                raise InvalidPriceCardError(
                    f"价格卡字段 {field_name}.{tier} 价格必须 > 0：{price!r}"
                )
            out[tier] = float(price)
        return out
    raise InvalidPriceCardError(f"价格卡字段 {field_name} 价格非法：{value!r}")


@dataclass
class PriceCard:
    """一张价格卡。构造即校验：非法卡建不出来，注册表也拒绝入库。"""

    provider: str
    model: str
    input_miss: float | dict[str, float]
    output: float | dict[str, float]
    input_hit: float | dict[str, float] | None = None
    currency: str = "USD"
    unit: str = "per_million_tokens"
    peak_timezone: str = "UTC"
    peak_windows: list[dict] = field(default_factory=list)
    weekend_offpeak: bool = False
    holidays: list[str] = field(default_factory=list)
    effective_from: date | None = None
    effective_to: date | None = None
    source: str = ""
    version: str = ""
    fx: float | None = None  # currency 非 USD 时必填：1 美元 = ? 单位该货币（与 fx.py 同口径；美元价 = 该货币价 / fx）

    def __post_init__(self) -> None:
        if not self.provider or not isinstance(self.provider, str):
            raise InvalidPriceCardError("价格卡缺少必填字段：provider")
        if not self.model or not isinstance(self.model, str):
            raise InvalidPriceCardError("价格卡缺少必填字段：model")
        if self.input_miss is None:
            raise InvalidPriceCardError("价格卡缺少必填字段：input_miss")
        if self.output is None:
            raise InvalidPriceCardError("价格卡缺少必填字段：output")
        self.input_miss = _validate_price(self.input_miss, "input_miss")
        self.output = _validate_price(self.output, "output")
        # input_hit 缺失时按 hit = miss 算。
        if self.input_hit is None:
            self.input_hit = self.input_miss
        else:
            self.input_hit = _validate_price(self.input_hit, "input_hit")
        # 峰谷形态必须一致：三个方向要么全 flat、要么全峰谷。
        forms = {isinstance(v, dict) for v in (self.input_miss, self.input_hit, self.output)}
        if len(forms) != 1:
            raise InvalidPriceCardError(
                "价格卡 input_miss/input_hit/output 须同为 flat 或同为峰谷价"
            )
        if not self.currency or not isinstance(self.currency, str):
            raise InvalidPriceCardError("价格卡缺少必填字段：currency")
        self.currency = self.currency.upper()
        if self.currency != "USD":
            if self.fx is None or isinstance(self.fx, bool) or not isinstance(self.fx, (int, float)) or self.fx <= 0:
                raise InvalidPriceCardError(
                    f"价格卡 currency={self.currency} 非 USD 时须给出 fx（> 0），否则拒绝入库"
                )
            self.fx = float(self.fx)
        self.effective_from = _parse_date(self.effective_from, "effective_from")
        self.effective_to = _parse_date(self.effective_to, "effective_to")
        if (
            self.effective_from is not None
            and self.effective_to is not None
            and self.effective_to < self.effective_from
        ):
            raise InvalidPriceCardError(
                f"价格卡 effective_to（{self.effective_to}）早于 effective_from"
                f"（{self.effective_from}），拒绝入库"
            )
        # 峰谷窗口校验。
        parsed_windows = []
        for i, window in enumerate(self.peak_windows or []):
            if not isinstance(window, dict):
                raise InvalidPriceCardError(f"价格卡 peak_windows[{i}] 须为对象")
            weekdays = window.get("weekdays")
            if not isinstance(weekdays, list) or not weekdays or any(
                isinstance(d, bool) or not isinstance(d, int) or d not in range(7)
                for d in weekdays
            ):
                raise InvalidPriceCardError(
                    f"价格卡 peak_windows[{i}].weekdays 须为 0-6 的非空列表"
                )
            start = _parse_hhmm(window.get("start"), f"peak_windows[{i}].start")
            end = _parse_hhmm(window.get("end"), f"peak_windows[{i}].end")
            if end <= start:
                raise InvalidPriceCardError(
                    f"价格卡 peak_windows[{i}] 不支持跨午夜窗口："
                    f"end（{window.get('end')}）须晚于 start（{window.get('start')}）"
                )
            parsed_windows.append(
                {"weekdays": sorted(set(weekdays)), "start": window["start"], "end": window["end"]}
            )
        self.peak_windows = parsed_windows
        # 节假日校验：YYYY-MM-DD。
        parsed_holidays = []
        for raw in self.holidays or []:
            parsed_holidays.append(_parse_date(raw, "holidays").isoformat())
        self.holidays = parsed_holidays

    # -- 形态查询 ---------------------------------------------------------
    @property
    def has_peak_offpeak(self) -> bool:
        """是否有峰谷价（三个方向同为峰谷形态）。"""
        return isinstance(self.input_miss, dict)

    def price_for(self, direction: str, tier: str) -> float:
        """取某方向某档的价格。flat 卡忽略 tier，直接返回 flat 价。"""
        field_name = {"in_miss": "input_miss", "in_hit": "input_hit", "out": "output"}.get(direction)
        if field_name is None:
            raise ValueError(f"未知计价方向：{direction!r}（须为 in_miss/in_hit/out）")
        value = getattr(self, field_name)
        if isinstance(value, dict):
            if tier not in ("peak", "offpeak"):
                raise ValueError(f"峰谷卡的 tier 须为 peak/offpeak：{tier!r}")
            return value[tier]
        return value

    def reference_price(self, direction: str) -> float:
        """参考价：有峰谷时取峰时价，无峰谷时取 flat 价。

        换算率按参考价折算——这正是锚为最坏情形成本的原因，也是
        ``relay_credits.CREDIT_RATES`` 的推导口径。
        """
        return self.price_for(direction, "peak")

    def to_usd(self, amount_native: float) -> float:
        """该货币金额 → 美元。USD 卡原样返回；非 USD 卡除以 fx。

        fx 口径与 fx.py 一致：1 美元 = fx 单位该货币（如人民币卡 fx=7.00），
        故美元价 = 该货币价 / fx。fx.py 的 ``cny_to_usd`` 是同一换算。
        """
        if self.currency == "USD":
            return float(amount_native)
        return float(amount_native) / float(self.fx)  # type: ignore[arg-type]

    def price_usd_for(self, direction: str, tier: str) -> float:
        """取某方向某档的美元价。锚是美元口径，换算率与真实成本都按美元价算。"""
        return self.to_usd(self.price_for(direction, tier))

    def reference_price_usd(self, direction: str) -> float:
        """参考价的美元价：有峰谷时取峰时价，无峰谷时取 flat 价。"""
        return self.price_usd_for(direction, "peak")

    def rates(self) -> dict[str, int]:
        """本卡推导的换算率（1 积分 = 多少 token），见 engine.rates_for_card。"""
        from .engine import rates_for_card

        return rates_for_card(self)

    # -- 序列化 -----------------------------------------------------------
    def to_dict(self) -> dict:
        data = {
            "provider": self.provider,
            "model": self.model,
            "currency": self.currency,
            "unit": self.unit,
            "input_miss": self.input_miss,
            "input_hit": self.input_hit,
            "output": self.output,
            "peak_timezone": self.peak_timezone,
            "peak_windows": self.peak_windows,
            "weekend_offpeak": self.weekend_offpeak,
            "holidays": list(self.holidays),
            "effective_from": self.effective_from.isoformat() if self.effective_from else None,
            "effective_to": self.effective_to.isoformat() if self.effective_to else None,
            "source": self.source,
            "version": self.version,
        }
        if self.fx is not None:
            data["fx"] = self.fx
        return data

    @classmethod
    def from_dict(cls, data: dict) -> "PriceCard":
        """从 dict 建卡：缺必填字段即抛 InvalidPriceCardError，拒绝入库。"""
        if not isinstance(data, dict):
            raise InvalidPriceCardError("价格卡须为 JSON 对象")
        for required in ("provider", "model", "input_miss", "output"):
            if required not in data or data[required] is None or data[required] == "":
                raise InvalidPriceCardError(f"价格卡缺少必填字段：{required}")
        return cls(
            provider=data["provider"],
            model=data["model"],
            input_miss=data["input_miss"],
            output=data["output"],
            input_hit=data.get("input_hit"),
            currency=data.get("currency") or "USD",
            unit=data.get("unit") or "per_million_tokens",
            peak_timezone=data.get("peak_timezone") or "UTC",
            peak_windows=data.get("peak_windows") or [],
            weekend_offpeak=bool(data.get("weekend_offpeak", False)),
            holidays=data.get("holidays") or [],
            effective_from=data.get("effective_from"),
            effective_to=data.get("effective_to"),
            source=data.get("source") or "",
            version=data.get("version") or "",
            fx=data.get("fx"),
        )

    @classmethod
    def from_json_file(cls, path: str | Path) -> "PriceCard":
        with open(path, encoding="utf-8") as fh:
            return cls.from_dict(json.load(fh))


class PriceCardRegistry:
    """价格卡注册表：按 (provider, model) 查卡，版本化，旧版保留备查。

    - ``add(card)``：非法卡（构造时已校验失败）进不来；同 provider/model/
      同 effective_from 的重复版本拒绝入库（避免静默覆盖审计底稿）。
    - ``get(provider, model, at=None)``：按时间取当前版；``at`` 为
      datetime/date/None（None = 今天）。查不到抛 ``UnknownModelError``。
    - ``history(provider, model)``：该模型全部版本（按 effective_from 升序）。
    """

    def __init__(self) -> None:
        self._cards: dict[tuple[str, str], list[PriceCard]] = {}

    def add(self, card: PriceCard) -> PriceCard:
        if not isinstance(card, PriceCard):
            raise InvalidPriceCardError("注册表只接受 PriceCard 实例")
        key = (card.provider, card.model)
        versions = self._cards.setdefault(key, [])
        for existing in versions:
            if existing.effective_from == card.effective_from and existing.version == card.version:
                raise InvalidPriceCardError(
                    f"价格卡重复版本拒绝入库：{card.provider}/{card.model} "
                    f"version={card.version!r} effective_from={card.effective_from}"
                )
        versions.append(card)
        versions.sort(key=lambda c: (c.effective_from or date.min, c.version))
        return card

    def add_dict(self, data: dict) -> PriceCard:
        return self.add(PriceCard.from_dict(data))

    def add_json_file(self, path: str | Path) -> PriceCard:
        return self.add(PriceCard.from_json_file(path))

    def get(
        self, provider: str, model: str, at: datetime | date | None = None
    ) -> PriceCard:
        """按请求时间取卡。``at`` 为 None 时按今天取当前版。"""
        key = (provider, model)
        versions = self._cards.get(key)
        if not versions:
            raise UnknownModelError(f"模型未定价：{provider}/{model}")
        if at is None:
            target = date.today()
        elif isinstance(at, datetime):
            target = at.date()
        else:
            target = at
        applicable = [
            c
            for c in versions
            if (c.effective_from is None or c.effective_from <= target)
            and (c.effective_to is None or target <= c.effective_to)
        ]
        if not applicable:
            raise UnknownModelError(
                f"模型未定价：{provider}/{model} 在 {target.isoformat()} 无生效版本"
            )
        # 多张同时有效时取 effective_from 最晚的一张。
        return max(applicable, key=lambda c: (c.effective_from or date.min, c.version))

    def history(self, provider: str, model: str) -> list[PriceCard]:
        versions = self._cards.get((provider, model))
        if not versions:
            raise UnknownModelError(f"模型未定价：{provider}/{model}")
        return list(versions)

    def models(self) -> list[tuple[str, str]]:
        return sorted(self._cards)
