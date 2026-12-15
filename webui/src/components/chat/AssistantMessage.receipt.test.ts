// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, h, nextTick, type App } from 'vue'
import { createPinia } from 'pinia'
import i18n from '@/i18n'
import type { ChatRenderedMessage, ChatToolCall } from '@/types/chat'
import AssistantMessage from './AssistantMessage.vue'
import DeliveryReceiptCard from './turn/receipt/DeliveryReceiptCard.vue'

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

  it('验证通过但产物对账失败时，顶栏必须显示未交付', async () => {
    rpc.call.mockResolvedValue({
      ok: true,
      delivery: {
        status: 'not_delivered',
        reasons: [{ code: 'artifact_missing', paths: ['D:/ws/deleted.txt'] }],
      },
      counts: { toolCalls: 1, changes: 1, artifacts: 1, artifactsPresent: 0 },
      changes: [],
      artifacts: [
        { id: 'a1', name: 'deleted.txt', path: 'D:/ws/deleted.txt', kind: 'delivered', size: 7, ts: 1, present: false },
      ],
      verification: { status: 'passed', passedChecks: 1, checks: [{ tool: 'shell_exec', command: 'cargo test', ok: true, elapsedMs: 5 }] },
      budget: { available: false, runs: 0 },
      unattested: [{ code: 'artifact_missing_on_disk', count: 1 }],
    })

    const host = mountEmptyReceipt()
    await settle()

    expect(host.querySelector('.receipt__verdict')?.textContent).toBe('Not delivered')
    // 系统状态默认折叠：打开历史会话时首屏必须留给真正的对话。
    expect(host.querySelector('.receipt__body')).toBeNull()
    // 点开折叠头才展开明细（证据仍然可查）。
    ;(host.querySelector('.receipt__head') as HTMLElement | null)?.click()
    await settle()
    expect(host.querySelector('.receipt__body')).not.toBeNull()
    expect(host.textContent).toContain('1 registered artifacts are no longer on disk.')
  })

  it('三方证据齐全时才显示已交付', async () => {
    rpc.call.mockResolvedValue({
      ok: true,
      delivery: { status: 'delivered', reasons: [] },
      counts: { toolCalls: 1, changes: 1, artifacts: 1, artifactsPresent: 1 },
      changes: [],
      artifacts: [
        { id: 'a1', name: 'good.txt', path: 'D:/ws/good.txt', kind: 'delivered', size: 4, ts: 1, present: true, hashMatches: true },
      ],
      verification: { status: 'passed', passedChecks: 1, checks: [{ tool: 'shell_exec', command: 'cargo test', ok: true, elapsedMs: 5 }] },
      budget: { available: false, runs: 0 },
      unattested: [],
    })

    const host = mountEmptyReceipt()
    await settle()

    expect(host.querySelector('.receipt__verdict')?.textContent).toBe('Delivered')
  })

  it('旧回执缺少统一裁决字段时必须失败可见，不能沿用已验证冒充已交付', async () => {
    rpc.call.mockResolvedValue({
      ok: true,
      counts: { toolCalls: 1, changes: 1, artifacts: 1, artifactsPresent: 1 },
      changes: [],
      artifacts: [
        { id: 'a1', name: 'legacy.txt', path: 'D:/ws/legacy.txt', kind: 'delivered', size: 4, ts: 1, present: true },
      ],
      verification: { status: 'passed', passedChecks: 1, checks: [{ tool: 'shell_exec', command: 'cargo test', ok: true, elapsedMs: 5 }] },
      budget: { available: false, runs: 0 },
      unattested: [],
    })

    const host = mountEmptyReceipt()
    await settle()

    expect(host.querySelector('.receipt__verdict')?.textContent).toBe('Not delivered')
    expect(host.querySelector('.receipt')?.classList.contains('receipt--danger')).toBe(true)
  })
})
