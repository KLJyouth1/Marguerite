"""超脑 kill-switch（设计稿 §6 叫停与接管）。

两个独立的闸，不是同一个按钮：

1. ``stop_defense`` —— 一键停掉全部自动防御：防御器回到 ``log_only``
  （只记录、不响应），与 Guardian ``SocRuleMode.LOG_ONLY`` 同义。
   在跑的动作做完，不再新启动自动防御。
2. ``takeover`` —— 一键接管：之后所有动作都要 Noah 点，超脑只读、
   只观察、只起草，不再自动执行任何动作。

``resume`` 恢复常态。每次切换都记一条带操作人、时间与原因的历史，
供审计与复盘；状态本身是内存态，跨重启持久化是接线待办（见 REPORT.md）。

本模块纯标准库。
"""

from __future__ import annotations

from dataclasses import dataclass, field
from datetime import datetime, timezone
from enum import Enum
from typing import Optional


class KillSwitchMode(str, Enum):
    NORMAL = "normal"      # 常态：按审批门自动执行已批准的低风险动作
    DEFENSE_STOPPED = "defense_stopped"  # 自动防御已停：回 log_only
    MANUAL = "manual"      # 已接管：所有动作都要 Noah 点


@dataclass
class KillSwitchState:
    mode: KillSwitchMode = KillSwitchMode.NORMAL
    changed_at: str = field(
        default_factory=lambda: datetime.now(timezone.utc).isoformat())
    changed_by: str = "noah"
    reason: str = ""
    history: list[dict] = field(default_factory=list)

    # -- 状态查询（供防御器 / 审批门调用） --
    def defense_effective_mode(self) -> str:
        """防御器此刻的实际模式：停掉后一律回 log_only。"""
        if self.mode in (KillSwitchMode.DEFENSE_STOPPED, KillSwitchMode.MANUAL):
            return "log_only"
        return "configured"

    def defense_stopped(self) -> bool:
        return self.mode in (KillSwitchMode.DEFENSE_STOPPED, KillSwitchMode.MANUAL)

    def requires_manual_approval(self) -> bool:
        """接管后：所有动作都要 Noah 点（自动执行一律停）。"""
        return self.mode == KillSwitchMode.MANUAL

    def allows_auto_action(self, *, high_risk: bool = False) -> bool:
        """某动作此刻能否自动执行：接管态一律否；高风险动作本来就要审批，
        这里只表达 kill-switch 这一层的意思，不替代审批门。"""
        if self.mode == KillSwitchMode.MANUAL:
            return False
        if high_risk:
            return False
        return True

    # -- 切换 --
    def _record(self, action: str, *, by: str, reason: str) -> bool:
        entry = {
            "action": action, "by": by, "reason": reason,
            "at": datetime.now(timezone.utc).isoformat(),
            "mode_after": self.mode.value,
        }
        self.history.append(entry)
        return True

    def stop_defense(self, *, by: str = "noah", reason: str = "") -> dict:
        """一键停掉全部自动防御（回 log_only）。已停时幂等，不重复记历史。"""
        if self.mode == KillSwitchMode.DEFENSE_STOPPED:
            return {"changed": False, "mode": self.mode.value,
                    "detail": "自动防御已处于停止状态（log_only），未重复操作。"}
        previous = self.mode
        self.mode = KillSwitchMode.DEFENSE_STOPPED
        self.changed_at = datetime.now(timezone.utc).isoformat()
        self.changed_by = by
        self.reason = reason
        self._record("stop_defense", by=by, reason=reason)
        return {"changed": True, "mode": self.mode.value,
                "previous_mode": previous.value,
                "detail": "已停掉全部自动防御，防御器回到 log_only（只记录、不响应）。"}

    def takeover(self, *, by: str = "noah", reason: str = "") -> dict:
        """一键接管：之后所有动作都要 Noah 点，超脑只读。已接管时幂等。"""
        if self.mode == KillSwitchMode.MANUAL:
            return {"changed": False, "mode": self.mode.value,
                    "detail": "已处于接管状态，未重复操作。"}
        previous = self.mode
        self.mode = KillSwitchMode.MANUAL
        self.changed_at = datetime.now(timezone.utc).isoformat()
        self.changed_by = by
        self.reason = reason
        self._record("takeover", by=by, reason=reason)
        return {"changed": True, "mode": self.mode.value,
                "previous_mode": previous.value,
                "detail": "已接管：之后所有动作都要 Noah 点，超脑只读、只观察、只起草。"}

    def resume(self, *, by: str = "noah", reason: str = "") -> dict:
        """恢复常态。已是常态时幂等。"""
        if self.mode == KillSwitchMode.NORMAL:
            return {"changed": False, "mode": self.mode.value,
                    "detail": "已处于常态，未重复操作。"}
        previous = self.mode
        self.mode = KillSwitchMode.NORMAL
        self.changed_at = datetime.now(timezone.utc).isoformat()
        self.changed_by = by
        self.reason = reason
        self._record("resume", by=by, reason=reason)
        return {"changed": True, "mode": self.mode.value,
                "previous_mode": previous.value,
                "detail": "已恢复常态：按审批门继续自动执行已批准的低风险动作。"}

    def status(self) -> dict:
        return {
            "mode": self.mode.value,
            "defense_effective_mode": self.defense_effective_mode(),
            "defense_stopped": self.defense_stopped(),
            "requires_manual_approval": self.requires_manual_approval(),
            "changed_at": self.changed_at,
            "changed_by": self.changed_by,
            "reason": self.reason,
            "history": list(self.history),
        }
