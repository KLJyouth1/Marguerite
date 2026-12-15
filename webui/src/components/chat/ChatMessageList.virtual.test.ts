// @vitest-environment happy-dom

import { createApp, defineComponent, h, nextTick, ref } from 'vue'
import { afterEach, describe, expect, it, vi } from 'vitest'

import ChatMessageList from './ChatMessageList.vue'
import i18n from '@/i18n'
import type { ChatRenderedMessage } from '@/types/chat'

vi.mock('./UserMessage.vue', () => ({
  default: { props: ['message'], template: '<article :data-message-id="message.messageId">{{ message.text }}</article>' },
}))
vi.mock('./AssistantMessage.vue', async () => {
  const { default: SourcesRow } = await import('./turn/tray/SourcesRow.vue')
  return {
    default: {
      components: { SourcesRow },
      props: ['message'],
      template: `<article :data-message-id="message.messageId">
        {{ message.text }}
        <button class="bench-citation" @click="$refs.sources.focusSource(1)">cite</button>
        <SourcesRow ref="sources" :sources="message.sources" />
      </article>`,
    },
  }
})
vi.mock('./SystemMessage.vue', () => ({ default: { template: '<article />' } }))
vi.mock('./CompactionEvent.vue', () => ({ default: { template: '<article />' } }))

class ResizeObserverMock {
  readonly elements = new Set<Element>()
  constructor(readonly callback: () => void) {}
  observe(element: Element) { this.elements.add(element) }
  unobserve(element: Element) { this.elements.delete(element) }
  disconnect() { this.elements.clear() }
}

function message(index: number): ChatRenderedMessage {
  return {
    id: `hist-${index}`,
    messageId: `hist-${index}`,
    displayRole: index % 2 === 0 ? 'user' : 'assistant',
    text: `message ${index}`,
    parts: [],
    showHeader: true,
  } as unknown as ChatRenderedMessage
}

afterEach(() => {
  document.body.innerHTML = ''
  vi.unstubAllGlobals()
})

describe('ChatMessageList virtual rendering', () => {
  it('mounts only the visible window instead of all 200 loaded rows', async () => {
    vi.stubGlobal('ResizeObserver', ResizeObserverMock)
    const scrollContainer = document.createElement('div')
    Object.defineProperties(scrollContainer, {
      clientHeight: { configurable: true, value: 200 },
      scrollTop: { configurable: true, value: 0, writable: true },
    })
    scrollContainer.getBoundingClientRect = () => ({ top: 0, bottom: 200, height: 200 } as DOMRect)
    const messages = Array.from({ length: 200 }, (_, index) => message(index))
    const host = document.createElement('div')
    document.body.append(host)
    const app = createApp(defineComponent({
      setup() {
        return () => h(ChatMessageList as never, {
          messages,
          scrollContainer,
          virtualOverscan: 2,
          virtualEstimateHeight: 50,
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
        } as never)
      },
    }))
    app.config.warnHandler = () => {}
    app.use(i18n)
    app.mount(host)
    await nextTick()

    const rendered = host.querySelectorAll('[data-chat-turn-row]').length
    expect(rendered).toBeGreaterThan(0)
    expect(rendered).toBeLessThan(20)
    expect(host.querySelectorAll('*').length).toBeLessThan(40)
    app.unmount()
  })

  it('remounts a virtualized target by index and applies its highlight', async () => {
    vi.stubGlobal('ResizeObserver', ResizeObserverMock)
    const scrollContainer = document.createElement('div')
    Object.defineProperties(scrollContainer, {
      clientHeight: { configurable: true, value: 200 },
      scrollTop: { configurable: true, value: 0, writable: true },
    })
    scrollContainer.getBoundingClientRect = () => ({ top: 0, bottom: 200, height: 200 } as DOMRect)
    const messages = Array.from({ length: 200 }, (_, index) => message(index))
    Object.assign(messages[121], {
      sources: [{ sourceId: 1, url: 'https://example.test/source', title: 'Source', domain: 'example.test' }],
    })
    const listRef = ref()
    const highlighted = ref('')
    const host = document.createElement('div')
    document.body.append(host)
    const app = createApp(defineComponent({
      setup() {
        return () => h(ChatMessageList as never, {
          ref: listRef,
          messages,
          scrollContainer,
          highlightedMessageId: highlighted.value,
          virtualOverscan: 2,
          virtualEstimateHeight: 50,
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
        } as never)
      },
    }))
    app.config.warnHandler = () => {}
    app.use(i18n)
    app.mount(host)
    await nextTick()
    expect(host.querySelector('[data-message-id="hist-121"]')).toBeNull()

    listRef.value.scrollToIndex(121)
    highlighted.value = 'hist-121'
    await nextTick()

    const target = host.querySelector('[data-message-id="hist-121"]')
    expect(scrollContainer.scrollTop).toBe(6050)
    expect(target).not.toBeNull()
    expect(target?.closest('.chat-turn-row')?.classList.contains('chat-turn-row--message-target')).toBe(true)

    target!.querySelector<HTMLButtonElement>('.bench-citation')!.click()
    await vi.waitFor(() => {
      expect(target!.querySelector('[data-source-id="1"]')?.classList.contains('sources-row__item--pulse')).toBe(true)
    })
    app.unmount()
  })
})
