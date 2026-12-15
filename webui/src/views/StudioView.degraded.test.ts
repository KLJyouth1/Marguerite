// @vitest-environment happy-dom
/**
 * StudioView 自己的行为：后端不可用时的降级空态、AI 对话胶囊的默认状态，以及灵动岛工具的互斥开合。
 * 子组件各自连着真实的作业与轮询，这里一律替换为空壳，只验证视图本身的取舍。
 */
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, h, nextTick, type App } from 'vue'
import { createI18n } from 'vue-i18n'
import { createPinia, type Pinia } from 'pinia'
import { createMemoryHistory, createRouter } from 'vue-router'
import en from '@/locales/en.json'
import { PANEL_CHOICE_KEY } from '@/studio/panel-default'

// 工厂写成不引用外部变量的自包含形式：vitest 会把 vi.mock 提升到导入之前。
vi.mock('@/studio/components/StudioScriptPanel.vue', () => ({ default: { render: () => null } }))
vi.mock('@/studio/components/StudioCanvas.vue', () => ({
  default: {
    setup: (_props: unknown, { emit }: { emit: (event: 'module', payload: { shotId: string; kind: string }) => void }) => () => h('div', ['generate', 'asset', 'canvas', 'continuity', 'sound'].map(kind =>
      h('button', { 'data-testid': `inspect-${kind}`, onClick: () => emit('module', { shotId: 'sh_1', kind }) }),
    )),
  },
}))
vi.mock('@/studio/components/StudioStagePanel.vue', () => ({ default: { render: () => null } }))
vi.mock('@/studio/components/StudioPromptPanel.vue', () => ({ default: { render: () => null } }))
vi.mock('@/studio/components/StudioAssetLibrary.vue', () => ({ default: { render: () => null } }))
vi.mock('@/studio/components/StudioWorkflowPanel.vue', () => ({ default: { render: () => null } }))
vi.mock('@/studio/components/StudioContinuityPanel.vue', () => ({ default: { render: () => null } }))
vi.mock('@/studio/components/StudioQualityPanel.vue', () => ({ default: { render: () => null } }))
vi.mock('@/studio/components/StudioSpecPanel.vue', () => ({ default: { render: () => null } }))
vi.mock('@/studio/components/StudioOperationsPanel.vue', () => ({ default: { render: () => null } }))
vi.mock('@/studio/components/StudioCopilotPanel.vue', () => ({ default: { render: () => null } }))
vi.mock('@/components/ContentSearchPanel.vue', () => ({ default: { render: () => null } }))

import StudioView from './StudioView.vue'
import { useStudioStore } from '@/studio/store'
import { createProject, type Asset } from '@/studio/model'

const SAME = 'The studio endpoint is unavailable'
const OTHER = 'Capabilities could not be loaded'

function occurrences(haystack: string, needle: string): number {
  return haystack.split(needle).length - 1
}

function stubViewport(narrow: boolean): void {
  Object.defineProperty(window, 'matchMedia', {
    configurable: true,
    writable: true,
    value: vi.fn().mockReturnValue({
      matches: narrow,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
    }),
  })
}

async function flush(): Promise<void> {
  for (let index = 0; index < 3; index += 1) {
    await new Promise(resolve => setTimeout(resolve, 0))
    await nextTick()
  }
}

let app: App | null = null
let pinia: Pinia | null = null
let activeRouter: ReturnType<typeof createRouter> | null = null

async function mountView(options: { narrow?: boolean; query?: Record<string, string>; project?: ReturnType<typeof createProject>; openProject?: (id: string) => Promise<boolean>; createProject?: () => Promise<null> } = {}): Promise<HTMLElement> {
  stubViewport(Boolean(options.narrow))
  pinia = createPinia()
  const store = useStudioStore(pinia)
  // 视图挂载时会调用 boot；这里的状态由各个用例直接给定，不让它去请求网关。
  store.boot = vi.fn(async () => undefined)
  if (options.project) store.project = options.project
  if (options.openProject) store.openProject = options.openProject
  if (options.createProject) store.createProject = options.createProject
  const router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/control/studio', component: StudioView },
      { path: '/engine', name: 'engine', component: { render: () => null } },
      { path: '/settings/provider', name: 'settings-provider', component: { render: () => null } },
    ],
  })
  activeRouter = router
  await router.push({ path: '/control/studio', query: options.query })
  await router.isReady()
  const el = document.createElement('div')
  document.body.appendChild(el)
  app = createApp(StudioView)
  app.use(pinia)
  app.use(createI18n({ legacy: false, locale: 'en', messages: { en } }))
  app.use(router)
  app.mount(el)
  await flush()
  return el
}

function text(el: HTMLElement): string {
  return el.textContent ?? ''
}

function createAsset(id: string): Asset {
  return {
    id,
    kind: 'image',
    name: id,
    relPath: `assets/${id}.png`,
    bytes: 1,
    sha256: 'a'.repeat(64),
    createdAt: '2026-11-24T00:00:00Z',
    origin: 'upload',
    tags: [],
    text: '',
    lineage: {},
  }
}

function copilotExpanded(el: HTMLElement): string | null {
  return el.querySelector('[data-testid="studio-toggle-copilot"]')?.getAttribute('aria-expanded') ?? null
}

function unmountCurrent(): void {
  app?.unmount()
  app = null
  pinia = null
  activeRouter = null
  document.body.innerHTML = ''
}

afterEach(unmountCurrent)

beforeEach(() => {
  sessionStorage.clear()
})

describe('StudioView degraded state', () => {
  it('says an identical failure once, in the empty state, not in a top banner', async () => {
    const el = await mountView()
    const store = useStudioStore(pinia!)
    store.bootPhase = 'failed'
    store.loadError = SAME
    store.capabilitiesError = SAME
    await flush()

    expect(el.querySelectorAll('[data-testid="studio-error"]')).toHaveLength(0)
    expect(occurrences(text(el), SAME)).toBe(1)
    expect(text(el.querySelector('[data-testid="studio-empty"]') as HTMLElement).includes(SAME)).toBe(true)
  })

  it('disables backend-dependent actions and points to the engine page', async () => {
    const el = await mountView()
    const store = useStudioStore(pinia!)
    store.bootPhase = 'failed'
    store.loadError = SAME
    store.capabilitiesError = SAME
    await flush()

    const newProject = [...el.querySelectorAll('button')].filter(
      button => button.textContent?.trim() === en.studio.view.newProject,
    )
    expect(newProject.length).toBeGreaterThanOrEqual(2)
    expect(newProject.every(button => button.disabled)).toBe(true)
    expect(newProject.every(button => button.title === en.studio.view.apiUnavailableHint)).toBe(true)

    const engine = el.querySelector('a[href="/engine"]')
    expect(engine?.textContent?.trim()).toBe(en.studio.view.engineStatusLink)
  })

  it('lists two different failures side by side, each once', async () => {
    const el = await mountView()
    const store = useStudioStore(pinia!)
    store.bootPhase = 'failed'
    store.loadError = SAME
    store.capabilitiesError = OTHER
    await flush()

    expect(el.querySelectorAll('[data-testid="studio-error"]')).toHaveLength(0)
    expect(occurrences(text(el), SAME)).toBe(1)
    expect(occurrences(text(el), OTHER)).toBe(1)
  })

  it('keeps a single alert banner when a project is open', async () => {
    const el = await mountView()
    const store = useStudioStore(pinia!)
    store.bootPhase = 'failed'
    store.loadError = SAME
    store.capabilitiesError = SAME
    store.project = createProject('open project')
    await flush()

    const banner = el.querySelectorAll('[data-testid="studio-error"]')
    expect(banner.length).toBe(1)
    expect(banner[0].getAttribute('role')).toBe('alert')
    expect(banner[0].querySelectorAll('p')).toHaveLength(1)
    expect(occurrences(text(el), SAME)).toBe(1)
    const toolbarNew = [...el.querySelectorAll<HTMLButtonElement>('.studio-toolbar__actions button.btn--ghost')]
      .find(button => button.textContent?.trim() === en.studio.view.newProject)
    expect(toolbarNew?.disabled).toBe(true)
    expect(toolbarNew?.getAttribute('aria-describedby')).toBe('studio-error')
  })
})

describe('StudioView explicit project link', () => {
  it('selects the linked asset when boot already opened the requested project', async () => {
    const project = { ...createProject('already open'), id: 'st_open', assets: [createAsset('as_1')] }
    const openProject = vi.fn<(id: string) => Promise<boolean>>().mockResolvedValue(true)
    await mountView({ query: { project: project.id, asset: 'as_1' }, project, openProject })
    const store = useStudioStore(pinia!)

    expect(openProject).not.toHaveBeenCalled()
    expect(store.project?.id).toBe('st_open')
    expect(store.selectedAssetId).toBe('as_1')
  })

  it('keeps a failed deep link visible and retryable without selecting its asset', async () => {
    const openProject = vi.fn<(id: string) => Promise<boolean>>()
      .mockRejectedValueOnce(new Error('project missing'))
      .mockImplementationOnce(async (id: string) => {
        useStudioStore(pinia!).project = { ...createProject('missing project'), id, assets: [createAsset('as_1')] }
        return true
      })
    const el = await mountView({ query: { project: 'st_missing', asset: 'as_1' }, openProject })
    const store = useStudioStore(pinia!)

    const alert = el.querySelector('[data-testid="studio-project-link-error"]')
    expect(alert?.textContent).toContain('st_missing')
    expect(store.selectedAssetId).toBe('')
    expect(activeRouter?.currentRoute.value.query).toMatchObject({ project: 'st_missing', asset: 'as_1' })

    el.querySelector<HTMLButtonElement>('[data-testid="studio-project-link-retry"]')!.click()
    await flush()

    expect(el.querySelector('[data-testid="studio-project-link-error"]')).toBeNull()
    expect(store.project?.id).toBe('st_missing')
    expect(store.selectedAssetId).toBe('as_1')
  })

  it('rejects an asset that does not belong to the linked project', async () => {
    const project = { ...createProject('valid project'), id: 'st_valid', assets: [createAsset('as_owned')] }
    const el = await mountView({ query: { project: project.id, asset: 'as_foreign' }, project })
    const store = useStudioStore(pinia!)

    const alert = el.querySelector('[data-testid="studio-project-link-error"]')
    expect(alert?.textContent).toContain('as_foreign')
    expect(alert?.textContent).toContain(project.id)
    expect(store.selectedAssetId).toBe('')
  })
})

describe('StudioView inspector routing', () => {
  it.each(['generate', 'asset', 'canvas'])('opens the prompt inspector for %s', async kind => {
    const el = await mountView({ narrow: true })
    useStudioStore(pinia!).project = createProject('routing')
    await flush()
    el.querySelector<HTMLButtonElement>('[data-testid="studio-toggle-inspector"]')!.click()
    await flush()
    el.querySelector<HTMLButtonElement>(`[data-testid="inspect-${kind}"]`)!.click()
    await flush()

    expect(el.querySelector('[data-testid="studio-tab-prompt"]')?.classList.contains('is-active')).toBe(true)
  })

  it.each(['continuity', 'sound'])('opens the stage inspector for %s', async kind => {
    const el = await mountView({ narrow: true })
    useStudioStore(pinia!).project = createProject('routing')
    await flush()
    el.querySelector<HTMLButtonElement>('[data-testid="studio-toggle-inspector"]')!.click()
    await flush()
    el.querySelector<HTMLButtonElement>(`[data-testid="inspect-${kind}"]`)!.click()
    await flush()

    expect(el.querySelector('[data-testid="studio-tab-stage"]')?.classList.contains('is-active')).toBe(true)
  })
})

describe('StudioView AI chat capsule', () => {
  it('stays collapsed by default once a project is open, on any viewport', async () => {
    for (const narrow of [false, true]) {
      const el = await mountView({ narrow })
      useStudioStore(pinia!).project = createProject(narrow ? 'narrow' : 'wide')
      await flush()
      expect(copilotExpanded(el)).toBe('false')
      expect(el.querySelector('[data-testid="studio-ai-card"]')).toBeNull()
      unmountCurrent()
    }
  })

  it('stays closed while the project API is failing', async () => {
    const el = await mountView()
    const store = useStudioStore(pinia!)
    store.bootPhase = 'failed'
    store.loadError = SAME
    store.project = createProject('degraded')
    await flush()
    expect(copilotExpanded(el)).toBe('false')
  })

  it('still opens when the user asks for it despite the failing API', async () => {
    const el = await mountView()
    const store = useStudioStore(pinia!)
    store.bootPhase = 'failed'
    store.loadError = SAME
    store.project = createProject('manual')
    await flush()
    el.querySelector('[data-testid="studio-toggle-copilot"]')?.dispatchEvent(new Event('click'))
    await flush()
    expect(copilotExpanded(el)).toBe('true')
    expect(el.querySelector('[data-testid="studio-ai-card"]')).not.toBeNull()
  })

  it('remembers the manual choice for the rest of the session', async () => {
    const first = await mountView()
    useStudioStore(pinia!).project = createProject('remembered')
    await flush()
    expect(copilotExpanded(first)).toBe('false')
    first.querySelector('[data-testid="studio-toggle-copilot"]')?.dispatchEvent(new Event('click'))
    await flush()
    expect(copilotExpanded(first)).toBe('true')
    expect(sessionStorage.getItem(PANEL_CHOICE_KEY)).toBe('open')

    unmountCurrent()
    const second = await mountView()
    // 没有项目时显示的是空态：既没有胶囊也没有卡片，记着「展开」也不挂载。
    expect(copilotExpanded(second)).toBeNull()
    expect(second.querySelector('[data-testid="studio-ai-card"]')).toBeNull()
    useStudioStore(pinia!).project = createProject('remembered')
    await flush()
    expect(copilotExpanded(second)).toBe('true')
    second.querySelector('[data-testid="studio-toggle-copilot"]')?.dispatchEvent(new Event('click'))
    await flush()
    expect(copilotExpanded(second)).toBe('false')
    expect(sessionStorage.getItem(PANEL_CHOICE_KEY)).toBe('closed')

    unmountCurrent()
    const third = await mountView()
    useStudioStore(pinia!).project = createProject('remembered')
    await flush()
    expect(copilotExpanded(third)).toBe('false')
  })

  it('hands focus back to the capsule when the card is collapsed', async () => {
    const el = await mountView()
    useStudioStore(pinia!).project = createProject('focus')
    await flush()
    el.querySelector<HTMLButtonElement>('[data-testid="studio-toggle-copilot"]')!.click()
    await flush()
    el.querySelector<HTMLButtonElement>('[data-testid="studio-toggle-copilot"]')!.click()
    await flush()
    expect(document.activeElement).toBe(el.querySelector('[data-testid="studio-toggle-copilot"]'))
  })
})

describe('StudioView island tools', () => {
  function tool(el: HTMLElement, id: string): HTMLButtonElement {
    return el.querySelector<HTMLButtonElement>(`[data-testid="${id}"]`)!
  }

  it('opens no tool by default and labels every tool in the island', async () => {
    const el = await mountView()
    useStudioStore(pinia!).project = createProject('island')
    await flush()
    expect(el.querySelectorAll('.studio-float')).toHaveLength(0)
    expect(el.querySelectorAll('.studio-sheet')).toHaveLength(0)

    // 文字标签而不是纯图标：拉片、资产这些入口要能一眼看见。
    const labels = [...el.querySelectorAll('.studio-island__label')].map(node => node.textContent?.trim())
    expect(labels).toEqual([
      en.studio.view.toolScript,
      en.studio.view.toolWorkflow,
      en.studio.view.toolContinuity,
      en.studio.view.breakdownTitle,
      en.studio.view.toolAssets,
      en.studio.view.toolInspector,
    ])
  })

  it('keeps one tool open at a time and closes it on a second click', async () => {
    const el = await mountView()
    useStudioStore(pinia!).project = createProject('island')
    await flush()

    tool(el, 'studio-island-script').click()
    await flush()
    expect(tool(el, 'studio-island-script').getAttribute('aria-pressed')).toBe('true')
    expect(el.querySelectorAll('.studio-float--left')).toHaveLength(1)

    // 工具互斥：开拉片底表时剧本板收起，画布不会被两块面板同时夹住。
    tool(el, 'studio-island-breakdown').click()
    await flush()
    expect(tool(el, 'studio-island-script').getAttribute('aria-pressed')).toBe('false')
    expect(el.querySelectorAll('.studio-float')).toHaveLength(0)
    expect(el.querySelectorAll('[data-testid="studio-breakdown-sheet"]')).toHaveLength(1)

    tool(el, 'studio-island-breakdown').click()
    await flush()
    expect(el.querySelectorAll('.studio-sheet')).toHaveLength(0)
    expect(el.querySelectorAll('.studio-float')).toHaveLength(0)
  })

  it('gives the assets sheet and the shot inspector their own island entry', async () => {
    const el = await mountView()
    useStudioStore(pinia!).project = createProject('island')
    await flush()

    tool(el, 'studio-island-assets').click()
    await flush()
    expect(el.querySelectorAll('[data-testid="studio-assets-sheet"]')).toHaveLength(1)

    tool(el, 'studio-island-continuity').click()
    await flush()
    expect(el.querySelectorAll('[data-testid="studio-assets-sheet"]')).toHaveLength(0)

    tool(el, 'studio-toggle-inspector').click()
    await flush()
    expect(el.querySelectorAll('.studio-float--right')).toHaveLength(1)
    expect(el.querySelector('[data-testid="studio-tab-stage"]')?.classList.contains('is-active')).toBe(true)

    tool(el, 'studio-close-inspector').click()
    await flush()
    expect(el.querySelectorAll('.studio-float--right')).toHaveLength(0)
  })

  it('keeps the AI chat independent of the open tool', async () => {
    const el = await mountView()
    useStudioStore(pinia!).project = createProject('island')
    await flush()
    tool(el, 'studio-island-assets').click()
    await flush()
    tool(el, 'studio-toggle-copilot').dispatchEvent(new Event('click'))
    await flush()
    expect(el.querySelectorAll('[data-testid="studio-assets-sheet"]')).toHaveLength(1)
    expect(copilotExpanded(el)).toBe('true')

    // 收回胶囊不改变当前工具。
    tool(el, 'studio-toggle-copilot').dispatchEvent(new Event('click'))
    await flush()
    expect(copilotExpanded(el)).toBe('false')
    expect(el.querySelectorAll('[data-testid="studio-assets-sheet"]')).toHaveLength(1)
  })
})

describe('StudioView ?new=1 CTA flag (M-3)', () => {
  it('creates one project on mount and strips the flag so a refresh does not create another', async () => {
    const createProject = vi.fn(async () => null)
    await mountView({ query: { new: '1' }, createProject })
    expect(createProject).toHaveBeenCalledTimes(1)
    expect(activeRouter?.currentRoute.value.query.new).toBeUndefined()
  })

  it('consumes a CTA push of ?new=1 while already on /studio (route reuse, no reload)', async () => {
    await mountView()
    const store = useStudioStore(pinia!)
    const createProject = vi.fn(async () => null)
    store.createProject = createProject
    // rail CTA 在已处于 /studio 时再推一次 ?new=1：组件复用，onMounted 不重跑。
    await activeRouter!.push({ path: '/control/studio', query: { new: '1' } })
    await flush()
    expect(createProject).toHaveBeenCalledTimes(1)
    expect(activeRouter?.currentRoute.value.query.new).toBeUndefined()
  })

  it('keeps the failure notice and still strips the dirty flag when creation fails', async () => {
    const createProject = vi.fn(async () => {
      throw new Error('create failed')
    })
    const el = await mountView({ query: { new: '1' }, createProject })
    const store = useStudioStore(pinia!)
    expect(store.notice).toContain('create failed')
    expect(activeRouter?.currentRoute.value.query.new).toBeUndefined()
    expect(el.textContent).toContain('create failed')
  })
})

describe('StudioView generation status badge (S-2)', () => {
  const limits = {
    aspectRatio: '16:9',
    nativeSize: '1280x720',
    clipSeconds: 10,
    durationAdvisory: false,
    aspectAdvisory: false,
    note: '',
  }

  it('opens a popover with the real reason and a model-service settings link', async () => {
    const el = await mountView({ project: createProject('badge') })
    const store = useStudioStore(pinia!)
    store.capabilities = { available: false, reason: 'NO_PROVIDER_CONFIGURED', limits, quota: null, quotaError: '' }
    await flush()

    const badge = el.querySelector<HTMLButtonElement>('[data-testid="studio-generation-status"]')!
    expect(badge).not.toBeNull()
    expect(badge.getAttribute('aria-expanded')).toBe('false')
    expect(badge.getAttribute('title')).toBe('NO_PROVIDER_CONFIGURED')
    expect(el.querySelector('[data-testid="studio-generation-status-pop"]')).toBeNull()

    badge.click()
    await flush()
    const pop = el.querySelector('[data-testid="studio-generation-status-pop"]')!
    expect(pop).not.toBeNull()
    expect(pop.textContent).toContain('NO_PROVIDER_CONFIGURED')
    const link = pop.querySelector<HTMLAnchorElement>('[data-testid="studio-generation-settings"]')!
    expect(link.getAttribute('href')).toBe('/settings/provider')
    expect(link.textContent?.trim()).toBe(en.settings.rail.provider)
    expect(badge.getAttribute('aria-expanded')).toBe('true')
  })

  it('falls back honestly when reason is empty and closes on Escape', async () => {
    const el = await mountView({ project: createProject('badge') })
    const store = useStudioStore(pinia!)
    store.capabilities = { available: false, reason: '', limits, quota: null, quotaError: '' }
    store.capabilitiesError = 'Capabilities could not be loaded'
    await flush()

    const badge = el.querySelector<HTMLButtonElement>('[data-testid="studio-generation-status"]')!
    // title 不再解析为空串：回落到能力接口报错。
    expect(badge.getAttribute('title')).toBe('Capabilities could not be loaded')
    badge.click()
    await flush()
    const pop = el.querySelector('[data-testid="studio-generation-status-pop"]')!
    expect(pop.textContent).toContain('Capabilities could not be loaded')

    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    await flush()
    expect(el.querySelector('[data-testid="studio-generation-status-pop"]')).toBeNull()
    expect(badge.getAttribute('aria-expanded')).toBe('false')
  })
})
