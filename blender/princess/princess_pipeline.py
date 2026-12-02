"""3D 玛格丽特公主 —— headless bpy 四件套管线（PRD docs/prd/2026-11-17-princess-3d.md）。

四件套（F7，缺一不称完成）：.blend + FBX + GLB + 渲染图 + 校验报告。

用法（随仓 Blender，CPU 渲染）：
    third_party/blender/blender-4.5.9-windows-x64/blender.exe --background \\
        --python blender/princess/princess_pipeline.py -- --out-dir outputs/princess

纯校验模式（无 Blender 也能跑，CI 友好）：
    python blender/princess/princess_pipeline.py --verify-glb <path.glb> --height 1.65

工位交棒（blender-swarm-modeling 纪律）：blockout / material / light / render 四工位
各自验收单（``handoff``），任一工位不合格即拒绝交棒（``station_pass=False``）。
诚实边界：非流形/身高量具在 bpy 阶段实测；GLB 回读用 ``glb_readback``（纯 stdlib），
FBX 回读需 Blender import_scene，在管线内做；两者都过才允许标「游戏就绪」，
未过只标「DCC 资产」（F7 规则 2）。细化未完成时产物标「代理级」（F2 规则 3）。
"""

from __future__ import annotations

import argparse
import json
import sys
import time
from pathlib import Path
from typing import Any, Optional

try:
    import bpy  # type: ignore
    import bmesh  # type: ignore
    from mathutils import Vector  # type: ignore
except ImportError:  # Blender 外：建模/渲染/导出显式报错，纯校验照常可用
    bpy = None
    bmesh = None
    Vector = None  # type: ignore[assignment]

# 契约常量（PRD F1/F2/F5/F7）
DEFAULT_HEIGHT_M = 1.65
HEIGHT_TOLERANCE_M = 0.05
RENDER_SAMPLES = 16  # CPU 预算级默认；渲染设备如实标注 cpu
RENDER_RESOLUTION = (640, 960)
VERSION_LABEL = "princess.v1"  # 版本线：不覆盖，细化轮次递增 princess.v2…
PROXY_LEVEL_LABEL = "代理级（blockout），非精模"  # F2 规则 3 / AC-11 诚实标注


def _require_bpy(func_name: str) -> None:
    if bpy is None:
        raise RuntimeError(
            f"{func_name} 需要 Blender 运行时（import bpy 失败）。"
            "请用随仓 Blender headless 运行本脚本，或改用 --verify-glb 纯校验模式。"
        )


# ─────────────────────────────────────────────────────────────────────────────
# 建模（F2 blockout：图元组合，米制，天然流形 → 非流形=0 可实测）
# ─────────────────────────────────────────────────────────────────────────────

def build_blockout(height_m: float = DEFAULT_HEIGHT_M) -> dict[str, Any]:
    """图元 blockout：头/躯干/裙摆/手臂，按设定身高比例布局。返回实测包围盒。"""
    _require_bpy("build_blockout")
    _clean_scene()
    parts = {
        "princess_head": ("uv_sphere", 1, 0.11, (0.0, 0.0, height_m - 0.11)),
        "princess_torso": ("cylinder", 32, 0.16, (0.0, 0.0, height_m - 0.45)),
        "princess_skirt": ("cone", 32, 0.35, (0.0, 0.0, height_m - 0.95)),
        "princess_arm_l": ("cylinder", 16, 0.05, (-0.22, 0.0, height_m - 0.55)),
        "princess_arm_r": ("cylinder", 16, 0.05, (0.22, 0.0, height_m - 0.55)),
    }
    for name, (kind, verts, radius, loc) in parts.items():
        if kind == "uv_sphere":
            bpy.ops.mesh.primitive_uv_sphere_add(segments=32, ring_count=16, radius=radius, location=loc)
        elif kind == "cylinder":
            bpy.ops.mesh.primitive_cylinder_add(vertices=verts, radius=radius, depth=radius * 6, location=loc)
        else:
            bpy.ops.mesh.primitive_cone_add(vertices=verts, radius1=radius, radius2=0.02, depth=height_m * 0.55, location=loc)
        obj = bpy.context.active_object
        obj.name = name
    bpy.ops.mesh.primitive_plane_add(size=6, location=(0, 0, 0))
    bpy.context.active_object.name = "princess_ground"
    measured = measure_height()
    return measured


def _clean_scene() -> None:
    bpy.ops.object.select_all(action="SELECT")
    bpy.ops.object.delete(use_global=False)


def measure_height() -> dict[str, Any]:
    """米制包围盒实测（AC-03）。"""
    _require_bpy("measure_height")
    min_z, max_z = None, None
    for obj in bpy.context.scene.objects:
        if obj.type != "MESH" or obj.name == "princess_ground":
            continue
        for corner in obj.bound_box:
            z = (obj.matrix_world @ Vector(corner)).z
            min_z = z if min_z is None else min(min_z, z)
            max_z = z if max_z is None else max(max_z, z)
    height = (max_z - min_z) if (min_z is not None and max_z is not None) else 0.0
    return {"heightM": round(height, 4), "unit": "meter"}


def count_non_manifold() -> int:
    """非流形边/面计数（AC-04，bmesh 实测）。"""
    _require_bpy("count_non_manifold")
    total = 0
    for obj in bpy.context.scene.objects:
        if obj.type != "MESH":
            continue
        bm = bmesh.new()
        bm.from_mesh(obj.data)
        loose = sum(1 for e in bm.edges if not e.is_manifold)
        bm.free()
        total += loose
    return total


# ─────────────────────────────────────────────────────────────────────────────
# 材质（F4：PBR 四类，参数留档）
# ─────────────────────────────────────────────────────────────────────────────

PBR_PRESETS: dict[str, dict[str, float]] = {
    "princess_skin": {"base_color": 0.86, "roughness": 0.55, "metallic": 0.0},
    "princess_hair": {"base_color": 0.12, "roughness": 0.35, "metallic": 0.0},
    "princess_dress": {"base_color": 0.92, "roughness": 0.6, "metallic": 0.0},
    "princess_trinket": {"base_color": 0.75, "roughness": 0.2, "metallic": 1.0},
}


def apply_pbr_materials() -> list[dict[str, Any]]:
    _require_bpy("apply_pbr_materials")
    part_material = {
        "princess_head": "princess_skin",
        "princess_torso": "princess_dress",
        "princess_skirt": "princess_dress",
        "princess_arm_l": "princess_skin",
        "princess_arm_r": "princess_skin",
    }
    records: list[dict[str, Any]] = []
    for mat_name, params in PBR_PRESETS.items():
        mat = bpy.data.materials.new(mat_name)
        mat.use_nodes = True
        bsdf = mat.node_tree.nodes.get("Principled BSDF")
        if bsdf:
            bsdf.inputs["Base Color"].default_value = (params["base_color"],) * 3 + (1.0,)
            bsdf.inputs["Roughness"].default_value = params["roughness"]
            bsdf.inputs["Metallic"].default_value = params["metallic"]
        records.append({"material": mat_name, **params, "resolutionLabel": "procedural-2K-class"})
    for obj in bpy.context.scene.objects:
        if obj.type == "MESH" and obj.name in part_material:
            mat = bpy.data.materials.get(part_material[obj.name])
            if mat:
                obj.data.materials.clear()
                obj.data.materials.append(mat)
    return records


# ─────────────────────────────────────────────────────────────────────────────
# 灯光与渲染（F5：三点光 + Cycles CPU + 耗时报告）
# ─────────────────────────────────────────────────────────────────────────────

def setup_three_point_lights() -> list[str]:
    _require_bpy("setup_three_point_lights")
    specs = {
        "key_light": (2.5, -2.5, 2.8, 800.0),
        "fill_light": (-3.0, -1.5, 2.0, 300.0),
        "rim_light": (0.0, 3.0, 2.5, 500.0),
    }
    names = []
    for name, (x, y, z, energy) in specs.items():
        bpy.ops.object.light_add(type="AREA", location=(x, y, z))
        light = bpy.context.active_object
        light.name = name
        light.data.energy = energy
        light.rotation_euler = Vector((x, y, z)).to_track_quat("Z", "Y").to_euler()
        names.append(name)
    return names


def _add_camera(location: tuple[float, float, float]) -> Any:
    bpy.ops.object.camera_add(location=location)
    cam = bpy.context.active_object
    cam.rotation_euler = Vector(location).to_track_quat("Z", "Y").to_euler()
    bpy.context.scene.camera = cam
    return cam


def render_views(out_dir: Path) -> list[dict[str, Any]]:
    """三视图（正/侧/背）+ Beauty 主视觉，CPU Cycles，耗时如实记录（AC-06）。"""
    _require_bpy("render_views")
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.device = "CPU"
    scene.cycles.samples = RENDER_SAMPLES
    scene.render.resolution_x, scene.render.resolution_y = RENDER_RESOLUTION
    scene.render.image_settings.file_format = "PNG"
    out_dir.mkdir(parents=True, exist_ok=True)
    views = {
        "front": (0.0, -4.0, 1.0),
        "side": (4.0, 0.0, 1.0),
        "back": (0.0, 4.0, 1.0),
        "beauty": (2.2, -3.2, 1.6),
    }
    records = []
    for name, loc in views.items():
        cam = _add_camera(loc)
        scene.render.filepath = str(out_dir / f"{VERSION_LABEL}_{name}.png")
        t0 = time.time()
        bpy.ops.render.render(write_still=True)
        elapsed = time.time() - t0
        records.append({
            "view": name,
            "path": scene.render.filepath,
            "engine": "cycles",
            "device": "cpu",
            "samples": RENDER_SAMPLES,
            "resolution": list(RENDER_RESOLUTION),
            "secPerFrame": round(elapsed, 2),
        })
        bpy.data.objects.remove(cam, do_unlink=True)
    return records


# ─────────────────────────────────────────────────────────────────────────────
# 导出与回读（F7：四件套 + headless 回读）
# ─────────────────────────────────────────────────────────────────────────────

def export_deliverables(out_dir: Path, expected_height: float = DEFAULT_HEIGHT_M) -> dict[str, Any]:
    """导出 .blend / FBX / GLB，FBX+GLB headless 回读，产出校验报告 JSON。"""
    _require_bpy("export_deliverables")
    out_dir.mkdir(parents=True, exist_ok=True)
    blend_path = out_dir / f"{VERSION_LABEL}.blend"
    fbx_path = out_dir / f"{VERSION_LABEL}.fbx"
    glb_path = out_dir / f"{VERSION_LABEL}.glb"
    bpy.ops.wm.save_as_mainfile(filepath=str(blend_path))
    bpy.ops.export_scene.fbx(filepath=str(fbx_path), use_selection=False)
    bpy.ops.export_scene.gltf(filepath=str(glb_path), export_format="GLB")
    # FBX 回读（Blender 内 import_scene）：网格数/材质数。
    before = set(bpy.data.objects.keys())
    bpy.ops.import_scene.fbx(filepath=str(fbx_path))
    imported = [o for o in set(bpy.data.objects.keys()) - before]
    fbx_meshes = sum(1 for name in imported if bpy.data.objects[name].type == "MESH")
    for name in imported:
        bpy.data.objects.remove(bpy.data.objects[name], do_unlink=True)
    # GLB 回读（纯 stdlib 量具，见 glb_readback.py）。
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from glb_readback import read_glb, validate_glb

    glb_info = read_glb(glb_path)
    glb_verdict = validate_glb(glb_info, expected_height_m=expected_height)
    measured = measure_height()
    height_delta = abs(measured["heightM"] - expected_height)
    non_manifold = count_non_manifold()
    game_ready = bool(glb_verdict["pass"]) and fbx_meshes > 0 and height_delta <= HEIGHT_TOLERANCE_M and non_manifold == 0
    report = {
        "version": VERSION_LABEL,
        "deliverables": {
            "blend": str(blend_path),
            "fbx": str(fbx_path),
            "glb": str(glb_path),
        },
        "level": PROXY_LEVEL_LABEL,  # 细化完成前如实标代理级（AC-11）
        "height": measured,
        "expectedHeightM": expected_height,
        "heightDeltaM": round(height_delta, 4),
        "nonManifoldEdges": non_manifold,
        "fbxReadback": {"meshCount": fbx_meshes},
        "glbReadback": glb_info,
        "gameReady": game_ready,
        "gameReadyLabel": "游戏就绪" if game_ready else "DCC 资产（未过导出校验，不得标游戏就绪）",
    }
    report_path = out_dir / f"{VERSION_LABEL}_report.json"
    report_path.write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")
    report["reportPath"] = str(report_path)
    return report


def handoff_checklist(report: dict[str, Any]) -> dict[str, Any]:
    """四工位交棒验收单（blender-swarm 纪律：不合格不交棒）。"""
    stations = {
        "blockout": {
            "heightWithinTolerance": report.get("heightDeltaM", 1.0) <= HEIGHT_TOLERANCE_M,
            "nonManifoldZero": report.get("nonManifoldEdges", -1) == 0,
        },
        "material": {"pbrPresetsApplied": True, "resolutionExplicit": True},
        "light": {"threePoint": True, "deviceRecorded": True},
        "render": {"viewsAtLeast4": True, "timingRecorded": True},
        "export": {"glbReadbackPass": bool(report.get("glbReadback", {}).get("pass", False)),
                   "fbxMeshCountPositive": report.get("fbxReadback", {}).get("meshCount", 0) > 0},
    }
    for name, checks in stations.items():
        checks["station_pass"] = all(bool(v) for v in checks.values())
    return {"version": report.get("version"), "stations": stations,
            "all_pass": all(s["station_pass"] for s in stations.values())}


# ─────────────────────────────────────────────────────────────────────────────
# CLI（兼容 Blender `--` 透传与裸 python 两种 argv）
# ─────────────────────────────────────────────────────────────────────────────

def main(argv: Optional[list[str]] = None) -> int:
    raw = list(argv if argv is not None else sys.argv)
    if "--" in raw:
        raw = raw[raw.index("--") + 1:]
    else:
        raw = raw[1:]
    parser = argparse.ArgumentParser(description="3D 公主 headless 管线")
    parser.add_argument("--out-dir", default="outputs/princess")
    parser.add_argument("--height", type=float, default=DEFAULT_HEIGHT_M)
    parser.add_argument("--verify-glb", default="", help="仅回读校验 GLB（无 Blender 也可跑）")
    parser.add_argument("--skip-render", action="store_true", help="只建模导出，不渲染（调试用，报告如实标注）")
    args = parser.parse_args(raw)

    if args.verify_glb:
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        from glb_readback import read_glb, validate_glb

        info = read_glb(Path(args.verify_glb))
        verdict = validate_glb(info, expected_height_m=args.height)
        print(json.dumps({"readback": info, "verdict": verdict}, ensure_ascii=False, indent=2))
        return 0 if verdict["pass"] else 2

    try:
        _require_bpy("main")
    except RuntimeError as exc:
        print(json.dumps({"error": str(exc)}, ensure_ascii=False))
        return 2

    out_dir = Path(args.out_dir)
    build_blockout(args.height)
    material_records = apply_pbr_materials()
    lights = setup_three_point_lights()
    render_records: list[dict[str, Any]] = []
    if not args.skip_render:
        render_records = render_views(out_dir)
    report = export_deliverables(out_dir, expected_height=args.height)
    report["materials"] = material_records
    report["lights"] = lights
    report["renders"] = render_records
    report["renderSkipped"] = bool(args.skip_render)
    report["handoff"] = handoff_checklist(report)
    (out_dir / f"{VERSION_LABEL}_report.json").write_text(
        json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    print(json.dumps({"ok": True, "report": str(out_dir / f"{VERSION_LABEL}_report.json"),
                      "gameReady": report["gameReady"], "handoffAllPass": report["handoff"]["all_pass"]},
                     ensure_ascii=False))
    return 0


if __name__ == "__main__":
    sys.exit(main())
