"""决策引擎：可插拔后端 + prefill-only 字母概率 + 诚实诊断。

已钉死的三个事实（不得回退）：

1. ``num_predict=1`` 会让 Ollama 丢 logprobs -> 固定用 2（见 runtime.llm）。
2. 思考型模型（如 qwen3:4b）首 token 是 ``We``/``First`` 等推理词 ->
   ``letter_ok=False``，诚实报失败，绝不按字母硬匹配假装成功。
3. 未按字母约定训练的模型首 token 可能是候选原文 -> 同样 ``letter_ok=False``。
"""

from __future__ import annotations

import math
import re
from typing import Any, Mapping, Optional

from omnipilot.decision.schema import (
    LETTERS,
    DecisionRequest,
    DecisionResponse,
    build_prompt,
    value_for_letter,
)
from omnipilot.runtime.llm import MIN_NUM_PREDICT, OllamaClient, OllamaLogprobsError

_LETTER_RE = re.compile(r"^[A-H]$")
#: 思考型模型的首 token 常见推理词开头；命中即判 letter_ok=False。
_REASONING_PREFIXES: tuple[str, ...] = ("we", "first", "let", "i ", "to", "the")


def _clean_token(token: str) -> str:
    """去掉 tokenizer 附着的前导空白/``▁``，保留首字母判断所需的形态。"""
    return token.strip().lstrip("▁").strip()


def _softmax(values: list[float]) -> list[float]:
    if not values:
        return []
    top = max(values)
    exps = [math.exp(v - top) for v in values]
    total = sum(exps)
    return [e / total for e in exps]


class LetterLogitBackend:
    """prefill-only 后端：从 Ollama top_logprobs 直接读候选字母的真实概率。"""

    def __init__(self, client: OllamaClient, model: str) -> None:
        self.name = f"letter-logit:{model}"
        self._client = client
        self._model = model

    def decide(self, request: DecisionRequest) -> Optional[DecisionResponse]:
        prompt = build_prompt(request)
        try:
            result = self._client.chat_logprobs(
                self._model, prompt, num_predict=MIN_NUM_PREDICT
            )
        except OllamaLogprobsError as error:
            return DecisionResponse(
                kind=request.kind,
                letter=None,
                value=None,
                letter_ok=False,
                backend=self.name,
                diagnostics={"error": str(error)},
            )
        return self._parse(request, result)

    def _parse(
        self,
        request: DecisionRequest,
        result: Mapping[str, Any],
    ) -> Optional[DecisionResponse]:
        logprobs = result.get("logprobs") or []
        if not logprobs:
            # num_predict 兜底已在客户端强制；走到这里说明服务端没给概率。
            return DecisionResponse(
                kind=request.kind,
                letter=None,
                value=None,
                letter_ok=False,
                backend=self.name,
                diagnostics={"error": "服务未返回 logprobs"},
            )
        first = logprobs[0]
        raw_token = str(first.get("token", ""))
        token = _clean_token(raw_token)
        first_logprob = float(first.get("logprob", 0.0))
        rest = [
            (str(item.get("token", "")), float(item.get("logprob", 0.0)))
            for item in logprobs[1:]
        ]

        letter_ok = bool(_LETTER_RE.match(token.upper())) and token.upper() in LETTERS
        if not letter_ok:
            lowered = token.lower()
            reasoning_hit = next(
                (p for p in _REASONING_PREFIXES if lowered.startswith(p)), None
            )
            return DecisionResponse(
                kind=request.kind,
                letter=None,
                value=None,
                letter_ok=False,
                backend=self.name,
                diagnostics={
                    "first_token": raw_token,
                    "reasoning_prefix": reasoning_hit,
                    "hint": "首 token 不是合法选项字母，概率不可信（诚实失败）",
                },
            )

        letter = token.upper()
        # 候选字母按位置确定（options[i] <-> LETTERS[i]），与渲染顺序同源同序：
        # 首 token 概率给它的字母；其余字母从 top_logprobs 余项里按字母找，
        # 找不到的记缺失（概率图不完整必须可见，不得编造）。缺失的候选不参与
        # 归一化，由 diagnostics.missing_letters 显式暴露。
        values: dict[str, float] = {letter: first_logprob}
        for tok, logprob in rest:
            clean = _clean_token(tok).upper()
            if _LETTER_RE.match(clean) and clean not in values:
                values[clean] = logprob
        needed = [LETTERS[i] for i in range(len(request.criteria))]
        missing = [item for item in needed if item not in values]
        observed = [values[item] for item in needed if item in values]
        probs_raw = _softmax(observed)
        probabilities: dict[str, float] = {}
        cursor = 0
        for position, item in enumerate(needed):
            if item in values:
                probabilities[request.options[position]] = probs_raw[cursor]
                cursor += 1
        letter_value = value_for_letter(request, letter)
        confidence = probabilities.get(letter_value or "", 0.0)
        return DecisionResponse(
            kind=request.kind,
            letter=letter,
            value=letter_value,
            probabilities=probabilities,
            letter_ok=True,
            backend=self.name,
            confidence=confidence,
            diagnostics={"missing_letters": missing},
        )


class HeuristicBackend:
    """关键词启发式后端：评测基线 + 决策层缺失时的兜底参照。"""

    def __init__(self, keyword_rules: Mapping[str, str]) -> None:
        """``keyword_rules``：候选值 -> 以空格分隔的关键词串。"""
        self.name = "heuristic"
        self._rules = dict(keyword_rules)

    def decide(self, request: DecisionRequest) -> Optional[DecisionResponse]:
        text = request.question.lower()
        scores = {
            name: sum(1 for kw in keywords.split() if kw and kw in text)
            for name, keywords in self._rules.items()
            if name in request.options
        }
        best = max(scores, key=lambda name: scores[name]) if scores else None
        if best is None or scores[best] == 0:
            return None
        hit_names = [name for name, score in scores.items() if score > 0]
        raw = {name: float(scores[name]) for name in hit_names}
        total = sum(raw.values())
        probabilities = {name: value / total for name, value in raw.items()}
        return DecisionResponse(
            kind=request.kind,
            letter=None,
            value=best,
            probabilities=probabilities,
            letter_ok=True,
            backend=self.name,
            confidence=probabilities[best],
            diagnostics={"keyword_scores": scores},
        )


class DecisionEngine:
    """决策门面：后端可插拔；后端缺失/不可信时返回 None（安全回退）。"""

    def __init__(self, backend: Optional[DecisionBackend] = None) -> None:
        self._backend = backend

    @property
    def available(self) -> bool:
        return self._backend is not None

    def decide(self, request: DecisionRequest) -> Optional[DecisionResponse]:
        if self._backend is None:
            return None
        response = self._backend.decide(request)
        if response is None:
            return None
        if not response.letter_ok:
            # noul/score 同样依赖字母作答；letter_ok=False 一律视作不可信。
            return None
        return response
