"""导入 `marguerite.production.spec/v1` 规格（首个用例：muse_ferry_10s）。

# 原则

- **不另建字段**：`shots[].shot_plan` 原样带进 `shot.plan`，镜头锁定契约以它为准；
  场务面板的 `shot.stage` 是它的**投影**，并在 `shot.stageSources` 里标出
  哪些值来自 spec、哪些是默认值（不把默认值伪装成规格）。
- **能力等级照样呈现**：`capability_matrix` 与逐镜 `prompt_clauses` 全量保留，
  `UNSUPPORTED / POST_ONLY / TEXT_ONLY / TEXT_ONLY_HIGH_RISK` 一个都不吞。
- **不复制规格文件**：项目里只存 `path` + `sha256` + 导入快照，出处可追；
  规格的更新仍以原文件为准。
"""

from __future__ import annotations

import hashlib
import json
import time
from pathlib import Path
from typing import Any

from opensquilla.gateway.studio import (
    SCHEMA_VERSION,
    _new_id,
    _now_iso,
    default_stage_fields,
)

SUPPORTED = {"SUPPORTED_FIXED", "PARTIAL_FIXED"}

_MOVE_WORDS: list[tuple[str, str]] = [
    ("push in", "push_in"),
    ("dolly-in", "push_in"),
    ("dolly in", "push_in"),
    ("creep in", "push_in"),
    ("pull out", "pull_out"),
    ("dolly out", "pull_out"),
    ("pan", "pan"),
    ("tilt", "tilt"),
    ("orbit", "orbit"),
    ("handheld", "handheld"),
    ("locked", "static"),
    ("static", "static"),
]


def _sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def _do_family(raw: str | None) -> str:
    text = (raw or "").lower()
    if not text:
        return "medium"
    if "very shallow" in text or text.startswith("shallow"):
        return "shallow"
    if "deep" in text:
        return "deep"
    return "medium"


def _camera_move(directing: dict[str, Any], locks: dict[str, Any]) -> tuple[str, str]:
    text = " ".join(
        str(directing.get(key) or "") for key in ("movement", "support", "movement_motivation")
    ).lower()
    for word, value in _MOVE_WORDS:
        if word in text:
            return value, "spec"
    kind = str(((locks.get("camera_move") or {}).get("kind")) or "").lower()
    if kind == "static":
        return "static", "spec"
    if kind == "dolly":
        return "push_in", "inferred"
    return "static", "default"


def _facing(gaze: list[dict[str, Any]]) -> tuple[str, str]:
    for item in gaze or []:
        target = (item or {}).get("target") or {}
        if target.get("kind") == "camera":
            return "toward", "spec"
        if target.get("kind") == "offscreen":
            return "away", "spec"
    return "three_quarter", "default"


def _position(x: float | None) -> tuple[str, str]:
    if x is None:
        return "center", "default"
    if x <= 0.36:
        return "left_third", "spec"
    if x >= 0.64:
        return "right_third", "spec"
    return "center", "spec"


def _stage_from_shot(spec_shot: dict[str, Any], floor: dict[str, Any]) -> tuple[dict[str, Any], dict[str, str]]:
    plan = spec_shot.get("shot_plan") or {}
    locks = plan.get("locks") or {}
    s_lock = locks.get("S") or {}
    p_lock = locks.get("P") or {}
    directing = spec_shot.get("directing") or {}
    camera = directing.get("camera") or {}
    lighting = directing.get("lighting") or {}
    key = lighting.get("key") or {}
    rim = lighting.get("rim") or {}

    stage = default_stage_fields()
    sources: dict[str, str] = {}

    def put(field: str, value: Any, source: str) -> None:
        if value is None:
            sources[field] = "default"
            return
        stage[field] = value
        sources[field] = source

    lens = (s_lock.get("lens") or {})
    put("cameraHeightM", camera.get("height_m"), "spec")
    put("cameraDistanceM", camera.get("distance_m"), "spec")
    put("focalLengthMm", lens.get("lens_mm") or camera.get("lens_mm_ff"), "spec")
    put("apertureF", camera.get("aperture_f"), "spec")
    if lens.get("dof") or camera.get("dof"):
        stage["dof"] = _do_family(str(lens.get("dof") or camera.get("dof")))
        sources["dof"] = "spec"
    move, move_source = _camera_move(camera, s_lock)
    stage["cameraMove"] = move
    sources["cameraMove"] = move_source
    amplitude = (s_lock.get("camera_move") or {}).get("amplitude")
    if isinstance(amplitude, (int, float)):
        stage["moveIntensity"] = max(0.0, min(1.0, float(amplitude)))
        sources["moveIntensity"] = "spec"

    put("keyAzimuthDeg", key.get("azimuth_deg"), "spec")
    put("keyElevationDeg", key.get("elevation_deg"), "spec")
    put("keyColorK", key.get("color_k"), "spec")
    put("durationSec", (spec_shot.get("timecode") or {}).get("duration_s") or s_lock.get("duration_s"), "spec")
    put("fps", s_lock.get("fps"), "spec")

    subject_placement = (s_lock.get("subject_placement") or {}).get("x")
    position, position_source = _position(subject_placement)
    facing, facing_source = _facing(p_lock.get("gaze") or [])
    blocking = []
    characters = plan.get("characters") or []
    for char_id in characters or ["lead"]:
        blocking.append(
            {
                "actor": char_id,
                "position": position,
                "facing": facing,
                "distanceM": float(camera.get("distance_m") or stage["cameraDistanceM"]),
                "action": "",
            }
        )
    if blocking:
        stage["blocking"] = blocking
        sources["blocking"] = "spec" if characters else "default"
        sources["blocking.position"] = position_source
        sources["blocking.facing"] = facing_source

    rim_note = []
    if rim.get("azimuth_deg") is not None:
        rim_note.append(f"rim {rim.get('azimuth_deg')}° / {rim.get('elevation_deg')}°")
    practicals = [floor.get("lighting", {}).get("key") or ""] if floor.get("lighting") else []
    if rim_note:
        practicals.append(rim_note[0])
    stage["practicalLights"] = [p for p in practicals if p]
    stage["atmosphere"] = ", ".join(
        item for item in (floor.get("weather"), (floor.get("lighting") or {}).get("negative")) if item
    )
    stage["colorGrade"] = ""
    stage["negative"] = "; ".join(plan.get("negative_constraints") or [])

    for field in ("vignette", "handheld"):
        sources.setdefault(field, "default")
    return stage, sources


def project_fields_from_spec(path: Path) -> tuple[dict[str, Any], list[str]]:
    """把规格文件转成 `StudioProject` 的可写字段。返回 (fields, warnings)。"""
    payload = json.loads(path.read_text(encoding="utf-8-sig"))
    if not isinstance(payload, dict):
        raise ValueError("规格文件必须是 JSON 对象")
    if not str(payload.get("spec_version") or "").startswith("marguerite.production.spec/"):
        raise ValueError(f"不认识的规格版本：{payload.get('spec_version')!r}")

    warnings: list[str] = []
    matrix = payload.get("capability_matrix") or []
    post_only = [
        str(row.get("requirement")) for row in matrix if row.get("capability") in {"UNSUPPORTED", "POST_ONLY"}
    ]
    model_can = [
        str(row.get("requirement"))
        for row in matrix
        if row.get("capability") in SUPPORTED
    ]
    floor = payload.get("floor_projection") or {}
    storyboard = {row.get("shot_id"): row for row in payload.get("storyboard_projection") or []}
    bible_hash = str((payload.get("bible") or {}).get("bible_hash") or "")
    audio_post = ", ".join(floor.get("audio_post") or [])

    scene = {
        "id": "sc_" + str(floor.get("scene_id") or "01"),
        "index": 1,
        "slug": str(floor.get("scene_id") or "scene-1"),
        "location": str(floor.get("location") or ""),
        "timeOfDay": str(floor.get("time_of_day") or ""),
        "synopsis": str(payload.get("logline") or ""),
        "shotIds": [],
    }

    shots: list[dict[str, Any]] = []
    for index, spec_shot in enumerate(payload.get("shots") or [], start=1):
        plan = spec_shot.get("shot_plan") or {}
        timecode = spec_shot.get("timecode") or {}
        story = storyboard.get(spec_shot.get("shot_id")) or {}
        stage, sources = _stage_from_shot(spec_shot, floor)
        statement = " / ".join(
            str(item)
            for item in (plan.get("negative_constraints") or [])
            if any(word in str(item).lower() for word in ("dialogue", "lip", "jaw", "mouth"))
        )
        intent_parts = [
            str((plan.get("locks") or {}).get("P", {}).get("subtext") or ""),
            str((spec_shot.get("directing") or {}).get("camera", {}).get("movement_motivation") or ""),
        ]
        prompt_text = str(spec_shot.get("prompt_en") or "").strip()
        shot = {
            "id": "sh_" + str(spec_shot.get("shot_id") or index),
            "sceneId": scene["id"],
            "index": index,
            "title": str(story.get("prompt_short") or spec_shot.get("label") or f"镜头 {index}")[:80],
            "durationSec": float(timecode.get("duration_s") or stage["durationSec"]),
            "action": str(story.get("prompt_short") or spec_shot.get("label") or ""),
            "dialogue": statement,
            "audioNote": audio_post,
            "intent": " · ".join(part for part in intent_parts if part),
            "postOnly": post_only,
            "modelCanDo": model_can,
            "stage": stage,
            "stageSources": sources,
            "plan": plan,
            "storyboard": story,
            "capabilityClauses": spec_shot.get("prompt_clauses") or [],
            "specRef": {
                "specId": payload.get("spec_id"),
                "specVersion": payload.get("spec_version"),
                "shotId": spec_shot.get("shot_id"),
                "segment": spec_shot.get("segment"),
                "lockId": (plan.get("derived") or {}).get("lock_id"),
                "bibleHash": bible_hash,
                "timecode": timecode,
            },
            "promptVersions": [],
            "activePromptVersionId": None,
            "status": "prompted" if prompt_text else "draft",
        }
        if prompt_text:
            version = {
                "id": _new_id("pv"),
                "version": 1,
                "text": prompt_text,
                "lang": "en",
                "params": stage,
                "note": f"规格原文 shots[{spec_shot.get('shot_id')}].prompt_en",
                "compiledAt": _now_iso(),
            }
            shot["promptVersions"] = [version]
            shot["activePromptVersionId"] = version["id"]
        scene["shotIds"].append(shot["id"])
        shots.append(shot)

    kit_rel = str((payload.get("acceptance_plan") or {}).get("tool") or "review-kit/review_kit.py")
    kit_path = (path.parent / kit_rel).resolve()
    kit_found = kit_path.is_file()
    if not kit_found:
        warnings.append(
            f"审片量具未找到：{kit_path}（spec 的验收清单仍在，但当前无法本地跑分）"
        )
    if (payload.get("delivery_prompt") or {}).get("mode") == "single_text_to_video":
        warnings.append(
            "该规格是一条 10s 成片（内含三段）；工作台按镜头生成，建议三段分别生成后剪辑，"
            "不要指望单条生成自动切镜"
        )

    spec_block = {
        "specId": payload.get("spec_id"),
        "specVersion": payload.get("spec_version"),
        "createdAt": payload.get("created_at"),
        "status": payload.get("status"),
        "path": str(path),
        "sha256": _sha256_file(path),
        "importedAt": _now_iso(),
        "contract": payload.get("contract") or {},
        "runtimeEnvelope": payload.get("runtime_envelope") or {},
        "capabilityMatrix": matrix,
        "capabilityVocabulary": (payload.get("runtime_envelope") or {}).get("capability_vocabulary") or {},
        "negativeConstraints": payload.get("negative_constraints") or [],
        "identityPolicy": payload.get("identity_policy") or {},
        "bible": payload.get("bible") or {},
        "deliveryPrompt": payload.get("delivery_prompt") or {},
        "floorProjection": floor,
        "panelAdapters": payload.get("panel_adapters") or {},
        "acceptancePlan": payload.get("acceptance_plan") or {},
        "postFixPlan": payload.get("post_fix_plan") or [],
        "provenance": payload.get("provenance") or {},
        "reviewKit": {
            "declared": kit_rel,
            "resolved": str(kit_path),
            "found": kit_found,
            "command": (payload.get("acceptance_plan") or {}).get("command"),
        },
    }

    fields = {
        "schemaVersion": SCHEMA_VERSION,
        "id": _new_id("st"),
        "title": str(payload.get("title") or "未命名制片项目")[:120],
        "revision": 1,
        "createdAt": _now_iso(),
        "updatedAt": _now_iso(),
        "brief": {
            "logline": str(payload.get("logline") or ""),
            "genre": "short film",
            "style": " ".join(
                str(row.get("text") or "")
                for row in (payload.get("shots") or [{}])[0].get("prompt_clauses") or []
                if "cinematic" in str(row.get("text") or "").lower()
            ).strip(),
            "aspectRatio": "16:9",
            "language": str((payload.get("source") or {}).get("language") or "en"),
        },
        "spec": spec_block,
        "scenes": [scene],
        "shots": shots,
        "assets": [],
        "jobs": [],
        "canvas": {"nodes": [], "viewport": {"x": 0.0, "y": 0.0, "zoom": 1.0}},
        "workflow": {
            "nodes": [
                {"id": _new_id("wf"), "kind": "script", "status": "done", "lastRunAt": _now_iso(), "error": ""},
                {"id": _new_id("wf"), "kind": "shot", "status": "ready", "lastRunAt": _now_iso(), "error": ""},
                {"id": _new_id("wf"), "kind": "prompt", "status": "done", "lastRunAt": _now_iso(), "error": ""},
            ],
            "edges": [],
        },
    }
    return fields, warnings
