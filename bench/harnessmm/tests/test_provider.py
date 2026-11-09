from __future__ import annotations

import importlib.util
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(HERE))
SPEC = importlib.util.spec_from_file_location("harnessmm_cli", HERE / "run.py")
CLI = importlib.util.module_from_spec(SPEC)
assert SPEC.loader is not None
SPEC.loader.exec_module(CLI)


def test_ollama_request_disables_qwen_template_thinking(monkeypatch):
    captured = {}
    payload = {
        "choices": [{"message": {"tool_calls": [{
            "id": "call-1",
            "type": "function",
            "function": {"name": "submit", "arguments": "{}"},
        }]}}],
        "usage": {"prompt_tokens": 3, "completion_tokens": 2, "total_tokens": 5},
    }

    class Response:
        def __enter__(self):
            return self

        def __exit__(self, *args):
            return False

        def read(self):
            return json.dumps(payload).encode("utf-8")

    def fake_urlopen(request, timeout):
        captured.update(json.loads(request.data.decode("utf-8")))
        return Response()

    monkeypatch.setattr(CLI.urllib.request, "urlopen", fake_urlopen)
    budget = CLI.ActorBudget(100, 10)
    provider = CLI.OllamaProvider("http://127.0.0.1:11434", "qwen3:4b", 42, 0.0, 10, 5, budget)
    step = provider.complete([], [])
    assert captured["think"] is False
    assert captured["chat_template_kwargs"]["enable_thinking"] is False
    assert captured["max_tokens"] == 10
    assert step.action == "submit"
    assert step.usage_estimated is False
