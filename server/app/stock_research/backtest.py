"""无未来函数的单标的 SMA 择时回测（可复算、纯标准库 Decimal）。

时序与成交约定（v1）：
1. 第 t 根 bar 收盘后，策略只能看到 ``bars[0:t+1]``；
2. 第 t 根产生的目标仓位只在第 t+1 根 bar 的开盘价执行；
3. 买入价 = next_open * (1 + slippage_bps/10000)，卖出价 = next_open * (1 - slippage_bps/10000)；
4. 手续费 = 成交额 * commission_bps/10000，买卖均收；不做中间分币舍入，输出完整 Decimal；
5. 全仓买入/清仓卖出，数量为 lot_size 的整数倍；现金不足时向下取整，最小为 0；
6. 每日权益 = cash + position_qty * close，不假设按收盘价平仓；末根未成交信号只审计、不成交；
7. 基准默认使用同一标的的收盘价买入持有：equity = initial * close/first_close，
   不计基准成本；如传入 benchmark_bars，其日期必须与标的逐日对齐。

这是单标的、只做多的研究模型，不覆盖停牌、涨跌停、流动性冲击、分红税、融资融券、
多标的资金分配和实盘成交不确定性。历史/合成结果不代表未来收益，不构成投资建议。

复用参考：t 信号/t+1 开盘思路只读参考本机旧 ``stock-agent`` 项目的
``backend/engine/backtest.py``；未复制其 pandas 路径，也未沿用其
“末根按收盘价强平”的隐含成交假设。
"""

from __future__ import annotations

from collections.abc import Callable, Sequence
from decimal import Decimal
from typing import Any, Mapping

from .contracts import Bar, parameter_hash, snapshot_hash, validate_bars
from .errors import BacktestInsufficientData, InvalidArgument, LookaheadDetected
from .indicators import max_drawdown, sma
from .contracts import parse_iso_date

RISK_DISCLOSURE = (
    "仅为历史固定数据上的规则研究/模拟，不构成投资建议，不承诺收益。"
    "模型未覆盖停牌、涨跌停、流动性冲击、税费差异与实盘滑点不确定性；"
    "合成夹具不是真实行情，真实数据需另行核验来源、许可、复权与延迟口径。"
)

Number = Decimal | str | int

DEFAULT_INITIAL_CAPITAL = Decimal("100000")
MIN_INITIAL_CAPITAL = Decimal("0.01")
DEFAULT_MAX_BARS = 2000
MAX_BPS = 10_000
BPS_DENOMINATOR = Decimal("10000")
DELAYED_BAR_COUNT_INCREMENT = 1


class VisibleBars(Sequence[Bar]):
    """传给信号函数的截至 t 的只读前缀；访问 t 之后的下标立即报错。

    这是一道边界护栏，不是沙箱：若策略故意通过闭包读取外部完整列表，Python 无法
    阻止。自定义策略应只使用本对象；测试可用修改未来 bar 的对照运行检测这类闭包泄漏。
    """

    __slots__ = ("_bars", "_end")

    def __init__(self, bars: Sequence[Bar], end: int) -> None:
        if end < 0 or end >= len(bars):
            raise LookaheadDetected("可见区间下标非法")
        self._bars = bars
        self._end = end

    def __len__(self) -> int:
        return self._end + 1

    def __iter__(self):
        # 显式迭代到可见末尾即停止；不能依赖 Sequence 的“越界直到 IndexError”，
        # 因为本对象把任何越界（包括末尾探测）都视为未来函数并立即报错。
        for position in range(self._end + 1):
            yield self._bars[position]

    def __getitem__(self, index: int | slice) -> Any:
        if isinstance(index, slice):
            start, stop, step = index.indices(len(self))
            return [self._bars[i] for i in range(start, stop, step)]
        if index < 0:
            index += len(self)
        if index < 0 or index > self._end:
            raise LookaheadDetected(f"信号试图访问不可见的未来 bar 下标 {index}")
        return self._bars[index]


SignalFn = Callable[[VisibleBars, Mapping[str, Any]], int]


def _decimal(value: Number, name: str, *, minimum: Decimal | None = None) -> Decimal:
    if isinstance(value, bool):
        raise InvalidArgument(f"{name} 必须是数值")
    result = Decimal(str(value))
    if not result.is_finite():
        raise InvalidArgument(f"{name} 必须为有限数值")
    if minimum is not None and result < minimum:
        raise InvalidArgument(f"{name} 必须 >= {minimum}")
    return result


def _decimal_text(value: Decimal | int | str) -> str:
    text = format(Decimal(str(value)), "f")
    if "." in text:
        text = text.rstrip("0").rstrip(".")
    return "0" if text in ("", "-0") else text


def _pct_bps(value: int | str, name: str, maximum: int = MAX_BPS) -> int:
    if isinstance(value, bool):
        raise InvalidArgument(f"{name} 必须是整数 bps")
    try:
        result = int(value)
    except (TypeError, ValueError) as exc:
        raise InvalidArgument(f"{name} 必须是整数 bps") from exc
    if str(value).strip() not in {str(result), f"{result}.0"}:
        raise InvalidArgument(f"{name} 必须是整数 bps")
    if not 0 <= result <= maximum:
        raise InvalidArgument(f"{name} 必须在 [0,{maximum}] bps 内")
    return result


def sma_target(visible: VisibleBars, params: Mapping[str, Any]) -> int:
    """快线上穿/位于慢线上方时目标仓位=1，否则=0；预热期为 0。"""
    short_window = int(params["short_window"])
    long_window = int(params["long_window"])
    closes = [bar.close for bar in visible]
    if len(closes) < long_window:
        return 0
    fast = sma(closes, short_window)[-1]
    slow = sma(closes, long_window)[-1]
    if fast is None or slow is None:
        return 0
    return 1 if fast >= slow else 0


def _prepare_bars(bars: Sequence[Bar]) -> list[Bar]:
    if not bars:
        raise BacktestInsufficientData("回测至少需要一根 bar")
    first = bars[0]
    ordered = validate_bars(bars, symbol=first.symbol)
    adjustments = {bar.adjustment for bar in ordered}
    if len(adjustments) != 1:
        raise InvalidArgument("同一轮回测的 bars 必须使用同一复权口径")
    return ordered


def _benchmark_curve(bars: Sequence[Bar], initial: Decimal, benchmark: Sequence[Bar] | None) -> tuple[list[Bar], list[Decimal], str | None]:
    if benchmark is None:
        benchmark_bars = list(bars)
        benchmark_hash = None
    else:
        benchmark_bars = list(benchmark)
        if len(benchmark_bars) != len(bars):
            raise InvalidArgument("benchmark_bars 必须与标的 bars 等长且逐日对齐")
        for expected, actual in zip(bars, benchmark_bars):
            if expected.date != actual.date:
                raise InvalidArgument("benchmark_bars 必须与标的 bars 逐日对齐")
        validate_bars(benchmark_bars, symbol=benchmark_bars[0].symbol)
        benchmark_hash = snapshot_hash(benchmark_bars)
    first_close = benchmark_bars[0].close
    curve = [initial * bar.close / first_close for bar in benchmark_bars]
    return benchmark_bars, curve, benchmark_hash


def run_backtest(
    bars: Sequence[Bar],
    *,
    initial_capital: Number = DEFAULT_INITIAL_CAPITAL,
    commission_bps: int = 0,
    slippage_bps: int = 0,
    lot_size: int = 1,
    signal_fn: SignalFn = sma_target,
    strategy_name: str = "custom_prefix_signal_v1",
    strategy_params: Mapping[str, Any] | None = None,
    benchmark_bars: Sequence[Bar] | None = None,
    max_bars: int = DEFAULT_MAX_BARS,
) -> dict[str, Any]:
    """运行只做多、全仓进出的 T+1 开盘回测。

    公开参数：``initial_capital``（元）、``commission_bps``、``slippage_bps``、
    ``lot_size``（正整数股）、``signal_fn(visible, params) -> 0|1``、
    ``strategy_params``（进入参数哈希）、可选等长 ``benchmark_bars``。
    返回 JSON 友好 dict：Decimal 均转为十进制字符串；包含 ``parameter_hash``、
    ``snapshot_hash``、``equity_curve``、``trades``、``signals``、``benchmark``、
    ``max_drawdown``、``total_return``、费用/滑点和 ``risk_disclosure``。
    """
    ordered = _prepare_bars(bars)
    if len(ordered) > max_bars:
        raise InvalidArgument(f"单次回测最多 {max_bars} 根 bar")
    initial = _decimal(initial_capital, "initial_capital", minimum=MIN_INITIAL_CAPITAL)
    commission = Decimal(_pct_bps(commission_bps, "commission_bps")) / BPS_DENOMINATOR
    slippage = Decimal(_pct_bps(slippage_bps, "slippage_bps")) / BPS_DENOMINATOR
    if isinstance(lot_size, bool) or not isinstance(lot_size, int) or lot_size <= 0:
        raise InvalidArgument("lot_size 必须为正整数")
    if not callable(signal_fn):
        raise InvalidArgument("signal_fn 必须可调用")
    if not isinstance(strategy_name, str) or not strategy_name.strip():
        raise InvalidArgument("strategy_name 不能为空")
    extra_params = dict(strategy_params or {})
    params = {
        "strategy": strategy_name,
        "initial_capital": str(initial),
        "commission_bps": commission_bps,
        "slippage_bps": slippage_bps,
        "lot_size": lot_size,
        "execution": "signal_at_t_close_next_open",
        "intermediate_rounding": "none",
        **extra_params,
    }
    p_hash = parameter_hash(params)
    data_hash = snapshot_hash(ordered)
    benchmark, benchmark_equity, benchmark_hash = _benchmark_curve(
        ordered, initial, benchmark_bars
    )

    cash = initial
    quantity = 0
    cost_basis = Decimal("0")
    realized_pnl = Decimal("0")
    total_fees = Decimal("0")
    total_slippage = Decimal("0")
    trades: list[dict[str, Any]] = []
    signals: list[dict[str, Any]] = []
    equity_rows: list[dict[str, Any]] = []
    pending_target = 0

    for index, bar in enumerate(ordered):
        # 先执行上一根 bar 的信号；index=0 没有可执行信号。
        if index > 0:
            previous = ordered[index - 1]
            if pending_target == 1 and quantity == 0:
                fill_price = bar.open * (Decimal("1") + slippage)
                unit_budget = fill_price * (Decimal("1") + commission)
                raw_qty = int(cash / unit_budget) if unit_budget > 0 else 0
                buy_qty = (raw_qty // lot_size) * lot_size
                if buy_qty > 0:
                    gross = fill_price * buy_qty
                    fee = gross * commission
                    debit = gross + fee
                    if debit > cash:  # 防御 Decimal 取整边界。
                        buy_qty -= lot_size
                        if buy_qty <= 0:
                            buy_qty = 0
                        else:
                            gross = fill_price * buy_qty
                            fee = gross * commission
                            debit = gross + fee
                if buy_qty > 0:
                    cash -= debit
                    quantity = buy_qty
                    cost_basis = debit
                    total_fees += fee
                    slip_cost = (fill_price - bar.open) * buy_qty
                    total_slippage += slip_cost
                    trades.append({
                        "side": "buy",
                        "signal_date": previous.date,
                        "execution_date": bar.date,
                        "requested_open": _decimal_text(bar.open),
                        "fill_price": _decimal_text(fill_price),
                        "quantity": buy_qty,
                        "gross": _decimal_text(gross),
                        "fee": _decimal_text(fee),
                        "slippage_cost": _decimal_text(slip_cost),
                        "cash_after": _decimal_text(cash),
                        "realized_pnl": "0",
                    })
            elif pending_target == 0 and quantity > 0:
                fill_price = bar.open * (Decimal("1") - slippage)
                gross = fill_price * quantity
                fee = gross * commission
                proceeds = gross - fee
                slip_cost = (bar.open - fill_price) * quantity
                realized = proceeds - cost_basis
                cash += proceeds
                realized_pnl += realized
                total_fees += fee
                total_slippage += slip_cost
                trades.append({
                    "side": "sell",
                    "signal_date": previous.date,
                    "execution_date": bar.date,
                    "requested_open": _decimal_text(bar.open),
                    "fill_price": _decimal_text(fill_price),
                    "quantity": quantity,
                    "gross": _decimal_text(gross),
                    "fee": _decimal_text(fee),
                    "slippage_cost": _decimal_text(slip_cost),
                    "cash_after": _decimal_text(cash),
                    "cost_basis_released": _decimal_text(cost_basis),
                    "realized_pnl": _decimal_text(realized),
                })
                quantity = 0
                cost_basis = Decimal("0")

        visible = VisibleBars(ordered, index)
        target = int(signal_fn(visible, params))
        if target not in (0, 1):
            raise InvalidArgument("signal_fn 必须返回 0 或 1")
        pending_target = target
        signals.append({
            "date": bar.date,
            "data_through": bar.date,
            "target_position": target,
            "next_open_date": ordered[index + 1].date if index + 1 < len(ordered) else None,
        })
        equity = cash + quantity * bar.close
        if equity <= 0:
            raise InvalidArgument("权益必须为正；输入价格/资金导致非正权益")
        equity_rows.append({
            "date": bar.date,
            "cash": _decimal_text(cash),
            "position_qty": quantity,
            "close": _decimal_text(bar.close),
            "equity": _decimal_text(equity),
            "benchmark_equity": _decimal_text(benchmark_equity[index]),
        })

    final_equity = Decimal(equity_rows[-1]["equity"])
    strategy_equity = [Decimal(row["equity"]) for row in equity_rows]
    dd = max_drawdown(strategy_equity)
    benchmark_dd = max_drawdown(benchmark_equity)
    total_return_value = final_equity / initial - Decimal("1")
    benchmark_return = benchmark_equity[-1] / initial - Decimal("1")
    closed_trades = sum(1 for trade in trades if trade["side"] == "sell")
    sources = sorted({bar.source for bar in ordered})
    as_of_values = sorted({bar.as_of for bar in ordered})
    return {
        "symbol": ordered[0].symbol,
        "strategy": strategy_name,
        "parameters": params,
        "parameter_hash": p_hash,
        "snapshot_hash": data_hash,
        "benchmark_snapshot_hash": benchmark_hash,
        "data": {
            "start": ordered[0].date,
            "end": ordered[-1].date,
            "bar_count": len(ordered),
            "sources": sources,
            "as_of": as_of_values,
            "adjustment": ordered[0].adjustment,
            "delayed": any(bar.delayed for bar in ordered),
            "delayed_bar_count": sum(
                DELAYED_BAR_COUNT_INCREMENT for bar in ordered if bar.delayed
            ),
            "synthetic": any("synthetic" in bar.source.lower() for bar in ordered),
        },
        "execution": {
            "signal": "at_t_close_using_bars_0_through_t",
            "fill": "next_bar_open_plus_minus_slippage",
            "final_bar_liquidation": False,
            "lot_size": lot_size,
            "commission_bps": commission_bps,
            "slippage_bps": slippage_bps,
        },
        "initial_capital": _decimal_text(initial),
        "final_equity": _decimal_text(final_equity),
        "cash": _decimal_text(cash),
        "position_qty": quantity,
        "realized_pnl": _decimal_text(realized_pnl),
        "total_return": _decimal_text(total_return_value),
        "max_drawdown": _decimal_text(dd),
        "benchmark": {
            "symbol": benchmark[0].symbol,
            "return": _decimal_text(benchmark_return),
            "max_drawdown": _decimal_text(benchmark_dd),
            "costs_included": False,
            "alignment": "same_dates_as_strategy",
        },
        "excess_return_simple": _decimal_text(total_return_value - benchmark_return),
        "total_fees": _decimal_text(total_fees),
        "total_slippage_cost": _decimal_text(total_slippage),
        "trade_count": len(trades),
        "closed_trade_count": closed_trades,
        "trades": trades,
        "signals": signals,
        "equity_curve": equity_rows,
        "risk_disclosure": RISK_DISCLOSURE,
        "limitations": [
            "single_symbol_long_only",
            "no_volume_participation_or_limit_up_down",
            "no_intermediate_money_rounding",
            "open_position_not_forced_liquidated_at_end",
        ],
    }


def run_sma_backtest(
    bars: Sequence[Bar],
    *,
    short_window: int = 1,
    long_window: int = 20,
    initial_capital: Number = DEFAULT_INITIAL_CAPITAL,
    commission_bps: int = 0,
    slippage_bps: int = 0,
    lot_size: int = 1,
    benchmark_bars: Sequence[Bar] | None = None,
    max_bars: int = DEFAULT_MAX_BARS,
) -> dict[str, Any]:
    """SMA 便捷入口；参数名写入哈希，short_window 必须小于 long_window。"""
    if short_window <= 0 or long_window <= 0 or short_window >= long_window:
        raise InvalidArgument("SMA 窗口必须为正且 short_window < long_window")
    return run_backtest(
        bars,
        initial_capital=initial_capital,
        commission_bps=commission_bps,
        slippage_bps=slippage_bps,
        lot_size=lot_size,
        signal_fn=sma_target,
        strategy_name="sma_cross_v1",
        strategy_params={"short_window": short_window, "long_window": long_window},
        benchmark_bars=benchmark_bars,
        max_bars=max_bars,
    )
