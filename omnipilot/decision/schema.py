"""决策契约层：Choice / Noul / Score 三接口的字段与判分规则。

字段形状对齐官方 Jev ``example_request.json``（``choice{instructions,criteria}`` /
``noul`` / ``score{criteria:[levels]}``），便于将来把自训决策层替换成官方模型、
或把本契约交给 Marguerite 网关消费时，调用方零改动。

设计要点（来自《多模态模型训练改进与优化》）：

- ``build_prompt`` 是训练与推理**唯一**的提示构造来源（训练/推理同构）；
  数据管线必须复用它，不得另写提示模板。
- 候选渲染顺序 = 字母顺序 = gold 索引，三者严格同源同序。
- Score 判分取概率 argmax 等级精确匹配，**不得**把字母换算成浮点期望值再比
  （那是已被证伪的做法，会导致 score 任务准确率趋近 0）。
"""

from __future__ import annotations

from dataclasses import dataclass, field
from enum import Enum
from typing import Mapping, Optional, Protocol, Sequence

LETTERS: tuple[str, ...] = tuple("ABCDEFGH")

#: Noul 两类候选的固定顺序；训练数据与评测都必须使用同一顺序。
NOUL_OPTIONS: tuple[tuple[str, str], ...] = (
    ("true", "符合规则/有依据"),
    ("false", "不符合规则/无依据"),
)


class DecisionKind(str, Enum):
    """决策接口类型：choice 选一个 / noul 判是非 / score 给分数。"""

    CHOICE = "choice"
    NOUL = "noul"
    SCORE = "score"


@dataclass(frozen=True)
class DecisionRequest:
    """一次决策请求：问题 + 有序候选（选项, 说明）。"""

    kind: DecisionKind
    question: str
    criteria: tuple[tuple[str, str], ...]

    @property
    def options(self) -> tuple[str, ...]:
        """候选值（与字母 A/B/C 顺序严格一致）。"""
        return tuple(name for name, _ in self.criteria)

    @property
    def criteria_map(self) -> dict[str, str]:
        return dict(self.criteria)

    @staticmethod
    def choice(question: str, candidates: Sequence[str] | Mapping[str, str]) -> "DecisionRequest":
        """构造 Choice 请求；candidates 可以是纯值序列或 (值, 说明) 映射。"""
        if isinstance(candidates, Mapping):
            criteria = tuple(candidates.items())
        else:
            criteria = tuple((name, "") for name in candidates)
        if not 2 <= len(criteria) <= len(LETTERS):
            raise ValueError(f"候选数量须在 2..{len(LETTERS)} 之间，得到 {len(criteria)}")
        return DecisionRequest(kind=DecisionKind.CHOICE, question=question, criteria=criteria)

    @staticmethod
    def noul(question: str) -> "DecisionRequest":
        """构造 Noul 请求（true/false 两类，固定顺序）。"""
        return DecisionRequest(kind=DecisionKind.NOUL, question=question, criteria=NOUL_OPTIONS)

    @staticmethod
    def score(question: str, levels: Sequence[str]) -> "DecisionRequest":
        """构造 Score 请求；levels 必须给出且保持有序（等级语义）。"""
        if not 2 <= len(levels) <= len(LETTERS):
            raise ValueError(f"等级数量须在 2..{len(LETTERS)} 之间，得到 {len(levels)}")
        criteria = tuple((level, f"等级 {index}") for index, level in enumerate(levels))
        return DecisionRequest(kind=DecisionKind.SCORE, question=question, criteria=criteria)


def render_options(request: DecisionRequest) -> str:
    """把候选渲染成带字母前缀的选项列表。"""
    return "\n".join(
        f"{LETTERS[index]}. {name}" + (f" — {desc}" if desc else "")
        for index, (name, desc) in enumerate(request.criteria)
    )


def build_prompt(request: DecisionRequest) -> str:
    """构造决策提示（训练与推理同构的唯一来源）。"""
    return (
        f"{request.question}\n\nOptions:\n{render_options(request)}\n\n"
        f"Answer with only the option letter ("
        + ", ".join(LETTERS[: len(request.criteria)])
        + ")."
    )


def letter_for_value(request: DecisionRequest, value: str) -> str:
    """gold 值 -> 字母；与渲染顺序同源同序。"""
    options = request.options
    if value not in options:
        raise KeyError(f"gold 值 {value!r} 不在候选 {options} 中")
    return LETTERS[options.index(value)]


def gold_letter(request: DecisionRequest, gold: str) -> str:
    return letter_for_value(request, gold)


def value_for_letter(request: DecisionRequest, letter: str) -> Optional[str]:
    """字母 -> 候选值；越界或非法字母返回 None（诚实失败，不猜）。"""
    letter = letter.strip().upper()
    index = LETTERS.index(letter) if letter in LETTERS else -1
    if 0 <= index < len(request.criteria):
        return request.options[index]
    return None


def answer_letter(response: "DecisionResponse") -> Optional[str]:
    return response.letter


@dataclass(frozen=True)
class DecisionResponse:
    """一次决策的作答与诊断。

    ``letter_ok=False`` 表示模型没有按字母约定作答（例如首 token 是候选原文或
    推理词 ``We``/``First``）——此时概率不可信，调用方必须当作失败处理，
    绝不能按字母硬匹配后假装成功。
    """

    kind: DecisionKind
    letter: Optional[str]
    value: Optional[str]
    probabilities: Mapping[str, float] = field(default_factory=dict)
    letter_ok: bool = False
    backend: str = ""
    confidence: float = 0.0
    diagnostics: Mapping[str, object] = field(default_factory=dict)


class DecisionBackend(Protocol):
    """可插拔决策后端：返回 ``None`` 表示不可信/缺失，调用方安全回退。"""

    name: str

    def decide(self, request: DecisionRequest) -> Optional[DecisionResponse]:
        ...


def is_correct(request: DecisionRequest, response: Optional[DecisionResponse], gold: str) -> bool:
    """判分：候选值精确匹配（choice/noul），score 同样取 argmax 等级精确匹配。

    字母 -> 值的还原已在作答侧完成（``value_for_letter``）；此处按值比较，
    因此启发式后端（只有 value）与字母后端（只有 letter 的会被 ``letter_ok``
    闸门拦下）口径一致。``response is None``（后端缺失/不可信）一律判错——
    绝不给缺考者记满分。
    """
    if response is None or not response.letter_ok or response.value is None:
        return False
    return response.value == gold
