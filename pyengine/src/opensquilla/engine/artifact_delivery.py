"""Runtime helpers for artifact delivery backstops."""

from __future__ import annotations

import hashlib
import logging
import os
from dataclasses import dataclass, field
from pathlib import Path, PurePosixPath, PureWindowsPath
from typing import Any

from opensquilla.artifact_validation import (
    ArtifactValidationError,
    validate_artifact_for_delivery,
)
from opensquilla.artifacts import (
    DEFAULT_ARTIFACT_DISK_BUDGET_BYTES,
    DEFAULT_ARTIFACT_MAX_BYTES,
    INSTALLER_ARTIFACT_SUFFIXES,
    ArtifactBudgetError,
    ArtifactStore,
    _safe_filename,
    artifact_mime_for_name,
    artifact_payload,
    artifact_publish_max_bytes_for_name,
)
from opensquilla.tools.path_aliases import resolve_workspace_alias
from opensquilla.tools.types import ToolContext

log = logging.getLogger(__name__)

_DELIVERABLE_SUFFIXES = frozenset(
    {
        ".csv",
        ".htm",
        ".html",
        ".json",
        ".pdf",
        ".pptx",
        ".tsv",
        ".xlsx",
        *INSTALLER_ARTIFACT_SUFFIXES,
    }
)
_EXCLUDED_TOP_LEVEL_DIRS = frozenset({".claude", ".codex", ".omx", "memory"})


@dataclass(frozen=True)
class OmittedArtifactPublishResult:
    artifacts: list[dict[str, Any]] = field(default_factory=list)
    failure_summaries: list[str] = field(default_factory=list)
    resolved_target_keys: list[str] = field(default_factory=list)


def _plan_run_is_delivery_ready(run: Any, ctx: ToolContext) -> bool:
    status = str(getattr(run, "status", "") or "")
    if status == "completed":
        return True
    if status != "running":
        return False
    task_id = str(getattr(ctx, "task_id", "") or "").strip()
    active_task_id = str(getattr(run, "active_task_id", "") or "").strip()
    step_states = list(getattr(run, "step_states", []) or [])
    return (
        bool(task_id)
        and active_task_id == task_id
        and getattr(run, "current_step_id", None) is None
        and bool(step_states)
        and all(
            isinstance(state, dict)
            and str(state.get("status") or "") in {"completed", "skipped"}
            for state in step_states
        )
    )


async def attached_plan_run_ready_for_auto_publish(
    ctx: ToolContext | None,
) -> bool | None:
    """Resolve live PlanRun delivery readiness before the blocking publish phase.

    ``None`` means the turn has no attached PlanRun. Attached runs fail closed
    when their authoritative state cannot be read.
    """

    if ctx is None:
        return None
    run_id = str(getattr(ctx, "plan_run_id", "") or "").strip()
    if not run_id:
        return None
    storage = getattr(ctx, "plan_storage", None)
    get_plan_run = getattr(storage, "get_plan_run", None)
    if not callable(get_plan_run):
        log.warning(
            "artifact_delivery.plan_run_readiness_unavailable",
            extra={"plan_run_id": run_id, "reason": "storage_unavailable"},
        )
        return False
    try:
        run = await get_plan_run(run_id)
    except Exception:  # noqa: BLE001 - delivery backstop must fail closed
        log.warning(
            "artifact_delivery.plan_run_readiness_lookup_failed",
            extra={"plan_run_id": run_id},
            exc_info=True,
        )
        return False
    return run is not None and _plan_run_is_delivery_ready(run, ctx)


def artifact_delivery_publish_target_key(
    raw_target: str,
    *,
    workspace_dir: str | os.PathLike[str] | None,
) -> str | None:
    """Return the canonical identity used for workspace artifact delivery.

    Match ``publish_artifact`` for accepted path forms, while best-effort mapping
    a rejected foreign-platform sandbox spelling to the same corrected retry.
    An absolute identity also prevents an auto-published nested file from
    resolving a different same-named root file.
    """

    if not isinstance(raw_target, str) or not raw_target:
        return None
    if "\x00" in raw_target:
        # ``resolve(strict=False)`` tolerates an embedded NUL on Windows, while
        # ``publish_artifact``'s ``resolve(strict=True)`` rejects it there
        # (OSError) and on POSIX (ValueError): a NUL path has no accepted
        # identity on either platform, so reject it here rather than relying on
        # the OS raising, which would make the key host-dependent.
        return None
    try:
        raw_path = Path(raw_target)
        if workspace_dir is None:
            normalized = os.path.normcase(os.path.normpath(str(raw_path)))
        else:
            workspace = Path(workspace_dir).resolve(strict=False)
            alias_target = resolve_workspace_alias(raw_path, workspace)
            if alias_target is None and not raw_path.is_absolute():
                # A model can echo the sandbox path using the other platform's
                # separators (for example ``C:\\workspace\\...`` on a POSIX
                # gateway). The real publish tool may reject that foreign host
                # spelling, but delivery-failure identity should still match a
                # corrected retry for the same workspace-relative tail.
                for foreign_path in (
                    PureWindowsPath(raw_target),
                    PurePosixPath(raw_target),
                ):
                    alias_target = resolve_workspace_alias(foreign_path, workspace)
                    if alias_target is not None:
                        break
            target = (
                alias_target
                or (raw_path if raw_path.is_absolute() else workspace / raw_path)
            ).resolve(strict=False)
            normalized = os.path.normcase(os.path.normpath(str(target)))
    except (OSError, RuntimeError, ValueError):
        # Delivery notices are a best-effort backstop. A malformed model path
        # must never turn a tool error into a stream-consumer failure.
        return None
    return f"path:{normalized}"


def artifact_delivery_name_target_key(name: str) -> str:
    """Return the ArtifactStore-canonical public-name delivery identity."""

    return f"name:{_safe_filename(name)}"


def _text_mentions_written_file(final_text: str, record: dict[str, Any]) -> bool:
    text = final_text.casefold()
    candidates = {
        str(record.get("relative_path") or ""),
        str(record.get("path") or ""),
        str(record.get("name") or ""),
    }
    return any(candidate and candidate.casefold() in text for candidate in candidates)


def _published_artifact_keys(ctx: ToolContext) -> set[tuple[str, str]]:
    return {
        (
            str(artifact.get("sha256")),
            _safe_filename(str(artifact.get("name"))),
        )
        for artifact in ctx.published_artifacts
        if artifact.get("sha256") and artifact.get("name")
    }


@dataclass(frozen=True)
class _PreparedArtifact:
    target: Path
    payload: bytes
    mime: str
    publish_max_bytes: int | None
    artifact_key: tuple[str, str]
    existing: Any | None
    target_key: str | None
    name_key: str | None


def auto_publish_omitted_workspace_artifacts(
    ctx: ToolContext | None,
    *,
    final_text: str,
    attached_plan_run_ready: bool | None = None,
) -> OmittedArtifactPublishResult:
    """Publish deliverable files the model wrote but forgot to publish.

    This is intentionally conservative: a file must be written through a tracked
    workspace file tool during the current turn, have a deliverable suffix, and
    be named in the assistant's final text. Attached PlanRuns additionally
    require live delivery-ready authorization resolved before entering this
    blocking filesystem phase.
    """

    if ctx is None:
        return OmittedArtifactPublishResult()
    has_attached_plan_run = bool(str(getattr(ctx, "plan_run_id", "") or "").strip())
    if has_attached_plan_run and attached_plan_run_ready is not True:
        return OmittedArtifactPublishResult()
    if not (
        ctx.workspace_dir
        and ctx.artifact_media_root
        and ctx.artifact_session_id
        and ctx.session_key
    ):
        return OmittedArtifactPublishResult()

    records = list(getattr(ctx, "workspace_file_writes", []) or [])
    if not records or not final_text.strip():
        return OmittedArtifactPublishResult()

    workspace = Path(ctx.workspace_dir).resolve()
    store = ArtifactStore(ctx.artifact_media_root)
    published: list[dict[str, Any]] = []
    failure_summaries: list[str] = []
    resolved_target_keys: list[str] = []
    prepared: list[_PreparedArtifact] = []
    seen_paths: set[Path] = set()
    known_artifact_keys = _published_artifact_keys(ctx)

    # Phase 1: resolve and validate every candidate without publishing anything.
    # A batch is authorized only when every candidate passes this preflight.
    for record in records:
        if not record.get("created"):
            # Publish only files created during this turn; edits to existing
            # files are tracked for diagnostics and are not deliverables.
            continue
        target = Path(str(record.get("path") or "")).expanduser().resolve(strict=False)
        if target in seen_paths:
            continue
        seen_paths.add(target)
        try:
            target.relative_to(workspace)
        except ValueError:
            continue
        relative_path = target.relative_to(workspace)
        if relative_path.parts and relative_path.parts[0] in _EXCLUDED_TOP_LEVEL_DIRS:
            continue
        if target.suffix.casefold() not in _DELIVERABLE_SUFFIXES:
            continue
        if not target.is_file():
            continue
        if not _text_mentions_written_file(final_text, record):
            continue

        try:
            artifact_mime = artifact_mime_for_name(target.name)
            publish_max_bytes = artifact_publish_max_bytes_for_name(
                target.name,
                ctx.artifact_max_bytes
                if ctx.artifact_max_bytes is not None
                else DEFAULT_ARTIFACT_MAX_BYTES,
            )
            target_size = target.stat().st_size
            if publish_max_bytes is not None and target_size > publish_max_bytes:
                raise ArtifactBudgetError(
                    "artifact exceeds per-file budget "
                    f"({target_size} > {publish_max_bytes})"
                )
            # Keep the exact preflight bytes for the commit phase. Otherwise a
            # writer could change the file between validation and persistence.
            payload = target.read_bytes()
            try:
                validate_artifact_for_delivery(
                    payload,
                    source_name=target.name,
                    name=target.name,
                    mime=artifact_mime,
                    source="auto_publish_omitted",
                )
            except ArtifactValidationError as exc:
                failure_summaries.append(
                    f"auto-publish rejected {target.name}: {exc.user_message}"
                )
                continue

            target_sha256 = hashlib.sha256(payload).hexdigest()
            prepared.append(
                _PreparedArtifact(
                    target=target,
                    payload=payload,
                    mime=artifact_mime,
                    publish_max_bytes=publish_max_bytes,
                    artifact_key=(target_sha256, _safe_filename(target.name)),
                    existing=store.find_existing_ref(
                        session_id=ctx.artifact_session_id,
                        session_key=ctx.session_key,
                        sha256=target_sha256,
                        name=target.name,
                        mime=artifact_mime,
                    ),
                    target_key=artifact_delivery_publish_target_key(
                        str(target),
                        workspace_dir=workspace,
                    ),
                    name_key=artifact_delivery_name_target_key(target.name),
                )
            )
        except (ArtifactBudgetError, OSError, ValueError) as exc:
            failure_summaries.append(f"auto-publish failed for {target.name}: {exc}")
            log.warning(
                "artifact_delivery.auto_publish_failed path=%s error=%s",
                str(target),
                exc,
            )

    if has_attached_plan_run and failure_summaries:
        return OmittedArtifactPublishResult(failure_summaries=failure_summaries)

    # Phase 2: commit exactly the preflighted bytes. Attached PlanRuns reach
    # here only with a passing batch verdict; ordinary turns retain their
    # existing best-effort behavior of publishing the valid subset.
    for item in prepared:
        target = item.target
        try:
            if item.artifact_key in known_artifact_keys:
                for resolved_key in (item.target_key, item.name_key):
                    if resolved_key is not None and resolved_key not in resolved_target_keys:
                        resolved_target_keys.append(resolved_key)
                continue
            if item.existing is not None and any(
                artifact.get("id") == item.existing.id
                for artifact in ctx.published_artifacts
            ):
                for resolved_key in (item.target_key, item.name_key):
                    if resolved_key is not None and resolved_key not in resolved_target_keys:
                        resolved_target_keys.append(resolved_key)
                known_artifact_keys.add(item.artifact_key)
                continue
            if item.existing is None:
                disk_budget_bytes = (
                    ctx.artifact_disk_budget_bytes
                    if ctx.artifact_disk_budget_bytes is not None
                    else DEFAULT_ARTIFACT_DISK_BUDGET_BYTES
                )
                ref = store.publish_bytes(
                    item.payload,
                    session_id=ctx.artifact_session_id,
                    session_key=ctx.session_key,
                    name=target.name,
                    mime=item.mime,
                    source="auto_publish_omitted",
                    max_bytes=item.publish_max_bytes,
                    disk_budget_bytes=disk_budget_bytes,
                )
            else:
                ref = item.existing
            artifact = artifact_payload(ref)
            ctx.published_artifacts.append(artifact)
            published.append(artifact)
            for resolved_key in (item.target_key, item.name_key):
                if resolved_key is not None and resolved_key not in resolved_target_keys:
                    resolved_target_keys.append(resolved_key)
            known_artifact_keys.add(item.artifact_key)
        except (ArtifactBudgetError, OSError, ValueError) as exc:
            failure_summaries.append(f"auto-publish failed for {target.name}: {exc}")
            log.warning(
                "artifact_delivery.auto_publish_failed path=%s error=%s",
                str(target),
                exc,
            )
    return OmittedArtifactPublishResult(
        artifacts=published,
        failure_summaries=failure_summaries,
        resolved_target_keys=resolved_target_keys,
    )
