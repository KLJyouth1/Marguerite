// @vitest-environment happy-dom
import { createApp, defineComponent, h as vueH, nextTick, type App } from 'vue'
import { afterEach, describe, expect, it, vi } from 'vitest'
import i18n from '@/i18n'

const h = vi.hoisted(() => ({
  call: null as unknown as ReturnType<typeof vi.fn>,
}))

vi.mock('@/stores/rpc', async () => {
  const { reactive } = await import('vue')
  const call = vi.fn()
  h.call = call
  return {
    useRpcStore: () => reactive({
      call,
      state: 'connected',
      isConnected: true,
      waitForConnection: vi.fn(async () => undefined),
      on: () => () => {},
      supportsMethod: (method: string) => method === 'plugins.detail',
    }),
  }
})

vi.mock('@/platform', () => ({
  usePlatform: () => ({
    license: {
      assetsList: undefined,
      getStatus: vi.fn(async () => ({ buildChannel: 'dev' })),
    },
  }),
}))

vi.mock('@/components/workbench/AppWorkbench.vue', () => ({
  openViewPanel: vi.fn(),
}))

vi.mock('@/composables/useConfirm', () => ({
  useConfirm: () => ({ confirm: vi.fn(async () => true) }),
}))

import PluginsView from './PluginsView.vue'

let app: App<Element> | null = null
const flush = () => new Promise(resolve => setTimeout(resolve, 0))

const coverage = {
  ok: true,
  root: '',
  registryPath: '',
  managed: { total: 0, symlinks: 0, localFallback: 0, brokenLinks: [] },
  registry: { entries: 1, enabled: 1, disabled: 0, declarative: 0, persisted: true },
  manifests: { total: 1, dir: null },
  patches: { total: null, dir: null, error: null },
  redlines: { contextLeakSuspects: [] },
  plugins: [{
    id: 'broken',
    version: '1.0.0',
    sources: [],
    enabled: true,
    effectiveEnabled: true,
    declarative: false,
    entry: null,
    dependsOn: [],
    skills: [],
    mcp: null,
    redline: false,
    adaptation: null,
  }],
  gaps: { manifestOnly: [], registryOnly: [] },
  skippedTotal: 0,
  lastError: null,
}

function installDefaults() {
  h.call.mockImplementation(async (method: string) => {
    switch (method) {
      case 'plugins.list': return { plugins: [] }
      case 'plugins.status':
        return {
          manifests: [], slots: [],
          report: { applied: [], skipped: [], errors: [] },
          summary: { manifests_total: 0, assembled_count: 0, patches_total: 0, applied: 0, skipped: 0, errors: 0 },
        }
      case 'plugins.coverage': return coverage
      case 'market.list':
        return { items: [{ name: 'p1', version: '1.0.0', description: '', kind: 'plugin' }], total: 1 }
      case 'market.harness': return { items: [], total: 0 }
      case 'market.sources': return { ok: true, items: [], total: 0 }
      default: return {}
    }
  })
}

async function mountView(): Promise<HTMLElement> {
  installDefaults()
  const el = document.createElement('div')
  document.body.appendChild(el)
  app = createApp(PluginsView)
  app.component('RouterLink', defineComponent({
    name: 'RouterLinkStub',
    setup(_, { slots }) {
      return () => vueH('a', slots.default?.())
    },
  }))
  app.use(i18n)
  app.mount(el)
  await nextTick()
  await flush()
  return el
}

function clickButton(el: HTMLElement, label: string): void {
  const button = [...el.querySelectorAll('button')]
    .find(candidate => candidate.textContent?.trim() === label)
  if (!button) throw new Error(`button not found: ${label}`)
  button.click()
}

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
  vi.clearAllMocks()
})

describe('PluginsView business failures', () => {
  it('批量安装顶层失败：展示后端 message，不报 0/0/0 的假汇总', async () => {
    const el = await mountView()
    h.call.mockImplementation(async (method: string) => {
      if (method === 'market.install.batch') {
        return { success: false, code: 'INVALID_REQUEST', message: 'batch rejected' }
      }
      if (method === 'plugins.list') return { plugins: [] }
      if (method === 'plugins.status') return { manifests: [], slots: [], report: {}, summary: {} }
      if (method === 'plugins.coverage') return coverage
      if (method === 'market.list') {
        return { items: [{ name: 'p1', version: '1.0.0', description: '', kind: 'plugin' }], total: 1 }
      }
      if (method === 'market.harness') return { items: [], total: 0 }
      if (method === 'market.sources') return { ok: true, items: [], total: 0 }
      return {}
    })
    clickButton(el, i18n.global.t('plugins.hub.tabMarket'))
    await nextTick()
    clickButton(el, i18n.global.t('plugins.market.installAll'))
    await flush()

    expect(el.textContent).toContain('batch rejected')
    expect(el.textContent).not.toContain(i18n.global.t('plugins.market.batchResult', { installed: 0, already: 0, failed: 0 }))
  })

  it('详情返回 ok:false：显示后端 error，不渲染空详情', async () => {
    const el = await mountView()
    h.call.mockImplementation(async (method: string) => {
      if (method === 'plugins.detail') return { ok: false, code: 'PLUGIN_MANIFEST_INVALID', error: 'manifest broken' }
      if (method === 'plugins.list') return { plugins: [] }
      if (method === 'plugins.status') return { manifests: [], slots: [], report: {}, summary: {} }
      if (method === 'plugins.coverage') return coverage
      if (method === 'market.list') return { items: [], total: 0 }
      if (method === 'market.harness') return { items: [], total: 0 }
      if (method === 'market.sources') return { ok: true, items: [], total: 0 }
      return {}
    })
    clickButton(el, i18n.global.t('plugins.manage.detail'))
    await flush()

    const drawer = document.body.querySelector('.manage-drawer')
    expect(drawer?.textContent).toContain('manifest broken')
    expect(drawer?.querySelector('.manage-manifest')).toBeNull()
  })
})
