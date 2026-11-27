from __future__ import annotations

from app.gateway.channel import register_channel
from app.gateway.channels import OpenAICompatibleChannel


@register_channel
class EchoChannel(OpenAICompatibleChannel):
    """测试用第三方插件：证明渠道可以脱离内置三形态自行注册，且仍受来源类型约束。"""

    kind = "test_echo"
    source_type = "self_hosted"


def test_third_party_channel_plugin_can_register(client, funded, stub_upstream, auth_headers):
    kinds = client.get("/api/gateway/admin/channel-kinds", headers=auth_headers)
    assert kinds.status_code == 200
    assert "test_echo" in {item["kind"] for item in kinds.json()["data"]}

    created = client.post("/api/gateway/admin/channels", headers=auth_headers, json={
        "name": "第三方插件渠道",
        "kind": "test_echo",
        "provider": "community",
        "base_url": stub_upstream,
        "credential_kind": "none",
        "models": [{
            "public_id": "marguerite-m-lite",
            "upstream_model": "stub-chat-1",
            "version": "2026-11",
            "capabilities": {"stream": True, "tools": False, "vision": False,
                             "context_window": 8192, "max_output": 1024},
            "price": {"currency": "CNY", "input_micros_per_mtok": 0,
                      "output_micros_per_mtok": 0, "cached_input_micros_per_mtok": 0},
        }],
    })
    assert created.status_code == 200, created.text
    assert created.json()["source_type"] == "self_hosted"

    key = client.post("/api/gateway/admin/keys", headers=auth_headers,
                      json={"org_id": "org_gateway_test", "name": "plugin"}).json()["key"]
    response = client.post("/v1/chat/completions", headers={"Authorization": f"Bearer {key}"}, json={
        "model": "marguerite-m-lite",
        "messages": [{"role": "user", "content": "hi"}],
        "max_tokens": 16,
    })
    assert response.status_code == 200, response.text
    assert response.headers["X-Marguerite-Model"] == "marguerite-m-lite"
    assert "X-Marguerite-Upstream-Provider" not in response.headers
