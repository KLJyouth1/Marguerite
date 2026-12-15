import { afterEach, describe, expect, it, vi } from 'vitest'
import { studioApi } from './api'

afterEach(() => {
  vi.unstubAllGlobals()
})

describe('studioApi.saveProject revision contract', () => {
  it('body 携带 baseRevision；409 保留服务端 currentRevision', async () => {
    const calls: { url: string; init: RequestInit }[] = []
    vi.stubGlobal('fetch', vi.fn(async (url: string, init: RequestInit) => {
      calls.push({ url: String(url), init })
      return {
        ok: false,
        status: 409,
        text: async () => JSON.stringify({
          ok: false,
          error: 'REVISION_CONFLICT',
          currentRevision: 9,
        }),
      }
    }))

    await expect(studioApi.saveProject({ id: 'st_aa' } as never, 4)).rejects.toMatchObject({
      name: 'StudioApiError',
      status: 409,
      currentRevision: 9,
    })
    expect(calls[0].url).toBe('/api/studio/projects/st_aa')
    expect(calls[0].init.method).toBe('PUT')
    expect(JSON.parse(String(calls[0].init.body)).baseRevision).toBe(4)
  })
})
