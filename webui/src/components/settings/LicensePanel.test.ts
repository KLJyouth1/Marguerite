// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { LicenseBuildChannel, LicenseStatus } from '@/platform'
import type { LocaleCode } from '@/i18n'

const settle = () => new Promise(resolve => setTimeout(resolve, 20))

function setDesktopApi(api: unknown): void {
  ;(window as unknown as { MargueriteDesktop?: unknown }).MargueriteDesktop = api
}

function licenseApi(status: LicenseStatus, overrides: Record<string, unknown> = {}) {
  return {
    licenseStatus: vi.fn(async () => status),
    licenseActivate: vi.fn(async (_payload?: unknown) => status),
    licenseRefresh: vi.fn(async () => status),
    licenseLogout: vi.fn(async () => status),
    getAppVersionInfo: vi.fn(async () => ({ buildChannel: status.buildChannel })),
    ...overrides,
  }
}

async function mountPanel(
  api: ReturnType<typeof licenseApi>,
  locale: LocaleCode = 'zh-Hans',
  buildChannel?: LicenseBuildChannel,
) {
  vi.resetModules()
  document.body.innerHTML = ''
  setDesktopApi(api)
  const { createApp, nextTick } = await import('vue')
  const i18nModule = await import('@/i18n')
  await i18nModule.loadLocaleMessages(locale)
  const i18n = i18nModule.default
  i18n.global.locale.value = locale
  const Component = (await import('./LicensePanel.vue')).default
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(Component, buildChannel ? { buildChannel } : {})
  app.use(i18n)
  app.mount(el)
  await settle()
  await nextTick()
  return { app, el }
}

function publicStatus(overrides: Partial<LicenseStatus> = {}): LicenseStatus {
  return {
    buildChannel: 'public',
    state: 'restricted',
    features: [],
    supportCommercial: 'not_integrated',
    ...overrides,
  }
}

async function submitInvite(el: HTMLElement): Promise<void> {
  const email = el.querySelector('[data-testid="license-email"]') as HTMLInputElement
  const invite = el.querySelector('[data-testid="license-invite-code"]') as HTMLInputElement
  email.value = 'person@example.com'
  email.dispatchEvent(new Event('input'))
  invite.value = 'INVITE-123'
  invite.dispatchEvent(new Event('input'))
  ;(el.querySelector('[data-testid="license-activate"]') as HTMLButtonElement).click()
  await settle()
}

beforeEach(() => {
  setDesktopApi(undefined)
})

describe('LicensePanel', () => {
  it('shows an unrestricted internal build without activation or upgrade controls', async () => {
    const api = licenseApi({
      buildChannel: 'internal',
      state: 'internal_unrestricted',
      features: [],
      supportCommercial: 'not_integrated',
    })
    const { app, el } = await mountPanel(api, 'zh-Hans', 'internal')

    expect(el.textContent).toContain('内测版，不受限')
    expect(el.querySelector('[data-testid="license-internal"]')).not.toBeNull()
    expect(el.querySelector('[data-testid="license-email"]')).toBeNull()
    expect(el.querySelector('[data-testid="license-activate"]')).toBeNull()
    expect(el.querySelector('[data-testid="license-refresh"]')).toBeNull()
    expect(el.querySelector('[data-testid="license-upgrade"]')).toBeNull()
    expect(api.licenseActivate).not.toHaveBeenCalled()
    app.unmount()
  })

  it('activates a public build with only the populated credential and refreshes status', async () => {
    const active = publicStatus({
      state: 'active',
      features: ['market.private.read', 'market.private.download'],
      tier: 'personal_commercial',
    })
    const api = licenseApi(publicStatus(), {
      licenseActivate: vi.fn(async () => active),
      licenseRefresh: vi.fn(async () => active),
    })
    const { app, el } = await mountPanel(api, 'zh-Hans', 'public')

    const email = el.querySelector('[data-testid="license-email"]') as HTMLInputElement
    const invite = el.querySelector('[data-testid="license-invite-code"]') as HTMLInputElement
    email.value = 'person@example.com'
    email.dispatchEvent(new Event('input'))
    invite.value = 'INVITE-123'
    invite.dispatchEvent(new Event('input'))
    ;(el.querySelector('[data-testid="license-activate"]') as HTMLButtonElement).click()
    await settle()

    expect(api.licenseActivate).toHaveBeenCalledWith({
      email: 'person@example.com',
      inviteCode: 'INVITE-123',
    })
    expect(el.textContent).toContain('market.private.read')
    expect(el.textContent).toContain('未接入')
    ;(el.querySelector('[data-testid="license-refresh"]') as HTMLButtonElement).click()
    await settle()
    expect(api.licenseRefresh).toHaveBeenCalledTimes(1)
    app.unmount()
  })

  it('keeps a public activation failure visible with its machine-readable code', async () => {
    const api = licenseApi(publicStatus(), {
      licenseActivate: vi.fn(async () => {
        throw { code: 'HTTP_REJECTED', message: 'Activation rejected' }
      }),
    })
    const { app, el } = await mountPanel(api, 'zh-Hans', 'public')

    const email = el.querySelector('[data-testid="license-email"]') as HTMLInputElement
    const password = el.querySelector('[data-testid="license-password"]') as HTMLInputElement
    email.value = 'person@example.com'
    email.dispatchEvent(new Event('input'))
    password.value = 'secret'
    password.dispatchEvent(new Event('input'))
    ;(el.querySelector('[data-testid="license-activate"]') as HTMLButtonElement).click()
    await settle()

    expect(el.querySelector('[data-testid="license-error"]')?.textContent).toContain('HTTP_REJECTED')
    app.unmount()
  })

  it('loads every registered locale without English fallback for the license title', async () => {
    vi.resetModules()
    const i18nModule = await import('@/i18n')
    const i18n = i18nModule.default
    let english = ''
    for (const locale of ['en', 'de', 'ja', 'fr', 'es', 'zh-Hans'] as const) {
      await i18nModule.loadLocaleMessages(locale)
      i18n.global.locale.value = locale
      const translated = i18n.global.t('setup.runtime.license.title')
      if (locale === 'en') english = translated
      console.log(`LICENSE_I18N ${locale} setup.runtime.license.title=${translated}`)
      expect(translated).not.toBe('setup.runtime.license.title')
      if (locale !== 'en') expect(translated).not.toBe(english)
    }
  })

  it('defaults the channel from app_version_info when no prop is injected', async () => {
    const api = licenseApi(publicStatus(), {
      getAppVersionInfo: vi.fn(async () => ({ buildChannel: 'internal' })),
    })
    const { app, el } = await mountPanel(api)

    expect(api.getAppVersionInfo).toHaveBeenCalledTimes(1)
    expect(el.querySelector('[data-testid="license-internal"]')).not.toBeNull()
    expect(el.querySelector('[data-testid="license-activate"]')).toBeNull()
    app.unmount()
  })

  it('keeps the internal command failure explicitly NOT_APPLICABLE', async () => {
    const api = licenseApi({
      buildChannel: 'internal',
      state: 'internal_unrestricted',
      features: [],
      supportCommercial: 'not_integrated',
    }, {
      licenseActivate: vi.fn(async (_payload?: unknown) => {
        throw { code: 'NOT_APPLICABLE', message: '内测版不包含商业授权命令' }
      }),
    })

    await expect(api.licenseActivate({ email: 'person@example.com', inviteCode: 'INVITE-123' }))
      .rejects.toMatchObject({ code: 'NOT_APPLICABLE', message: '内测版不包含商业授权命令' })
    const { app, el } = await mountPanel(api, 'zh-Hans', 'internal')
    expect(el.querySelector('[data-testid="license-activate"]')).toBeNull()
    app.unmount()
  })

  it.each([
    ['LICENSE_UNAUTHORIZED', 'Activation is unauthorized'],
    ['LICENSE_NETWORK_FAILED', 'License service is unreachable'],
    ['LICENSE_JWS_INVALID', 'Entitlement signature is invalid'],
  ])('renders structured failure %s with a non-empty message', async (code, message) => {
    const api = licenseApi(publicStatus(), {
      licenseActivate: vi.fn(async () => { throw { code, message } }),
    })
    const { app, el } = await mountPanel(api, 'zh-Hans', 'public')
    await submitInvite(el)

    const rendered = el.querySelector('[data-testid="license-error"]')?.textContent || ''
    expect(rendered).toContain(code)
    expect(rendered).toContain(message)
    expect(rendered).not.toContain('undefined')
    app.unmount()
  })

  it('normalizes an undefined rejection to a stable code and readable message', async () => {
    const api = licenseApi(publicStatus(), {
      licenseActivate: vi.fn(async () => { throw undefined }),
    })
    const { app, el } = await mountPanel(api, 'zh-Hans', 'public')
    await submitInvite(el)

    const rendered = el.querySelector('[data-testid="license-error"]')?.textContent || ''
    expect(rendered).toContain('LICENSE_REQUEST_FAILED')
    expect(rendered).toContain('授权操作未能完成。')
    expect(rendered).not.toContain('undefined')
    app.unmount()
  })
})
