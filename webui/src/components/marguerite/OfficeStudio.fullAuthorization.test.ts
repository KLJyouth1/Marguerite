// @vitest-environment happy-dom
/**
 * OfficeStudio.fullAuthorization.test.ts — vitest + @vue/test-utils.
 *
 * 覆盖：默认关闭时 .docx / .pptx 导出仍先弹审批卡；开启后跳过
 * 审批卡直接导出并写审计记录；关闭后立即恢复审批；经暴露的
 * setter 开/关无需重新挂载即生效；.md / .html 导出本来就没有
 * 审批卡，开启后不受影响、也不写审计记录。
 *
 * packs store 的 mock 与 URL 桩沿用 OfficeStudio.test.ts 的写法：
 * 只断言组件让 store 做什么、如何报告结果，不调真实网关。
 */
import { describe, expect, it, vi, beforeEach, afterEach } from 'vitest'
import { nextTick } from 'vue'
import { flushPromises, mount } from '@vue/test-utils'
import i18n from '@/i18n'
import OfficeStudio from './OfficeStudio.vue'
import {
  FULL_AUTHORIZATION_AUDIT_KEY,
  FULL_AUTHORIZATION_PREFS_KEY,
} from '../../composables/useFullAuthorization'
import type { FullAuthorizationAuditEntry } from '../../composables/useFullAuthorization'

const mocks = vi.hoisted(() => ({
  run: vi.fn(),
  selectPack: vi.fn(),
  selectAction: vi.fn(),
  setParam: vi.fn(),
  activePack: { value: { id: 'office-docs' } },
}))

vi.mock('@/capabilities/packs/store', () => ({
  useCapabilityPacks: () => mocks,
}))

type PackFormat = 'docx' | 'pptx'

const urlStubs = {
  createObjectURL: vi.fn((_blob: Blob) => 'blob:mock-url'),
  revokeObjectURL: vi.fn(),
}

function okResult(format: PackFormat) {
  return {
    ok: true,
    packId: 'office-docs',
    action: format,
    summary: '3 pages · 12.0 KB · 120 ms',
    files: [
      {
        name: format === 'docx' ? 'enterprise-document.docx' : 'enterprise-document.pptx',
        path: format === 'docx' ? '/srv/out/enterprise-document.docx' : '/srv/out/enterprise-document.pptx',
        bytes: 12345,
        mime: 'application/octet-stream',
        downloadUrl: '/api/office/download?id=abc',
      },
    ],
    preview: { kind: 'none' },
    warnings: [],
  }
}

type OfficeVm = {
  setFullAuthorization: (value: boolean) => void
  fullAuthorizationEnabled: boolean
  pendingPack: PackFormat | null
  exportBusy: boolean
}

function mountStudio() {
  return mount(OfficeStudio, { props: { initialDocType: 'enterprise' }, global: { plugins: [i18n] } })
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
  vi.clearAllMocks()
  mocks.activePack.value = { id: 'office-docs' }
  mocks.run.mockResolvedValue(okResult('docx'))
  urlStubs.createObjectURL = vi.fn((_blob: Blob) => 'blob:mock-url')
  urlStubs.revokeObjectURL = vi.fn()
  vi.stubGlobal('URL', {
    ...URL,
    createObjectURL: urlStubs.createObjectURL,
    revokeObjectURL: urlStubs.revokeObjectURL,
  })
  localStorage.removeItem(FULL_AUTHORIZATION_PREFS_KEY)
  localStorage.removeItem(FULL_AUTHORIZATION_AUDIT_KEY)
})

afterEach(() => {
  vi.unstubAllGlobals()
})

describe('OfficeStudio — 完全授权开关', () => {
  it('默认关闭：点 Export .docx 先弹审批卡，不调 run、不留痕', async () => {
    const wrapper = mountStudio()
    await wrapper.find('[data-testid="export-docx"]').trigger('click')
    await nextTick()
    expect(wrapper.find('[data-testid="approval-card"]').exists()).toBe(true)
    expect(mocks.run).not.toHaveBeenCalled()
    expect(readAudit()).toEqual([])
    expect(wrapper.find('[data-testid="full-auth-notice"]').exists()).toBe(false)
  })

  it('开启后：点 Export .docx 跳过审批卡直接导出，并写审计记录', async () => {
    presetEnabled()
    mocks.run.mockResolvedValue(okResult('docx'))
    const wrapper = mountStudio()
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {})
    try {
      expect(wrapper.find('[data-testid="full-auth-notice"]').exists()).toBe(true)
      await wrapper.find('[data-testid="export-docx"]').trigger('click')
      await flushPromises()
      await nextTick()
      expect(wrapper.find('[data-testid="approval-card"]').exists()).toBe(false)
      expect(mocks.run).toHaveBeenCalledTimes(1)
      expect(wrapper.find('[data-testid="export-note"]').text()).toContain(
        'enterprise-document.docx',
      )
      const audit = readAudit()
      expect(audit).toHaveLength(1)
      expect(audit[0].action).toBe('export-docx')
      expect(audit[0].surface).toBe('office')
      expect(audit[0].detail).toBe('enterprise · .docx')
      expect(audit[0].via).toBe('full-authorization')
      expect(audit[0].actor).toBe('local-user')
      expect(audit[0].enabledAt).toBe('2026-11-30T05:00:00.000Z')
    } finally {
      click.mockRestore()
    }
  })

  it('开启后：点 Export .pptx 同样跳过，审计记为 export-pptx', async () => {
    presetEnabled()
    mocks.run.mockResolvedValue(okResult('pptx'))
    const wrapper = mountStudio()
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {})
    try {
      await wrapper.find('[data-testid="export-pptx"]').trigger('click')
      await flushPromises()
      await nextTick()
      expect(wrapper.find('[data-testid="approval-card"]').exists()).toBe(false)
      expect(mocks.run).toHaveBeenCalledTimes(1)
      expect(readAudit()).toHaveLength(1)
      expect(readAudit()[0].action).toBe('export-pptx')
      expect(readAudit()[0].detail).toBe('enterprise · .pptx')
    } finally {
      click.mockRestore()
    }
  })

  it('关开关后：下一次导出立即恢复审批卡', async () => {
    presetEnabled()
    const wrapper = mountStudio()
    const vm = wrapper.vm as unknown as OfficeVm
    vm.setFullAuthorization(false)
    await nextTick()
    expect(wrapper.find('[data-testid="full-auth-notice"]').exists()).toBe(false)
    await wrapper.find('[data-testid="export-docx"]').trigger('click')
    await nextTick()
    expect(wrapper.find('[data-testid="approval-card"]').exists()).toBe(true)
    expect(mocks.run).not.toHaveBeenCalled()
    expect(JSON.parse(localStorage.getItem(FULL_AUTHORIZATION_PREFS_KEY) as string)).toEqual({
      enabled: false,
      enabledAt: null,
    })
  })

  it('开开关后无需重新挂载：下一次导出即跳过', async () => {
    mocks.run.mockResolvedValue(okResult('docx'))
    const wrapper = mountStudio()
    const vm = wrapper.vm as unknown as OfficeVm
    vm.setFullAuthorization(true)
    await nextTick()
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {})
    try {
      await wrapper.find('[data-testid="export-docx"]').trigger('click')
      await flushPromises()
      await nextTick()
      expect(wrapper.find('[data-testid="approval-card"]').exists()).toBe(false)
      expect(mocks.run).toHaveBeenCalledTimes(1)
      expect(readAudit()).toHaveLength(1)
    } finally {
      click.mockRestore()
    }
  })

  it('.md 导出本来就没有审批卡：开启后同样直接下载，且不写审计记录', async () => {
    presetEnabled()
    const wrapper = mountStudio()
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {})
    try {
      await wrapper.find('[data-testid="export-md"]').trigger('click')
      await nextTick()
      expect(wrapper.find('[data-testid="approval-card"]').exists()).toBe(false)
      expect(mocks.run).not.toHaveBeenCalled()
      expect(click).toHaveBeenCalled()
      expect(readAudit()).toEqual([])
    } finally {
      click.mockRestore()
    }
  })
})
