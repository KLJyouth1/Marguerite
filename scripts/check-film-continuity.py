#!/usr/bin/env python3
"""胶片连续性预检：拿制片台项目 JSON 对账“人物/道具/转场/声音/工作流”契约。

这不是“看片打分”，而是把**可判定的连续性事实**变成门禁：

- 人物有没有锁定参考资产，还是只在提示词里重复形容词；
- 道具状态是否单调（封缄 → 交出 → 撕毁 → 碎片），有没有“撕完又完好”；
- 首帧链是否被当成转场用（上一镜末帧 → 下一镜首帧，却跨了场景）；
- 声音是不是只有一句 audioNote，没有独立声轨/对白/音乐/音效计划；
- 工作流有没有 continuity / sound / review 三道闸，还是只有生成状态节点。

用法：

    python scripts/check-film-continuity.py \
      --project ~/.marguerite/studio/projects/st_d71ec45419.json \
      --bible scripts/video/fog_harbor_continuity.json

    python scripts/check-film-continuity.py --self-test

退出码：0 = 无错误；1 = 有错误；2 = 用法/读取失败。
仅用 Python 标准库，不写项目、不联网、不读取密钥。
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path
from typing import Any

ALLOWED_TRANSITIONS = {"cut", "match_cut", "dissolve", "fade", "wipe"}
ALLOWED_FRAME_MODES = {"none", "explicit", "previous_last"}
GATE_KINDS = ("continuity", "sound", "review")


def _norm(text: str) -> str:
    return re.sub(r"\s+", " ", (text or "").casefold()).strip()


def _find(findings: list[dict[str, str]], code: str, message: str, shot: str = "") -> None:
    findings.append({"code": code, "shot": shot, "message": message})


def _state_rank(state: str) -> int:
    s = _norm(state)
    if any(k in s for k in ("torn", "destroy", "piece", "碎片", "撕")):
        return 4
    if any(k in s for k in ("handed", "lost", "absent", "none", "交出", "不在")):
        return 3
    if any(k in s for k in ("opened", "unsealed", "open", "拆")):
        return 1
    if any(k in s for k in ("sealed", "intact", "closed", "封", "完好")):
        return 0
    return 2


def _active_prompt(shot: dict[str, Any]) -> str:
    versions = {
        str(v.get("id")): v
        for v in shot.get("promptVersions") or []
        if isinstance(v, dict) and v.get("id")
    }
    version = versions.get(str(shot.get("activePromptVersionId") or ""))
    return str((version or {}).get("text") or "")


def _asset_index(project: dict[str, Any]) -> dict[str, dict[str, Any]]:
    return {
        str(a.get("id")): a
        for a in project.get("assets") or []
        if isinstance(a, dict) and a.get("id")
    }


def audit_project(
    project: dict[str, Any], bible: dict[str, Any] | None = None
) -> dict[str, Any]:
    errors: list[dict[str, str]] = []
    warnings: list[dict[str, str]] = []
    shots = [s for s in project.get("shots") or [] if isinstance(s, dict)]
    scenes = [s for s in project.get("scenes") or [] if isinstance(s, dict)]
    assets = _asset_index(project)
    shot_by_id = {str(s.get("id")): s for s in shots if s.get("id")}

    if not shots:
        _find(errors, "PROJECT_NO_SHOTS", "项目没有镜头，无法预检")
    if not assets:
        _find(errors, "PROJECT_NO_ASSETS", "项目没有资产；首帧/参考图/声轨都无处可落")

    if not project.get("continuity"):
        _find(
            warnings,
            "PROJECT_NO_CONTINUITY_BLOCK",
            "项目没有 continuity 契约块；人物/道具/转场只能靠提示词口头约定",
        )
    if not any(str(a.get("role") or "") for a in assets.values()):
        _find(
            warnings,
            "ASSETS_NO_ROLE",
            "所有资产都没有 role（character/prop/location/wardrobe/reference）；人物与道具无法按类型检索",
        )

    characters: dict[str, dict[str, Any]] = {}
    props: dict[str, dict[str, Any]] = {}
    bible_shots: dict[str, dict[str, Any]] = {}
    if bible is not None:
        if bible.get("projectId") and project.get("id") and bible["projectId"] != project.get("id"):
            _find(
                errors,
                "BIBLE_PROJECT_MISMATCH",
                f"bible.projectId={bible['projectId']} 与 project.id={project.get('id')} 不一致",
            )
        characters = {
            str(c.get("id")): c
            for c in bible.get("characters") or []
            if isinstance(c, dict) and c.get("id")
        }
        props = {
            str(p.get("id")): p
            for p in bible.get("props") or []
            if isinstance(p, dict) and p.get("id")
        }
        bible_shots = {
            str(k): v
            for k, v in (bible.get("shots") or {}).items()
            if isinstance(v, dict)
        }

        for cid, char in characters.items():
            refs = [str(x) for x in char.get("referenceAssetIds") or []]
            if not refs:
                _find(
                    errors,
                    "CHAR_NO_REF",
                    f"人物 {cid} 没有锁定参考资产；再长的形容词也锁不住脸",
                )
            for ref in refs:
                asset = assets.get(ref)
                if asset is None:
                    _find(errors, "CHAR_REF_MISSING", f"人物 {cid} 的参考资产 {ref} 不存在")
                elif str(asset.get("kind") or "") not in ("image", "video"):
                    _find(
                        warnings,
                        "CHAR_REF_KIND",
                        f"人物 {cid} 的参考资产 {ref} 不是图片/视频（kind={asset.get('kind')}）",
                    )
        for pid, prop in props.items():
            refs = [str(x) for x in prop.get("referenceAssetIds") or []]
            if not refs:
                _find(
                    errors,
                    "PROP_NO_REF",
                    f"道具 {pid} 没有参考资产；材质/形状/磨损状态无法跨镜锁定",
                )
            for ref in refs:
                if ref not in assets:
                    _find(errors, "PROP_REF_MISSING", f"道具 {pid} 的参考资产 {ref} 不存在")

    scene_ids = {str(s.get("id")) for s in scenes if s.get("id")}
    for shot in shots:
        sid = str(shot.get("id") or "?")
        where = f"镜头 {sid}"
        if shot.get("sceneId") and str(shot.get("sceneId")) not in scene_ids:
            _find(errors, "SHOT_SCENE_MISSING", f"{where} 的 sceneId 不存在", sid)

        clip_id = str(shot.get("selectedClipAssetId") or "")
        if not clip_id:
            _find(errors, "CLIP_MISSING", f"{where} 没有选定成片；下游拼片会缺镜", sid)
        else:
            clip = assets.get(clip_id)
            if clip is None:
                _find(errors, "CLIP_ASSET_MISSING", f"{where} 的选定成片 {clip_id} 不存在", sid)
            elif str(clip.get("kind") or "") != "video":
                _find(errors, "CLIP_NOT_VIDEO", f"{where} 的选定成片不是视频", sid)
            else:
                duration = clip.get("durationSec")
                if isinstance(duration, (int, float)) and not (9.5 <= float(duration) <= 10.5):
                    _find(
                        warnings,
                        "CLIP_DURATION",
                        f"{where} 的选定成片时长 {duration}s，不在 9.5–10.5s 的目标窗口",
                        sid,
                    )

        prompt = _active_prompt(shot)
        if not prompt.strip():
            _find(errors, "PROMPT_MISSING", f"{where} 没有激活的提示词版本", sid)

        if bible is None:
            continue
        entry = bible_shots.get(sid)
        if entry is None:
            _find(errors, "SHOT_NO_BIBLE", f"{where} 在 continuity bible 中没有条目", sid)
            continue

        for cid in [str(x) for x in entry.get("characters") or []]:
            if cid not in characters:
                _find(errors, "CHAR_UNDEFINED", f"{where} 引用了未定义人物 {cid}", sid)
                continue
            anchors = [str(x) for x in characters[cid].get("identityAnchors") or [] if str(x).strip()]
            haystack = _norm(prompt)
            missing = [a for a in anchors if _norm(a) not in haystack]
            if anchors and len(missing) > max(1, len(anchors) // 3):
                _find(
                    warnings,
                    "PROMPT_IDENTITY_TOKENS",
                    f"{where} 的提示词缺少 {len(missing)}/{len(anchors)} 个 {cid} 身份锚点：{missing[:4]}",
                    sid,
                )

        for pid in [str(x) for x in (entry.get("props") or {}).keys()]:
            if pid not in props:
                _find(errors, "PROP_UNDEFINED", f"{where} 引用了未定义道具 {pid}", sid)

        action = str(shot.get("action") or "")
        negations = (
            ("envelope", r"\bno envelope\b", r"\benvelope\b"),
            ("letter", r"\bno letter\b", r"\bletter\b"),
            ("paper", r"\bno paper\b", r"\bpaper\b"),
            ("note", r"\bno note\b", r"\bnote\b"),
        )
        for label, neg, positive in negations:
            if re.search(neg, prompt, re.I) and re.search(positive, action, re.I):
                _find(
                    errors,
                    "SHOT_FIELD_CONTRADICTION",
                    f"{where} 的提示词写了 no {label}，但 action 仍在写 {label}；结构化字段与提示词两套真源",
                    sid,
                )

        first = entry.get("firstFrame") or {}
        mode = str(first.get("mode") or "none")
        if mode not in ALLOWED_FRAME_MODES:
            _find(errors, "FRAME_MODE_INVALID", f"{where} 的 firstFrame.mode={mode!r} 非法", sid)
        if mode == "previous_last":
            idx = shots.index(shot)
            if idx == 0:
                _find(errors, "FRAME_CHAIN_NO_PREV", f"{where} 是第一镜，不能引用上一镜末帧", sid)
            else:
                prev = shots[idx - 1]
                prev_id = str(prev.get("id") or "?")
                first_asset_id = str(shot.get("firstFrameAssetId") or "")
                if not first_asset_id:
                    _find(errors, "FRAME_CHAIN_NO_ASSET", f"{where} 走首帧链但没有 firstFrameAssetId", sid)
                else:
                    frame_asset = assets.get(first_asset_id)
                    if frame_asset is None:
                        _find(errors, "FRAME_ASSET_MISSING", f"{where} 的首帧资产 {first_asset_id} 不存在", sid)
                    else:
                        parent = str((frame_asset.get("lineage") or {}).get("parentAssetId") or "")
                        prev_clip = str(prev.get("selectedClipAssetId") or "")
                        if parent != prev_clip:
                            _find(
                                errors,
                                "FRAME_CHAIN_SOURCE_MISMATCH",
                                f"{where} 的首帧父资产 {parent or '-'} 不是上一镜 {prev_id} 的成片 {prev_clip or '-'}",
                                sid,
                            )
                transition = entry.get("transitionIn") or {}
                ttype = str(transition.get("type") or "")
                if ttype != "match_cut":
                    _find(
                        errors,
                        "FRAME_CHAIN_WITHOUT_MATCH",
                        f"{where} 用上一镜末帧起手，但 transitionIn={ttype or '未声明'}；首帧链只适合 match cut / 同空间连续",
                        sid,
                    )
                if str(prev.get("sceneId")) != str(shot.get("sceneId")) and ttype != "match_cut":
                    _find(
                        errors,
                        "FRAME_CHAIN_SCENE_CHANGE",
                        f"{where} 与上一镜 {prev_id} 跨场景，却强制沿用上一镜末帧；模型只能把人物瞬移过去",
                        sid,
                    )
                prev_entry = bible_shots.get(str(prev.get("id")) or "") or {}
                prev_location = str(prev_entry.get("location") or "")
                location = str(entry.get("location") or "")
                if prev_location and location and prev_location != location and ttype != "match_cut":
                    _find(
                        errors,
                        "FRAME_CHAIN_LOCATION_CHANGE",
                        f"{where} 从「{prev_location}」切到「{location}」，却沿用上一镜末帧；场景实体缺失时这会被当成转场",
                        sid,
                    )
        elif mode == "explicit":
            if not shot.get("firstFrameAssetId"):
                _find(errors, "FRAME_EXPLICIT_MISSING", f"{where} 声明 explicit 首帧但没有资产", sid)
        elif mode == "none":
            if shot.get("firstFrameAssetId"):
                _find(
                    warnings,
                    "FRAME_UNEXPECTED",
                    f"{where} 声明 none 首帧，但项目里仍绑了 {shot.get('firstFrameAssetId')}",
                    sid,
                )

        transition = entry.get("transitionIn") or {}
        ttype = str(transition.get("type") or "")
        if ttype not in ALLOWED_TRANSITIONS:
            _find(errors, "TRANSITION_INVALID", f"{where} 的 transitionIn.type={ttype!r} 非法", sid)
        if not str(transition.get("reason") or "").strip():
            _find(warnings, "TRANSITION_NO_REASON", f"{where} 的转场没有叙事/视觉理由", sid)
        project_transition = shot.get("transitionIn") or {}
        if project_transition:
            project_type = str(project_transition.get("type") or "")
            if project_type and project_type != ttype:
                _find(
                    errors,
                    "TRANSITION_MISMATCH",
                    f"{where} 项目 transitionIn={project_type} 与 bible {ttype} 不一致",
                    sid,
                )

        audio = entry.get("audio") or {}
        for key in ("ambience", "dialogue", "music", "sfx"):
            if key not in audio:
                _find(warnings, "AUDIO_PLAN_INCOMPLETE", f"{where} 缺少 audio.{key}", sid)
        dialogue_text = str(shot.get("dialogue") or "")
        planned_dialogue = str(audio.get("dialogue") or "")
        if (
            dialogue_text.strip()
            and not re.search(r"no dialogue|lips closed|无对白|无台词", dialogue_text, re.I)
            and planned_dialogue.strip().lower() in ("", "none")
        ):
            _find(errors, "AUDIO_DIALOGUE_MISSING", f"{where} 有对白，但音频计划没有对白轨", sid)

    if bible is not None:
        for pid, prop in props.items():
            states = prop.get("states") or {}
            prompt_names = [str(x) for x in prop.get("promptNames") or [] if str(x).strip()]
            last_rank = -1
            custody = prop.get("custody") or {}
            owner_history: list[str] = []
            current_owner = ""
            last_holder = ""
            for shot in shots:
                sid = str(shot.get("id") or "?")
                entry = bible_shots.get(sid) or {}
                state = str((entry.get("props") or {}).get(pid) or states.get(sid) or "")
                owner = str(custody.get(sid) or "")
                if owner and owner != current_owner:
                    if current_owner and owner in owner_history and owner != current_owner:
                        _find(
                            errors,
                            "PROP_CUSTODY_REGRESSION",
                            f"道具 {pid} 在 {sid} 回到 {owner!r} 手里，但它此前已由 {last_holder or current_owner!r} 持有；没有归还/夺回的镜头",
                            sid,
                        )
                    if owner not in ("none", ""):
                        owner_history.append(owner)
                        last_holder = owner
                    current_owner = owner
                if not state:
                    _find(warnings, "PROP_STATE_MISSING", f"道具 {pid} 在 {sid} 没有状态", sid)
                    continue
                rank = _state_rank(state)
                if rank < last_rank and rank != 3:
                    _find(
                        errors,
                        "PROP_STATE_REGRESSION",
                        f"道具 {pid} 在 {sid} 从更高状态回退到 {state!r}；撕毁/交出后不能无解释复原",
                        sid,
                    )
                last_rank = max(last_rank, rank)
                prompt = _active_prompt(shot)
                if prompt and prompt_names and rank >= 4:
                    for sentence in re.split(r"(?<=[.!?])\s+", prompt):
                        if not any(re.search(re.escape(n), sentence, re.I) for n in prompt_names):
                            continue
                        if re.search(r"\bunsealed\b|\bintact\b|\bempty\b", sentence, re.I):
                            _find(
                                errors,
                                "PROMPT_PROP_STATE_CONTRADICTION",
                                f"道具 {pid} 在 {sid} 已是 {state!r}，同一句提示词却写 unsealed/intact/empty：{sentence.strip()[:90]!r}",
                                sid,
                            )
                            break

    workflow = project.get("workflow") or {}
    node_kinds = {
        str(n.get("kind"))
        for n in workflow.get("nodes") or []
        if isinstance(n, dict) and n.get("kind")
    }
    if not node_kinds:
        _find(errors, "WORKFLOW_EMPTY", "项目没有工作流节点")
    else:
        for kind in GATE_KINDS:
            if kind not in node_kinds:
                _find(
                    errors,
                    f"WORKFLOW_MISSING_{kind.upper()}",
                    f"工作流缺少 {kind} 闸；现在的节点只有 {sorted(node_kinds)}",
                )
    edge_keys = {
        (str(e.get("from")), str(e.get("to")))
        for e in workflow.get("edges") or []
        if isinstance(e, dict)
    }
    if node_kinds and not edge_keys:
        _find(errors, "WORKFLOW_NO_EDGES", "工作流节点没有边，无法证明阶段顺序")

    audio_assets = [a for a in assets.values() if str(a.get("kind") or "") == "audio"]
    if bible is not None and not audio_assets:
        _find(
            warnings,
            "AUDIO_NO_STEM",
            "项目没有任何 audio 资产；声音只存在于视频轨和 audioNote 文字里，无法单独替换/混音",
        )

    return {
        "projectId": project.get("id"),
        "shots": len(shots),
        "assets": len(assets),
        "errors": errors,
        "warnings": warnings,
        "status": "FAIL" if errors else ("PASS_WITH_WARNINGS" if warnings else "PASS"),
    }


def _fixtures() -> tuple[dict[str, Any], dict[str, Any]]:
    project = {
        "id": "st_selftest0001",
        "schemaVersion": 1,
        "continuity": {"characters": ["c1"], "props": ["p1"]},
        "scenes": [{"id": "s1"}],
        "shots": [
            {
                "id": "sh1",
                "sceneId": "s1",
                "action": "She seals the letter.",
                "dialogue": "no dialogue, lips closed",
                "selectedClipAssetId": "v1",
                "activePromptVersionId": "pv1",
                "promptVersions": [{"id": "pv1", "text": "Shen Yan, black bob, charcoal coat, sealed letter."}],
            },
            {
                "id": "sh2",
                "sceneId": "s1",
                "action": "She walks with the torn letter.",
                "dialogue": "no dialogue, lips closed",
                "selectedClipAssetId": "v2",
                "firstFrameAssetId": "f2",
                "activePromptVersionId": "pv2",
                "promptVersions": [{"id": "pv2", "text": "Shen Yan, black bob, charcoal coat, torn letter."}],
            },
            {
                "id": "sh3",
                "sceneId": "s1",
                "action": "She lets the pieces fall.",
                "dialogue": "no dialogue, lips closed",
                "selectedClipAssetId": "v3",
                "firstFrameAssetId": "f3",
                "activePromptVersionId": "pv3",
                "promptVersions": [{"id": "pv3", "text": "Shen Yan, black bob, charcoal coat, torn letter pieces."}],
            },
        ],
        "assets": [
            {"id": "v1", "kind": "video", "durationSec": 10.0, "role": "shot"},
            {"id": "v2", "kind": "video", "durationSec": 10.0, "role": "shot"},
            {"id": "v3", "kind": "video", "durationSec": 10.0, "role": "shot"},
            {
                "id": "f2",
                "kind": "image",
                "role": "frame",
                "lineage": {"parentAssetId": "v1"},
            },
            {
                "id": "f3",
                "kind": "image",
                "role": "frame",
                "lineage": {"parentAssetId": "v2"},
            },
            {"id": "ref", "kind": "image", "role": "reference"},
            {"id": "a1", "kind": "audio", "role": "stem"},
        ],
        "workflow": {
            "nodes": [
                {"kind": "continuity"},
                {"kind": "sound"},
                {"kind": "review"},
                {"kind": "generate"},
                {"kind": "asset"},
            ],
            "edges": [
                {"from": "continuity", "to": "generate"},
                {"from": "sound", "to": "generate"},
                {"from": "generate", "to": "review"},
            ],
        },
    }
    bible = {
        "projectId": "st_selftest0001",
        "characters": [
            {
                "id": "c1",
                "name": "Shen Yan",
                "identityAnchors": ["Shen Yan", "black bob", "charcoal coat"],
                "referenceAssetIds": ["ref"],
            }
        ],
        "props": [
            {
                "id": "p1",
                "name": "letter",
                "referenceAssetIds": ["ref"],
                "promptNames": ["letter"],
                "states": {"sh1": "sealed", "sh2": "torn", "sh3": "torn"},
                "custody": {"sh1": "c1", "sh2": "c1", "sh3": "c1"},
            }
        ],
        "shots": {
            "sh1": {
                "characters": ["c1"],
                "location": "radio station",
                "props": {"p1": "sealed"},
                "transitionIn": {"type": "cut", "reason": "enter scene"},
                "firstFrame": {"mode": "none"},
                "audio": {"ambience": "rain", "dialogue": "none", "music": "none", "sfx": ["paper"]},
            },
            "sh2": {
                "characters": ["c1"],
                "location": "radio station corridor",
                "props": {"p1": "torn"},
                "transitionIn": {"type": "match_cut", "reason": "same letter in hand"},
                "firstFrame": {"mode": "previous_last"},
                "audio": {"ambience": "rain", "dialogue": "none", "music": "none", "sfx": ["paper"]},
            },
            "sh3": {
                "characters": ["c1"],
                "location": "radio station corridor",
                "props": {"p1": "torn"},
                "transitionIn": {"type": "match_cut", "reason": "same hand, same pieces"},
                "firstFrame": {"mode": "previous_last"},
                "audio": {"ambience": "rain", "dialogue": "none", "music": "none", "sfx": ["paper"]},
            },
        },
    }
    return project, bible


def _self_test() -> int:
    project, bible = _fixtures()
    good = audit_project(project, bible)
    print(f"[SELFTEST] good status={good['status']} errors={len(good['errors'])} warnings={len(good['warnings'])}")
    if good["errors"]:
        for item in good["errors"]:
            print("  GOOD_UNEXPECTED", item)
        return 1

    bad_project = json.loads(json.dumps(project))
    bad_bible = json.loads(json.dumps(bible))
    bad_project["shots"][1]["sceneId"] = "s2"
    bad_project["scenes"].append({"id": "s2"})
    bad_bible["shots"]["sh2"]["transitionIn"]["type"] = "cut"
    bad_bible["shots"]["sh1"]["props"]["p1"] = "torn"
    bad_bible["shots"]["sh2"]["props"]["p1"] = "sealed"
    bad_bible["props"][0]["custody"] = {"sh1": "c1", "sh2": "other", "sh3": "c1"}
    bad_bible["shots"]["sh2"]["audio"].pop("dialogue")
    bad_project["shots"][1]["action"] = "She reads a small note."
    bad_project["shots"][1]["promptVersions"][0]["text"] += " no note, no paper."
    bad_bible["shots"]["sh2"]["characters"] = ["c1"]
    bad_project["workflow"]["nodes"] = [n for n in bad_project["workflow"]["nodes"] if n["kind"] != "review"]
    for asset in bad_project["assets"]:
        if asset.get("id") == "f2":
            asset["lineage"]["parentAssetId"] = "vX"
    bad = audit_project(bad_project, bad_bible)
    codes = {item["code"] for item in bad["errors"]}
    expected = {
        "FRAME_CHAIN_WITHOUT_MATCH",
        "FRAME_CHAIN_SCENE_CHANGE",
        "FRAME_CHAIN_LOCATION_CHANGE",
        "FRAME_CHAIN_SOURCE_MISMATCH",
        "PROP_CUSTODY_REGRESSION",
        "PROP_STATE_REGRESSION",
        "SHOT_FIELD_CONTRADICTION",
        "WORKFLOW_MISSING_REVIEW",
    }
    missing = expected - codes
    print(f"[SELFTEST] bad status={bad['status']} errors={len(bad['errors'])} codes={sorted(codes)}")
    if missing:
        print(f"[SELFTEST] FAIL missing={sorted(missing)}")
        return 1
    print("[SELFTEST] PASS: good fixture clean, bad fixture caught every seeded defect")
    return 0


def _latest_project() -> Path:
    root = Path.home() / ".marguerite" / "studio" / "projects"
    candidates = sorted(root.glob("st_*.json"), key=lambda p: p.stat().st_mtime, reverse=True)
    if not candidates:
        raise FileNotFoundError(f"没有找到制片项目：{root}")
    return candidates[0]


def _load(path: Path) -> dict[str, Any]:
    data = json.loads(path.read_text(encoding="utf-8-sig"))
    if not isinstance(data, dict):
        raise ValueError(f"{path} 不是 JSON 对象")
    return data


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="胶片连续性预检（人物/道具/转场/声音/工作流）")
    parser.add_argument("--project", help="制片台项目 JSON；默认取最近修改的 st_*.json")
    parser.add_argument("--bible", help="连续性 bible JSON（人物/道具/逐镜期望）")
    parser.add_argument("--json", action="store_true", help="输出 JSON")
    parser.add_argument("--strict", action="store_true", help="把 warning 也当 error")
    parser.add_argument("--self-test", action="store_true", help="跑内置正反例")
    parser.add_argument("--limit", type=int, default=80, help="文本模式最多打印多少条")
    args = parser.parse_args(argv)

    if args.self_test:
        return _self_test()

    try:
        project_path = Path(args.project).expanduser() if args.project else _latest_project()
        project = _load(project_path)
        bible = _load(Path(args.bible).expanduser()) if args.bible else None
    except (OSError, ValueError, json.JSONDecodeError) as exc:
        print(f"无法读取输入：{type(exc).__name__}: {exc}", file=sys.stderr)
        return 2

    result = audit_project(project, bible)
    if args.strict:
        result["errors"].extend(result["warnings"])
        result["warnings"] = []
        result["status"] = "FAIL" if result["errors"] else "PASS"
    result["projectPath"] = str(project_path)
    result["biblePath"] = str(Path(args.bible).expanduser()) if args.bible else None

    if args.json:
        print(json.dumps(result, ensure_ascii=False, indent=2))
    else:
        print(
            f"{result['status']} project={result.get('projectId')} "
            f"shots={result['shots']} assets={result['assets']} "
            f"errors={len(result['errors'])} warnings={len(result['warnings'])}"
        )
        shown = 0
        for group, label in ((result["errors"], "ERROR"), (result["warnings"], "WARN")):
            for item in group:
                if shown >= args.limit:
                    print(f"  … 其余 {len(result['errors']) + len(result['warnings']) - shown} 条省略")
                    break
                shot = f" {item['shot']}" if item.get("shot") else ""
                print(f"  [{label}] {item['code']}{shot} :: {item['message']}")
                shown += 1
    return 1 if result["errors"] else 0


if __name__ == "__main__":
    sys.exit(main())