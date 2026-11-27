"""对外商业化层：品牌模型目录、订阅权益与 Token 商品。

与 ``gateway`` 的分工：
* ``gateway`` 管真实渠道、上游凭证、计量与预扣——**只对内**；
* ``commerce`` 管对外身份、版本、价格与商品——**只对外**。

两者共用同一个 ``Database``，但表前缀与响应面严格分开。
"""
from .api import router
from .db import migrate_storefront

__all__ = ["router", "migrate_storefront"]
