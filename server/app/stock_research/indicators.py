"""只基于输入序列的指标函数；不读取未来数据。

``sma`` 前 ``window-1`` 个值为 None。``max_drawdown`` 返回非负回撤比例，
例如 0.25 表示从历史峰值下跌 25%；空曲线/非正值拒绝计算。
"""

from __future__ import annotations

from decimal import Decimal
from typing import Iterable, Sequence

from .contracts import Bar
from .errors import InvalidArgument


def sma(values: Sequence[Decimal | str | float | int], window: int) -> list[Decimal | None]:
    if window <= 0:
        raise InvalidArgument("window 必须为正整数")
    result: list[Decimal | None] = []
    running = Decimal("0")
    for index, raw in enumerate(values):
        value = Decimal(str(raw))
        running += value
        if index >= window:
            running -= Decimal(str(values[index - window]))
        if index + 1 >= window:
            result.append(running / Decimal(window))
        else:
            result.append(None)
    return result


def sma_bars(bars: Sequence[Bar], window: int, field: str = "close") -> list[Decimal | None]:
    if field not in {"open", "high", "low", "close"}:
        raise InvalidArgument("field 必须是 open/high/low/close")
    return sma([getattr(bar, field) for bar in bars], window)


def total_return(initial_value: Decimal | str | int, final_value: Decimal | str | int) -> Decimal:
    initial = Decimal(str(initial_value))
    final = Decimal(str(final_value))
    if initial <= 0:
        raise InvalidArgument("initial_value 必须为正")
    return final / initial - Decimal("1")


def max_drawdown(equity_curve: Iterable[Decimal | str | float | int]) -> Decimal:
    values = [Decimal(str(value)) for value in equity_curve]
    if not values:
        raise InvalidArgument("权益曲线不能为空")
    peak = values[0]
    worst = Decimal("0")
    for value in values:
        if value <= 0:
            raise InvalidArgument("权益值必须为正，才能计算回撤")
        if value > peak:
            peak = value
        drawdown = Decimal("1") - value / peak
        if drawdown > worst:
            worst = drawdown
    return worst


def daily_returns(equity_curve: Sequence[Decimal]) -> list[Decimal]:
    returns: list[Decimal] = []
    for previous, current in zip(equity_curve, equity_curve[1:]):
        if previous <= 0:
            raise InvalidArgument("权益值必须为正")
        returns.append(current / previous - Decimal("1"))
    return returns
