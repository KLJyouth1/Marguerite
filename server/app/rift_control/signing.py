"""Ed25519 签名信封：裂隙行动官方管控负载的签名与公钥发布。

规范字节规则（公告给客户端的唯一签名口径）：

* ``canonical_bytes = json.dumps(payload, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")``
* 签名算法：Ed25519（RFC 8032）。签名对象是上面的 canonical bytes；
  响应中的 ``signature`` 是签名的标准 Base64（非 URL-safe）。
* 响应信封结构::

      {"payload": {...}, "alg": "ed25519", "key_id": "...", "signature": "<base64>"}

* ``key_id``：环境变量 ``RIFT_SIGNING_KEY_ID`` 非空时取该值；否则取原始公钥字节
  （Ed25519 raw 32 bytes）的 sha256 十六进制摘要前 16 个字符。
* 公钥发布接口 ``GET /api/v1/rift/pubkey`` 返回同一把密钥的 ``key_id``、
  ``public_key_pem``（SubjectPublicKeyInfo PEM）与 ``public_key_b64``（原始 32 字节公钥的标准 Base64）。

私钥文件位置：

* 优先环境变量 ``RIFT_SIGNING_KEY_FILE``；
* 否则默认在服务端数据目录下：SQLite 部署取数据库文件所在目录（生产默认
  ``server/data``），MySQL 等无本地库路径时取 ``server/data``；文件名为
  ``rift-ed25519.pem``。
* 文件缺失时生成新的 Ed25519 私钥 PEM（PKCS#8, 无口令）并以 0600 权限落盘，
  仅用于开发便利；生产部署应显式提供 ``RIFT_SIGNING_KEY_FILE`` 并保护该文件。
  密钥文件绝不入库、绝不签入版本库。
"""
from __future__ import annotations

import base64
from dataclasses import dataclass
import hashlib
import json
import os
from pathlib import Path
import threading
from typing import Any

from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey

from ..config import ROOT

ALG = "ed25519"
KEY_FILENAME = "rift-ed25519.pem"
KEY_FILE_ENV = "RIFT_SIGNING_KEY_FILE"
KEY_ID_ENV = "RIFT_SIGNING_KEY_ID"

_LOCK = threading.Lock()
_CACHE: dict[str, "_KeyBundle"] = {}


@dataclass(frozen=True)
class _KeyBundle:
    private_key: Ed25519PrivateKey
    public_key_pem: str
    public_key_b64: str
    default_key_id: str


def canonical_bytes(payload: Any) -> bytes:
    """签名/验签共用的规范字节（规则见模块 docstring）。"""
    return json.dumps(
        payload, sort_keys=True, separators=(",", ":"), ensure_ascii=False,
    ).encode("utf-8")


def signing_key_path(settings: Any | None = None) -> Path:
    override = os.environ.get(KEY_FILE_ENV, "").strip()
    if override:
        return Path(override)
    database_url = str(getattr(settings, "database_url", "") or "")
    prefix = "sqlite:///"
    if database_url.startswith(prefix):
        database_path = database_url[len(prefix):]
        if database_path:
            parent = Path(database_path).parent
            if str(parent):
                return parent / KEY_FILENAME
    return ROOT / "data" / KEY_FILENAME


def _bundle_from_private_key(private_key: Ed25519PrivateKey) -> _KeyBundle:
    public_key = private_key.public_key()
    public_raw = public_key.public_bytes(
        serialization.Encoding.Raw, serialization.PublicFormat.Raw,
    )
    public_pem = public_key.public_bytes(
        serialization.Encoding.PEM, serialization.PublicFormat.SubjectPublicKeyInfo,
    ).decode("ascii")
    return _KeyBundle(
        private_key=private_key,
        public_key_pem=public_pem,
        public_key_b64=base64.b64encode(public_raw).decode("ascii"),
        default_key_id=hashlib.sha256(public_raw).hexdigest()[:16],
    )


def _load_private_key(path: Path) -> Ed25519PrivateKey:
    data = path.read_bytes()
    key = serialization.load_pem_private_key(data, password=None)
    if not isinstance(key, Ed25519PrivateKey):
        raise RuntimeError(f"签名私钥不是 Ed25519 密钥: {path}")
    return key


def _generate_private_key_file(path: Path) -> Ed25519PrivateKey:
    path.parent.mkdir(parents=True, exist_ok=True)
    private_key = Ed25519PrivateKey.generate()
    pem = private_key.private_bytes(
        serialization.Encoding.PEM,
        serialization.PrivateFormat.PKCS8,
        serialization.NoEncryption(),
    )
    try:
        fd = os.open(str(path), os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    except FileExistsError:
        # 另一个线程/进程先创建完成：直接读取已有密钥，不覆盖。
        return _load_private_key(path)
    try:
        with os.fdopen(fd, "wb") as handle:
            handle.write(pem)
    except Exception:
        try:
            path.unlink()
        except OSError:
            pass
        raise
    try:
        os.chmod(path, 0o600)
    except OSError:
        # Windows 等平台可能不支持完整 POSIX 权限位；创建时已按 0600 请求。
        pass
    return private_key


def _get_bundle(settings: Any | None = None) -> _KeyBundle:
    path = signing_key_path(settings)
    cache_key = str(path.resolve()) if path.is_absolute() else str(path)
    with _LOCK:
        cached = _CACHE.get(cache_key)
        if cached is not None:
            return cached
        if path.is_file():
            private_key = _load_private_key(path)
        else:
            private_key = _generate_private_key_file(path)
        bundle = _bundle_from_private_key(private_key)
        _CACHE[cache_key] = bundle
        return bundle


def key_id(settings: Any | None = None) -> str:
    override = os.environ.get(KEY_ID_ENV, "").strip()
    if override:
        return override
    return _get_bundle(settings).default_key_id


def sign_envelope(payload: dict, settings: Any | None = None) -> dict:
    """对 payload 签名并返回标准信封；payload 原样嵌套在 "payload" 字段。"""
    bundle = _get_bundle(settings)
    signature = bundle.private_key.sign(canonical_bytes(payload))
    return {
        "payload": payload,
        "alg": ALG,
        "key_id": key_id(settings),
        "signature": base64.b64encode(signature).decode("ascii"),
    }


def public_key_info(settings: Any | None = None) -> dict:
    bundle = _get_bundle(settings)
    return {
        "key_id": key_id(settings),
        "alg": ALG,
        "public_key_pem": bundle.public_key_pem,
        "public_key_b64": bundle.public_key_b64,
    }
