"""GLB headless 回读量具（PRD 2026-11-17-princess-3d.md F7 / AC-07，纯 stdlib）。

二进制 glTF（.glb）结构：12 字节头 + JSON chunk + BIN chunk。本模块解析 JSON
chunk，统计 mesh / material / node 数，并从 POSITION accessor 的 min/max 读出
Y 轴包围盒（米制身高）。``validate_glb`` 给出可判定的量具结论：

- meshCount / materialCount > 0（重新导入不为空）
- 身高差 ≤ ±0.05m（与设定身高对账）

诚实边界：非流形计数在 GLB 里不可靠（索引结构无损但拓扑语义在工具侧），
非流形=0 由 bpy 阶段实测并写入报告；本量具只对「回读非空 + 身高一致」判责。
"""

from __future__ import annotations

import json
import struct
from pathlib import Path
from typing import Any

GLB_MAGIC = 0x46546C67  # 'glTF'
GLB_VERSION = 2
HEIGHT_TOLERANCE_M = 0.05


def read_glb(path: Path | str) -> dict[str, Any]:
    """解析 .glb 的 JSON chunk，返回量具读数。坏文件抛 ``GlbReadbackError``。"""
    data = Path(path).read_bytes()
    if len(data) < 12:
        raise GlbReadbackError("文件小于 GLB 头（12 字节）")
    magic, version, total_len = struct.unpack_from("<III", data, 0)
    if magic != GLB_MAGIC:
        raise GlbReadbackError(f"magic 不符：0x{magic:08X} ≠ 0x{GLB_MAGIC:08X}（不是 .glb）")
    if version != GLB_VERSION:
        raise GlbReadbackError(f"glTF 版本 {version} 不受支持（仅 2）")
    if total_len != len(data):
        raise GlbReadbackError(f"声明长度 {total_len} 与实际 {len(data)} 不一致")
    chunk_len, chunk_type = struct.unpack_from("<II", data, 12)
    if chunk_type != 0x4E4F534A:  # 'JSON'
        raise GlbReadbackError("第一个 chunk 不是 JSON")
    js = json.loads(data[20:20 + chunk_len].decode("utf-8"))
    meshes = js.get("meshes", [])
    materials = js.get("materials", [])
    nodes = js.get("nodes", [])
    height = _height_from_accessors(js, data)
    return {
        "meshCount": len(meshes),
        "materialCount": len(materials),
        "nodeCount": len(nodes),
        "heightM": round(height, 4) if height is not None else None,
    }


class GlbReadbackError(Exception):
    pass


def _height_from_accessors(js: dict[str, Any], data: bytes) -> Any:
    """从 POSITION accessor 的 min/max 求 Y 轴包围盒（glTF Y-up，即身高）。"""
    accessors = js.get("accessors", [])
    ys: list[float] = []
    for acc in accessors:
        if acc.get("type") == "VEC3":
            mn = acc.get("min")
            mx = acc.get("max")
            if mn and mx and len(mn) == 3 and len(mx) == 3:
                ys.extend([mn[1], mx[1]])
    if not ys:
        return None
    return max(ys) - min(ys)


def validate_glb(info: dict[str, Any], expected_height_m: float) -> dict[str, Any]:
    """量具结论：回读非空 + 身高差 ≤ ±0.05m。未过不得标「游戏就绪」。"""
    fail: list[str] = []
    if info.get("meshCount", 0) <= 0:
        fail.append("meshCount 为 0（回读为空）")
    if info.get("materialCount", 0) <= 0:
        fail.append("materialCount 为 0（回读为空）")
    height = info.get("heightM")
    if height is None:
        fail.append("POSITION accessor 缺 min/max，身高不可测（如实列 unverified）")
    else:
        delta = abs(height - expected_height_m)
        if delta > HEIGHT_TOLERANCE_M:
            fail.append(f"身高 {height}m 与设定 {expected_height_m}m 差 {delta:.3f}m 超出 ±{HEIGHT_TOLERANCE_M}m")
    return {"pass": not fail, "failItems": fail, "heightDeltaM":
            (None if height is None else round(abs(height - expected_height_m), 4))}
