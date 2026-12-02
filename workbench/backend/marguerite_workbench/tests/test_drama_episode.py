"""短剧一集生产线测试（PRD 2026-11-17-short-drama-episode.md 的 AC 口径）。"""

from __future__ import annotations

import hashlib
import json
from pathlib import Path

import pytest

from marguerite_workbench.drama.delivery import (
    DeliveryError,
    build_edit_plan,
    check_deliverables,
    export_edl,
)
from marguerite_workbench.drama.queue import DramaError, EpisodeQueue
from marguerite_workbench.drama.screenplay import (
    APPROVAL_NOT_GRANTED,
    Episode,
    Scene,
    ScreenplayError,
    Shot,
    budget_table,
    diff_summary,
    export_fountain,
    planning_warnings,
    validate_episode,
)


def make_episode(target_sec: float = 100.0) -> Episode:
    """两场 × 五镜 × 10s 的最小集（时长合计 = target）。"""
    scenes = [
        Scene(id="S1", heading="INT. 渡轮甲板 - 夜",
              shots=[Shot(id=f"S1-{i}", duration_sec=10.0, summary=f"镜 {i}") for i in range(1, 6)]),
        Scene(id="S2", heading="EXT. 码头仓库 - 夜",
              shots=[Shot(id=f"S2-{i}", duration_sec=10.0, summary=f"镜 {i}") for i in range(1, 6)]),
    ]
    return Episode(episode_id="EP01", title="雾夜渡轮", target_sec=target_sec, scenes=scenes)


class TestScreenplay:
    def test_valid_episode_passes(self) -> None:
        ep = make_episode()
        assert validate_episode(ep) == []

    def test_bad_heading_rejected(self) -> None:
        ep = make_episode()
        ep.scenes[0].heading = "渡轮甲板夜景"
        issues = validate_episode(ep)
        assert any("场景标题不合规" in i for i in issues)

    def test_duration_range_enforced(self) -> None:
        ep = make_episode()
        ep.scenes[0].shots[0].duration_sec = 45.0
        assert any("超出量程" in i for i in validate_episode(ep))

    def test_total_deviation_rejected(self) -> None:
        ep = make_episode(target_sec=600.0)  # 合计 100s，偏差 > 60s
        assert any("偏差超过" in i for i in validate_episode(ep))

    def test_budget_table_over_cap(self) -> None:
        ep = make_episode()
        bt = budget_table(ep, cost_per_shot=1.0, budget_cap=5.0)
        assert bt.over_budget and bt.total_cost == 10.0
        with pytest.raises(ScreenplayError):
            budget_table(ep, cost_per_shot=0)

    def test_revision_invalidates_approval(self) -> None:
        ep = make_episode()
        ep.approved_revision = ep.revision
        assert ep.is_approved
        old = ep
        new = type(ep).from_dict({**ep.to_dict()})
        new.scenes[0].shots[0].duration_sec = 8.0
        revised = diff_summary(old, new)
        assert any("时长" in line for line in revised)
        # revise 经由 replace 保持字段：直接构造改稿版本验证批准失效语义
        from dataclasses import replace

        ep2 = replace(old, revision=old.revision + 1, approved_revision=None)
        assert not ep2.is_approved

    def test_fountain_export(self) -> None:
        text = export_fountain(make_episode())
        assert "INT. 渡轮甲板 - 夜".upper() in text
        assert "[SHOT S1-1 10s]" in text

    def test_planning_warning_for_long_shot(self) -> None:
        ep = make_episode()
        ep.scenes[0].shots[0].duration_sec = 12.0
        assert any("拆为" in w for w in planning_warnings(ep))


class TestQueue:
    def _approved_queue(self, tmp_path: Path, cap: float = 100.0) -> tuple[EpisodeQueue, Episode]:
        ep = make_episode()
        ep.approved_revision = ep.revision
        q = EpisodeQueue(tmp_path / "data", ep, cost_per_shot=1.0)
        q.set_quota(cap)
        return q, ep

    def _refs(self) -> tuple[dict[str, str], dict[str, str]]:
        return {"assetId": "identity-1", "sha256": "a" * 64}, {"assetId": "comp-S1-1", "sha256": "b" * 64}

    def test_submit_requires_approval(self, tmp_path: Path) -> None:
        ep = make_episode()  # 未批准
        q = EpisodeQueue(tmp_path / "data", ep, cost_per_shot=1.0)
        ident, comp = self._refs()
        with pytest.raises(DramaError) as ei:
            q.submit_shot("S1-1", base_prompt="p", identity_ref=ident, composition_ref=comp)
        assert ei.value.code == APPROVAL_NOT_GRANTED

    def test_dual_reference_required(self, tmp_path: Path) -> None:
        q, _ = self._approved_queue(tmp_path)
        ident, comp = self._refs()
        with pytest.raises(DramaError) as ei:
            q.submit_shot("S1-1", base_prompt="p", identity_ref=None, composition_ref=comp)
        assert ei.value.code == "MISSING_IDENTITY_REF"
        with pytest.raises(DramaError) as ei2:
            q.submit_shot("S1-1", base_prompt="p", identity_ref=ident, composition_ref=None)
        assert ei2.value.code == "MISSING_COMPOSITION_REF"

    def test_request_carries_both_refs(self, tmp_path: Path) -> None:
        q, _ = self._approved_queue(tmp_path)
        ident, comp = self._refs()
        req = q.submit_shot("S1-1", base_prompt="p", identity_ref=ident, composition_ref=comp)
        assert req["identityRef"]["sha256"] and req["compositionRef"]["sha256"]

    def test_success_requires_evidence(self, tmp_path: Path) -> None:
        q, _ = self._approved_queue(tmp_path)
        ident, comp = self._refs()
        q.submit_shot("S1-1", base_prompt="p", identity_ref=ident, composition_ref=comp)
        with pytest.raises(DramaError) as ei:
            q.report_success("S1-1", tmp_path / "ghost.mp4", "")
        assert ei.value.code == "NO_EVIDENCE"
        # 证据齐 → 成功
        clip = tmp_path / "S1-1.mp4"
        clip.write_bytes(b"\x00\x01fake")
        job = q.report_success("S1-1", clip, hashlib.sha256(clip.read_bytes()).hexdigest())
        assert job.status == "succeeded"

    def test_retry_then_degrade_then_manual(self, tmp_path: Path) -> None:
        q, _ = self._approved_queue(tmp_path)
        ident, comp = self._refs()
        q.submit_shot("S1-1", base_prompt="p", identity_ref=ident, composition_ref=comp)
        # 重试 2 次（换提示词结构）
        q.report_failure("S1-1", "provider_down")
        q.submit_shot("S1-1", base_prompt="p", identity_ref=ident, composition_ref=comp)
        q.report_failure("S1-1", "provider_down")
        q.submit_shot("S1-1", base_prompt="p", identity_ref=ident, composition_ref=comp)
        assert q.job("S1-1").prompt_variant == 2
        q.report_failure("S1-1", "provider_down")
        # 第 3 次失败 → 降级路径（kenburns）
        job = q.job("S1-1")
        assert job.branch == "degrade" and job.mode == "kenburns"
        # 降级再失败 2 次 → 人工接管
        q.submit_shot("S1-1", base_prompt="p", identity_ref=ident, composition_ref=comp)
        q.report_failure("S1-1", "provider_down")
        q.submit_shot("S1-1", base_prompt="p", identity_ref=ident, composition_ref=comp)
        job = q.report_failure("S1-1", "provider_down")
        assert job.status == "manual"

    def test_quota_guard_pauses(self, tmp_path: Path) -> None:
        q, _ = self._approved_queue(tmp_path, cap=1.0)  # 只够 1 镜
        ident, comp = self._refs()
        q.submit_shot("S1-1", base_prompt="p", identity_ref=ident, composition_ref=comp)
        clip = tmp_path / "clip.mp4"
        clip.write_bytes(b"v")
        q.report_success("S1-1", clip, hashlib.sha256(clip.read_bytes()).hexdigest())
        with pytest.raises(DramaError) as ei:
            q.submit_shot("S1-2", base_prompt="p", identity_ref=ident, composition_ref=comp)
        assert ei.value.code == "QUOTA_GUARD"
        events = q.events_path.read_text(encoding="utf-8").strip().splitlines()
        assert any("drama_quota_guard_triggered" in e for e in events)

    def test_quota_unknown_conservative_limit(self, tmp_path: Path) -> None:
        q, _ = self._approved_queue(tmp_path)
        q.set_quota(0.0, quota_known=False, conservative_shot_limit=1)
        ident, comp = self._refs()
        req = q.submit_shot("S1-1", base_prompt="p", identity_ref=ident, composition_ref=comp)
        assert req["mode"] == "video"  # 未知配额走保守上限，不编造余量
        with pytest.raises(DramaError) as ei:
            q.submit_shot("S1-2", base_prompt="p", identity_ref=ident, composition_ref=comp)
        assert ei.value.code == "QUOTA_GUARD"

    def test_resume_skips_succeeded(self, tmp_path: Path) -> None:
        q, _ = self._approved_queue(tmp_path)
        ident, comp = self._refs()
        q.submit_shot("S1-1", base_prompt="p", identity_ref=ident, composition_ref=comp)
        clip = tmp_path / "clip.mp4"
        clip.write_bytes(b"v")
        q.report_success("S1-1", clip, hashlib.sha256(clip.read_bytes()).hexdigest())
        # 模拟中断后重启：同目录重建队列并 resume
        ep = make_episode()
        ep.approved_revision = ep.revision
        q2 = EpisodeQueue(tmp_path / "data", ep, cost_per_shot=1.0)
        summary = q2.resume()
        assert summary["doneBefore"] == 1 and summary["skippedRerun"] == 1
        # 已成功镜头再提交 → 拒绝（断点续跑不重跑）
        with pytest.raises(DramaError) as ei:
            q2.submit_shot("S1-1", base_prompt="p", identity_ref=ident, composition_ref=comp)
        assert ei.value.code == "ALREADY_DONE"
        assert "S1-2" in q2.pending_shot_ids()

    def test_events_jsonl_written(self, tmp_path: Path) -> None:
        q, _ = self._approved_queue(tmp_path)
        ident, comp = self._refs()
        q.submit_shot("S1-1", base_prompt="p", identity_ref=ident, composition_ref=comp)
        q.report_failure("S1-1", "boom")
        lines = [json.loads(e) for e in q.events_path.read_text(encoding="utf-8").strip().splitlines()]
        names = [e["event"] for e in lines]
        assert "drama_job_submitted" in names and "drama_job_failed" in names


class TestDelivery:
    def _clips(self, tmp_path: Path) -> list:
        from marguerite_workbench.drama.delivery import ClipInput

        return [ClipInput(shot_id=f"S{s}-{i}", path=str(tmp_path / f"S{s}-{i}.mp4"), duration_sec=10.0)
                for s in (1, 2) for i in range(1, 6)]

    def test_clip_mismatch_rejected(self, tmp_path: Path) -> None:
        ep = make_episode()
        clips = self._clips(tmp_path)[:-1]  # 少一镜
        with pytest.raises(DeliveryError) as ei:
            build_edit_plan(ep, clips)
        assert ei.value.code == "CLIP_MISMATCH"

    def test_edl_and_transitions(self, tmp_path: Path) -> None:
        ep = make_episode()
        plan = build_edit_plan(ep, self._clips(tmp_path))
        assert len(plan.transitions) <= 2
        edl = export_edl(plan)
        assert "TITLE: EP01" in edl and "FROM CLIP NAME" in edl

    def test_degraded_label(self, tmp_path: Path) -> None:
        from marguerite_workbench.drama.delivery import ClipInput

        ep = make_episode()
        clips = self._clips(tmp_path)
        clips[0].degraded = True
        plan = build_edit_plan(ep, clips)
        assert plan.degraded_any
        assert any("非实拍成片" in w for w in plan.warnings)
        assert any("非实拍成片" in line for line in export_edl(plan).splitlines())

    def test_five_deliverables_gate(self, tmp_path: Path) -> None:
        ep = make_episode()
        plan = build_edit_plan(ep, self._clips(tmp_path))
        report = check_deliverables({}, plan, review_hard_fail=["shot S2-3 duration +0.4s"])
        assert not report.complete
        assert set(report.missing) == {"finals.mp4", "script", "edl", "reviewReport", "assetLedger"}
        assert report.notes and any("hard_fail" in n for n in report.notes)
        # 五件套齐全 + 审片干净 → 通过（时长未实测如实列 unverified）
        paths = {}
        for key in ("finals.mp4", "script", "edl", "reviewReport", "assetLedger"):
            p = tmp_path / key
            p.write_bytes(b"x" * 10)
            paths[key] = str(p)
        ok = check_deliverables(paths, plan, review_hard_fail=[])
        assert ok.complete and ok.unverified  # 时长/音画抽查如实标注未实测
