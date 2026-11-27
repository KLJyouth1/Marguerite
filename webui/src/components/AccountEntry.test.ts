// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { LicenseStatus } from '@/platform'

vi.mock('@/components/settings/LicensePanel.vue', () => ({
  default: {
    name: 'LicensePanelStub',
    template: '<div data-testid="license-stub">license panel</div>',
  },
}))

const settle = () => new Promise(resolve => setTimeout(resolve, 20))

function activeStatus(): LicenseStatus {
  return {
    buildChannel: 'public',
    state: 'active',
    features: ['market.private'],
    supportCommercial: 'not_integrated',
    tier: 'creator',
  } as LicenseStatus
}

function setDesktopApi(api: unknown): void {
  ;(window as unknown as { MargueriteDesktop?: unknown }).MargueriteDesktop = api
}

async function mountWithI18n(component: unknown, props: Record<string, unknown>) {
  vi.resetModules()
  document.body.innerHTML = ''
  const { createApp, nextTick } = await import('vue')
  const i18nModule = await import('@/i18n')
  await i18nModule.loadLocaleMessages('zh-Hans')
  const i18n = i18nModule.default
  i18n.global.locale.value = 'zh-Hans'
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(component as never, props)
  app.use(i18n)
  app.mount(el)
  await settle()
  await nextTick()
  return { app, el }
}

beforeEach(() => {
  setDesktopApi(undefined)
})

describe('desktop account entry', () => {
  it('renders the signed-out avatar entry and emits open', async () => {
    setDesktopApi({
      licenseStatus: vi.fn(async () => ({
        buildChannel: 'public',
        state: 'restricted',
        features: [],
        supportCommercial: 'not_integrated',
      })),
    })
    vi.resetModules()
    const Component = (await import('./SidebarAccountButton.vue')).default
    const { app, el } = await mountWithI18n(Component, {})
    const button = el.querySelector('[data-testid="sidebar-account"]') as HTMLButtonElement
    expect(button).not.toBeNull()
    expect(button.textContent).toContain('登录')
    expect(button.querySelector('.sidebar-account__avatar')).not.toBeNull()
    let opened = 0
    button.addEventListener('click', () => { opened += 1 })
    button.click()
    expect(opened).toBe(1)
    app.unmount()
  })

  it('switches to the signed-in label when a license is active', async () => {
    setDesktopApi({ licenseStatus: vi.fn(async () => activeStatus()) })
    vi.resetModules()
    const Component = (await import('./SidebarAccountButton.vue')).default
    const { app, el } = await mountWithI18n(Component, {})
    expect(el.textContent).toContain('账户')
    expect(el.querySelector('.sidebar-account__dot')).not.toBeNull()
    app.unmount()
  })

  it('opens the account dialog with the license panel and closes', async () => {
    vi.resetModules()
    const Dialog = (await import('./AccountDialog.vue')).default
    let open: boolean | undefined
    const { app } = await mountWithI18n(Dialog, {
      open: true,
      'onUpdate:open': (value: boolean) => { open = value },
    })
    const dialog = document.querySelector('[data-testid="account-dialog"]')
    expect(dialog).not.toBeNull()
    expect(document.querySelector('[data-testid="license-stub"]')).not.toBeNull()
    expect(dialog?.textContent).toContain('账户与授权')
    ;(document.querySelector('[data-testid="account-dialog-close"]') as HTMLButtonElement).click()
    await settle()
    expect(open).toBe(false)
    app.unmount()
  })
})