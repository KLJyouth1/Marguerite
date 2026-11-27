// @vitest-environment happy-dom
// 第 7 条：流被截断时，用户必须在条内看到「这段回答可能没说完」；
// 正常完成时不得出现该提示（避免把完整回答误标成残缺）。
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, h, nextTick, type App } from 'vue'
import { createPinia } from 'pinia'
import i18n from '@/i18n'
import type { ChatRenderedMessage } from '@/types/chat'
import AssistantMessage from './AssistantMessage.vue'

const rpc = vi.hoisted(() => ({
  isConnected: true,
  supportsMethod: vi.fn(() => true),
  call: vi.fn(async () => ({ ok: true })),
  waitForConnection: vi.fn(async () => true),
  on: vi.fn(() => () => {}),
}))

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => rpc,
}))

const apps: App<Element>[] = []

function message(truncated?: boolean): ChatRenderedMessage {
  return {
    id: 'assistant-truncated',
    messageId: 'assistant-truncated',
    turnKey: 'turn:truncated',
    role: 'assistant',
    displayRole: 'assistant',
    roleLabel: 'Assistant',
    text: 'The answer is forty-',
    timeStr: '',
    ts: '2026-11-10T09:00:00Z',
    showHeader: false,
    timelineItems: [],
    parts: [],
    statusHistory: [],
    toolCalls: [],
    artifacts: [],
    truncated,
  }
}

function mountAssistant(truncated?: boolean): HTMLElement {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp({
    render: () => h(AssistantMessage, {
      message: message(truncated),
      index: 0,
      sessionKey: 'session-a',
      shareMode: false,
      shareSelected: false,
      shareMessageId: 'assistant-truncated',
      showTurnOutcome: false,
      turnStartedAt: '2026-11-10T09:00:00Z',
      renderMarkdown: (text: string) => `<p>${text}</p>`,
      fmtTok: (value: number) => String(value),
      toolCallGroups: () => [],
      isToolGroupOpen: () => false,
      isToolItemOpen: () => false,
      toolGroupStatusText: () => '',
      toolStatusText: () => '',
      toolSecondaryText: () => '',
      copyMessage: async () => true,
    }),
  })
  app.use(i18n)
  app.use(createPinia())
  app.mount(host)
  apps.push(app)
  return host
}

beforeEach(() => {
  i18n.global.locale.value = 'en'
})

afterEach(() => {
  apps.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
})

describe('流截断条内提示', () => {
  it('truncated=true 时必须显示本地化的「可能没说完」提示', async () => {
    const host = mountAssistant(true)
    await nextTick()
    const note = host.querySelector('[data-testid="msg-truncated-note"]')
    expect(note, '截断消息必须渲染条内提示').not.toBeNull()
    expect(note?.textContent?.trim()).toBe(
      i18n.global.t('chat.streamTruncated.notice'),
    )
    // 键必须真的命中本地化文案，不能把键名漏给用户
    expect(note?.textContent ?? '').not.toContain('chat.streamTruncated')
  })

  it('正常完成时不得出现截断提示', async () => {
    const host = mountAssistant(false)
    await nextTick()
    expect(host.querySelector('[data-testid="msg-truncated-note"]')).toBeNull()
  })
})
