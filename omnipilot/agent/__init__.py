"""智能体侧集成：三级路由（决策层可缺失、可回退）。"""

from omnipilot.agent.router import (
    DOMAIN_KEYWORDS,
    RouteMode,
    RouteResult,
    DomainRouter,
    to_rpc_payload,
)

__all__ = ["DOMAIN_KEYWORDS", "RouteMode", "RouteResult", "DomainRouter", "to_rpc_payload"]
