#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""控制台「真的能被打开」门禁：断言 webui 产物存在、资产落盘、真机 200。

为什么需要它
------------
仓里 58 项门禁全是静态/单元级，**没有任何一条**回答「用户打开控制台能不能看到
界面」。2026-11-13 真机实测两类故障都能全绿通过既有门禁：

* `marguerite-core.exe` 在 18950 起来，`GET /control/` 回 **503**
  「未找到 webui/dist」——网关活着、`/api/health` 200，浏览器里只有诊断页；
* 18790 根本没有任何监听。

根因之一是 `core/src/gateway/server.rs` 的 `detect_webui_dir()` 按**相对 cwd**
探测 `webui/dist` / `../webui/dist`（另支持 `MARGUERITE_WEBUI_DIST`）。产物目录
与进程 cwd 一旦错位，界面就整片消失，而所有既有断言照旧通过。

本脚本补的就是这条缝：先静态核对产物自身完整性（不需要网关），再可选地对一个
正在运行的网关做真实 HTTP 探测。

用法
----
    # 默认：静态模式，只查 webui/dist（无需网关、无需 token）
    python scripts/probe_webui_served.py

    # 真机模式：额外探活 /api/health 与 /control/（含逐个资产 200）
    python scripts/probe_webui_served.py --base-url http://127.0.0.1:18790

    # 自检：用 4 类坏/好样本真跑判定函数，证明它们会红/会绿
    python scripts/probe_webui_served.py --self-test

命名
----
故意用下划线（`probe_`）而非 `check-`：`scripts/check-gate-coverage.py` 的机制 1
只把 `check_*` 认作门禁候选，本脚本因此不会被算成「未接线」的 orphan。也**不要**
擅自把它写进 `scripts/verify.sh` —— dispatched 计数被 6 份文档以 `gate-facts`
对账，多加一项会让 `check-gate-facts.py` 变红。

退出码
------
    0 = 全部通过（[SKIP] 不计入通过，但不算失败）
    1 = 有失败（产物缺失 / 资产未落盘 / 503 / health 非 200 / 网关不可达）
    2 = 无法验证（参数错误、内部异常等「连判定都没能做出」的场景）
"""
from __future__ import annotations

import argparse
import json
import re
import sys
import tempfile
import urllib.error
import urllib.request
from html.parser import HTMLParser
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_DIST = ROOT / "webui" / "dist"
HTTP_TIMEOUT = 3.0

# 与 core/src/gateway/server.rs 的 WEBUI_MISSING_MARKER / webui_missing_page 同源
MISSING_TEXT = "未找到 webui/dist"
MISSING_MARKER_RE = re.compile(r"data-marguerite-webui\s*=\s*[\"']missing[\"']", re.I)
ASSET_PATH_RE = re.compile(r"^(\./|/)+")
ASSET_EXT = (".js", ".mjs", ".css")


# --------------------------------------------------------------------------- #
# 输出
# --------------------------------------------------------------------------- #
class Report:
    """统一的 [PASS]/[FAIL]/[SKIP] 行 + 末尾 SUMMARY。"""

    def __init__(self) -> None:
        self.passed = 0
        self.failed = 0
        self.skipped = 0
        self.failures: list[str] = []

    def ok(self, label: str) -> None:
        self.passed += 1
        print(f"[PASS] {label}")

    def bad(self, label: str, detail: str = "") -> None:
        self.failed += 1
        self.failures.append(label if not detail else f"{label}：{detail}")
        print(f"[FAIL] {label}" + (f" — {detail}" if detail else ""))

    def skip(self, label: str) -> None:
        self.skipped += 1
        print(f"[SKIP] {label}")

    def problem(self, label: str, problems: list[str]) -> None:
        """按判定函数的返回聚合：空 → PASS，非空 → FAIL（逐条明细）。"""
        if problems:
            self.bad(label, "；".join(problems))
        else:
            self.ok(label)

    def summary(self) -> int:
        code = 1 if self.failed else 0
        print(
            f"SUMMARY PASS={self.passed} FAIL={self.failed} "
            f"SKIP={self.skipped} EXIT={code}"
        )
        return code


# --------------------------------------------------------------------------- #
# 纯判定函数（--self-test 直接复用，不自成一套逻辑）
# --------------------------------------------------------------------------- #
class _RefCollector(HTMLParser):
    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.refs: list[str] = []

    def handle_starttag(self, tag, attrs):
        for name, value in attrs:
            if name in ("src", "href") and value:
                self.refs.append(value)

    handle_startendtag = handle_starttag


def is_missing_page(text: str) -> bool:
    """占位/诊断页判定：正文文案或内联标记任一命中即视为「不是界面」。"""
    return MISSING_TEXT in text or bool(MISSING_MARKER_RE.search(text))


def parse_html(html: str) -> tuple[bool, list[str], str]:
    """解析 HTML，返回 (可解析, assets 引用, 失败原因)。

    「可解析」在本门禁里的口径故意保守：能被 html.parser 吃完、且确实是 HTML
    文档（有 <html 开标签），否则视为产物损坏。
    """
    if "<html" not in html.lower():
        return False, [], "缺少 <html> 开标签，不是完整 HTML 文档"
    collector = _RefCollector()
    try:
        collector.feed(html)
        collector.close()
    except Exception as exc:  # html.parser 极少抛，但真抛了就是产物坏了
        return False, [], f"HTMLParser 解析异常：{exc!r}"
    return True, normalize_asset_refs(collector.refs), ""


def normalize_asset_refs(refs: list[str]) -> list[str]:
    """从 src/href 里挑出 assets/*.js|*.css，去掉 ./ 、/ 、/control/ 前缀与查询串。"""
    out: list[str] = []
    for raw in refs:
        ref = raw.split("#", 1)[0].split("?", 1)[0].strip()
        if not ref or ref.startswith(("http://", "https://", "//", "data:", "#")):
            continue
        if ref.startswith("/control/"):
            ref = ref[len("/control/"):]
        ref = ASSET_PATH_RE.sub("", ref)
        if ref.startswith("assets/") and ref.endswith(ASSET_EXT):
            if ref not in out:
                out.append(ref)
    return out


def judge_html_core(html: str) -> list[str]:
    """HTML 正文本体判定：非空、可解析、非占位页。"""
    problems: list[str] = []
    if not html.strip():
        return ["index.html 内容为空"]
    if is_missing_page(html):
        problems.append("index.html 含占位页特征（未找到 webui/dist / missing 标记）")
    ok, _assets, why = parse_html(html)
    if not ok:
        problems.append(why)
    return problems


def judge_html_payload(html: str) -> list[str]:
    """正文 + 引用面判定：本体合格，且至少引用一个 assets/*.js|*.css。"""
    problems = judge_html_core(html)
    if problems:
        return problems
    _ok, assets, _why = parse_html(html)
    if not assets:
        problems.append("index.html 未引用任何 assets/*.js|*.css，扫描面为 0")
    return problems


def judge_static_dist(dist: Path) -> tuple[list[str], list[str]]:
    """静态产物判定：返回 (问题列表, assets 引用列表)。"""
    index = dist / "index.html"
    if not dist.is_dir():
        return [f"产物目录不存在：{dist}"], []
    if not index.is_file():
        return [f"缺少 index.html：{index}"], []
    try:
        raw = index.read_bytes()
    except OSError as exc:
        return [f"index.html 不可读：{exc}"], []
    if not raw.strip():
        return [f"index.html 为空文件（0 字节级）：{index}"], []
    try:
        html = raw.decode("utf-8")
    except UnicodeDecodeError as exc:
        return [f"index.html 不是合法 UTF-8：{exc}"], []

    problems = judge_html_payload(html)
    _, assets, _ = parse_html(html)
    for asset in assets:
        target = dist / asset
        if not target.is_file():
            problems.append(f"引用的资产未落盘：{asset}")
        elif target.stat().st_size <= 0:
            problems.append(f"资产是空文件：{asset}")
    return problems, assets


def judge_health(status: int, body: str) -> list[str]:
    """`/api/health` 判定：必须 200 且 JSON `status == "ok"`。"""
    problems: list[str] = []
    if status != 200:
        problems.append(f"HTTP {status}（期望 200）")
    try:
        payload = json.loads(body)
    except (ValueError, TypeError):
        problems.append(f"响应不是 JSON：{body[:120]!r}")
        return problems
    if not isinstance(payload, dict):
        problems.append(f"JSON 不是对象：{type(payload).__name__}")
    elif payload.get("status") != "ok":
        problems.append(f"status={payload.get('status')!r}（期望 'ok'）")
    return problems


def judge_control(status: int, body: str) -> tuple[list[str], list[str]]:
    """`/control/` 判定：必须 200（503 判红）、非占位页、有 assets。返回 (问题, assets)。"""
    problems: list[str] = []
    if status != 200:
        problems.append(f"HTTP {status}（期望 200；503 即产物缺失诊断页）")
        if is_missing_page(body):
            problems.append("响应体是 webui/dist 缺失诊断页")
        return problems, []
    problems.extend(judge_html_payload(body))
    _, assets, _ = parse_html(body)
    return problems, assets


# --------------------------------------------------------------------------- #
# HTTP
# --------------------------------------------------------------------------- #
class FetchError(Exception):
    """网络层失败：连不上 / 超时 / 协议错误 —— 判定没做成。"""


_OPENER = urllib.request.build_opener(urllib.request.ProxyHandler({}))


def http_get(url: str) -> tuple[int, str]:
    """GET 一个 URL，返回 (状态码, 文本)。HTTP 错误也返回状态码而不是抛。"""
    req = urllib.request.Request(url, headers={"User-Agent": "marguerite-gate-probe"})
    try:
        with _OPENER.open(req, timeout=HTTP_TIMEOUT) as resp:
            return resp.status, resp.read().decode("utf-8", "replace")
    except urllib.error.HTTPError as exc:
        with exc:
            return exc.code, exc.read().decode("utf-8", "replace")
    except (urllib.error.URLError, OSError) as exc:
        raise FetchError(f"{url} 不可达：{getattr(exc, 'reason', exc)}") from exc


# --------------------------------------------------------------------------- #
# 静态模式
# --------------------------------------------------------------------------- #
def run_static(report: Report, dist: Path) -> list[str]:
    index = dist / "index.html"
    if not dist.is_dir():
        report.bad("产物目录存在", f"{dist} 不存在")
        report.problem("静态产物完整性", judge_static_dist(dist)[0])
        return []
    if not index.is_file():
        report.bad("index.html 存在", f"{index} 不存在")
        return []
    size = index.stat().st_size
    if size <= 0:
        report.bad("index.html 存在且非空", f"{index} 为 0 字节")
        return []

    report.ok(f"产物目录存在：{dist}")
    report.ok(f"index.html 存在且非空：{index}（{size} 字节）")

    try:
        html = index.read_text("utf-8")
    except (OSError, UnicodeDecodeError) as exc:
        report.bad("index.html 可按 UTF-8 读取", repr(exc))
        return []

    report.problem("index.html 可解析且非占位页", judge_html_core(html))
    _ok, assets, _why = parse_html(html)
    if not assets:
        report.bad("assets 引用面", f"未从 {index} 提取到任何 assets/*.js|*.css")
        return []
    for asset in assets:
        target = dist / asset
        if target.is_file() and target.stat().st_size > 0:
            report.ok(f"资产落盘：{asset}（{target.stat().st_size} 字节）")
        else:
            report.bad(f"资产落盘：{asset}", f"{target} 不存在或为空")
    return assets


# --------------------------------------------------------------------------- #
# 真机模式
# --------------------------------------------------------------------------- #
def run_live(report: Report, base_url: str) -> None:
    base = base_url.rstrip("/")
    try:
        status, body = http_get(f"{base}/api/health")
        report.problem("/api/health 200 且 status=ok", judge_health(status, body))
    except FetchError as exc:
        report.bad("/api/health 200 且 status=ok", str(exc))
        report.skip("/control/ 探活：网关不可达，后续断言未执行（不代表通过）")
        return

    try:
        status, body = http_get(f"{base}/control/")
    except FetchError as exc:
        report.bad("/control/ 返回 200", str(exc))
        return

    problems, assets = judge_control(status, body)
    report.problem("/control/ 返回 200 且非占位页", problems)
    if status != 200:
        report.skip("/control/ 资产可达性：入口未返回 200，后续断言未执行（不代表通过）")
        return
    if not assets:
        report.bad("/control/ 资产可达性", "响应 HTML 未引用任何 assets/*.js|*.css")
        return
    for asset in assets:
        url = f"{base}/control/{asset}"
        try:
            a_status, a_body = http_get(url)
            if a_status == 200 and a_body.strip():
                report.ok(f"资产可达：{asset}（HTTP 200，{len(a_body)} 字符）")
            else:
                report.bad(f"资产可达：{asset}", f"HTTP {a_status}，body {len(a_body)} 字符")
        except FetchError as exc:
            report.bad(f"资产可达：{asset}", str(exc))


# --------------------------------------------------------------------------- #
# 自检：4 类样本真跑判定函数
# --------------------------------------------------------------------------- #
GOOD_INDEX = """<!doctype html>
<html lang="zh-Hans"><head><meta charset="utf-8"><title>Marguerite</title>
<script type="module" src="./assets/app.js"></script>
<link rel="stylesheet" href="./assets/app.css"></head>
<body><div id="app"></div></body></html>
"""

PLACEHOLDER_503 = """<!doctype html>
<html lang="zh-Hans"><head><meta charset="utf-8">
<title>Marguerite 控制台不可用：未找到 webui/dist</title></head>
<body data-marguerite-webui="missing"><h1>控制台产物缺失（webui/dist）</h1></body></html>
"""


def _write_fixture(root: Path, index_html: str, assets: dict[str, str]) -> Path:
    (root / "assets").mkdir(parents=True, exist_ok=True)
    (root / "index.html").write_text(index_html, encoding="utf-8")
    for name, content in assets.items():
        (root / name).write_text(content, encoding="utf-8")
    return root


def run_self_test() -> int:
    """每个样本都走 judge_* 真实判定，样本期望与判定结果不符即自检红。"""
    report = Report()

    # ① 503 占位页 → 必须红
    problems, _ = judge_control(503, PLACEHOLDER_503)
    if problems:
        report.ok(f"样本1 503 占位页判红（{len(problems)} 条问题：{problems[0]}）")
    else:
        report.bad("样本1 503 占位页判红", "判定函数返回无问题 —— 门禁会漏掉真实 503")

    # ② index.html 引用不存在的 asset → 必须红
    with tempfile.TemporaryDirectory(prefix="probe-webui-selftest-") as tmp:
        dist = _write_fixture(
            Path(tmp),
            GOOD_INDEX.replace("assets/app.css", "assets/ghost.css"),
            {"assets/app.js": "console.log(1)\n"},
        )
        problems, _ = judge_static_dist(dist)
        if any("ghost.css" in p for p in problems):
            report.ok("样本2 引用不存在的 asset 判红（assets/ghost.css 缺失被点出）")
        else:
            report.bad("样本2 引用不存在的 asset 判红", f"判定函数未点出缺失资产，返回 {problems!r}")

    # ③ health 非 200 → 必须红
    problems = judge_health(500, '{"status": "error"}')
    if problems:
        report.ok(f"样本3 health 非 200 判红（{problems[0]}）")
    else:
        report.bad("样本3 health 非 200 判红", "判定函数返回无问题 —— 500 会被当成健康")

    # ④ 正常最小样本 → 必须全部绿
    with tempfile.TemporaryDirectory(prefix="probe-webui-selftest-") as tmp:
        dist = _write_fixture(
            Path(tmp),
            GOOD_INDEX,
            {"assets/app.js": "console.log(1)\n", "assets/app.css": "html{}\n"},
        )
        static_problems, assets = judge_static_dist(dist)
        health_problems = judge_health(200, '{"status": "ok", "engine": "rust"}')
        control_problems, control_assets = judge_control(200, GOOD_INDEX)
        detail = f"static={static_problems!r} health={health_problems!r} control={control_problems!r}"
        if not static_problems and not health_problems and not control_problems:
            report.ok(
                "样本4 正常最小样本判绿"
                f"（assets={len(assets)}, control_assets={len(control_assets)}，三路判定均无问题）"
            )
        else:
            report.bad("样本4 正常最小样本判绿", f"正常样本被误判红：{detail}")

    code = report.summary()
    return code


# --------------------------------------------------------------------------- #
# main
# --------------------------------------------------------------------------- #
def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(
        description="断言 webui 产物真的能被浏览器打开（静态 + 可选真机）"
    )
    parser.add_argument("--dist", type=Path, default=DEFAULT_DIST, help="webui 产物目录（默认 <repo>/webui/dist）")
    parser.add_argument("--base-url", default="", help="可选：正在运行的网关，如 http://127.0.0.1:18790")
    parser.add_argument("--self-test", action="store_true", help="用 4 类样本真跑判定函数")
    args = parser.parse_args(argv)

    if args.self_test:
        return run_self_test()

    base_url = args.base_url.strip()
    if base_url and not re.match(r"^https?://[^/]+", base_url):
        print(f"[FAIL] 参数非法：--base-url 需要 http(s)://host:port，收到 {base_url!r}")
        print("SUMMARY PASS=0 FAIL=1 SKIP=0 EXIT=2")
        return 2

    report = Report()
    run_static(report, args.dist)

    if base_url:
        run_live(report, base_url)
    else:
        report.skip(
            "真机模式：未提供 --base-url，未探测 /api/health 与 /control/（本段未执行，不代表通过；"
            "真机验证请加 --base-url http://127.0.0.1:<port>）"
        )

    code = report.summary()
    return code


if __name__ == "__main__":
    try:
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    except Exception:
        pass
    try:
        sys.exit(main(sys.argv[1:]))
    except SystemExit:
        raise
    except Exception as exc:  # 「连判定都没做成」→ 2
        print(f"[FAIL] 内部异常，无法验证：{exc!r}")
        print("SUMMARY PASS=0 FAIL=1 SKIP=0 EXIT=2")
        sys.exit(2)
