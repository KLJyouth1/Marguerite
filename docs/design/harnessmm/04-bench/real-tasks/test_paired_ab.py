from __future__ import annotations

import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

HERE = Path(__file__).resolve().parent
SPEC = importlib.util.spec_from_file_location("paired_ab", HERE / "paired_ab.py")
assert SPEC and SPEC.loader
MODULE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MODULE)


class PairedAbTests(unittest.TestCase):
    def test_task_set_sources_exist(self) -> None:
        tasks = MODULE.load_tasks(MODULE.DEFAULT_TASK_SET, set())
        self.assertEqual(len(tasks), 7)
        self.assertEqual({task["id"] for task in tasks}, {"01-refactor", "02-bugfix", "03-tool", "05-data", "08-memory", "11-ambiguous", "12-error-recovery"})

    def test_harness_ttft_recognizes_real_event_names_only(self) -> None:
        self.assertTrue(MODULE.is_model_output_event("session.event.text_delta"))
        self.assertTrue(MODULE.is_model_output_event("session.event.thinking"))
        self.assertTrue(MODULE.is_model_output_event("session.event.tool_call"))
        self.assertFalse(MODULE.is_model_output_event("session.event.done"))

    def test_error_redacts_provider_key(self) -> None:
        self.assertEqual(MODULE.safe_error(RuntimeError("bad sk-live-secret"), "sk-live-secret"), "RuntimeError: bad [REDACTED]")

    def test_safe_path_rejects_escape(self) -> None:
        with tempfile.TemporaryDirectory() as raw:
            workspace = Path(raw).resolve()
            with self.assertRaises(ValueError):
                MODULE.safe_path(workspace, "../outside.txt")
            self.assertEqual(MODULE.safe_path(workspace, "nested/a.txt"), workspace / "nested" / "a.txt")

    def test_tool_accuracy_separates_invalid_call_from_execution_failure(self) -> None:
        calls = [
            {"name": "shell_exec", "match": "correct", "execution_status": "failed"},
            {"name": "write_file", "match": "correct", "execution_status": "succeeded"},
        ]
        accuracy = MODULE.judge_tools(calls, [["shell_exec"], ["write_file"], ["read_file"]])
        self.assertEqual(accuracy, {"correct": 2, "wrong": 0, "missing": 1, "value": 2 / 3})

    def test_usage_missing_is_sticky_not_zero(self) -> None:
        usage = MODULE.empty_usage()
        MODULE.add_usage(usage, {"prompt_tokens": 10, "completion_tokens": 2, "total_tokens": 12, "cache_read_tokens": 4, "cache_creation_tokens": None, "usage_complete": True})
        MODULE.add_usage(usage, {"prompt_tokens": 5, "completion_tokens": 1, "total_tokens": 6, "cache_read_tokens": 0, "cache_creation_tokens": None, "usage_complete": True})
        self.assertEqual(usage["total_tokens"], 18)
        MODULE.add_usage(usage, MODULE.empty_usage())
        MODULE.add_usage(usage, {"prompt_tokens": 100, "completion_tokens": 1, "total_tokens": 101, "cache_read_tokens": None, "cache_creation_tokens": None, "usage_complete": True})
        self.assertFalse(usage["usage_complete"])
        self.assertIsNone(usage["total_tokens"])

    def result(self, arm: str, success: bool, total: int | None) -> dict:
        complete = total is not None
        return {
            "task_id": "T", "repeat": 0, "arm": arm, "run_status": "EXECUTED", "success": success,
            "tool_accuracy": {"correct": 1, "wrong": 0, "missing": 0},
            "usage": {"prompt_tokens": total, "completion_tokens": 0 if complete else None, "total_tokens": total, "usage_complete": complete},
            "ttft_ms": [100.0] if arm == "bare" else [150.0],
        }

    def test_summary_uses_only_pairs_and_preserves_missing_usage(self) -> None:
        results = [self.result("bare", True, 10), self.result("harness", False, 15), {**self.result("bare", True, 20), "task_id": "UNPAIRED"}]
        summary = MODULE.summarize(results)
        self.assertEqual(summary["paired_count"], 1)
        self.assertEqual(summary["metrics"]["bare"]["completion_rate"], 1.0)
        self.assertEqual(summary["metrics"]["harness"]["completion_rate"], 0.0)
        self.assertEqual(summary["harness_minus_bare"]["total_token"], 5)
        missing = MODULE.summarize([self.result("bare", True, None), self.result("harness", False, 15)])
        self.assertIsNone(missing["metrics"]["bare"]["token"]["total"])
        self.assertIsNone(missing["harness_minus_bare"]["total_token"])

    def test_openai_stream_collects_tool_call_and_real_usage(self) -> None:
        class Handler(BaseHTTPRequestHandler):
            def do_POST(self) -> None:
                length = int(self.headers.get("Content-Length", "0"))
                payload = json.loads(self.rfile.read(length))
                assert payload["stream"] is True
                self.send_response(200)
                self.send_header("Content-Type", "text/event-stream")
                self.end_headers()
                chunks = [
                    {"choices": [{"delta": {"tool_calls": [{"index": 0, "id": "call-1", "function": {"name": "write_file", "arguments": "{\"path\":\"a.txt\","}}]}}]},
                    {"choices": [{"delta": {"tool_calls": [{"index": 0, "function": {"arguments": "\"content\":\"x\"}"}}]}}]},
                    {"choices": [], "usage": {"prompt_tokens": 11, "completion_tokens": 3, "total_tokens": 14, "prompt_tokens_details": {"cached_tokens": 5}}},
                ]
                for chunk in chunks:
                    self.wfile.write(("data: " + json.dumps(chunk) + "\n\n").encode("utf-8"))
                    self.wfile.flush()
                self.wfile.write(b"data: [DONE]\n\n")

            def log_message(self, *_args) -> None:
                return

        server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        try:
            provider = MODULE.OpenAIStream(f"http://127.0.0.1:{server.server_port}/v1", "fake", "", 0.0, 100, 5)
            response = provider.complete([{"role": "user", "content": "test"}], MODULE.tool_schemas())
        finally:
            server.shutdown()
            server.server_close()
            thread.join(timeout=5)
        self.assertEqual(response["tool_calls"][0]["name"], "write_file")
        self.assertEqual(response["tool_calls"][0]["args"], {"path": "a.txt", "content": "x"})
        self.assertEqual(response["usage"]["total_tokens"], 14)
        self.assertIsNotNone(response["ttft_ms"])

    def test_default_cli_emits_not_run_without_calling_model(self) -> None:
        with tempfile.TemporaryDirectory() as raw:
            output = Path(raw)
            completed = subprocess.run([sys.executable, str(HERE / "paired_ab.py"), "--tasks", "11-ambiguous", "--run-id", "plan", "--output-root", str(output)], capture_output=True, text=True, encoding="utf-8", timeout=30, check=False)
            self.assertEqual(completed.returncode, 0, completed.stderr)
            run_root = output / "plan"
            manifest = json.loads((run_root / "manifest.json").read_text(encoding="utf-8"))
            summary = json.loads((run_root / "summary.json").read_text(encoding="utf-8"))
            self.assertEqual(manifest["status"], "NOT_RUN")
            self.assertEqual(summary["paired_count"], 0)
            self.assertIsNone(summary["metrics"]["bare"]["completion_rate"])
            self.assertIn("没有任何模型效果数字", (run_root / "report.md").read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main(verbosity=2)
