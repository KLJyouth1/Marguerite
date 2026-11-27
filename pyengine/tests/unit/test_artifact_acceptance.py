"""产物验收与回炉回路的行为契约测试。

这套测试的重点不是「代码能跑」，而是三条**可证伪**的断言：

1. 故意注入的每类缺陷都必须被拦下（逐条断言 finding code）；
2. 干净产物必须放行（证明检查器不是无脑全红）；
3. 删掉守卫后同一份坏产物必须变绿、加回必须变红（证明红是守卫造成的，
   而不是别的什么东西碰巧红了）。
"""

from __future__ import annotations

import json
import re
import struct
import zlib
from pathlib import Path

import pytest

from opensquilla.artifact_acceptance import checkers, run_acceptance
from opensquilla.artifact_acceptance.checkers import html as html_checker
from opensquilla.artifact_acceptance.checkers import markdown as md_checker
from opensquilla.artifact_acceptance.checkers import pptx as pptx_checker
from opensquilla.artifact_acceptance.cli import EXIT_FAIL, EXIT_PASS
from opensquilla.artifact_acceptance.cli import main as cli_main
from opensquilla.artifact_acceptance.dual_review import dual_review
from opensquilla.artifact_acceptance.report import (
    AcceptanceReport,
    CheckerResult,
    CheckRun,
    Finding,
)
from opensquilla.artifact_acceptance.tiers import CHECK_TIERS, TIER_HEURISTIC

# --------------------------------------------------------------------------
# 夹具构造
# --------------------------------------------------------------------------


def _write_markdown(path: Path, body: str) -> Path:
    path.write_text(body, encoding="utf-8")
    return path


def _clean_markdown(path: Path) -> Path:
    target = path / "linked.md"
    target.write_text("# 关联文档\n\n正文内容。\n", encoding="utf-8")
    return _write_markdown(
        path / "clean.md",
        "# 总览\n\n"
        "这是一段真实正文，长度足够构成一个章节。\n\n"
        "## 细节\n\n"
        "细则内容在这里。\n\n"
        "| 名称 | 说明 |\n"
        "|---|---|\n"
        "| A | 甲 |\n"
        "| B | 乙 |\n\n"
        "参见 [关联文档](./linked.md)。\n",
    )


def _tiny_png(path: Path, size: int = 8) -> Path:
    def chunk(tag: bytes, data: bytes) -> bytes:
        body = tag + data
        return (
            struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)
        )

    raw = b"".join(b"\x00" + b"\x80\x80\x80" * size for _ in range(size))
    png = (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 2, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(raw))
        + chunk(b"IEND", b"")
    )
    path.write_bytes(png)
    return path


def _build_pptx(
    path: Path,
    *,
    overflow: bool = False,
    empty_slide: bool = False,
    placeholder: bool = False,
    low_res: bool = False,
    offslide: bool = False,
) -> Path:
    from pptx import Presentation
    from pptx.util import Inches, Pt

    prs = Presentation()
    slide = prs.slides.add_slide(prs.slide_layouts[6])

    if not (overflow or placeholder or low_res or offslide or empty_slide):
        box = slide.shapes.add_textbox(Inches(0.6), Inches(0.6), Inches(6), Inches(1))
        box.text_frame.text = "季度经营概览"
        for run in box.text_frame.paragraphs[0].runs:
            run.font.size = Pt(18)
        prs.save(str(path))
        return path

    if overflow:
        box = slide.shapes.add_textbox(Inches(0.5), Inches(0.5), Inches(2), Inches(0.4))
        box.text_frame.word_wrap = True
        paragraph = box.text_frame.paragraphs[0]
        paragraph.text = "这是一段特别长的说明文字，用来触发文本框溢出检测。" * 6
        for run in paragraph.runs:
            run.font.size = Pt(24)
    if placeholder:
        box = slide.shapes.add_textbox(Inches(0.5), Inches(1.5), Inches(6), Inches(0.6))
        box.text_frame.text = "TODO: 填写本页标题"
    if low_res:
        png = _tiny_png(path.parent / "tiny.png")
        slide.shapes.add_picture(str(png), Inches(0.5), Inches(2.2), width=Inches(8))
    if offslide:
        box = slide.shapes.add_textbox(Inches(9.0), Inches(6.9), Inches(4), Inches(2))
        box.text_frame.text = "越界元素"
    if empty_slide:
        prs.slides.add_slide(prs.slide_layouts[6])
    prs.save(str(path))
    return path


def _clean_pptx(path: Path) -> Path:
    return _build_pptx(path / "clean.pptx")


def _clean_html(path: Path) -> Path:
    (path / "pixel.png").write_bytes(_tiny_png(path / "pixel-seed.png").read_bytes())
    return path / "clean.html"


def _write_clean_html(path: Path) -> Path:
    _tiny_png(path / "pixel.png", size=32)
    target = path / "clean.html"
    target.write_text(
        "<!DOCTYPE html><html lang='zh'><head><meta charset='utf-8'>"
        "<title>干净页面</title>"
        "<style>body{max-width:100%;margin:0 auto;font-family:sans-serif}</style>"
        "</head><body>"
        "<h1>季度经营概览</h1>"
        "<p>这是首屏正文，长度超过十二个字符，用于证明首屏不是空的。</p>"
        "<img src='pixel.png' alt='示意图形' width='64' height='64'>"
        "<a href='./clean.html'>自引用链接</a>"
        "</body></html>",
        encoding="utf-8",
    )
    return target


def _browser_ready() -> bool:
    return html_checker._node_executable() is not None and bool(html_checker._playwright_roots())


browser_required = pytest.mark.skipif(
    not _browser_ready(),
    reason="本机缺少 node 或 playwright，HTML 浏览器类检查无法运行（不是通过）",
)


# --------------------------------------------------------------------------
# Markdown：逐类注入
# --------------------------------------------------------------------------


def test_markdown_catches_heading_skip(tmp_path: Path) -> None:
    target = _write_markdown(tmp_path / "skip.md", "# 一级\n\n正文。\n\n### 直接三级\n\n正文。\n")
    report = run_acceptance(target)
    assert not report.passed
    assert "md.heading_skip" in report.findings_by_code()


def test_markdown_catches_empty_section(tmp_path: Path) -> None:
    target = _write_markdown(
        tmp_path / "empty.md", "# 一级\n\n正文。\n\n## 空章节\n\n## 下一节\n\n内容。\n"
    )
    report = run_acceptance(target)
    assert not report.passed
    assert "md.empty_section" in report.findings_by_code()


def test_markdown_catches_table_column_mismatch(tmp_path: Path) -> None:
    body = "# 表格\n\n| a | b |\n|---|---|\n| 1 | 2 | 3 |\n"
    target = _write_markdown(tmp_path / "table.md", body)
    report = run_acceptance(target)
    assert not report.passed
    assert "md.table_column_mismatch" in report.findings_by_code()


def test_markdown_catches_dead_link(tmp_path: Path) -> None:
    target = _write_markdown(tmp_path / "link.md", "# 链接\n\n参见 [不存在](./nope.md)。\n")
    report = run_acceptance(target)
    assert not report.passed
    assert "md.dead_link" in report.findings_by_code()


def test_markdown_placeholder_is_advisory_not_blocking(tmp_path: Path) -> None:
    """启发式判红但整体仍 passed：md.placeholder 只进 findings，不改变 passed。

    真实 docs 431 篇里 59 篇命中它，抽检全部是正文在讨论 TODO/占位符 ——
    这种语义猜测一旦硬拦，就会把合格文档判死。
    """
    target = _write_markdown(tmp_path / "todo.md", "# 草稿\n\nTODO: 补完这一节。\n")
    report = run_acceptance(target)
    assert report.passed, report.findings_by_code()
    assert "md.placeholder" in report.findings_by_code()
    finding = next(f for f in report.findings if f.code == "md.placeholder")
    assert finding.tier() == "heuristic"
    assert finding.is_blocking() is False
    payload = finding.to_dict()
    assert payload["note"] == "该项为启发式检查，只进 findings，不改变 passed"
    assert payload["heuristicReason"]
    assert report.blocking_findings() == []
    assert report.advisory_findings() == [finding]
    assert "不阻断" in report.summary_line()
    as_dict = report.to_dict()
    assert as_dict["counts"]["blocking"] == 0
    assert as_dict["counts"]["advisory"] == 1
    assert as_dict["advisoryCodes"] == ["md.placeholder"]


def test_markdown_clean_passes(tmp_path: Path) -> None:
    target = _clean_markdown(tmp_path)
    report = run_acceptance(target)
    assert report.passed, report.findings_by_code()
    assert report.checked_count() >= 6
    # 外部链接没联网核验，必须显式出现在未覆盖里
    assert any(item.check_id == "md.external_links" for item in report.not_checked)


def test_markdown_bom_is_not_swallowed(tmp_path: Path) -> None:
    """带 BOM 的 Markdown 首行标题必须仍然参与层级判定（Windows 上极常见）。"""
    target = tmp_path / "bom.md"
    target.write_bytes("\ufeff# 一级\n\n正文。\n\n### 三级\n\n正文。\n".encode("utf-8"))
    report = run_acceptance(target)
    assert "md.heading_skip" in report.findings_by_code()


def test_markdown_catches_missing_image(tmp_path: Path) -> None:
    """图片指向不存在的文件：读者看到的是破图，而旧检查器连盲区都没登记。"""
    target = _write_markdown(
        tmp_path / "pic.md",
        "# 图表\n\n下面这张图应该有内容。\n\n![趋势图](./images/trend.png)\n",
    )
    report = run_acceptance(target)
    assert not report.passed
    assert "md.image_missing" in report.findings_by_code()
    finding = next(f for f in report.findings if f.code == "md.image_missing")
    assert "trend.png" in finding.message
    assert finding.evidence["line"] == 5


def test_markdown_existing_image_passes(tmp_path: Path) -> None:
    target = _write_markdown(
        tmp_path / "pic.md",
        "# 图表\n\n下面这张图有内容。\n\n![趋势图](./images/trend.png)\n",
    )
    (tmp_path / "images").mkdir()
    (tmp_path / "images" / "trend.png").write_bytes(b"\x89PNG\r\n\x1a\n")
    report = run_acceptance(target)
    assert "md.image_missing" not in report.findings_by_code()
    assert report.passed, report.findings_by_code()


# --------------------------------------------------------------------------
# 误杀校准暴露出的四处「量具错」：真实 docs 上大面积误判，逐条钉死
# --------------------------------------------------------------------------


def test_markdown_code_span_pipe_is_not_column_mismatch(tmp_path: Path) -> None:
    """行内代码里的 `|` 不是单元格分隔符。

    真实 docs 里 53 处「列数不一致」有 50 处是 `` `/cmd|arg` `` 被硬拆成两列 ——
    这是解析器错，不是产物错。
    """
    fence = "```"
    body = (
        "# 命令\n\n| 命令 | 说明 |\n|---|---|\n"
        "| `/a|b` | 管道写法 |\n"
        + f"| {fence}echo a || b{fence} | 也是管道 |\n"
    )
    target = _write_markdown(tmp_path / "table.md", body)
    report = run_acceptance(target)
    assert "md.table_column_mismatch" not in report.findings_by_code(), report.findings_by_code()


def test_markdown_section_with_only_code_block_is_not_empty(tmp_path: Path) -> None:
    """章节正文是一个代码块 = 有内容。

    真实 docs 里 422 处「空章节」有 400 处是这种 —— 解析器把围栏内容整段遮蔽后误判为空。
    """
    body = "# 一级\n\n正文。\n\n## 示例\n\n```bash\necho hi\n```\n"
    target = _write_markdown(tmp_path / "fence.md", body)
    report = run_acceptance(target)
    assert "md.empty_section" not in report.findings_by_code(), report.findings_by_code()


def test_markdown_file_uri_link_checks_absolute_path(tmp_path: Path) -> None:
    """file:///D:/x 是绝对本地路径，不是相对文档目录的链接。

    旧实现把它拼成 `d:Downloads\\...` 这种必然不存在的路径，真实 docs 里
    1273 处死链有 1252 处是这么来的。
    """
    real = tmp_path / "real.md"
    real.write_text("# 真文件\n", encoding="utf-8")
    body = f"# 链接\n\n[真的]({real.as_uri()})\n\n[假的]({(tmp_path / 'nope.md').as_uri()})\n"
    target = _write_markdown(tmp_path / "uri.md", body)
    report = run_acceptance(target)
    dead = [f for f in report.findings if f.code == "md.dead_link"]
    assert len(dead) == 1, report.findings_by_code()
    assert "nope.md" in dead[0].message
    assert "real.md" not in dead[0].message


def test_markdown_explicit_html_anchor_is_not_dead(tmp_path: Path) -> None:
    """`<a id="s01"></a>` 是合法锚点，不能因为「不是标题 slug」就判死。"""
    body = '<a id="s01"></a>\n\n# 参考\n\n见 [S01](#s01)。\n'
    target = _write_markdown(tmp_path / "anchor.md", body)
    report = run_acceptance(target)
    assert "md.dead_anchor" not in report.findings_by_code(), report.findings_by_code()


# --------------------------------------------------------------------------
# PPTX：逐类注入
# --------------------------------------------------------------------------


def test_pptx_text_overflow_is_advisory(tmp_path: Path) -> None:
    """字形宽度估算是启发式：判红但整体仍 passed。"""
    target = _build_pptx(tmp_path / "overflow.pptx", overflow=True)
    report = run_acceptance(target)
    assert "pptx.text_overflow" in report.findings_by_code()
    finding = next(f for f in report.findings if f.code == "pptx.text_overflow")
    assert finding.tier() == "heuristic"
    assert report.passed, report.findings_by_code()


def test_pptx_catches_empty_slide(tmp_path: Path) -> None:
    target = _build_pptx(tmp_path / "empty.pptx", empty_slide=True)
    report = run_acceptance(target)
    assert not report.passed
    assert "pptx.empty_slide" in report.findings_by_code()


def test_pptx_placeholder_copy_is_advisory(tmp_path: Path) -> None:
    target = _build_pptx(tmp_path / "placeholder.pptx", placeholder=True)
    report = run_acceptance(target)
    assert "pptx.placeholder_copy" in report.findings_by_code()
    assert report.passed, report.findings_by_code()


def test_pptx_low_res_image_is_advisory(tmp_path: Path) -> None:
    target = _build_pptx(tmp_path / "lowres.pptx", low_res=True)
    report = run_acceptance(target)
    assert "pptx.image_low_res" in report.findings_by_code()
    assert report.passed, report.findings_by_code()


def test_pptx_offslide_is_advisory(tmp_path: Path) -> None:
    """越界几何是确定的，但装饰形状出血与元素放错无法区分 —— 只告警。"""
    target = _build_pptx(tmp_path / "offslide.pptx", offslide=True)
    report = run_acceptance(target)
    assert "pptx.offslide" in report.findings_by_code()
    assert report.passed, report.findings_by_code()


def test_pptx_clean_passes(tmp_path: Path) -> None:
    target = _clean_pptx(tmp_path)
    report = run_acceptance(target)
    assert report.passed, report.findings_by_code()
    assert report.checked_count() >= 8


def test_pptx_broken_file_is_reported_not_silently_skipped(tmp_path: Path) -> None:
    target = tmp_path / "broken.pptx"
    target.write_bytes(b"not a zip at all")
    report = run_acceptance(target)
    assert not report.passed
    assert "pptx.readable" in report.findings_by_code()


# --------------------------------------------------------------------------
# HTML：逐类注入（需要真浏览器）
# --------------------------------------------------------------------------


def _write_html(tmp_path: Path, body: str, *, head: str = "") -> Path:
    target = tmp_path / "case.html"
    target.write_text(
        "<!DOCTYPE html><html lang='zh'><head><meta charset='utf-8'><title>用例</title>"
        f"{head}</head><body>{body}</body></html>",
        encoding="utf-8",
    )
    return target


@browser_required
@pytest.mark.webui_browser
def test_html_catches_horizontal_overflow(tmp_path: Path) -> None:
    target = _write_html(tmp_path, "<h1>标题</h1><div style='width:2400px'>超宽</div>")
    report = run_acceptance(target)
    assert not report.passed
    assert "html.horizontal_overflow" in report.findings_by_code()


@browser_required
@pytest.mark.webui_browser
def test_html_catches_mobile_only_overflow(tmp_path: Path) -> None:
    """桌面放得下、手机放不下：这是桌面截图永远看不出来的一类缺陷。"""
    target = _write_html(
        tmp_path,
        "<h1>产品总览</h1><p>这是一段真实的中文正文内容，足够构成首屏关键内容。</p>"
        "<div id='panel' style='width:900px;height:60px'>固定宽度面板</div>",
    )
    report = run_acceptance(target)
    assert not report.passed
    mobile = [f for f in report.findings if f.location.startswith("mobile(390px)")]
    assert mobile, report.findings_by_code()
    assert any(f.code == "html.horizontal_overflow" for f in mobile)
    # 移动视口真跑了，就不许再把它记成「未覆盖」
    assert all(item.check_id != "html.mobile_viewport" for item in report.not_checked)


@browser_required
@pytest.mark.webui_browser
def test_html_screenshots_land_with_readable_names(tmp_path: Path) -> None:
    """证据要真落盘、且文件名能认：面板给了路径，用户点开不能是一串 base64。"""
    target = _write_html(tmp_path, "<h1>标题</h1><div style='width:2400px'>超宽</div>")
    evidence = tmp_path / "evidence"
    report = run_acceptance(target, evidence_dir=evidence)
    overflow = [f for f in report.findings if f.code == "html.horizontal_overflow"]
    assert overflow, report.findings_by_code()
    shots = [str(f.evidence.get("screenshot") or "") for f in overflow]
    shots = [shot for shot in shots if shot]
    assert shots, "几何类问题必须带截图证据，否则面板上「证据」是空的"
    for shot in shots:
        path = Path(shot)
        assert path.exists() and path.stat().st_size > 0, shot
        assert re.fullmatch(r"[a-z0-9-]+\.png", path.name), path.name
        assert "horizontal-overflow" in path.name, path.name


@browser_required
@pytest.mark.webui_browser
def test_html_line_clamp_is_refuted_not_blocked(tmp_path: Path) -> None:
    """多行省略（-webkit-line-clamp）是有意设计，不能把设计判成缺陷。"""

    target = _write_html(
        tmp_path,
        "<style>.clamp{display:-webkit-box;-webkit-box-orient:vertical;"
        "-webkit-line-clamp:2;overflow:hidden;height:40px;width:260px}</style>"
        "<h1>摘要</h1>"
        "<div class='clamp'>这是一段被有意限制为两行的长文本，超出部分由省略控制，"
        "属于版式设计而不是内容被意外裁掉，读者不会因此丢失正文。</div>",
    )
    report = run_acceptance(target)
    refuted = [r for r in report.refuted if r.finding.code == "html.text_clipped"]
    assert refuted, "夹具没有触发可驳回的 text_clipped，这条对照就失去意义"
    assert "line-clamp" in str(refuted[0].counter_evidence.get("reason", ""))
    assert report.passed, report.findings_by_code()


@browser_required
@pytest.mark.webui_browser
def test_html_catches_element_offscreen(tmp_path: Path) -> None:
    target = _write_html(
        tmp_path,
        "<h1>标题</h1><div id='o' style='position:absolute;left:0;top:0;width:2600px'>越界</div>",
    )
    report = run_acceptance(target)
    assert "html.element_offscreen" in report.findings_by_code()


@browser_required
@pytest.mark.webui_browser
def test_html_catches_text_clipped(tmp_path: Path) -> None:
    target = _write_html(
        tmp_path,
        "<h1>标题</h1><div id='c' style='width:120px;overflow:hidden;white-space:nowrap'>"
        "这一段文字一定会被截断因为容器只有一百二十像素宽</div>",
    )
    report = run_acceptance(target)
    assert "html.text_clipped" in report.findings_by_code()


@browser_required
@pytest.mark.webui_browser
def test_html_sr_only_label_is_not_clipped(tmp_path: Path) -> None:
    """sr-only（1px 宽高 + overflow:hidden）是视觉隐藏，不是截断。

    误杀校准里真实产物 4/4 处「文字被截断」都是这种无障碍 label。
    """
    target = _write_html(
        tmp_path,
        "<h1>标题</h1><label style='position:absolute;width:1px;height:1px;"
        "overflow:hidden;white-space:nowrap'>仅供读屏的文字</label>",
    )
    report = run_acceptance(target)
    assert "html.text_clipped" not in report.findings_by_code(), report.findings_by_code()
    assert report.passed, report.findings_by_code()


@browser_required
@pytest.mark.webui_browser
def test_html_offscreen_is_advisory_only(tmp_path: Path) -> None:
    """元素离屏是启发式：进 findings 但不改变 passed。"""
    target = _write_html(
        tmp_path,
        "<h1>标题</h1><div style='position:absolute;left:-9999px;width:40px;height:40px'>"
        "抽屉内容</div><p>正文内容足够长。</p>",
    )
    report = run_acceptance(target)
    assert "html.element_offscreen" in report.findings_by_code()
    assert report.passed, report.findings_by_code()
    assert "不阻断" in report.summary_line()


@browser_required
@pytest.mark.webui_browser
def test_html_catches_resource_404(tmp_path: Path) -> None:
    target = _write_html(tmp_path, "<h1>标题</h1><img src='missing.png' alt='缺失'>")
    report = run_acceptance(target)
    assert "html.resource_error" in report.findings_by_code()


@browser_required
@pytest.mark.webui_browser
def test_html_catches_empty_anchor(tmp_path: Path) -> None:
    target = _write_html(tmp_path, "<h1>标题</h1><a href='#'>空链接</a>")
    report = run_acceptance(target)
    assert "html.empty_anchor" in report.findings_by_code()


@browser_required
@pytest.mark.webui_browser
def test_html_catches_placeholder_copy(tmp_path: Path) -> None:
    target = _write_html(tmp_path, "<h1>标题</h1><p>Lorem ipsum dolor sit amet</p>")
    report = run_acceptance(target)
    assert "html.placeholder_copy" in report.findings_by_code()


@browser_required
@pytest.mark.webui_browser
def test_html_catches_missing_alt(tmp_path: Path) -> None:
    _tiny_png(tmp_path / "ok.png", size=32)
    target = _write_html(tmp_path, "<h1>标题</h1><img src='ok.png' width='32' height='32'>")
    report = run_acceptance(target)
    assert "html.image_missing_alt" in report.findings_by_code()


@browser_required
@pytest.mark.webui_browser
def test_html_catches_console_error(tmp_path: Path) -> None:
    target = _write_html(tmp_path, "<h1>标题</h1><script>throw new Error('boom')</script>")
    report = run_acceptance(target)
    assert "html.console_error" in report.findings_by_code()


@browser_required
@pytest.mark.webui_browser
def test_html_clean_passes(tmp_path: Path) -> None:
    target = _write_clean_html(tmp_path)
    report = run_acceptance(target)
    assert report.passed, report.findings_by_code()
    assert report.checked_count() >= 10


@browser_required
@pytest.mark.webui_browser
def test_html_dual_review_refutes_intentional_ellipsis(tmp_path: Path) -> None:
    """有意省略 + 完整 title 的截断必须被驳回方拦住，不能误报。"""
    target = _write_html(
        tmp_path,
        "<h1>标题</h1>"
        "<div style='width:120px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap' "
        "title='这是完整的标题文本，鼠标悬停即可看到'>这是完整的标题文本，鼠标悬停即可看到</div>"
        "<p>正文内容足够长以填满首屏。</p>",
    )
    report = run_acceptance(target)
    assert "html.text_clipped" not in report.findings_by_code()
    assert any(
        item.get("code") == "html.text_clipped" for item in (r.to_dict() for r in report.refuted)
    )


# --------------------------------------------------------------------------
# 未覆盖项绝不洗成通过
# --------------------------------------------------------------------------


def test_degraded_html_is_not_pass(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    monkeypatch.setattr(html_checker, "_node_executable", lambda: None)
    target = _write_html(tmp_path, "<h1>标题</h1>")
    report = run_acceptance(target)
    assert not report.passed
    assert report.meta.get("degraded") is True
    assert report.checked_count() == 0
    uncovered = {item.check_id for item in report.not_checked}
    assert "html.horizontal_overflow" in uncovered


def test_summary_exposes_not_checked_count(tmp_path: Path) -> None:
    report = run_acceptance(_clean_markdown(tmp_path))
    assert "项未覆盖" in report.summary_line()
    assert report.not_checked_count() >= 1


# --------------------------------------------------------------------------
# 删守卫 → 变绿；加回 → 变红（证明红由守卫造成）
# --------------------------------------------------------------------------


def _blind_checker(ids: tuple[str, ...]):
    def _run(path, **_kwargs):
        return CheckerResult(checks=[CheckRun(check_id=i, status="pass") for i in ids])

    return _run


def test_guard_removal_turns_markdown_green_then_red(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    target = _write_markdown(tmp_path / "bad.md", "# 一级\n\n### 跳级\n\nTODO: 未完成。\n")
    real = checkers.CHECKERS["markdown"]
    assert not run_acceptance(target).passed

    monkeypatch.setitem(checkers.CHECKERS, "markdown", _blind_checker(md_checker.MD_CHECKS))
    assert run_acceptance(target).passed, "守卫被删后本应变绿，说明原来的红与守卫无关"

    monkeypatch.setitem(checkers.CHECKERS, "markdown", real)
    assert not run_acceptance(target).passed, "守卫加回后必须重新变红"


@browser_required
@pytest.mark.webui_browser
def test_guard_removal_turns_html_green_then_red(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    """HTML 也要有同一组对照：红是守卫造成的，不是别的东西。"""

    target = _write_html(
        tmp_path,
        "<h1>报告</h1><p>正文内容足够长，超过十二个字符。</p>"
        "<div style='width:2000px;height:40px'>溢出块</div>",
    )
    real = checkers.CHECKERS["html"]
    assert not run_acceptance(target).passed

    monkeypatch.setitem(checkers.CHECKERS, "html", _blind_checker(html_checker.HTML_CHECKS))
    assert run_acceptance(target).passed, "守卫被删后本应变绿，说明原来的红与守卫无关"

    monkeypatch.setitem(checkers.CHECKERS, "html", real)
    assert not run_acceptance(target).passed, "守卫加回后必须重新变红"


def test_guard_removal_turns_pptx_green_then_red(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    # 用确定性档的缺陷做对照：启发式档本来就不阻断，拿它做「删守卫→变绿」证明不了什么。
    target = _build_pptx(tmp_path / "bad.pptx", empty_slide=True)
    real = checkers.CHECKERS["pptx"]
    assert not run_acceptance(target).passed

    monkeypatch.setitem(checkers.CHECKERS, "pptx", _blind_checker(pptx_checker.PPTX_CHECKS))
    assert run_acceptance(target).passed

    monkeypatch.setitem(checkers.CHECKERS, "pptx", real)
    assert not run_acceptance(target).passed


# --------------------------------------------------------------------------
# 对抗式双评审的驳回规则（不依赖浏览器）
# --------------------------------------------------------------------------


def test_dual_review_refutes_ellipsis_with_title() -> None:
    finding = Finding(
        code="html.text_clipped",
        location="#t",
        message="截断",
        evidence={
            "overflowX": "hidden",
            "overflowY": "visible",
            "textOverflow": "ellipsis",
            "title": "完整文本",
        },
    )
    result = dual_review("html", [finding])
    assert not result.confirmed
    assert (
        result.refuted and result.refuted[0].counter_evidence["method"] == "intentional-truncation"
    )


def test_dual_review_refutes_scrollable_container() -> None:
    finding = Finding(
        code="html.text_clipped",
        location="#s",
        message="截断",
        evidence={"overflowX": "auto", "overflowY": "visible"},
    )
    result = dual_review("html", [finding])
    assert result.refuted and result.refuted[0].counter_evidence["method"] == "computed-style"


def test_dual_review_confirms_when_no_counter_evidence() -> None:
    finding = Finding(
        code="html.text_clipped",
        location="#x",
        message="截断",
        evidence={
            "overflowX": "hidden",
            "overflowY": "visible",
            "textOverflow": "clip",
            "title": "",
            "rect": {"right": 300.0, "bottom": 40.0},
            "rangeRect": {"right": 520.0, "bottom": 40.0},
        },
    )
    result = dual_review("html", [finding])
    assert result.confirmed and not result.refuted


def test_dual_review_refutes_pptx_autofit() -> None:
    finding = Finding(
        code="pptx.text_overflow",
        location="slide 1 shape[0]",
        message="溢出",
        evidence={
            "shrinkAutofit": True,
            "text": "很长" * 40,
            "fontSizePt": 24,
            "availWidthPt": 100,
            "availHeightPt": 30,
        },
    )
    result = dual_review("pptx", [finding])
    assert result.refuted and result.refuted[0].counter_evidence["method"] == "ooxml-autofit"


# --------------------------------------------------------------------------
# 回炉闭环
# --------------------------------------------------------------------------


def test_rework_loop_fixes_all_in_one_round(tmp_path: Path) -> None:
    # 回炉只由确定性档驱动：用两个会阻断的缺陷（跳级标题 + 错列数表格）做夹具，
    # 占位文案已降级为启发式告警，不能再拿来当回炉的驱动源。
    target = _write_markdown(
        tmp_path / "draft.md",
        "# 一级\n\n### 跳级\n\n正文。\n\n## 表格\n\n| a | b |\n|---|---|\n| 1 | 2 | 3 |\n",
    )

    def rework(path: Path, report, round_no: int) -> str:
        text = path.read_text(encoding="utf-8")
        text = text.replace("### 跳级", "## 跳级").replace("| 1 | 2 | 3 |", "| 1 | 2 |")
        path.write_text(text, encoding="utf-8")
        return f"第 {round_no} 轮：补中间标题、修表格列数"

    report = run_acceptance(target, rework=rework)
    assert report.passed
    assert len(report.rounds) == 1
    record = report.rounds[0]
    assert record.round == 2
    assert record.findings_before == 2
    assert len(record.resolved) == 2
    assert not record.persisted and not record.introduced
    assert report.round_line() == "第 2 轮，上轮 2 个问题已修 2 个"


def test_rework_loop_detects_introduced_regression(tmp_path: Path) -> None:
    target = _write_markdown(
        tmp_path / "reg.md",
        "# 一级\n\n### 跳级\n\n正文。\n\n## 表格\n\n| a | b |\n|---|---|\n| 1 | 2 | 3 |\n",
    )

    def rework(path: Path, report, round_no: int) -> str:
        text = path.read_text(encoding="utf-8")
        text = text.replace("### 跳级", "## 跳级").replace("| 1 | 2 | 3 |", "| 1 | 2 |")
        # 修好原来两个问题，但在末尾新加了一张列数不一致的表格（人为制造回归）
        text += "\n## 新表格\n\n| a | b |\n|---|---|\n| 1 | 2 | 3 |\n"
        path.write_text(text, encoding="utf-8")
        return "修好原问题，但新加了一张错列数的表格"

    report = run_acceptance(target, rework=rework, max_rounds=2)
    assert not report.passed
    record = report.rounds[-1]
    assert len(record.resolved) == 2
    assert len(record.introduced) == 1
    assert not record.persisted


def test_rework_same_location_substitution_is_not_a_fix(tmp_path: Path) -> None:
    """把 h3 改成 h4 仍是同一个位置的同一类缺陷，不能因为文案变了就算新问题或已修。"""
    target = _write_markdown(tmp_path / "sub.md", "# 一级\n\n### 跳级\n\n正文。\n")

    def rework(path: Path, report, round_no: int) -> str:
        path.write_text(
            path.read_text(encoding="utf-8").replace("### 跳级", "#### 跳级"),
            encoding="utf-8",
        )
        return "把 h3 换成 h4"

    report = run_acceptance(target, rework=rework, max_rounds=2)
    assert not report.passed
    record = report.rounds[-1]
    assert len(record.persisted) == 1
    assert not record.resolved and not record.introduced


def test_rework_loop_stops_after_three_rounds(tmp_path: Path) -> None:
    target = _write_markdown(tmp_path / "stuck.md", "# 一级\n\n### 跳级\n\nTODO: 待补。\n")
    calls: list[int] = []

    def rework(path: Path, report, round_no: int) -> str:
        calls.append(round_no)
        return "无实质改动"

    report = run_acceptance(target, rework=rework)
    assert not report.passed
    assert calls == [1, 2], "最多 3 轮检查即 2 次返工"
    assert [r.round for r in report.rounds] == [2, 3]


# --------------------------------------------------------------------------
# CLI 退出码
# --------------------------------------------------------------------------


def test_cli_exit_codes(tmp_path: Path) -> None:
    good = _clean_markdown(tmp_path)
    # 退出码必须由确定性档驱动：占位文案只告警，用它验不出 FAIL 分支。
    bad = _write_markdown(tmp_path / "bad.md", "# 一级\n\n### 三级\n\n未完成的正文。\n")

    assert cli_main([str(good)]) == EXIT_PASS
    assert cli_main([str(bad)]) == EXIT_FAIL


def test_cli_writes_json_report(tmp_path: Path) -> None:
    bad = _write_markdown(tmp_path / "bad.md", "# 一级\n\n### 三级\n\n未完成的正文。\n")
    out = tmp_path / "report.json"
    assert cli_main([str(bad), "--json", str(out)]) == EXIT_FAIL
    payload = json.loads(out.read_text(encoding="utf-8"))
    assert payload["passed"] is False
    assert payload["counts"]["notChecked"] >= 1
    assert payload["findings"]
    assert payload["counts"]["blocking"] >= 1
    assert all(item["tier"] for item in payload["findings"])


# --------------------------------------------------------------------------
# 交付门：验收不是一个可选报告，而是「报完成」的闸门
# --------------------------------------------------------------------------


def _delivery_ctx(workspace: Path, media: Path, name: str, *, session: str = "acceptance"):
    from opensquilla.tools.types import CallerKind, ToolContext

    ctx = ToolContext(
        is_owner=True,
        caller_kind=CallerKind.WEB,
        workspace_dir=str(workspace),
        artifact_media_root=str(media),
        artifact_session_id=session,
        session_key=f"agent:main:webchat:{session}",
    )
    ctx.workspace_file_writes.append(
        {
            "created": True,
            "path": str(workspace / name),
            "relative_path": name,
            "name": name,
        }
    )
    return ctx


def _ledger_reports(media: Path) -> list[dict]:
    directory = media / "artifact_acceptance"
    if not directory.is_dir():
        return []
    return [
        json.loads(path.read_text(encoding="utf-8"))["report"]
        for path in sorted(directory.glob("*.json"))
    ]


def test_delivery_gate_blocks_bad_markdown(
    tmp_path: Path,
    artifact_acceptance_gate: None,
) -> None:
    """交付门：坏产物不许进交付，且失败摘要要带位置（foundings 即回炉输入）。"""

    from opensquilla.engine.artifact_delivery import (
        auto_publish_omitted_workspace_artifacts,
    )

    workspace = tmp_path / "workspace"
    workspace.mkdir()
    media = tmp_path / "media"
    _write_markdown(workspace / "draft.md", "# 一级\n\n### 跳级\n\nTODO: 待补。\n")
    ctx = _delivery_ctx(workspace, media, "draft.md")

    result = auto_publish_omitted_workspace_artifacts(
        ctx,
        final_text="Created draft.md for you.",
    )

    assert result.artifacts == []
    assert any("验收未通过" in summary for summary in result.failure_summaries)
    joined = " ".join(result.failure_summaries)
    assert "md.heading_skip" in joined or "md.placeholder" in joined
    reports = _ledger_reports(media)
    assert reports and reports[0]["passed"] is False
    assert reports[0]["findings"]


def test_delivery_gate_passes_clean_markdown(
    tmp_path: Path,
    artifact_acceptance_gate: None,
) -> None:
    """反向对照：干净产物必须放行，否则闸门就是无脑全红。"""

    from opensquilla.engine.artifact_delivery import (
        auto_publish_omitted_workspace_artifacts,
    )

    workspace = tmp_path / "workspace"
    workspace.mkdir()
    media = tmp_path / "media"
    _clean_markdown(workspace)
    ctx = _delivery_ctx(workspace, media, "clean.md")

    result = auto_publish_omitted_workspace_artifacts(
        ctx,
        final_text="Created clean.md and linked.md for you.",
    )

    assert result.failure_summaries == []
    names = {artifact["name"] for artifact in result.artifacts}
    assert "clean.md" in names
    reports = _ledger_reports(media)
    assert reports
    assert all(report["passed"] for report in reports)
    assert all(report["counts"]["checked"] > 0 for report in reports)


def test_delivery_gate_off_publishes_the_same_bad_file(tmp_path: Path) -> None:
    """删掉守卫的对照：同一份坏文件在闸门关闭时必须能交付。"""

    from opensquilla.engine.artifact_delivery import (
        auto_publish_omitted_workspace_artifacts,
    )

    workspace = tmp_path / "workspace"
    workspace.mkdir()
    media = tmp_path / "media"
    _write_markdown(workspace / "draft.md", "# 一级\n\n### 跳级\n\nTODO: 待补。\n")
    ctx = _delivery_ctx(workspace, media, "draft.md")

    result = auto_publish_omitted_workspace_artifacts(
        ctx,
        final_text="Created draft.md for you.",
    )

    assert [artifact["name"] for artifact in result.artifacts] == ["draft.md"]
    assert result.failure_summaries == []


def test_delivery_gate_blocks_empty_slide_pptx(
    tmp_path: Path,
    artifact_acceptance_gate: None,
) -> None:
    from pptx import Presentation

    from opensquilla.engine.artifact_delivery import (
        auto_publish_omitted_workspace_artifacts,
    )

    workspace = tmp_path / "workspace"
    workspace.mkdir()
    media = tmp_path / "media"
    deck = Presentation()
    deck.slides.add_slide(deck.slide_layouts[1])
    deck.save(workspace / "blank.pptx")
    ctx = _delivery_ctx(workspace, media, "blank.pptx")

    result = auto_publish_omitted_workspace_artifacts(
        ctx,
        final_text="Created blank.pptx for you.",
    )

    assert result.artifacts == []
    assert any("pptx.empty_slide" in summary for summary in result.failure_summaries)


def test_delivery_gate_checks_the_bytes_it_ships(
    tmp_path: Path,
    artifact_acceptance_gate: None,
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """预检字节通过、磁盘随后被改写：交付的仍是预检字节，验收也该对预检字节负责。"""

    import opensquilla.engine.artifact_delivery as artifact_delivery

    workspace = tmp_path / "workspace"
    workspace.mkdir()
    media = tmp_path / "media"
    _clean_markdown(workspace)
    real_validate = artifact_delivery.validate_artifact_for_delivery

    def validate_then_corrupt(*args: object, **kwargs: object) -> object:
        report = real_validate(*args, **kwargs)
        (workspace / "clean.md").write_text("# 一级\n\nTODO: 已被改写。\n", encoding="utf-8")
        return report

    monkeypatch.setattr(
        artifact_delivery,
        "validate_artifact_for_delivery",
        validate_then_corrupt,
    )
    ctx = _delivery_ctx(workspace, media, "clean.md")

    result = artifact_delivery.auto_publish_omitted_workspace_artifacts(
        ctx,
        final_text="Created clean.md and linked.md for you.",
    )

    assert "clean.md" in {artifact["name"] for artifact in result.artifacts}
    reports = _ledger_reports(media)
    assert reports and all(report["passed"] for report in reports)
    # 没有遗留验收副本
    assert not list(workspace.glob(".clean.accept-*"))


# --------------------------------------------------------------------------
# 分档：25 条必须一条不漏地登记，且确定性/启发式的划分不许漂
# --------------------------------------------------------------------------


def test_every_check_id_has_a_tier_and_none_is_missing() -> None:
    declared = (
        list(md_checker.MD_CHECKS)
        + list(pptx_checker.PPTX_CHECKS)
        + list(html_checker.HTML_CHECKS)
    )
    assert len(declared) == 25, declared
    assert len(set(declared)) == 25, "checkId 有重复"
    missing = sorted(set(declared) - set(CHECK_TIERS))
    assert not missing, f"这些检查项没登记档位：{missing}"
    extra = sorted(set(CHECK_TIERS) - set(declared))
    assert not extra, f"档位表里有已不存在的检查项：{extra}"


def test_heuristic_tier_holds_exactly_the_eleven_evidence_backed_checks() -> None:
    """启发式档的名单是有校准数据支撑的，增删都必须同时改测试与 tiers.py 的理由。"""
    heuristic = {code for code, tier in CHECK_TIERS.items() if tier == TIER_HEURISTIC}
    assert heuristic == {
        "md.placeholder",
        "pptx.text_overflow",
        "pptx.image_low_res",
        "pptx.offslide",
        "pptx.placeholder_copy",
        "pptx.empty_placeholder",
        "html.element_offscreen",
        "html.text_clipped",
        "html.empty_anchor",
        "html.placeholder_copy",
        "html.first_screen_empty",
    }


def test_builtin_artifacts_tool_survives_engine_first_import_order() -> None:
    """先导入 engine.artifact_delivery 时，`artifact.publish` 工具不许静默消失。

    回归：`tools/builtin/artifacts.py` 曾在模块级导入 `engine.artifact_delivery`，
    而后者又导入 `opensquilla.tools.*` —— 成环后整个 builtin 模块导入失败，
    只留一条 `builtin_tool.import_failed` warning（工具直接不注册）。
    进程内测试永远看不到它，因为测试的导入顺序恰好避开了环，所以必须开子进程验。
    """

    import subprocess
    import sys

    proc = subprocess.run(
        [
            sys.executable,
            "-c",
            "import opensquilla.engine.artifact_delivery;"
            "from opensquilla.tools import registry;"  # noqa: F401 - 触发 tools 包初始化
            "import opensquilla.tools.builtin.artifacts as m;"
            "print('IMPORTED', m.__name__)",
        ],
        capture_output=True,
        text=True,
        encoding="utf-8",
        check=False,
    )
    assert proc.returncode == 0, proc.stderr[-2000:]
    assert "IMPORTED opensquilla.tools.builtin.artifacts" in proc.stdout
    assert "builtin_tool.import_failed" not in proc.stderr


def test_report_with_only_advisory_findings_stays_passed() -> None:
    """报告层口径：只有启发式 finding 时 passed 仍为 True，且每条都写明不阻断。"""
    report = AcceptanceReport(
        kind="markdown",
        path="x.md",
        passed=True,
        findings=[
            Finding(code="md.placeholder", location="x.md:3", message="疑似占位符"),
            Finding(code="md.empty_section", location="x.md:9", message="空章节"),
        ],
    )
    assert report.passed
    assert len(report.blocking_findings()) == 1
    assert [f.code for f in report.advisory_findings()] == ["md.placeholder"]
    assert report.summary_line().endswith("（其中 1 项为启发式，不阻断）")
    heuristic_payload = next(
        f.to_dict() for f in report.findings if f.code == "md.placeholder"
    )
    assert heuristic_payload["blocking"] is False
    assert heuristic_payload["note"] == "该项为启发式检查，只进 findings，不改变 passed"
    assert heuristic_payload["heuristicReason"]
    deterministic_payload = next(
        f.to_dict() for f in report.findings if f.code == "md.empty_section"
    )
    assert deterministic_payload["blocking"] is True
    assert "note" not in deterministic_payload
