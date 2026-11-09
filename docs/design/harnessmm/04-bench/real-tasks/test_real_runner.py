from __future__ import annotations

import importlib.util
import json
from pathlib import Path
import unittest

HERE = Path(__file__).resolve().parent
RUNNER = HERE / "run.py"
TASK_SET = json.loads((HERE / "task-set.json").read_text(encoding="utf-8"))


def episode(task_id: str, execution_status: str, bad_category: str | None) -> dict:
    return {
        "record_type": "episode",
        "schema_version": "harnessmm-real-task-episode/v1",
        "run_id": "unit",
        "episode_id": f"unit-{task_id}",
        "task_id": task_id,
        "demo": False,
        "status": "completed",
        "started_at": "2026-01-01T00:00:00Z",
        "terminal_at": "2026-01-01T00:00:01Z",
        "duration_ms": 1000,
        "judgment": {"status": "passed", "method": "unit", "reason": "受控测试"},
        "tool_calls": [{
            "key": "exec", "tool": "shell_exec", "expected": {}, "actual": {},
            "match": "correct", "execution_status": execution_status, "duration_ms": 10,
            "output_excerpt": "unit", "exit_code": 0 if execution_status == "succeeded" else 1,
        }],
        "missing_required_calls": [],
        "unjudged_calls": 0,
        "model": {"call_count": 0, "usage_complete": None, "ttft_ms": []},
        "token": {"prompt": None, "completion": None, "total": None, "usage_complete": None},
        "output_excerpt": "unit output",
        "artifacts": [],
        "bad_case": {"is_bad_case": bad_category is not None, "category": bad_category, "reason": "unit"},
    }


class RealRunnerTests(unittest.TestCase):
    def setUp(self) -> None:
        if not RUNNER.exists():
            self.fail("run.py 尚不存在，RED：等待真实执行器")
        spec = importlib.util.spec_from_file_location("real_runner", RUNNER)
        assert spec and spec.loader
        self.module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.module)

    def test_task_set_has_thirteen_real_tasks_and_required_failure_paths(self) -> None:
        self.assertEqual(TASK_SET["task_count"], 13)
        self.assertEqual(len(TASK_SET["tasks"]), 13)
        self.assertFalse(TASK_SET["demo"])
        self.assertEqual(TASK_SET["first_batch"], ["HTML-INTERACT-003", "HTML-RISK-004", "READONLY-AUDIT-007", "TOOL-FAIL-009", "TOOL-TIMEOUT-010"])
        self.assertEqual(TASK_SET["model_free_batch"], [*TASK_SET["first_batch"], "RECOVERY-011", "CONTEXT-MISSING-012A"])
        unjudged = [task for task in TASK_SET["tasks"] if task["judgment"]["status"] == "unjudged"]
        self.assertEqual([task["id"] for task in unjudged], ["PUBLIC-SHARE-008"])

    def test_summary_keeps_failed_execution_in_denominator(self) -> None:
        episodes = [episode("A", "succeeded", None), episode("B", "failed", "tool_wrong")]
        summary = self.module.summarize_episodes("unit", episodes, TASK_SET["tasks"])
        execution = summary["metrics"]["execution_success"]
        self.assertEqual(execution["numerator"], 1)
        self.assertEqual(execution["denominator"], 2)
        self.assertEqual(execution["value"], 0.5)
        self.assertEqual(execution["coverage"], "2/2")
        self.assertEqual(summary["metrics"]["task_completion"]["numerator"], 2)
        self.assertEqual(summary["metrics"]["task_completion"]["denominator"], 2)
        self.assertEqual(summary["bad_cases"]["tool_wrong"], 1)

    def test_model_free_token_is_empty_not_zero_cost(self) -> None:
        summary = self.module.summarize_episodes("unit", [episode("A", "succeeded", None)], TASK_SET["tasks"])
        token = summary["metrics"]["token"]
        self.assertEqual(token["status"], "NO_MODEL_CALLS")
        self.assertEqual(token["model_calls"], 0)
        self.assertIsNone(token["subset"]["prompt"])
        self.assertIsNone(token["subset"]["completion"])
        self.assertIsNone(token["subset"]["total"])
        self.assertEqual(token["subset"]["coverage"], "NOT_APPLICABLE")
        self.assertEqual(token["full_task_set_status"], "NOT_MEASURABLE")
        self.assertEqual(summary["metrics"]["ttft"]["status"], "NOT_APPLICABLE")
        self.assertIsNone(summary["metrics"]["ttft"]["sample_count"])
        report = self.module.render_report(summary, TASK_SET["tasks"])
        self.assertIn("不是模型决策能力", report)
        self.assertIn("NO_MODEL_CALLS", report)
        self.assertNotIn("0 / 0 / 0", report)

    def test_unrun_tasks_stay_out_of_eligible_but_in_full_set(self) -> None:
        summary = self.module.summarize_episodes("unit", [episode("HTML-INTERACT-003", "succeeded", None)], TASK_SET["tasks"])
        self.assertEqual(summary["task_count"], 1)
        self.assertEqual(len(summary["task_statuses"]), 13)
        self.assertEqual(summary["metrics"]["task_completion"]["coverage"], "1/1")
        full = summary["metrics"]["full_task_set_completion"]
        self.assertEqual(full["numerator"], 1)
        self.assertEqual(full["denominator"], 13)
        self.assertEqual(full["task_count"], 13)
        self.assertEqual(full["coverage"], "1/13")
        self.assertIn("CONTEXT-MISSING-012B", full["reason"])
        remaining = [item for item in summary["task_statuses"] if item["task_id"] != "HTML-INTERACT-003"]
        self.assertTrue(all(item["display_status"] != "运行" for item in remaining))

    def test_model_decision_is_explicitly_not_attributable(self) -> None:
        summary = self.module.summarize_episodes("unit", [episode("A", "succeeded", None)], TASK_SET["tasks"])
        self.assertIsNone(summary["bad_cases"]["model_decision"])
        self.assertEqual(summary["model_decision_attribution"]["status"], "NOT_ATTRIBUTABLE")
        report = self.module.render_report(summary, TASK_SET["tasks"])
        self.assertIn("model_decision=NOT_ATTRIBUTABLE", report)
        self.assertIn("0 不代表没有", report)

    def test_controlled_failure_and_timeout_are_not_bad_cases(self) -> None:
        import tempfile
        with tempfile.TemporaryDirectory() as directory:
            for task_id, execution_status in (("TOOL-FAIL-009", "failed"), ("TOOL-TIMEOUT-010", "timeout")):
                task = next(item for item in TASK_SET["tasks"] if item["id"] == task_id)
                result = self.module.execute_episode(task, "unit", self.module.Path(directory))
                self.assertEqual(result["judgment"]["status"], "passed")
                self.assertEqual(result["tool_calls"][0]["execution_status"], execution_status)
                self.assertFalse(result["bad_case"]["is_bad_case"])
                self.assertIsNone(result["bad_case"]["category"])


if __name__ == "__main__":
    unittest.main(verbosity=2)
