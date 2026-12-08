"""超脑顾问模式（Advisor Mode）。

依据：design.md §8 附 Noah 的决定第 6 条——另开发顾问模式：一个主力
高性价比模型 + 一个高级高价模型作顾问与辅助决策。

流程（调用方或 Noah 才有最终决定权，顾问从不自动拍板）：

1. 主力先出方案 / 决策草稿（默认走主力；草稿可由调用方直接传入，
   此时不重复调主力）；
2. 顾问审阅草稿，返回第二意见：赞同 / 修正 / 否决 + 理由；
3. 调用方或 Noah 根据第二意见做最终决策（接受草稿 / 接受顾问修正 /
   全部否决 / 自定义），决策本身记一条审计事件。

省钱铁律：顾问模式默认只对高风险 / 高成本决策启用
（``DEFAULT_ADVISOR_TASK_TYPES = ("high_risk", "high_cost")``），
不对所有调用都双跑烧钱。任务类型不在启用清单里时，顾问不被调用、
不计费、不记顾问审计事件，草稿原样返回并明确标注
``advisor_invoked=False``。

计费与审计：顾问调用单独计费（走顾问模型的月度预算，与主力分开记
账——``role="advisor"`` 与 ``role="primary"`` 两条用量记录）、单独记
审计事件（``superbrain.advisor.review``）；顾问预算超限时顾问被跳过，
审阅结果明确标注跳过原因，最终决策留给调用方，绝不伪装成“已审阅”。

模型调用本身由调用方注入（``primary_call`` / ``advisor_call`` 两个
可调用对象，签名 ``fn(model_id, messages) -> {"text": str, "usage":
{"input_tokens": int, "output_tokens": int}}``）；生产接线由部署方把
Guardian 的 ``adapters``（``adapter_for(...).call(...)``）包成该签名
后注入。本模块不发任何网络请求、不解析任何真实凭据。
"""

from __future__ import annotations

import json
import re
import uuid
from dataclasses import dataclass, field
from datetime import datetime, timezone
from enum import Enum
from typing import Any, Callable, Optional

from .models import (
    BudgetExceededError,
    CustomModelStore,
    UsageReceipt,
)

__all__ = [
    "AdvisorConfig",
    "AdvisorFlow",
    "AdvisorReview",
    "AdvisorVerdict",
    "DEFAULT_ADVISOR_TASK_TYPES",
    "FinalDecision",
    "parse_advisor_verdict",
]

#: 默认启用顾问模式的任务类型：只对高风险 / 高成本决策双跑。
DEFAULT_ADVISOR_TASK_TYPES: tuple[str, ...] = ("high_risk", "high_cost")

#: 最终决策的可选项（由调用方或 Noah 定，顾问无权代定）。
FINAL_DECISIONS: tuple[str, ...] = (
    "accept_draft",             # 接受主力草稿（顾问意见仅供参考）
    "accept_advisor",           # 接受顾问的修正意见
    "reject_both",              # 两份都否决，重新做
    "custom",                   # 自定义决策（调用方在备注里写明）
)


class AdvisorVerdict(str, Enum):
    """顾问的第二意见。"""

    AGREE = "agree"        # 赞同草稿
    AMEND = "amend"        # 修正：草稿大方向对，细节要改
    REJECT = "reject"      # 否决：草稿不可用
    UNPARSED = "unparsed"  # 顾问回了，但无法解析出明确意见——须人工判读
    NOT_INVOKED = "not_invoked"  # 顾问未被调用（任务类型未启用 / 预算跳过等）


class FinalDecision(str, Enum):
    """最终决策（调用方或 Noah 的决定）。"""

    ACCEPT_DRAFT = "accept_draft"
    ACCEPT_ADVISOR = "accept_advisor"
    REJECT_BOTH = "reject_both"
    CUSTOM = "custom"


# 顾问意见解析：优先结构化 JSON，其次中文关键词；都认不出 → UNPARSED。
_VERDICT_JSON_KEYS = ("verdict", "opinion", "decision")
_AGREE_PATTERNS = (r"赞同", r"同意", r"通过", r"\bagree\b")
_AMEND_PATTERNS = (r"修正", r"修改", r"调整", r"补充", r"\bamend\b")
_REJECT_PATTERNS = (r"否决", r"反对", r"不可行", r"不通过", r"\breject\b")


def parse_advisor_verdict(text: str) -> tuple[AdvisorVerdict, str]:
    """从顾问的原始回复里解析第二意见。

    优先解析 JSON（``{"verdict": "agree|amend|reject", "reason": "…"}``）；
    不是 JSON 时按关键词扫描（先找“结论/意见”附近的词，再全文扫描）；
    无法识别时返回 ``(UNPARSED, 原文前 200 字)``——绝不默认成赞同。
    """
    raw = (text or "").strip()
    if not raw:
        return AdvisorVerdict.UNPARSED, "顾问返回为空"
    try:
        data = json.loads(raw)
        if isinstance(data, dict):
            verdict_raw = ""
            for key in _VERDICT_JSON_KEYS:
                if isinstance(data.get(key), str) and data[key].strip():
                    verdict_raw = data[key].strip().lower()
                    break
            reason = str(data.get("reason") or data.get("comment") or "").strip()
            mapping = {
                "agree": AdvisorVerdict.AGREE,
                "amend": AdvisorVerdict.AMEND,
                "reject": AdvisorVerdict.REJECT,
            }
            if verdict_raw in mapping:
                return mapping[verdict_raw], reason or "（顾问未给理由）"
    except (ValueError, TypeError):
        pass
    # 关键词扫描：结论行优先（“结论：否决”之类），再全文。
    conclusion = ""
    for line in raw.splitlines():
        if re.search(r"结论|意见| verdict", line):
            conclusion = line
            break
    haystack = conclusion or raw
    for patterns, verdict in (
        (_REJECT_PATTERNS, AdvisorVerdict.REJECT),
        (_AMEND_PATTERNS, AdvisorVerdict.AMEND),
        (_AGREE_PATTERNS, AdvisorVerdict.AGREE),
    ):
        if any(re.search(p, haystack) for p in patterns):
            return verdict, raw[:200]
    return AdvisorVerdict.UNPARSED, raw[:200]


def _utcnow_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


# ---------------------------------------------------------------------------
# 配置与审阅记录
# ---------------------------------------------------------------------------


@dataclass
class AdvisorConfig:
    """顾问模式配置：一对模型（主力 + 顾问）+ 按任务类型开关。"""

    primary_model_id: str
    advisor_model_id: str
    enabled: bool = True
    task_types: tuple[str, ...] = DEFAULT_ADVISOR_TASK_TYPES
    updated_at: str = field(default_factory=_utcnow_iso)

    def __post_init__(self) -> None:
        if not self.primary_model_id or not self.advisor_model_id:
            raise ValueError("顾问模式须同时指定主力模型与顾问模型")
        if self.primary_model_id == self.advisor_model_id:
            raise ValueError("主力模型与顾问模型不能是同一个（双跑同一模型无意义）")
        if not self.task_types:
            raise ValueError("task_types 不能为空：至少启用一种任务类型")

    def enabled_for(self, task_type: str) -> bool:
        """该任务类型是否启用顾问模式。"""
        return self.enabled and task_type in self.task_types

    def to_dict(self) -> dict[str, Any]:
        return {
            "primary_model_id": self.primary_model_id,
            "advisor_model_id": self.advisor_model_id,
            "enabled": self.enabled,
            "task_types": list(self.task_types),
            "updated_at": self.updated_at,
        }

    @classmethod
    def from_dict(cls, data: dict[str, Any]) -> "AdvisorConfig":
        return cls(
            primary_model_id=data["primary_model_id"],
            advisor_model_id=data["advisor_model_id"],
            enabled=bool(data.get("enabled", True)),
            task_types=tuple(data.get("task_types") or DEFAULT_ADVISOR_TASK_TYPES),
            updated_at=data.get("updated_at") or _utcnow_iso(),
        )


@dataclass
class AdvisorReview:
    """一次顾问审阅的完整记录（可审计、可复核）。"""

    review_id: str
    run_id: str
    task_type: str
    draft: str
    primary_model_id: str
    advisor_model_id: str
    verdict: AdvisorVerdict = AdvisorVerdict.NOT_INVOKED
    advisor_text: str = ""      # 顾问原始回复（截断到 4000 字存档）
    advisor_reason: str = ""    # 解析出的理由 / 跳过原因
    advisor_invoked: bool = False
    skip_reason: str = ""       # 未调用/跳过的原因（任务类型未启用/预算超限…）
    usage_primary: Optional[UsageReceipt] = None
    usage_advisor: Optional[UsageReceipt] = None
    final_decision: Optional[str] = None
    final_decision_note: str = ""
    decided_by: str = ""
    created_at: str = field(default_factory=_utcnow_iso)

    def to_dict(self) -> dict[str, Any]:
        return {
            "review_id": self.review_id,
            "run_id": self.run_id,
            "task_type": self.task_type,
            "draft": self.draft,
            "primary_model_id": self.primary_model_id,
            "advisor_model_id": self.advisor_model_id,
            "verdict": self.verdict.value,
            "advisor_text": self.advisor_text,
            "advisor_reason": self.advisor_reason,
            "advisor_invoked": self.advisor_invoked,
            "skip_reason": self.skip_reason,
            "usage_primary": _receipt_dict(self.usage_primary),
            "usage_advisor": _receipt_dict(self.usage_advisor),
            "final_decision": self.final_decision,
            "final_decision_note": self.final_decision_note,
            "decided_by": self.decided_by,
            "created_at": self.created_at,
        }


def _receipt_dict(receipt: Optional[UsageReceipt]) -> Optional[dict[str, Any]]:
    if receipt is None:
        return None
    return {
        "model_id": receipt.model_id,
        "role": receipt.role,
        "calls_charged": receipt.calls_charged,
        "tokens_charged": receipt.tokens_charged,
        "used_calls": receipt.used_calls,
        "used_tokens": receipt.used_tokens,
        "monthly_call_limit": receipt.monthly_call_limit,
        "budget_warning": receipt.budget_warning,
        "budget_period": receipt.budget_period,
    }


# ---------------------------------------------------------------------------
# 顾问流程
# ---------------------------------------------------------------------------


#: 注入的模型调用签名：fn(model_id, messages) -> {"text": str,
#: "usage": {"input_tokens": int, "output_tokens": int}}。
ModelCaller = Callable[[str, list[dict[str, Any]]], dict[str, Any]]

ADVISOR_SYSTEM_PROMPT = (
    "你是 Marguerite 超脑的顾问模型。你的任务是审阅主力模型给出的方案 / "
    "决策草稿，只给第二意见，不直接执行。回复先给结构化 JSON："
    '{"verdict": "agree|amend|reject", "reason": "…"}，'
    "其中 agree=赞同草稿，amend=大方向对但须修正（理由里写清改什么），"
    "reject=否决（理由里写清为什么不可用）。JSON 之后可附详细说明。"
)


class AdvisorFlow:
    """顾问流程：主力出草稿 → 顾问审阅 → 调用方/Noah 终裁。

    本类只做流程编排与记账，不发网络请求、不碰凭据。模型调用由
    调用方以 ``ModelCaller`` 签名注入；未注入时 :meth:`review` 对
    需要真实调用的步骤抛 ``RuntimeError``（诚实失败，不伪造审阅）。
    """

    def __init__(self, store: CustomModelStore,
                 config: AdvisorConfig) -> None:
        self.store = store
        self.config = config
        self.reviews: dict[str, AdvisorReview] = {}

    # -- 审阅 ------------------------------------------------------------
    def review(
        self,
        *,
        task_type: str,
        draft: Optional[str] = None,
        prompt: Optional[str] = None,
        primary_call: Optional[ModelCaller] = None,
        advisor_call: Optional[ModelCaller] = None,
        run_id: str = "",
        actor: str = "",
    ) -> AdvisorReview:
        """跑一次顾问审阅。

        - ``draft`` 已给：跳过主力调用，直接审阅该草稿；
        - ``draft`` 未给：须给 ``prompt`` + ``primary_call``，由主力先出草稿；
        - 任务类型未启用顾问模式：顾问不调用、不计费，返回
          ``advisor_invoked=False`` 的记录；
        - 顾问预算超限：顾问被跳过（``skip_reason="budget_exceeded"``），
          审阅记录明确标注，最终决策留给调用方。
        """
        run_id = run_id or f"adv-{uuid.uuid4().hex[:12]}"
        review = AdvisorReview(
            review_id=f"rev-{uuid.uuid4().hex[:12]}",
            run_id=run_id,
            task_type=task_type,
            draft=draft or "",
            primary_model_id=self.config.primary_model_id,
            advisor_model_id=self.config.advisor_model_id,
        )
        self.reviews[review.review_id] = review

        # 主力出草稿（已有草稿则跳过，不重复花钱）。
        if review.draft == "":
            if not prompt:
                raise ValueError("未给草稿时须提供 prompt，由主力先出草稿")
            if primary_call is None:
                raise RuntimeError(
                    "未注入主力模型调用（primary_call），无法出草稿："
                    "顾问审阅未执行，不伪造结果"
                )
            self.store.check_budget(self.config.primary_model_id,
                                    run_id=run_id, actor=actor)
            result = primary_call(
                self.config.primary_model_id,
                [{"role": "user", "content": prompt}],
            )
            usage = result.get("usage") or {}
            review.draft = str(result.get("text") or "")
            review.usage_primary = self.store.record_usage(
                self.config.primary_model_id,
                input_tokens=int(usage.get("input_tokens") or 0),
                output_tokens=int(usage.get("output_tokens") or 0),
                role="primary", run_id=run_id, actor=actor,
            )
            self.store._audit(action="superbrain.advisor.primary_call",
                              target=self.config.primary_model_id,
                              result="success", actor=actor, run_id=run_id)
            if not review.draft.strip():
                # 主力空完成：按 Guardian 降级口径视同失败，不送顾问审空稿。
                review.skip_reason = "primary_empty_completion"
                self.store._audit(action="superbrain.advisor.review",
                                  target=self.config.advisor_model_id,
                                  result="failure",
                                  reason_code="PRIMARY_EMPTY_COMPLETION",
                                  actor=actor, run_id=run_id)
                return review

        # 按任务类型开关：未启用则顾问不调用、不计费。
        if not self.config.enabled_for(task_type):
            review.skip_reason = (
                f"task_type={task_type} 未启用顾问模式"
                f"（仅对 {', '.join(self.config.task_types)} 启用）"
            )
            return review

        # 顾问审阅（单独计费、单独记审计事件）。
        if advisor_call is None:
            raise RuntimeError(
                "未注入顾问模型调用（advisor_call），无法审阅："
                "顾问审阅未执行，不伪造结果"
            )
        try:
            self.store.check_budget(self.config.advisor_model_id,
                                    run_id=run_id, actor=actor)
        except BudgetExceededError:
            review.skip_reason = "budget_exceeded"
            review.advisor_reason = (
                f"顾问模型 {self.config.advisor_model_id} 月度预算已用完，"
                "本次审阅跳过顾问调用，最终决策请调用方人工定"
            )
            self.store._audit(action="superbrain.advisor.review",
                              target=self.config.advisor_model_id,
                              result="denied", reason_code="BUDGET_EXCEEDED",
                              actor=actor, run_id=run_id)
            return review
        result = advisor_call(
            self.config.advisor_model_id,
            [
                {"role": "system", "content": ADVISOR_SYSTEM_PROMPT},
                {"role": "user", "content": (
                    f"任务类型：{task_type}\n\n"
                    f"主力模型（{self.config.primary_model_id}）的草稿如下：\n\n"
                    f"{review.draft}\n\n请给出第二意见。"
                )},
            ],
        )
        usage = result.get("usage") or {}
        review.usage_advisor = self.store.record_usage(
            self.config.advisor_model_id,
            input_tokens=int(usage.get("input_tokens") or 0),
            output_tokens=int(usage.get("output_tokens") or 0),
            role="advisor", run_id=run_id, actor=actor,
        )
        review.advisor_text = str(result.get("text") or "")[:4000]
        review.advisor_invoked = True
        verdict, reason = parse_advisor_verdict(review.advisor_text)
        review.verdict = verdict
        review.advisor_reason = reason
        self.store._audit(
            action="superbrain.advisor.review",
            target=self.config.advisor_model_id,
            result="success", reason_code=f"verdict={verdict.value}",
            actor=actor, run_id=run_id,
        )
        return review

    # -- 终裁 --------------------------------------------------------------
    def decide(self, review_id: str, *, decision: str,
               decided_by: str, note: str = "",
               run_id: str = "") -> AdvisorReview:
        """最终决策：只能由调用方或 Noah 定，顾问的意见只是参考。

        ``decision`` 取值见 :data:`FINAL_DECISIONS`。决策记一条审计事件；
        未审阅（顾问未调用）的记录也可以终裁，但终裁时须在记录里看得到
        ``advisor_invoked=False`` 与跳过原因。
        """
        review = self.reviews.get(review_id)
        if review is None:
            raise KeyError(f"未知审阅记录: {review_id}")
        if decision not in FINAL_DECISIONS:
            raise ValueError(f"最终决策只能是 {FINAL_DECISIONS}")
        if review.final_decision is not None:
            raise ValueError(f"审阅 {review_id} 已终裁为 {review.final_decision}，不可重复终裁")
        review.final_decision = decision
        review.final_decision_note = note
        review.decided_by = decided_by
        self.store._audit(
            action="superbrain.advisor.decision", target=review_id,
            result="success",
            reason_code=f"decision={decision},verdict={review.verdict.value}",
            actor=decided_by, run_id=run_id or review.run_id,
        )
        return review

    def get_review(self, review_id: str) -> AdvisorReview:
        try:
            return self.reviews[review_id]
        except KeyError:
            raise KeyError(f"未知审阅记录: {review_id}") from None
