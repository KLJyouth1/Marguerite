"""通用计费算法引擎 — 独立自检（纯标准库，python3 可直接跑）。

用法（二选一）：
- ``python3 selfcheck.py``（在 server/app/pricing/ 目录下直接跑）
- ``python3 -m app.pricing.selfcheck``（在 server/ 目录下跑）

断言内容（回归算例逐项钉死，数字来自 pricing-calculator.py 实跑结果）：
1. 换算率：flash 8000/400000/2000；另三模型与 relay_credits.CREDIT_RATES
   对照（pro 1800/54000/600、qwen3.7-plus-sg 6000/30000/1500、
   qwen-max-intl 1500/7500/370）。
2. 40 元包：最坏情形成本 33.84 元 → 利润 6.16 元；期望情形成本 20.97 元
   → 利润 19.03 元；缓冲池每包 12.87 元。
3. 峰谷判定：UTC 工作日峰时窗口内/外、窗口边界、周末、节假日、北京时间换算。
4. 未知模型报错、缺字段卡拒绝入库、版本取卡（旧版保留备查）。
5. 整数扣费：最少 1 积分、失败请求 0 扣；flat 卡与 hit=miss 回退。
"""

from __future__ import annotations

import sys
from datetime import datetime, timezone
from pathlib import Path
from zoneinfo import ZoneInfo

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
from app.pricing.engine import (
    ANCHOR_USD_PER_CREDIT,
    buffer_pool_deposit,
    cost_for_usage,
    credits_for_usage,
    expected_cost_per_credit_cny,
    pack_economics,
    rates_for_card,
    repricing_review,
)
from app.pricing.fx import DEFAULT_FX
from app.pricing.price_cards import (
    InvalidPriceCardError,
    PriceCard,
    PriceCardRegistry,
    UnknownModelError,
)

HERE = Path(__file__).resolve().parent
FLASH_CARD_PATH = HERE / "cards" / "deepseek-flash-v1.json"

# 其余三模型参考价（计算器 PRICING 原样照抄，仅用于换算率对照自检）。
OTHER_MODEL_PRICES = {
    "deepseek-v4-pro": {
        "input_miss": {"peak": 1.32, "offpeak": 0.66},
        "input_hit": {"peak": 0.044, "offpeak": 0.022},
        "output": {"peak": 3.96, "offpeak": 1.98},
    },
    "qwen3.7-plus-sg": {"input_miss": 0.40, "input_hit": 0.08, "output": 1.60},
    "qwen-max-intl": {"input_miss": 1.60, "input_hit": 0.32, "output": 6.40},
}
# 换算率对照值：直接读运行时接线层 relay_credits.CREDIT_RATES
#（2026-11-30 闭环审计 C-B2：此前这里抄了一份字面值，表改了自检
# 也不会红，锁是假的。现在对照源就是扣费用的那张表本身）。
# 其余三模型参考价（计算器 PRICING 原样照抄）见 OTHER_MODEL_PRICES。
from app.relay_credits import CREDIT_RATES as EXPECTED_RATES

RESULTS: list[tuple[str, bool, str]] = []


def check(label: str, ok: bool, detail: str = "") -> None:
    RESULTS.append((label, ok, detail))
    print(f"  {'PASS' if ok else 'FAIL'}  {label}" + (f"（{detail}）" if detail else ""))


def utc(year: int, month: int, day: int, hour: int, minute: int = 0) -> datetime:
    return datetime(year, month, day, hour, minute, tzinfo=timezone.utc)


def main() -> int:
    print("=" * 72)
    print("通用计费算法引擎 — 独立自检")
    print("=" * 72)

    registry = PriceCardRegistry()
    flash = PriceCard.from_json_file(FLASH_CARD_PATH)
    registry.add(flash)

    # --- 1. 换算率：逐项对照 relay_credits.CREDIT_RATES ---
    print("\n【1】换算率对照（1 积分 = 多少 token）")
    for model, expected in EXPECTED_RATES.items():
        if model == "deepseek-flash":
            card = flash
        else:
            prices = OTHER_MODEL_PRICES[model]
            provider = "deepseek" if model.startswith("deepseek") else "qwen"
            card = PriceCard(provider=provider, model=model, **prices)
        got = rates_for_card(card)
        check(f"{model} 换算率", got == expected, f"得 {got}，期望 {expected}")
    # 绝对值锚点：flash 行必须逐字等于已定数字（防“表与卡一起改错、
    # 对照仍通过”的共同漂移；包经济性算例另有 33.84/6.16 等锁）。
    check("flash 换算率绝对值 8000/400000/2000",
          EXPECTED_RATES["deepseek-flash"] == {"in_miss": 8000, "in_hit": 400000, "out": 2000},
          f"得 {EXPECTED_RATES['deepseek-flash']}")

    # --- 2. 回归算例：40 元包 ---
    print("\n【2】40 元 / 2000 积分包回归算例")
    anchor_cny = ANCHOR_USD_PER_CREDIT * DEFAULT_FX
    worst = pack_economics(anchor_cny)
    check("最坏情形总成本 33.84 元", worst.total_cost_cny == 33.84, f"得 {worst.total_cost_cny}")
    check("最坏情形利润 6.16 元", worst.profit_cny == 6.16, f"得 {worst.profit_cny}")
    check("最坏情形上游成本 33.60 元", worst.upstream_cny == 33.60, f"得 {worst.upstream_cny}")
    expected_cpc = expected_cost_per_credit_cny(flash)
    expected = pack_economics(expected_cpc)
    check("期望情形总成本 20.97 元", expected.total_cost_cny == 20.97, f"得 {expected.total_cost_cny}")
    check("期望情形利润 19.03 元", expected.profit_cny == 19.03, f"得 {expected.profit_cny}")
    check(
        "缓冲池每包 12.87 元",
        buffer_pool_deposit(expected_cpc) == 12.87,
        f"得 {buffer_pool_deposit(expected_cpc)}",
    )

    # --- 3. 峰谷判定 ---
    print("\n【3】峰谷判定（卡时区 UTC；2026-12-01 是周二）")
    peak_cost = cost_for_usage(flash, input_miss_tokens=1500, input_hit_tokens=0, output_tokens=800, at=utc(2026, 12, 1, 2, 0))
    check("工作日 02:00 UTC 为峰时", peak_cost.tier == "peak", f"tier={peak_cost.tier}")
    check("chat 画像峰时成本 0.00141 美元", peak_cost.cost == 0.00141, f"得 {peak_cost.cost}")
    off_cost = cost_for_usage(flash, input_miss_tokens=1500, input_hit_tokens=0, output_tokens=800, at=utc(2026, 12, 1, 5, 0))
    check("工作日 05:00 UTC 为低谷", off_cost.tier == "offpeak", f"tier={off_cost.tier}")
    check("chat 画像低谷成本 0.000705 美元", off_cost.cost == 0.000705, f"得 {off_cost.cost}")
    check(
        "工作日 07:00 UTC 为峰时（第二窗口）",
        cost_for_usage(flash, input_miss_tokens=1, input_hit_tokens=0, output_tokens=0, at=utc(2026, 12, 1, 7, 0)).tier == "peak",
    )
    check(
        "窗口边界 04:00 UTC 为低谷（左闭右开）",
        cost_for_usage(flash, input_miss_tokens=1, input_hit_tokens=0, output_tokens=0, at=utc(2026, 12, 1, 4, 0)).tier == "offpeak",
    )
    check(
        "窗口边界 10:00 UTC 为低谷",
        cost_for_usage(flash, input_miss_tokens=1, input_hit_tokens=0, output_tokens=0, at=utc(2026, 12, 1, 10, 0)).tier == "offpeak",
    )
    check(
        "周六 02:00 UTC 为低谷",
        cost_for_usage(flash, input_miss_tokens=1, input_hit_tokens=0, output_tokens=0, at=utc(2026, 12, 5, 2, 0)).tier == "offpeak",
    )
    check(
        "周日 02:00 UTC 为低谷",
        cost_for_usage(flash, input_miss_tokens=1, input_hit_tokens=0, output_tokens=0, at=utc(2026, 12, 6, 2, 0)).tier == "offpeak",
    )
    check(
        "节假日 2026-10-01（周四）02:00 UTC 为低谷",
        cost_for_usage(flash, input_miss_tokens=1, input_hit_tokens=0, output_tokens=0, at=utc(2026, 10, 1, 2, 0)).tier == "offpeak",
    )
    beijing_peak = datetime(2026, 12, 1, 9, 30, tzinfo=ZoneInfo("Asia/Shanghai"))
    check(
        "北京时间 09:30（= 01:30 UTC）为峰时",
        cost_for_usage(flash, input_miss_tokens=1, input_hit_tokens=0, output_tokens=0, at=beijing_peak).tier == "peak",
    )

    # --- 4. 未知模型、非法卡、版本取卡 ---
    print("\n【4】未知模型 / 非法卡 / 版本取卡")
    try:
        registry.get("deepseek", "no-such-model")
        check("未知模型抛 UnknownModelError", False, "未抛错")
    except UnknownModelError:
        check("未知模型抛 UnknownModelError", True)
    try:
        PriceCard.from_dict({"provider": "deepseek", "model": "x", "input_miss": 0.30})
        check("缺 output 字段拒绝入库", False, "未抛错")
    except InvalidPriceCardError:
        check("缺 output 字段拒绝入库", True)
    try:
        PriceCard(provider="deepseek", model="x", input_miss=0.0, output=1.20)
        check("价格 0 拒绝入库", False, "未抛错")
    except InvalidPriceCardError:
        check("价格 0 拒绝入库", True)
    try:
        PriceCard(provider="acme", model="x", input_miss=0.30, output=1.20, currency="EUR")
        check("非 USD 无 fx 拒绝入库", False, "未抛错")
    except InvalidPriceCardError:
        check("非 USD 无 fx 拒绝入库", True)
    try:
        PriceCard(
            provider="deepseek", model="x", input_miss=0.30, output=1.20,
            effective_from="2026-12-10", effective_to="2026-12-01",
        )
        check("effective_to 早于 effective_from 拒绝入库", False, "未抛错")
    except InvalidPriceCardError:
        check("effective_to 早于 effective_from 拒绝入库", True)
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
    got_v1 = registry.get("deepseek", "deepseek-flash", at=datetime(2026, 12, 15))
    got_v2 = registry.get("deepseek", "deepseek-flash", at=datetime(2027, 2, 1))
    check("2026-12-15 取到 v1", got_v1.version == "v1", f"得 {got_v1.version}")
    check("2027-02-01 取到 v2", got_v2.version == "v2", f"得 {got_v2.version}")
    check("旧版本保留备查（history 2 版）", len(registry.history("deepseek", "deepseek-flash")) == 2)

    # --- 5. 扣费、flat 卡、hit=miss 回退、重定价复核 ---
    print("\n【5】扣费 / flat 卡 / hit=miss 回退 / 重定价复核")
    check("chat 画像扣 1 积分", credits_for_usage(flash, input_miss_tokens=1500, input_hit_tokens=0, output_tokens=800) == 1)
    check("coding 画像扣 3 积分", credits_for_usage(flash, input_miss_tokens=8000, input_hit_tokens=0, output_tokens=3000) == 3)
    check("bigcode 画像扣 9 积分", credits_for_usage(flash, input_miss_tokens=25000, input_hit_tokens=25000, output_tokens=10000) == 9)
    check(
        "极小用量最少扣 1 积分",
        credits_for_usage(flash, input_miss_tokens=1, input_hit_tokens=0, output_tokens=0) == 1,
    )
    check(
        "失败请求 0 扣",
        credits_for_usage(flash, input_miss_tokens=8000, input_hit_tokens=0, output_tokens=3000, failed=True) == 0,
    )
    flat = PriceCard(provider="qwen", model="qwen3.7-plus-sg", input_miss=0.40, output=1.60)
    check("flat 卡无 input_hit 时 hit=miss", flat.input_hit == flat.input_miss)
    flat_cost = cost_for_usage(flat, input_miss_tokens=1000, input_hit_tokens=0, output_tokens=1000, at=utc(2026, 12, 1, 2, 0))
    check("flat 卡 tier 为 flat", flat_cost.tier == "flat", f"tier={flat_cost.tier}")
    check("flat 卡成本按 flat 价", flat_cost.cost == 0.002, f"得 {flat_cost.cost}")
    base = repricing_review(flash, fx=7.00, upstream_rise=0.0)
    check("基准复核不触发", base.needs_review is False, f"reasons={base.reasons}")
    check("基准最坏利润 6.16 元", base.worst_profit_cny == 6.16, f"得 {base.worst_profit_cny}")
    check("基准期望利润 19.03 元", base.expected_profit_cny == 19.03, f"得 {base.expected_profit_cny}")
    rise = repricing_review(flash, fx=7.00, upstream_rise=0.20)
    check("上游涨价 +20% 触发复核", rise.needs_review is True, f"reasons={rise.reasons}")
    fx_high = repricing_review(flash, fx=7.50, upstream_rise=0.0)
    check("汇率 7.50 触发复核", fx_high.needs_review is True, f"reasons={fx_high.reasons}")

    # -- 非 USD 卡：fx 口径与 fx.py 一致（1 美元 = fx 单位该货币）------
    cny = PriceCard(provider="deepseek", model="deepseek-flash-cny",
                    input_miss={"peak": 2.10, "offpeak": 1.05},
                    input_hit={"peak": 0.042, "offpeak": 0.021},
                    output={"peak": 8.40, "offpeak": 4.20},
                    currency="CNY", fx=7.00, peak_timezone="UTC",
                    peak_windows=[{"weekdays": [0, 1, 2, 3, 4], "start": "01:00", "end": "04:00"},
                                  {"weekdays": [0, 1, 2, 3, 4], "start": "06:00", "end": "10:00"}],
                    weekend_offpeak=True, holidays=["2026-10-01"])
    check("人民币卡 to_usd", cny.to_usd(7.00) == 1.0, f"得 {cny.to_usd(7.00)}")
    check("人民币卡美元参考价", cny.reference_price_usd("out") == 1.20, f"得 {cny.reference_price_usd('out')}")
    check("人民币卡换算率与闪卡一致", rates_for_card(cny) == rates_for_card(flash),
          f"得 {rates_for_card(cny)}")
    check("人民币卡扣分与闪卡一致",
          credits_for_usage(cny, input_miss_tokens=8000, input_hit_tokens=0, output_tokens=2000) == 2,
          "扣分不一致")

    print("\n" + "=" * 72)
    failed = [r for r in RESULTS if not r[1]]
    print(f"自检：{len(RESULTS) - len(failed)}/{len(RESULTS)} 通过" + ("，全部通过" if not failed else f"，{len(failed)} 项失败"))
    return 0 if not failed else 1


if __name__ == "__main__":
    raise SystemExit(main())
