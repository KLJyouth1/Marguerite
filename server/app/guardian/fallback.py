"""显式降级链与诚实失败（设计稿 §4.5）。

- 降级链写进配置，不写进代码：每个任务类型一条链。
- 触发条件只含技术失败：429 限流、5xx、超时、空完成。
  内容策略拒答不换模型重试——拒答可能是正确的安全行为，无差别换模型
  重试等于绕过安全策略；安全类拒答直接返回给用户并记录。
- 单次失败重试 2–3 次（带退避间隔）；连续失败达阈值则该部署冷却。
- 降级链的终点是诚实失败：所有备用模型都失败时，返回明确的失败信息
  （哪个模型、为什么失败、建议 Noah 检查什么），绝不伪造一条回答。
- 降级率是指标：降级次数 / 总调用次数；某模型降级率持续上升 = 该换主模型。
- 成本熔断（70% 黄线 / 85% 红线 / 100% 熔断降级为 BYOK）由财务核算
  子智能体判定（设计稿 §3.6），本模块只提供“熔断时降级目标改为 BYOK”
  的执行入口，不自己定熔断阈值。
"""

from __future__ import annotations

from dataclasses import dataclass, field
from enum import Enum
from typing import Optional


class FailureKind(str, Enum):
    """失败分类。只用技术失败触发降级；拒答与配置缺失不触发。"""

    RATE_LIMITED = "429"       # 429 限流 → 可降级
    SERVER_ERROR = "5xx"       # 5xx → 可降级
    TIMEOUT = "timeout"        # 超时 → 可降级
    EMPTY_COMPLETION = "empty"  # 空完成 → 可降级（与 5xx 同级）
    REFUSAL = "refusal"        # 内容策略拒答 → 不降级，直接返回
    CONFIG_ERROR = "config"    # 配置缺失/错误 → 不降级，诚实失败
    UNKNOWN = "unknown"


# 可降级的技术失败集合（设计稿 §4.5）。
RETRYABLE_FAILURES = frozenset({
    FailureKind.RATE_LIMITED,
    FailureKind.SERVER_ERROR,
    FailureKind.TIMEOUT,
    FailureKind.EMPTY_COMPLETION,
})

# 单次失败重试上限（设计稿 §4.5：2–3 次，带退避间隔）。
MAX_RETRIES_PER_HOP = 2
# 退避间隔（秒）：指数退避基数，由调用方执行 sleep，本模块只给建议值。
BACKOFF_BASE_SECONDS = 2.0


@dataclass(frozen=True)
class FallbackChain:
    """一条显式降级链（配置化）。每任务类型一条。"""

    task_type: str
    model_ids: tuple[str, ...]  # 按顺序：主模型 → 备1 → 备2 …

    def __post_init__(self) -> None:
        if not self.model_ids:
            raise ValueError("降级链至少要有一个模型")


@dataclass
class FallbackHop:
    """降级链的一跳记录：谁、在什么错误上、切到了谁（进审计日志）。"""

    from_model_id: str
    to_model_id: str
    failure: FailureKind
    attempts: int = 0


@dataclass
class FallbackDecision:
    """对一次失败的决策：重试本跳 / 切下一跳 / 诚实失败。"""

    action: str  # "retry" | "next" | "fail"
    next_model_id: Optional[str] = None
    retry_after_s: float = 0.0
    reason: str = ""


class FallbackOutcome(str, Enum):
    """一次调用序列的最终结局。"""

    SUCCESS = "success"
    HONEST_FAILURE = "honest_failure"  # 终点：诚实失败，不伪造回答
    REFUSAL_RETURNED = "refusal_returned"  # 拒答直接返回，不换模型重试


@dataclass
class FallbackTracker:
    """降级执行状态机：按链走、记每一跳、算降级率、做冷却判定。

    冷却：同一模型连续失败达 ``cool_down_threshold`` 次即冷却，期间不再分流。
    """

    chain: FallbackChain
    cool_down_threshold: int = 5
    hops: list[FallbackHop] = field(default_factory=list)
    attempts_total: int = 0
    fallbacks_total: int = 0
    consecutive_failures: dict[str, int] = field(default_factory=dict)
    cooled_down: set[str] = field(default_factory=set)

    def decide_next(self, current_model_id: str, failure: FailureKind,
                    attempts_on_hop: int) -> FallbackDecision:
        """给定当前失败，决定下一步。纯函数，可单测。"""
        if failure == FailureKind.REFUSAL:
            return FallbackDecision(action="fail", reason="内容策略拒答，不换模型重试")
        if failure == FailureKind.CONFIG_ERROR:
            return FallbackDecision(action="fail", reason="配置缺失/错误，无法降级")
        if failure not in RETRYABLE_FAILURES:
            return FallbackDecision(action="fail", reason=f"未知失败类型: {failure.value}")
        if attempts_on_hop <= MAX_RETRIES_PER_HOP:
            return FallbackDecision(
                action="retry",
                retry_after_s=BACKOFF_BASE_SECONDS * (2 ** (attempts_on_hop - 1)),
                reason=f"{failure.value}，同模型重试第 {attempts_on_hop} 次",
            )
        idx = self.chain.model_ids.index(current_model_id) \
            if current_model_id in self.chain.model_ids else -1
        if idx < 0 or idx + 1 >= len(self.chain.model_ids):
            return FallbackDecision(action="fail", reason="降级链已走完，诚实失败")
        nxt = self.chain.model_ids[idx + 1]
        if nxt in self.cooled_down:
            return FallbackDecision(action="fail",
                                    reason=f"下一跳 {nxt} 处于冷却期，诚实失败")
        self.hops.append(FallbackHop(from_model_id=current_model_id,
                                     to_model_id=nxt, failure=failure,
                                     attempts=attempts_on_hop))
        self.fallbacks_total += 1
        return FallbackDecision(action="next", next_model_id=nxt,
                                reason=f"{failure.value}，按降级链切到 {nxt}")

    def record_failure(self, model_id: str) -> None:
        """记一次失败；连续失败达阈值则冷却该模型（期间不再分流）。"""
        n = self.consecutive_failures.get(model_id, 0) + 1
        self.consecutive_failures[model_id] = n
        if n >= self.cool_down_threshold:
            self.cooled_down.add(model_id)

    def record_success(self, model_id: str) -> None:
        self.consecutive_failures[model_id] = 0
        self.cooled_down.discard(model_id)

    @property
    def fallback_rate(self) -> float:
        """降级率 = 降级次数 / 总调用次数（设计稿 §4.5 的指标）。"""
        if self.attempts_total == 0:
            return 0.0
        return self.fallbacks_total / self.attempts_total


def decide_next(chain: FallbackChain, current_model_id: str,
                failure: FailureKind, attempts_on_hop: int) -> FallbackDecision:
    """无状态便捷入口：只做一次决策，不记历史。"""
    return FallbackTracker(chain=chain).decide_next(
        current_model_id, failure, attempts_on_hop)


def honest_failure_message(chain: FallbackChain,
                           failures: list[tuple[str, FailureKind]]) -> str:
    """降级链终点的诚实失败信息：哪个模型、为什么失败、建议 Noah 检查什么。"""
    lines = ["所有备用模型都失败了，未伪造任何回答。"]
    for model_id, failure in failures:
        lines.append(f"- {model_id}：{failure.value}")
    lines.append("建议 Noah 检查：模型配置四项（模型 API / 接入地址 / 协议选择 / "
                 "模型名称）是否正确、凭证是否过期、上游服务状态是否正常；"
                 "或查看最近一次配置变更记录。")
    return "\n".join(lines)


def byok_fallback_target(chain: FallbackChain) -> Optional[str]:
    """成本熔断 100% 时的降级目标：BYOK（设计稿 §4.5 / 管控稿 §6.2）。

    约定：链中 id 以 ``byok:`` 开头的模型即 BYOK 直连模型；没有则返回 None，
    调用方须诚实告知“未配置 BYOK 模型”，不得静默改用其他模型。
    """
    for model_id in chain.model_ids:
        if model_id.startswith("byok:"):
            return model_id
    return None
