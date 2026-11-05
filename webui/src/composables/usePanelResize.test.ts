// @vitest-environment happy-dom
// 右侧检查器宽度控制器（M1 收敛）：clamp 300–420、默认 340、键盘 ±24、拖拽落盘。
//
// 这些用例守住三件事：
//   1. 宽度永远落在 [300px, 420px]，脏数据不炸；
//   2. 用户拖过的宽度要跨会话记住（`marguerite.layout.rightPanelWidth`）；
//   3. 分隔线键盘 ←/→ 每次正好 ±24px，且松手/按键才落盘。
import { beforeEach, describe, expect, it } from 'vitest'

import {
  RIGHT_PANEL_DEFAULT_WIDTH,
  RIGHT_PANEL_KEYBOARD_STEP,
  RIGHT_PANEL_MAX_WIDTH,
  RIGHT_PANEL_MIN_WIDTH,
  RIGHT_PANEL_WIDTH_KEY,
  clampRightPanelWidth,
  parseRightPanelWidth,
  persistRightPanelWidth,
  readRightPanelWidth,
  rightPanelMaxWidth,
  usePanelResize,
  widthAfterKey,
} from './usePanelResize'

beforeEach(() => {
  localStorage.clear()
})

describe('usePanelResize · 纯逻辑', () => {
  it('把宽度收敛到 300–420，默认 340', () => {
    expect(RIGHT_PANEL_MIN_WIDTH).toBe(300)
    expect(RIGHT_PANEL_MAX_WIDTH).toBe(420)
    expect(RIGHT_PANEL_DEFAULT_WIDTH).toBe(340)
    expect(clampRightPanelWidth(120)).toBe(300)
    expect(clampRightPanelWidth(2000)).toBe(420)
    expect(clampRightPanelWidth(340)).toBe(340)
    expect(rightPanelMaxWidth()).toBe(420)
  })

  it('缺省 / 脏数据回落到默认宽度，不产生 NaN', () => {
    expect(clampRightPanelWidth(Number.NaN)).toBe(340)
    expect(parseRightPanelWidth(null)).toBe(340)
    expect(parseRightPanelWidth('')).toBe(340)
    expect(parseRightPanelWidth('not-a-number')).toBe(340)
    expect(parseRightPanelWidth('120')).toBe(300)
    expect(parseRightPanelWidth('9999')).toBe(420)
  })

  it('键盘 ←/→ 每次 ±24px，其它按键不接管', () => {
    expect(RIGHT_PANEL_KEYBOARD_STEP).toBe(24)
    expect(widthAfterKey(340, 'ArrowLeft')).toBe(364)
    expect(widthAfterKey(340, 'ArrowRight')).toBe(316)
    expect(widthAfterKey(RIGHT_PANEL_MIN_WIDTH, 'ArrowRight')).toBe(300)
    expect(widthAfterKey(RIGHT_PANEL_MAX_WIDTH, 'ArrowLeft')).toBe(420)
    expect(widthAfterKey(340, 'Enter')).toBeNull()
  })

  it('持久化键固定为 marguerite.layout.rightPanelWidth', () => {
    expect(RIGHT_PANEL_WIDTH_KEY).toBe('marguerite.layout.rightPanelWidth')
    persistRightPanelWidth(420)
    expect(localStorage.getItem(RIGHT_PANEL_WIDTH_KEY)).toBe('420')
    expect(readRightPanelWidth()).toBe(420)
    // 读回时同样要 clamp（旧版本可能写过大值）
    localStorage.setItem(RIGHT_PANEL_WIDTH_KEY, '5000')
    expect(readRightPanelWidth()).toBe(420)
    localStorage.setItem(RIGHT_PANEL_WIDTH_KEY, '280')
    expect(readRightPanelWidth()).toBe(300)
  })
})

describe('usePanelResize · 交互', () => {
  it('拖拽分隔线时实时改宽，松手才落盘', () => {
    const { width, resizing, startResize } = usePanelResize()
    width.value = 320

    startResize({ button: 0, clientX: 800, preventDefault: () => {} } as unknown as PointerEvent)
    expect(resizing.value).toBe(true)

    window.dispatchEvent(new MouseEvent('pointermove', { clientX: 700 }))
    expect(width.value).toBe(420)
    // 拖动过程中不写盘
    expect(localStorage.getItem(RIGHT_PANEL_WIDTH_KEY)).toBeNull()

    window.dispatchEvent(new MouseEvent('pointerup', { clientX: 700 }))
    expect(resizing.value).toBe(false)
    expect(localStorage.getItem(RIGHT_PANEL_WIDTH_KEY)).toBe('420')
  })

  it('拖拽同样受 clamp 约束（拖到视口外不会越界）', () => {
    const { width, startResize } = usePanelResize()
    width.value = 400
    startResize({ button: 0, clientX: 800, preventDefault: () => {} } as unknown as PointerEvent)
    window.dispatchEvent(new MouseEvent('pointermove', { clientX: -5000 }))
    expect(width.value).toBe(420)
    window.dispatchEvent(new MouseEvent('pointerup', { clientX: -5000 }))
  })

  it('键盘微调同步落盘', () => {
    const { width, onResizeKeydown } = usePanelResize()
    width.value = 340
    const ev = { key: 'ArrowLeft', preventDefault: () => {} } as unknown as KeyboardEvent
    onResizeKeydown(ev)
    expect(width.value).toBe(364)
    expect(localStorage.getItem(RIGHT_PANEL_WIDTH_KEY)).toBe('364')
  })

  it('右键不进入拖拽', () => {
    const { width, resizing, startResize } = usePanelResize()
    width.value = 340
    startResize({ button: 2, clientX: 800, preventDefault: () => {} } as unknown as PointerEvent)
    expect(resizing.value).toBe(false)
    window.dispatchEvent(new MouseEvent('pointermove', { clientX: 100 }))
    expect(width.value).toBe(340)
  })
})
