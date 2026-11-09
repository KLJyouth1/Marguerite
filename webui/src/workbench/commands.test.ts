// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, h, nextTick, ref, shallowRef, type App } from 'vue'
import { createMemoryHistory, createRouter, type Router } from 'vue-router'
import { createPinia, setActivePinia } from 'pinia'
import { createI18n } from 'vue-i18n'

import { installAppControl } from '@/utils/appControl'
import CodeMirrorEditor from '@/components/workbench/CodeMirrorEditor.vue'
import LineComposer from '@/components/chat/line/LineComposer.vue'
import ToolsView from '@/views/ToolsView.vue'
import { createDefaultSpec } from '@/composables/line/lineSpec'
import type { LineCatalog } from '@/composables/line/types'
import { useUsagePreferences } from '@/composables/usage/useUsagePreferences'
import { useRpcStore } from '@/stores/rpc'
import { createEditorWorkbenchItem } from './editorItems'
import { useWorkbenchStore } from './store'

let router: Router
let apps: App[] = []
let api: any

function commands(): any {
  expect(api, 'MargueriteWorkbenchCommands must be installed by the existing app-control entry').toBeDefined()
  return api
}

function mountApp(root: any, useRouter = false): App {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp(root)
  app.use(createI18n({ legacy: false, locale: 'en', fallbackLocale: 'en', messages: { en: {} }, missingWarn: false, fallbackWarn: false }))
  if (useRouter) app.use(router)
  apps.push(app)
  app.mount(host)
  return app
}

function catalog(): LineCatalog {
  return {
    loaded: true,
    patterns: [
      { id: 'solo', label: '单体', description: '', rosterKind: 'none', needsSynthesis: false, topology: 'solo' },
      { id: 'fanout', label: '并联', description: '', rosterKind: 'roles', needsSynthesis: false, topology: 'star' },
      { id: 'panel', label: '专家组', description: '', rosterKind: 'teams', needsSynthesis: true, topology: 'panel' },
      { id: 'swarm', label: '蜂群', description: '', rosterKind: 'none', needsSynthesis: false, topology: 'swarm' },
      { id: 'relay', label: '接力', description: '', rosterKind: 'roles', needsSynthesis: true, topology: 'relay' },
    ],
    recipes: [],
    legacyForms: [],
    roles: [],
    teams: [],
    facets: [],
    limits: { maxStages: 3, maxWidth: 8, subagentMaxConcurrent: 4, runKeep: 20, dirBudgetBytes: 4096 },
    defaults: {
      criteria: { maxFailProbability: 0.25, budgetTokens: null, deadlineMs: null },
      trials: 100,
      maxTrials: 2000,
    },
  }
}

beforeEach(async () => {
  localStorage.clear()
  document.body.innerHTML = ''
  setActivePinia(createPinia())
  router = createRouter({
    history: createMemoryHistory(),
    routes: [
      { path: '/', component: { template: '<div>home</div>' } },
      { path: '/tools', component: ToolsView },
      { path: '/usage', component: { template: '<div>usage</div>' } },
    ],
  })
  await router.push('/')
  installAppControl(router)
  api = (window as any).MargueriteWorkbenchCommands
})

afterEach(() => {
  for (const app of apps.reverse()) app.unmount()
  apps = []
  document.body.innerHTML = ''
  vi.restoreAllMocks()
  localStorage.clear()
})

describe('six command contracts', () => {
  it('workflow.update previews, applies and rolls back a real LineComposer spec', async () => {
    const spec = ref(createDefaultSpec('old-goal'))
    mountApp({
      render: () => h(LineComposer, {
        spec: spec.value,
        catalog: catalog(),
        'onUpdate:spec': (next) => { spec.value = next },
      }),
    })
    const next = { ...spec.value, goal: 'new-goal' }
    const bus = commands()
    const preview = await bus.execute({ name: 'workflow.update', args: { spec: next }, request_key: 'wf-preview', dry_run: true })
    expect(preview.status).toBe('preview')
    expect(spec.value.goal).toBe('old-goal')

    const receipt = await bus.execute({ name: 'workflow.update', args: { spec: next }, request_key: 'wf-1' })
    expect(receipt.ok).toBe(true)
    expect(receipt.rollback.available).toBe(true)
    expect(receipt.result.revision).toBe(1)
    expect(receipt.revision).toBe(1)
    expect(spec.value.goal).toBe('new-goal')

    const restored = await bus.rollback(receipt.command_id)
    expect(restored.ok).toBe(true)
    expect(spec.value.goal).toBe('old-goal')
  })

  it('script.update edits a real CodeMirror draft with revision checks and rollback', async () => {
    const value = ref('before')
    mountApp({
      render: () => h(CodeMirrorEditor, {
        modelValue: value.value,
        path: 'note.md',
        active: false,
        'onUpdate:modelValue': (next: string) => { value.value = next },
      }),
    })
    const bus = commands()
    const receipt = await bus.execute({ name: 'script.update', args: { path: 'note.md', content: 'after', expected_revision: 0 }, request_key: 'script-1' })
    expect(receipt.ok).toBe(true)
    expect(receipt.result.revision).toBe(1)
    expect(value.value).toBe('after')

    const conflict = await bus.execute({ name: 'script.update', args: { path: 'note.md', content: 'conflict', expected_revision: 0 }, request_key: 'script-conflict' })
    expect(conflict.ok).toBe(false)
    expect(conflict.error.code).toBe('REVISION_CONFLICT')
    expect(value.value).toBe('after')

    const restored = await bus.rollback(receipt.command_id)
    expect(restored.ok).toBe(true)
    expect(value.value).toBe('before')
  })

  it('ui.workbench.control opens only safe DOM panels and rolls back without touching providers', async () => {
    const store = useWorkbenchStore()
    const item = createEditorWorkbenchItem({ scopeId: 'contract', path: 'note.md' })!
    const bus = commands()
    const receipt = await bus.execute({ name: 'ui.workbench.control', args: { action: 'open', item }, request_key: 'wb-open' })
    expect(receipt.ok).toBe(true)
    expect(receipt.rollback.available).toBe(true)
    expect(store.activeItemId).toBe(item.id)
    expect(store.expanded).toBe(true)

    await bus.rollback(receipt.command_id)
    expect(store.items).toHaveLength(0)
    expect(store.expanded).toBe(false)

    const terminal = { ...item, kind: 'terminal' }
    const denied = await bus.execute({ name: 'ui.workbench.control', args: { action: 'open', item: terminal }, request_key: 'wb-terminal' })
    expect(denied.ok).toBe(false)
    expect(denied.error.code).toBe('DANGEROUS_ACTION_DISABLED')
  })

  it('ui.view.navigate acknowledges a real route and can navigate back', async () => {
    const bus = commands()
    const receipt = await bus.execute({ name: 'ui.view.navigate', args: { route: '/usage' }, request_key: 'nav-1' })
    expect(receipt.ok).toBe(true)
    expect(router.currentRoute.value.path).toBe('/usage')

    await bus.rollback(receipt.command_id)
    expect(router.currentRoute.value.path).toBe('/')

    const denied = await bus.execute({ name: 'ui.view.navigate', args: { route: 'https://example.com' }, request_key: 'nav-external' })
    expect(denied.ok).toBe(false)
    expect(denied.error.code).toBe('INVALID_PARAMS')
  })

  it('workflow.select filters and opens a real tool, then restores the previous selection', async () => {
    const rpc = useRpcStore()
    rpc.waitForConnection = vi.fn().mockResolvedValue(undefined)
    rpc.call = vi.fn().mockImplementation(async (method: string) => {
      if (method === 'tools.catalog') {
        return { items: [
          { name: 'browser', description: 'drive a browser', enabled: true },
          { name: 'read_file', description: 'read text', enabled: true },
        ] }
      }
      if (method === 'tools.patch.get') return { ok: true, disabled: [], inactive: [], path: '', appliesTo: '' }
      if (method === 'mcp.tools.list') return { tools: [] }
      throw new Error(`unexpected ${method}`)
    })
    await router.push('/tools')
    mountApp({ template: '<router-view v-slot="{ Component }"><keep-alive><component :is="Component" /></keep-alive></router-view>' }, true)
    await nextTick()
    await new Promise(resolve => setTimeout(resolve, 0))

    const bus = commands()
    const receipt = await bus.execute({ name: 'workflow.select', args: { query: 'browser', source: 'builtin', status: 'all', tool_name: 'browser', open_detail: true }, request_key: 'select-1' })
    expect(receipt.ok, JSON.stringify(receipt)).toBe(true)
    expect(receipt.result.selected).toBe('browser')
    await nextTick()
    expect(document.body.textContent).toContain('drive a browser')
    expect(document.body.textContent).not.toContain('read text')

    await bus.rollback(receipt.command_id)
    await nextTick()
    expect(document.body.textContent).toContain('read text')
    expect(document.querySelector('.tools-drawer')).toBeNull()
  })

  it('preferences.set updates a reactive non-visual preference and restores it', async () => {
    const preferences = shallowRef<ReturnType<typeof useUsagePreferences> | null>(null)
    mountApp({
      setup() {
        preferences.value = useUsagePreferences()
        return () => h('output', preferences.value!.range.value)
      },
    })
    const bus = commands()
    const receipt = await bus.execute({ name: 'preferences.set', args: { key: 'usage.range', value: '30' }, request_key: 'pref-1' })
    expect(receipt.ok).toBe(true)
    expect(preferences.value!.range.value).toBe('30')
    expect(localStorage.getItem('Marguerite-usage-range')).toBe('30')

    await bus.rollback(receipt.command_id)
    expect(preferences.value!.range.value).toBe('7')

    const denied = await bus.execute({ name: 'preferences.set', args: { key: 'credential.api_key', value: 'not-a-secret' }, request_key: 'pref-secret' })
    expect(denied.ok).toBe(false)
    expect(denied.error.code).toBe('SENSITIVE_KEY_FORBIDDEN')
  })
})

describe('shared command envelope', () => {
  it('deduplicates the same request key and rejects payload reuse with a different body', async () => {
    const store = useWorkbenchStore()
    const item = createEditorWorkbenchItem({ scopeId: 'contract', path: 'note.md' })!
    const bus = commands()
    const request = { name: 'ui.workbench.control', args: { action: 'open', item }, request_key: 'same-key' }
    const first = await bus.execute(request)
    const second = await bus.execute(request)
    expect(second.command_id).toBe(first.command_id)
    expect(store.items).toHaveLength(1)

    const conflict = await bus.execute({ ...request, args: { action: 'set_expanded', value: false } })
    expect(conflict.ok).toBe(false)
    expect(conflict.error.code).toBe('IDEMPOTENCY_CONFLICT')
  })

  it('returns TIMEOUT without waiting for a stuck adapter', async () => {
    const bus = commands()
    bus.register({
      name: 'test.slow',
      timeout_ms: 5,
      rollback: 'none',
      execute: () => new Promise(() => {}),
    })
    const receipt = await bus.execute({ name: 'test.slow', args: {}, request_key: 'slow-1', timeout_ms: 5 })
    expect(receipt.ok).toBe(false)
    expect(receipt.error.code).toBe('TIMEOUT')
  })

  it('never mutates preferences during dry_run', async () => {
    const preferences = shallowRef<ReturnType<typeof useUsagePreferences> | null>(null)
    mountApp({
      setup() {
        preferences.value = useUsagePreferences()
        return () => h('output', preferences.value!.range.value)
      },
    })
    const bus = commands()
    const receipt = await bus.execute({ name: 'preferences.set', args: { key: 'usage.range', value: '30' }, request_key: 'pref-dry-run', dry_run: true })
    expect(receipt.status).toBe('preview')
    expect(preferences.value!.range.value).toBe('7')
    expect(localStorage.getItem('Marguerite-usage-range')).toBeNull()
  })

  it('keeps the live preference adapter when an older consumer unmounts', async () => {
    const firstPreferences = shallowRef<ReturnType<typeof useUsagePreferences> | null>(null)
    mountApp({
      setup() {
        firstPreferences.value = useUsagePreferences()
        return () => h('div')
      },
    })
    const secondPreferences = shallowRef<ReturnType<typeof useUsagePreferences> | null>(null)
    const second = mountApp({
      setup() {
        secondPreferences.value = useUsagePreferences()
        return () => h('output', secondPreferences.value!.range.value)
      },
    })
    second.unmount()

    const receipt = await commands().execute({ name: 'preferences.set', args: { key: 'usage.range', value: '30' }, request_key: 'pref-multi-consumer' })
    expect(receipt.ok).toBe(true)
    expect(firstPreferences.value!.range.value).toBe('30')
  })

  it('persists and rolls back a preference without a mounted usage view', async () => {
    const bus = commands()
    const receipt = await bus.execute({ name: 'preferences.set', args: { key: 'usage.range', value: '30' }, request_key: 'pref-no-view' })
    expect(receipt.ok).toBe(true)
    expect(localStorage.getItem('Marguerite-usage-range')).toBe('30')
    await bus.rollback(receipt.command_id)
    expect(localStorage.getItem('Marguerite-usage-range')).toBe('7')
  })

  it('rejects unknown workflow.update arguments without changing the spec', async () => {
    const spec = ref(createDefaultSpec('old-goal'))
    mountApp({
      render: () => h(LineComposer, {
        spec: spec.value,
        catalog: catalog(),
        'onUpdate:spec': (next) => { spec.value = next },
      }),
    })
    const next = { ...spec.value, goal: 'new-goal' }
    const receipt = await commands().execute({ name: 'workflow.update', args: { spec: next, rogue: true }, request_key: 'wf-rogue' })
    expect(receipt.ok).toBe(false)
    expect(receipt.error.code).toBe('INVALID_PARAMS')
    expect(spec.value.goal).toBe('old-goal')
  })
})
