import { describe, expect, it } from 'vitest'

import {
  applyConstraints,
  findEqualSpacing,
  fitViewport,
  marqueeSelect,
  rectUnion,
  resizeRect,
  rulerTicks,
  screenToWorld,
  selectionHandles,
  snapRect,
  stepZoom,
  worldToScreen,
  zoomAt,
} from './geometry'

describe('geometry · 视口', () => {
  it('世界/屏幕坐标互逆', () => {
    const vp = { x: 120, y: -40, scale: 1.75 }
    const point = { x: 236.4, y: 88.2 }
    const screen = worldToScreen(vp, point)
    const back = screenToWorld(vp, screen)
    expect(back.x).toBeCloseTo(point.x, 6)
    expect(back.y).toBeCloseTo(point.y, 6)
  })

  it('以指针为锚点缩放：指针下的文档点不动', () => {
    const vp = { x: 40, y: 20, scale: 1 }
    const pointer = { x: 480, y: 300 }
    const before = screenToWorld(vp, pointer)
    const zoomed = zoomAt(vp, pointer, 2.5)
    const after = screenToWorld(zoomed, pointer)
    expect(after.x).toBeCloseTo(before.x, 6)
    expect(after.y).toBeCloseTo(before.y, 6)
    expect(zoomed.scale).toBe(2.5)
  })

  it('缩放档位与边界', () => {
    expect(stepZoom(1, 1)).toBe(1.5)
    expect(stepZoom(1, -1)).toBe(0.75)
    expect(stepZoom(0.05, -1)).toBe(0.05)
    expect(stepZoom(4, 1)).toBe(4)
    expect(zoomAt({ x: 0, y: 0, scale: 1 }, { x: 0, y: 0 }, 99).scale).toBe(4)
  })

  it('适配视口居中且不越界', () => {
    const vp = fitViewport({ x: 0, y: 0, width: 1440, height: 900 }, { width: 900, height: 700 }, 40)
    expect(vp.scale).toBeLessThanOrEqual(4)
    const rect = { x: 0, y: 0, width: 1440 * vp.scale, height: 900 * vp.scale }
    expect(rect.width).toBeLessThanOrEqual(900 - 80 + 0.001)
    expect(vp.x + rect.width / 2).toBeCloseTo(450, 3)
  })
})

describe('geometry · 吸附', () => {
  const target = { x: 100, y: 100, width: 200, height: 100 }

  it('左边缘吸附并画出一条竖线', () => {
    const result = snapRect(
      { x: 103, y: 300, width: 80, height: 40 },
      [target],
      { thresholdPx: 6, scale: 1 },
    )
    expect(result.x).toBe(100)
    expect(result.lines.some((line) => line.axis === 'x' && line.at === 100)).toBe(true)
  })

  it('阈值随缩放换算：缩小后屏幕 6px 对应更大的文档距离', () => {
    const atFull = snapRect({ x: 112, y: 300, width: 40, height: 20 }, [target], {
      thresholdPx: 6,
      scale: 1,
    })
    expect(atFull.x).toBe(112)
    const atQuarter = snapRect({ x: 112, y: 300, width: 40, height: 20 }, [target], {
      thresholdPx: 6,
      scale: 0.25,
    })
    expect(atQuarter.x).toBe(100)
  })

  it('中心线吸附', () => {
    const result = snapRect(
      { x: 156, y: 400, width: 88, height: 30 },
      [target],
      { thresholdPx: 6, scale: 1 },
    )
    // moving 中心 200 与 target 中心 200 对齐
    expect(result.x).toBe(156)
    const off = snapRect({ x: 159, y: 400, width: 88, height: 30 }, [target], {
      thresholdPx: 6,
      scale: 1,
    })
    expect(off.x + 44).toBe(200)
  })

  it('网格吸附与像素取整', () => {
    const grid = snapRect({ x: 13.4, y: 26.6, width: 20, height: 20 }, [], {
      thresholdPx: 6,
      scale: 1,
      grid: 8,
    })
    expect(grid.x).toBe(16)
    expect(grid.y).toBe(24)
    const pixel = snapRect({ x: 13.4, y: 26.6, width: 20, height: 20 }, [], {
      thresholdPx: 6,
      scale: 1,
      snapToPixel: true,
    })
    expect(pixel.x).toBe(13)
    expect(pixel.y).toBe(27)
  })

  it('等距：夹在两个邻居中间时居中并给出间隙提示', () => {
    const left = { x: 0, y: 0, width: 100, height: 50 }
    const right = { x: 300, y: 0, width: 100, height: 50 }
    const moving = { x: 160, y: 0, width: 80, height: 50 }
    const result = findEqualSpacing(moving, [left, right], 6)
    expect(result).not.toBeNull()
    // 左右间隙各 60 → 位置 160 时左 60 / 右 60，已经居中
    expect(result!.dx).toBe(0)
    expect(result!.hints).toHaveLength(2)
    expect(result!.hints[0].gap).toBe(60)
  })

  it('等距：不居中时产生位移', () => {
    const left = { x: 0, y: 0, width: 100, height: 50 }
    const right = { x: 300, y: 0, width: 100, height: 50 }
    const moving = { x: 140, y: 0, width: 80, height: 50 }
    const result = findEqualSpacing(moving, [left, right], 50)
    expect(result).not.toBeNull()
    // 间隙 40 / 80 → 平均 60 → 右移 20
    expect(result!.dx).toBeCloseTo(20, 6)
  })

  it('无邻居时不返回等距提示', () => {
    expect(findEqualSpacing({ x: 500, y: 500, width: 10, height: 10 }, [target], 6)).toBeNull()
  })
})

describe('geometry · 变换', () => {
  const start = { x: 100, y: 100, width: 200, height: 100 }

  it('拖右下角：左上角固定', () => {
    const rect = resizeRect(start, 'se', { x: 360, y: 260 })
    expect(rect).toEqual({ x: 100, y: 100, width: 260, height: 160 })
  })

  it('拖左上角：右下角固定', () => {
    const rect = resizeRect(start, 'nw', { x: 60, y: 40 })
    expect(rect).toEqual({ x: 60, y: 40, width: 240, height: 160 })
  })

  it('按住 Alt 从中心缩放', () => {
    const rect = resizeRect(start, 'e', { x: 360, y: 150 }, { fromCenter: true })
    expect(rect.x).toBe(40)
    expect(rect.width).toBe(320)
    expect(rect.y).toBe(100)
  })

  it('按住 Shift 保持比例', () => {
    const rect = resizeRect(start, 'se', { x: 400, y: 210 }, { keepRatio: true })
    expect(rect.width / rect.height).toBeCloseTo(2, 6)
  })

  it('反向拖拽不出现负尺寸', () => {
    const rect = resizeRect(start, 'e', { x: 20, y: 150 })
    expect(rect.width).toBeGreaterThanOrEqual(1)
    expect(rect.x).toBeLessThanOrEqual(100)
  })

  it('控制点数量为 8 且带旋转柄', () => {
    const handles = selectionHandles({ x: 0, y: 0, width: 100, height: 50 })
    expect(handles).toHaveLength(8)
    expect(handles.rotate.y).toBeLessThan(0)
  })
})

describe('geometry · 约束', () => {
  it('right 约束跟随右边界', () => {
    const next = applyConstraints(
      { x: 300, y: 0, width: 100, height: 40 },
      { width: 1000, height: 400 },
      { width: 1200, height: 400 },
      { horizontal: 'right', vertical: 'top' },
    )
    expect(next.x).toBe(500)
  })

  it('stretch 约束改宽度', () => {
    const next = applyConstraints(
      { x: 0, y: 0, width: 1000, height: 40 },
      { width: 1000, height: 400 },
      { width: 700, height: 400 },
      { horizontal: 'stretch', vertical: 'top' },
    )
    expect(next.width).toBe(700)
  })
})

describe('geometry · 框选与标尺', () => {
  it('框选按相交判定', () => {
    const items = [
      { id: 'a', rect: { x: 0, y: 0, width: 50, height: 50 } },
      { id: 'b', rect: { x: 100, y: 100, width: 50, height: 50 } },
    ]
    expect(marqueeSelect({ x: 40, y: 40, width: 100, height: 100 }, items)).toEqual(['a', 'b'])
    expect(marqueeSelect({ x: 200, y: 200, width: 10, height: 10 }, items)).toEqual([])
  })

  it('并集包围盒', () => {
    expect(rectUnion([{ x: 10, y: 20, width: 10, height: 10 }, { x: 0, y: 0, width: 5, height: 5 }])).toEqual({
      x: 0,
      y: 0,
      width: 20,
      height: 30,
    })
  })

  it('标尺步长随缩放变化且为 1/2/5×10^n', () => {
    const at100 = rulerTicks(800, 1, 0, 72)
    expect(at100.step).toBe(100)
    const at25 = rulerTicks(800, 0.25, 0, 72)
    expect(at25.step).toBe(500)
    expect(at25.ticks.length).toBeGreaterThan(3)
    expect(at25.ticks.filter((tick) => tick.major).length).toBeGreaterThan(0)
  })
})
