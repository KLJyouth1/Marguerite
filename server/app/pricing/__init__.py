"""通用计费算法引擎 — Marguerite 中转站积分计费（纯标准库，Python 3.12）。

口径来源（数字一个不许改）：
- ``~/workspace/marguerite-pricing/docs/design/pricing-calculator.py``
  （回归目标：换算率、最坏/期望利润、缓冲池均以它为准）
- ``~/workspace/marguerite-pricing/docs/design/relay-credits-pricing-2026-11-30.md``

已定口径：
- 锚：1 积分 = 0.0024 美元上游成本；积分面值 0.02 元（40 元/2000 积分）；
  成本上限 0.0175 元/积分；支付通道费率 0.6%；汇率默认 7.00 元/美元；
  期望峰时占比 0.60。
- 扣费公式：``credits = max(1, ceil(in_miss/R_in_miss + in_hit/R_in_hit
  + out/R_out))``，整数、每请求最少 1 积分、失败请求 0 扣、
  预扣 + 宽限 −50 积分。
- 重定价：换算率调整须提前 7 天公告、绝不静默改、已购积分换算率锁定。

与 ``relay_credits.py``（P3 接线纯计算层）的关系：
- 本引擎是通用化层，``relay_credits.py`` 是已落地的专用接线层；
  **本引擎不改 ``relay_credits.py`` 的任何接口与文件。**
- 运行时扣费不调本引擎（2026-11-30 闭环审计 C-B2 定稿）：relay 只
  读 ``relay_credits.CREDIT_RATES``；本引擎只用于成本分析、截图定价
  提案与自检对照。价格卡改了，扣费不变；改扣费须按重定价流程改表。
- ``relay_credits.CREDIT_RATES`` 应能由价格卡推导：对任意价格卡，
  ``tokens_per_credit(参考价)``（参考价 = 有峰谷时取峰时价、无峰谷时
  取 flat 价）算出的换算率，与 ``CREDIT_RATES`` 的对应值一致
  （见 ``engine.rates_for_card`` 与自检/测试中的逐项对照）。
  其中“参考价取峰时价”就是锚本身是最坏情形成本的原因：低谷与取整
  的红利由内部边际吸收，用户侧积分价恒定。
- ``relay_credits`` 的预检/熔断/重定价公告校验逻辑不在本引擎重复实现；
  本引擎只负责价格卡、成本、换算、包经济性、缓冲池与重定价复核。
- ``UnknownModelError`` 与 ``relay_credits.UnknownModelError`` 语义一致：
  查不到定价的模型绝不猜一个价，调用方据此拒绝请求。

模块一览：
- ``price_cards``：价格卡 schema、校验与注册表（版本化）。
- ``engine``：成本、换算、包经济性、缓冲池、重定价复核。
- ``fx``：汇率配置（只存数值 + 来源标注，不做实时抓取）。
- ``cards/deepseek-flash-v1.json``：DeepSeek-V4.1-Flash 参考卡 v1。
- ``selfcheck``：独立自检（``python3 -m app.pricing.selfcheck`` 或直接跑本文件）。
"""

from __future__ import annotations

from .engine import (
    ANCHOR_USD_PER_CREDIT,
    COST_CEILING_PER_CREDIT_CNY,
    CREDIT_FACE_CNY,
    CREDIT_OVERDRAFT_LIMIT,
    PACK_CREDITS,
    PACK_PRICE_CNY,
    PAYMENT_FEE_RATE,
    PEAK_SHARE,
    TASK_CREDIT_SHARE,
    TASK_PROFILES,
    CostResult,
    PackEconomics,
    RepricingReview,
    buffer_pool_deposit,
    cost_for_usage,
    credits_for_usage,
    expected_cost_per_credit_cny,
    pack_economics,
    rates_for_card,
    repricing_review,
    tokens_per_credit,
)
from .fx import DEFAULT_FX, FxConfig, cny_to_usd, usd_to_cny
from .price_cards import PriceCard, PriceCardRegistry, UnknownModelError

__all__ = [
    "ANCHOR_USD_PER_CREDIT",
    "COST_CEILING_PER_CREDIT_CNY",
    "CREDIT_FACE_CNY",
    "CREDIT_OVERDRAFT_LIMIT",
    "PACK_CREDITS",
    "PACK_PRICE_CNY",
    "PAYMENT_FEE_RATE",
    "PEAK_SHARE",
    "TASK_CREDIT_SHARE",
    "TASK_PROFILES",
    "CostResult",
    "PackEconomics",
    "RepricingReview",
    "PriceCard",
    "PriceCardRegistry",
    "UnknownModelError",
    "FxConfig",
    "DEFAULT_FX",
    "buffer_pool_deposit",
    "cny_to_usd",
    "cost_for_usage",
    "credits_for_usage",
    "expected_cost_per_credit_cny",
    "pack_economics",
    "rates_for_card",
    "repricing_review",
    "tokens_per_credit",
    "usd_to_cny",
]
