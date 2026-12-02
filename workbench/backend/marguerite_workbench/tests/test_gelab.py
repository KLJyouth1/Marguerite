"""GELab-Zero 骨架测试（Workbench 后端）。

离线确定性：不发真实 HTTP、不执行 ADB、不下载权重、不读密钥。
HTTP 探测用注入的假 getter；ADB 设备用注入的假 lister。
FastAPI 路由（router.py）只在 fastapi 可导入时测挂载，否则跳过——
核心逻辑（config / service / tasks / mcp）是纯标准库，不依赖 FastAPI。

跑法（仓库根目录）：
    cd workbench/backend && python -m pytest marguerite_workbench/tests/test_gelab.py -q
"""

from __future__ import annotations

import os

import pytest

from marguerite_workbench.gelab import config as config_mod
from marguerite_workbench.gelab import mcp as mcp_mod
from marguerite_workbench.gelab import service as service_mod
from marguerite_workbench.gelab import tasks as tasks_mod

MODEL = "stepfun-ai/GELab-Zero-4B-preview"


@pytest.fixture(autouse=True)
def _clean_env(monkeypatch):
    for key in ("MARGUERITE_GELAB_ENABLED", "MARGUERITE_GELAB_PROVIDER",
                "MARGUERITE_GELAB_ENDPOINT", "MARGUERITE_GELAB_MODEL",
                "MARGUERITE_GELAB_DEVICE", "MARGUERITE_GELAB_MCP_URL"):
        monkeypatch.delenv(key, raising=False)


def _fake_tags(models):
    def _get(url):
        assert url.endswith("/api/tags")
        return {"models": [{"name": name} for name in models]}
    return _get


def _fake_unreachable(url):
    return None


def _enabled_config(**overrides):
    kwargs = {"enabled": True}
    kwargs.update(overrides)
    return config_mod.GelabConfig(**kwargs)


# -- 配置 --------------------------------------------------------------------

def test_config_defaults_disabled_and_model_is_verified_preview():
    cfg = config_mod.load_config()
    assert cfg.enabled is False
    assert cfg.model == MODEL
    assert cfg.validate() == []


def test_config_env_overrides_provider_and_endpoint(monkeypatch):
    monkeypatch.setenv("MARGUERITE_GELAB_PROVIDER", "vllm")
    monkeypatch.setenv("MARGUERITE_GELAB_ENDPOINT", "http://localhost:8000")
    cfg = config_mod.load_config()
    assert (cfg.provider, cfg.endpoint) == ("vllm", "http://localhost:8000")


def test_config_validate_rejects_bad_provider_device_and_model():
    bad = config_mod.GelabConfig(enabled=True, provider="x", device="y")
    assert len(bad.validate()) == 2
    wrong = config_mod.GelabConfig(enabled=True, model="other/GELab-Zero-4B")
    assert any("预览版" in p for p in wrong.validate())


def test_describe_model_facts_are_frozen():
    card = config_mod.describe_model()
    assert card["hf_id"] == MODEL
    assert card["base"] == "Qwen3-VL-4B-Instruct"
    assert card["context_tokens"] == 262_144
    assert card["licenses"] == {"code": "MIT", "weights": "Apache-2.0",
                                "yadb": "LGPL-3.0-only",
                                "yadb_note": "YADB 为 LGPL v3，集成时须法务复核使用方式"}


# -- 状态探测三档 --------------------------------------------------------------

def test_probe_not_configured_when_disabled():
    st = service_mod.probe(config_mod.load_config())
    assert st.overall == service_mod.GelabOverall.NOT_CONFIGURED
    assert st.ollama_reachable is None


def test_probe_unreachable_when_endpoint_down():
    st = service_mod.probe(_enabled_config(), http_get_json=_fake_unreachable)
    assert st.overall == service_mod.GelabOverall.UNREACHABLE
    assert st.ollama_reachable is False


def test_probe_unreachable_when_model_missing():
    st = service_mod.probe(_enabled_config(),
                           http_get_json=_fake_tags(["other-model:latest"]))
    assert st.overall == service_mod.GelabOverall.UNREACHABLE
    assert st.model_present is False


def test_probe_ready_when_model_listed():
    st = service_mod.probe(
        _enabled_config(), http_get_json=_fake_tags([f"{MODEL}:latest"]),
        adb_lister=lambda: ["emulator-5554"])
    assert st.overall == service_mod.GelabOverall.READY
    assert st.model_present is True
    assert st.devices == ["emulator-5554"]


def test_probe_adb_never_runs_adb_by_default():
    adb = service_mod.probe_adb()
    assert adb.status == "not_connected"
    assert adb.devices == []
    assert "不执行真实 ADB 命令" in adb.detail


# -- 任务提交 ------------------------------------------------------------------

def test_submit_not_connected_when_unconfigured():
    queue = tasks_mod.TaskQueue()
    cfg = config_mod.load_config()
    sub = queue.submit(instruction="打开设置", config=cfg,
                       status=service_mod.probe(cfg))
    assert sub.status == "not_connected"
    assert sub.state == tasks_mod.TaskState.DRAFT
    assert sub.id == ""


def test_submit_rejects_empty_instruction():
    queue = tasks_mod.TaskQueue()
    cfg = config_mod.load_config()
    with pytest.raises(ValueError, match="任务描述为空"):
        queue.submit(instruction="  ", config=cfg,
                     status=service_mod.probe(cfg))


def test_submit_queued_placeholder_when_ready_and_device_present():
    queue = tasks_mod.TaskQueue()
    cfg = _enabled_config()
    status = service_mod.probe(
        cfg, http_get_json=_fake_tags([f"{MODEL}:latest"]),
        adb_lister=lambda: ["emulator-5554"])
    sub = queue.submit(instruction="打开设置", config=cfg, status=status)
    assert sub.status == "queued"
    assert sub.state == tasks_mod.TaskState.QUEUED
    assert "未执行" in sub.detail
    assert queue.get(sub.id) is not None


def test_submit_not_connected_when_no_device():
    queue = tasks_mod.TaskQueue()
    cfg = _enabled_config()
    status = service_mod.probe(cfg, http_get_json=_fake_tags([f"{MODEL}:latest"]))
    sub = queue.submit(instruction="打开设置", config=cfg, status=status)
    assert sub.status == "not_connected"
    assert "ADB 设备" in sub.detail


# -- MCP -----------------------------------------------------------------------

def test_mcp_not_connected_without_url_and_no_invented_tools():
    result = mcp_mod.mcp_status(config_mod.load_config())
    assert result["status"] == "not_connected"
    assert result["known_tools"] == []
    assert result["privacy_mode"] == "high"


def test_mcp_configured_url_is_not_verified_without_a_request():
    cfg = config_mod.GelabConfig(mcp_url="http://localhost:8931/mcp")
    result = mcp_mod.mcp_status(cfg)
    assert result["status"] == "not_verified"


# -- 路由挂载（fastapi 存在时才测） ---------------------------------------------

def test_router_mounts_under_api_gelab():
    pytest.importorskip("fastapi")
    from fastapi import FastAPI
    from fastapi.testclient import TestClient

    from marguerite_workbench.gelab.router import router as gelab_router

    app = FastAPI()
    app.include_router(gelab_router)
    client = TestClient(app, raise_server_exceptions=False)
    resp = client.get("/api/gelab/status")
    assert resp.status_code == 200
    assert resp.json()["overall"] == "not_configured"
    resp = client.post("/api/gelab/tasks", json={"instruction": "打开设置"})
    assert resp.status_code == 200
    assert resp.json()["status"] == "not_connected"
    resp = client.get("/api/gelab/model")
    assert resp.json()["hf_id"] == MODEL
