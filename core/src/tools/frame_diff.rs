//! 截图像素比对（pixelmatch 式）：回答「界面真的变了吗」。
//!
//! # 为什么字节哈希不够
//!
//! `computer_use` 现在只比较两帧 PNG 的哈希：字节相同 → `unchanged=true`。
//! 但这两个方向都不对：
//! - **字节不同 ≠ 画面变了**：PNG 编码器版本、时间戳块、光标闪烁、抗锯齿噪声都会让
//!   同一画面产生不同字节；
//! - **字节相同只是强条件**：一旦编码路径变化，明明没变的画面也会被判成「变了」。
//!
//! 逆向 ChatGPT 桌面端时（`round3/00-computer-use-route.md` §1.3）看到它同时带
//! `browser-accessibility.wasm`（读结构）与 `pixelmatch`（比像素）：截图只用来
//! **验证变化**，不是用来找坐标。本模块把这一层补上：按通道阈值比较像素，
//! 给出变化比例与变化区域，让模型知道「点下去之后到底有没有生效」。
//!
//! # 为什么在缩略图上比
//!
//! 4K 截图解码后是 33 MB RGBA；把「上一帧」原样留在内存里既没必要也不安全。
//! 缩略图（长边 ≤ 320）足以判断「有没有可感知变化」，变化区域再按比例映射回原图
//! 像素坐标。代价是 1~2 px 的边界误差——这里只用于「变了没有」，不用于定位。
//!
//! # 边界
//!
//! - 只处理 PNG（截图链路的实际输出形态）；
//! - 不判断「变化是好是坏」：那是规则/模型的事，本模块只给客观差异；
//! - 不读盘、不依赖全局状态，纯函数可单测。

use std::io::Cursor;

/// 默认通道阈值：单通道差值 > 该值才算「变了一个像素」。
///
/// 12 是经验值：能滤掉 JPEG/编码噪声与轻微抗锯齿，又不会漏掉文字、按钮状态这类
/// 真实 UI 变化（它们通常造成 ≥40 的通道差）。
pub const DEFAULT_CHANNEL_THRESHOLD: u8 = 12;

/// 缩略图（保持宽高比，长边 ≤ `max_edge`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thumb {
    /// 缩略图宽
    pub width: u32,
    /// 缩略图高
    pub height: u32,
    /// 原图宽
    pub orig_width: u32,
    /// 原图高
    pub orig_height: u32,
    /// RGBA8，长度 = width * height * 4
    pub rgba: Vec<u8>,
}

/// 变化区域（**原图像素**坐标，右/下边界为开区间）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BBox {
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
}

/// 两帧的像素差异。
#[derive(Debug, Clone, PartialEq)]
pub struct FrameDelta {
    /// 尺寸是否一致（不一致时不做逐像素比较）
    pub same_size: bool,
    /// 缩略图尺寸
    pub width: u32,
    pub height: u32,
    /// 原图尺寸
    pub orig_width: u32,
    pub orig_height: u32,
    /// 参与比较的像素数
    pub total: u64,
    /// 超过阈值的像素数
    pub changed: u64,
    /// `changed / total`
    pub ratio: f64,
    /// 变化区域（无变化 / 尺寸不同时为 None）
    pub bbox: Option<BBox>,
    /// 使用的通道阈值
    pub threshold: u8,
}

impl FrameDelta {
    /// 是否「有可感知变化」。
    pub fn visibly_changed(&self) -> bool {
        !self.same_size || self.changed > 0
    }
}

/// 解码 PNG 为 RGBA8。
fn decode_rgba(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let mut decoder = png::Decoder::new_with_limits(
        Cursor::new(bytes),
        png::Limits {
            bytes: FRAME_CACHE_BYTES,
        },
    );
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("PNG 头解析失败：{e}"))?;
    let (w, h) = reader.info().size();
    if w == 0 || h == 0 {
        return Err("PNG 尺寸为 0".to_string());
    }
    let (color, _depth) = reader.output_color_type();
    let line = reader
        .output_line_size(w)
        .ok_or_else(|| "PNG 行宽不可计算".to_string())?;
    let bpp = line / w as usize;
    let mut out: Vec<u8> = Vec::with_capacity(w as usize * h as usize * RGBA_CHANNELS);

    let mut rows = 0u32;
    while rows < h {
        let Some(row) = reader
            .next_row()
            .map_err(|e| format!("PNG 行读取失败：{e}"))?
        else {
            break;
        };
        let data = row.data();
        if data.len() < line {
            return Err("PNG 行长度与声明不符".to_string());
        }
        for i in 0..w as usize {
            let px = &data[i * bpp..i * bpp + bpp];
            match color {
                png::ColorType::Rgba => out.extend_from_slice(&px[..4]),
                png::ColorType::Rgb => {
                    out.extend_from_slice(&px[..3]);
                    out.push(255);
                }
                png::ColorType::Grayscale => {
                    out.extend_from_slice(&[px[0], px[0], px[0], 255]);
                }
                png::ColorType::GrayscaleAlpha => {
                    out.extend_from_slice(&[px[0], px[0], px[0], px[1]]);
                }
                other => {
                    return Err(format!("不支持的 PNG 输出形态：{other:?}"));
                }
            }
        }
        rows += 1;
    }
    if rows != h {
        return Err(format!("PNG 行数不足（{rows}/{h}）"));
    }
    Ok((w, h, out))
}

/// 整数块平均缩略。
fn thumbnail(w: u32, h: u32, rgba: &[u8], max_edge: u32) -> Thumb {
    let max_edge = max_edge.max(1);
    if w <= max_edge && h <= max_edge {
        return Thumb {
            width: w,
            height: h,
            orig_width: w,
            orig_height: h,
            rgba: rgba.to_vec(),
        };
    }
    let scale = (w.max(h) as f64) / max_edge as f64;
    let tw = ((w as f64 / scale).round() as u32).max(1);
    let th = ((h as f64 / scale).round() as u32).max(1);
    let mut out = vec![0u8; (tw as usize) * (th as usize) * 4];
    for ty in 0..th {
        let y0 = (ty as u64 * h as u64 / th as u64) as u32;
        let y1 = (((ty + 1) as u64 * h as u64 / th as u64) as u32)
            .max(y0 + 1)
            .min(h);
        for tx in 0..tw {
            let x0 = (tx as u64 * w as u64 / tw as u64) as u32;
            let x1 = (((tx + 1) as u64 * w as u64 / tw as u64) as u32)
                .max(x0 + 1)
                .min(w);
            let mut acc = [0u32; 4];
            let mut n = 0u32;
            for y in y0..y1 {
                for x in x0..x1 {
                    let i = ((y as usize) * (w as usize) + x as usize) * 4;
                    for c in 0..4 {
                        acc[c] += rgba[i + c] as u32;
                    }
                    n += 1;
                }
            }
            let n = n.max(1);
            let o = ((ty as usize) * (tw as usize) + tx as usize) * 4;
            for c in 0..4 {
                out[o + c] = (acc[c] / n) as u8;
            }
        }
    }
    Thumb {
        width: tw,
        height: th,
        orig_width: w,
        orig_height: h,
        rgba: out,
    }
}

/// PNG 字节 → 缩略图。
pub fn thumb_from_png(bytes: &[u8], max_edge: u32) -> Result<Thumb, String> {
    let (w, h, rgba) = decode_rgba(bytes)?;
    Ok(thumbnail(w, h, &rgba, max_edge))
}

/// 比较两张缩略图。
pub fn diff(a: &Thumb, b: &Thumb, threshold: u8) -> FrameDelta {
    let same_size = a.width == b.width
        && a.height == b.height
        && a.orig_width == b.orig_width
        && a.orig_height == b.orig_height;
    let total = a.width as u64 * a.height as u64;
    let mut delta = FrameDelta {
        same_size,
        width: a.width,
        height: a.height,
        orig_width: a.orig_width,
        orig_height: a.orig_height,
        total,
        changed: 0,
        ratio: if same_size { 0.0 } else { 1.0 },
        bbox: None,
        threshold,
    };
    if !same_size {
        return delta;
    }
    let mut min_x = u32::MAX;
    let mut min_y = u32::MAX;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    for y in 0..a.height {
        for x in 0..a.width {
            let i = ((y as usize) * (a.width as usize) + x as usize) * 4;
            let d = (0..3)
                .map(|c| (a.rgba[i + c] as i32 - b.rgba[i + c] as i32).unsigned_abs() as u8)
                .max()
                .unwrap_or(0);
            if d > threshold {
                delta.changed += 1;
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    if delta.changed > 0 {
        delta.ratio = delta.changed as f64 / total as f64;
        // 缩略图坐标 → 原图像素（外扩到块边界，避免把变化区域报小）
        let sx = a.orig_width as f64 / a.width as f64;
        let sy = a.orig_height as f64 / a.height as f64;
        let x0 = (min_x as f64 * sx).floor() as u32;
        let y0 = (min_y as f64 * sy).floor() as u32;
        let x1 = (((max_x + 1) as f64) * sx).ceil() as u32;
        let y1 = (((max_y + 1) as f64) * sy).ceil() as u32;
        delta.bbox = Some(BBox {
            x0,
            y0,
            x1: x1.max(x0 + 1).min(a.orig_width),
            y1: y1.max(y0 + 1).min(a.orig_height),
        });
    }
    delta
}

/// 一行可读结论（直接拼进截图回执，模型能据此决定是否重试/换目标）。
pub fn summary(d: &FrameDelta) -> String {
    if !d.same_size {
        return format!(
            "像素比对：两帧尺寸不同（{}×{}），无法逐像素比较",
            d.orig_width, d.orig_height
        );
    }
    match d.bbox {
        None => format!(
            "像素比对：画面无可感知变化（{} 个像素全部在阈值 {} 内）",
            d.total, d.threshold
        ),
        Some(bb) => format!(
            "像素比对：变化 {:.2}%（{}/{}），区域 {}x{} 像素 [{},{} - {},{})",
            d.ratio * 100.0,
            d.changed,
            d.total,
            bb.x1.saturating_sub(bb.x0),
            bb.y1.saturating_sub(bb.y0),
            bb.x0,
            bb.y0,
            bb.x1,
            bb.y1
        ),
    }
}

// MAGIC-NUMBERS: 以下常量替代原先散落在调用点的裸数字。
/// 帧缓存上限 256 MiB；RGBA 每像素 4 字节。
const FRAME_CACHE_BYTES: usize = 256 * 1024 * 1024;
const RGBA_CHANNELS: usize = 4;

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_png(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, w, h);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            let mut wr = enc.write_header().expect("png header");
            wr.write_image_data(rgba).expect("png data");
        }
        out
    }

    fn blank(w: u32, h: u32) -> Vec<u8> {
        vec![0u8; (w as usize) * (h as usize) * 4]
    }

    #[test]
    fn identical_frames_have_zero_change_and_no_bbox() {
        let px = blank(100, 100);
        let a = thumb_from_png(&encode_png(100, 100, &px), 100).unwrap();
        let b = thumb_from_png(&encode_png(100, 100, &px), 100).unwrap();
        let d = diff(&a, &b, DEFAULT_CHANNEL_THRESHOLD);
        assert!(d.same_size);
        assert_eq!(d.changed, 0);
        assert_eq!(d.ratio, 0.0);
        assert!(d.bbox.is_none());
        assert!(!d.visibly_changed());
        assert!(summary(&d).contains("无可感知变化"));
    }

    #[test]
    fn changed_block_reports_ratio_and_exact_bbox() {
        let mut before = blank(100, 100);
        let mut after = blank(100, 100);
        // 把 (20,30)-(30,40) 的 10×10 块改成白色
        for y in 30..40 {
            for x in 20..30 {
                let i = (y * 100 + x) * 4;
                after[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
        // 确保 before 不是全透明导致 alpha 影响（diff 只比 RGB）
        for i in 0..before.len() / 4 {
            before[i * 4 + 3] = 255;
            after[i * 4 + 3] = 255;
        }
        let a = thumb_from_png(&encode_png(100, 100, &before), 100).unwrap();
        let b = thumb_from_png(&encode_png(100, 100, &after), 100).unwrap();
        let d = diff(&a, &b, DEFAULT_CHANNEL_THRESHOLD);
        assert_eq!(d.changed, 100, "10×10 = 100 个像素");
        assert!((d.ratio - 0.01).abs() < 1e-9, "ratio={}", d.ratio);
        assert_eq!(
            d.bbox,
            Some(BBox {
                x0: 20,
                y0: 30,
                x1: 30,
                y1: 40
            })
        );
        let text = summary(&d);
        assert!(text.contains("1.00%"), "{text}");
        assert!(text.contains("[20,30 - 30,40)"), "{text}");
    }

    #[test]
    fn sub_threshold_noise_is_not_a_change() {
        let before = blank(32, 32);
        let mut after = before.clone();
        // 每个通道 +5：低于默认阈值 12，不应算变化
        for px in after.chunks_mut(4) {
            px[0] = 5;
            px[1] = 5;
            px[2] = 5;
            px[3] = 255;
        }
        let a = thumb_from_png(&encode_png(32, 32, &before), 32).unwrap();
        let b = thumb_from_png(&encode_png(32, 32, &after), 32).unwrap();
        let d = diff(&a, &b, DEFAULT_CHANNEL_THRESHOLD);
        assert_eq!(d.changed, 0, "阈值内的噪声不得报成变化");

        // 负控：同样的差值，阈值降到 1 时必须被识别（证明是阈值在起作用）
        let strict = diff(&a, &b, 1);
        assert!(strict.changed > 0, "阈值 1 下 +5 必须算变化");
    }

    #[test]
    fn different_sizes_are_not_silently_compared() {
        let a = thumb_from_png(&encode_png(10, 10, &blank(10, 10)), 10).unwrap();
        let b = thumb_from_png(&encode_png(20, 20, &blank(20, 20)), 20).unwrap();
        let d = diff(&a, &b, DEFAULT_CHANNEL_THRESHOLD);
        assert!(!d.same_size);
        assert!(d.visibly_changed());
        assert!(d.bbox.is_none());
        assert!(summary(&d).contains("尺寸不同"));
    }

    #[test]
    fn thumbnail_keeps_aspect_ratio_and_maps_bbox_back() {
        // 400×200 缩到长边 100 → 100×50，变化块按 4 倍映射回原图
        let mut before = blank(400, 200);
        let mut after = blank(400, 200);
        for y in 40..80 {
            for x in 80..160 {
                let i = (y * 400 + x) * 4;
                after[i..i + 4].copy_from_slice(&[255, 0, 0, 255]);
            }
        }
        for i in 0..before.len() / 4 {
            before[i * 4 + 3] = 255;
            after[i * 4 + 3] = 255;
        }
        let a = thumb_from_png(&encode_png(400, 200, &before), 100).unwrap();
        let b = thumb_from_png(&encode_png(400, 200, &after), 100).unwrap();
        assert_eq!((a.width, a.height), (100, 50));
        assert_eq!((a.orig_width, a.orig_height), (400, 200));
        let d = diff(&a, &b, DEFAULT_CHANNEL_THRESHOLD);
        let bb = d.bbox.expect("应有变化区域");
        assert!(bb.x0 >= 76 && bb.x0 <= 84, "bbox 左边界应接近 80: {bb:?}");
        assert!(bb.y0 >= 36 && bb.y0 <= 44, "bbox 上边界应接近 40: {bb:?}");
        assert!(
            bb.x1 >= 156 && bb.x1 <= 164,
            "bbox 右边界应接近 160: {bb:?}"
        );
    }
}
