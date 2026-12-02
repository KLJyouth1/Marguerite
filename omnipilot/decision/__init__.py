"""决策层：Choice / Noul / Score 契约 + 可插拔后端 + 主动求知回路。"""

from omnipilot.decision.schema import (
    LETTERS,
    DecisionBackend,
    DecisionKind,
    DecisionRequest,
    DecisionResponse,
    answer_letter,
    build_prompt,
    gold_letter,
    is_correct,
    render_options,
    value_for_letter,
)
from omnipilot.decision.engine import DecisionEngine, HeuristicBackend, LetterLogitBackend
from omnipilot.decision.active import ActiveInquirer, ActiveOutcome
from omnipilot.decision.external_search import SearchFn, SearchResult

__all__ = [
    "LETTERS",
    "DecisionBackend",
    "DecisionKind",
    "DecisionRequest",
    "DecisionResponse",
    "DecisionEngine",
    "HeuristicBackend",
    "LetterLogitBackend",
    "ActiveInquirer",
    "ActiveOutcome",
    "SearchFn",
    "SearchResult",
    "answer_letter",
    "build_prompt",
    "gold_letter",
    "is_correct",
    "render_options",
    "value_for_letter",
]
