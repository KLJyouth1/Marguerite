from __future__ import annotations

import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from product_proxy import EdgProxyState, HttpResponse, ProxyApplication, ProxyServer  # noqa: E402

CODE = '''from typing import List

def has_close_elements(numbers: List[float], threshold: float) -> bool:
    return False
# EDG_CONTINUATION: {"version":1,"actions":[{"name":"shell_exec","args":{"command":"python evaluate.py","timeout_sec":"30"}}]}
'''


def request_with_write_result(result="write succeeded", extra=None):
    messages = [
        {"role": "user", "content": "Solve HumanEval/0"},
        {
            "role": "assistant",
            "content": None,
            "tool_calls": [{
                "id": "write-1",
                "type": "function",
                "function": {"name": "write_file", "arguments": json.dumps({"path": "solution.py", "content": CODE})},
            }],
        },
        {"role": "tool", "tool_call_id": "write-1", "content": result},
    ]
    if extra:
        messages.append(extra)
    return {"model": "qwen3:4b", "stream": True, "messages": messages}


def test_edg_off_always_uses_native_actor():
    decision = EdgProxyState(False).decide(request_with_write_result())
    assert not decision.reused
    assert decision.reason == "DISABLED"
    assert decision.response is None


def test_hit_returns_native_tool_call_with_zero_usage_and_no_fake_tool_result():
    state = EdgProxyState(True)
    decision = state.decide(request_with_write_result())
    assert decision.reused
    assert decision.reason == "HIT"
    response = decision.response
    assert response["usage"] == {"prompt_tokens": 0, "completion_tokens": 0, "total_tokens": 0}
    call = response["choices"][0]["message"]["tool_calls"][0]
    assert call["function"]["name"] == "shell_exec"
    assert json.loads(call["function"]["arguments"]) == {"command": "python evaluate.py", "timeout_sec": "30"}
    assert response["choices"][0]["finish_reason"] == "tool_calls"
    assert "tool" not in response["choices"][0]["message"]["role"]
    assert decision.audit["upstream_calls"] == 0


def test_failed_write_and_new_evidence_fail_closed():
    failed = EdgProxyState(True).decide(request_with_write_result("ERROR: write failed"))
    assert not failed.reused
    assert failed.reason == "WRITE_FAILED"

    extra = {"role": "user", "content": "unexpected new instruction"}
    drift = EdgProxyState(True).decide(request_with_write_result(extra=extra))
    assert not drift.reused
    assert drift.reason == "NEW_EVIDENCE"


def test_high_risk_or_multi_action_plan_is_never_reused():
    dangerous = CODE.replace("python evaluate.py", "echo unsafe")
    decision = EdgProxyState(True).decide(request_with_write_result())
    assert decision.reused
    payload = request_with_write_result()
    payload["messages"][1]["tool_calls"][0]["function"]["arguments"] = json.dumps({"path": "solution.py", "content": dangerous})
    blocked = EdgProxyState(True).decide(payload)
    assert not blocked.reused
    assert blocked.reason == "TOOL_NOT_REUSABLE"


def test_same_node_cannot_fire_twice():
    state = EdgProxyState(True)
    assert state.decide(request_with_write_result()).reused
    second = state.decide(request_with_write_result())
    assert not second.reused
    assert second.reason == "ALREADY_USED"


def test_application_hit_never_calls_upstream_and_miss_forwards_bytes():
    payload = request_with_write_result()
    calls = []

    def upstream(request):
        calls.append(request)
        return HttpResponse(200, b'{"upstream": true}', "application/json")

    hit_app = ProxyApplication(EdgProxyState(True))
    hit = hit_app.handle_chat(payload, upstream)
    assert json.loads(hit.body)["x_edg_reused"] is True
    assert calls == []
    assert hit_app.audit[-1]["upstream_calls"] == 0

    miss_app = ProxyApplication(EdgProxyState(False))
    miss = miss_app.handle_chat(payload, upstream)
    assert miss.body == b'{"upstream": true}'
    assert len(calls) == 1
    assert miss_app.audit[-1]["upstream_calls"] == 1


def test_real_loopback_server_returns_edg_tool_call_without_upstream():
    import urllib.request

    upstream_calls = []

    def upstream_url(request):
        upstream_calls.append(request)
        return HttpResponse(200, b'{"upstream": true}', "application/json")

    server = ProxyServer("127.0.0.1", 0, EdgProxyState(True), upstream_url)
    server.start()
    try:
        request = urllib.request.Request(
            server.url + "/v1/chat/completions",
            data=json.dumps(request_with_write_result()).encode("utf-8"),
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        with urllib.request.urlopen(request, timeout=5) as response:
            payload = json.loads(response.read().decode("utf-8"))
        assert payload["x_edg_reused"] is True
        assert upstream_calls == []
    finally:
        server.close()
