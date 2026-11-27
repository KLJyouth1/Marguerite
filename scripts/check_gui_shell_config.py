#!/usr/bin/env python3
"""gui 壳（Tauri 2）架构不变量守卫。

# 为什么需要它（2026-10-21 的真实事故）

那次审计做的第一件事是"生效链四层核查"，读到 `tauri.conf.json` 才发现：

    windows[0].url   = "http://localhost:18790/control/"   → 加载 webui（Vue）
    frontendDist     = "webui/dist"
    bundle.resources = [...]                                → 不含 gui/dist

也就是说 `gui/src`（React，22 个面板 / 5597 行 / 70 个测试）**从未进入安装包，
主窗口也从不加载它**。在此之前，整整一轮"面板审计"修的全是用户看不见的代码。

这个事实在仓库里没有任何自动化守卫，只靠 AGENTS.md 的一段注释提醒。
注释会被忽略，守卫不会。

# 本脚本断言的九条不变量

1. 主窗口 `url` 指向网关 `/control/`，或指向 `splash.html` 且 `lib.rs` 具备
   「就绪后 navigate 到 /control/」的完整链路（2026-10-23 起的真实启动流程）；
2. `frontendDist` 是 `webui/dist`（唯一前端产物来源）；
3. `bundle.resources` 只声明 webui 的资源，**不声明** `gui/dist`；
4. `beforeDevCommand` 不再启动一个已不存在的前端 dev server；
5. `gui/src` 目录不存在（前端已归档，见 docs/prd/2026-10-21-gui-react-retire.md）；
6. splash 页的「跳过」入口必须首帧可见（不得延迟到 N 秒才显示）；
7. splash 的品牌额外停留上限不超过 1.2s，且禁止恢复 2026-10-29 的 6–30s 随机纯等待；
8. `script-src` 不得含 `unsafe-inline`，splash/index 不得含内联脚本或内联事件属性；
9. splash.js 的「进入控制台」不得写死回环端口，必须经 `app_control_url` 由壳下发。

> 第 9 条补的是 2026-11-14 修复的漏网：此前 `splash.js` 写死
> `http://localhost:18790/control/`，而本脚本只读 `splash.html`、
> `check-hardcoded-values.py` 的扫描范围又只有 `webui/src`（不含 `webui/public`），
> 于是「改端口忘改 splash」没有任何门禁能看见。

退出码：0 = 全部成立；1 = 有不变量被破坏（逐条打印原因）。
`--self-check`：用合成夹具验证判定函数本身（不依赖当前工作区），0 = 自检通过。
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CONF = ROOT / "gui" / "src-tauri" / "tauri.conf.json"
LIB_RS = ROOT / "gui" / "src-tauri" / "src" / "lib.rs"
SPLASH_PAGE = ROOT / "webui" / "public" / "splash.html"
SPLASH_SCRIPT = ROOT / "webui" / "public" / "splash.js"
INDEX_PAGE = ROOT / "webui" / "index.html"

# 网关托管前端的位置。桌面端是"壳 + 网关托管"架构，不是"壳 + 本地 dist"。
GATEWAY_CONTROL_PATH = "/control/"
SPLASH_URL = "splash.html"

# 「品牌额外停留」的硬上限。2026-11-03 撤销 6–30s 随机等待时定的预算：
# 实测真实初始化只要 0.6–1.1s，任何为观感追加的停留都不得超过这个数。
SPLASH_MAX_DWELL_BUDGET_MS = 1_200

# 2026-10-29（43158daa4）曾引入的随机纯等待特征；禁止回潮。
LEGACY_SPLASH_TOKENS = ("MIN_SPLASH_MS", "MAX_SPLASH_MS", "splash_target_ms")


def _rust_u64(lib_src: str, const_name: str) -> int | None:
    """读取 `const NAME: u64 = 1_200;` 的数值（允许下划线分隔）。"""
    match = re.search(rf"const\s+{const_name}\s*:\s*u64\s*=\s*(\d[\d_]*)", lib_src)
    if not match:
        return None
    return int(match.group(1).replace("_", ""))


def _splash_branch(lib_src: str) -> str | None:
    """截出「已就绪 → 导航主窗口」这一段，用来锁住分支内不得再 sleep。

    只认第一次出现的就绪判定之后、第一次取 main 窗口之前；找不到返回 None（交给
    其它不变量判断，避免本函数在合成夹具上假红）。
    """
    marker = "if matches!(last, ControlProbe::Ready) {"
    start = lib_src.find(marker)
    if start < 0:
        return None
    end = lib_src.find('get_webview_window("main")', start)
    if end < 0:
        return None
    return lib_src[start:end]


def check_main_window_url(url: str, lib_src: str) -> list[str]:
    """判定主窗口 URL 是否属于两种合法启动模式之一。

    纯函数：不读磁盘，`lib_src` 由调用方注入，因而可用合成夹具自检。
    """
    if GATEWAY_CONTROL_PATH in url:
        return []
    if url == SPLASH_URL:
        failures: list[str] = []
        if "fn control_url()" not in lib_src:
            failures.append("splash 启动模式要求 lib.rs 定义 control_url()")
        if "win.navigate(" not in lib_src:
            failures.append("splash 启动模式要求 lib.rs 在就绪后调用 win.navigate(...)")
        if GATEWAY_CONTROL_PATH not in lib_src:
            failures.append("lib.rs 的 control_url() 必须指向 /control/")
        legacy = [token for token in LEGACY_SPLASH_TOKENS if token in lib_src]
        if legacy:
            failures.append(
                "splash 启动模式禁止恢复 6–30s 随机/最短停留（2026-11-03 已撤销）："
                + "、".join(legacy)
                + "\n     → 就绪信号到达即导航；如需品牌停留，只允许 <= "
                + f"{SPLASH_MAX_DWELL_BUDGET_MS}ms 的人工停留"
            )
        branch = _splash_branch(lib_src)
        if branch is not None and "thread::sleep" in branch:
            failures.append(
                "splash 就绪分支里不得 sleep —— 就绪即导航，人工停留必须为 0ms"
                "（品牌停留上限只作为常量预算，不得用等待消费它）"
            )
        dwell = _rust_u64(lib_src, "SPLASH_MAX_DWELL_MS")
        if dwell is None:
            failures.append("splash 启动模式要求声明 SPLASH_MAX_DWELL_MS（品牌额外停留硬上限）")
        elif dwell > SPLASH_MAX_DWELL_BUDGET_MS:
            failures.append(
                f"SPLASH_MAX_DWELL_MS={dwell}ms 超过 {SPLASH_MAX_DWELL_BUDGET_MS}ms 上限 "
                "（启动层不得用秒数换观感）"
            )
        return failures
    if ":1420" in url or "localhost:1420" in url:
        return [
            f"主窗口 url 指向已废止的 Vite dev 端口 1420（{url!r}）；gui/src 已归档"
        ]
    return [
        f"主窗口 url 必须是 {GATEWAY_CONTROL_PATH!r} 或 {SPLASH_URL!r}，实际 {url!r}"
        "\n     → 桌面端是「壳 + 网关托管 webui」；改成加载本地 dist 会让运行时拿不到网关能力"
    ]


def check_inline_script_html(html: str) -> list[str]:
    """拒绝 inline script 与 inline event handler；同源外置脚本允许。"""
    failures: list[str] = []
    if re.search(r"<script\b(?![^>]*\bsrc\s*=)[^>]*>", html, re.I):
        failures.append("存在内联 <script>；CSP script-src 'self' 下它不会执行，必须外置")
    if re.search(r"\son[a-z]+\s*=", html, re.I):
        failures.append("存在内联事件属性（如 onerror）；必须改为 addEventListener")
    return failures


def check_script_csp(csp: str) -> list[str]:
    """只收紧 script-src；样式与远程 WS 策略属于另外的迁移决策。"""
    match = re.search(r"(?:^|;)\s*script-src\s+([^;]+)", csp, re.I)
    if match and "'unsafe-inline'" in match.group(1):
        return ["script-src 不得包含 'unsafe-inline'；启动脚本必须同源外置"]
    return []


def check_splash_page(html: str) -> list[str]:
    """splash 页自身的不变量：跳过入口首帧可用，且没有「养鱼式」延迟显示。

    纯函数，便于用合成夹具自检。
    """
    failures: list[str] = check_inline_script_html(html)
    if 'id="enter"' not in html:
        failures.append('splash.html 缺少跳过入口（id="enter"）')
    if "@media (prefers-reduced-motion: reduce)" in html and ".panel { animation: none; }" not in html:
        failures.append("splash.html 的淡入必须在 prefers-reduced-motion 下关闭")
    if re.search(r"\.enter\s*\{[^}]*display\s*:\s*none", html, re.S):
        failures.append("跳过入口不得默认 display:none —— 它必须首帧即可点击")
    if "classList.add('show')" in html or re.search(r"sec\s*>=\s*8", html):
        failures.append("跳过入口不得延迟到 8s 才显示（首帧即可点击，不必等动画结束）")
    return failures


def check_splash_script(script: str) -> list[str]:
    """splash.js 的控制台地址必须由壳下发，不得写死回环端口。

    纯函数，便于用合成夹具自检。为什么查 `localhost:<port>` 而不是只查 `/control/`：
    地址形态可以变，端口写死才是「单一事实源」被破坏的判据。
    """
    failures: list[str] = []
    if re.search(r"localhost:\d{1,5}", script) or re.search(r"127\.0\.0\.1:\d{1,5}", script):
        failures.append(
            "splash.js 写死了回环地址端口 —— 端口单一事实源是 core 的 DEFAULT_PORT，"
            "\n     → 必须经 invoke('app_control_url') 由壳下发；非桌面壳用 location.origin 兜底"
        )
    if "app_control_url" not in script:
        failures.append(
            "splash.js 未调用 app_control_url —— 「进入控制台」不再由壳下发地址"
        )
    return failures


def main() -> int:
    failures: list[str] = []

    if not CONF.exists():
        print(f"[FAIL] 找不到 {CONF.relative_to(ROOT)}")
        return 1

    try:
        conf = json.loads(CONF.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        print(f"[FAIL] tauri.conf.json 不是合法 JSON：{exc}")
        return 1

    windows = conf.get("app", {}).get("windows", [])
    if not windows:
        failures.append("app.windows 为空 —— 桌面端没有主窗口")
    else:
        url = str(windows[0].get("url", ""))
        lib_src = LIB_RS.read_text(encoding="utf-8") if LIB_RS.exists() else ""
        if not LIB_RS.exists():
            failures.append(f"找不到 {LIB_RS.relative_to(ROOT)}（splash 模式无法校验导航链路）")
        failures.extend(check_main_window_url(url, lib_src))

    csp = str(conf.get("app", {}).get("security", {}).get("csp", "") or "")
    failures.extend(check_script_csp(csp))
    if not INDEX_PAGE.exists():
        failures.append(f"找不到 {INDEX_PAGE.relative_to(ROOT)}（首屏脚本 CSP 无法校验）")
    else:
        failures.extend(check_inline_script_html(INDEX_PAGE.read_text(encoding="utf-8")))

    build = conf.get("build", {})
    # 3. 前端产物只有一个来源
    dist = str(build.get("frontendDist", ""))
    if dist.replace("\\", "/").rstrip("/") != "webui/dist":
        failures.append(
            f"build.frontendDist 应为 'webui/dist'，实际为 {dist!r}"
            "\n     → 前端只在 webui/（Vue）维护；指向别处等于又开一条前端产线"
        )

    # 4. beforeDevCommand 不得启动已不存在的前端
    before_dev = str(build.get("beforeDevCommand", "") or "")
    if "npm run dev" in before_dev and not (ROOT / "gui" / "src").exists():
        failures.append(
            "build.beforeDevCommand 仍在执行 'npm run dev'，但 gui/src 已归档 —— "
            "dev 模式会因缺少前端源码直接失败"
        )

    # 5. bundle 不得把这个不存在的前端产物列进去
    resources = conf.get("bundle", {}).get("resources", []) or []
    if isinstance(resources, dict):
        resource_keys = list(resources.keys())
    else:
        resource_keys = [str(r) for r in resources]
    for res in resource_keys:
        normalized = res.replace("\\", "/").rstrip("/")
        if normalized == "gui/dist":
            failures.append(
                "bundle.resources 声明了 'gui/dist' —— 该前端已归档，打包会失败或缺资源"
            )

    # 6. 前端源码不得重现
    if (ROOT / "gui" / "src").exists():
        failures.append(
            "gui/src 存在 —— 双前端已废止（见 docs/prd/2026-10-21-gui-react-retire.md）；"
            "\n     → 前端只在 webui/（Vue）维护，源码归档在 docs/legacy/gui-react-2026-10-21/"
        )

    # 7. splash 页：跳过入口首帧可用（不得延迟显示 / 不得用秒数换观感）
    if not SPLASH_PAGE.exists():
        failures.append(f"找不到 {SPLASH_PAGE.relative_to(ROOT)}（splash 入口无法校验）")
    else:
        failures.extend(check_splash_page(SPLASH_PAGE.read_text(encoding="utf-8")))

    # 9. splash.js：控制台地址必须由壳下发（端口单一事实源）
    if not SPLASH_SCRIPT.exists():
        failures.append(f"找不到 {SPLASH_SCRIPT.relative_to(ROOT)}（splash 进入控制台地址无法校验）")
    else:
        failures.extend(check_splash_script(SPLASH_SCRIPT.read_text(encoding="utf-8")))

    print("=== gui 壳架构不变量 ===")
    print(f"  主窗口 url      : {windows[0].get('url') if windows else '(缺失)'}")
    print(f"  frontendDist    : {build.get('frontendDist')}")
    print(f"  bundle.resources: {len(resource_keys)} 项")
    print(f"  splash 停留上限 : {SPLASH_MAX_DWELL_BUDGET_MS}ms")
    print()

    if failures:
        for f in failures:
            print(f"[FAIL] {f}")
        print()
        print(f"未通过：{len(failures)} 条不变量被破坏。")
        return 1

    print("[PASS] 主窗口经网关加载 webui，frontendDist = webui/dist，gui/src 不存在。")
    print("[PASS] splash 跳过入口首帧可见；品牌额外停留上限 <= 1200ms，无 6–30s 随机等待。")
    print("[PASS] splash.js 控制台地址经 app_control_url 由壳下发，未写死回环端口。")
    print("闸门通过：单一前端架构成立。")
    return 0


def self_check() -> int:
    """用合成夹具验证判定函数（不读当前工作区，防止守卫与实现一起腐烂）。"""
    good_lib = """
fn control_url() -> String { format!("http://localhost:18790/control/") }
const SPLASH_MAX_DWELL_MS: u64 = 1_200;
fn go(win: &Window) { let _ = win.navigate(control_url()); }
"""
    cases: list[tuple[str, str, str, int]] = [
        ("控制台直连模式", "http://localhost:18790/control/", "", 0),
        ("splash 完整链路", SPLASH_URL, good_lib, 0),
        ("splash 缺 control_url", SPLASH_URL, good_lib.replace("fn control_url()", "fn other()"), 1),
        ("splash 缺 navigate", SPLASH_URL, good_lib.replace("win.navigate(", "win.doSomething("), 1),
        ("splash 缺 /control/", SPLASH_URL, good_lib.replace("/control/", "/app/"), 1),
        ("splash 缺停留上限常量", SPLASH_URL, good_lib.replace("SPLASH_MAX_DWELL_MS", "SPLASH_MS"), 1),
        ("splash 停留上限超预算", SPLASH_URL, good_lib.replace("1_200", "6_000"), 1),
        (
            "splash 随机等待回潮",
            SPLASH_URL,
            good_lib.replace(
                "fn control_url()",
                "const MIN_SPLASH_MS: u64 = 6_000;\nfn control_url()",
            ),
            1,
        ),
        (
            "splash 就绪分支 sleep 回潮",
            SPLASH_URL,
            good_lib
            + """
fn branch(last: ControlProbe, handle: Handle) {
    if matches!(last, ControlProbe::Ready) {
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let _win = handle.get_webview_window("main");
    }
}
""",
            1,
        ),
        ("本地 dist 模式", "index.html", good_lib, 1),
        ("Vite dev 端口", "http://localhost:1420", good_lib, 1),
    ]

    good_page = (
        '<a class="enter" id="enter" href="http://localhost:18790/control/">跳过动画，进入控制台</a>'
        '<style>.enter { display: inline-block; }</style>'
    )
    page_cases: list[tuple[str, str, int]] = [
        ("splash 页首帧可跳过", good_page, 0),
        ("splash 页跳过入口被隐藏", good_page.replace("display: inline-block", "display: none"), 1),
        ("splash 页跳过入口延迟 8s", good_page + "<script>if (sec >= 8) x();</script>", 1),
        ("splash 内联脚本必须拒绝", good_page + "<script>window.__CSP_PROBE__ = true;</script>", 1),
        ("splash 内联事件属性必须拒绝", good_page.replace("<a ", "<a onerror=\"window.__CSP_PROBE__=true\" "), 1),
        ("splash 外置脚本允许", good_page + "<script src=\"/splash.js\"></script>", 0),
    ]

    script_cases: list[tuple[str, str, int]] = [
        ("splash 脚本经壳取地址", "invoke('app_control_url').then(go)", 0),
        ("splash 脚本写死回环端口", "location.assign('http://localhost:18790/control/')", 1),
        ("splash 脚本写死 127.0.0.1 端口", "location.assign('http://127.0.0.1:18790/control/')", 1),
        ("splash 脚本缺少壳命令", "location.assign(location.origin + '/control/')", 1),
    ]

    csp_cases: list[tuple[str, str, int]] = [
        ("CSP 同源脚本允许", "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'", 0),
        ("CSP 内联脚本拒绝", "default-src 'self'; script-src 'self' 'unsafe-inline'", 1),
    ]

    failed = 0
    for name, url, lib_src, expected in cases:
        got = len(check_main_window_url(url, lib_src))
        ok = (got == 0) if expected == 0 else (got > 0)
        print(f"[{'PASS' if ok else 'FAIL'}] self-check: {name}（预期{'通过' if expected == 0 else '拒绝'}，实际失败项 {got}）")
        if not ok:
            failed += 1
    for name, html, expected in page_cases:
        got = len(check_splash_page(html))
        ok = (got == 0) if expected == 0 else (got > 0)
        print(f"[{'PASS' if ok else 'FAIL'}] self-check: {name}（预期{'通过' if expected == 0 else '拒绝'}，实际失败项 {got}）")
        if not ok:
            failed += 1
    for name, script, expected in script_cases:
        got = len(check_splash_script(script))
        ok = (got == 0) if expected == 0 else (got > 0)
        print(f"[{'PASS' if ok else 'FAIL'}] self-check: {name}（预期{'通过' if expected == 0 else '拒绝'}，实际失败项 {got}）")
        if not ok:
            failed += 1

    for name, csp, expected in csp_cases:
        got = len(check_script_csp(csp))
        ok = (got == 0) if expected == 0 else (got > 0)
        print(f"[{'PASS' if ok else 'FAIL'}] self-check: {name}（预期{'通过' if expected == 0 else '拒绝'}，实际失败项 {got}）")
        if not ok:
            failed += 1

    total = len(cases) + len(page_cases) + len(script_cases) + len(csp_cases)
    if failed:
        print(f"\n自检失败：{failed}/{total} 条夹具不符合预期。")
        return 1
    print(f"\n自检通过：{total}/{total} 条夹具均符合预期。")
    return 0


if __name__ == "__main__":
    # 结论行是 ASCII 的 [PASS]/[FAIL]，失败原因却是中文：Windows 控制台代码页 cp936 会把
    # 重定向到文件的原因写成乱码（AGENTS.md §4）。先固定 UTF-8，再分派。
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")
    sys.stderr.reconfigure(encoding="utf-8", errors="replace")
    if "--self-check" in sys.argv[1:]:
        sys.exit(self_check())
    sys.exit(main())
