from __future__ import annotations

import json
from pathlib import Path
import sys

from playwright.sync_api import TimeoutError as PlaywrightTimeoutError
from playwright.sync_api import sync_playwright

HERE = Path(__file__).resolve().parent
HTML = HERE / "index.html"
REPORT = HERE / "browser-runtime-report.json"
SCREENSHOTS = {
    "delivery": HERE / "01-delivery.png",
    "trace": HERE / "02-trace.png",
    "dag_node": HERE / "03-dag-node.png",
    "high_risk_confirm": HERE / "04-high-risk-confirm.png",
}

sys.stdout.reconfigure(encoding="utf-8")

checks: list[dict] = []
console_messages: list[dict] = []
page_errors: list[str] = []
failed_requests: list[dict] = []
http_errors: list[dict] = []
downloads: list[dict] = []
unexpected_downloads: list[str] = []


def check(name: str, condition: bool, detail: str) -> None:
    checks.append({"name": name, "passed": bool(condition), "detail": detail})
    if not condition:
        raise AssertionError(f"{name}: {detail}")


def main() -> None:
    with sync_playwright() as playwright:
        browser = playwright.chromium.launch(headless=True, channel="chrome")
        context = browser.new_context(viewport={"width": 1440, "height": 1000}, accept_downloads=True)
        page = context.new_page()
        page.on("console", lambda message: console_messages.append({"type": message.type, "text": message.text}))
        page.on("pageerror", lambda error: page_errors.append(str(error)))
        page.on("requestfailed", lambda request: failed_requests.append({"url": request.url, "failure": request.failure}))
        page.on("response", lambda response: http_errors.append({"url": response.url, "status": response.status}) if response.status >= 400 else None)
        try:
            page.goto(HTML.as_uri(), wait_until="networkidle")
            check("offline_entry", page.title().startswith("HarnessMM"), page.title())
            check("delivery_default_visible", page.locator("#deliveryLayer").is_visible(), "默认显示简洁交付")
            check("trace_default_hidden", not page.locator("#traceLayer").is_visible(), "Trace 默认隐藏")
            check("dag_default_hidden", not page.locator("#dagLayer").is_visible(), "DAG 默认隐藏")
            page.screenshot(path=str(SCREENSHOTS["delivery"]), full_page=True, animations="disabled")

            page.locator('[data-layer="trace"]').click()
            check("trace_tab_click", page.locator("#traceLayer").is_visible(), "点击后显示执行 Trace")
            check("delivery_hidden_after_trace", not page.locator("#deliveryLayer").is_visible(), "简洁交付在 Trace 下隐藏")
            check("trace_rows_rendered", page.locator("#traceTableBody tr").count() > 0, f"Trace 行数={page.locator('#traceTableBody tr').count()}")
            page.screenshot(path=str(SCREENSHOTS["trace"]), full_page=True, animations="disabled")

            page.locator('[data-layer="dag"]').click()
            check("dag_tab_click", page.locator("#dagLayer").is_visible(), "点击后显示 EDG DAG")
            page.locator('g.dag-node[data-node-id="patch"]').click()
            inspector = page.locator("#nodeInspector").inner_text()
            check("dag_node_guard_dependencies", "前置依赖" in inspector and "定位相关文件" in inspector and "形成修复假设" in inspector, "patch 节点展示两条前置依赖")
            check("dag_node_guard_schema", "参数 schema" in inspector and "节点守卫" in inspector and "失败兜底" in inspector, "patch 节点展示 schema、守卫和兜底")
            page.screenshot(path=str(SCREENSHOTS["dag_node"]), full_page=True, animations="disabled")

            page.locator('[data-layer="delivery"]').click()
            page.locator("#assetSelect").select_option("edg-release-control")
            page.locator('[data-layer="dag"]').click()
            page.locator("#reviewHighRisk").wait_for(state="visible")
            page.locator("#reviewHighRisk").click()
            check("high_risk_modal_opens", page.locator("#highRiskConfirmModal").is_visible(), "高危二次确认弹窗打开")
            check("high_risk_accept_initially_disabled", page.locator("#acceptHighRisk").is_disabled(), "未勾选前确认按钮禁用")
            page.locator("#confirmHighRiskCheck").check()
            check("high_risk_accept_enabled_after_check", page.locator("#acceptHighRisk").is_enabled(), "勾选后确认按钮启用")
            page.screenshot(path=str(SCREENSHOTS["high_risk_confirm"]), full_page=False, animations="disabled")
            page.locator("#acceptHighRisk").click()
            check("high_risk_modal_closes", not page.locator("#highRiskConfirmModal").is_visible(), "二次确认后弹窗关闭")
            check("high_risk_confirmation_recorded", "已完成高危二次确认" in page.locator("#reuseReason").inner_text(), page.locator("#reuseReason").inner_text())

            page.locator('[data-layer="delivery"]').click()
            passed_button = page.locator('[data-download-id="repair-report"]')
            failed_button = page.locator('[data-download-id="unverified-trace"]')
            check("qualified_download_enabled", passed_button.is_enabled(), "质量达标卡片下载按钮可用")
            with page.expect_download() as download_info:
                passed_button.click()
            download = download_info.value
            downloaded_path = Path(download.path())
            content = downloaded_path.read_bytes()
            downloads.append({"suggested_filename": download.suggested_filename, "bytes": len(content), "contains_mock_marker": b"mock" in content})
            check("qualified_download_actual", download.suggested_filename == "edg-repair-report-demo.md" and len(content) > 0 and b"mock" in content, f"真实下载 {download.suggested_filename}, bytes={len(content)}")

            check("unqualified_download_disabled", failed_button.is_disabled(), "质量不达标按钮原生 disabled")
            try:
                with page.expect_download(timeout=1000) as unexpected_info:
                    failed_button.click(force=True)
                unexpected_downloads.append(unexpected_info.value.suggested_filename)
            except PlaywrightTimeoutError:
                pass
            check("unqualified_forced_click_no_download", not unexpected_downloads, f"强制点击不达标按钮后的意外下载={unexpected_downloads}")

            page.locator('label.switch-control:has(#cacheEnabled) .switch-track').click()
            check("cache_switch_unchecks", not page.locator("#cacheEnabled").is_checked(), "点击开关轨道后缓存 checkbox 关闭")
            check("cache_off_standard_chat", page.locator("#standardAgentChat").is_visible() and not page.locator("#edgWorkspace").is_visible(), "关闭缓存后显示标准 Agent Chat、隐藏 EDG 工作区")
            page.locator("#chatInput").fill("运行态降级验证")
            page.locator("#chatComposer button[type='submit']").click()
            check("standard_chat_send", "运行态降级验证" in page.locator("#chatMessages").inner_text(), "标准 Chat 发送 mock 消息")

            check("no_javascript_page_error", not page_errors, f"pageerror={page_errors}")
            console_errors = [message for message in console_messages if message["type"] == "error"]
            check("no_console_error", not console_errors, f"console.error={console_errors}")
            check("no_failed_network_request", not failed_requests, f"requestfailed={failed_requests}")
            check("no_http_error", not http_errors, f"HTTP>=400={http_errors}")
        except Exception as error:
            checks.append({"name": "runtime_exception", "passed": False, "detail": f"{type(error).__name__}: {error}"})
            failure_path = HERE / "99-runtime-failure.png"
            page.screenshot(path=str(failure_path), full_page=True, animations="disabled")
            SCREENSHOTS["failure"] = failure_path
        finally:
            context.close()
            browser.close()

    console_errors = [message for message in console_messages if message["type"] == "error"]
    report = {
        "passed": bool(checks) and all(item["passed"] for item in checks),
        "entry": HTML.as_uri(),
        "browser": "Chromium via installed Chrome channel, headless",
        "viewport": {"width": 1440, "height": 1000},
        "checks": checks,
        "console_messages": console_messages,
        "console_errors": console_errors,
        "page_errors": page_errors,
        "failed_requests": failed_requests,
        "http_errors": http_errors,
        "downloads": downloads,
        "unexpected_downloads": unexpected_downloads,
        "screenshots": {name: path.name for name, path in SCREENSHOTS.items() if path.exists()},
        "note": "仅验证本地 mock 原型的真实浏览器交互，不是产品宿主或实测性能证据。",
    }
    REPORT.write_text(json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(json.dumps({"passed": report["passed"], "checks": len(checks), "console_errors": len(console_errors), "page_errors": len(page_errors), "failed_requests": len(failed_requests), "http_errors": len(http_errors), "screenshots": report["screenshots"], "downloads": downloads, "unexpected_downloads": unexpected_downloads}, ensure_ascii=False, indent=2))
    if not report["passed"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
