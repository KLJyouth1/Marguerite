// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick } from 'vue'
import i18n from '@/i18n'
import CustomProvidersSection from './CustomProvidersSection.vue'

const mocks = vi.hoisted(() => ({
  // 显式声明为可调用函数：`vi.fn()` 默认的 Procedure 是可调用∪可构造的联合类型，
  // 直接调用 `getMockImplementation()` 的返回值会报 TS2349。
  call: vi.fn<(method: string, params?: Record<string, unknown>) => Promise<unknown>>(),
  supportsMethod: vi.fn(() => true),
  on: vi.fn(() => () => {}),
  pushToast: vi.fn(),
}))

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({
    call: mocks.call,
    supportsMethod: mocks.supportsMethod,
    on: mocks.on,
    state: 'connected',
  }),
}))

vi.mock('@/composables/useToasts', () => ({
  useToasts: () => ({ pushToast: mocks.pushToast }),
}))

interface Row {
  id: string
  label: string
  protocol: string
  providerId: string
  baseUrl: string
  models: string[]
  headers: Record<string, string>
  proxy: string
  timeoutSecs: number
  enabled: boolean
  apiKeyEnv: string
  apiKeyConfigured: boolean
  profileIds: string[]
  active: boolean
  activeProfileId: string
}

function row(overrides: Partial<Row> = {}): Row {
  return {
    id: 'demo',
    label: 'Demo gateway',
    protocol: 'openai',
    providerId: 'customcp_demo',
    baseUrl: 'http://127.0.0.1:18080/v1',
    models: ['gpt-test'],
    headers: {},
    proxy: '',
    timeoutSecs: 15,
    enabled: true,
    apiKeyEnv: 'MARGUERITE_API_KEY_CUSTOMPC_DEMO',
    apiKeyConfigured: true,
    profileIds: ['customcp_demo-gpt-test'],
    active: true,
    activeProfileId: 'customcp_demo-gpt-test',
    ...overrides,
  }
}

let rows: Row[] = []
let validateResponse: Record<string, unknown> = {}
let validateMode: 'resolved' | 'pending' = 'resolved'
let pendingValidations: Array<(value: unknown) => void> = []

function installRpc() {
  rows = [row()]
  validateMode = 'resolved'
  pendingValidations = []
  validateResponse = {
    ok: true,
    valid: true,
    via: 'models',
    latencyMs: 21,
    modelsCount: 2,
    hitModel: 'gpt-test',
    attempts: [],
  }
  mocks.call.mockImplementation((method: string, params?: Record<string, unknown>) => {
    switch (method) {
      case 'providers.custom.list':
        return Promise.resolve({ ok: true, providers: rows })
      case 'providers.validate':
        if (validateMode === 'pending') {
          return new Promise(resolve => { pendingValidations.push(resolve) })
        }
        return Promise.resolve(validateResponse)
      case 'providers.validate.cancel':
        return Promise.resolve({ ok: true, cancelled: true })
      case 'providers.custom.upsert': {
        const payload = params || {}
        const saved = row({
          id: 'new-provider',
          label: String(payload.label || 'New provider'),
          protocol: String(payload.protocol || 'openai'),
          providerId: 'customcp_new-provider',
          baseUrl: String(payload.baseUrl || ''),
          models: (payload.models as string[]) || [],
          timeoutSecs: Number(payload.timeoutSecs || 15),
          active: false,
          profileIds: ['customcp_new-provider-gpt-test'],
        })
        rows = [...rows, saved]
        return Promise.resolve({ ok: true, saved: true, activated: false, provider: saved })
      }
      case 'providers.custom.remove':
        if (params?.dryRun) {
          return Promise.resolve({
            ok: true,
            dryRun: true,
            affected: {
              active: true,
              profileIds: ['customcp_demo-gpt-test'],
              routingCandidates: ['customcp_demo-gpt-test'],
            },
          })
        }
        rows = rows.filter(item => item.id !== params?.id)
        return Promise.resolve({ ok: true, removed: true })
      default:
        return Promise.resolve({ ok: true })
    }
  })
}

async function settle() {
  await nextTick()
  await Promise.resolve()
  await nextTick()
  await new Promise(resolve => setTimeout(resolve, 0))
  await nextTick()
}

async function mount() {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(CustomProvidersSection)
  app.use(i18n)
  app.mount(el)
  await settle()
  return { app, el }
}

function textOf(selector: string, root: ParentNode = document.body): string {
  return (root.querySelector(selector)?.textContent || '').replace(/\s+/g, ' ').trim()
}

function buttonByText(text: string, root: ParentNode = document.body): HTMLButtonElement | undefined {
  return Array.from(root.querySelectorAll<HTMLButtonElement>('button'))
    .find(button => (button.textContent || '').replace(/\s+/g, ' ').trim().includes(text))
}

beforeEach(() => {
  i18n.global.locale.value = 'en'
  document.body.innerHTML = ''
  mocks.call.mockReset()
  mocks.supportsMethod.mockReset().mockReturnValue(true)
  mocks.on.mockReset().mockReturnValue(() => {})
  mocks.pushToast.mockReset()
  installRpc()
})

describe('CustomProvidersSection', () => {
  it('renders the pinned custom section first and lists existing providers', async () => {
    const { el } = await mount()
    expect(el.querySelector('[data-testid="custom-providers-section"]')).toBeTruthy()
    expect(el.querySelector('[data-testid="custom-provider-add"]')).toBeTruthy()
    expect(el.querySelector('[data-testid="custom-provider-list"]')).toBeTruthy()
    expect(textOf('.custom-providers__name', el)).toBe('Demo gateway')
    expect(mocks.call).toHaveBeenCalledWith('providers.custom.list')
  })

  it('shows validate and save as independent actions, and clears the verified mark on edit', async () => {
    const { el } = await mount()
    buttonByText('Add custom provider', el)?.click()
    await settle()

    const dialog = document.querySelector('[data-testid="custom-provider-editor"]') as HTMLElement
    expect(dialog).toBeTruthy()
    expect(buttonByText('Validate connection', dialog)).toBeTruthy()
    expect(buttonByText('Save changes', dialog)).toBeTruthy()

    const baseUrlInput = document.querySelector<HTMLInputElement>('#custom-provider-base-url')!
    baseUrlInput.value = 'http://127.0.0.1:18080/v1'
    baseUrlInput.dispatchEvent(new Event('input'))
    const modelInput = document.querySelector<HTMLTextAreaElement>('#custom-provider-models')!
    modelInput.value = 'gpt-test'
    modelInput.dispatchEvent(new Event('input'))
    // 回归：编辑超时输入框曾触发 `form.timeoutSecs.trim is not a function`。
    const timeoutInput = document.querySelector<HTMLInputElement>('#custom-provider-timeout')!
    timeoutInput.value = '30'
    timeoutInput.dispatchEvent(new Event('input'))
    await settle()
    expect(document.querySelector('.error-state')).toBeFalsy()

    buttonByText('Validate connection', dialog)?.click()
    await settle()
    expect(textOf('[data-testid="custom-provider-validation"]')).toContain('Connected')
    expect(buttonByText('Save changes (verified)', document.body)).toBeTruthy()

    const baseUrl = document.querySelector<HTMLInputElement>('#custom-provider-base-url')!
    baseUrl.value = 'http://127.0.0.1:9999/v1'
    baseUrl.dispatchEvent(new Event('input'))
    await settle()
    expect(textOf('[data-testid="custom-provider-validation"]')).toBe('')
    expect(buttonByText('Save changes (verified)', document.body)).toBeFalsy()
  })

  it('cancels an in-flight validation via RPC and can start a fresh one', async () => {
    const { el } = await mount()
    buttonByText('Add custom provider', el)?.click()
    await settle()
    const baseUrl = document.querySelector<HTMLInputElement>('#custom-provider-base-url')!
    baseUrl.value = 'http://127.0.0.1:18099/v1'
    baseUrl.dispatchEvent(new Event('input'))
    const models = document.querySelector<HTMLTextAreaElement>('#custom-provider-models')!
    models.value = 'gpt-test'
    models.dispatchEvent(new Event('input'))
    await settle()

    validateMode = 'pending'
    buttonByText('Validate connection', document.body)?.click()
    await settle()
    const panel = document.querySelector('[data-testid="custom-provider-validation"]')!
    expect(panel.getAttribute('data-status')).toBe('validating')
    expect(buttonByText('Cancel validation', document.body)).toBeTruthy()

    const firstRequestId = mocks.call.mock.calls.find(call => call[0] === 'providers.validate')?.[1]?.requestId
    expect(typeof firstRequestId).toBe('string')
    buttonByText('Cancel validation', document.body)?.click()
    await settle()
    expect(panel.getAttribute('data-status')).toBe('cancelled')
    expect(buttonByText('Validate connection', document.body)).toBeTruthy()
    expect(mocks.call.mock.calls.some(call => (
      call[0] === 'providers.validate.cancel' && call[1]?.requestId === firstRequestId
    ))).toBe(true)
    // 丢弃后端迟到的响应，状态不得被旧请求改写。
    pendingValidations.forEach(resolve => resolve({ ok: true, valid: true }))
    await settle()
    expect(panel.getAttribute('data-status')).toBe('cancelled')

    validateMode = 'resolved'
    validateResponse = {
      ok: true, valid: true, via: 'models', latencyMs: 20, modelsCount: 2, hitModel: 'gpt-test',
    }
    buttonByText('Validate connection', document.body)?.click()
    await settle()
    expect(panel.getAttribute('data-status')).toBe('valid')
    const validateCalls = mocks.call.mock.calls.filter(call => call[0] === 'providers.validate')
    expect(validateCalls).toHaveLength(2)
    expect(validateCalls[1]?.[1]?.requestId).not.toBe(firstRequestId)
  })

  it('saves directly without validation and confirms before saving a failed config', async () => {
    const first = await mount()
    buttonByText('Add custom provider', first.el)?.click()
    await settle()

    const baseUrl = document.querySelector<HTMLInputElement>('#custom-provider-base-url')!
    baseUrl.value = 'http://127.0.0.1:18080/v1'
    baseUrl.dispatchEvent(new Event('input'))
    const models = document.querySelector<HTMLTextAreaElement>('#custom-provider-models')!
    models.value = 'gpt-test'
    models.dispatchEvent(new Event('input'))
    await settle()

    buttonByText('Save changes', document.body)?.click()
    await settle()
    const upsertCalls = () => mocks.call.mock.calls.filter(call => call[0] === 'providers.custom.upsert')
    expect(upsertCalls()).toHaveLength(1)
    expect(document.querySelector('[data-testid="custom-provider-confirm"]')).toBeFalsy()

    // 第二轮：验证失败后保存必须先确认。
    first.app.unmount()
    document.body.innerHTML = ''
    const second = await mount()
    buttonByText('Add custom provider', second.el)?.click()
    await settle()
    const baseUrl2 = document.querySelector<HTMLInputElement>('#custom-provider-base-url')!
    baseUrl2.value = 'http://127.0.0.1:18080/v1'
    baseUrl2.dispatchEvent(new Event('input'))
    const models2 = document.querySelector<HTMLTextAreaElement>('#custom-provider-models')!
    models2.value = 'gpt-test'
    models2.dispatchEvent(new Event('input'))
    validateResponse = {
      ok: true,
      valid: false,
      category: 'auth_invalid',
      advice: 'check_api_key',
      httpStatus: 401,
      latencyMs: 12,
      modelsCount: 0,
      hitModel: 'gpt-test',
    }
    await settle()
    buttonByText('Validate connection', document.body)?.click()
    await settle()
    expect(mocks.call.mock.calls.some(call => call[0] === 'providers.validate')).toBe(true)
    expect(textOf('[data-testid="custom-provider-validation"]')).toContain('invalid credentials')

    const before = mocks.call.mock.calls.filter(call => call[0] === 'providers.custom.upsert').length
    buttonByText('Save changes', document.body)?.click()
    await settle()
    const confirm = document.querySelector('[data-testid="custom-provider-confirm"]') as HTMLElement
    expect(confirm).toBeTruthy()
    expect(textOf('#custom-provider-confirm-title', confirm)).toContain('Save anyway?')
    expect(mocks.call.mock.calls.filter(call => call[0] === 'providers.custom.upsert').length).toBe(before)
    buttonByText('Save anyway', confirm)?.click()
    await settle()
    expect(mocks.call.mock.calls.filter(call => call[0] === 'providers.custom.upsert').length).toBe(before + 1)
  })

  it('reports field-level errors with aria-invalid and aria-describedby', async () => {
    const { el } = await mount()
    buttonByText('Add custom provider', el)?.click()
    await settle()

    buttonByText('Save changes', document.body)?.click()
    await settle()
    const baseUrl = document.querySelector<HTMLInputElement>('#custom-provider-base-url')!
    const models = document.querySelector<HTMLTextAreaElement>('#custom-provider-models')!
    expect(baseUrl.getAttribute('aria-invalid')).toBe('true')
    expect(baseUrl.getAttribute('aria-describedby')).toBe('custom-provider-base-url-error')
    expect(models.getAttribute('aria-invalid')).toBe('true')
    expect(document.querySelector('#custom-provider-base-url-error')?.textContent).toContain('required')
    expect(document.activeElement).toBe(baseUrl)
  })

  it('shows what deletion affects before force-deleting', async () => {
    const { el } = await mount()
    const deleteButton = Array.from(el.querySelectorAll<HTMLButtonElement>('button'))
      .find(button => (button.getAttribute('aria-label') || '').includes('Delete Demo gateway'))
    deleteButton?.click()
    await settle()
    const confirm = document.querySelector('[data-testid="custom-provider-confirm"]') as HTMLElement
    expect(confirm).toBeTruthy()
    expect(confirm.textContent).toContain('customcp_demo-gpt-test')
    expect(confirm.textContent).toContain('current model')
    buttonByText('Delete anyway', confirm)?.click()
    await settle()
    expect(mocks.call.mock.calls.some(call => (
      call[0] === 'providers.custom.remove' && call[1]?.force === true
    ))).toBe(true)
  })

  // RPC 诚实性：后端以 resolve 形式返回 { ok: false } 时，前端不得弹「已设为当前模型」。
  it('does not claim success when activation resolves with ok:false', async () => {
    rows = [row({ active: false })]
    const base = mocks.call.getMockImplementation()!
    mocks.call.mockImplementation((method: string, params?: Record<string, unknown>) => {
      if (method === 'onboarding.llmProfile.activate') {
        return Promise.resolve({ ok: false, error: 'activate boom', code: 'LLM_ACTIVATE_FAILED' })
      }
      return base(method, params)
    })

    const { el } = await mount()
    buttonByText('Use as current', el)?.click()
    await settle()

    expect(mocks.call.mock.calls.some(call => call[0] === 'onboarding.llmProfile.activate')).toBe(true)
    const toasts = mocks.pushToast.mock.calls.map(call => String(call[0]))
    expect(toasts.some(text => text.includes('is now the current model'))).toBe(false)
    const failure = mocks.pushToast.mock.calls.find(call => String(call[0]).includes('activate boom'))
    expect(String(failure?.[0])).toContain('activate boom')
    expect(failure?.[1]).toEqual({ tone: 'danger' })
  })

  it('highlights the provider saved from the editor', async () => {
    const { el } = await mount()
    buttonByText('Add custom provider', el)?.click()
    await settle()
    const label = document.querySelector<HTMLInputElement>('#custom-provider-label')!
    label.value = 'New provider'
    label.dispatchEvent(new Event('input'))
    const baseUrl = document.querySelector<HTMLInputElement>('#custom-provider-base-url')!
    baseUrl.value = 'http://127.0.0.1:18081/v1'
    baseUrl.dispatchEvent(new Event('input'))
    const models = document.querySelector<HTMLTextAreaElement>('#custom-provider-models')!
    models.value = 'gpt-test'
    models.dispatchEvent(new Event('input'))
    await settle()
    buttonByText('Save changes', document.body)?.click()
    await settle()

    const card = Array.from(document.querySelectorAll<HTMLElement>('[data-custom-provider-id]'))
      .find(element => element.dataset.customProviderId === 'new-provider')
    expect(card).toBeTruthy()
    expect(card?.className).toContain('is-highlighted')
    expect(mocks.pushToast).toHaveBeenCalled()
  })
})
