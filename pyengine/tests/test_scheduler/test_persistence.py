from __future__ import annotations

import asyncio
import sqlite3
from datetime import UTC, datetime, timedelta, timezone

import pytest

from opensquilla.gateway.boot import (
    _task_runtime_envelope_host_execute,
    _task_runtime_envelope_owner,
)
from opensquilla.gateway.routing import build_cron_route_envelope, tool_context_from_envelope
from opensquilla.scheduler.persistence import JobStore
from opensquilla.scheduler.types import CronJob, JobExecution, JobReservation, ScheduleKind


@pytest.mark.asyncio
async def test_scheduler_persistence_round_trips_tool_policy(tmp_path) -> None:
    store = JobStore(str(tmp_path / "scheduler.db"))
    await store.open()
    try:
        job = CronJob(
            id="policy",
            name="Policy",
            cron_expr="*/5 * * * *",
            schedule_raw="*/5 * * * *",
            handler_key="agent_run",
            tool_policy={
                "profile": "minimal",
                "also_allow": ["memory_search"],
                "deny": ["web_fetch"],
            },
        )

        await store.save(job)
        loaded = await store.get("policy")
    finally:
        await store.close()

    assert loaded is not None
    assert loaded.tool_policy == {
        "profile": "minimal",
        "also_allow": ["memory_search"],
        "deny": ["web_fetch"],
    }


@pytest.mark.asyncio
async def test_open_migrates_legacy_jobs_without_deduplicating_existing_rows(tmp_path) -> None:
    db_path = tmp_path / "legacy-scheduler.db"
    with sqlite3.connect(db_path) as conn:
        conn.execute(
            """
            CREATE TABLE scheduler_jobs (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL DEFAULT '',
                cron_expr TEXT NOT NULL,
                handler_key TEXT NOT NULL,
                payload TEXT NOT NULL DEFAULT '{}',
                status TEXT NOT NULL DEFAULT 'pending',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                last_run_at TEXT,
                next_run_at TEXT,
                run_count INTEGER NOT NULL DEFAULT 0,
                error_count INTEGER NOT NULL DEFAULT 0,
                last_error TEXT,
                max_retries INTEGER NOT NULL DEFAULT 3,
                jitter_seconds REAL NOT NULL DEFAULT 0.0
            )
            """
        )
        for job_id in ("legacy-a", "legacy-b"):
            conn.execute(
                """
                INSERT INTO scheduler_jobs
                    (id, name, cron_expr, handler_key, created_at, updated_at)
                VALUES (?, ?, ?, ?, ?, ?)
                """,
                (
                    job_id,
                    "duplicate",
                    "*/5 * * * *",
                    "agent_run",
                    "2026-01-01T00:00:00+00:00",
                    "2026-01-01T00:00:00+00:00",
                ),
            )

    store = JobStore(str(db_path))
    await store.open()
    try:
        jobs = await store.list_active()
    finally:
        await store.close()

    assert {job.id for job in jobs} == {"legacy-a", "legacy-b"}
    assert {job.idempotency_key for job in jobs} == {""}
    assert {job.creator_host_execute for job in jobs} == {False}

    with sqlite3.connect(db_path) as conn:
        columns = {
            row[1] for row in conn.execute("PRAGMA table_info(scheduler_jobs)").fetchall()
        }
    assert "creator_host_execute" in columns


@pytest.mark.asyncio
async def test_legacy_owner_row_without_host_authority_fails_closed(tmp_path) -> None:
    db_path = tmp_path / "legacy-owner-scheduler.db"
    with sqlite3.connect(db_path) as conn:
        conn.execute(
            """
            CREATE TABLE scheduler_jobs (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL DEFAULT '',
                cron_expr TEXT NOT NULL,
                handler_key TEXT NOT NULL,
                payload TEXT NOT NULL DEFAULT '{}',
                status TEXT NOT NULL DEFAULT 'pending',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL,
                last_run_at TEXT,
                next_run_at TEXT,
                run_count INTEGER NOT NULL DEFAULT 0,
                error_count INTEGER NOT NULL DEFAULT 0,
                last_error TEXT,
                max_retries INTEGER NOT NULL DEFAULT 3,
                jitter_seconds REAL NOT NULL DEFAULT 0.0,
                creator_is_owner INTEGER NOT NULL DEFAULT 0,
                run_mode TEXT NOT NULL DEFAULT '',
                elevated TEXT NOT NULL DEFAULT '',
                execution_target TEXT NOT NULL DEFAULT ''
            )
            """
        )
        conn.execute(
            """
            INSERT INTO scheduler_jobs
                (id, name, cron_expr, handler_key, created_at, updated_at,
                 creator_is_owner, run_mode, elevated, execution_target)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            """,
            (
                "legacy-owner",
                "Legacy owner",
                "*/5 * * * *",
                "agent_run",
                "2026-01-01T00:00:00+00:00",
                "2026-01-01T00:00:00+00:00",
                1,
                "full",
                "full",
                "host",
            ),
        )

    store = JobStore(str(db_path))
    await store.open()
    try:
        job = await store.get("legacy-owner")
    finally:
        await store.close()

    assert job is not None
    assert job.creator_is_owner is True
    assert job.creator_host_execute is False
    envelope = build_cron_route_envelope(job, session_key="cron:legacy-owner")
    assert _task_runtime_envelope_owner(envelope) is False
    assert _task_runtime_envelope_host_execute(envelope) is False
    assert envelope.metadata["run_mode"] == "safe"
    assert envelope.metadata["execution_target"] == "sandbox"
    assert "elevated" not in envelope.metadata

    ctx = tool_context_from_envelope(
        envelope,
        is_owner=_task_runtime_envelope_owner(envelope),
        host_execute_allowed=_task_runtime_envelope_host_execute(envelope),
    )
    assert ctx.is_owner is False
    assert ctx.run_mode == "safe"
    assert ctx.allowed_tools is not None
    assert "exec_command" in ctx.denied_tools


@pytest.mark.asyncio
async def test_due_checks_treat_offset_timestamps_as_absolute_time(tmp_path) -> None:
    store = JobStore(str(tmp_path / "scheduler.db"))
    await store.open()
    try:
        job = CronJob(
            id="offset-at",
            name="Offset AT",
            cron_expr="2026-05-25T16:15:00+08:00",
            schedule_kind=ScheduleKind.AT,
            schedule_raw="2026-05-25T16:15:00+08:00",
            handler_key="static_message",
            next_run_at=datetime.fromisoformat("2026-05-25T16:15:00+08:00"),
            delete_after_run=True,
        )
        await store.save(job)

        now = datetime.fromisoformat("2026-05-25T08:19:31+00:00")
        due_jobs = [due_job async for due_job in store.iter_due(now)]
        reservation = await store.reserve_due_job("offset-at", now)
    finally:
        await store.close()

    assert [due_job.id for due_job in due_jobs] == ["offset-at"]
    assert isinstance(reservation, JobReservation)
    assert reservation.job.id == "offset-at"


@pytest.mark.asyncio
async def test_open_normalizes_existing_offset_timestamps_for_due_checks(tmp_path) -> None:
    db_path = tmp_path / "scheduler.db"
    store = JobStore(str(db_path))
    await store.open()
    await store.close()

    with sqlite3.connect(db_path) as conn:
        conn.execute(
            """
            INSERT INTO scheduler_jobs
                (id, name, cron_expr, handler_key, created_at, updated_at,
                 next_run_at, schedule_kind, schedule_raw, delete_after_run)
            VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            """,
            (
                "legacy-offset-at",
                "Legacy Offset AT",
                "2026-05-25T16:15:00+08:00",
                "static_message",
                "2026-05-25T08:12:36.504054+00:00",
                "2026-05-25T08:12:36.508732+00:00",
                "2026-05-25T16:15:00+08:00",
                "at",
                "2026-05-25T16:15:00+08:00",
                1,
            ),
        )

    store = JobStore(str(db_path))
    await store.open()
    try:
        now = datetime.fromisoformat("2026-05-25T08:19:31+00:00")
        loaded = await store.get("legacy-offset-at")
        due_jobs = [due_job async for due_job in store.iter_due(now)]
    finally:
        await store.close()

    assert loaded is not None
    assert loaded.next_run_at == datetime.fromisoformat("2026-05-25T08:15:00+00:00")
    assert [due_job.id for due_job in due_jobs] == ["legacy-offset-at"]


def _job_with_schedule(job_id: str, *, next_run_at: datetime | None = None) -> CronJob:
    return CronJob(
        id=job_id,
        name=job_id,
        cron_expr="*/5 * * * *",
        handler_key="static_message",
        next_run_at=next_run_at,
    )


@pytest.mark.asyncio
async def test_prune_runs_deletes_only_finished_history_never_jobs_or_future_runs() -> None:
    now = datetime.now(UTC)
    async with JobStore(":memory:") as store:
        active = _job_with_schedule(
            "active",
            next_run_at=now + timedelta(hours=1),
        )
        paused = _job_with_schedule("paused")
        paused.enabled = False
        pending = _job_with_schedule(
            "pending-due",
            next_run_at=now - timedelta(minutes=1),
        )
        await store.save(active)
        await store.save(paused)
        await store.save(pending)

        old_started = now - timedelta(days=31)
        await store.save_execution(
            JobExecution(
                id="old-finished",
                job_id=active.id,
                started_at=old_started,
                finished_at=old_started + timedelta(seconds=1),
                success=True,
            )
        )
        await store.save_execution(
            JobExecution(
                id="old-unfinished",
                job_id=active.id,
                started_at=old_started,
                finished_at=None,
                success=False,
            )
        )
        await store.save_execution(
            JobExecution(
                id="recent-finished",
                job_id=active.id,
                started_at=now - timedelta(days=1),
                finished_at=now - timedelta(days=1) + timedelta(seconds=1),
                success=True,
            )
        )

        deleted = await store.prune_runs(max_age_days=30, max_per_job=100)

        assert deleted == 1
        async with store._db().execute(
            "SELECT id FROM scheduler_runs ORDER BY id"
        ) as cursor:
            remaining = [row[0] for row in await cursor.fetchall()]
        assert remaining == ["old-unfinished", "recent-finished"]
        assert (await store.get(active.id)) is not None
        assert (await store.get(paused.id)) is not None
        assert (await store.get(pending.id)) is not None
        due = [job.id async for job in store.iter_due(now)]
        assert due == [pending.id]


@pytest.mark.asyncio
async def test_prune_runs_keeps_newest_finished_rows_per_job() -> None:
    now = datetime.now(UTC)
    async with JobStore(":memory:") as store:
        job = _job_with_schedule("history")
        await store.save(job)
        for index in range(4):
            started = now - timedelta(hours=4 - index)
            finished = started + timedelta(seconds=1)
            await store.save_execution(
                JobExecution(
                    id=f"run-{index}",
                    job_id=job.id,
                    started_at=started,
                    finished_at=finished,
                    success=True,
                )
            )
        await store.save_execution(
            JobExecution(
                id="unfinished-oldest",
                job_id=job.id,
                started_at=now - timedelta(hours=5),
                finished_at=None,
                success=False,
            )
        )

        deleted = await store.prune_runs(max_age_days=30, max_per_job=2)

        # The unfinished row is protected and does not consume the two-row
        # retention allowance for finished history.
        assert deleted == 2
        executions = await store.list_executions(job.id, limit=10)
        assert [execution.id for execution in executions] == [
            "run-3",
            "run-2",
            "unfinished-oldest",
        ]


@pytest.mark.asyncio
async def test_prune_runs_age_cutoff_uses_absolute_time_for_offsets() -> None:
    now = datetime(2026, 12, 6, tzinfo=UTC)
    cutoff = now - timedelta(days=30)
    async with JobStore(":memory:") as store:
        job = _job_with_schedule("offset-history")
        await store.save(job)

        # 2026-11-05T19:00:00-05:00 is exactly the UTC cutoff, although its
        # local date/time sorts before the UTC cutoff as text.
        recent_started = cutoff.astimezone(timezone(timedelta(hours=-5)))
        await store.save_execution(
            JobExecution(
                id="at-cutoff-negative-offset",
                job_id=job.id,
                started_at=recent_started,
                finished_at=recent_started + timedelta(seconds=1),
                success=True,
            )
        )
        old_started = cutoff - timedelta(days=1)
        await store.save_execution(
            JobExecution(
                id="old-utc",
                job_id=job.id,
                started_at=old_started,
                finished_at=old_started + timedelta(seconds=1),
                success=True,
            )
        )

        deleted = await store.prune_runs(max_age_days=30, max_per_job=100, now=now)

        assert deleted == 1
        executions = await store.list_executions(job.id, limit=10)
        assert [execution.id for execution in executions] == ["at-cutoff-negative-offset"]


@pytest.mark.asyncio
async def test_timer_runs_history_maintenance_on_existing_loop_cadence(monkeypatch) -> None:
    from opensquilla.scheduler.timer import SchedulerTimer

    async with JobStore(":memory:") as store:
        timer = SchedulerTimer(
            store,
            handlers={},
            run_retention_days=30,
            max_runs_per_job=100,
            run_prune_interval_seconds=3600,
        )
        calls = 0

        async def fake_prune(*, max_age_days: int, max_per_job: int) -> int:
            nonlocal calls
            calls += 1
            assert (max_age_days, max_per_job) == (30, 100)
            return 0

        monkeypatch.setattr(store, "prune_runs", fake_prune)
        await timer._maybe_prune_runs(now=datetime(2026, 12, 6, tzinfo=UTC))
        await timer._maybe_prune_runs(
            now=datetime(2026, 12, 6, 0, 59, tzinfo=UTC)
        )
        assert calls == 1

        await timer._maybe_prune_runs(
            now=datetime(2026, 12, 6, 1, 1, tzinfo=UTC)
        )
        assert calls == 2


@pytest.mark.asyncio
async def test_timer_history_prune_failure_is_visible_and_does_not_block_due_jobs(
    monkeypatch,
    caplog,
) -> None:
    from opensquilla.scheduler.timer import SchedulerTimer

    async with JobStore(":memory:") as store:
        job = _job_with_schedule(
            "due-after-prune-error",
            next_run_at=datetime.now(UTC) - timedelta(seconds=1),
        )
        await store.save(job)
        timer = SchedulerTimer(store, handlers={})

        async def failing_prune(*, max_age_days: int, max_per_job: int) -> int:
            raise sqlite3.OperationalError("database locked")

        monkeypatch.setattr(store, "prune_runs", failing_prune)
        await timer._maybe_prune_runs(now=datetime.now(UTC))
        await timer._tick()

        assert "scheduler_run_history_prune_failed" in caplog.text
        assert job.id in timer._running
        for task in timer._running.values():
            task.cancel()
        await asyncio.gather(*timer._running.values(), return_exceptions=True)


@pytest.mark.asyncio
async def test_timer_loop_invokes_history_maintenance_after_tick(monkeypatch) -> None:
    from opensquilla.scheduler.timer import SchedulerTimer

    async with JobStore(":memory:") as store:
        timer = SchedulerTimer(store, handlers={})
        prune_calls = 0

        async def fake_prune_runs() -> None:
            nonlocal prune_calls
            prune_calls += 1
            timer._started = False

        async def fake_tick() -> None:
            assert prune_calls == 0

        async def past_due() -> datetime:
            return datetime.now(UTC) - timedelta(seconds=1)

        monkeypatch.setattr(timer, "_tick", fake_tick)
        monkeypatch.setattr(timer, "_maybe_prune_runs", fake_prune_runs)
        monkeypatch.setattr(store, "next_due_at", past_due)
        timer._started = True
        await timer._loop()

        assert prune_calls == 1
