"""三级路由：heuristic / decision / hybrid，模型缺失时安全回退。

设计稿约束：决策层不可信（后端缺失、letter_ok=False、置信度过低）时**必须**
回退到关键词启发式，而不是硬猜一个域。返回值 ``None`` 表示两级都无法判定，
由上层按「不确定」处理（可接 decision.active 主动求知回路）。

接口为 Marguerite 消费预留：``to_rpc_payload`` 把 RouteResult 序列化成
可放进网关 RPC 的纯 JSON 形状。
"""

from __future__ import annotations

from dataclasses import asdict, dataclass, field
from enum import Enum
from typing import Any, Mapping, Optional

from omnipilot.decision.engine import HeuristicBackend
from omnipilot.decision.engine import DecisionEngine
from omnipilot.decision.schema import DecisionRequest, DecisionResponse

#: 工具域关键词（与设计稿口径一致：code/media/office/browser/blender/system）。
DOMAIN_KEYWORDS: dict[str, str] = {
    "code": "file_ code_ git_ 代码 文件 代码库 编译 调试 重构",
    "media": "media_ 视频 音频 剪辑 转码 播放 图片 压缩",
    "office": "office_ 文档 表格 幻灯片 word excel ppt 邮件 报告",
    "browser": "browser_ 网页 浏览 搜索 链接 网站 登录 网上",
    "blender": "blender_ 3d 建模 渲染 材质 网格 骨骼 动画",
    "system": "sys_ 系统 进程 设置 截图 剪贴板 音量 网络 安装",
}


class RouteMode(str, Enum):
    """路由模式：纯启发式 / 纯决策 / 混合（决策优先，启发式兜底）。"""

    HEURISTIC = "heuristic"
    DECISION = "decision"
    HYBRID = "hybrid"


@dataclass(frozen=True)
class RouteResult:
    """一次路由的结果与来源。``source`` 标明判定来自决策层还是启发式。"""

    domain: str
    source: str
    probabilities: Mapping[str, float] = field(default_factory=dict)
    confidence: float = 0.0
    diagnostics: Mapping[str, Any] = field(default_factory=dict)


def to_rpc_payload(result: RouteResult) -> dict[str, Any]:
    """序列化为 Marguerite 网关可直接消费的 JSON 形状（预留接口）。"""
    payload = asdict(result)
    payload["probabilities"] = dict(result.probabilities)
    payload["diagnostics"] = dict(result.diagnostics)
    return payload


class DomainRouter:
    """heuristic / decision / hybrid 三级路由。"""

    def __init__(
        self,
        engine: Optional[DecisionEngine] = None,
        keyword_rules: Optional[Mapping[str, str]] = None,
        min_confidence: float = 0.5,
    ) -> None:
        self._engine = engine
        self._heuristic = HeuristicBackend(keyword_rules or DOMAIN_KEYWORDS)
        self._min_confidence = min_confidence

    def route(self, query: str, mode: RouteMode = RouteMode.HYBRID) -> Optional[RouteResult]:
        if mode is RouteMode.HEURISTIC:
            return self._route_heuristic(query)
        if mode is RouteMode.DECISION:
            return self._route_decision(query)
        decision = self._route_decision(query)
        if decision is not None:
            return decision
        return self._route_heuristic(query)

    def _route_heuristic(self, query: str) -> Optional[RouteResult]:
        request = DecisionRequest.choice(query, list(DOMAIN_KEYWORDS))
        response = self._heuristic.decide(request)
        if response is None or response.value is None:
            return None
        return RouteResult(
            domain=response.value,
            source="heuristic",
            probabilities=dict(response.probabilities),
            confidence=response.confidence,
            diagnostics=dict(response.diagnostics),
        )

    def _route_decision(self, query: str) -> Optional[RouteResult]:
        if self._engine is None or not self._engine.available:
            # 决策层缺失：安全回退（返回 None 由调用方降级），绝不硬猜。
            return None
        request = DecisionRequest.choice(query, list(DOMAIN_KEYWORDS))
        response: Optional[DecisionResponse] = self._engine.decide(request)
        if response is None or response.value is None:
            return None
        if response.confidence < self._min_confidence:
            return None
        return RouteResult(
            domain=response.value,
            source="decision",
            probabilities=dict(response.probabilities),
            confidence=response.confidence,
            diagnostics=dict(response.diagnostics),
        )
