// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { App } from 'vue'

const mounted: App[] = []

async function settle(): Promise<void> {
  for (let index = 0; index < 8; index++) await Promise.resolve()
  await new Promise(resolve => setTimeout(resolve, 10))
}

const ENTRY = {
  id: 'trust-1',
  level: 'high',
  level_label: 'Permanent trust',
  tool: 'shell_exec',
  mode: null,
  session: 'default',
  granted_at_ms: 1,
}

async function mountPanel(call: ReturnType<typeof vi.fn>) {
  vi.resetModules()
  document.body.innerHTML = ''
  vi.doMock('@/stores/rpc', () => ({
    useRpcStore: () => ({ waitForConnection: vi.fn(async () => {}), call }),
  }))
  vi.doMock('@/composables/useConfirm', () => ({
    useConfirm: () => ({ confirm: vi.fn(async () => true) }),
  }))

  const { createApp, nextTick } = await import('vue')
  const i18n = (await import('@/i18n')).default
  i18n.global.locale.value = 'en'
  const Component = (await import('./TrustCalibrationPanel.vue')).default
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(Component)
  app.use(i18n)
  app.mount(el)
  mounted.push(app)
  await settle()
  return { el, nextTick }
}

afterEach(() => {
  while (mounted.length) mounted.pop()!.unmount()
  vi.doUnmock('@/stores/rpc')
  vi.doUnmock('@/composables/useConfirm')
  vi.restoreAllMocks()
  document.body.innerHTML = ''
})

describe('TrustCalibrationPanel mutation failures', () => {
  it('does not report a grant when the backend rejects it', async () => {
    const call = vi.fn(async (method: string) => {
      if (method === 'trust.list') return { entries: [] }
      if (method === 'trust.grant') return { code: 'TRUST_PERSIST_FAILED', error: 'trust db is read-only' }
      throw new Error(`unexpected method: ${method}`)
    })
    const { el, nextTick } = await mountPanel(call)
    const tool = el.querySelector<HTMLInputElement>('input[aria-label="Tool name"]')!
    tool.value = 'shell_exec'
    tool.dispatchEvent(new Event('input'))
    await nextTick()
    const grant = Array.from(el.querySelectorAll<HTMLButtonElement>('button'))
      .find(button => button.textContent?.trim() === 'Grant')!
    grant.click()
    await settle()

    expect(el.querySelector('[role="alert"]')?.textContent).toContain('trust db is read-only')
    expect(el.textContent).not.toContain('Trust grant recorded')
    expect(tool.value).toBe('shell_exec')
  })

  it('does not report a revoked entry when the backend keeps it', async () => {
    const call = vi.fn(async (method: string) => {
      if (method === 'trust.list') return { entries: [{ ...ENTRY }] }
      if (method === 'trust.revoke') return { removed: false, error: 'trust delete failed' }
      throw new Error(`unexpected method: ${method}`)
    })
    const { el } = await mountPanel(call)
    const revoke = Array.from(el.querySelectorAll<HTMLButtonElement>('button'))
      .find(button => button.textContent?.trim() === 'Revoke')!
    revoke.click()
    await settle()

    expect(el.querySelector('[role="alert"]')?.textContent).toContain('trust delete failed')
    expect(el.textContent).not.toContain('Revoked trust for shell_exec')
    expect(el.textContent).toContain('shell_exec')
  })

  it('does not report revoke-all when persistent deletion fails', async () => {
    const call = vi.fn(async (method: string) => {
      if (method === 'trust.list') return { entries: [{ ...ENTRY }] }
      if (method === 'trust.revoke_all') return { removed: 0, error: 'bulk delete failed' }
      throw new Error(`unexpected method: ${method}`)
    })
    const { el } = await mountPanel(call)
    const revokeAll = Array.from(el.querySelectorAll<HTMLButtonElement>('button'))
      .find(button => button.textContent?.trim() === 'Revoke all')!
    revokeAll.click()
    await settle()

    expect(el.querySelector('[role="alert"]')?.textContent).toContain('bulk delete failed')
    expect(el.textContent).not.toContain('Revoked 0 trust grants')
  })
})
