"""汇率配置（纯标准库，不做实时汇率抓取）。

汇率只存数值 + 来源标注 + 截至日期。Marguerite 不抓实时汇率：
- 默认 7.00 元/美元（定价口径，见计算器 ``FX_CNY_PER_USD``）；
- 来源待定时必须诚实写清，不得编造一个“实时价”；
- 换汇率时改配置重算即可，引擎本身不联网。

换算方向：美元 → 人民币乘汇率；人民币 → 美元除汇率。
"""

from __future__ import annotations

from dataclasses import dataclass

DEFAULT_FX = 7.00  # 默认汇率：7.00 元/美元（已定口径）
FX_REVIEW_THRESHOLD = 7.30  # 汇率复核线：超过即触发重定价复核（已定口径）


@dataclass(frozen=True)
class FxConfig:
    """汇率配置：数值 + 来源 + 截至日期。只存配置，不抓实时汇率。"""

    rate: float = DEFAULT_FX  # 元/美元
    source: str = "定价口径默认值（计算器 FX_CNY_PER_USD）；来源待定，非实时汇率"
    as_of: str | None = None  # 截至日期 YYYY-MM-DD；未核实则留空并诚实标注

    def __post_init__(self) -> None:
        if isinstance(self.rate, bool) or not isinstance(self.rate, (int, float)) or self.rate <= 0:
            raise ValueError(f"汇率必须 > 0：{self.rate!r}")

    def usd_to_cny(self, amount_usd: float) -> float:
        return float(amount_usd) * float(self.rate)

    def cny_to_usd(self, amount_cny: float) -> float:
        return float(amount_cny) / float(self.rate)


def usd_to_cny(amount_usd: float, fx: float | FxConfig = DEFAULT_FX) -> float:
    """美元 → 人民币。``fx`` 可传数值或 FxConfig。"""
    rate = fx.rate if isinstance(fx, FxConfig) else fx
    return float(amount_usd) * float(rate)


def cny_to_usd(amount_cny: float, fx: float | FxConfig = DEFAULT_FX) -> float:
    """人民币 → 美元。``fx`` 可传数值或 FxConfig。"""
    rate = fx.rate if isinstance(fx, FxConfig) else fx
    return float(amount_cny) / float(rate)
