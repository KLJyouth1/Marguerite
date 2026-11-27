"""Agent 记忆子系统测试：来源强制、版本历史、过期、任务驻留、上下文缓存命中、影响域。"""

from __future__ import annotations

import time
from pathlib import Path

import pytest

from opensquilla.memory.agent_memory import AgentMemory, memory_root


def test_memory_root_follows_sidecar_home(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.delenv("MARGUERITE_AGENT_MEMORY_DB", raising=False)
    monkeypatch.delenv("MARGUERITE_HOME", raising=False)
    monkeypatch.setenv("OPENSQUILLA_STATE_DIR", str(tmp_path / "state"))
    assert memory_root() == tmp_path / "state" / "memory" / "agent_memory.db"


def test_memory_root_explicit_env_wins(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    target = tmp_path / "custom" / "mem.db"
    monkeypatch.setenv("MARGUERITE_AGENT_MEMORY_DB", str(target))
    monkeypatch.setenv("OPENSQUILLA_STATE_DIR", str(tmp_path / "state"))
    assert memory_root() == target


def _memory(tmp_path: Path) -> AgentMemory:
    return AgentMemory(tmp_path / "agent_memory.db")

def test_put_requires_source(tmp_path: Path) -> None:
    memory = _memory(tmp_path)
    with pytest.raises(ValueError):
        memory.put("fact", "标题", "正文", source_kind="session", source_ref="")
    with pytest.raises(ValueError):
        memory.put("fact", "标题", "正文", source_kind="bogus", source_ref="x")
    memory.close()


def test_put_dedupes_identical_content(tmp_path: Path) -> None:
    memory = _memory(tmp_path)
    first = memory.put(
        "fact",
        "网关端口",
        "回环网关默认 18790",
        source_kind="file",
        source_ref="core/src/gateway/mod.rs",
    )
    second = memory.put(
        "fact",
        "网关端口",
        "回环网关默认 18790",
        source_kind="file",
        source_ref="core/src/gateway/mod.rs",
    )
    assert first["created"] is True
    assert second["deduped"] is True
    assert second["version"] == 1
    assert memory.stats()["total"] == 1
    memory.close()


def test_version_history_and_provenance(tmp_path: Path) -> None:
    memory = _memory(tmp_path)
    created = memory.put(
        "decision",
        "索引落在侧车",
        "因为 Rust 网关对未知 /api 会转发给侧车",
        source_kind="session",
        source_ref="session:abc#turn:3",
        source_session="abc",
        source_turn="3",
        actor="agent",
    )
    item_id = created["id"]
    memory.update(item_id, body="改：增量构建 + FTS5", actor="user", reason="用户要求增量")
    item = memory.get(item_id)
    assert item["version"] == 2
    assert item["history"], "旧版本必须留档"
    assert item["history"][0]["body"].startswith("因为 Rust 网关")
    assert item["provenance"]["sourceRef"] == "session:abc#turn:3"
    assert item["provenance"]["createdBy"] == "agent"
    assert item["provenance"]["updatedBy"] == "user"
    memory.close()


def test_sweep_marks_expired_and_excludes_from_context(tmp_path: Path) -> None:
    memory = _memory(tmp_path)
    stale = memory.put(
        "ephemeral",
        "临时观察",
        "这条很快过期",
        source_kind="session",
        source_ref="session:x",
        ttl_seconds=-5,
    )
    fresh = memory.put(
        "fact",
        "稳定事实",
        "这条不过期",
        source_kind="file",
        source_ref="README.md",
        ttl_seconds=None,
    )
    result = memory.sweep()
    assert result["expired"] >= 1
    assert memory.get(stale["id"])["status"] == "expired"
    assert memory.get(fresh["id"])["status"] == "active"
    listing = memory.list_items()
    assert [item["id"] for item in listing["items"]] == [fresh["id"]]
    memory.close()


def test_task_state_and_context_cache_hit(tmp_path: Path) -> None:
    memory = _memory(tmp_path)
    code_a = tmp_path / "a.py"
    code_a.write_text("print('a')\n", encoding="utf-8")
    stat = code_a.stat()
    memory.put_task_state(
        "task-1",
        project="demo",
        phase="实施",
        summary="把索引接进侧车",
        files=[{"path": str(code_a), "sha": "abc", "mtime": stat.st_mtime, "size": stat.st_size}],
        decisions=["复用 ArtifactStore"],
        next_steps=["接前端"],
    )
    memory.put(
        "fact",
        "侧车路由注册点",
        "app.py 的 register_*_routes",
        source_kind="file",
        source_ref="pyengine/src/opensquilla/gateway/app.py",
        task_id="task-1",
        project="demo",
    )
    first = memory.context_for_task("task-1", budget_chars=4000)
    second = memory.context_for_task("task-1", budget_chars=4000)
    assert first["cacheHit"] is False
    assert second["cacheHit"] is True
    assert first["chars"] == second["chars"]
    assert "已完成决策" in first["text"]
    stats = memory.stats()
    assert stats["cache"]["lookups"] == 2
    assert stats["cache"]["hitRate"] == 0.5
    assert memory.changed_files("task-1") == []
    memory.close()

    # 命中计数必须在重启后仍在：命中分支没有别的 commit 机会，
    # 曾经因为指标未提交导致命中率在进程退出后归零。
    reopened = _memory(tmp_path)
    assert reopened.stats()["cache"]["lookups"] == 2
    reopened.close()


def test_changed_files_detects_modification(tmp_path: Path) -> None:
    memory = _memory(tmp_path)
    target = tmp_path / "b.py"
    target.write_text("x = 1\n", encoding="utf-8")
    stat = target.stat()
    memory.put_task_state(
        "task-2",
        files=[{"path": str(target), "sha": "old", "mtime": stat.st_mtime, "size": stat.st_size}],
    )
    time.sleep(0.01)
    target.write_text("x = 2\n", encoding="utf-8")
    changed = memory.changed_files("task-2")
    assert changed and changed[0]["reason"] == "modified"
    memory.close()


def test_code_graph_and_impact(tmp_path: Path) -> None:
    memory = _memory(tmp_path)
    root = tmp_path / "src"
    root.mkdir()
    (root / "base.ts").write_text("export const base = 1\n", encoding="utf-8")
    (root / "middle.ts").write_text(
        "import { base } from './base'\nexport const middle = base\n", encoding="utf-8"
    )
    (root / "top.ts").write_text(
        "import { middle } from './middle'\nexport const top = middle\n", encoding="utf-8"
    )
    graph = memory.build_code_graph("demo", [root])
    assert graph["summary"]["nodes"] == 3
    result = memory.impact("demo", "base.ts")
    assert "middle.ts" in result["direct"]
    assert "top.ts" in result["transitive"]
    with pytest.raises(KeyError):
        memory.impact("demo", "nope.ts")
    memory.close()
