// @vitest-environment happy-dom

import { createApp, nextTick } from 'vue'
import { afterEach, describe, expect, it } from 'vitest'
import { createPinia } from 'pinia'
import i18n from '@/i18n'
import { frameMatchesRun } from '@/api/liveRun'
import type { RunCountersSnapshot } from '@/api/liveRun'
import LiveRunStats from './LiveRunStats.vue'

const mounted: Array<ReturnType<typeof createApp>> = []

afterEach(() => {
  mounted.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
})

function snapshot(overrides: Partial<RunCountersSnapshot> = {}): RunCountersSnapshot {
  return {
    run_id: 'run-1',
    session: 'ws.s1',
    last_model: 'deepseek-v4-flash',
    llm_calls: 3,
    prompt_tokens: 300,
    completion_tokens: 120,
    total_tokens: 420,
    cache_read_tokens: 40,
    cache_creation_tokens: 0,
    started_at_ms: 0,
    updated_at_ms: 1,
    budget_tokens: 1_000,
    budget_fraction: 0.42,
    warned_80: false,
    exhausted_100: false,
    terminal: false,
    ...overrides,
  }
}

function mount(props: Record<string, unknown> = {}) {
  i18n.global.locale.value = 'en'
  const root = document.createElement('div')
  document.body.appendChild(root)
  const app = createApp(LiveRunStats, props)
  app.use(i18n)
  app.use(createPinia())
  app.mount(root)
  mounted.push(app)
  return root
}

describe('frameMatchesRun', () => {
  it('claims frames by runId first, accepting both key casings', () => {
    const target = { runId: 'run-1' }
    expect(frameMatchesRun({ run_id: 'run-1' }, target)).toBe(true)
    // camelCase 帧：后端快照双键同发，类型只声明 snake_case，经断言模拟真实帧。
    expect(frameMatchesRun({ runId: 'run-1' } as Partial<RunCountersSnapshot>, target)).toBe(true)
    expect(frameMatchesRun({ run_id: 'run-2' }, target)).toBe(false)
  })

  it('falls back to session when no runId is targeted', () => {
    expect(frameMatchesRun({ session: 'ws.s1' }, { session: 'ws.s1' })).toBe(true)
    expect(frameMatchesRun({ session: 'ws.s2' }, { session: 'ws.s1' })).toBe(false)
  })

  it('claims nothing without a target or without a frame', () => {
    expect(frameMatchesRun({ run_id: 'run-1' }, {})).toBe(false)
    expect(frameMatchesRun(null, { runId: 'run-1' })).toBe(false)
  })
})

describe('LiveRunStats', () => {
  it('renders counter stats, a budget bar and no reconciliation line while running', async () => {
    const root = mount({ snapshot: snapshot() })
    await nextTick()

    expect(root.querySelector('.live-run__hint')).toBeNull()
    const stats = Array.from(root.querySelectorAll('.live-run__stat'))
    expect(stats).toHaveLength(5)
    expect(stats[1]?.textContent).toContain('420')
    const bar = root.querySelector<HTMLElement>('.live-run__budget-bar')
    expect(bar?.getAttribute('aria-valuenow')).toBe('42')
    expect(root.querySelector('.live-run__reconciled')).toBeNull()
  })

  it('shows the empty state when there is no snapshot at all', async () => {
    const root = mount({ snapshot: null })
    await nextTick()
    expect(root.querySelector('.live-run__hint')?.textContent).toContain('No live counters')
    expect(root.querySelector('.live-run__stats')).toBeNull()
  })

  it('marks the 100% budget badge and colors the bar as over budget', async () => {
    const root = mount({
      snapshot: snapshot({ exhausted_100: true, budget_fraction: 1.2, total_tokens: 1_200 }),
    })
    await nextTick()
    expect(root.querySelector('.live-run__badge--bad')?.textContent).toContain('Budget exhausted')
    const fill = root.querySelector<HTMLElement>('.live-run__budget-fill--over')
    expect(fill).not.toBeNull()
    expect(fill?.style.width).toBe('100%')
    expect(root.querySelector('.live-run__budget-bar')?.getAttribute('aria-valuenow')).toBe('120')
  })

  it('shows the reconciliation line only for a finalized run with a zero tail delta', async () => {
    const root = mount({
      snapshot: snapshot({
        terminal: true,
        reconciliation: {
          ledgerAvailable: true,
          ledgerCalls: 3,
          ledgerPromptTokens: 300,
          ledgerTotalTokens: 420,
          tailDeltaCalls: 0,
          tailDeltaPromptTokens: 0,
          tailDeltaTotalTokens: 0,
          zeroTailDelta: true,
        },
      }),
    })
    await nextTick()
    expect(root.querySelector('.live-run__badge--terminal')?.textContent).toContain('Finished')
    expect(root.querySelector('.live-run__reconciled')?.textContent).toContain('zero tail delta')
  })

  it('hides the reconciliation line when the ledger is unavailable (not silently "reconciled")', async () => {
    const root = mount({
      snapshot: snapshot({
        terminal: true,
        reconciliation: { ledgerAvailable: false, reason: 'no ledger' },
      }),
    })
    await nextTick()
    expect(root.querySelector('.live-run__reconciled')).toBeNull()
  })
})
