"""玛格丽特桌面端左侧边栏市场（Marketplace）。"""
from .api import router
from .db import migrate_marketplace

__all__ = ["router", "migrate_marketplace"]
