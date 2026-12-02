"""PPT 质量闸与打开验收门禁。

PRD 依据（docs/prd/2026-11-17-office-docs-forms.md F1/F6/F8 + AC-01/02/10/11）：
- 大纲 → 页计划（``outline_to_plan``，set_plan 口径：标题/要点/版式逐页落定）。
- 真量具优先：本仓已有 ``scripts/ppt_deck.py``（pyengine ``ppt_quality`` 的
  build/check 面）——本模块以子进程委托它做 build+check；其依赖（python-pptx /
  pymupdf / Pillow）缺失时**如实降级**为自带结构扫描（placeholder 残留、逐 run
  内联硬编码色计数），并在结果里标注实际跑了哪一档量具（``gate`` 字段），
  不静默变绿（AC-10）。
- 打开验收门禁（F8）：探测本机 Office / WPS 安装路径；有 → ``mode="real"`` 由
  调用方实机打开并回填记录；无 → ``mode="structural"`` + 标注「结构校验，
  未实机打开」+ 人工打开清单（AC-11），绝不声称已实机验证。
- 动效通道（F6）：本机有 WPS → 通道 B 可选（需桌面会话实机验证）；无 → 通道 A
  （标准 OOXML 动画）/ 嵌入媒体，交付说明必须写明实际通道（AC-08）。
"""

from __future__ import annotations

import re
import subprocess
import sys
import zipfile
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Optional

ROOT = Path(__file__).resolve().parents[4]
PPT_DECK_CLI = ROOT / "scripts" / "ppt_deck.py"

# 常见实机 Office / WPS 安装探测路径（存在性探测，不执行）。
_OFFICE_PATHS = (
    r"C:\Program Files\Microsoft Office",
    r"C:\Program Files (x86)\Microsoft Office",
)
_WPS_PATHS = (
    r"C:\Users",  # 占位：具体以 kingsoft 目录探测
)
_WPS_MARKER = "kingsoft"

PLACEHOLDER_PATTERNS = ("{{", "}}", "单击此处添加", "点击此处添加", "click to add", "todo", "待补充")

STRUCTURAL_LABEL = "结构校验，未实机打开"


def outline_to_plan(outline_title: str, slides: list[dict[str, Any]]) -> list[dict[str, Any]]:
    """大纲 → 页计划。每页 = 标题 + 要点 + 版式；空页拒绝。"""
    plan: list[dict[str, Any]] = []
    for i, s in enumerate(slides, start=1):
        title = str(s.get("title", "")).strip()
        bullets = [str(b).strip() for b in s.get("bullets", []) if str(b).strip()]
        if not title and not bullets:
            raise ValueError(f"第 {i} 页标题与要点均为空，拒绝空页")
        plan.append({"page": i, "title": title, "bullets": bullets,
                     "layout": str(s.get("layout", "title_content"))})
    _ = outline_title  # 计划附在 deck 元数据由调用方携带
    return plan


@dataclass
class OpenAcceptance:
    """打开验收记录（F8 规则 2：验收方式/结果随产物入台账）。"""

    path: str
    mode: str  # real | structural
    verdict: str  # pending | pass | fail
    label: str
    manual_checklist: list[str] = field(default_factory=list)

    def to_dict(self) -> dict[str, Any]:
        return {
            "path": self.path,
            "mode": self.mode,
            "verdict": self.verdict,
            "label": self.label,
            "manualChecklist": list(self.manual_checklist),
        }


def open_acceptance(path: Path | str) -> OpenAcceptance:
    """产物交付前必跑：有 Office/WPS → real（实机验证由调用方执行后回填 verdict）；
    无 → structural + 如实标注 + 人工打开清单。"""
    p = Path(path)
    if not p.is_file() or p.stat().st_size == 0:
        return OpenAcceptance(str(p), mode="structural", verdict="fail", label="产物缺失或为空",
                              manual_checklist=[])
    if _office_or_wps_present():
        return OpenAcceptance(
            str(p), mode="real", verdict="pending",
            label="待实机打开验收（本机检测到 Office/WPS，请实际打开后回填 pass/fail）",
            manual_checklist=["实际打开产物", "逐页/逐段检查", "回填 verdict=pass 或 fail"],
        )
    return OpenAcceptance(
        str(p), mode="structural", verdict="pending",
        label=STRUCTURAL_LABEL,
        manual_checklist=[
            "人工用 Excel/WPS/PowerPoint 打开一次",
            "检查段落完整、表格不串行、图片不丢",
            "确认后再把交付标记为已验收",
        ],
    )


def _office_or_wps_present() -> bool:
    for base in _OFFICE_PATHS:
        if Path(base).exists():
            return True
    for base in _WPS_PATHS:
        try:
            for child in Path(base).iterdir():
                if _WPS_MARKER in child.name.lower():
                    return True
        except OSError:
            continue
    return False


def motion_channel() -> dict[str, str]:
    """动效通道判定（F6）：有 WPS → wps（需桌面会话实机验证）；无 → ooxml。"""
    if _wps_present():
        return {"channel": "wps", "disclosure": "WPS 专属动效（通道 B），需 WPS 内实机播放检查记录"}
    return {"channel": "ooxml", "disclosure": "标准 OOXML 动画（通道 A），跨 Office/WPS 通用"}


def _wps_present() -> bool:
    for base in _WPS_PATHS:
        try:
            for child in Path(base).iterdir():
                if _WPS_MARKER in child.name.lower():
                    return True
        except OSError:
            continue
    return False


def run_deck_gate(pptx_path: Path | str, *, out_dir: Optional[Path | str] = None) -> dict[str, Any]:
    """PPT 质量闸：优先委托 scripts/ppt_deck.py check（真量具）；
    CLI 或其依赖缺失 → 自带结构扫描兜底，``gate`` 字段如实标注实际档位。"""
    p = Path(pptx_path)
    if not p.is_file():
        return {"gate": "missing-file", "pass": False, "failItems": [f"产物不存在：{p}"]}
    if PPT_DECK_CLI.is_file():
        try:
            proc = subprocess.run(
                [sys.executable, str(PPT_DECK_CLI), "check", str(p)]
                + (["--out-dir", str(out_dir)] if out_dir else []),
                capture_output=True,
                text=True,
                timeout=600,
                cwd=str(ROOT),
                encoding="utf-8",
                errors="replace",
            )
            if proc.returncode in (0, 2):
                return {
                    "gate": "deck_check",
                    "pass": proc.returncode == 0,
                    "exit": proc.returncode,
                    "stdoutTail": proc.stdout[-2000:],
                }
        except (OSError, subprocess.TimeoutExpired, ValueError):
            pass  # 依赖缺失/超时 → 落到结构扫描，gate 字段如实降档
    return structural_scan(p)


def structural_scan(pptx_path: Path | str) -> dict[str, Any]:
    """结构扫描兜底量具：placeholder 残留 + 逐 run 内联硬编码色计数（AC-02 抽检口径）。"""
    path = Path(pptx_path)
    fail_items: list[str] = []
    placeholder_hits = 0
    inline_color_runs = 0
    slide_count = 0
    try:
        with zipfile.ZipFile(path) as zin:
            for item in zin.infolist():
                if re.match(r"ppt/slides/slide\d+\.xml$", item.filename):
                    slide_count += 1
                    text = zin.read(item.filename).decode("utf-8", errors="replace")
                    lowered = text.lower()
                    for pat in PLACEHOLDER_PATTERNS:
                        placeholder_hits += lowered.count(pat.lower())
                    # AC-02：主题样式引用纪律——solidFill 出现在 run 属性即内联硬编码
                    # （含自闭合 <a:solidFill/>：连颜色子元素都不给、全盘依赖宿主渲染器的兜底，同样算）。
                    inline_color_runs += len(re.findall(r"<a:rPr[^>]*>.*?<a:solidFill[ />]", text, re.DOTALL))
    except (OSError, zipfile.BadZipFile) as exc:
        return {"gate": "structural", "pass": False, "failItems": [f"OOXML 打不开：{exc}"], "structuralLabel": STRUCTURAL_LABEL}
    if slide_count == 0:
        fail_items.append("无幻灯片（OOXML 不完整）")
    if placeholder_hits:
        fail_items.append(f"placeholder 残留 {placeholder_hits} 处")
    return {
        "gate": "structural",
        "pass": not fail_items,
        "failItems": fail_items,
        "slideCount": slide_count,
        "placeholderResidue": placeholder_hits,
        "inlineHardcodedColorRuns": inline_color_runs,
        "structuralLabel": STRUCTURAL_LABEL,
    }
