"""Read-only index over Marguerite studio (制片台) projects.

Why a separate module: the workbench is a different process from the studio
gateway. It must never *write* studio files — the studio owns its schema
(``SCHEMA_VERSION = 1`` in ``pyengine/.../studio.py``) and its own atomic
save. So this module only parses the project JSON on disk and derives the
few numbers a UI needs.

Honesty rules baked in:
- A malformed project file becomes an entry in ``errors``; it never raises and
  never pretends to have zero shots.
- ``firstFrameAssetId`` is the only per-shot asset pointer the studio schema
  actually persists (``SCHEMA_VERSION = 1``); it is reported as-is and never
  defaulted. ``selectedAssetId`` exists only as an in-memory UI ref in
  ``webui/src/studio/store.ts`` — it is deliberately **not** read here, because
  reporting it as a shot field invents data the schema does not hold.
- Project ids are validated against a strict pattern before touching the
  filesystem, so a request cannot walk outside ``projects/``.
"""

from __future__ import annotations

import json
import os
import re
from pathlib import Path
from typing import Any

# ``st_`` + lowercase hex is what StudioStore generates today; keep it strict
# because the id is concatenated into a filename.
PROJECT_ID_RE = re.compile(r"^st_[0-9a-f]{6,32}$")


def marguerite_home() -> Path:
    """Mirror ``studio.marguerite_home()`` so both processes agree on the root."""
    override = os.environ.get("MARGUERITE_HOME", "").strip()
    return Path(override).expanduser() if override else Path.home() / ".marguerite"


def studio_root() -> Path:
    return marguerite_home() / "studio"


def projects_dir(root: Path | str | None = None) -> Path:
    return (Path(root) if root is not None else studio_root()) / "projects"


def _job_stats(jobs: list[dict]) -> dict[str, int]:
    stats: dict[str, int] = {}
    for job in jobs:
        status = str(job.get("status") or "unknown")
        stats[status] = stats.get(status, 0) + 1
    return stats


def _assets_per_shot(assets: list[dict]) -> dict[str, int]:
    counts: dict[str, int] = {}
    for asset in assets:
        shot_id = (asset.get("lineage") or {}).get("shotId")
        if shot_id:
            counts[str(shot_id)] = counts.get(str(shot_id), 0) + 1
    return counts


def _psd_path(path: Path) -> str:
    """Relative display path, never the absolute one (privacy + portability)."""
    try:
        return str(path.name)
    except Exception:  # pragma: no cover — defensive
        return ""


def summarize(project: dict, path: Path) -> dict[str, Any]:
    shots = project.get("shots") or []
    assets = project.get("assets") or []
    jobs = project.get("jobs") or []
    per_shot = _assets_per_shot(assets)
    stats = _job_stats(jobs)

    return {
        "id": str(project.get("id") or path.stem),
        "file": _psd_path(path),
        "title": str(project.get("title") or ""),
        "schemaVersion": project.get("schemaVersion"),
        "revision": project.get("revision"),
        "createdAt": project.get("createdAt"),
        "updatedAt": project.get("updatedAt"),
        "sceneCount": len(project.get("scenes") or []),
        "shotCount": len(shots),
        "assetCount": len(assets),
        "jobCounts": stats,
        # Latest job is what a director actually looks at; keep it explicit.
        "lastJob": (
            {
                "id": str(jobs[-1].get("id") or ""),
                "status": str(jobs[-1].get("status") or ""),
                "progress": jobs[-1].get("progress"),
                "errorCode": jobs[-1].get("errorCode"),
            }
            if jobs
            else None
        ),
        "shots": [
            {
                "id": str(shot.get("id") or ""),
                "index": shot.get("index"),
                "title": str(shot.get("title") or ""),
                "status": str(shot.get("status") or ""),
                "durationSec": shot.get("durationSec"),
                "assetCount": per_shot.get(str(shot.get("id") or ""), 0),
                "firstFrameAssetId": shot.get("firstFrameAssetId"),
                "selectedClipAssetId": shot.get("selectedClipAssetId"),
            }
            for shot in sorted(shots, key=lambda s: (s.get("index") or 0))
        ],
    }


def list_projects(root: Path | str | None = None) -> dict[str, Any]:
    """Return ``{root, projects, errors}``. Never raises on bad content."""
    directory = projects_dir(root)
    result: dict[str, Any] = {"root": str(directory), "projects": [], "errors": []}
    if not directory.is_dir():
        return result

    for path in sorted(directory.glob("*.json")):
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
            if not isinstance(data, dict):
                raise ValueError("工程根节点不是对象")
            result["projects"].append(summarize(data, path))
        except Exception as exc:  # noqa: BLE001 — a broken file must not kill the list
            result["errors"].append({"file": path.name, "message": str(exc)[:200]})

    result["projects"].sort(key=lambda p: str(p.get("updatedAt") or ""), reverse=True)
    return result


def list_assets(root: Path | str | None = None) -> dict[str, Any]:
    """Flatten every project's assets into one list with real on-disk size.

    ``exists`` is measured, not assumed: a studio project can reference an asset
    deleted outside the studio (manual cleanup, partial copy). Reporting size 0
    with ``exists=False`` is the honest answer — inventing a size would make the
    library view lie about what can actually be opened.
    """
    directory = projects_dir(root)
    result: dict[str, Any] = {"root": str(directory), "assets": [], "errors": []}
    if not directory.is_dir():
        return result

    for path in sorted(directory.glob("*.json")):
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
            if not isinstance(data, dict):
                raise ValueError("工程根节点不是对象")
        except Exception as exc:  # noqa: BLE001
            result["errors"].append({"file": path.name, "message": str(exc)[:200]})
            continue

        project_id = str(data.get("id") or path.stem)
        project_title = str(data.get("title") or "")
        shot_titles = {
            str(shot.get("id") or ""): str(shot.get("title") or shot.get("id") or "")
            for shot in data.get("shots") or []
        }
        # relPath 是相对 **projects 目录** 的（实测形如 `st_xxx/assets/as_y.mp4`，
        # 已自带工程前缀），所以基准是 directory 而不是 directory/project_id。
        base = directory
        for asset in data.get("assets") or []:
            rel = str(asset.get("relPath") or "")
            shot_id = (asset.get("lineage") or {}).get("shotId")
            size = 0
            exists = False
            if rel:
                target = (base / rel).resolve()
                try:
                    target.relative_to(directory.resolve())
                except ValueError:
                    rel = ""  # 越界路径一律不读，也不报成正常资产
                else:
                    try:
                        exists = target.is_file()
                        size = target.stat().st_size if exists else 0
                    except OSError:
                        exists = False
            result["assets"].append(
                {
                    "id": str(asset.get("id") or ""),
                    "kind": str(asset.get("kind") or ""),
                    "projectId": project_id,
                    "projectTitle": project_title,
                    "shotId": shot_id,
                    "shotTitle": shot_titles.get(str(shot_id), "") if shot_id else "",
                    "relPath": rel,
                    "createdAt": asset.get("createdAt"),
                    "sizeBytes": size,
                    "exists": exists,
                }
            )

    result["assets"].sort(key=lambda a: str(a.get("createdAt") or ""), reverse=True)
    return result


SEVERITY_ERROR = "error"
SEVERITY_WARN = "warn"
SEVERITY_INFO = "info"


def audit_projects(root: Path | str | None = None) -> dict[str, Any]:
    """对全部工程做只读一致性体检（场务巡检）。

    每一项都是真实数据的比对结果，不做推测：元数据声称的字节数 vs 磁盘实际、
    选片指针是否落在本工程资产表里、已生成却未选片、失败任务、空工程。
    """
    directory = projects_dir(root)
    findings: list[dict[str, Any]] = []
    project_count = 0

    def add(code: str, severity: str, message: str, **refs: Any) -> None:
        findings.append({"code": code, "severity": severity, "message": message, **refs})

    if not directory.is_dir():
        return {
            "root": str(directory),
            "projects": 0,
            "findings": [],
            "bySeverity": {SEVERITY_ERROR: 0, SEVERITY_WARN: 0, SEVERITY_INFO: 0},
        }

    for path in sorted(directory.glob("*.json")):
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
            if not isinstance(data, dict):
                raise ValueError("工程根节点不是对象")
        except Exception as exc:  # noqa: BLE001
            project_count += 1
            add(
                "project_bad_json",
                SEVERITY_ERROR,
                f"工程文件无法解析：{str(exc)[:160]}",
                projectId=path.stem,
                file=path.name,
            )
            continue

        project_count += 1
        project_id = str(data.get("id") or path.stem)
        project_title = str(data.get("title") or project_id)
        shots = data.get("shots") or []
        assets = data.get("assets") or []
        jobs = data.get("jobs") or []
        base = {"projectId": project_id, "projectTitle": project_title}

        assets_by_id = {str(a.get("id") or ""): a for a in assets}
        shot_titles = {str(s.get("id") or ""): str(s.get("title") or s.get("id") or "") for s in shots}
        images_per_shot = _assets_per_shot([a for a in assets if str(a.get("kind") or "") == "image"])
        videos_per_shot = _assets_per_shot([a for a in assets if str(a.get("kind") or "") == "video"])

        if len(assets) == 0:
            add(
                "project_no_assets",
                SEVERITY_INFO,
                f"工程没有登记任何资产（{len(shots)} 个镜头）",
                **base,
            )
        if len(shots) == 0:
            add("project_no_shots", SEVERITY_INFO, "工程没有镜头", **base)

        for asset in assets:
            asset_id = str(asset.get("id") or "")
            rel = str(asset.get("relPath") or "")
            ref = {**base, "assetId": asset_id, "relPath": rel}
            if not rel:
                add("asset_no_relpath", SEVERITY_WARN, "资产没有登记 relPath，无法核对文件", **ref)
                continue
            target = (directory / rel).resolve()
            try:
                target.relative_to(directory.resolve())
            except ValueError:
                add("asset_path_escape", SEVERITY_ERROR, f"relPath 越出工程根：{rel}", **ref)
                continue
            if not target.is_file():
                add("asset_missing", SEVERITY_ERROR, f"登记了资产但磁盘上没有文件：{rel}", **ref)
                continue
            declared = asset.get("bytes")
            actual = target.stat().st_size
            if isinstance(declared, int) and declared != actual:
                add(
                    "asset_size_mismatch",
                    SEVERITY_WARN,
                    f"元数据记 {declared} B，磁盘实际 {actual} B",
                    declaredBytes=declared,
                    actualBytes=actual,
                    **ref,
                )

        for shot in shots:
            shot_id = str(shot.get("id") or "")
            shot_title = shot_titles.get(shot_id, shot_id)
            ref = {**base, "shotId": shot_id, "shotTitle": shot_title}
            first = shot.get("firstFrameAssetId")
            if first:
                asset = assets_by_id.get(str(first))
                if asset is None:
                    add(
                        "shot_firstframe_missing",
                        SEVERITY_ERROR,
                        f"首帧指向不存在的资产：{first}",
                        firstFrameAssetId=str(first),
                        **ref,
                    )
                else:
                    lineage_shot = str((asset.get("lineage") or {}).get("shotId") or "")
                    if lineage_shot and lineage_shot != shot_id:
                        add(
                            "shot_firstframe_foreign",
                            SEVERITY_WARN,
                            f"首帧资产属于镜头 {lineage_shot}",
                            firstFrameAssetId=str(first),
                            **ref,
                        )
                    elif str(asset.get("kind") or "") != "image":
                        add(
                            "shot_firstframe_not_image",
                            SEVERITY_ERROR,
                            f"首帧必须是图片，当前是 {asset.get('kind')}",
                            firstFrameAssetId=str(first),
                            **ref,
                        )
            else:
                # Only actionable when the shot actually owns image candidates: those are the
                # frames i2v can anchor on. Video-only shots need no first frame at all.
                candidates = images_per_shot.get(shot_id, 0)
                if candidates and str(shot.get("status") or "") in ("generated", "succeeded"):
                    add(
                        "shot_images_without_firstframe",
                        SEVERITY_INFO,
                        f"该镜有 {candidates} 个图片资产，但还没设首帧（续拍没有锚点）",
                        **ref,
                    )

            clip = shot.get("selectedClipAssetId")
            if clip:
                clip_asset = assets_by_id.get(str(clip))
                if clip_asset is None:
                    add(
                        "shot_clip_missing",
                        SEVERITY_ERROR,
                        f"选片指向不存在的资产：{clip}",
                        selectedClipAssetId=str(clip),
                        **ref,
                    )
                else:
                    clip_lineage = str((clip_asset.get("lineage") or {}).get("shotId") or "")
                    if clip_lineage and clip_lineage != shot_id:
                        add(
                            "shot_clip_foreign",
                            SEVERITY_WARN,
                            f"选中的成片属于镜头 {clip_lineage}",
                            selectedClipAssetId=str(clip),
                            **ref,
                        )
                    elif str(clip_asset.get("kind") or "") != "video":
                        add(
                            "shot_clip_not_video",
                            SEVERITY_ERROR,
                            f"选中的成片是 {clip_asset.get('kind')}，不是视频",
                            selectedClipAssetId=str(clip),
                            **ref,
                        )
            else:
                # 只有一条候选时「未选」不算问题（选不选都是它）；多条候选才需要人拍板。
                videos = videos_per_shot.get(shot_id, 0)
                if videos >= 2:
                    add(
                        "shot_clips_unselected",
                        SEVERITY_INFO,
                        f"该镜有 {videos} 条视频候选，还没有选定成片",
                        **ref,
                    )

        for job in jobs:
            if str(job.get("status") or "") != "failed":
                continue
            job_id = str(job.get("id") or "")
            shot_id = str(job.get("shotId") or "")
            detail = str(job.get("errorCode") or "").strip()
            attempts = job.get("attempts")
            suffix = "，".join(
                part
                for part in (
                    f"错误码 {detail}" if detail else "",
                    f"尝试 {attempts} 次" if isinstance(attempts, int) else "",
                )
                if part
            )
            add(
                "job_failed",
                SEVERITY_WARN,
                f"任务 {job_id} 失败" + (f"（{suffix}）" if suffix else ""),
                jobId=job_id,
                **base,
                shotId=shot_id or None,
                shotTitle=shot_titles.get(shot_id, "") if shot_id else None,
            )

    by_severity = {SEVERITY_ERROR: 0, SEVERITY_WARN: 0, SEVERITY_INFO: 0}
    for finding in findings:
        by_severity[finding["severity"]] = by_severity.get(finding["severity"], 0) + 1

    return {
        "root": str(directory),
        "projects": project_count,
        "findings": findings,
        "bySeverity": by_severity,
    }


def get_project(project_id: str, root: Path | str | None = None) -> dict[str, Any] | None:
    """Load one project by id; ``None`` when absent or when the id is unsafe."""
    if not PROJECT_ID_RE.match(str(project_id)):
        return None
    directory = projects_dir(root)
    path = (directory / f"{project_id}.json").resolve()
    try:
        path.relative_to(directory.resolve())
    except ValueError:
        return None
    if not path.is_file():
        return None
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except Exception:  # noqa: BLE001 — corrupt file reads as "not found" for detail view
        return None
    if not isinstance(data, dict):
        return None
    summary = summarize(data, path)
    summary["assets"] = [
        {
            "id": str(asset.get("id") or ""),
            "kind": str(asset.get("kind") or ""),
            "shotId": (asset.get("lineage") or {}).get("shotId"),
            "relPath": str(asset.get("relPath") or ""),
            "createdAt": asset.get("createdAt"),
        }
        for asset in data.get("assets") or []
    ]
    return summary
