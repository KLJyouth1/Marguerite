"""中转站积分计费：换算表与结算规则（P3 接线，2026-11-30）。

本模块是积分计费的**纯计算层**：除 ``allocate_recharge_to_debts``
一项自 ``finance_ledger`` 单源 re-export 外，只依赖标准库，不 import
仓库内其他模块，因此可独立测试、也可被 ``relay.py`` 以文件路径加载
（finance_ledger 本身只依赖标准库；三档 import 回落见文件头 import 段）。

数字来源（只此一处为准，不许手改）：
``docs/design/relay-credits-pricing-2026-11-30.md`` §3.2 换算表与
``docs/design/pricing-calculator.py``（计算器自检 4/4 通过，2026-11-30
实跑）。改数字前必须先重跑计算器，确认最坏情形利润仍 ≥ 5 元/包。

口径（定价文档 §1.2）：
- 底层账本仍是 **token**：``mt_quota_balances`` / ``mt_metering_ledger``
  继续记 token，积分只活在兑换层，不进底层账本。
- 用户侧结算单位是**积分**：1 积分 = N token，N 因模型与方向而异。
- 换算率本身不进用量 API；前端按公布的换算表换算展示。
- 对外模型名：**Marguerite 专属模型 · 极速版**（平台独家提供的模型
  服务，绝不声称自研/自训；上游映射只写在内部文档里，不对外宣称）。

决定 1（P3，2026-11-30，Noah 授权 Muse 定夺）：订阅额度先扣、超出走积分、账本分开记。
订阅与积分是两条收入线，绝不混记。当前实现已是分开算
（订阅额度走 ``mt_quota_balances`` 的 granted/consumed，积分只活在
兑换层），此处只把口径写死，不改代码。

决定（C-B2，2026-11-30 闭环审计）：运行时扣费只读本模块的
``CREDIT_RATES``，不调通用定价引擎（``server/app/pricing/``）。
定价引擎是成本分析 / 截图定价提案层：价格卡改了，扣费不变；只有
按重定价流程（提前 7 天公告）改了本表，扣费才变。两者不得并存两套
换算率：引擎的 ``rates_for_card`` 必须逐项等于本表对应行，由
``server/app/pricing/selfcheck.py`` §1 锁死——自检直接读本模块的
``CREDIT_RATES`` 做对照，不是抄一份字面值。之所以不改成“运行时
查价格卡推导”：本模块除单源 re-export 外只依赖标准库（``relay.py`` 会按文件
路径独立加载它），而价格卡注册表是纯内存、未做持久化，运行时无
唯一事实来源可查。

红线（定价文档 §8，缺一不可）：
- 绝不为省成本中途偷换更便宜的模型：白名单只放行定价过的模型，
  未定价的模型即使在白名单里也拒绝（``RELAY_MODEL_NOT_PRICED``）。
- 绝不截断输出：``max_tokens`` 不因成本下调。
- 失败请求 0 扣：没有上游 usage 就不结算。
- 余额不足先做完当前任务再提示：预检放行后，结算时余额不够也不掐
  断任务，超支部分记递延（见 ``relay.py`` 的结算逻辑）。
- 积分价恒定、按任务扣整数：每请求最少扣 1 积分，向上取整。
- 重定价须提前 7 天公告：换算率调整必须先公告，见
  ``validate_repricing_notice``；绝不静默改。
"""

from __future__ import annotations

import json
import math
from dataclasses import dataclass
from datetime import date

# ── 单源化（2026-12-02，第 3 批 3a）：allocate_recharge_to_debts 的唯一
# 定义在 finance_ledger.py，本模块只 re-export，不再重复定义。三档回落
# 覆盖全部加载方式（顺序即优先级）：包内导入（uvicorn app.main:app，
# server/ 在 sys.path）→ 同目录顶层模块（pytest 把 server/app 放在
# sys.path 时）→ 按本文件同目录的 finance_ledger.py 加载（relay.py 的
# _credits_module 文件路径回落、或测试单独加载本文件时）。裸写
# ``from finance_ledger import ...`` 一行会在包内运行时失败（main.py
# 未把 server/app 加入 sys.path），故不用单行 import。
try:
    from app.finance_ledger import allocate_recharge_to_debts
except ImportError:
    try:
        from finance_ledger import allocate_recharge_to_debts
    except ImportError:
        def _load_allocate_from_sibling():
            """独立加载：按与本文件同目录的 finance_ledger.py 加载。"""
            import importlib.util
            import sys
            from pathlib import Path

            spec = importlib.util.spec_from_file_location(
                "finance_ledger",
                Path(__file__).resolve().parent / "finance_ledger.py",
            )
            module = importlib.util.module_from_spec(spec)
            sys.modules["finance_ledger"] = module
            spec.loader.exec_module(module)
            return module.allocate_recharge_to_debts

        allocate_recharge_to_debts = _load_allocate_from_sibling()
        del _load_allocate_from_sibling

# ── 锚与包口径（定价文档 §3.1 / §5；计算器 PRICING 口径）────────────
ANCHOR_USD_PER_CREDIT = 0.0024  # 锚：1 积分 = 0.0024 美元上游成本
CREDIT_FACE_CNY = 0.02  # 积分面值：40 元 / 2000 积分
COST_CEILING_PER_CREDIT_CNY = 0.0175  # 成本上限：35 元 / 2000 积分
PACK_PRICE_CNY = 40.0
PACK_CREDITS = 2000
TABLE_VERSION = "2026-11-30"  # 换算表版本：价格查于 2026-11-30

# 对外模型名（用户侧只看到这个名，不看到上游名）。
PUBLIC_MODEL_NAMES = {
    "deepseek-flash": "Marguerite 专属模型 · 极速版",
}

# ── 换算表：1 积分 = 多少 token（定价文档 §3.2；计算器算出）───────
# 键是上游 API 模型名（内部标识）；值是每方向 1 积分对应的 token 数。
# 参考价口径：DeepSeek 取峰时价，Qwen 取原价——锚本身就是最坏情形成本。
CREDIT_RATES: dict[str, dict[str, int]] = {
    # DeepSeek-V4.1-Flash-1017（API 名 deepseek-flash）：基准模型。
    "deepseek-flash": {"in_miss": 8000, "in_hit": 400000, "out": 2000},
    "deepseek-v4-pro": {"in_miss": 1800, "in_hit": 54000, "out": 600},
    # Qwen：新加坡（国际）≤256K，原价；限时折扣不计入。
    "qwen3.7-plus-sg": {"in_miss": 6000, "in_hit": 30000, "out": 1500},
    # qwen-max 国际：缓存价为通用规则推算（隐式约 20%），非官方单列。
    "qwen-max-intl": {"in_miss": 1500, "in_hit": 7500, "out": 370},
}

# 余额换算的保守口径：账面 token 余额是未区分方向的 token，
# 折算成积分展示时一律按最贵方向（输出）估值，只少不多。
# 2000 = deepseek-flash 的输出换算率（1 积分 = 2000 输出 token）。
TOKENS_PER_CREDIT_OUTPUT = 2000

# ── 宽限与提醒（定价文档 §8）────────────────────────────────────
CREDIT_OVERDRAFT_LIMIT = 50  # 宽限：预检允许余额不足 50 积分以内放行（宽限是预检放行额度，不是余额下限；余额下限为 0，结算扣到 0 为止，余额永不为负）
CREDIT_LOW_BALANCE_REMINDER = 200  # 余额 200 积分（10%）时提醒一次

# 重定价公告最短提前天数（定价文档 §9）：换算率调整须提前 7 天公告。
REPRICING_NOTICE_MIN_DAYS = 7

# ── 未配置配额的组织默认拦截（决定 2，P3，2026-11-30）──────────────
# 此前实现：预检读不到余额（mt_quota_balances 当期无 token 行）时静默
# 放行。现改为默认拦截：未配置配额的组织调用中转，一律在预检拒绝。
# 判定点在 relay.py 预检（balance is None 且非读账异常）；本模块只定
# 错误码与文案，不做判定。
ORG_QUOTA_NOT_CONFIGURED = "ORG_QUOTA_NOT_CONFIGURED"
ORG_QUOTA_NOT_CONFIGURED_MESSAGE = "请管理员配置配额后使用"

# ── 递延欠账（决定 3，P3，2026-11-30）────────────────────────────────
# 任务跑完余额不足时，超支的积分记入 mt_deferred_debts（迁移 012）：
# 欠账是负债表，不是余额表——只追加行，不改任何账本流水。
DEFERRED_DEBT_CAP_CREDITS = 500  # 单用户未结欠账上限：达 500 即不再宽限
DEFERRED_DEBT_LIMIT_CODE = "DEFERRED_DEBT_LIMIT_REACHED"
DEFERRED_DEBT_LIMIT_MESSAGE = "递延欠账已达 500 积分上限，请先充值后再发起新请求"
DEFERRED_DEBT_STATUSES = ("open", "settled", "waived")


def deferred_debt_blocked(open_credits: int) -> bool:
    """未结欠账是否已达上限：达上限即拦截新任务（不再宽限），提示充值。"""
    return max(0, int(open_credits)) >= DEFERRED_DEBT_CAP_CREDITS


# allocate_recharge_to_debts：单源化后唯一定义在 finance_ledger.py，
# 本模块在文件头 re-export；此处不再重复定义。调用方（relay.py 经
# _credits_module、测试）一律走本模块属性，不改调用处。


class UnknownModelError(ValueError):
    """模型未定价：白名单里有、换算表里没有的模型不得放行。"""


def credits_for_usage(model: str, *, prompt_tokens: int, completion_tokens: int,
                      cached_tokens: int = 0) -> int:
    """一次请求的扣积分（定价文档 §3.3）。

    ``credits = max(1, ceil(in_miss / R_in_miss + in_hit / R_in_hit
    + out / R_out))``。``prompt_tokens`` 是输入总量（含缓存命中部分），
    ``cached_tokens`` 是其中缓存命中的部分；``in_miss = prompt - cached``。
    未定价的模型抛 ``UnknownModelError``，调用方据此拒绝请求，不得
    用别的模型费率冒充。
    """
    rates = CREDIT_RATES.get(model)
    if rates is None:
        raise UnknownModelError(f"模型未定价：{model}")
    prompt_tokens = max(0, int(prompt_tokens))
    completion_tokens = max(0, int(completion_tokens))
    cached_tokens = min(max(0, int(cached_tokens)), prompt_tokens)
    in_miss = prompt_tokens - cached_tokens
    raw = (
        in_miss / rates["in_miss"]
        + cached_tokens / rates["in_hit"]
        + completion_tokens / rates["out"]
    )
    return max(1, math.ceil(raw))


def split_usage(usage: dict | None) -> tuple[int, int, int]:
    """把上游 usage 拆成（输入未命中，输入缓存命中，输出）token 数。

    上游可能用两种字段报缓存命中：DeepSeek 的
    ``prompt_cache_hit_tokens`` / ``prompt_cache_miss_tokens``，
    或 OpenAI 风格的 ``prompt_tokens_details.cached_tokens``。
    只有明确报出的命中数才算命中；没报就按 0 算，不估算、不补 0。
    """
    if not isinstance(usage, dict):
        return 0, 0, 0
    prompt = int(usage.get("prompt_tokens") or 0)
    completion = int(usage.get("completion_tokens") or 0)
    hit = usage.get("prompt_cache_hit_tokens")
    if hit is None:
        details = usage.get("prompt_tokens_details")
        if isinstance(details, dict):
            hit = details.get("cached_tokens")
    if hit is None:
        miss = usage.get("prompt_cache_miss_tokens")
        if miss is not None:
            hit = prompt - int(miss)
    hit = int(hit or 0)
    hit = min(max(hit, 0), prompt)
    return prompt - hit, hit, completion


def estimate_credits_for_request(model: str, *, prompt_chars: int,
                                 max_tokens: int | None = None) -> int:
    """发请求前的预估积分（只用于预检门禁，绝不作为结算依据）。

    估算口径（建模假设，非实测）：输入 token ≈ 提示词字符数 / 4；
    输出 token 取请求里的 ``max_tokens``，未指定时按 1024 估。
    预估偏小只会导致结算时超支进递延，偏大只会导致提前拦截——
    两种偏差都不掐断已发出的任务。
    """
    rates = CREDIT_RATES.get(model)
    if rates is None:
        raise UnknownModelError(f"模型未定价：{model}")
    prompt_tokens = max(0, math.ceil(max(0, int(prompt_chars)) / 4))
    out_tokens = int(max_tokens) if max_tokens else 1024
    out_tokens = max(0, out_tokens)
    raw = prompt_tokens / rates["in_miss"] + out_tokens / rates["out"]
    return max(1, math.ceil(raw))


def credits_for_tokens_used(tokens: int) -> int:
    """已用 token 折算成积分（展示用）：向上取整，支出只多不少。"""
    return max(0, math.ceil(max(0, int(tokens)) / TOKENS_PER_CREDIT_OUTPUT))


def credits_for_tokens_remaining(tokens: int) -> int:
    """剩余 token 折算成积分（展示与预检用）：向下取整，余额只少不多。"""
    return max(0, int(tokens) // TOKENS_PER_CREDIT_OUTPUT)


def credits_for_tokens_limit(tokens: int) -> int:
    """额度 token 折算成积分（展示用）：向下取整，不承诺超额的积分。"""
    return max(0, int(tokens) // TOKENS_PER_CREDIT_OUTPUT)


# ── 预算预检：上限 / 熔断 / 超支三档（定价文档 §9）────────────────
# overage_policy 取自 mt_quota_balances（与 QuotaService.consume 一致）：
#   reject   → 409 QUOTA_EXCEEDED（只拦新请求，进行中的一定做完）；
#   throttle → 限流，返回 retry_after_ms；
#   其他（degrade）→ 降级走 BYOK，不停服务。

@dataclass(frozen=True)
class PrecheckDecision:
    decision: str  # allow | grace | reject | throttle | degrade
    estimated_credits: int
    remaining_credits: int
    shortfall_credits: int
    reason: str
    retry_after_ms: int | None = None


def decide_precheck(*, estimated_credits: int, remaining_credits: int,
                    overage_policy: str, grace_used: bool,
                    retry_after_ms: int | None = None) -> PrecheckDecision:
    """按余额、预估与超支策略决定本次请求放不放行。

    放行规则（定价文档 §8，顺序即优先级）：
    1. 预估 ≤ 余额 → allow；
    2. 余额 > 0 且缺口 ≤ 50 积分 → grace（宽限是预检放行额度，
       本次任务照做；结算时余额扣到 0，缺口记递延，下次请求拦截）；
    3. 余额 = 0 且预估 ≤ 50 且本周期未用过宽限 → grace（余额归零后
       仍可凭宽限做一次任务；用过宽限后下次请求拦截）；
    4. 否则按 overage_policy：reject / throttle / degrade。
    """
    estimated = max(0, int(estimated_credits))
    remaining = max(0, int(remaining_credits))
    shortfall = max(0, estimated - remaining)
    if shortfall == 0:
        return PrecheckDecision("allow", estimated, remaining, 0, "余额充足")
    if remaining > 0 and shortfall <= CREDIT_OVERDRAFT_LIMIT:
        return PrecheckDecision(
            "grace", estimated, remaining, shortfall,
            f"余额不足，宽限放行：缺口 {shortfall} 积分在宽限内",
        )
    if remaining == 0 and shortfall <= CREDIT_OVERDRAFT_LIMIT and not grace_used:
        return PrecheckDecision(
            "grace", estimated, remaining, shortfall,
            f"余额归零，宽限放行一次：预估 {estimated} 积分在宽限内",
        )
    if overage_policy == "reject":
        return PrecheckDecision(
            "reject", estimated, remaining, shortfall,
            f"余额不足：缺口 {shortfall} 积分，超支策略为拒绝",
        )
    if overage_policy == "throttle":
        return PrecheckDecision(
            "throttle", estimated, remaining, shortfall,
            f"余额不足：缺口 {shortfall} 积分，超支策略为限流",
            retry_after_ms=retry_after_ms,
        )
    return PrecheckDecision(
        "degrade", estimated, remaining, shortfall,
        f"余额不足：缺口 {shortfall} 积分，超支策略为降级走 BYOK",
    )


# ── 熔断：上游连续失败 → 暂停 relay，新请求走 BYOK（定价文档 §9）───
# relay 从不阻塞用户的自带 key 路径；熔断只拦 relay 新请求，已在跑的
# 任务不受影响。状态是进程内记忆：重启后复位（冷启动即关闭），
# 部署时以此为准，不伪装成持久化熔断。

@dataclass
class RelayCircuitBreaker:
    """连续失败熔断器（纯数据 + 显式时钟，便于测试注入时间）。"""

    failure_threshold: int = 5
    cooldown_seconds: int = 60
    consecutive_failures: int = 0
    opened_at: float | None = None

    def allow(self, now: float) -> bool:
        """现在能不能发 relay 请求：关闭态恒 True；打开态冷却过后放行。"""
        if self.opened_at is None:
            return True
        return (now - self.opened_at) >= self.cooldown_seconds

    def retry_after_ms(self, now: float) -> int:
        """熔断打开时还剩多少毫秒冷却；关闭态为 0。"""
        if self.opened_at is None:
            return 0
        remaining = self.cooldown_seconds - (now - self.opened_at)
        return max(0, int(remaining * 1000))

    def record_success(self) -> None:
        """上游成功一次：失败计数清零，熔断关闭。"""
        self.consecutive_failures = 0
        self.opened_at = None

    def record_failure(self, now: float) -> bool:
        """上游失败一次：连续失败达阈值即打开熔断，返回是否刚打开。"""
        self.consecutive_failures += 1
        if self.opened_at is None and self.consecutive_failures >= self.failure_threshold:
            self.opened_at = now
            return True
        return False

    def state(self, now: float) -> dict:
        return {
            "open": not self.allow(now),
            "consecutive_failures": self.consecutive_failures,
            "failure_threshold": self.failure_threshold,
            "cooldown_seconds": self.cooldown_seconds,
            "retry_after_ms": self.retry_after_ms(now),
        }


# ── 重定价公告：换算率调整须提前 7 天公告，绝不静默改 ─────────────
# 机制：部署方把公告写进环境变量 MARGUERITE_RELAY_REPRICING_NOTICE
#（JSON：{"announced_at": "YYYY-MM-DD", "effective_from": "YYYY-MM-DD",
# "summary": "..."}），状态接口原样公示；生效日与公告日不足 7 天时
# 公告无效（状态接口报 repricing_notice_error），不生效、不静默。
# 已购积分的换算率锁定（买入时锁定），只影响新购积分——锁定本身由
# 账本实现（P4），本模块只保证“未公告满 7 天不承认新换算率”。

def validate_repricing_notice(raw: str | dict | None, *, today: date | None = None) -> dict | None:
    """校验重定价公告：无公告返回 None；有公告则校验并返回规范化 dict。

    校验失败抛 ValueError（调用方把原因写进状态接口，不使接口崩溃）：
    - JSON 解析失败、缺字段、日期格式非法；
    - 生效日 − 公告日 < 7 天；
    - 生效日在公告日之前。
    """
    if raw is None or raw == "":
        return None
    if isinstance(raw, str):
        try:
            data = json.loads(raw)
        except ValueError as exc:
            raise ValueError(f"重定价公告不是合法 JSON：{exc}") from exc
    else:
        data = raw
    if not isinstance(data, dict):
        raise ValueError("重定价公告必须是 JSON 对象")
    announced_raw = data.get("announced_at")
    effective_raw = data.get("effective_from")
    summary = data.get("summary") or ""
    if not announced_raw or not effective_raw:
        raise ValueError("重定价公告缺少 announced_at 或 effective_from")
    try:
        announced = date.fromisoformat(str(announced_raw))
        effective = date.fromisoformat(str(effective_raw))
    except ValueError as exc:
        raise ValueError(f"重定价公告日期格式非法（须 YYYY-MM-DD）：{exc}") from exc
    gap = (effective - announced).days
    if gap < 0:
        raise ValueError("重定价公告的生效日早于公告日")
    if gap < REPRICING_NOTICE_MIN_DAYS:
        raise ValueError(
            f"重定价公告须提前 {REPRICING_NOTICE_MIN_DAYS} 天："
            f"公告 {announced.isoformat()}，生效 {effective.isoformat()}，"
            f"仅提前 {gap} 天"
        )
    current = today or date.today()
    return {
        "announced_at": announced.isoformat(),
        "effective_from": effective.isoformat(),
        "summary": str(summary),
        "days_notice": gap,
        "active": current < effective,
    }
