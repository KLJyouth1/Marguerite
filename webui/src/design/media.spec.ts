import { afterEach, describe, expect, it, vi } from 'vitest'
import { parseStudioAssetRef, releaseLayerMedia, resolveLayerMedia } from './media'

afterEach(() => {
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
})

describe('Studio asset media references', () => {
  it('accepts only a stable reference without credentials or URL parameters', () => {
    expect(parseStudioAssetRef('studio://st_abc123/as_1')).toEqual({
      projectId: 'st_abc123',
      assetId: 'as_1',
    })
    expect(parseStudioAssetRef('studio://st_abc123/as_1?token=secret')).toBeNull()
    expect(parseStudioAssetRef('studio://user:secret@st_abc123/as_1')).toBeNull()
    expect(parseStudioAssetRef('https://example.invalid/a.png')).toBeNull()
  })

  it('authenticates without putting the token in the persisted URL', async () => {
    const createObjectURL = vi.fn(() => 'blob:studio-1')
    const revokeObjectURL = vi.fn()
    const fetchMock = vi.fn().mockResolvedValue(new Response(new Blob(['image'], { type: 'image/png' })))
    vi.stubGlobal('URL', { createObjectURL, revokeObjectURL })
    vi.stubGlobal('fetch', fetchMock)
    vi.stubGlobal('sessionStorage', { getItem: vi.fn(() => 'test-token') })

    const resolved = await resolveLayerMedia('studio://st_abc123/as_1')

    expect(resolved).toBe('blob:studio-1')
    expect(fetchMock).toHaveBeenCalledWith(
      '/api/studio/media/st_abc123/as_1',
      expect.objectContaining({
        credentials: 'same-origin',
        headers: { Authorization: 'Bearer test-token' },
      }),
    )
    expect(fetchMock.mock.calls[0][0]).not.toContain('token')
    releaseLayerMedia(resolved)
    expect(revokeObjectURL).toHaveBeenCalledWith('blob:studio-1')
    releaseLayerMedia(resolved)
    expect(revokeObjectURL).toHaveBeenCalledTimes(1)
  })

  it('returns ordinary image URLs unchanged and never revokes them', async () => {
    const revokeObjectURL = vi.fn()
    vi.stubGlobal('URL', { revokeObjectURL })
    const source = 'data:image/png;base64,AA=='

    expect(await resolveLayerMedia(source)).toBe(source)
    releaseLayerMedia(source)
    expect(revokeObjectURL).not.toHaveBeenCalled()
  })

  it('rejects failed media responses instead of returning an unusable URL', async () => {
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue(new Response('missing', { status: 404 })))

    await expect(resolveLayerMedia('studio://st_1/as_missing')).rejects.toThrow('404')
  })
})
