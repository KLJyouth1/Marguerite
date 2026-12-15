"""裂隙行动（RIFT STRIKE）官网管控面。

签名信封契约（与 signing.py 同一规则）：

* 负载 ``payload`` 的规范字节（canonical bytes）=::

      json.dumps(payload, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")

* 签名 = Ed25519 私钥对上述 canonical bytes 的签名，响应中以标准 Base64 表示。
* 信封 = ``{"payload": {...}, "alg": "ed25519", "key_id": "...", "signature": "<base64>"}``。
* ``key_id`` 默认取原始公钥字节 sha256 的前 16 个十六进制字符，可用环境变量
  ``RIFT_SIGNING_KEY_ID`` 覆盖。

实现复用官网既有账号（multitenant）与积分/对局（ecosystem）能力，不复制第二套。
"""
from __future__ import annotations

__all__ = ["signing", "service", "api"]
