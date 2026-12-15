// @vitest-environment happy-dom

import { createApp, nextTick } from 'vue'
import { afterEach, describe, expect, it, vi } from 'vitest'
import i18n from '@/i18n'
import type { ChatRenderedMessage } from '@/types/chat'
import SubagentCard from './SubagentCard.vue'

const mounted: Array<ReturnType<typeof createApp>> = []

afterEach(() => {
  mounted.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
  vi.restoreAllMocks()
})

function mount(onFocus = vi.fn()) {
  i18n.global.locale.value = 'en'
  const message = {
    text: JSON.stringify({
      child_session_key: 'agent:main:subagent:abcd1234',
      status: 'completed',
      result: { text: 'finished' },
    }),
    displayRole: 'subagent',
    ts: '2026-10-26T10:00:00Z',
  } as ChatRenderedMessage
  const root = document.createElement('div')
  document.body.appendChild(root)
  const app = createApp(SubagentCard, { message, onFocus })
  app.use(i18n)
  app.mount(root)
  mounted.push(app)
  return { root, onFocus }
}

describe('SubagentCard focus affordance', () => {
  it('emits the child session key when the card is clicked', async () => {
    const { root, onFocus } = mount()
    await nextTick()
    root.querySelector<HTMLElement>('.agent-card')!.click()
    expect(onFocus).toHaveBeenCalledWith({ key: 'agent:main:subagent:abcd1234' })
  })

  it('exposes an explicit button for keyboard and screen-reader users', async () => {
    const { root, onFocus } = mount()
    await nextTick()
    const button = root.querySelector<HTMLButtonElement>('.agent-card__focus')
    expect(button?.getAttribute('aria-label')).toContain('Subagents')
    button!.click()
    expect(onFocus).toHaveBeenCalledTimes(1)
    // JSON 折叠属于卡片内部交互，不应顺带打开右栏（点击冒泡被阻止）。
    root.querySelector<HTMLElement>('details summary')!.click()
    expect(onFocus).toHaveBeenCalledTimes(1)
  })
})

/**
 * 耗时 / blocked_on 的**降级渲染**：后端 D4 字段还没落地，前端不许拿
 * 「消息时间戳」「本地计时」替代成看起来像后端回执的数字 —— 缺就是「—」，
 * 字段到位后自动显示。这是防谎报在 UI 上的同一条规矩。
 */
describe('SubagentCard 后端字段降级', () => {
  function mountWith(payload: Record<string, unknown>) {
    i18n.global.locale.value = 'en'
    const message = {
      text: JSON.stringify(payload),
      displayRole: 'subagent',
      ts: '2026-10-26T10:00:00Z',
    } as ChatRenderedMessage
    const root = document.createElement('div')
    document.body.appendChild(root)
    const app = createApp(SubagentCard, { message, onFocus: vi.fn() })
    app.use(i18n)
    app.mount(root)
    mounted.push(app)
    return root
  }

  it('字段缺失时两条都显示「—」，不编造耗时与阻塞原因', () => {
    const root = mountWith({
      child_session_key: 'agent:main:subagent:missing',
      status: 'completed',
      result: { text: 'finished' },
    })
    const facts = root.querySelectorAll('[data-fact]')
    expect(Array.from(facts).map(f => f.getAttribute('data-fact'))).toEqual(['elapsed', 'blocked'])
    for (const fact of Array.from(facts)) {
      expect(fact.textContent).toContain('—')
      expect(fact.getAttribute('data-empty')).toBe('true')
    }
  })

  it('字段到位后自动显示：45.0s 与查表后的阻塞原因', () => {
    const root = mountWith({
      child_session_key: 'agent:main:subagent:filled',
      status: 'running',
      elapsed_ms: 45_000,
      // 夹具跟着线上形状走：契约 §3.1 已裁决 blocked_on 是结构体 `{code, params}`。
      blocked_on: { code: 'await_approval', params: { action: 'write_file' } },
    })
    const elapsed = root.querySelector('[data-fact="elapsed"]')!
    const blocked = root.querySelector('[data-fact="blocked"]')!
    expect(elapsed.textContent).toContain('45.0s')
    expect(elapsed.getAttribute('data-empty')).toBe('false')
    expect(blocked.textContent).toContain(i18n.global.t('chat.orchestration.blocked.awaitApproval', { action: 'write_file' }))
    expect(blocked.getAttribute('data-empty')).toBe('false')
  })

  it('未知识别码在第二个表面同样降级到 unknown 并保留原码（两个表面一种说法）', () => {
    const root = mountWith({
      child_session_key: 'agent:main:subagent:unknown-code',
      status: 'running',
      blocked_on: { code: 'future_code', params: {} },
    })
    const blocked = root.querySelector('[data-fact="blocked"]')!
    expect(blocked.textContent).toContain(i18n.global.t('chat.orchestration.blocked.unknown'))
    expect(blocked.textContent).toContain('future_code')
    expect(blocked.textContent!.trim()).not.toBe('—')
  })
})

/**
 * 设计稿 §4.5：子智能体回报是过程、不是答案 —— 默认只占一行（状态 + 转述标注 +
 * 耗时），结论与事实行要展开才给。展开按钮自己吃掉点击，不能顺带打开右栏。
 */
describe('SubagentCard 默认收起成一行', () => {
  it('默认只露头行，点展开按钮才显示正文与事实行', async () => {
    const { root } = mount()
    await nextTick()
    const body = root.querySelector<HTMLElement>('.agent-card__body')!
    const toggle = root.querySelector<HTMLButtonElement>('[data-testid="subagent-toggle"]')!
    expect(body.style.display).toBe('none')
    expect(toggle.getAttribute('aria-expanded')).toBe('false')

    toggle.click()
    await nextTick()
    expect(body.style.display).not.toBe('none')
    expect(toggle.getAttribute('aria-expanded')).toBe('true')
  })

  it('展开按钮不触发「在右栏打开」（点击冒泡被阻止）', async () => {
    const { root, onFocus } = mount()
    await nextTick()
    root.querySelector<HTMLButtonElement>('[data-testid="subagent-toggle"]')!.click()
    await nextTick()
    expect(onFocus).not.toHaveBeenCalled()
  })
})
