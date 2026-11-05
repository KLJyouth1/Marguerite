// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, h, nextTick, type App } from 'vue'
import { createPinia } from 'pinia'
import i18n from '@/i18n'
import type { ChatRenderedMessage, ChatToolCall } from '@/types/chat'
import AssistantMessage from './AssistantMessage.vue'
import DeliveryReceiptCard from './DeliveryReceiptCard.vue'

const rpc = vi.hoisted(() => ({
  isConnected: true,
  supportsMethod: vi.fn(() => true),
  call: vi.fn(),
  waitForConnection: vi.fn(async () => true),
  on: vi.fn(() => () => {}),
}))

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => rpc,
}))

const apps: App<Element>[] = []
const toolCall: ChatToolCall = {
  toolId: 'write-1',
  name: 'write_file',
  displayName: 'Write file',
  inputPreview: 'receipt-card-real-proof.txt',
  isRunning: false,
  status: 'success',
  isError: false,
  result: 'written',
  resultPreview: 'written',
  isOpen: false,
}

function message(): ChatRenderedMessage {
  return {
    id: 'assistant-receipt',
    messageId: 'assistant-receipt',
    turnKey: 'turn:receipt',
    role: 'assistant',
    displayRole: 'assistant',
    roleLabel: 'Assistant',
    text: 'Created and read the proof file.',
    timeStr: '',
    ts: '2026-11-04T09:07:30Z',
    showHeader: false,
    timelineItems: [],
    parts: [],
    statusHistory: [],
    toolCalls: [toolCall],
    artifacts: [],
  }
}

function mountAssistant(): HTMLElement {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp({
    render: () => h(AssistantMessage, {
      message: message(),
      index: 0,
      sessionKey: 'session-a',
      shareMode: false,
      shareSelected: false,
      shareMessageId: 'assistant-receipt',
      showTurnOutcome: false,
      turnStartedAt: '2026-11-04T09:07:00Z',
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

function mountEmptyReceipt(): HTMLElement {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp(DeliveryReceiptCard, {
    sessionKey: 'session-a',
    since: '2026-11-04T09:07:00Z',
    until: '2026-11-04T09:07:30Z',
  })
  app.use(i18n)
  app.mount(host)
  apps.push(app)
  return host
}

async function settle() {
  await nextTick()
  await new Promise(resolve => setTimeout(resolve, 0))
  await nextTick()
}

beforeEach(() => {
  i18n.global.locale.value = 'en'
  rpc.isConnected = true
  rpc.call.mockReset()
  rpc.supportsMethod.mockClear()
  rpc.waitForConnection.mockClear()
  rpc.on.mockClear()
})

afterEach(() => {
  apps.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
})

describe('交付回执真实渲染边界', () => {
  it('没有 turnOutcome 但有真实工具记录时，任务完成后必须渲染回执', async () => {
    rpc.call.mockImplementation(async (method: string) => {
      if (method !== 'task.receipt') return { ok: true }
      return {
        ok: true,
        counts: { toolCalls: 2, changes: 1, artifacts: 0 },
        changes: [{ path: 'receipt-card-real-proof.txt', kind: 'create', tool: 'write_file', ts: 1 }],
        artifacts: [],
        verification: { status: 'unverified', checks: [] },
        budget: { available: true, runs: 1, tokensIn: 100, tokensOut: 20, runsElapsedMs: 1234 },
        unattested: [],
      }
    })

    const host = mountAssistant()
    await settle()

    expect(rpc.call).toHaveBeenCalledWith('task.receipt', expect.objectContaining({ sessionKey: 'session-a' }))
    const card = host.querySelector<HTMLElement>('.receipt')
    expect(card).not.toBeNull()
    card?.querySelector<HTMLButtonElement>('.receipt__head')?.click()
    await settle()
    expect(host.textContent).toContain('receipt-card-real-proof.txt')
    expect(host.textContent).toContain('1.2 s')
  })

  it('RPC 有响应但缺少交付证据时显示未生成回执，不静默空白', async () => {
    rpc.call.mockResolvedValue({
      ok: true,
      counts: { toolCalls: 0, changes: 0, artifacts: 0 },
      changes: [],
      artifacts: [],
      verification: { status: 'unverified', checks: [] },
      budget: { available: false, runs: 0 },
      unattested: [{ code: 'no_deliverables' }],
    })

    const host = mountEmptyReceipt()
    await settle()

    expect(host.querySelectorAll('.receipt')).toHaveLength(1)
    expect(host.textContent).toContain('No receipt was generated for this turn.')
  })
})
