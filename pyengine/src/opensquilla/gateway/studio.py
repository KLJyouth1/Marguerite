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
import csv
import hashlib
import json
import logging
import os
import re
import shutil
import subprocess
import time
import uuid
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Awaitable, Callable, Iterable, Sequence

import httpx
from starlette.applications import Starlette
from starlette.requests import Request
from starlette.responses import FileResponse, JSONResponse
from starlette.routing import Route

from opensquilla.gateway import (
    comfyui_routes,
    studio_budget,
    studio_contract,
    studio_edl,
    studio_metrics,
    studio_refs,
    studio_render,
    studio_score,
    studio_workflow,
)
from opensquilla.gateway.config import GatewayConfig
from opensquilla.gateway.origin_guard import (
    forbidden_origin_response,
    request_origin_allowed,
)
from opensquilla.gateway.studio_contract import NODE_PENDING, NodeContract

SCHEMA_VERSION = 2
# v1 没有 sequence；读取/保存时由 shots + selectedClipAssetId 派生，不强制重写旧文件。
MIN_SUPPORTED_SCHEMA_VERSION = 1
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

    def load(self, project_id: str, *, normalize_edl: bool = True) -> dict[str, Any]:
        path = self.project_path(project_id)
        if not path.is_file():
            raise FileNotFoundError(project_id)
        data = json.loads(path.read_text(encoding="utf-8"))
        if not isinstance(data, dict):
            raise StudioValidationError(["project must be a JSON object"])
        # 旧项目没有这个字段：读取时就按内容派生，不靠前端猜。
        if not data.get("continuityStatus"):
            data["continuityStatus"] = _continuity_status(data)
        # GET/API 需要统一 EDL；锁内比较 revision 时必须保留磁盘原始快照，
        # 否则旧 v1 项目会因内存派生 sequence 被误判成另一版内容。
        if normalize_edl:
            studio_edl.normalize_project_sequence(data)
        return data

    def save(self, project: dict[str, Any]) -> dict[str, Any]:
        project = dict(project)
        project["updatedAt"] = _now_iso()
        project["schemaVersion"] = SCHEMA_VERSION
        studio_edl.normalize_project_sequence(project)
        project.pop("baseRevision", None)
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
            "sequence": studio_edl.create_sequence(),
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


def validate_project(
    payload: dict[str, Any],
    *,
    media_exists: studio_edl.MediaExists | None = None,
) -> None:
    errors: list[str] = []
    if not isinstance(payload, dict):
        raise StudioValidationError(["项目必须是 JSON 对象"])
    if "schemaVersion" not in payload:
        # 更旧的项目可能连 schemaVersion 都没有；按 v1 迁移，而不是拒绝打开。
        payload["schemaVersion"] = MIN_SUPPORTED_SCHEMA_VERSION
    schema_version = payload.get("schemaVersion")
    if schema_version not in {MIN_SUPPORTED_SCHEMA_VERSION, SCHEMA_VERSION}:
        errors.append(
            f"schemaVersion 必须是 {MIN_SUPPORTED_SCHEMA_VERSION} 或 {SCHEMA_VERSION}"
        )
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
    raw_sequence = payload["sequence"] if "sequence" in payload else payload.get("edl")
    errors.extend(
        studio_edl.validate_sequence(
            raw_sequence,
            assets,
            shots,
            media_exists=media_exists,
        )
    )
    # 校验使用原始 EDL，避免先规范化导致 tracks 类型错误等原始证据被丢掉。
    studio_edl.normalize_project_sequence(payload)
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
    #: 档案声明的视频参数（`capabilities.video_params`）：多图参考通道、价目等能力
    #: 从这里读，**不在代码里猜厂商 API**。
    video_params: dict[str, Any] = field(default_factory=dict)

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
        video_params=dict(params) if isinstance(params, dict) else {},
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


#: 错误码 → 失败标签（预算的「连续同类失败」停止条件按标签计数，调研 §3.6）。
_FAILURE_LABELS = {
    "PROJECT_INVALID": "project-invalid",
    "PROVIDER_UNAVAILABLE": "provider-config",
    "PROVIDER_MISSING_KEY": "provider-key",
    "PROVIDER_HTTP_ERROR": "provider-4xx",
    "PROVIDER_BAD_RESPONSE": "provider-response",
    "PROVIDER_STATUS_ERROR": "provider-status",
    "PROVIDER_BAD_RESULT": "provider-result",
    "PROVIDER_TASK_FAILED": "upstream-failed",
    "NETWORK_ERROR": "network",
    "JOB_TIMEOUT": "timeout",
    "DOWNLOAD_FAILED": "download",
    "CANCELLED": "cancelled",
    "JOB_INTERRUPTED": "interrupted",
    "RETRY_BUDGET_EXCEEDED": "budget",
    "REFERENCE_UNSUPPORTED": "reference-unsupported",
    "GENERATION_FAILED": "unknown",
}

#: provider 未声明价目时的兜底口径（不编价格：`basis=unknown`，usd 记 0）。
_BILLED_SECONDS_FALLBACK = float(VIDEO_LIMITS["clipSeconds"])


def _failure_label(code: str) -> str:
    return _FAILURE_LABELS.get(str(code or ""), str(code or "unknown").lower())


def _billed_seconds(job: dict[str, Any], asset: dict[str, Any] | None = None) -> float:
    """计费秒数口径：产物实测时长 > 请求时长 > 规格兜底（10s）。

    三种来源在 `cost.secondsBasis` 里区分，界面与台账不能把兜底值当实测值展示。
    """
    if asset and asset.get("durationSec"):
        try:
            return max(0.0, float(asset["durationSec"]))
        except (TypeError, ValueError):
            pass
    body = ((job.get("request") or {}).get("body") or {})
    for key in ("duration",):
        if body.get(key) is not None:
            try:
                return max(0.0, float(body[key]))
            except (TypeError, ValueError):
                pass
    return _BILLED_SECONDS_FALLBACK


def _pricing_hint(provider: "VideoProvider") -> dict[str, Any]:
    """记账要用的 provider 侧口径（落在任务上，供后续成功/失败两条路复用）。

    只挑**价目相关**键与端点地址：整份 `video_params` 里是请求参数（可能带内部地址、
    开关、别的路由信息），不该进成本台账，也不该被写进项目 JSON 发布出去。
    """
    params = provider.video_params if isinstance(provider.video_params, dict) else {}
    picked: dict[str, Any] = {
        key: params[key]
        for key in (*studio_budget.DECLARED_RATE_KEYS, *studio_budget.ALIAS_MODEL_KEYS)
        if key in params
    }
    for nested in ("pricing", "price", "cost"):
        block = params.get(nested)
        if isinstance(block, dict):
            inner = {
                key: block[key]
                for key in (*studio_budget.DECLARED_RATE_KEYS, *studio_budget.ALIAS_MODEL_KEYS)
                if key in block
            }
            if inner:
                picked[nested] = inner
    return {"baseUrl": provider.base_url, "videoParams": picked}


def _apply_cost_and_circuit(
    project: dict[str, Any],
    job: dict[str, Any],
    *,
    status: str,
    asset: dict[str, Any] | None = None,
) -> None:
    """把一次尝试记进本地成本台账并推进熔断计数（provider 未知时如实标 unknown）。"""
    provider_id = str(job.get("providerId") or "")
    model = str(job.get("providerModel") or "")
    hint = job.get("pricingHint") if isinstance(job.get("pricingHint"), dict) else {}
    hint_params = hint.get("videoParams") if isinstance(hint.get("videoParams"), dict) else {}
    job["failureLabel"] = _failure_label(job.get("errorCode") or "") if status != "succeeded" else ""
    seconds = _billed_seconds(job, asset)
    body = (job.get("request") or {}).get("body") or {}
    cost = studio_budget.record_attempt(
        provider_id=provider_id or "unknown",
        model=model,
        seconds=seconds,
        status=status,
        prompt=str(job.get("prompt") or ""),
        refs=(job.get("references") or {}).get("sentIds") or [],
        params={key: value for key, value in body.items() if key not in {"image", "prompt"}},
        base_url=str(hint.get("baseUrl") or ""),
        video_params=hint_params or None,
    )
    if not provider_id:
        cost["basis"] = "unknown"
        cost["usd"] = 0.0
        cost["note"] = "提交前就失败（没拿到 provider），本次不记成本：" + str(cost.get("note") or "")
    cost["secondsBasis"] = (
        "asset-probe" if asset and asset.get("durationSec")
        else "request" if (job.get("request") or {}).get("body", {}).get("duration") is not None
        else "fallback-advisory"
    )
    job["cost"] = cost
    if provider_id:
        studio_budget.circuit_observe(project, provider_id, ok=(status == "succeeded"))


def _reference_plan(
    project: dict[str, Any],
    shot: dict[str, Any] | None,
    provider: VideoProvider,
    *,
    store: StudioStore,
    project_id: str,
) -> dict[str, Any]:
    """参考图进请求的完整决策：能力 → 收集 → 换算 → 留痕（**不含 base64**）。

    `reject` 非空表示「镜头声明必须有参考图进请求，但通道做不到」，调用方据此失败并
    把原因原样交给界面；否则按诚实降级继续（参考图只进提示词文本锚点）。
    """
    capability = studio_refs.resolve_reference_capability(
        model=provider.model,
        profile_id=provider.profile_id,
        video_params=provider.video_params,
        options=studio_options(),
    )
    limit = int(capability.get("maxImages") or 0) or None
    collected = studio_refs.collect_reference_assets(project, shot or {}, limit=limit)
    assets = {
        str(asset.get("id")): asset
        for asset in (project.get("assets") or [])
        if isinstance(asset, dict)
    }

    def _asset_path(ref: dict[str, Any]) -> Path:
        return store.asset_path(project_id, assets.get(str(ref.get("assetId"))) or {})

    sent: list[dict[str, Any]] = []
    dropped: list[dict[str, Any]] = []
    if collected["items"]:
        if capability.get("supported"):
            built = studio_refs.build_reference_payload(
                collected["items"], capability, asset_path=_asset_path
            )
            sent, dropped = built["sent"], built["dropped"]
        else:
            dropped = [
                {
                    "assetId": item["assetId"],
                    "role": item["role"],
                    "reason": str(capability.get("reason") or "通道未声明多图参考"),
                }
                for item in collected["items"]
            ]
    required = bool(
        (shot or {}).get("requireReferenceImages")
        or (project.get("settings") or {}).get("requireReferenceImages")
    )
    reject = ""
    if required and collected["items"] and not sent:
        reject = (
            f"镜头要求必须注入参考图，但当前通道没有可用参考："
            f"{dropped[0]['reason'] if dropped else '参考资产都不可用'}"
        )
    roles: dict[str, int] = {}
    for item in sent:
        roles[str(item.get("role") or "reference")] = roles.get(str(item.get("role") or "reference"), 0) + 1
    report = {
        "declared": collected["declared"],
        "requested": len(collected["items"]),
        "overflow": collected["overflow"],
        "missing": collected["missing"],
        "sent": len(sent),
        "sentIds": [item.get("assetId") for item in sent],
        "roles": roles,
        "dropped": [
            {key: value for key, value in item.items() if key != "dataUri"}
            for item in dropped
        ],
        "capability": dict(capability),
        "required": required,
        "note": (
            str(capability.get("note") or "")
            if sent
            else str(capability.get("reason") or "本镜没有可用参考图")
        ),
    }
    return {"capability": capability, "sent": sent, "report": report, "reject": reject}


def _redact_data_uris(value: Any, *, path: str = "", hits: list[str] | None = None) -> Any:
    """把 base64 载荷换成可读摘要（项目文件里不放几 MB 的 data URI，快照仍能核对）。"""
    hits = hits if hits is not None else []
    if isinstance(value, str):
        if value.startswith("data:") and len(value) > 200:
            digest = hashlib.sha256(value.encode("utf-8")).hexdigest()[:16]
            hits.append(path or "body")
            return f"<data-uri {len(value)} bytes sha256={digest}>"
        if value.startswith("http") and len(value) > 400:
            hits.append(path or "body")
            return f"<url {len(value)} bytes sha256={hashlib.sha256(value.encode()).hexdigest()[:16]}>"
        return value
    if isinstance(value, dict):
        return {
            key: _redact_data_uris(item, path=f"{path}.{key}", hits=hits)
            for key, item in value.items()
        }
    if isinstance(value, list):
        return [
            _redact_data_uris(item, path=f"{path}[{index}]", hits=hits)
            for index, item in enumerate(value)
        ]
    return value


def _request_snapshot(
    provider: VideoProvider, body: dict[str, Any], refs: dict[str, Any] | None
) -> dict[str, Any]:
    """落库的请求快照：结构与真实发出的一致，载荷换成摘要并说明。"""
    hits: list[str] = []
    snapshot = _redact_data_uris(body, path="body", hits=hits)
    # 参考通道字段名要从能力块里取（capability 是 dict；早先写成 str(...) 后再 .get
    # 必然 AttributeError，整条生成链路在提交成功后崩在这里）。
    capability = (refs or {}).get("capability")
    capability = dict(capability) if isinstance(capability, dict) else {}
    ref_field = str(capability.get("field") or "")
    return {
        "url": provider.url,
        "model": provider.model,
        "body": snapshot,
        "redacted": hits,
        "redactNote": (
            "载荷字段按 sha256 摘要留痕（base64 不进项目文件）；"
            "需要原始请求请看 job.references 与资产血缘"
            if hits
            else "本次请求体不含需要脱敏的载荷"
        ),
        "referenceFields": sorted(key for key in body if ref_field and key == ref_field),
    }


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

        # 预算闸 + 熔断（工单 #38 缺口 4）：即使有人绕过 create_job/retry 直投任务，
        # 触顶的镜头/项目也不会再花一次钱。拒绝时把口径与出路原样写进 errorMessage。
        gate = studio_budget.evaluate_retry(
            project, shot, job, provider_id=provider.profile_id
        )
        if not gate.get("allowed") and not job.get("budgetOverride"):
            await self._fail(
                project_id,
                job_id,
                "RETRY_BUDGET_EXCEEDED",
                f"[{gate.get('level')}] {gate.get('reason')}"
                f"（已用 {gate.get('used')} / 上限 {gate.get('limit')}）。出路："
                + "；".join(gate.get("suggestions") or [])
                + "。确要继续请人工提高 project.budget 或带 budgetOverride 提交。",
            )
            return

        # 参考图进请求（工单 #38 缺口 1）：能力由 provider 侧声明，没声明就不猜字段。
        refs = _reference_plan(project, shot, provider, store=self.store, project_id=project_id)
        if refs["reject"]:
            await self._fail(project_id, job_id, "REFERENCE_UNSUPPORTED", refs["reject"])
            return

        await self._mark(
            project_id,
            job_id,
            status="running",
            startedAt=_now_iso(),
            progress=5,
            providerId=provider.profile_id,
            providerModel=provider.model,
            pricingHint=_pricing_hint(provider),
            references=refs["report"],
            budget={
                "level": gate.get("level"),
                "used": gate.get("used"),
                "limit": gate.get("limit"),
                "checks": gate.get("checks") or [],
                "shotMaxAttempts": (gate.get("budget") or {}).get("shotMaxAttempts"),
                "projectMaxUsd": (gate.get("budget") or {}).get("projectMaxUsd"),
                "override": bool(job.get("budgetOverride")),
            },
        )
        body = self._request_body(provider, job, shot, refs=refs)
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
                    request=_request_snapshot(provider, body, refs),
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
        self,
        provider: VideoProvider,
        job: dict[str, Any],
        shot: dict[str, Any] | None,
        *,
        refs: dict[str, Any] | None = None,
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
        # 多图参考（工单 #38 缺口 1）：只有 provider 侧声明了通道才写字段。
        if refs and refs.get("sent"):
            injected = studio_refs.inject_into_body(
                body, refs["sent"], refs.get("capability") or {}
            )
            refs["report"]["injected"] = injected
        declared = (provider.video_params or {}).get("extraParams")
        if isinstance(declared, dict):
            # 档案声明的附加参数原样带上（例如 draft/high 档位），不自行发明字段。
            for key, value in declared.items():
                body.setdefault(str(key), value)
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
            # 成本与熔断照实记：失败也可能扣钱（provider 计费口径见 cost.billingOnFailure）。
            _apply_cost_and_circuit(project, job, status="failed")
            job.setdefault("log", []).append({"at": _now_iso(), "message": f"{code}: {message}"})
            job["log"] = job["log"][-40:]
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
            _apply_cost_and_circuit(project, job, status="succeeded", asset=asset)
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
# 必须使用相对/可解析路径：写死作者本机盘符会让 clone 后的审片必失败 —— AGENTS §4
# 「作者本机路径随代码发布」的实例（工单 #36 缺口 TOP2）。
#
# 2026-12-03 许可复核（工单 #38 · T4b）：`pyengine/vendor/review-kit/` 是作者本机项目的
# 逐字副本，**目录内没有任何许可声明**（无 LICENSE / 无 SPDX 头 / README 只自述来源）。
# 在许可确认之前，仓库不把这份副本绑成默认执行体：默认只找**配置指定的外部量具**
# （环境变量或 provider.json），要用仓内副本必须显式开启。缺量具时审片走诚实降级
# （`available: false` + 说明），不会把「没跑量具」说成「审片通过」。
VENDORED_REVIEW_KIT_DIR = Path(__file__).resolve().parents[3] / "vendor" / "review-kit"
#: 仓内副本的许可状态（界面据此显示「许可未确认」，不装作它是随仓库正常发布的依赖）。
VENDORED_REVIEW_KIT_LICENSE = "unverified"
#: 显式启用仓内副本的开关（环境变量 / provider.json `useVendoredReviewKit`）。
VENDORED_REVIEW_KIT_ENV = "MARGUERITE_REVIEW_KIT_USE_VENDORED"
#: 历史默认值（保留名字给外部引用；取值仍是仓库相对路径，不指向任何人的本机）。
DEFAULT_REVIEW_KIT_DIR = VENDORED_REVIEW_KIT_DIR
#: MediaPipe 权重不入库（12 MB 二进制），缺文件时量具自身降级并标 UNVERIFIED。
REVIEW_KIT_MODEL_FILES = ("face_landmarker.task", "hand_landmarker.task")
#: 额外搜索位置（环境变量 / provider.json 之外的本机常用处）。
_REVIEW_KIT_EXTRA_ENV = "MARGUERITE_REVIEW_KIT_SEARCH"


def _vendored_review_kit_enabled(options: dict[str, Any] | None = None) -> bool:
    """仓内 vendored 副本是否被显式启用（默认关闭：许可未确认，不硬绑）。"""
    flags = ("1", "true", "yes", "on")
    raw = os.environ.get(VENDORED_REVIEW_KIT_ENV, "").strip().lower() or str(
        (options or studio_options()).get("useVendoredReviewKit") or ""
    ).strip().lower()
    return raw in flags


def _review_kit_candidates() -> list[Path]:
    options = studio_options()
    raw = (
        os.environ.get("MARGUERITE_REVIEW_KIT", "").strip()
        or str(options.get("reviewKitDir") or "").strip()
    )
    out: list[Path] = []
    if raw:
        out.append(Path(raw).expanduser())
    for extra in os.environ.get(_REVIEW_KIT_EXTRA_ENV, "").split(os.pathsep):
        if extra.strip():
            out.append(Path(extra.strip()).expanduser())
    if _vendored_review_kit_enabled(options):
        out.append(VENDORED_REVIEW_KIT_DIR)
        out.append(VENDORED_REVIEW_KIT_DIR.parent.parent / "review-kit")  # 兼容旧布局
    deduped: list[Path] = []
    for path in out:
        if path not in deduped:
            deduped.append(path)
    return deduped


def review_kit_paths() -> tuple[Path, Path] | str:
    """返回 (kit_dir, review_kit.py)；找不到就返回**搜过哪些路径**的说明，不假装能跑。"""
    searched: list[str] = []
    for kit_dir in _review_kit_candidates():
        kit = kit_dir / "review_kit.py"
        searched.append(str(kit))
        if kit.is_file():
            return kit_dir, kit
    hint = (
        "仓库内 pyengine/vendor/review-kit/ 已就位，但它的许可未确认，默认不启用："
        f"确认许可后再设 {VENDORED_REVIEW_KIT_ENV}=1（或 provider.json 的 "
        "useVendoredReviewKit=true）。"
        if not _vendored_review_kit_enabled()
        and (VENDORED_REVIEW_KIT_DIR / "review_kit.py").is_file()
        else "仓内没有（或未启用）vendored 副本。"
    )
    return (
        "未找到审片量具 review_kit.py。已搜索："
        + (" | ".join(searched) if searched else "（未配置任何外部目录）")
        + "。"
        + hint
        + "要接通请设 MARGUERITE_REVIEW_KIT 或 provider.json 的 reviewKitDir，"
        "审片在没有量具时按 UNVERIFIED 降级，不会假装通过。"
    )


def review_model_dir(kit_dir: Path | None = None) -> tuple[Path | None, str]:
    """量具的 MediaPipe 权重目录：`(路径, 口径说明)`；找不到返回 (None, 说明)。"""
    options = studio_options()
    raw = (
        os.environ.get("MARGUERITE_REVIEW_KIT_MODELS", "").strip()
        or str(options.get("reviewModelDir") or "").strip()
    )
    candidates: list[Path] = []
    if raw:
        candidates.append(Path(raw).expanduser())
    if kit_dir is not None:
        candidates.append(kit_dir / "models")
    if _vendored_review_kit_enabled(options):
        candidates.append(VENDORED_REVIEW_KIT_DIR / "models")
    for candidate in candidates:
        if candidate.is_dir() and any(
            (candidate / name).is_file() for name in REVIEW_KIT_MODEL_FILES
        ):
            return candidate, f"检测到权重文件：{candidate}"
    return (
        None,
        "未安装 MediaPipe 权重（face/hand_landmarker.task，不随仓库发布）："
        "量具将按 Haar/无色相降级并在报告里标 UNVERIFIED；"
        "需要完整读数请用 MARGUERITE_REVIEW_KIT_MODELS 指向已有目录"
        "（或启用 vendored 副本后放进其 models/ 子目录）",
    )


def _review_kit_status() -> dict[str, Any]:
    """审片量具可得性（界面据此显示「量具未安装」而不是审片时才报错）。"""
    vendored_enabled = _vendored_review_kit_enabled()
    kit = review_kit_paths()
    base = {
        "vendoredPresent": (VENDORED_REVIEW_KIT_DIR / "review_kit.py").is_file(),
        "vendoredEnabled": vendored_enabled,
        "vendoredLicense": VENDORED_REVIEW_KIT_LICENSE,
        "vendoredNote": (
            "仓内 pyengine/vendor/review-kit/ 副本无许可声明，默认不启用；"
            f"确认许可后可用 {VENDORED_REVIEW_KIT_ENV}=1 或 provider.json 的 "
            "useVendoredReviewKit 打开，外部量具请直接用 reviewKitDir。"
        ),
    }
    if isinstance(kit, str):
        return {
            "available": False,
            "reason": kit,
            "searched": [str(p) for p in _review_kit_candidates()],
            **base,
        }
    kit_dir, kit_script = kit
    models_dir, models_note = review_model_dir(kit_dir)
    return {
        "available": True,
        "dir": str(kit_dir),
        "script": str(kit_script),
        "vendoredInUse": vendored_enabled and Path(kit_dir) == VENDORED_REVIEW_KIT_DIR,
        "modelDir": str(models_dir) if models_dir else None,
        "modelNote": models_note,
        "python": _review_python(),
        "pythonResolved": shutil.which(_review_python()) or "",
        **base,
    }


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


def _frames_csv_stats(path: Path) -> dict[str, Any]:
    """读量具自己落的 frames.csv（逐帧 luma/face_sharpness），换成帧统计。

    读不到就返回 `status=unavailable` + 原因：特征层没有读数时**不补一个中间值**。
    """
    if not path.is_file():
        return {"status": "unavailable", "reason": f"量具未产出 {path.name}"}
    try:
        luma: list[float] = []
        sharpness: list[float] = []
        with path.open(newline="", encoding="utf-8", errors="replace") as handle:
            for row in csv.DictReader(handle):
                try:
                    luma.append(float(row.get("luma")))
                except (TypeError, ValueError):
                    continue
                try:
                    sharpness.append(float(row.get("face_sharpness")))
                except (TypeError, ValueError):
                    continue
    except Exception as exc:  # noqa: BLE001
        return {"status": "unavailable", "reason": f"frames.csv 解析失败：{type(exc).__name__}"}
    stats = studio_score.frame_statistics(luma)
    stats["sharpness"] = (
        round(sum(sharpness) / len(sharpness), 4) if sharpness else None
    )
    stats["sharpnessFrames"] = len(sharpness)
    return stats


def _vlm_config() -> dict[str, Any] | None:
    """VLM 通道配置（制片台 provider.json 的 `vlm`，或环境变量）。没配就返回 None。"""
    options = studio_options()
    raw = options.get("vlm") if isinstance(options.get("vlm"), dict) else {}
    base_url = str(raw.get("baseUrl") or os.environ.get("MARGUERITE_VLM_BASE_URL") or "").strip()
    model = str(raw.get("model") or os.environ.get("MARGUERITE_VLM_MODEL") or "").strip()
    if not base_url or not model:
        return None
    key_env = str(raw.get("apiKeyEnv") or "MARGUERITE_VLM_KEY").strip()
    api_key = os.environ.get(key_env, "").strip()
    if not api_key:
        api_key = _read_dotenv_keys(marguerite_home() / ".env").get(key_env, "").strip()
    return {
        "baseUrl": base_url,
        "model": model,
        "apiKeyEnv": key_env,
        "apiKey": api_key,
        "maxImages": int(raw.get("maxImages") or 3),
        "timeoutSec": float(raw.get("timeoutSec") or 120.0),
    }


async def _vlm_findings(out_dir: Path, summary: dict[str, Any]) -> dict[str, Any]:
    """VLM 语义层：有配置就按 checklist 打分，失败/没配置一律如实标注。"""
    config = _vlm_config()
    if config is None:
        return studio_score.vlm_findings(None, configured=False)
    images: list[str] = []
    contact = out_dir / "evidence" / "contact_sheet.jpg"
    if contact.is_file():
        uri = studio_refs.to_data_uri(contact)
        if uri:
            images.append(uri)
    if not images:
        return studio_score.vlm_findings(
            None, configured=True
        ) | {"error": "没有可用的证据帧（contact_sheet.jpg 缺失）"}
    prompt_text = (
        "你是视频质检助手。逐条回答以下问题，只输出 JSON："
        '{"subject":0-1,"action":0-1,"camera":0-1,"artifact":0-1,'
        '"reason":{"subject":"...","action":"...","camera":"...","artifact":"..."}}。'
        "分数表示「达成程度」，看不清就给 0 并在 reason 里写看不清。\n检查项："
        + "；".join(f"{key}：{question}" for key, question in studio_score.VLM_CHECKLIST)
        + "\n提示词要点："
        + _truncate(str((summary.get("promptChecks") or [{}])[0].get("requirement") or ""), 400)
    )
    url = _join_url(config["baseUrl"], "/chat/completions")
    headers = {"Content-Type": "application/json"}
    if config["apiKey"]:
        headers["Authorization"] = f"Bearer {config['apiKey']}"
    payload = {
        "model": config["model"],
        "max_tokens": 300,
        "messages": [
            {
                "role": "user",
                "content": [{"type": "text", "text": prompt_text}]
                + [
                    {"type": "image_url", "image_url": {"url": item}}
                    for item in images[: int(config["maxImages"])]
                ],
            }
        ],
    }
    try:
        async with httpx.AsyncClient(
            timeout=float(config["timeoutSec"]), trust_env=False
        ) as client:
            resp = await client.post(url, json=payload, headers=headers)
        if resp.status_code >= 400:
            return studio_score.vlm_findings(None, configured=True) | {
                "status": "unavailable",
                "error": f"VLM 返回 {resp.status_code}：{_truncate(resp.text, 200)}",
            }
        data = _safe_json(resp)
        content = str(
            ((data.get("choices") or [{}])[0].get("message") or {}).get("content") or ""
        )
        findings = studio_score.vlm_findings(content, configured=True)
        findings["model"] = config["model"]
        findings["frames"] = len(images)
        return findings
    except Exception as exc:  # noqa: BLE001 - 语义层不可用不能拖垮整次审片
        return studio_score.vlm_findings(None, configured=True) | {
            "status": "unavailable",
            "error": f"VLM 调用失败：{type(exc).__name__}",
        }


async def _review_score(summary: dict[str, Any], *, out_dir: Path) -> dict[str, Any]:
    """三层评分汇总（规则 / 特征 / VLM），写进 `asset.review.score`。"""
    rules = studio_score.rule_findings(summary)
    stats = _frames_csv_stats(out_dir / "frames.csv")
    features = studio_score.feature_findings(
        stats if stats.get("status") == "available" else None,
        sharpness=stats.get("sharpness"),
    )
    features["source"] = str(out_dir.name) + "/frames.csv"
    vlm = await _vlm_findings(out_dir, summary)
    score = studio_score.score_candidate(rules=rules, features=features, vlm=vlm)
    score["generatedAt"] = _now_iso()
    score["channels"] = {
        "rules": rules.get("status"),
        "features": features.get("status"),
        "vlm": vlm.get("status"),
    }
    return score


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

        models_dir, models_note = review_model_dir(kit_dir)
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
            kit={
                "dir": str(kit_dir),
                "script": str(kit_script),
                "modelDir": str(models_dir) if models_dir else None,
                "modelNote": models_note,
                "python": _review_python(),
            },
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
        if models_dir is not None:
            cmd += ["--models", str(models_dir)]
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
        # 评分通道（工单 #38 缺口 2）：规则层必得，特征层读量具自己的 frames.csv，
        # VLM 层没配置就标 unavailable —— 不写一个看起来合理的语义分。
        summary["score"] = await _review_score(summary, out_dir=out_dir)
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


_WORKFLOW_STATUS_MAP = {
    studio_contract.NODE_PENDING: "ready",
    studio_contract.NODE_SUCCEEDED: "done",
    studio_contract.NODE_FAILED: "failed",
    studio_contract.NODE_DEGRADED: "done",
    studio_contract.NODE_MANUAL: "failed",
}


def _find_shot(project: dict[str, Any], shot_id: str | None) -> dict[str, Any] | None:
    for shot in project.get("shots") or []:
        if isinstance(shot, dict) and str(shot.get("id")) == str(shot_id):
            return shot
    return None


def _shot_video_assets(project: dict[str, Any], shot_id: str | None) -> list[dict[str, Any]]:
    rows = [
        asset
        for asset in (project.get("assets") or [])
        if isinstance(asset, dict)
        and str(asset.get("kind")) == "video"
        and str((asset.get("lineage") or {}).get("shotId")) == str(shot_id)
    ]
    return sorted(rows, key=lambda item: str(item.get("createdAt") or ""))


def _ordered_shot_clips(project: dict[str, Any]) -> list[dict[str, Any]]:
    """按镜头顺序取「已选片段」，没有选片的镜头回退到最后一条成功产物（并标注来源）。"""
    assets = {str(a.get("id")): a for a in (project.get("assets") or []) if isinstance(a, dict)}
    shots = sorted(
        (s for s in project.get("shots") or [] if isinstance(s, dict)),
        key=lambda s: (int(s.get("index") or 0), str(s.get("createdAt") or "")),
    )
    out: list[dict[str, Any]] = []
    for shot in shots:
        chosen = str(shot.get("selectedClipAssetId") or "")
        if chosen in assets:
            out.append(assets[chosen])
            continue
        rows = _shot_video_assets(project, str(shot.get("id")))
        if rows:
            out.append(rows[-1])
    return out


def _find_workflow_run(project: dict[str, Any], run_id: str) -> dict[str, Any] | None:
    for record in project.get("workflowRuns") or []:
        if isinstance(record, dict) and str(record.get("id")) == str(run_id):
            return record
    return None


def _record_workflow_run(project: dict[str, Any], record: dict[str, Any]) -> None:
    """运行历史 newest-first 保留有限条数（项目文件不能被台账撑爆）。"""
    runs = [item for item in (project.get("workflowRuns") or []) if isinstance(item, dict)]
    runs = [item for item in runs if str(item.get("id")) != str(record.get("id"))]
    runs.insert(0, record)
    project["workflowRuns"] = runs[: studio_workflow.RUN_HISTORY]


def project_fingerprint(project: dict[str, Any]) -> str:
    """项目内容的稳定哈希（只读校验节点的证据值；不是外部副作用 token）。"""
    payload = json.dumps(
        {
            "shots": project.get("shots") or [],
            "scenes": project.get("scenes") or [],
            "continuity": project.get("continuity") or {},
        },
        ensure_ascii=False,
        sort_keys=True,
        default=str,
    )
    return hashlib.sha256(payload.encode("utf-8")).hexdigest()


def declared_contract_ok(project: dict[str, Any]) -> bool:
    """连续性契约是否声明完整（legacy 项目不拦，与 `validate_project` 同口径）。"""
    if _continuity_status(project) != "declared":
        return True
    continuity = project.get("continuity") or {}
    for key in ("characters", "props", "locations"):
        for item in continuity.get(key) or []:
            if isinstance(item, dict) and not (item.get("referenceAssetIds") or []):
                return False
    return True


async def resume_upstream_task(
    project_id: str, job_id: str, *, store: StudioStore | None = None
) -> dict[str, Any]:
    """按 `upstreamTaskId` 复查上游任务并补齐产物（断点续跑的另一半）。

    返回 `{status: succeeded|running|failed|resubmit|provider-unavailable, ...}`。
    上游说「还在跑」就回 running（**不重新提交**）；查不到任务才回 resubmit。
    """
    studio_store = store or StudioStore()
    provider = resolve_video_provider()
    if isinstance(provider, str):
        return {"status": "provider-unavailable", "error": provider}
    try:
        project = studio_store.load(project_id)
    except FileNotFoundError:
        return {"status": "failed", "error": "项目不存在"}
    job = _find_job(project, job_id)
    if job is None:
        return {"status": "failed", "error": "任务不存在"}
    if job.get("provider") == "comfyui":
        return {
            "status": "failed",
            "error": "ComfyUI 任务请使用 /api/studio/projects/{projectId}/comfyui/jobs/{jobId}/sync",
        }
    task_id = str(job.get("upstreamTaskId") or "")
    if not task_id:
        return {"status": "resubmit", "error": "任务没有上游 id，只能重新提交"}
    status_url = _join_url(provider.base_url, f"/v1/videos/{task_id}")
    try:
        async with httpx.AsyncClient(timeout=httpx.Timeout(30.0), trust_env=False) as client:
            resp = await client.get(status_url, headers=_auth_headers(provider))
    except httpx.HTTPError as exc:
        return {"status": "resubmit", "error": f"上游状态查询失败：{type(exc).__name__}"}
    if resp.status_code == 404:
        return {"status": "resubmit", "error": f"上游任务 {task_id} 已不存在"}
    if resp.status_code >= 400:
        return {"status": "failed", "error": f"状态查询返回 {resp.status_code}"}
    data = _safe_json(resp)
    status = str(data.get("status") or "").lower()
    if status in _TERMINAL_OK:
        url = _video_url_of(data, provider.base_url)
        if not url:
            return {"status": "failed", "error": "任务已完成但取不到视频地址"}
        async with httpx.AsyncClient(
            timeout=httpx.Timeout(60.0, read=120.0), trust_env=False
        ) as client:
            try:
                blob = await StudioGeneration(studio_store)._download(client, provider, url)
            except httpx.HTTPError as exc:
                return {"status": "failed", "error": f"取片失败：{type(exc).__name__}"}
        if isinstance(blob, str):
            return {"status": "failed", "error": blob}
        shot = _find_shot(project, job.get("shotId"))
        asset = await StudioGeneration(studio_store)._persist_asset(
            project_id, job, shot, provider, blob, url
        )

        def apply(current: dict[str, Any]) -> None:
            target = _find_job(current, job_id)
            if target is None:
                return
            current.setdefault("assets", []).append(asset)
            target.update(
                status="succeeded",
                progress=100,
                artifactId=asset["id"],
                finishedAt=_now_iso(),
                updatedAt=_now_iso(),
            )
            _apply_cost_and_circuit(current, target, status="succeeded", asset=asset)
            target.setdefault("log", []).append(
                {"at": _now_iso(), "message": f"按上游任务 {task_id} 续跑补齐产物"}
            )
            _set_shot_status(current, target.get("shotId"), "generated")
            _set_workflow(current, target.get("shotId"), "generate", "done", "")
            _set_workflow(current, target.get("shotId"), "asset", "done", "")
            _ensure_canvas_node(current, target.get("shotId"), asset)

        async with studio_store.lock(project_id):
            current = studio_store.load(project_id)
            apply(current)
            current["revision"] = int(current.get("revision") or 0) + 1
            studio_store.save(current)
        return {"status": "succeeded", "assetId": asset["id"], "assetSha256": asset["sha256"]}
    if status in _TERMINAL_FAIL:
        return {"status": "failed", "error": f"上游任务失败：{_truncate(str(data), 240)}"}
    return {"status": "running", "progress": data.get("progress")}


class StudioWorkflow:
    """整条工作流的执行器（工单 #38 缺口 3）：边参与调度、断点可续跑、失败有出路。

    与 `StudioGeneration`/`StudioReview` 的分工：本类只决定「下一步跑哪个节点、
    跑完写什么状态」，媒体副作用一律复用既有实现（画布是编排层，不是第五个执行引擎）。
    """

    #: 单节点等待下游任务的兜底上限（秒）；generate/review 本身就是后台任务。
    WAIT_LIMIT_S = StudioGeneration.JOB_TIMEOUT_S + 180.0
    POLL_S = 2.0

    def __init__(
        self,
        store: StudioStore,
        generation: StudioGeneration,
        review: StudioReview,
    ) -> None:
        self.store = store
        self.generation = generation
        self.review = review
        self.tasks: dict[str, asyncio.Task[None]] = {}

    def start(
        self,
        project_id: str,
        shot_ids: Sequence[str] | None = None,
        *,
        resume_run_id: str = "",
        max_requeues: int = studio_workflow.DEFAULT_MAX_REQUEUES,
    ) -> tuple[str, str]:
        """返回 (run_id, 错误说明)。图校验不过就不跑（0 静默失败）。"""
        try:
            project = self.store.load(project_id)
        except FileNotFoundError:
            return "", "项目不存在"
        except StudioValidationError as exc:
            return "", exc.errors[0]
        shots = [str(s.get("id")) for s in (project.get("shots") or []) if s.get("id")]
        targets = [str(s) for s in (shot_ids or []) if str(s)] or shots
        if not targets:
            return "", "项目里还没有镜头，工作流无可执行节点"
        unknown = [shot for shot in targets if shot not in shots]
        if unknown:
            return "", f"镜头不存在：{unknown}"
        graphs = [studio_workflow.graph_from_project(project, shot) for shot in targets]
        broken = [graph.shot_id for graph in graphs if graph.issues]
        if broken:
            return "", "工作流图校验未通过：" + "; ".join(
                f"{graph.shot_id}:{issue.kind}" + (f"({issue.node})" if issue.node else "")
                for graph in graphs
                for issue in graph.issues
            )
        run_id = _new_id("wr")
        seed: dict[str, dict[str, dict[str, Any]]] = {}
        prior: dict[str, dict[str, Any]] = {}
        if resume_run_id:
            record = _find_workflow_run(project, resume_run_id)
            if record is None:
                return "", f"找不到要续跑的运行：{resume_run_id}"
            for shot_id, entry in (record.get("shots") or {}).items():
                seed[str(shot_id)] = dict(entry.get("states") or {})
                prior[str(shot_id)] = dict(entry.get("requeues") or {})
            run_id = resume_run_id
        task = asyncio.create_task(
            self._run(project_id, run_id, graphs, seed=seed, prior=prior, max_requeues=max_requeues)
        )
        self.tasks[run_id] = task
        task.add_done_callback(lambda _t: self.tasks.pop(run_id, None))
        return run_id, ""

    async def _mutate(self, project_id: str, fn: Callable[[dict[str, Any]], None]) -> dict[str, Any]:
        async with self.store.lock(project_id):
            project = self.store.load(project_id)
            fn(project)
            project["revision"] = int(project.get("revision") or 0) + 1
            return self.store.save(project)

    async def _run(
        self,
        project_id: str,
        run_id: str,
        graphs: list[studio_workflow.ShotGraph],
        *,
        seed: dict[str, dict[str, dict[str, Any]]],
        prior: dict[str, dict[str, Any]],
        max_requeues: int,
    ) -> None:
        async with self.store.lock(project_id):
            try:
                project = self.store.load(project_id)
            except FileNotFoundError:
                return
            _record_workflow_run(
                project,
                {
                    "id": run_id,
                    "status": "running",
                    "startedAt": _now_iso(),
                    "shots": {
                        graph.shot_id: {
                            "graph": graph.to_payload(),
                            "states": seed.get(graph.shot_id) or {},
                            "requeues": prior.get(graph.shot_id) or {},
                            "trace": [],
                        }
                        for graph in graphs
                    },
                },
            )
            project["revision"] = int(project.get("revision") or 0) + 1
            self.store.save(project)

        dispatch = self._make_dispatch(project_id, run_id, graphs)
        try:
            result = await studio_workflow.execute_run(
                run_id=run_id,
                graphs=graphs,
                dispatch=dispatch,
                states=seed,
                requeues=prior,
                max_requeues=max_requeues,
            )
        except Exception as exc:  # noqa: BLE001 - 执行器崩了也要落一条诚实的运行记录
            await self._mutate(
                project_id,
                lambda project: _record_workflow_run(
                    project,
                    {
                        "id": run_id,
                        "status": "failed",
                        "startedAt": _now_iso(),
                        "finishedAt": _now_iso(),
                        "error": f"{type(exc).__name__}: {exc}",
                        "shots": {},
                    },
                ),
            )
            return
        external = {
            shot_id: {
                node_id: str(state.get("externalTaskId") or "")
                for node_id, state in (entry.get("states") or {}).items()
                if state.get("externalTaskId")
            }
            for shot_id, entry in (result.get("shots") or {}).items()
        }
        resume = {
            shot_id: studio_contract.resume_actions(
                entry.get("states") or {}, external.get(shot_id) or {},
                list((entry.get("graph") or {}).get("order") or []),
            )
            for shot_id, entry in (result.get("shots") or {}).items()
        }
        result["resume"] = {shot_id: rows for shot_id, rows in resume.items() if rows}

        def apply(project: dict[str, Any]) -> None:
            record = {
                **result,
                "startedAt": (
                    next(
                        (
                            item.get("startedAt")
                            for item in project.get("workflowRuns") or []
                            if item.get("id") == run_id
                        ),
                        _now_iso(),
                    )
                ),
            }
            _record_workflow_run(project, record)
            for graph in graphs:
                entry = (result.get("shots") or {}).get(graph.shot_id) or {}
                states = entry.get("states") or {}
                for node in graph.nodes:
                    state = states.get(node.id) or {}
                    status = _WORKFLOW_STATUS_MAP.get(
                        str(state.get("status") or NODE_PENDING), "idle"
                    )
                    _set_workflow(project, graph.shot_id, node.kind, status, str(state.get("error") or ""))

        try:
            await self._mutate(project_id, apply)
        except FileNotFoundError:
            return

    # -- 节点派发 -----------------------------------------------------------
    def _make_dispatch(
        self, project_id: str, run_id: str, graphs: list[studio_workflow.ShotGraph]
    ) -> Callable[[NodeContract, dict[str, Any]], Awaitable[studio_workflow.DispatchResult]]:
        async def dispatch(
            node: NodeContract, ctx: dict[str, Any]
        ) -> studio_workflow.DispatchResult:
            handler = self._HANDLERS.get(str(node.kind))
            if handler is None:
                return studio_workflow.DispatchResult.failure(
                    "EXECUTOR_UNAVAILABLE", f"阶段 {node.kind} 没有登记执行器"
                )
            return await handler(self, project_id, run_id, node, ctx)

        return dispatch

    async def _node_validate(
        self, project_id: str, run_id: str, node: NodeContract, ctx: dict[str, Any]
    ) -> studio_workflow.DispatchResult:
        """script/shot/prompt/continuity/sound：只读校验，证据 = 项目内容哈希。"""
        project = self.store.load(project_id)
        shot = _find_shot(project, node.shot_id)
        if shot is None:
            return studio_workflow.DispatchResult.failure("SHOT_MISSING", "镜头不存在")
        try:
            validate_project(project)
        except StudioValidationError as exc:
            return studio_workflow.DispatchResult.failure("PROJECT_INVALID", "；".join(exc.errors[:6]))
        kind = node.kind
        if kind == "script":
            if not str(shot.get("action") or "").strip() and not str(shot.get("title") or "").strip():
                return studio_workflow.DispatchResult.failure(
                    "SCRIPT_EMPTY", "镜头没有正文/标题，剧本阶段无内容可用"
                )
        elif kind == "prompt":
            versions = shot.get("promptVersions") or []
            active = str(shot.get("activePromptVersionId") or "")
            if not versions:
                return studio_workflow.DispatchResult.failure(
                    "PROMPT_MISSING", "还没有提示词版本（先在提示词面板保存一版）"
                )
            if active:
                hit = next((v for v in versions if v.get("id") == active), None)
                if hit is None:
                    return studio_workflow.DispatchResult.failure(
                        "PROMPT_VERSION_MISSING", f"激活版本 {active} 不在版本列表里"
                    )
                if not str(hit.get("text") or "").strip():
                    return studio_workflow.DispatchResult.failure(
                        "PROMPT_EMPTY", f"激活版本 {active} 正文为空"
                    )
        elif kind == "sound":
            audio = shot.get("audioPlan")
            if not isinstance(audio, dict):
                return studio_workflow.DispatchResult.failure(
                    "AUDIO_PLAN_MISSING", "四轨声音计划未声明（没有的轨要写 none）"
                )
            missing = sorted(AUDIO_PLAN_KEYS - set(audio))
            if missing:
                return studio_workflow.DispatchResult.failure(
                    "AUDIO_PLAN_INCOMPLETE", f"缺少声音轨 {missing}"
                )
        elif kind == "continuity":
            if not declared_contract_ok(project):
                return studio_workflow.DispatchResult.failure(
                    "CONTINUITY_INCOMPLETE", "连续性契约未声明完整（人物/道具/地点参考资产）"
                )
        return studio_workflow.DispatchResult.success(
            evidence_token=project_fingerprint(project),
            artifact_sha256=project_fingerprint(project),
            stage=kind,
        )

    async def _node_generate(
        self, project_id: str, run_id: str, node: NodeContract, ctx: dict[str, Any]
    ) -> studio_workflow.DispatchResult:
        project = self.store.load(project_id)
        shot = _find_shot(project, node.shot_id)
        if shot is None:
            return studio_workflow.DispatchResult.failure("SHOT_MISSING", "镜头不存在")
        versions = shot.get("promptVersions") or []
        active = str(shot.get("activePromptVersionId") or "")
        version = next((v for v in versions if v.get("id") == active), versions[-1] if versions else None)
        if version is None:
            return studio_workflow.DispatchResult.failure("PROMPT_MISSING", "没有提示词版本，无法生成")
        if ctx.get("action") == "retry":
            gate = studio_budget.evaluate_retry(
                project,
                shot,
                {"shotId": shot.get("id"), "attempts": int(ctx.get("attempt") or 1)},
                provider_id="",
            )
            if not gate.get("allowed"):
                return studio_workflow.DispatchResult.failure(
                    "RETRY_BUDGET_EXCEEDED",
                    f"[{gate.get('level')}] {gate.get('reason')}",
                    suggestions=list(gate.get("suggestions") or []),
                )
        job_id = str(shot.get("currentJobId") or "")
        resume_task = ""
        if ctx.get("action") == "submit" and int(ctx.get("attempt") or 1) == 1:
            # 断点续跑：本镜已有带 upstreamTaskId 的未终态任务时先复查，不重新抽卡。
            existing = _find_job(project, job_id) if job_id else None
            if existing and str(existing.get("status")) in {"interrupted", "running", "queued"}:
                resume_task = str(existing.get("upstreamTaskId") or "")
                if resume_task:
                    resumed = await resume_upstream_task(project_id, job_id, store=self.store)
                    if resumed.get("status") == "succeeded":
                        return studio_workflow.DispatchResult.success(
                            evidence_token=resume_task,
                            artifact_sha256=str(resumed.get("assetSha256") or "") or None,
                            external_task_id=resume_task,
                            resumed=True,
                        )
                    if resumed.get("status") == "running":
                        return await self._await_job(
                            project_id, job_id, evidence=resume_task
                        )
        async with self.store.lock(project_id):
            fresh = self.store.load(project_id)
            target = _find_shot(fresh, node.shot_id)
            if target is None:
                return studio_workflow.DispatchResult.failure(
                    "SHOT_MISSING", "镜头在加锁后已不存在"
                )
            job = {
                "id": _new_id("jb"),
                "shotId": target.get("id"),
                "promptVersionId": version.get("id"),
                "prompt": version.get("text") or "",
                "firstFrameAssetId": (
                    None if target.get("firstFrameMode") == "none" else target.get("firstFrameAssetId")
                ),
                "chainRootId": "",
                "status": "queued",
                "progress": 0,
                "attempts": int(ctx.get("attempt") or 1),
                "createdAt": _now_iso(),
                "updatedAt": _now_iso(),
                "elapsedSec": None,
                "errorCode": "",
                "errorMessage": "",
                "workflowRunId": run_id,
                "log": [{"at": _now_iso(), "message": f"工作流 {run_id} 第 {ctx.get('attempt') or 1} 次提交"}],
            }
            job["chainRootId"] = job["id"]
            if ctx.get("runId"):
                job["budgetOverride"] = bool(ctx.get("budgetOverride"))
            fresh.setdefault("jobs", []).append(job)
            target["currentJobId"] = job["id"]
            target["status"] = "generating"
            _set_workflow(fresh, str(target.get("id")), "generate", "running", "")
            fresh["revision"] = int(fresh.get("revision") or 0) + 1
            self.store.save(fresh)
        self.generation.start(project_id, job["id"])
        return await self._await_job(project_id, job["id"], evidence=None)

    async def _await_job(
        self, project_id: str, job_id: str, *, evidence: str | None
    ) -> studio_workflow.DispatchResult:
        """等一个生成任务到终态（轮询项目文件，不猜进度）。"""
        deadline = time.monotonic() + self.WAIT_LIMIT_S
        while time.monotonic() < deadline:
            await asyncio.sleep(self.POLL_S)
            try:
                project = self.store.load(project_id)
            except FileNotFoundError:
                return studio_workflow.DispatchResult.failure("PROJECT_MISSING", "项目文件已不存在")
            job = _find_job(project, job_id)
            if job is None:
                return studio_workflow.DispatchResult.failure("JOB_MISSING", f"任务 {job_id} 不在项目里")
            status = str(job.get("status") or "")
            if status in {"succeeded", "completed", "success"}:
                asset = next(
                    (a for a in project.get("assets") or [] if a.get("id") == job.get("artifactId")),
                    None,
                )
                return studio_workflow.DispatchResult.success(
                    evidence_token=str(job.get("upstreamTaskId") or job_id),
                    artifact_sha256=str((asset or {}).get("sha256") or "") or None,
                    external_task_id=str(job.get("upstreamTaskId") or "") or None,
                    jobId=job_id,
                )
            if status in {"failed", "cancelled", "canceled", "interrupted"}:
                return studio_workflow.DispatchResult.failure(
                    str(job.get("errorCode") or "JOB_FAILED"),
                    str(job.get("errorMessage") or "任务未成功"),
                    jobId=job_id,
                    attempts=int(job.get("attempts") or 1),
                )
        return studio_workflow.DispatchResult.failure(
            "WORKFLOW_WAIT_TIMEOUT", f"等待任务 {job_id} 超过 {int(self.WAIT_LIMIT_S)}s"
        )

    async def _node_asset(
        self, project_id: str, run_id: str, node: NodeContract, ctx: dict[str, Any]
    ) -> studio_workflow.DispatchResult:
        project = self.store.load(project_id)
        assets = _shot_video_assets(project, node.shot_id)
        if not assets:
            return studio_workflow.DispatchResult.failure(
                "ASSET_MISSING", "本镜还没有可用视频产物（生成阶段未产出）"
            )
        latest = assets[-1]
        return studio_workflow.DispatchResult.success(
            evidence_token=str(latest.get("id")),
            artifact_sha256=str(latest.get("sha256") or "") or None,
            assets=len(assets),
        )

    async def _node_review(
        self, project_id: str, run_id: str, node: NodeContract, ctx: dict[str, Any]
    ) -> studio_workflow.DispatchResult:
        degraded = str(ctx.get("classType") or "") == "review.rules"
        project = self.store.load(project_id)
        shot = _find_shot(project, node.shot_id) or {}
        assets = _shot_video_assets(project, node.shot_id)
        if not assets:
            return studio_workflow.DispatchResult.failure("ASSET_MISSING", "没有可审片的视频资产")
        chosen = next(
            (a for a in assets if a.get("id") == shot.get("selectedClipAssetId")), assets[-1]
        )
        if degraded:
            score = studio_score.score_candidate(
                rules=studio_score.rule_findings(chosen.get("review")),
                features=studio_score.feature_findings(None),
                vlm=studio_score.vlm_findings(None, configured=False),
            )
            score["via"] = "review.rules"
            score["note"] = (
                "量具通道失败后按规则层降级评分：只统计既有 review 读数，"
                "没有读数就是没有读数，不补语义分"
            )

            def apply(project_data: dict[str, Any]) -> None:
                target = next(
                    (a for a in project_data.get("assets") or [] if a.get("id") == chosen.get("id")),
                    None,
                )
                if target is not None:
                    target.setdefault("review", {})["score"] = score

            await self._mutate(project_id, apply)
            return studio_workflow.DispatchResult.success(
                evidence_token=f"review.rules:{chosen.get('id')}",
                artifact_sha256=str(chosen.get("sha256") or "") or None,
                degraded=True,
            )
        run_id_review = self.review.start(project_id, str(chosen.get("id")))
        deadline = time.monotonic() + StudioReview.TIMEOUT_S + 60.0
        while time.monotonic() < deadline:
            await asyncio.sleep(self.POLL_S)
            fresh = self.store.load(project_id)
            asset = next((a for a in fresh.get("assets") or [] if a.get("id") == chosen.get("id")), None)
            review = (asset or {}).get("review") or {}
            if review.get("status") == "succeeded" and review.get("runId") == run_id_review:
                return studio_workflow.DispatchResult.success(
                    evidence_token=str(run_id_review),
                    artifact_sha256=str(review.get("specSha256") or asset.get("sha256") or "") or None,
                    verdict=str(((review.get("verdict") or {}).get("code")) or ""),
                    scoreRank=(review.get("score") or {}).get("rank"),
                )
            if review.get("status") == "failed" and review.get("runId") == run_id_review:
                return studio_workflow.DispatchResult.failure(
                    "REVIEW_FAILED", str(review.get("error") or "审片失败")
                )
        return studio_workflow.DispatchResult.failure(
            "REVIEW_TIMEOUT", f"审片超过 {int(StudioReview.TIMEOUT_S)}s 未回写结论"
        )

    async def _node_canvas(
        self, project_id: str, run_id: str, node: NodeContract, ctx: dict[str, Any]
    ) -> studio_workflow.DispatchResult:
        """合成阶段：按已选片段拼接（复用 `_ffmpeg_concat`，不重实现导出）。"""
        project = self.store.load(project_id)
        selected = [
            asset
            for asset in _ordered_shot_clips(project)
            if asset.get("id")
        ]
        if not selected:
            return studio_workflow.DispatchResult.failure(
                "CANVAS_EMPTY", "没有已选片段，拼接不出成片（先在资产库里选片）"
            )
        target = self.store.projects / project_id / "canvas" / f"{run_id}.mp4"
        sources: list[Path] = []
        for asset in selected:
            try:
                sources.append(self.store.asset_path(project_id, asset))
            except StudioValidationError:
                continue
        error = await asyncio.to_thread(_ffmpeg_concat, sources, target)
        if error:
            return studio_workflow.DispatchResult.failure("CONCAT_FAILED", error)
        digest = hashlib.sha256(target.read_bytes()).hexdigest()
        return studio_workflow.DispatchResult.success(
            evidence_token=f"ffmpeg:{target.name}",
            artifact_sha256=digest,
            clips=len(sources),
            relPath=str(target.relative_to(self.store.projects)),
        )

    _HANDLERS: dict[str, Any] = {
        "script": _node_validate,
        "shot": _node_validate,
        "prompt": _node_validate,
        "continuity": _node_validate,
        "sound": _node_validate,
        "generate": _node_generate,
        "asset": _node_asset,
        "review": _node_review,
        "canvas": _node_canvas,
    }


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
            # ComfyUI has its own prompt_id/queue/history recovery semantics.
            # Never mark it through the muse2api-specific resume path here.
            if job.get("provider") == "comfyui":
                continue
            if job.get("status") not in {"queued", "running"}:
                continue
            now = _now_iso()
            # 续跑凭据（工单 #38）：有 upstreamTaskId 的中断任务可以先复查上游，
            # 不必重新提交一次同样的生成。文案保持原样，界面无需改判定。
            resumable = bool(str(job.get("upstreamTaskId") or ""))
            job.update(
                status="interrupted",
                updatedAt=now,
                errorCode="JOB_INTERRUPTED",
                errorMessage="进程重启：任务已中断，可重试",
                resumable=resumable,
                resumeHint=(
                    f"有上游任务 {job.get('upstreamTaskId')}：可用 "
                    f"POST /api/studio/jobs/{job.get('id')}/resume?projectId={project_id} 复查续跑"
                    if resumable
                    else "没有上游任务 id，只能重新提交"
                ),
            )
            job.setdefault("log", []).append(
                {"at": now, "message": "进程重启：任务已中断，可重试"}
            )
            _set_shot_status(project, job.get("shotId"), "failed")
            _set_workflow(project, job.get("shotId"), "generate", "failed", "JOB_INTERRUPTED")
            recovered += 1
            changed = True
        # 工作流运行同样不假装在跑：进程重启后标 interrupted，续跑由 resumeRunId 决定。
        for record in project.get("workflowRuns") or []:
            if isinstance(record, dict) and record.get("status") == "running":
                record["status"] = "interrupted"
                record["finishedAt"] = _now_iso()
                record["stop"] = {
                    "decision": "stop",
                    "reason": "process-restarted",
                    "detail": "进程重启：运行中断，可带 resumeRunId 续跑（已成功节点不重跑）",
                }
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
    studio_render.recover_interrupted_renders(studio_store)
    runner = generation or StudioGeneration(studio_store)
    reviewer = StudioReview(studio_store)
    workflows = StudioWorkflow(studio_store, runner, reviewer)
    renderer = studio_render.SequenceRenderService(studio_store)

    def guarded(request: Request) -> JSONResponse | None:
        if not request_origin_allowed(request, config):
            return forbidden_origin_response()
        return None

    comfyui_routes.register_comfyui_routes(
        app,
        config=config,
        studio_store=studio_store,
        guarded=guarded,
        ensure_canvas=_ensure_canvas_node,
        set_shot_status=_set_shot_status,
        set_workflow=_set_workflow,
    )

    # -- capabilities ------------------------------------------------------
    async def capabilities(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        provider = resolve_video_provider()
        reference_capability = (
            studio_refs.resolve_reference_capability(
                model="", profile_id="", video_params={}, options=studio_options()
            )
            if isinstance(provider, str)
            else studio_refs.resolve_reference_capability(
                model=provider.model,
                profile_id=provider.profile_id,
                video_params=provider.video_params,
                options=studio_options(),
            )
        )
        capability_block = {
            "available": bool(reference_capability.get("supported")),
            "field": reference_capability.get("field"),
            "multi": bool(reference_capability.get("multi")),
            "maxImages": reference_capability.get("maxImages"),
            "payload": reference_capability.get("payload"),
            "source": reference_capability.get("source"),
            "reason": reference_capability.get("reason", ""),
            "note": reference_capability.get("note", ""),
            "hint": (
                "在模型档案 capabilities.video_params 里声明 referenceShape "
                "或 referenceField 即可接通；不声明就只走文本锚点"
            ),
        }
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
                        "references": capability_block,
                    },
                    "workflow": {
                        "kinds": list(studio_contract.WORKFLOW_KINDS),
                        "classTypes": sorted(studio_contract.STUDIO_CLASS_TYPES),
                        "failurePolicies": {
                            kind: {
                                "maxRetries": policy[0],
                                "fallbackClassType": policy[1],
                                "manualTakeover": policy[2],
                            }
                            for kind, policy in studio_contract.WORKFLOW_FAILURE_POLICIES.items()
                        },
                    },
                    "budget": studio_budget.budget_of(None),
                    "reviewKit": _review_kit_status(),
                    "comfyui": comfyui_routes.capability_descriptor(),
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
                    "references": capability_block,
                    "pricing": studio_budget.video_price(
                        provider.model,
                        base_url=provider.base_url,
                        video_params=provider.video_params,
                    ),
                },
                "workflow": {
                    "kinds": list(studio_contract.WORKFLOW_KINDS),
                    "classTypes": sorted(studio_contract.STUDIO_CLASS_TYPES),
                    "failurePolicies": {
                        kind: {
                            "maxRetries": policy[0],
                            "fallbackClassType": policy[1],
                            "manualTakeover": policy[2],
                        }
                        for kind, policy in studio_contract.WORKFLOW_FAILURE_POLICIES.items()
                    },
                    "actionEvidence": list(studio_contract.ACTION_EVIDENCE_CLASS_TYPES),
                },
                "budget": studio_budget.budget_of(None),
                "reviewKit": _review_kit_status(),
                "comfyui": comfyui_routes.capability_descriptor(),
                "scoring": {
                    "layers": dict(studio_score.LAYER_WEIGHTS),
                    "vlmConfigured": _vlm_config() is not None,
                    "vlmNote": (
                        "VLM 层只用于候选排序（与人工一致率有限），放行必须人工终审"
                    ),
                    "failureModes": [
                        {"id": item["id"], "label": item["label"]}
                        for item in studio_score.FAILURE_MODES
                    ],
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
        base_revision = body.get("baseRevision")
        if (
            isinstance(base_revision, bool)
            or not isinstance(base_revision, int)
            or base_revision < 0
        ):
            return _error("baseRevision 必须是非负整数；并发保存必须携带当前基线", 400)
        async with studio_store.lock(project_id):
            try:
                current = studio_store.load(project_id, normalize_edl=False)
            except FileNotFoundError:
                return _error("项目不存在", 404)
            except StudioValidationError as exc:
                return _error(exc.errors[0], 400, errors=exc.errors)
            if base_revision != int(current.get("revision") or 0):
                return _json(
                    {
                        "ok": False,
                        "error": "REVISION_CONFLICT",
                        "message": "项目已被其他修改更新，请比较后显式合并；本次内容未保存",
                        "currentRevision": current.get("revision"),
                    },
                    409,
                )

            def media_exists(asset: dict[str, Any]) -> bool:
                try:
                    return studio_store.asset_path(project_id, asset).is_file()
                except StudioValidationError:
                    return False

            try:
                validate_project(body, media_exists=media_exists)
            except StudioValidationError as exc:
                return _error("项目 EDL/字段校验未通过，本次内容未保存", 400, errors=exc.errors)
            body["revision"] = int(current.get("revision") or 0) + 1
            body["schemaVersion"] = SCHEMA_VERSION
            body.pop("baseRevision", None)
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
            # 预算闸（工单 #38）：项目成本触顶 / provider 熔断时不再新提任务。
            gate = studio_budget.evaluate_retry(
                project, shot, {"shotId": shot_id, "attempts": 1}
            )
            if not gate.get("allowed") and not body.get("budgetOverride"):
                return _json(
                    {
                        "ok": False,
                        "error": "RETRY_BUDGET_EXCEEDED",
                        "message": gate.get("reason"),
                        "budget": gate,
                    },
                    409,
                )
            first_frame_id = (
                None if shot.get("firstFrameMode") == "none" else shot.get("firstFrameAssetId")
            )
            job = {
                "id": _new_id("jb"),
                "shotId": shot_id,
                "promptVersionId": version_id,
                "prompt": version.get("text") or "",
                "firstFrameAssetId": first_frame_id,
                "chainRootId": "",
                "status": "queued",
                "progress": 0,
                "attempts": 1,
                "createdAt": _now_iso(),
                "updatedAt": _now_iso(),
                "elapsedSec": None,
                "errorCode": "",
                "errorMessage": "",
                "budgetOverride": bool(body.get("budgetOverride")),
                "budgetGate": {
                    "allowed": bool(gate.get("allowed")),
                    "level": gate.get("level"),
                    "reason": gate.get("reason"),
                    "used": gate.get("used"),
                    "limit": gate.get("limit"),
                },
                "log": [{"at": _now_iso(), "message": "已排队，等待 provider"}],
            }
            job["chainRootId"] = job["id"]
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
        try:
            body = await request.json()
        except Exception:  # noqa: BLE001 - 旧客户端不带请求体，重试仍可继续
            body = {}
        force = bool(body.get("force")) if isinstance(body, dict) else False
        async with studio_store.lock(project_id):
            try:
                project = studio_store.load(project_id)
            except FileNotFoundError:
                return _error("项目不存在", 404)
            old = _find_job(project, job_id)
            if old is None:
                return _error("任务不存在", 404)
            if old.get("provider") == "comfyui":
                return _error(
                    "COMFY_USE_SYNC",
                    409,
                    message=(
                        "ComfyUI 任务不能走通用 provider 重试；"
                        "请使用 ComfyUI sync 或新建任务"
                    ),
                )
            try:
                validate_project(project)
            except StudioValidationError as exc:
                return _error("项目校验未通过，拒绝重试", 400, errors=exc.errors)
            shot = next(
                (s for s in project.get("shots") or [] if s.get("id") == old.get("shotId")),
                None,
            )
            # 重试预算（工单 #38 缺口 4）：三级闸 + 停止条件 + provider 熔断。
            gate = studio_budget.evaluate_retry(
                project,
                shot,
                old,
                provider_id=str(old.get("providerId") or ""),
            )
            if not gate.get("allowed") and not force:
                return _json(
                    {
                        "ok": False,
                        "error": "RETRY_BUDGET_EXCEEDED",
                        "message": gate.get("reason"),
                        "budget": gate,
                    },
                    409,
                )
            first_frame_id = None
            if shot is not None and shot.get("firstFrameMode") != "none":
                first_frame_id = shot.get("firstFrameAssetId")
            job = {
                **{k: old.get(k) for k in ("shotId", "promptVersionId", "prompt")},
                "id": _new_id("jb"),
                "parentJobId": job_id,
                "chainRootId": old.get("chainRootId") or job_id,
                "firstFrameAssetId": first_frame_id,
                "status": "queued",
                "progress": 0,
                "attempts": int(old.get("attempts") or 1) + 1,
                "createdAt": _now_iso(),
                "updatedAt": _now_iso(),
                "elapsedSec": None,
                "errorCode": "",
                "errorMessage": "",
                "budgetOverride": bool(force and not gate.get("allowed")),
                "budgetGate": {
                    "allowed": bool(gate.get("allowed")),
                    "level": gate.get("level"),
                    "reason": gate.get("reason"),
                    "used": gate.get("used"),
                    "limit": gate.get("limit"),
                    "checks": gate.get("checks") or [],
                },
                "log": [{"at": _now_iso(), "message": f"重试自 {job_id}"}],
            }
            if force and not gate.get("allowed"):
                job["log"].append(
                    {"at": _now_iso(), "message": f"人工强制重试：{gate.get('reason')}"}
                )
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
            error = await asyncio.to_thread(
                _ffmpeg_crop, source, target_path, target_sec, from_sec
            )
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
            error = await asyncio.to_thread(_ffmpeg_frame, source, target_path, at_sec)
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
            error = await asyncio.to_thread(
                _ffmpeg_concat, [item[2] for item in resolved], target
            )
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
                "status": "ready" if probe.get("probed") else "unverified",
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

    # -- canonical sequence render ----------------------------------------
    def render_error_response(exc: studio_render.RenderError) -> JSONResponse:
        return _error(
            exc.message,
            exc.status,
            code=exc.code,
            **({"errors": exc.errors} if exc.errors else {}),
            **(
                {"currentRevision": exc.current_revision}
                if exc.current_revision is not None
                else {}
            ),
        )

    def render_payload(
        project_id: str, project: dict[str, Any], job: dict[str, Any]
    ) -> dict[str, Any]:
        asset = next(
            (a for a in project.get("assets") or [] if a.get("id") == job.get("assetId")),
            None,
        )
        playback_url = None
        if asset is not None and asset.get("status") == "ready":
            playback_url = f"/api/studio/media/{project_id}/{asset.get('id')}"
        return {
            "ok": True,
            "renderJob": job,
            "job": job,
            "asset": asset,
            "playbackUrl": playback_url,
            "edlHash": job.get("edlHash"),
            "durationSec": job.get("durationSec"),
            "shotIds": job.get("shotIds") or [],
            "sourceAssetIds": job.get("sourceAssetIds") or [],
        }

    async def project_render(request: Request):  # type: ignore[no-untyped-def]
        """提交 canonical EDL；202 为新任务，200 为幂等命中。"""
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        project_id = request.path_params["project_id"]
        try:
            body = await request.json()
        except Exception:  # noqa: BLE001
            return _error("请求体必须是 JSON", 400)
        if not isinstance(body, dict):
            return _error("请求体必须是 JSON 对象", 400)
        try:
            job, created = await renderer.start(project_id, body)
            project = studio_store.load(project_id)
            fresh = studio_render.find_render_job(project, str(job["id"])) or job
            return _json(render_payload(project_id, project, fresh), 202 if created else 200)
        except studio_render.RenderError as exc:
            return render_error_response(exc)

    async def project_render_detail(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        project_id = request.path_params["project_id"]
        render_id = request.path_params["render_id"]
        try:
            project = studio_store.load(project_id)
        except FileNotFoundError:
            return _error("项目不存在", 404)
        except (ValueError, StudioValidationError):
            return _error("projectId 非法", 400, code="PROJECT_ID_INVALID")
        job = studio_render.find_render_job(project, render_id)
        if job is None:
            return _error("渲染任务不存在", 404, code="RENDER_JOB_MISSING")
        return _json(render_payload(project_id, project, job))

    async def project_render_retry(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        project_id = request.path_params["project_id"]
        render_id = request.path_params["render_id"]
        try:
            job = await renderer.retry(project_id, render_id)
            project = studio_store.load(project_id)
            fresh = studio_render.find_render_job(project, render_id) or job
            return _json(render_payload(project_id, project, fresh), 202)
        except studio_render.RenderError as exc:
            return render_error_response(exc)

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

    # -- 工作流执行 / 断点续跑 / 指标 / 预算（工单 #38）---------------------
    async def workflow_plan(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        project_id = request.path_params["project_id"]
        try:
            project = studio_store.load(project_id)
        except FileNotFoundError:
            return _error("项目不存在", 404)
        except StudioValidationError as exc:
            return _error(exc.errors[0], 400)
        shots = [s for s in str(request.query_params.get("shots") or "").split(",") if s]
        plan = studio_workflow.plan_project(
            project, shots or None, known_class_types=sorted(studio_contract.STUDIO_CLASS_TYPES)
        )
        return _json({"ok": True, "projectId": project_id, "plan": plan})

    async def workflow_run(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        project_id = request.path_params["project_id"]
        try:
            body = await request.json()
        except Exception:  # noqa: BLE001
            body = {}
        shots = [str(s) for s in (body.get("shots") or []) if str(s)]
        resume_run_id = str(body.get("resumeRunId") or "")
        max_requeues = int(body.get("maxRequeues") or studio_workflow.DEFAULT_MAX_REQUEUES)
        run_id, message = workflows.start(
            project_id, shots or None, resume_run_id=resume_run_id, max_requeues=max_requeues
        )
        if not run_id:
            return _json({"ok": False, "error": "WORKFLOW_REJECTED", "message": message}, 400)
        return _json(
            {
                "ok": True,
                "runId": run_id,
                "resumed": bool(resume_run_id),
                "status": "running",
                "note": "边参与调度；失败按契约重试→降级→人工接管，预算触顶即停",
            },
            202,
        )

    async def workflow_status(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        project_id = request.path_params["project_id"]
        try:
            project = studio_store.load(project_id)
        except FileNotFoundError:
            return _error("项目不存在", 404)
        runs = project.get("workflowRuns") or []
        wanted = str(request.query_params.get("runId") or "")
        if wanted:
            record = _find_workflow_run(project, wanted)
            if record is None:
                return _error("运行不存在", 404)
            return _json({"ok": True, "run": record, "live": wanted in workflows.tasks})
        return _json(
            {
                "ok": True,
                "runs": [
                    {
                        "id": item.get("id"),
                        "status": item.get("status"),
                        "startedAt": item.get("startedAt"),
                        "finishedAt": item.get("finishedAt"),
                        "stop": item.get("stop"),
                        "evidenceGaps": item.get("evidenceGaps") or [],
                        "shots": sorted((item.get("shots") or {}).keys()),
                    }
                    for item in runs
                ],
                "live": sorted(workflows.tasks),
            }
        )

    async def job_resume(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        job_id = request.path_params["job_id"]
        project_id = str(request.query_params.get("projectId") or "")
        if not project_id:
            return _error("缺少 projectId")
        outcome = await resume_upstream_task(project_id, job_id, store=studio_store)
        status = {
            "succeeded": 200,
            "running": 200,
            "resubmit": 409,
            "failed": 409,
            "provider-unavailable": 503,
        }.get(str(outcome.get("status")), 409)
        return _json({"ok": outcome.get("status") == "succeeded", "resume": outcome}, status)

    async def project_metrics(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        project_id = request.path_params["project_id"]
        try:
            project = studio_store.load(project_id)
        except FileNotFoundError:
            return _error("项目不存在", 404)
        except StudioValidationError as exc:
            return _error(exc.errors[0], 400)
        metrics = studio_metrics.project_metrics(project)
        return _json(
            {
                "ok": True,
                "projectId": project_id,
                "metrics": metrics,
                "notes": studio_metrics.metric_notes(metrics),
                "cost": studio_budget.cost_report(project),
            }
        )

    async def project_budget(request: Request):  # type: ignore[no-untyped-def]
        blocked = guarded(request)
        if blocked is not None:
            return blocked
        project_id = request.path_params["project_id"]
        try:
            project = studio_store.load(project_id)
        except FileNotFoundError:
            return _error("项目不存在", 404)
        provider = resolve_video_provider()
        provider_id = "" if isinstance(provider, str) else provider.profile_id
        # 带 shotId 时回镜头级生效口径（T3 画布写 shot.budget.*，界面要能看到后端真用了哪份）。
        shot_id = str(request.query_params.get("shotId") or "")
        shot = (
            next(
                (
                    item
                    for item in (project.get("shots") or [])
                    if isinstance(item, dict) and str(item.get("id")) == shot_id
                ),
                None,
            )
            if shot_id
            else None
        )
        gate = (
            studio_budget.evaluate_retry(project, shot, {"shotId": shot_id, "attempts": 1})
            if shot is not None
            else None
        )
        return _json(
            {
                "ok": True,
                "budget": studio_budget.budget_of(project, shot),
                "shotId": shot_id or None,
                "gate": gate,
                "ledger": studio_budget.project_ledger(project),
                "cost": studio_budget.cost_report(project),
                "circuit": (
                    studio_budget.circuit_state(project, provider_id) if provider_id else None
                ),
                "providerError": provider if isinstance(provider, str) else "",
            }
        )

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
            Route(
                "/api/studio/projects/{project_id}/render",
                project_render,
                methods=["POST"],
            ),
            Route(
                "/api/studio/projects/{project_id}/renders/{render_id}",
                project_render_detail,
                methods=["GET"],
            ),
            Route(
                "/api/studio/projects/{project_id}/renders/{render_id}/retry",
                project_render_retry,
                methods=["POST"],
            ),
            Route("/api/studio/projects/{project_id}/jobs", create_job, methods=["POST"]),
            Route("/api/studio/jobs/{job_id}", job_detail, methods=["GET"]),
            Route("/api/studio/jobs/{job_id}/retry", retry_job, methods=["POST"]),
            Route("/api/studio/jobs/{job_id}/resume", job_resume, methods=["POST"]),
            Route(
                "/api/studio/projects/{project_id}/workflow/plan",
                workflow_plan,
                methods=["GET"],
            ),
            Route(
                "/api/studio/projects/{project_id}/workflow/run",
                workflow_run,
                methods=["POST"],
            ),
            Route("/api/studio/projects/{project_id}/workflow", workflow_status, methods=["GET"]),
            Route("/api/studio/projects/{project_id}/metrics", project_metrics, methods=["GET"]),
            Route("/api/studio/projects/{project_id}/budget", project_budget, methods=["GET"]),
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
