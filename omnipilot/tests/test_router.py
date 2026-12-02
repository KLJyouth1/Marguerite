"""三级路由单测：决策缺失安全回退、混合模式、Marguerite 预留接口。"""

from omnipilot.agent.router import DomainRouter, RouteMode, to_rpc_payload
from omnipilot.decision.schema import DecisionRequest, DecisionResponse


class _FixedEngine:
    """固定作答的假决策引擎。"""

    def __init__(self, value: str | None, confidence: float = 0.9, letter_ok: bool = True) -> None:
        self._value = value
        self._confidence = confidence
        self._letter_ok = letter_ok
        self.available = True

    def decide(self, request: DecisionRequest) -> DecisionResponse | None:
        if self._value is None:
            return None
        return DecisionResponse(
            kind=request.kind,
            letter=None,
            value=self._value,
            probabilities={self._value: self._confidence},
            letter_ok=self._letter_ok,
            confidence=self._confidence,
        )


def test_heuristic_hits_keyword() -> None:
    router = DomainRouter(engine=None)
    result = router.route("帮我剪辑这段视频", mode=RouteMode.HEURISTIC)
    assert result is not None and result.domain == "media" and result.source == "heuristic"


def test_heuristic_miss_returns_none_safely() -> None:
    router = DomainRouter(engine=None)
    assert router.route("今天天气怎么样", mode=RouteMode.HEURISTIC) is None


def test_decision_mode_without_engine_returns_none() -> None:
    """决策层缺失：安全返回 None，绝不硬猜（设计稿核心约束）。"""
    router = DomainRouter(engine=None)
    assert router.route("剪辑视频", mode=RouteMode.DECISION) is None


def test_hybrid_falls_back_to_heuristic_when_engine_missing() -> None:
    router = DomainRouter(engine=None)
    result = router.route("修复编译错误", mode=RouteMode.HYBRID)
    assert result is not None and result.source == "heuristic"


def test_decision_wins_in_hybrid_when_trusted() -> None:
    router = DomainRouter(engine=_FixedEngine("blender", confidence=0.93))
    result = router.route("渲染这个场景", mode=RouteMode.HYBRID)
    assert result is not None and result.source == "decision" and result.domain == "blender"


def test_low_confidence_decision_falls_back() -> None:
    router = DomainRouter(engine=_FixedEngine("media", confidence=0.2), min_confidence=0.5)
    result = router.route("渲染这个场景", mode=RouteMode.HYBRID)
    assert result is None or result.source == "heuristic"


def test_rpc_payload_is_plain_json() -> None:
    router = DomainRouter(engine=_FixedEngine("media"))
    result = router.route("剪辑视频", mode=RouteMode.DECISION)
    assert result is not None
    payload = to_rpc_payload(result)
    assert payload["domain"] == "media"
    assert isinstance(payload["probabilities"], dict)
    assert isinstance(payload["diagnostics"], dict)
