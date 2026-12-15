// @vitest-environment happy-dom
/**
 * modeShellState.test.ts — 四模式主区「切换不丢状态」状态层的单测（Task 1.3.3）。
 *
 * 覆盖：按模式隔离的输入态工厂、滚动容器发现、视口保存/恢复往返。
 * 这些是纯函数 + DOM 几何，不依赖 ModesView 挂载。
 */
import { describe, expect, it, beforeEach } from 'vitest'
import {
  captureViewport,
  createModeInputStates,
  createModeShellViewports,
  findScrollContainer,
  restoreViewport,
} from './modeShellState'

function scrollableParent(): { parent: HTMLElement; child: HTMLElement } {
  const parent = document.createElement('div')
  parent.style.overflowY = 'auto'
  Object.defineProperty(parent, 'scrollHeight', { value: 900, configurable: true })
  Object.defineProperty(parent, 'clientHeight', { value: 200, configurable: true })
  const child = document.createElement('div')
  parent.appendChild(child)
  document.body.appendChild(parent)
  return { parent, child }
}

beforeEach(() => {
  document.body.innerHTML = ''
})

describe('modeShellState — 按模式隔离的输入态', () => {
  it('四个模式各有自己的草稿与排队队列，互不共享引用', () => {
    const states = createModeInputStates()
    expect(Object.keys(states).sort()).toEqual(['coding', 'home', 'office', 'video'])
    states.video.draft = 'v'
    states.video.queue.push('q')
    expect(states.coding.draft).toBe('')
    expect(states.coding.queue).toEqual([])
    expect(states.office.queue).toEqual([])
    expect(states.home.queue).toEqual([])
  })

  it('视口登记为四个模式各一份，初始为 0', () => {
    const viewports = createModeShellViewports()
    expect(Object.keys(viewports).sort()).toEqual(['coding', 'home', 'office', 'video'])
    expect(viewports.video).toEqual({ top: 0, left: 0, container: null })
    viewports.coding.top = 120
    expect(viewports.video.top).toBe(0)
  })
})

describe('modeShellState — 视口保存/恢复', () => {
  it('找到真正在滚的祖先容器', () => {
    const { parent, child } = scrollableParent()
    expect(findScrollContainer(child)).toBe(parent)
  })

  it('没有可滚祖先时退回文档滚动元素，而不是 null 之外乱猜', () => {
    const orphan = document.createElement('div')
    document.body.appendChild(orphan)
    expect(findScrollContainer(orphan)).toBe(document.scrollingElement)
  })

  it('切换离开前记下位置、回来后写回同一个容器（往返读数）', () => {
    const { parent, child } = scrollableParent()
    const viewports = createModeShellViewports()

    parent.scrollTop = 240
    parent.scrollLeft = 12
    captureViewport(child, viewports.video)
    expect(viewports.video.top).toBe(240)
    expect(viewports.video.left).toBe(12)
    expect(viewports.video.container).toBe(parent)

    // 别的模式把容器滚到别处（模拟切走后的滚动）
    parent.scrollTop = 0
    parent.scrollLeft = 0
    restoreViewport(child, viewports.video)
    expect(parent.scrollTop).toBe(240)
    expect(parent.scrollLeft).toBe(12)
  })

  it('两个模式各记各的：恢复 video 不动 coding 的记录', () => {
    const { parent, child } = scrollableParent()
    const viewports = createModeShellViewports()
    parent.scrollTop = 100
    captureViewport(child, viewports.video)
    parent.scrollTop = 300
    captureViewport(child, viewports.coding)
    expect(viewports.video.top).toBe(100)
    expect(viewports.coding.top).toBe(300)
    restoreViewport(child, viewports.video)
    expect(parent.scrollTop).toBe(100)
  })
})
