from __future__ import annotations

from datetime import UTC, datetime
from types import SimpleNamespace
from unittest.mock import AsyncMock

import pytest

import opensquilla.scheduler.heartbeat_service as heartbeat_service_module
from opensquilla.engine.types import DoneEvent, ErrorEvent
from opensquilla.scheduler.dream_handler import make_memory_dream_handler
from opensquilla.scheduler.engine import SchedulerEngine
from opensquilla.scheduler.handlers import _read_transcript_rows, make_agent_run_handler
from opensquilla.scheduler.heartbeat_service import HeartbeatService
from opensquilla.scheduler.jobs import execute_with_timeout
from opensquilla.scheduler.persistence import JobStore
from opensquilla.scheduler.types import CronJob, HandlerResult, JobReservation, JobStatus


@pytest.mark.asyncio
async def test_failed_handler_result_is_a_failed_execution() -> None:
    async def handler(_job: CronJob) -> HandlerResult:
        return HandlerResult(summary="provider not configured", delivery_status="failed")

    execution = await execute_with_timeout(CronJob(id="failed-result"), handler)

    assert execution.success is False
    assert execution.error == "provider not configured"
    assert execution.delivery_status == "failed"


@pytest.mark.asyncio
async def test_dream_error_result_skips_post_hook_and_returns_failed() -> None:
    class _Dream:
        async def run(self) -> object:
            return SimpleNamespace(
                files_processed=2,
                evidence_status="ok",
                apply_status="error",
                error="apply failed",
            )

    post_hook = AsyncMock()
    handler = make_memory_dream_handler(
        build_dream=lambda _agent_id: _Dream(),
        post_dream_hook=post_hook,
    )

    result = await handler(CronJob(id="dream-main"))

    assert result.delivery_status == "failed"
    assert "apply failed" in (result.summary or "")
    post_hook.assert_not_awaited()


class _FailingSessionManager:
    async def get_or_create(self, **_kwargs):  # type: ignore[no-untyped-def]
        raise RuntimeError("session storage offline")


class _UnexpectedTurnRunner:
    def __init__(self) -> None:
        self.called = False

    async def run(self, **_kwargs):  # type: ignore[no-untyped-def]
        self.called = True
        if False:
            yield None


@pytest.mark.asyncio
async def test_cron_session_setup_failure_stops_before_model_execution() -> None:
    runner = _UnexpectedTurnRunner()
    delivery_chain = SimpleNamespace(notify_start=AsyncMock())
    handler = make_agent_run_handler(
        delivery_chain=delivery_chain,  # type: ignore[arg-type]
        turn_runner_ref=lambda: runner,
        session_manager_ref=lambda: _FailingSessionManager(),
    )
    job = CronJob(
        id="cron-session",
        name="session persistence",
        payload={"task": "do work", "agent_id": "main"},
    )

    with pytest.raises(RuntimeError, match="session storage offline"):
        await handler(job)

    assert runner.called is False
    delivery_chain.notify_start.assert_not_awaited()


@pytest.mark.asyncio
async def test_cron_transcript_read_failure_is_not_an_empty_transcript() -> None:
    class _Storage:
        async def read_transcript(self, _session_key: str):
            raise RuntimeError("transcript read failed")

    with pytest.raises(RuntimeError, match="transcript read failed"):
        await _read_transcript_rows(_Storage(), "agent:main:main")


class _ErrorHeartbeatRunner:
    async def run(self, **_kwargs):  # type: ignore[no-untyped-def]
        yield ErrorEvent(message="provider unavailable", code="provider_down")
        yield DoneEvent(text="must not be delivered")


@pytest.mark.asyncio
async def test_heartbeat_error_event_is_not_delivered(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    service = HeartbeatService(
        turn_runner=_ErrorHeartbeatRunner(),
        session_storage=None,
        channel_manager_ref=lambda: None,
    )
    send_delivery = AsyncMock(return_value=None)
    infer_delivery = AsyncMock()
    monkeypatch.setattr(service, "_send_delivery", send_delivery)
    monkeypatch.setattr(heartbeat_service_module, "infer_delivery", infer_delivery)

    with pytest.raises(RuntimeError, match="provider unavailable"):
        await service.run_once(
            reason="scheduled",
            agent_id="main",
            session_key="agent:main:main",
            prompt="Check system health.",
        )

    send_delivery.assert_not_awaited()
    infer_delivery.assert_not_awaited()


def _reservable_job(job_id: str) -> CronJob:
    return CronJob(
        id=job_id,
        name="persistence failure",
        handler_key="noop",
        status=JobStatus.PENDING,
    )


async def _noop_handler(_job: CronJob) -> str:
    return "ok"


@pytest.mark.asyncio
async def test_timer_persistence_failure_releases_reservation(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    async with JobStore(":memory:") as store:
        job = _reservable_job("timer-persistence")
        await store.save(job)
        reservation = await store.reserve_manual_job(
            job.id,
            datetime.now(UTC),
            source="test",
            owner="test",
        )
        assert isinstance(reservation, JobReservation)
        engine = SchedulerEngine(store)
        engine.register_handler("noop", _noop_handler)

        async def fail_save(_execution) -> None:  # type: ignore[no-untyped-def]
            raise RuntimeError("execution insert failed")

        monkeypatch.setattr(store, "save_execution", fail_save)
        with pytest.raises(RuntimeError, match="execution insert failed"):
            await engine._timer._run_single(reservation)

        persisted = await store.get(job.id)
        assert persisted is not None
        assert persisted.reservation_token == ""
        assert persisted.status == JobStatus.PENDING


@pytest.mark.asyncio
async def test_manual_persistence_failure_releases_reservation(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    async with JobStore(":memory:") as store:
        job = _reservable_job("manual-persistence")
        await store.save(job)
        engine = SchedulerEngine(store)
        engine.register_handler("noop", _noop_handler)

        async def fail_save(_execution) -> None:  # type: ignore[no-untyped-def]
            raise RuntimeError("execution insert failed")

        monkeypatch.setattr(store, "save_execution", fail_save)
        with pytest.raises(RuntimeError, match="execution insert failed"):
            await engine.run_job_now(job.id)

        persisted = await store.get(job.id)
        assert persisted is not None
        assert persisted.reservation_token == ""
        assert persisted.status == JobStatus.PENDING
