from __future__ import annotations

import os
from datetime import UTC, datetime, timedelta
from pathlib import Path

import pytest

from opensquilla.observability import decision_log
from opensquilla.observability.decision_log import (
    DecisionEntry,
    parse_daily_log_date,
    prune_daily_logs,
    write_decision_entry,
)
from opensquilla.observability.turn_call_log import TurnCallLogger

NOW = datetime(2026, 12, 6, tzinfo=UTC)
PREFIXES = ("decisions", "turn-calls")


def _entry() -> DecisionEntry:
    return DecisionEntry(
        turn_id="turn-retention",
        session_key="agent:main:retention",
        prompt_hash="a" * 16,
        system_prompt_hash="b" * 16,
        tool_list_hash="c" * 16,
        tool_choice="auto",
        tokens_input=1,
        tokens_output=1,
        model="fake-model",
        provider="fake",
        latency_ms=1,
        ts="2026-12-06T00:00:00Z",
    )


def _append(stream: str, log_dir: Path) -> Path | None:
    if stream == "decisions":
        return write_decision_entry(_entry(), log_dir=log_dir)
    logger = TurnCallLogger(
        turn_id="turn-retention",
        session_key="agent:main:retention",
        agent_id="main",
        provider="fake",
        model="fake-model",
        log_dir=log_dir,
    )
    return logger.write("turn_start", {})


def _make_dated_files(
    log_dir: Path, prefix: str, ages: range, *, now: datetime = NOW
) -> list[Path]:
    paths = []
    for age in ages:
        day = (now.date() - timedelta(days=age)).strftime("%Y%m%d")
        path = log_dir / f"{prefix}-{day}.jsonl"
        path.write_text("{}\n", encoding="utf-8")
        paths.append(path)
    return paths


def test_parse_daily_log_date_accepts_only_exact_stream_filename() -> None:
    assert parse_daily_log_date("decisions-20261206.jsonl", "decisions") == NOW.date()
    assert parse_daily_log_date("turn-calls-20261206.jsonl", "turn-calls") == NOW.date()

    invalid_names = (
        "decisions-20261301.jsonl",
        "decisions-20261206-raw.jsonl",
        "decisions-20261206.jsonl.bak",
        "other-20261206.jsonl",
        "decisions-unknown.jsonl",
    )
    for name in invalid_names:
        assert parse_daily_log_date(name, "decisions") is None


@pytest.mark.parametrize("prefix", PREFIXES)
def test_prune_keeps_newest_14_and_30_days_then_deletes_only_expired(
    tmp_path: Path, prefix: str
) -> None:
    paths = _make_dated_files(tmp_path, prefix, range(45))
    by_age = {age: path for age, path in zip(range(45), paths, strict=True)}

    removed = prune_daily_logs(tmp_path, prefix, now=NOW)

    assert removed == 14
    assert by_age[0].exists()  # today, also the newest file
    assert by_age[13].exists()  # newest-14 boundary
    assert by_age[14].exists()  # outside newest 14 but still inside 30 days
    assert by_age[30].exists()  # exactly 30 days old
    assert not by_age[31].exists()  # outside both retention windows
    assert not by_age[44].exists()


@pytest.mark.parametrize("prefix", PREFIXES)
def test_prune_never_deletes_ancient_files_inside_newest_14(tmp_path: Path, prefix: str) -> None:
    paths = _make_dated_files(tmp_path, prefix, range(100, 103))

    removed = prune_daily_logs(tmp_path, prefix, now=NOW)

    assert removed == 0
    assert all(path.exists() for path in paths)


@pytest.mark.parametrize("prefix", PREFIXES)
def test_prune_preserves_unknown_and_invalid_names_regardless_of_mtime(
    tmp_path: Path, prefix: str
) -> None:
    expired = _make_dated_files(tmp_path, prefix, range(100, 115))[-1]
    unknown = tmp_path / f"{prefix}-not-a-date.jsonl"
    suffix = tmp_path / f"{prefix}-20200101-raw.jsonl"
    unrelated = tmp_path / "keep-me.jsonl"
    for path in (unknown, suffix, unrelated):
        path.write_text("keep\n", encoding="utf-8")
        os.utime(path, (0, 0))

    prune_daily_logs(tmp_path, prefix, now=NOW)

    assert not expired.exists()
    assert unknown.exists()
    assert suffix.exists()
    assert unrelated.exists()


@pytest.mark.parametrize("prefix", PREFIXES)
def test_prune_preserves_explicit_current_file(tmp_path: Path, prefix: str) -> None:
    paths = _make_dated_files(tmp_path, prefix, range(100, 116))
    current = paths[-1]

    prune_daily_logs(tmp_path, prefix, now=NOW, protect_path=current)

    assert current.exists()


@pytest.mark.parametrize("prefix", PREFIXES)
def test_unlink_failure_warns_and_does_not_raise(
    tmp_path: Path, prefix: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    expired = _make_dated_files(tmp_path, prefix, range(100, 115))[-1]

    def fail_unlink(self: Path, *args, **kwargs) -> None:
        raise PermissionError("locked by another process")

    monkeypatch.setattr(Path, "unlink", fail_unlink)

    warnings: list[tuple[str, dict]] = []
    monkeypatch.setattr(
        decision_log.log,
        "warning",
        lambda event, **fields: warnings.append((event, fields)),
    )

    removed = prune_daily_logs(tmp_path, prefix, now=NOW)

    assert removed == 0
    assert expired.exists()
    assert any(
        event == "observability.log_retention_unlink_failed" and fields.get("stream") == prefix
        for event, fields in warnings
    )


@pytest.mark.parametrize("stream", PREFIXES)
def test_real_write_triggers_retention(tmp_path: Path, stream: str) -> None:
    prefix = stream
    real_now = datetime.now(UTC)
    old_paths = _make_dated_files(tmp_path, prefix, range(100, 116), now=real_now)
    oldest = old_paths[-1]

    written = _append(stream, tmp_path)

    assert written is not None and written.exists()
    assert not oldest.exists()


@pytest.mark.parametrize("stream", PREFIXES)
def test_write_runs_directory_scan_at_most_once_per_day(
    tmp_path: Path, stream: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    calls = 0
    real_prune = decision_log.prune_daily_logs

    def counting_prune(*args, **kwargs):
        nonlocal calls
        calls += 1
        return real_prune(*args, **kwargs)

    monkeypatch.setattr(decision_log, "prune_daily_logs", counting_prune)

    _append(stream, tmp_path)
    _append(stream, tmp_path)

    assert calls == 1


def test_daily_scan_runs_again_on_a_new_utc_date(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    calls = 0
    real_prune = decision_log.prune_daily_logs

    def counting_prune(*args, **kwargs):
        nonlocal calls
        calls += 1
        return real_prune(*args, **kwargs)

    monkeypatch.setattr(decision_log, "prune_daily_logs", counting_prune)

    for day in ("20261205", "20261205", "20261206"):
        decision_log._prune_daily_logs_once(tmp_path, day, "decisions")

    assert calls == 2


@pytest.mark.parametrize("stream", PREFIXES)
def test_cleanup_failure_does_not_fail_log_write(
    tmp_path: Path, stream: str, monkeypatch: pytest.MonkeyPatch
) -> None:
    def fail_prune(*args, **kwargs):
        raise OSError("directory unavailable")

    monkeypatch.setattr(decision_log, "prune_daily_logs", fail_prune)
    warnings: list[tuple[str, dict]] = []
    monkeypatch.setattr(
        decision_log.log,
        "warning",
        lambda event, **fields: warnings.append((event, fields)),
    )

    written = _append(stream, tmp_path)

    assert written is not None and written.exists()
    assert written.read_text(encoding="utf-8").strip()
    assert any(
        event == "observability.log_retention_scan_failed" and fields.get("stream") == stream
        for event, fields in warnings
    )
