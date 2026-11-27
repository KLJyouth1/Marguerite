#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""Rebuild 雾港来信 as a continuity-declared seven-shot film.

This script intentionally creates a NEW Studio project and leaves the
original ``st_d71ec45419`` untouched. It copies the old project's assets into
the new project, then:

1. adds a continuity contract (character / envelope / five locations);
2. seeds explicit first frames for the shots that need them;
3. runs seven Muse 10-second jobs through Studio's ``muse2api`` provider;
4. assembles the selected clips with the existing title/intertitle/end cards.

It never reads the Muse ``.env`` and never prints gateway tokens. The model is
used only through the local Studio HTTP API.
"""

from __future__ import annotations

import argparse
import copy
import json
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(Path(__file__).resolve().parent))

import muse_fog_harbor as base  # noqa: E402

OLD_PROJECT_ID = "st_d71ec45419"
PROJECTS_ROOT = Path.home() / ".marguerite" / "studio" / "projects"
OUT_DIR = ROOT / "deliverables" / "media-1116" / "fog-harbor"
BUILD_DIR = ROOT / "artifacts" / "muse-fog-harbor-v2"
STATE_DIR = BUILD_DIR
FFMPEG = Path(r"C:\ProgramData\chocolatey\bin\ffmpeg.exe")
FFPROBE = Path(r"C:\ProgramData\chocolatey\bin\ffprobe.exe")
FPS = 24
WORKFLOW_KINDS = (
    "script",
    "shot",
    "prompt",
    "continuity",
    "sound",
    "generate",
    "asset",
    "review",
    "canvas",
)
LOCATIONS = {
    "loc_radio": {
        "name": "电台控制室",
        "ref": "sh_mh01",
        "shot": "sh_mh01",
    },
    "loc_lane": {"name": "法租界雨巷", "ref": "sh_mh02", "shot": "sh_mh02"},
    "loc_dance": {"name": "舞厅", "ref": "sh_mh03", "shot": "sh_mh03"},
    "loc_phone": {"name": "电话亭", "ref": "sh_mh04", "shot": "sh_mh04"},
    "loc_ferry": {"name": "黄浦江渡轮甲板", "ref": "sh_mh05", "shot": "sh_mh05"},
}

# First-frame policy: only sh02 starts on the previous shot's end (the station
# close-up, then exits into the lane). sh03-sh05 start on their own old scene's
# frame; sh06 starts on sh05's last frame. sh01/sh07 are text-only.
SHOT_META: dict[str, dict[str, Any]] = {
    "sh_mh01": {
        "locationId": "loc_radio",
        "transition": {"type": "cut", "reason": "片头进入"},
        "first": {"mode": "none"},
        "characters": ["char_shen"],
        "props": ["prop_letter"],
        "action": (
            "Shen Yan sits at a ribbon microphone, slides a wax-sealed cream envelope "
            "from her sleeve, studies the red anchor seal, then looks toward the "
            "rain-streaked control-room glass."
        ),
        "beat": (
            "Interior, small 1937 radio station, close and intimate. Shen Yan sits at a "
            "heavy ribbon microphone under a warm tungsten desk lamp. She slides a cream "
            "envelope with a red wax anchor seal from inside her coat sleeve, turns it once "
            "in her fingers, studies the seal, then lifts her eyes toward the rain-streaked "
            "control-room glass. Rain runs down the window behind her. A green indicator "
            "lamp breathes on the control board. Slow five percent push-in from medium "
            "close-up to close-up, eye level, no cut. Warm amber desk lamp from camera left, "
            "cold teal window light from behind, smoke haze in the air."
        ),
        "audio": {
            "ambience": "rain on control-room glass, faint radio static",
            "dialogue": "none",
            "music": "none",
            "sfx": ["one distant tram bell"],
        },
    },
    "sh_mh02": {
        "locationId": "loc_lane",
        "transition": {"type": "cut", "reason": "从控制室出门进入雨巷"},
        "first": {"mode": "explicit", "source": "sh_mh01", "at": "end"},
        "characters": ["char_shen"],
        "props": ["prop_letter"],
        "action": (
            "She slides the sealed envelope inside her coat, stands, opens the station door, "
            "raises a black umbrella, and steps into the narrow rain-soaked lane."
        ),
        "beat": (
            "Begin exactly on the provided close-up of Shen Yan at the microphone. She slides "
            "the cream envelope with the red wax anchor seal inside her charcoal coat, presses "
            "it flat with one hand, stands, opens the steel door, raises a black umbrella and "
            "steps into the narrow French Concession lane. The camera pulls back and follows "
            "her through the doorway at her walking pace, medium-full frame, eye level, no cut. "
            "Wet brick, dripping eaves, a single amber streetlamp, teal fog, puddles holding "
            "broken reflections. Her free hand stays pressed over the envelope inside her coat."
        ),
        "audio": {
            "ambience": "rain on umbrella, footsteps in puddles",
            "dialogue": "none",
            "music": "none",
            "sfx": ["tram cable hiss"],
        },
    },
    "sh_mh03": {
        "locationId": "loc_dance",
        "transition": {"type": "cut", "reason": "从雨巷切到舞厅"},
        "first": {"mode": "explicit", "source": "sh_mh03", "at": 0.0},
        "characters": ["char_shen"],
        "props": ["prop_letter"],
        "action": (
            "She enters a smoke-filled dance hall and slips the sealed envelope to a man in a "
            "white dinner jacket without breaking stride."
        ),
        "beat": (
            "Begin exactly on the provided first frame and preserve her face, bob, charcoal "
            "coat, cream envelope and grade. Shen Yan enters a crowded 1937 dance hall through "
            "a brass-framed door. Blue cigarette smoke, amber chandeliers, blurred couples "
            "turning in a slow waltz. She passes through the crowd without stopping; a man in a "
            "white dinner jacket, his face always out of frame or turned away, takes the cream "
            "envelope from her hand. Camera follows over her shoulder, then orbits gently to "
            "her face as she exhales. Medium shot to medium close-up, shallow depth of field, "
            "no cut. Her expression stays composed, but her eyes follow the envelope."
        ),
        "audio": {
            "ambience": "crowd murmur, heels on parquet",
            "dialogue": "none",
            "music": "muffled live jazz",
            "sfx": ["glass and cutlery"],
        },
    },
    "sh_mh04": {
        "locationId": "loc_phone",
        "transition": {"type": "cut", "reason": "从舞厅切到电话亭"},
        "first": {"mode": "explicit", "source": "sh_mh05", "at": 0.0},
        "characters": ["char_shen"],
        "props": [],
        "action": (
            "In a rain-beaded phone booth she unfolds a small note and reads it by a flickering "
            "bulb; her jaw tightens and her eyes glisten."
        ),
        "beat": (
            "Begin exactly on the provided first frame and preserve her face, bob, coat and "
            "grade. Shen Yan stands inside a rain-beaded glass phone booth on a wet corner, the "
            "receiver pressed to her ear, a small folded note open in her other hand. A "
            "flickering overhead bulb paints her face amber, then teal, then amber. She reads; "
            "her jaw tightens; her eyes glisten but she does not cry. Reflections of passing "
            "umbrellas slide across the glass. Slow push-in from medium close-up to close-up, "
            "eye level, no cut. Her lips stay closed. The note is paper, not an envelope."
        ),
        "audio": {
            "ambience": "rain on glass, dial tone",
            "dialogue": "none",
            "music": "none",
            "sfx": ["one shallow breath", "muffled dance band through the door"],
        },
    },
    "sh_mh05": {
        "locationId": "loc_ferry",
        "transition": {"type": "cut", "reason": "从电话亭切到渡轮"},
        "first": {"mode": "explicit", "source": "sh_mh06", "at": 0.0},
        "characters": ["char_shen"],
        "props": ["prop_letter"],
        "action": (
            "On a fog-bound ferry deck she tears the letter once and lets the pieces fall into "
            "black water."
        ),
        "beat": (
            "Begin exactly on the provided first frame and preserve her face, bob, coat and "
            "grade. Night ferry deck on the Huangpu, harbor fog swallowing the far shore. Shen "
            "Yan stands at the wet rail, wind lifting her bob and the hem of her charcoal coat. "
            "She looks at the cream envelope with the red wax anchor seal, tears it once across "
            "the middle, and lets the pieces fall into black water. Camera tracks laterally "
            "past her shoulder, then settles behind her as the fog-beaded harbor lights sway. "
            "Medium-wide to medium shot, eye level, no cut."
        ),
        "audio": {
            "ambience": "wind, rain, water lapping",
            "dialogue": "none",
            "music": "none",
            "sfx": ["paper tearing", "one long ferry horn"],
        },
    },
    "sh_mh06": {
        "locationId": "loc_ferry",
        "transition": {"type": "match_cut", "reason": "同一渡轮甲板、同一主体"},
        "first": {"mode": "explicit", "source": "sh_mh06", "at": "end"},
        "characters": ["char_shen"],
        "props": [],
        "action": (
            "She turns from the rail toward camera; rain on her face, eyes wet, a faint "
            "almost-smile, until her eyes fill the frame."
        ),
        "beat": (
            "Begin exactly on the provided first frame and preserve her face, bob, coat and "
            "grade. Shen Yan turns from the ferry rail toward camera. Rain sits on her lashes "
            "and cheeks; her eyes are wet but steady; the corner of her mouth lifts into a "
            "faint almost-smile that is not quite forgiveness. Camera pushes in slowly from "
            "medium close-up until her dark eyes fill the frame, harbor lights dissolving into "
            "amber bokeh behind her. A strand of wet hair lifts across her cheek in the wind. "
            "No cut. Her lips stay closed."
        ),
        "audio": {
            "ambience": "rain, wind, low harbor drone",
            "dialogue": "none",
            "music": "none",
            "sfx": ["one distant ferry horn"],
        },
    },
    "sh_mh07": {
        "locationId": "loc_ferry",
        "transition": {"type": "dissolve", "reason": "从人物溶解到空甲板与黎明"},
        "first": {"mode": "none"},
        "characters": [],
        "props": [],
        "action": (
            "The camera drifts over an empty dawn ferry deck; torn paper pieces and a broken "
            "wax seal float on black water as the fog lifts."
        ),
        "beat": (
            "No people. Begin on the wet empty ferry deck at first light, then pull back and "
            "rise. The rail is empty; no coat, no blanket, no intact envelope. In the black "
            "water below, torn cream paper pieces and a broken red wax seal float in widening "
            "rain rings. The camera continues back and up until the harbor fills the frame: "
            "fog lifting, pale gold dawn on the horizon, a distant radio tower blinking once. "
            "Final two seconds hold still. No people, no text, no cut."
        ),
        "audio": {
            "ambience": "water lapping, fading rain",
            "dialogue": "none",
            "music": "none",
            "sfx": ["one distant gull", "low beacon pulse"],
        },
    },
}


def now() -> str:
    return base.now()


def configure_state() -> None:
    base.STATE_DIR = STATE_DIR
    base.STATE_FILE = STATE_DIR / "state.json"
    base.LOG_FILE = STATE_DIR / "run.jsonl"


def ffprobe(path: Path) -> dict[str, Any]:
    out = subprocess.check_output(
        [
            str(FFPROBE),
            "-v",
            "error",
            "-show_entries",
            "stream=codec_type,codec_name,width,height,r_frame_rate,duration",
            "-show_entries",
            "format=duration,size,bit_rate",
            "-of",
            "json",
            str(path),
        ],
        text=True,
    )
    return json.loads(out)


def run_ffmpeg(cmd: list[str]) -> None:
    proc = subprocess.run(cmd, cwd=str(ROOT))
    if proc.returncode:
        raise SystemExit(f"ffmpeg failed: {proc.returncode}")


def copy_old_assets(studio: base.Studio, old: dict[str, Any], new_id: str) -> list[dict[str, Any]]:
    assets: list[dict[str, Any]] = []
    for asset in old.get("assets") or []:
        src = PROJECTS_ROOT / str(asset.get("relPath") or "")
        if not src.is_file():
            raise SystemExit(f"old asset missing: {src}")
        suffix = Path(asset["relPath"]).suffix or ".bin"
        rel = f"{new_id}/assets/{asset['id']}{suffix}"
        dest = PROJECTS_ROOT / rel
        dest.parent.mkdir(parents=True, exist_ok=True)
        if dest.exists():
            raise SystemExit(f"refusing to overwrite new asset: {dest}")
        shutil.copy2(src, dest)
        copied = copy.deepcopy(asset)
        copied["relPath"] = rel
        copied.pop("role", None)
        copied.pop("subjectId", None)
        copied.pop("continuityId", None)
        assets.append(copied)
    return assets


def old_clip(old: dict[str, Any], shot_id: str) -> str:
    shot = next((s for s in old.get("shots") or [] if s.get("id") == shot_id), None)
    if not shot or not shot.get("selectedClipAssetId"):
        raise SystemExit(f"old shot has no selected clip: {shot_id}")
    return str(shot["selectedClipAssetId"])


def build_workflow(shots: list[dict[str, Any]]) -> dict[str, Any]:
    nodes: list[dict[str, Any]] = []
    edges: list[dict[str, Any]] = []
    for shot in shots:
        for pos, kind in enumerate(WORKFLOW_KINDS):
            status = {
                "script": "done",
                "shot": "ready",
                "prompt": "done",
                "continuity": "done",
                "sound": "ready",
                "generate": "idle",
                "asset": "idle",
                "review": "idle",
                "canvas": "idle",
            }[kind]
            nodes.append(
                {
                    "id": f"wf_{shot['id']}_{kind}",
                    "kind": kind,
                    "shotId": shot["id"],
                    "status": status,
                    "lastRunAt": now(),
                    "error": "",
                }
            )
            if pos:
                prev = WORKFLOW_KINDS[pos - 1]
                edges.append(
                    {
                        "id": f"edge_{shot['id']}_{prev}_{kind}",
                        "from": f"wf_{shot['id']}_{prev}",
                        "to": f"wf_{shot['id']}_{kind}",
                    }
                )
    return {"nodes": nodes, "edges": edges}


def build_project(
    old: dict[str, Any], config: dict[str, Any], assets: list[dict[str, Any]], new_id: str
) -> dict[str, Any]:
    shots: list[dict[str, Any]] = []
    for index, (old_shot, item) in enumerate(zip(old["shots"], config["shots"]), start=1):
        meta = SHOT_META[old_shot["id"]]
        stage = base.stage_for({**item, **old_shot})
        prompt = "\n\n".join(
            [
                "One continuous 10-second take, single shot, no cut.",
                config["style_lock"],
                config["character_lock"],
                meta["beat"],
                "Negative: " + config["negative_lock"],
            ]
        )
        version_id = f"pv_{old_shot['id']}_v2"
        audio = meta["audio"]
        stems = [
            {
                "id": f"stem_{old_shot['id']}_{track}",
                "track": track,
                "status": "planned",
                "note": "计划音轨；待生成/录制后升级为 ready",
            }
            for track, value in audio.items()
            if value != "none"
        ]
        shots.append(
            {
                "id": old_shot["id"],
                "sceneId": "sc_mh01",
                "index": index,
                "title": old_shot["title"],
                "durationSec": 10,
                "action": meta["action"],
                "dialogue": "no dialogue, lips closed",
                "audioNote": old_shot.get("audioNote") or "",
                "intent": old_shot.get("intent") or "",
                "postOnly": [],
                "modelCanDo": ["16:9 横屏电影感", "10 秒单镜", "环境声"],
                "locationId": meta["locationId"],
                "transitionIn": meta["transition"],
                "firstFrameMode": meta["first"]["mode"],
                "characters": meta["characters"],
                "props": meta["props"],
                "audioPlan": audio,
                "audioStems": stems,
                "stage": stage,
                "stageSources": base.STAGE_SOURCES,
                "storyboard": {
                    "index": index,
                    "shot_id": old_shot["id"],
                    "duration_s": 10,
                    "shot_size": "MCU" if index in (1, 6) else "MS",
                    "lens_mm_ff": item["focalLengthMm"],
                    "prompt_short": old_shot["title"] + " · " + meta["action"],
                },
                "promptVersions": [
                    {
                        "id": version_id,
                        "version": 2,
                        "text": prompt,
                        "lang": "en",
                        "params": stage,
                        "note": "雾港来信七镜连续性重制 · v2",
                        "compiledAt": now(),
                    }
                ],
                "activePromptVersionId": version_id,
                "status": "draft",
            }
        )

    scene = dict(config["scene"])
    scene["shotIds"] = [shot["id"] for shot in shots]
    canvas_nodes = [
        {
            "id": f"cn_{shot['id']}",
            "kind": "shot",
            "refId": shot["id"],
            "x": 80 + (i % 4) * 300,
            "y": 80 + (i // 4) * 210,
            "w": 240,
            "h": 150,
            "z": i + 1,
        }
        for i, shot in enumerate(shots)
    ]
    return {
        "schemaVersion": 1,
        "id": new_id,
        "title": config["project_title"],
        "revision": 1,
        "createdAt": now(),
        "updatedAt": now(),
        "brief": config["brief"],
        "scenes": [scene],
        "shots": shots,
        "assets": assets,
        "jobs": [],
        "canvas": {"nodes": canvas_nodes, "viewport": {"x": 0.0, "y": 0.0, "zoom": 0.8}},
        "workflow": build_workflow(shots),
        "continuity": {
            "version": 1,
            "characters": [
                {
                    "id": "char_shen",
                    "name": "沈砚",
                    "identityAnchors": [
                        "26-year-old Chinese woman",
                        "shoulder-length wet black bob",
                        "small mole under left eye",
                        "charcoal wool trench coat",
                    ],
                    "referenceAssetIds": ["as_38795dbc1b"],
                    "wardrobe": "深酒红 qipao + charcoal wool trench coat + thin silver wristwatch",
                }
            ],
            "props": [
                {
                    "id": "prop_letter",
                    "name": "蜡封信",
                    "referenceAssetIds": [],
                    "states": [
                        {"shotId": "sh_mh01", "state": "sealed"},
                        {"shotId": "sh_mh03", "state": "handed_off"},
                        {"shotId": "sh_mh05", "state": "torn"},
                    ],
                    "custody": [
                        {"shotId": "sh_mh01", "holder": "char_shen"},
                        {"shotId": "sh_mh03", "holder": "none"},
                        {"shotId": "sh_mh05", "holder": "none"},
                    ],
                }
            ],
            "locations": [
                {
                    "id": loc_id,
                    "name": info["name"],
                    "referenceAssetIds": [old_clip(old, info["shot"])],
                }
                for loc_id, info in LOCATIONS.items()
            ],
        },
        "continuityStatus": "declared",
    }


def configure(studio: base.Studio, old_id: str = OLD_PROJECT_ID) -> dict[str, Any]:
    config = json.loads((ROOT / "scripts" / "video" / "fog_harbor_muse.json").read_text(encoding="utf-8"))
    config["project_title"] = "雾港来信 · 连续性重制 v2"
    old = studio.project(old_id)
    created = studio.create_project(config["project_title"])
    new_id = created["id"]
    assets = copy_old_assets(studio, old, new_id)
    project = build_project(old, config, assets, new_id)
    saved = studio.save(project, int(created.get("revision") or 1))
    out = {
        "projectId": new_id,
        "oldProjectId": old_id,
        "revision": saved.get("revision"),
        "shots": len(saved.get("shots") or []),
        "assets": len(saved.get("assets") or []),
    }
    print(json.dumps(out, ensure_ascii=False, indent=2))
    return out


def extract_frame(
    studio: base.Studio, project_id: str, source_id: str, shot_id: str, at: Any
) -> str:
    body = {"atSec": at, "shotId": shot_id}
    payload = studio.call(
        f"/api/studio/projects/{project_id}/assets/{source_id}/frame", "POST", body
    )
    return str(payload["asset"]["id"])


def prepare_frames(studio: base.Studio, project_id: str) -> dict[str, Any]:
    project = studio.project(project_id)
    old = studio.project(OLD_PROJECT_ID)
    prop_frame = extract_frame(
        studio, project_id, old_clip(old, "sh_mh01"), "sh_mh01", 2.0
    )
    studio.call(
        f"/api/studio/projects/{project_id}/assets/{prop_frame}/first-frame",
        "POST",
        {"shotId": "sh_mh01", "clear": True},
    )
    frames: dict[str, str] = {}
    for shot_id, meta in SHOT_META.items():
        first = meta["first"]
        if first["mode"] != "explicit":
            continue
        source = old_clip(old, first["source"])
        frame_id = extract_frame(studio, project_id, source, shot_id, first["at"])
        frames[shot_id] = frame_id
        print(f"{shot_id}: first frame <- {first['source']} @ {first['at']} = {frame_id}")

    project = studio.project(project_id)
    for asset in project.get("assets") or []:
        asset.pop("role", None)
        asset.pop("subjectId", None)
        asset.pop("continuityId", None)

    # A frame asset can also be a continuity reference. The old sh04 take is a
    # usable dance-hall plate; the phone/ferry plates come from the new frames.
    role_map: dict[str, tuple[str, str]] = {
        "as_38795dbc1b": ("character", "char_shen"),
        prop_frame: ("prop", "prop_letter"),
        old_clip(old, "sh_mh01"): ("location", "loc_radio"),
        old_clip(old, "sh_mh02"): ("location", "loc_lane"),
        old_clip(old, "sh_mh04"): ("location", "loc_dance"),
        frames["sh_mh04"]: ("location", "loc_phone"),
        frames["sh_mh05"]: ("location", "loc_ferry"),
    }
    for asset in project.get("assets") or []:
        role = role_map.get(str(asset.get("id")))
        if role:
            asset["role"], asset["subjectId"] = role
            asset["continuityId"] = role[1]

    project["continuity"]["props"][0]["referenceAssetIds"] = [prop_frame]
    project["continuity"]["locations"] = [
        {"id": "loc_radio", "name": LOCATIONS["loc_radio"]["name"], "referenceAssetIds": [old_clip(old, "sh_mh01")]},
        {"id": "loc_lane", "name": LOCATIONS["loc_lane"]["name"], "referenceAssetIds": [old_clip(old, "sh_mh02")]},
        {"id": "loc_dance", "name": LOCATIONS["loc_dance"]["name"], "referenceAssetIds": [old_clip(old, "sh_mh04")]},
        {"id": "loc_phone", "name": LOCATIONS["loc_phone"]["name"], "referenceAssetIds": [frames["sh_mh04"]]},
        {"id": "loc_ferry", "name": LOCATIONS["loc_ferry"]["name"], "referenceAssetIds": [frames["sh_mh05"]]},
    ]
    saved = studio.save(project, int(project.get("revision") or 0))
    print(json.dumps({"revision": saved.get("revision"), "propFrame": prop_frame, "frames": frames}, ensure_ascii=False))
    return saved


def audit(project: dict[str, Any]) -> None:
    sys.path.insert(0, str(ROOT / "pyengine" / "src"))
    from opensquilla.gateway.studio import validate_project  # noqa: E402

    validate_project(project)
    print("validate_project: OK")


def command_redo_sh07(args: argparse.Namespace) -> None:
    configure_state()
    state = json.loads((STATE_DIR / "state.json").read_text(encoding="utf-8"))
    studio = base.Studio()
    project = studio.project(state["projectId"])
    shot = base.find_shot(project, "sh_mh07")
    asset_id = shot.get("firstFrameAssetId")
    if asset_id:
        studio.call(
            f"/api/studio/projects/{project['id']}/assets/{asset_id}/first-frame",
            "POST",
            {"shotId": "sh_mh07", "clear": True},
        )
    project = studio.project(project["id"])
    shot = base.find_shot(project, "sh_mh07")
    shot["firstFrameMode"] = "none"
    shot.pop("firstFrameAssetId", None)
    project = studio.save(project, int(project.get("revision") or 0))
    audit(project)
    shot = base.find_shot(project, "sh_mh07")
    version_id = shot.get("activePromptVersionId")
    if not version_id:
        raise SystemExit("sh_mh07 has no active prompt version")
    created = studio.create_job(project["id"], "sh_mh07", version_id)
    print(f"sh_mh07 redo job={created['id']} firstFrame=none")
    finished = base.wait_job(studio, project["id"], created["id"], args.timeout)
    if finished.get("status") != "succeeded":
        raise SystemExit(f"sh_mh07 redo failed: {finished.get('errorCode')} {finished.get('errorMessage')}")
    base.accept_job(studio, state, "sh_mh07", finished)


def command_redo_sh07_empty(args: argparse.Namespace) -> None:
    configure_state()
    state = json.loads((STATE_DIR / "state.json").read_text(encoding="utf-8"))
    studio = base.Studio()
    project = studio.project(state["projectId"])
    shot = base.find_shot(project, "sh_mh07")
    project = studio.project(project["id"])
    shot = base.find_shot(project, "sh_mh07")
    if shot.get("firstFrameAssetId"):
        studio.call(
            f"/api/studio/projects/{project['id']}/assets/{shot['firstFrameAssetId']}/first-frame",
            "POST",
            {"shotId": "sh_mh07", "clear": True},
        )
        project = studio.project(project["id"])
        shot = base.find_shot(project, "sh_mh07")
    config = json.loads((ROOT / "scripts" / "video" / "fog_harbor_muse.json").read_text(encoding="utf-8"))
    prompt = "\n\n".join(
        [
            "One continuous 10-second take, single shot, no cut. Absolutely no people in frame.",
            config["style_lock"],
            "Empty wet ferry deck at first light on the Huangpu. No woman, no man, no silhouette, "
            "no face, no coat, no umbrella, no human figure anywhere in the frame. The rail is "
            "empty. In the black water below, torn cream paper pieces and a broken red wax seal "
            "float in widening rain rings. The camera pulls back and rises until the harbor fills "
            "the frame: fog lifting, pale gold dawn on the horizon, a distant radio tower blinking "
            "once. Final two seconds hold still. No people, no text.",
            "Negative: " + config["negative_lock"] + " No woman, no person, no human figure, "
            "no face, no silhouette, no coat, no umbrella, no body parts, no intact envelope. No text.",
        ]
    )
    version_id = "pv_sh_mh07_v3_empty"
    shot["promptVersions"] = [
        v for v in shot.get("promptVersions") or [] if v.get("id") != version_id
    ] + [
        {
            "id": version_id,
            "version": 3,
            "text": prompt,
            "lang": "en",
            "params": shot.get("stage") or {},
            "note": "空甲板无人物重制；移除人物锁",
            "compiledAt": now(),
        }
    ]
    shot["activePromptVersionId"] = version_id
    shot["firstFrameMode"] = "none"
    shot.pop("firstFrameAssetId", None)
    project = studio.save(project, int(project.get("revision") or 0))
    audit(project)
    created = studio.create_job(project["id"], "sh_mh07", version_id)
    print(f"sh_mh07 empty redo job={created['id']} firstFrame=none")
    finished = base.wait_job(studio, project["id"], created["id"], args.timeout)
    if finished.get("status") != "succeeded":
        raise SystemExit(f"sh_mh07 empty redo failed: {finished.get('errorCode')} {finished.get('errorMessage')}")
    base.accept_job(studio, state, "sh_mh07", finished)


def command_setup(args: argparse.Namespace) -> None:
    configure_state()
    studio = base.Studio()
    info = configure(studio)
    state = {
        "projectId": info["projectId"],
        "title": "雾港来信 · 连续性重制 v2",
        "shotOrder": [shot["id"] for shot in json.loads((ROOT / "scripts" / "video" / "fog_harbor_muse.json").read_text(encoding="utf-8"))["shots"]],
        "setupAt": now(),
        "shots": {},
    }
    base.save_state(state)
    project = prepare_frames(studio, info["projectId"])
    audit(project)
    BUILD_DIR.mkdir(parents=True, exist_ok=True)
    (BUILD_DIR / "project.json").write_text(
        json.dumps(project, ensure_ascii=False, indent=2), encoding="utf-8"
    )


def command_prepare(args: argparse.Namespace) -> None:
    configure_state()
    state = json.loads((STATE_DIR / "state.json").read_text(encoding="utf-8"))
    studio = base.Studio()
    project = prepare_frames(studio, state["projectId"])
    audit(project)
    (BUILD_DIR / "project.json").write_text(
        json.dumps(project, ensure_ascii=False, indent=2), encoding="utf-8"
    )


def command_generate(args: argparse.Namespace) -> None:
    configure_state()
    state_path = STATE_DIR / "state.json"
    if not state_path.is_file():
        raise SystemExit("run setup first")
    state = json.loads(state_path.read_text(encoding="utf-8"))
    studio = base.Studio()
    for shot in studio.project(state["projectId"])["shots"]:
        if shot["id"] == "sh_mh06":
            # Replace the temporary old-frame with the actual end frame of the
            # newly generated sh05, so the match cut is real, not approximate.
            project = studio.project(state["projectId"])
            prev = next(s for s in project["shots"] if s["id"] == "sh_mh05")
            if prev.get("selectedClipAssetId"):
                frame_id = extract_frame(
                    studio,
                    state["projectId"],
                    prev["selectedClipAssetId"],
                    "sh_mh06",
                    "end",
                )
                project = studio.project(state["projectId"])
                audit(project)
                print(f"sh_mh06: refreshed first frame from new sh05 end = {frame_id}")
        project = studio.project(state["projectId"])
        audit(project)
        ok = base.run_shot(studio, state, shot["id"], args.timeout)
        if not ok:
            raise SystemExit(f"generation failed at {shot['id']}")


def assemble(project_id: str) -> None:
    studio = base.Studio()
    project = studio.project(project_id)
    OUT_DIR.mkdir(parents=True, exist_ok=True)
    BUILD_DIR.mkdir(parents=True, exist_ok=True)
    assets = {a["id"]: a for a in project.get("assets") or []}
    segments: list[Path] = [ROOT / "artifacts" / "muse-fog-harbor" / "build" / "seg_00_title.mp4"]
    for shot in project["shots"]:
        clip_id = str(shot.get("selectedClipAssetId") or "")
        if not clip_id:
            raise SystemExit(f"{shot['id']}: no selected clip")
        asset = assets[clip_id]
        src = PROJECTS_ROOT / str(asset["relPath"])
        if not src.is_file():
            raise SystemExit(f"{shot['id']}: missing clip file {src}")
        dest = BUILD_DIR / f"seg_{shot['index']:02d}.mp4"
        if not dest.exists():
            shutil.copy2(src, dest)
        segments.append(dest)
    segments.append(ROOT / "artifacts" / "muse-fog-harbor" / "build" / "seg_08_inter.mp4")
    segments.append(ROOT / "artifacts" / "muse-fog-harbor" / "build" / "seg_09_end.mp4")

    concat = BUILD_DIR / "concat.txt"
    concat.write_text(
        "\n".join(f"file '{p.as_posix()}'" for p in segments) + "\n", encoding="utf-8"
    )
    joined = BUILD_DIR / "joined.mp4"
    run_ffmpeg(
        [
            str(FFMPEG), "-v", "error", "-y",
            "-f", "concat", "-safe", "0", "-i", str(concat),
            "-c:v", "libx264", "-preset", "medium", "-crf", "18",
            "-pix_fmt", "yuv420p", "-r", str(FPS),
            "-c:a", "aac", "-b:a", "192k",
            str(joined),
        ]
    )
    final = OUT_DIR / "雾港来信_Muse七镜成片_v2_84s.mp4"
    run_ffmpeg(
        [
            str(FFMPEG), "-v", "error", "-y",
            "-i", str(joined),
            "-map", "0:v:0", "-map", "0:a:0",
            "-c:v", "copy", "-c:a", "aac", "-b:a", "192k",
            "-af", "loudnorm=I=-16:TP=-1.0:LRA=11",
            "-movflags", "+faststart", "-shortest",
            str(final),
        ]
    )
    info = ffprobe(final)
    print(json.dumps(info, ensure_ascii=False, indent=2))
    (BUILD_DIR / "final-probe.json").write_text(
        json.dumps(info, ensure_ascii=False, indent=2), encoding="utf-8"
    )


def command_assemble(args: argparse.Namespace) -> None:
    configure_state()
    state = json.loads((STATE_DIR / "state.json").read_text(encoding="utf-8"))
    assemble(state["projectId"])


def main() -> None:
    parser = argparse.ArgumentParser(description="雾港来信 v2 连续性重制")
    sub = parser.add_subparsers(dest="command", required=True)
    setup = sub.add_parser("setup")
    setup.set_defaults(func=command_setup)
    prep = sub.add_parser("prepare")
    prep.set_defaults(func=command_prepare)
    gen = sub.add_parser("generate")
    gen.add_argument("--timeout", type=int, default=600)
    gen.set_defaults(func=command_generate)
    redo = sub.add_parser("redo-sh07")
    redo.add_argument("--timeout", type=int, default=900)
    redo.set_defaults(func=command_redo_sh07)
    redo_empty = sub.add_parser("redo-sh07-empty")
    redo_empty.add_argument("--timeout", type=int, default=900)
    redo_empty.set_defaults(func=command_redo_sh07_empty)
    asm = sub.add_parser("assemble")
    asm.set_defaults(func=command_assemble)
    args = parser.parse_args()
    args.func(args)


if __name__ == "__main__":
    main()
