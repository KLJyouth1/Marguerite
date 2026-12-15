"""Marguerite 超脑 A6 证据库：对象存储接口（storage.py）。

设计依据：design.md §4 A6、§8 附 Noah 的决定——冷归档先放服务器本地，
同时提前开发配套的对象存储接口，方便以后接入。

- ``StorageBackend``：S3 兼容的协议（put/get/list/delete、桶与前缀、
  统一错误类型）。以后接真实对象存储时，后端实现换掉即可，
  调用方（retention.archive_to_cold）不用改。
- ``LocalFilesystemBackend``：服务器本地冷归档用的真实实现。
- ``S3Backend``：桩。接口完整，但方法体明确标“待接入真实凭据后启用”，
  不编造能用的假实现；调用任何方法都抛 ``NotImplementedError``。
- 凭据一律走 vault 加密：凭据只以 ``vault://``/``connector://``/
  ``secret://`` 引用形式出现，绝不在代码、配置示例或测试里放真实凭据；
  ``S3Backend`` 收到非引用形式的凭据参数直接拒绝。
"""

from __future__ import annotations

import os
from pathlib import Path
from typing import Optional, Protocol, runtime_checkable

__all__ = [
    "BucketNotFoundError",
    "LocalFilesystemBackend",
    "ObjectNotFoundError",
    "S3Backend",
    "StorageBackend",
    "StorageError",
    "StoragePermissionError",
]


class StorageError(Exception):
    """对象存储通用错误（调用方只须捕获这一层做降级/告警）。"""


class BucketNotFoundError(StorageError):
    """桶不存在。"""


class ObjectNotFoundError(StorageError):
    """对象不存在。"""


class StoragePermissionError(StorageError):
    """无权限读写该桶/对象（本地实现：路径不可写或不可读时抛）。"""


@runtime_checkable
class StorageBackend(Protocol):
    """S3 兼容的对象存储协议。

    约定：``bucket`` 是桶名，``key`` 是桶内对象键（可用 ``prefix/`` 前缀
    分层，如 ``cold-archive/2026-12-08.json``）；``data`` 一律 bytes。
    """

    def put(self, *, bucket: str, key: str, data: bytes) -> str:
        """写入对象，返回对象键（供调用方留审计回执）。"""
        ...

    def get(self, *, bucket: str, key: str) -> bytes:
        """读出对象；不存在抛 ``ObjectNotFoundError``。"""
        ...

    def list(self, *, bucket: str, prefix: str = "") -> list[str]:
        """列出桶内以 ``prefix`` 开头的对象键（按字典序）。"""
        ...

    def delete(self, *, bucket: str, key: str) -> None:
        """删除对象；不存在抛 ``ObjectNotFoundError``（不静默成功）。"""
        ...


def _check_bucket(bucket: str) -> None:
    if not bucket or not bucket.strip() or "/" in bucket or "\\" in bucket:
        raise ValueError(f"桶名无效：{bucket!r}")


def _check_key(key: str) -> None:
    """对象键校验：拒绝绝对路径与 ``..`` 穿越，本地后端据此防目录逃逸。"""
    if not key or not key.strip():
        raise ValueError("对象键不能为空")
    if key.startswith("/") or "\\" in key:
        raise ValueError(f"对象键无效：{key!r}")
    if any(part in ("..", "") for part in key.split("/")):
        raise ValueError(f"对象键含非法段：{key!r}")


class LocalFilesystemBackend:
    """服务器本地冷归档后端：把“桶”映射为根目录下的子目录。

    写盘用“先写临时文件再原子改名”，避免归档中途被读到半个文件。
    只做本地落盘，不做加密——加密由调用方经 vault（见 retention.py）
    在 put 之前完成，本后端收到什么就存什么。
    """

    def __init__(self, root: str | os.PathLike) -> None:
        self.root = Path(root)
        self.root.mkdir(parents=True, exist_ok=True)

    def _object_path(self, *, bucket: str, key: str) -> Path:
        _check_bucket(bucket)
        _check_key(key)
        return self.root / bucket / key

    def put(self, *, bucket: str, key: str, data: bytes) -> str:
        path = self._object_path(bucket=bucket, key=key)
        try:
            path.parent.mkdir(parents=True, exist_ok=True)
            tmp = path.with_suffix(path.suffix + ".tmp")
            tmp.write_bytes(data)
            os.replace(tmp, path)
        except OSError as exc:
            raise StoragePermissionError(
                f"本地归档写入失败 {bucket}/{key}：{exc}") from exc
        return key

    def get(self, *, bucket: str, key: str) -> bytes:
        path = self._object_path(bucket=bucket, key=key)
        if not path.is_file():
            raise ObjectNotFoundError(f"对象不存在：{bucket}/{key}")
        try:
            return path.read_bytes()
        except OSError as exc:
            raise StoragePermissionError(
                f"本地归档读取失败 {bucket}/{key}：{exc}") from exc

    def list(self, *, bucket: str, prefix: str = "") -> list[str]:
        _check_bucket(bucket)
        base = self.root / bucket
        if not base.is_dir():
            raise BucketNotFoundError(f"桶不存在：{bucket}")
        keys = []
        for path in sorted(base.rglob("*")):
            if path.is_file() and not path.name.endswith(".tmp"):
                rel = path.relative_to(base).as_posix()
                if rel.startswith(prefix):
                    keys.append(rel)
        return keys

    def delete(self, *, bucket: str, key: str) -> None:
        path = self._object_path(bucket=bucket, key=key)
        if not path.is_file():
            raise ObjectNotFoundError(f"对象不存在：{bucket}/{key}")
        try:
            path.unlink()
        except OSError as exc:
            raise StoragePermissionError(
                f"本地归档删除失败 {bucket}/{key}：{exc}") from exc


class S3Backend:
    """S3 兼容对象存储后端——桩，未接入。

    接口与 ``LocalFilesystemBackend`` 一致，但所有读写方法都抛
    ``NotImplementedError``，并在消息里写清启用条件。启用前须：
    1. 在 vault 中配好 S3 凭据，只存 ``vault://`` 引用；
    2. 按 ``StorageBackend`` 协议实现 put/get/list/delete；
    3. 跑通真实桶的读写测试后再上线。

    本文件不含任何真实凭据、不含任何能连上真实 S3 的代码——
    宁可明确标“未接入”，也不给一个看起来能用、实际是假的实现。
    """

    def __init__(self, bucket: str, *, endpoint: Optional[str] = None,
                 credential_ref: Optional[str] = None) -> None:
        _check_bucket(bucket)
        self.bucket = bucket
        self.endpoint = endpoint
        if credential_ref is not None and not credential_ref.startswith(
                ("vault://", "connector://", "secret://")):
            raise ValueError(
                "S3 凭据只接受 vault 引用（vault://…），不得传入明文凭据")
        self.credential_ref = credential_ref

    def _not_ready(self, method: str) -> NotImplementedError:
        return NotImplementedError(
            f"S3Backend.{method} 待接入真实凭据后启用：须先在 vault 中配置"
            " S3 凭据引用，再实现该方法并跑通真实桶读写测试")

    def put(self, *, bucket: str, key: str, data: bytes) -> str:
        raise self._not_ready("put")

    def get(self, *, bucket: str, key: str) -> bytes:
        raise self._not_ready("get")

    def list(self, *, bucket: str, prefix: str = "") -> list[str]:
        raise self._not_ready("list")

    def delete(self, *, bucket: str, key: str) -> None:
        raise self._not_ready("delete")
