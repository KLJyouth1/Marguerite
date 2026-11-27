"""模型 id 改写闸门的用例：清单有 / 清单无 / 清单取不到 / 同进程只取一次。

闸门的唯一规则：目标 provider 的 ``/models`` 清单里有该 id 才允许改写；没有或者
取不到都保持原值并记录 ``rewrite_rejected``。用例里的 provider / 模型名全是合成值。
"""

from __future__ import annotations

import asyncio
import copy
from dataclasses import dataclass

import pytest

from opensquilla.engine import model_rewrite_gate as gate
from opensquilla.engine.pipeline import TurnContext
from opensquilla.engine.steps import squilla_router as squilla_router_step
from opensquilla.gateway.config import GatewayConfig

PROVIDER = "mainprov"
BASE_URL = "https://mainprov.test/v1"


@dataclass
class _FakeResolution:
    ready: bool = True
    reason: str = ""
    provider_config: object | None = None


class _FakeProviderConfig:
    provider = PROVIDER
    model = "dummy-base-model"
    api_key = "test-key"
    base_url = BASE_URL


@pytest.fixture(autouse=True)
def _clean_cache():
    gate.reset_cache()
    yield
    gate.reset_cache()


def _seed(monkeypatch: pytest.MonkeyPatch, ids: set[str], *, counter: list[int] | None = None):
    """把 ``/models`` 换成本地清单；``counter`` 记录真实调用次数。"""

    async def fake_fetch(provider: str, model: str, resolution):
        if counter is not None:
            counter.append(1)
        return frozenset(ids), f"GET /models [{provider}]"

    monkeypatch.setattr(gate, "_fetch_listing", fake_fetch)
    monkeypatch.setattr(
        gate,
        "_resolve",
        lambda config, provider, model, session_key: _FakeResolution(
            provider_config=_FakeProviderConfig()
        ),
    )


def _listing(monkeypatch: pytest.MonkeyPatch, ids: set[str]) -> None:
    _seed(monkeypatch, ids)
    asyncio.run(
        gate.ensure_listing(
            config=object(),
            provider=PROVIDER,
            model="dummy-pro-1",
            base_url=BASE_URL,
        )
    )


# ---------------------------------------------------------------------------
# 1) 清单有 -> 允许
# ---------------------------------------------------------------------------


def test_present_allows_rewrite(monkeypatch: pytest.MonkeyPatch) -> None:
    _listing(monkeypatch, {"dummy-base-model", "dummy-pro-1"})
    metadata: dict = {}
    kept = gate.gate_and_record(
        turn_metadata=metadata,
        provider=PROVIDER,
        model_id="dummy-pro-1",
        original="dummy-base-model",
        base_url=BASE_URL,
    )
    assert kept == "dummy-pro-1"
    assert "model_rewrite_rejected" not in metadata


def test_present_matches_prefixed_id_by_bare_name(monkeypatch: pytest.MonkeyPatch) -> None:
    _listing(monkeypatch, {"dummy-pro-1"})
    decision = gate.decide(
        provider=PROVIDER,
        model_id="vendor/dummy-pro-1",
        original="dummy-base-model",
        base_url=BASE_URL,
    )
    assert decision.allowed is True
    assert decision.reason == "in_catalog"


# ---------------------------------------------------------------------------
# 2) 清单没有 -> 不改写并记录
# ---------------------------------------------------------------------------


def test_absent_keeps_original_and_records(monkeypatch: pytest.MonkeyPatch) -> None:
    _listing(monkeypatch, {"dummy-base-model"})
    metadata: dict = {}
    kept = gate.gate_and_record(
        turn_metadata=metadata,
        provider=PROVIDER,
        model_id="dummy-pro-1",
        original="dummy-base-model",
        base_url=BASE_URL,
    )
    assert kept == "dummy-base-model"
    entry = metadata["model_rewrite_rejected"]
    assert entry["original"] == "dummy-base-model"
    assert entry["attempted"] == "dummy-pro-1"
    assert entry["reason"] == "model_not_in_catalog"
    assert entry["catalog_source"] == f"GET /models [{PROVIDER}]"
    assert entry["catalog_status"] == "absent"
    assert metadata["model_rewrite_rejections"] == [entry]


# ---------------------------------------------------------------------------
# 3) 清单取不到 -> 不改写并记录
# ---------------------------------------------------------------------------


def test_unavailable_keeps_original_and_records() -> None:
    # 缓存为空：同步写点只能按「取不到」处理。
    metadata: dict = {}
    kept = gate.gate_and_record(
        turn_metadata=metadata,
        provider=PROVIDER,
        model_id="dummy-pro-1",
        original="dummy-base-model",
        base_url=BASE_URL,
    )
    assert kept == "dummy-base-model"
    entry = metadata["model_rewrite_rejected"]
    assert entry["reason"] == "catalog_unavailable"
    assert entry["catalog_status"] == "unavailable"
    assert entry["original"] == "dummy-base-model"
    assert entry["attempted"] == "dummy-pro-1"


def test_fetch_failure_is_cached_as_unavailable(monkeypatch: pytest.MonkeyPatch) -> None:
    async def failing_fetch(provider: str, model: str, resolution):
        raise RuntimeError("boom")

    monkeypatch.setattr(gate, "_fetch_listing", failing_fetch)
    monkeypatch.setattr(
        gate,
        "_resolve",
        lambda config, provider, model, session_key: _FakeResolution(
            provider_config=_FakeProviderConfig()
        ),
    )
    first = asyncio.run(
        gate.ensure_listing(
            config=object(), provider=PROVIDER, model="dummy-pro-1", base_url=BASE_URL
        )
    )
    second = asyncio.run(
        gate.ensure_listing(
            config=object(), provider=PROVIDER, model="dummy-pro-1", base_url=BASE_URL
        )
    )
    assert first.status == "unavailable"
    assert second.status == "unavailable"
    assert gate.decide(
        provider=PROVIDER,
        model_id="dummy-pro-1",
        original="dummy-base-model",
        base_url=BASE_URL,
    ).allowed is False


# ---------------------------------------------------------------------------
# 4) 同一进程内清单只取一次
# ---------------------------------------------------------------------------


def test_same_process_fetches_listing_once(monkeypatch: pytest.MonkeyPatch) -> None:
    counter: list[int] = []
    _seed(monkeypatch, {"dummy-base-model", "dummy-pro-1"}, counter=counter)
    for _ in range(3):
        asyncio.run(
            gate.ensure_listing(
                config=object(),
                provider=PROVIDER,
                model="dummy-pro-1",
                base_url=BASE_URL,
            )
        )
    assert len(counter) == 1
    # 过期时间写死在模块常量里：300 秒，成功与失败共用。
    assert gate.LISTING_TTL_SECONDS == 300.0


# ---------------------------------------------------------------------------
# 5) 接线：路由步骤在清单缺该 id 时保持原模型并走既有兜底分支
# ---------------------------------------------------------------------------


class _FixedStrategy:
    async def classify(self, message, valid_tiers, routing_history=None):
        return "c2", 0.9, "v4_phase3", copy.deepcopy(
            {"route_class": "R2", "thinking_mode": "T2", "prompt_policy": "P1"}
        )


def _router_config() -> GatewayConfig:
    config = GatewayConfig()
    config.llm.provider = PROVIDER
    config.llm.model = "dummy-base-model"
    config.squilla_router.enabled = True
    config.squilla_router.rollout_phase = "full"
    config.squilla_router.tiers = {
        "c0": {"model": "dummy-nano-1"},
        "c1": {"model": "dummy-mini-1"},
        "c2": {"model": "dummy-pro-1"},
        "c3": {"model": "dummy-max-1"},
    }
    return config


def _run_router_step(config: GatewayConfig) -> TurnContext:
    sr = squilla_router_step
    sr._history_store.clear()
    sr._strategy = None
    sr._strategy_key = None
    ctx = TurnContext(
        message="please summarize this short note",
        session_key="agent:gate:main",
        config=config,
        provider=None,
        model=config.llm.model,
        tool_defs=[],
        system_prompt="system",
        attachments=[],
        metadata={},
    )
    original = sr._get_strategy
    sr._get_strategy = lambda _config: _FixedStrategy()  # type: ignore[assignment]
    try:
        asyncio.run(sr.apply_squilla_router(ctx))
    finally:
        sr._get_strategy = original  # type: ignore[assignment]
        sr._history_store.clear()
    return ctx


def test_router_step_keeps_baseline_when_id_absent(monkeypatch: pytest.MonkeyPatch) -> None:
    _seed(monkeypatch, {"dummy-base-model", "dummy-nano-1", "dummy-mini-1"})
    ctx = _run_router_step(_router_config())
    assert ctx.model == "dummy-base-model"
    assert ctx.metadata["routed_model"] == "dummy-base-model"
    assert ctx.metadata["routed_tier"] == "c2"
    assert ctx.metadata["routed_provider_blocked"] == "model_not_in_catalog"
    assert ctx.metadata["model_rewrite_rejected"]["attempted"] == "dummy-pro-1"


def test_router_step_adopts_when_id_present(monkeypatch: pytest.MonkeyPatch) -> None:
    _seed(monkeypatch, {"dummy-base-model", "dummy-pro-1"})
    ctx = _run_router_step(_router_config())
    assert ctx.model == "dummy-pro-1"
    assert ctx.metadata["routed_model"] == "dummy-pro-1"
    assert "model_rewrite_rejected" not in ctx.metadata
    assert "routed_provider_blocked" not in ctx.metadata
