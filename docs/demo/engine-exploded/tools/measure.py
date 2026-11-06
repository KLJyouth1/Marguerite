#!/usr/bin/env python
# -*- coding: utf-8 -*-
"""真实浏览器测量/截图脚本（本地 Playwright 1.58 + 本地 Chromium，不联网、不安装任何依赖）。

覆盖：
  - shots/desktop-1440.png (1440x900) / shots/mobile-390.png (390x844)
  - 外部请求数（必须 0）
  - 页面错误数（必须 0）
  - 首帧时间（load 开始 → 首帧绘制完成，window.__eeFirstFrameAt）
  - 交互帧率（rAF 采样 2s，含自动扫描 + 拖动模拟）
  - 390 横向溢出（documentElement.scrollWidth - clientWidth）
  - 键盘 Tab 走查步数（循环到首个重复焦点为止）
  - 降级路径（?degrade=1 → 静态图 + 指定文案，无白屏）
输出 JSON 到 stdout，并把结果写入 measure-report.json。
"""
import json
import pathlib
import sys
import time

from playwright.sync_api import sync_playwright

HERE = pathlib.Path(__file__).resolve().parent
OUT = HERE.parent / "shots"
OUT.mkdir(parents=True, exist_ok=True)
TARGET = pathlib.Path(sys.argv[1] if len(sys.argv) > 1
                      else r"D:/Downloads/Marguerite/docs/demo/engine-exploded/index.html")
URL = TARGET.as_uri()

report = {"url": URL, "playwright": {}, "desktop": {}, "mobile": {}, "degrade": {}}


def attach(page, bucket):
    bucket["console_errors"] = []
    bucket["page_errors"] = []
    bucket["requests"] = []
    page.on("console", lambda m: bucket["console_errors"].append(m.text) if m.type == "error" else None)
    page.on("pageerror", lambda e: bucket["page_errors"].append(str(e)))
    page.on("request", lambda r: bucket["requests"].append(r.url))


def keyboard_walk(page, limit=90):
    page.evaluate("document.body.focus()")
    seen = []
    for _ in range(limit):
        page.keyboard.press("Tab")
        info = page.evaluate(
            """() => { const a=document.activeElement; if(!a||a===document.body) return 'BODY';
                 return (a.tagName.toLowerCase())+'|'+(a.id||'')+'|'+(a.getAttribute('aria-label')||a.textContent||'').trim().slice(0,26); }"""
        )
        if info == "BODY":
            break
        if info in seen:
            break
        seen.append(info)
    return seen


def run_desktop(p):
    b = p.chromium.launch(args=["--force-device-scale-factor=1"])
    ctx = b.new_context(viewport={"width": 1440, "height": 900}, device_scale_factor=1)
    page = ctx.new_page()
    bucket = {}
    attach(page, bucket)
    t0 = time.perf_counter()
    page.goto(URL, wait_until="load")
    page.wait_for_function("window.__eeFirstFrameAt && window.__ENGINE_EXPLODED__", timeout=15000)
    wall = (time.perf_counter() - t0) * 1000
    ff = page.evaluate("window.__eeFirstFrameAt")
    bucket["first_frame_ms_domcontentloaded_based"] = round(ff, 1)
    bucket["first_frame_ms_wall_from_goto"] = round(wall, 1)
    bucket["first_frame_parts"] = page.evaluate("window.__eeFirstFrameParts")
    bucket["state0"] = page.evaluate("window.__ENGINE_EXPLODED__.state()")

    # 连续性 / 不重叠 / 不出画
    cont = []
    for v in range(0, 101, 5):
        page.evaluate("v => window.__ENGINE_EXPLODED__.setExplode(v)", v)
        g = page.evaluate("window.__ENGINE_EXPLODED__.groupSpans()")
        cont.append({"explode": v, "gaps": g["gaps"]})
    page.evaluate("window.__ENGINE_EXPLODED__.setExplode(100)")
    bucket["bounds_at_100"] = page.evaluate("window.__ENGINE_EXPLODED__.bounds()")
    bucket["gaps_at_100"] = page.evaluate("window.__ENGINE_EXPLODED__.groupSpans()")
    bucket["gaps_at_0"] = None
    page.evaluate("window.__ENGINE_EXPLODED__.setExplode(0)")
    bucket["gaps_at_0"] = page.evaluate("window.__ENGINE_EXPLODED__.groupSpans()")
    bucket["gap_series"] = cont

    # 点选联动：树 → 中央
    page.click('[data-id="comb-liner"]')
    bucket["select_from_tree"] = page.evaluate("window.__ENGINE_EXPLODED__.state()")
    bucket["params_name"] = page.inner_text("#pName")
    bucket["spark_len"] = page.evaluate("document.querySelectorAll('#pSpark path').length")

    # 中央 → 树：点击画布中部
    box = page.query_selector("#view").bounding_box()
    picked = None
    for fx, fy in ((0.30, 0.55), (0.42, 0.5), (0.55, 0.52), (0.62, 0.48), (0.38, 0.6), (0.5, 0.44)):
        page.mouse.click(box["x"] + box["width"] * fx, box["y"] + box["height"] * fy)
        st = page.evaluate("window.__ENGINE_EXPLODED__.state()")
        if st["selected"] != "comb-liner":
            picked = {"at": [fx, fy], "selected": st["selected"],
                      "tree_selected": page.evaluate("document.querySelector('.item.is-sel')?.getAttribute('data-id')"),
                      "params_name": page.inner_text("#pName")}
            break
    bucket["select_from_canvas"] = picked

    # 时间轴：拖段边界 + 改转速（键盘）+ 播放头
    page.locator('[data-boundary="0"]').focus()
    before = page.evaluate("window.__ENGINE_EXPLODED__.state().segments")
    page.keyboard.press("Shift+ArrowRight")
    page.keyboard.press("Shift+ArrowRight")
    after = page.evaluate("window.__ENGINE_EXPLODED__.state().segments" if False else "window.__ENGINE_EXPLODED__.state().segments")
    bucket["boundary_before"] = before
    bucket["boundary_after"] = after
    page.locator('[data-knob="cruise"]').focus()
    n1_before = page.evaluate("window.__ENGINE_EXPLODED__.state().segments")
    for _ in range(6):
        page.keyboard.press("ArrowUp")
    bucket["knob_after"] = page.evaluate("window.__ENGINE_EXPLODED__.state().segments")
    page.evaluate("window.__ENGINE_EXPLODED__.setPlayhead(80)")
    bucket["workpoint_takeoff"] = page.evaluate("window.__ENGINE_EXPLODED__.state().workpoint")
    page.evaluate("window.__ENGINE_EXPLODED__.setPlayhead(5)")
    bucket["workpoint_idle"] = page.evaluate("window.__ENGINE_EXPLODED__.state().workpoint")

    # 键盘：滑块方向键
    page.evaluate("window.__ENGINE_EXPLODED__.setExplode(0)")
    page.locator('#explodeRange').focus()
    for _ in range(4):
        page.keyboard.press("ArrowRight")
    bucket["slider_after_arrow"] = page.evaluate("window.__ENGINE_EXPLODED__.state().explode")
    bucket["walk"] = keyboard_walk(page)
    bucket["walk_steps"] = len(bucket["walk"])

    # 帧率（含交互）
    page.evaluate("window.__ENGINE_EXPLODED__.setExplode(60)")
    page.evaluate("window.__ENGINE_EXPLODED__.animate(true)")
    bucket["fps_animate"] = page.evaluate("() => window.__ENGINE_EXPLODED__.frames(2000)")
    page.evaluate("window.__ENGINE_EXPLODED__.animate(false)")
    bucket["fps_idle"] = page.evaluate("() => window.__ENGINE_EXPLODED__.frames(1500)")
    bucket["overflow"] = page.evaluate("window.__ENGINE_EXPLODED__.overflowX()")
    bucket["state_final"] = page.evaluate("window.__ENGINE_EXPLODED__.state()")
    bucket["disclaimer_text"] = page.inner_text("#disclaimer")

    page.evaluate("window.__ENGINE_EXPLODED__.setExplode(62)")
    page.wait_for_timeout(400)
    page.screenshot(path=str(OUT / "desktop-1440.png"))
    bucket["shot"] = str(OUT / "desktop-1440.png")
    bucket["external_requests"] = [u for u in bucket["requests"] if not u.startswith("file://") and not u.startswith("data:")]
    bucket["request_count"] = len(bucket["requests"])
    ctx.close(); b.close()
    return bucket


def run_mobile(p):
    b = p.chromium.launch(args=["--force-device-scale-factor=1"])
    ctx = b.new_context(viewport={"width": 390, "height": 844}, device_scale_factor=1,
                        is_mobile=True, has_touch=True)
    page = ctx.new_page()
    bucket = {}
    attach(page, bucket)
    page.goto(URL, wait_until="load")
    page.wait_for_function("window.__eeFirstFrameAt && window.__ENGINE_EXPLODED__", timeout=15000)
    bucket["first_frame_ms"] = round(page.evaluate("window.__eeFirstFrameAt"), 1)
    bucket["overflow"] = page.evaluate("window.__ENGINE_EXPLODED__.overflowX()")
    # 四栏折叠：只能看到 1 栏
    bucket["visible_panes"] = page.evaluate(
        """() => ['#paneParts','#paneStage','#paneParams','#paneTimeline']
             .filter(s => { const el=document.querySelector(s); return el && el.offsetParent !== null; })"""
    )
    # 逐栏切换
    panes = []
    for name in ("parts", "params", "timeline", "stage"):
        page.click('[data-pane="%s"]' % name)
        page.wait_for_timeout(120)
        panes.append({"pane": name,
                      "visible": page.evaluate(
                          """() => ['#paneParts','#paneStage','#paneParams','#paneTimeline']
                              .filter(s => document.querySelector(s).offsetParent !== null)"""),
                      "overflow": page.evaluate("window.__ENGINE_EXPLODED__.overflowX()")["overflow"]})
    bucket["pane_switches"] = panes
    page.click('[data-pane="parts"]')
    page.click('[data-id="hpt"]')
    bucket["mobile_select"] = page.evaluate("window.__ENGINE_EXPLODED__.state()")
    page.click('[data-pane="stage"]')
    page.evaluate("window.__ENGINE_EXPLODED__.setExplode(58)")
    bucket["mobile_fps"] = page.evaluate("() => window.__ENGINE_EXPLODED__.frames(1500)")
    page.wait_for_timeout(250)
    page.screenshot(path=str(OUT / "mobile-390.png"))
    bucket["shot"] = str(OUT / "mobile-390.png")
    bucket["external_requests"] = [u for u in bucket["requests"] if not u.startswith("file://") and not u.startswith("data:")]
    bucket["request_count"] = len(bucket["requests"])
    bucket["viewport"] = page.evaluate("({w:innerWidth,h:innerHeight,dpr:devicePixelRatio})")
    ctx.close(); b.close()
    return bucket


def run_degrade(p):
    b = p.chromium.launch()
    ctx = b.new_context(viewport={"width": 1440, "height": 900})
    page = ctx.new_page()
    bucket = {}
    attach(page, bucket)
    page.goto(URL + "?degrade=1", wait_until="load")
    page.wait_for_function("window.__ENGINE_EXPLODED__ && window.__ENGINE_EXPLODED__.state().degraded", timeout=10000)
    bucket["note_visible"] = page.is_visible("#degradeNote")
    bucket["note_text"] = page.inner_text("#degradeNote")
    bucket["img_len"] = page.evaluate("(document.querySelector('#degradeImage').src||'').length")
    bucket["img_is_png"] = page.evaluate("(document.querySelector('#degradeImage').src||'').startsWith('data:image/png')")
    bucket["state"] = page.evaluate("window.__ENGINE_EXPLODED__.state()")
    bucket["canvas_opacity"] = page.evaluate("getComputedStyle(document.querySelector('#view')).opacity")
    page.screenshot(path=str(OUT / "degrade-1440.png"))
    # 恢复
    page.click("#degradeToggle")
    page.wait_for_timeout(200)
    bucket["restored"] = page.evaluate("window.__ENGINE_EXPLODED__.state().degraded")
    bucket["external_requests"] = [u for u in bucket["requests"] if not u.startswith("file://") and not u.startswith("data:")]
    ctx.close(); b.close()
    return bucket


def main():
    with sync_playwright() as p:
        report["playwright"]["chromium"] = p.chromium.executable_path
        report["desktop"] = run_desktop(p)
        report["mobile"] = run_mobile(p)
        report["degrade"] = run_degrade(p)
    (HERE / "measure-report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")
    d, m, g = report["desktop"], report["mobile"], report["degrade"]
    summary = {
        "desktop_first_frame_ms": d["first_frame_ms_domcontentloaded_based"],
        "desktop_fps_animate": d["fps_animate"]["fps"] if d["fps_animate"] else None,
        "desktop_fps_idle": d["fps_idle"]["fps"] if d["fps_idle"] else None,
        "desktop_external_requests": len(d["external_requests"]),
        "desktop_requests_total": d["request_count"],
        "desktop_page_errors": len(d["page_errors"]),
        "desktop_console_errors": len(d["console_errors"]),
        "desktop_overflow": d["overflow"]["overflow"],
        "keyboard_walk_steps": d["walk_steps"],
        "mobile_first_frame_ms": m["first_frame_ms"],
        "mobile_fps": m["mobile_fps"]["fps"] if m["mobile_fps"] else None,
        "mobile_overflow": m["overflow"]["overflow"],
        "mobile_external_requests": len(m["external_requests"]),
        "mobile_page_errors": len(m["page_errors"]),
        "mobile_visible_panes_at_load": m["visible_panes"],
        "degrade_note": g["note_text"],
        "degrade_img_png": g["img_is_png"],
        "degrade_restored": g["restored"],
        "degrade_errors": len(g["page_errors"]) + len(g["console_errors"]),
    }
    print(json.dumps(summary, ensure_ascii=False, indent=2))
    fails = []
    if summary["desktop_external_requests"] or summary["mobile_external_requests"]:
        fails.append("external-requests")
    if summary["desktop_page_errors"] or summary["mobile_page_errors"]:
        fails.append("page-errors")
    if summary["desktop_overflow"] > 0 or summary["mobile_overflow"] > 0:
        fails.append("overflow")
    if not summary["degrade_img_png"]:
        fails.append("degrade-image")
    print("FAILS:", fails if fails else "none")
    return 1 if fails else 0


if __name__ == "__main__":
    sys.exit(main())
