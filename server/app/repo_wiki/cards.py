"""项目地图 — 知识卡（Agent 用）与 Wiki（人看）。

三种知识、三种检索，不混成一个搜索框（设计稿 §2）：
- 工程索引回答“到哪里改”；
- 代码分析回答“如何衔接”；
- 业务知识回答“客户看到什么、规则为何如此”。

前两种由扫描结果自动生成；业务知识**只能由人写**：生成器只产出
``status: "待人工填写"`` 的空位，绝不根据代码猜业务含义。每次修正
都要能追溯到原内容（``revisions`` 记改了什么、保留原内容）。
"""

from __future__ import annotations

from dataclasses import dataclass, field

from .scan import ProjectMap


@dataclass
class KnowledgeCard:
    kind: str  # index | analysis | business
    title: str
    body: str
    status: str = "generated"  # generated | human-reviewed | 待人工填写
    revisions: list[str] = field(default_factory=list)

    def revise(self, new_body: str, note: str) -> None:
        """生成后改一处：只改指定部分，保留其余内容与修改痕迹。"""
        self.revisions.append(f"{note}：原内容保留，见上一版。")
        self.body = new_body
        self.status = "human-reviewed"

    def to_dict(self) -> dict:
        return {
            "kind": self.kind,
            "title": self.title,
            "body": self.body,
            "status": self.status,
            "revisions": self.revisions,
        }


@dataclass
class FocusSpec:
    """生成前定重点（设计稿 §4）：这份知识给谁看、重点讲什么、目录长什么样。"""

    audience: str
    focus_topics: list[str] = field(default_factory=list)
    outline: list[str] = field(default_factory=list)


def build_index_cards(project: ProjectMap) -> list[KnowledgeCard]:
    """工程索引卡：模块 → 文件（到哪里改）。"""
    cards: list[KnowledgeCard] = []
    by_lang: dict[str, list[str]] = {}
    for f in project.files:
        by_lang.setdefault(f.language, []).append(f.path)
    for lang, paths in sorted(by_lang.items()):
        lines = [f"- {p}" for p in sorted(paths)]
        cards.append(KnowledgeCard(
            kind="index",
            title=f"工程索引：{lang}（{len(paths)} 个文件）",
            body="\n".join(lines) if lines else "（无文件）",
        ))
    return cards


def build_analysis_cards(project: ProjectMap) -> list[KnowledgeCard]:
    """代码分析卡：Python import 边（如何衔接）。只写扫描到的边。"""
    cards: list[KnowledgeCard] = []
    for f in project.files:
        if f.language != "python" or not f.imports:
            continue
        cards.append(KnowledgeCard(
            kind="analysis",
            title=f"调用链：{f.path}",
            body="引入：" + "、".join(f.imports),
        ))
    entries = [f.path for f in project.files if f.entry_points]
    if entries:
        cards.append(KnowledgeCard(
            kind="analysis",
            title="入口点清点",
            body="\n".join(
                f"- {f.path}：{', '.join(f.entry_points)}"
                for f in project.files if f.entry_points
            ),
        ))
    return cards


def build_business_cards(focus: FocusSpec) -> list[KnowledgeCard]:
    """业务知识卡：只留空位，绝不编造业务含义。

    每个重点主题一张空卡，状态标“待人工填写”；人不填完，卡不算可用。
    """
    cards: list[KnowledgeCard] = []
    for topic in focus.focus_topics:
        cards.append(KnowledgeCard(
            kind="business",
            title=f"业务知识：{topic}",
            body="（待人工填写：客户看到什么、规则为何如此。生成器不猜业务含义。）",
            status="待人工填写",
        ))
    return cards


def build_wiki_markdown(project: ProjectMap, focus: FocusSpec, cards: list[KnowledgeCard]) -> str:
    """Wiki（人看）：架构、模块划分、技术栈、入口点；过期须标注。

    本函数只汇总扫描事实与人工填写的业务卡；自动生成的 Wiki 必须经
    人工逐份核对后才能发布——调用方负责在文末写明核对状态。
    """
    lines = [f"# 项目地图：{project.root}", ""]
    lines.append(f"读者：{focus.audience}")
    if focus.focus_topics:
        lines.append(f"重点：{'、'.join(focus.focus_topics)}")
    lines.append("")
    lines.append("## 技术栈（扫描所得）")
    lines.append(("、".join(project.tech_stack) if project.tech_stack else "（未探测到）"))
    lines.append("")
    lines.append("## 模块划分（按语言计数）")
    for lang, count in sorted(project.modules_by_language().items()):
        lines.append(f"- {lang}：{count} 个文件")
    lines.append("")
    if focus.outline:
        lines.append("## 目录（生成前定重点）")
        for item in focus.outline:
            lines.append(f"- {item}")
        lines.append("")
    lines.append("## 知识卡")
    for card in cards:
        lines.append(f"- [{card.kind}] {card.title}（{card.status}）")
    lines.append("")
    lines.append("> 注意：本 Wiki 由扫描生成，未经人工逐份核对前不得当成最新事实引用。")
    return "\n".join(lines)
