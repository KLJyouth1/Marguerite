// @vitest-environment happy-dom
/**
 * stores/vm.test.ts — 本地虚拟机状态机的诚实性与持久化回归。
 *
 * 核心红线（见 stores/vm.ts 头注）：网关没有 vm.* 时一切保持 absent + 禁用原因，
 * 绝不合成假遥测/假会话；本地配置与事件日志落 localStorage，读写失败必须告警。
 */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { nextTick } from 'vue'

const rpcHolder = vi.hoisted(() => ({
  rpc: null as unknown as {
    methods: string[]
    isConnected: boolean
    call: ReturnType<typeof vi.fn>
  },
}))

vi.mock('@/stores/rpc', async () => {
  const { reactive } = await import('vue')
  const rpc = reactive({
    methods: [] as string[],
    isConnected: false,
    call: vi.fn(async () => null),
  })
  rpcHolder.rpc = rpc as never
  return { useRpcStore: () => rpc }
})

import { useVmStore, VM_DEFAULT_BUDGET } from '@/stores/vm'

const FULL_VM_METHODS = [
  'vm.status',
  'vm.start',
  'vm.stop',
  'vm.pause',
  'vm.resume',
  'vm.snapshot.create',
  'vm.snapshot.restore',
  'vm.snapshots.list',
  'vm.sessions.list',
  'vm.approvals.list',
  'vm.approval.decide',
]

function rpc() {
  return rpcHolder.rpc
}

beforeEach(() => {
  localStorage.clear()
  setActivePinia(createPinia())
  rpc().methods = []
  rpc().isConnected = false
  rpc().call = vi.fn(async (method: string) =>
    method === 'sandbox.provider.capabilities'
      ? {
          backend: 'local',
          supported: true,
          isolated: false,
          detected: true,
          execution: true,
          snapshot: false,
          restore: false,
          graphical: false,
          pty: false,
          persistentHome: false,
          takeover: false,
          status: 'supported',
          reason: 'in-process',
          platform: 'win32',
        }
      : null,
  )
})

describe('vm store · 网关缺席时的诚实态', () => {
  it('握手帧没有 vm.status 时 refresh 后仍是 absent，不谎报在线', async () => {
    const vm = useVmStore()
    rpc().isConnected = true
    await vm.refresh()
    expect(vm.status).toBe('absent')
    expect(vm.vmApiAvailable).toBe(false)
    expect(vm.telemetry).toBeNull()
    expect(vm.sessions).toEqual([])
    // 边界探针允许打 sandbox.*（真实方法），但 vm.* 一个字都不许发。
    const vmCalls = rpc().call.mock.calls.filter(([m]) => String(m).startsWith('vm.'))
    expect(vmCalls).toEqual([])
  })

  it('动作全部禁用且给出网关待接入原因；刷新永远可点', () => {
    const vm = useVmStore()
    rpc().isConnected = true
    expect(vm.actionAvailability.start).toBe('vm.reasons.gatewayPending')
    expect(vm.actionAvailability.stop).toBe('vm.reasons.gatewayPending')
    expect(vm.actionAvailability.refresh).toBeNull()
    expect(vm.statusHintKey).toBe('vm.status.gatewayPending')
  })

  it('未连接时提示断开而不是假装离线状态已知', () => {
    const vm = useVmStore()
    rpc().isConnected = false
    expect(vm.statusHintKey).toBe('vm.status.disconnected')
    expect(vm.actionAvailability.start).toBe('vm.reasons.disconnected')
  })

  it('有 vm.status 但无遥测通道时 telemetry 保持 null（不造数）', async () => {
    const vm = useVmStore()
    rpc().isConnected = true
    rpc().methods = ['vm.status']
    rpc().call.mockImplementation(async (method: string) => {
      if (method === 'vm.status') return { state: 'running' }
      return null
    })
    await vm.refresh()
    expect(vm.status).toBe('running')
    expect(vm.telemetry).toBeNull()
    expect(vm.lastCheckedAtMs).not.toBeNull()
  })

  it('未知 wire 状态映射为 error 并保留细节', async () => {
    const vm = useVmStore()
    rpc().isConnected = true
    rpc().methods = ['vm.status']
    rpc().call.mockImplementation(async () => ({ state: 'hibernating' }))
    await vm.refresh()
    expect(vm.status).toBe('error')
    expect(vm.statusDetail).toContain('hibernating')
  })
})

describe('vm store · 生命周期动作', () => {
  it('方法未上线时按开始键只记 gateway-missing，状态机不动', async () => {
    const vm = useVmStore()
    rpc().isConnected = true
    rpc().methods = ['vm.status'] // 只有读通道，没有 vm.start
    rpc().call.mockImplementation(async (method: string) => {
      if (method === 'vm.status') return { state: 'stopped' }
      return null
    })
    await vm.refresh()
    expect(vm.status).toBe('stopped')
    const ok = await vm.start()
    expect(ok).toBe(false)
    expect(vm.status).toBe('stopped')
    expect(vm.events[0]?.kind).toBe('gateway-missing')
    expect(vm.events[0]?.params.method).toBe('vm.start')
  })

  it('start 成功后由真实回包落定终态并记录状态迁移事件', async () => {
    const vm = useVmStore()
    rpc().isConnected = true
    rpc().methods = FULL_VM_METHODS
    // vm.status 由 started 闭包决定：start 之前 stopped，之后 running。
    // 边界探针会并行打 sandbox.*，所以不能用 mockImplementationOnce 抢首调。
    let started = false
    rpc().call.mockImplementation(async (method: string) => {
      if (method === 'sandbox.provider.capabilities') {
        return {
          backend: 'local',
          supported: true,
          isolated: false,
          detected: true,
          execution: true,
          snapshot: false,
          restore: false,
          graphical: false,
          pty: false,
          persistentHome: false,
          takeover: false,
          status: 'supported',
          reason: 'in-process',
          platform: 'win32',
        }
      }
      if (method === 'vm.status') return { state: started ? 'running' : 'stopped' }
      if (method === 'vm.snapshots.list') return { snapshots: [] }
      if (method === 'vm.sessions.list') return { sessions: [] }
      if (method === 'vm.approvals.list') return { approvals: [] }
      if (method === 'vm.start') {
        started = true
        return { ok: true, state: 'running' }
      }
      return { ok: true }
    })
    await vm.refresh()
    expect(vm.status).toBe('stopped')
    const before = vm.events.length
    const ok = await vm.start()
    expect(ok).toBe(true)
    expect(vm.status).toBe('running') // refresh 的真实回包说了算
    expect(vm.events.some((e) => e.kind === 'status' && e.params.to === 'running')).toBe(true)
    expect(vm.events.length).toBeGreaterThan(before)
  })

  it('会话列表差集会落 session-start / session-end 事件', async () => {
    const vm = useVmStore()
    rpc().isConnected = true
    rpc().methods = FULL_VM_METHODS
    let sessions: { id: string; app?: string }[] = [{ id: 's-1', app: 'editor' }]
    rpc().call.mockImplementation(async (method: string) => {
      if (method === 'vm.status') return { state: 'running' }
      if (method === 'vm.snapshots.list') return { snapshots: [] }
      if (method === 'vm.sessions.list') return { sessions }
      if (method === 'vm.approvals.list') return { approvals: [] }
      return { ok: true }
    })
    await vm.refresh()
    expect(vm.events[0]?.kind).toBe('session-start')
    sessions = [{ id: 's-2', app: 'browser' }]
    await vm.refresh()
    expect(vm.events.some((e) => e.kind === 'session-end' && e.params.id === 's-1')).toBe(true)
    expect(vm.events.some((e) => e.kind === 'session-start' && e.params.id === 's-2')).toBe(true)
  })
})

describe('vm store · 审批与持久化', () => {
  it('无 vm.approval.decide 时仍本地留痕并把审批移出队列', async () => {
    const vm = useVmStore()
    rpc().isConnected = true
    rpc().methods = ['vm.status']
    vm.approvals.push({ id: 'ap-1', sessionId: 's-1', action: 'click' })
    await vm.decideApproval({ id: 'ap-1', sessionId: 's-1', action: 'click' }, true)
    expect(vm.approvals).toHaveLength(0)
    expect(vm.events[0]?.kind).toBe('approval-allow')
    expect(vm.events[0]?.params).toEqual({ id: 's-1', action: 'click' })
  })

  it('预算与审批策略写入 localStorage，重建 store 后可读回', async () => {
    const vm = useVmStore()
    vm.updateBudget({ enabled: true, memoryMb: 8192 }, { key: 'memoryMb', value: 8192 })
    vm.setApprovalPolicy('session-granted')
    await nextTick()
    const saved = JSON.parse(localStorage.getItem('marguerite.vm.settings.v1') ?? '{}')
    expect(saved).toMatchObject({ enabled: true, memoryMb: 8192, approvalPolicy: 'session-granted' })

    setActivePinia(createPinia())
    const vm2 = useVmStore()
    expect(vm2.budget.enabled).toBe(true)
    expect(vm2.budget.memoryMb).toBe(8192)
    expect(vm2.approvalPolicy).toBe('session-granted')
  })

  it('localStorage 读取坏数据时回落默认值并 console.warn 带上下文', () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
    localStorage.setItem('marguerite.vm.settings.v1', '{broken json')
    setActivePinia(createPinia())
    const vm = useVmStore()
    expect(vm.budget).toEqual(VM_DEFAULT_BUDGET)
    expect(vm.approvalPolicy).toBe('each-action')
    expect(warn).toHaveBeenCalledWith(
      expect.stringContaining('marguerite.vm.settings.v1'),
      expect.anything(),
    )
    warn.mockRestore()
  })

  it('localStorage 写入失败也告警而不是静默', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
    const setItem = vi
      .spyOn(localStorage, 'setItem')
      .mockImplementation(() => {
        throw new Error('quota')
      })
    const vm = useVmStore()
    vm.updateBudget({ diskGb: 120 })
    await nextTick()
    expect(warn).toHaveBeenCalledWith(
      expect.stringContaining('marguerite.vm.settings.v1'),
      expect.anything(),
    )
    setItem.mockRestore()
    warn.mockRestore()
  })

  it('事件日志封顶 200 条', () => {
    const vm = useVmStore()
    for (let i = 0; i < 210; i += 1) vm.logEvent('setting', { field: 'f', value: i })
    expect(vm.events).toHaveLength(200)
  })
})

describe('vm store · 隔离后端边界探针（真实 sandbox.provider.capabilities）', () => {
  it('未连接网关时不发探针，boundary 保持 null（视图显示等待）', async () => {
    const vm = useVmStore()
    rpc().isConnected = false
    await vm.refresh()
    expect(vm.boundary).toBeNull()
    const sandboxCalls = rpc().call.mock.calls.filter(
      ([m]) => String(m) === 'sandbox.provider.capabilities',
    )
    expect(sandboxCalls).toEqual([])
  })

  it('local 单份报告：可用但无隔离边界，如实标 non-isolated', async () => {
    const vm = useVmStore()
    rpc().isConnected = true
    await vm.refreshBoundary()
    expect(vm.boundary).toMatchObject({
      probed: true,
      reachable: true,
      backend: 'local',
      supported: true,
      isolated: false,
    })
  })

  it('auto 报告：优先挑 supported && isolated 的后端作为边界结论', async () => {
    const vm = useVmStore()
    rpc().isConnected = true
    rpc().call = vi.fn(async (method: string) =>
      method === 'sandbox.provider.capabilities'
        ? {
            selected: 'auto',
            isolated: true,
            note: 'docker chosen',
            providers: [
              {
                backend: 'local',
                supported: true,
                isolated: false,
                detected: true,
                execution: true,
                snapshot: false,
                restore: false,
                graphical: false,
                pty: false,
                persistentHome: false,
                takeover: false,
                status: 'supported',
                reason: 'in-process',
                platform: 'win32',
              },
              {
                backend: 'docker',
                supported: true,
                isolated: true,
                detected: true,
                execution: true,
                snapshot: true,
                restore: true,
                graphical: true,
                pty: true,
                persistentHome: true,
                takeover: false,
                status: 'supported',
                reason: 'container',
                platform: 'win32',
              },
            ],
          }
        : null,
    )
    await vm.refreshBoundary()
    expect(vm.boundary).toMatchObject({
      reachable: true,
      backend: 'docker',
      isolated: true,
    })
  })

  it('探针抛错按 reachable=false 留痕并 console.warn，不静默', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
    const vm = useVmStore()
    rpc().isConnected = true
    rpc().call = vi.fn(async (method: string) => {
      if (method === 'sandbox.provider.capabilities') throw new Error('rpc down')
      return null
    })
    await vm.refreshBoundary()
    expect(vm.boundary).toMatchObject({ probed: true, reachable: false })
    expect(warn).toHaveBeenCalledWith(expect.stringContaining('sandbox.provider.capabilities'), expect.anything())
    warn.mockRestore()
  })
})

describe('vm store · 路径 A：sandbox.status 真实读取与还原点诚实边界', () => {
  const SANDBOX_STATUS = {
    policy: 'ready',
    isolation: 'not_bundled',
    isolationState: 'unavailable',
    rustExecIsolated: false,
    rustExecTokenMode: 'off',
    rustExecNetworkMode: 'unimplemented',
    rustExecContainment: 'job-object',
    rustExecCoverage: {
      covered: ['security::exec'],
      notCovered: ['terminal/backend.rs', 'mcp/host.rs'],
    },
    backend: 'local-process',
    platform: 'windows',
    run_mode: 'safe',
    data_dir: 'C:/data',
  }

  it('网关提供 sandbox.status 时如实投影真实字段，不合成 ready 判定', async () => {
    const vm = useVmStore()
    rpc().isConnected = true
    rpc().methods = ['sandbox.status']
    rpc().call.mockImplementation(async (method: string) =>
      method === 'sandbox.status' ? SANDBOX_STATUS : null,
    )
    await vm.refresh()
    expect(vm.sandboxBacked).toBe(true)
    expect(vm.sandboxStatus).toMatchObject({
      probed: true,
      reachable: true,
      backend: 'local-process',
      policy: 'ready',
      isolation: 'not_bundled',
      rustExecIsolated: false,
      rustExecNetworkMode: 'unimplemented',
      rustExecContainment: 'job-object',
    })
    expect(vm.sandboxStatus?.notCovered).toEqual(['terminal/backend.rs', 'mcp/host.rs'])
    // 回包里没有 ready 字段，本层也不得凭空造一个。
    expect(Object.prototype.hasOwnProperty.call(vm.sandboxStatus ?? {}, 'ready')).toBe(false)
    expect(vm.sandboxCheckedAtMs).toBeGreaterThan(0)
  })

  it('网关没有 sandbox.status 时保持 null，不发无意义调用', async () => {
    const vm = useVmStore()
    rpc().isConnected = true
    rpc().methods = []
    await vm.refresh()
    expect(vm.sandboxBacked).toBe(false)
    expect(vm.sandboxStatus).toBeNull()
    expect(vm.sandboxCheckedAtMs).toBe(0)
    const statusCalls = rpc().call.mock.calls.filter(([m]) => String(m) === 'sandbox.status')
    expect(statusCalls).toEqual([])
  })

  it('sandbox.status 抛错按 reachable=false 留痕并 console.warn，不静默', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
    const vm = useVmStore()
    rpc().isConnected = true
    rpc().methods = ['sandbox.status']
    rpc().call.mockImplementation(async (method: string) => {
      if (method === 'sandbox.status') throw new Error('sandbox down')
      return null
    })
    await vm.refresh()
    expect(vm.sandboxStatus).toMatchObject({ probed: true, reachable: false, backend: '' })
    expect(vm.sandboxStatus?.reason).toContain('sandbox down')
    expect(warn).toHaveBeenCalledWith(
      expect.stringContaining('sandbox.status'),
      expect.anything(),
    )
    warn.mockRestore()
  })

  it('还原点通道存在但 vm.* 缺席时：只指路，不冒充可用动作', async () => {
    const vm = useVmStore()
    rpc().isConnected = true
    rpc().methods = ['sandbox.snapshot.create', 'sandbox.snapshot.restore']
    rpc().call.mockImplementation(async (method: string) =>
      method === 'sandbox.status' ? SANDBOX_STATUS : null,
    )
    await vm.refresh()
    expect(vm.restorePointChannel).toBe(true)
    expect(vm.restorePointOwnedElsewhere).toBe(true)
    // 快照/恢复动作仍必须禁用：参数契约不匹配，不能拿 sandbox 冒充。
    expect(vm.actionAvailability.snapshot).toBe('vm.reasons.gatewayPending')
    expect(vm.actionAvailability.restore).toBe('vm.reasons.gatewayPending')
    expect(await vm.createSnapshot('x')).toBe(false)
    expect(await vm.restoreSnapshot('id-1', 'x')).toBe(false)
    const snapshotCalls = rpc().call.mock.calls.filter(([m]) =>
      String(m).startsWith('sandbox.snapshot.'),
    )
    expect(snapshotCalls).toEqual([])
  })

  it('vm.* 缺席时 restorePointOwnedElsewhere 为 false（无通道就不指路）', () => {
    const vm = useVmStore()
    rpc().isConnected = true
    rpc().methods = []
    expect(vm.restorePointChannel).toBe(false)
    expect(vm.restorePointOwnedElsewhere).toBe(false)
  })
})
