// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { LicenseBuildChannel, LicenseStatus } from '@/platform'
import type { LocaleCode } from '@/i18n'

const settle = () => new Promise(resolve => setTimeout(resolve, 20))

function setDesktopApi(api: unknown): void {
  ;(window as unknown as { MargueriteDesktop?: unknown }).MargueriteDesktop = api
}

function licenseApi<T extends Record<string, unknown> = Record<string, never>>(status: LicenseStatus, overrides: T = {} as T) {
  return {
    licenseStatus: vi.fn(async () => status),
    licenseDeviceStart: vi.fn(async () => ({
      deviceCode: 'device-default',
      userCode: 'ABCD-EFGH',
      verificationUri: 'https://mg.gxggm.com/account/?device=ABCD-EFGH',
      expiresIn: 900,
      interval: 60,
    })),
    licenseDevicePoll: vi.fn(async () => status),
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

function membershipSnapshot(): NonNullable<LicenseStatus['membership']> {
  return {
    user_id: 'u1',
    orgs: [{
      org_id: 'org-1',
      tier_id: 'cloud_starter',
      tier_name: 'Creator',
      current_period_ends_at_ms: 1_800_000_000_000,
      grants: [{
        id: 'trial-1', plan_code: 'cloud_starter', days: 45,
        ends_at_ms: 1_790_000_000_000, granted_by: 'owner',
      }],
    }],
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

    expect(el.textContent).toContain('不适用（内测版）')
    expect(api.licenseStatus).not.toHaveBeenCalled()
    expect(el.querySelector('[data-testid="license-internal"]')).not.toBeNull()
    expect(el.querySelector('[data-testid="license-email"]')).toBeNull()
    expect(el.querySelector('[data-testid="license-activate"]')).toBeNull()
    expect(el.querySelector('[data-testid="license-refresh"]')).toBeNull()
    expect(el.querySelector('[data-testid="license-upgrade"]')).toBeNull()
    expect(api.licenseActivate).not.toHaveBeenCalled()
    app.unmount()
  })

  it('shows server-provided membership grants and their expiry without treating them as signed rights', async () => {
    const membership = membershipSnapshot()
    const active = publicStatus({
      state: 'active',
      features: ['workbench.chat'],
      membership,
    })
    const api = licenseApi(active)
    const { app, el } = await mountPanel(api, 'zh-Hans', 'public')

    const box = el.querySelector('[data-testid="license-membership"]')
    const org = membership.orgs[0]
    const grant = org.grants?.[0]
    expect(box).not.toBeNull()
    expect(box?.textContent).toContain('Creator')
    expect(box?.textContent).toContain('赠送 45 天')
    expect(box?.textContent).toContain('cloud_starter')
    expect(box?.textContent).toContain(new Date(org.current_period_ends_at_ms!).toLocaleString())
    expect(box?.textContent).toContain(new Date(grant!.ends_at_ms!).toLocaleString())
    app.unmount()
  })

  it('refreshes membership on first load without replacing local status on failure', async () => {
    const local = publicStatus({
      state: 'active',
      tier: 'local_tier',
      features: ['workbench.chat'],
      membership: membershipSnapshot(),
    })
    const refreshed = publicStatus({
      state: 'active',
      tier: 'refreshed_tier',
      features: ['workbench.chat'],
      membership: membershipSnapshot(),
    })
    const api = licenseApi(local, {
      licenseRefresh: vi.fn(async () => refreshed),
    })
    const first = await mountPanel(api, 'zh-Hans', 'public')
    expect(api.licenseStatus).toHaveBeenCalledTimes(1)
    expect(api.licenseRefresh).toHaveBeenCalledTimes(1)
    expect(first.el.textContent).toContain('refreshed_tier')
    expect(first.el.querySelector('[data-testid="license-membership"]')).not.toBeNull()
    first.app.unmount()

    const failing = licenseApi(local, {
      licenseRefresh: vi.fn(async () => { throw { code: 'LICENSE_NETWORK_FAILED', message: 'offline' } }),
    })
    const second = await mountPanel(failing, 'zh-Hans', 'public')
    expect(second.el.querySelector('[data-testid="license-state"]')?.textContent).toContain('已授权')
    expect(second.el.textContent).toContain('local_tier')
    expect(second.el.textContent).toContain('workbench.chat')
    expect(second.el.querySelector('[data-testid="license-membership"]')?.textContent).toContain('Creator')
    expect(second.el.querySelector('[data-testid="license-error"]')?.textContent).toContain('LICENSE_NETWORK_FAILED')
    expect(failing.licenseRefresh).toHaveBeenCalledTimes(1)
    second.app.unmount()
  })

  it('does not auto-refresh a restricted status and unmount the public activation form', async () => {
    const api = licenseApi(publicStatus(), {
      licenseRefresh: vi.fn(async () => publicStatus({ state: 'active' })),
    })
    const { app, el } = await mountPanel(api, 'zh-Hans', 'public')

    expect(api.licenseStatus).toHaveBeenCalledTimes(1)
    expect(api.licenseRefresh).not.toHaveBeenCalled()
    expect(el.querySelector('[data-testid="license-email"]')).not.toBeNull()
    expect(el.querySelector('[data-testid="license-invite-code"]')).not.toBeNull()
    app.unmount()
  })

  it('activates a public build with only the populated credential and refreshes status', async () => {
    const active = publicStatus({
      state: 'active',
      features: ['market.private.read', 'market.private.download'],
      tier: 'personal_commercial',
      siteBaseUrl: 'https://mg.gxggm.com',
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
    expect(el.textContent).toContain('https://mg.gxggm.com')
    expect(
      el.querySelector('[data-testid="license-account-portal"]')?.getAttribute('href'),
    ).toBe('https://mg.gxggm.com/account/')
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

  it('starts a device-code login and applies the approved desktop license', async () => {
    const active = publicStatus({
      state: 'active',
      tier: 'personal_commercial',
      features: ['market.private.read'],
    })
    const api = licenseApi(publicStatus(), {
      licenseDeviceStart: vi.fn(async () => ({
        deviceCode: 'device-opaque-code',
        userCode: 'ABCD-1234',
        verificationUri: 'https://mg.gxggm.com/account/?device=ABCD-1234',
        expiresIn: 900,
        interval: 60,
      })),
      licenseDevicePoll: vi.fn(async () => active),
    })
    const { app, el } = await mountPanel(api, 'zh-Hans', 'public')

    ;(el.querySelector('[data-testid="license-device-start"]') as HTMLButtonElement).click()
    await settle()
    expect(api.licenseDeviceStart).toHaveBeenCalledTimes(1)
    expect(el.querySelector('[data-testid="license-device-code"]')?.textContent).toContain('ABCD-1234')
    expect(el.querySelector('.license-panel__portal')?.getAttribute('href'))
      .toBe('https://mg.gxggm.com/account/?device=ABCD-1234')

    ;(el.querySelector('[data-testid="license-device-check"]') as HTMLButtonElement).click()
    await settle()
    expect(api.licenseDevicePoll).toHaveBeenCalledWith('device-opaque-code')
    expect(el.textContent).toContain('personal_commercial')
    expect(el.textContent).toContain('market.private.read')
    expect(el.querySelector('[data-testid="license-device"]')).toBeNull()
    app.unmount()
  })

  it('renders plan and payment-method choices and pays with account balance', async () => {
    const active = publicStatus({
      state: 'active',
      tier: 'personal_commercial',
      features: ['market.private.read'],
    })
    const store = {
      plans: [{
        code: 'cloud_starter',
        name: 'Marguerite M Lite',
        price_minor: 3900,
        currency: 'CNY',
        token_quota: 3_000_000,
        rpm: 30,
        max_concurrency: 2,
        key_limit: 2,
        allowed_models: ['marguerite-m-lite'],
        features: ['market.private.read'],
        highlight: false,
      }],
      balance: { available_minor: 10_000, currency: 'CNY' },
      current: { tier_id: 'personal_commercial', name: '个人商业版' },
      methods: [
        { id: 'balance', label: '账户余额', enabled: true },
        { id: 'wechat', label: '微信支付', enabled: false, reason: '后续接入' },
      ],
    }
    const api = licenseApi(active, {
      licenseStore: vi.fn(async () => store),
      licenseOrder: vi.fn(async () => ({
        order: { id: 'order-1', status: 'paid', amount_minor: 3900, payable_minor: 0, currency: 'CNY' },
        balance: { available_minor: 6_100, currency: 'CNY' },
        current: { tier_id: 'personal_commercial', name: '个人商业版' },
      })),
    })
    const { app, el } = await mountPanel(api, 'zh-Hans', 'public')

    expect(el.querySelector('[data-testid="license-store"]')).not.toBeNull()
    expect(el.textContent).toContain('Marguerite M Lite')
    expect(el.textContent).toContain('账户余额')
    expect(el.textContent).toContain('微信支付')
    expect(el.textContent).toContain('后续接入')
    const pay = el.querySelector('[data-testid="license-store-pay"]') as HTMLButtonElement
    expect(pay.disabled).toBe(false)
    pay.click()
    await settle()

    expect(api.licenseOrder).toHaveBeenCalledTimes(1)
    const [planCode, key] = (api.licenseOrder as ReturnType<typeof vi.fn>).mock.calls[0]
    expect(planCode).toBe('cloud_starter')
    expect(typeof key).toBe('string')
    expect((key as string).length).toBeGreaterThan(7)
    expect(el.querySelector('[data-testid="license-store-notice"]')?.textContent).toContain('支付成功')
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

/* ═══ P0-5 授权三态诚实显示（已登录 / 未登录 / 离线）═══ */
describe('LicensePanel — auth triad (P0-5)', () => {
  it('treats an unrestricted internal build as an available (signed-in) state', async () => {
    const api = licenseApi({
      buildChannel: 'internal',
      state: 'internal_unrestricted',
      features: [],
      supportCommercial: 'not_integrated',
    })
    const { app, el } = await mountPanel(api, 'zh-Hans', 'internal')
    const triad = el.querySelector('[data-testid="license-triad"]')
    expect(triad?.getAttribute('data-triad')).toBe('signed-in')
    expect(triad?.textContent).toContain('内测版')
    app.unmount()
  })

  it('reports signed-in with a real userId only when the server returns one', async () => {
    const active = publicStatus({
      state: 'active',
      membership: membershipSnapshot(),
    })
    const { app, el } = await mountPanel(licenseApi(active), 'zh-Hans', 'public')
    const triad = el.querySelector('[data-testid="license-triad"]')
    expect(triad?.getAttribute('data-triad')).toBe('signed-in')
    expect(triad?.textContent).toContain('u1')
    app.unmount()
  })

  it('never fabricates a userId when membership is absent', async () => {
    const active = publicStatus({ state: 'active', membership: null })
    const { app, el } = await mountPanel(licenseApi(active), 'zh-Hans', 'public')
    const triad = el.querySelector('[data-testid="license-triad"]')
    expect(triad?.getAttribute('data-triad')).toBe('signed-in')
    expect(triad?.querySelector('.license-panel__triad-user')).toBeNull()
    expect(triad?.textContent).not.toContain('undefined')
    app.unmount()
  })

  it('reports signed-out for a restricted status with no network error', async () => {
    const { app, el } = await mountPanel(licenseApi(publicStatus({ state: 'restricted' })), 'zh-Hans', 'public')
    const triad = el.querySelector('[data-testid="license-triad"]')
    expect(triad?.getAttribute('data-triad')).toBe('signed-out')
    app.unmount()
  })

  it('reports offline for offline_grace with user-visible offline copy, not just a machine marker', async () => {
    const grace = publicStatus({ state: 'offline_grace', membership: membershipSnapshot() })
    const { app, el } = await mountPanel(licenseApi(grace), 'zh-Hans', 'public')
    const triad = el.querySelector('[data-testid="license-triad"]')
    expect(triad?.getAttribute('data-triad')).toBe('offline')
    expect(triad?.textContent).toContain('离线模式')
    expect(triad?.textContent).toContain('无法校验授权')
    app.unmount()
  })

  it('renders a distinct human-readable message for each triad state', async () => {
    const cases: Array<[LicenseStatus, string]> = [
      [publicStatus({ state: 'active', membership: membershipSnapshot() }), '已登录'],
      [publicStatus({ state: 'restricted' }), '未登录'],
      [publicStatus({ state: 'offline_grace' }), '离线模式'],
    ]
    for (const [status, copy] of cases) {
      const { app, el } = await mountPanel(licenseApi(status), 'zh-Hans', 'public')
      expect(el.querySelector('[data-testid="license-triad"]')?.textContent).toContain(copy)
      app.unmount()
    }
  })

  it('reports offline on a structured network failure and keeps the local authorization state', async () => {
    const local = publicStatus({ state: 'active', tier: 'local_tier', membership: membershipSnapshot() })
    const api = licenseApi(local, {
      licenseRefresh: vi.fn(async () => { throw { code: 'LICENSE_NETWORK_FAILED', message: 'offline' } }),
    })
    const { app, el } = await mountPanel(api, 'zh-Hans', 'public')
    const triad = el.querySelector('[data-testid="license-triad"]')
    expect(triad?.getAttribute('data-triad')).toBe('offline')
    // 失败保留本地授权，不伪装成功也不清除已有权益。
    expect(el.querySelector('[data-testid="license-state"]')?.textContent).toContain('已授权')
    expect(el.textContent).toContain('local_tier')
    app.unmount()
  })
})
