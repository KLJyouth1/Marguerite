// @vitest-environment happy-dom
/**
 * `v-tip` 的行为契约。
 *
 * 锁的是用户会真实撞到的几件事：悬停要等 420ms（不是 0，也不是原生 title 的
 * ~1s）；提前离开绝不弹；键盘 focusin 立刻弹（可访问性）；Escape 立即收起；
 * 空绑定不产出任何可见提示。
 *
 * 挂载沿用仓内范式（createApp + mount + querySelector），不引入 @vue/test-utils
 * —— 项目没装它，加依赖会撞 `--webui` 的 lockfile 自洽闸。
 */

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, defineComponent, h, withDirectives, type App } from 'vue'

import { installTipLayer, TIP_SHOW_DELAY_MS, vTip, type TipBindingValue } from './tip'

let app: App | null = null

function tipNode(): HTMLElement {
  const node = document.querySelector('.app-tip')
  if (!node) throw new Error('tip node was not installed')
  return node as HTMLElement
}

function mountAnchor(
  read: () => TipBindingValue,
  attrs: Record<string, string> = {},
): HTMLButtonElement {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const Root = defineComponent({
    setup() {
      return () =>
        withDirectives(h('button', { type: 'button', id: 'anchor', ...attrs }, 'anchor'), [
          [vTip, read()],
        ])
    },
  })
  app = createApp(Root)
  app.mount(host)
  return host.querySelector('#anchor') as HTMLButtonElement
}

beforeEach(() => {
  vi.useFakeTimers()
  installTipLayer()
})

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
  vi.useRealTimers()
})

describe('tip 指令 — 悬停延迟', () => {
  it('hover 满 420ms 后出现，文本与绑定值一致', () => {
    const anchor = mountAnchor(() => 'Copy link')
    anchor.dispatchEvent(new MouseEvent('mouseenter'))
    vi.advanceTimersByTime(TIP_SHOW_DELAY_MS)
    expect(tipNode().dataset.visible).toBe('true')
    expect(tipNode().textContent).toBe('Copy link')
  })

  it('不足 420ms 就离开的，永远不会出现', () => {
    const anchor = mountAnchor(() => 'Copy link')
    anchor.dispatchEvent(new MouseEvent('mouseenter'))
    vi.advanceTimersByTime(TIP_SHOW_DELAY_MS - 120)
    anchor.dispatchEvent(new MouseEvent('mouseleave'))
    vi.advanceTimersByTime(TIP_SHOW_DELAY_MS * 2)
    expect(tipNode().dataset.visible).toBe('false')
  })
})

describe('tip 指令 — 键盘与收起', () => {
  it('focusin 立即出现，不等 420ms', () => {
    const anchor = mountAnchor(() => 'Copy link')
    anchor.dispatchEvent(new FocusEvent('focusin', { bubbles: true }))
    expect(tipNode().dataset.visible).toBe('true')
    expect(tipNode().textContent).toBe('Copy link')
  })

  it('Escape 立即隐藏', () => {
    const anchor = mountAnchor(() => 'Copy link')
    anchor.dispatchEvent(new FocusEvent('focusin', { bubbles: true }))
    expect(tipNode().dataset.visible).toBe('true')
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    expect(tipNode().dataset.visible).toBe('false')
  })
})

describe('tip 指令 — 空绑定与可访问性', () => {
  it('空字符串不产出提示（悬停再久也不显示）', () => {
    const anchor = mountAnchor(() => '')
    anchor.dispatchEvent(new MouseEvent('mouseenter'))
    vi.advanceTimersByTime(TIP_SHOW_DELAY_MS * 2)
    expect(tipNode().dataset.visible).toBe('false')
    expect(tipNode().textContent).toBe('')
  })

  it('aria-describedby 指向提示节点，且追加而不是覆盖已有值', () => {
    const anchor = mountAnchor(() => 'Copy link', { 'aria-describedby': 'pre-existing' })
    expect(anchor.getAttribute('aria-describedby')).toBe('pre-existing app-tip')
    // 不覆盖已有 aria-label（锚点沿用调用方给的标签）。
    expect(anchor.getAttribute('aria-label')).toBeNull()
  })
})
