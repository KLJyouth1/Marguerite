// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { nextTick } from 'vue'
import { createPinia, setActivePinia } from 'pinia'

const api = vi.hoisted(() => ({
  getMetrics: vi.fn(),
  getBudget: vi.fn(),
  retryJob: vi.fn(),
  getProject: vi.fn(),
  saveProject: vi.fn(),
  runWorkflow: vi.fn(),
}))

vi.mock('./api', () => ({
  studioApi: api,
  StudioApiError: class StudioApiError extends Error {
    status = 409
    backendCode = ''
    budgetGate: Record<string, unknown> | null = null
    currentRevision = null
    endpoint = ''
    code = 'business'
  },
  isRetryableStudioError: () => false,
}))

import { StudioApiError } from './api'
import { useStudioStore } from './store'
import { createProject, normalizeProject, type GenerationJob } from './model'
import { normalizeBudgetResponse } from './operations'

const reason = '镜头尝试次数已达上限（第 3 次）'
const gate = {
  allowed: false,
  level: 'shot',
  reason,
  used: 3,
  limit: 3,
  suggestions: ['改提示词'],
  budget: { shotMaxAttempts: 3, projectMaxUsd: 300 },
}

const metricsBody = {
  ok: true,
  metrics: {
    jobs: { total: 3, terminal: 2, succeeded: 1, chains: 2 },
    firstPassRate: { value: 0.5, n: 2 },
    generationCost: { value: 1.25, n: 2, jobsWithoutCostRecord: 1, basis: ['catalog', 'unknown'] },
  },
  notes: ['1 missing'],
  cost: { spentUsd: 1.25, generatedSeconds: 10, jobsWithoutCostRecord: 1, projectMaxUsd: 300 },
}

const budgetBody = {
  ok: true,
  budget: { shotMaxAttempts: 3, shotMaxCandidates: 2, shotMaxUsd: 6, projectMaxUsd: 300, source: 'shot+default' },
  gate: { allowed: false, level: 'shot', reason, used: 3, limit: 3, suggestions: ['改提示词'] },
  cost: { spentUsd: 1.25, generatedSeconds: 10 },
  circuit: { state: 'open', consecutiveFailures: 3, threshold: 3, retryAfterSec: 120, reason: 'circuit open' },
}

function seed() {
  const store = useStudioStore()
  const project = normalizeProject(createProject('operations'))
  const second = { ...project.shots[0], id: 'sh_2', index: 2 }
  project.shots.push(second)
  store.project = project
  store.selectedShotId = project.shots[0].id
  return { store, project }
}

describe('studio operations store', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    vi.useFakeTimers()
    for (const fn of Object.values(api)) fn.mockReset()
    api.getMetrics.mockResolvedValue(metricsBody)
    api.getBudget.mockResolvedValue(budgetBody)
    api.saveProject.mockImplementation(async (project: { revision: number }, base: number) => ({
      ok: true,
      project: { ...project, revision: base + 1 },
    }))
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  it('loads metrics and effective budget into one auditable state', async () => {
    const { store } = seed()
    const ok = await store.refreshOperations()
    store.setOperationsPanelVisible(true)
    expect(store.operationsError).toBe('')
    expect(ok).toBe(true)
    expect(api.getMetrics).toHaveBeenCalledWith(store.project!.id)
    expect(api.getBudget).toHaveBeenCalledWith(store.project!.id, store.selectedShotId)
    expect(store.operations.metrics?.jobs.total).toBe(3)
    expect(store.operations.gate?.reason).toBe(reason)
    expect(store.operations.circuit?.state).toBe('open')
    expect(store.operations.costDisplay.amountUsd).toBe(1.25)
    expect(store.operationsError).toBe('')
  })

  it('refreshes the newly selected shot and stops polling while hidden or page hidden', async () => {
    const { store } = seed()
    store.setOperationsPanelVisible(true)
    await nextTick()
    await vi.advanceTimersByTimeAsync(0)
    const initialBudgetCalls = api.getBudget.mock.calls.length
    store.selectedShotId = 'sh_2'
    await nextTick()
    await vi.advanceTimersByTimeAsync(0)
    expect(api.getBudget.mock.calls[api.getBudget.mock.calls.length - 1]?.[1]).toBe('sh_2')

    const calls = api.getMetrics.mock.calls.length
    await vi.advanceTimersByTimeAsync(5000)
    expect(api.getMetrics.mock.calls.length).toBeGreaterThan(calls)
    store.setOperationsPageVisible(false)
    const hiddenCalls = api.getMetrics.mock.calls.length
    await vi.advanceTimersByTimeAsync(15000)
    expect(api.getMetrics.mock.calls.length).toBe(hiddenCalls)
    store.setOperationsPageVisible(true)
    store.setOperationsPanelVisible(false)
    const closedCalls = api.getMetrics.mock.calls.length
    await vi.advanceTimersByTimeAsync(15000)
    expect(api.getMetrics.mock.calls.length).toBe(closedCalls)
    expect(initialBudgetCalls).toBeGreaterThan(0)
  })

  it('shows the exact backend rejection and does not force on a normal retry', async () => {
    const { store, project } = seed()
    const error = new StudioApiError(reason, 409, {
      error: 'RETRY_BUDGET_EXCEEDED', message: reason, budget: gate,
    })
    error.backendCode = 'RETRY_BUDGET_EXCEEDED'
    error.budgetGate = gate
    api.retryJob.mockRejectedValueOnce(error)

    const result = await store.retry('job_1')
    expect(result).toBe(false)
    expect(api.retryJob).toHaveBeenCalledWith('job_1', project.id, {})
    expect(store.retryRejection).toMatchObject({ jobId: 'job_1', message: reason })
    expect(store.retryRejection?.gate).toMatchObject({ level: 'shot', used: 3, limit: 3 })
    expect(store.operationsPanelVisible).toBe(true)
    expect(store.notice).toBe(reason)
  })

  it('requires explicit force and operator, then persists operator plus exact gate snapshot', async () => {
    const { store, project } = seed()
    store.retryRejection = { jobId: 'job_1', message: reason, gate: normalizeBudgetResponse({ gate }).gate }
    api.retryJob.mockResolvedValueOnce({
      ok: true,
      job: {
        id: 'job_2', shotId: project.shots[0].id, promptVersionId: 'pv', prompt: 'p',
        status: 'queued', progress: 0, attempts: 4, createdAt: '', updatedAt: '', log: [],
      } satisfies GenerationJob,
    })
    const fresh = normalizeProject(JSON.parse(JSON.stringify(project)))
    fresh.revision = 7
    fresh.jobs.push({
      id: 'job_2', shotId: project.shots[0].id, promptVersionId: 'pv', prompt: 'p',
      status: 'queued', progress: 0, attempts: 4, createdAt: '', updatedAt: '', log: [],
    })
    api.getProject.mockResolvedValueOnce({ ok: true, project: fresh })
    api.saveProject.mockImplementationOnce(async (payload: typeof fresh, base: number) => ({
      ok: true,
      project: { ...payload, revision: base + 1 },
    }))

    expect(await store.retry('job_1', { force: true, operator: '   ' })).toBe(false)
    expect(api.retryJob).not.toHaveBeenCalled()

    const result = await store.retry('job_1', { force: true, operator: 'director@example.test' })
    expect(result).toBe(true)
    expect(api.retryJob).toHaveBeenCalledWith('job_1', project.id, { force: true })
    const saved = api.saveProject.mock.calls[api.saveProject.mock.calls.length - 1]?.[0]
    expect(saved.budgetOverrides).toHaveLength(1)
    expect(saved.budgetOverrides[0]).toMatchObject({
      jobId: 'job_1',
      newJobId: 'job_2',
      operator: 'director@example.test',
      operatorSource: 'declared-local',
      gate: {
        allowed: false, level: 'shot', reason, used: 3, limit: 3,
        suggestions: ['改提示词'], budget: gate.budget,
      },
    })
    expect(store.retryRejection).toBeNull()
    expect(store.retryAuditError).toBe('')
  })

  it('starts the real workflow run but only reports backend acceptance', async () => {
    const { store } = seed()
    api.runWorkflow.mockResolvedValueOnce({ ok: true, runId: 'wr_1', resumed: false, status: 'running', note: '' })
    const result = await store.startWorkflowRun('sh_1')
    expect(result).toMatchObject({ runId: 'wr_1', status: 'running' })
    expect(api.runWorkflow).toHaveBeenCalledWith(store.project!.id, { shots: ['sh_1'] })
    expect(store.workflowRun?.runId).toBe('wr_1')
  })
})
