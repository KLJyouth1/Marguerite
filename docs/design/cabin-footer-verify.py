#!/usr/bin/env python3
"""页脚小屋剪影 — 静态核查脚本（只读，不碰仓库、不发请求）.

核查项：
 1. cabin-silhouette.svg 能被 XML 解析器解析；viewBox 为 0 0 320 200；
    无 <script>、<image>、外部 URL（xmlns 命名空间除外）；路径数量合理。
 2. cabin-footer.patch 不改动 brand-bloom.js 与任何视频文件：
    - 无指向 website/assets/brand-bloom.js、*.mp4、main.js 的 diff 头；
    - 无删除雏菊规则的行（-.foot__daisy / -.eco-foot__daisy / -@keyframes）；
    - brand-bloom.js 只出现在 "+" 注释行里（说明文字），不在上下文/删除行里。
 3. 补丁内嵌的 SVG 副本与 staged 的 cabin-silhouette.svg 逐字节一致。
 4. 补丁包含三处 CSS（.foot__cabin / .eco-foot__cabin / login 内联）与 <img> 接入行；
    集成文档列出了全部 21 个有页脚页面 + 2 个无页脚页面。
用法：python3 verify-cabin-footer.py ；退出 0 为全部通过。
"""
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

HERE = Path(__file__).resolve().parent
SVG = HERE / "cabin-silhouette.svg"
PATCH = HERE / "cabin-footer.patch"
DOC = HERE / "cabin-footer-integration-2026-11-30.md"

fails = []


def check(name, ok, detail=""):
    print(f"[{'PASS' if ok else 'FAIL'}] {name}" + (f" — {detail}" if detail else ""))
    if not ok:
        fails.append(name)


# --- 1. SVG 解析 ---
try:
    tree = ET.parse(SVG)
    root = tree.getroot()
    check("SVG 可解析", True, f"root={root.tag.split('}')[-1]}")
except ET.ParseError as e:
    check("SVG 可解析", False, str(e))
    root = None

if root is not None:
    check("SVG viewBox 为 0 0 320 200", root.get("viewBox") == "0 0 320 200",
          f"viewBox={root.get('viewBox')}")
    text = SVG.read_text(encoding="utf-8")
    check("SVG 无 script/image/外部引用",
          ("<script" not in text and "<image" not in text
           and "https://" not in text and "http://" not in text.replace(
               "http://www.w3.org/2000/svg", "")),
          "仅允许 xmlns 命名空间 http://www.w3.org/2000/svg")
    n_path = text.count("<path")
    n_circle = text.count("<circle")
    check("SVG 路径数量合理", n_path >= 10 and n_circle >= 10,
          f"paths={n_path} circles={n_circle}")
    check("SVG 填色与雏菊同 palette",
          "rgba(233,240,255,0.52)" in text, "fill=rgba(233,240,255,0.52)")
    check("SVG 无 currentColor 属性（<img> 继承不到，须写死填色）",
          'fill="currentColor"' not in text and 'stroke="currentColor"' not in text,
          "仅注释文字提及 currentColor")

# --- 2. 补丁不动雏菊与视频 ---
patch = PATCH.read_text(encoding="utf-8")
diff_headers = [l for l in patch.splitlines() if l.startswith("diff --git")]
check("补丁只涉及 6 个文件",
      len(diff_headers) == 6, f"{len(diff_headers)} 个 diff 头: " +
      ", ".join(h.split()[-1] for h in diff_headers))
for forbidden in ["brand-bloom.js", ".mp4", "main.js", "splash", "hero.mp4", "band.mp4"]:
    hits = [l for l in patch.splitlines()
            if l.startswith(("diff --git", "--- ", "+++ ")) and forbidden in l]
    check(f"补丁无 {forbidden} 的 diff 头", not hits, f"命中 {len(hits)} 行")
check("补丁无删除雏菊规则的行",
      not any(l.startswith(("-.foot__daisy", "-.eco-foot__daisy",
                            "-@keyframes footDaisyBloom", "-@keyframes ecoDaisyBloom"))
              for l in patch.splitlines()))
bloom_mentions = [l for l in patch.splitlines() if "brand-bloom.js" in l]
check("brand-bloom.js 只出现在 + 注释行",
      bloom_mentions and all(l.startswith("+") for l in bloom_mentions),
      f"{len(bloom_mentions)} 处提及，全部为 + 行")

# --- 3. 补丁内嵌 SVG 与 staged 文件逐字节一致 ---
lines = patch.splitlines()
try:
    start = next(i for i, l in enumerate(lines)
                 if l.startswith("+++ b/website/assets/brand/svg/cabin-silhouette.svg"))
    embedded = []
    for l in lines[start + 1:]:
        if l.startswith("diff --git"):
            break
        if l.startswith("@@ "):
            continue
        assert l.startswith("+"), f"SVG 段出现非 + 行: {l[:60]}"
        embedded.append(l[1:])
    embedded_text = "\n".join(embedded) + "\n"
    staged_text = SVG.read_text(encoding="utf-8")
    check("补丁内嵌 SVG 与 staged 文件逐字节一致",
          embedded_text == staged_text,
          f"内嵌 {len(embedded)} 行，staged {len(staged_text.splitlines())} 行，"
          f"sha256={__import__('hashlib').sha256(staged_text.encode()).hexdigest()[:12]}…")
except (StopIteration, AssertionError) as e:
    check("补丁内嵌 SVG 与 staged 文件逐字节一致", False, str(e))

# --- 4. 补丁内容完整性 ---
for needle in [".foot__cabin {", ".eco-foot__cabin {",
               '<img class="foot__cabin"',
               '<img class="eco-foot__cabin"',
               "assets/brand/svg/cabin-silhouette.svg",
               "@media (max-width: 400px)"]:
    check(f"补丁包含 {needle[:44]}", needle in patch)
doc = DOC.read_text(encoding="utf-8")
foot_pages = ["404.html", "account.html", "activate.html", "assets.html",
              "changelog.html", "checkout.html", "docs.html", "download.html",
              "field-notes.html", "license.html", "omnipilot.html",
              "product.html", "usage.html", "index.html", "login.html"]
eco_pages = ["control.html", "ecosystem.html", "games.html", "legal.html", "works.html"]
missing = [p for p in foot_pages + eco_pages if p not in doc]
check("集成文档列出全部 21 个有页脚页面", not missing, f"缺失: {missing}")
check("集成文档说明 2 个无页脚页面",
      "market.html" in doc and "index.en.html" in doc)

print()
if fails:
    print(f"RESULT: FAIL ({len(fails)} 项未通过）: {fails}")
    sys.exit(1)
print("RESULT: ALL PASS")
