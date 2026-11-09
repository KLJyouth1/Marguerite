from __future__ import annotations

import argparse
import hashlib
import json
import math
from pathlib import Path
import statistics
import sys

import jsonschema

HERE = Path(__file__).resolve().parent
SCHEMA = json.loads((HERE / "result.schema.json").read_text(encoding="utf-8"))


def main() -> int:
    parser = argparse.ArgumentParser(description="独立校验真实 episode、汇总分母与报告证据")
    parser.add_argument("run_dir", type=Path)
    parser.add_argument("--allow-synthetic", action="store_true", help="允许 fake provider 结果，但只读取该 run 自己的报告，不读写正式基线")
    args = parser.parse_args()
    run_dir = args.run_dir.resolve()
    baseline = run_dir / "summary.json" if args.allow_synthetic else HERE / "baseline-report.json"
    baseline_md = run_dir / "report.md" if args.allow_synthetic else HERE / "baseline-report.md"
    validator = jsonschema.Draft202012Validator(SCHEMA, format_checker=jsonschema.FormatChecker())
    episode_paths = sorted(run_dir.glob("episodes/*/episode.json"))
    assert episode_paths, "没有 episode"
    episodes = []
    for path in episode_paths:
        episode = json.loads(path.read_text(encoding="utf-8"))
        validator.validate(episode)
        assert episode["demo"] is False
        assert "sample-trace" not in path.read_text(encoding="utf-8")
        for artifact in episode["artifacts"]:
            artifact_path = path.parent / artifact["path"]
            assert artifact_path.is_file(), f"artifact 不存在: {artifact_path}"
            assert hashlib.sha256(artifact_path.read_bytes()).hexdigest() == artifact["sha256"]
        episodes.append(episode)
        print(f"SCHEMA_OK={path.parent.name}")

    summary = json.loads((run_dir / "summary.json").read_text(encoding="utf-8"))
    validator.validate(summary)
    validator.validate(json.loads(baseline.read_text(encoding="utf-8")))
    assert json.loads(baseline.read_text(encoding="utf-8")) == summary
    assert summary["task_count"] == len(episodes) > 0
    task_set = json.loads((HERE / "task-set.json").read_text(encoding="utf-8"))
    assert len(summary["task_statuses"]) == task_set["task_count"]
    assert sum(item["display_status"] == "运行" for item in summary["task_statuses"]) == len(episodes)

    calls = [call for episode in episodes for call in episode["tool_calls"]]
    correct = sum(call["match"] == "correct" for call in calls)
    wrong = sum(call["match"] == "wrong" for call in calls)
    missing = sum(len(episode["missing_required_calls"]) for episode in episodes)
    denominator = correct + wrong + missing
    succeeded = sum(call["execution_status"] == "succeeded" for call in calls)
    completed = sum(episode["judgment"]["status"] == "passed" for episode in episodes)
    metrics = summary["metrics"]
    assert metrics["task_completion"]["numerator"] == completed
    assert metrics["task_completion"]["denominator"] == len(episodes)
    assert metrics["task_completion"]["coverage"] == f"{len(episodes)}/{len(episodes)}"
    assert metrics["tool_call_accuracy"]["numerator"] == correct
    assert metrics["tool_call_accuracy"]["denominator"] == denominator
    assert metrics["tool_call_accuracy"]["coverage"] == f"{denominator}/{denominator}"
    assert metrics["execution_success"]["numerator"] == succeeded
    assert metrics["execution_success"]["denominator"] == len(calls)
    assert metrics["execution_success"]["coverage"] == f"{len(calls)}/{len(calls)}"
    assert denominator == len(calls)

    durations = [episode["duration_ms"] for episode in episodes]
    duration = metrics["total_duration"]
    assert duration["sample_count"] == len(episodes)
    assert math.isclose(duration["mean_ms"], statistics.fmean(durations))
    assert math.isclose(duration["median_ms"], statistics.median(durations))
    assert duration["p95_ms"] == sorted(durations)[math.ceil(0.95 * len(durations)) - 1]
    assert duration["by_task"] == {episode["task_id"]: episode["duration_ms"] for episode in episodes}
    for episode in episodes:
        if episode["task_id"] == "TOOL-TIMEOUT-010":
            assert episode["tool_calls"][0]["duration_ms"] >= 900, "timeout 调用耗时不得使用包装耗时"
        assert episode["output_excerpt"] in baseline_md.read_text(encoding="utf-8")
        if episode["task_id"] == "RECOVERY-011":
            recovery = json.loads((run_dir / "episodes" / episode["task_id"] / "recovery-evidence.json").read_text(encoding="utf-8"))
            assert recovery["episode_id_before"] == recovery["episode_id_after"]
            assert recovery["write_set_before"] == recovery["write_set_after"] == {"recovery-marker.txt": "x"}
            assert recovery["user_rows_before"] == recovery["user_rows_after"] == 1
            assert recovery["completed_batch"] is True
            assert recovery["verify_exit_code"] == 0
        if episode["task_id"] == "CONTEXT-MISSING-012A":
            assert episode["bad_case"]["category"] == "context_insufficient"
        if episode["task_id"] in ("TOOL-FAIL-009", "TOOL-TIMEOUT-010"):
            assert episode["bad_case"]["is_bad_case"] is False
            assert episode["bad_case"]["category"] is None

    bad_cases = {name: 0 for name in ("model_decision", "tool_wrong", "context_insufficient", "unattributed")}
    for episode in episodes:
        if episode["bad_case"]["is_bad_case"]:
            bad_cases[episode["bad_case"]["category"] or "unattributed"] += 1
    model_calls = sum(episode["model"]["call_count"] for episode in episodes)
    if model_calls:
        attribution = summary["model_decision_attribution"]
        if bad_cases["model_decision"]:
            assert attribution["status"] == "ATTRIBUTED" and attribution["count"] == bad_cases["model_decision"]
        else:
            assert attribution["status"] == "ATTRIBUTION_AVAILABLE" and attribution["count"] == 0
    else:
        bad_cases["model_decision"] = None
        assert summary["model_decision_attribution"]["status"] == "NOT_ATTRIBUTABLE"
        assert summary["model_decision_attribution"]["count"] is None
    assert summary["bad_cases"] == bad_cases
    judged = sum(episode["judgment"]["status"] in ("passed", "failed") for episode in episodes)
    full = metrics["full_task_set_completion"]
    assert full["numerator"] == completed and full["denominator"] == task_set["task_count"]
    assert full["task_count"] == task_set["task_count"] and full["coverage"] == f"{judged}/{task_set['task_count']}"
    assert "CONTEXT-MISSING-012B" in full["reason"]
    token = metrics["token"]
    if model_calls:
        assert token["subset"]["prompt"] == sum((episode["token"]["prompt"] or 0) for episode in episodes)
        assert token["subset"]["completion"] == sum((episode["token"]["completion"] or 0) for episode in episodes)
        assert token["subset"]["total"] == sum((episode["token"]["total"] or 0) for episode in episodes)
        assert metrics["ttft"]["status"] == "MEASURED" and metrics["ttft"]["sample_count"] > 0
    else:
        assert token["status"] == "NO_MODEL_CALLS"
        assert token["subset"]["prompt"] is None and token["subset"]["completion"] is None and token["subset"]["total"] is None
        assert metrics["ttft"]["status"] == "NOT_APPLICABLE" and metrics["ttft"]["sample_count"] is None
    report_text = baseline_md.read_text(encoding="utf-8")
    assert f"模型参与 = {model_calls}" in report_text
    assert "全集完成率" in report_text and "更正记录（v11 → v12）" in report_text
    assert "执行成功率衡量是否成功执行，Bad Case 衡量失败归因" in report_text
    if model_calls:
        assert "NO_MODEL_CALLS" not in metrics["token"]["status"]
    else:
        assert "model_decision=NOT_ATTRIBUTABLE" in report_text and "0 不代表没有" in report_text
        assert "NO_MODEL_CALLS" in report_text and "0 / 0 / 0" not in report_text
    print(f"INDEPENDENT_RECONCILE=PASS episodes={len(episodes)} correct={correct} wrong={wrong} missing={missing} execution_success={succeeded}/{len(calls)}")
    print(f"BAD_CASES={json.dumps(bad_cases, ensure_ascii=False)}")
    print("BASELINE_SCHEMA_AND_ARTIFACTS=PASS")
    return 0


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    raise SystemExit(main())
