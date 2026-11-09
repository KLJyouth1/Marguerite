// @vitest-environment happy-dom

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createApp, h, nextTick, ref, type App } from 'vue'
import { createI18n } from 'vue-i18n'

import BaotaCredentialsDialog from './BaotaCredentialsDialog.vue'

const rpcMock = vi.hoisted(() => ({ call: vi.fn() }))
const toastMock = vi.hoisted(() => vi.fn())

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({ call: rpcMock.call }),
}))

vi.mock('@/composables/useToasts', () => ({
  useToasts: () => ({ pushToast: toastMock }),
}))

const apps: App[] = []

function messages() {
  return {
    common: { close: 'Close' },
    baotaCredentials: {
      title: 'Baota credentials',
      desc: 'Credentials',
      baseUrl: 'Base URL',
      username: 'Username',
      password: 'Password',
      clear: 'Clear',
      save: 'Save',
      saving: 'Saving',
      configured: 'Configured: {url}',
      notConfigured: 'Not configured',
      checking: 'Checking',
      saved: 'Saved',
      failed: 'Operation failed',
      cleared: 'Cleared',
    },
  }
}

async function settle(): Promise<void> {
  await new Promise(resolve => setTimeout(resolve, 0))
  await nextTick()
}

async function mountDialog(clearResult: () => Promise<{ ok?: boolean; msg?: string }>) {
  rpcMock.call.mockImplementation((method: string) => {
    if (method === 'baota.credentials.get') {
      return Promise.resolve({ configured: true, base_url: 'http://127.0.0.1:8888', has_username: true })
    }
    if (method === 'baota.credentials.clear') return clearResult()
    throw new Error(`unexpected RPC: ${method}`)
  })
  const open = ref(false)
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp({
    setup: () => () => h(BaotaCredentialsDialog, { open: open.value }),
  })
  app.use(createI18n({ legacy: false, locale: 'en', messages: { en: messages() } }))
  app.mount(host)
  apps.push(app)
  open.value = true
  await settle()
  return host
}

async function clickClear(host: HTMLElement): Promise<void> {
  const button = host.querySelector<HTMLButtonElement>('.bcd-clear')
  expect(button).not.toBeNull()
  button!.click()
  await settle()
}

beforeEach(() => {
  document.body.innerHTML = ''
  rpcMock.call.mockReset()
  toastMock.mockClear()
})

afterEach(() => {
  while (apps.length) apps.pop()!.unmount()
  document.body.innerHTML = ''
})

describe('BaotaCredentialsDialog credential clearing', () => {
  it('keeps the configured state and reports the backend reason when clearing is rejected', async () => {
    const host = await mountDialog(() => Promise.resolve({ ok: false, msg: 'clear rejected' }))

    await clickClear(host)

    expect(host.textContent).toContain('Configured: http://127.0.0.1:8888')
    expect(host.querySelector('.bcd-clear')).not.toBeNull()
    expect(toastMock).toHaveBeenCalledWith('clear rejected', { tone: 'danger' })
  })

  it('keeps the configured state and shows a failure toast when clearing throws', async () => {
    const host = await mountDialog(() => Promise.reject(new Error('gateway offline')))

    await clickClear(host)

    expect(host.textContent).toContain('Configured: http://127.0.0.1:8888')
    expect(host.querySelector('.bcd-clear')).not.toBeNull()
    expect(toastMock).toHaveBeenCalledWith('Operation failed', { tone: 'danger' })
  })

  it('clears local state only after the backend confirms success', async () => {
    const host = await mountDialog(() => Promise.resolve({ ok: true, msg: 'Cleared' }))

    await clickClear(host)

    expect(host.textContent).toContain('Not configured')
    expect(host.querySelector('.bcd-clear')).toBeNull()
    expect(toastMock).toHaveBeenCalledWith('Cleared', { tone: 'ok' })
  })
})
