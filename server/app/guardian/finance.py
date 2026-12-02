"""财务接线（落地稿阶段 6、设计稿 §3.6、§11 I-15/I-16）。

财务核算子智能体只做只读核对与监测，不动钱：
- 6-1 每日对账：每日 09:00 对上一日账（订单—渠道账单—银行到账三方勾稽）；
  差异清单 + 差异告警；差异超过阈值直升 G2；差异未解决前相关订单的结算冻结（G3）。
- 6-2 收入确认核对：收到的钱先是负债（积分充值记预收账款、订阅费记递延收入），
  消耗时才确认为收入；40 元/2000 积分算例核对。
- 6-3 分成结算核对：月度汇总（每月 5 日前出汇总单）、月结 + 账期 T+15、
  提现门槛建议 100 元、提现手续费渠道实收、平台不加收；分成按次成交创作者拿
  85–90%（模板类抽 10%、Skill 类抽 15%）；Pro 订阅收入不分给创作者。
- 6-4 成本熔断监测：当月上游成本占当月积分收入 70% 黄线告警、85% 红线限流新任务、
  100% 熔断降级为 BYOK（新任务用用户自己的 key，已在跑的任务不受影响，界面明示）；
  重定价前检查（是否已提前 7 天公告、已购积分是否锁定、公告是否写清新旧换算率
  与生效时间），未公告即改换算率按 G3 处置并直升 N2 舆情。
- 6-5 拒付 / 退款证据包：登录记录、积分消费明细、relay 调用记录；退款按比例退
  未消耗部分、冲正只追加红字；退款后积分同步扣回。
- 6-6 支付与财务可视化接口：后台“订单与财务总览”分区；支付通道未接通前只能是
  “未接通”状态页 + 接口契约说明，不编数字。

计费口径（计费模型，提交 1498d4a）：1 积分 = 0.0024 美元上游成本；
40 元/2000 积分；积分 = 兑换层单位，底层账本仍是 token，用量接口仍是 usage（tokens），
钱仍是账户余额。金额一律整数分、积分一律整数、比例一律基点整数（财务系统口径）。
记账主体已确定为公司（2026-11-30 00:58 Noah 确认）；税目与发票口径等其余 17 项
待会计 / 法务确认，在确认前不写税率数字、不承诺代扣口径。

本模块只做只读核对（输入是调用方提供的账目摘录，不连任何账本、不执行任何
支付 / 退款 / 结算 / 改分成动作）；无真实商户号、无真实交易时，所有核对
结果都须标注数据来源，未接通的数据源返回“未接通”而不编数字。

接线状态（D-02，2026-11-30，闭环审计断点核对，桥上实查结论）：
本模块 9 个核对函数 + ``finance_console_status()`` 在 ``server/app/`` 内
0 调用方，是纯函数库，未接入运行链——不是漏接，是上游真实流不存在：
- reconcile_daily：应由每日 09:00 对账任务调用；渠道账单与银行到账无
  数据源（无真实商户号）。``billing/accounts.reconcile`` 是另一套内部
  账本余额核对，不产生三方摘录，不得混淆。
- check_revenue_recognition：应由收入确认报表调用；无“已确认收入上报值”
  的真实来源。
- check_settlement_split / settlement 相关：应由分成结算执行调用；无
  分成结算执行流。
- check_payout_threshold：应由提现执行调用；无提现执行流。
- check_circuit_breaker：应由月度成本核算调用（需当月上游成本与积分收入
  两个真实月度汇总）；两个汇总均不存在。relay 已有的熔断是另一套失败
  次数熔断（``relay_credits.RelayCircuitBreaker``），与本函数无关。
- repricing_precheck：应由重定价激活关口调用；定价提案（
  ``guardian/pricing_ingest.py``）不带公告时间字段，无法真实喂数；现行
  live 公告校验是 ``relay.py`` 经 ``relay_credits.validate_repricing_notice``
  的那一处。
- build_dispute_evidence：应由拒付 / 争议处理流调用；无争议处理流。
- check_negative_balance：见本函数 docstring（旧口径输入核对）。
- finance_console_status：预留给 D-01 在建的 guardian 路由状态端点调用
  （``server/app/guardian/router.py`` 在桥上尚不存在，``main.py`` 亦未
  挂载 guardian）；本批不接，等 D-01。
调用方核查范围：``server/app/`` 全量 grep（2026-11-30 实查）；``main.py``
全文 0 处 “guardian”；``governance/rules.py:298-299`` 的
``finance.*`` 只是审计动作名字符串，不是调用。
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Optional

from .fallback import FallbackChain, byok_fallback_target

# 计费锚（计费模型口径）：1 积分 = 0.0024 美元上游成本。
CREDITS_PER_PACKAGE = 2000
PACKAGE_PRICE_CENTS = 4000  # 40 元
# 负余额保护（旧口径阈值，见 check_negative_balance 接线注）：宽限 50 积分是预检
# 放行额度，不是余额下限（余额下限为 0，真实余额永不为负）；单用户欠账上限建议 500 积分。
GRACE_CREDITS = -50
MAX_USER_DEBT_CREDITS = 500
# 成本熔断阈值（财务稿 / 管控稿口径）：70% 黄线 / 85% 红线 / 100% 熔断。
CIRCUIT_YELLOW_BPS = 7000
CIRCUIT_RED_BPS = 8500
CIRCUIT_BREAK_BPS = 10000
# 重定价须提前公告天数。
REPRICE_NOTICE_DAYS = 7
# 提现门槛建议 100 元（财务稿口径）。
PAYOUT_MIN_CENTS = 10000
# 分成（基点）：模板类平台抽 10%（创作者 90%）、Skill 类平台抽 15%（创作者 85%）。
CREATOR_SHARE_BPS = {"template": 9000, "skill": 8500, "pro_subscription": 0}


def idempotency_key(business_type: str, business_id: str,
                    provider_order_id: str = "") -> str:
    """幂等键（财务系统口径）：business_type:business_id:provider_order_id，
    唯一索引；只追加不修改。渠道单号是“有渠道单号时”才拼接（财务数据模型
    §2.3：provider_order_id 有渠道单号时才有值），无渠道单号时键为前两段。"""
    if not business_type or not business_id:
        raise ValueError("幂等键须至少含 business_type 与 business_id")
    if provider_order_id:
        return f"{business_type}:{business_id}:{provider_order_id}"
    return f"{business_type}:{business_id}"


# -- 6-1 每日对账 --------------------------------------------------------------

@dataclass
class ReconcileDiff:
    """一处对账差异：订单号 + 哪一方对不上 + 差异值（整数分）。"""

    order_id: str
    side: str  # "missing_in_channel" / "missing_in_bank" / "amount_mismatch"
    detail: str
    diff_cents: int = 0


@dataclass
class ReconcileResult:
    date: str
    status: str  # "无差异" / "有差异"
    diffs: list[ReconcileDiff]
    freeze_recommendations: list[str]  # 差异未解决前建议冻结结算的订单（G3）
    escalate_to: Optional[str]  # 有差异 → "G2"


def reconcile_daily(orders: list[dict], channel_bills: list[dict],
                    bank_receipts: list[dict], *, date: str,
                    diff_threshold_cents: int = 0) -> ReconcileResult:
    """每日 09:00 对上一日账：订单—渠道账单—银行到账三方勾稽（只读核对）。

    输入是调用方提供的三方摘录（每条含 order_id 与 amount_cents，金额整数分）；
    本函数不连账本、不写账本。无差异时明确写“无差异”，不写“大概没问题”。
    接线（D-02）：未接入运行链——应由每日 09:00 对账任务调用，该任务与
    渠道账单 / 银行到账数据源均不存在。
    差异超过阈值（由财务稿定；默认 0，即任一差异即升级）直升 G2；
    差异未解决前相关订单的结算冻结（G3）只作“建议”，不执行冻结。
    """
    channel = {b["order_id"]: int(b["amount_cents"]) for b in channel_bills}
    bank = {r["order_id"]: int(r["amount_cents"]) for r in bank_receipts}
    diffs: list[ReconcileDiff] = []
    for order in orders:
        order_id = order["order_id"]
        amount = int(order["amount_cents"])
        if order_id not in channel:
            diffs.append(ReconcileDiff(order_id, "missing_in_channel",
                                       "订单在渠道账单中缺失", amount))
        elif channel[order_id] != amount:
            diffs.append(ReconcileDiff(
                order_id, "amount_mismatch",
                f"渠道账单金额 {channel[order_id]} 分 ≠ 订单 {amount} 分",
                channel[order_id] - amount))
        if order_id not in bank:
            diffs.append(ReconcileDiff(order_id, "missing_in_bank",
                                       "订单在银行到账中缺失", amount))
        elif bank[order_id] != amount:
            diffs.append(ReconcileDiff(
                order_id, "amount_mismatch",
                f"银行到账 {bank[order_id]} 分 ≠ 订单 {amount} 分",
                bank[order_id] - amount))
    significant = [d for d in diffs if abs(d.diff_cents) > diff_threshold_cents
                   or d.side in ("missing_in_channel", "missing_in_bank")]
    freeze = sorted({d.order_id for d in significant})
    return ReconcileResult(
        date=date,
        status="无差异" if not diffs else "有差异",
        diffs=diffs,
        freeze_recommendations=freeze,  # 建议冻结（G3），不执行
        escalate_to="G2" if significant else None)


# -- 6-2 收入确认核对 -----------------------------------------------------------

def check_revenue_recognition(*, charged_cents: int, credits_granted: int,
                              credits_consumed: int,
                              recognized_cents_reported: int) -> dict:
    """收入确认核对：收到的钱先是负债，消耗时才确认为收入。

    40 元/2000 积分算例：充值时预收 +40 元、余额 +2000 积分，
    消耗 1000 积分才确认 20 元收入。应确认收入 = 充值金额 × 已消耗积分 /
    授予积分（整数分，向下取整）；上报的已确认收入与应确认不一致 → 不通过。
    只核对、不改账本。
    接线（D-02）：未接入运行链——应由收入确认报表调用，无“已确认收入上报值”
    的真实来源。
    """
    if credits_granted <= 0:
        raise ValueError("授予积分须 > 0")
    if not (0 <= credits_consumed <= credits_granted):
        raise ValueError("已消耗积分须在 0 与授予积分之间")
    expected = charged_cents * credits_consumed // credits_granted
    prepaid_remaining = charged_cents - expected
    return {"expected_recognized_cents": expected,
            "reported_recognized_cents": recognized_cents_reported,
            "prepaid_remaining_cents": prepaid_remaining,
            "matches": expected == recognized_cents_reported}


# -- 6-3 分成结算核对 ------------------------------------------------------------

def check_settlement_split(*, sale_cents: int, product_kind: str,
                           creator_share_cents_reported: int) -> dict:
    """分成结算核对：按次成交创作者拿 85–90%。

    模板类平台抽 10%（创作者 90%）、Skill 类平台抽 15%（创作者 85%）；
    Pro 订阅收入不分给创作者（创作者分成须为 0）。金额整数分、比例基点整数。
    只核对、不执行提现、不改分成比例。
    接线（D-02）：未接入运行链——应由分成结算执行调用，无分成结算执行流。
    """
    if product_kind not in CREATOR_SHARE_BPS:
        raise ValueError(
            f"未知商品类型：{product_kind}（只允许 template / skill / pro_subscription）")
    if sale_cents < 0:
        raise ValueError("成交金额须 ≥ 0")
    expected = sale_cents * CREATOR_SHARE_BPS[product_kind] // 10000
    return {"product_kind": product_kind,
            "expected_creator_share_cents": expected,
            "reported_creator_share_cents": creator_share_cents_reported,
            "matches": expected == creator_share_cents_reported,
            "note": "Pro 订阅收入不分给创作者" if product_kind == "pro_subscription" else ""}


def check_payout_threshold(*, amount_cents: int) -> dict:
    """提现门槛核对：提现门槛建议 100 元；提现手续费渠道实收、平台不加收。
    只核对门槛，不执行提现。
    接线（D-02）：未接入运行链——应由提现执行调用，无提现执行流。
    """
    return {"amount_cents": amount_cents,
            "meets_threshold": amount_cents >= PAYOUT_MIN_CENTS,
            "threshold_cents": PAYOUT_MIN_CENTS,
            "note": "提现执行须 Noah 批；未达门槛不得提现"}


# -- 6-4 成本熔断监测 ---------------------------------------------------------------

def check_circuit_breaker(*, upstream_cost_cents: int,
                          credits_revenue_cents: int,
                          chain: Optional[FallbackChain] = None) -> dict:
    """成本熔断监测：当月上游成本占当月积分收入 70% 黄线 / 85% 红线 / 100% 熔断。

    - <70%：正常；70%–85%：黄线告警；85%–100%：红线限流新任务；
      ≥100%：熔断降级为 BYOK（新任务用用户自己的 key，已在跑的任务不受影响，
      界面明示），不是停服务。
    - 收入为 0 时无法计算占比 → 返回“无数据，不判定”，不编占比。
    - 本函数只判定级别与给出 BYOK 降级目标，不执行降级、不定阈值（财务稿口径）。
    接线（D-02）：未接入运行链——应由月度成本核算调用，需当月上游成本与
    积分收入两个真实月度汇总，二者均不存在；relay 已有的熔断是失败次数
    熔断（``relay_credits.RelayCircuitBreaker``），与本函数无关。
    """
    if credits_revenue_cents <= 0:
        return {"level": "no_data", "ratio_bps": None,
                "action": "无积分收入数据，不判定熔断级别",
                "byok_target": None}
    if upstream_cost_cents < 0:
        raise ValueError("上游成本须 ≥ 0")
    ratio_bps = upstream_cost_cents * 10000 // credits_revenue_cents
    if ratio_bps >= CIRCUIT_BREAK_BPS:
        byok = byok_fallback_target(chain) if chain is not None else None
        return {"level": "circuit_breaker", "ratio_bps": ratio_bps,
                "action": "熔断：降级为 BYOK（新任务用用户自己的 key，"
                          "已在跑的任务不受影响，界面明示），不是停服务",
                "byok_target": byok}
    if ratio_bps >= CIRCUIT_RED_BPS:
        return {"level": "red", "ratio_bps": ratio_bps,
                "action": "红线：限流新任务", "byok_target": None}
    if ratio_bps >= CIRCUIT_YELLOW_BPS:
        return {"level": "yellow", "ratio_bps": ratio_bps,
                "action": "黄线：告警", "byok_target": None}
    return {"level": "ok", "ratio_bps": ratio_bps,
            "action": "正常", "byok_target": None}


def repricing_precheck(*, announced_days_ago: Optional[int],
                       purchased_credits_locked: bool,
                       announcement_clear: bool) -> dict:
    """重定价前检查：是否已提前 7 天公告、已购积分是否锁定、公告是否写清
    新旧换算率与生效时间。未公告即改换算率按 G3 处置并直升 N2 舆情。
    本函数只做检查，不改换算率。
    接线（D-02）：未接入运行链——应由重定价激活关口调用；定价提案不带
    公告时间字段，无法真实喂数；现行 live 公告校验在 ``relay.py`` 经
    ``relay_credits.validate_repricing_notice``。
    """
    problems: list[str] = []
    if announced_days_ago is None or announced_days_ago < REPRICE_NOTICE_DAYS:
        problems.append(f"未提前 {REPRICE_NOTICE_DAYS} 天公告")
    if not purchased_credits_locked:
        problems.append("已购积分换算率未锁定")
    if not announcement_clear:
        problems.append("公告未写清新旧换算率与生效时间")
    if problems:
        return {"passed": False, "problems": problems,
                "disposition": "未公告即改换算率按 G3 处置并直升 N2 舆情"}
    return {"passed": True, "problems": [],
            "disposition": "可重定价（换算率调整须提前 7 天公告，绝不静默改）"}


# -- 6-5 拒付 / 退款证据包 -----------------------------------------------------------

def build_dispute_evidence(*, login_records: list[dict],
                           credit_usage: list[dict],
                           relay_calls: list[dict]) -> dict:
    """拒付 / 退款证据包：登录记录、积分消费明细、relay 调用记录。

    三类缺一类 → 证据不完整（返回缺失项，不编证据）；齐全才算完整。
    只组装证据包，不执行退款；退款按比例退未消耗部分、冲正只追加红字，
    退款后积分同步扣回（执行方另行处理，本函数只校验完整性）。
    接线（D-02）：未接入运行链——应由拒付 / 争议处理流调用，无争议处理流。
    """
    missing = []
    if not login_records:
        missing.append("login_records（登录记录）")
    if not credit_usage:
        missing.append("credit_usage（积分消费明细）")
    if not relay_calls:
        missing.append("relay_calls（relay 调用记录）")
    return {"complete": not missing, "missing": missing,
            "evidence": {"login_records": login_records,
                         "credit_usage": credit_usage,
                         "relay_calls": relay_calls},
            "note": "退款按比例退未消耗部分；退款后积分同步扣回，"
                    "不得出现“钱退了、积分还在”的窗口"}


# -- 负余额保护（计费模型 / 财务系统口径） --------------------------------------------

def check_negative_balance(*, balance_credits: int) -> dict:
    """负余额保护核对（旧口径输入核对）：余额下限现为 0，真实余额永不为负；
    本函数接受负值输入仅用于核对旧口径数据，−50 是预检放行额度（余额不足
    50 积分以内预检放行），不是余额下限。余额不足先做完当前任务再提示
    （预扣 + 宽限 50 积分）；单用户欠账上限建议 500 积分；欠账下次充值
    优先抵扣。只核对，不扣费。
    接线（D-02）：未接入运行链——真实余额核对已由 relay 预检
    （``relay_credits.decide_precheck``）+ 结算（``relay._settle_overdraft``，
    余额扣到 0、缺口记 ``mt_deferred_debts``）实现，本函数无真实输入来源。
    """
    if balance_credits >= 0:
        return {"status": "ok", "action": "余额充足"}
    if balance_credits >= GRACE_CREDITS:
        return {"status": "grace",
                "action": "宽限期内（−50 积分）：任务跑完再提示，欠账下次充值优先抵扣"}
    if balance_credits >= -MAX_USER_DEBT_CREDITS:
        return {"status": "over_grace",
                "action": "超出宽限：欠账下次充值优先抵扣，抵扣完成前不恢复宽限额度"}
    return {"status": "over_cap",
            "action": "超出单用户欠账上限 500 积分：升级 Noah / 兼职财务复核"}


# -- 6-6 财务可视化接口状态 ---------------------------------------------------------

def finance_console_status() -> dict:
    """财务可视化接口状态：支付通道未接通前全部标“未接通”，不编数字。

    后台“订单与财务总览”分区（流水 / 订阅 / 报表三层分离、CSV 导出、
    对账差异告警、成本熔断状态）的数据源状态；接通前是指挥台上诚实展示的口径。
    接线（D-02）：未接入运行链——自然调用点是 D-01 在建的 guardian 路由
    状态端点（``server/app/guardian/router.py`` 在桥上尚不存在）；本批不接，等 D-01。
    """
    return {
        "merchant_account": "未接通",  # 无真实商户号，收不了钱
        "reconcile": "未接通",        # 每日 09:00 对账：待账本接通
        "settlement": "未接通",      # 分成结算：待财务系统 4 阶段推进
        "circuit_breaker": "未接通",  # 成本熔断：待真实交易数据
        "dashboard": "未接通",       # 流水 / 订阅 / 报表：不编数字
        "note": "无真实商户号就收不了钱；不承诺积分充值上线时间；"
                "记账主体为公司（已确定）；税目与发票口径等其余 17 项"
                "待会计 / 法务确认，不写税率数字",
    }
