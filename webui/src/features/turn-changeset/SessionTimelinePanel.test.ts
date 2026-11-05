// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest'
import { createApp, h, nextTick, type App } from 'vue'
import i18n from '@/i18n'

const rpcMock = vi.hoisted(() => ({
  calls: [] as Array<{ method: string, params?: Record<string, unknown> }>,
  supportsMethod: vi.fn(() => true),
  call: vi.fn(),
}))

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => rpcMock,
}))

import SessionTimelinePanel from './SessionTimelinePanel.vue'

const apps: App<Element>[] = []

afterEach(() => {
  apps.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
  rpcMock.calls.length = 0
  rpcMock.call.mockReset()
  rpcMock.supportsMethod.mockReset()
  rpcMock.supportsMethod.mockImplementation(() => true)
})

async function settle() {
  await nextTick()
  await new Promise(resolve => setTimeout(resolve, 0))
  await nextTick()
}

function fullResponse() {
  return {
    ok: true,
    events: [
      { id: 't1', kind: 'tool', lane: 'tool', ts: 1_000, label: 'read_file', status: 'ok', source: 'session_messages' },
      { id: 'o1', kind: 'orchestration', lane: 'orchestration', ts: 2_000, label: '成员开始', status: 'running', source: 'event_bus' },
      { id: 'a1', kind: 'approval', lane: 'approval', ts: 3_000, label: '审批 · shell_exec', status: 'approved', source: 'event_bus' },
      { id: 'f1', kind: 'failure', lane: 'failure', ts: 4_000, label: '第 2 次尝试失败', status: 'error', source: 'turn_attempts' },
    ],
    totals: { events: 9, byKind: { tool: 4, orchestration: 2, approval: 1, failure: 2 } },
    scopeTotals: { events: 2, byKind: { tool: 1, failure: 1 }, excludedByRange: 7 },
    scope: { scoped: true, sinceMs: 900, untilMs: 2_500 },
    capabilities: { view: true, revert: true, rerun: false, rerunReason: 'no executor' },
  }
}

async function mountPanel() {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp({
    render: () => h(SessionTimelinePanel, { sessionKey: 's1' }),
  })
  app.use(i18n)
  app.mount(host)
  apps.push(app)
  await settle()
  return host
}

function scopeResponse() {
  return {
    ...fullResponse(),
    events: fullResponse().events.slice(0, 2),
    scopeTotals: { events: 2, byKind: { tool: 1, orchestration: 1 }, excludedByRange: 7 },
  }
}

describe('SessionTimelinePanel', () => {
  it('shows the empty state for a session without execution records', async () => {
    rpcMock.call.mockResolvedValue({
      ok: true,
      events: [],
      totals: { events: 0, byKind: {} },
      scopeTotals: { events: 0, byKind: {} },
      scope: { scoped: false, sinceMs: null, untilMs: null },
      capabilities: { view: true, revert: false, rerun: false, rerunReason: '' },
    })
    const host = await mountPanel()
    host.querySelector<HTMLButtonElement>('[data-testid="session-timeline-toggle"]')?.click()
    await settle()
    expect(host.querySelector('[data-testid="session-timeline-empty"]')?.textContent)
      .toContain(i18n.global.t('chat.timeline.empty'))
  })

  it('renders tool/orchestration/approval/failure lanes after expanding', async () => {
    rpcMock.call.mockResolvedValue(fullResponse())
    const host = await mountPanel()
    host.querySelector<HTMLButtonElement>('[data-testid="session-timeline-toggle"]')?.click()
    await settle()
    expect(host.querySelector('[data-testid="session-timeline"]')?.getAttribute('data-state')).toBe('list')
    expect(host.querySelectorAll('[data-testid="session-timeline-event"]')).toHaveLength(4)
    expect(host.querySelector('[data-testid="session-timeline-count"]')?.textContent)
      .toContain('9')
  })

  it('sends the dragged range to the backend and shows backend scope evidence', async () => {
    rpcMock.call.mockImplementation(async (method: string, params?: Record<string, unknown>) => {
      rpcMock.calls.push({ method, params })
      return scopeResponse()
    })
    const host = await mountPanel()
    host.querySelector<HTMLButtonElement>('[data-testid="session-timeline-toggle"]')?.click()
    await settle()

    const viewport = host.querySelector<HTMLElement>('[data-testid="session-timeline-viewport"]')
    expect(viewport).not.toBeNull()
    viewport!.dispatchEvent(new MouseEvent('pointerdown', { bubbles: true, clientX: 12 }))
    window.dispatchEvent(new MouseEvent('pointermove', { clientX: 140 }))
    window.dispatchEvent(new MouseEvent('pointerup', { clientX: 140 }))
    await settle()

    const scope = host.querySelector('[data-testid="session-timeline-scope"]')
    expect(scope).not.toBeNull()
    expect(host.querySelector('[data-testid="session-timeline-rerun-limit"]')?.textContent)
      .toContain('no executor')
    const rerun = host.querySelector<HTMLButtonElement>('[data-testid="session-timeline-rerun-scope"]')
    expect(rerun?.disabled).toBe(true)

    host.querySelector<HTMLButtonElement>('[data-testid="session-timeline-view-scope"]')?.click()
    await settle()

    const timelineCalls = rpcMock.calls.filter(call => call.method === 'sessions.timeline')
    const scopeCall = timelineCalls[timelineCalls.length - 1]
    expect(scopeCall?.params?.since).toBeTypeOf('number')
    expect(scopeCall?.params?.until).toBeTypeOf('number')
    expect(host.querySelector('[data-testid="session-timeline-evidence"]')?.textContent)
      .toContain('2 in range')
    expect(host.querySelector('[data-testid="session-timeline-evidence"]')?.textContent)
      .toContain('9 in session')
  })
})
