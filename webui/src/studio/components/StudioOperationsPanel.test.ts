// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick, type App } from 'vue'
import { createI18n } from 'vue-i18n'
import { createPinia, setActivePinia } from 'pinia'

const api = vi.hoisted(() => ({
  getMetrics: vi.fn(),
  getBudget: vi.fn(),
  retryJob: vi.fn(),
  saveProject: vi.fn(),
  getProject: vi.fn(),
  runWorkflow: vi.fn(),
}))
vi.mock('../api', () => ({
  studioApi: api,
  StudioApiError: class extends Error {},
  isRetryableStudioError: () => false,
}))

import StudioOperationsPanel from './StudioOperationsPanel.vue'
import { useStudioStore } from '../store'
import { createProject, normalizeProject } from '../model'
import { normalizeBudgetResponse, normalizeMetricsResponse } from '../operations'
import en from '../../locales/en.json'

const reason = '镜头尝试次数已达上限（第 3 次）'
const gate = {
  allowed: false, level: 'shot', reason, used: 3, limit: 3,
  checks: [{ level: 'shot', used: 3, limit: 3, ok: false }],
  suggestions: ['改提示词', '换参考图'],
  budget: { shotMaxAttempts: 3, projectMaxUsd: 300 },
}

function seedOperations(overrides: {
  cost?: Record<string, unknown>
  basis?: string[]
  gate?: Record<string, unknown> | null
  circuit?: Record<string, unknown> | null
} = {}) {
  const store = useStudioStore()
  const project = normalizeProject(createProject('ops panel'))
  project.jobs = [
    { id: 'j1', shotId: project.shots[0].id, status: 'succeeded', attempts: 1, cost: { usd: 1.25, basis: 'catalog', seconds: 5 } },
    { id: 'j2', shotId: project.shots[0].id, status: 'failed', attempts: 2, errorCode: 'X', errorMessage: 'failed', cost: { usd: 0, basis: 'unknown', note: 'no price' } },
  ] as typeof project.jobs
  project.assets = [
    ...project.assets,
    { id: 'a1', kind: 'video', name: 'a1', relPath: 'a1.mp4', bytes: 1, sha256: 'x', createdAt: '', origin: 'generation', tags: [], text: '', lineage: { shotId: project.shots[0].id }, review: { status: 'succeeded', verdict: { code: 'PASS' } } },
  ] as typeof project.assets
  store.project = project
  store.selectedShotId = project.shots[0].id
  const metrics = normalizeMetricsResponse({
    metrics: {
      jobs: { total: 2, terminal: 2, succeeded: 1, chains: 1 },
      shots: { total: 1, withGeneration: 1 },
      firstPassRate: { value: 0, n: 1 },
      avgRetriesPerShot: { value: 1, total: 1, n: 1 },
      wasteRate: { value: null, n: 0 },
      generationCost: {
        value: overrides.cost?.spentUsd === null ? null : 1.25,
        n: 2,
        jobsWithoutCostRecord: overrides.cost?.jobsWithoutCostRecord ?? 0,
        basis: overrides.basis || ['catalog', 'unknown'],
      },
    },
    cost: {
      budget: { projectMaxUsd: 300 },
      ...(overrides.cost || {
        spentUsd: 1.25, generatedSeconds: 10, keptSeconds: 5,
        usableCostUsdPerSecond: 0.25, jobsWithoutCostRecord: 0,
      }),
    },
    notes: ['backend note'],
  })
  const budget = normalizeBudgetResponse({
    shotId: project.shots[0].id,
    budget: {
      shotMaxAttempts: 3, shotMaxCandidates: 2, shotMaxUsd: 6,
      projectMaxUsd: 300, source: 'shot+project+default',
    },
    gate: overrides.gate === undefined ? gate : overrides.gate,
    circuit: overrides.circuit === undefined
      ? { state: 'open', consecutiveFailures: 3, threshold: 3, retryAfterSec: 120, reason: 'circuit open' }
      : overrides.circuit,
  })
  store.operations = {
    ...metrics,
    gate: budget.gate,
    circuit: budget.circuit,
    budget: budget.budget,
    shotId: budget.shotId,
  }
  return { store, project }
}

function mountWith(pinia: ReturnType<typeof createPinia>): { app: App; el: HTMLElement } {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(StudioOperationsPanel)
  app.use(pinia)
  app.use(createI18n({ legacy: false, locale: 'en', messages: { en } }))
  app.mount(el)
  return { app, el }
}

describe('StudioOperationsPanel', () => {
  let pinia: ReturnType<typeof createPinia>
  beforeEach(() => {
    pinia = createPinia()
    setActivePinia(pinia)
    document.body.replaceChildren()
    for (const fn of Object.values(api)) fn.mockReset()
    api.saveProject.mockResolvedValue({ ok: true })
  })

  it('shows fixed metrics/cost values and unknown token usage, not fabricated zero', async () => {
    seedOperations()
    const { app, el } = mountWith(pinia)
    await nextTick()
    expect(el.textContent).toContain('1.2500')
    expect(el.querySelector('[data-testid="studio-cost-value"]')?.textContent).toContain('incomplete')
    expect(el.querySelector('[data-testid="studio-cost-reason"]')?.textContent).toContain('Unpriced model')
    expect(el.textContent).toContain('not reported for video jobs')
    expect(el.querySelector('[data-testid="studio-circuit-state"]')?.textContent).toContain('OPEN')
    expect(el.querySelector('[data-testid="studio-budget-gate"]')?.textContent).toContain(reason)
    app.unmount()
  })

  it('shows unknown instead of zero when usage/cost report is missing', async () => {
    seedOperations({
      cost: { spentUsd: null, generatedSeconds: null, keptSeconds: null, jobsWithoutCostRecord: 2 },
      basis: [],
    })
    const { app, el } = mountWith(pinia)
    await nextTick()
    expect(el.querySelector('[data-testid="studio-cost-value"]')?.textContent?.trim()).toBe('unknown')
    expect(el.querySelector('[data-testid="studio-cost-reason"]')?.textContent).toContain('Usage/cost records missing')
    expect(el.textContent).toContain('unknown / unreported')
    app.unmount()
  })

  it('requires confirmation and operator before force retry and sends exact backend reason', async () => {
    const { store } = seedOperations()
    store.retryRejection = { jobId: 'j1', message: reason, gate: gate as never }
    const retry = vi.spyOn(store, 'retry').mockResolvedValue(true)
    const { app, el } = mountWith(pinia)
    await nextTick()

    expect(el.querySelector('[data-testid="studio-retry-reason"]')?.textContent).toBe(reason)
    expect(el.querySelector('[data-testid="studio-override-submit"]')).toBeNull()
    el.querySelector<HTMLButtonElement>('[data-testid="studio-override-start"]')!.click()
    await nextTick()
    const submit = el.querySelector<HTMLButtonElement>('[data-testid="studio-override-submit"]')!
    expect(submit.disabled).toBe(true)

    const operator = el.querySelector<HTMLInputElement>('[data-testid="studio-override-operator"]')!
    operator.value = 'director@example.test'
    operator.dispatchEvent(new Event('input'))
    const checkbox = el.querySelector<HTMLInputElement>('[data-testid="studio-override-confirm"]')!
    checkbox.checked = true
    checkbox.dispatchEvent(new Event('change'))
    await nextTick()
    expect(submit.disabled).toBe(false)
    submit.click()
    await nextTick()
    expect(retry).toHaveBeenCalledWith('j1', { force: true, operator: 'director@example.test' })
    app.unmount()
  })

  it('starts the real workflow endpoint through the store', async () => {
    const { store } = seedOperations()
    const run = vi.spyOn(store, 'startWorkflowRun').mockResolvedValue({
      ok: true, runId: 'wr_1', resumed: false, status: 'running', note: '',
    })
    const { app, el } = mountWith(pinia)
    await nextTick()
    el.querySelector<HTMLButtonElement>('[data-testid="studio-workflow-run"]')!.click()
    expect(run).toHaveBeenCalledTimes(1)
    app.unmount()
  })
})
