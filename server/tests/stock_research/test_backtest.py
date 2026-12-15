from __future__ import annotations

from decimal import Decimal

import pytest

from app.stock_research.backtest import VisibleBars, run_sma_backtest
from app.stock_research.contracts import Bar, parameter_hash, snapshot_hash
from app.stock_research.errors import LookaheadDetected
from app.stock_research.indicators import max_drawdown, sma, total_return


def _fifth_bar() -> Bar:
    return Bar(
        symbol="600000.SH", date="2026-01-09", open="10", high="10.4", low="9.8",
        close="10", volume="10000", amount="101000", adjustment="qfq",
        as_of="2026-01-09T00:00:00+08:00", source="synthetic-fixed-v1", delayed=True,
    )


def test_sma_return_and_drawdown_hand_calculation() -> None:
    assert sma([1, 2, 3, 4], 2) == [None, Decimal("1.5"), Decimal("2.5"), Decimal("3.5")]
    assert total_return(1000, 850) == Decimal("-0.15")
    assert max_drawdown([1000, 1200, 900, 1100]) == Decimal("0.25")


def test_t_plus_one_backtest_exact_costs_benchmark_and_hashes(bars) -> None:
    data = [*bars, _fifth_bar()]
    result = run_sma_backtest(
        data,
        short_window=1,
        long_window=2,
        initial_capital="1000",
        commission_bps=10,
        slippage_bps=100,
        lot_size=1,
    )

    # t=2 (2026-01-07) 收盘出现买入信号，t=3 (01-08) 开盘 11.50 成交：
    # 买价 11.615；含费单价 11.626615，1000 元可买 86 股。
    # 86 股成交额 998.89，费 0.99889，成本 999.88889，现金余额 0.11111。
    # t=3 的卖出信号在 t=4 (01-09) 开盘 10.00 成交，卖价 9.90：
    # 86 股成交额 851.40，费 0.8514，净收入 850.5486；期末现金 850.65971。
    assert len(result["trades"]) == 2
    buy, sell = result["trades"]
    assert buy["side"] == "buy"
    assert buy["signal_date"] == "2026-01-07"
    assert buy["execution_date"] == "2026-01-08"
    assert buy["fill_price"] == "11.615"
    assert buy["quantity"] == 86
    assert buy["gross"] == "998.89"
    assert buy["fee"] == "0.99889"
    assert buy["cash_after"] == "0.11111"
    assert sell["signal_date"] == "2026-01-08"
    assert sell["execution_date"] == "2026-01-09"
    assert sell["fill_price"] == "9.9"
    assert sell["gross"] == "851.4"
    assert sell["fee"] == "0.8514"
    assert sell["cost_basis_released"] == "999.88889"
    assert sell["realized_pnl"] == "-149.34029"
    assert result["final_equity"] == "850.65971"
    assert result["cash"] == "850.65971"
    assert result["position_qty"] == 0
    assert result["realized_pnl"] == "-149.34029"
    assert result["total_fees"] == "1.85029"
    assert result["total_slippage_cost"] == "18.49"
    assert result["total_return"] == "-0.14934029"
    # 01-07 尚未执行买入，权益仍为 1000；01-08 开盘买入后收盘权益 946.11111。
    # 最大回撤来自最终清仓后的 850.65971，相对此前峰值 1000。
    assert result["equity_curve"][2]["equity"] == "1000"
    assert result["equity_curve"][3]["equity"] == "946.11111"
    peak = Decimal("1000")
    trough = Decimal("850.65971")
    assert Decimal(result["max_drawdown"]) == Decimal("1") - trough / peak
    assert result["equity_curve"][-1]["equity"] == "850.65971"

    # 基准：1000 → 900 → 1150 → 1100 → 1000；峰值 1150，谷值 1000。
    assert result["benchmark"]["return"] == "0"
    assert Decimal(result["benchmark"]["max_drawdown"]) == Decimal("3") / Decimal("23")
    assert result["benchmark"]["costs_included"] is False
    assert result["excess_return_simple"] == "-0.14934029"

    assert result["snapshot_hash"] == snapshot_hash(data)
    assert result["parameter_hash"] == parameter_hash(result["parameters"])
    assert result["data"]["sources"] == ["synthetic-fixed-v1"]
    assert result["data"]["synthetic"] is True
    assert result["data"]["adjustment"] == "qfq"
    assert result["data"]["delayed"] is True
    assert result["risk_disclosure"]
    assert "不构成投资建议" in result["risk_disclosure"]
    assert result["execution"]["final_bar_liquidation"] is False

    changed_params = run_sma_backtest(
        data, short_window=1, long_window=3, initial_capital="1000"
    )
    assert changed_params["parameter_hash"] != result["parameter_hash"]


def test_signal_cannot_read_future_bar(bars) -> None:
    visible = VisibleBars(bars, 0)
    assert len(visible) == 1
    with pytest.raises(LookaheadDetected):
        visible[1]
    with pytest.raises(LookaheadDetected):
        visible[-2]

    def future_signal(prefix, params):
        prefix[len(prefix)]  # 试图读 t+1
        return 0

    with pytest.raises(LookaheadDetected):
        run_sma_backtest(bars, signal_fn=future_signal) if False else _run_custom(bars, future_signal)


def _run_custom(bars, fn):
    from app.stock_research.backtest import run_backtest
    return run_backtest(bars, signal_fn=fn, strategy_name="future_probe")


def test_future_bar_mutation_cannot_change_prior_signal_dates(bars) -> None:
    """对照组：同一前缀下信号日期只到当日；修改最后一根不改变此前已记录信号。"""
    data = [*bars, _fifth_bar()]
    first = run_sma_backtest(data, short_window=1, long_window=2, initial_capital="1000")
    mutated_last = Bar.from_mapping({
        **data[-1].to_dict(), "close": "20", "high": "20.4", "low": "9.8",
    })
    changed = run_sma_backtest(
        [*data[:-1], mutated_last], short_window=1, long_window=2, initial_capital="1000"
    )
    assert [row["date"] for row in first["signals"][:-1]] == [
        row["date"] for row in changed["signals"][:-1]
    ]
    assert first["trades"][0]["signal_date"] == changed["trades"][0]["signal_date"]
    assert first["trades"][0]["execution_date"] == changed["trades"][0]["execution_date"]
