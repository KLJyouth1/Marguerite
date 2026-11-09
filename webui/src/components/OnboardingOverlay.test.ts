// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick, ref, type App } from 'vue'
import i18n from '@/i18n'
import OnboardingOverlay from './OnboardingOverlay.vue'

const rpcCall = vi.fn()
const refreshStatus = vi.fn(async () => undefined)
const fetchCatalog = vi.fn(async () => undefined)

const PROVIDER = {
  providerId: 'openai',
  label: 'OpenAI',
  envKey: 'OPENAI_API_KEY',
  defaultBaseUrl: 'https://api.openai.com/v1',
  defaultDirectModel: 'gpt-4o',
  suggestedModels: ['gpt-4o-mini'],
}

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({ isConnected: true, call: rpcCall }),
}))

vi.mock('@/composables/useRpc', () => ({
  useRpcCall: (method: string) => ({
    data: ref(method === 'onboarding.status'
      ? { needsOnboarding: true, llmSource: 'missing_env' }
      : { providers: [PROVIDER] }),
    loading: ref(false),
    execute: method === 'onboarding.status' ? refreshStatus : fetchCatalog,
  }),
}))

vi.mock('@/composables/setup/useReadinessSummary', () => ({
  useReadinessSummary: () => ({ needsAction: ref(true) }),
  onReadinessInvalidated: () => () => undefined,
  invalidateReadiness: vi.fn(),
}))

vi.mock('@/composables/useDialogA11y', () => ({
  useDialogA11y: () => undefined,
}))

vi.mock('vue-router', () => ({
  useRouter: () => ({ push: vi.fn() }),
}))

const mountedApps: App[] = []

async function flush(): Promise<void> {
  for (let index = 0; index < 10; index += 1) await Promise.resolve()
  await nextTick()
}

async function mountCredentialStep(): Promise<void> {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(OnboardingOverlay)
  app.use(i18n)
  app.mount(el)
  mountedApps.push(app)
  await flush()
  document.querySelector<HTMLButtonElement>('.onboarding-cta')!.click()
  await flush()
  document.querySelector<HTMLButtonElement>('.onboarding-provider-card')!.click()
  await flush()
}

beforeEach(() => {
  localStorage.clear()
  rpcCall.mockReset()
  refreshStatus.mockClear()
  fetchCatalog.mockClear()
  i18n.global.locale.value = 'en'
})

afterEach(() => {
  while (mountedApps.length) mountedApps.pop()!.unmount()
  document.body.innerHTML = ''
  localStorage.clear()
})

describe('OnboardingOverlay provider configuration honesty', () => {
  it('keeps the credential step and never probes when configure returns ok:false', async () => {
    rpcCall.mockImplementation(async (method: string) => (
      method === 'onboarding.provider.configure'
        ? { ok: false, error: 'models.json is read-only' }
        : { ok: true }
    ))
    await mountCredentialStep()
    const keyInput = document.querySelector<HTMLInputElement>('input[type="password"]')!
    keyInput.value = 'sk-test'
    keyInput.dispatchEvent(new Event('input', { bubbles: true }))

    document.querySelector<HTMLButtonElement>('.onboarding-actions .btn--primary')!.click()
    await flush()

    expect(document.body.textContent).toContain('models.json is read-only')
    expect(document.querySelector('.onboarding-done')).toBeNull()
    expect(rpcCall.mock.calls.some(call => call[0] === 'onboarding.provider.probe')).toBe(false)
  })

  it('uses catalog defaults for the probe and reports transport failure as pending, not ready', async () => {
    rpcCall.mockImplementation(async (method: string) => {
      if (method === 'onboarding.provider.configure') return { ok: true }
      if (method === 'onboarding.provider.probe') throw new Error('network unreachable')
      return { ok: true }
    })
    await mountCredentialStep()
    const keyInput = document.querySelector<HTMLInputElement>('input[type="password"]')!
    keyInput.value = 'sk-test'
    keyInput.dispatchEvent(new Event('input', { bubbles: true }))

    document.querySelector<HTMLButtonElement>('.onboarding-actions .btn--primary')!.click()
    await flush()

    expect(rpcCall).toHaveBeenCalledWith('onboarding.provider.probe', {
      providerId: 'openai',
      modelName: 'gpt-4o',
      baseUrl: 'https://api.openai.com/v1',
      api_key: 'sk-test',
    })
    expect(document.querySelector('.onboarding-done')?.textContent).toContain(
      'Saved — verification pending',
    )
    expect(document.querySelector('.onboarding-done__icon.is-ok')).toBeNull()
  })
})
