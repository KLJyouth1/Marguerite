"""``code_freshness`` 的口径测试：把「进程 vs 磁盘」判定钉成可复现的读数。"""

from __future__ import annotations

import os

from opensquilla.gateway.code_freshness import (
    CachedProbe,
    newest_source_mtime,
    newer_source_files,
    staleness,
)


def _write(path, mtime: float) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("x = 1\n", encoding="utf-8")
    os.utime(path, (mtime, mtime))


def test_newest_source_mtime_ignores_non_python(tmp_path):
    _write(tmp_path / "a.py", 1000.0)
    _write(tmp_path / "b.py", 2000.0)
    _write(tmp_path / "notes.md", 9000.0)
    assert newest_source_mtime(tmp_path) == 2000.0


def test_newest_source_mtime_skips_cache_dirs(tmp_path):
    _write(tmp_path / "pkg" / "mod.py", 1000.0)
    _write(tmp_path / "pkg" / "__pycache__" / "mod.cpython-312.pyc.py", 9000.0)
    assert newest_source_mtime(tmp_path) == 1000.0
    assert newest_source_mtime(tmp_path / "empty-nonexistent") is None


def test_process_newer_than_code_is_not_stale(tmp_path):
    _write(tmp_path / "a.py", 1000.0)
    verdict = staleness(tmp_path, started_at=2000.0)
    assert verdict["stale"] is False
    assert verdict["newer_files"] == []
    assert verdict["code_newest_mtime"] == 1000.0


def test_code_newer_than_process_is_stale_and_lists_files(tmp_path):
    _write(tmp_path / "old.py", 1000.0)
    _write(tmp_path / "gateway" / "rpc_new.py", 5000.0)
    verdict = staleness(tmp_path, started_at=2000.0)
    assert verdict["stale"] is True
    assert verdict["code_newest_mtime"] == 5000.0
    assert verdict["newer_files"] == [os.path.join("gateway", "rpc_new.py")]


def test_grace_window_absorbs_startup_race(tmp_path):
    # 启动瞬间读到的 mtime 可能比 _start_time 晚一点点（导入耗时），
    # 1.0s 的差在 2s 宽限内不算陈旧。
    _write(tmp_path / "app.py", 2001.0)
    assert staleness(tmp_path, started_at=2000.0)["stale"] is False
    assert staleness(tmp_path, started_at=1990.0)["stale"] is True


def test_newer_source_files_is_capped(tmp_path):
    for i in range(9):
        _write(tmp_path / f"f{i}.py", 5000.0 + i)
    hits = newer_source_files(tmp_path, since=4000.0, cap=3)
    assert len(hits) == 3


def test_cached_probe_reuses_verdict_within_ttl_then_refreshes(tmp_path):
    _write(tmp_path / "a.py", 1000.0)
    probe = CachedProbe(tmp_path, started_at=2000.0, ttl_secs=30.0)
    assert probe.get(now=100.0)["stale"] is False

    # TTL 内改盘：仍读缓存（避免每 2s 的 /ready 都去遍历 1000+ 文件）
    _write(tmp_path / "b.py", 5000.0)
    assert probe.get(now=110.0)["stale"] is False

    # TTL 过期后才重新判定
    assert probe.get(now=200.0)["stale"] is True
