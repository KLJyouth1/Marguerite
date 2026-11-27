#!/usr/bin/env python3
"""文档类任务的最小质量清单（PPT 大纲 / 说明书 / 计划书）。

**适用范围：交付物类文档**（要交给用户的 pptx / docx / md）。
它不是仓库文档 linter：不要拿它对 `docs/audit`、`docs/agents` 这类工作文档跑 `--kind auto`
（`--kind auto` 只按文件名 + 首个标题判类型，判不出就是 generic，正文用词不参与）。

只做四件可机械核验的事，不评价文风、不替模型写内容：
  1. 结构完整：按文档类型要求的章节组必须出现（同义词表见 REQUIRED_SECTIONS）；
  2. 无空节：每个标题在其层级范围内必须有正文，不能只有标题；
  3. 字数达标：按类型给一个下限（非空白字符数）；
  4. 可导出：扩展名可交付、文件非空、容器可解析（docx/pptx 为有效 zip）、正文可提取。

用法：
  python scripts/check-doc-quality.py --kind plan report.md
  python scripts/check-doc-quality.py --kind auto slides-outline.md manual.docx plan.pptx
  python scripts/check-doc-quality.py --selftest
"""
from __future__ import annotations

import argparse
import json
import re
import sys
import tempfile
import zipfile
from dataclasses import dataclass, field
from html.parser import HTMLParser
from pathlib import Path

for stream in (sys.stdout, sys.stderr):
    if hasattr(stream, "reconfigure"):
        stream.reconfigure(encoding="utf-8", errors="replace")

SUPPORTED_EXT = {".md", ".markdown", ".txt", ".docx", ".pptx", ".html", ".htm", ".pdf"}

KINDS = {
    "ppt": {
        "label": "PPT 大纲",
        "min_chars": 500,
        "min_sections": 4,
        "required": [],
    },
    "manual": {
        "label": "说明书",
        "min_chars": 800,
        "min_sections": 4,
        "required": [
            ("概述", ["概述", "简介", "overview", "introduction", "about"]),
            ("安装/部署", ["安装", "部署", "install", "setup", "deploy", "getting started"]),
            ("使用/操作", ["使用", "操作", "usage", "operation", "how to", "guide"]),
            ("注意事项/故障", ["注意", "故障", "faq", "常见问题", "caution", "note", "troubleshoot", "limitation"]),
        ],
    },
    "plan": {
        "label": "计划书",
        "min_chars": 900,
        "min_sections": 5,
        "required": [
            ("目标", ["目标", "goals", "objectives", "aim"]),
            ("范围", ["范围", "scope", "boundaries"]),
            ("里程碑/进度", ["里程碑", "进度", "milestone", "timeline", "schedule", "phases"]),
            ("风险", ["风险", "risk", "mitigation"]),
            ("验收", ["验收", "acceptance", "success criteria", "done criteria"]),
        ],
    },
    "generic": {
        "label": "通用文档",
        "min_chars": 500,
        "min_sections": 3,
        "required": [],
    },
}


@dataclass
class Section:
    level: int
    title: str
    body: list[str] = field(default_factory=list)
    slide: int | None = None

    def body_text(self) -> str:
        return "\n".join(self.body).strip()


@dataclass
class CheckResult:
    name: str
    ok: bool
    detail: str


@dataclass
class DocReport:
    path: str
    kind: str
    checks: list[CheckResult]
    sections: int
    chars: int

    @property
    def ok(self) -> bool:
        return all(check.ok for check in self.checks)


def normalize_kind(kind: str, path: Path, text: str) -> str:
    """按 `--kind` 显式指定，否则只看**文件名 + 首个标题**猜类型。

    早先的实现在 `text[:2000]` 里找关键词，于是同一份文件改几百字，类型就会从
    「计划书」跳到「PPT 大纲」——读数不可预期，也就没法当门禁用。正文不参与分类：
    交付物的类型应当由它的名字和标题声明，不该由它恰好用了哪个词决定。
    """
    if kind in ("ppt", "manual", "plan", "generic"):
        return kind
    title = ""
    for line in text.splitlines():
        stripped = line.strip()
        if not stripped:
            continue
        if stripped.startswith("#"):
            title = stripped.lstrip("#").strip()
        break
    blob = f"{path.stem}\n{title}".lower()
    if any(word in blob for word in ("ppt", "slide", "幻灯片", "演示", "大纲", "提纲")):
        return "ppt"
    if any(word in blob for word in ("说明书", "手册", "manual", "handbook", "guide")):
        return "manual"
    if any(word in blob for word in ("计划书", "计划", "plan", "proposal", "roadmap")):
        return "plan"
    return "generic"


class HtmlText(HTMLParser):
    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.lines: list[str] = []
        self._heading: int | None = None
        self._skip = 0

    def handle_starttag(self, tag: str, attrs) -> None:
        if tag in ("script", "style"):
            self._skip += 1
        if tag in {f"h{i}" for i in range(1, 7)}:
            self._heading = int(tag[1])

    def handle_endtag(self, tag: str) -> None:
        if tag in ("script", "style") and self._skip:
            self._skip -= 1
        if tag in {f"h{i}" for i in range(1, 7)}:
            self._heading = None
        if tag in ("p", "li", "div", "section", "article", "tr"):
            self.lines.append("")

    def handle_data(self, data: str) -> None:
        if self._skip:
            return
        chunk = data.strip()
        if not chunk:
            return
        if self._heading is not None:
            self.lines.append("#" * self._heading + " " + chunk)
        else:
            self.lines.append(chunk)


def read_text(path: Path) -> tuple[str, str | None, bool]:
    """返回 (可解析文本, 错误, 容器是否有效)。"""
    suffix = path.suffix.lower()
    if suffix in (".md", ".markdown", ".txt"):
        return path.read_text(encoding="utf-8", errors="replace"), None, True
    if suffix in (".html", ".htm"):
        parser = HtmlText()
        parser.feed(path.read_text(encoding="utf-8", errors="replace"))
        return "\n".join(parser.lines), None, True
    if suffix == ".docx":
        try:
            with zipfile.ZipFile(path) as zf:
                xml = zf.read("word/document.xml").decode("utf-8", errors="replace")
        except Exception as exc:  # noqa: BLE001 - 容器坏了就是不可导出
            return "", f"docx 容器不可读：{exc}", False
        lines: list[str] = []
        for para in re.findall(r"<w:p[ >].*?</w:p>", xml, flags=re.S):
            style = re.search(r'<w:pStyle w:val="([^"]+)"', para)
            texts = re.findall(r"<w:t[^>]*>(.*?)</w:t>", para, flags=re.S)
            content = "".join(texts).strip()
            if not content:
                continue
            if style and re.search(r"heading|title", style.group(1), flags=re.I):
                lines.append("# " + content)
            else:
                lines.append(content)
        return "\n".join(lines), None, True
    if suffix == ".pptx":
        try:
            with zipfile.ZipFile(path) as zf:
                slide_names = [
                    name for name in zf.namelist()
                    if re.fullmatch(r"ppt/slides/slide\d+\.xml", name)
                ]
                slide_names.sort(key=lambda name: int(re.search(r"(\d+)", name).group(1)))
                chunks: list[str] = []
                for index, name in enumerate(slide_names, start=1):
                    xml = zf.read(name).decode("utf-8", errors="replace")
                    texts = [t.strip() for t in re.findall(r"<a:t[^>]*>(.*?)</a:t>", xml, flags=re.S) if t.strip()]
                    chunks.append(f"# Slide {index}\n" + "\n".join(texts))
        except Exception as exc:  # noqa: BLE001
            return "", f"pptx 容器不可读：{exc}", False
        return "\n".join(chunks), None, True
    if suffix == ".pdf":
        blob = path.read_bytes()
        return "", ("pdf 仅核验容器与可导出性；无依赖时无法提取正文做结构与字数检查" if blob.startswith(b"%PDF") else "pdf 头部无效"), blob.startswith(b"%PDF")
    return "", f"不支持的扩展名：{suffix}", False


def parse_sections(text: str, suffix: str) -> list[Section]:
    if suffix == ".pptx":
        sections: list[Section] = []
        current: Section | None = None
        for raw in text.splitlines():
            line = raw.strip()
            if not line:
                continue
            match = re.match(r"# Slide (\d+)", line)
            if match:
                current = Section(level=1, title=f"Slide {match.group(1)}", slide=int(match.group(1)))
                sections.append(current)
            elif current is not None:
                current.body.append(line)
        return sections

    lines = text.splitlines()
    sections: list[Section] = []
    current: Section | None = None
    for raw in lines:
        line = raw.rstrip()
        heading = re.match(r"^(#{1,6})\s+(.*\S)\s*$", line)
        if heading:
            current = Section(level=len(heading.group(1)), title=heading.group(2).strip())
            sections.append(current)
            continue
        # 纯文本里也常见「一、目标」「1. 范围」这样的编号标题。
        numbered = re.match(r"^\s*(?:第[一二三四五六七八九十]+[章节]|[一二三四五六七八九十]+、|\d+[.)、])\s*(.+)$", line)
        if numbered and len(numbered.group(1).strip()) <= 40:
            current = Section(level=2, title=numbered.group(1).strip())
            sections.append(current)
            continue
        if current is not None and line.strip():
            current.body.append(line.strip())
    return sections


def empty_sections(sections: list[Section]) -> list[str]:
    """标题在其层级范围内没有任何正文（含子节正文）即视为空节。"""
    empty: list[str] = []
    for index, section in enumerate(sections):
        has_body = bool(section.body)
        if not has_body:
            for later in sections[index + 1:]:
                if later.level <= section.level:
                    break
                if later.body:
                    has_body = True
                    break
        if not has_body:
            empty.append(section.title)
    return empty


def required_hits(sections: list[Section], required: list[tuple[str, list[str]]]) -> tuple[list[str], list[str]]:
    titles = "\n".join(section.title for section in sections).lower()
    hit: list[str] = []
    missing: list[str] = []
    for label, synonyms in required:
        if any(word.lower() in titles for word in synonyms):
            hit.append(label)
        else:
            missing.append(label)
    return hit, missing


def check_document(path: Path, kind: str, min_chars: int | None = None) -> DocReport:
    checks: list[CheckResult] = []
    suffix = path.suffix.lower()

    def add(name: str, ok: bool, detail: str) -> None:
        checks.append(CheckResult(name, ok, detail))

    if not path.exists() or not path.is_file():
        add("exists", False, "文件不存在")
        return DocReport(str(path), kind, checks, 0, 0)

    size = path.stat().st_size
    add("exportable", suffix in SUPPORTED_EXT and size > 0, f"{suffix or '(无扩展名)'} · {size} bytes")
    if suffix not in SUPPORTED_EXT:
        return DocReport(str(path), kind, checks, 0, 0)

    text, error, container_ok = read_text(path)
    add("parseable", container_ok and error is None, error or "正文可提取")

    resolved_kind = normalize_kind(kind, path, text)
    spec = KINDS[resolved_kind]
    sections = parse_sections(text, suffix)
    chars = len(re.sub(r"\s", "", text))
    threshold = spec["min_chars"] if min_chars is None else min_chars

    add(
        "structure",
        len(sections) >= spec["min_sections"],
        f"{len(sections)} 节 / 至少 {spec['min_sections']} 节",
    )
    empty = empty_sections(sections)
    add("no-empty-sections", not empty, "无空节" if not empty else f"空节：{', '.join(empty[:5])}")
    add("min-chars", chars >= threshold, f"{chars} 非空白字符 / 至少 {threshold}")

    if spec["required"]:
        hit, missing = required_hits(sections, spec["required"])
        add(
            "required-sections",
            not missing,
            f"已覆盖 {len(hit)}/{len(spec['required'])}" + (f"；缺：{', '.join(missing)}" if missing else ""),
        )

    # ppt 额外要求：至少 3 页正页（封面之外），每页不是空壳。
    if resolved_kind == "ppt" and suffix == ".pptx":
        slide_count = len(sections)
        add("slide-count", slide_count >= 4, f"{slide_count} 页 / 至少 4 页（含封面）")

    return DocReport(str(path), resolved_kind, checks, len(sections), chars)


GOOD_SAMPLES = {
    "ppt": """# 产品发布演示大纲
## 封面
产品发布会 · 2026 秋季
主讲人、日期、版本号与保密级别统一放在封面右下角，方便会后归档。
## 为什么现在
市场渗透率连续三个季度放缓，用户对响应速度和结果质量的不满集中在少数高频场景。
竞品已经用更短的交互链路覆盖这些场景，窗口期大约还有六个月。
本次发布的目标是把首次有效响应时间压到两秒以内，并让成本对用户可见。
## 产品能力
核心功能包括直答、工具编排、结果核验与本轮小结四块，彼此共享同一条事件流。
差异化在于不隐藏成本、不伪造延迟指标，用户能一眼看到这一轮花了多少、值不值。
关键指标包括首字时间、首个工具时间、整轮完成时间、工具次数与真实 token 用量。
## 交付计划
第一阶段完成指标采集与卡片联调，第二阶段补齐文档质量清单与简单任务回归。
第三阶段做真实设备抽检，第四阶段发布并保留一周的回滚窗口。
每个阶段都指定负责人、验收人和明确的完成定义，避免口头收口。
## 风险与应对
主要风险是模型供应商延迟波动、计价字段缺失和旧网关兼容差异。
缓解动作包括本地缓存真实历史值、缺字段一律显示破折号、保留兼容分支。
回退方案是关闭本轮小结入口但保留指标采集，确保不影响主对话链路。
发布会现场还会演示一次真实提问，用大屏同时展示耗时、工具次数与费用三项结果。
""",
    "manual": """# 智能咖啡机说明书
## 概述
本说明书面向家庭与小办公室用户，介绍智能咖啡机的安装、日常使用、清洁维护与常见故障处理方式。
设备支持胶囊与咖啡粉两种模式，额定功率一千二百瓦，水箱容量一点五升。
首次使用前请完整阅读本手册，并保留包装与购买凭证以便售后处理。
如果对本手册中的任何步骤有疑问，请先联系客服确认，不要自行拆机。
本手册中的图示仅用于说明结构，实际外观以收到的产品为准。
## 安装
拆除外包装，检查机身、水箱、滤网、电源线与说明书是否齐全。
将设备放置在平稳、耐热的台面上，四周预留至少十厘米散热空间。
接入符合规格的接地电源，首次通电会自动进入自检，自检完成后指示灯转为常亮。
安装水箱前请确认滤网已正确卡入，水箱注水至最高刻度以下。
若设备在自检阶段报错，请先检查电源与水箱，再按说明书重置一次。
请勿使用延长线串接多个大功率设备，避免插座过载。
## 使用
按下电源键唤醒屏幕，选择胶囊模式或咖啡粉模式，再选择杯量与浓度。
胶囊模式请放入适配规格的胶囊并合上舱盖；咖啡粉模式请按刻度加入咖啡粉并压平。
按下开始键后设备会预热并开始萃取，萃取过程中请勿移动水箱或打开舱盖。
萃取结束后取出杯子，设备会在三分钟后自动进入待机以节省能耗。
连续制作多杯时建议间隔一分钟，让加热组件恢复到稳定温度。
如果出液速度明显变慢，请先清洁滤网与出水口，再尝试重新萃取。
## 注意事项
请勿在缺水状态下运行设备，避免水泵空转造成损坏。
清洁前请先断电并等待机身冷却，禁止将机身浸入水中。
出现漏水、异味或异常噪音时请立即停用，并联系售后服务中心处理。
长期不使用时请排空水箱、清洁胶囊舱，并断开电源。
请将设备放在儿童接触不到的位置，避免误触高温部件。
任何非官方拆机或改装都会导致保修失效，并可能带来安全风险。
定期除垢建议每三个月一次，水质较硬的地区可缩短到每两个月一次。
若长期停用后再次启用，请先空跑一次清水程序，确认出水正常后再制作饮品。
清洁外壳时请使用微湿软布，避免清洁剂渗入按键缝隙。
""",
    "plan": """# 数据平台迁移计划书
## 目标
在三个月内完成数据平台迁移，保持现有服务可用性不低于百分之九十九。
迁移后核心报表的产出时间缩短一半，历史数据查询延迟控制在可接受范围内。
同时把运维成本和故障恢复时间纳入验收，避免只迁移不改造成新的技术债。
项目结束后要留下一份可执行的迁移手册，让后续值班同学能独立完成回滚。
所有目标都要有可观测指标，避免用主观感受判断迁移是否成功。
## 范围
覆盖数据采集、清洗、存储与报表四条链路，包含调度、权限与监控配套。
不包含历史归档系统和已经下线的实验性功能，相关数据按归档策略冻结。
外部合作方的接口改造由对方负责，本项目只提供联调窗口与验收脚本。
权限模型的差异需要在盘点阶段单独列出，避免切换后出现越权或漏权。
监控告警的阈值与联系人也要随迁移一起切换，不能沿用旧平台的配置。
## 里程碑
第一阶段完成资产盘点、依赖梳理与迁移方案评审，输出可回滚的切换清单。
第二阶段完成双写与影子比对，连续两周抽样一致率达到既定阈值。
第三阶段完成正式切换、流量灰度与全量验收，并保留一周的回滚窗口。
每个里程碑都设置负责人、验收人和明确的完成定义，周会只对未达标项纠偏。
切换前一周冻结非必要发布，把变更窗口留给数据校验和故障演练。
如果影子比对连续两次未达标，自动推迟切换并回到上一阶段排查。
## 风险
主要风险包括数据不一致、切换窗口冲突、回滚失败与关键人员不可用。
数据不一致通过双写比对和抽样校验缓解，差异超过阈值即暂停切换。
窗口冲突通过提前冻结发布日历解决，回滚失败则准备只读降级与人工切换预案。
关键人员不可用时由备份负责人接手，交接清单在切换前一周完成演练。
所有风险都要有触发条件、责任人和止损动作，不能只写一句“加强监控”。
## 验收
以抽样比对、报表核对、连续七天稳定运行和故障演练结果作为验收依据。
迁移后一周内完成成本与延迟复盘，形成可复用的迁移手册与检查清单。
验收会议由业务、运维和安全三方共同签字，任何一方否决都要给出整改项。
未通过验收的系统保持只读或双写状态，不允许直接删除旧平台数据。
验收报告要附上原始指标、抽样明细与回滚演练记录，方便审计复核。
所有遗留问题登记为整改项，明确责任人与复查日期后再关闭验收流程。
""",
}


def empty_second_section(sample: str) -> str:
    lines = sample.splitlines()
    heads = [index for index, line in enumerate(lines) if line.startswith("## ")]
    if len(heads) < 2:
        return sample
    start = heads[1]
    end = heads[2] if len(heads) > 2 else len(lines)
    return "\n".join(lines[: start + 1] + lines[end:])


def run_selftest() -> int:
    failures = 0
    for kind, sample in GOOD_SAMPLES.items():
        with tempfile.TemporaryDirectory() as tmp:
            sample_path = Path(tmp) / f"selftest-{kind}.md"
            sample_path.write_text(sample, encoding="utf-8")
            report = check_document(sample_path, kind)
        ok = report.ok
        failures += 0 if ok else 1
        print(f"[{'PASS' if ok else 'FAIL'}] selftest:{kind}_good "
              f"sections={report.sections} chars={report.chars}")
        if not ok:
            for check in report.checks:
                print(f"    - {check.name}: {'PASS' if check.ok else 'FAIL'} {check.detail}")

        bad_text = empty_second_section(sample)
        with tempfile.TemporaryDirectory() as tmp:
            bad_path = Path(tmp) / f"selftest-{kind}-empty.md"
            bad_path.write_text(bad_text, encoding="utf-8")
            bad = check_document(bad_path, kind)
        rejected = any(check.name == "no-empty-sections" and not check.ok for check in bad.checks)
        failures += 0 if rejected else 1
        print(f"[{'PASS' if rejected else 'FAIL'}] selftest:{kind}_empty_section "
              f"{'rejected' if rejected else 'not-detected'}")

    # 分类器只认文件名 + 首个标题：正文里出现「计划书/大纲」不得改变类型。
    # 回归的是真实事故：同一份审计册改几百字，类型从「计划书」跳到「PPT 大纲」。
    cases = [
        ("2026-11-10-lessons-two-days.md", "# 两天经验蒸馏\n\n这份计划书里提到了里程碑与大纲。", "generic"),
        ("quarterly-plan.md", "# 季度计划\n", "plan"),
        ("slides-outline.md", "# 提纲\n", "ppt"),
    ]
    for name, text, expected in cases:
        actual = normalize_kind("auto", Path(name), text)
        ok = actual == expected
        failures += 0 if ok else 1
        print(f"[{'PASS' if ok else 'FAIL'}] selftest:auto_kind:{name} "
              f"expected={expected} actual={actual}")

    print(f"\nSELFTEST {'PASS' if failures == 0 else 'FAIL'} — {failures} failure(s)")
    return 0 if failures == 0 else 1


def main() -> int:
    parser = argparse.ArgumentParser(description="文档类任务最小质量清单")
    parser.add_argument("paths", nargs="*", help="待检查文件")
    parser.add_argument("--kind", default="auto", choices=["auto", "ppt", "manual", "plan", "generic"])
    parser.add_argument("--min-chars", type=int, default=None)
    parser.add_argument("--json", action="store_true")
    parser.add_argument("--selftest", action="store_true")
    args = parser.parse_args()

    if args.selftest:
        return run_selftest()
    if not args.paths:
        parser.error("至少提供一个文件路径，或使用 --selftest")

    reports = [check_document(Path(item), args.kind, args.min_chars) for item in args.paths]
    if args.json:
        print(json.dumps(
            [
                {
                    "path": report.path,
                    "kind": report.kind,
                    "ok": report.ok,
                    "sections": report.sections,
                    "chars": report.chars,
                    "checks": [check.__dict__ for check in report.checks],
                }
                for report in reports
            ],
            ensure_ascii=False,
            indent=2,
        ))
    else:
        for report in reports:
            label = KINDS[report.kind]["label"]
            print(f"\n[{ 'PASS' if report.ok else 'FAIL' }] {report.path} · {label} · "
                  f"{report.sections} 节 · {report.chars} 字")
            for check in report.checks:
                print(f"    [{'PASS' if check.ok else 'FAIL'}] {check.name}: {check.detail}")
        passed = sum(1 for report in reports if report.ok)
        print(f"\nSUMMARY {passed}/{len(reports)} passed")

    return 0 if all(report.ok for report in reports) else 1


if __name__ == "__main__":
    raise SystemExit(main())
