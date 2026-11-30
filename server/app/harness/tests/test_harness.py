"""Harness 五段式 + 归因 + 覆盖边界表 + 压缩交接的测试（纯标准库 pytest）。"""

import json

import pytest

from app.harness import (
    CoverageBoundaryTable,
    FailureRecord,
    Handover,
    HarnessError,
    TaskRecord,
    load_ledger,
    open_failures,
    save_ledger,
    unattributed,
)


def _open_ready(task_id="t-1"):
    rec = TaskRecord(task_id=task_id, title="测试任务")
    rec.register_artifact("open", "requirement.md")
    rec.confirm_gate("open-confirmed")
    return rec


def test_phase_advance_requires_artifacts_and_gate():
    rec = TaskRecord(task_id="t-1", title="测试任务")
    with pytest.raises(HarnessError, match="missing artifacts"):
        rec.advance()
    rec.register_artifact("open", "requirement.md")
    with pytest.raises(HarnessError, match="human gate"):
        rec.advance()
    rec.confirm_gate("open-confirmed")
    assert rec.advance() == "design"


def test_open_questions_block_advance_until_resolved():
    rec = _open_ready()
    rec.add_open_question("卖点口径未定")
    with pytest.raises(HarnessError, match="open questions"):
        rec.advance()
    rec.open_questions.clear()
    assert rec.advance() == "design"


def test_full_five_phase_walk_and_archive_is_terminal():
    rec = _open_ready()
    rec.advance()
    rec.register_artifact("design", "proposal.md")
    rec.register_artifact("design", "design.md")
    rec.register_artifact("design", "tasks.md")
    rec.confirm_gate("design-confirmed")
    rec.advance()
    rec.register_artifact("build", "code")
    rec.register_artifact("build", "mr-link")
    rec.confirm_gate("build-reviewed")
    rec.advance()
    rec.register_artifact("verify", "test-report")
    rec.register_artifact("verify", "attribution-report")
    rec.confirm_gate("verify-attributed")
    rec.advance()
    assert rec.phase == "archive"
    rec.register_artifact("archive", "tech-doc")
    rec.register_artifact("archive", "lessons")
    assert rec.can_advance() == (False, "already archived")
    with pytest.raises(HarnessError, match="already archived"):
        rec.advance()


def test_unknown_phase_gate_and_artifact_rejected():
    with pytest.raises(HarnessError):
        TaskRecord(task_id="x", title="x", phase="nope")
    rec = TaskRecord(task_id="x", title="x")
    with pytest.raises(HarnessError):
        rec.confirm_gate("no-such-gate")
    with pytest.raises(HarnessError):
        rec.register_artifact("nope", "a")


def test_ledger_round_trip_and_missing_file_is_empty(tmp_path):
    path = tmp_path / "ledger.json"
    assert load_ledger(path) == []
    rec = _open_ready()
    rec.advance()
    save_ledger([rec], path)
    loaded = load_ledger(path)
    assert len(loaded) == 1
    assert loaded[0].phase == "design"
    assert loaded[0].artifacts["open"] == ["requirement.md"]
    assert json.loads(path.read_text(encoding="utf-8"))[0]["task_id"] == "t-1"


def test_attribution_routes_and_no_resolve_before_attribute():
    rec = FailureRecord(failure_id="f-1", problem="空值未防御致下游校验失败")
    assert unattributed([rec]) == [rec]
    with pytest.raises(ValueError, match="unattributed"):
        rec.resolve("已修复", rerun_passed=True)
    with pytest.raises(ValueError, match="unknown attribution"):
        rec.attribute("unknown")
    rec.attribute("code")
    assert rec.route == "implementation"
    rec.resolve("加空值防御", rerun_passed=False)
    assert rec.closed is False  # 没复跑通过不得写闭环
    assert open_failures([rec]) == [rec]
    rec.resolve("加空值防御并复跑通过", rerun_passed=True)
    assert rec.closed is True
    assert open_failures([rec]) == []


def test_attribution_table_routes():
    assert FailureRecord(failure_id="a", problem="p").attribute("env") is None
    env = FailureRecord(failure_id="e", problem="端口配置不一致")
    env.attribute("env")
    assert env.route == "deployment"
    req = FailureRecord(failure_id="r", problem="业务含义不明")
    req.attribute("requirements")
    assert req.route == "human"
    human = FailureRecord(failure_id="h", problem="人工页面验证发现未覆盖问题")
    human.attribute("human-found")
    assert human.route == "implementation"


def test_coverage_table_completeness_requires_handover_of_uncovered():
    table = CoverageBoundaryTable(
        requirement_id="req-1",
        capabilities={"packs.execute": True, "mcp-call": False},
        flows={"下单到完成": True, "退款": False},
        evidence_source="独立 harness（vitest）",
    )
    assert table.capability_coverage() == (1, 2)
    assert table.flow_coverage() == (1, 2)
    assert table.is_complete() is False  # 未覆盖项没交接 = 漏记
    table.handover["mcp-call"] = "未测：真实 OAuth 未接线，交接独立测试"
    table.excluded["退款"] = "本轮不做退款流程，见需求说明"
    assert table.is_complete() is True
    d = table.to_dict()
    assert d["capability_coverage"] == "1/2"
    assert d["complete"] is True


def test_coverage_table_needs_capabilities_and_flows():
    table = CoverageBoundaryTable(requirement_id="req-2")
    assert table.is_complete() is False


def test_handover_requires_all_four_sections():
    h = Handover()
    assert h.is_complete() is False
    assert set(h.missing_sections()) == {"summary", "recent_raw", "open_files", "plan_state"}
    h.summary = "用户要求做 X；已确认 Y；还没做 Z。"
    h.recent_raw = ["Error: 目标窗口不在前台（原文保留，不转述）"]
    h.open_files = {"webui/src/a.ts": "// 磁盘最新内容"}
    h.unread_files = ["webui/src/missing.ts"]
    h.plan_state = "Build 进行中，待办 2 项。"
    assert h.is_complete() is True
    md = h.to_markdown()
    assert "未读到" in md
    assert "目标窗口不在前台" in md
    assert "磁盘最新内容" in md
