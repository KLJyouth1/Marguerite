"""通用计费算法引擎 pytest（纯标准库被测代码）。

覆盖：回归算例、峰谷与时区、节假日、flat 卡、hit=miss 回退、未知模型、
版本化、缓冲池与重定价触发、整数扣费与最少 1 积分、失败请求 0 扣。

跑法（在 server/ 目录下）：``python3 -m pytest tests/test_pricing_engine.py -q``
回归数字来自 pricing-calculator.py 实跑结果，一个不许改。
"""

from __future__ import annotations

import sys
from datetime import datetime, timezone
from pathlib import Path

import pytest
from zoneinfo import ZoneInfo

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from app.pricing.engine import (  # noqa: E402
    ANCHOR_USD_PER_CREDIT,
    buffer_pool_deposit,
    cost_for_usage,
    credits_for_usage,
    expected_cost_per_credit_cny,
    pack_economics,
    rates_for_card,
    repricing_review,
    tokens_per_credit,
    worst_cost_per_credit_cny,
)
from app.pricing.fx import DEFAULT_FX, FxConfig, cny_to_usd, usd_to_cny  # noqa: E402
from app.pricing.price_cards import (  # noqa: E402
    InvalidPriceCardError,
    PriceCard,
    PriceCardRegistry,
    UnknownModelError,
)

CARDS_DIR = Path(__file__).resolve().parents[1] / "app" / "pricing" / "cards"


def utc(year, month, day, hour, minute=0):
    return datetime(year, month, day, hour, minute, tzinfo=timezone.utc)


@pytest.fixture(scope="module")
def flash():
    return PriceCard.from_json_file(CARDS_DIR / "deepseek-flash-v1.json")


@pytest.fixture(scope="module")
def registry(flash):
    reg = PriceCardRegistry()
    reg.add(flash)
    return reg


@pytest.fixture(scope="module")
def flat_qwen():
    # qwen3.7-plus-sg：flat 卡（计算器 PRICING 原样照抄，无峰谷价）。
    return PriceCard(provider="qwen", model="qwen3.7-plus-sg",
                     input_miss=0.40, input_hit=0.08, output=1.60)


# ── 回归：换算率 ──────────────────────────────────────────────────────
@pytest.mark.parametrize("model,prices,expected", [
    ("deepseek-flash", None, {"in_miss": 8000, "in_hit": 400000, "out": 2000}),
    ("deepseek-v4-pro", {"input_miss": {"peak": 1.32, "offpeak": 0.66},
                          "input_hit": {"peak": 0.044, "offpeak": 0.022},
                          "output": {"peak": 3.96, "offpeak": 1.98}},
     {"in_miss": 1800, "in_hit": 54000, "out": 600}),
    ("qwen3.7-plus-sg", {"input_miss": 0.40, "input_hit": 0.08, "output": 1.60},
     {"in_miss": 6000, "in_hit": 30000, "out": 1500}),
    ("qwen-max-intl", {"input_miss": 1.60, "input_hit": 0.32, "output": 6.40},
     {"in_miss": 1500, "in_hit": 7500, "out": 370}),
])
def test_rates_match_relay_credit_rates(flash, model, prices, expected):
    """由价格卡推导的换算率与 relay_credits.CREDIT_RATES 逐项一致。"""
    if prices is None:
        card = flash
    else:
        provider = "deepseek" if model.startswith("deepseek") else "qwen"
        card = PriceCard(provider=provider, model=model, **prices)
    assert rates_for_card(card) == expected


def test_tokens_per_credit_floor_sig():
    # 0.0024/0.006*1e6 = 400000（先 round 消浮点误差再向下取整）。
    assert tokens_per_credit(0.30) == 8000
    assert tokens_per_credit(0.006) == 400000
    assert tokens_per_credit(1.20) == 2000
    assert tokens_per_credit(6.40) == 370  # 375 向下取整到 2 位有效数字


# ── 回归：40 元包 ─────────────────────────────────────────────────────
def test_pack_worst_case(flash):
    """最坏情形（100% 峰时）：成本 33.84 元 → 利润 6.16 元。"""
    worst = pack_economics(ANCHOR_USD_PER_CREDIT * DEFAULT_FX)
    assert worst.upstream_cny == 33.60
    assert worst.payment_fee_cny == 0.24
    assert worst.total_cost_cny == 33.84
    assert worst.profit_cny == 6.16


def test_pack_expected_case(flash):
    """期望情形（混合 coding 40%/chat 25%/office 20%/video 15%，峰时 60%）：
    成本 20.97 元 → 利润 19.03 元。"""
    expected = pack_economics(expected_cost_per_credit_cny(flash))
    assert expected.total_cost_cny == 20.97
    assert expected.profit_cny == 19.03


def test_buffer_pool_deposit(flash):
    """缓冲池每包 12.87 元。"""
    assert buffer_pool_deposit(expected_cost_per_credit_cny(flash)) == 12.87
    # 期望成本 ≥ 锚成本时不透支缓冲池。
    assert buffer_pool_deposit(0.02) == 0.0


def test_worst_cost_is_anchor():
    assert worst_cost_per_credit_cny(7.00) == 0.0168


# ── 峰谷与时区、节假日 ────────────────────────────────────────────────
@pytest.mark.parametrize("at,expected_tier", [
    (utc(2026, 12, 1, 1, 0), "peak"),     # 周二 01:00，窗口起点（含）
    (utc(2026, 12, 1, 2, 0), "peak"),     # 第一窗口内
    (utc(2026, 12, 1, 3, 59), "peak"),
    (utc(2026, 12, 1, 4, 0), "offpeak"),  # 窗口终点（左闭右开）
    (utc(2026, 12, 1, 5, 0), "offpeak"),  # 两窗口之间
    (utc(2026, 12, 1, 6, 0), "peak"),     # 第二窗口起点
    (utc(2026, 12, 1, 9, 59), "peak"),
    (utc(2026, 12, 1, 10, 0), "offpeak"),  # 第二窗口终点
    (utc(2026, 12, 1, 12, 0), "offpeak"),
    (utc(2026, 12, 5, 2, 0), "offpeak"),  # 周六窗口内仍低谷
    (utc(2026, 12, 6, 2, 0), "offpeak"),  # 周日窗口内仍低谷
    (utc(2026, 10, 1, 2, 0), "offpeak"),  # 节假日（周四）窗口内仍低谷
    (utc(2026, 10, 2, 2, 0), "peak"),     # 非节假日周五窗口内为峰时
])
def test_tier_windows_weekend_holiday(flash, at, expected_tier):
    result = cost_for_usage(flash, input_miss_tokens=1, input_hit_tokens=0,
                            output_tokens=0, at=at)
    assert result.tier == expected_tier


def test_tier_beijing_time(flash):
    # 北京时间 09:30 = UTC 01:30，落在峰时窗口内；时间戳先换算到卡时区。
    beijing = datetime(2026, 12, 1, 9, 30, tzinfo=ZoneInfo("Asia/Shanghai"))
    assert cost_for_usage(flash, input_miss_tokens=1, input_hit_tokens=0,
                          output_tokens=0, at=beijing).tier == "peak"
    # 北京时间 13:00 = UTC 05:00，两窗口之间，为低谷。
    beijing_off = datetime(2026, 12, 1, 13, 0, tzinfo=ZoneInfo("Asia/Shanghai"))
    assert cost_for_usage(flash, input_miss_tokens=1, input_hit_tokens=0,
                          output_tokens=0, at=beijing_off).tier == "offpeak"


def test_cost_values_peak_offpeak(flash):
    # chat 画像：峰时 0.00141 美元，低谷 0.000705 美元（正好一半）。
    peak = cost_for_usage(flash, input_miss_tokens=1500, input_hit_tokens=0,
                          output_tokens=800, at=utc(2026, 12, 1, 2, 0))
    off = cost_for_usage(flash, input_miss_tokens=1500, input_hit_tokens=0,
                         output_tokens=800, at=utc(2026, 12, 1, 5, 0))
    assert peak.cost == 0.00141 and peak.tier == "peak"
    assert off.cost == 0.000705 and off.tier == "offpeak"
    assert peak.currency == "USD"


def test_cost_rounds_to_6dp(flash):
    result = cost_for_usage(flash, input_miss_tokens=1, input_hit_tokens=1,
                            output_tokens=1, at=utc(2026, 12, 1, 2, 0))
    assert result.cost == round(result.cost, 6)


# ── flat 卡与 hit=miss 回退 ───────────────────────────────────────────
def test_flat_card(flat_qwen):
    assert flat_qwen.has_peak_offpeak is False
    result = cost_for_usage(flat_qwen, input_miss_tokens=1000, input_hit_tokens=0,
                            output_tokens=1000, at=utc(2026, 12, 1, 2, 0))
    assert result.tier == "flat"
    assert result.cost == 0.002  # (1000*0.40 + 1000*1.60)/1e6
    # flat 卡峰谷成本相同，期望成本退化为单一成本。
    assert expected_cost_per_credit_cny(flat_qwen) == pytest.approx(
        expected_cost_per_credit_cny(flat_qwen, peak_share=1.0), rel=1e-9)


def test_input_hit_missing_falls_back_to_miss():
    card = PriceCard(provider="qwen", model="qwen-max-intl",
                     input_miss=1.60, output=6.40)
    assert card.input_hit == card.input_miss == 1.60
    assert rates_for_card(card)["in_hit"] == rates_for_card(card)["in_miss"] == 1500


# ── 扣费：整数、最少 1 积分、失败 0 扣 ────────────────────────────────
@pytest.mark.parametrize("profile,miss,hit,out,expected", [
    ("chat", 1500, 0, 800, 1),
    ("coding", 8000, 0, 3000, 3),
    ("video", 2000, 0, 1000, 1),
    ("office", 30000, 0, 5000, 7),
    ("bigcode", 25000, 25000, 10000, 9),
])
def test_credits_for_task_profiles(flash, profile, miss, hit, out, expected):
    assert credits_for_usage(flash, input_miss_tokens=miss, input_hit_tokens=hit,
                             output_tokens=out) == expected


def test_credits_minimum_one_and_failed_zero(flash):
    assert credits_for_usage(flash, input_miss_tokens=1, input_hit_tokens=0,
                             output_tokens=0) == 1
    assert credits_for_usage(flash, input_miss_tokens=0, input_hit_tokens=0,
                             output_tokens=0) == 1
    assert credits_for_usage(flash, input_miss_tokens=8000, input_hit_tokens=0,
                             output_tokens=3000, failed=True) == 0


def test_credits_unknown_model_raises(registry):
    with pytest.raises(UnknownModelError):
        registry.get("deepseek", "no-such-model")


# ── 校验：非法卡拒绝入库 ──────────────────────────────────────────────
@pytest.mark.parametrize("data", [
    {"provider": "deepseek", "model": "x", "input_miss": 0.30},  # 缺 output
    {"provider": "deepseek", "model": "x", "output": 1.20},  # 缺 input_miss
    {"model": "x", "input_miss": 0.30, "output": 1.20},  # 缺 provider
    {"provider": "deepseek", "model": "x", "input_miss": 0.0, "output": 1.20},  # 价格 0
    {"provider": "deepseek", "model": "x", "input_miss": -0.30, "output": 1.20},  # 价格 < 0
    {"provider": "deepseek", "model": "x", "input_miss": {"peak": 0.30}, "output": 1.20},  # 峰谷缺键
    {"provider": "deepseek", "model": "x", "input_miss": 0.30, "output": 1.20,
     "effective_from": "2026-12-10", "effective_to": "2026-12-01"},  # 日期倒挂
    {"provider": "acme", "model": "x", "input_miss": 0.30, "output": 1.20,
     "currency": "EUR"},  # 非 USD 无 fx
    {"provider": "deepseek", "model": "x", "input_miss": 0.30, "output": 1.20,
     "peak_windows": [{"weekdays": [0], "start": "22:00", "end": "02:00"}]},  # 跨午夜窗口
    {"provider": "deepseek", "model": "x", "input_miss": 0.30, "output": 1.20,
     "holidays": ["2026-13-01"]},  # 非法日期
])
def test_invalid_card_rejected(data):
    with pytest.raises(InvalidPriceCardError):
        PriceCard.from_dict(data)


def test_non_usd_card_with_fx_ok():
    card = PriceCard(provider="acme", model="x", input_miss=0.30, output=1.20,
                     currency="EUR", fx=1.08)
    assert card.fx == 1.08


def test_duplicate_version_rejected(registry, flash):
    with pytest.raises(InvalidPriceCardError):
        registry.add(PriceCard.from_json_file(CARDS_DIR / "deepseek-flash-v1.json"))


def test_card_roundtrip_serialization(flash):
    restored = PriceCard.from_dict(flash.to_dict())
    assert restored.to_dict() == flash.to_dict()
    assert restored.version == "v1"
    assert restored.source == "https://api-docs.deepseek.com/quick_start/pricing/"
    assert restored.effective_from.isoformat() == "2026-11-30"


# ── 版本化 ────────────────────────────────────────────────────────────
def test_versioned_lookup(registry):
    v2 = PriceCard(
        provider="deepseek", model="deepseek-flash",
        input_miss={"peak": 0.33, "offpeak": 0.165},
        input_hit={"peak": 0.0066, "offpeak": 0.0033},
        output={"peak": 1.32, "offpeak": 0.66},
        peak_timezone="UTC",
        peak_windows=[{"weekdays": [0, 1, 2, 3, 4], "start": "01:00", "end": "04:00"}],
        weekend_offpeak=True, holidays=["2026-01-01"],
        effective_from="2027-01-01", source="假设的 v2 价目", version="v2",
    )
    registry.add(v2)
    assert registry.get("deepseek", "deepseek-flash", at=datetime(2026, 12, 15)).version == "v1"
    assert registry.get("deepseek", "deepseek-flash", at=datetime(2027, 2, 1)).version == "v2"
    # 旧版本保留备查，历史请求按请求时间取卡。
    assert [c.version for c in registry.history("deepseek", "deepseek-flash")] == ["v1", "v2"]
    # v1 生效前无可用版本：绝不猜价。
    with pytest.raises(UnknownModelError):
        registry.get("deepseek", "deepseek-flash", at=datetime(2026, 11, 1))


# ── 缓冲池与重定价触发 ────────────────────────────────────────────────
def test_repricing_review_baseline_ok(flash):
    review = repricing_review(flash, fx=7.00, upstream_rise=0.0)
    assert review.needs_review is False
    assert review.reasons == []
    assert review.worst_profit_cny == 6.16
    assert review.expected_profit_cny == 19.03


@pytest.mark.parametrize("fx,rise,trigger", [
    (7.00, 0.0, False),    # 基准：最坏利润 6.16 元，不触发
    (7.00, 0.10, True),    # 上游涨价 +10%：最坏利润 2.80 元 < 5，触发
    (7.00, 0.11, True),    # 上游涨价 >10%，触发
    (7.00, 0.20, True),    # 上游涨价 +20%：最坏利润跌至 -0.56 元
    (7.30, 0.0, True),     # 汇率 7.30：最坏利润 4.72 元 < 5，触发
    (7.50, 0.0, True),     # 汇率 > 7.30，触发
])
def test_repricing_review_triggers(flash, fx, rise, trigger):
    assert repricing_review(flash, fx=fx, upstream_rise=rise).needs_review is trigger


def test_repricing_review_reasons_name_the_trigger(flash):
    # 各触发条件在原因里具名（涨价/汇率/最坏利润），便于人工复核定位。
    rise = repricing_review(flash, fx=7.00, upstream_rise=0.11)
    assert any("涨价" in r for r in rise.reasons)
    fx_high = repricing_review(flash, fx=7.50, upstream_rise=0.0)
    assert any("汇率" in r for r in fx_high.reasons)
    assert any("最坏情形" in r for r in fx_high.reasons)


def test_repricing_review_rise_eats_worst_profit(flash):
    # 计算器敏感性：+10% 最坏利润 2.80 元，+20% 最坏利润 -0.56 元。
    assert repricing_review(flash, fx=7.00, upstream_rise=0.10).worst_profit_cny == 2.80
    assert repricing_review(flash, fx=7.00, upstream_rise=0.20).worst_profit_cny == -0.56


# ── 汇率 ──────────────────────────────────────────────────────────────
def test_fx_conversion():
    assert usd_to_cny(0.0024, 7.00) == pytest.approx(0.0168)
    assert cny_to_usd(0.0168, 7.00) == pytest.approx(0.0024)
    cfg = FxConfig(rate=7.00, source="定价口径默认值；来源待定，非实时汇率")
    assert cfg.usd_to_cny(1.0) == 7.00
    with pytest.raises(ValueError):
        FxConfig(rate=0)


# ── 非 USD 卡：fx 口径统一 ──────────────────────────────────────────
def test_non_usd_card_fx_convention(flash):
    """人民币卡（价格 ×7，fx=7.00）与美元闪卡换算率、成本、扣分完全一致。

    fx 口径与 fx.py 一致：1 美元 = fx 单位该货币，美元价 = 该货币价 / fx。
    """
    cny = PriceCard(
        provider="deepseek", model="deepseek-flash-cny",
        input_miss={"peak": 2.10, "offpeak": 1.05},
        input_hit={"peak": 0.042, "offpeak": 0.021},
        output={"peak": 8.40, "offpeak": 4.20},
        currency="CNY", fx=7.00,
        peak_timezone="UTC",
        peak_windows=[{"weekdays": [0, 1, 2, 3, 4], "start": "01:00", "end": "04:00"},
                      {"weekdays": [0, 1, 2, 3, 4], "start": "06:00", "end": "10:00"}],
        weekend_offpeak=True, holidays=["2026-10-01"],
    )
    assert cny.to_usd(7.00) == pytest.approx(1.0)
    assert cny.price_usd_for("in_miss", "peak") == pytest.approx(0.30)
    assert cny.reference_price_usd("out") == pytest.approx(1.20)
    assert rates_for_card(cny) == rates_for_card(flash)
    assert credits_for_usage(cny, input_miss_tokens=8000, input_hit_tokens=0, output_tokens=2000) == 2
    assert credits_for_usage(flash, input_miss_tokens=8000, input_hit_tokens=0, output_tokens=2000) == 2
    assert expected_cost_per_credit_cny(cny) == pytest.approx(expected_cost_per_credit_cny(flash))
    native = cost_for_usage(cny, input_miss_tokens=1000, input_hit_tokens=0, output_tokens=1000,
                            at=utc(2026, 12, 1, 2, 0))
    assert native.currency == "CNY"
    assert cny.to_usd(native.cost) == pytest.approx(0.0015)


def test_non_usd_card_requires_fx():
    """非 USD 卡无 fx 拒绝入库；USD 卡无 fx 正常入库。"""
    with pytest.raises(InvalidPriceCardError):
        PriceCard(provider="acme", model="x", input_miss=2.10, output=8.40, currency="CNY")
    ok = PriceCard(provider="acme", model="x", input_miss=0.30, output=1.20, currency="USD")
    assert ok.currency == "USD" and ok.fx is None
