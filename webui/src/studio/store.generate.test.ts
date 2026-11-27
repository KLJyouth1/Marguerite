// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'

const api = vi.hoisted(() => ({
  createJob: vi.fn(),
  capabilities: vi.fn(),
}))

vi.mock('./api', () => ({
  studioApi: {
    createJob: api.createJob,
    capabilities: api.capabilities,
    savePrompt: vi.fn(),
    retryJob: vi.fn(),
  },
  StudioApiError: class StudioApiError extends Error {},
}))

import { useStudioStore } from './store'
import { createProject, normalizeProject } from './model'

/**
 * 回归（审计 P0-3）：没有可用视频 provider 时，后端仍会收下 generation job，
 * 界面于是同屏出现「Submitted generation job …」与「Generation unavailable」。
 * 提交前必须按能力门禁拦住，且提示与能力横幅同源。
 */
describe('studio generate 能力门禁', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    api.createJob.mockReset()
  })
  afterEach(() => {
    vi.useRealTimers()
  })

  it('provider 不可用时不创建 job，并给出“生成不可用”提示', async () => {
    const store = useStudioStore()
    const project = normalizeProject(createProject('p0-3'))
    store.project = project
    const shot = project.shots[0]
    expect(shot).toBeTruthy()
    store.capabilities = { available: false } as unknown as typeof store.capabilities

    const ok = await store.generate(shot!.id)

    expect(ok).toBe(false)
    expect(api.createJob).not.toHaveBeenCalled()
    expect(String(store.notice || '')).toMatch(/generationUnavailable|unavailable|不可用/i)
  })
})
