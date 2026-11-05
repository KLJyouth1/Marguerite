// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest'
import { createApp, h, nextTick, type App } from 'vue'
import i18n from '@/i18n'
import TurnSummaryCard from './TurnSummaryCard.vue'
import type { ChatTurnMetrics } from '@/types/chat'

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({
    call: vi.fn(),
    supportsMethod: () => false,
    isConnected: true,
  }),
}))

const apps: App<Element>[] = []

afterEach(() => {
  apps.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
})

async function mountCard(metrics?: ChatTurnMetrics | null, fallback = {}) {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp({
    render: () => h(TurnSummaryCard, { metrics, fallback }),
  })
  app.use(i18n)
  app.mount(host)
  apps.push(app)
  await nextTick()
  return host
}

describe('TurnSummaryCard', () => {
  it('shows — for every value it could not measure', async () => {
    const host = await mountCard(null)
    const card = host.querySelector('[data-testid="turn-summary-card"]')
    expect(card).not.toBeNull()
    for (const id of [
      'turn-summary-total',
      'turn-summary-ttft',
      'turn-summary-first-tool',
      'turn-summary-tools',
      'turn-summary-tokens',
      'turn-summary-cost',
      'turn-summary-direct',
    ]) {
      expect(host.querySelector(`[data-testid="${id}"]`)?.textContent).toContain('—')
    }
  })

  it('renders measured metrics and a reported cost', async () => {
    const host = await mountCard({
      startedAt: 0,
      ttftMs: 420,
      firstToolMs: null,
      totalMs: 5100,
      toolCalls: 0,
      inputTokens: 1200,
      outputTokens: 300,
      costUsd: 0.0021,
      directAnswer: true,
      model: 'deepseek-chat',
    })
    expect(host.querySelector('[data-testid="turn-summary-total"]')?.textContent).toContain('5.1s')
    expect(host.querySelector('[data-testid="turn-summary-ttft"]')?.textContent).toContain('420ms')
    // 没有工具调用：首个工具时间必须如实显示 —，不能补 0。
    expect(host.querySelector('[data-testid="turn-summary-first-tool"]')?.textContent).toContain('—')
    expect(host.querySelector('[data-testid="turn-summary-tokens"]')?.textContent).toContain('1,200')
    expect(host.querySelector('[data-testid="turn-summary-cost"]')?.textContent).toContain('$0.0021')
    expect(host.querySelector('[data-testid="turn-summary-direct"]')?.textContent).toContain('Direct answer')
  })

  it('falls back to history facts while keeping timings unavailable', async () => {
    const host = await mountCard(null, {
      toolCalls: 2,
      inputTokens: 40,
      outputTokens: 12,
      costUsd: null,
    })
    expect(host.querySelector('[data-testid="turn-summary-tools"]')?.textContent).toContain('2')
    expect(host.querySelector('[data-testid="turn-summary-total"]')?.textContent).toContain('—')
    expect(host.querySelector('[data-testid="turn-summary-cost"]')?.textContent).toContain('—')
    expect(host.querySelector('[data-testid="turn-summary-direct"]')?.textContent).toContain('Used tools')
  })
})
