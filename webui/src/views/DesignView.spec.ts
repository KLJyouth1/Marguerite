// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, reactive, type App } from 'vue'
import { createI18n } from 'vue-i18n'

import DesignView from './DesignView.vue'
import { createProject, normalizeProject, type Asset } from '../studio/model'
import en from '../locales/en.json'

const mocks = vi.hoisted(() => ({
  open: vi.fn(),
  close: vi.fn(),
  addStudioReference: vi.fn(),
  getProject: vi.fn(),
  replace: vi.fn(),
}))

const route = reactive<{ query: Record<string, string | null | (string | null)[]> }>({ query: {} })

vi.mock('vue-router', () => ({
  useRoute: () => route,
  useRouter: () => ({ replace: mocks.replace }),
}))

vi.mock('../studio/api', () => ({
  isRetryableStudioError: () => false,
  studioApi: { getProject: mocks.getProject },
}))

vi.mock('../design/store', async () => {
  const { ref } = await import('vue')
  return {
    useDesignStore: () => ({
      meta: ref(null),
      syncState: ref('idle'),
      busy: ref(false),
      conflicts: ref([]),
      undoStack: ref([]),
      redoStack: ref([]),
      crdt: { size: 0 },
      doc: ref({ artboards: [], layers: new Map() }),
      open: mocks.open,
      close: mocks.close,
      addStudioReference: mocks.addStudioReference,
      notify: vi.fn(),
      dismissConflict: vi.fn(),
    }),
  }
})

vi.mock('../design/components/DesignToolbar.vue', () => ({ default: { template: '<div />' } }))
vi.mock('../design/components/DesignLayerTree.vue', () => ({ default: { template: '<div />' } }))
vi.mock('../design/components/DesignAssets.vue', () => ({ default: { template: '<div />' } }))
vi.mock('../design/components/DesignCanvas.vue', () => ({ default: { template: '<div />' } }))
vi.mock('../design/components/DesignParticipants.vue', () => ({ default: { template: '<div />' } }))
vi.mock('../design/components/DesignInspector.vue', () => ({ default: { template: '<div />' } }))

const mounted: App[] = []

function imageAsset(): Asset {
  return {
    id: 'as_design',
    kind: 'image',
    name: '开场镜头.png',
    relPath: 'opening.png',
    bytes: 2048,
    sha256: 'a'.repeat(64),
    width: 1280,
    height: 720,
    createdAt: new Date().toISOString(),
    origin: 'generation',
    tags: [],
    text: '开场',
    lineage: {},
  }
}

function mount(): HTMLElement {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp(DesignView)
  app.use(createI18n({ legacy: false, locale: 'en', messages: { en } }))
  app.mount(host)
  mounted.push(app)
  return host
}

describe('DesignView · Studio asset deep link', () => {
  beforeEach(() => {
    route.query = {}
    mocks.open.mockReset().mockResolvedValue(undefined)
    mocks.close.mockReset()
    mocks.addStudioReference.mockReset().mockReturnValue('ref:studio:st_design:as_design')
    mocks.getProject.mockReset()
    mocks.replace.mockReset().mockImplementation(async ({ query }) => {
      route.query = query
    })
  })

  afterEach(() => {
    mounted.splice(0).forEach(app => app.unmount())
    document.body.replaceChildren()
    vi.restoreAllMocks()
  })

  it('设计文档打开后读取真实 Studio 资产，插入引用并消费查询参数', async () => {
    const project = normalizeProject(createProject('st_design'))
    const asset = imageAsset()
    project.assets = [asset]
    route.query = { project: project.id, asset: asset.id, keep: 'yes' }
    mocks.getProject.mockResolvedValue({ ok: true, project })

    const host = mount()

    await vi.waitFor(() => {
      expect(mocks.addStudioReference).toHaveBeenCalledWith({
        projectId: project.id,
        assetId: asset.id,
        name: asset.name,
        kind: asset.kind,
        width: asset.width,
        height: asset.height,
      })
    })
    expect(mocks.open.mock.invocationCallOrder[0]).toBeLessThan(mocks.getProject.mock.invocationCallOrder[0])
    expect(mocks.replace).toHaveBeenCalledWith({ query: { keep: 'yes' } })
    expect(route.query).toEqual({ keep: 'yes' })
    expect(host.querySelector('[data-studio-link-error]')).toBeNull()
  })

  it('查询参数不完整时显示可见错误，不请求项目或伪造图层', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {})
    route.query = { asset: 'as_design' }

    const host = mount()

    await vi.waitFor(() => {
      expect(host.querySelector('[data-studio-link-error]')?.textContent).toContain('incomplete or invalid')
    })
    expect(mocks.getProject).not.toHaveBeenCalled()
    expect(mocks.addStudioReference).not.toHaveBeenCalled()
    expect(mocks.replace).not.toHaveBeenCalled()
  })

  it('真实项目缺少目标资产时显示失败，不创建假图层或吞掉查询参数', async () => {
    vi.spyOn(console, 'error').mockImplementation(() => {})
    const project = normalizeProject(createProject('st_design'))
    route.query = { project: project.id, asset: 'as_missing' }
    mocks.getProject.mockResolvedValue({ ok: true, project })

    const host = mount()

    await vi.waitFor(() => {
      expect(host.querySelector('[data-studio-link-error]')?.textContent).toContain('Could not open the Studio asset')
    })
    expect(mocks.addStudioReference).not.toHaveBeenCalled()
    expect(mocks.replace).not.toHaveBeenCalled()
    expect(route.query).toEqual({ project: project.id, asset: 'as_missing' })
  })

  it('keepAlive 页面已打开时，新查询参数仍会触发同页资产引用', async () => {
    const project = normalizeProject(createProject('st_design'))
    project.assets = [imageAsset()]
    mocks.getProject.mockResolvedValue({ ok: true, project })
    mount()
    await vi.waitFor(() => expect(mocks.open).toHaveBeenCalledTimes(1))
    await vi.waitFor(() => expect(document.querySelector('[data-testid="design-boot"]')).toBeNull())

    route.query = { project: project.id, asset: 'as_design' }

    await vi.waitFor(() => expect(mocks.addStudioReference).toHaveBeenCalledTimes(1))
    expect(mocks.replace).toHaveBeenCalledWith({ query: {} })
  })
})
