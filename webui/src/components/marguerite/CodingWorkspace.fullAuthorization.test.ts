// @vitest-environment happy-dom
/**
 * CodingWorkspace.fullAuthorization.test.ts — vitest + @vue/test-utils.
 *
 * 覆盖：默认关闭时 Run / Test 仍先弹审批卡；开启后跳过审批卡直接
 * 执行并写审计记录；关闭后立即恢复审批；经暴露的 setter 开/关
 * 无需重新挂载即生效；拒绝路径不受影响。
 *
 * 挂载方式沿用 CodingWorkspace.toolchain.test.ts：probe 用永不
 * resolve 的 mock，让挂载时自动探测不改变任何状态。
 */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { nextTick } from 'vue'
import { mount } from '@vue/test-utils'
import i18n from '@/i18n'
import CodingWorkspace from './CodingWorkspace.vue'
import {
  FULL_AUTHORIZATION_AUDIT_KEY,
  FULL_AUTHORIZATION_PREFS_KEY,
} from '../../composables/useFullAuthorization'
import type { FullAuthorizationAuditEntry } from '../../composables/useFullAuthorization'

const { probeToolchainsMock } = vi.hoisted(() => ({
  probeToolchainsMock: vi.fn(),
}))

vi.mock('../../composables/useToolchainProbe', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../../composables/useToolchainProbe')>()
  return {
    ...actual,
    probeToolchains: (...args: unknown[]) => probeToolchainsMock(...args),
  }
})

type CodingVm = {
  setFullAuthorization: (value: boolean) => void
  fullAuthorizationEnabled: boolean
  pendingAction: { kind: 'run' | 'test' } | null
  lastRequest: string | null
}

function mountWorkspace() {
  return mount(CodingWorkspace, { props: {}, global: { plugins: [i18n] } })
}

function presetEnabled(): void {
  localStorage.setItem(
    FULL_AUTHORIZATION_PREFS_KEY,
    JSON.stringify({ enabled: true, enabledAt: '2026-11-30T05:00:00.000Z' }),
  )
}

function readAudit(): FullAuthorizationAuditEntry[] {
  const raw = localStorage.getItem(FULL_AUTHORIZATION_AUDIT_KEY)
  return raw ? (JSON.parse(raw) as FullAuthorizationAuditEntry[]) : []
}

beforeEach(() => {
  probeToolchainsMock.mockReset()
  probeToolchainsMock.mockImplementation(() => new Promise(() => {}))
  localStorage.removeItem(FULL_AUTHORIZATION_PREFS_KEY)
  localStorage.removeItem(FULL_AUTHORIZATION_AUDIT_KEY)
})

describe('CodingWorkspace — 完全授权开关', () => {
  it('默认关闭：点 Run 先弹审批卡，不执行、不留痕', async () => {
    const wrapper = mountWorkspace()
    await wrapper.find('[data-testid="run-btn"]').trigger('click')
    await nextTick()
    expect(wrapper.find('[data-testid="approval-card"]').exists()).toBe(true)
    expect(wrapper.emitted('run-requested')).toBeFalsy()
    expect(readAudit()).toEqual([])
    expect(wrapper.find('[data-testid="full-auth-notice"]').exists()).toBe(false)
  })

  it('默认关闭：点 Test 同样先弹审批卡', async () => {
    const wrapper = mountWorkspace()
    await wrapper.find('[data-testid="test-btn"]').trigger('click')
    await nextTick()
    expect(wrapper.find('[data-testid="approval-card"]').exists()).toBe(true)
    expect(wrapper.emitted('run-requested')).toBeFalsy()
  })

  it('开启后：点 Run 跳过审批卡直接执行，并写审计记录', async () => {
    presetEnabled()
    const wrapper = mountWorkspace()
    expect(wrapper.find('[data-testid="full-auth-notice"]').exists()).toBe(true)
    await wrapper.find('[data-testid="run-btn"]').trigger('click')
    await nextTick()
    expect(wrapper.find('[data-testid="approval-card"]').exists()).toBe(false)
    expect(wrapper.emitted('run-requested')).toEqual([[{ kind: 'run', projectId: 'android' }]])
    const audit = readAudit()
    expect(audit).toHaveLength(1)
    expect(audit[0].action).toBe('run')
    expect(audit[0].surface).toBe('coding')
    expect(audit[0].detail).toBe('android')
    expect(audit[0].via).toBe('full-authorization')
    expect(audit[0].actor).toBe('local-user')
    expect(audit[0].enabledAt).toBe('2026-11-30T05:00:00.000Z')
  })

  it('开启后：点 Test 同样跳过，审计记为 test', async () => {
    presetEnabled()
    const wrapper = mountWorkspace()
    await wrapper.find('[data-testid="test-btn"]').trigger('click')
    await nextTick()
    expect(wrapper.find('[data-testid="approval-card"]').exists()).toBe(false)
    expect(wrapper.emitted('run-requested')).toEqual([[{ kind: 'test', projectId: 'android' }]])
    expect(readAudit()).toHaveLength(1)
    expect(readAudit()[0].action).toBe('test')
  })

  it('关开关后：下一次 Run 立即恢复审批卡', async () => {
    presetEnabled()
    const wrapper = mountWorkspace()
    const vm = wrapper.vm as unknown as CodingVm
    vm.setFullAuthorization(false)
    await nextTick()
    expect(wrapper.find('[data-testid="full-auth-notice"]').exists()).toBe(false)
    await wrapper.find('[data-testid="run-btn"]').trigger('click')
    await nextTick()
    expect(wrapper.find('[data-testid="approval-card"]').exists()).toBe(true)
    expect(wrapper.emitted('run-requested')).toBeFalsy()
    expect(JSON.parse(localStorage.getItem(FULL_AUTHORIZATION_PREFS_KEY) as string)).toEqual({
      enabled: false,
      enabledAt: null,
    })
  })

  it('开开关后无需重新挂载：下一次 Run 即跳过', async () => {
    const wrapper = mountWorkspace()
    const vm = wrapper.vm as unknown as CodingVm
    vm.setFullAuthorization(true)
    await nextTick()
    await wrapper.find('[data-testid="run-btn"]').trigger('click')
    await nextTick()
    expect(wrapper.find('[data-testid="approval-card"]').exists()).toBe(false)
    expect(wrapper.emitted('run-requested')).toEqual([[{ kind: 'run', projectId: 'android' }]])
    expect(readAudit()).toHaveLength(1)
  })

  it('关闭时拒绝路径不受影响：弹卡 → 拒绝 → 不执行', async () => {
    const wrapper = mountWorkspace()
    const vm = wrapper.vm as unknown as CodingVm
    await wrapper.find('[data-testid="run-btn"]').trigger('click')
    await nextTick()
    await wrapper.find('[data-testid="approval-deny"]').trigger('click')
    await nextTick()
    expect(wrapper.find('[data-testid="approval-card"]').exists()).toBe(false)
    expect(wrapper.emitted('run-requested')).toBeFalsy()
    expect(vm.lastRequest).toContain('declined')
    expect(readAudit()).toEqual([])
  })
})
