"""Marguerite 超脑 A6 证据库：保留期策略 + 定期链校验 + 追加只写权限。

设计依据：design.md §4 A6、§8 附 Noah 的决定——热数据 180 天；
冷归档先放服务器本地；同时提前开发对象存储接口（见 storage.py）。

- 热数据：180 天内的审计 / 追踪数据留在热库（SQLite）里。
- 冷归档：超过 180 天的数据加密备份到服务器本地（经 storage.py 的
  LocalFilesystemBackend 落盘）。加密一律走 vault（GW_SECRET_KEY 信封
  加密，``seal()``/``open_sealed()``）：本模块不自造加密、不把密钥当
  参数传——调用方须传入 ``encrypt`` 可调用对象；不传就拒绝归档，
  绝不把明文当“归档”写下去。
- 定期链校验：定时任务调 ``verify_chain_task()`` 跑 ``verify_chain()``，
  链断裂立即调告警回调（回调由调用方接 A8 告警通道，本模块不发邮件、
  不直接调外部服务，只把告警事实交出去）。
- 追加只写：证据文件去写权限（0o440）。诚实说明：这只是文件权限层
  的硬化，不是内核级不可变（``chattr +a`` 须 root 且不在本模块做）；
  真正的防删改靠哈希链 + 异地备份。
"""

from __future__ import annotations

import os
import stat
from dataclasses import dataclass
from datetime import datetime, timedelta, timezone
from pathlib import Path
from typing import Any, Callable, Optional

__all__ = [
    "HOT_RETENTION_DAYS",
    "RetentionPolicy",
    "archive_to_cold",
    "cutoff",
    "is_expired",
    "make_append_only",
    "partition_by_retention",
    "verify_chain_task",
]

# Noah 已定（2026-12-08 22:59）：热数据 180 天。
HOT_RETENTION_DAYS = 180


def _as_aware(moment: datetime) -> datetime:
    if moment.tzinfo is None:
        return moment.replace(tzinfo=timezone.utc)
    return moment


def _parse_created_at(value: Any) -> datetime:
    if isinstance(value, datetime):
        return _as_aware(value)
    parsed = datetime.fromisoformat(str(value))
    return _as_aware(parsed)


@dataclass(frozen=True)
class RetentionPolicy:
    """保留期策略（可配，但默认值就是 Noah 定下的口径）。"""

    hot_days: int = HOT_RETENTION_DAYS
    cold_archive_prefix: str = "cold-archive"

    def __post_init__(self) -> None:
        if self.hot_days <= 0:
            raise ValueError(f"热数据保留天数须 > 0，收到 {self.hot_days}")


def cutoff(*, now: Optional[datetime] = None,
           hot_days: int = HOT_RETENTION_DAYS) -> datetime:
    """热数据截止点：早于该时间点的数据应进冷归档。"""
    moment = _as_aware(now or datetime.now(timezone.utc))
    return moment - timedelta(days=hot_days)


def is_expired(created_at: Any, *, now: Optional[datetime] = None,
               hot_days: int = HOT_RETENTION_DAYS) -> bool:
    """一条记录是否已过热保留期（严格早于截止点才算过期，边界当天保留）。"""
    return _parse_created_at(created_at) < cutoff(now=now, hot_days=hot_days)


def partition_by_retention(records: list[dict], *,
                           now: Optional[datetime] = None,
                           hot_days: int = HOT_RETENTION_DAYS) -> dict:
    """按保留期分流：返回 ``{"hot": [...], "cold": [...]}``。
    记录须有 ``created_at`` 字段（ISO 字符串或 datetime）；缺字段直接抛错，
    不把无法定性的记录默认归到任何一边。"""
    hot, cold = [], []
    for record in records:
        if "created_at" not in record:
            raise ValueError(f"记录缺 created_at，无法定保留期：{record!r:.120}")
        (cold if is_expired(record["created_at"], now=now,
                            hot_days=hot_days) else hot).append(record)
    return {"hot": hot, "cold": cold}


def archive_to_cold(records: list[dict], *, backend, bucket: str,
                    key: str, encrypt: Callable[[bytes], bytes],
                    policy: Optional[RetentionPolicy] = None) -> dict:
    """把一批过期记录加密后写进冷归档（服务器本地，见 storage.py）。

    ``backend`` 须是 StorageBackend（put/get/list/delete）；``encrypt``
    是调用方传入的 vault 信封加密可调用对象（输入明文 bytes，返回密文
    bytes）。``encrypt`` 为 None 时直接拒绝——不写明文归档，不留
    “先明文、以后再加密”的口子。返回写盘回执（桶、前缀、键、条数），
    回执里不含任何记录内容与密钥信息。
    """
    if encrypt is None:
        raise ValueError("冷归档须经 vault 加密：调用方须传入 encrypt，"
                         "不写明文归档")
    policy = policy or RetentionPolicy()
    import json

    plaintext = json.dumps(records, ensure_ascii=False,
                           sort_keys=True).encode("utf-8")
    ciphertext = encrypt(plaintext)
    if not isinstance(ciphertext, (bytes, bytearray)):
        raise ValueError("encrypt 须返回 bytes 密文")
    backend.put(bucket=bucket,
                key=f"{policy.cold_archive_prefix}/{key}",
                data=bytes(ciphertext))
    return {"bucket": bucket,
            "key": f"{policy.cold_archive_prefix}/{key}",
            "records": len(records), "encrypted": True}


def verify_chain_task(log, *, alert: Callable[[dict], None]) -> dict:
    """定期链校验任务：跑 ``log.verify()``（Guardian AuditLog.verify_chain），
    通过返回 ``{"ok": True, ...}``；断裂立即调 ``alert`` 回调告警并返回
    ``{"ok": False, "broken_at": <id>, "alerted": True}``。

    ``log`` 只需有 ``verify() -> (bool, broken_id|None)``（AuditLog 满足）；
    ``alert`` 是调用方接 A8 告警通道的回调，本模块不决定告警发去哪。
    """
    ok, broken_at = log.verify()
    result = {"ok": ok, "broken_at": broken_at, "alerted": False}
    if not ok:
        alert({"name": "audit_chain_broken", "service": "superbrain-evidence",
               "detail": f"审计哈希链断裂于 id={broken_at}，须立即核查，"
                         "不要先清理日志"})
        result["alerted"] = True
    return result


def make_append_only(path: str | os.PathLike) -> dict:
    """把证据文件设为追加只写（去写权限：0o440）。

    只改权限位；调用方须在写入完成后调本函数。返回改前改后的权限位，
    供调用方留审计记录。注意：这不是 ``chattr +a`` 内核不可变，
    防删改的真正依靠仍是哈希链 + 异地备份。
    """
    target = Path(path)
    if not target.is_file():
        raise ValueError(f"不是文件，无法设追加只写：{target}")
    before = stat.S_IMODE(target.stat().st_mode)
    target.chmod(0o440)
    after = stat.S_IMODE(target.stat().st_mode)
    return {"path": str(target), "mode_before": oct(before),
            "mode_after": oct(after),
            "append_only": after & 0o222 == 0}


def check_append_only(path: str | os.PathLike) -> bool:
    """检查文件是否处于追加只写权限态（无任何写权限位）。"""
    target = Path(path)
    return target.is_file() and stat.S_IMODE(target.stat().st_mode) & 0o222 == 0
