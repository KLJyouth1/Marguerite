// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick, type App } from 'vue'
import { createI18n } from 'vue-i18n'
import { createPinia, getActivePinia, setActivePinia } from 'pinia'
import StudioAssetLibrary from './StudioAssetLibrary.vue'
import { useStudioStore } from '../store'
import { createProject, normalizeProject, type Asset } from '../model'
import en from '../../locales/en.json'

const routerPush = vi.hoisted(() => vi.fn().mockResolvedValue(undefined))
vi.mock('vue-router', () => ({ useRouter: () => ({ push: routerPush }) }))

function mount(): { app: App; el: HTMLElement } {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(StudioAssetLibrary)
  app.use(getActivePinia()!)
  app.use(createI18n({ legacy: false, locale: 'en', messages: { en } }))
  app.mount(el)
  return { app, el }
}

function videoAsset(id: string, shotId: string): Asset {
  return {
    id,
    kind: 'video',
    name: `${id}.mp4`,
    relPath: `${id}.mp4`,
    bytes: 1024,
    sha256: 'f'.repeat(64),
    durationSec: 5,
    createdAt: new Date().toISOString(),
    origin: 'generation',
    tags: [],
    text: 'ferry',
    lineage: { shotId },
  }
}

describe('StudioAssetLibrary 空态与选片徽章', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    document.body.replaceChildren()
    routerPush.mockReset().mockResolvedValue(undefined)
  })

  it('检索失败时如实报「检索失败」，不谎报「还没有资产」', async () => {
    const store = useStudioStore()
    const project = normalizeProject(createProject('p'))
    project.assets = [videoAsset('a1', project.shots[0].id)]
    store.project = project
    store.searchQuery = 'ferry'
    store.searchResults = []
    store.searchError = 'HTTP 502'
    const { app, el } = mount()
    await nextTick()
    const text = el.textContent || ''
    expect(text).toContain('Search failed')
    expect(text).toContain('HTTP 502')
    expect(text).not.toContain('No assets yet')
    app.unmount()
  })

  it('真空库（无检索）才显示「还没有资产」', async () => {
    const store = useStudioStore()
    store.project = normalizeProject(createProject('p'))
    store.searchQuery = ''
    store.searchError = ''
    const { app, el } = mount()
    await nextTick()
    expect(el.textContent || '').toContain('No assets yet')
    app.unmount()
  })

  it('选中的真实资产可深链接到既有设计页，并携带项目与资产 id', async () => {
    routerPush.mockClear()
    const store = useStudioStore()
    const project = normalizeProject(createProject('st_link'))
    const asset = videoAsset('as_link', project.shots[0].id)
    project.assets = [asset]
    store.project = project
    store.selectedAssetId = asset.id
    const { app, el } = mount()
    await nextTick()

    const button = el.querySelector('[data-testid="studio-open-in-design"]') as HTMLButtonElement
    expect(button).not.toBeNull()
    expect(button.textContent).toContain('Open in Design')
    button.click()
    await nextTick()

    expect(routerPush).toHaveBeenCalledWith({
      name: 'design',
      query: { project: project.id, asset: asset.id },
    })
    app.unmount()
  })

  it('shows a visible error when Design navigation fails', async () => {
    const error = vi.spyOn(console, 'error').mockImplementation(() => {})
    routerPush.mockRejectedValueOnce(new Error('design unavailable'))
    const store = useStudioStore()
    const project = normalizeProject(createProject('st_link_error'))
    const asset = videoAsset('as_link_error', project.shots[0].id)
    project.assets = [asset]
    store.project = project
    store.selectedAssetId = asset.id
    const { app, el } = mount()
    await nextTick()

    el.querySelector<HTMLButtonElement>('[data-testid="studio-open-in-design"]')!.click()
    await vi.waitFor(() => {
      expect(el.querySelector('[data-testid="studio-design-link-error"]')?.textContent).toContain('design unavailable')
    })
    expect(el.querySelector('[data-testid="studio-design-link-error"]')?.getAttribute('role')).toBe('alert')
    expect(error).toHaveBeenCalled()
    app.unmount()
  })

  it('被选为成片的资产显示选片徽章', async () => {
    const store = useStudioStore()
    const project = normalizeProject(createProject('p'))
    const asset = videoAsset('a1', project.shots[0].id)
    project.assets = [asset]
    project.shots[0].selectedClipAssetId = asset.id
    store.project = project
    const { app, el } = mount()
    await nextTick()
    expect(el.querySelector('.asset__clip')).not.toBeNull()
    app.unmount()
  })

  it('检索无结果报「No matches」，不谎报空库，也不给空库引导', async () => {
    const store = useStudioStore()
    const project = normalizeProject(createProject('p'))
    project.assets = [videoAsset('a1', project.shots[0].id)]
    store.project = project
    store.searchQuery = 'zzz-no-match'
    store.searchResults = []
    store.searchError = ''
    const { app, el } = mount()
    await nextTick()
    const text = el.textContent || ''
    expect(text).toContain('No matches')
    expect(text).not.toContain('No assets yet')
    expect(el.querySelector('[data-testid="studio-assets-load-case"]')).toBeNull()
    app.unmount()
  })

  it('真空库给可点的验收样例引导；卡片可键盘选中', async () => {
    const store = useStudioStore()
    const project = normalizeProject(createProject('p'))
    store.project = project
    const { app, el } = mount()
    await nextTick()
    const guide = el.querySelector('[data-testid="studio-assets-load-case"]') as HTMLButtonElement
    expect(guide).not.toBeNull()
    expect(guide.disabled).toBe(false)
    app.unmount()

    document.body.replaceChildren()
    const asset = videoAsset('a1', project.shots[0].id)
    project.assets = [asset]
    const second = mount()
    await nextTick()
    const card = second.el.querySelector('[data-testid="studio-asset-card"]') as HTMLElement
    expect(card.getAttribute('role')).toBe('button')
    expect(card.getAttribute('aria-pressed')).toBe('false')
    card.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))
    await nextTick()
    expect(store.selectedAssetId).toBe('a1')
    expect(card.getAttribute('aria-pressed')).toBe('true')
    second.app.unmount()
  })
})