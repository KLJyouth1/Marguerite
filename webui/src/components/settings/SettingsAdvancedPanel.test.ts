// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import type { App } from 'vue'

const mounted: App[] = []

// 审批策略观测面（guard.approval.policy）在 onMounted 里经 api 模块取 rpc store；
// 本文件用 createApp 裸挂（无 pinia），所以必须 mock 掉 store，否则读取会落进错误态。
const rpcCall = vi.hoisted(() => vi.fn())
vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({
    call: rpcCall,
    state: 'connected',
    isConnected: true,
    supportsMethod: () => true,
    waitForConnection: async () => true,
    on: () => () => {},
  }),
}))

const policyPayload = {
  ok: true,
  unattendedAllowlist: false,
  levels: ['allow', 'ask', 'deny'],
  layers: ['tool', 'args', 'unattended'],
  ruleCount: 2,
  rules: [
    {
      id: 'r-shell-destructive',
      layer: 'args',
      tool: 'shell.exec',
      arg: { kind: 'destructive_command', pattern: 'rm -rf*' },
      level: 'deny',
      reason: 'destructive command blocked',
      unattended_only: false,
    },
    {
      id: 'r-unattended-net',
      layer: 'unattended',
      tool: 'http.fetch',
      level: 'ask',
      reason: 'network needs approval when unattended',
      unattended_only: true,
    },
  ],
}

beforeEach(() => {
  rpcCall.mockReset()
  rpcCall.mockImplementation(async (method: string, params?: Record<string, unknown>) => {
    if (method !== 'guard.approval.policy') return {}
    if (params && typeof params.tool === 'string' && params.tool) {
      return {
        ...structuredClone(policyPayload),
        evaluation: {
          level: 'deny',
          hit: true,
          rule: 'r-shell-destructive',
          layer: 'args',
          reason: 'destructive command blocked',
        },
      }
    }
    return structuredClone(policyPayload)
  })
})

afterEach(() => {
  while (mounted.length) mounted.pop()!.unmount()
  document.body.innerHTML = ''
  localStorage.clear()
  vi.doUnmock('@/components/settings/MemoryLearningGroup.vue')
})

describe('SettingsAdvancedPanel data maintenance entry', () => {
  it('keeps maintenance low in Advanced and emits navigation only after activation', async () => {
    vi.resetModules()
    vi.doMock('@/components/settings/MemoryLearningGroup.vue', () => ({
      default: { template: '<div />' },
    }))
    const { createApp, nextTick } = await import('vue')
    const i18n = (await import('@/i18n')).default
    i18n.global.locale.value = 'en'
    const Component = (await import('./SettingsAdvancedPanel.vue')).default
    const openDataMaintenance = vi.fn()
    const el = document.createElement('div')
    document.body.appendChild(el)
    const app = createApp(Component, { onOpenDataMaintenance: openDataMaintenance })
    app.use(i18n)
    app.mount(el)
    mounted.push(app)
    await nextTick()

    const rows = el.querySelectorAll('.control-row')
    const maintenance = el.querySelector<HTMLElement>('[data-testid="advanced-data-maintenance"]')!
    expect(rows.item(rows.length - 1)).toBe(maintenance)
    expect(maintenance.textContent).toContain('Data maintenance')
    expect(openDataMaintenance).not.toHaveBeenCalled()

    maintenance.querySelector<HTMLButtonElement>('button')!.click()
    await nextTick()
    expect(openDataMaintenance).toHaveBeenCalledTimes(1)
  })
})

async function mountAdvanced() {
  vi.resetModules()
  vi.doMock('@/components/settings/MemoryLearningGroup.vue', () => ({
    default: { template: '<div />' },
  }))
  const { createApp, nextTick } = await import('vue')
  const i18n = (await import('@/i18n')).default
  i18n.global.locale.value = 'en'
  const Component = (await import('./SettingsAdvancedPanel.vue')).default
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(Component)
  app.use(i18n)
  app.mount(el)
  mounted.push(app)
  for (let i = 0; i < 8; i++) await nextTick()
  return { el, nextTick }
}

describe('SettingsAdvancedPanel approval policy (guard.approval.policy)', () => {
  it('loads the rule table on mount and renders id/layer/tool/arg/level/reason/unattended_only', async () => {
    const { el } = await mountAdvanced()
    expect(rpcCall).toHaveBeenCalledWith('guard.approval.policy', {})

    const summary = el.querySelector('[data-testid="approval-policy-summary"]')!
    expect(summary.textContent).toContain('rules=2')
    expect(summary.textContent).toContain('unattendedAllowlist=false')
    expect(summary.textContent).toContain('allow/ask/deny')
    expect(summary.textContent).toContain('tool/args/unattended')

    const row = el.querySelector('[data-testid="approval-rule-r-shell-destructive"]')!
    expect(row.textContent).toContain('args')
    expect(row.textContent).toContain('shell.exec')
    expect(row.textContent).toContain('destructive_command')
    expect(row.textContent).toContain('rm -rf*')
    expect(row.textContent).toContain('deny')
    expect(row.textContent).toContain('destructive command blocked')
    expect(row.textContent).toContain('false')

    const unattendedRow = el.querySelector('[data-testid="approval-rule-r-unattended-net"]')!
    expect(unattendedRow.textContent).toContain('unattended')
    expect(unattendedRow.textContent).toContain('http.fetch')
    expect(unattendedRow.textContent).toContain('ask')
    expect(unattendedRow.textContent).toContain('true')
    expect(el.querySelector('[data-testid="approval-policy-error"]')).toBeNull()
  })

  it('surfaces ok:false as a readable error instead of an empty table', async () => {
    rpcCall.mockResolvedValue({ ok: false, error: 'guard disabled' })
    const { el } = await mountAdvanced()
    const error = el.querySelector('[data-testid="approval-policy-error"]')!
    expect(error.getAttribute('role')).toBe('alert')
    expect(error.textContent).toContain('guard.approval.policy')
    expect(error.textContent).toContain('guard disabled')
    expect(el.querySelector('[data-testid="approval-policy-summary"]')).toBeNull()
    expect(el.querySelector('.advanced-policy__table')).toBeNull()
  })

  it('surfaces a thrown rpc failure as a readable error', async () => {
    rpcCall.mockRejectedValue(new Error('connection lost'))
    const { el } = await mountAdvanced()
    const error = el.querySelector('[data-testid="approval-policy-error"]')!
    expect(error.textContent).toContain('guard.approval.policy')
    expect(error.textContent).toContain('connection lost')
  })

  it('probe sends tool/args/unattended and renders the evaluation verdict', async () => {
    const { el, nextTick } = await mountAdvanced()
    const toolInput = el.querySelector<HTMLInputElement>('[data-testid="approval-probe-tool"]')!
    toolInput.value = 'shell.exec'
    toolInput.dispatchEvent(new Event('input'))
    const argsInput = el.querySelector<HTMLInputElement>('[data-testid="approval-probe-args"]')!
    argsInput.value = '{"command":"rm -rf /"}'
    argsInput.dispatchEvent(new Event('input'))
    el.querySelector<HTMLInputElement>('[data-testid="approval-probe-unattended"]')!.click()
    await nextTick()

    el.querySelector<HTMLButtonElement>('[data-testid="approval-probe-run"]')!.click()
    for (let i = 0; i < 8; i++) await nextTick()

    expect(rpcCall).toHaveBeenCalledWith('guard.approval.policy', {
      tool: 'shell.exec',
      args: '{"command":"rm -rf /"}',
      unattended: true,
    })
    const result = el.querySelector('[data-testid="approval-probe-result"]')!
    expect(result.textContent).toContain('deny')
    expect(result.textContent).toContain('hit=true')
    expect(result.textContent).toContain('rule=r-shell-destructive')
    expect(result.textContent).toContain('layer=args')
    expect(result.textContent).toContain('destructive command blocked')
    expect(el.querySelector('[data-testid="approval-probe-error"]')).toBeNull()
  })
})
