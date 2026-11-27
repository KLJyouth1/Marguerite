import { describe, expect, it } from 'vitest'

import { anchorOf, layerOrigin, resolveCursor } from './presence'
import { emptyLayer, type MaterializedLayer } from './types'

function layer(id: string, overrides: Record<string, unknown> = {}): MaterializedLayer {
  return {
    ...emptyLayer({ id, parent: 'artboard:main', order: 'i', ...overrides }),
    text: '',
    textIds: [],
    depth: 0,
    childIds: [],
  }
}

function table(rows: MaterializedLayer[]): Map<string, MaterializedLayer> {
  return new Map(rows.map((row) => [row.id, row]))
}

describe('presence · 光标锚定', () => {
  it('锚是相对图层绝对原点的偏移（含父级偏移）', () => {
    const group = layer('G1', { x: 100, y: 50, kind: 'group' })
    const child = layer('L1', { parent: 'G1', x: 20, y: 10 })
    const layers = table([group, child])
    expect(layerOrigin(child, layers)).toEqual({ x: 120, y: 60 })
    expect(anchorOf({ x: 150, y: 75 }, child, layers)).toEqual({ lid: 'L1', dx: 30, dy: 15 })
  })

  it('图层被移动后，锚解算出的光标跟着图层走', () => {
    const before = layer('L1', { x: 100, y: 100 })
    const anchor = anchorOf({ x: 130, y: 140 }, before, table([before]))
    expect(resolveCursor(null, anchor, table([before]))).toEqual({ x: 130, y: 140 })

    const moved = layer('L1', { x: 300, y: 260 })
    expect(resolveCursor(null, anchor, table([moved]))).toEqual({ x: 330, y: 300 })
  })

  it('父级（编组）被移动时，子图层的锚也跟随', () => {
    const child = layer('L1', { parent: 'G1', x: 10, y: 10 })
    const anchor = anchorOf({ x: 30, y: 30 }, child, table([child]))
    const group = layer('G1', { x: 200, y: 120, kind: 'group' })
    const childInside = layer('L1', { parent: 'G1', x: 10, y: 10 })
    expect(resolveCursor(null, anchor, table([group, childInside]))).toEqual({ x: 230, y: 150 })
  })

  it('锚定的图层被删掉：退回上报时的世界坐标，不丢光标', () => {
    const anchor = { lid: 'gone', dx: 10, dy: 10 }
    expect(resolveCursor({ x: 42, y: 84 }, anchor, table([]))).toEqual({ x: 42, y: 84 })
  })

  it('旧客户端没有锚（或指针在空白处）：直接用世界坐标', () => {
    const layers = table([layer('L1')])
    expect(resolveCursor({ x: 7, y: 8 }, null, layers)).toEqual({ x: 7, y: 8 })
    expect(resolveCursor({ x: 7, y: 8 }, undefined, layers)).toEqual({ x: 7, y: 8 })
    expect(resolveCursor(null, null, layers)).toBeNull()
  })

  it('锚偏移保留两位小数，避免 presence JSON 膨胀', () => {
    const l1 = layer('L1', { x: 0, y: 0 })
    expect(anchorOf({ x: 10.123456, y: 2.987654 }, l1, table([l1]))).toEqual({
      lid: 'L1',
      dx: 10.12,
      dy: 2.99,
    })
  })
})
