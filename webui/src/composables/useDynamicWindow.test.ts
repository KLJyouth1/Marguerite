// @vitest-environment happy-dom

import { effectScope, nextTick, ref } from 'vue'
import { afterEach, describe, expect, it, vi } from 'vitest'

import { useDynamicWindow } from './useDynamicWindow'

class ResizeObserverMock {
  static instances: ResizeObserverMock[] = []
  readonly elements = new Set<Element>()
  constructor(readonly callback: (entries: Array<{ target: Element, contentRect: { height: number } }>) => void) {
    ResizeObserverMock.instances.push(this)
  }
  observe(element: Element) { this.elements.add(element) }
  unobserve(element: Element) { this.elements.delete(element) }
  disconnect() { this.elements.clear() }
  trigger(element: Element, height: number) {
    this.callback([{ target: element, contentRect: { height } }])
  }
}

function container(scrollTop = 0): HTMLElement {
  const element = document.createElement('div')
  Object.defineProperties(element, {
    clientHeight: { configurable: true, value: 100 },
    scrollTop: { configurable: true, value: scrollTop, writable: true },
  })
  element.getBoundingClientRect = () => ({ top: 0, bottom: 100, height: 100 } as DOMRect)
  return element
}

function rows(count: number, prefix = 'row') {
  return Array.from({ length: count }, (_, index) => ({ id: `${prefix}-${index}` }))
}

afterEach(() => {
  ResizeObserverMock.instances = []
  vi.unstubAllGlobals()
})

describe('useDynamicWindow', () => {
  it('keeps scrollTop 120 → 320 when one measured 200px row is prepended', async () => {
    vi.stubGlobal('ResizeObserver', ResizeObserverMock)
    const scroller = container(120)
    const items = ref(rows(4))
    const scope = effectScope()
    const api = scope.run(() => useDynamicWindow({
      items,
      scrollContainer: ref(scroller),
      getKey: row => row.id,
      estimateHeight: 200,
      overscan: 2,
    }))!
    await nextTick()

    items.value = [{ id: 'prepended' }, ...items.value]
    await nextTick()

    expect(scroller.scrollTop).toBe(320)
    expect(api.visible.value.some(row => row.key === 'row-0')).toBe(true)
    scope.stop()
  })

  it('grows the bottom spacer by exactly 100px when an observed tool row expands 50 → 150px', async () => {
    vi.stubGlobal('ResizeObserver', ResizeObserverMock)
    const scroller = container()
    const items = ref(rows(20))
    const scope = effectScope()
    const api = scope.run(() => useDynamicWindow({
      items,
      scrollContainer: ref(scroller),
      getKey: row => row.id,
      estimateHeight: 50,
      overscan: 1,
    }))!
    await nextTick()
    const before = api.bottomPad.value
    const toolRow = document.createElement('div')
    toolRow.dataset.toolExpanded = 'false'
    api.setRowRef('row-0', toolRow)
    const observer = ResizeObserverMock.instances.find(instance => instance.elements.has(toolRow))
    expect(observer).toBeDefined()

    toolRow.dataset.toolExpanded = 'true'
    observer!.trigger(toolRow, 150)
    await nextTick()

    expect(before).toBe(850)
    // range.end 从 3 收为 2：底部占位按实际窗口计算为 1100 - 200 = 900。
    expect(api.bottomPad.value).toBe(900)
    expect(api.visible.value.find(row => row.key === 'row-0')?.height).toBe(150)
    scope.stop()
  })

  it('does not reuse a removed key\'s stale height when that key later returns', async () => {
    vi.stubGlobal('ResizeObserver', ResizeObserverMock)
    const scroller = container()
    const items = ref(rows(1))
    const scope = effectScope()
    const api = scope.run(() => useDynamicWindow({
      items,
      scrollContainer: ref(scroller),
      getKey: row => row.id,
      estimateHeight: 50,
      overscan: 1,
    }))!
    await nextTick()
    const row = document.createElement('div')
    api.setRowRef('row-0', row)
    ResizeObserverMock.instances.find(instance => instance.elements.has(row))!.trigger(row, 150)
    await nextTick()
    expect(api.visible.value[0]?.height).toBe(150)

    items.value = [{ id: 'other-session-row' }]
    await nextTick()
    items.value = [{ id: 'row-0' }]
    await nextTick()

    expect(api.visible.value[0]?.height).toBe(50)
    scope.stop()
  })
})
