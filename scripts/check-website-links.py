#!/usr/bin/env python3
"""检查 website/*.html 的内部 href、目标文件与锚点；--self-test 注入坏链。"""
from __future__ import annotations
import argparse
from html.parser import HTMLParser
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from urllib.parse import unquote, urlsplit

ROOT = Path(__file__).resolve().parent.parent
SITE = ROOT / "website"
# 同源服务端页面不是静态文件：官网在 FastAPI 上运行时由 /account/、/admin/ 提供。
# 链接门禁只校验 website/ 内的文件，因此显式放行这些服务端路由；其余绝对路径仍必须是文件。
# /admin/login 与 /admin/key 是统一管理员两因子入口，未登录时 /admin/ 按设计返回 404。
SERVER_ROUTES = {"/account/", "/admin/", "/admin/login", "/admin/login/", "/admin/key", "/admin/key/"}

class Page(HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.ids = set()
        self.links = []
    def handle_starttag(self, tag, attrs):
        values = dict(attrs)
        if values.get("id"): self.ids.add(values["id"])
        if tag == "a" and "href" in values: self.links.append((values["href"] or "", self.getpos()[0]))

def parse(path):
    parser = Page(); parser.feed(path.read_text(encoding="utf-8")); return parser

def check(site):
    files = sorted(site.glob("*.html")) if site.is_dir() else []
    if not files:
        print(f"[FAIL] LINK_CHECK no HTML pages found under {site}")
        return 2
    pages = {path.resolve(): parse(path) for path in files}
    errors = []; count = 0
    for path, page in pages.items():
        for href, line in page.links:
            if not href or href.startswith(("http://", "https://", "mailto:", "tel:")): continue
            if href.startswith(("javascript:", "data:")):
                errors.append((path, line, href, "不允许的内部协议")); continue
            parts = urlsplit(href)
            if parts.scheme or parts.netloc: continue
            if parts.path in SERVER_ROUTES and not parts.fragment: continue
            count += 1
            if parts.path.startswith("/"):
                relative = parts.path.lstrip("/") or "index.html"
                target = (site / relative).resolve()
            elif parts.path:
                target = (path.parent / unquote(parts.path)).resolve()
            else: target = path
            try: target.relative_to(site.resolve())
            except ValueError:
                errors.append((path, line, href, "目标越过 website 根目录")); continue
            if not target.is_file():
                errors.append((path, line, href, "目标文件不存在")); continue
            if parts.fragment:
                target_page = pages.get(target)
                if target_page is None: target_page = parse(target); pages[target] = target_page
                if unquote(parts.fragment) not in target_page.ids: errors.append((path, line, href, "目标锚点不存在"))
    for path, line, href, reason in errors: print(f"[FAIL] BROKEN_LINK {path.relative_to(site)}:{line} href={href!r}: {reason}")
    print(f"LINK_CHECK {'PASS' if not errors else 'FAIL'} files={len(files)} internal_links={count} broken={len(errors)}")
    return 1 if errors else 0

def run(root):
    env = os.environ.copy(); env["PYTHONIOENCODING"] = "utf-8"
    result = subprocess.run([sys.executable, str(Path(__file__).resolve()), "--root", str(root)], env=env, text=True, encoding="utf-8", stdout=subprocess.PIPE, stderr=subprocess.STDOUT, check=False)
    return result.returncode, result.stdout

def self_test():
    with tempfile.TemporaryDirectory(prefix="website-link-bad-") as directory:
        root = Path(directory)
        good = '<!doctype html><a id="ok" href="other.html#target">ok</a>'
        other = '<!doctype html><h1 id="target">ok</h1>'
        index = root / "index.html"; (root / "other.html").write_text(other, encoding="utf-8")
        index.write_text(good, encoding="utf-8")
        before, before_out = run(root); print(f"LINK_BEFORE exit={before}\n{before_out.rstrip()}")
        index.write_text(good.replace('other.html#target', 'missing.html#nowhere'), encoding="utf-8")
        bad, bad_out = run(root); print(f"LINK_NEGATIVE exit={bad}\n{bad_out.rstrip()}")
        index.write_text(good, encoding="utf-8")
        restored, restored_out = run(root); print(f"LINK_RESTORED exit={restored}\n{restored_out.rstrip()}")
        ok = before == 0 and bad == 1 and "BROKEN_LINK" in bad_out and restored == 0
        print(f"LINK_SELF_TEST {'PASS' if ok else 'FAIL'}"); return 0 if ok else 1

def main():
    if hasattr(sys.stdout, "reconfigure"): sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=SITE)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    return self_test() if args.self_test else check(args.root.resolve())
if __name__ == "__main__": raise SystemExit(main())
