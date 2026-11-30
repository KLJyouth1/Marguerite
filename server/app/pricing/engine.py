"""通用计费算法引擎：成本、换算、包经济性、缓冲池、重定价复核。

纯标准库。所有已定数字照抄定价口径，一个不许改：
- 锚：1 积分 = 0.0024 美元上游成本；积分面值 0.02 元（40 元/2000 积分）；
  成本上限 0.0175 元/积分；支付通道费率 0.6%；汇率默认 7.00 元/美元；
  期望峰时占比 0.60；宽限 −50 积分。
- 扣费公式：``credits = max(1, ceil(in_miss/R_in_miss + in_hit/R_in_hit
  + out/R_out))``；失败请求 0 扣。
- 换算率 R = floor_sig(anchor / 参考价 × 1e6)，向下取整到 2 位有效数字；
  参考价 = 有峰谷时取峰时价、无峰谷时取 flat 价（与计算器一致）。

与 ``relay_credits.py`` 的对照（本引擎不改它）：
- ``rates_for_card(flash 卡)`` == ``relay_credits.CREDIT_RATES`` 的四行
  （逐项对照见 selfcheck 与测试）。
- ``credits_for_usage`` 与 ``relay_credits.credits_for_usage`` 同公式；
  区别只在入参形态：本引擎接已拆分的 (in_miss, in_hit, out)，
  relay 层接 (prompt_tokens, completion_tokens, cached_tokens)，
  拆分口径见 ``relay_credits.split_usage``。
"""

from __future__ import annotations

import math
from dataclasses import dataclass, field
from datetime import datetime, timezone
from zoneinfo import ZoneInfo, ZoneInfoNotFoundError

from .fx import DEFAULT_FX, FX_REVIEW_THRESHOLD
from .price_cards import PriceCard

# ── 已定口径（见计算器 pricing-calculator.py；数字不许改）──────────────
ANCHOR_USD_PER_CREDIT = 0.0024  # 锚：1 积分 = 0.0024 美元上游成本
CREDIT_FACE_CNY = 0.02  # 积分面值：40 元 / 2000 积分
COST_CEILING_PER_CREDIT_CNY = 0.0175  # 成本上限：35 元 / 2000 积分
PROFIT_FLOOR_PER_CREDIT_CNY = CREDIT_FACE_CNY - COST_CEILING_PER_CREDIT_CNY  # 0.0025
PROFIT_FLOOR_PER_PACK_CNY = 5.00  # 每包利润下限 5 元
PACK_PRICE_CNY = 40.0
PACK_CREDITS = 2000
PAYMENT_FEE_RATE = 0.006  # 支付通道费率（微信/支付宝约 0.6%）
PEAK_SHARE = 0.60  # 期望情形：按成本计，峰时请求占比
UPSTREAM_RISE_REVIEW_THRESHOLD = 0.10  # 上游涨价 > 10% 触发重定价复核
CREDIT_OVERDRAFT_LIMIT = 50  # 宽限：预检放行额度 50 积分（余额 − 预估 ≥ −50 即可开工；余额下限仍为 0，余额永不为负；欠账上限 500 只在 mt_deferred_debts 执行）。本常量在本引擎内未被使用（宽限判定在 relay_credits.decide_precheck），仅作口径锚点，值不许改。
REPRICING_NOTICE_MIN_DAYS = 7  # 换算率调整须提前 7 天公告（与 relay_credits 一致）

# 典型任务画像与任务混合（计算器 TASK_PROFILES / TASK_CREDIT_SHARE 原样照抄）。
TASK_PROFILES = {
    "chat": {"in": 1500, "hit_ratio": 0.0, "out": 800},
    "coding": {"in": 8000, "hit_ratio": 0.0, "out": 3000},
    "video": {"in": 2000, "hit_ratio": 0.0, "out": 1000},
    "office": {"in": 30000, "hit_ratio": 0.0, "out": 5000},
    "bigcode": {"in": 50000, "hit_ratio": 0.5, "out": 10000},
}
TASK_CREDIT_SHARE = {"coding": 0.40, "chat": 0.25, "office": 0.20, "video": 0.15}

# 期望成本计算按 tier 直接取价（见 expected_cost_per_credit_cny），不依赖取样时刻。


# ── 换算率 ────────────────────────────────────────────────────────────
def floor_sig(x: float, sig: int = 2) -> int:
    """向下取整到 sig 位有效数字（保守：用户每积分拿到的 token 只少不多）。

    与计算器 ``floor_sig`` 逐行一致。
    """
    if x <= 0:
        return 0
    order = 10 ** (math.floor(math.log10(x)) - sig + 1)
    return int(math.floor(x / order) * order)


def tokens_per_credit(price_usd_per_m: float) -> int:
    """1 积分 = 多少 token（按锚折算，再向下取整到 2 位有效数字）。

    与计算器 ``tokens_per_credit`` 一致：先 round(..., 6) 消浮点误差
    （如 0.0024/0.006 应为 400000 而非 399999.99），再 floor_sig。
    """
    exact = ANCHOR_USD_PER_CREDIT / price_usd_per_m * 1_000_000
    exact = round(exact, 6)
    return floor_sig(exact)


def rates_for_card(card: PriceCard) -> dict[str, int]:
    """某卡每方向 1 积分 = 多少 token（按参考价折算）。

    参考价 = 有峰谷时取峰时价、无峰谷时取 flat 价。由此推导的换算率
    应与 ``relay_credits.CREDIT_RATES`` 对应行一致（见自检对照）。
    """
    return {
        "in_miss": tokens_per_credit(card.reference_price_usd("in_miss")),
        "in_hit": tokens_per_credit(card.reference_price_usd("in_hit")),
        "out": tokens_per_credit(card.reference_price_usd("out")),
    }


# ── 峰谷判定 ──────────────────────────────────────────────────────────
def tier_at(card: PriceCard, at: datetime | None) -> str:
    """按卡的时间规则判定 ``at`` 时刻是峰时（"peak"）还是低谷（"offpeak"）。

    - 无峰谷的卡：返回 "flat"，直接用 flat 价。
    - 时间戳先换算到卡声明的时区（``peak_timezone``，默认 UTC）；
      naive 时间戳按 UTC 理解。
    - ``weekend_offpeak`` 为 true 时周六、周日全天低谷；
    - 当天日期（卡声明时区）在 ``holidays`` 里时全天低谷；
    - 否则看是否落在某条峰时窗口内（左闭右开，weekday 须在列）；
    - 有峰谷价却未声明任何窗口时，保守按峰时算（不把未知时间算便宜）。
    """
    if not card.has_peak_offpeak:
        return "flat"
    if at is None:
        at = datetime.now(timezone.utc)
    if at.tzinfo is None:
        at = at.replace(tzinfo=timezone.utc)
    try:
        tz = ZoneInfo(card.peak_timezone or "UTC")
    except (ZoneInfoNotFoundError, ValueError) as exc:
        raise ValueError(f"价格卡时区名非法：{card.peak_timezone!r}") from exc
    local = at.astimezone(tz)
    if card.weekend_offpeak and local.weekday() >= 5:
        return "offpeak"
    if local.date().isoformat() in set(card.holidays):
        return "offpeak"
    if not card.peak_windows:
        return "peak"
    hhmm = (local.hour, local.minute)
    for window in card.peak_windows:
        if local.weekday() not in window["weekdays"]:
            continue
        start = tuple(int(p) for p in window["start"].split(":"))
        end = tuple(int(p) for p in window["end"].split(":"))
        if start <= hhmm < end:
            return "peak"
    return "offpeak"


@dataclass(frozen=True)
class CostResult:
    """一次用量的真实上游成本。``cost`` 为该卡货币的成本（6 位小数舍入）。"""

    cost: float
    currency: str
    tier: str  # "peak" | "offpeak" | "flat"

    def __iter__(self):
        yield self.cost
        yield self.tier


def cost_for_usage(
    card: PriceCard,
    *,
    input_miss_tokens: int,
    input_hit_tokens: int,
    output_tokens: int,
    at: datetime | None = None,
) -> CostResult:
    """某次请求的真实上游成本（按卡的时间规则判定峰/谷后取价）。

    token 数为负时按 0 算（与 relay_credits 的钳制口径一致）。
    返回成本（卡货币，float，6 位小数舍入消除浮点误差）与所用 tier；
    美元成本为 ``card.to_usd(result.cost)``。
    """
    in_miss = max(0, int(input_miss_tokens))
    in_hit = max(0, int(input_hit_tokens))
    out = max(0, int(output_tokens))
    tier = tier_at(card, at)
    price_tier = tier if tier in ("peak", "offpeak") else "peak"
    cost = (
        in_miss * card.price_for("in_miss", price_tier)
        + in_hit * card.price_for("in_hit", price_tier)
        + out * card.price_for("out", price_tier)
    ) / 1_000_000
    return CostResult(cost=round(float(cost), 6), currency=card.currency, tier=tier)


# ── 扣积分 ────────────────────────────────────────────────────────────
def credits_for_usage(
    card: PriceCard,
    *,
    input_miss_tokens: int,
    input_hit_tokens: int,
    output_tokens: int,
    failed: bool = False,
) -> int:
    """一次请求扣多少积分。

    公式与计算器/relay_credits 一致：
    ``max(1, ceil(in_miss/R_in_miss + in_hit/R_in_hit + out/R_out))``，
    其中 R 是按参考价（峰时价/flat 价）折算的换算率——用户侧积分价恒定，
    不随请求实际落在峰/谷而变，谷峰波动由内部边际吸收。
    失败请求（``failed=True``，即没有上游 usage 就不结算）0 扣。
    """
    if failed:
        return 0
    rates = rates_for_card(card)
    in_miss = max(0, int(input_miss_tokens))
    in_hit = max(0, int(input_hit_tokens))
    out = max(0, int(output_tokens))
    raw = in_miss / rates["in_miss"] + in_hit / rates["in_hit"] + out / rates["out"]
    return max(1, math.ceil(raw))


# ── 包经济性与缓冲池 ──────────────────────────────────────────────────
@dataclass(frozen=True)
class PackEconomics:
    """40 元 / 2000 积分包的经济性（元，2 位小数）。"""

    upstream_cny: float  # 上游成本
    payment_fee_cny: float  # 支付通道费（包价 × 0.6%）
    total_cost_cny: float  # 总成本 = 上游 + 支付费
    profit_cny: float  # 利润 = 包价 − 总成本

    def __iter__(self):
        yield self.upstream_cny
        yield self.payment_fee_cny
        yield self.total_cost_cny
        yield self.profit_cny


def pack_economics(cost_per_credit_cny: float) -> PackEconomics:
    """给定每积分上游成本（元），算一包的利润。

    与计算器 ``pack_economics`` 同公式，返回值改为具名字段
    （仍可按 (上游, 支付费, 总成本, 利润) 解包）。
    """
    upstream = round(float(cost_per_credit_cny) * PACK_CREDITS, 2)
    fee = round(PACK_PRICE_CNY * PAYMENT_FEE_RATE, 2)
    total = round(upstream + fee, 2)
    return PackEconomics(
        upstream_cny=upstream,
        payment_fee_cny=fee,
        total_cost_cny=total,
        profit_cny=round(PACK_PRICE_CNY - total, 2),
    )


def buffer_pool_deposit(expected_cost_per_credit_cny: float) -> float:
    """缓冲池：期望情形下每包存入的金额（元）。

    ``(锚成本 − 期望实际成本) × 2000``，用于吸收涨价与汇率波动。
    期望成本 ≥ 锚成本时存 0（不透支缓冲池）。
    """
    anchor_cny = ANCHOR_USD_PER_CREDIT * DEFAULT_FX
    return round(max(0.0, (anchor_cny - float(expected_cost_per_credit_cny)) * PACK_CREDITS), 2)


# ── 期望成本 ──────────────────────────────────────────────────────────
def _true_cost_usd(card: PriceCard, profile: str, tier: str) -> float:
    """某任务画像一次请求的真实上游成本（美元），按指定 tier 直接取价。

    价格取卡的美元价（``price_usd_for``）：非 USD 卡先按 fx 换算成美元，
    再参与成本计算；锚与期望成本都是美元口径。
    """
    t = TASK_PROFILES[profile]
    miss = t["in"] * (1 - t["hit_ratio"])
    hit = t["in"] * t["hit_ratio"]
    return (
        miss * card.price_usd_for("in_miss", tier)
        + hit * card.price_usd_for("in_hit", tier)
        + t["out"] * card.price_usd_for("out", tier)
    ) / 1_000_000


def cost_per_credit_cny(
    card: PriceCard, profile: str, tier: str, fx: float = DEFAULT_FX
) -> float:
    """某任务画像每积分的真实成本（元）：真实成本 / 扣的积分。取整红利体现在这里。"""
    t = TASK_PROFILES[profile]
    miss = t["in"] * (1 - t["hit_ratio"])
    hit = t["in"] * t["hit_ratio"]
    credits = credits_for_usage(card, input_miss_tokens=int(miss), input_hit_tokens=int(hit), output_tokens=t["out"])
    return _true_cost_usd(card, profile, tier) * fx / credits


def _blended_cost_per_credit_cny(card: PriceCard, tier: str, fx: float) -> float:
    """任务混合下某 tier 每积分的真实成本（元），按 TASK_CREDIT_SHARE 加权。"""
    return sum(
        TASK_CREDIT_SHARE[k] * cost_per_credit_cny(card, k, tier, fx)
        for k in TASK_CREDIT_SHARE
    )


def expected_cost_per_credit_cny(
    card: PriceCard, fx: float = DEFAULT_FX, peak_share: float = PEAK_SHARE
) -> float:
    """期望情形下每积分的真实成本（元）。

    ``peak_share × 峰时混合成本 + (1 − peak_share) × 低谷混合成本``。
    flat 卡峰谷成本相同，退化为单一成本。对 DeepSeek-V4.1-Flash，
    低谷价恒为峰时价 5 折，故与计算器
    ``blended_peak × (peak_share + (1 − peak_share) × 0.5)`` 等价。
    """
    tier_peak = "peak" if card.has_peak_offpeak else "flat"
    tier_off = "offpeak" if card.has_peak_offpeak else "flat"
    blended_peak = _blended_cost_per_credit_cny(card, tier_peak, fx)
    blended_off = _blended_cost_per_credit_cny(card, tier_off, fx)
    return peak_share * blended_peak + (1 - peak_share) * blended_off


def worst_cost_per_credit_cny(fx: float = DEFAULT_FX) -> float:
    """最坏情形下每积分的上游成本（元）：100% 峰时、无取整红利、无缓存红利。

    按构造，换算率由锚推导，故最坏每积分成本恒等于锚成本（美元锚 × 汇率）。
    """
    return ANCHOR_USD_PER_CREDIT * fx


# ── 重定价复核 ────────────────────────────────────────────────────────
@dataclass(frozen=True)
class RepricingReview:
    """某版价格卡的重定价复核结果。"""

    needs_review: bool
    reasons: list[str] = field(default_factory=list)
    worst_profit_cny: float = 0.0  # 最坏情形每包利润（元）
    expected_profit_cny: float = 0.0  # 期望情形每包利润（元）
    worst_total_cost_cny: float = 0.0
    expected_total_cost_cny: float = 0.0
    fx: float = DEFAULT_FX
    upstream_rise: float = 0.0  # 上游涨价幅度（小数，如 0.10 = +10%）


def repricing_review(
    card: PriceCard, *, fx: float = DEFAULT_FX, upstream_rise: float = 0.0
) -> RepricingReview:
    """每版卡重算 40 元包最坏/期望利润，判断是否须复核。

    触发条件（任一即须复核）：
    - 最坏情形每包利润 < 5 元；
    - 上游涨价 > 10%（``upstream_rise > 0.10``）；
    - 汇率 > 7.30 元/美元。
    ``upstream_rise`` 同时计入利润重算（成本按 ``× (1 + 涨幅)`` 计），
    与计算器敏感性分析口径一致。复核本身不改任何换算率：
    换算率调整须提前 7 天公告、绝不静默改、已购积分换算率锁定。
    """
    if fx <= 0:
        raise ValueError(f"汇率必须 > 0：{fx!r}")
    if upstream_rise < -1:
        raise ValueError(f"上游涨价幅度非法：{upstream_rise!r}")
    rise = 1 + upstream_rise
    worst = pack_economics(worst_cost_per_credit_cny(fx) * rise)
    expected = pack_economics(expected_cost_per_credit_cny(card, fx) * rise)
    reasons: list[str] = []
    if worst.profit_cny < PROFIT_FLOOR_PER_PACK_CNY:
        reasons.append(
            f"最坏情形每包利润 {worst.profit_cny:.2f} 元 < 下限 "
            f"{PROFIT_FLOOR_PER_PACK_CNY:.2f} 元"
        )
    if upstream_rise > UPSTREAM_RISE_REVIEW_THRESHOLD:
        reasons.append(f"上游涨价 {upstream_rise * 100:.1f}% > 10%")
    if fx > FX_REVIEW_THRESHOLD:
        reasons.append(f"汇率 {fx:.2f} 元/美元 > 7.30")
    return RepricingReview(
        needs_review=bool(reasons),
        reasons=reasons,
        worst_profit_cny=worst.profit_cny,
        expected_profit_cny=expected.profit_cny,
        worst_total_cost_cny=worst.total_cost_cny,
        expected_total_cost_cny=expected.total_cost_cny,
        fx=fx,
        upstream_rise=upstream_rise,
    )
