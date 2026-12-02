"""3D 公主线纯逻辑量具测试（scan_gate 门禁 + glb_readback 回读）。

模型/渲染本身需要 Blender 运行时（随仓 third_party/blender），不属于本测试层；
这里覆盖的是**纯 Python**的两件量具：扫描输入契约门禁（AC-10 负例）与 GLB
回读（AC-07：非空 + 身高差 ±0.05m）。模块经路径导入（blender/princess 不在
workbench 包内），文件固定存在于仓内，不存在则测试显式失败（不静默跳过）。
"""

from __future__ import annotations

import json
import struct
import sys
from pathlib import Path

import pytest

PRINCESS_DIR = Path(__file__).resolve().parents[4] / "blender" / "princess"


def _load(name: str):
    if not (PRINCESS_DIR / f"{name}.py").is_file():
        pytest.fail(f"仓内缺少 blender/princess/{name}.py —— 量具文件被移走，测试即失败")
    if str(PRINCESS_DIR) not in sys.path:
        sys.path.insert(0, str(PRINCESS_DIR))
    return __import__(name)


# ---------------------------------------------------------------- scan_gate

class TestScanGate:
    def test_blocked_without_input_and_consent(self) -> None:
        sg = _load("scan_gate")
        verdict = sg.check_scan_gate(sg.ScanRequest())
        assert not verdict.allowed
        assert set(verdict.missing) == {"input", "consent"}
        assert verdict.reasons  # 逐项列缺，0 冒充

    def test_blocked_with_input_but_no_consent(self, tmp_path: Path) -> None:
        sg = _load("scan_gate")
        mesh = tmp_path / "scan.obj"
        mesh.write_text("v 0 0 0\n")
        verdict = sg.check_scan_gate(sg.ScanRequest(mesh_path=str(mesh)))
        assert not verdict.allowed and verdict.missing == ["consent"]

    def test_allowed_with_mesh_and_consent(self, tmp_path: Path) -> None:
        sg = _load("scan_gate")
        mesh = tmp_path / "scan.ply"
        mesh.write_text("ply\n")
        consent = tmp_path / "consent.txt"
        consent.write_text("portrait consent: granted", encoding="utf-8")
        verdict = sg.check_scan_gate(sg.ScanRequest(mesh_path=str(mesh), consent_path=str(consent)))
        assert verdict.allowed and verdict.missing == []

    def test_photos_below_minimum_blocked(self, tmp_path: Path) -> None:
        sg = _load("scan_gate")
        consent = tmp_path / "c.txt"
        consent.write_text("ok", encoding="utf-8")
        photos = [str(tmp_path / f"p{i}.jpg") for i in range(sg.MIN_PHOTOS - 1)]
        verdict = sg.check_scan_gate(sg.ScanRequest(photo_paths=photos, consent_path=str(consent)))
        assert not verdict.allowed


# ---------------------------------------------------------------- glb_readback

def _synthetic_glb(path: Path, *, meshes: int, materials: int, y_min: float, y_max: float,
                   include_accessor_minmax: bool = True) -> None:
    js = {
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}}]} for _ in range(meshes)],
        "materials": [{"name": f"m{i}"} for i in range(materials)],
        "accessors": [
            {
                "type": "VEC3",
                "componentType": 5126,
                "count": 8,
                **({"min": [0.0, y_min, 0.0], "max": [1.0, y_max, 1.0]} if include_accessor_minmax else {}),
            }
        ],
    }
    js_bytes = json.dumps(js).encode("utf-8")
    # GLB = 12B header + JSON chunk（4B 长度 + 4B 类型 + 数据，4 字节对齐）
    pad = (4 - len(js_bytes) % 4) % 4
    js_bytes += b" " * pad
    total = 12 + 8 + len(js_bytes)
    with path.open("wb") as fh:
        fh.write(struct.pack("<III", 0x46546C67, 2, total))
        fh.write(struct.pack("<II", len(js_bytes), 0x4E4F534A))
        fh.write(js_bytes)


class TestGlbReadback:
    def test_valid_glb_passes_height_check(self, tmp_path: Path) -> None:
        gr = _load("glb_readback")
        glb = tmp_path / "princess.v1.glb"
        _synthetic_glb(glb, meshes=3, materials=4, y_min=0.0, y_max=1.66)
        info = gr.read_glb(glb)
        assert info["meshCount"] == 3 and info["materialCount"] == 4
        verdict = gr.validate_glb(info, expected_height_m=1.65)
        assert verdict["pass"] and verdict["heightDeltaM"] <= 0.05

    def test_height_delta_beyond_tolerance_fails(self, tmp_path: Path) -> None:
        gr = _load("glb_readback")
        glb = tmp_path / "tall.glb"
        _synthetic_glb(glb, meshes=1, materials=1, y_min=0.0, y_max=2.10)
        verdict = gr.validate_glb(gr.read_glb(glb), expected_height_m=1.65)
        assert not verdict["pass"] and any("身高" in f for f in verdict["failItems"])

    def test_empty_readback_fails(self, tmp_path: Path) -> None:
        gr = _load("glb_readback")
        glb = tmp_path / "empty.glb"
        _synthetic_glb(glb, meshes=0, materials=0, y_min=0.0, y_max=1.65)
        verdict = gr.validate_glb(gr.read_glb(glb), expected_height_m=1.65)
        assert not verdict["pass"]

    def test_unmeasurable_height_listed_honestly(self, tmp_path: Path) -> None:
        gr = _load("glb_readback")
        glb = tmp_path / "nomin.glb"
        _synthetic_glb(glb, meshes=1, materials=1, y_min=0.0, y_max=1.65, include_accessor_minmax=False)
        verdict = gr.validate_glb(gr.read_glb(glb), expected_height_m=1.65)
        assert not verdict["pass"] and any("不可测" in f for f in verdict["failItems"])

    def test_bad_magic_raises(self, tmp_path: Path) -> None:
        gr = _load("glb_readback")
        glb = tmp_path / "bad.glb"
        glb.write_bytes(b"not a glb at all........")
        with pytest.raises(gr.GlbReadbackError):
            gr.read_glb(glb)
