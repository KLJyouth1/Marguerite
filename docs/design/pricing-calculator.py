# pricing-calculator.py — Marguerite 中转站积分计费模型：可重算的计算器
#
# 用途：给定上游定价表（美元/每百万 token）与汇率，算出
#   (1) 每模型每方向 1 积分 = 多少 token；
#   (2) 典型任务的积分消耗与真实成本（峰时/低谷）；
#   (3) 40 元 / 2000 积分包的利润：最坏情形、期望情形、敏感性分析；
#   (4) 盈亏平衡点（汇率上限、上游涨价上限）与缓冲池。
# 纯标准库，无任何第三方依赖；所有数字均由本脚本算出，文档引用的数字以此为准。
# 上游价格来源（查于 2026-11-30）：
#   DeepSeek 官方定价页 https://api-docs.deepseek.com/quick_start/pricing/（亲读）
#   阿里云 Model Studio 总价表 https://www.alibabacloud.com/help/en/model-studio/model-pricing
# 价格会变：改 PRICING 里的数字重跑即可，模型本身不用改。
#
# 核心设计（见 docs/design/relay-credits-pricing-2026-11-30.md）：
#   积分面值 0.02 元（40 元 / 2000 积分）；成本上限 0.0175 元/积分；利润下限 0.0025 元/积分。
#   锚：1 积分 = 0.0024 美元的上游成本（按模型参考价折算；DeepSeek 参考价取峰时价，
#   故谷峰波动由内部边际吸收，用户侧积分价恒定）。

import math

# ---------------------------------------------------------------- 参数
FX_CNY_PER_USD = 7.00          # 汇率（参数；重算时可改）
PACK_PRICE_CNY = 40.0          # 包价
PACK_CREDITS = 2000            # 包内积分
CREDIT_FACE_CNY = PACK_PRICE_CNY / PACK_CREDITS   # 0.02 元/积分
COST_CEILING_PER_CREDIT_CNY = 0.0175  # 成本上限：35 元 / 2000 积分
PROFIT_FLOOR_PER_CREDIT_CNY = CREDIT_FACE_CNY - COST_CEILING_PER_CREDIT_CNY  # 0.0025
ANCHOR_USD_PER_CREDIT = 0.0024        # 锚：1 积分 = 0.0024 美元上游成本（参考价口径）
PAYMENT_FEE_RATE = 0.006       # 支付通道费率（微信/支付宝约 0.6%）
PEAK_SHARE = 0.60              # 期望情形：按成本计，峰时请求占比（其余低谷）
TASK_CREDIT_SHARE = {"coding": 0.40, "chat": 0.25, "office": 0.20, "video": 0.15}

# ---------------------------------------------------------------- 上游定价表（USD / 1M token）
# DeepSeek：低谷 = 峰时 x 50%；峰时 UTC 周一至周五 01:00-04:00、06:00-10:00
# （北京时间 09:00-12:00、14:00-18:00）；其余全低谷。查于 2026-11-30，官方定价页原文。
# Qwen：无全站统一谷峰价；取原价为保守基准（限时折扣不计入），地区+长度档已锁定。
PRICING = {
    "deepseek-flash": {  # DeepSeek-V4.1-Flash-1017，对外称“Marguerite 专属模型·极速版”
        "source": "DeepSeek 官方定价页 api-docs.deepseek.com/quick_start/pricing/，2026-11-30 亲读",
        "input_miss": {"peak": 0.30, "offpeak": 0.15},
        "input_hit": {"peak": 0.006, "offpeak": 0.003},
        "output": {"peak": 1.20, "offpeak": 0.60},
        "has_peak_offpeak": True,
    },
    "deepseek-v4-pro": {  # 同页参考模型
        "source": "DeepSeek 官方定价页，2026-11-30 亲读",
        "input_miss": {"peak": 1.32, "offpeak": 0.66},
        "input_hit": {"peak": 0.044, "offpeak": 0.022},
        "output": {"peak": 3.96, "offpeak": 1.98},
        "has_peak_offpeak": True,
    },
    "qwen3.7-plus-sg": {  # 新加坡（国际）<=256K，原价；限时 8 折不计入
        "source": "阿里云 Model Studio 总价表 + 单模型页，2026-11-21/25 亲读",
        "input_miss": {"peak": 0.40, "offpeak": 0.40},
        "input_hit": {"peak": 0.08, "offpeak": 0.08},   # 隐式缓存命中约输入价 20%
        "output": {"peak": 1.60, "offpeak": 1.60},
        "has_peak_offpeak": False,
    },
    "qwen-max-intl": {  # 国际（新加坡），无单列缓存价，隐式命中按通用规则 20% 估算并标注
        "source": "阿里云 Model Studio 总价表，2026-11-25 亲读（缓存价为通用规则推算，非单列）",
        "input_miss": {"peak": 1.60, "offpeak": 1.60},
        "input_hit": {"peak": 0.32, "offpeak": 0.32},
        "output": {"peak": 6.40, "offpeak": 6.40},
        "has_peak_offpeak": False,
    },
}

# 典型任务画像：输入 token（其中缓存命中占比）、输出 token
# 口径说明见文档 §3；数字为建模用的典型值，非实测统计。
TASK_PROFILES = {
    "chat":    {"in": 1500,  "hit_ratio": 0.0, "out": 800,  "desc": "日常对话"},
    "coding":  {"in": 8000,  "hit_ratio": 0.0, "out": 3000, "desc": "编程任务"},
    "video":   {"in": 2000,  "hit_ratio": 0.0, "out": 1000, "desc": "视频提示词"},
    "office":  {"in": 30000, "hit_ratio": 0.0, "out": 5000, "desc": "办公长文档"},
    "bigcode": {"in": 50000, "hit_ratio": 0.5, "out": 10000,"desc": "大上下文编程（50% 缓存命中）"},
}


def floor_sig(x, sig=2):
    """向下取整到 sig 位有效数字（保守：用户每积分拿到的 token 只少不多）。"""
    if x <= 0:
        return 0
    order = 10 ** (math.floor(math.log10(x)) - sig + 1)
    return int(math.floor(x / order) * order)


def tokens_per_credit(price_usd_per_m):
    """1 积分 = 多少 token（按锚折算，再向下取整到 2 位有效数字）。"""
    exact = ANCHOR_USD_PER_CREDIT / price_usd_per_m * 1_000_000
    exact = round(exact, 6)  # 消掉浮点误差（如 0.0024/0.006 应为 400000 而非 399999.99）
    return floor_sig(exact)


def rate_table(model):
    """某模型每方向 1 积分 = 多少 token（按参考价：DeepSeek 取峰时价，Qwen 取原价）。"""
    p = PRICING[model]
    return {
        "in_miss": tokens_per_credit(p["input_miss"]["peak"]),
        "in_hit": tokens_per_credit(p["input_hit"]["peak"]),
        "out": tokens_per_credit(p["output"]["peak"]),
    }


def true_cost_usd(model, profile, tier):
    """某任务一次请求的真实上游成本（美元），tier = peak / offpeak。"""
    p = PRICING[model]
    t = TASK_PROFILES[profile]
    miss = t["in"] * (1 - t["hit_ratio"])
    hit = t["in"] * t["hit_ratio"]
    return (miss * p["input_miss"][tier] + hit * p["input_hit"][tier]
            + t["out"] * p["output"][tier]) / 1_000_000


def credits_for(model, profile):
    """某任务一次请求扣多少积分：ceil(各方向 token / 每积分 token 数)，最少 1 积分。"""
    r = rate_table(model)
    t = TASK_PROFILES[profile]
    miss = t["in"] * (1 - t["hit_ratio"])
    hit = t["in"] * t["hit_ratio"]
    raw = miss / r["in_miss"] + hit / r["in_hit"] + t["out"] / r["out"]
    return max(1, math.ceil(raw)), raw


def cost_per_credit_cny(model, profile, tier, fx=FX_CNY_PER_USD):
    """某任务每积分的真实成本（元）：真实成本 / 扣的积分。取整红利体现在这里。"""
    credits, _ = credits_for(model, profile)
    return true_cost_usd(model, profile, tier) * fx / credits


def blended_peak_cost_per_credit(model="deepseek-flash"):
    """期望任务混合下，峰时每积分的真实成本（元）。"""
    return sum(TASK_CREDIT_SHARE[k] * cost_per_credit_cny(model, k, "peak")
               for k in TASK_CREDIT_SHARE)


def pack_economics(upstream_cost_per_credit_cny):
    """给定每积分上游成本（元），算一包的利润。返回（上游成本，支付费，总成本，利润）。"""
    upstream = upstream_cost_per_credit_cny * PACK_CREDITS
    fee = PACK_PRICE_CNY * PAYMENT_FEE_RATE
    total = upstream + fee
    return upstream, fee, total, PACK_PRICE_CNY - total


def main():
    print("=" * 72)
    print("Marguerite 中转站积分计费模型 — 计算器重算结果")
    print(f"参数：汇率 {FX_CNY_PER_USD} 元/美元；包价 {PACK_PRICE_CNY:.0f} 元 / {PACK_CREDITS} 积分")
    print(f"      积分面值 {CREDIT_FACE_CNY:.4f} 元；成本上限 {COST_CEILING_PER_CREDIT_CNY:.4f} 元/积分")
    print(f"      利润下限 {PROFIT_FLOOR_PER_CREDIT_CNY:.4f} 元/积分（每包 {PROFIT_FLOOR_PER_CREDIT_CNY * PACK_CREDITS:.2f} 元）")
    print(f"      锚：1 积分 = {ANCHOR_USD_PER_CREDIT} 美元上游成本（参考价口径）")
    print("=" * 72)

    # --- 1. 换算表 ---
    print("\n【1】换算表：1 积分 = 多少 token（按参考价折算，向下取整到 2 位有效数字）")
    for model in PRICING:
        r = rate_table(model)
        p = PRICING[model]
        anchor_cny = ANCHOR_USD_PER_CREDIT * FX_CNY_PER_USD
        print(f"  {model}: 输入(未命中) {r['in_miss']:,} / 输入(缓存命中) {r['in_hit']:,} / 输出 {r['out']:,}"
              f"  | 锚成本 {anchor_cny:.4f} 元/积分（上限 {COST_CEILING_PER_CREDIT_CNY:.4f}）")
        print(f"      来源：{p['source']}")

    # --- 2. 任务画像（Flash） ---
    print("\n【2】任务成本画像（DeepSeek-V4.1-Flash，扣积分按峰时参考价算，用户侧恒定）")
    for name, t in TASK_PROFILES.items():
        credits, raw = credits_for("deepseek-flash", name)
        peak = true_cost_usd("deepseek-flash", name, "peak") * FX_CNY_PER_USD
        off = true_cost_usd("deepseek-flash", name, "offpeak") * FX_CNY_PER_USD
        print(f"  {t['desc']:>16}：输入 {t['in']:,}（命中 {t['hit_ratio']:.0%}）/ 输出 {t['out']:,} "
              f"→ 扣 {credits} 积分（原值 {raw:.2f}，向上取整）"
              f"｜真成本峰时 {peak:.4f} 元 / 低谷 {off:.4f} 元"
              f"｜每积分成本峰时 {peak / credits:.4f} 元")

    # 一日典型用量
    day = {"chat": 20, "coding": 5, "office": 2, "video": 3}
    day_credits = sum(n * credits_for("deepseek-flash", k)[0] for k, n in day.items())
    print(f"  一日典型（20 对话 + 5 编程 + 2 办公 + 3 视频）≈ {day_credits} 积分"
          f" → 2000 积分约用 {PACK_CREDITS / day_credits:.0f} 天")

    # --- 3. 包经济性 ---
    print("\n【3】40 元 / 2000 积分包的利润")
    anchor_cny = ANCHOR_USD_PER_CREDIT * FX_CNY_PER_USD
    up, fee, total, profit = pack_economics(anchor_cny)
    print(f"  最坏情形（100% 峰时、无取整红利、无缓存红利）：上游 {up:.2f} + 支付费 {fee:.2f}"
          f" = 成本 {total:.2f} 元 → 利润 {profit:.2f} 元（目标 ≥ 5.00 元）")
    blended_peak = blended_peak_cost_per_credit()
    expected = blended_peak * (PEAK_SHARE + (1 - PEAK_SHARE) * 0.5)
    up, fee, total, profit = pack_economics(expected)
    print(f"  期望情形（任务混合 {TASK_CREDIT_SHARE}，峰时占比 {PEAK_SHARE:.0%}）："
          f"每积分成本 {expected:.5f} 元 → 上游 {up:.2f} + 支付费 {fee:.2f}"
          f" = 成本 {total:.2f} 元 → 利润 {profit:.2f} 元")
    print(f"      其中峰时每积分成本 {blended_peak:.5f} 元，低谷为其一半 "
          f"{blended_peak / 2:.5f} 元")
    print(f"  缓冲池：期望情形下每包存入 (锚 {anchor_cny:.4f} - 实际 {expected:.5f})"
          f" x {PACK_CREDITS} = {(anchor_cny - expected) * PACK_CREDITS:.2f} 元"
          f"（用于吸收涨价与汇率波动，见 §5）")

    # --- 4. 敏感性分析 ---
    print("\n【4】敏感性分析（利润，元/包；目标 ≥ 5.00）")
    scenarios = []
    scenarios.append(("基准期望", expected, FX_CNY_PER_USD))
    scenarios.append(("上游涨价 +10%（期望混合）", expected * 1.10, FX_CNY_PER_USD))
    scenarios.append(("上游涨价 +20%（期望混合）", expected * 1.20, FX_CNY_PER_USD))
    scenarios.append(("上游涨价 +10%（100% 峰时最坏）", anchor_cny * 1.10, FX_CNY_PER_USD))
    scenarios.append(("上游涨价 +20%（100% 峰时最坏）", anchor_cny * 1.20, FX_CNY_PER_USD))
    scenarios.append(("汇率 7.30（期望混合）", expected / FX_CNY_PER_USD * 7.30, 7.30))
    scenarios.append(("汇率 7.50（期望混合）", expected / FX_CNY_PER_USD * 7.50, 7.50))
    scenarios.append(("汇率 7.30（100% 峰时最坏）", anchor_cny / FX_CNY_PER_USD * 7.30, 7.30))
    scenarios.append(("低谷折扣取消 = 全峰时（最坏）", anchor_cny, FX_CNY_PER_USD))
    for label, cpc, fx in scenarios:
        up, fee, total, profit = pack_economics(cpc)
        mark = "OK " if profit >= 5.0 else "⚠ 跌破 5 元"
        print(f"  {label:>26}：成本 {total:6.2f} 元 → 利润 {profit:6.2f} 元  {mark}")

    # --- 5. 盈亏平衡点 ---
    print("\n【5】盈亏平衡点")
    be_fx_worst = COST_CEILING_PER_CREDIT_CNY / ANCHOR_USD_PER_CREDIT
    be_fx_expected = COST_CEILING_PER_CREDIT_CNY / (expected / FX_CNY_PER_USD)
    be_rise_worst = COST_CEILING_PER_CREDIT_CNY / anchor_cny - 1
    be_rise_expected = COST_CEILING_PER_CREDIT_CNY / expected - 1
    print(f"  汇率上限：最坏情形 {be_fx_worst:.2f} 元/美元；期望情形 {be_fx_expected:.2f} 元/美元")
    print(f"  上游涨价上限：最坏情形 {be_rise_worst * 100:.1f}%；期望情形 {be_rise_expected * 100:.1f}%")
    print(f"  含义：汇率或涨价超过上限时，须动用缓冲池或触发重定价（见文档 §6）；"
          f"期望情形的上限远高于最坏情形，因为取整红利与低谷红利都在。")

    # --- 6. 自检 ---
    print("\n【6】自检")
    checks = []
    _, _, _, profit_worst = pack_economics(anchor_cny)
    checks.append(("最坏情形利润 ≥ 5 元", profit_worst >= 5.0, f"{profit_worst:.2f} 元"))
    checks.append(("锚成本 ≤ 成本上限", anchor_cny <= COST_CEILING_PER_CREDIT_CNY,
                   f"{anchor_cny:.4f} ≤ {COST_CEILING_PER_CREDIT_CNY:.4f}"))
    _, _, _, profit_exp = pack_economics(expected)
    checks.append(("期望利润 > 最坏利润", profit_exp > profit_worst,
                   f"{profit_exp:.2f} > {profit_worst:.2f}"))
    checks.append(("期望成本 < 35 元", pack_economics(expected)[2] < 35.0,
                   f"{pack_economics(expected)[2]:.2f} 元"))
    all_ok = True
    for label, ok, detail in checks:
        print(f"  {'PASS' if ok else 'FAIL'}  {label}（{detail}）")
        all_ok = all_ok and ok
    print(f"\n全部自检：{'通过' if all_ok else '未通过'}")
    return 0 if all_ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
