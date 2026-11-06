#!/usr/bin/env python
# -*- coding: utf-8 -*-
"""把 src/ 下的样式与脚本内联进单文件 index.html（离线自包含，双击可开）。
用法: python build.py  → 产出 ./index.html
"""
import pathlib
import sys

HERE = pathlib.Path(__file__).resolve().parent
SRC = HERE / "src"

def read(name):
    p = SRC / name
    if not p.exists():
        raise SystemExit("missing source: %s" % p)
    return p.read_text(encoding="utf-8")

def main():
    tpl = read("index.template.html")
    css = read("styles.css")
    js_files = ["engine-model.js", "engine-render.js", "engine-app.js"]
    js_parts = []
    for f in js_files:
        js_parts.append("/* ===== %s ===== */\n%s" % (f, read(f)))
    js = "\n\n".join(js_parts)
    for blob, tag in ((css, "</style>"), (js, "</script>")):
        if tag in blob:
            raise SystemExit("inline blob contains %s — 需要调整打包方式" % tag)
    out = tpl.replace("/*__STYLES__*/", css).replace("/*__APP_JS__*/", js)
    (HERE / "index.html").write_text(out, encoding="utf-8", newline="\n")
    size = (HERE / "index.html").stat().st_size
    print("built index.html: %d bytes (css=%d, js=%d)" % (size, len(css), len(js)))
    return 0

if __name__ == "__main__":
    sys.exit(main())
