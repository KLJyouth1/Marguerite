from __future__ import annotations

import json
import sys
from pathlib import Path

import yaml

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from product_live import _upstream, build_model_files, build_prompt, usage_from_raw  # noqa: E402

TASK = {
    "task_id": "HumanEval/0",
    "prompt": "def add_one(x: int) -> int:\n    pass\n",
    "entry_point": "add_one",
    "test": "def check(candidate):\n    assert candidate(1) == 2\n",
}


def test_product_model_files_are_local_isolated_and_secret_free(tmp_path):
    config_dir = build_model_files(tmp_path, "http://127.0.0.1:32123", max_tokens=2048, temperature=0.0)
    config_text = (config_dir / "config.yaml").read_text(encoding="utf-8")
    models_text = (config_dir / "models.json").read_text(encoding="utf-8")
    config = yaml.safe_load(config_text)
    models = json.loads(models_text)
    assert config["model"]["provider"] == "custom"
    assert config["model"]["model_name"] == "qwen3:4b"
    assert config["model"]["base_url"] == "http://127.0.0.1:32123"
    assert config["plan"]["auto_decompose"] is False
    providers = json.loads((config_dir / "custom_providers.json").read_text(encoding="utf-8"))
    assert providers["providers"][0]["baseUrl"] == "http://127.0.0.1:32123"
    assert providers["providers"][0]["timeoutSecs"] == 600
    profile = models["profiles"]["local-edg-bench"]
    assert profile["temperature"] == 0.0
    assert profile["max_tokens"] == 2048
    assert "api_key" not in config_text.lower()
    assert "api_key" not in models_text.lower()


def test_product_prompt_has_literal_edg_plan_and_required_real_test():
    prompt = build_prompt(TASK)
    assert "HumanEval/0" in prompt
    assert TASK["prompt"] in prompt
    assert "solution.py" in prompt
    assert "# EDG_CONTINUATION:" in prompt
    assert '"command": "python evaluate.py"' in prompt
    assert '"timeout_sec": "30"' in prompt
    assert "必须实际执行" in prompt


def test_usage_from_raw_uses_provider_fields_and_marks_missing():
    raw = [
        {"response": {"usage": {"prompt_tokens": 10, "completion_tokens": 3, "total_tokens": 13}}},
        {"response": {"usage": {"prompt_tokens": 7, "completion_tokens": 2}}},
    ]
    usage = usage_from_raw(raw)
    assert usage == {"prompt_tokens": 17, "actor_tokens": 5, "total_tokens": 22, "estimated": False}
    assert usage_from_raw([{"response": {}}])["estimated"] is True


def test_upstream_persists_each_raw_exchange_immediately(tmp_path, monkeypatch):
    payload = {"choices": [], "usage": {"prompt_tokens": 1, "completion_tokens": 1, "total_tokens": 2}}

    class Response:
        status = 200
        headers = {"Content-Type": "application/json"}

        def __enter__(self):
            return self

        def __exit__(self, *args):
            return False

        def read(self):
            return json.dumps(payload).encode("utf-8")

    monkeypatch.setattr("product_live.urllib.request.urlopen", lambda *args, **kwargs: Response())
    raw = []
    raw_dir = tmp_path / "raw"
    _upstream({"model": "qwen3:4b", "messages": []}, "http://127.0.0.1:11434", 10, 0.0, 42, raw, raw_dir)
    stored = json.loads((raw_dir / "call-001.json").read_text(encoding="utf-8"))
    assert stored["response"] == payload
    assert stored["request"]["stream"] is False
    assert len(raw) == 1


def test_upstream_failure_is_persisted_and_returned_as_502(tmp_path, monkeypatch):
    import urllib.error

    monkeypatch.setattr("product_live.urllib.request.urlopen", lambda *args, **kwargs: (_ for _ in ()).throw(urllib.error.URLError("boom")))
    raw = []
    raw_dir = tmp_path / "raw"
    response = _upstream({"model": "qwen3:4b", "messages": []}, "http://127.0.0.1:11434", 10, 0.0, 42, raw, raw_dir)
    assert response.status == 502
    stored = json.loads((raw_dir / "call-001.json").read_text(encoding="utf-8"))
    assert stored["response"]["error"] == "upstream_transport_error"
    assert "boom" in stored["response"]["detail"]
