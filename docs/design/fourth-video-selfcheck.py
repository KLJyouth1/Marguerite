#!/usr/bin/env python3
"""第 4 支宣传视频自检（fourth-video-2026-11-30）。

用法：在 fourth-video/ 目录下跑 `python3 selfcheck.py`。
只读检查 staged 副本 website/main.js、website/index.html 与新视频
website/assets/video/clip-promo-04.mp4；不改任何文件，不联网。
退出码 0 = 全部通过。
"""
import os
import re
import subprocess
import sys

BASE = os.path.dirname(os.path.abspath(__file__))
MAIN = os.path.join(BASE, "website", "main.js")
INDEX = os.path.join(BASE, "website", "index.html")
VIDEO = os.path.join(BASE, "website", "assets", "video", "clip-promo-04.mp4")

passed, failed = [], []


def check(name, ok, detail=""):
    (passed if ok else failed).append(name)
    print(f"[{'PASS' if ok else 'FAIL'}] {name}" + (f" — {detail}" if detail else ""))


main = open(MAIN, encoding="utf-8").read()
index = open(INDEX, encoding="utf-8").read()

# 1. CLIP_NAMES 长度为 4
m = re.search(r"var CLIP_NAMES = \[(.*?)\];", main)
names = re.findall(r"'([^']+)'", m.group(1)) if m else []
check("CLIP_NAMES 长度为 4", len(names) == 4, f"CLIP_NAMES = {names}")

# 2. 四处改动点全部命中
clips = re.findall(r"'(assets/video/[^']+\.mp4)'",
                    re.search(r"var CLIPS = \[(.*?)\];", main, re.S).group(1))
check("CLIPS 清单含第 4 支", clips == [
    "assets/video/clip-promo-bg.mp4", "assets/video/hero.mp4",
    "assets/video/band.mp4", "assets/video/clip-promo-04.mp4"], str(clips))
check("CLIP_NAMES 第 4 项为“山顶小屋”", names == ["品牌片", "深海鱼群", "瀑布", "山顶小屋"])
check("轮播顺序注释含第 4 支", "品牌片 → 鱼群 → 瀑布 → 山顶小屋 → 回到品牌片" in main)
check("自检注释改为“恰好四段”", "轮播清单必须恰好四段" in main
      and "恰好三段" not in main)
check("index.html 静态计数为 1 / 4", "1 / 4" in index and "1 / 3" not in index)
check("index.html 视频区注释为四段", "四段无缝轮播（品牌片 → 鱼群 → 瀑布 → 山顶小屋）" in index)

# 3. 原有三支文件名、顺序全部仍在
for f in ["assets/video/clip-promo-bg.mp4", "assets/video/hero.mp4", "assets/video/band.mp4"]:
    check(f"原有文件引用仍在：{f}", f in main)
order = [main.index(f) for f in
         ["assets/video/clip-promo-bg.mp4", "assets/video/hero.mp4",
          "assets/video/band.mp4", "assets/video/clip-promo-04.mp4"]]
check("四支顺序：品牌片 → 鱼群 → 瀑布 → 新片", order == sorted(order))
check("CLIPS 与 CLIP_NAMES 一一对应", len(clips) == len(names))

# 4. 计数逻辑无 hardcode 的 3
check("计数用 CLIPS.length（无写死总数）",
      "String(clipIdx + 1) + ' / ' + String(CLIPS.length)" in main)
carousel = main[main.index("// 轮播顺序"):main.index("window.MARGUERITE_HERO_CLIPS")]
check("轮播区无残留“三段/三支”文案（其余处如剪贴板“三段降级”与轮播无关，原样保留）",
      "三段" not in carousel and "三支" not in carousel)
check("index.html 无残留“三段/1 / 3”轮播文案",
      "三段" not in index and "1 / 3" not in index)

# 5. 开屏 splash 一字未动
check("开屏 splash 视频引用未变", 'src="assets/video/splash.mp4"' in index)
check("开屏 splash 海报引用未变", 'poster="assets/video/splash-poster.jpg"' in index)
check("开屏 splash 结构未变（data-splash / 跳过按钮）",
      "data-splash" in index and "data-splash-skip" in index)
check("首屏默认视频仍为品牌片", 'src="assets/video/clip-promo-bg.mp4"' in index)
check("现有三支海报引用未变", 'poster="assets/video/hero-poster.jpg"' in index)

# 6. 新视频文件存在、可读、非空；ffprobe 读时长/分辨率
ok = os.path.isfile(VIDEO) and os.access(VIDEO, os.R_OK) and os.path.getsize(VIDEO) > 0
check("新视频存在、可读、非空", ok,
      f"{VIDEO}，{os.path.getsize(VIDEO)} 字节" if os.path.isfile(VIDEO) else "文件缺失")
try:
    out = subprocess.run(
        ["ffprobe", "-v", "error", "-show_entries",
         "format=duration", "-show_entries", "stream=width,height,codec_name",
         "-of", "default=noprint_wrappers=1", VIDEO],
        capture_output=True, text=True, timeout=30)
    print("--- ffprobe 输出 ---")
    print(out.stdout.strip() or "(无输出)")
    if out.stderr.strip():
        print("(stderr) " + out.stderr.strip())
    dur = re.search(r"duration=([\d.]+)", out.stdout)
    check("ffprobe 读出时长", bool(dur), f"duration={dur.group(1)}s" if dur else "")
    wh = re.search(r"width=(\d+)\nheight=(\d+)", out.stdout)
    check("ffprobe 读出分辨率", bool(wh),
          f"{wh.group(1)}x{wh.group(2)}" if wh else "")
except FileNotFoundError:
    print("ffprobe 不可用：本机无 ffprobe，未编造时长/分辨率数据。")
    failed.append("ffprobe 不可用")

print(f"\n通过 {len(passed)} 项，失败 {len(failed)} 项。")
if failed:
    print("失败项：" + "；".join(failed))
    sys.exit(1)
print("自检全部通过。")
