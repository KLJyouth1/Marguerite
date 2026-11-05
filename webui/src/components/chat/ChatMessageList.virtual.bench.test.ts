// @vitest-environment happy-dom

import { createApp, defineComponent, h, nextTick, reactive } from 'vue'
import { afterEach, describe, expect, it, vi } from 'vitest'

import ChatMessageList from './ChatMessageList.vue'
import type { ChatRenderedMessage } from '@/types/chat'

vi.mock('./UserMessage.vue', () => ({
  default: { props: ['message'], template: '<article class="bench-message" :data-message-id="message.messageId">{{ message.text }}</article>' },
}))
vi.mock('./AssistantMessage.vue', () => ({
  default: { props: ['message'], template: '<article class="bench-message" :data-message-id="message.messageId">{{ message.text }}</article>' },
}))
vi.mock('./SystemMessage.vue', () => ({
  default: { props: ['message'], template: '<article class="bench-message" :data-message-id="message.messageId">{{ message.text }}</article>' },
}))
vi.mock('./CompactionEvent.vue', () => ({
  default: { props: ['message'], template: '<article class="bench-message" />' },
}))

const TOTAL_MESSAGES = 2_500
const PAGE_SIZE = 50
const PREPEND_PAGES = 10

function message(index: number): ChatRenderedMessage {
  return {
    id: `hist-${index}`,
    messageId: `hist-${index}`,
    displayRole: index % 2 === 0 ? 'user' : 'assistant',
    roleLabel: index % 2 === 0 ? 'You' : 'Assistant',
    text: `synthetic message ${index} ${'x'.repeat(400)}`,
    parts: [],
    showHeader: true,
  } as unknown as ChatRenderedMessage
}

function propsFor(messages: ChatRenderedMessage[], scrollContainer: HTMLElement) {
  return {
    messages,
    scrollContainer,
    virtualOverscan: 6,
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
  }
}

function heapUsed(): number {
  globalThis.gc?.()
  return process.memoryUsage().heapUsed
}

afterEach(() => {
  document.body.innerHTML = ''
})

describe('ChatMessageList virtualization benchmark', () => {
  it.runIf(process.env.CHAT_VIRTUAL_BENCH === '1')('measures ten prepends with explicit GC heap accounting', async () => {
    expect(typeof globalThis.gc).toBe('function')
    const all = Array.from({ length: TOTAL_MESSAGES }, (_, index) => message(index))
    const scrollContainer = document.createElement('div')
    Object.defineProperties(scrollContainer, {
      clientHeight: { configurable: true, value: 720 },
      scrollTop: { configurable: true, value: 0, writable: true },
    })
    document.body.append(scrollContainer)
    const state = reactive({ messages: all.slice(-PAGE_SIZE) })
    const Host = defineComponent({
      setup() {
        return () => h(ChatMessageList as never, propsFor(state.messages, scrollContainer) as never)
      },
    })
    const host = document.createElement('div')
    document.body.append(host)
    const heapBeforeMount = heapUsed()
    const app = createApp(Host)
    app.config.warnHandler = () => {}
    app.mount(host)
    await nextTick()

    const prependMs: number[] = []
    for (let page = 1; page <= PREPEND_PAGES; page += 1) {
      const end = TOTAL_MESSAGES - (page + 1) * PAGE_SIZE
      const earlier = all.slice(end, end + PAGE_SIZE)
      const started = performance.now()
      state.messages = [...earlier, ...state.messages]
      await nextTick()
      prependMs.push(performance.now() - started)
    }

    const sorted = [...prependMs].sort((a, b) => a - b)
    const heapAfterTenPages = heapUsed()
    const report = {
      synthetic: true,
      label: process.env.CHAT_VIRTUAL_BENCH_LABEL || 'unlabeled',
      totalMessages: TOTAL_MESSAGES,
      loadedMessages: state.messages.length,
      renderedRows: host.querySelectorAll('[data-chat-turn-row]').length,
      domNodes: host.querySelectorAll('*').length,
      prependMs: prependMs.map(value => Number(value.toFixed(3))),
      prependMedianMs: Number(sorted[Math.floor(sorted.length / 2)].toFixed(3)),
      heapBeforeMountBytes: heapBeforeMount,
      heapAfterTenPagesBytes: heapAfterTenPages,
      heapDeltaBytes: heapAfterTenPages - heapBeforeMount,
    }
    console.log(`CHAT_VIRTUAL_BENCH ${JSON.stringify(report)}`)
    expect(state.messages).toHaveLength(550)
    expect(report.renderedRows).toBeGreaterThan(0)
    app.unmount()
    console.log(`CHAT_VIRTUAL_BENCH_UNMOUNT ${JSON.stringify({ heapAfterUnmountBytes: heapUsed() })}`)
  }, 120_000)
})
