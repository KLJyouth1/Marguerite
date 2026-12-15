// @vitest-environment happy-dom

import { createApp, nextTick } from 'vue'
import { afterEach, describe, expect, it, vi } from 'vitest'
import i18n from '@/i18n'
import type { ChatRenderedMessage } from '@/types/chat'
import SubagentGroupCard from './SubagentGroupCard.vue'

const mounted: Array<ReturnType<typeof createApp>> = []

afterEach(() => {
  mounted.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
  vi.restoreAllMocks()
})

function subagent(payload: Record<string, unknown>, ts = '2026-10-26T10:00:00Z'): ChatRenderedMessage {
  return { text: JSON.stringify(payload), displayRole: 'subagent', ts } as ChatRenderedMessage
}

function mount(members: ChatRenderedMessage[]): HTMLElement {
  i18n.global.locale.value = 'en'
  const root = document.createElement('div')
  document.body.appendChild(root)
  const app = createApp(SubagentGroupCard, { members, onFocus: vi.fn() })
  app.use(i18n)
  app.mount(root)
  mounted.push(app)
  return root
}

function toggle(root: HTMLElement): HTMLButtonElement {
  return root.querySelector<HTMLButtonElement>('[data-testid="subagent-group-toggle"]')!
}

describe('SubagentGroupCard 聚合与披露', () => {
  it('按 child_session_key 去重取最后一次，位置按首次出现保持稳定', async () => {
    const root = mount([
      subagent({ child_session_key: 'child-a', status: 'running', result: { text: 'a working' } }),
      subagent({ child_session_key: 'child-b', status: 'completed', result: { text: 'b done' } }),
      subagent({ child_session_key: 'child-a', status: 'completed', result: { text: 'a done' } }),
    ])
    await nextTick()

    expect(toggle(root).textContent).toContain('Sub-agents ×2')
    const cards = root.querySelectorAll('.agent-card')
    expect(cards).toHaveLength(2)
    // 第一张卡仍是 child-a（位置不因新回报跳位），内容取最后一次回报。
    expect(cards[0].textContent).toContain('a done')
    expect(cards[0].textContent).not.toContain('a working')
    expect(cards[1].textContent).toContain('b done')
  })

  it('组头计数按真实状态分桶，且与展开后的成员数自洽', async () => {
    const root = mount([
      subagent({ child_session_key: 'a', status: 'completed' }),
      subagent({ child_session_key: 'b', status: 'failed' }),
      subagent({ child_session_key: 'c', status: 'running' }),
      subagent({ child_session_key: 'd', status: 'completed' }),
    ])
    await nextTick()

    const head = toggle(root).textContent ?? ''
    expect(head).toContain('Sub-agents ×4')
    expect(head).toContain('2 done')
    expect(head).toContain('1 failed')
    expect(head).toContain('1 running')
    expect(root.querySelectorAll('.agent-card')).toHaveLength(4)
  })

  it('默认收起成一行组头，展开后才列出成员卡', async () => {
    const root = mount([
      subagent({ child_session_key: 'a', status: 'completed' }),
      subagent({ child_session_key: 'b', status: 'completed' }),
    ])
    await nextTick()

    const body = root.querySelector<HTMLElement>('.subagent-group__body')!
    expect(body.style.display).toBe('none')
    expect(toggle(root).getAttribute('aria-expanded')).toBe('false')

    toggle(root).click()
    await nextTick()
    expect(body.style.display).not.toBe('none')
    expect(toggle(root).getAttribute('aria-expanded')).toBe('true')
  })

  it('L1 上限 5 行：超出在块内展开并写明被收起的条数', async () => {
    const members = Array.from({ length: 7 }, (_, index) => subagent({
      child_session_key: `child-${index}`,
      status: 'completed',
    }))
    const root = mount(members)
    await nextTick()
    toggle(root).click()
    await nextTick()

    expect(root.querySelectorAll('.agent-card')).toHaveLength(5)
    const more = root.querySelector<HTMLButtonElement>('[data-testid="subagent-group-more"]')!
    expect(more.getAttribute('data-hidden')).toBe('2')
    expect(more.textContent).toContain('Show 2 more')

    more.click()
    await nextTick()
    expect(root.querySelectorAll('.agent-card')).toHaveLength(7)
    expect(more.textContent).toContain('Show fewer')
  })

  it('没有会话键的回报不被合并（否则会静默吃掉真实回报）', async () => {
    const root = mount([
      subagent({ status: 'completed', result: { text: 'no key one' } }),
      subagent({ status: 'failed', result: { text: 'no key two' } }),
    ])
    await nextTick()

    expect(toggle(root).textContent).toContain('Sub-agents ×2')
    expect(root.querySelectorAll('.agent-card')).toHaveLength(2)
  })

  it('去重后只剩一条时退化成单卡，不出现组头', async () => {
    const root = mount([
      subagent({ child_session_key: 'child-a', status: 'running' }),
      subagent({ child_session_key: 'child-a', status: 'completed', result: { text: 'a done' } }),
    ])
    await nextTick()

    expect(root.querySelector('[data-testid="subagent-group"]')).toBeNull()
    expect(root.querySelectorAll('.agent-card')).toHaveLength(1)
    expect(root.querySelector('.agent-card')?.textContent).toContain('a done')
  })

  it('成员卡仍然能打开右栏子智能体页（同一件事只有一个入口）', async () => {
    i18n.global.locale.value = 'en'
    const onFocus = vi.fn()
    const root = document.createElement('div')
    document.body.appendChild(root)
    const app = createApp(SubagentGroupCard, {
      members: [
        subagent({ child_session_key: 'child-a', status: 'completed' }),
        subagent({ child_session_key: 'child-b', status: 'completed' }),
      ],
      onFocus,
    })
    app.use(i18n)
    app.mount(root)
    mounted.push(app)
    await nextTick()

    root.querySelector<HTMLElement>('.agent-card')!.click()
    expect(onFocus).toHaveBeenCalledWith({ key: 'child-a' })
  })
})
