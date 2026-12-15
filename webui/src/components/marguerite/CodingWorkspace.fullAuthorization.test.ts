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

/**
 * 后端未接线时，界面上的 Run / Test 按钮是禁用的（不给点击入口，见下方用例）。
 * 审批卡与完全授权的流转仍需覆盖：宿主可以调用组件暴露的 requestRun /
 * requestTest，这里统一经由这两个入口发起请求。
 */
function requestViaHost(wrapper: ReturnType<typeof mountWorkspace>, kind: 'run' | 'test'): void {
  const vm = wrapper.vm as unknown as { requestRun: () => void; requestTest: () => void }
  if (kind === 'run') vm.requestRun()
  else vm.requestTest()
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
  it('后端未接线：界面上的 Run / Test 禁用，点击不弹卡、不发请求、不留痕（开关开或关都一样）', async () => {
    for (const enabled of [false, true]) {
      if (enabled) presetEnabled()
      const wrapper = mountWorkspace()
      const run = wrapper.find('[data-testid="run-btn"]')
      const test = wrapper.find('[data-testid="test-btn"]')
      expect(run.attributes('disabled')).toBeDefined()
      expect(test.attributes('disabled')).toBeDefined()
      // 禁用原因写在 title 里，并经过词条（不是写死的某种语言）
      expect(run.attributes('title')).toBeTruthy()
      expect(test.attributes('title')).toBeTruthy()
      await run.trigger('click')
      await test.trigger('click')
      await nextTick()
      expect(wrapper.find('[data-testid="approval-card"]').exists()).toBe(false)
      expect(wrapper.emitted('run-requested')).toBeUndefined()
      expect(readAudit()).toEqual([])
      wrapper.unmount()
      localStorage.removeItem(FULL_AUTHORIZATION_PREFS_KEY)
    }
  })
  it('默认关闭：点 Run 先弹审批卡，不执行、不留痕', async () => {
    const wrapper = mountWorkspace()
    requestViaHost(wrapper, 'run')
    await nextTick()
    expect(wrapper.find('[data-testid="approval-card"]').exists()).toBe(true)
    expect(wrapper.emitted('run-requested')).toBeFalsy()
    expect(readAudit()).toEqual([])
    expect(wrapper.find('[data-testid="full-auth-notice"]').exists()).toBe(false)
  })

  it('默认关闭：点 Test 同样先弹审批卡', async () => {
    const wrapper = mountWorkspace()
    requestViaHost(wrapper, 'test')
    await nextTick()
    expect(wrapper.find('[data-testid="approval-card"]').exists()).toBe(true)
    expect(wrapper.emitted('run-requested')).toBeFalsy()
  })

  it('开启后：点 Run 跳过审批卡直接执行，并写审计记录', async () => {
    presetEnabled()
    const wrapper = mountWorkspace()
    const notice = wrapper.find('[data-testid="full-auth-notice"]')
    expect(notice.exists()).toBe(true)
    expect(notice.text()).toMatch(/does not execute|do not execute|不会执行/)
    requestViaHost(wrapper, 'run')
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
    requestViaHost(wrapper, 'test')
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
    requestViaHost(wrapper, 'run')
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
    requestViaHost(wrapper, 'run')
    await nextTick()
    expect(wrapper.find('[data-testid="approval-card"]').exists()).toBe(false)
    expect(wrapper.emitted('run-requested')).toEqual([[{ kind: 'run', projectId: 'android' }]])
    expect(readAudit()).toHaveLength(1)
  })

  it('关闭时拒绝路径不受影响：弹卡 → 拒绝 → 不执行', async () => {
    const wrapper = mountWorkspace()
    const vm = wrapper.vm as unknown as CodingVm
    requestViaHost(wrapper, 'run')
    await nextTick()
    await wrapper.find('[data-testid="approval-deny"]').trigger('click')
    await nextTick()
    expect(wrapper.find('[data-testid="approval-card"]').exists()).toBe(false)
    expect(wrapper.emitted('run-requested')).toBeFalsy()
    expect(vm.lastRequest).toContain('declined')
    expect(readAudit()).toEqual([])
  })
})
