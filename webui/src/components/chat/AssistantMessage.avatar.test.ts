// @vitest-environment happy-dom
// 消息头像位（瓣光 P0）：已落定的 assistant 回合在消息信息列左侧挂一个
// `motion="still"` 的状态头像，颜色按**真实的 turn 结果**着色，不猜。
import { createApp, h, nextTick, type App } from 'vue'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import i18n from '@/i18n'
import type { ChatRenderedMessage } from '@/types/chat'
import AssistantMessage from './AssistantMessage.vue'

const apps: App[] = []

beforeEach(() => {
  i18n.global.locale.value = 'en'
  document.body.innerHTML = ''
})

afterEach(() => {
  apps.splice(0).forEach((app) => app.unmount())
  document.body.innerHTML = ''
  vi.restoreAllMocks()
})

function mount(message: Partial<ChatRenderedMessage>) {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp({
    render: () =>
      h(AssistantMessage, {
        message: {
          role: 'assistant',
          displayRole: 'assistant',
          roleLabel: 'Assistant',
          text: 'answer',
          timeStr: '',
          showHeader: false,
          parts: [{ type: 'text', key: 'answer', html: '<p>answer</p>', rawText: 'answer' }],
          ...message,
        } as ChatRenderedMessage,
        index: 0,
        sessionKey: 'session-a',
        shareMode: false,
        shareSelected: false,
        shareMessageId: 'assistant-1',
        renderMarkdown: (value: string) => `<p>${value}</p>`,
        fmtTok: (value: number) => String(value),
        toolCallGroups: () => [],
        isToolGroupOpen: () => false,
        isToolItemOpen: () => false,
        toolGroupStatusText: () => '',
        toolStatusText: () => '',
        toolSecondaryText: () => '',
        copyMessage: async () => true,
        onShowFullMessage: vi.fn(),
      }),
  })
  apps.push(app)
  app.use(i18n)
  app.mount(el)
  return el
}

describe('AssistantMessage avatar slot', () => {
  it('renders a still avatar for a settled assistant turn (no video decode)', async () => {
    const el = mount({})
    await nextTick()

    const avatar = el.querySelector('.msg-ai-avatar')!
    expect(avatar).toBeTruthy()
    expect(avatar.getAttribute('data-avatar-motion')).toBe('still')
    // 静帧不等于没有状态：落到「已完成」。
    expect(avatar.getAttribute('data-avatar-state')).toBe('done')
    // 消息列表里绝不挂 video：解码预算只留给外壳那一处宿主。
    expect(el.querySelectorAll('video')).toHaveLength(0)
  })

  it('turns red for a failed turn and grey for a user stop', async () => {
    const failed = mount({ turnOutcome: { turnId: 't1', status: 'failed' } })
    await nextTick()
    expect(failed.querySelector('.msg-ai-avatar')!.getAttribute('data-avatar-state')).toBe('error')

    const stopped = mount({ turnOutcome: { turnId: 't2', status: 'cancelled', kind: 'user_stopped' } })
    await nextTick()
    expect(stopped.querySelector('.msg-ai-avatar')!.getAttribute('data-avatar-state')).toBe('idle')
  })

  it('does not decorate router strips, which are not answer turns', async () => {
    const el = mount({ displayRole: 'router', role: 'router' })
    await nextTick()
    expect(el.querySelector('.msg-ai-avatar')).toBeNull()
  })
})
