"""参考图进生成请求（工单 #38 · T4 轨缺口 TOP1）。

审计事实（工单 #36 §3）：角色/道具/地点参考资产在连续性契约里**强制声明并校验**
（`studio.py` 的 `referenceAssetIds`），但 `_request_body` 只认首帧一张图 —— 一致性上限
被文本锚点锁死。这里把参考资产真正送进 provider 请求体。

**不猜字段名**：多图参考是 provider 能力，不是客户端可以硬塞的选项。通道形状必须由
档案（`capabilities.video_params`）或制片台设置声明；没声明的 provider 一律
`supported=False`，并在任务里留下「为什么没发」的原文说明（`references.dropped` +
`reason`），界面照实显示。镜头声明 `requireReferenceImages=true` 时，不支持的 provider
直接拒绝生成（`REFERENCE_UNSUPPORTED`）—— 静默丢掉参考图比报错更糟，因为观众会以为
角色一致性是模型给的。

形状登记表（`REFERENCE_SHAPES`）只描述**我们自己端点的方言**：
- `single_image` —— OpenAI 兼容 `/v1/videos/generations` 的单图 `image`（首帧那条老路）；
- `image_urls` —— 同族端点的多图 URL 数组；
- `reference_images` —— 同族端点的多图 data URI 数组；
- `content_parts` —— `content: [{type:"image_url"...}]` 消息式多模态输入。
外部厂商要接，就在档案里声明 `referenceShape` 或 `referenceField`，不在这里编 API。
"""

from __future__ import annotations

import base64
import mimetypes
from collections.abc import Mapping, Sequence
from pathlib import Path
from typing import Any

__all__ = [
    "REFERENCE_SHAPES",
    "ROLE_PRIORITY",
    "MAX_REFERENCE_IMAGES_DEFAULT",
    "resolve_reference_capability",
    "collect_reference_assets",
    "build_reference_payload",
    "inject_into_body",
    "apply_references",
    "to_data_uri",
]

#: 多图上限的兜底值（provider 没声明时用这个，并在说明里写清是兜底）。
MAX_REFERENCE_IMAGES_DEFAULT = 4

#: 参考角色进请求的优先级（角色一致性最贵，先给它留位置）。
ROLE_PRIORITY: tuple[str, ...] = (
    "character",
    "wardrobe",
    "prop",
    "location",
    "reference",
)

REFERENCE_SHAPES: dict[str, dict[str, Any]] = {
    "single_image": {
        "field": "image",
        "multi": False,
        "maxImages": 1,
        "payload": "data_uri",
        "note": "OpenAI 兼容单图通道：只有首帧能进请求，参考图进不去",
    },
    "image_urls": {
        "field": "image_urls",
        "multi": True,
        "maxImages": 8,
        "payload": "url",
        "note": "多图 URL 数组（资产要有可访问的 https 地址）",
    },
    "reference_images": {
        "field": "reference_images",
        "multi": True,
        "maxImages": 8,
        "payload": "data_uri",
        "note": "多图 data URI 数组（本仓资产在磁盘上，无需先上传）",
    },
    "content_parts": {
        "field": "content",
        "multi": True,
        "maxImages": 8,
        "payload": "data_uri",
        "shape": "message_parts",
        "note": "消息式多模态输入：content 数组里逐个 image_url 段",
    },
}


def _declared_shape(params: Mapping[str, Any]) -> dict[str, Any] | None:
    """档案声明优先：`referenceShape`（形状名）或 `referenceField`（自定义字段名）。"""
    shape_name = str(params.get("referenceShape") or "").strip()
    if shape_name in REFERENCE_SHAPES:
        entry = dict(REFERENCE_SHAPES[shape_name])
        declared_max = params.get("maxReferenceImages")
        if isinstance(declared_max, int) and declared_max > 0:
            entry["maxImages"] = declared_max
        entry["source"] = "profile-declared-shape"
        return entry
    field = str(params.get("referenceField") or "").strip()
    if field:
        declared_max = params.get("maxReferenceImages")
        return {
            "field": field,
            "multi": bool(declared_max > 1) if isinstance(declared_max, int) else True,
            "maxImages": declared_max if isinstance(declared_max, int) and declared_max > 0
            else MAX_REFERENCE_IMAGES_DEFAULT,
            "payload": str(params.get("referencePayload") or "data_uri"),
            "source": "profile-declared-field",
            "note": f"档案声明字段 {field}（字段名由 provider 侧给出，不是猜的）",
        }
    return None


def resolve_reference_capability(
    *,
    model: str = "",
    profile_id: str = "",
    video_params: Mapping[str, Any] | None = None,
    options: Mapping[str, Any] | None = None,
) -> dict[str, Any]:
    """按 provider 能力矩阵声明多图参考通道。

    返回 `{supported, shape, field, multi, maxImages, payload, source, note}`；
    `supported=False` 一定带 `reason`（说清是谁没声明、而不是我们没实现）。
    """
    params = dict(video_params or {})
    opts = dict(options or {})
    # 覆盖顺序：制片台设置 > 档案声明 > 兜底。
    override_shape = str(opts.get("referenceShape") or "").strip()
    if override_shape in REFERENCE_SHAPES:
        entry = dict(REFERENCE_SHAPES[override_shape])
        entry["source"] = "studio-option"
    elif override_shape == "none":
        return {
            "supported": False,
            "shape": "none",
            "field": None,
            "multi": False,
            "maxImages": 0,
            "payload": "none",
            "source": "studio-option",
            "reason": "制片台设置把多图参考通道关成了 none",
        }
    else:
        declared = _declared_shape(params)
        if declared is not None:
            entry = declared
        elif params.get("video_multi_reference") is False:
            return {
                "supported": False,
                "shape": "single_image",
                "field": REFERENCE_SHAPES["single_image"]["field"],
                "multi": False,
                "maxImages": 1,
                "payload": "data_uri",
                "source": "profile-declared-flag",
                "reason": "档案显式声明不支持多图参考（video_multi_reference=false）",
            }
        else:
            return {
                "supported": False,
                "shape": "unknown",
                "field": None,
                "multi": False,
                "maxImages": 0,
                "payload": "none",
                "source": "default",
                "reason": (
                    f"档案/端点未声明多图参考字段（model={model or '?'} "
                    f"profile={profile_id or '?'}）。不猜字段名：参考图仍只进提示词文本锚点，"
                    "要接通请在模型档案的 capabilities.video_params 里声明 "
                    "referenceShape 或 referenceField。"
                ),
            }
    return {
        "supported": bool(entry.get("multi")) and int(entry.get("maxImages") or 0) > 1,
        "shape": next(
            (name for name, val in REFERENCE_SHAPES.items() if val["field"] == entry["field"]),
            entry.get("source", "declared"),
        ),
        # `shape` 是**形状名**；载荷布局（消息式 content 数组 vs 顶层字段）另开一键，
        # 否则 `content_parts` 会被 inject_into_body 当成普通数组字段写坏请求体。
        "payloadShape": str(entry.get("shape") or "field"),
        "field": entry["field"],
        "multi": bool(entry.get("multi")),
        "maxImages": int(entry.get("maxImages") or MAX_REFERENCE_IMAGES_DEFAULT),
        "payload": entry.get("payload", "data_uri"),
        "source": entry.get("source", "matrix"),
        "note": entry.get("note", ""),
    }


def _asset_by_id(project: Mapping[str, Any]) -> dict[str, dict[str, Any]]:
    return {
        str(asset.get("id")): dict(asset)
        for asset in (project.get("assets") or [])
        if isinstance(asset, Mapping) and asset.get("id")
    }


def collect_reference_assets(
    project: Mapping[str, Any],
    shot: Mapping[str, Any] | None,
    *,
    limit: int | None = None,
) -> dict[str, Any]:
    """镜头要用的参考资产（镜头显式声明优先，其次连续性契约里的角色/道具/地点）。

    只收 image/video 资产（与 `_validate_reference_assets` 同口径）；不存在的 id
    不静默丢弃，进 `missing` 里点名 —— 契约校验已经拦过一次，走到这里还缺就是数据坏了。
    """
    shot = shot or {}
    by_id = _asset_by_id(project)
    continuity = project.get("continuity") or {}
    picked: list[dict[str, Any]] = []
    seen: set[str] = set()
    missing: list[str] = []

    def add(asset_id: Any, role: str, origin: str) -> None:
        key = str(asset_id or "")
        if not key or key in seen:
            return
        asset = by_id.get(key)
        if asset is None:
            if key not in missing:
                missing.append(key)
            return
        kind = str(asset.get("kind") or "")
        if kind not in {"image", "video"}:
            return
        seen.add(key)
        picked.append(
            {
                "assetId": key,
                "role": role,
                "kind": kind,
                "origin": origin,
                "name": str(asset.get("name") or key),
                "relPath": asset.get("relPath"),
                "sha256": asset.get("sha256"),
                "sourceUrl": str((asset.get("lineage") or {}).get("sourceUrl") or ""),
            }
        )

    for ref in shot.get("referenceAssetIds") or []:
        add(ref, "reference", "shot.referenceAssetIds")

    for key in ("characters", "props", "locations"):
        declared = {
            str(item.get("id")): item
            for item in (continuity.get(key) or [])
            if isinstance(item, Mapping) and item.get("id")
        }
        if key == "locations":
            wanted = [str(shot.get("locationId") or "")] if shot.get("locationId") else []
        else:
            wanted = [str(value) for value in (shot.get(key) or [])]
        for entity_id in wanted:
            entity = declared.get(entity_id)
            if entity is None:
                continue
            for ref in entity.get("referenceAssetIds") or []:
                add(ref, key[:-1] if key.endswith("s") else key, f"continuity.{key}")

    role_rank = {role: idx for idx, role in enumerate(ROLE_PRIORITY)}
    picked.sort(key=lambda item: (role_rank.get(str(item["role"]), len(role_rank)), item["name"]))
    cap = int(limit) if isinstance(limit, int) and limit > 0 else None
    overflow = max(0, len(picked) - cap) if cap else 0
    return {
        "items": picked[:cap] if cap else picked,
        "declared": len(picked),
        "overflow": overflow,
        "missing": missing,
    }


def to_data_uri(path: Path) -> str | None:
    """本地文件 → data URI（读不到返回 None，不返回半个载荷）。"""
    return _data_uri(path)


def _data_uri(path: Path) -> str | None:
    try:
        blob = path.read_bytes()
    except OSError:
        return None
    mime = mimetypes.guess_type(path.name)[0] or (
        "video/mp4" if path.suffix.lower() in {".mp4", ".mov"} else "image/png"
    )
    return f"data:{mime};base64,{base64.b64encode(blob).decode()}"


def build_reference_payload(
    refs: Sequence[Mapping[str, Any]],
    capability: Mapping[str, Any],
    *,
    asset_path: Any,
) -> dict[str, Any]:
    """把参考资产按通道形状换算成请求内容。

    `asset_path` 由调用方注入（studio 的 `StudioStore.asset_path`），本模块不猜目录布局。
    读不到文件 / 没有可用 URL 的条目进 `dropped` 并说明原因，不静默消失。
    """
    sent: list[dict[str, Any]] = []
    dropped: list[dict[str, Any]] = []
    payload_mode = str(capability.get("payload") or "data_uri")
    for ref in refs:
        url = str(ref.get("sourceUrl") or "")
        entry: dict[str, Any] = {
            "assetId": ref.get("assetId"),
            "role": ref.get("role"),
            "kind": ref.get("kind"),
        }
        if payload_mode == "url":
            if url.startswith("http"):
                sent.append({**entry, "url": url, "via": "sourceUrl"})
                continue
            dropped.append({**entry, "reason": "通道要 URL，但资产没有可访问的 sourceUrl"})
            continue
        path: Path | None = None
        try:
            path = asset_path(ref)
        except Exception as exc:  # noqa: BLE001 - 路径非法也要如实记录
            dropped.append({**entry, "reason": f"资产路径不可用：{type(exc).__name__}"})
            continue
        if path is None or not Path(path).is_file():
            dropped.append({**entry, "reason": "资产文件缺失"})
            continue
        uri = _data_uri(Path(path))
        if uri is None:
            dropped.append({**entry, "reason": "资产读取失败"})
            continue
        sent.append({**entry, "dataUri": uri, "via": "file"})
    return {"sent": sent, "dropped": dropped}


def inject_into_body(
    body: dict[str, Any],
    sent: Sequence[Mapping[str, Any]],
    capability: Mapping[str, Any],
) -> dict[str, Any]:
    """把已换算好的参考内容写进请求体（纯写体，不做 IO）。

    已有的 `image` 字段（首帧那条老路）不被覆盖：多图通道用独立字段，两条通道并存时
    首帧仍走原字段，避免改变既有 provider 的既有行为。返回说明用的 `injected` 块。
    """
    field = str(capability.get("field") or "")
    if not sent or not field or not capability.get("supported"):
        return {"field": field or None, "count": 0}
    values = [
        item.get("url") if item.get("url") else item.get("dataUri")
        for item in sent
        if (item.get("url") or item.get("dataUri"))
    ]
    if not values:
        return {"field": field, "count": 0}
    if str(capability.get("payloadShape") or "") == "message_parts" or str(
        capability.get("shape") or ""
    ) in {"content_parts", "message_parts"}:
        parts = body.setdefault("content", [])
        if isinstance(parts, list):
            for item in values:
                parts.append({"type": "image_url", "image_url": {"url": item}})
        return {"field": "content", "count": len(values)}
    if capability.get("multi"):
        body[field] = values
        return {"field": field, "count": len(values)}
    if field not in body:
        body[field] = values[0]
        return {"field": field, "count": 1, "overflow": len(values) - 1}
    return {"field": field, "count": 0, "overflow": len(values),
            "note": f"字段 {field} 已被首帧占用，多图通道未覆盖它"}


def apply_references(
    body: dict[str, Any],
    refs: Sequence[Mapping[str, Any]],
    capability: Mapping[str, Any],
    *,
    asset_path: Any,
) -> dict[str, Any]:
    """换算 + 注入 + 留痕（一步式；给不走 `_request_body` 的调用方用）。"""
    report: dict[str, Any] = {
        "capability": dict(capability),
        "requested": len(refs),
        "sent": 0,
        "dropped": [],
        "advisory": True,
    }
    if not refs:
        report["note"] = "本镜没有声明参考资产（continuity 与 shot.referenceAssetIds 都空）"
        return report
    if not capability.get("supported"):
        report["dropped"] = [
            {
                "assetId": ref.get("assetId"),
                "role": ref.get("role"),
                "reason": str(capability.get("reason") or "provider 未声明多图参考通道"),
            }
            for ref in refs
        ]
        report["note"] = "参考图只进了提示词文本锚点，没有进请求体"
        return report
    built = build_reference_payload(refs, capability, asset_path=asset_path)
    report["dropped"] = list(built["dropped"])
    injected = inject_into_body(body, built["sent"], capability)
    report["sent"] = int(injected.get("count") or 0)
    report["injected"] = injected
    if int(injected.get("overflow") or 0) > 0:
        report["dropped"].append(
            {
                "reason": f"通道上限 {capability.get('maxImages')}，超出 {injected['overflow']} 张未注入",
                "count": injected["overflow"],
            }
        )
    report["fields"] = {str(injected.get("field")): report["sent"]}
    report["note"] = (
        f"{report['sent']} 张参考图经 {injected.get('field')} 通道进请求体"
        f"（通道来源：{capability.get('source', 'matrix')}）"
    )
    return report

