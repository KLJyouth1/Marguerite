"""短剧一集生产线（PRD docs/prd/2026-11-17-short-drama-episode.md 的代码载体）。

四个子模块各承载一条 PRD 承诺：

- ``screenplay``  — F1/F2/F3：集→场→镜三级剧本、镜头预算表、批准纪律（改稿即失效）、
  Fountain 导出、身份/构图双参考的编排与台账字段。
- ``queue``       — F4/F7：批量生成队列、三级失败分支、断点续跑（已成功镜头绝不重跑）、
  配额护栏自动暂停、外部副作用证据（无证据不算成功）、全部埋点事件落 JSONL。
- ``delivery``    — F6/F8：剪辑计划与 FFmpeg 命令清单、EDL 时间码表、交付五件套校验、
  整片审片报告（full_spec 聚合 + hard_fail 判红）、诚实降级标注。

诚实边界（PRD §7）：本包是**编排与台账逻辑**，不伪造任何媒体产物——视频/图片/TTS
生成依赖外部 provider 额度，调用结果必须以「产物文件 + sha256」的证据回填，回读
任务状态不算成功（对齐 ``check_action_evidence`` 纪律）。
"""

from __future__ import annotations

from .delivery import DeliveryError, DeliveryReport, EditPlan, check_deliverables, build_edit_plan, export_edl
from .queue import DramaError, EpisodeQueue
from .screenplay import (
    APPROVAL_NOT_GRANTED,
    Episode,
    Scene,
    ScreenplayError,
    Shot,
    budget_table,
    diff_summary,
    export_fountain,
    validate_episode,
)

__all__ = [
    "APPROVAL_NOT_GRANTED",
    "DeliveryError",
    "DeliveryReport",
    "DramaError",
    "EditPlan",
    "Episode",
    "EpisodeQueue",
    "Scene",
    "ScreenplayError",
    "Shot",
    "budget_table",
    "build_edit_plan",
    "check_deliverables",
    "diff_summary",
    "export_edl",
    "export_fountain",
    "validate_episode",
]
