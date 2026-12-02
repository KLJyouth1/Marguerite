#!/usr/bin/env python3
"""对外官网「发布面」审计（纯标准库）。

`website/` 是唯一一份官网源码，由 FastAPI/nginx 同源托管（单官网，2026-11-14）。
部署包原样携带 `website/`，不再有 GitHub Pages 或第二份 `static/` 副本 ——
于是 `website/` 里的每一个文件都会随包公开，而发布前没有任何门禁会看它们一眼。

本门禁审计**发布面本身**，不审计首页长相（那是 `check-website-authority.py` 的职责）：

  P1 publish_root_untracked   `website/` 下存在「既没被跟踪、也没被忽略」的文件：
                               下一次 `git add -A` 就会把它带进发布面，
                               而它在发布前不经过任何官网门禁。
  P2 prototype_published      文件名像原型/草稿（prototype / draft / wip / …）的文件
                               一旦被跟踪就会直接公开 —— 原型要留在仓库里，但不许进
                               发布面。
  P3 stale_paper_id           HarnessMM 的正确编号是 `arXiv:2610.32813`；用户规格里的
                               `2610.28123` 指向一篇太阳物理论文，公开面引用它等于
                               把错误出处挂在自己名下。
  P4 unsourced_figure         两位小数的百分比（`87.93%` 这种论文图形状）若同一行没有
                               出处标记，就是「无来源的对外数字」。
  P5 dead_internal_link       公开页面里的站内链接（`.html` 与 `assets/…`）必须解析得到
                               文件，否则是公开 404。
  P6 forbidden_claim_word     无支撑的极限话术（与外观门禁同一份词表）。

覆盖范围 = **已跟踪的 `website/` 文件**（Pages 检出 master 后能拿到的就是这一份）。
原型这类「尚未跟踪」的文件不进覆盖范围，但由 P1/P2 挡住发布路径。

退出码：0 通过；1 有缺陷；2 无法测量（AGENTS.md §8：无法测量 ≠ 通过）。
"""
from __future__ import annotations

import argparse
import re
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SITE = ROOT / "website"

# HarnessMM 出处勘误：规格里给的号是太阳物理论文，真实编号见 bench/harnessmm 报告。
STALE_PAPER_ID = "2610.28123"
CANON_PAPER_ID = "2610.32813"

DRAFT_NAME = re.compile(
    r"(?i)(?:^|[._-])(?:prototype|proto|draft|wip|tmp|temp|scratch|unpublished)(?:[._-]|$)"
)
FIGURE_2DP = re.compile(r"\d+\.\d{2}(?!\d)\s*%")
# 出处必须落到**可指认**的东西：论文编号，或「这是我们自己测的」。
# 光写「论文里的 87.93%」不算出处 —— 那正是本门禁要抓的无来源数字。
PROVENANCE = re.compile(r"(?i)arxiv|实测|本仓|本地|measured")
FORBIDDEN_CLAIMS = re.compile(r"全网第一|业界领先|遥遥领先|最强|颠覆性|革命性")
LINK_ATTR = re.compile(r"(?:href|src)\s*=\s*\"([^\"]+)\"")
SCRIPT_SRC = re.compile(r"<script[^>]+src\s*=\s*\"([^\"]+)\"", re.IGNORECASE)
REMOTE_ORIGIN = re.compile(r"^https?://", re.IGNORECASE)


@dataclass(frozen=True)
class Finding:
    rule: str
    path: str
    line: int
    message: str


def git_ls(args: list[str]) -> list[str] | None:
    proc = subprocess.run(
        ["git", "ls-files", *args],
        cwd=ROOT,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    if proc.returncode != 0:
        return None
    return [
        p.decode("utf-8", "replace")
        for p in proc.stdout.split(b"\0")
        if p
    ]


def published_surface() -> list[str] | None:
    """Pages 会发布的文件 = git 索引里已跟踪的 website/ 文件（且磁盘上存在）。"""
    tracked = git_ls(["-z", "--", "website"])
    if tracked is None:
        return None
    return [p for p in tracked if (ROOT / p).is_file()]


def rule_publish_root_untracked(untracked: list[str]) -> list[Finding]:
    """未跟踪且未被忽略的文件 = 下一次 `git add -A` 就会进入发布面的候选。"""
    findings: list[Finding] = []
    for path in untracked:
        if DRAFT_NAME.search(Path(path).name):
            continue
        findings.append(
            Finding(
                "publish_root_untracked",
                path,
                0,
                "既未跟踪也未忽略：下一次 `git add -A` 就会把它带进发布面，"
                "而它没经过任何官网门禁 —— 要么纳入版本管理并接受门禁，要么移出 website/",
            )
        )
    return findings


def rule_prototype_published(tracked: list[str]) -> list[Finding]:
    """原型/草稿一旦被跟踪就会原样公开。"""
    return [
        Finding(
            "prototype_published",
            path,
            0,
            "原型/草稿文件被跟踪了：部署包会把它当公开页面发布 —— "
            "请改名成正式页面并补门禁，或把它移出 website/（留在 docs/design/ 下）",
        )
        for path in tracked
        if DRAFT_NAME.search(Path(path).name)
    ]


def rule_stale_paper_id(pages: dict[str, str]) -> list[Finding]:
    findings: list[Finding] = []
    for path, text in pages.items():
        for lineno, line in enumerate(text.splitlines(), 1):
            if STALE_PAPER_ID in line:
                findings.append(
                    Finding(
                        "stale_paper_id",
                        path,
                        lineno,
                        f"引用了已勘误的论文编号 {STALE_PAPER_ID}（那是太阳物理论文）；"
                        f"HarnessMM 的正确编号是 {CANON_PAPER_ID}",
                    )
                )
    return findings


def rule_unsourced_figure(pages: dict[str, str]) -> list[Finding]:
    findings: list[Finding] = []
    for path, text in pages.items():
        for lineno, line in enumerate(text.splitlines(), 1):
            for match in FIGURE_2DP.finditer(line):
                if not PROVENANCE.search(line):
                    findings.append(
                        Finding(
                            "unsourced_figure",
                            path,
                            lineno,
                            f"对外数字 {match.group(0).strip()} 同行没有出处标记"
                            f"（arXiv / 实测 / 本仓 / 本地 之一）",
                        )
                    )
    return findings


def rule_forbidden_claims(pages: dict[str, str]) -> list[Finding]:
    findings: list[Finding] = []
    for path, text in pages.items():
        for lineno, line in enumerate(text.splitlines(), 1):
            for match in FORBIDDEN_CLAIMS.finditer(line):
                findings.append(
                    Finding(
                        "forbidden_claim_word",
                        path,
                        lineno,
                        f"无支撑话术：{match.group(0)}",
                    )
                )
    return findings


def rule_dead_internal_link(pages: dict[str, str]) -> list[Finding]:
    """站内链接必须解析得到文件 —— 否则是一个公开 404。"""
    findings: list[Finding] = []
    for path, text in pages.items():
        for lineno, line in enumerate(text.splitlines(), 1):
            for raw in LINK_ATTR.findall(line):
                target = raw.split("#", 1)[0].split("?", 1)[0].strip()
                if not target or REMOTE_ORIGIN.match(target):
                    continue
                if target.startswith(("/", "mailto:", "tel:", "data:", "javascript:")):
                    continue
                # 相对链接按「页面所在目录」解析（子目录页面引用同目录脚本 / ../上级资源），
                # 不能一律按站点根解析——2026-12-02：website/admin/ 下的页面因此被整批误报死链。
                resolved = ((ROOT / path).parent / target).resolve()
                try:
                    resolved.relative_to(SITE.resolve())
                except ValueError:
                    continue
                if not resolved.exists():
                    findings.append(
                        Finding(
                            "dead_internal_link",
                            path,
                            lineno,
                            f"站内链接指向不存在的文件：{raw}",
                        )
                    )
    return findings


def rule_remote_script(pages: dict[str, str]) -> list[Finding]:
    """公开页面不得从远端加载脚本：既断网即坏，也等于把访问数据交给第三方。"""
    findings: list[Finding] = []
    for path, text in pages.items():
        for lineno, line in enumerate(text.splitlines(), 1):
            for match in SCRIPT_SRC.finditer(line):
                src = match.group(1).strip()
                if REMOTE_ORIGIN.match(src):
                    findings.append(
                        Finding(
                            "remote_script",
                            path,
                            lineno,
                            f"从远端加载脚本：{src}（官网必须完全本地自持）",
                        )
                    )
    return findings


def collect_findings() -> tuple[list[Finding], list[str]]:
    tracked = published_surface()
    untracked = git_ls(["-z", "--others", "--exclude-standard", "--", "website"])
    if tracked is None or untracked is None:
        return [], ["git ls-files 失败 —— 无法测量发布面"]
    pages = {
        path: (ROOT / path).read_text(encoding="utf-8", errors="replace")
        for path in tracked
        if path.endswith((".html", ".htm"))
    }
    findings: list[Finding] = []
    findings += rule_publish_root_untracked(untracked)
    findings += rule_prototype_published(tracked)
    findings += rule_stale_paper_id(pages)
    findings += rule_unsourced_figure(pages)
    findings += rule_forbidden_claims(pages)
    findings += rule_dead_internal_link(pages)
    findings += rule_remote_script(pages)
    return findings, []


def self_test() -> int:
    """反例自测：每一类缺陷都必须被抓到，干净样本必须放过。"""
    checks: list[tuple[str, bool]] = []

    untracked = ["website/edg-studio.prototype.html", "website/secret-new.html"]
    got = [f.rule for f in rule_publish_root_untracked(untracked)]
    checks.append(
        ("未跟踪的原型被放过、其它未跟踪文件被抓",
         got == ["publish_root_untracked"]),
    )

    got = [f.rule for f in rule_prototype_published(
        ["website/edg-studio.prototype.html", "website/index.html"])]
    checks.append(("被跟踪的原型被抓", got == ["prototype_published"]))

    pages = {"website/x.html": f"论文：arXiv:{STALE_PAPER_ID}"}
    got = [f.rule for f in rule_stale_paper_id(pages)]
    checks.append(("勘误前的论文编号被抓", got == ["stale_paper_id"]))
    got = [f.rule for f in rule_stale_paper_id(
        {"website/x.html": f"论文：arXiv:{CANON_PAPER_ID}"})]
    checks.append(("正确编号被放过", got == []))

    pages = {"website/x.html": "<p>Actor Token −87.93%</p>"}
    got = [f.rule for f in rule_unsourced_figure(pages)]
    checks.append(("无来源的论文图被抓住", got == ["unsourced_figure"]))
    got = [f.rule for f in rule_unsourced_figure(
        {"website/x.html": "<p>实测 Actor Token −87.93%（arXiv:2601.1）</p>"})]
    checks.append(("有出处标记的同类数字被放过", got == []))
    got = [f.rule for f in rule_unsourced_figure(
        {"website/x.html": "<li>论文里的 <b>87.93%</b> 只在某一格成立</li>"})]
    checks.append(("只说「论文里的」而没给出处的数字被抓住", got == ["unsourced_figure"]))
    got = [f.rule for f in rule_unsourced_figure(
        {"website/x.html": "<b style=\"--w:78.7%\"></b>"})]
    checks.append(("CSS 百分比不被误判", got == []))

    got = [f.rule for f in rule_forbidden_claims({"website/x.html": "业界领先"})]
    checks.append(("极限话术被抓", got == ["forbidden_claim_word"]))

    got = [f.rule for f in rule_dead_internal_link(
        {"website/x.html": '<a href="nope.html">x</a>'})]
    checks.append(("站内死链被抓", got == ["dead_internal_link"]))
    got = [f.rule for f in rule_dead_internal_link(
        {"website/x.html": '<a href="index.html">x</a> <a href="https://x.io/">y</a>'})]
    checks.append(("存在的站内链接与外链被放过", got == []))
    got = [f.rule for f in rule_dead_internal_link(
        {"website/x.html": '<a href="assets/nope.png">x</a>'})]
    checks.append(("站内资源死链被抓", got == ["dead_internal_link"]))
    got = [f.rule for f in rule_dead_internal_link(
        {"website/admin/x.html": '<script src="admin.js"></script><a href="../site-auth.js">s</a>'})]
    checks.append(("子目录页面的同目录与上级链接按页面位置解析", got == []))
    got = [f.rule for f in rule_dead_internal_link(
        {"website/admin/x.html": '<a href="nope.html">x</a>'})]
    checks.append(("子目录页面的站内死链被抓", got == ["dead_internal_link"]))

    got = [f.rule for f in rule_remote_script(
        {"website/x.html": '<script src="https://cdn.example/x.js"></script>'})]
    checks.append(("远端脚本被抓", got == ["remote_script"]))
    got = [f.rule for f in rule_remote_script(
        {"website/x.html": '<script src="main.js"></script>'})]
    checks.append(("本地脚本被放过", got == []))

    failed = [name for name, ok in checks if not ok]
    for name, ok in checks:
        print("  [%s] %s" % ("PASS" if ok else "FAIL", name))
    print("SELF_TEST website-publish-surface checks=%d failed=%d" % (len(checks), len(failed)))
    return 0 if not failed else 1


def main() -> int:
    parser = argparse.ArgumentParser(description="对外官网发布面审计")
    parser.add_argument("--self-test", action="store_true", help="跑反例自测并退出")
    args = parser.parse_args()
    try:
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
        if hasattr(sys.stderr, "reconfigure"):
            # 失败原因走 stderr；只配 stdout 时 Windows 按 cp936 落盘，读回来是乱码。
            sys.stderr.reconfigure(encoding="utf-8", errors="replace")
    except (OSError, ValueError) as exc:
        # 不静默吞：stdout 重配置失败只影响输出编码，审计仍继续，但必须留痕。
        # F3（门禁强度自审）禁止 `except ...: pass`，这里改为显式降级 + stderr 告警。
        print(f"[WARN] stdout reconfigure failed: {exc}", file=sys.stderr)

    if args.self_test:
        return self_test()

    if not SITE.is_dir():
        print("[FAIL] website/ 不存在 —— 无法测量发布面")
        return 2

    findings, errors = collect_findings()
    if errors:
        for line in errors:
            print("[FAIL] %s" % line)
        return 2
    if findings:
        print("[FAIL] 官网发布面审计 %d 处缺陷：" % len(findings))
        for item in findings:
            where = "%s:%d" % (item.path, item.line) if item.line else item.path
            print("   - [%s] %s %s" % (item.rule, where, item.message))
        return 1

    tracked = published_surface() or []
    print(
        "[PASS] 官网发布面 —— 已跟踪 %d 个文件全部过审（编号 %s / 数字出处 / 站内链接 / "
        "远端脚本 / 极限话术 / 未跟踪候选）" % (len(tracked), CANON_PAPER_ID)
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
