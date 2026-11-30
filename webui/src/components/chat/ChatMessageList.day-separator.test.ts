// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from 'vitest'
import { createApp, type App } from 'vue'
import i18n from '@/i18n'
import type { ChatRenderedMessage } from '@/types/chat'
import ChatMessageList from './ChatMessageList.vue'

const apps: App<Element>[] = []

afterEach(() => {
  apps.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
})

function mount(messages: ChatRenderedMessage[]) {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp(ChatMessageList, {
    messages,
    shareMode: false,
    selectedMessageIds: new Set<string>(),
    stripTimePrefix: (value: string) => value,
    renderMarkdown: (value: string) => value,
    fmtTok: (value: number) => String(value),
    toolCallGroups: () => [],
    isToolGroupOpen: () => false,
    isToolItemOpen: () => false,
    toolGroupStatusText: () => '',
    toolStatusText: () => '',
    toolSecondaryText: () => '',
    copyMessage: async () => true,
    downloadAttachment: async () => true,
  })
  app.use(i18n)
  app.mount(host)
  apps.push(app)
  return host
}

const base = { role: 'user', displayRole: 'user', roleLabel: 'user', timeStr: '', showHeader: true } as const

describe('ChatMessageList day separators', () => {
  it('renders one labelled separator before the first row of each local day', () => {
    const host = mount([
      { ...base, id: 'u1', text: 'a' },
      { ...base, id: 'u2', text: 'b' },
      { ...base, id: 'u3', text: 'c', daySeparator: true, dayLabel: '今天' },
    ])
    const separators = host.querySelectorAll('.chat-day-separator')
    expect(separators).toHaveLength(1)
    expect(separators[0]?.getAttribute('role')).toBe('separator')
    expect(separators[0]?.getAttribute('aria-label')).toBe('今天')
    expect(host.querySelector('[data-chat-day]')?.textContent?.trim()).toBe('今天')
    // 分隔线不占消息行的位：三行消息仍是三行
    expect(host.querySelectorAll('.chat-turn-row')).toHaveLength(3)
  })

  it('renders nothing when no row carries a separator', () => {
    const host = mount([{ ...base, id: 'u1', text: 'a' }])
    expect(host.querySelectorAll('.chat-day-separator')).toHaveLength(0)
  })
})
