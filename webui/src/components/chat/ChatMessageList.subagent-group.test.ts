// @vitest-environment happy-dom

import { createApp, defineComponent, h, nextTick, ref } from 'vue'
import { afterEach, describe, expect, it, vi } from 'vitest'

import ChatMessageList from './ChatMessageList.vue'
import i18n from '@/i18n'
import type { ChatRenderedMessage } from '@/types/chat'

// 只替掉重组件：SystemMessage 必须是真的，否则测不到「连续回报合成一组」。
vi.mock('./UserMessage.vue', () => ({
  default: { props: ['message'], template: '<article class="msg-user">{{ message.text }}</article>' },
}))
vi.mock('./AssistantMessage.vue', () => ({
  default: { props: ['message'], template: '<article class="msg-ai">{{ message.text }}</article>' },
}))
vi.mock('./CompactionEvent.vue', () => ({ default: { template: '<article />' } }))

class ResizeObserverMock {
  readonly elements = new Set<Element>()
  constructor(readonly callback: () => void) {}
  observe(element: Element) { this.elements.add(element) }
  unobserve(element: Element) { this.elements.delete(element) }
  disconnect() { this.elements.clear() }
}

afterEach(() => {
  document.body.innerHTML = ''
  vi.unstubAllGlobals()
})

function subagent(key: string, status = 'completed'): ChatRenderedMessage {
  return {
    id: `sub-${key}`,
    messageId: `sub-${key}`,
    displayRole: 'subagent',
    text: JSON.stringify({ child_session_key: key, status, result: { text: `${key} done` } }),
    parts: [],
    showHeader: true,
  } as unknown as ChatRenderedMessage
}

function plain(index: number): ChatRenderedMessage {
  return {
    id: `plain-${index}`,
    messageId: `plain-${index}`,
    displayRole: index % 2 === 0 ? 'user' : 'assistant',
    text: `message ${index}`,
    parts: [],
    showHeader: true,
  } as unknown as ChatRenderedMessage
}

function baseProps(messages: ChatRenderedMessage[]) {
  return {
    messages,
    shareMode: false,
    selectedMessageIds: new Set<string>(),
    stripTimePrefix: (text: string) => text,
    renderMarkdown: (text: string) => text,
    fmtTok: String,
    toolCallGroups: () => [],
    isToolGroupOpen: () => false,
    isToolItemOpen: () => false,
    toolGroupStatusText: () => '',
    toolStatusText: () => '',
    toolSecondaryText: () => '',
    copyMessage: async () => true,
    downloadAttachment: async () => true,
  } as never
}

async function mountList(messages: ChatRenderedMessage[]): Promise<HTMLElement> {
  i18n.global.locale.value = 'en'
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp(ChatMessageList, baseProps(messages))
  app.config.warnHandler = () => {}
  app.use(i18n)
  app.mount(host)
  await nextTick()
  return host
}

describe('ChatMessageList 连续子智能体回报成组', () => {
  it('连续三条回报只占一行，组卡渲染在锚点行', async () => {
    const host = await mountList([plain(0), subagent('a'), subagent('b'), subagent('c'), plain(1)])
    const rows = host.querySelectorAll('[data-chat-turn-row]')
    expect(rows).toHaveLength(3)
    expect(host.querySelectorAll('[data-testid="subagent-group"]')).toHaveLength(1)
    expect(host.querySelectorAll('.agent-card')).toHaveLength(3)
  })

  it('被其它消息隔开的回报不合并，各自仍是一行单卡', async () => {
    const host = await mountList([subagent('a'), plain(0), subagent('b')])
    expect(host.querySelectorAll('[data-chat-turn-row]')).toHaveLength(3)
    expect(host.querySelector('[data-testid="subagent-group"]')).toBeNull()
    expect(host.querySelectorAll('.agent-card')).toHaveLength(2)
  })

  it('单条回报不造组头', async () => {
    const host = await mountList([subagent('a')])
    expect(host.querySelectorAll('[data-chat-turn-row]')).toHaveLength(1)
    expect(host.querySelector('[data-testid="subagent-group"]')).toBeNull()
    expect(host.querySelectorAll('.agent-card')).toHaveLength(1)
  })

  it('虚拟窗口下跳转组内成员，定位到组卡所在行而不是消息下标', async () => {
    vi.stubGlobal('ResizeObserver', ResizeObserverMock)
    const scrollContainer = document.createElement('div')
    Object.defineProperties(scrollContainer, {
      clientHeight: { configurable: true, value: 200 },
      scrollTop: { configurable: true, value: 0, writable: true },
    })
    scrollContainer.getBoundingClientRect = () => ({ top: 0, bottom: 200, height: 200 } as DOMRect)

    // 60 条消息，其中 10/11/12 三条连续回报合成一行 → 58 行 > 50，启用窗口化。
    const messages: ChatRenderedMessage[] = []
    for (let index = 0; index < 60; index += 1) {
      if (index >= 10 && index <= 12) messages.push(subagent(`child-${index}`))
      else messages.push(plain(index))
    }

    const listRef = ref()
    const host = document.createElement('div')
    document.body.appendChild(host)
    const app = createApp(defineComponent({
      setup() {
        return () => h(ChatMessageList as never, {
          ...(baseProps(messages) as object),
          ref: listRef,
          scrollContainer,
          virtualOverscan: 2,
          virtualEstimateHeight: 50,
        } as never)
      },
    }))
    app.config.warnHandler = () => {}
    app.use(i18n)
    app.mount(host)
    await nextTick()

    // 消息下标 11 是组内成员：它映射到第 10 行（组卡），而不是第 11 行。
    listRef.value.scrollToIndex(11)
    await nextTick()
    expect(scrollContainer.scrollTop).toBe(500)
    app.unmount()
  })
})
