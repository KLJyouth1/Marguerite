/**
 * 桌宠 3D canvas 健康判定（纯函数，便于单测）。
 *
 * 为什么需要：A3 的兜底只覆盖「首帧前透明 + 加载剪影」，但真机负载下出现过
 * **首帧之后**整块深红色不透明 canvas（smoke/11、13）。现场没有 webglcontextlost、
 * 没有 drawImage/readPixels 报错，说明不能只依赖事件；必须轮询上下文、drawing buffer
 * 尺寸与像素采样。
 */

export interface CanvasPixelSample {
  r: number
  g: number
  b: number
  a: number
}

/**
 * 单个像素是否属于「不透明深色」。
 *
 * 判据来自真机截图：色块为 #8C4F5F（r=140,g=79,b=95,a=255），亮度低且红/紫通道占优。
 * 同时接受接近黑色的不透明块（上下文丢失后的合成面）。
 * 透明像素（a < 200）一律不判——正常 3D 桌宠四角是透明的。
 */
export function isOpaqueDarkPixel(sample: CanvasPixelSample): boolean {
  if (!Number.isFinite(sample.r + sample.g + sample.b + sample.a)) return false
  if (sample.a < 200) return false
  const lum = 0.2126 * sample.r + 0.7152 * sample.g + 0.0722 * sample.b
  // 近黑
  if (lum <= 45) return true
  // 暗红/暗紫（smoke 实测 #8C4F5F）：红通道明显高于绿/蓝，且整体偏暗
  const redDominant = sample.r >= sample.g + 12 && sample.r >= sample.b + 6
  return lum <= 120 && redDominant
}

/** 四个角（或多点）全部为不透明深色，才认为整块 canvas 已被色块覆盖。 */
export function isOpaqueDarkBlock(
  samples: CanvasPixelSample[],
  minSamples = 4,
): boolean {
  if (samples.length < minSamples) return false
  return samples.every(isOpaqueDarkPixel)
}

export interface CanvasBackingCheck {
  ok: boolean
  /** 失败原因（直接写进降级日志） */
  reason?: string
  expected?: { w: number; h: number }
  actual?: { w: number; h: number }
}

/**
 * drawing buffer 必须与 CSS 尺寸 × devicePixelRatio 匹配。
 *
 * 现场另一种可疑形态：canvas CSS 仍是 168×186，但 drawing buffer 塌成 1×1/0×0，
 * 浏览器把单像素拉伸成整块纯色。正常 3D 桌宠 buffer 与 CSS 尺寸一致。
 */
export function checkCanvasBacking(
  cssW: number,
  cssH: number,
  dpr: number,
  bufferW: number,
  bufferH: number,
): CanvasBackingCheck {
  // 容器不可见（hide/park）时不做判定，避免把「还没布局」误判成坏 buffer
  if (!(cssW > 0) || !(cssH > 0)) return { ok: true, reason: 'container-hidden' }
  const ratio = Number.isFinite(dpr) && dpr > 0 ? Math.min(2, dpr) : 1
  const expected = {
    w: Math.max(1, Math.round(cssW * ratio)),
    h: Math.max(1, Math.round(cssH * ratio)),
  }
  const actual = { w: bufferW, h: bufferH }
  if (!Number.isFinite(bufferW + bufferH) || bufferW < 8 || bufferH < 8) {
    return { ok: false, reason: `drawing buffer ${bufferW}×${bufferH} < 8`, expected, actual }
  }
  // 允许 ±35%：窗口缩放时 CSS 与 buffer 可能差一帧；超过这个范围就是塌陷/错配
  const tolerance = 0.35
  if (
    Math.abs(bufferW - expected.w) > expected.w * tolerance ||
    Math.abs(bufferH - expected.h) > expected.h * tolerance
  ) {
    return {
      ok: false,
      reason: `drawing buffer ${bufferW}×${bufferH} ≠ css×dpr ${expected.w}×${expected.h}`,
      expected,
      actual,
    }
  }
  return { ok: true, expected, actual }
}
