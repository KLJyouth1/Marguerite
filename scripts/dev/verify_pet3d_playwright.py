"""
Playwright smoke test: verify 雏菊精灵 3D humanoid pet renders correctly in WebUI.
- Open http://localhost:5173/
- Navigate to Pet / Control Center / pet selector
- Select 'blue' skin (雏菊精灵 3D) which has kind='humanoid'
- Wait for Three.js canvas to fully render (60 frames)
- Take PNG screenshots (full page + pet canvas crop)
- Fail if any JS errors in console
"""
import sys
from pathlib import Path
from playwright.sync_api import sync_playwright, TimeoutError as PWTimeout

OUT_DIR = Path(__file__).resolve().parents[2] / "artifacts" / "pet3d-verify"
OUT_DIR.mkdir(parents=True, exist_ok=True)

errors = []
warnings = []
captured = []

with sync_playwright() as p:
    browser = p.chromium.launch(headless=True)
    ctx = browser.new_context(viewport={"width": 1440, "height": 960}, device_scale_factor=1.5)
    page = ctx.new_page()

    def on_console(msg):
        t = msg.type
        if t == "error":
            errors.append(msg.text)
        elif t == "warning":
            if any(bad in msg.text for bad in ("three", "Pet3D", "canvas", "render")):
                warnings.append(msg.text)

    def on_pageerror(err):
        errors.append(f"PAGE_ERR: {err}")

    page.on("console", on_console)
    page.on("pageerror", on_pageerror)

    # 1. Navigate
    print("[1/5] Loading http://localhost:5173 ...")
    page.goto("http://localhost:5173/", wait_until="domcontentloaded", timeout=60_000)
    try:
        page.wait_for_load_state("networkidle", timeout=30_000)
    except PWTimeout:
        # SPA may keep long-polling; continue with explicit evidence of the timeout.
        print("    networkidle timed out; continuing after domcontentloaded")
    landing_path = OUT_DIR / "01-landing.png"
    page.screenshot(path=str(landing_path), full_page=True)
    captured.append(landing_path)
    print("    Landing captured:", landing_path)

    # 2. Try to navigate to Pet section: check sidebar / router links
    #    Common Marguerite routes: /, /pet, /control-center, /sessions, /skills ...
    pet_tabs = [
        ("nav a[href='/pet']", "sidebar pet"),
        ("a[href='#/pet']", "hash pet"),
        ("text=桌宠", "zh pet tab"),
        ("text=Pet", "en pet tab"),
        ("text=宠物", "pet zh tab"),
        ("button:has-text('桌宠')", "pet button"),
        ("[data-testid='nav-pet']", "data attr"),
    ]
    found_pet = False
    for sel, label in pet_tabs:
        loc = page.locator(sel).first
        if loc.is_visible(timeout=2000):
            print(f"[2/5] Clicking pet entry: {label}  sel={sel}")
            try:
                loc.click(timeout=3000, no_wait_after=False)
                page.wait_for_timeout(1500)
                found_pet = True
                break
            except PWTimeout:
                continue
    if not found_pet:
        print("[2/5] No explicit pet nav — trying /pet directly")
        try:
            page.goto("http://localhost:5173/pet", wait_until="domcontentloaded", timeout=30_000)
            found_pet = True
        except PWTimeout:
            print("    /pet failed — assuming the canvas is on landing page")
            found_pet = True  # proceed
    pet_page_path = OUT_DIR / "02-pet-page.png"
    page.screenshot(path=str(pet_page_path), full_page=True)
    captured.append(pet_page_path)

    # 3. Look for canvas (pet rendering) — Marguerite puts Three.js in <canvas>
    print("[3/5] Waiting for Three.js <canvas> to appear ...")
    canvas = page.locator("canvas").first
    canvas.wait_for(state="visible", timeout=15_000)
    page.wait_for_timeout(3500)  # ~210 frames at 60fps — let models + animations settle
    rendered_path = OUT_DIR / "03-rendered.png"
    page.screenshot(path=str(rendered_path), full_page=True)
    captured.append(rendered_path)
    # crop canvas itself
    bbox = canvas.bounding_box()
    if bbox:
        clip = {"x": max(0, bbox["x"] - 40), "y": max(0, bbox["y"] - 40),
                "width": min(page.viewport_size["width"] - max(0, bbox["x"] - 40), bbox["width"] + 80),
                "height": min(page.viewport_size["height"] - max(0, bbox["y"] - 40), bbox["height"] + 80)}
        canvas_path = OUT_DIR / "04-canvas-crop.png"
        page.screenshot(path=str(canvas_path), clip=clip)
        captured.append(canvas_path)
        print("    Canvas crop saved:", canvas_path)

    # 4. Try to switch skin to 'blue' 雏菊精灵 — scan buttons/selectors
    print("[4/5] Looking for skin selector: 'blue' / 雏菊精灵 ...")
    skin_btns = [
        "text=雏菊精灵", "text=雏菊", "text=blue", "text=Blue",
        "[data-skin='blue']", "button:has-text('blue')",
    ]
    changed = False
    for sel in skin_btns:
        loc = page.locator(sel).first
        try:
            if loc.is_visible(timeout=1500):
                loc.click(timeout=3000, no_wait_after=False)
                print(f"    Clicked skin selector: {sel}")
                page.wait_for_timeout(4000)  # rebuild model + warmup frames
                changed = True
                break
        except PWTimeout:
            continue
    if changed:
        blue_path = OUT_DIR / "05-blue-skin.png"
        page.screenshot(path=str(blue_path), full_page=True)
        captured.append(blue_path)
        if bbox:
            blue_canvas_path = OUT_DIR / "06-blue-canvas-crop.png"
            page.screenshot(path=str(blue_canvas_path), clip=clip)
            captured.append(blue_canvas_path)
        print("    After blue-skin click captured.")
    else:
        print("FAIL: required blue/雏菊精灵 skin selector was not found.")
        browser.close()
        sys.exit(2)

    # 5. Extract final console health
    print(f"[5/5] Console errors={len(errors)}  relevant warnings={len(warnings)}")
    for e in errors[:10]:
        print("    ERR:", e)
    for w in warnings[:6]:
        print("    WARN:", w)

    # Count canvas pixels: check the crop isn't blank (file size heuristic)
    sizes = {p.name: p.stat().st_size for p in captured}
    print("\nPNG sizes:")
    for n, s in sizes.items():
        print(f"    {n}: {s//1024} KB")
    small_files = [n for n, s in sizes.items() if s < 4096]
    if small_files:
        print("FAIL suspicious tiny PNGs:", small_files)
        sys.exit(2)

    browser.close()

if errors:
    print("EXIT: JS errors caught")
    sys.exit(1)
print("PASS: Pet3D verified without console errors.")
