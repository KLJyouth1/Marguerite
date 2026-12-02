"""主动求知：不确定时不是放弃，而是“查记忆 → 求证 → 记住 → 再决策”。

对应互补学习系统的调度闭环（设计稿：``不确定 -> 先查记忆 -> 再上网 ->
校验入库 -> 重新决策``）。校验即 ``knowledge.store`` 的抗幻觉闸门：
无出处/数值无证据的内容在入库那一步就被拒绝，绝不进记忆。
全程诚实：两轮决策都不可信时返回 ``resolved=False``，不猜。
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any, Optional, Sequence

from omnipilot.decision.external_search import SearchFn, SearchResult
from omnipilot.decision.schema import DecisionRequest, DecisionResponse
from omnipilot.knowledge.store import KnowledgeStore


@dataclass(frozen=True)
class ActiveOutcome:
    """一次主动求知的完整结果与来源链（供审计与测试断言）。"""

    response: Optional[DecisionResponse]
    resolved: bool
    steps: tuple[str, ...] = field(default_factory=tuple)
    stored_entry_ids: tuple[str, ...] = field(default_factory=tuple)


class ActiveInquirer:
    """“不知道就去查、查到就验证、验证过就记住、然后重新决策”。"""

    def __init__(
        self,
        engine_decision: Any,
        store: KnowledgeStore,
        search_fn: Optional[SearchFn] = None,
        min_confidence: float = 0.6,
    ) -> None:
        """``engine_decision`` 需提供 ``decide(request) -> DecisionResponse | None``。"""
        self._engine = engine_decision
        self._store = store
        self._search = search_fn
        self._min_confidence = min_confidence

    def resolve(self, request: DecisionRequest) -> ActiveOutcome:
        steps: list[str] = []
        stored: list[str] = []

        first = self._engine.decide(request)
        if self._trusted(first):
            steps.append("engine:直接可信")
            return ActiveOutcome(first, True, tuple(steps))

        # 第一跳：查外部记忆（快层，零算力）。
        hits = self._store.search(request.question)
        if hits:
            steps.append(f"memory:命中{len(hits)}条")
            enriched = self._with_evidence(request, [h.content for h in hits])
            second = self._engine.decide(enriched)
            if self._trusted(second):
                steps.append("engine:记忆增强后可信")
                return ActiveOutcome(second, True, tuple(steps), tuple(stored))
            steps.append("engine:记忆增强后仍不可信")
        else:
            steps.append("memory:未命中")

        # 第二跳：外部检索 -> 闸门校验 -> 入库 -> 再决策。
        if self._search is not None:
            results: Sequence[SearchResult] = self._search(request.question)
            steps.append(f"search:取得{len(results)}条")
            for item in results:
                try:
                    entry = self._store.add(item.content, item.source)
                    stored.append(entry.id)
                except Exception as error:  # 闸门拒绝是预期路径，不中断回路。
                    steps.append(f"gate:拒绝入库({type(error).__name__})")
            if stored:
                evidence = [
                    entry.content
                    for entry in (self._store.get(id_) for id_ in stored)
                    if entry is not None
                ]
                enriched = self._with_evidence(request, evidence)
                third = self._engine.decide(enriched)
                if self._trusted(third):
                    steps.append("engine:检索增强后可信")
                    return ActiveOutcome(third, True, tuple(steps), tuple(stored))
                steps.append("engine:检索增强后仍不可信")

        steps.append("resolve:失败，诚实返回未解决")
        return ActiveOutcome(None, False, tuple(steps), tuple(stored))

    def _trusted(self, response: Optional[DecisionResponse]) -> bool:
        return (
            response is not None
            and response.letter_ok
            and response.confidence >= self._min_confidence
        )

    @staticmethod
    def _with_evidence(
        request: DecisionRequest,
        evidence: Sequence[str],
    ) -> DecisionRequest:
        """把证据附进问题（其余字段不变；请求本身是不可变值对象）。"""
        suffix = "\n".join(f"参考资料{i}：{text}" for i, text in enumerate(evidence, 1))
        return DecisionRequest(
            kind=request.kind,
            question=f"{request.question}\n{suffix}",
            criteria=request.criteria,
        )
