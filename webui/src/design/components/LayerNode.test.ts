// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, type App } from 'vue'
import { createI18n } from 'vue-i18n'
import LayerNode from './LayerNode.vue'
import { emptyLayer, type MaterializedLayer } from '../types'
import en from '../../locales/en.json'

function layer(imageUrl: string): MaterializedLayer {
  return {
    ...emptyLayer({ id: 'ref:studio:st_1:as_1', parent: 'artboard:main', order: 'a0', kind: 'image', name: '镜头' }),
    imageUrl,
    text: '',
    textIds: [],
    depth: 1,
    childIds: [],
  }
}

function mount(imageUrl: string): { app: App; host: HTMLElement } {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp(LayerNode, {
    layerId: 'ref:studio:st_1:as_1',
    layers: new Map([['ref:studio:st_1:as_1', layer(imageUrl)]]),
    selected: [],
    hovered: null,
    preview: new Map(),
    sizePreview: null,
    rotatePreview: null,
    activeArtboard: 'artboard:main',
    handleLayerDown: vi.fn(),
  })
  app.use(createI18n({ legacy: false, locale: 'en', messages: { en } }))
  app.mount(host)
  return { app, host }
}

describe('LayerNode Studio media', () => {
  beforeEach(() => {
    document.body.replaceChildren()
  })

  afterEach(() => {
    vi.unstubAllGlobals()
    vi.restoreAllMocks()
  })

  it('resolves a stable Studio reference before binding the image source', async () => {
    const createObjectURL = vi.fn(() => 'blob:studio-layer')
    const revokeObjectURL = vi.fn()
    vi.stubGlobal('URL', { createObjectURL, revokeObjectURL })
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue(new Response(new Blob(['image'], { type: 'image/png' }))))

    const { app, host } = mount('studio://st_1/as_1')
    await vi.waitFor(() => {
      expect(host.querySelector('img')?.getAttribute('src')).toBe('blob:studio-layer')
    })
    expect(host.innerHTML).not.toContain('studio://st_1/as_1')
    app.unmount()
    expect(revokeObjectURL).toHaveBeenCalledWith('blob:studio-layer')
  })

  it('shows a visible media error instead of a broken Studio URL', async () => {
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue(new Response('missing', { status: 404 })))
    const { app, host } = mount('studio://st_1/as_missing')
    await vi.waitFor(() => {
      expect(host.querySelector('[data-media-error]')).not.toBeNull()
    })

    expect(host.querySelector('[data-media-error]')).not.toBeNull()
    expect(host.querySelector('[role="alert"]')?.textContent).toContain('Media failed to load')
    expect(host.querySelector('img')).toBeNull()
    app.unmount()
  })

  it('shows a visible error and releases the blob when image decoding fails', async () => {
    const createObjectURL = vi.fn(() => 'blob:undecodable')
    const revokeObjectURL = vi.fn()
    vi.stubGlobal('URL', { createObjectURL, revokeObjectURL })
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue(new Response(new Blob(['not an image'], { type: 'image/png' }))))
    const { app, host } = mount('studio://st_1/as_undecodable')
    await vi.waitFor(() => {
      expect(host.querySelector('img')?.getAttribute('src')).toBe('blob:undecodable')
    })

    host.querySelector('img')!.dispatchEvent(new Event('error'))

    await vi.waitFor(() => {
      expect(host.querySelector('[data-media-error]')).not.toBeNull()
      expect(host.querySelector('[role="alert"]')?.textContent).toContain('Media failed to load')
      expect(host.querySelector('img')).toBeNull()
    })
    expect(revokeObjectURL).toHaveBeenCalledWith('blob:undecodable')
    app.unmount()
  })

  it('keeps ordinary image URLs unchanged', async () => {
    const fetchMock = vi.fn()
    vi.stubGlobal('fetch', fetchMock)
    const { app, host } = mount('data:image/png;base64,AA==')
    await vi.waitFor(() => {
      expect(host.querySelector('img')?.getAttribute('src')).toBe('data:image/png;base64,AA==')
    })

    expect(host.querySelector('img')?.getAttribute('src')).toBe('data:image/png;base64,AA==')
    expect(fetchMock).not.toHaveBeenCalled()
    app.unmount()
  })
})
