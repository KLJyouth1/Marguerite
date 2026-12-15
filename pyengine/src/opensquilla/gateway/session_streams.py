"""In-memory session stream replay buffers for gateway events."""

from __future__ import annotations

import time
from collections import deque
from dataclasses import dataclass
from typing import Any


def _epoch_time_ms() -> int:
    return time.time_ns() // 1_000_000


def _monotonic_time() -> float:
    return time.monotonic()


DEFAULT_IDLE_TTL_SECONDS = 24 * 60 * 60
DEFAULT_MAX_TRACKED_SESSIONS = 256
_IDLE_PRUNE_INTERVAL_SECONDS = 60.0


@dataclass(frozen=True)
class BufferedSessionEvent:
    event_name: str
    payload: dict[str, Any]
    stream_seq: int


@dataclass(frozen=True)
class ReplayResult:
    current_stream_seq: int
    replay_complete: bool
    events: list[BufferedSessionEvent]
    gap_reason: str | None = None


@dataclass(frozen=True)
class LiveTurnSnapshot:
    current_stream_seq: int
    task_id: str | None
    events: list[BufferedSessionEvent]


class SessionStreamRegistry:
    """Small in-memory replay buffer keyed by session.

    The WebSocket frame ``seq`` is per connection. ``stream_seq`` is per
    session and survives reconnects long enough to replay recent run events.
    """

    def __init__(
        self,
        *,
        max_events_per_session: int = 500,
        idle_ttl_seconds: float | None = DEFAULT_IDLE_TTL_SECONDS,
        max_tracked_sessions: int | None = DEFAULT_MAX_TRACKED_SESSIONS,
    ) -> None:
        self._max_events_per_session = max_events_per_session
        self._idle_ttl_seconds = (
            max(0.0, float(idle_ttl_seconds)) if idle_ttl_seconds is not None else None
        )
        self._max_tracked_sessions = (
            max(1, int(max_tracked_sessions)) if max_tracked_sessions is not None else None
        )
        self._seq_by_session: dict[str, int] = {}
        self._events_by_session: dict[str, deque[BufferedSessionEvent]] = {}
        self._live_events_by_session: dict[str, list[BufferedSessionEvent]] = {}
        self._live_task_by_session: dict[str, str | None] = {}
        self._last_activity_by_session: dict[str, float] = {}
        self._last_idle_prune = 0.0

    @staticmethod
    def _is_replay_lossy(
        event_name: str,
        payload: dict[str, Any] | None = None,
    ) -> bool:
        if event_name in {
            "session.event.text_delta",
            "session.event.run_heartbeat",
            "session.event.tool_use_delta",
        }:
            return True
        return bool(
            event_name == "session.event.compaction"
            and isinstance(payload, dict)
            and payload.get("heartbeat") is True
        )

    def _trim_session_events(self, events: deque[BufferedSessionEvent]) -> None:
        while len(events) > self._max_events_per_session:
            for index, event in enumerate(events):
                if self._is_replay_lossy(event.event_name, event.payload):
                    del events[index]
                    break
            else:
                events.popleft()

    def current_seq(self, session_key: str) -> int:
        return self._seq_by_session.get(session_key, 0)

    def remove_session(self, session_key: str) -> bool:
        """Drop all replay, live-turn, sequence and activity state for a session.

        Returns whether any registry state existed. Callers should invoke this
        only after writers for the deleted session have been quiesced; a later
        ``record`` deliberately starts a new stream at sequence 1.
        """

        existed = any(
            session_key in mapping
            for mapping in (
                self._seq_by_session,
                self._events_by_session,
                self._live_events_by_session,
                self._live_task_by_session,
                self._last_activity_by_session,
            )
        )
        self._seq_by_session.pop(session_key, None)
        self._events_by_session.pop(session_key, None)
        self._live_events_by_session.pop(session_key, None)
        self._live_task_by_session.pop(session_key, None)
        self._last_activity_by_session.pop(session_key, None)
        return existed

    def prune_idle_sessions(self, *, now: float | None = None) -> int:
        """Remove sessions idle past TTL and return the number removed.

        Reads and replay calls do not refresh activity: they must not make an
        abandoned session immortal merely because a client polls its cursor.
        """

        if self._idle_ttl_seconds is None:
            return 0
        current = _monotonic_time() if now is None else float(now)
        expired = [
            session_key
            for session_key, last_activity in self._last_activity_by_session.items()
            if current - last_activity >= self._idle_ttl_seconds
        ]
        for session_key in expired:
            self.remove_session(session_key)
        return len(expired)

    def _enforce_session_capacity(self) -> None:
        if self._max_tracked_sessions is None:
            return
        while len(self._seq_by_session) > self._max_tracked_sessions:
            oldest = min(
                self._seq_by_session,
                key=lambda session_key: self._last_activity_by_session.get(
                    session_key,
                    float("-inf"),
                ),
            )
            self.remove_session(oldest)

    def _prepare_session_for_record(self, session_key: str, now: float) -> None:
        # Throttle full O(session_count) TTL scans on the write path. Capacity
        # enforcement still runs for every newly observed identity.
        if (
            self._idle_ttl_seconds is not None
            and now - self._last_idle_prune >= _IDLE_PRUNE_INTERVAL_SECONDS
        ):
            self._last_idle_prune = now
            self.prune_idle_sessions(now=now)
        self._last_activity_by_session[session_key] = now

    def record(
        self,
        session_key: str,
        event_name: str,
        payload: dict[str, Any] | None,
    ) -> dict[str, Any]:
        now = _monotonic_time()
        self._prepare_session_for_record(session_key, now)
        stream_seq = self.current_seq(session_key) + 1
        self._seq_by_session[session_key] = stream_seq
        # Enforce after inserting the new identity so an existing-session write
        # cannot evict itself before its sequence is persisted.
        self._enforce_session_capacity()

        enriched = dict(payload or {})
        enriched["session_key"] = session_key
        enriched["stream_seq"] = stream_seq
        enriched["emitted_at"] = _epoch_time_ms()

        event = BufferedSessionEvent(event_name=event_name, payload=enriched, stream_seq=stream_seq)
        events = self._events_by_session.setdefault(session_key, deque())
        events.append(event)
        self._trim_session_events(events)
        self._record_live_event(session_key, event)
        # P2-10: also feed the global bounded resync ring so a WS client that
        # reconnects can replay a small gap (or align to a snapshot when it has
        # fallen out of the ring). Best-effort and must never break recording.
        try:
            from opensquilla.gateway.event_resync import get_event_resync_buffer

            get_event_resync_buffer().record(
                event_name,
                enriched,
                channel=session_key,
            )
        except Exception:  # noqa: BLE001 - resync ring is an optimization only.
            pass
        return enriched

    @staticmethod
    def _task_id(payload: dict[str, Any]) -> str | None:
        raw = payload.get("task_id", payload.get("taskId"))
        return str(raw) if isinstance(raw, str) and raw else None

    @staticmethod
    def _tool_id(payload: dict[str, Any]) -> str:
        raw = payload.get(
            "tool_use_id",
            payload.get("toolUseId", payload.get("id", "")),
        )
        return str(raw) if raw is not None else ""

    @staticmethod
    def _delta_field(payload: dict[str, Any]) -> str:
        for field in ("json_fragment", "jsonFragment", "fragment"):
            if field in payload:
                return field
        return "json_fragment"

    def _replace_compacted_event(
        self,
        events: list[BufferedSessionEvent],
        index: int,
        event: BufferedSessionEvent,
        *,
        field: str,
    ) -> None:
        existing = events[index]
        payload = dict(existing.payload)
        payload[field] = f"{payload.get(field, '')}{event.payload.get(field, '')}"
        events[index] = BufferedSessionEvent(
            event_name=existing.event_name,
            payload=payload,
            stream_seq=existing.stream_seq,
        )

    def _record_live_event(
        self,
        session_key: str,
        event: BufferedSessionEvent,
    ) -> None:
        task_id = self._task_id(event.payload)
        current_task_id = self._live_task_by_session.get(session_key)
        if task_id and current_task_id and task_id != current_task_id:
            self._live_events_by_session.pop(session_key, None)
        if task_id:
            self._live_task_by_session[session_key] = task_id
        elif session_key not in self._live_task_by_session:
            self._live_task_by_session[session_key] = None

        if event.event_name in {"session.event.done", "session.event.error"}:
            self._live_events_by_session.pop(session_key, None)
            self._live_task_by_session.pop(session_key, None)
            return

        events = self._live_events_by_session.setdefault(session_key, [])
        if event.event_name == "session.event.thinking":
            for index, existing in enumerate(events):
                if existing.event_name == event.event_name:
                    self._replace_compacted_event(events, index, event, field="text")
                    return
        elif event.event_name == "session.event.tool_use_delta":
            tool_id = self._tool_id(event.payload)
            for index in range(len(events) - 1, -1, -1):
                existing = events[index]
                if (
                    existing.event_name == event.event_name
                    and self._tool_id(existing.payload) == tool_id
                ):
                    field = self._delta_field(existing.payload)
                    incoming_field = self._delta_field(event.payload)
                    normalized = event
                    if incoming_field != field:
                        normalized_payload = dict(event.payload)
                        normalized_payload[field] = normalized_payload.pop(incoming_field, "")
                        normalized = BufferedSessionEvent(
                            event_name=event.event_name,
                            payload=normalized_payload,
                            stream_seq=event.stream_seq,
                        )
                    self._replace_compacted_event(
                        events,
                        index,
                        normalized,
                        field=field,
                    )
                    return
        elif event.event_name == "session.event.text_delta" and events:
            if events[-1].event_name == event.event_name:
                self._replace_compacted_event(
                    events,
                    len(events) - 1,
                    event,
                    field="text",
                )
                return
        elif event.event_name == "session.event.run_heartbeat":
            for index in range(len(events) - 1, -1, -1):
                if events[index].event_name == event.event_name:
                    events[index] = event
                    return
        events.append(event)

    def live_snapshot(self, session_key: str) -> LiveTurnSnapshot:
        """Return the compact materialized view of the active turn."""

        events = [
            BufferedSessionEvent(
                event_name=event.event_name,
                payload=dict(event.payload),
                stream_seq=event.stream_seq,
            )
            for event in self._live_events_by_session.get(session_key, ())
        ]
        return LiveTurnSnapshot(
            current_stream_seq=self.current_seq(session_key),
            task_id=self._live_task_by_session.get(session_key),
            events=events,
        )

    def replay(self, session_key: str, since_stream_seq: int | None) -> ReplayResult:
        current = self.current_seq(session_key)
        if since_stream_seq is None:
            return ReplayResult(current_stream_seq=current, replay_complete=True, events=[])

        events = list(self._events_by_session.get(session_key, ()))
        if current == 0:
            # No sequence state can mean either "never seen" or "evicted". A
            # cursor at zero is aligned; a nonzero cursor must resync from a
            # snapshot instead of incorrectly declaring the replay complete.
            return ReplayResult(
                current_stream_seq=0,
                replay_complete=since_stream_seq == 0,
                events=[],
                gap_reason=None if since_stream_seq == 0 else "stream_buffer_reset",
            )

        if since_stream_seq > current:
            return ReplayResult(
                current_stream_seq=current,
                replay_complete=False,
                events=[],
                gap_reason="cursor_ahead_of_stream",
            )

        if since_stream_seq == current:
            return ReplayResult(current_stream_seq=current, replay_complete=True, events=[])

        if not events:
            return ReplayResult(
                current_stream_seq=current,
                replay_complete=False,
                events=[],
                gap_reason="stream_buffer_empty",
            )

        first_seq = events[0].stream_seq
        replay_complete = since_stream_seq >= first_seq - 1
        replay_events = [event for event in events if event.stream_seq > since_stream_seq]
        return ReplayResult(
            current_stream_seq=current,
            replay_complete=replay_complete,
            events=replay_events,
            gap_reason=None if replay_complete else "buffer_window_missed",
        )


_session_streams = SessionStreamRegistry()


def get_session_streams() -> SessionStreamRegistry:
    return _session_streams
