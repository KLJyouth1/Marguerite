// @vitest-environment happy-dom
/**
 * FullAuthorizationToggle.test.ts — vitest + @vue/test-utils.
 *
 * 覆盖：默认关闭且无风险提示、勾选开启后出现风险提示并写偏好、
 * 取消勾选恢复关闭、从预置的开启偏好挂载即显示提示、非法偏好
 * 回退关闭、审计条数如实显示。
 *
 * 写法说明（沿用 ios-card 测试的经验）：happy-dom 下合成 click
 * 不翻转 checkbox，所以用“设 checked 属性 + 派发组件实际监听
 * 的 change 事件”的公开写法驱动开关。
 */
import { beforeEach, describe, expect, it } from 'vitest'
import { nextTick } from 'vue'
import { mount } from '@vue/test-utils'
import i18n from '@/i18n'
import zhHans from '@/locales/zh-Hans.json'
import FullAuthorizationToggle from './FullAuthorizationToggle.vue'
import {
  FULL_AUTHORIZATION_AUDIT_KEY,
  FULL_AUTHORIZATION_PREFS_KEY,
  FULL_AUTHORIZATION_WARNING_BODY,
} from '../../composables/useFullAuthorization'

function readPrefs(): { enabled: boolean; enabledAt: string | null } {
  return JSON.parse(localStorage.getItem(FULL_AUTHORIZATION_PREFS_KEY) as string)
}

async function setChecked(
  wrapper: ReturnType<typeof mount>,
  checked: boolean,
): Promise<void> {
  const box = wrapper.find('[data-testid="full-authorization-checkbox"]')
  ;(box.element as HTMLInputElement).checked = checked
  await box.trigger('change')
  await nextTick()
}

beforeEach(() => {
  i18n.global.setLocaleMessage('zh-Hans', zhHans)
  i18n.global.locale.value = 'zh-Hans'
  localStorage.removeItem(FULL_AUTHORIZATION_PREFS_KEY)
  localStorage.removeItem(FULL_AUTHORIZATION_AUDIT_KEY)
})

describe('FullAuthorizationToggle', () => {
  it('默认关闭：复选框未勾选，不显示风险提示', () => {
    const wrapper = mount(FullAuthorizationToggle, { global: { plugins: [i18n] } })
    const box = wrapper.find('[data-testid="full-authorization-checkbox"]')
    expect((box.element as HTMLInputElement).checked).toBe(false)
    expect(wrapper.find('[data-testid="full-authorization-warning"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="full-authorization-audit-count"]').text()).toContain('0 次')
  })

  it('勾选后开启：出现风险提示文案，偏好写入 localStorage', async () => {
    const wrapper = mount(FullAuthorizationToggle, { global: { plugins: [i18n] } })
    await setChecked(wrapper, true)
    const warning = wrapper.find('[data-testid="full-authorization-warning"]')
    expect(warning.exists()).toBe(true)
    expect(warning.text()).toContain('完全授权已开启')
    expect(warning.text()).toContain('不再弹出审批卡')
    expect(warning.text()).toContain('风险自担')
    expect(warning.text()).toContain('随时可以关闭')
    expect(warning.text()).toContain(FULL_AUTHORIZATION_WARNING_BODY.slice(0, 20))
    expect(readPrefs().enabled).toBe(true)
    expect(readPrefs().enabledAt).not.toBeNull()
  })

  it('取消勾选后关闭：提示消失，偏好写回关闭', async () => {
    const wrapper = mount(FullAuthorizationToggle, { global: { plugins: [i18n] } })
    await setChecked(wrapper, true)
    expect(wrapper.find('[data-testid="full-authorization-warning"]').exists()).toBe(true)
    await setChecked(wrapper, false)
    expect(wrapper.find('[data-testid="full-authorization-warning"]').exists()).toBe(false)
    expect(readPrefs()).toEqual({ enabled: false, enabledAt: null })
  })

  it('从预置的开启偏好挂载：复选框已勾选，风险提示直接可见', () => {
    localStorage.setItem(
      FULL_AUTHORIZATION_PREFS_KEY,
      JSON.stringify({ enabled: true, enabledAt: '2026-11-30T05:00:00.000Z' }),
    )
    const wrapper = mount(FullAuthorizationToggle, { global: { plugins: [i18n] } })
    expect((wrapper.find('[data-testid="full-authorization-checkbox"]').element as HTMLInputElement).checked).toBe(true)
    expect(wrapper.find('[data-testid="full-authorization-warning"]').exists()).toBe(true)
  })

  it('非法偏好回退默认关闭：复选框未勾选，无风险提示', () => {
    localStorage.setItem(FULL_AUTHORIZATION_PREFS_KEY, '{"enabled":"yes"}')
    const wrapper = mount(FullAuthorizationToggle, { global: { plugins: [i18n] } })
    expect((wrapper.find('[data-testid="full-authorization-checkbox"]').element as HTMLInputElement).checked).toBe(false)
    expect(wrapper.find('[data-testid="full-authorization-warning"]').exists()).toBe(false)
  })

  it('审计条数如实显示已记录的跳过次数', () => {
    localStorage.setItem(
      FULL_AUTHORIZATION_AUDIT_KEY,
      JSON.stringify([
        {
          at: '2026-11-30T05:00:00.000Z',
          action: 'run',
          surface: 'coding',
          detail: 'android',
          via: 'full-authorization',
          actor: 'local-user',
          enabledAt: '2026-11-30T04:59:00.000Z',
        },
        {
          at: '2026-11-30T05:01:00.000Z',
          action: 'export-docx',
          surface: 'office',
          detail: 'enterprise · .docx',
          via: 'full-authorization',
          actor: 'local-user',
          enabledAt: '2026-11-30T04:59:00.000Z',
        },
      ]),
    )
    const wrapper = mount(FullAuthorizationToggle, { global: { plugins: [i18n] } })
    expect(wrapper.find('[data-testid="full-authorization-audit-count"]').text()).toContain('2 次')
  })
})
