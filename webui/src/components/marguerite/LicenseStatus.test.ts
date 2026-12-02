// @vitest-environment happy-dom
/**
 * LicenseStatus.test.ts — vitest-style tests for LicenseStatus.vue.
 *
 * Run in the webui with:
 *   npm run test:unit -- src/components/marguerite/LicenseStatus.test.ts
 *
 * LicenseStatus is a props-only honesty card: it makes no network requests,
 * calls no Tauri command and reads no local license file. The host passes the
 * license in (or loading / error); anything the host did not pass renders as
 * "未返回" and any unrecognised status renders as "未知状态". These tests lock
 * that in: no field is ever invented, and no state is ever presented as
 * authorised when it was not read.
 *
 * The component uses vue-i18n (useI18n), so mounts go through a small test
 * i18n instance (zh-Hans default, en available for the locale-switch test).
 * The real locale JSONs do NOT have the license.status.* keys yet; the exact
 * keys to add are listed in docs/design/commerce-i18n-keys-2026-11-30.md.
 */
import { describe, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import { createI18n } from 'vue-i18n'
import LicenseStatus, { type LicenseInfo } from './LicenseStatus.vue'

const messages = {
  'zh-Hans': {
    license: {
      status: {
        title: '许可状态',
        loading: '正在读取许可状态…',
        notLoaded: '未读取到许可。',
        notReturned: '未返回',
        tier: '档位',
        status: '状态',
        expiresAt: '到期时间',
        seats: '席位',
        source: '数据来源',
        hint: '许可状态只来自传入的数据；未读取到的不代表没有。',
        active: '正常',
        trial: '试用中',
        expired: '已过期',
        revoked: '已吊销',
        suspended: '已暂停',
        unknown: '未知状态',
        errorUnauthenticated: '未登录：请先登录后再查看许可。',
        errorUnavailable: '许可接口不可用，暂无法显示。',
      },
    },
  },
  en: {
    license: {
      status: {
        title: 'License status',
        loading: 'Loading license status…',
        notLoaded: 'No license was read.',
        notReturned: 'Not returned',
        tier: 'Tier',
        status: 'Status',
        expiresAt: 'Expires',
        seats: 'Seats',
        source: 'Source',
        hint: 'License status only reflects the data passed in; not read does not mean absent.',
        active: 'Active',
        trial: 'Trial',
        expired: 'Expired',
        revoked: 'Revoked',
        suspended: 'Suspended',
        unknown: 'Unknown status',
        errorUnauthenticated: 'Not signed in: sign in to view your license.',
        errorUnavailable: 'License service unavailable.',
      },
    },
  },
}

function mountCard(props: { license?: LicenseInfo | null; loading?: boolean; error?: string | null } = {}, locale = 'zh-Hans') {
  const i18n = createI18n({ legacy: false, locale, fallbackLocale: 'en', messages })
  return mount(LicenseStatus, { props, global: { plugins: [i18n] } })
}

const fullLicense: LicenseInfo = {
  tier: 'Pro',
  status: 'active',
  expiresAt: '2027-01-31',
  seatsUsed: 3,
  seatsLimit: 5,
  source: '官网账户接口',
}

describe('LicenseStatus', () => {
  it('loading 时只显示“正在读取”，不渲染许可行', () => {
    const w = mountCard({ loading: true, license: fullLicense })
    expect(w.get('[data-testid="license-loading"]').text()).toContain('正在读取')
    expect(w.find('[data-testid="license-tier"]').exists()).toBe(false)
    expect(w.attributes('data-state')).toBe('loading')
  })

  it('error=unauthenticated 时显示登录引导，不显示许可', () => {
    const w = mountCard({ error: 'unauthenticated', license: fullLicense })
    expect(w.get('[data-testid="license-error"]').text()).toContain('未登录')
    expect(w.find('[data-testid="license-tier"]').exists()).toBe(false)
    expect(w.attributes('data-state')).toBe('error')
  })

  it('error=unavailable 时显示不可用，不伪装成已读取', () => {
    const w = mountCard({ error: 'unavailable' })
    expect(w.get('[data-testid="license-error"]').text()).toContain('不可用')
    expect(w.find('[data-testid="license-tier"]').exists()).toBe(false)
  })

  it('未传 license 且无 loading/error 时写“未读取到许可”', () => {
    const w = mountCard({})
    expect(w.get('[data-testid="license-none"]').text()).toContain('未读取到许可')
    expect(w.attributes('data-state')).toBe('none')
  })

  it('完整许可：档位、状态、到期、席位、来源都按传入值渲染', () => {
    const w = mountCard({ license: fullLicense })
    expect(w.get('[data-testid="license-tier"]').text()).toBe('Pro')
    expect(w.get('[data-testid="license-status"]').text()).toBe('正常')
    expect(w.get('[data-testid="license-expires"]').text()).toBe('2027-01-31')
    expect(w.get('[data-testid="license-seats"]').text()).toBe('3 / 5')
    expect(w.get('[data-testid="license-source"]').text()).toBe('官网账户接口')
  })

  it('expired 许可显示“已过期”，不写成正常', () => {
    const w = mountCard({ license: { ...fullLicense, status: 'expired' } })
    expect(w.get('[data-testid="license-status"]').text()).toBe('已过期')
    expect(w.get('.license-status__badge').attributes('data-license-status')).toBe('expired')
  })

  it('无法识别的 status 显示“未知状态”，不猜成正常', () => {
    const w = mountCard({ license: { tier: 'Pro', status: 'grace_period' } })
    expect(w.get('[data-testid="license-status"]').text()).toBe('未知状态')
  })

  it('席位只给了一个数字时写“未返回”，不补 0', () => {
    const w = mountCard({ license: { ...fullLicense, seatsLimit: null } })
    expect(w.get('[data-testid="license-seats"]').text()).toBe('未返回')
  })

  it('到期时间未传时写“未返回”，不编一个日期', () => {
    const w = mountCard({ license: { tier: 'Pro', status: 'active', expiresAt: null } })
    expect(w.get('[data-testid="license-expires"]').text()).toBe('未返回')
  })

  it('档位未传时写“未返回”，不默认写免费档', () => {
    const w = mountCard({ license: { status: 'active' } })
    expect(w.get('[data-testid="license-tier"]').text()).toBe('未返回')
  })

  it('切换到 en 后标题变化', () => {
    const w = mountCard({ license: fullLicense }, 'en')
    expect(w.get('#licenseStatusTitle').text()).toBe('License status')
    expect(w.get('[data-testid="license-status"]').text()).toBe('Active')
  })
})
