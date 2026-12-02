"""自我反省框架（设计稿 §7.3–§7.4）。

复盘三级：任务级（当次失败的教训，当次）/ 事件级（G3/N2 以上，7 天内）/
月度级（每月一次行为复核会）。
每篇复盘固定四段：发生了什么 / 为什么 / 改了什么 / 怎么验证改了；
无格式的反省不入库。
复盘结论分流：改规则 / 改技能 / 改提示词 / 改权限。
检讨只针对行为与流程，不针对人。
错误归因五类：规则错了 / 提示词错了 / 工具错了 / 记忆错了 / 模型错了。

诚实边界：本框架只做“读日志 → 归因 → 改进建议”的骨架，不发真实模型
调用——没有配置模型时输出“待模型配置”。反省的输入必须含客观信号
（工具报错、校验失败、Noah 的驳回），没有客观信号不反省。
"""

from __future__ import annotations

from dataclasses import dataclass, field
from datetime import datetime, timezone
from typing import Optional

from .audit import AuditLog

# 错误归因五类（设计稿 §7.4）。
ATTRIBUTION_CLASSES = ("rule", "prompt", "tool", "memory", "model")
ATTRIBUTION_LABELS = {
    "rule": "规则错了",
    "prompt": "提示词错了",
    "tool": "工具错了",
    "memory": "记忆错了",
    "model": "模型错了",
}

# 复盘结论分流四路（设计稿 §7.4）。
REVIEW_ACTIONS = ("change_rule", "change_skill", "change_prompt", "change_permission")


@dataclass
class ReviewInput:
    """一次复盘的输入：必须含客观信号，否则不反省。"""

    level: str  # task（任务级）/ event（事件级）/ monthly（月度级）
    what_happened: str
    objective_signals: list[str]  # 工具报错 / 校验失败 / Noah 的驳回
    attribution: str = ""  # 五类之一；空表示尚未归因
    route_to: str = ""  # 分流四路之一；空表示尚未分流


@dataclass
class ReviewReport:
    """复盘报告（Markdown）。"""

    title: str
    level: str
    markdown: str
    attribution: str
    route_to: str
    model_status: str  # "configured" | "待模型配置"


def generate_review_report(log: AuditLog, inputs: list[ReviewInput],
                           *, model_configured: bool,
                           period: str = "") -> ReviewReport:
    """定期复盘报告生成器骨架：读日志 → 归因 → 改进建议，输出 Markdown。

    - 读日志：统计审计日志里的拒绝（denied）与失败（failure）条数，
      作为客观信号的来源之一。
    - 归因：每条输入须有客观信号且归因在五类之内，否则该条不入库。
    - 没有配置模型时，报告明确写“待模型配置”，不伪造模型生成的反省。
    """
    denied = log.list(result="denied", limit=1000)
    failed = log.list(result="failure", limit=1000)
    now = datetime.now(timezone.utc).isoformat()
    lines = [
        f"# 大管家行为复盘报告（{period or now[:10]}）",
        "",
        f"- 生成时间：{now}",
        f"- 模型状态：{'已配置' if model_configured else '待模型配置'}",
        f"- 审计日志统计：拒绝 {len(denied)} 条，失败 {len(failed)} 条",
        "",
    ]
    if not model_configured:
        lines += [
            "## 待模型配置",
            "",
            "未配置模型，复盘结论由规则生成器按审计日志统计输出，"
            "未调用任何模型生成反省内容；模型配好并通过一键探测后，"
            "方可由模型撰写自然语言复盘。",
            "",
        ]
    kept = 0
    for item in inputs:
        if not item.objective_signals:
            # 没有客观信号不反省（设计稿 §7.3）：该条不入库，只记一笔。
            lines += [f"### 跳过：{item.what_happened[:40]}",
                      "", "- 原因：无客观信号，不反省。", ""]
            continue
        if item.attribution not in ATTRIBUTION_CLASSES:
            lines += [f"### 待归因：{item.what_happened[:40]}",
                      "", "- 原因：归因不在五类之内，须监督者写明归因后再入库。", ""]
            continue
        kept += 1
        lines += [
            f"### {item.what_happened}",
            "",
            f"- 级别：{item.level}",
            f"- 客观信号：{'; '.join(item.objective_signals)}",
            f"- 归因：{ATTRIBUTION_LABELS[item.attribution]}",
            f"- 分流：{item.route_to or '待分流（改规则 / 改技能 / 改提示词 / 改权限）'}",
            "",
        ]
    lines += [
        "## 改进建议",
        "",
        f"- 本期入库复盘 {kept} 条；复盘结论须经 Noah 复核后分流执行。",
        "- 指标看板只放四类：任务成功率、升级率、单任务积分成本、护栏触发数。",
        "",
        "## 固定四段（每篇复盘）",
        "",
        "发生了什么 / 为什么 / 改了什么 / 怎么验证改了。",
        "",
    ]
    attribution = inputs[0].attribution if inputs and inputs[0].attribution in ATTRIBUTION_CLASSES else ""
    route_to = inputs[0].route_to if inputs else ""
    return ReviewReport(
        title=f"大管家行为复盘报告（{period or now[:10]}）",
        level=inputs[0].level if inputs else "monthly",
        markdown="\n".join(lines),
        attribution=attribution,
        route_to=route_to,
        model_status="configured" if model_configured else "待模型配置",
    )
