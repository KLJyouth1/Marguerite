// @vitest-environment happy-dom
import { createApp, nextTick, type App } from 'vue'
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest'
import { createPinia } from 'pinia'
import { createI18n } from 'vue-i18n'
import zhHans from '@/locales/zh-Hans.json'
import ChatModelPicker from './ChatModelPicker.vue'

const i18n = createI18n({
  legacy: false,
  locale: 'zh-Hans',
  missingWarn: false,
  fallbackWarn: false,
  messages: { 'zh-Hans': zhHans },
})
const rpcCall = vi.fn()
let driftResponse: Record<string, unknown>
let app: App<Element> | null = null

const driftFields = [
  { field: 'model', modelsJson: 'json-model', configYaml: 'yaml-model', effective: 'json-model', effectiveSource: 'models.json' },
  {
    field: 'baseUrl',
    modelsJson: 'https://json.example.test/v1',
    configYaml: 'https://yaml.example.test/v1',
    effective: 'https://json.example.test/v1',
    effectiveSource: 'models.json',
  },
]

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({
    state: 'connected',
    call: rpcCall,
    on: () => () => {},
    supportsMethod: () => true,
    methods: ['config.get', 'models.profiles.list', 'models.config_drift', 'models.config_drift.resolve'],
  }),
}))

function installRpcMock(resolveImpl?: (params: Record<string, unknown>) => unknown) {
  rpcCall.mockImplementation(async (method: string, params?: Record<string, unknown>) => {
    if (method === 'config.get') {
      return {
        ok: true,
        llm: { provider: 'custom', model: 'json-model', baseUrl: 'https://json.example.test/v1' },
        llm_profiles: [],
        llm_profile_rows: [],
      }
    }
    if (method === 'models.profiles.list') return { ok: true, profiles: [] }
    if (method === 'models.config_drift') return driftResponse
    if (method === 'models.config_drift.resolve') return resolveImpl?.(params ?? {})
    return { ok: true }
  })
}

async function flush() {
  for (let i = 0; i < 8; i += 1) {
    await Promise.resolve()
    await nextTick()
  }
}

async function mountOpenPicker() {
  const el = document.createElement('div')
  document.body.appendChild(el)
  app = createApp(ChatModelPicker, { variant: 'default' })
  app.use(i18n)
  app.use(createPinia())
  app.mount(el)
  await flush()
  const trigger = el.querySelector<HTMLButtonElement>('.model-picker__trigger')
  if (!trigger) throw new Error('模型选择器触发器未渲染')
  trigger.click()
  await flush()
  return el
}

beforeEach(() => {
  rpcCall.mockReset()
  driftResponse = {
    ok: true,
    hasDrift: true,
    authority: 'models.json',
    active: { id: 'active-json', label: 'Active JSON' },
    fields: driftFields,
  }
})

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
})

describe('ChatModelPicker 配置漂移对账条', () => {
  it('展开后逐字段展示两边值与当前生效值', async () => {
    installRpcMock()
    const el = await mountOpenPicker()
    const banner = el.querySelector<HTMLElement>('[data-testid="model-config-drift"]')
    expect(banner).not.toBeNull()
    expect(banner?.textContent).toContain('models.json')
    expect(banner?.textContent).toContain('config.yaml')
    expect(el.querySelector('[data-testid="drift-field-model"]')).toBeNull()
    expect(el.querySelector('[data-testid="drift-use-models"]')).toBeNull()

    el.querySelector<HTMLButtonElement>('[data-testid="drift-expand"]')?.click()
    await flush()
    const model = el.querySelector<HTMLElement>('[data-testid="drift-field-model"]')
    expect(model?.textContent).toContain('json-model')
    expect(model?.textContent).toContain('yaml-model')
    expect(model?.textContent).toContain('models.json')
    const baseUrl = el.querySelector<HTMLElement>('[data-testid="drift-field-baseUrl"]')
    expect(baseUrl?.textContent).toContain('https://json.example.test/v1')
    expect(baseUrl?.textContent).toContain('https://yaml.example.test/v1')
  })

  it('只有显式点击才以 models.json 覆盖，刷新后无漂移即收起', async () => {
    const resolve = vi.fn((params: Record<string, unknown>) => {
      expect(params.direction).toBe('models_to_config')
      driftResponse = { ok: true, hasDrift: false, authority: 'models.json', fields: [] }
      return { ok: true, drift: driftResponse }
    })
    installRpcMock(resolve)
    const el = await mountOpenPicker()
    expect(resolve).not.toHaveBeenCalled()

    el.querySelector<HTMLButtonElement>('[data-testid="drift-expand"]')?.click()
    await flush()
    el.querySelector<HTMLButtonElement>('[data-testid="drift-use-models"]')?.click()
    await flush()
    expect(resolve).toHaveBeenCalledTimes(1)
    expect(el.querySelector('[data-testid="model-config-drift"]')).toBeNull()
  })

  it('显式以 config.yaml 为准时发送 config_to_models，并展示后端真实结果', async () => {
    const resolve = vi.fn((params: Record<string, unknown>) => {
      expect(params.direction).toBe('config_to_models')
      driftResponse = { ok: true, hasDrift: false, authority: 'models.json', fields: [] }
      return { ok: true, drift: driftResponse }
    })
    installRpcMock(resolve)
    const el = await mountOpenPicker()

    el.querySelector<HTMLButtonElement>('[data-testid="drift-expand"]')?.click()
    await flush()
    el.querySelector<HTMLButtonElement>('[data-testid="drift-use-config"]')?.click()
    await flush()
    expect(resolve).toHaveBeenCalledTimes(1)
    expect(el.querySelector('[data-testid="model-config-drift"]')).toBeNull()
  })

  it('无漂移时不渲染对账条也不调用覆盖 RPC', async () => {
    driftResponse = { ok: true, hasDrift: false, authority: 'models.json', fields: [] }
    const resolve = vi.fn()
    installRpcMock(resolve)
    const el = await mountOpenPicker()
    expect(el.querySelector('[data-testid="model-config-drift"]')).toBeNull()
    expect(resolve).not.toHaveBeenCalled()
  })
})
