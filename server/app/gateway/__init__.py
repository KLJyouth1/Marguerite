"""玛格丽特模型网关（Marguerite Model Gateway）。

插件契约见 :mod:`app.gateway.channel`；内置渠道见 :mod:`app.gateway.channels`。
"""
from .api import router
from .db import migrate_gateway

__all__ = ["router", "migrate_gateway"]
