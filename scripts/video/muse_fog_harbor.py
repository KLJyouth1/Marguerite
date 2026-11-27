#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Drive the Marguerite Studio seven-shot Muse production for 雾港来信.

The script only talks to the authenticated local Studio HTTP API. It never
reads the Muse .env, never prints the gateway token, and never calls the
Muse-Canvas canvas/tools/workflow. Muse is used strictly as the video model
behind Studio's provider profile.
"""

from __future__ import annotations

import argparse
import json
import sys
import time
import urllib.error
import urllib.request
from datetime import datetime
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[2]
CONFIG = Path(__file__).with_name("fog_harbor_muse.json")
STATE_DIR = ROOT / "artifacts" / "muse-fog-harbor"
STATE_FILE = STATE_DIR / "state.json"
LOG_FILE = STATE_DIR / "run.jsonl"
MDC = ROOT / "plugins" / "examples" / "marguerite-desktop-control"

sys.path.insert(0, str(MDC))
from mdc.util import discover_endpoint  # noqa: E402

WORKFLOW_KINDS = ("script", "shot", "prompt", "generate", "asset", "canvas")
STAGE_SOURCES = {
    "cameraHeightM": "spec",
    "cameraDistanceM": "spec",
    "focalLengthMm": "spec",
    "apertureF": "spec",
    "dof": "spec",
    "cameraMove": "spec",
    "moveIntensity": "spec",
    "keyAzimuthDeg": "spec",
    "keyElevationDeg": "spec",
    "keyColorK": "spec",
    "durationSec": "spec",
    "fps": "spec",
    "blocking.position": "spec",
    "blocking.facing": "spec",
    "atmosphere": "spec",
    "negative": "spec",
}


def now() -> str:
    return datetime.now().astimezone().isoformat(timespec="seconds")


def log_event(kind: str, **fields: Any) -> None:
    STATE_DIR.mkdir(parents=True, exist_ok=True)
    row = {"at": now(), "event": kind, **fields}
    with LOG_FILE.open("a", encoding="utf-8") as fh:
        fh.write(json.dumps(row, ensure_ascii=False) + "\n")


def say(text: str) -> None:
    print(f"[{datetime.now().strftime('%H:%M:%S')}] {text}", flush=True)


class Studio:
    def __init__(self) -> None:
        endpoint = discover_endpoint()
        self.base = endpoint["url"].rstrip("/")
        self.token = endpoint["token"]
        self._opener = urllib.request.build_opener()

    def call(self, path: str, method: str = "GET", body: Any = None) -> Any:
        data = None
        headers = {
            "Authorization": f"Bearer {self.token}",
            "Origin": self.base,
            "Accept": "application/json",
        }
        if body is not None:
            data = json.dumps(body, ensure_ascii=False).encode("utf-8")
            headers["Content-Type"] = "application/json"
        request = urllib.request.Request(self.base + path, data=data, method=method, headers=headers)
        try:
            with self._opener.open(request, timeout=45) as response:
                raw = response.read().decode("utf-8")
        except urllib.error.HTTPError as exc:
            detail = exc.read().decode("utf-8", "replace")
            raise RuntimeError(f"{method} {path} -> HTTP {exc.code}: {detail[:800]}") from exc
        payload = json.loads(raw)
        if isinstance(payload, dict) and payload.get("ok") is False:
            raise RuntimeError(f"{method} {path} -> {payload.get('error') or payload}")
        return payload

    def project(self, project_id: str) -> dict[str, Any]:
        return self.call(f"/api/studio/projects/{project_id}")["project"]

    def save(self, project: dict[str, Any], base_revision: int) -> dict[str, Any]:
        body = dict(project)
        body["baseRevision"] = base_revision
        return self.call(f"/api/studio/projects/{project['id']}", "PUT", body)["project"]

    def create_project(self, title: str) -> dict[str, Any]:
        return self.call("/api/studio/projects", "POST", {"title": title})["project"]

    def create_job(self, project_id: str, shot_id: str, version_id: str) -> dict[str, Any]:
        return self.call(
            f"/api/studio/projects/{project_id}/jobs",
            "POST",
            {"shotId": shot_id, "promptVersionId": version_id},
        )["job"]

    def job(self, project_id: str, job_id: str) -> dict[str, Any]:
        return self.call(f"/api/studio/jobs/{job_id}?projectId={project_id}")["job"]

    def select_clip(self, project_id: str, shot_id: str, asset_id: str) -> None:
        self.call(
            f"/api/studio/projects/{project_id}/shots/{shot_id}/selected-clip",
            "POST",
            {"assetId": asset_id},
        )

    def first_frame_from(self, project_id: str, asset_id: str, shot_id: str) -> dict[str, Any]:
        return self.call(
            f"/api/studio/projects/{project_id}/assets/{asset_id}/frame",
            "POST",
            {"atSec": "end", "shotId": shot_id},
        )


def load_state() -> dict[str, Any]:
    if STATE_FILE.is_file():
        return json.loads(STATE_FILE.read_text(encoding="utf-8"))
    return {"projectId": "", "shots": {}}


def save_state(state: dict[str, Any]) -> None:
    STATE_DIR.mkdir(parents=True, exist_ok=True)
    STATE_FILE.write_text(json.dumps(state, ensure_ascii=False, indent=2), encoding="utf-8")


def stage_for(shot: dict[str, Any]) -> dict[str, Any]:
    return {
        "cameraHeightM": 1.55,
        "cameraDistanceM": shot["distanceM"],
        "cameraPitchDeg": 0,
        "cameraYawDeg": 0,
        "cameraMove": shot["cameraMove"],
        "moveIntensity": shot["moveIntensity"],
        "focalLengthMm": shot["focalLengthMm"],
        "apertureF": shot["apertureF"],
        "dof": "shallow" if shot["apertureF"] <= 2.4 else "medium",
        "focusTarget": shot["focus"],
        "keyAzimuthDeg": -35,
        "keyElevationDeg": 8,
        "keyHardness": "soft",
        "keyColorK": 3000,
        "fillStops": 2.0,
        "practicalLights": shot["practicals"],
        "atmosphere": shot["atmosphere"],
        "blocking": [
            {
                "actor": "lead",
                "position": shot["position"],
                "facing": shot["facing"],
                "distanceM": shot["distanceM"],
                "action": shot["action"],
            }
        ],
        "aspectRatio": "16:9",
        "fps": 24,
        "durationSec": 10,
        "shutterDeg": 180,
        "colorGrade": "teal-cyan shadows, amber highlights, filmic contrast, fine 35mm grain",
        "negative": "no dialogue, no lip movement, no text, no watermark, no modern objects",
    }


def prompt_for(config: dict[str, Any], shot: dict[str, Any]) -> str:
    return "\n\n".join(
        [
            "One continuous 10-second take, single shot, no cut.",
            config["style_lock"],
            config["character_lock"],
            shot["beat"],
            "Negative: " + config["negative_lock"],
        ]
    )


def build_project(
    config: dict[str, Any], existing: dict[str, Any] | None, project_id: str, title: str
) -> dict[str, Any]:
    scene = dict(config["scene"])
    scene["shotIds"] = [shot["id"] for shot in config["shots"]]
    shots: list[dict[str, Any]] = []
    for index, item in enumerate(config["shots"], start=1):
        version_id = f"pv_{item['id']}_v1"
        stage = stage_for(item)
        prompt = prompt_for(config, item)
        shots.append(
            {
                "id": item["id"],
                "sceneId": scene["id"],
                "index": index,
                "title": item["title"],
                "durationSec": 10,
                "action": item["action"],
                "dialogue": "no dialogue, lips closed",
                "audioNote": item["audioNote"],
                "intent": item["intent"],
                "postOnly": [],
                "modelCanDo": ["16:9 横屏电影感", "10 秒单镜", "环境声"],
                "stage": stage,
                "stageSources": STAGE_SOURCES,
                "storyboard": {
                    "index": index,
                    "shot_id": item["id"],
                    "duration_s": 10,
                    "shot_size": "MCU" if index in (1, 4, 6) else "MS",
                    "lens_mm_ff": item["focalLengthMm"],
                    "prompt_short": item["title"] + " · " + item["action"],
                },
                "promptVersions": [
                    {
                        "id": version_id,
                        "version": 1,
                        "text": prompt,
                        "lang": "en",
                        "params": stage,
                        "note": "雾港来信七镜长镜头 · Muse 10s 档",
                        "compiledAt": now(),
                    }
                ],
                "activePromptVersionId": version_id,
                "status": "draft",
            }
        )

    nodes: list[dict[str, Any]] = []
    edges: list[dict[str, Any]] = []
    for index, shot in enumerate(shots):
        x = 80 + (index % 4) * 300
        y = 80 + (index // 4) * 210
        nodes.append(
            {
                "id": f"cn_{shot['id']}",
                "kind": "shot",
                "refId": shot["id"],
                "x": x,
                "y": y,
                "w": 240,
                "h": 150,
                "z": index + 1,
            }
        )
        if index:
            prev = shots[index - 1]["id"]
            edges.append(
                {
                    "id": f"edge_chain_{prev}_{shot['id']}",
                    "from": f"wf_{prev}_asset",
                    "to": f"wf_{shot['id']}_generate",
                }
            )

    workflow_nodes = []
    for shot in shots:
        for position, kind in enumerate(WORKFLOW_KINDS):
            status = {
                "script": "done",
                "shot": "ready",
                "prompt": "done",
                "generate": "idle",
                "asset": "idle",
                "canvas": "idle",
            }[kind]
            workflow_nodes.append(
                {
                    "id": f"wf_{shot['id']}_{kind}",
                    "kind": kind,
                    "shotId": shot["id"],
                    "status": status,
                    "lastRunAt": now(),
                    "error": "",
                }
            )
            if position:
                previous = WORKFLOW_KINDS[position - 1]
                edges.append(
                    {
                        "id": f"edge_{shot['id']}_{previous}_{kind}",
                        "from": f"wf_{shot['id']}_{previous}",
                        "to": f"wf_{shot['id']}_{kind}",
                    }
                )

    project = dict(existing or {})
    project.update(
        {
            "schemaVersion": 1,
            "id": project_id,
            "title": title,
            "updatedAt": now(),
            "brief": config["brief"],
            "scenes": [scene],
            "shots": shots,
            "assets": (existing or {}).get("assets") or [],
            "jobs": (existing or {}).get("jobs") or [],
            "canvas": {
                "nodes": nodes + [
                    n for n in ((existing or {}).get("canvas") or {}).get("nodes", [])
                    if n.get("kind") == "asset"
                ],
                "viewport": {"x": 0.0, "y": 0.0, "zoom": 0.8},
            },
            "workflow": {"nodes": workflow_nodes, "edges": edges},
        }
    )
    project.setdefault("createdAt", now())
    return project


def find_shot(project: dict[str, Any], shot_id: str) -> dict[str, Any]:
    shot = next((s for s in project.get("shots") or [] if s.get("id") == shot_id), None)
    if shot is None:
        raise SystemExit(f"shot not found: {shot_id}")
    return shot


def find_asset(project: dict[str, Any], asset_id: str) -> dict[str, Any]:
    asset = next((a for a in project.get("assets") or [] if a.get("id") == asset_id), None)
    if asset is None:
        raise SystemExit(f"asset not found: {asset_id}")
    return asset


def latest_job(project: dict[str, Any], shot_id: str) -> dict[str, Any] | None:
    jobs = [j for j in project.get("jobs") or [] if j.get("shotId") == shot_id]
    return jobs[-1] if jobs else None


def wait_job(studio: Studio, project_id: str, job_id: str, timeout_s: int = 600) -> dict[str, Any]:
    deadline = time.monotonic() + timeout_s
    last_status = ""
    while time.monotonic() < deadline:
        job = studio.job(project_id, job_id)
        status = str(job.get("status") or "")
        if status != last_status:
            say(f"job {job_id} status={status} progress={job.get('progress')}")
            log_event("job_status", jobId=job_id, status=status, progress=job.get("progress"))
            last_status = status
        if status in ("succeeded", "failed"):
            return job
        time.sleep(5)
    raise TimeoutError(f"job {job_id} did not finish within {timeout_s}s")


def ensure_first_frame(
    studio: Studio, project: dict[str, Any], shot: dict[str, Any]
) -> dict[str, Any]:
    if shot.get("firstFrameMode") == "none":
        return project
    if shot.get("firstFrameAssetId"):
        return project
    index = [s["id"] for s in project["shots"]].index(shot["id"])
    if index == 0:
        return project
    previous = project["shots"][index - 1]
    source = previous.get("selectedClipAssetId")
    if not source:
        raise RuntimeError(f"previous shot {previous['id']} has no selected clip")
    say(f"extract end frame: {previous['id']} -> {shot['id']} firstFrame")
    result = studio.first_frame_from(project["id"], source, shot["id"])
    log_event(
        "first_frame",
        shotId=shot["id"],
        sourceAssetId=source,
        frameAssetId=result.get("asset", {}).get("id"),
    )
    return studio.project(project["id"])


def run_shot(studio: Studio, state: dict[str, Any], shot_id: str, timeout_s: int) -> bool:
    project = studio.project(state["projectId"])
    shot = find_shot(project, shot_id)
    if shot.get("selectedClipAssetId"):
        say(f"{shot_id}: already selected {shot['selectedClipAssetId']}")
        return True

    job = latest_job(project, shot_id)
    if job and job.get("status") in ("queued", "running"):
        say(f"{shot_id}: resuming job {job['id']}")
        finished = wait_job(studio, project["id"], job["id"], timeout_s)
        if finished.get("status") == "succeeded":
            return accept_job(studio, state, shot_id, finished)
        say(f"{shot_id}: job failed: {finished.get('errorCode')} {finished.get('errorMessage')}")
        return False

    project = ensure_first_frame(studio, project, shot)
    shot = find_shot(project, shot_id)
    version_id = shot.get("activePromptVersionId")
    if not version_id:
        raise RuntimeError(f"{shot_id} has no active prompt version")
    say(f"{shot_id}: create job (firstFrame={shot.get('firstFrameAssetId') or '-'})")
    created = studio.create_job(project["id"], shot_id, version_id)
    log_event(
        "job_created",
        shotId=shot_id,
        jobId=created["id"],
        promptVersionId=version_id,
        firstFrameAssetId=created.get("firstFrameAssetId"),
        request=created.get("request"),
    )
    finished = wait_job(studio, project["id"], created["id"], timeout_s)
    if finished.get("status") != "succeeded":
        say(f"{shot_id}: FAILED {finished.get('errorCode')} {finished.get('errorMessage')}")
        log_event(
            "job_failed",
            shotId=shot_id,
            jobId=finished.get("id"),
            errorCode=finished.get("errorCode"),
            errorMessage=finished.get("errorMessage"),
            elapsedSec=finished.get("elapsedSec"),
            log=finished.get("log"),
        )
        return False
    return accept_job(studio, state, shot_id, finished)


def accept_job(
    studio: Studio, state: dict[str, Any], shot_id: str, job: dict[str, Any]
) -> bool:
    project = studio.project(state["projectId"])
    asset_id = str(job.get("artifactId") or "")
    if not asset_id:
        raise RuntimeError(f"{shot_id}: succeeded job has no artifactId")
    shot = find_shot(project, shot_id)
    if shot.get("selectedClipAssetId") != asset_id:
        studio.select_clip(project["id"], shot_id, asset_id)
    asset = find_asset(studio.project(project["id"]), asset_id)
    state.setdefault("shots", {})[shot_id] = {
        "jobId": job.get("id"),
        "assetId": asset_id,
        "durationSec": asset.get("durationSec"),
        "width": asset.get("width"),
        "height": asset.get("height"),
        "sha256": asset.get("sha256"),
        "bytes": asset.get("bytes"),
        "elapsedSec": job.get("elapsedSec"),
        "upstreamTaskId": job.get("upstreamTaskId"),
        "selectedAt": now(),
    }
    save_state(state)
    log_event(
        "shot_accepted",
        shotId=shot_id,
        jobId=job.get("id"),
        assetId=asset_id,
        durationSec=asset.get("durationSec"),
        width=asset.get("width"),
        height=asset.get("height"),
        elapsedSec=job.get("elapsedSec"),
        upstreamTaskId=job.get("upstreamTaskId"),
    )
    say(
        f"{shot_id}: OK {asset.get('width')}x{asset.get('height')} "
        f"{asset.get('durationSec')}s {job.get('elapsedSec')}s"
    )
    return True


def command_setup(args: argparse.Namespace) -> None:
    config = json.loads(CONFIG.read_text(encoding="utf-8"))
    studio = Studio()
    state = load_state()
    project_id = args.project_id or state.get("projectId") or ""
    existing = None
    title = args.title or config["project_title"]
    if project_id:
        existing = studio.project(project_id)
        say(f"reuse project {project_id} rev={existing.get('revision')}")
    else:
        existing = studio.create_project(title)
        project_id = existing["id"]
        say(f"created project {project_id}")
    if existing.get("jobs"):
        if not args.force:
            raise SystemExit(
                f"{project_id} already has {len(existing['jobs'])} jobs; refusing to overwrite prompts"
            )
    project = build_project(config, existing, project_id, title)
    saved = studio.save(project, int(existing.get("revision") or 0))
    state["projectId"] = project_id
    state["title"] = title
    state["shotOrder"] = [shot["id"] for shot in config["shots"]]
    state["setupAt"] = now()
    save_state(state)
    log_event("setup", projectId=project_id, revision=saved.get("revision"), shots=len(saved.get("shots") or []))
    say(
        f"setup saved rev={saved.get('revision')} shots={len(saved.get('shots') or [])} "
        f"scene={saved['scenes'][0]['id']}"
    )


def command_run(args: argparse.Namespace) -> None:
    state = load_state()
    project_id = args.project_id or state.get("projectId")
    if not project_id:
        raise SystemExit("no projectId; run setup first")
    state["projectId"] = project_id
    studio = Studio()
    project = studio.project(project_id)
    order = [s["id"] for s in project["shots"]]
    if args.only:
        targets = [args.only]
    elif args.start:
        targets = order[order.index(args.start) :]
    else:
        targets = order
    failures = 0
    for shot_id in targets:
        try:
            ok = run_shot(studio, state, shot_id, args.timeout)
        except Exception as exc:  # noqa: BLE001
            say(f"{shot_id}: ERROR {type(exc).__name__}: {exc}")
            log_event("run_error", shotId=shot_id, error=f"{type(exc).__name__}: {exc}")
            failures += 1
            break
        if not ok:
            failures += 1
            break
    if failures:
        raise SystemExit(1)
    say("all requested shots are selected")


def command_status(args: argparse.Namespace) -> None:
    state = load_state()
    project_id = args.project_id or state.get("projectId")
    if not project_id:
        raise SystemExit("no projectId; run setup first")
    studio = Studio()
    project = studio.project(project_id)
    print(f"project {project_id} rev={project.get('revision')} title={project.get('title')}")
    for shot in project["shots"]:
        job = latest_job(project, shot["id"])
        print(
            f"{shot['id']:9s} status={shot.get('status'):10s} "
            f"selected={str(shot.get('selectedClipAssetId') or '-'):14s} "
            f"first={str(shot.get('firstFrameAssetId') or '-'):14s} "
            f"job={str((job or {}).get('status') or '-'):10s} "
            f"err={(job or {}).get('errorCode') or '-'}"
        )
    print(f"assets={len(project.get('assets') or [])} jobs={len(project.get('jobs') or [])}")


def main() -> None:
    parser = argparse.ArgumentParser(description="Marguerite Studio driver for 雾港来信")
    sub = parser.add_subparsers(dest="command", required=True)

    setup = sub.add_parser("setup")
    setup.add_argument("--project-id", default="")
    setup.add_argument("--title", default="")
    setup.add_argument("--force", action="store_true")
    setup.set_defaults(func=command_setup)

    run = sub.add_parser("run")
    run.add_argument("--project-id", default="")
    run.add_argument("--only", default="")
    run.add_argument("--start", default="")
    run.add_argument("--timeout", type=int, default=600)
    run.set_defaults(func=command_run)

    status = sub.add_parser("status")
    status.add_argument("--project-id", default="")
    status.set_defaults(func=command_status)

    args = parser.parse_args()
    args.func(args)


if __name__ == "__main__":
    main()
