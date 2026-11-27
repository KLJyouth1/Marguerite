"""制片台后端（`/api/studio/*`）：剧本 / 场次 / 镜头 / 资产 / 版本 / 生成任务。

# 为什么在侧车而不是 Rust 网关

Rust 网关对未显式实现的 `/api/*` 会原样转给本侧车（`core/src/gateway/sidecar_proxy.rs`）。
制片台是**新面**，放这里可以不动 `core/**`（多会话热区、整包编译），
又能被工作台同源调用 —— 不是绕过工作台的裸脚本：所有写操作都经
`/api/studio/*`，产物与血缘落在同一份项目文件里。

# 诚实边界（必须体现在接口返回里，不能只在注释里）

- 生成侧真实规格由 provider 声明：16:9 / 1280x720 / 单条约 10s；
  `duration` 与 `aspect_ratio` 只是**建议值**，上游平台可能改写，
  接口用 `advisory: true` 标出来，前端照实显示；
- 周配额只从 provider 的 `/admin/status` 读取；读不到就返回 `null` +
  `quotaError`，**绝不填一个看起来合理的数字**；
- 任务失败保留 `attempts` 与错误码，重试是**新 attempt**，不覆盖历史；
- 进程重启后内存里的任务丢失，路由注册前把落盘的 `queued`/`running` 任务标成
  `interrupted`，不假装还在跑。

# 数据布局（`~/.marguerite/studio/`）

    projects/<projectId>.json                 项目唯一真源（含 revision 乐观锁）
    projects/<projectId>/assets/<assetId>.<ext>

产物字节存项目目录下，`asset.relPath` 是相对路径，读取时做安全拼接。
"""

from __future__ import annotations

import asyncio
import copy
import hashlib
import json
import logging
import os
import re
import shutil
import subprocess
import time
import uuid
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Callable, Iterable

import httpx
from starlette.applications import Starlette
from starlette.requests import Request
from starlette.responses import FileResponse, JSONResponse
from starlette.routing import Route

from opensquilla.gateway.config import GatewayConfig
from opensquilla.gateway.origin_guard import (
    forbidden_origin_response,
    request_origin_allowed,
)

SCHEMA_VERSION = 1
logger = logging.getLogger(__name__)
#: 生成侧声明的交付规格。`advisory` 字段告诉前端「这个值上游可能不认」。
VIDEO_LIMITS = {
    "aspectRatio": "16:9",
    "nativeSize": "1280x720",
    "clipSeconds": 10,
    "durationAdvisory": True,
    "aspectAdvisory": True,
    "note": (
        "上游平台按 16:9 / 1280x720 出片，单条约 10 秒；"
        "duration 与 aspect_ratio 只是请求建议，可能被平台改写。"
    ),
}

#: `StageParams` 的数值域。越界直接 400，不静默夹取（夹取会让界面显示与实际不符）。
STAGE_RANGES: dict[str, tuple[float, float]] = {
    "cameraHeightM": (0.3, 3.5),
    "cameraDistanceM": (0.2, 12.0),
    "cameraPitchDeg": (-45.0, 45.0),
    "cameraYawDeg": (-180.0, 180.0),
    "moveIntensity": (0.0, 1.0),
    "focalLengthMm": (14.0, 200.0),
    "apertureF": (1.4, 16.0),
    "fillStops": (0.0, 4.0),
    "keyAzimuthDeg": (-180.0, 180.0),
    "keyElevationDeg": (0.0, 90.0),
    "keyColorK": (2000.0, 10000.0),
    "durationSec": (1.0, 30.0),
    "fps": (1.0, 60.0),
    "shutterDeg": (45.0, 360.0),
}

_CAMERA_MOVES = {"static", "push_in", "pull_out", "pan", "tilt", "orbit", "handheld"}
_DOF = {"deep", "medium", "shallow"}
_FACING = {"away", "three_quarter", "toward"}
_FOCUS = {"eyes", "hands", "background", "object"}
_HARDNESS = {"soft", "medium", "hard"}
_POSITIONS = {"left_third", "center", "right_third"}

#: 资产在连续性契约中的角色。缺省 = 未声明（旧资产），校验只针对显式声明的项。
ASSET_ROLES = {
    "character",
    "prop",
    "location",
    "wardrobe",
    "reference",
    "frame",
    "clip",
    "audio",
}
#: 项目连续性状态：`legacy` = 没有契约；`declared` = 已声明契约。
CONTINUITY_STATUSES = {"legacy", "declared"}
#: 镜头进入时的转场类型。`match_cut` 才允许沿用上一镜末帧。
TRANSITION_TYPES = {"cut", "match_cut", "dissolve", "fade", "wipe", "none"}
#: 首帧来源策略：无首帧 / 显式指定 / 沿用上一镜末帧。
FIRST_FRAME_MODES = {"none", "explicit", "previous_last"}
#: 声音计划四轨；没有的轨显式写 `none`，不靠留空猜。
AUDIO_PLAN_KEYS = {"ambience", "dialogue", "music", "sfx"}
AUDIO_STEM_STATUSES = {"planned", "ready"}

#: 角色/道具/地点参考资产只接受视觉资产；clip/audio 必须与角色语义一致。
_ROLE_KINDS = {
    "character": {"image", "video"},
    "prop": {"image", "video"},
    "location": {"image", "video"},
    "wardrobe": {"image", "video"},
    "reference": {"image", "video", "audio"},
    "frame": {"image"},
    "clip": {"video"},
    "audio": {"audio"},
}
#: 道具终态：一旦出现，后续镜头不能再回到「完好/在手里」的非终态。
_TERMINAL_PROP_STATES = {"torn", "empty", "destroyed", "lost", "torn_apart"}
_NONTERMINAL_PROP_STATES = {"sealed", "intact", "whole", "handed_off", "carried"}


def _continuity_status(project: dict[str, Any]) -> str:
    """从项目内容派生连续性状态；不信任调用方直接写一个「已完成」。"""
    continuity = project.get("continuity")
    if isinstance(continuity, dict):
        for key in ("characters", "props", "locations"):
            value = continuity.get(key)
            if isinstance(value, list) and value:
                return "declared"
    # 规格导入的 identityPolicy / bible 也是连续性契约的来源；没有连续性块
    # 不代表旧项目一定没有人物锁定，不能把这类项目误标成 legacy。
    spec = project.get("spec")
    if isinstance(spec, dict):
        bible = spec.get("bible")
        if spec.get("identityPolicy") or (
            isinstance(bible, dict) and bible.get("characters")
        ):
            return "declared"
    return "legacy"


# --------------------------------------------------------------------------- #
# 存储
# --------------------------------------------------------------------------- #
class StudioConflict(Exception):
    """`revision` 不匹配：别人已经改过这份项目。"""


def default_stage_fields() -> dict[str, Any]:
    """`StageParams` 的默认值（键名与前端 `webui/src/studio/model.ts` 保持一致）。"""
    return {
        "cameraHeightM": 1.5,
        "cameraDistanceM": 2.2,
        "cameraPitchDeg": 0.0,
        "cameraYawDeg": 0.0,
        "cameraMove": "static",
        "moveIntensity": 0.4,
        "focalLengthMm": 50.0,
        "apertureF": 2.8,
        "dof": "medium",
        "focusTarget": "eyes",
        "keyAzimuthDeg": -40.0,
        "keyElevationDeg": 25.0,
        "keyHardness": "soft",
        "keyColorK": 4300.0,
        "fillStops": 1.5,
        "practicalLights": [],
        "atmosphere": "",
        "blocking": [],
        "aspectRatio": "16:9",
        "fps": 24.0,
        "durationSec": 10.0,
        "shutterDeg": 180.0,
        "colorGrade": "",
        "negative": "",
    }


class StudioValidationError(Exception):
    """入参不合法（字段级错误一起回给前端）。"""

    def __init__(self, errors: list[str]):
        super().__init__("; ".join(errors))
        self.errors = errors


def _now_iso() -> str:
    return time.strftime("%Y-%m-%dT%H:%M:%S%z")


def _now_ts() -> int:
    return int(time.time())


def _new_id(prefix: str) -> str:
    return f"{prefix}_{uuid.uuid4().hex[:10]}"


def _atomic_write_json(path: Path, payload: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(path.suffix + ".tmp")
    tmp.write_text(json.dumps(payload, ensure_ascii=False, indent=2), encoding="utf-8")
    os.replace(tmp, path)


def _truncate(text: str, n: int = 600) -> str:
    text = str(text or "")
    return text if len(text) <= n else text[:n] + "…"


class StudioStore:
    """项目文件读写。所有写操作都是「读-改-原子替换」。"""

    def __init__(self, root: Path | None = None):
        self.root = Path(root) if root is not None else studio_root()
        self.projects = self.root / "projects"
        self.projects.mkdir(parents=True, exist_ok=True)
        self._locks: dict[str, asyncio.Lock] = {}

    # -- 路径 ---------------------------------------------------------------
    def project_path(self, project_id: str) -> Path:
        if not re.fullmatch(r"st_[0-9a-f]{6,32}", project_id or ""):
            raise StudioValidationError(["projectId 非法"])
        return self.projects / f"{project_id}.json"

    def assets_dir(self, project_id: str) -> Path:
        return self.projects / project_id / "assets"

    def asset_path(self, project_id: str, asset: dict[str, Any]) -> Path:
        """把资产记录解析到本项目 assets 内；不接受绝对路径或越界链接。"""
        self.project_path(project_id)  # 复用现有 projectId 校验语义
        rel_path = asset.get("relPath")
        if not isinstance(rel_path, str) or not rel_path:
            raise StudioValidationError(["资产路径非法"])
        try:
            root = self.assets_dir(project_id).resolve()
            target = (self.projects / rel_path).resolve()
        except (OSError, RuntimeError, ValueError):
            raise StudioValidationError(["资产路径非法"]) from None
        if target == root or root not in target.parents:
            raise StudioValidationError(["资产路径非法"])
        return target

    def lock(self, project_id: str) -> asyncio.Lock:
        return self._locks.setdefault(project_id, asyncio.Lock())

    # -- 读 -----------------------------------------------------------------
    def list_projects(self) -> list[dict[str, Any]]:
        out: list[dict[str, Any]] = []
        for path in sorted(self.projects.glob("st_*.json")):
            try:
                data = json.loads(path.read_text(encoding="utf-8"))
                if not isinstance(data, dict):
                    raise StudioValidationError(["project must be a JSON object"])
            except Exception as exc:  # noqa: BLE001 — 坏文件不该拖垮列表
                # 跳过但留痕：否则项目只是从列表里消失，用户无从知道是哪一个文件坏了。
                logger.warning("studio 项目文件读取失败，已跳过 %s: %s", path, exc)
                continue
            out.append(
                {
                    "id": data.get("id"),
                    "title": data.get("title") or "",
                    "revision": data.get("revision") or 0,
                    "updatedAt": data.get("updatedAt") or "",
                    "scenes": len(data.get("scenes") or []),
                    "shots": len(data.get("shots") or []),
                    "assets": len(data.get("assets") or []),
                    "continuityStatus": data.get("continuityStatus") or _continuity_status(data),
                }
            )
        out.sort(key=lambda p: p.get("updatedAt") or "", reverse=True)
        return out

    def load(self, project_id: str) -> dict[str, Any]:
        path = self.project_path(project_id)
        if not path.is_file():
            raise FileNotFoundError(project_id)
        data = json.loads(path.read_text(encoding="utf-8"))
        if not isinstance(data, dict):
            raise StudioValidationError(["project must be a JSON object"])
        # 旧项目没有这个字段：读取时就按内容派生，不靠前端猜。
        if not data.get("continuityStatus"):
            data["continuityStatus"] = _continuity_status(data)
        return data

    def save(self, project: dict[str, Any]) -> dict[str, Any]:
        project = dict(project)
        project["updatedAt"] = _now_iso()
        # 状态由契约内容派生，不接受调用方自称「已完成」。
        project["continuityStatus"] = _continuity_status(project)
        _atomic_write_json(self.project_path(str(project["id"])), project)
        return project

    # -- 写 -----------------------------------------------------------------
    def create(self, title: str, brief: dict[str, Any] | None = None) -> dict[str, Any]:
        ts = _now_iso()
        project = {
            "schemaVersion": SCHEMA_VERSION,
            "id": _new_id("st"),
            "title": (title or "未命名制片项目").strip()[:120],
            "revision": 1,
            "createdAt": ts,
            "updatedAt": ts,
            "brief": {
                "logline": "",
                "genre": "",
                "style": "",
                "aspectRatio": "16:9",
                "language": "en",
                **(brief or {}),
            },
            "scenes": [],
            "shots": [],
            "assets": [],
            "jobs": [],
            "canvas": {"nodes": [], "viewport": {"x": 0.0, "y": 0.0, "zoom": 1.0}},
            "workflow": {"nodes": [], "edges": []},
            "continuityStatus": "legacy",
        }
        self.assets_dir(str(project["id"])).mkdir(parents=True, exist_ok=True)
        return self.save(project)


# --------------------------------------------------------------------------- #
# 校验
# --------------------------------------------------------------------------- #
def _validate_stage(stage: dict[str, Any], errors: list[str], where: str) -> None:
    if not isinstance(stage, dict):
        errors.append(f"{where}: stage 必须是对象")
        return
    for key, (lo, hi) in STAGE_RANGES.items():
        if key not in stage:
            continue
        value = stage[key]
        if not isinstance(value, (int, float)) or isinstance(value, bool):
            errors.append(f"{where}.{key}: 必须是数字")
            continue
        if value < lo or value > hi:
            errors.append(f"{where}.{key}: {value} 超出 [{lo}, {hi}]")
    checks = (
        ("cameraMove", _CAMERA_MOVES),
        ("dof", _DOF),
        ("focusTarget", _FOCUS),
        ("keyHardness", _HARDNESS),
    )
    for key, allowed in checks:
        value = stage.get(key)
        if value is not None and value not in allowed:
            errors.append(f"{where}.{key}: 只能是 {sorted(allowed)}")
    blocking = stage.get("blocking")
    if blocking is not None:
        if not isinstance(blocking, list):
            errors.append(f"{where}.blocking: 必须是数组")
        else:
            for i, item in enumerate(blocking):
                if not isinstance(item, dict):
                    errors.append(f"{where}.blocking[{i}]: 必须是对象")
                    continue
                if item.get("position") not in _POSITIONS:
                    errors.append(f"{where}.blocking[{i}].position: 只能是 {sorted(_POSITIONS)}")
                if item.get("facing") not in _FACING:
                    errors.append(f"{where}.blocking[{i}].facing: 只能是 {sorted(_FACING)}")


def _validate_reference_assets(
    item: dict[str, Any],
    where: str,
    assets_by_id: dict[str, dict[str, Any]],
    errors: list[str],
) -> None:
    refs = item.get("referenceAssetIds")
    if refs is None:
        return
    if not isinstance(refs, list):
        errors.append(f"{where}.referenceAssetIds 必须是数组")
        return
    for j, ref in enumerate(refs):
        if not isinstance(ref, str) or not ref.strip():
            errors.append(f"{where}.referenceAssetIds[{j}] 必须是非空资产 id")
            continue
        asset = assets_by_id.get(ref)
        if asset is None:
            errors.append(f"{where}.referenceAssetIds[{j}] 指向不存在的资产：{ref}")
            continue
        if str(asset.get("kind") or "") not in {"image", "video"}:
            errors.append(f"{where}.referenceAssetIds[{j}] 只接受图片或视频参考资产")


def _validate_prop_timeline(
    prop: dict[str, Any],
    where: str,
    shot_order: dict[str, int],
    character_ids: set[str],
    errors: list[str],
) -> None:
    states = prop.get("states")
    if states is not None:
        if not isinstance(states, list):
            errors.append(f"{where}.states 必须是数组")
        else:
            by_shot: dict[str, tuple[int, str]] = {}
            for j, entry in enumerate(states):
                at = f"{where}.states[{j}]"
                if not isinstance(entry, dict):
                    errors.append(f"{at} 必须是对象")
                    continue
                shot_id = entry.get("shotId")
                if not isinstance(shot_id, str) or shot_id not in shot_order:
                    errors.append(f"{at}.shotId 指向不存在的镜头")
                    continue
                state = entry.get("state")
                if not isinstance(state, str) or not state.strip():
                    errors.append(f"{at}.state 必须是非空字符串")
                    continue
                if shot_id in by_shot:
                    errors.append(f"{at}.shotId 重复声明道具状态")
                    continue
                by_shot[shot_id] = (shot_order[shot_id], state.strip().lower())
            terminal_seen = False
            for shot_id, (_, state) in sorted(by_shot.items(), key=lambda item: item[1][0]):
                if state in _TERMINAL_PROP_STATES:
                    terminal_seen = True
                elif state in _NONTERMINAL_PROP_STATES and terminal_seen:
                    errors.append(
                        f"{where}.states: {shot_id} 在终态之后回到 {state}，"
                        "道具状态不能倒退"
                    )

    custody = prop.get("custody")
    if custody is not None:
        if not isinstance(custody, list):
            errors.append(f"{where}.custody 必须是数组")
        else:
            for j, entry in enumerate(custody):
                at = f"{where}.custody[{j}]"
                if not isinstance(entry, dict):
                    errors.append(f"{at} 必须是对象")
                    continue
                shot_id = entry.get("shotId")
                if not isinstance(shot_id, str) or shot_id not in shot_order:
                    errors.append(f"{at}.shotId 指向不存在的镜头")
                holder = entry.get("holder")
                if not isinstance(holder, str) or not holder.strip():
                    errors.append(f"{at}.holder 必须是非空字符串")
                elif holder not in {"none", "water"} and holder not in character_ids:
                    errors.append(f"{at}.holder 指向不存在的人物：{holder}")


def _validate_continuity(
    payload: dict[str, Any],
    assets_by_id: dict[str, dict[str, Any]],
    shot_order: dict[str, int],
    errors: list[str],
) -> dict[str, set[str]]:
    ids: dict[str, set[str]] = {
        "characters": set(),
        "props": set(),
        "locations": set(),
        "all": set(),
    }
    continuity = payload.get("continuity")
    if continuity is None:
        return ids
    if not isinstance(continuity, dict):
        errors.append("continuity 必须是对象")
        return ids
    version = continuity.get("version")
    if version is not None and version != 1:
        errors.append("continuity.version 必须是 1")

    def collect(key: str) -> list[tuple[int, dict[str, Any]]]:
        items = continuity.get(key)
        if items is None:
            return []
        if not isinstance(items, list):
            errors.append(f"continuity.{key} 必须是数组")
            return []
        valid: list[tuple[int, dict[str, Any]]] = []
        for i, item in enumerate(items):
            where = f"continuity.{key}[{i}]"
            if not isinstance(item, dict):
                errors.append(f"{where} 必须是对象")
                continue
            entity_id = item.get("id")
            if not isinstance(entity_id, str) or not entity_id.strip():
                errors.append(f"{where}.id 必须是非空字符串")
            elif entity_id in ids["all"]:
                errors.append(f"{where}.id 重复：{entity_id}")
            else:
                ids["all"].add(entity_id)
                ids[key].add(entity_id)
            _validate_reference_assets(item, where, assets_by_id, errors)
            valid.append((i, item))
        return valid

    # 人物先收集：道具 custody 的 holder 需要引用人物 id。
    collect("characters")
    collect("locations")
    for i, prop in collect("props"):
        _validate_prop_timeline(
            prop,
            f"continuity.props[{i}]",
            shot_order,
            ids["characters"],
            errors,
        )
    return ids


def _validate_asset_continuity(
    assets: list[dict[str, Any]],
    continuity_ids: dict[str, set[str]],
    errors: list[str],
) -> None:
    for i, asset in enumerate(assets):
        where = f"assets[{i}]"
        role = asset.get("role")
        if role is not None:
            if role not in ASSET_ROLES:
                errors.append(f"{where}.role: 只能是 {sorted(ASSET_ROLES)}")
            else:
                expected = _ROLE_KINDS.get(role, set())
                kind = str(asset.get("kind") or "")
                if expected and kind not in expected:
                    errors.append(
                        f"{where}.role={role} 与 kind={kind} 不匹配，"
                        f"只接受 {sorted(expected)}"
                    )
        subject = asset.get("subjectId")
        if subject is not None:
            if not isinstance(subject, str) or not subject.strip():
                errors.append(f"{where}.subjectId 必须是非空字符串")
            elif subject not in continuity_ids["all"]:
                errors.append(f"{where}.subjectId 指向连续性契约中不存在的实体：{subject}")
        continuity_id = asset.get("continuityId")
        if continuity_id is not None:
            if not isinstance(continuity_id, str) or not continuity_id.strip():
                errors.append(f"{where}.continuityId 必须是非空字符串")
            elif continuity_id not in continuity_ids["all"]:
                errors.append(f"{where}.continuityId 指向不存在的实体：{continuity_id}")
        if role in {"character", "prop", "location", "wardrobe"} and not subject:
            errors.append(f"{where}.subjectId: role={role} 必须指向连续性实体")


def _validate_shot_continuity(
    shots: list[dict[str, Any]],
    continuity_ids: dict[str, set[str]],
    shot_order: dict[str, int],
    errors: list[str],
) -> None:
    for i, shot in enumerate(shots):
        where = f"shots[{i}]"
        location = shot.get("locationId")
        if location is not None:
            if not isinstance(location, str) or not location.strip():
                errors.append(f"{where}.locationId 必须是非空字符串")
            elif location not in continuity_ids["locations"]:
                errors.append(f"{where}.locationId 指向不存在的地点：{location}")

        transition = shot.get("transitionIn")
        transition_type: str | None = None
        if transition is not None:
            if not isinstance(transition, dict):
                errors.append(f"{where}.transitionIn 必须是对象")
            else:
                transition_type = transition.get("type")
                if transition_type not in TRANSITION_TYPES:
                    errors.append(f"{where}.transitionIn.type: 只能是 {sorted(TRANSITION_TYPES)}")
                from_id = transition.get("fromShotId")
                if from_id is not None and (
                    not isinstance(from_id, str) or from_id not in shot_order
                ):
                    errors.append(f"{where}.transitionIn.fromShotId 指向不存在的镜头")
                if transition_type == "match_cut":
                    if i == 0:
                        errors.append(f"{where}.transitionIn: 首镜不能是 match_cut")
                    else:
                        prev_location = shots[i - 1].get("locationId")
                        if location and prev_location and location != prev_location:
                            errors.append(
                                f"{where}.transitionIn=match_cut 但跨地点："
                                f"{prev_location} -> {location}"
                            )

        first_frame_mode = shot.get("firstFrameMode")
        if first_frame_mode is not None:
            if first_frame_mode not in FIRST_FRAME_MODES:
                errors.append(f"{where}.firstFrameMode: 只能是 {sorted(FIRST_FRAME_MODES)}")
            elif first_frame_mode == "explicit" and not shot.get("firstFrameAssetId"):
                errors.append(f"{where}.firstFrameMode=explicit 但未给 firstFrameAssetId")
            elif first_frame_mode == "none" and shot.get("firstFrameAssetId"):
                errors.append(
                    f"{where}.firstFrameMode=none 但仍有 firstFrameAssetId；先清除首帧"
                )
            elif first_frame_mode == "previous_last":
                if i == 0:
                    errors.append(f"{where}.firstFrameMode=previous_last 需要上一镜")
                else:
                    if not shot.get("firstFrameAssetId"):
                        errors.append(
                            f"{where}.firstFrameMode=previous_last 需要先抽上一镜末帧并落成资产"
                        )
                    if transition_type != "match_cut":
                        errors.append(
                            f"{where}.firstFrameMode=previous_last 只允许配 match_cut"
                        )
                    prev_location = shots[i - 1].get("locationId")
                    if location and prev_location and location != prev_location:
                        errors.append(
                            f"{where}.firstFrameMode=previous_last 但跨地点："
                            f"{prev_location} -> {location}"
                        )

        for key, label in (("characters", "人物"), ("props", "道具")):
            values = shot.get(key)
            if values is None:
                continue
            if not isinstance(values, list):
                errors.append(f"{where}.{key} 必须是数组")
                continue
            for j, value in enumerate(values):
                if not isinstance(value, str) or not value.strip():
                    errors.append(f"{where}.{key}[{j}] 必须是非空字符串")
                elif value not in continuity_ids[key]:
                    errors.append(f"{where}.{key}[{j}] 指向不存在的{label}：{value}")

        audio_plan = shot.get("audioPlan")
        if audio_plan is not None:
            if not isinstance(audio_plan, dict):
                errors.append(f"{where}.audioPlan 必须是对象")
            else:
                unknown = sorted(set(audio_plan) - AUDIO_PLAN_KEYS)
                if unknown:
                    errors.append(f"{where}.audioPlan 含未知轨：{unknown}")
                for key, value in audio_plan.items():
                    if value is None:
                        errors.append(f"{where}.audioPlan.{key} 不能是 null；没有就写 none")
                    elif isinstance(value, str) and not value.strip():
                        errors.append(f"{where}.audioPlan.{key} 不能为空字符串；没有就写 none")
                    elif not isinstance(value, (str, list, dict)):
                        errors.append(f"{where}.audioPlan.{key} 必须是字符串、数组或对象")
                    elif isinstance(value, dict) and "stemId" in value:
                        stem_id = value.get("stemId")
                        if not isinstance(stem_id, str) or not stem_id.strip():
                            errors.append(f"{where}.audioPlan.{key}.stemId 必须是非空字符串")
                        elif stem_id not in {
                            str(stem.get("id"))
                            for stem in (shot.get("audioStems") or [])
                            if isinstance(stem, dict)
                        }:
                            errors.append(
                                f"{where}.audioPlan.{key}.stemId 指向不存在的 stem：{stem_id}"
                            )


def _validate_audio_stems(
    shots: list[dict[str, Any]],
    assets_by_id: dict[str, dict[str, Any]],
    errors: list[str],
    *,
    require_stems: bool,
) -> None:
    """声音 stem 是独立音轨资产；计划可先落，成品必须有真实音频资产。"""
    seen: set[str] = set()
    for i, shot in enumerate(shots):
        where = f"shots[{i}]"
        stems = shot.get("audioStems")
        if stems is None:
            stems = []
        if not isinstance(stems, list):
            errors.append(f"{where}.audioStems 必须是数组")
            continue
        for j, stem in enumerate(stems):
            at = f"{where}.audioStems[{j}]"
            if not isinstance(stem, dict):
                errors.append(f"{at} 必须是对象")
                continue
            stem_id = stem.get("id")
            if not isinstance(stem_id, str) or not stem_id.strip():
                errors.append(f"{at}.id 必须是非空字符串")
            elif stem_id in seen:
                errors.append(f"{at}.id 重复：{stem_id}")
            else:
                seen.add(stem_id)
            track = stem.get("track")
            if track not in AUDIO_PLAN_KEYS:
                errors.append(f"{at}.track: 只能是 {sorted(AUDIO_PLAN_KEYS)}")
            status = stem.get("status")
            if status not in AUDIO_STEM_STATUSES:
                errors.append(f"{at}.status: 只能是 {sorted(AUDIO_STEM_STATUSES)}")
            asset_id = stem.get("assetId")
            if asset_id is not None:
                if not isinstance(asset_id, str) or not asset_id.strip():
                    errors.append(f"{at}.assetId 必须是非空字符串")
                    continue
                asset = assets_by_id.get(asset_id)
                if asset is None:
                    errors.append(f"{at}.assetId 指向不存在的资产：{asset_id}")
                else:
                    if str(asset.get("kind")) != "audio":
                        errors.append(f"{at}.assetId 必须是音频资产")
                    if str(asset.get("role") or "") != "audio":
                        errors.append(f"{at}.assetId 必须声明 role=audio")
                if status == "planned":
                    errors.append(f"{at}: status=planned 不应绑成品资产；先改 ready")
            elif status == "ready":
                errors.append(f"{at}: status=ready 必须给 assetId")

        audio_plan = shot.get("audioPlan") if isinstance(shot.get("audioPlan"), dict) else {}
        if not require_stems:
            continue
        stem_tracks = {
            str(stem.get("track")) for stem in stems if isinstance(stem, dict)
        }
        for track, value in audio_plan.items():
            if value != "none" and track not in stem_tracks:
                errors.append(
                    f"{where}.audioPlan.{track}: 非 none 计划必须有一个 audioStems 音轨"
                )


def _validate_declared_completeness(
    payload: dict[str, Any],
    errors: list[str],
) -> None:
    """声明了 continuity 的项目必须覆盖全片，而不是只做一个三镜样例。

    旧项目没有 continuity 块时直接跳过；这里只约束已声明契约的项目。
    """
    continuity = payload.get("continuity")
    if not isinstance(continuity, dict):
        return
    for key, label in (("characters", "人物"), ("locations", "地点")):
        items = continuity.get(key)
        if not isinstance(items, list) or not items:
            errors.append(f"continuity.{key}: 已声明契约必须至少包含一个{label}")
    for key, label in (("characters", "人物"), ("props", "道具"), ("locations", "地点")):
        items = continuity.get(key)
        if not isinstance(items, list):
            continue
        for i, item in enumerate(items):
            if not isinstance(item, dict):
                continue
            refs = item.get("referenceAssetIds")
            if not isinstance(refs, list) or not refs:
                errors.append(
                    f"continuity.{key}[{i}].referenceAssetIds: 已声明契约必须给{label}参考资产"
                )

    shots = payload.get("shots")
    if not isinstance(shots, list):
        return
    for i, shot in enumerate(shots):
        where = f"shots[{i}]"
        if not shot.get("locationId"):
            errors.append(f"{where}.locationId: 已声明契约必须给每个镜头指定地点")
        if not shot.get("firstFrameMode"):
            errors.append(f"{where}.firstFrameMode: 已声明契约必须显式选择首帧策略")
        if i > 0 and not isinstance(shot.get("transitionIn"), dict):
            errors.append(f"{where}.transitionIn: 已声明契约必须声明进入转场")
        audio = shot.get("audioPlan")
        if not isinstance(audio, dict):
            errors.append(f"{where}.audioPlan: 已声明契约必须给四轨声音计划")
        else:
            missing = sorted(AUDIO_PLAN_KEYS - set(audio))
            if missing:
                errors.append(f"{where}.audioPlan: 缺少声音轨 {missing}（没有就写 none）")


def validate_project(payload: dict[str, Any]) -> None:
    errors: list[str] = []
    if not isinstance(payload, dict):
        raise StudioValidationError(["项目必须是 JSON 对象"])
    if payload.get("schemaVersion") != SCHEMA_VERSION:
        errors.append(f"schemaVersion 必须是 {SCHEMA_VERSION}")
    if not isinstance(payload.get("id"), str):
        errors.append("id 缺失")

    scenes = payload.get("scenes")
    shots = payload.get("shots")
    assets = payload.get("assets")
    jobs = payload.get("jobs")
    for name, value in (("scenes", scenes), ("shots", shots), ("assets", assets), ("jobs", jobs)):
        if not isinstance(value, list):
            errors.append(f"{name} 必须是数组")
    if errors:
        raise StudioValidationError(errors)

    scene_ids = [s.get("id") for s in scenes]
    if len(set(scene_ids)) != len(scene_ids):
        errors.append("scenes.id 重复")
    shot_ids = [s.get("id") for s in shots]
    if len(set(shot_ids)) != len(shot_ids):
        errors.append("shots.id 重复")
    known_scenes = set(scene_ids)
    for i, shot in enumerate(shots):
        where = f"shots[{i}]"
        if shot.get("sceneId") not in known_scenes:
            errors.append(f"{where}.sceneId 指向不存在的场次")
        _validate_stage(shot.get("stage") or {}, errors, where)
        versions = shot.get("promptVersions") or []
        if not isinstance(versions, list):
            errors.append(f"{where}.promptVersions 必须是数组")
        else:
            for j, version in enumerate(versions):
                if not isinstance(version, dict) or not str(version.get("text") or "").strip():
                    errors.append(f"{where}.promptVersions[{j}].text 不能为空")
    asset_ids = {a.get("id") for a in assets}
    assets_by_id = {str(a.get("id")): a for a in assets}
    shot_order = {str(s.get("id")): i for i, s in enumerate(shots)}
    continuity_ids = _validate_continuity(payload, assets_by_id, shot_order, errors)
    _validate_asset_continuity(assets, continuity_ids, errors)
    _validate_shot_continuity(shots, continuity_ids, shot_order, errors)
    _validate_audio_stems(
        shots,
        assets_by_id,
        errors,
        require_stems=isinstance(payload.get("continuity"), dict),
    )
    if _continuity_status(payload) == "declared":
        _validate_declared_completeness(payload, errors)
    status = payload.get("continuityStatus")
    if status is not None and status not in CONTINUITY_STATUSES:
        errors.append(f"continuityStatus: 只能是 {sorted(CONTINUITY_STATUSES)}")
    if status == "declared" and _continuity_status(payload) != "declared":
        errors.append("continuityStatus=declared 但没有声明任何人物/道具/地点")
    for i, shot in enumerate(shots):
        first = shot.get("firstFrameAssetId")
        if first and first not in asset_ids:
            errors.append(f"shots[{i}].firstFrameAssetId 指向不存在的资产")
        # 选片是导演对「本镜哪条成片算数」的决定。它必须有对应的真实资产，
        # 且只能是视频 —— 否则下游拼片时拿到图片会静默失败。
        clip = shot.get("selectedClipAssetId")
        if clip:
            clip_asset = assets_by_id.get(str(clip))
            if clip_asset is None:
                errors.append(f"shots[{i}].selectedClipAssetId 指向不存在的资产")
            elif str(clip_asset.get("kind") or "") != "video":
                errors.append(f"shots[{i}].selectedClipAssetId 只接受视频资产")
        active = shot.get("activePromptVersionId")
        if active and active not in {v.get("id") for v in (shot.get("promptVersions") or [])}:
            errors.append(f"shots[{i}].activePromptVersionId 指向不存在的版本")

    canvas = payload.get("canvas") or {}
    for i, node in enumerate(canvas.get("nodes") or []):
        if node.get("kind") == "shot" and node.get("refId") not in set(shot_ids):
            errors.append(f"canvas.nodes[{i}].refId 指向不存在的镜头")
        if node.get("kind") == "asset" and node.get("refId") not in asset_ids:
            errors.append(f"canvas.nodes[{i}].refId 指向不存在的资产")

    if errors:
        raise StudioValidationError(errors)


# --------------------------------------------------------------------------- #
# 生成侧：provider 解析
# --------------------------------------------------------------------------- #
@dataclass
class VideoProvider:
    profile_id: str
    base_url: str
    endpoint: str
    model: str
    api_key: str
    api_key_env: str
    #: 密钥来源的可显示标签（**只有变量名与文件名，不含密钥值**）。
    key_source: str = ""
    #: 档案是否声明了密钥变量。声明了就必须有值（本机端点也不例外）。
    key_declared: bool = False

    @property
    def url(self) -> str:
        return _join_url(self.base_url, self.endpoint)

    @property
    def missing_key(self) -> bool:
        if self.api_key:
            return False
        # 只有「档案没声明密钥变量 + 本机端点」才当作本地免密钥端点。
        return self.key_declared or not _is_loopback(self.base_url)


def _is_loopback(base_url: str) -> bool:
    return bool(re.search(r"://(127\.0\.0\.1|localhost|\[::1\])", base_url or ""))


def _origin_url(base_url: str) -> str:
    """取 scheme://host[:port]：`/admin/*` 在根路径，不在 `/v1` 下面。"""
    match = re.match(r"^(https?://[^/]+)", (base_url or "").strip(), re.I)
    return match.group(1) if match else (base_url or "").rstrip("/")


def _join_url(base: str, path: str) -> str:
    """拼 base_url 与路径，避免 `/v1/v1/...`（与 `core/src/model/media_capability.rs` 同口径）。"""
    b = (base or "").strip().rstrip("/")
    p = (path or "").strip()
    if p.startswith("http://") or p.startswith("https://"):
        return p
    rest = p.lstrip("/")
    if b.endswith("/v1") and rest.startswith("v1/"):
        return f"{b}/{rest[3:]}"
    return f"{b}/{rest}"


def marguerite_home() -> Path:
    override = os.environ.get("MARGUERITE_HOME", "").strip()
    return Path(override).expanduser() if override else Path.home() / ".marguerite"


def studio_root() -> Path:
    """制片台数据根目录：与工作台自己的配置同处（`~/.marguerite/studio`）。

    不放进 `opensquilla` 的 state 目录：这是工作台的用户可见数据（剧本、资产），
    不是引擎运行态临时文件。
    """
    return marguerite_home() / "studio"


def _read_dotenv_keys(path: Path) -> dict[str, str]:
    out: dict[str, str] = {}
    if not path.is_file():
        return out
    try:
        for line in path.read_text(encoding="utf-8-sig", errors="replace").splitlines():
            line = line.strip()
            if not line or line.startswith("#") or "=" not in line:
                continue
            key, value = line.split("=", 1)
            out[key.strip()] = value.strip().strip('"').strip("'")
    except Exception:  # noqa: BLE001
        return out
    return out


def _models_json_path() -> Path:
    override = os.environ.get("STUDIO_MODELS_JSON", "").strip()
    return Path(override).expanduser() if override else marguerite_home() / "models.json"


def _studio_options_path() -> Path:
    return studio_root() / "provider.json"


def studio_options() -> dict[str, Any]:
    """制片台自己的 provider 覆盖项（**不含密钥值**）。

    存在意义：密钥「只在原处一份」。例如视频 provider 的密钥文件属于另一个
    本地项目时，这里只记 `apiKeyFile` + `apiKeyVar` 两个指针，制片台按需去读，
    不复制第二份副本。轮换密钥只需改原文件，这里不用动。
    """
    path = _studio_options_path()
    if not path.is_file():
        return {}
    try:
        data = json.loads(path.read_text(encoding="utf-8-sig"))
        return data if isinstance(data, dict) else {}
    except Exception:  # noqa: BLE001
        return {}


def resolve_video_provider() -> VideoProvider | str:
    """按档案解析视频端点。返回错误字符串而不是抛异常，便于接口如实回传。"""
    path = _models_json_path()
    if not path.is_file():
        return f"未找到模型档案：{path}（工作台设置里配置一个声明「视频输出」的档案）"
    try:
        payload = json.loads(path.read_text(encoding="utf-8"))
    except Exception as exc:  # noqa: BLE001
        return f"模型档案无法解析：{exc}"
    profiles = payload.get("profiles") or {}
    if not isinstance(profiles, dict):
        return "模型档案结构异常：profiles 不是对象"

    options = studio_options()
    preferred = str(options.get("profileId") or os.environ.get("STUDIO_PROVIDER_ID") or "").strip()
    candidates: list[tuple[str, dict[str, Any]]] = []
    for pid, profile in profiles.items():
        caps = (profile or {}).get("capabilities") or {}
        if caps.get("video_output"):
            candidates.append((pid, profile))
    if not candidates:
        return "没有档案声明「视频输出」（设置 → 模型服务 → 多模态能力 → 视频输出）"
    candidates.sort(key=lambda item: (item[0] != preferred, "muse" not in item[0]))
    profile_id, profile = candidates[0]
    caps = profile.get("capabilities") or {}

    base_url = str(profile.get("base_url") or "").strip()
    if not base_url:
        return f"档案 {profile_id} 没有 base_url"
    endpoint = str(caps.get("video_endpoint") or "/v1/videos/generations").strip()
    params = caps.get("video_params") or {}

    key_env = str(profile.get("api_key_env") or "").strip()
    api_key, key_source = "", ""

    def _probe_file(file_path: Path, var: str) -> tuple[str, str]:
        value = _read_dotenv_keys(file_path).get(var, "").strip() if var else ""
        return (value, f"{file_path.name}:{var}") if value else ("", "")

    # ① 进程环境变量（最高优先，便于临时覆盖）
    for name in [n for n in (key_env, "MUSE2API_KEY", "MUSE_API_KEY") if n]:
        value = os.environ.get(name, "").strip()
        if value:
            api_key, key_source = value, f"环境变量:{name}"
            break
    # ② provider.json 指向的外部密钥文件（密钥只在原处一份）
    if not api_key:
        file_ref = str(options.get("apiKeyFile") or "").strip()
        var_ref = str(options.get("apiKeyVar") or key_env or "MUSE_API_KEY").strip()
        if file_ref:
            api_key, key_source = _probe_file(Path(file_ref).expanduser(), var_ref)
    # ③ 工作台自己的 .env
    if not api_key:
        for name in [n for n in (key_env, "MUSE2API_KEY", "MUSE_API_KEY") if n]:
            api_key, key_source = _probe_file(marguerite_home() / ".env", name)
            if api_key:
                break

    model = str(options.get("model") or "").strip()
    if not model:
        model = str(params.get("model") or "").strip()
    if not model:
        model = "muse-video" if "muse" in (base_url + profile_id).lower() else str(
            profile.get("model") or ""
        )
    return VideoProvider(
        profile_id=profile_id,
        base_url=base_url,
        endpoint=endpoint,
        model=model,
        api_key=api_key,
        api_key_env=key_env or "MUSE2API_KEY",
        key_source=key_source,
        key_declared=bool(key_env),
    )


# --------------------------------------------------------------------------- #
# 内容检索
# --------------------------------------------------------------------------- #
_WORD_RE = re.compile(r"[a-z0-9]+|[\u4e00-\u9fff]")


def _tokens(text: str) -> list[str]:
    return _WORD_RE.findall((text or "").lower())


def _asset_haystacks(project: dict[str, Any], asset: dict[str, Any]) -> dict[str, str]:
    """资产的可检索文本：名称/标签/描述 + 提示词正文 + 镜头文字 + 场次 slug。"""
    shot = next((s for s in project.get("shots") or [] if s.get("id") == (
        (asset.get("lineage") or {}).get("shotId")
    )), None)
    scene = None
    if shot:
        scene = next(
            (sc for sc in project.get("scenes") or [] if sc.get("id") == shot.get("sceneId")),
            None,
        )
    prompt_text = ""
    if shot:
        versions = {v.get("id"): v for v in shot.get("promptVersions") or []}
        version = versions.get((asset.get("lineage") or {}).get("promptVersionId"))
        prompt_text = str((version or {}).get("text") or "")
        if not prompt_text:
            prompt_text = " ".join(str(v.get("text") or "") for v in versions.values())
    return {
        "tags": " ".join(str(t) for t in asset.get("tags") or []),
        "text": str(asset.get("text") or ""),
        "prompt": prompt_text,
        "name": str(asset.get("name") or ""),
        "shot": " ".join(
            str((shot or {}).get(key) or "") for key in ("title", "action", "dialogue", "audioNote")
        ),
        "scene": " ".join(
            str((scene or {}).get(key) or "") for key in ("slug", "location", "synopsis")
        ),
    }


_FIELD_WEIGHTS = {"tags": 3.0, "prompt": 2.0, "text": 2.0, "name": 1.0, "shot": 1.0, "scene": 0.5}


def search_assets(
    project: dict[str, Any],
    query: str,
    *,
    embed: Callable[[str], list[float]] | None = None,
) -> list[dict[str, Any]]:
    """按内容检索资产（不是文件名）。

    `embed` 是给后续案例库/模板库留的接口：传进来时把「查询向量 × 资产文本向量」
    的余弦相似度融合进打分。本轮不内置任何假向量 —— 不传就是词项检索。
    """
    terms = _tokens(query)
    results: list[dict[str, Any]] = []
    query_vec = embed(query) if (embed and query.strip()) else None

    for asset in project.get("assets") or []:
        fields = _asset_haystacks(project, asset)
        score = 0.0
        matched: list[str] = []
        for field_name, haystack in fields.items():
            hay = (haystack or "").lower()
            if not hay:
                continue
            field_hits = 0
            for term in terms:
                if term and term in hay:
                    field_hits += 1
            if field_hits:
                score += _FIELD_WEIGHTS.get(field_name, 1.0) * field_hits
                matched.append(field_name)
        if query_vec is not None:
            asset_vec = embed(" ".join(fields.values()))  # type: ignore[misc]
            score += 4.0 * _cosine(query_vec, asset_vec)
        if terms and score <= 0:
            continue
        results.append(
            {
                "asset": asset,
                "score": round(score, 3),
                "matchedFields": matched,
            }
        )
    results.sort(key=lambda item: (-item["score"], item["asset"].get("name") or ""))
    return results


def _cosine(a: Iterable[float], b: Iterable[float]) -> float:
    va, vb = list(a), list(b)
    if not va or not vb or len(va) != len(vb):
        return 0.0
    dot = sum(x * y for x, y in zip(va, vb))
    na = sum(x * x for x in va) ** 0.5
    nb = sum(y * y for y in vb) ** 0.5
    return dot / (na * nb) if na and nb else 0.0


# --------------------------------------------------------------------------- #
# 任务执行
# --------------------------------------------------------------------------- #
_TERMINAL_OK = {"completed", "succeeded", "success", "done"}
_TERMINAL_FAIL = {"failed", "error", "cancelled", "canceled"}


def _sniff_ext(data: bytes) -> str:
    if data.startswith(b"\x1aE\xdf\xa3"):
        return "webm"
    if len(data) > 12 and data[:4] == b"RIFF" and data[8:12] == b"AVI ":
        return "avi"
    return "mp4"


def _probe_media(path: Path) -> dict[str, Any]:
    """ffprobe 在就用它量尺寸/时长；不在就返回空，**不猜**。"""
    exe = shutil.which("ffprobe")
    if not exe:
        return {"probed": False, "reason": "ffprobe 不可用：尺寸与时长未探测"}
    try:
        out = subprocess.run(
            [
                exe,
                "-v", "error",
                "-select_streams", "v:0",
                "-show_entries", "stream=width,height,duration",
                "-show_entries", "format=duration",
                "-of", "json",
                str(path),
            ],
            capture_output=True,
            text=True,
            timeout=20,
        )
        payload = json.loads(out.stdout or "{}")
        stream = (payload.get("streams") or [{}])[0]
        duration = stream.get("duration") or (payload.get("format") or {}).get("duration")
        return {
            "probed": True,
            "width": int(stream["width"]) if stream.get("width") else None,
            "height": int(stream["height"]) if stream.get("height") else None,
            "durationSec": round(float(duration), 2) if duration else None,
        }
    except Exception as exc:  # noqa: BLE001
        return {"probed": False, "reason": f"ffprobe 失败：{type(exc).__name__}"}


class StudioGeneration:
    """一次生成 = 提交（muse2api 异步任务）→ 轮询 → 取片 → 入库 → 回写血缘。"""

    POLL_INTERVAL_S = 3.0
    JOB_TIMEOUT_S = 660.0

    def __init__(self, store: StudioStore, transport: httpx.AsyncBaseTransport | None = None):
        self.store = store
        self.transport = transport
        self.tasks: dict[str, asyncio.Task[None]] = {}

    # -- 对外的启动 ---------------------------------------------------------
    def start(self, project_id: str, job_id: str) -> None:
        task = asyncio.create_task(self._run(project_id, job_id))
        self.tasks[job_id] = task
        task.add_done_callback(lambda _t: self.tasks.pop(job_id, None))

    # -- 内部 ---------------------------------------------------------------
    async def _mutate(self, project_id: str, fn: Callable[[dict[str, Any]], None]) -> dict[str, Any]:
        async with self.store.lock(project_id):
            project = self.store.load(project_id)
            fn(project)
            project["revision"] = int(project.get("revision") or 0) + 1
            return self.store.save(project)

    async def _run(self, project_id: str, job_id: str) -> None:
        project = self.store.load(project_id)
        job = next((j for j in project.get("jobs") or [] if j.get("id") == job_id), None)
        if job is None:
            return
        # 生成前最后一道契约检查：即使有人绕过 create_job 直接投递任务，
        # 不合法的项目也不能拿到 provider。旧项目没有 continuity 块时仍通过。
        try:
            validate_project(project)
        except StudioValidationError as exc:
            await self._fail(
                project_id,
                job_id,
                "PROJECT_INVALID",
                "；".join(exc.errors),
            )
            return
        shot = next((s for s in project.get("shots") or [] if s.get("id") == job.get("shotId")), None)
        # 图生视频：首帧按 assetId 在提交时解析成 data URI，**不**把 base64 存进项目文件。
        if shot is not None and not job.get("firstFrameAsset"):
            job["firstFrameAsset"] = _first_frame_data_uri(
                project, shot, store=self.store, project_id=project_id
            )

        provider = resolve_video_provider()
        if isinstance(provider, str):
            await self._fail(project_id, job_id, "PROVIDER_UNAVAILABLE", provider)
            return
        if provider.missing_key:
            await self._fail(
                project_id,
                job_id,
                "PROVIDER_MISSING_KEY",
                f"档案 {provider.profile_id} 需要密钥（环境变量 {provider.api_key_env}），当前未读到。",
            )
            return

        await self._mark(project_id, job_id, status="running", startedAt=_now_iso(), progress=5)
        body = self._request_body(provider, job, shot)
        headers = {"Authorization": f"Bearer {provider.api_key}"} if provider.api_key else {}
        timeout = httpx.Timeout(60.0, read=120.0, write=60.0, connect=10.0)

        try:
            async with httpx.AsyncClient(
                timeout=timeout, transport=self.transport, trust_env=False
            ) as client:
                resp = await client.post(provider.url, json=body, headers=headers)
                if resp.status_code >= 400:
                    await self._fail(
                        project_id,
                        job_id,
                        "PROVIDER_HTTP_ERROR",
                        f"{provider.url} 返回 {resp.status_code}：{_truncate(resp.text)}",
                    )
                    return
                data = _safe_json(resp)
                task_id = _task_id_of(data)
                await self._mark(
                    project_id,
                    job_id,
                    upstreamTaskId=task_id,
                    progress=12,
                    request={"url": provider.url, "model": provider.model, "body": body},
                )
                if not task_id:
                    await self._fail(
                        project_id, job_id, "PROVIDER_BAD_RESPONSE", _truncate(resp.text or "{}")
                    )
                    return

                video_url = await self._poll(client, provider, task_id, project_id, job_id)
                if video_url is None:
                    return  # _poll 内部已写失败状态

                blob = await self._download(client, provider, video_url)
                if isinstance(blob, str):
                    await self._fail(project_id, job_id, "DOWNLOAD_FAILED", blob)
                    return

                asset = await self._persist_asset(project_id, job, shot, provider, blob, video_url)
                await self._complete(project_id, job_id, asset)
        except asyncio.CancelledError:
            await self._fail(project_id, job_id, "CANCELLED", "任务被取消")
            raise
        except httpx.HTTPError as exc:
            await self._fail(project_id, job_id, "NETWORK_ERROR", f"{type(exc).__name__}: {exc}")
        except Exception as exc:  # noqa: BLE001
            await self._fail(
                project_id, job_id, "GENERATION_FAILED", f"{type(exc).__name__}: {exc}"
            )

    def _request_body(
        self, provider: VideoProvider, job: dict[str, Any], shot: dict[str, Any] | None
    ) -> dict[str, Any]:
        prompt = str(job.get("prompt") or "").strip()
        shot = shot or {}
        stage = shot.get("stage") or {}
        body: dict[str, Any] = {
            "prompt": prompt,
            "model": provider.model,
            # 规格是**建议**：上游可能改写，界面已按 advisory 标注。
            "duration": int(stage.get("durationSec") or VIDEO_LIMITS["clipSeconds"]),
            "aspect_ratio": "16:9",
            "size": VIDEO_LIMITS["nativeSize"],
        }
        if job.get("firstFrameAsset"):
            body["image"] = job["firstFrameAsset"]
        return body

    async def _poll(
        self,
        client: httpx.AsyncClient,
        provider: VideoProvider,
        task_id: str,
        project_id: str,
        job_id: str,
    ) -> str | None:
        status_url = _join_url(provider.base_url, f"/v1/videos/{task_id}")
        deadline = time.monotonic() + self.JOB_TIMEOUT_S
        last_progress = 12
        while time.monotonic() < deadline:
            await asyncio.sleep(self.POLL_INTERVAL_S)
            try:
                resp = await client.get(status_url, headers=_auth_headers(provider))
            except httpx.HTTPError as exc:
                # 单次查询失败不等于任务失败：上游可能只是抖了一下。
                await self._log(project_id, job_id, f"状态查询失败（{type(exc).__name__}），继续")
                continue
            if resp.status_code >= 400:
                await self._fail(
                    project_id,
                    job_id,
                    "PROVIDER_STATUS_ERROR",
                    f"{status_url} 返回 {resp.status_code}：{_truncate(resp.text)}",
                )
                return None
            data = _safe_json(resp)
            status = str(data.get("status") or "").lower()
            progress = data.get("progress")
            if isinstance(progress, (int, float)) and progress > last_progress:
                last_progress = int(progress)
                await self._mark(project_id, job_id, progress=last_progress)
            if status in _TERMINAL_OK:
                url = _video_url_of(data, provider.base_url)
                if not url:
                    await self._fail(
                        project_id,
                        job_id,
                        "PROVIDER_BAD_RESULT",
                        f"任务 {task_id} 已完成但取不到视频地址：{_truncate(json.dumps(data, ensure_ascii=False))}",
                    )
                    return None
                return url
            if status in _TERMINAL_FAIL:
                await self._fail(
                    project_id,
                    job_id,
                    "PROVIDER_TASK_FAILED",
                    f"上游任务 {task_id} 失败：{_truncate(str(data.get('error') or json.dumps(data, ensure_ascii=False)))}",
                )
                return None
        await self._fail(
            project_id,
            job_id,
            "JOB_TIMEOUT",
            f"上游任务 {task_id} 在 {int(self.JOB_TIMEOUT_S)}s 内未完成；可稍后用同一任务 id 复查。",
        )
        return None

    async def _download(
        self, client: httpx.AsyncClient, provider: VideoProvider, url: str
    ) -> bytes | str:
        try:
            resp = await client.get(url, headers=_auth_headers(provider))
        except httpx.HTTPError as exc:
            return f"下载失败：{type(exc).__name__}: {exc}"
        if resp.status_code >= 400:
            return f"下载返回 {resp.status_code}：{_truncate(resp.text, 200)}"
        if not resp.content:
            return "下载内容为空"
        return resp.content

    async def _persist_asset(
        self,
        project_id: str,
        job: dict[str, Any],
        shot: dict[str, Any] | None,
        provider: VideoProvider,
        blob: bytes,
        source_url: str,
    ) -> dict[str, Any]:
        asset_id = _new_id("as")
        ext = _sniff_ext(blob)
        rel = f"{project_id}/assets/{asset_id}.{ext}"
        target = self.store.projects / rel
        target.parent.mkdir(parents=True, exist_ok=True)
        tmp = target.with_suffix(target.suffix + ".part")
        tmp.write_bytes(blob)
        os.replace(tmp, target)
        probe = _probe_media(target)

        shot = shot or {}
        asset = {
            "id": asset_id,
            "kind": "video",
            "name": target.name,
            "relPath": rel,
            "bytes": len(blob),
            "sha256": hashlib.sha256(blob).hexdigest(),
            "width": probe.get("width"),
            "height": probe.get("height"),
            "durationSec": probe.get("durationSec"),
            "probe": probe,
            "createdAt": _now_iso(),
            "origin": "generation",
            "tags": [t for t in ("muse", "video", shot.get("title")) if t],
            "text": " ".join(
                str(shot.get(key) or "") for key in ("title", "action", "dialogue", "audioNote")
            ).strip(),
            "lineage": {
                "shotId": job.get("shotId"),
                "jobId": job.get("id"),
                "promptVersionId": job.get("promptVersionId"),
                "firstFrameAssetId": shot.get("firstFrameAssetId"),
                "provider": provider.profile_id,
                "model": provider.model,
                "params": (job.get("request") or {}).get("body"),
                "sourceUrl": source_url,
            },
        }
        return asset

    # -- 状态写回 -----------------------------------------------------------
    async def _mark(self, project_id: str, job_id: str, **fields: Any) -> None:
        def apply(project: dict[str, Any]) -> None:
            job = _find_job(project, job_id)
            if job is None:
                return
            job.update(fields)
            job["updatedAt"] = _now_iso()

        try:
            await self._mutate(project_id, apply)
        except FileNotFoundError:
            return

    async def _log(self, project_id: str, job_id: str, message: str) -> None:
        def apply(project: dict[str, Any]) -> None:
            job = _find_job(project, job_id)
            if job is None:
                return
            job.setdefault("log", []).append({"at": _now_iso(), "message": message})
            job["log"] = job["log"][-40:]
            job["updatedAt"] = _now_iso()

        try:
            await self._mutate(project_id, apply)
        except FileNotFoundError:
            return

    async def _fail(self, project_id: str, job_id: str, code: str, message: str) -> None:
        def apply(project: dict[str, Any]) -> None:
            job = _find_job(project, job_id)
            if job is None:
                return
            job.update(
                status="failed",
                errorCode=code,
                errorMessage=message,
                finishedAt=_now_iso(),
                updatedAt=_now_iso(),
            )
            job.setdefault("log", []).append({"at": _now_iso(), "message": f"{code}: {message}"})
            _set_shot_status(project, job.get("shotId"), "failed")
            _set_workflow(project, job.get("shotId"), "generate", "failed", message)

        try:
            await self._mutate(project_id, apply)
        except FileNotFoundError:
            return

    async def _complete(
        self, project_id: str, job_id: str, asset: dict[str, Any]
    ) -> None:
        def apply(project: dict[str, Any]) -> None:
            job = _find_job(project, job_id)
            if job is None:
                return
            project.setdefault("assets", []).append(asset)
            started = job.get("startedAt")
            elapsed = None
            if started:
                try:
                    elapsed = round(time.time() - time.mktime(time.strptime(started[:19], "%Y-%m-%dT%H:%M:%S")), 1)
                except Exception:  # noqa: BLE001
                    elapsed = None
            job.update(
                status="succeeded",
                progress=100,
                artifactId=asset["id"],
                finishedAt=_now_iso(),
                updatedAt=_now_iso(),
            )
            if elapsed is not None:
                job["elapsedSec"] = elapsed
            job.setdefault("log", []).append(
                {"at": _now_iso(), "message": f"产物入库 {asset['name']} ({asset['bytes']} bytes)"}
            )
            _set_shot_status(project, job.get("shotId"), "generated")
            _set_workflow(project, job.get("shotId"), "generate", "done", "")
            _set_workflow(project, job.get("shotId"), "asset", "done", "")
            _ensure_canvas_node(project, job.get("shotId"), asset)

        try:
            await self._mutate(project_id, apply)
        except FileNotFoundError:
            return


# --------------------------------------------------------------------------- #
# 审片量具（review-kit）
# --------------------------------------------------------------------------- #
# 量具在另一个本地项目里（specs 的兄弟目录）。这里只记**路径指针**，不复制
# 它的代码或阈值：验收清单两边共用同一份 spec + 同一份量具。
DEFAULT_REVIEW_KIT_DIR = Path(r"D:\Documents\Trae-CN\temp_20261115_03\review-kit")


def review_kit_paths() -> tuple[Path, Path] | str:
    """返回 (kit_dir, review_kit.py)；找不到就返回错误说明，不假装能跑。"""
    options = studio_options()
    raw = (
        os.environ.get("MARGUERITE_REVIEW_KIT", "").strip()
        or str(options.get("reviewKitDir") or "").strip()
        or str(DEFAULT_REVIEW_KIT_DIR)
    )
    kit_dir = Path(raw).expanduser()
    kit = kit_dir / "review_kit.py"
    if not kit.is_file():
        return (
            f"未找到审片量具：{kit}。"
            "用 MARGUERITE_REVIEW_KIT 环境变量或 provider.json 的 reviewKitDir 指向 review-kit 目录。"
        )
    return kit_dir, kit


def _review_python(options: dict[str, Any] | None = None) -> str:
    """量具用的 Python：它依赖 opencv/mediapipe，通常不是网关自己的解释器。"""
    options = options or studio_options()
    return (
        os.environ.get("MARGUERITE_REVIEW_PYTHON", "").strip()
        or str(options.get("reviewPython") or "").strip()
        or "python"
    )


def _ffmpeg_exe() -> str | None:
    return shutil.which("ffmpeg")


def _ffmpeg_crop(source: Path, target: Path, seconds: float, start: float = 0.0) -> str | None:
    exe = _ffmpeg_exe()
    if not exe:
        return "ffmpeg 不可用，无法裁切"
    try:
        proc = subprocess.run(
            [
                exe, "-y", "-v", "error",
                "-ss", f"{max(start, 0.0):.3f}",
                "-i", str(source),
                "-t", f"{seconds:.3f}",
                "-c:v", "libx264", "-crf", "18", "-preset", "veryfast",
                "-c:a", "aac", "-b:a", "128k",
                "-movflags", "+faststart",
                str(target),
            ],
            capture_output=True,
            text=True,
            timeout=300,
        )
    except Exception as exc:  # noqa: BLE001
        return f"ffmpeg 裁切失败：{type(exc).__name__}"
    if proc.returncode != 0:
        return f"ffmpeg 裁切失败：{_truncate(proc.stderr or '', 300)}"
    return None


def _ffmpeg_concat(sources: list[Path], target: Path) -> str | None:
    """把已选片段按顺序合成一个 MP4。

    当前 Muse 产物统一是 1280x720 / 24fps / H.264，concat demuxer 的流拷贝
    既保画质又足够快（7 段约 70s）。参数不一致时 ffmpeg 会明确失败，不用
    重新编码掩盖差异；错误原文回给调用方。
    """
    exe = _ffmpeg_exe()
    if not exe:
        return "ffmpeg 不可用，无法拼接"
    if not sources:
        return "没有可拼接的片段"
    target.parent.mkdir(parents=True, exist_ok=True)
    list_path = target.with_suffix(target.suffix + ".concat.txt")
    # 保留 .mp4 后缀，ffmpeg 才能从文件名推断 muxer；写完再原子改名。
    part = target.with_name(target.stem + ".part.mp4")
    try:
        lines = []
        for source in sources:
            # concat demuxer 要求单引号内的单引号写成 '\''；Windows 路径用正斜杠。
            safe = source.resolve().as_posix().replace("'", "'\\''")
            lines.append(f"file '{safe}'")
        list_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
        proc = subprocess.run(
            [
                exe, "-y", "-v", "error",
                "-f", "concat", "-safe", "0",
                "-i", str(list_path),
                "-c", "copy",
                "-movflags", "+faststart",
                str(part),
            ],
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=600,
        )
    except Exception as exc:  # noqa: BLE001
        return f"ffmpeg 拼接失败：{type(exc).__name__}"
    finally:
        try:
            list_path.unlink(missing_ok=True)
        except OSError as exc:
            logger.debug("cleanup concat list failed: %s", exc)
    if proc.returncode != 0 or not part.is_file():
        try:
            part.unlink(missing_ok=True)
        except OSError as exc:
            logger.debug("cleanup partial concat failed: %s", exc)
        return f"ffmpeg 拼接失败：{_truncate(proc.stderr or '', 400)}"
    os.replace(part, target)
    return None


def _ffmpeg_frame(source: Path, target: Path, at_sec: float) -> str | None:
    exe = _ffmpeg_exe()
    if not exe:
        return "ffmpeg 不可用，无法抽帧"
    try:
        proc = subprocess.run(
            [
                exe, "-y", "-v", "error",
                "-ss", f"{max(at_sec, 0.0):.3f}",
                "-i", str(source),
                "-frames:v", "1",
                "-q:v", "2",
                str(target),
            ],
            capture_output=True,
            text=True,
            timeout=120,
        )
    except Exception as exc:  # noqa: BLE001
        return f"ffmpeg 抽帧失败：{type(exc).__name__}"
    if proc.returncode != 0:
        return f"ffmpeg 抽帧失败：{_truncate(proc.stderr or '', 300)}"
    return None


def _duration_check(shot: dict[str, Any] | None, actual: Any) -> dict[str, Any]:
    """规格时长 vs 产物时长。两栏都给出，不替用户判断。"""
    spec_sec = None
    if shot:
        try:
            spec_sec = float((shot.get("stage") or {}).get("durationSec") or 0) or None
        except (TypeError, ValueError):
            spec_sec = None
    actual_sec = None
    try:
        actual_sec = round(float(actual), 2) if actual is not None else None
    except (TypeError, ValueError):
        actual_sec = None
    delta = None
    if spec_sec is not None and actual_sec is not None:
        delta = round(actual_sec - spec_sec, 2)
    return {
        "specSec": spec_sec,
        "actualSec": actual_sec,
        "deltaSec": delta,
        "mismatch": bool(delta is not None and abs(delta) > 0.05),
    }


#: 窗口错位容忍（秒）。小于这个值算「同一段」，大于就是拿错窗口在算指标。
_WINDOW_TOLERANCE_S = 0.4


def _cut_seconds(cuts: Any) -> list[float]:
    """把量具给的切点归一成秒列表（兼容 float 与 dict 两种形状）。"""

    out: list[float] = []
    for item in cuts or []:
        if isinstance(item, (int, float)):
            out.append(float(item))
        elif isinstance(item, dict):
            for key in ("t", "time", "at", "cut_s", "sec"):
                value = item.get(key)
                if isinstance(value, (int, float)):
                    out.append(float(value))
                    break
    return sorted(out)


def project_windows_from_cuts(
    shot_ids: list[str],
    cuts: Any,
    duration_s: float,
    tolerance_s: float = _WINDOW_TOLERANCE_S,
) -> dict[str, Any]:
    """用**实测切点**把每个分镜的时间窗投影出来。

    为什么不能用手填窗口：spec 里的窗口是分镜**意图**（0–5 / 5–8 / 8–10），成片实际
    切点是（0–5.5 / 5.5–6.958 / 6.958–9.958）。拿意图窗口算段内指标会跨段取样，
    实测把 0.2286 读成 0.167 —— 数字看着精确，含义是错的。

    切点数量与分镜数对不上时**拒绝投影**并说明原因，不猜、不插值。
    """

    ids = [str(sid) for sid in shot_ids if str(sid)]
    if not ids:
        return {
            "source": "none",
            "complete": False,
            "toleranceSec": tolerance_s,
            "windows": [],
            "reason": "报告里没有分镜，无法投影",
        }
    times = _cut_seconds(cuts)
    expected = len(ids) - 1
    if len(times) != expected:
        return {
            "source": "spec",
            "complete": False,
            "toleranceSec": tolerance_s,
            "windows": [],
            "reason": (
                f"实测切点 {len(times)} 个，{len(ids)} 个分镜需要 {expected} 个；"
                "数量对不上时不投影（宁可标注不可信，也不给假窗口）"
            ),
        }
    edges = [0.0, *times, round(float(duration_s), 3)]
    return {
        "source": "measured",
        "complete": True,
        "toleranceSec": tolerance_s,
        "windows": [
            {"shotId": sid, "measuredWindow": [round(edges[i], 3), round(edges[i + 1], 3)]}
            for i, sid in enumerate(ids)
        ],
    }


def _detector_status(metric: str, actual: Any) -> dict[str, Any]:
    """检测器是否「瞎了」。

    读数 0 有两种含义：真的没有脸，或者检测器在该段失效（侧脸、遮挡、低光）。
    两者在数字上完全一样，所以必须由这里区分，否则裸 0 会被当成证据。
    """

    if not str(metric).startswith("face"):
        return {"status": "ok", "reason": None}
    if actual == 0:
        return {
            "status": "blind",
            "reason": "人脸检测读数为 0：可能是真无脸，也可能是检测器在该段失效（侧脸/遮挡/低光），需人工抽帧确认",
        }
    return {"status": "ok", "reason": None}


def _summarize_review(
    report: dict[str, Any],
    *,
    asset: dict[str, Any],
    shot: dict[str, Any] | None,
    run_dir_name: str,
    spec_path: str,
    spec_sha256: str,
) -> dict[str, Any]:
    checks = report.get("checks") or {}
    hard = list(checks.get("hard") or [])
    segments = list(checks.get("segments") or [])
    prompt = list(checks.get("prompt") or [])

    statuses: list[str] = []
    for item in hard:
        statuses.append(str(item.get("status") or ""))
    for item in prompt:
        statuses.append(str(item.get("status") or ""))
    segment_checks: list[dict[str, Any]] = []
    for seg in segments:
        for chk in seg.get("design_checks") or []:
            statuses.append(str(chk.get("status") or ""))
            segment_checks.append({"shotId": seg.get("shot_id"), **chk})

    counts: dict[str, int] = {}
    for status in statuses:
        if status:
            counts[status] = counts.get(status, 0) + 1

    failures = [str(p.get("id")) for p in prompt if p.get("status") == "FAIL"]
    failures += [
        f"{c.get('shotId')}:{c.get('metric')}"
        for c in segment_checks
        if c.get("status") == "FAIL"
    ]
    unverified = [str(p.get("id")) for p in prompt if p.get("status") == "UNVERIFIED"]
    unverified += [
        f"{c.get('shotId')}:{c.get('metric')}"
        for c in segment_checks
        if c.get("status") == "UNVERIFIED"
    ]

    motion = report.get("motion") or {}
    camera_shots = [
        {
            "shotId": shot_id,
            "class": data.get("class"),
            "jitterRmsPx": data.get("jitter_rms_px"),
            "maxStepPx": data.get("max_step_px"),
            "driftPx": data.get("drift_px"),
            "scalePct": data.get("scale_total_pct"),
            "rotationDeg": data.get("rot_total_deg"),
            "trusted": bool(data.get("reliable")),
            "reason": data.get("reason"),
        }
        for shot_id, data in motion.items()
        if isinstance(data, dict)
    ]
    cuts = report.get("cuts") or []
    probe = report.get("probe") or {}
    probe_video = probe.get("video") or {}
    duration = _duration_check(shot, probe.get("duration_s") or asset.get("durationSec"))

    face_ratios: list[float] = []
    for c in segment_checks:
        if c.get("metric") == "face_detected_ratio" and isinstance(c.get("actual"), (int, float)):
            face_ratios.append(float(c["actual"]))

    # 段内指标用的窗口必须来自**实测切点**，而不是 spec 里手填的意图窗口。
    measured_duration = probe.get("duration_s") or asset.get("durationSec") or 0.0
    projection = project_windows_from_cuts(
        [str(seg.get("shot_id") or "") for seg in segments],
        report.get("cuts") or [],
        float(measured_duration or 0.0),
    )
    measured_by_shot = {
        row["shotId"]: row["measuredWindow"] for row in projection.get("windows") or []
    }
    window_rows: list[dict[str, Any]] = []
    invalid_readings: list[str] = []
    for seg in segments:
        sid = str(seg.get("shot_id") or "")
        spec_window = seg.get("window")
        measured = measured_by_shot.get(sid)
        delta = None
        # None = 无法判定（没有实测切点）；True/False = 实测窗口可用且已比对
        valid: bool | None = None
        if projection.get("complete") and measured is not None:
            if isinstance(spec_window, (list, tuple)) and len(spec_window) == 2:
                try:
                    delta = [
                        round(float(spec_window[0]) - measured[0], 3),
                        round(float(spec_window[1]) - measured[1], 3),
                    ]
                    valid = max(abs(delta[0]), abs(delta[1])) <= _WINDOW_TOLERANCE_S
                except (TypeError, ValueError):
                    delta = None
                    valid = False
            else:
                valid = False
        window_rows.append(
            {
                "shotId": sid,
                "specWindow": spec_window,
                "measuredWindow": measured,
                "deltaSec": delta,
                "readingsValid": valid,
            }
        )
        if valid is False:
            for chk in seg.get("design_checks") or []:
                invalid_readings.append(f"{sid}:{chk.get('metric')}")

    blind_metrics: list[str] = []
    for row in segment_checks:
        verdict = _detector_status(str(row.get("metric") or ""), row.get("actual"))
        if verdict["status"] == "blind":
            blind_metrics.append(f"{row.get('shotId')}:{row.get('metric')}")

    return {
        "toolVersion": report.get("kit_version"),
        "generatedAt": report.get("generated_at"),
        "verdict": report.get("verdict") or {},
        "counts": counts,
        "failures": failures,
        "unverified": unverified,
        "manualQueue": len(report.get("manual_queue") or []),
        "technical": [
            {
                "id": item.get("id"),
                "metric": item.get("metric"),
                "actual": item.get("actual"),
                "expected": item.get("expected"),
                "status": item.get("status"),
                "note": item.get("note"),
            }
            for item in hard
        ],
        "promptChecks": [
            {
                "id": item.get("id"),
                "requirement": item.get("requirement"),
                "capability": item.get("capability"),
                "actual": item.get("actual"),
                "expected": item.get("expected"),
                "status": item.get("status"),
                "postFix": item.get("post_fix"),
            }
            for item in prompt
        ],
        "segments": [
            {
                "shotId": seg.get("shot_id"),
                "window": seg.get("window"),
                "checks": seg.get("design_checks") or [],
                "motion": seg.get("motion") or {},
            }
            for seg in segments
        ],
        "camera": {
            "cutCount": len(cuts),
            "cuts": cuts[:6],
            "shots": camera_shots,
        },
        "probe": {
            "durationSec": probe.get("duration_s"),
            "width": probe_video.get("width"),
            "height": probe_video.get("height"),
            "fps": probe_video.get("fps"),
            "frameCount": probe_video.get("frame_count"),
        },
        "duration": duration,
        "detectionLimits": report.get("detection_limits") or [],
        # 段内指标的窗口来源与错位比对：窗口跨段时读数不可信，必须点名而不是照抄。
        "windowProjection": {
            "source": projection.get("source"),
            "complete": bool(projection.get("complete")),
            "toleranceSec": projection.get("toleranceSec"),
            "reason": projection.get("reason"),
            "rows": window_rows,
        },
        "invalidReadings": invalid_readings,
        "blindMetrics": blind_metrics,
        "readingsTrustworthy": bool(
            projection.get("complete") and not invalid_readings and not blind_metrics
        ),
        "runDir": run_dir_name,
        "specPath": spec_path,
        "specSha256": spec_sha256,
        "artifacts": {
            "reportJson": "report.json",
            "reportMd": "report.md",
            "framesCsv": "frames.csv",
            "contactSheet": "evidence/contact_sheet.jpg",
        },
        # 供界面直接渲染的「实测证据」一句话，不夸大量具能力。
        "evidenceLine": (
            f"实测 {report.get('verdict', {}).get('code', '?')}"
            + (
                "（未检测到硬切"
                + (f"，face_detected_ratio={max(face_ratios):g}" if face_ratios else "")
                + "）"
                if not cuts
                else f"（检测到 {len(cuts)} 个切点）"
            )
        ),
    }


def _project_spec_for_shot(
    spec: dict[str, Any],
    spec_shot_id: str,
    duration_sec: float,
    out_path: Path,
) -> dict[str, Any] | None:
    """把整片 spec 机械投影成「单镜 spec」：只留这一镜，窗口从 0 开始，时长按实测。

    这是**投影**，不是另写规格：shot / 阈值 / 能力矩阵原样保留；只去掉整片级条目
    （总时长、三镜结构、4K 交付），并把窗口与时长/帧数改成这一段的实测值。
    """
    target = next(
        (item for item in spec.get("shots") or [] if item.get("shot_id") == spec_shot_id),
        None,
    )
    if target is None:
        return None
    duration = round(float(duration_sec), 2)
    projected = copy.deepcopy(spec)
    projected["spec_id"] = f"{spec.get('spec_id') or 'spec'}#{spec_shot_id}"
    projected["shots"] = [target]
    target["timecode"] = {"in_s": 0.0, "out_s": duration, "duration_s": duration}

    plan = projected.setdefault("acceptance_plan", {})
    fps = 24.0
    for check in plan.get("hard_checks") or []:
        check_id = str(check.get("id") or "")
        if check_id == "duration":
            check["value"] = [round(duration - 0.25, 2), round(duration + 0.25, 2)]
            check["note"] = "单镜投影：本段实测时长窗口"
        elif check_id == "frames":
            frames = int(round(duration * fps))
            check["value"] = [frames - 3, frames + 3]
            check["note"] = "单镜投影：本段实测帧数窗口"
    plan["segment_checks"] = [
        item
        for item in plan.get("segment_checks") or []
        if item.get("shot_id") == spec_shot_id
    ]
    for item in plan["segment_checks"]:
        item["window"] = [0.0, duration]
    plan["cut_check"] = {
        "expected_cuts_s": [],
        "tolerance_s": 0.4,
        "min_cuts": 0,
        "rule": "单镜投影：本段应为一条连续镜头，不应有硬切",
    }
    excluded = {"P01_4K", "P03_10s", "P10_three_shots"}
    plan["prompt_reconciliation"] = [
        item
        for item in plan.get("prompt_reconciliation") or []
        if str(item.get("id") or "") not in excluded
    ]
    projected["projection"] = {
        "mode": "shot_projection",
        "shot_id": spec_shot_id,
        "source_spec": str(spec.get("spec_id") or ""),
        "duration_s": duration,
        "excluded_film_level": sorted(excluded),
        "note": "由整片 spec 机械投影；shot 阈值为原文，仅窗口/时长/帧数与整片级条目被投影",
    }
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(projected, ensure_ascii=False, indent=2), encoding="utf-8")
    return projected


class StudioReview:
    """一次审片 = 后台跑量具 → 报告落项目目录 → 结论写回资产。"""

    TIMEOUT_S = 900.0

    def __init__(self, store: StudioStore):
        self.store = store
        self.tasks: dict[str, asyncio.Task[None]] = {}

    def start(self, project_id: str, asset_id: str, spec_override: str = "") -> str:
        run_id = _new_id("rv")
        task = asyncio.create_task(self._run(project_id, asset_id, run_id, spec_override))
        self.tasks[run_id] = task
        task.add_done_callback(lambda _t: self.tasks.pop(run_id, None))
        return run_id

    async def _mutate(self, project_id: str, fn: Callable[[dict[str, Any]], None]) -> dict[str, Any]:
        async with self.store.lock(project_id):
            project = self.store.load(project_id)
            fn(project)
            project["revision"] = int(project.get("revision") or 0) + 1
            return self.store.save(project)

    async def _set(self, project_id: str, asset_id: str, **fields: Any) -> None:
        def apply(project: dict[str, Any]) -> None:
            asset = next((a for a in project.get("assets") or [] if a.get("id") == asset_id), None)
            if asset is None:
                return
            review = asset.setdefault("review", {})
            review.update(fields)

        try:
            await self._mutate(project_id, apply)
        except FileNotFoundError:
            return

    async def _fail(self, project_id: str, asset_id: str, run_id: str, message: str) -> None:
        await self._set(
            project_id,
            asset_id,
            runId=run_id,
            status="failed",
            error=message,
            finishedAt=_now_iso(),
        )

    async def _run(self, project_id: str, asset_id: str, run_id: str, spec_override: str) -> None:
        try:
            project = self.store.load(project_id)
        except FileNotFoundError:
            return
        asset = next((a for a in project.get("assets") or [] if a.get("id") == asset_id), None)
        if asset is None:
            return
        if str(asset.get("kind")) != "video":
            await self._fail(project_id, asset_id, run_id, "只有视频资产能做审片")
            return
        kit = review_kit_paths()
        if isinstance(kit, str):
            await self._fail(project_id, asset_id, run_id, kit)
            return
        kit_dir, kit_script = kit
        spec = str(spec_override or (project.get("spec") or {}).get("path") or "").strip()
        spec_path = Path(spec).expanduser() if spec else None
        if not spec_path or not spec_path.is_file():
            await self._fail(
                project_id,
                asset_id,
                run_id,
                f"规格文件不存在：{spec or '（项目未绑定规格）'}",
            )
            return
        spec_sha = hashlib.sha256(spec_path.read_bytes()).hexdigest()
        try:
            video_path = self.store.asset_path(project_id, asset)
        except StudioValidationError:
            await self._fail(project_id, asset_id, run_id, "资产路径非法")
            return
        if not video_path.is_file():
            await self._fail(project_id, asset_id, run_id, "资产文件缺失，无法审片")
            return

        shot = next(
            (s for s in project.get("shots") or [] if s.get("id") == (asset.get("lineage") or {}).get("shotId")),
            None,
        )
        run_dir_name = f"{asset_id}-{run_id}"
        out_dir = self.store.projects / project_id / "review" / run_dir_name
        out_dir.mkdir(parents=True, exist_ok=True)

        # 单段产物：量具按整片窗口会误判（3 s vs 10 s）。这里把整片 spec 机械投影成
        # 单镜 spec（窗口 0–实测时长），报告与阈值仍来自同一份 spec。
        review_spec_path = spec_path
        review_spec_sha = spec_sha
        projection: dict[str, Any] | None = None
        spec_shot_id = str(((shot or {}).get("specRef") or {}).get("shotId") or "")
        try:
            spec_doc = json.loads(spec_path.read_text(encoding="utf-8-sig"))
        except Exception:  # noqa: BLE001
            spec_doc = None
        asset_duration = float(asset.get("durationSec") or 0) or 0.0
        total_duration = 0.0
        if isinstance(spec_doc, dict):
            for item in spec_doc.get("shots") or []:
                total_duration += float((item.get("timecode") or {}).get("duration_s") or 0)
        if (
            isinstance(spec_doc, dict)
            and spec_shot_id
            and asset_duration > 0
            and total_duration > asset_duration + 1.0
        ):
            projected_path = out_dir / f"projected-{spec_shot_id}.spec.json"
            if _project_spec_for_shot(spec_doc, spec_shot_id, asset_duration, projected_path):
                review_spec_path = projected_path
                review_spec_sha = hashlib.sha256(projected_path.read_bytes()).hexdigest()
                projection = {
                    "mode": "shot_projection",
                    "shotId": spec_shot_id,
                    "durationSec": round(asset_duration, 2),
                    "file": projected_path.name,
                    "excludedFilmLevel": ["P01_4K", "P03_10s", "P10_three_shots"],
                }

        await self._set(
            project_id,
            asset_id,
            runId=run_id,
            status="running",
            startedAt=_now_iso(),
            finishedAt=None,
            error="",
            runDir=run_dir_name,
            specPath=str(spec_path),
            specSha256=spec_sha,
            reviewSpecPath=str(review_spec_path),
            reviewSpecSha256=review_spec_sha,
            projection=projection,
            toolVersion="review-kit",
        )

        cmd = [
            _review_python(),
            str(kit_script),
            "run",
            "--video",
            str(video_path),
            "--spec",
            str(review_spec_path),
            "--out",
            str(out_dir),
        ]
        try:
            proc = await asyncio.to_thread(
                subprocess.run,
                cmd,
                capture_output=True,
                text=True,
                timeout=self.TIMEOUT_S,
                cwd=str(kit_dir),
            )
        except subprocess.TimeoutExpired:
            await self._fail(
                project_id, asset_id, run_id, f"审片超时（>{int(self.TIMEOUT_S)}s）"
            )
            return
        except Exception as exc:  # noqa: BLE001
            await self._fail(project_id, asset_id, run_id, f"审片进程启动失败：{type(exc).__name__}")
            return

        report_path = out_dir / "report.json"
        if proc.returncode != 0 or not report_path.is_file():
            tail = _truncate((proc.stderr or "") + (proc.stdout or ""), 500)
            await self._fail(
                project_id,
                asset_id,
                run_id,
                f"量具退出码 {proc.returncode}，未产出 report.json：{tail}",
            )
            return
        try:
            report = json.loads(report_path.read_text(encoding="utf-8"))
        except Exception as exc:  # noqa: BLE001
            await self._fail(project_id, asset_id, run_id, f"report.json 解析失败：{type(exc).__name__}")
            return

        summary = _summarize_review(
            report,
            asset=asset,
            shot=shot,
            run_dir_name=run_dir_name,
            spec_path=str(review_spec_path),
            spec_sha256=review_spec_sha,
        )
        summary.update(
            status="succeeded",
            runId=run_id,
            finishedAt=_now_iso(),
            startedAt=(asset.get("review") or {}).get("startedAt") or _now_iso(),
            sourceSpecPath=str(spec_path),
            sourceSpecSha256=spec_sha,
            specMode="shot_projection" if projection else "full_spec",
            projection=projection,
        )

        def apply(project_data: dict[str, Any]) -> None:
            target = next(
                (a for a in project_data.get("assets") or [] if a.get("id") == asset_id), None
            )
            if target is None:
                return
            target["review"] = summary
            # 「要求 vs 模型能力」的实测证据：下一个人提同样要求时，界面上直接能看到。
            evidence = project_data.setdefault("capabilityEvidence", [])
            entries = []
            for item in summary.get("promptChecks") or []:
                if item.get("capability") not in {
                    "UNSUPPORTED",
                    "TEXT_ONLY",
                    "TEXT_ONLY_HIGH_RISK",
                    "POST_ONLY",
                } and item.get("status") == "PASS":
                    continue
                entries.append(
                    {
                        "id": item.get("id"),
                        "requirement": item.get("requirement"),
                        "capability": item.get("capability"),
                        "status": item.get("status"),
                        "actual": item.get("actual"),
                        "expected": item.get("expected"),
                        "postFix": item.get("postFix"),
                        "evidenceLine": summary.get("evidenceLine"),
                        "verdict": (summary.get("verdict") or {}).get("code"),
                        "assetId": asset_id,
                        "shotId": (asset.get("lineage") or {}).get("shotId"),
                        "runId": run_id,
                        "runDir": run_dir_name,
                        "at": _now_iso(),
                    }
                )
            by_id = {str(e.get("id")): e for e in evidence if isinstance(e, dict)}
            for entry in entries:
                by_id[str(entry.get("id"))] = entry
            project_data["capabilityEvidence"] = list(by_id.values())

        try:
            await self._mutate(project_id, apply)
        except FileNotFoundError:
            return


# --------------------------------------------------------------------------- #
# 项目内小工具
# --------------------------------------------------------------------------- #
def _safe_json(resp: httpx.Response) -> dict[str, Any]:
    try:
        data = resp.json()
        return data if isinstance(data, dict) else {}
    except Exception:  # noqa: BLE001
        return {}


def _task_id_of(data: dict[str, Any]) -> str:
    for key in ("id", "task_id", "taskId"):
        value = data.get(key)
        if isinstance(value, str) and value.strip():
            return value.strip()
    inner = data.get("data")
    if isinstance(inner, dict):
        for key in ("id", "task_id"):
            value = inner.get(key)
            if isinstance(value, str) and value.strip():
                return value.strip()
    return ""


def _video_url_of(data: dict[str, Any], base_url: str) -> str:
    candidates: list[Any] = [data.get("url")]
    video = data.get("video")
    if isinstance(video, dict):
        candidates.append(video.get("url"))
    result = data.get("result")
    if isinstance(result, dict):
        candidates.append(result.get("url"))
    for value in candidates:
        if isinstance(value, str) and value.strip():
            url = value.strip()
            return url if url.startswith("http") else _join_url(base_url, url)
    return ""


def _auth_headers(provider: VideoProvider) -> dict[str, str]:
    return {"Authorization": f"Bearer {provider.api_key}"} if provider.api_key else {}


def _find_job(project: dict[str, Any], job_id: str) -> dict[str, Any] | None:
    return next((j for j in project.get("jobs") or [] if j.get("id") == job_id), None)


def _set_shot_status(project: dict[str, Any], shot_id: str | None, status: str) -> None:
    for shot in project.get("shots") or []:
        if shot.get("id") == shot_id:
            shot["status"] = status
            return


def _set_workflow(
    project: dict[str, Any], shot_id: str | None, kind: str, status: str, error: str
) -> None:
    workflow = project.setdefault("workflow", {"nodes": [], "edges": []})
    for node in workflow.get("nodes") or []:
        if node.get("shotId") == shot_id and node.get("kind") == kind:
            node["status"] = status
            node["lastRunAt"] = _now_iso()
            node["error"] = error
            return
    workflow.setdefault("nodes", []).append(
        {
            "id": _new_id("wf"),
            "kind": kind,
            "shotId": shot_id,
            "status": status,
            "lastRunAt": _now_iso(),
            "error": error,
        }
    )


def recover_interrupted_jobs(store: StudioStore) -> int:
    # 路由注册前没有并发请求，不能把恢复放进会被运行中任务调用的 load()。
    recovered = 0
    for path in sorted(store.projects.glob("st_*.json")):
        project_id = path.stem
        try:
            project = store.load(project_id)
        except (FileNotFoundError, json.JSONDecodeError, StudioValidationError) as exc:
            logger.warning("skip interrupted job recovery for %s: %s", path.name, exc)
            continue
        changed = False
        for job in project.get("jobs") or []:
            if job.get("status") not in {"queued", "running"}:
                continue
            now = _now_iso()
            job.update(
                status="interrupted",
                updatedAt=now,
                errorCode="JOB_INTERRUPTED",
                errorMessage="进程重启：任务已中断，可重试",
            )
            job.setdefault("log", []).append(
                {"at": now, "message": "进程重启：任务已中断，可重试"}
            )
            _set_shot_status(project, job.get("shotId"), "failed")
            _set_workflow(project, job.get("shotId"), "generate", "failed", "JOB_INTERRUPTED")
            recovered += 1
            changed = True
        if changed:
            project["revision"] = int(project.get("revision") or 0) + 1
            store.save(project)
    return recovered


def _ensure_canvas_node(
    project: dict[str, Any], shot_id: str | None, asset: dict[str, Any]
) -> None:
    """产物自动落到画布：镜头节点右侧 260px 处，避免重叠。"""
    canvas = project.setdefault("canvas", {"nodes": [], "viewport": {"x": 0, "y": 0, "zoom": 1}})
    nodes = canvas.setdefault("nodes", [])
    shot_node = next(
        (n for n in nodes if n.get("kind") == "shot" and n.get("refId") == shot_id), None
    )
    base_x = float((shot_node or {}).get("x") or 40.0)
    base_y = float((shot_node or {}).get("y") or 40.0)
    if not any(n.get("kind") == "asset" and n.get("refId") == asset["id"] for n in nodes):
        nodes.append(
            {
                "id": _new_id("cn"),
                "kind": "asset",
                "refId": asset["id"],
                "x": base_x + 260.0,
                "y": base_y,
                "w": 220.0,
                "h": 140.0,
                "z": len(nodes) + 1,
            }
        )
    _set_workflow(project, shot_id, "canvas", "ready", "")


# --------------------------------------------------------------------------- #
# HTTP 路由
# --------------------------------------------------------------------------- #
def _json(payload: Any, status: int = 200) -> JSONResponse:
    return JSONResponse(payload, status_code=status)


def _error(message: str, status: int = 400, **extra: Any) -> JSONResponse:
    return _json({"ok": False, "error": message, **extra}, status)


def _payload(request: Request) -> dict[str, Any]:
    return {"origin": request.headers.get("origin") or "", "host": request.headers.get("host") or ""}


def register_studio_routes(
    app: Starlette,
    *,
    config: GatewayConfig | None = None,
    store: StudioStore | None = None,
    generation: StudioGeneration | None = None,
) -> None:
    studio_store = store or StudioStore()
    recover_interrupted_jobs(studio_store)
    runner = generation or StudioGeneration(studio_store)
    reviewer = StudioReview(studio_store)

    def guarded(request: Request) -> JSONResponse | None:
        if not request_origin_allowed(request, config):
            return forbidden_origin_response()
        return None

    # -- capabilities ------------------------------------------------------
    async def capabilities(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        provider = resolve_video_provider()
        if isinstance(provider, str):
            return _json(
                {
                    "ok": True,
                    "video": {
                        "available": False,
                        "reason": provider,
                        "limits": VIDEO_LIMITS,
                        "quota": None,
                        "quotaError": "没有可用档案，未查询配额",
                    },
                }
            )
        quota: dict[str, Any] | None = None
        quota_error = ""
        reachable = False
        account_ok = False
        if provider.missing_key:
            quota_error = f"缺少密钥（环境变量 {provider.api_key_env}），未查询配额"
        else:
            try:
                async with httpx.AsyncClient(timeout=6.0, trust_env=False) as client:
                    resp = await client.get(
                        _join_url(_origin_url(provider.base_url), "/admin/status"),
                        headers=_auth_headers(provider),
                    )
                if resp.status_code >= 400:
                    quota_error = f"/admin/status 返回 {resp.status_code}"
                else:
                    reachable = True
                    data = _safe_json(resp)
                    accounts = data.get("accounts") or []
                    if accounts:
                        account_ok = bool(accounts[0].get("ok"))
                        raw = accounts[0].get("quota") or {}
                        if raw.get("weekly_used_pct") is not None:
                            quota = {
                                "plan": raw.get("plan") or "",
                                "usedPct": raw.get("weekly_used_pct"),
                                "resetLabel": raw.get("weekly_reset") or "",
                                "extraLeft": raw.get("extra_left") or "",
                                "checkedAt": raw.get("checked_at"),
                                "source": "/admin/status → accounts[0].quota",
                            }
                        else:
                            quota_error = "provider 未缓存额度（不触发浏览器实时查询）"
                    else:
                        quota_error = "provider 没有账号"
            except httpx.HTTPError as exc:
                quota_error = f"provider 不可达：{type(exc).__name__}"
        return _json(
            {
                "ok": True,
                "video": {
                    "available": reachable and account_ok and not provider.missing_key,
                    "providerId": provider.profile_id,
                    "model": provider.model,
                    "baseUrl": provider.base_url,
                    "endpoint": provider.url,
                    "reachable": reachable,
                    "accountOk": account_ok,
                    "missingKey": provider.missing_key,
                    "keyEnv": provider.api_key_env,
                    "keySource": provider.key_source,
                    "limits": VIDEO_LIMITS,
                    "quota": quota,
                    "quotaError": quota_error,
                },
            }
        )

    # -- projects ----------------------------------------------------------
    async def projects(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        if request.method == "GET":
            return _json({"ok": True, "projects": studio_store.list_projects()})
        try:
            body = await request.json()
        except Exception:  # noqa: BLE001
            return _error("请求体必须是 JSON")
        project = studio_store.create(
            str(body.get("title") or ""), body.get("brief") if isinstance(body.get("brief"), dict) else None
        )
        return _json({"ok": True, "project": project}, 201)

    async def project_detail(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        project_id = request.path_params["project_id"]
        if request.method == "GET":
            try:
                return _json({"ok": True, "project": studio_store.load(project_id)})
            except FileNotFoundError:
                return _error("项目不存在", 404)
            except StudioValidationError as exc:
                return _error(exc.errors[0], 400)
        try:
            body = await request.json()
        except Exception:  # noqa: BLE001
            return _error("请求体必须是 JSON")
        if body.get("id") != project_id:
            return _error("路径 projectId 与请求体 id 不一致")
        validate_project(body)
        base_revision = body.get("baseRevision")
        async with studio_store.lock(project_id):
            try:
                current = studio_store.load(project_id)
            except FileNotFoundError:
                return _error("项目不存在", 404)
            if base_revision is not None and int(base_revision) != int(current.get("revision") or 0):
                return _json(
                    {
                        "ok": False,
                        "error": "REVISION_CONFLICT",
                        "currentRevision": current.get("revision"),
                    },
                    409,
                )
            body["revision"] = int(current.get("revision") or 0) + 1
            saved = studio_store.save(body)
        return _json({"ok": True, "project": saved})

    # -- spec 导入 ---------------------------------------------------------
    async def import_spec(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        try:
            body = await request.json()
        except Exception:  # noqa: BLE001
            return _error("请求体必须是 JSON")
        raw_path = str(body.get("path") or "").strip()
        if not raw_path:
            return _error("缺少 spec 路径")
        path = Path(raw_path).expanduser()
        if not path.is_file():
            return _error(f"spec 文件不存在：{path}", 400)
        from opensquilla.gateway.spec_import import project_fields_from_spec  # noqa: PLC0415

        try:
            fields, warnings = project_fields_from_spec(path)
        except ValueError as exc:
            return _error(str(exc), 400)
        except Exception as exc:  # noqa: BLE001
            return _error(f"spec 解析失败：{type(exc).__name__}: {exc}", 400)
        validate_project(fields)
        saved = studio_store.save(fields)
        return _json({"ok": True, "project": saved, "warnings": warnings}, 201)

    # -- prompt 版本 --------------------------------------------------------
    async def shot_prompt(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        project_id = request.path_params["project_id"]
        shot_id = request.path_params["shot_id"]
        try:
            body = await request.json()
        except Exception:  # noqa: BLE001
            return _error("请求体必须是 JSON")
        text = str(body.get("text") or "").strip()
        if not text:
            return _error("提示词正文不能为空")
        params = body.get("params")
        if not isinstance(params, dict):
            return _error("params 必须是对象（虚拟场务的结构化参数快照）")
        errors: list[str] = []
        _validate_stage(params, errors, "params")
        if errors:
            return _error(errors[0], 400, errors=errors)

        async with studio_store.lock(project_id):
            try:
                project = studio_store.load(project_id)
            except FileNotFoundError:
                return _error("项目不存在", 404)
            shot = next((s for s in project.get("shots") or [] if s.get("id") == shot_id), None)
            if shot is None:
                return _error("镜头不存在", 404)
            versions = shot.setdefault("promptVersions", [])
            version_no = max([int(v.get("version") or 0) for v in versions] or [0]) + 1
            version = {
                "id": _new_id("pv"),
                "version": version_no,
                "text": text,
                "lang": str(body.get("lang") or "en"),
                "params": params,
                "note": str(body.get("note") or ""),
                "compiledAt": _now_iso(),
            }
            versions.append(version)
            shot["activePromptVersionId"] = version["id"]
            shot["status"] = "prompted"
            _set_workflow(project, shot_id, "prompt", "done", "")
            project["revision"] = int(project.get("revision") or 0) + 1
            saved = studio_store.save(project)
        return _json({"ok": True, "project": saved, "version": version}, 201)

    # -- jobs --------------------------------------------------------------
    async def create_job(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        project_id = request.path_params["project_id"]
        try:
            body = await request.json()
        except Exception:  # noqa: BLE001
            return _error("请求体必须是 JSON")
        shot_id = str(body.get("shotId") or "")
        version_id = str(body.get("promptVersionId") or "")
        async with studio_store.lock(project_id):
            try:
                project = studio_store.load(project_id)
            except FileNotFoundError:
                return _error("项目不存在", 404)
            shot = next((s for s in project.get("shots") or [] if s.get("id") == shot_id), None)
            if shot is None:
                return _error("镜头不存在", 404)
            try:
                validate_project(project)
            except StudioValidationError as exc:
                return _error("项目校验未通过，拒绝生成", 400, errors=exc.errors)
            version = next(
                (v for v in shot.get("promptVersions") or [] if v.get("id") == version_id), None
            )
            if version is None:
                return _error("提示词版本不存在（先保存一版提示词再生成）", 400)
            first_frame_id = (
                None if shot.get("firstFrameMode") == "none" else shot.get("firstFrameAssetId")
            )
            job = {
                "id": _new_id("jb"),
                "shotId": shot_id,
                "promptVersionId": version_id,
                "prompt": version.get("text") or "",
                "firstFrameAssetId": first_frame_id,
                "status": "queued",
                "progress": 0,
                "attempts": 1,
                "createdAt": _now_iso(),
                "updatedAt": _now_iso(),
                "elapsedSec": None,
                "errorCode": "",
                "errorMessage": "",
                "log": [{"at": _now_iso(), "message": "已排队，等待 provider"}],
            }
            project.setdefault("jobs", []).append(job)
            shot["currentJobId"] = job["id"]
            shot["status"] = "generating"
            _set_workflow(project, shot_id, "generate", "running", "")
            project["revision"] = int(project.get("revision") or 0) + 1
            studio_store.save(project)
        runner.start(project_id, job["id"])
        return _json({"ok": True, "job": job}, 202)

    async def job_detail(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        job_id = request.path_params["job_id"]
        project_id = request.query_params.get("projectId") or ""
        if project_id:
            try:
                project = studio_store.load(project_id)
            except (FileNotFoundError, StudioValidationError):
                return _error("项目不存在", 404)
            job = _find_job(project, job_id)
            if job is None:
                return _error("任务不存在", 404)
            return _json({"ok": True, "job": job})
        for item in studio_store.list_projects():
            try:
                project = studio_store.load(str(item["id"]))
            except Exception:  # noqa: BLE001
                continue
            job = _find_job(project, job_id)
            if job is not None:
                return _json({"ok": True, "job": job})
        return _error("任务不存在", 404)

    async def retry_job(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        job_id = request.path_params["job_id"]
        project_id = str(request.query_params.get("projectId") or "")
        if not project_id:
            return _error("缺少 projectId")
        async with studio_store.lock(project_id):
            try:
                project = studio_store.load(project_id)
            except FileNotFoundError:
                return _error("项目不存在", 404)
            old = _find_job(project, job_id)
            if old is None:
                return _error("任务不存在", 404)
            try:
                validate_project(project)
            except StudioValidationError as exc:
                return _error("项目校验未通过，拒绝重试", 400, errors=exc.errors)
            shot = next(
                (s for s in project.get("shots") or [] if s.get("id") == old.get("shotId")),
                None,
            )
            first_frame_id = None
            if shot is not None and shot.get("firstFrameMode") != "none":
                first_frame_id = shot.get("firstFrameAssetId")
            job = {
                **{k: old.get(k) for k in ("shotId", "promptVersionId", "prompt")},
                "id": _new_id("jb"),
                "parentJobId": job_id,
                "firstFrameAssetId": first_frame_id,
                "status": "queued",
                "progress": 0,
                "attempts": int(old.get("attempts") or 1) + 1,
                "createdAt": _now_iso(),
                "updatedAt": _now_iso(),
                "elapsedSec": None,
                "errorCode": "",
                "errorMessage": "",
                "log": [{"at": _now_iso(), "message": f"重试自 {job_id}"}],
            }
            project.setdefault("jobs", []).append(job)
            _set_shot_status(project, job.get("shotId"), "generating")
            _set_workflow(project, job.get("shotId"), "generate", "running", "")
            project["revision"] = int(project.get("revision") or 0) + 1
            studio_store.save(project)
        runner.start(project_id, job["id"])
        return _json({"ok": True, "job": job}, 202)

    # -- assets ------------------------------------------------------------
    async def assets(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        project_id = request.path_params["project_id"]
        try:
            project = studio_store.load(project_id)
        except FileNotFoundError:
            return _error("项目不存在", 404)
        if request.method == "GET":
            query = (request.query_params.get("q") or "").strip()
            if not query:
                return _json({"ok": True, "items": [
                    {"asset": a, "score": 0.0, "matchedFields": []}
                    for a in project.get("assets") or []
                ]})
            return _json({"ok": True, "items": search_assets(project, query)})
        try:
            body = await request.json()
        except Exception:  # noqa: BLE001
            return _error("请求体必须是 JSON")
        source = Path(str(body.get("path") or "")).expanduser()
        if not source.is_file():
            return _error("文件不存在", 400)
        async with studio_store.lock(project_id):
            project = studio_store.load(project_id)
            asset_id = _new_id("as")
            ext = source.suffix.lower() or ".bin"
            rel = f"{project_id}/assets/{asset_id}{ext}"
            target = studio_store.projects / rel
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(source, target)
            blob = target.read_bytes()
            probe = _probe_media(target) if ext in {".mp4", ".webm", ".avi", ".mov"} else {}
            asset = {
                "id": asset_id,
                "kind": str(body.get("kind") or ("video" if ext in {".mp4", ".webm", ".mov", ".avi"} else "image")),
                "name": source.name,
                "relPath": rel,
                "bytes": len(blob),
                "sha256": hashlib.sha256(blob).hexdigest(),
                "width": probe.get("width"),
                "height": probe.get("height"),
                "durationSec": probe.get("durationSec"),
                "probe": probe,
                "createdAt": _now_iso(),
                "origin": "upload",
                "tags": [str(t) for t in (body.get("tags") or [])],
                "text": str(body.get("text") or ""),
                "lineage": body.get("lineage") if isinstance(body.get("lineage"), dict) else {},
            }
            project.setdefault("assets", []).append(asset)
            project["revision"] = int(project.get("revision") or 0) + 1
            studio_store.save(project)
        return _json({"ok": True, "asset": asset}, 201)

    async def asset_bytes(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        project_id = request.path_params["project_id"]
        asset_id = request.path_params["asset_id"]
        try:
            project = studio_store.load(project_id)
        except FileNotFoundError:
            return _error("项目不存在", 404)
        asset = next((a for a in project.get("assets") or [] if a.get("id") == asset_id), None)
        if asset is None:
            return _error("资产不存在", 404)
        try:
            target = studio_store.asset_path(project_id, asset)
        except StudioValidationError as exc:
            return _error(exc.errors[0], 400)
        if not target.is_file():
            return _error("资产文件缺失", 404)
        return FileResponse(target, media_type=_media_type(target.suffix))

    # -- review ------------------------------------------------------------
    async def asset_review(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        project_id = request.path_params["project_id"]
        asset_id = request.path_params["asset_id"]
        try:
            project = studio_store.load(project_id)
        except FileNotFoundError:
            return _error("项目不存在", 404)
        asset = next((a for a in project.get("assets") or [] if a.get("id") == asset_id), None)
        if asset is None:
            return _error("资产不存在", 404)
        if str(asset.get("kind")) != "video":
            return _error("只有视频资产能做审片", 400)
        try:
            body = await request.json()
        except Exception:  # noqa: BLE001
            body = {}
        spec_override = str(body.get("specPath") or "").strip()
        if not spec_override and not (project.get("spec") or {}).get("path"):
            return _error("项目未绑定规格：先在「规格」页导入，或传 specPath", 400)
        run_id = reviewer.start(project_id, asset_id, spec_override)
        return _json(
            {"ok": True, "assetId": asset_id, "runId": run_id, "status": "running"}, 202
        )

    async def review_media(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        project_id = request.path_params["project_id"]
        file_path = request.path_params["file_path"]
        base = (studio_store.projects / project_id / "review").resolve()
        target = (base / file_path).resolve()
        if base not in target.parents:
            return _error("审片文件路径非法", 400)
        if not target.is_file():
            return _error("审片文件不存在", 404)
        return FileResponse(target, media_type=_media_type(target.suffix))

    # -- disposition -------------------------------------------------------
    async def asset_disposition(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        project_id = request.path_params["project_id"]
        asset_id = request.path_params["asset_id"]
        try:
            body = await request.json()
        except Exception:  # noqa: BLE001
            return _error("请求体必须是 JSON")
        action = str(body.get("action") or "")
        if action not in {"accept", "crop", "rerun"}:
            return _error("action 只能是 accept / crop / rerun", 400)
        async with studio_store.lock(project_id):
            try:
                project = studio_store.load(project_id)
            except FileNotFoundError:
                return _error("项目不存在", 404)
            asset = next((a for a in project.get("assets") or [] if a.get("id") == asset_id), None)
            if asset is None:
                return _error("资产不存在", 404)
            shot_id = str((asset.get("lineage") or {}).get("shotId") or "")
            shot = next((s for s in project.get("shots") or [] if s.get("id") == shot_id), None)
            duration = _duration_check(shot, asset.get("durationSec"))
            at = _now_iso()
            base_record = {
                "at": at,
                "specDurationSec": duration["specSec"],
                "sourceDurationSec": duration["actualSec"],
                "deltaSec": duration["deltaSec"],
                "reason": "duration_mismatch" if duration["mismatch"] else "manual",
            }

            if action == "accept":
                asset["disposition"] = {"action": "accept", **base_record}
                project["revision"] = int(project.get("revision") or 0) + 1
                studio_store.save(project)
                return _json({"ok": True, "asset": asset})

            if action == "rerun":
                asset["disposition"] = {
                    "action": "rerun",
                    **base_record,
                    "shotId": shot_id,
                    "promptVersionId": (shot or {}).get("activePromptVersionId"),
                }
                project["revision"] = int(project.get("revision") or 0) + 1
                studio_store.save(project)
                return _json(
                    {
                        "ok": True,
                        "asset": asset,
                        "requiresGeneration": True,
                        "shotId": shot_id,
                        "promptVersionId": (shot or {}).get("activePromptVersionId"),
                    }
                )

            # crop：留原片为父版本，产物是新资产（不覆盖）。
            try:
                target_sec = float(body.get("targetSec") or (shot or {}).get("stage", {}).get("durationSec") or 0)
                from_sec = float(body.get("fromSec") or 0)
            except (TypeError, ValueError):
                return _error("targetSec / fromSec 必须是数字", 400)
            if target_sec <= 0:
                return _error("targetSec 必须大于 0", 400)
            if from_sec < 0:
                return _error("fromSec 不能为负", 400)
            actual_sec = asset.get("durationSec")
            if actual_sec is not None and from_sec + target_sec >= float(actual_sec) - 0.03:
                return _error("目标窗口不短于原片，无需裁切", 400)
            if str(asset.get("kind")) != "video":
                return _error("只有视频资产能裁切", 400)
            try:
                source = studio_store.asset_path(project_id, asset)
            except StudioValidationError as exc:
                return _error(exc.errors[0], 400)
            if not source.is_file():
                return _error("资产文件缺失", 404)
            derived_id = _new_id("as")
            rel = f"{project_id}/assets/{derived_id}.mp4"
            target_path = studio_store.projects / rel
            target_path.parent.mkdir(parents=True, exist_ok=True)
            error = _ffmpeg_crop(source, target_path, target_sec, from_sec)
            if error:
                return _error(error, 500)
            probe = _probe_media(target_path)
            blob = target_path.read_bytes()
            lineage = dict(asset.get("lineage") or {})
            lineage.update(
                parentAssetId=asset_id,
                disposition={
                    "action": "crop",
                    "fromSec": round(from_sec, 2),
                    "toSec": round(from_sec + target_sec, 2),
                    "at": at,
                },
            )
            derived = {
                "id": derived_id,
                "kind": "video",
                "name": target_path.name,
                "relPath": rel,
                "bytes": len(blob),
                "sha256": hashlib.sha256(blob).hexdigest(),
                "width": probe.get("width"),
                "height": probe.get("height"),
                "durationSec": probe.get("durationSec"),
                "probe": probe,
                "createdAt": at,
                "origin": "trim",
                "tags": list(asset.get("tags") or []) + ["trimmed"],
                "text": asset.get("text") or "",
                "lineage": lineage,
            }
            project.setdefault("assets", []).append(derived)
            asset["disposition"] = {
                "action": "crop",
                **base_record,
                "fromSec": round(from_sec, 2),
                "targetSec": round(target_sec, 2),
                "derivedAssetId": derived_id,
            }
            project["revision"] = int(project.get("revision") or 0) + 1
            studio_store.save(project)
            return _json({"ok": True, "asset": derived, "sourceAsset": asset}, 201)

    # -- first frame -------------------------------------------------------
    async def asset_first_frame(request: Request):  # type: ignore[no-untyped-def]
        """把一个已存在的图片资产指定为某镜头的首帧（不重新抽帧）。"""
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        project_id = request.path_params["project_id"]
        asset_id = request.path_params["asset_id"]
        try:
            body = await request.json()
        except Exception:  # noqa: BLE001
            body = {}
        shot_id = str(body.get("shotId") or "")
        async with studio_store.lock(project_id):
            try:
                project = studio_store.load(project_id)
            except FileNotFoundError:
                return _error("项目不存在", 404)
            asset = next((a for a in project.get("assets") or [] if a.get("id") == asset_id), None)
            if asset is None:
                return _error("资产不存在", 404)
            if str(asset.get("kind")) != "image":
                return _error("只有图片资产能当首帧", 400)
            shot = next((s for s in project.get("shots") or [] if s.get("id") == shot_id), None)
            if shot is None:
                return _error("镜头不存在", 404)
            if body.get("clear"):
                shot.pop("firstFrameAssetId", None)
                shot["firstFrameMode"] = "none"
                project["revision"] = int(project.get("revision") or 0) + 1
                studio_store.save(project)
                return _json({"ok": True, "shotId": shot_id, "firstFrameAssetId": None})
            if str(asset.get("kind")) != "image":
                return _error("只有图片资产能当首帧", 400)
            shot["firstFrameAssetId"] = asset_id
            shot["firstFrameMode"] = "explicit"
            project["revision"] = int(project.get("revision") or 0) + 1
            studio_store.save(project)
        return _json({"ok": True, "shotId": shot_id, "firstFrameAssetId": asset_id})

    async def asset_frame(request: Request):  # type: ignore[no-untyped-def]
        """从资产抽一帧当首帧（图生视频用）。默认取末帧。"""
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        project_id = request.path_params["project_id"]
        asset_id = request.path_params["asset_id"]
        try:
            body = await request.json()
        except Exception:  # noqa: BLE001
            body = {}
        async with studio_store.lock(project_id):
            try:
                project = studio_store.load(project_id)
            except FileNotFoundError:
                return _error("项目不存在", 404)
            asset = next((a for a in project.get("assets") or [] if a.get("id") == asset_id), None)
            if asset is None:
                return _error("资产不存在", 404)
            try:
                source = studio_store.asset_path(project_id, asset)
            except StudioValidationError as exc:
                return _error(exc.errors[0], 400)
            if not source.is_file():
                return _error("资产文件缺失", 404)
            at_raw = body.get("atSec")
            if at_raw in (None, "", "end"):
                duration = asset.get("durationSec")
                at_sec = max(float(duration) - 0.06, 0.0) if duration else 0.0
            else:
                try:
                    at_sec = max(float(at_raw), 0.0)
                except (TypeError, ValueError):
                    return _error("atSec 必须是数字或 'end'", 400)
            target_shot_id = str(body.get("shotId") or (asset.get("lineage") or {}).get("shotId") or "")
            shot = next((s for s in project.get("shots") or [] if s.get("id") == target_shot_id), None)
            if shot is None:
                return _error("目标镜头不存在", 404)
            frame_id = _new_id("as")
            rel = f"{project_id}/assets/{frame_id}.jpg"
            target_path = studio_store.projects / rel
            target_path.parent.mkdir(parents=True, exist_ok=True)
            error = _ffmpeg_frame(source, target_path, at_sec)
            if error:
                return _error(error, 500)
            probe = _probe_media(target_path)
            blob = target_path.read_bytes()
            frame = {
                "id": frame_id,
                "kind": "image",
                "name": target_path.name,
                "relPath": rel,
                "bytes": len(blob),
                "sha256": hashlib.sha256(blob).hexdigest(),
                "width": probe.get("width"),
                "height": probe.get("height"),
                "durationSec": None,
                "probe": probe,
                "createdAt": _now_iso(),
                "origin": "frame",
                "tags": ["first-frame"],
                "text": asset.get("text") or "",
                "lineage": {
                    "sourceAssetId": asset_id,
                    "shotId": target_shot_id,
                    "atSec": round(at_sec, 2),
                    "parentAssetId": asset_id,
                },
            }
            project.setdefault("assets", []).append(frame)
            shot["firstFrameAssetId"] = frame_id
            shot["firstFrameMode"] = "explicit"
            project["revision"] = int(project.get("revision") or 0) + 1
            studio_store.save(project)
        return _json({"ok": True, "asset": frame, "shotId": target_shot_id}, 201)

    # -- assembly ---------------------------------------------------------
    async def project_assemble(request: Request):  # type: ignore[no-untyped-def]
        """按前端给出的顺序把已选片段真正合成 MP4。

        这里不做“预览假装导出”：只有 ffmpeg 成功落盘才登记新资产。产物进入
        项目 assets/，因此媒体路由、审片、下载和再次拼接都能复用它。
        """
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        project_id = request.path_params["project_id"]
        try:
            body = await request.json()
        except Exception:  # noqa: BLE001
            return _error("请求体必须是 JSON", 400)
        raw_items = body.get("items") if isinstance(body, dict) else None
        if not isinstance(raw_items, list) or not raw_items:
            return _error("items 必填：至少一个 { shotId, assetId }", 400)
        if len(raw_items) > 60:
            return _error("一次最多拼接 60 段", 400)

        async with studio_store.lock(project_id):
            try:
                project = studio_store.load(project_id)
            except FileNotFoundError:
                return _error("项目不存在", 404)
            shots = {str(shot.get("id")): shot for shot in project.get("shots") or []}
            assets = {str(asset.get("id")): asset for asset in project.get("assets") or []}
            resolved: list[tuple[dict[str, Any], dict[str, Any], Path]] = []
            seen_shots: set[str] = set()
            for raw in raw_items:
                if not isinstance(raw, dict):
                    return _error("items 里每一项都必须是对象", 400)
                shot_id = str(raw.get("shotId") or "")
                asset_id = str(raw.get("assetId") or "")
                shot = shots.get(shot_id)
                asset = assets.get(asset_id)
                if shot is None:
                    return _error(f"镜头不存在：{shot_id}", 404)
                if asset is None:
                    return _error(f"资产不存在：{asset_id}", 404)
                if shot_id in seen_shots:
                    return _error(f"同一镜头不能重复拼接：{shot_id}", 400)
                if str(asset.get("kind") or "") != "video":
                    return _error(f"资产不是视频：{asset_id}", 400)
                lineage_shot = str((asset.get("lineage") or {}).get("shotId") or "")
                if lineage_shot and lineage_shot != shot_id:
                    return _error(f"资产属于镜头 {lineage_shot}，不能拼进 {shot_id}", 400)
                try:
                    source = studio_store.asset_path(project_id, asset)
                except StudioValidationError as exc:
                    return _error(exc.errors[0], 400)
                if not source.is_file():
                    return _error(f"资产文件缺失：{asset_id}", 404)
                resolved.append((shot, asset, source))
                seen_shots.add(shot_id)

            assembly_id = _new_id("as")
            rel = f"{project_id}/assets/{assembly_id}.mp4"
            target = studio_store.projects / rel
            error = _ffmpeg_concat([item[2] for item in resolved], target)
            if error:
                return _error(error, 500)
            probe = _probe_media(target)
            size = target.stat().st_size
            try:
                sha = hashlib.sha256(target.read_bytes()).hexdigest()
            except OSError:
                sha = ""
            shot_ids = [str(shot.get("id")) for shot, _, _ in resolved]
            source_ids = [str(asset.get("id")) for _, asset, _ in resolved]
            label = " + ".join(f"S{shot.get('index')}" for shot, _, _ in resolved)
            asset = {
                "id": assembly_id,
                "kind": "video",
                "name": f"assembly-{assembly_id.removeprefix('as_')}.mp4",
                "relPath": rel,
                "bytes": size,
                "sha256": sha,
                "width": probe.get("width"),
                "height": probe.get("height"),
                "durationSec": probe.get("durationSec"),
                "probe": probe,
                "createdAt": _now_iso(),
                "origin": "assembly",
                "tags": ["assembly", *[f"S{shot.get('index')}" for shot, _, _ in resolved]],
                "text": label,
                "lineage": {
                    "action": "assembly",
                    "shotIds": shot_ids,
                    "sourceAssetIds": source_ids,
                    "order": list(range(1, len(shot_ids) + 1)),
                },
            }
            project.setdefault("assets", []).append(asset)
            project["revision"] = int(project.get("revision") or 0) + 1
            studio_store.save(project)
        return _json(
            {
                "ok": True,
                "asset": asset,
                "shotIds": shot_ids,
                "sourceAssetIds": source_ids,
                "durationSec": probe.get("durationSec"),
            },
            201,
        )

    # -- selected clip -----------------------------------------------------
    async def shot_selected_clip(request: Request):  # type: ignore[no-untyped-def]
        """选定/清除某镜头的成片：导演从本镜生成的候选里挑一条。"""
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        project_id = request.path_params["project_id"]
        shot_id = request.path_params["shot_id"]
        try:
            body = await request.json()
        except Exception:  # noqa: BLE001
            body = {}
        async with studio_store.lock(project_id):
            try:
                project = studio_store.load(project_id)
            except FileNotFoundError:
                return _error("项目不存在", 404)
            shot = next((s for s in project.get("shots") or [] if s.get("id") == shot_id), None)
            if shot is None:
                return _error("镜头不存在", 404)
            if body.get("clear"):
                shot.pop("selectedClipAssetId", None)
                project["revision"] = int(project.get("revision") or 0) + 1
                studio_store.save(project)
                return _json({"ok": True, "shotId": shot_id, "selectedClipAssetId": None})
            asset_id = str(body.get("assetId") or "")
            if not asset_id:
                return _error("assetId 必填（清除请传 clear）", 400)
            asset = next((a for a in project.get("assets") or [] if a.get("id") == asset_id), None)
            if asset is None:
                return _error("资产不存在", 404)
            if str(asset.get("kind") or "") != "video":
                return _error("只有视频资产能被选为成片", 400)
            lineage_shot = str((asset.get("lineage") or {}).get("shotId") or "")
            if lineage_shot and lineage_shot != shot_id:
                return _error(f"资产属于镜头 {lineage_shot}，不能选给本镜", 400)
            shot["selectedClipAssetId"] = asset_id
            project["revision"] = int(project.get("revision") or 0) + 1
            studio_store.save(project)
        return _json({"ok": True, "shotId": shot_id, "selectedClipAssetId": asset_id})

    app.router.routes.extend(
        [
            Route("/api/studio/capabilities", capabilities, methods=["GET"]),
            Route("/api/studio/projects", projects, methods=["GET", "POST"]),
            Route("/api/studio/import-spec", import_spec, methods=["POST"]),
            Route("/api/studio/projects/{project_id}", project_detail, methods=["GET", "PUT"]),
            Route(
                "/api/studio/projects/{project_id}/shots/{shot_id}/prompt",
                shot_prompt,
                methods=["POST"],
            ),
            Route(
                "/api/studio/projects/{project_id}/shots/{shot_id}/selected-clip",
                shot_selected_clip,
                methods=["POST"],
            ),
            Route(
                "/api/studio/projects/{project_id}/assemble",
                project_assemble,
                methods=["POST"],
            ),
            Route("/api/studio/projects/{project_id}/jobs", create_job, methods=["POST"]),
            Route("/api/studio/jobs/{job_id}", job_detail, methods=["GET"]),
            Route("/api/studio/jobs/{job_id}/retry", retry_job, methods=["POST"]),
            Route("/api/studio/projects/{project_id}/assets", assets, methods=["GET", "POST"]),
            Route(
                "/api/studio/projects/{project_id}/assets/{asset_id}/review",
                asset_review,
                methods=["POST"],
            ),
            Route(
                "/api/studio/projects/{project_id}/assets/{asset_id}/disposition",
                asset_disposition,
                methods=["POST"],
            ),
            Route(
                "/api/studio/projects/{project_id}/assets/{asset_id}/frame",
                asset_frame,
                methods=["POST"],
            ),
            Route(
                "/api/studio/projects/{project_id}/assets/{asset_id}/first-frame",
                asset_first_frame,
                methods=["POST"],
            ),
            Route(
                "/api/studio/reviews/{project_id}/{asset_id}/{file_path:path}",
                review_media,
                methods=["GET"],
            ),
            Route(
                "/api/studio/media/{project_id}/{asset_id}",
                asset_bytes,
                methods=["GET"],
            ),
        ]
    )


def _media_type(suffix: str) -> str:
    return {
        ".mp4": "video/mp4",
        ".webm": "video/webm",
        ".mov": "video/quicktime",
        ".avi": "video/x-msvideo",
        ".png": "image/png",
        ".jpg": "image/jpeg",
        ".jpeg": "image/jpeg",
        ".webp": "image/webp",
        ".gif": "image/gif",
        ".mp3": "audio/mpeg",
        ".wav": "audio/wav",
        ".md": "text/markdown; charset=utf-8",
        ".csv": "text/csv; charset=utf-8",
        ".json": "application/json; charset=utf-8",
    }.get(suffix.lower(), "application/octet-stream")


def _first_frame_data_uri(
    project: dict[str, Any],
    shot: dict[str, Any],
    *,
    store: StudioStore | None = None,
    project_id: str | None = None,
) -> str | None:
    """首帧血缘：有 firstFrameAssetId 就把它读成 data URI 一起提交。

    读不到就返回 None（**不申报**不存在的首帧），镜头侧仍保留 assetId 供追溯。
    """
    asset_id = shot.get("firstFrameAssetId")
    if shot.get("firstFrameMode") == "none":
        return None
    if not asset_id:
        return None
    asset = next((a for a in project.get("assets") or [] if a.get("id") == asset_id), None)
    if not asset:
        return None
    try:
        resolved_project_id = str(
            project_id if project_id is not None else project.get("id") or ""
        )
        path = (store or StudioStore()).asset_path(resolved_project_id, asset)
        blob = path.read_bytes()
    except Exception as exc:  # noqa: BLE001
        # 按约定仍返回 None（不申报读不到的首帧），但原因要留痕：
        # 路径越界、文件缺失与权限问题在这里长得一模一样，不留日志就无从判断。
        logger.warning(
            "studio 首帧读取失败，按无首帧提交 project=%s shot=%s asset=%s: %s",
            project.get("id"),
            shot.get("id"),
            asset_id,
            exc,
        )
        return None
    import base64

    return f"data:{_media_type(path.suffix)};base64,{base64.b64encode(blob).decode()}"
