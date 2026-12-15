// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick, reactive, ref, type App } from 'vue'
import { createPinia } from 'pinia'
import i18n from '@/i18n'

let section: ReturnType<typeof ref<string>>
let routeState: { params: { section?: string }, hash: string }
let routerMock: Record<string, unknown>
const noop = vi.fn()

vi.mock('@/composables/setup/useSetupCatalog', () => ({
  SETTINGS_SECTIONS: [
    { id: 'behavior', label: 'Behavior', icon: 'chat', client: false, desktopOnly: false, group: 'preferences' },
    { id: 'advanced', label: 'Advanced', icon: 'gauge', client: true, desktopOnly: false, group: 'preferences' },
    { id: 'memory', label: 'Memory', icon: 'user', client: true, desktopOnly: false, group: 'preferences' },
  ],
  useSetupCatalog: () => new Proxy({
    section,
    setSection: (value: string) => { section.value = value },
    loaded: ref(true),
    providerPanel: ref({ runtimeProviders: [] }),
    behaviorPanel: ref({ autoSessionTitles: false, statusText: '' }),
    privacyPanel: ref({}),
    modelStrategyPanel: ref({}),
    presetPanel: ref(null),
    capabilitiesPanel: ref({}),
    configPath: ref(''),
    configIsolated: ref(false),
    selectInitialSection: noop,
    sectionStatus: () => ({ label: 'Ready', tone: 'is-ok' }),
    sectionDirty: () => false,
    dirtySections: ref([]),
    hasUnsavedChanges: ref(false),
    saveAllPending: ref(false),
    providerSavePending: ref(false),
    providerDraftDirty: ref(false),
    hasPendingSettingsWrite: ref(false),
  }, {
    get(target, key) {
      if (key in target) return target[key as keyof typeof target]
      return noop
    },
  }),
}))

vi.mock('vue-router', () => ({
  useRoute: () => routeState,
  useRouter: () => routerMock,
}))
vi.mock('@/composables/useConfirm', () => ({
  useConfirm: () => ({ confirm: vi.fn(async () => true), confirmState: ref(null) }),
}))
vi.mock('@/platform', () => ({
  usePlatform: () => ({ capabilities: { isDesktop: false } }),
}))
// Keep this test about search/navigation rather than RPC-heavy panel internals.
vi.mock('@/components/settings/SettingsAdvancedPanel.vue', () => ({
  default: {
    emits: ['open-data-maintenance', 'open-agent-configuration'],
    template: '<section><button type="button" data-testid="advanced-data-maintenance">Data maintenance</button></section>',
  },
}))
vi.mock('@/components/settings/SettingsMemoryPanel.vue', () => ({ default: { template: '<section />' } }))
vi.mock('@/components/settings/CrossProjectMemoryPanel.vue', () => ({ default: { template: '<section />' } }))
vi.mock('@/components/settings/KnowledgeBasePanel.vue', () => ({
  default: { template: '<section data-testid="settings-knowledge-base"><h3>Knowledge base</h3></section>' },
}))
vi.mock('@/components/settings/MemoryLayersPanel.vue', () => ({ default: { template: '<section />' } }))
vi.mock('@/components/settings/ProfileCard.vue', () => ({ default: { template: '<section />' } }))
vi.mock('@/components/settings/ExpertsPanel.vue', () => ({ default: { template: '<section />' } }))
vi.mock('@/components/settings/AssistantPanel.vue', () => ({ default: { template: '<section />' } }))
vi.mock('@/components/settings/SessionRefsPanel.vue', () => ({ default: { template: '<section />' } }))
vi.mock('@/components/settings/SessionPersonaPanel.vue', () => ({ default: { template: '<section />' } }))
vi.mock('@/components/settings/BriefProfilesPanel.vue', () => ({ default: { template: '<section />' } }))

let app: App | null = null

beforeEach(() => {
  vi.clearAllMocks()
  i18n.global.locale.value = 'en'
  section = ref('behavior')
  routeState = reactive({ params: { section: 'behavior' }, hash: '' })
  routerMock = {
    options: { history: { state: { back: '/sessions' } } },
    replace: vi.fn(async (to: { path: string }) => {
      routeState.params.section = to.path.split('/').pop()
      return undefined
    }),
    push: vi.fn(async () => undefined),
    beforeEach: vi.fn(() => vi.fn()),
  }
  Object.defineProperty(window, 'matchMedia', {
    configurable: true,
    value: vi.fn(() => ({
      matches: false,
      addEventListener: vi.fn(),
      removeEventListener: vi.fn(),
    })),
  })
  Object.defineProperty(HTMLElement.prototype, 'scrollIntoView', {
    configurable: true,
    value: vi.fn(),
  })
  Object.defineProperty(HTMLElement.prototype, 'scrollTo', {
    configurable: true,
    value: vi.fn(),
  })
})

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
})

async function mountDialog() {
  document.body.innerHTML = ''
  const { default: SettingsDialog } = await import('./SettingsDialog.vue')
  const host = document.createElement('div')
  document.body.appendChild(host)
  app = createApp(SettingsDialog)
  app.use(createPinia())
  app.use(i18n)
  app.mount(host)
  await nextTick()
  await nextTick()
  return document.body
}

function setSearch(el: HTMLElement, value: string) {
  const input = el.querySelector<HTMLInputElement>('[data-testid="settings-search-input"]')!
  input.value = value
  input.dispatchEvent(new Event('input', { bubbles: true }))
  return input
}

describe('SettingsDialog in-panel search and deep links', () => {
  it('searches a real notification control, navigates to its section and focuses the target', async () => {
    const el = await mountDialog()
    const input = setSearch(el, 'notification')
    await nextTick()

    const result = el.querySelector<HTMLButtonElement>('[data-testid="settings-search-result-group-notifications"]')
    expect(result?.textContent).toContain('Turn-ended desktop notification')
    input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }))
    await nextTick()
    await nextTick()

    expect(section.value).toBe('behavior')
    expect(routerMock.replace).toHaveBeenCalledWith({
      path: '/settings/behavior',
      hash: '#group-notifications',
    })
    const target = el.querySelector<HTMLInputElement>('[data-testid="turn_end_notify"]')
    expect(target).not.toBeNull()
    await vi.waitFor(() => {
      expect(document.activeElement).toBe(target)
      expect(target?.scrollIntoView).toHaveBeenCalled()
    })
  })

  it('shows a visible empty result with a working clear action', async () => {
    const el = await mountDialog()
    setSearch(el, 'no-such-setting-zzz')
    await nextTick()

    expect(el.querySelector('[data-testid="settings-search-empty"]')?.textContent)
      .toContain('No matching settings')
    const clear = el.querySelector<HTMLButtonElement>('[data-testid="settings-search-empty-clear"]')
    expect(clear).not.toBeNull()
    clear!.click()
    await nextTick()
    expect((el.querySelector('[data-testid="settings-search-input"]') as HTMLInputElement).value).toBe('')
    expect(el.querySelector('[data-testid="settings-search-empty"]')).toBeNull()
  })

  it('restores a registered group hash as a section and focus target on a cold deep link', async () => {
    routeState.params.section = 'advanced'
    routeState.hash = '#group-storage-maintenance'
    const el = await mountDialog()
    await nextTick()
    await nextTick()

    expect(section.value).toBe('advanced')
    const target = el.querySelector<HTMLElement>('[data-testid="advanced-data-maintenance"]')
    expect(target).not.toBeNull()
    expect(document.activeElement).toBe(target)
  })
})
