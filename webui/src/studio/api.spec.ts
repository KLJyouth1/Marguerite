/**
 * 选片 REST 契约：URL/方法/body 是前后端唯一约定，写错不会报错、只会静默选不上。
 */
import { afterEach, describe, expect, it, vi } from 'vitest'
import { studioApi } from './api'

function stubFetch(body: unknown, status = 200) {
  const calls: { url: string; init: RequestInit }[] = []
  vi.stubGlobal(
    'fetch',
    vi.fn(async (url: string, init: RequestInit) => {
      calls.push({ url: String(url), init })
      return { ok: status >= 200 && status < 300, status, text: async () => JSON.stringify(body) }
    }),
  )
  return calls
}

afterEach(() => {
  vi.unstubAllGlobals()
})

describe('studioApi.selectClip', () => {
  it('选片：POST 到该镜头的 selected-clip，body 只带 assetId', async () => {
    const calls = stubFetch({ ok: true, shotId: 'sh_1', selectedClipAssetId: 'as_1' })
    const res = await studioApi.selectClip('st_aa', 'sh_1', 'as_1')

    expect(calls).toHaveLength(1)
    expect(calls[0].url).toBe('/api/studio/projects/st_aa/shots/sh_1/selected-clip')
    expect(calls[0].init.method).toBe('POST')
    expect(JSON.parse(String(calls[0].init.body))).toEqual({ assetId: 'as_1' })
    expect(res.selectedClipAssetId).toBe('as_1')
  })

  it('清除：assetId 为 null 时发 clear:true（后端删字段，不写 null）', async () => {
    const calls = stubFetch({ ok: true, shotId: 'sh_1', selectedClipAssetId: null })
    await studioApi.selectClip('st_aa', 'sh_1', null)
    expect(JSON.parse(String(calls[0].init.body))).toEqual({ clear: true })
  })

  it('错误：后端 400 时抛 StudioApiError 并保留状态码与后端文案', async () => {
    stubFetch({ error: '只有视频资产能被选为成片' }, 400)
    await expect(studioApi.selectClip('st_aa', 'sh_1', 'as_img')).rejects.toMatchObject({
      name: 'StudioApiError',
      status: 400,
      message: '只有视频资产能被选为成片',
    })
  })
})

describe('studioApi operations contracts', () => {
  it('gets typed project metrics and embedded cost report', async () => {
    const body = {
      ok: true,
      projectId: 'st_aa',
      metrics: { jobs: { total: 3 } },
      notes: [],
      cost: { spentUsd: 1.25 },
    }
    const calls = stubFetch(body)
    const res = await studioApi.getMetrics('st_aa')
    expect(calls[0].url).toBe('/api/studio/projects/st_aa/metrics')
    expect(calls[0].init.method).toBeUndefined()
    expect(res.cost?.spentUsd).toBe(1.25)
  })

  it('gets effective shot budget, gate and circuit for the selected shot', async () => {
    const body = { ok: true, budget: { shotMaxAttempts: 3 }, gate: null, circuit: null }
    const calls = stubFetch(body)
    const res = await studioApi.getBudget('st_aa', 'sh_1')
    expect(calls[0].url).toBe('/api/studio/projects/st_aa/budget?shotId=sh_1')
    expect(res.shotId).toBeUndefined()
    expect(res.gate).toBeNull()
  })

  it('starts workflow run with shots/resume/maxRequeues only', async () => {
    const calls = stubFetch({ ok: true, runId: 'wr_1', resumed: false, status: 'running', note: '' }, 202)
    const res = await studioApi.runWorkflow('st_aa', {
      shots: ['sh_1'], resumeRunId: 'wr_old', maxRequeues: 2,
    })
    expect(calls[0].url).toBe('/api/studio/projects/st_aa/workflow/run')
    expect(calls[0].init.method).toBe('POST')
    expect(JSON.parse(String(calls[0].init.body))).toEqual({
      shots: ['sh_1'], resumeRunId: 'wr_old', maxRequeues: 2,
    })
    expect(res.runId).toBe('wr_1')
  })

  it('uses force for explicit budget override and retains backend rejection details', async () => {
    const calls = stubFetch({
      ok: false,
      error: 'RETRY_BUDGET_EXCEEDED',
      message: '镜头尝试次数已达上限（第 3 次）',
      budget: { allowed: false, level: 'shot', used: 3, limit: 3 },
    }, 409)
    await expect(studioApi.retryJob('jb_1', 'st_aa')).rejects.toMatchObject({
      status: 409,
      backendCode: 'RETRY_BUDGET_EXCEEDED',
      budgetGate: { allowed: false, level: 'shot' },
    })
    expect(calls[0].url).toBe('/api/studio/jobs/jb_1/retry?projectId=st_aa')
  })
})

describe('studioApi 失败归因', () => {
  it('501 → endpoint_unsupported，不再谎报「侧车未运行」', async () => {
    stubFetch({ ok: false, error: 'not_implemented', message: '该 REST 端点未实现' }, 501)
    await expect(studioApi.listProjects()).rejects.toMatchObject({
      name: 'StudioApiError',
      status: 501,
      code: 'endpoint_unsupported',
      endpoint: '/api/studio/projects',
    })
  })

  it('401 → unauthorized，保留端点便于定位', async () => {
    stubFetch({ error: 'unauthorized' }, 401)
    await expect(studioApi.capabilities()).rejects.toMatchObject({
      status: 401,
      code: 'unauthorized',
      endpoint: '/api/studio/capabilities',
    })
  })

  it('502 → sidecar_unreachable（侧车在线但网关没拿到有效响应）', async () => {
    stubFetch({ error: 'bad_gateway' }, 502)
    await expect(studioApi.capabilities()).rejects.toMatchObject({
      status: 502,
      code: 'sidecar_unreachable',
    })
  })

  it('fetch 本身抛错 → gateway_unreachable（status 0）', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
    vi.stubGlobal(
      'fetch',
      vi.fn(async () => {
        throw new TypeError('fetch failed')
      }),
    )
    await expect(studioApi.listProjects()).rejects.toMatchObject({
      name: 'StudioApiError',
      status: 0,
      code: 'gateway_unreachable',
      endpoint: '/api/studio/projects',
    })
    warn.mockRestore()
  })
})
