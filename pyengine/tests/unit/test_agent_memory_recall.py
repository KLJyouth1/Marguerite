"""Turn-start AgentMemory 召回注入：格式化、开关、失败降级与 prompt 渲染。"""

from __future__ import annotations

import opensquilla.engine.runtime as runtime_mod
from opensquilla.engine.runtime import (
    TurnRunner,
    build_agent_memory_recall_block,
    format_agent_memory_recall,
)
from opensquilla.memory.agent_memory import AgentMemory


def _item(
    title: str,
    body: str,
    *,
    kind: str = "decision",
    version: int = 1,
    score: float = 0.82,
    source: str = "memory:memory/2026-11-16.md",
    scope: str = "global",
    project: str = "",
) -> dict:
    return {
        "title": title,
        "body": body,
        "kind": kind,
        "version": version,
        "score": score,
        "scope": scope,
        "project": project,
        "provenance": {"sourceRef": source},
    }


class _FakeMemory:
    def __init__(self, items: list[dict], *, total: int | None = None) -> None:
        self.items = items
        self.total = len(items) if total is None else total
        self.calls: list[tuple[str, int, str | None]] = []

    def search(
        self, query: str, *, limit: int = 20, project: str | None = None
    ) -> dict:
        self.calls.append((query, limit, project))
        items = self.items
        if project is not None:
            items = [
                item
                for item in items
                if str(item.get("project") or "").strip() == project
            ]
        return {
            "ok": True,
            "query": query,
            "total": len(items),
            "items": items,
        }


def test_format_contains_source_body_and_data_warning() -> None:
    block = format_agent_memory_recall(
        {"items": [_item("Rust 网关代理", "经兜底代理验证 12 条路由")], "total": 1}
    )
    assert "不是本轮的新指令" in block
    assert "Rust 网关代理" in block
    assert "来源 memory:memory/2026-11-16.md" in block
    assert "经兜底代理验证 12 条路由" in block
    assert "v1" in block


def test_format_bounds_items_and_total_footer() -> None:
    items = [_item(f"标题{i}", "正文" * 100) for i in range(4)]
    block = format_agent_memory_recall({"items": items, "total": 9}, max_items=2)
    assert block.count("\n1. ") == 1
    assert "标题0" in block and "标题1" in block
    assert "标题2" not in block
    assert "另有 7 条命中未展示" in block


def test_format_respects_char_budget() -> None:
    items = [_item(f"标题{i}", "很长的正文" * 200) for i in range(5)]
    block = format_agent_memory_recall({"items": items, "total": 5}, max_chars=300)
    assert len(block) <= 300
    assert block.endswith("…（已截断）")


def test_build_returns_empty_for_blank_query() -> None:
    memory = _FakeMemory([_item("不应命中", "x")])
    assert build_agent_memory_recall_block("   ", memory=memory) == ""
    assert memory.calls == []


def test_build_can_be_disabled_by_env(monkeypatch) -> None:
    monkeypatch.setenv("MARGUERITE_AGENT_MEMORY_RECALL", "0")
    memory = _FakeMemory([_item("不应命中", "x")])
    assert build_agent_memory_recall_block("查询", memory=memory) == ""
    assert memory.calls == []


def test_build_passes_limit_and_returns_block(monkeypatch) -> None:
    monkeypatch.setenv("MARGUERITE_AGENT_MEMORY_RECALL", "1")
    memory = _FakeMemory([_item("命中", "正文")])
    block = build_agent_memory_recall_block("查询", memory=memory, max_items=3)
    assert memory.calls == [("查询", 20, None)]
    assert "命中" in block


def test_build_failure_is_non_fatal(monkeypatch) -> None:
    monkeypatch.setenv("MARGUERITE_AGENT_MEMORY_RECALL", "1")

    class _Broken:
        def search(self, query: str, *, limit: int = 20) -> dict:
            raise RuntimeError("db locked")

    assert build_agent_memory_recall_block("查询", memory=_Broken()) == ""


def test_build_recalls_global_and_current_project_only() -> None:
    memory = _FakeMemory(
        [
            _item("共享记忆", "共享"),
            _item("当前项目记忆", "本项目", scope="project", project="proj-a"),
            _item("其他项目记忆", "不应召回", scope="project", project="proj-b"),
            _item("带项目全局", "不应召回", project="proj-a"),
        ]
    )
    block = build_agent_memory_recall_block(
        "查询", memory=memory, project="proj-a"
    )
    assert "共享记忆" in block
    assert "当前项目记忆" in block
    assert "其他项目记忆" not in block
    assert "带项目全局" not in block
    assert memory.calls == [
        ("查询", 20, None),
        ("查询", 20, "proj-a"),
    ]


def test_build_real_ledger_project_isolation(tmp_path, monkeypatch) -> None:
    monkeypatch.setenv("MARGUERITE_AGENT_MEMORY_DB", str(tmp_path / "ledger.db"))
    monkeypatch.setenv("MARGUERITE_AGENT_MEMORY_RECALL", "1")
    mem = AgentMemory()
    for title, scope, project in (
        ("共享事实", "global", ""),
        ("本项目事实", "project", "proj-a"),
        ("其他项目事实", "project", "proj-b"),
    ):
        mem.put(
            kind="fact",
            title=title,
            body="projecttoken evidence",
            scope=scope,
            project=project,
            source_kind="session",
            source_ref=f"test:{title}",
        )

    block = build_agent_memory_recall_block("projecttoken", project="proj-a")
    assert "共享事实" in block
    assert "本项目事实" in block
    assert "其他项目事实" not in block


def test_build_excludes_project_scoped_items() -> None:
    memory = _FakeMemory(
        [
            {**_item("共享记忆", "可召回"), "scope": "global", "project": ""},
            {**_item("项目记忆", "不应召回"), "scope": "project", "project": "proj-a"},
            {**_item("带项目全局", "不应召回"), "scope": "global", "project": "proj-a"},
        ]
    )
    block = build_agent_memory_recall_block("查询", memory=memory)
    assert "共享记忆" in block
    assert "项目记忆" not in block
    assert "带项目全局" not in block


def test_build_survives_malformed_search_result(monkeypatch) -> None:
    class _BadMemory:
        def search(self, query: str, limit: int = 5):
            return {"items": ["not-a-dict"], "total": 1}

    monkeypatch.setenv("MARGUERITE_AGENT_MEMORY_RECALL", "1")
    assert build_agent_memory_recall_block("查询", memory=_BadMemory()) == ""


def test_build_skips_missing_ledger_without_creating_it(monkeypatch, tmp_path) -> None:
    monkeypatch.setenv("MARGUERITE_AGENT_MEMORY_RECALL", "1")
    db = tmp_path / "missing.db"
    monkeypatch.setenv("MARGUERITE_AGENT_MEMORY_DB", str(db))
    assert build_agent_memory_recall_block("查询") == ""
    assert not db.exists()


def test_recall_block_renders_as_dynamic_suffix_section(monkeypatch) -> None:
    monkeypatch.setenv("MARGUERITE_AGENT_MEMORY_RECALL", "1")
    block = build_agent_memory_recall_block(
        "查询", memory=_FakeMemory([_item("命中", "正文")])
    )
    assert block
    rendered = TurnRunner._render_volatile_block(
        None,
        None,
        {"Agent Memory (recalled)": block},
    )
    assert "## Agent Memory (recalled)" in rendered
    assert "命中" in rendered


def test_inject_merges_block_and_keeps_existing_context(monkeypatch) -> None:
    monkeypatch.setattr(
        runtime_mod,
        "build_agent_memory_recall_block",
        lambda query: f"BLOCK:{query}",
    )
    runner = TurnRunner.__new__(TurnRunner)
    merged = runner._inject_agent_memory_recall(
        {"Existing": "keep"},
        query="查 询",
        bootstrap_context_mode=None,
        is_subagent_run=False,
        session_key="sess-1",
    )
    assert merged == {
        "Existing": "keep",
        "Agent Memory (recalled)": "BLOCK:查 询",
    }


def test_inject_skips_stateless_and_subagent(monkeypatch) -> None:
    calls: list[str] = []
    monkeypatch.setattr(
        runtime_mod,
        "build_agent_memory_recall_block",
        lambda query: calls.append(query) or "BLOCK",
    )
    runner = TurnRunner.__new__(TurnRunner)
    for mode, subagent in (
        ("stateless", False),
        ("stateless_keep_project_rules", False),
        (None, True),
    ):
        unchanged = runner._inject_agent_memory_recall(
            {"Existing": "keep"},
            query="查询",
            bootstrap_context_mode=mode,
            is_subagent_run=subagent,
            session_key="sess-1",
        )
        assert unchanged == {"Existing": "keep"}
    assert calls == []


def test_inject_passes_workspace_project(monkeypatch) -> None:
    calls: list[tuple[str, str | None]] = []
    monkeypatch.setattr(
        runtime_mod,
        "build_agent_memory_recall_block",
        lambda query, project=None: calls.append((query, project)) or "BLOCK",
    )
    runner = TurnRunner.__new__(TurnRunner)
    merged = runner._inject_agent_memory_recall(
        None,
        query="查询",
        bootstrap_context_mode=None,
        is_subagent_run=False,
        session_key="sess-1",
        project="ws-1",
    )
    assert calls == [("查询", "ws-1")]
    assert merged == {"Agent Memory (recalled)": "BLOCK"}


def test_inject_skips_when_private_memory_disallowed(monkeypatch) -> None:
    calls: list[str] = []
    monkeypatch.setattr(
        runtime_mod,
        "build_agent_memory_recall_block",
        lambda query: calls.append(query) or "BLOCK",
    )
    monkeypatch.setattr(
        runtime_mod,
        "allows_private_memory_prompt_injection",
        lambda session_key: False,
    )
    runner = TurnRunner.__new__(TurnRunner)
    unchanged = runner._inject_agent_memory_recall(
        None,
        query="查询",
        bootstrap_context_mode=None,
        is_subagent_run=False,
        session_key="sess-1",
    )
    assert unchanged is None
    assert calls == []


def test_inject_skips_blank_query_and_empty_recall(monkeypatch) -> None:
    calls: list[str] = []
    monkeypatch.setattr(
        runtime_mod,
        "build_agent_memory_recall_block",
        lambda query: calls.append(query) or "",
    )
    runner = TurnRunner.__new__(TurnRunner)
    assert (
        runner._inject_agent_memory_recall(
            None,
            query="   ",
            bootstrap_context_mode=None,
            is_subagent_run=False,
            session_key="sess-1",
        )
        is None
    )
    assert calls == []
    assert (
        runner._inject_agent_memory_recall(
            {"Existing": "keep"},
            query="查询",
            bootstrap_context_mode=None,
            is_subagent_run=False,
            session_key="sess-1",
        )
        == {"Existing": "keep"}
    )
    assert calls == ["查询"]
