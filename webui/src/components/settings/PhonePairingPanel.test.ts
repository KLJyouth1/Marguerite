// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest'
import type { App } from 'vue'

// 与 core/src/gateway/phone.rs 的 handler 逐字段对齐的夹具：
// - node.pairing.issue → {ok, code, label, scopes, expires_in_ms, issued_at_ms}
// - node.devices.list  → {ok, devices:[{id,label,scopes,granted_at_ms,last_seen_at_ms,revoked,active}], pending_pairings}
// - node.device.revoke → 入参 {id}（不是 device_id），返回 {ok, revoked, id}
// - node.device.upgrade → 入参 {id, role}（role 与 scopes 互斥），返回 {ok, upgraded, id, scopes, role}

const ALL_METHODS = [
  'node.pairing.issue',
  'node.devices.list',
  'node.device.revoke',
  'node.device.upgrade',
]

const mounted: Array<{ app: App; el: HTMLElement }> = []

async function settle(): Promise<void> {
  for (let i = 0; i < 8; i++) await Promise.resolve()
  await new Promise(resolve => setTimeout(resolve, 10))
}

async function waitForText(el: HTMLElement, text: string): Promise<void> {
  await vi.waitFor(() => {
    expect(el.textContent).toContain(text)
  }, { timeout: 1000, interval: 10 })
}

function activeDevice() {
  return {
    id: 'dev-1234567890abcdef',
    label: 'Li phone',
    scopes: ['observe'],
    granted_at_ms: 1_720_000_000_000,
    last_seen_at_ms: 1_720_000_600_000,
    revoked: false,
    active: true,
  }
}

function revokedDevice() {
  return {
    id: 'dev-9876543210fdecba',
    label: '',
    scopes: ['observe'],
    granted_at_ms: 1_710_000_000_000,
    last_seen_at_ms: null,
    revoked: true,
    active: false,
  }
}

function devicesList(devices: unknown[], pendingPairings = 0) {
  return { ok: true, devices, pending_pairings: pendingPairings }
}

function issueResponse(overrides: Record<string, unknown> = {}) {
  return {
    ok: true,
    code: 'K7M2QP',
    label: 'Li phone',
    scopes: ['observe'],
    expires_in_ms: 300_000,
    issued_at_ms: Date.now(),
    ...overrides,
  }
}

interface MountOptions {
  methods?: string[]
  call?: ReturnType<typeof vi.fn>
  confirm?: ReturnType<typeof vi.fn>
}

async function mountPanel(options: MountOptions = {}) {
  vi.resetModules()
  document.body.innerHTML = ''
  const methods = options.methods ?? ['node.pairing.issue', 'node.devices.list', 'node.device.revoke']
  const call = options.call ?? vi.fn(async (method: string) => {
    if (method === 'node.devices.list') return devicesList([activeDevice(), revokedDevice()])
    return {}
  })
  const rpc = {
    state: 'connected',
    isConnected: true,
    waitForConnection: vi.fn(async () => {}),
    supportsMethod: vi.fn((method: string) => methods.includes(method)),
    markMethodUnavailable: vi.fn(),
    call,
  }
  vi.doMock('@/stores/rpc', () => ({ useRpcStore: () => rpc }))
  const confirm = options.confirm ?? vi.fn(async () => true)
  vi.doMock('@/composables/useConfirm', () => ({ useConfirm: () => ({ confirm }) }))

  const { createApp, nextTick } = await import('vue')
  const i18n = (await import('@/i18n')).default
  i18n.global.locale.value = 'en'
  const Component = (await import('./PhonePairingPanel.vue')).default
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(Component)
  app.use(i18n)
  app.mount(el)
  mounted.push({ app, el })
  await settle()
  await nextTick()
  return { el, rpc, call, confirm, nextTick }
}

function rpcError(code: string, message: string): Error & { code: string } {
  return Object.assign(new Error(message), { code })
}

afterEach(() => {
  while (mounted.length) mounted.pop()!.app.unmount()
  vi.doUnmock('@/stores/rpc')
  vi.doUnmock('@/composables/useConfirm')
  vi.restoreAllMocks()
  document.body.innerHTML = ''
})

describe('PhonePairingPanel', () => {
  it('loads the pairing ledger and renders label / id summary / status per row', async () => {
    const { el, call } = await mountPanel()
    await waitForText(el, 'Li phone')
    expect(call).toHaveBeenCalledWith('node.devices.list', {})

    const rows = el.querySelectorAll('[data-testid="phone-pairing-device-row"]')
    expect(rows.length).toBe(2)
    // device_id 摘要 + 吊销状态如实呈现；空 label 回落为 id 而非编造名字。
    expect(rows[0].textContent).toContain('dev-1234')
    expect(rows[0].textContent).toContain('Active')
    expect(rows[1].textContent).toContain('dev-9876')
    expect(rows[1].textContent).toContain('Revoked')
    // 已撤销行不再提供撤销按钮（重复撤销在 core 里返回 revoked:false，是无效动作）。
    expect(rows[1].querySelector('[data-testid^="phone-pairing-revoke-"]')).toBeNull()
  })

  it('shows the honest empty state instead of fabricated rows', async () => {
    const call = vi.fn(async (method: string) => {
      if (method === 'node.devices.list') return devicesList([])
      return {}
    })
    const { el } = await mountPanel({ call })
    await waitForText(el, 'No paired devices yet')
    expect(el.querySelectorAll('[data-testid="phone-pairing-device-row"]').length).toBe(0)
  })

  it('degrades honestly when the gateway lacks the node.* methods', async () => {
    const call = vi.fn(async () => ({}))
    const { el } = await mountPanel({ methods: [], call })
    await waitForText(el, 'does not support pairing')
    // 降级态不报错刷屏，也不打注定失败的调用。
    expect(call).not.toHaveBeenCalled()
    expect(el.querySelector('[role="alert"]')).toBeNull()
  })

  it('treats a runtime METHOD_NOT_FOUND reply as the same unsupported state', async () => {
    const call = vi.fn(async () => {
      throw rpcError('METHOD_NOT_FOUND', 'unknown method: node.devices.list')
    })
    const { el } = await mountPanel({ call })
    await waitForText(el, 'does not support pairing')
    expect(el.querySelector('[data-testid="phone-pairing-list-error"]')).toBeNull()
  })

  it('issues a pairing code and shows the big code with a countdown', async () => {
    let issueCount = 0
    const call = vi.fn(async (method: string) => {
      if (method === 'node.devices.list') return devicesList([])
      if (method === 'node.pairing.issue') {
        issueCount += 1
        return issueResponse({ code: issueCount === 1 ? 'K7M2QP' : 'B3X9WD' })
      }
      return {}
    })
    const { el, nextTick } = await mountPanel({ call })

    const input = el.querySelector<HTMLInputElement>('[data-testid="phone-pairing-label-input"]')!
    input.value = 'Li phone'
    input.dispatchEvent(new Event('input'))
    await nextTick()
    el.querySelector<HTMLButtonElement>('[data-testid="phone-pairing-issue-btn"]')!.click()
    await settle()

    expect(call).toHaveBeenCalledWith('node.pairing.issue', { label: 'Li phone' })
    expect(el.querySelector('[data-testid="phone-pairing-code"]')?.textContent).toBe('K7M2QP')
    expect(el.querySelector('[data-testid="phone-pairing-countdown"]')?.textContent)
      .toContain('Expires in 5:00')
    // 未过期前重复签发：core 语义是旧码仍有效，UI 必须如实说明而不是假装顶替。
    el.querySelector<HTMLButtonElement>('[data-testid="phone-pairing-issue-btn"]')!.click()
    await settle()
    expect(el.querySelector('[data-testid="phone-pairing-superseded"]')?.textContent)
      .toContain('stays valid')
  })

  it('omits an empty label instead of sending junk to the gateway', async () => {
    const call = vi.fn(async (method: string) => {
      if (method === 'node.devices.list') return devicesList([activeDevice()], 1)
      if (method === 'node.pairing.issue') return issueResponse({ label: '手机' })
      return {}
    })
    const { el } = await mountPanel({ call })
    el.querySelector<HTMLButtonElement>('[data-testid="phone-pairing-issue-btn"]')!.click()
    await settle()
    expect(call).toHaveBeenCalledWith('node.pairing.issue', {})
    // pending_pairings 来自台账真实数字（静默刷新后被更新为返回的 1）。
    await waitForText(el, '1 un-redeemed pairing code(s) pending')
  })

  it('surfaces core stable error codes as honest copy (PAIRING_QUEUE_FULL)', async () => {
    const call = vi.fn(async (method: string) => {
      if (method === 'node.devices.list') return devicesList([activeDevice()], 8)
      if (method === 'node.pairing.issue') {
        throw rpcError('PAIRING_QUEUE_FULL', '待配对设备已满，请先撤销不再使用的设备')
      }
      return {}
    })
    const { el } = await mountPanel({ call })
    el.querySelector<HTMLButtonElement>('[data-testid="phone-pairing-issue-btn"]')!.click()
    await settle()
    const alert = el.querySelector('[data-testid="phone-pairing-issue-error"]')
    expect(alert?.getAttribute('role')).toBe('alert')
    expect(alert?.textContent).toContain('Too many pending pairing codes')
    expect(el.querySelector('[data-testid="phone-pairing-code-card"]')).toBeNull()
  })

  it('revokes with a second confirmation and reports revoked:false honestly', async () => {
    let listCalls = 0
    const call = vi.fn(async (method: string, params?: Record<string, unknown>) => {
      if (method === 'node.devices.list') {
        listCalls += 1
        // 撤销后的重读：该行留在台账（占历史不占名额，与 core 台账语义一致）。
        if (listCalls <= 1) return devicesList([activeDevice()])
        return devicesList([{ ...activeDevice(), revoked: true, active: false }])
      }
      if (method === 'node.device.revoke') {
        return { ok: true, revoked: true, id: String(params?.id ?? '') }
      }
      return {}
    })
    const { el, confirm } = await mountPanel({ call })
    await waitForText(el, 'Li phone')
    el.querySelector<HTMLButtonElement>('[data-testid="phone-pairing-revoke-dev-1234567890abcdef"]')!
      .click()
    await settle()
    expect(confirm).toHaveBeenCalledTimes(1)
    // 入参字段名以 core handler 为准：`id`，不是 `device_id`。
    expect(call).toHaveBeenCalledWith('node.device.revoke', { id: 'dev-1234567890abcdef' })
    await waitForText(el, 'Revoked "Li phone"')
    expect(el.querySelectorAll('[data-testid="phone-pairing-device-row"]').length).toBe(1)
    expect(el.querySelector('[data-testid="phone-pairing-device-status"]')?.textContent)
      .toContain('Revoked')
  })

  it('reports a noop revoke honestly when the device was already out of use', async () => {
    const call = vi.fn(async (method: string) => {
      if (method === 'node.devices.list') return devicesList([activeDevice()])
      if (method === 'node.device.revoke') return { ok: true, revoked: false, id: 'dev-1234567890abcdef' }
      return {}
    })
    const { el } = await mountPanel({ call })
    await waitForText(el, 'Li phone')
    el.querySelector<HTMLButtonElement>('[data-testid="phone-pairing-revoke-dev-1234567890abcdef"]')!
      .click()
    await settle()
    await waitForText(el, 'was not in use')
  })

  it('does not call the gateway when the confirmation is declined', async () => {
    const call = vi.fn(async (method: string) => {
      if (method === 'node.devices.list') return devicesList([activeDevice()])
      return {}
    })
    const { el } = await mountPanel({ call, confirm: vi.fn(async () => false) })
    await waitForText(el, 'Li phone')
    el.querySelector<HTMLButtonElement>('[data-testid="phone-pairing-revoke-dev-1234567890abcdef"]')!
      .click()
    await settle()
    expect(call).not.toHaveBeenCalledWith('node.device.revoke', expect.anything())
  })

  it('hides the role control when the gateway does not declare node.device.upgrade', async () => {
    const { el } = await mountPanel()
    await waitForText(el, 'Li phone')
    // 旧网关只有三个方法：设备列表照常渲染，但不给升降级入口。
    expect(el.querySelectorAll('[data-testid="phone-pairing-device-row"]').length).toBe(2)
    expect(el.querySelector('[data-testid^="phone-pairing-role-"]')).toBeNull()
    expect(el.querySelector('[data-testid^="phone-pairing-upgrade-"]')).toBeNull()
  })

  it('applies a role with {id, role} only and shows the scopes the ledger actually holds', async () => {
    let listCalls = 0
    const call = vi.fn(async (method: string, params?: Record<string, unknown>) => {
      if (method === 'node.devices.list') {
        listCalls += 1
        return listCalls <= 1
          ? devicesList([activeDevice()])
          : devicesList([{ ...activeDevice(), scopes: ['observe', 'interact', 'command'] }])
      }
      if (method === 'node.device.upgrade') {
        return {
          ok: true,
          upgraded: true,
          id: String(params?.id ?? ''),
          scopes: ['observe', 'interact', 'command'],
          role: 'operator',
        }
      }
      return {}
    })
    const { el } = await mountPanel({ methods: ALL_METHODS, call })
    await waitForText(el, 'Li phone')
    const select = el.querySelector<HTMLSelectElement>(
      '[data-testid="phone-pairing-role-dev-1234567890abcdef"]',
    )!
    select.value = 'operator'
    select.dispatchEvent(new Event('change'))
    await settle()
    el.querySelector<HTMLButtonElement>('[data-testid="phone-pairing-upgrade-dev-1234567890abcdef"]')!
      .click()
    await settle()
    // core 规定 role 与 scopes 互斥：只发 role，同时给会 INVALID_REQUEST。
    expect(call).toHaveBeenCalledWith('node.device.upgrade', {
      id: 'dev-1234567890abcdef',
      role: 'operator',
    })
    // 回包的 scopes 来自台账而非请求回显，UI 必须如实展示。
    await waitForText(el, 'is now Operator')
    expect(el.textContent).toContain('observe · interact · command')
  })

  it('reports upgraded:false honestly instead of rendering a success', async () => {
    const call = vi.fn(async (method: string) => {
      if (method === 'node.devices.list') return devicesList([activeDevice()])
      if (method === 'node.device.upgrade') {
        return {
          ok: true,
          upgraded: false,
          id: 'dev-1234567890abcdef',
          scopes: [],
          role: 'operator',
        }
      }
      return {}
    })
    const { el } = await mountPanel({ methods: ALL_METHODS, call })
    await waitForText(el, 'Li phone')
    const select = el.querySelector<HTMLSelectElement>(
      '[data-testid="phone-pairing-role-dev-1234567890abcdef"]',
    )!
    select.value = 'operator'
    select.dispatchEvent(new Event('change'))
    await settle()
    el.querySelector<HTMLButtonElement>('[data-testid="phone-pairing-upgrade-dev-1234567890abcdef"]')!
      .click()
    await settle()
    await waitForText(el, 'no longer paired')
  })

  it('does not call the gateway when the selected role already matches the ledger', async () => {
    const call = vi.fn(async (method: string) => {
      if (method === 'node.devices.list') return devicesList([activeDevice()])
      return {}
    })
    const { el } = await mountPanel({ methods: ALL_METHODS, call })
    await waitForText(el, 'Li phone')
    // activeDevice() 的 scopes 是 ['observe'] → 当前就是 Viewer 档，不改就不发调用。
    el.querySelector<HTMLButtonElement>('[data-testid="phone-pairing-upgrade-dev-1234567890abcdef"]')!
      .click()
    await settle()
    expect(call).not.toHaveBeenCalledWith('node.device.upgrade', expect.anything())
    await waitForText(el, 'already has the Viewer role')
  })

  it('collapses only the role control when the gateway rejects upgrade at runtime', async () => {
    const call = vi.fn(async (method: string) => {
      if (method === 'node.devices.list') return devicesList([activeDevice()])
      if (method === 'node.device.upgrade') {
        throw rpcError('METHOD_NOT_FOUND', 'unknown method: node.device.upgrade')
      }
      return {}
    })
    const { el } = await mountPanel({ methods: ALL_METHODS, call })
    await waitForText(el, 'Li phone')
    const select = el.querySelector<HTMLSelectElement>(
      '[data-testid="phone-pairing-role-dev-1234567890abcdef"]',
    )!
    select.value = 'operator'
    select.dispatchEvent(new Event('change'))
    await settle()
    el.querySelector<HTMLButtonElement>('[data-testid="phone-pairing-upgrade-dev-1234567890abcdef"]')!
      .click()
    await settle()
    expect(el.querySelector('[data-testid^="phone-pairing-role-"]')).toBeNull()
    // 设备列表仍然可用：不能因为升降级不可用就把整个面板打成降级态。
    expect(el.querySelectorAll('[data-testid="phone-pairing-device-row"]').length).toBe(1)
    await waitForText(el, 'does not support changing')
  })
})
