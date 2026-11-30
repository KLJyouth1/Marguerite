"""压缩时交接工作状态（设计稿 §3.5），不是摘要。

压缩时做一次完整交接，四部分缺一不可：

1. 较早历史整理成摘要：用户要求、已确认结论、还没完成的事；
2. 最近几轮模型回复与工具结果保留原文（刚出现的报错直接留，不转述）；
3. 正在处理的文件按磁盘最新内容重新放进上下文（防模型按旧版本改）；
4. 任务计划、待办事项等状态一并保留。

交接比纯摘要长，但压缩后模型能从中断处直接接着做，不重做已完成的工作。
本模块只拼装交接文档的结构与校验，不读磁盘、不调模型：文件最新内容
由调用方按磁盘实读后填入，缺失的文件必须标“未读到”，不得用旧内容冒充。
"""

from __future__ import annotations

from dataclasses import dataclass, field

HANDOVER_SECTIONS = (
    "summary",      # 较早历史摘要：用户要求、已确认结论、还没完成的事
    "recent_raw",   # 最近几轮原文（模型回复与工具结果，含刚出现的报错）
    "open_files",   # 正在处理的文件：磁盘最新内容
    "plan_state",   # 任务计划、待办事项等状态
)


@dataclass
class Handover:
    """一次压缩交接。四部分缺一不可，缺失的段必须显式标出，不得省略。"""

    summary: str = ""
    recent_raw: list[str] = field(default_factory=list)
    open_files: dict[str, str] = field(default_factory=dict)
    unread_files: list[str] = field(default_factory=list)
    plan_state: str = ""

    def missing_sections(self) -> list[str]:
        missing = []
        if not self.summary.strip():
            missing.append("summary")
        if not self.recent_raw:
            missing.append("recent_raw")
        if not self.open_files and not self.unread_files:
            missing.append("open_files")
        if not self.plan_state.strip():
            missing.append("plan_state")
        return missing

    def is_complete(self) -> bool:
        return not self.missing_sections()

    def to_markdown(self) -> str:
        """拼成交接文档。缺失的段写明“缺失”，不静默省略。"""
        lines = ["# 工作交接（压缩时生成）", ""]
        lines.append("## 1. 较早历史摘要")
        lines.append(self.summary.strip() or "（缺失：未提供摘要）")
        lines.append("")
        lines.append("## 2. 最近几轮原文")
        if self.recent_raw:
            for raw in self.recent_raw:
                lines.append("")
                lines.append("```")
                lines.append(raw)
                lines.append("```")
        else:
            lines.append("（缺失：无最近原文）")
        lines.append("")
        lines.append("## 3. 正在处理的文件（磁盘最新内容）")
        if self.open_files:
            for path, content in self.open_files.items():
                lines.append("")
                lines.append(f"### {path}")
                lines.append("")
                lines.append("```")
                lines.append(content)
                lines.append("```")
        for path in self.unread_files:
            lines.append("")
            lines.append(f"### {path}")
            lines.append("（未读到：磁盘上未找到或读取失败，不得用旧内容冒充）")
        if not self.open_files and not self.unread_files:
            lines.append("（缺失：无正在处理的文件）")
        lines.append("")
        lines.append("## 4. 任务计划与待办状态")
        lines.append(self.plan_state.strip() or "（缺失：未提供计划状态）")
        lines.append("")
        return "\n".join(lines)
