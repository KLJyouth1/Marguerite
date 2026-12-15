"""Read-only visual/layout audit of the live site. No login, no writes to the site."""
import json, sys
from pathlib import Path
from playwright.sync_api import sync_playwright
sys.stdout.reconfigure(encoding="utf-8")
OUT = Path(__file__).resolve().parent / "shots"; OUT.mkdir(parents=True, exist_ok=True)
BASE = "https://marguerite.gxggm.com"
PAGES = ["/", "/download.html", "/login.html?mode=register", "/account/", "/mcp.html",
         "/mcp-apply.html", "/license.html", "/docs.html", "/ecosystem.html", "/market.html", "/pro.html"]
result = []
with sync_playwright() as p:
    b = p.chromium.launch(headless=True)
    for width, height, tag in [(1440, 1000, "1440"), (390, 844, "390")]:
        ctx = b.new_context(viewport={"width": width, "height": height}, locale="zh-CN")
        for path in PAGES:
            page = ctx.new_page()
            errors = []
            page.on("pageerror", lambda e: errors.append(str(e)[:200]))
            try:
                resp = page.goto(BASE + path, wait_until="domcontentloaded", timeout=30000)
                page.wait_for_timeout(1500)
                metrics = page.evaluate("""() => {
                  const de = document.documentElement;
                  const small = [...document.querySelectorAll('body *')].filter(el => {
                    const s = getComputedStyle(el); const fs = parseFloat(s.fontSize);
                    return fs > 0 && fs < 12 && el.textContent.trim().length > 0 && s.display !== 'none';
                  }).slice(0, 20).map(el => ({tag: el.tagName, cls: (el.className||'').toString().slice(0,60), fs: getComputedStyle(el).fontSize, text: el.textContent.trim().slice(0,40)}));
                  return {title: document.title, scrollW: de.scrollWidth, clientW: de.clientWidth,
                          overflowX: de.scrollWidth > de.clientWidth + 2, smallText: small,
                          bodyFont: getComputedStyle(document.body).fontSize,
                          navText: (document.querySelector('header')||{}).innerText ? (document.querySelector('header').innerText||'').replace(/\s+/g,' ').slice(0,200) : ''};
                }""")
                name = (path.strip("/").replace("/", "_").replace("?", "_") or "home") + f"_{tag}"
                page.screenshot(path=str(OUT / (name + ".png")), full_page=True)
                result.append({"path": path, "width": width, "status": resp.status if resp else None,
                               "errors": errors, **metrics, "shot": name + ".png"})
            except Exception as e:
                result.append({"path": path, "width": width, "error": str(e)[:300]})
            finally:
                page.close()
        ctx.close()
    b.close()
(OUT / "audit.json").write_text(json.dumps(result, ensure_ascii=False, indent=1), encoding="utf-8")
for r in result:
    if "error" in r: print("ERR", r["path"], r["width"], r["error"]); continue
    print(f"{r['width']:>4} {r['status']} {r['path']:<28} overflowX={r['overflowX']} small={len(r['smallText'])} errs={len(r['errors'])} title={r['title'][:40]}")
print("SHOTS", len(list(OUT.glob('*.png'))), "DIR", OUT)
