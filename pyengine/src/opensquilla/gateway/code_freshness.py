"""判定「正在运行的侧车进程」是否落后于磁盘上的代码。

为什么需要它：桌面壳为了不抢锁，会**复用**一个已在运行的侧车（见
``core/src/pyengine/sidecar.rs`` 的 attach 路径）。复用是特性，但代价是：
改了 pyengine 的 RPC、重启了桌面壳，新接口依旧不生效 —— 因为回答请求的
还是那个跑着旧字节的老进程。现场表现是「代码明明改了、调用还是 404 /
未知方法」，而所有健康检查都是绿的。

这里只做**检测与播报**，不自动杀进程：进程里可能有在飞的 turn，自动重启
属于产品决策，不该由一个探针替用户决定。

口径：
- ``started_at``：进程启动时刻（``app.py`` 的 ``_start_time``）。
- ``code_newest_mtime``：源码树里最新的 ``*.py`` 的 mtime。
- 两者相差超过 ``grace`` 秒即判 ``stale``：正常启动时两者相差不会超过
  一个 import 的时间；只有「启动后磁盘又被改过」才会拉开。
"""

from __future__ import annotations

import os
import time
from pathlib import Path

#: 启动到「读到最新 mtime」之间允许的抖动。文件系统时间戳精度、
#: 导入 1000+ 个模块本身的耗时都在这个量级。
DEFAULT_GRACE_SECS = 2.0

#: 这些目录里没有「会影响进程行为」的源码，遍历时直接跳过。
SKIP_DIR_NAMES = frozenset(
    {"__pycache__", ".pytest_cache", ".mypy_cache", ".ruff_cache", "node_modules"}
)


def newest_source_mtime(root: Path) -> float | None:
    """返回 ``root`` 下所有 ``*.py`` 里最新的 mtime（秒）；空树返回 ``None``。"""

    newest: float | None = None
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = [d for d in dirnames if d not in SKIP_DIR_NAMES]
        for name in filenames:
            if not name.endswith(".py"):
                continue
            try:
                mtime = os.stat(os.path.join(dirpath, name)).st_mtime
            except OSError:
                continue
            if newest is None or mtime > newest:
                newest = mtime
    return newest


def newer_source_files(root: Path, since: float, cap: int = 5) -> list[str]:
    """列出 mtime 晚于 ``since`` 的源文件（相对路径），最多 ``cap`` 个。"""

    hits: list[str] = []
    for dirpath, dirnames, filenames in os.walk(root):
        dirnames[:] = [d for d in dirnames if d not in SKIP_DIR_NAMES]
        for name in filenames:
            if not name.endswith(".py"):
                continue
            path = os.path.join(dirpath, name)
            try:
                mtime = os.stat(path).st_mtime
            except OSError:
                continue
            if mtime > since:
                try:
                    hits.append(str(Path(path).relative_to(root)))
                except ValueError:
                    hits.append(path)
                if len(hits) >= cap:
                    return sorted(hits)
    return sorted(hits)


def staleness(
    root: Path,
    started_at: float,
    *,
    grace: float = DEFAULT_GRACE_SECS,
    cap: int = 5,
) -> dict[str, object]:
    """判定结论。字段名与 ``/ready`` 回包一致，便于端到端断言。"""

    newest = newest_source_mtime(root)
    if newest is None:
        return {
            "stale": False,
            "started_at": round(started_at, 3),
            "code_newest_mtime": None,
            "newer_files": [],
        }
    stale = newest > started_at + grace
    return {
        "stale": stale,
        "started_at": round(started_at, 3),
        "code_newest_mtime": round(newest, 3),
        "newer_files": newer_source_files(root, started_at + grace, cap=cap) if stale else [],
    }


class CachedProbe:
    """带 TTL 的结论缓存。

    ``/ready`` 每 2s 被 Rust 守护任务探一次，而遍历 1000+ 个文件不该每 2s 跑
    一遍；30s 的陈旧窗口对「改了代码要不要重启」这个判断完全够用。
    """

    def __init__(self, root: Path, started_at: float, ttl_secs: float = 30.0) -> None:
        self._root = root
        self._started_at = started_at
        self._ttl = ttl_secs
        self._at = 0.0
        self._verdict: dict[str, object] | None = None

    def get(self, now: float | None = None) -> dict[str, object]:
        now = time.time() if now is None else now
        if self._verdict is not None and now - self._at < self._ttl:
            return self._verdict
        self._verdict = staleness(self._root, self._started_at)
        self._at = now
        return self._verdict
