// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import { renderArtboardPng } from './export'
import { DEFAULT_TOKENS, emptyLayer, type MaterializedDoc, type MaterializedLayer } from './types'

function documentWithImage(imageUrl: string): { doc: MaterializedDoc; sources: string[]; drawImage: ReturnType<typeof vi.fn> } {
  const sources: string[] = []
  class FakeImage {
    crossOrigin = ''
    onload: (() => void) | null = null
    onerror: (() => void) | null = null
    private source = ''

    set src(value: string) {
      this.source = value
      sources.push(value)
      queueMicrotask(() => this.onload?.())
    }

    get src(): string {
      return this.source
    }
  }

  const drawImage = vi.fn()
  const context = {
    scale: vi.fn(),
    fillRect: vi.fn(),
    save: vi.fn(),
    restore: vi.fn(),
    beginPath: vi.fn(),
    rect: vi.fn(),
    moveTo: vi.fn(),
    lineTo: vi.fn(),
    arcTo: vi.fn(),
    closePath: vi.fn(),
    clip: vi.fn(),
    drawImage,
  }
  vi.stubGlobal('Image', FakeImage)
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(context as never)
  vi.spyOn(HTMLCanvasElement.prototype, 'toBlob').mockImplementation(callback => {
    callback(new Blob(['png'], { type: 'image/png' }))
  })

  const layer: MaterializedLayer = {
    ...emptyLayer({
      id: 'image:studio',
      parent: 'artboard:main',
      order: 'a0',
      kind: 'image',
      name: 'Studio image',
      width: 100,
      height: 50,
    }),
    imageUrl,
    text: '',
    textIds: [],
    depth: 1,
    childIds: [],
  }
  const artboard = {
    id: 'artboard:main',
    name: 'Main',
    x: 0,
    y: 0,
    width: 200,
    height: 100,
    background: 'transparent',
    order: 'a0',
  }
  return {
    doc: {
      artboards: [artboard],
      layers: new Map([[layer.id, layer]]),
      children: new Map([[artboard.id, [layer.id]]]),
      tokens: DEFAULT_TOKENS,
    },
    sources,
    drawImage,
  }
}

describe('Design PNG export · Studio media', () => {
  beforeEach(() => {
    vi.stubGlobal('sessionStorage', { getItem: vi.fn(() => 'export-token') })
  })

  afterEach(() => {
    vi.unstubAllGlobals()
    vi.restoreAllMocks()
  })

  it('认证解析 Studio 媒体，绘制 blob，并在导出后释放', async () => {
    const createObjectURL = vi.fn(() => 'blob:studio-export')
    const revokeObjectURL = vi.fn()
    const fetchMock = vi.fn().mockResolvedValue(new Response(new Blob(['image'], { type: 'image/png' })))
    vi.stubGlobal('URL', { createObjectURL, revokeObjectURL })
    vi.stubGlobal('fetch', fetchMock)
    const { doc, sources, drawImage } = documentWithImage('studio://st_1/as_1')

    const result = await renderArtboardPng(doc, 'artboard:main', { scale: 1, transparent: true })

    expect(fetchMock).toHaveBeenCalledWith('/api/studio/media/st_1/as_1', {
      credentials: 'same-origin',
      headers: { Authorization: 'Bearer export-token' },
    })
    expect(sources).toEqual(['blob:studio-export'])
    expect(drawImage).toHaveBeenCalledTimes(1)
    expect(revokeObjectURL).toHaveBeenCalledWith('blob:studio-export')
    expect(result.skippedImages).toBe(0)
    expect(result.blob.type).toBe('image/png')
  })

  it('Studio 媒体解析失败时计入跳过，不把稳定引用直接交给 Image', async () => {
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue(new Response('unavailable', { status: 503 })))
    vi.spyOn(console, 'error').mockImplementation(() => {})
    const { doc, sources, drawImage } = documentWithImage('studio://st_1/as_missing')

    const result = await renderArtboardPng(doc, 'artboard:main', { scale: 1, transparent: true })

    expect(sources).toEqual([])
    expect(drawImage).not.toHaveBeenCalled()
    expect(result.skippedImages).toBe(1)
    expect(result.blob.type).toBe('image/png')
  })

  it('普通图片地址保持原样，不触发 Studio 认证请求或 blob 回收', async () => {
    const fetchMock = vi.fn()
    const revokeObjectURL = vi.fn()
    vi.stubGlobal('fetch', fetchMock)
    vi.stubGlobal('URL', { createObjectURL: vi.fn(), revokeObjectURL })
    const { doc, sources } = documentWithImage('data:image/png;base64,AA==')

    const result = await renderArtboardPng(doc, 'artboard:main', { scale: 1, transparent: true })

    expect(fetchMock).not.toHaveBeenCalled()
    expect(sources).toEqual(['data:image/png;base64,AA=='])
    expect(revokeObjectURL).not.toHaveBeenCalled()
    expect(result.skippedImages).toBe(0)
  })
})
