"""段内指标的窗口投影与「检测器瞎了」标记（P4 的两条口径）。

背景读数（2026-11-15 朝信杯交付）：spec 手填窗口 [0,5][5,8][8,10] 与成片实测切点
0–5.5 / 5.5–6.958 / 6.958–9.958 错位，`sh02.face_detected_ratio` 因此读成 0.167；
用实测窗口复算是 0.2286。窗口一错，数字越精确越可疑。
"""

from __future__ import annotations

from opensquilla.gateway import studio as studio_mod


def test_windows_are_projected_from_measured_cuts():
    result = studio_mod.project_windows_from_cuts(
        ["sh01", "sh02", "sh03"], [5.5, 6.958], 9.958
    )
    assert result["source"] == "measured"
    assert result["complete"] is True
    assert [row["measuredWindow"] for row in result["windows"]] == [
        [0.0, 5.5],
        [5.5, 6.958],
        [6.958, 9.958],
    ]


def test_cut_count_mismatch_refuses_to_project_instead_of_guessing():
    result = studio_mod.project_windows_from_cuts(["sh01", "sh02", "sh03"], [5.5], 9.958)
    assert result["source"] == "spec", "数量对不上时必须退回 spec 口径并标注不可信"
    assert result["complete"] is False
    assert result["windows"] == []
    assert "拒绝" in result["reason"] or "不投影" in result["reason"]


def test_dict_shaped_cuts_are_accepted():
    result = studio_mod.project_windows_from_cuts(
        ["a", "b", "c"], [{"t": 4.0}, {"time": 6.5}], 10.0
    )
    assert result["complete"] is True
    assert [row["measuredWindow"] for row in result["windows"]] == [
        [0.0, 4.0],
        [4.0, 6.5],
        [6.5, 10.0],
    ]


def _report(cuts, segments):
    return {
        "checks": {"hard": [], "segments": segments, "prompt": []},
        "cuts": cuts,
        "probe": {"duration_s": 9.958, "video": {"width": 1280, "height": 720, "fps": 24}},
    }


def _seg(shot_id, window):
    return {
        "shot_id": shot_id,
        "window": window,
        "design_checks": [
            {"metric": "face_detected_ratio", "actual": 0.167, "status": "FAIL"}
        ],
    }


def test_misaligned_windows_mark_readings_invalid():
    report = _report(
        [5.5, 6.958],
        [_seg("sh01", [0.0, 5.0]), _seg("sh02", [5.0, 8.0]), _seg("sh03", [8.0, 10.0])],
    )
    summary = studio_mod._summarize_review(
        report,
        asset={},
        shot=None,
        run_dir_name="r",
        spec_path="s",
        spec_sha256="x",
    )
    projection = summary["windowProjection"]
    assert projection["source"] == "measured"
    assert projection["complete"] is True
    assert all(row["readingsValid"] is False for row in projection["rows"])
    assert summary["invalidReadings"] == [
        "sh01:face_detected_ratio",
        "sh02:face_detected_ratio",
        "sh03:face_detected_ratio",
    ]
    assert summary["readingsTrustworthy"] is False


def test_aligned_windows_keep_readings_valid():
    report = _report(
        [5.5, 6.958],
        [_seg("sh01", [0.0, 5.5]), _seg("sh02", [5.5, 6.958]), _seg("sh03", [6.958, 9.958])],
    )
    summary = studio_mod._summarize_review(
        report,
        asset={},
        shot=None,
        run_dir_name="r",
        spec_path="s",
        spec_sha256="x",
    )
    assert all(row["readingsValid"] is True for row in summary["windowProjection"]["rows"])
    assert summary["invalidReadings"] == []
    assert summary["readingsTrustworthy"] is True


def test_missing_cuts_is_reported_as_unknown_not_as_valid():
    report = _report([], [_seg("sh01", [0.0, 5.5]), _seg("sh02", [5.5, 9.958])])
    summary = studio_mod._summarize_review(
        report,
        asset={},
        shot=None,
        run_dir_name="r",
        spec_path="s",
        spec_sha256="x",
    )
    assert summary["windowProjection"]["complete"] is False
    assert all(row["readingsValid"] is None for row in summary["windowProjection"]["rows"])
    assert summary["readingsTrustworthy"] is False, "测不到窗口就不能说读数可信"


def test_zero_face_ratio_is_flagged_as_blind_detector():
    report = _report(
        [5.5, 6.958],
        [_seg("sh01", [0.0, 5.5]), _seg("sh02", [5.5, 6.958]), _seg("sh03", [6.958, 9.958])],
    )
    for seg in report["checks"]["segments"]:
        seg["design_checks"][0]["actual"] = 0.0
    summary = studio_mod._summarize_review(
        report,
        asset={},
        shot=None,
        run_dir_name="r",
        spec_path="s",
        spec_sha256="x",
    )
    assert summary["blindMetrics"] == [
        "sh01:face_detected_ratio",
        "sh02:face_detected_ratio",
        "sh03:face_detected_ratio",
    ]
    assert summary["readingsTrustworthy"] is False


def test_detector_status_does_not_flag_non_face_metrics():
    assert studio_mod._detector_status("motion_jitter_px", 0)["status"] == "ok"
    assert studio_mod._detector_status("face_detected_ratio", 0.9)["status"] == "ok"
    assert studio_mod._detector_status("face_detected_ratio", 0)["status"] == "blind"
