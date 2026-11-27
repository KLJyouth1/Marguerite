#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""类 PSD 分层重建：把一张已生成的位图拆成「可再编辑」的分层工程。

解决的真实问题
--------------
图片生成（文生图/海报/封面）产出的是**扁平位图**：文字被烤进像素，想改字只能重生成，
而重生成会连带改掉构图。本工具把扁平图重建为分层工程：

  1. background  背景层：把文字/主体区域用 cv2.inpaint 抹掉（TELEA），不留残影；
  2. subject:*   主体层：主体区域从**原图**裁出，带羽化 alpha，可单独移动/替换；
  3. text:*      文字层：按 box 重新排版成独立图层，字体做拟合、颜色从原图采样，
                 支持描边/投影/渐变填充；occluders 按羽化 veil 扣 alpha，新字不盖前景遮挡物；
  4. manifest    JSON：每层的语义（文字内容、字体文件、字号、颜色、bbox、混合模式），
                 让文字层可被脚本重新渲染 —— 换字不碰背景，旧字不会残留。

输出格式
--------
  *.psd   （pytoshop 写入，Photoshop/GIMP/Krita 可打开；文字层为栅格层 + manifest 语义）
  *.png   合成预览
  *.json  图层清单（可再渲染）

诚实的边界
----------
  * 文字框需要外部 OCR / 人工标注提供（本工具不做 OCR，避免猜错位置把背景抹坏）；
  * 字体是**拟合**（在系统字体里按宽度/高度选最接近的，可加水平缩放），不是字体识别；
  * inpaint 质量取决于背景复杂度：纯色/渐变近乎完美，强纹理会有涂抹感（自测会给出残影分）；
  * PSD 文字层是栅格层，不是 Photoshop 原生 type layer；「可修改」由 manifest 重新渲染保证。

自测
----
  python scripts/psd_layerize.py --selftest
"""
import argparse
import json
import os
import sys
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8")

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

try:
    import cv2
except Exception:  # pragma: no cover - cv2 is optional at import time
    cv2 = None

FONT_CANDIDATES = [
    # (family, regular, bold)
    ("segoe", r"C:\Windows\Fonts\segoeui.ttf", r"C:\Windows\Fonts\segoeuib.ttf"),
    ("arial", r"C:\Windows\Fonts\arial.ttf", r"C:\Windows\Fonts\arialbd.ttf"),
    ("msyh", r"C:\Windows\Fonts\msyh.ttc", r"C:\Windows\Fonts\msyhbd.ttc"),
    ("simhei", r"C:\Windows\Fonts\simhei.ttf", r"C:\Windows\Fonts\simhei.ttf"),
    ("consola", r"C:\Windows\Fonts\consola.ttf", r"C:\Windows\Fonts\consolab.ttf"),
    ("times", r"C:\Windows\Fonts\times.ttf", r"C:\Windows\Fonts\timesbd.ttf"),
]


def _pick_font(hint: str, weight: str):
    hint = (hint or "").lower()
    for family, regular, bold in FONT_CANDIDATES:
        if hint and (hint in family or family in hint):
            path = bold if weight == "bold" and os.path.exists(bold) else regular
            if os.path.exists(path):
                return family, path
    # 未命中：按可用性回退，偏粗体（海报文字多为粗体）
    for family, regular, bold in FONT_CANDIDATES:
        path = bold if weight == "bold" else regular
        if os.path.exists(path):
            return family, path
    raise SystemExit("找不到任何可用系统字体（检查 C:\\Windows\\Fonts）")


def _fit_font(path: str, text: str, box_w: int, box_h: int):
    """按目标 box 反推字号：高度不超、宽度尽量贴合。返回 (font, size, 实际宽高)。"""
    best = None
    lo, hi = 6, max(8, int(box_h * 2.2))
    while lo <= hi:
        mid = (lo + hi) // 2
        font = ImageFont.truetype(path, mid)
        l, t, r, b = font.getbbox(text)
        w, h = r - l, b - t
        if h <= box_h:
            best = (font, mid, w, h)
            lo = mid + 1
        else:
            hi = mid - 1
    if best is None:
        font = ImageFont.truetype(path, max(6, box_h // 2))
        l, t, r, b = font.getbbox(text)
        best = (font, max(6, box_h // 2), r - l, b - t)
    return best


def _sample_text_color(arr: np.ndarray, box) -> tuple:
    """从原图 box 内采样文字颜色：取与边框背景差异最大的像素群的中位数。"""
    x, y, w, h = box
    region = arr[y:y + h, x:x + w].reshape(-1, 3).astype(np.int16)
    if region.size == 0:
        return (255, 255, 255)
    # 用 box 四边 2px 环带的中位数当背景色
    ring = []
    for yy in range(max(0, y - 2), min(arr.shape[0], y + h + 2)):
        ring.append(arr[yy, x])
        ring.append(arr[yy, min(arr.shape[1] - 1, x + w - 1)])
    ring = np.array(ring, dtype=np.int16)
    bg = np.median(ring, axis=0) if ring.size else np.median(region, axis=0)
    dist = np.abs(region - bg).sum(axis=1)
    if dist.max() <= 0:
        return tuple(int(v) for v in bg)
    thresh = np.percentile(dist, 90)
    picked = region[dist >= max(thresh, 1)]
    if picked.size == 0:
        picked = region
    med = np.median(picked, axis=0)
    return tuple(int(v) for v in med)


def _render_text_layer(text_spec: dict, original: np.ndarray, canvas_size):
    """渲染单个文字层，返回 (rgba ndarray, left, top, meta)。"""
    x, y, w, h = [int(v) for v in text_spec["box"]]
    content = str(text_spec.get("text", ""))
    family, font_path = _pick_font(text_spec.get("font", ""), text_spec.get("weight", "bold"))
    font, size, tw, th = _fit_font(font_path, content, w, h)

    color = text_spec.get("color")
    if not color or color == "auto":
        color = _sample_text_color(original, (x, y, w, h))
    color = tuple(int(c) for c in color)

    fill_spec = text_spec.get("fill") or {"mode": "solid"}
    stroke = text_spec.get("stroke") or {}
    shadow = text_spec.get("shadow") or {}

    # 画布留白必须装得下描边+投影外扩，否则特效在层边缘被裁掉（残影/缺影）
    stroke_w = int(stroke.get("width", 0)) if stroke else 0
    sh_dx = abs(int(shadow.get("dx", 0))) if shadow else 0
    sh_dy = abs(int(shadow.get("dy", 0))) if shadow else 0
    sh_blur = float(shadow.get("blur", 0)) if shadow else 0.0
    pad = 8 + stroke_w + max(sh_dx, sh_dy) + int(2 * sh_blur + 0.5)
    layer_w, layer_h = w + pad * 2, h + pad * 2
    mask = Image.new("L", (layer_w, layer_h), 0)
    draw = ImageDraw.Draw(mask)

    anchor_y = pad + max(0, (h - th) // 2) - font.getbbox(content)[1]
    draw.text((pad, anchor_y), content, font=font, fill=255,
              stroke_width=stroke_w, stroke_fill=255 if stroke else None)

    # 文字颜色层：solid 或 垂直渐变。渐变按**字形行范围**铺满，
    # 端点色才落在字顶/字底，而不是被画布留白稀释。
    if fill_spec.get("mode") == "gradient":
        top_c = tuple(int(c) for c in fill_spec.get("from", color))
        bot_c = tuple(int(c) for c in fill_spec.get("to", color))
        gb = mask.getbbox() or (0, 0, layer_w, layer_h)
        g0, g1 = gb[1], max(gb[1] + 1, gb[3])
        grad = np.zeros((layer_h, layer_w, 3), dtype=np.uint8)
        for row in range(layer_h):
            t = min(1.0, max(0.0, (row - g0) / (g1 - g0)))
            grad[row, :, :] = [int(top_c[i] * (1 - t) + bot_c[i] * t) for i in range(3)]
        color_img = Image.fromarray(grad, "RGB")
    else:
        color_img = Image.new("RGB", (layer_w, layer_h), color)

    # 水平缩放到正好贴合 box 宽度（保留高度）—— 拟合字宽的最后一公里
    bbox = mask.getbbox()
    if bbox:
        cur_w = bbox[2] - bbox[0]
        if cur_w > 0 and abs(cur_w - w) > 1:
            sx = w / cur_w
            new_size = (max(1, int(round(layer_w * sx))), layer_h)
            mask = mask.resize(new_size, Image.LANCZOS)
            color_img = color_img.resize(new_size, Image.LANCZOS)
            layer_w = new_size[0]

    # 直 alpha：paste(color, mask) 会把 RGB 乘上 mask 比例，抗锯齿边缘在
    # 后续 alpha_composite 时被二次压暗；putalpha 保持 RGB 为直色。
    text_layer = color_img.convert("RGBA")
    text_layer.putalpha(mask)

    if shadow:
        alpha = mask.filter(ImageFilter.GaussianBlur(float(shadow.get("blur", 3))))
        sh_color = tuple(int(c) for c in shadow.get("color", [0, 0, 0]))
        sh = Image.new("RGBA", (layer_w, layer_h), sh_color + (255,))
        sh.putalpha(alpha.point(lambda v: int(v * float(shadow.get("opacity", 0.45)))))
        merged = Image.new("RGBA", (layer_w, layer_h), (0, 0, 0, 0))
        merged.alpha_composite(sh, (int(shadow.get("dx", 0)), int(shadow.get("dy", 0))))
        merged.alpha_composite(text_layer, (0, 0))
        text_layer = merged

    meta = {
        "kind": "text",
        "id": text_spec.get("id") or "text",
        "text": content,
        "font_family": family,
        "font_file": font_path,
        "font_size": int(size),
        "color": list(color),
        "fill": fill_spec,
        "stroke": stroke,
        "shadow": shadow,
        "box": [x, y, w, h],
        "editable": True,
        "rerender": "python scripts/psd_layerize.py --image <src> --spec <spec.json> --out-dir <dir>",
    }
    return np.array(text_layer), x - pad, y - pad, meta


def _mask_from_spec(shape, spec) -> np.ndarray:
    """构造要抹掉的区域：文字 + 主体，扣掉遮挡物（occluders 保护）。

    文字框必须把**投影**也算进去：150px 字配 dx3/dy4/blur6 时，阴影会溢出
    box 约 15px；只膨胀 2px 会留下旧影（两版背景就无法逐像素相等）。
    """
    h, w = shape[:2]
    mask = np.zeros((h, w), dtype=np.uint8)

    def rect(box, dil):
        x, y, bw, bh = [int(v) for v in box]
        cv2.rectangle(mask, (max(0, x - dil), max(0, y - dil)),
                      (min(w - 1, x + bw + dil), min(h - 1, y + bh + dil)), 255, -1)

    for item in spec.get("texts", []):
        sh = item.get("shadow") or {}
        extra = 0
        if sh:
            extra = int(2 * float(sh.get("blur", 0)) + abs(float(sh.get("dx", 0)))
                        + abs(float(sh.get("dy", 0))) + 2)
        rect(item["box"], 2 + extra)
    for item in spec.get("subjects", []):
        rect(item["box"], 3)
    for item in spec.get("occluders", []):
        x, y, bw, bh = [int(v) for v in item["box"]]
        cv2.rectangle(mask, (max(0, x), max(0, y)), (min(w - 1, x + bw), min(h - 1, y + bh)), 0, -1)
    return mask


def _occluder_veil(shape, spec) -> np.ndarray:
    """float 0..1 遮罩：1 = 遮挡物内部。重排的文字层必须按它扣 alpha，
    否则换字后新字会盖到前景遮挡物上（背景扣了遮罩不等于文字层扣了）。"""
    h, w = shape[:2]
    veil = np.zeros((h, w), dtype=np.uint8)
    for item in spec.get("occluders", []):
        x, y, bw, bh = [int(v) for v in item["box"]]
        cv2.rectangle(veil, (max(0, x), max(0, y)),
                      (min(w - 1, x + bw), min(h - 1, y + bh)), 255, -1)
    feather = float(spec.get("occluder_feather", 1.5))
    if feather > 0:
        veil = cv2.GaussianBlur(veil, (0, 0), feather)
    return veil.astype(np.float32) / 255.0


def _inpaint(rgb: np.ndarray, mask: np.ndarray, radius: int = 3) -> np.ndarray:
    if cv2 is None:
        raise SystemExit("需要 opencv-python（cv2）做去残留 inpaint")
    bgr = cv2.cvtColor(rgb, cv2.COLOR_RGB2BGR)
    fixed = cv2.inpaint(bgr, mask, radius, cv2.INPAINT_TELEA)
    return cv2.cvtColor(fixed, cv2.COLOR_BGR2RGB)


def _plane_fill(rgb: np.ndarray, mask: np.ndarray, veil: np.ndarray | None = None):
    """平滑背景的最优填充：用 mask 外环像素拟合线性面（渐变背景可精确还原）。

    返回 (filled_rgb, rmse, used_plane)。
    rmse 小 → 背景接近线性渐变，直接用面填充（无涂抹感）；
    rmse 大 → 有纹理，保留 inpaint 结果并轻度中值平滑，避免把纹理抹成色块。
    """
    h, w = mask.shape
    ys, xs = np.nonzero(mask)
    if ys.size == 0:
        return rgb, 0.0, False
    ring = cv2.dilate(mask, np.ones((5, 5), np.uint8), iterations=2) - mask
    rys, rxs = np.nonzero(ring)
    if rys.size < 12:
        return rgb, 999.0, False
    A = np.stack([rxs, rys, np.ones_like(rxs)], axis=1).astype(np.float64)
    coef, *_ = np.linalg.lstsq(A, rgb[rys, rxs].astype(np.float64), rcond=None)
    pred_ring = A @ coef
    rmse = float(np.sqrt(((pred_ring - rgb[rys, rxs]) ** 2).mean()))
    if rmse > 6.0:
        # 纹理背景：inpaint + 轻度中值平滑，只作用于 mask 内部
        smoothed = cv2.medianBlur(rgb, 5)
        out = rgb.copy()
        out[ys, xs] = smoothed[ys, xs]
        return out, rmse, False
    # coef: (3 基函数 × 3 通道)；逐通道重建平面
    grid_y, grid_x = np.mgrid[0:h, 0:w]
    plane = (grid_x[..., None] * coef[0] + grid_y[..., None] * coef[1] + coef[2])
    plane = np.clip(plane, 0, 255)
    alpha = (cv2.GaussianBlur(mask, (0, 0), 2.5).astype(np.float32) / 255.0)[..., None]
    if veil is not None:
        alpha = alpha * (1.0 - veil)[..., None]
    out = rgb.astype(np.float32) * (1 - alpha) + plane * alpha
    return np.clip(out, 0, 255).astype(np.uint8), rmse, True


def _psd_channels(rgba: np.ndarray):
    return {
        0: np.ascontiguousarray(rgba[:, :, 0]),
        1: np.ascontiguousarray(rgba[:, :, 1]),
        2: np.ascontiguousarray(rgba[:, :, 2]),
        -1: np.ascontiguousarray(rgba[:, :, 3]),
    }


def build_layers(image_path: str, spec: dict, out_dir: str) -> dict:
    src = Image.open(image_path).convert("RGB")
    rgb = np.array(src)
    h, w = rgb.shape[:2]

    mask = _mask_from_spec(rgb.shape, spec)
    veil = _occluder_veil(rgb.shape, spec)
    inpainted = _inpaint(rgb, mask, int(spec.get("inpaint_radius", 3)))
    background, plane_rmse, used_plane = _plane_fill(inpainted, mask, veil)

    layers = []       # (name, top, left, rgba)
    manifest_layers = []

    # 主体层：从**原图**裁，保证移动后仍是原像素
    for i, sub in enumerate(spec.get("subjects", [])):
        x, y, bw, bh = [int(v) for v in sub["box"]]
        crop = np.array(src.crop((x, y, x + bw, y + bh)).convert("RGBA"))
        alpha = Image.fromarray(crop[:, :, 3], "L")
        feather = int(sub.get("feather", 2))
        if feather > 0:
            alpha = alpha.filter(ImageFilter.GaussianBlur(feather))
        crop[:, :, 3] = np.array(alpha)
        name = f"subject:{sub.get('id', i)}"
        layers.append((name, y, x, crop))
        manifest_layers.append({"kind": "subject", "id": sub.get("id", str(i)),
                                "box": [x, y, bw, bh], "feather": feather,
                                "editable": True, "name": name})

    # 文字层
    for t in spec.get("texts", []):
        rgba, left, top, meta = _render_text_layer(t, rgb, (w, h))
        lh, lw = rgba.shape[:2]
        y0, x0 = max(0, top), max(0, left)
        y1, x1 = min(h, top + lh), min(w, left + lw)
        if y1 > y0 and x1 > x0:
            ly0, lx0 = y0 - top, x0 - left
            ly1, lx1 = y1 - top, x1 - left
            keep = 1.0 - veil[y0:y1, x0:x1]
            rgba[ly0:ly1, lx0:lx1, 3] = np.clip(
                rgba[ly0:ly1, lx0:lx1, 3].astype(np.float32) * keep, 0, 255
            ).astype(np.uint8)
        name = f"text:{meta['id']}"
        layers.append((name, top, left, rgba))
        meta["name"] = name
        manifest_layers.append(meta)

    # 背景层（最底）
    bg_rgba = np.dstack([background, np.full((h, w), 255, dtype=np.uint8)])
    layers.append(("background", 0, 0, bg_rgba))
    manifest_layers.append({"kind": "background", "name": "background",
                            "box": [0, 0, w, h], "editable": True,
                            "removed_px": int((mask > 0).sum())})

    # 合成预览：自底向上 alpha_composite
    canvas = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    for name, top, left, rgba in reversed(layers):
        layer_img = Image.fromarray(rgba, "RGBA")
        canvas.alpha_composite(layer_img, (max(0, left), max(0, top)))
    composite = canvas.convert("RGB")

    out = Path(out_dir)
    out.mkdir(parents=True, exist_ok=True)
    stem = Path(image_path).stem
    png_path = out / f"{stem}.composite.png"
    psd_path = out / f"{stem}.layered.psd"
    manifest_path = out / f"{stem}.layers.json"
    composite.save(png_path)

    from pytoshop.user import nested_layers
    from pytoshop import enums as psd_enums
    psd_layers_list = []
    for name, top, left, rgba in reversed(layers):   # PSD: 先底层
        psd_layers_list.append(nested_layers.Image(
            name=name, visible=True, opacity=255,
            top=int(top), left=int(left), channels=_psd_channels(rgba)))
    # 用 raw 压缩：pytoshop 的 RLE 路径依赖可选包 packbits，缺绑定时会 NameError；
    # raw 无压缩但无损且零依赖，静态图层体积可接受。
    psd = nested_layers.nested_layers_to_psd(
        psd_layers_list, color_mode=psd_enums.ColorMode.rgb,
        compression=psd_enums.Compression.raw)
    with open(psd_path, "wb") as f:
        psd.write(f)

    manifest = {
        "source_image": str(image_path),
        "canvas": {"width": w, "height": h},
        "format": "psd-raster+manifest",
        "layers": manifest_layers,
        "pipeline": {
            "inpaint": "cv2.INPAINT_TELEA",
            "inpaint_radius": int(spec.get("inpaint_radius", 3)),
            "plane_rmse": round(plane_rmse, 3),
            "plane_fill": bool(used_plane),
            "mask_px": int((mask > 0).sum()),
            "occluder_px": int((veil > 0.5).sum()),
        },
        "outputs": {"psd": str(psd_path), "png": str(png_path)},
    }
    manifest_path.write_text(json.dumps(manifest, ensure_ascii=False, indent=2), encoding="utf-8")

    return {"psd": str(psd_path), "png": str(png_path),
            "manifest": str(manifest_path), "layers": [n for n, _, _, _ in layers],
            "background_rgb": background, "mask": mask, "composite": composite}


def _remnant_score(rgb: np.ndarray, box) -> float:
    """残影分：box 内与「中值滤波后的自身」差异大的像素占比（文字边缘特征）。"""
    x, y, w, h = [int(v) for v in box]
    crop = rgb[y:y + h, x:x + w]
    if crop.size == 0:
        return 0.0
    med = cv2.medianBlur(crop, 9)
    diff = np.abs(crop.astype(np.int16) - med.astype(np.int16)).max(axis=2)
    return float((diff > 40).mean())


def _layer_names(psd) -> list:
    """pytoshop 写层名时会补 NUL 终止符，psd_tools 原样读回；比对前统一剥除。"""
    return [str(l.name).rstrip("\x00") for l in psd]


def _structure_std(patch: np.ndarray) -> float:
    """结构强度：逐通道 std 的平均值。

    直接对 HxWx3 取 std 会把三个通道的均值差（如 81/99/143）算成「结构」，
    在平滑渐变上也能得出 26 的虚高读数；逐通道再平均才是真实纹理量。
    """
    if patch.size == 0:
        return 0.0
    return float(np.mean([patch[:, :, c].std() for c in range(patch.shape[2])]))


def selftest() -> int:
    import tempfile
    tmp = Path(tempfile.mkdtemp(prefix="psd-selftest-"))
    W, H = 640, 380
    # 渐变背景 + 白色粗体标题 + 与文字局部重叠的橙色圆盘（主体）
    grad = np.zeros((H, W, 3), dtype=np.uint8)
    for row in range(H):
        t = row / (H - 1)
        grad[row, :, :] = [int(30 + 90 * t), int(60 + 70 * t), int(110 + 60 * t)]
    img = Image.fromarray(grad, "RGB")
    d = ImageDraw.Draw(img)
    font = ImageFont.truetype(r"C:\Windows\Fonts\segoeuib.ttf", 64)
    d.text((60, 96), "MARGUERITE", font=font, fill=(255, 255, 255))
    d.ellipse((420, 150, 560, 290), fill=(240, 150, 40))
    src_path = tmp / "fixture.png"
    img.save(src_path)

    spec = {
        "texts": [{"id": "title", "text": "MARGUERITE", "box": [58, 92, 470, 78],
                   "font": "segoe", "weight": "bold",
                   "shadow": {"dx": 2, "dy": 2, "blur": 3, "opacity": 0.35}}],
        "subjects": [{"id": "disc", "box": [420, 150, 140, 140], "feather": 2}],
        "inpaint_radius": 3,
    }
    spec_path = tmp / "spec.json"
    spec_path.write_text(json.dumps(spec), encoding="utf-8")

    res = build_layers(str(src_path), spec, str(tmp / "out"))
    ok = True

    # 1) PSD 可被第三方库打开，层名正确
    import psd_tools
    psd = psd_tools.PSDImage.open(res["psd"])
    names = _layer_names(psd)
    print(f"[1] PSD layers = {names}")
    for expect in ("background", "text:title", "subject:disc"):
        if expect not in names:
            print(f"[FAIL] 缺少图层 {expect}")
            ok = False
    if ok:
        print("[PASS] PSD 可打开，background/text/subject 三层齐全")

    # 2) 背景无文字残影（inpaint 生效）
    title_box = spec["texts"][0]["box"]
    before = _remnant_score(np.array(img), title_box)
    after = _remnant_score(res["background_rgb"], title_box)
    print(f"[2] 文字区残影分 before={before:.4f} after={after:.4f}")
    if after > 0.01:
        print("[FAIL] 背景仍残留文字像素")
        ok = False
    elif after >= before * 0.5:
        print("[FAIL] inpaint 抹除不足（残影下降不到一半）")
        ok = False
    else:
        print("[PASS] 背景文字已抹除且不留残影")

    # 3) 主体区已从背景移除（中心区方差显著下降）
    x, y, w, h = spec["subjects"][0]["box"]
    center = res["background_rgb"][y + h // 2 - 12:y + h // 2 + 12, x + w // 2 - 12:x + w // 2 + 12]
    before_c = np.array(img)[y + h // 2 - 12:y + h // 2 + 12, x + w // 2 - 12:x + w // 2 + 12]
    std_after = _structure_std(center)
    std_before = _structure_std(before_c)
    pipe = json.loads(Path(res["manifest"]).read_text(encoding="utf-8"))["pipeline"]
    print(f"[3] 主体中心 std before={std_before:.2f} after={std_after:.2f} "
          f"plane_rmse={pipe.get('plane_rmse')} plane_fill={pipe.get('plane_fill')}")
    if std_after > max(2.0, std_before * 0.25):
        print("[FAIL] 主体未被抹除干净")
        ok = False
    else:
        print("[PASS] 主体已移走，背景无残留")

    # 4) 换文字不残留：同图换文案重跑，背景层必须逐像素一致
    spec2 = json.loads(json.dumps(spec))
    spec2["texts"][0]["text"] = "NEW TITLE"
    res2 = build_layers(str(src_path), spec2, str(tmp / "out2"))
    same_bg = np.array_equal(res["background_rgb"], res2["background_rgb"])
    psd2 = psd_tools.PSDImage.open(res2["psd"])
    names2 = _layer_names(psd2)
    print(f"[4] rerender layers = {names2}, background identical = {same_bg}")
    if not same_bg or "text:title" not in names2:
        print("[FAIL] 换字改动了背景（旧文字会残留）")
        ok = False
    else:
        print("[PASS] 换文字只改文字层，背景零改动（旧字不可能残留）")

    # 5) manifest 语义完整（可再编辑）
    man = json.loads(Path(res["manifest"]).read_text(encoding="utf-8"))
    t = [l for l in man["layers"] if l["kind"] == "text"][0]
    print(f"[5] manifest text layer = text={t['text']!r} font={t['font_family']} size={t['font_size']} color={t['color']}")
    if not (t.get("editable") and t.get("font_file") and t.get("font_size")):
        print("[FAIL] manifest 缺少可再渲染语义")
        ok = False
    else:
        print("[PASS] 文字层语义完整（内容/字体/字号/颜色/bbox 可再渲染）")

    # 6) 遮挡区域：只声明 occluders（不裁主体层），新字不得盖到遮挡物上
    spec3 = json.loads(json.dumps(spec))
    disc_box = spec3["subjects"][0]["box"]
    spec3["subjects"] = []
    spec3["occluders"] = [{"box": disc_box}]
    res3 = build_layers(str(src_path), spec3, str(tmp / "out3"))
    orig = np.array(img).astype(np.int16)
    comp3 = np.array(res3["composite"]).astype(np.int16)
    x, y, w, h = disc_box
    occ_diff = float(np.abs(comp3[y:y + h, x:x + w] - orig[y:y + h, x:x + w]).mean())
    bg_diff = float(np.abs(res3["background_rgb"][y:y + h, x:x + w].astype(np.int16)
                           - orig[y:y + h, x:x + w]).mean())
    print(f"[6] 遮挡区 composite diff={occ_diff:.2f} background diff={bg_diff:.2f}")
    if occ_diff > 2.0 or bg_diff > 2.0:
        print("[FAIL] 文字盖到遮挡物上，或遮挡物被背景抹除")
        ok = False
    else:
        print("[PASS] 遮挡物原样保留：背景不抹、新字不盖")

    # 7) 特效参数化：描边加高、投影外扩、渐变端点正确
    base = json.loads(json.dumps(spec["texts"][0]))
    plain, _, _, _ = _render_text_layer(base, np.array(img), (W, H))
    stroked_spec = json.loads(json.dumps(base))
    stroked_spec["stroke"] = {"width": 3, "color": [20, 20, 20]}
    stroked, _, _, _ = _render_text_layer(stroked_spec, np.array(img), (W, H))
    full_spec = json.loads(json.dumps(stroked_spec))
    full_spec["shadow"] = {"dx": 4, "dy": 5, "blur": 4, "opacity": 0.5}
    full_spec["fill"] = {"mode": "gradient", "from": [255, 255, 255], "to": [120, 200, 255]}
    full, _, _, _ = _render_text_layer(full_spec, np.array(img), (W, H))

    def _bbox(a, thresh=8):
        ys, xs = np.nonzero(a[:, :, 3] > thresh)
        return int(xs.min()), int(ys.min()), int(xs.max()), int(ys.max())

    pb, sb, fb = _bbox(plain), _bbox(stroked), _bbox(full)
    stroke_gain = (sb[3] - sb[1]) - (pb[3] - pb[1])
    shadow_gain = (fb[3] - sb[3]) + (fb[2] - sb[2])
    solid = full[:, :, 3] > 200
    rows = np.nonzero(solid.any(axis=1))[0]
    top_c = full[rows[0], :, :3][solid[rows[0]]].mean(axis=0)
    bot_c = full[rows[-1], :, :3][solid[rows[-1]]].mean(axis=0)
    grad_err = float(np.abs(top_c - np.array([255, 255, 255])).mean()
                     + np.abs(bot_c - np.array([120, 200, 255])).mean())
    print(f"[7] 描边高度增益={stroke_gain}px 投影外扩增益={shadow_gain}px 渐变端点误差={grad_err:.1f}")
    if stroke_gain < 3 or shadow_gain < 6 or grad_err > 30:
        print("[FAIL] 描边/投影/渐变未按参数生效")
        ok = False
    else:
        print("[PASS] 描边、投影、渐变均按参数生效")

    print("SELFTEST_RESULT=" + ("PASS" if ok else "FAIL"))
    print("ARTIFACTS=" + str(tmp))
    return 0 if ok else 1


def main() -> int:
    ap = argparse.ArgumentParser(description="把扁平位图重建为类 PSD 分层工程")
    ap.add_argument("--image", help="源图路径")
    ap.add_argument("--spec", help="图层规格 JSON（texts/subjects/occluders）")
    ap.add_argument("--out-dir", default="artifacts/psd")
    ap.add_argument("--selftest", action="store_true")
    args = ap.parse_args()
    if args.selftest:
        return selftest()
    if not args.image or not args.spec:
        ap.error("需要 --image 与 --spec（或 --selftest）")
    spec = json.loads(Path(args.spec).read_text(encoding="utf-8"))
    res = build_layers(args.image, spec, args.out_dir)
    print(json.dumps({k: v for k, v in res.items()
                      if k in ("psd", "png", "manifest", "layers")}, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    sys.exit(main())
