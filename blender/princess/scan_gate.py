"""真人扫描重建通道：输入契约 + 肖像授权门禁（PRD F8 / AC-10，P2 里程碑）。

无真实输入时本通道**只交付契约与门禁**，不产出任何「号称 1:1 真人」的模型：

- 输入契约：环绕照片 ≥24 张（含顶/底视角）**或**扫描网格文件（OBJ/PLY）；
- 肖像授权：书面确认文件必须存在且非空；
- 缺任一 → ``ScanGateVerdict.blocked``，逐项列缺（missing=input / missing=consent），
  绝不降级为「先建个差不多的」冒充产物（AC-10：拒绝启动，0 冒充产物）。

纯逻辑、无外部依赖，可在任何环境运行（含 CI 门禁负例）。
"""

from __future__ import annotations

from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

MIN_PHOTOS = 24
SCAN_MESH_SUFFIXES = (".obj", ".ply")


@dataclass
class ScanRequest:
    """扫描重建请求：照片环绕组 / 扫描网格 / 肖像授权文件，三者至少两样齐全。"""

    photo_paths: list[str] = field(default_factory=list)
    mesh_path: str = ""
    consent_path: str = ""

    def to_dict(self) -> dict[str, Any]:
        return {
            "photoCount": len(self.photo_paths),
            "meshPath": self.mesh_path,
            "consentPath": self.consent_path,
        }


@dataclass
class ScanGateVerdict:
    allowed: bool
    missing: list[str]  # "input" / "consent"
    reasons: list[str]
    contract: dict[str, Any]

    def to_dict(self) -> dict[str, Any]:
        return {"allowed": self.allowed, "missing": list(self.missing),
                "reasons": list(self.reasons), "contract": self.contract}


def check_scan_gate(request: ScanRequest) -> ScanGateVerdict:
    """门禁判定。输入契约：≥24 张照片 或 扫描网格；授权：书面确认文件非空。"""
    contract = {"minPhotos": MIN_PHOTOS, "meshSuffixes": list(SCAN_MESH_SUFFIXES),
                "consentRequired": True}
    missing: list[str] = []
    reasons: list[str] = []

    photo_ok = len([p for p in request.photo_paths if p]) >= MIN_PHOTOS
    mesh_ok = False
    if request.mesh_path:
        mp = Path(request.mesh_path)
        mesh_ok = mp.suffix.lower() in SCAN_MESH_SUFFIXES and mp.is_file() and mp.stat().st_size > 0
    if not (photo_ok or mesh_ok):
        missing.append("input")
        if not photo_ok:
            reasons.append(f"环绕照片不足：{len(request.photo_paths)} 张 < {MIN_PHOTOS} 张（需含顶/底视角）")
        if not request.mesh_path:
            reasons.append("未提供扫描网格（OBJ/PLY）")
        else:
            reasons.append("扫描网格文件缺失或为空")

    consent_ok = False
    if request.consent_path:
        cp = Path(request.consent_path)
        consent_ok = cp.is_file() and cp.stat().st_size > 0
    if not consent_ok:
        missing.append("consent")
        reasons.append("缺肖像授权书面确认（无授权不启动重建）")

    return ScanGateVerdict(
        allowed=not missing,
        missing=missing,
        reasons=reasons,
        contract=contract,
    )
