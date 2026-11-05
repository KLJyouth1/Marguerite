// @vitest-environment happy-dom
// 桌宠 3D canvas 健康判定 + 看门狗接线契约。
//
// 真机证据：smoke/11、13 在长任务运行中出现 #8C4F5F 不透明矩形，现场无
// webglcontextlost、无 drawImage/readPixels 报错 → 不能只依赖事件，必须轮询。
import { describe, expect, it } from 'vitest'
import {
  checkCanvasBacking,
  isOpaqueDarkBlock,
  isOpaqueDarkPixel,
} from './canvasHealth'
import sceneSource from './Pet3DScene.ts?raw'

describe('canvasHealth · 像素判定', () => {
  it('识别真机截图里的 #8C4F5F 不透明块', () => {
    const smoke = { r: 140, g: 79, b: 95, a: 255 }
    expect(isOpaqueDarkPixel(smoke)).toBe(true)
    expect(isOpaqueDarkBlock([smoke, smoke, smoke, smoke])).toBe(true)
  })

  it('透明像素与浅色宠物像素不误报', () => {
    expect(isOpaqueDarkPixel({ r: 140, g: 79, b: 95, a: 0 })).toBe(false)
    expect(isOpaqueDarkPixel({ r: 255, g: 255, b: 255, a: 255 })).toBe(false)
    expect(isOpaqueDarkPixel({ r: 244, g: 168, b: 192, a: 255 })).toBe(false)
  })

  it('需要至少 4 个采样点全部为不透明深色才判整块', () => {
    const dark = { r: 70, g: 40, b: 48, a: 255 }
    const light = { r: 240, g: 240, b: 240, a: 255 }
    expect(isOpaqueDarkBlock([dark, dark, dark, light])).toBe(false)
    expect(isOpaqueDarkBlock([dark, dark, dark])).toBe(false)
  })
})

describe('canvasHealth · drawing buffer 尺寸', () => {
  it('CSS 尺寸 × dpr 匹配时健康', () => {
    expect(checkCanvasBacking(168, 186, 1, 168, 186).ok).toBe(true)
    expect(checkCanvasBacking(168, 186, 2, 336, 372).ok).toBe(true)
  })

  it('buffer 塌成 1×1 或 dpr 错配时判定退化', () => {
    const collapsed = checkCanvasBacking(168, 186, 1, 1, 1)
    expect(collapsed.ok).toBe(false)
    expect(collapsed.reason).toContain('1×1')
    const dprMissed = checkCanvasBacking(168, 186, 2, 168, 186)
    expect(dprMissed.ok).toBe(false)
    expect(dprMissed.reason).toContain('336×372')
  })

  it('容器不可见（抽屉/弹窗遮挡）时不判退化', () => {
    expect(checkCanvasBacking(0, 0, 1, 1, 1).ok).toBe(true)
  })
})

describe('Pet3DScene · 看门狗接线', () => {
  it('事件之外轮询 isContextLost，并立即隐藏 canvas', () => {
    expect(sceneSource).toContain('isContextLost()')
    expect(sceneSource).toContain("setProperty('visibility', 'hidden', 'important')")
    expect(sceneSource).toContain('opaque-dark-canvas')
    expect(sceneSource).toContain('canvas-surface-degraded')
    expect(sceneSource).toContain('render-loop-stalled')
  })

  it('canvas 背景硬透明，且不再用 high-performance 跨适配器渲染', () => {
    expect(sceneSource).toContain("setProperty('background', 'transparent', 'important')")
    expect(sceneSource).toContain("powerPreference: 'low-power'")
  })
})
