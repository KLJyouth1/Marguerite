from __future__ import annotations

import copy
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
BENCH = HERE / "bench.py"
SAMPLE = HERE / "sample-trace.jsonl"
HASH_A = "sha256:" + "a" * 64
HASH_B = "sha256:" + "b" * 64
HASH_C = "sha256:" + "c" * 64


def quality(verification_passed: int = 1, execution_completed: bool = True) -> dict:
    return {
        "execution": {"attempted": True, "completed": execution_completed},
        "mandatory_steps": {"total": 1, "completed": 1 if execution_completed else 0},
        "verification_steps": {"total": 1, "passed": verification_passed},
    }


def base_step() -> dict:
    environment = {
        "os": {"system": "windows", "release": "11", "arch": "x86_64"},
        "working_dir": {"mode": "workspace_relative", "normalized_hash": HASH_C},
        "key_files": [],
        "tool_versions": {"read_file": "1.0.0"},
        "model": {
            "provider": "ollama",
            "model": "qwen3:4b",
            "revision": "weights-sha256:" + "a" * 64,
            "quantization": "Q4_K_M",
            "context": {
                "context_window": "262144",
                "max_tokens": "4096",
                "thinking": "off",
                "wire_api": "chat",
            },
        },
    }
    return {
        "schema_version": "harnessmm-edg-trace/v1",
        "trace_id": "unit-trace",
        "step_id": "unit-step",
        "demo": True,
        "receipt": {
            "receipt_hash": HASH_A,
            "receipt_ref": "mock://unit/receipt",
            "recorded_at_ms": 1,
            "result_hash": HASH_B,
        },
        "tool": {"name": "read_file", "version": "1.0.0", "plugin_version": "1.0.0", "high_risk": False},
        "action": {
            "name": "read_file",
            "params": {"path": "README.md"},
            "params_schema": {"type": "object"},
            "params_schema_hash": HASH_A,
            "action_params_hash": HASH_B,
        },
        "environment_fingerprint": environment,
        "causal_dependency_hashes": [HASH_C],
        "cache_candidate": {
            "asset_id": "edg-unit",
            "tool_name": "read_file",
            "action_name": "read_file",
            "params_schema_hash": HASH_A,
            "action_params_hash": HASH_B,
            "environment_fingerprint": copy.deepcopy(environment),
            "tool_version": "1.0.0",
            "plugin_version": "1.0.0",
            "causal_dependency_hashes": [HASH_C],
            "verification_status": "raced_passed",
            "auto_reuse_eligible": True,
            "high_risk": False,
        },
        "native": {
            "actual_model_tokens": 1000,
            "duration_ms": 500,
            "success": True,
            "result_hash": HASH_B,
            "quality": quality(),
        },
        "cache_replay": {
            "observed": True,
            "actual_model_tokens": 200,
            "duration_ms": 100,
            "success": True,
            "result_hash": HASH_B,
            "fallback_to_native": False,
            "quality": quality(),
        },
        "overhead": {
            "lookup_duration_ms": 2,
            "guard_duration_ms": 3,
            "lookup_tokens": 1,
            "guard_tokens": 1,
            "retrieval_tokens": 1,
        },
    }


class BenchTests(unittest.TestCase):
    def setUp(self) -> None:
        if not BENCH.exists():
            self.fail("bench.py 尚不存在，RED：等待实现")
        spec = importlib.util.spec_from_file_location("harnessmm_bench", BENCH)
        assert spec and spec.loader
        self.module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.module)

    def evaluate(self, step: dict) -> dict:
        return self.module.evaluate_replay([step])

    def test_exact_hit_reports_quality_paired_net_tokens(self) -> None:
        report = self.evaluate(base_step())
        self.assertEqual(report["sample"]["hit_count"], 1)
        self.assertEqual(report["quality_gate"]["quality_paired_hit_count"], 1)
        tokens = report["quality_gated_token"]
        self.assertEqual(tokens["native_model_tokens"], 1000)
        self.assertEqual(tokens["cached_model_tokens"], 203)
        self.assertEqual(tokens["net_token_saved_est"], 797)
        self.assertEqual(tokens["sample_count"], 1)
        self.assertEqual(report["latency"]["quality_paired_delta_ms"], -395)

    def test_model_identity_change_forces_miss(self) -> None:
        step = base_step()
        step["cache_candidate"]["environment_fingerprint"]["model"]["model"] = "qwen3:8b"
        self.module.validate_step(step)
        report = self.evaluate(step)
        self.assertEqual(report["sample"]["hit_count"], 0)
        self.assertEqual(report["sample"]["miss_count"], 1)

    def test_missing_model_identity_is_rejected(self) -> None:
        step = base_step()
        del step["environment_fingerprint"]["model"]
        with self.assertRaises(self.module.TraceError):
            self.module.validate_step(step)

    def test_failed_verification_excludes_token_benefit_and_counts_misuse(self) -> None:
        step = base_step()
        step["cache_replay"]["quality"] = quality(verification_passed=0)
        report = self.evaluate(step)
        self.assertEqual(report["sample"]["misuse_count"], 1)
        self.assertEqual(report["quality_gate"]["quality_paired_hit_count"], 0)
        self.assertEqual(report["quality_gate"]["quality_excluded_step_count"], 1)
        self.assertIsNone(report["quality_gated_token"]["net_token_saved_est"])

    def test_guard_mismatch_uses_native_and_records_overhead(self) -> None:
        step = base_step()
        step["cache_candidate"]["params_schema_hash"] = HASH_C
        report = self.evaluate(step)
        self.assertEqual(report["sample"]["hit_count"], 0)
        self.assertEqual(report["sample"]["miss_count"], 1)
        self.assertEqual(report["quality_gated_token"]["net_token_saved_est"], -3)
        self.assertEqual(report["latency"]["validation_ms"], 5)

    def test_unobserved_hit_is_not_used_for_token_accounting(self) -> None:
        step = base_step()
        step["cache_replay"] = {
            "observed": False,
            "actual_model_tokens": None,
            "duration_ms": None,
            "success": None,
            "result_hash": None,
            "fallback_to_native": None,
            "quality": None,
        }
        report = self.evaluate(step)
        self.assertEqual(report["sample"]["hit_count"], 1)
        self.assertEqual(report["sample"]["unobserved_hit_count"], 1)
        self.assertEqual(report["cached_path"]["accounting_coverage"], 0)
        self.assertIsNone(report["quality_gated_token"]["net_token_saved_est"])

    def test_result_mismatch_is_misuse_even_with_native_fallback(self) -> None:
        step = base_step()
        step["cache_replay"]["result_hash"] = HASH_C
        step["cache_replay"]["fallback_to_native"] = True
        report = self.evaluate(step)
        self.assertEqual(report["sample"]["misuse_count"], 1)
        self.assertEqual(report["quality_gate"]["result_mismatch_count"], 1)
        self.assertEqual(report["quality_gate"]["quality_paired_hit_count"], 0)

    def test_high_risk_candidate_is_blocked(self) -> None:
        step = base_step()
        step["cache_candidate"]["high_risk"] = True
        report = self.evaluate(step)
        self.assertEqual(report["sample"]["hit_count"], 0)
        self.assertEqual(report["sample"]["blocked_count"], 1)
        self.assertEqual(report["quality_gated_token"]["net_token_saved_est"], -3)

    def test_sample_replay_emits_console_table_and_json(self) -> None:
        self.assertTrue(SAMPLE.exists(), "sample-trace.jsonl 尚不存在，RED：等待实现")
        with tempfile.TemporaryDirectory() as temp_dir:
            output = Path(temp_dir) / "report.json"
            result = subprocess.run(
                [sys.executable, str(BENCH), "replay", "--trace", str(SAMPLE), "--json-out", str(output)],
                text=True,
                encoding="utf-8",
                capture_output=True,
                check=False,
            )
            self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
            self.assertIn("质量", result.stdout)
            self.assertIn("非产品实测", result.stdout)
            report = json.loads(output.read_text(encoding="utf-8"))
            self.assertEqual(report["mode"], "replay")
            self.assertTrue(report["contains_demo"])
            self.assertGreater(report["sample"]["lookup_count"], 0)
            self.assertIn("quality_gated_token", report)
            self.assertIn("confidence", report)

    def test_live_without_configuration_exits_not_configured(self) -> None:
        with tempfile.TemporaryDirectory() as temp_dir:
            output = Path(temp_dir) / "live.json"
            env = os.environ.copy()
            env.pop("MARGUERITE_GATEWAY_URL", None)
            result = subprocess.run(
                [sys.executable, str(BENCH), "live", "--trace", str(SAMPLE), "--json-out", str(output)],
                text=True,
                encoding="utf-8",
                capture_output=True,
                check=False,
                env=env,
            )
            self.assertEqual(result.returncode, 2, result.stdout + result.stderr)
            self.assertIn("LIVE_NOT_CONFIGURED", result.stdout + result.stderr)
            self.assertIn("未配置", result.stdout + result.stderr)
            self.assertFalse(output.exists())

    def test_small_sample_confidence_is_explicit(self) -> None:
        report = self.evaluate(base_step())
        confidence = report["confidence"]["hit_rate"]
        self.assertEqual(confidence["trials"], 1)
        self.assertIn("样本少", confidence["note"])
        self.assertLess(confidence["lower"], confidence["upper"])


if __name__ == "__main__":
    unittest.main(verbosity=2)
