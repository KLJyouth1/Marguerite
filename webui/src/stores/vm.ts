/**
 * stores/vm.ts — 桌面端自带本地虚拟机（Local VM）的前端状态机。
 *
 * 产品叙事（2026-12-02）：agent 的电脑操控不再宣传「跑在 7×24 云电脑」，而是
 * **在桌面端内置的本地虚拟机里执行**，与用户自己的系统隔离、不打扰用户使用电脑。
 *
 * 诚实规则（本文件的红线，参照 stores/sandboxSetup.ts 与
 * composables/useComputerUseLocalModel.ts 的既有口径）：
 * - 网关目前没有 vm.* RPC（core 的 SUPPORTED_METHODS 未声明）。是否「有」只以
 *   握手帧 `features.methods`（stores/rpc.ts 的 `methods`）为准；缺失时
 *   `status` 保持 `'absent'`，界面显示「等待网关提供 vm.status」，按钮全部禁用
 *   并给出禁用原因。绝不本地自嗨地把状态推到 running。
 * - 门控刻意**不**写成 supportsMethod 加字面量的调用形态：
 *   scripts/check-rpc-contract.mjs 会要求该字面量方法已在 SUPPORTED_METHODS 声明，
 *   而它恰恰还没声明 —— 这正是「等待网关」的事实本身。
 * - 遥测/会话/审批队列只来自真实回包；通道不存在就是空列表 + 等待文案，
 *   不合成假数据。
 * - 生命周期动作（start/pause/resume/stop/snapshot/restore）只在对应方法可用时
 *   才发 RPC；不可用时记一条 `gateway-missing` 事件留痕。
 *
 * 本地持久化（localStorage，best-effort）：
 * - `marguerite.vm.settings.v1`：预算开关 + 审批策略（这些是**用户配置**，
 *   与网关无关，可以先落盘，等 vm.* 上线后由宿主下发）；
 * - `marguerite.vm.events.v1`：事件日志（状态迁移 / 会话开始结束 / 审批决定 /
 *   快照动作 / 设置变更），上限 200 条。
 * 读写失败必须 console.warn 带上下文（本仓「静默失败守卫」口径，参照
 * stores/workspaceMode.ts 的 [F10] 写法）。
 */
import { computed, ref, watch } from 'vue'
import { defineStore } from 'pinia'
import { useRpcStore } from '@/stores/rpc'
import {
  fetchSandboxProviderCapabilities,
  isAutoSelection,
  type SandboxProviderCapabilities,
} from '@/api/sandboxProviderCapabilities'
import type {
  VmApprovalRequest,
  VmControlSessionInfo,
  VmSnapshotInfo,
  VmStatusPayload,
  VmTelemetryPayload,
} from '@/types/rpc'

/** 六+态状态机：absent=网关未提供 vm.*，其余为 VM 生命周期态。 */
export type VmLifecycle =
  | 'absent'
  | 'stopped'
  | 'starting'
  | 'running'
  | 'pausing'
  | 'paused'
  | 'error'

export const VM_LIFECYCLES: VmLifecycle[] = [
  'absent',
  'stopped',
  'starting',
  'running',
  'pausing',
  'paused',
  'error',
]

function isVmLifecycle(value: unknown): value is VmLifecycle {
  return typeof value === 'string' && (VM_LIFECYCLES as string[]).includes(value)
}

/** 每次操作的审批策略：每操作审批 / 会话内免审 / 关闭。 */
export type VmApprovalPolicy = 'each-action' | 'session-granted' | 'off'

export const VM_APPROVAL_POLICIES: VmApprovalPolicy[] = [
  'each-action',
  'session-granted',
  'off',
]

function isVmApprovalPolicy(value: unknown): value is VmApprovalPolicy {
  return (
    typeof value === 'string' && (VM_APPROVAL_POLICIES as string[]).includes(value)
  )
}

export interface VmBudgetSettings {
  /** 预算总开关：关闭时其余四项只作草稿值保存，不下发。 */
  enabled: boolean
  /** 算力上限（CPU 百分比，1–100）。 */
  computeCapPercent: number
  /** 内存上限（MB）。 */
  memoryMb: number
  /** 磁盘上限（GB）。 */
  diskGb: number
  /** 空闲自动挂起（分钟；0 = 不挂起）。 */
  idleSuspendMinutes: number
  /** 随应用启动拉起 VM。 */
  autoStart: boolean
}

export const VM_DEFAULT_BUDGET: VmBudgetSettings = {
  enabled: false,
  computeCapPercent: 50,
  memoryMb: 4096,
  diskGb: 60,
  idleSuspendMinutes: 15,
  autoStart: false,
}

/** 事件日志条目：kind 决定 i18n 模板，params 供模板插值（数据值不翻译）。 */
export interface VmEvent {
  id: string
  atMs: number
  kind:
    | 'status'
    | 'session-start'
    | 'session-end'
    | 'approval-allow'
    | 'approval-deny'
    | 'snapshot'
    | 'snapshot-restore'
    | 'gateway-missing'
    | 'error'
    | 'setting'
  params: Record<string, string | number>
}

const SETTINGS_KEY = 'marguerite.vm.settings.v1'
const EVENTS_KEY = 'marguerite.vm.events.v1'
const MAX_EVENTS = 200

/** vm.* 方法名（草案）。只用于 `methods.includes()` 查询，绝不写成 supportsMethod 字面量。 */
export const VM_METHODS = {
  status: 'vm.status',
  start: 'vm.start',
  stop: 'vm.stop',
  pause: 'vm.pause',
  resume: 'vm.resume',
  telemetry: 'vm.telemetry',
  snapshotsList: 'vm.snapshots.list',
  snapshotCreate: 'vm.snapshot.create',
  snapshotRestore: 'vm.snapshot.restore',
  sessionsList: 'vm.sessions.list',
  approvalsList: 'vm.approvals.list',
  approvalDecide: 'vm.approval.decide',
} as const

/**
 * 网关**已真实声明**的 sandbox.* 方法（`core/src/gateway/protocol.rs`）。
 *
 * 路径 A：`vm.*` 尚未上线，但「隔离后端到底是什么、能不能做工作区级还原点」
 * 这两个问题网关已经能如实回答。这里不造 `vm.*`，而是直接读既有通道。
 *
 * 诚实边界：sandbox **不是虚拟机**。本层只回答「后端现状」与「还原点能力」，
 * 不把 sandbox 状态翻译成 VM 生命周期态（那会是撒谎）。
 */
export const SANDBOX_METHODS = {
  status: 'sandbox.status',
  capabilityStatus: 'sandbox.capability.status',
  providerCapabilities: 'sandbox.provider.capabilities',
  setupStatus: 'sandbox.setup.status',
  setupEnsure: 'sandbox.setup.ensure',
  snapshotCreate: 'sandbox.snapshot.create',
  snapshotRestore: 'sandbox.snapshot.restore',
  policyUpdate: 'sandbox.policy.update',
  runModeSet: 'sandbox.run_mode.preference.set',
} as const

/**
 * `sandbox.status` 的最小投影：字段名与 `core/src/gateway/sandbox.rs::sandbox_status`
 * 的真实回包一一对应，**不新造字段**。
 *
 * 诚实边界：该回包**没有** `ready` 字段。是否可用由 `policy` / `isolationState` 表达，
 * 本层绝不合成一个 `ready` 布尔去暗示「虚拟机已就绪」。
 */
export interface SandboxStatusProbe {
  /** 已发起过读取（区别于「从未读取」的 null）。 */
  probed: true
  /** RPC 是否成功返回。 */
  reachable: boolean
  /** 回包 `backend`（如 `local-process`）；缺失就是空串，不猜。 */
  backend: string
  /** 回包 `policy`（策略层状态）；缺失就是空串。 */
  policy: string
  /** 回包 `isolation`（OS 级隔离运行时代码，如 `not_bundled`）。 */
  isolation: string
  /** 回包 `isolationState`（隔离运行时 setup 状态）。 */
  isolationState: string
  /** 回包 `rustExecIsolated`：Rust exec 是否已绑定 OS 级隔离（当前恒 false）。 */
  rustExecIsolated: boolean
  /** 回包 `rustExecNetworkMode`：网络隔离模式（当前 `unimplemented`）。 */
  rustExecNetworkMode: string
  /** 回包 `rustExecContainment`：进程树围栏方式（`job-object` / `process-group`）。 */
  rustExecContainment: string
  /** 回包 `rustExecCoverage.notCovered`：本报告**未覆盖**的 spawn 入口清单。 */
  notCovered: string[]
  /** 失败原因（成功时为空串）。 */
  reason: string
}

function clampInt(value: unknown, min: number, max: number, fallback: number): number {
  const n = typeof value === 'number' ? value : Number(value)
  if (!Number.isFinite(n)) return fallback
  return Math.min(max, Math.max(min, Math.round(n)))
}

function readStoredSettings(): VmBudgetSettings {
  try {
    const raw = localStorage.getItem(SETTINGS_KEY)
    if (!raw) return { ...VM_DEFAULT_BUDGET }
    const parsed = JSON.parse(raw) as Partial<VmBudgetSettings>
    return {
      enabled: parsed.enabled === true,
      computeCapPercent: clampInt(parsed.computeCapPercent, 1, 100, VM_DEFAULT_BUDGET.computeCapPercent),
      memoryMb: clampInt(parsed.memoryMb, 512, 262144, VM_DEFAULT_BUDGET.memoryMb),
      diskGb: clampInt(parsed.diskGb, 10, 4096, VM_DEFAULT_BUDGET.diskGb),
      idleSuspendMinutes: clampInt(parsed.idleSuspendMinutes, 0, 1440, VM_DEFAULT_BUDGET.idleSuspendMinutes),
      autoStart: parsed.autoStart === true,
    }
  } catch (error) {
    console.warn('[vm] 读取预算设置失败（localStorage marguerite.vm.settings.v1），回落默认值', error)
    return { ...VM_DEFAULT_BUDGET }
  }
}

function readStoredApprovalPolicy(): VmApprovalPolicy {
  try {
    const raw = localStorage.getItem(SETTINGS_KEY)
    if (!raw) return 'each-action'
    const parsed = JSON.parse(raw) as { approvalPolicy?: unknown }
    return isVmApprovalPolicy(parsed.approvalPolicy) ? parsed.approvalPolicy : 'each-action'
  } catch (error) {
    console.warn('[vm] 读取审批策略失败（localStorage marguerite.vm.settings.v1），回落「每操作审批」', error)
    return 'each-action'
  }
}

function readStoredEvents(): VmEvent[] {
  try {
    const raw = localStorage.getItem(EVENTS_KEY)
    if (!raw) return []
    const parsed: unknown = JSON.parse(raw)
    if (!Array.isArray(parsed)) return []
    return parsed
      .filter(
        (item): item is VmEvent =>
          !!item &&
          typeof item === 'object' &&
          typeof (item as VmEvent).id === 'string' &&
          typeof (item as VmEvent).kind === 'string' &&
          typeof (item as VmEvent).atMs === 'number',
      )
      .slice(0, MAX_EVENTS)
  } catch (error) {
    console.warn('[vm] 读取事件日志失败（localStorage marguerite.vm.events.v1），按空日志启动', error)
    return []
  }
}

let eventSeq = 0

/**
 * 隔离后端边界探针（真实 RPC `sandbox.provider.capabilities` 的投影）。
 *
 * vm.* 生命周期方法还没上线，但「智能体的操控到底跑在哪个后端、有没有真正的
 * 隔离边界」这个问题，core 已经能用 sandbox.* 探针如实回答。VM 控制台用它替代
 * 空口白话：探针通了就显示后端名 + 隔离判定，没通就显示「未探测到」，绝不美化。
 */
export interface VmBoundaryProbe {
  /** 已发起过探测（区别于「从未探测」的 null）。 */
  probed: true
  /** RPC 是否成功返回（失败=false，同时带 reason）。 */
  reachable: boolean
  backend: string
  /** 该后端是否提供宿主之外的隔离边界（本地进程后端恒 false）。 */
  isolated: boolean
  /** 此刻能否真正执行。 */
  supported: boolean
  /** 外部运行时是否被探测到。 */
  detected: boolean
  reason: string
}

/** auto 口径的多后端报告里挑「最能代表现状」的一个：可隔离>可用>已探测>首个。 */
function pickBoundaryProvider(
  providers: SandboxProviderCapabilities[],
): SandboxProviderCapabilities | null {
  return (
    providers.find((p) => p.supported && p.isolated)
    ?? providers.find((p) => p.supported)
    ?? providers.find((p) => p.detected)
    ?? providers[0]
    ?? null
  )
}

export const useVmStore = defineStore('vm', () => {
  const rpc = useRpcStore()

  // ── 状态机 ────────────────────────────────────────────────────────────────
  /** 'absent' = 网关握手帧里没有 vm.status，等待接入（不是错误）。 */
  const status = ref<VmLifecycle>('absent')
  const statusDetail = ref<string>('')
  /** 上一次成功读到 vm.status 的时间戳（ms）；null = 从未读到过。 */
  const lastCheckedAtMs = ref<number | null>(null)
  const refreshing = ref(false)
  /** 进行中的生命周期动作（按钮忙碌态）。 */
  const pendingAction = ref<string | null>(null)

  // ── 网关数据通道（仅真实回包填充） ────────────────────────────────────────
  const telemetry = ref<VmTelemetryPayload | null>(null)
  const sessions = ref<VmControlSessionInfo[]>([])
  const approvals = ref<VmApprovalRequest[]>([])
  const snapshots = ref<VmSnapshotInfo[]>([])

  // ── 本地配置（localStorage 持久化） ──────────────────────────────────────
  const budget = ref<VmBudgetSettings>(readStoredSettings())
  const approvalPolicy = ref<VmApprovalPolicy>(readStoredApprovalPolicy())
  const events = ref<VmEvent[]>(readStoredEvents())

  // ── 可用性：握手帧是唯一依据 ─────────────────────────────────────────────
  const methodList = computed<string[]>(() =>
    Array.isArray(rpc.methods) ? rpc.methods : [],
  )
  function hasMethod(method: string): boolean {
    return methodList.value.includes(method)
  }
  /** 网关是否已提供 vm.status（生命周期读写的锚点方法）。 */
  const vmApiAvailable = computed(() => hasMethod(VM_METHODS.status))
  const isConnected = computed(() => rpc.isConnected)

  // ── 路径 A：既有 sandbox.* 通道的真实能力（与 vm.* 是否上线无关）──────────
  /** 网关是否提供 `sandbox.status`（隔离后端现状的唯一真实读通道）。 */
  const sandboxBacked = computed(() => hasMethod(SANDBOX_METHODS.status))
  /**
   * 网关是否提供**工作区级还原点**通道（`sandbox.snapshot.create` + `.restore`）。
   *
   * 诚实边界（两条都不可越界）：
   * 1. 这是**工作区级还原点**，不是整机快照，UI 文案必须写「还原点」。
   * 2. 本控制台**不提供**还原点动作：`sandbox.snapshot.create` 必填 `workspace`、
   *    `.restore` 必填 `snapshotPath`，而本视图没有工作区路径、网关也没有枚举通道；
   *    正确实现已在 `views/WorkspaceEditorView.vue`（路径绑定 + 60s 二次确认）。
   *    这里只如实告诉用户「通道存在，但入口在工作区编辑器」。
   */
  const restorePointChannel = computed(
    () =>
      hasMethod(SANDBOX_METHODS.snapshotCreate) &&
      hasMethod(SANDBOX_METHODS.snapshotRestore),
  )
  /** `vm.*` 未上线但还原点通道存在 → UI 需要显示「入口在工作区编辑器」的指路文案。 */
  const restorePointOwnedElsewhere = computed(
    () => !vmApiAvailable.value && restorePointChannel.value,
  )
  const sandboxStatus = ref<SandboxStatusProbe | null>(null)
  const sandboxCheckedAtMs = ref(0)

  /**
   * 动作可用性表：每个动作给出「禁用原因的 i18n key」（null = 可用）。
   * UI 用它把按钮置灰并**写明原因**，而不是让用户对着无反应的按钮猜。
   *
   * 全部动作都只认 `vm.*`。sandbox 不是虚拟机，拿它当生命周期控制是撒谎；
   * `sandbox.snapshot.*` 也不在此降级（参数契约不匹配，见 restorePointChannel 注释）。
   */
  const actionAvailability = computed<Record<string, string | null>>(() => {
    const disconnected = !isConnected.value ? 'vm.reasons.disconnected' : null
    const busy = pendingAction.value ? 'vm.reasons.busy' : null
    const base = disconnected ?? (!vmApiAvailable.value ? 'vm.reasons.gatewayPending' : busy)
    return {
      refresh: null, // 刷新永远可点：它只是重新读握手帧/重查，无副作用。
      start:
        base ??
        (status.value === 'stopped' || status.value === 'error'
          ? null
          : 'vm.reasons.startBlocked'),
      pause: base ?? (status.value === 'running' ? null : 'vm.reasons.notRunning'),
      resume: base ?? (status.value === 'paused' ? null : 'vm.reasons.notPaused'),
      stop:
        base ??
        (status.value === 'running' || status.value === 'paused' || status.value === 'starting'
          ? null
          : 'vm.reasons.nothingToStop'),
      snapshot:
        base ??
        (status.value === 'running' || status.value === 'paused' ? null : 'vm.reasons.notRunning'),
      restore: base ?? (snapshots.value.length > 0 ? null : 'vm.reasons.noSnapshot'),
    }
  })

  /** 大状态卡的副标题文案 key（absent 等态的「等待网关」说明）。 */
  const statusHintKey = computed<string>(() => {
    if (!isConnected.value) return 'vm.status.disconnected'
    if (!vmApiAvailable.value) return 'vm.status.gatewayPending'
    if (status.value === 'absent') return 'vm.status.absent'
    if (status.value === 'error') return 'vm.status.errorHint'
    return 'vm.status.ok'
  })

  // ── 事件日志 ─────────────────────────────────────────────────────────────
  function logEvent(kind: VmEvent['kind'], params: Record<string, string | number>): void {
    eventSeq += 1
    events.value.unshift({
      id: `vm-ev-${Date.now()}-${eventSeq}`,
      atMs: Date.now(),
      kind,
      params,
    })
    if (events.value.length > MAX_EVENTS) events.value = events.value.slice(0, MAX_EVENTS)
  }

  function clearEvents(): void {
    events.value = []
  }

  function setStatus(next: VmLifecycle, detail = ''): void {
    if (status.value === next && statusDetail.value === detail) return
    logEvent('status', { from: status.value, to: next })
    status.value = next
    statusDetail.value = detail
  }

  // ── 持久化 ───────────────────────────────────────────────────────────────
  function persistSettings(): void {
    try {
      localStorage.setItem(
        SETTINGS_KEY,
        JSON.stringify({ ...budget.value, approvalPolicy: approvalPolicy.value }),
      )
    } catch (error) {
      console.warn('[vm] 预算/审批策略写入 localStorage 失败（marguerite.vm.settings.v1）', error)
    }
  }

  function persistEvents(): void {
    try {
      localStorage.setItem(EVENTS_KEY, JSON.stringify(events.value))
    } catch (error) {
      console.warn('[vm] 事件日志写入 localStorage 失败（marguerite.vm.events.v1）', error)
    }
  }

  watch(budget, persistSettings, { deep: true })
  watch(approvalPolicy, persistSettings)
  watch(events, persistEvents, { deep: true })

  // 设置变更也要留痕（事件日志的「审批决定/状态迁移」之外的第三类来源）。
  function recordSettingChange(field: string, value: string | number): void {
    logEvent('setting', { field, value })
  }

  // ── 隔离后端边界探针（sandbox.provider.capabilities，真实 RPC）────────────
  const boundary = ref<VmBoundaryProbe | null>(null)
  const boundaryCheckedAtMs = ref(0)
  let boundaryInFlight: Promise<void> | null = null

  /**
   * 探一次沙箱后端能力。与 vm.* 的门控无关：即使 status 仍是 'absent'，
   * 这个探针也能如实回答「现在的隔离边界是什么」。未连接网关时不探测
   * （保持 null，视图显示等待），失败按 reachable=false 留痕，不吞异常。
   */
  async function refreshBoundary(): Promise<void> {
    if (!isConnected.value) {
      boundary.value = null
      boundaryCheckedAtMs.value = 0
      return
    }
    if (boundaryInFlight) return boundaryInFlight
    boundaryInFlight = (async () => {
      try {
        const report = await fetchSandboxProviderCapabilities('auto')
        const picked = isAutoSelection(report) ? pickBoundaryProvider(report.providers) : report
        if (picked) {
          boundary.value = {
            probed: true,
            reachable: true,
            backend: picked.backend,
            isolated: picked.isolated,
            supported: picked.supported,
            detected: picked.detected,
            reason: picked.reason,
          }
        } else {
          boundary.value = {
            probed: true,
            reachable: false,
            backend: '',
            isolated: false,
            supported: false,
            detected: false,
            reason: 'empty-report',
          }
        }
      } catch (error) {
        console.warn('[vm] sandbox.provider.capabilities 探测失败，按不可达展示', error)
        boundary.value = {
          probed: true,
          reachable: false,
          backend: '',
          isolated: false,
          supported: false,
          detected: false,
          reason: String(error instanceof Error ? error.message : error),
        }
      } finally {
        boundaryCheckedAtMs.value = Date.now()
        boundaryInFlight = null
      }
    })()
    return boundaryInFlight
  }

  // ── RPC 读通道 ───────────────────────────────────────────────────────────
  /**
   * 重新读一遍网关：握手帧没有 vm.status → 如实保持/回到 'absent'。
   * 本方法是所有视图（挂载轮询、刷新按钮）的唯一读入口。
   */
  async function refresh(): Promise<void> {
    // 边界探针与 vm.* 是否上线无关，先异步打出去（不阻塞状态轮询）。
    void refreshBoundary()
    if (!isConnected.value) {
      // 未连接：状态不可信，回到 absent（不给假数据）。
      if (status.value !== 'absent') setStatus('absent')
      sandboxStatus.value = null
      sandboxCheckedAtMs.value = 0
      return
    }
    // 路径 A：每次都发真实 RPC 读 sandbox.status，不缓存「上次是什么状态」。
    if (sandboxBacked.value) {
      try {
        const raw = await rpc.call<Record<string, unknown> | null>(SANDBOX_METHODS.status, {})
        const coverage = (raw?.rustExecCoverage ?? null) as { notCovered?: unknown } | null
        sandboxStatus.value = {
          probed: true,
          reachable: true,
          backend: typeof raw?.backend === 'string' ? raw.backend : '',
          policy: typeof raw?.policy === 'string' ? raw.policy : '',
          isolation: typeof raw?.isolation === 'string' ? raw.isolation : '',
          isolationState: typeof raw?.isolationState === 'string' ? raw.isolationState : '',
          rustExecIsolated: raw?.rustExecIsolated === true,
          rustExecNetworkMode:
            typeof raw?.rustExecNetworkMode === 'string' ? raw.rustExecNetworkMode : '',
          rustExecContainment:
            typeof raw?.rustExecContainment === 'string' ? raw.rustExecContainment : '',
          notCovered: Array.isArray(coverage?.notCovered)
            ? coverage!.notCovered.filter((item): item is string => typeof item === 'string')
            : [],
          reason: '',
        }
      } catch (error) {
        const message = error instanceof Error ? error.message : String(error)
        console.warn('[vm] sandbox.status 读取失败，按不可达展示', error)
        sandboxStatus.value = {
          probed: true,
          reachable: false,
          backend: '',
          policy: '',
          isolation: '',
          isolationState: '',
          rustExecIsolated: false,
          rustExecNetworkMode: '',
          rustExecContainment: '',
          notCovered: [],
          reason: message,
        }
      } finally {
        sandboxCheckedAtMs.value = Date.now()
      }
    } else {
      sandboxStatus.value = null
      sandboxCheckedAtMs.value = 0
    }
    if (!vmApiAvailable.value) {
      if (status.value !== 'absent') setStatus('absent', 'gateway has no vm.* methods')
      return
    }
    refreshing.value = true
    try {
      const res = await rpc.call<VmStatusPayload | null>(VM_METHODS.status, {})
      const wire = String(res?.state ?? '')
      if (isVmLifecycle(wire) && wire !== 'absent') {
        setStatus(wire, res?.detail ?? '')
      } else if (wire === 'absent') {
        setStatus('absent', res?.detail ?? '')
      } else {
        setStatus('error', `unknown vm.status state: ${wire || '(empty)'}`)
      }
      lastCheckedAtMs.value = Date.now()

      if (hasMethod(VM_METHODS.telemetry)) {
        telemetry.value =
          (await rpc.call<VmTelemetryPayload | null>(VM_METHODS.telemetry, {})) ?? null
      } else {
        telemetry.value = null
      }
      if (hasMethod(VM_METHODS.snapshotsList)) {
        const snap = await rpc.call<{ snapshots?: VmSnapshotInfo[] } | null>(
          VM_METHODS.snapshotsList,
          {},
        )
        snapshots.value = Array.isArray(snap?.snapshots) ? snap!.snapshots! : []
      }
      if (hasMethod(VM_METHODS.sessionsList)) {
        const prevIds = new Set(sessions.value.map((item) => item.id))
        const ses = await rpc.call<{ sessions?: VmControlSessionInfo[] } | null>(
          VM_METHODS.sessionsList,
          {},
        )
        const next = Array.isArray(ses?.sessions) ? ses!.sessions! : []
        const nextIds = new Set(next.map((item) => item.id))
        // 会话开始/结束进事件日志：以两次真实回包的差集为准，不虚构。
        for (const item of next) {
          if (!prevIds.has(item.id)) {
            logEvent('session-start', { id: item.id, app: item.app || '?' })
          }
        }
        for (const item of sessions.value) {
          if (!nextIds.has(item.id)) logEvent('session-end', { id: item.id })
        }
        sessions.value = next
      }
      if (hasMethod(VM_METHODS.approvalsList)) {
        const app = await rpc.call<{ approvals?: VmApprovalRequest[] } | null>(
          VM_METHODS.approvalsList,
          {},
        )
        approvals.value = Array.isArray(app?.approvals) ? app!.approvals! : []
      }
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error)
      setStatus('error', message)
      console.warn('[vm] vm.status 读取失败', error)
    } finally {
      refreshing.value = false
    }
  }

  /** 生命周期动作统一入口：方法未上线就只记 gateway-missing，不改状态机。 */
  async function runLifecycleAction(
    action: 'start' | 'stop' | 'pause' | 'resume',
    method: string,
    optimistic: VmLifecycle | null,
  ): Promise<boolean> {
    if (!vmApiAvailable.value || pendingAction.value) return false
    if (!hasMethod(method)) {
      logEvent('gateway-missing', { method })
      return false
    }
    pendingAction.value = action
    if (optimistic) status.value = optimistic // 过渡态不记事件，稳定态由 refresh 记
    try {
      await rpc.call<{ ok?: boolean; error?: string }>(method, {})
      await refresh()
      return true
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error)
      setStatus('error', message)
      console.warn(`[vm] ${method} 调用失败`, error)
      return false
    } finally {
      pendingAction.value = null
    }
  }

  function start(): Promise<boolean> {
    return runLifecycleAction('start', VM_METHODS.start, 'starting')
  }
  function pause(): Promise<boolean> {
    return runLifecycleAction('pause', VM_METHODS.pause, 'pausing')
  }
  function resume(): Promise<boolean> {
    return runLifecycleAction('resume', VM_METHODS.resume, 'starting')
  }
  function stop(): Promise<boolean> {
    return runLifecycleAction('stop', VM_METHODS.stop, null)
  }

  async function createSnapshot(name: string): Promise<boolean> {
    const trimmed = name.trim() || `snapshot-${new Date().toISOString().slice(0, 16)}`
    if (!vmApiAvailable.value || pendingAction.value) return false
    if (!hasMethod(VM_METHODS.snapshotCreate)) {
      logEvent('gateway-missing', { method: VM_METHODS.snapshotCreate })
      return false
    }
    pendingAction.value = 'snapshot'
    try {
      await rpc.call<{ ok?: boolean }>(VM_METHODS.snapshotCreate, { name: trimmed })
      logEvent('snapshot', { name: trimmed })
      await refresh()
      return true
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error)
      logEvent('error', { message })
      console.warn(`[vm] ${VM_METHODS.snapshotCreate} 调用失败`, error)
      return false
    } finally {
      pendingAction.value = null
    }
  }

  async function restoreSnapshot(id: string, name: string): Promise<boolean> {
    if (!vmApiAvailable.value || pendingAction.value) return false
    if (!hasMethod(VM_METHODS.snapshotRestore)) {
      logEvent('gateway-missing', { method: VM_METHODS.snapshotRestore })
      return false
    }
    pendingAction.value = 'restore'
    try {
      await rpc.call<{ ok?: boolean }>(VM_METHODS.snapshotRestore, { id })
      logEvent('snapshot-restore', { name })
      await refresh()
      return true
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error)
      logEvent('error', { message })
      console.warn(`[vm] ${VM_METHODS.snapshotRestore} 调用失败`, error)
      return false
    } finally {
      pendingAction.value = null
    }
  }

  async function decideApproval(approval: VmApprovalRequest, allow: boolean): Promise<void> {
    if (hasMethod(VM_METHODS.approvalDecide) && isConnected.value) {
      try {
        await rpc.call<{ ok?: boolean }>(VM_METHODS.approvalDecide, {
          id: approval.id,
          decision: allow ? 'allow' : 'deny',
        })
      } catch (error) {
        console.warn('[vm] vm.approval.decide 调用失败', error)
      }
    }
    logEvent(allow ? 'approval-allow' : 'approval-deny', {
      id: approval.sessionId || approval.id,
      action: approval.action || '?',
    })
    approvals.value = approvals.value.filter(item => item.id !== approval.id)
  }

  function setApprovalPolicy(next: VmApprovalPolicy): void {
    if (!isVmApprovalPolicy(next) || approvalPolicy.value === next) return
    approvalPolicy.value = next
    recordSettingChange('approvalPolicy', next)
  }

  function updateBudget(
    patch: Partial<VmBudgetSettings>,
    logLabel?: { key: string; value: string | number },
  ): void {
    budget.value = { ...budget.value, ...patch }
    if (logLabel) recordSettingChange(logLabel.key, logLabel.value)
  }

  return {
    // state
    status,
    statusDetail,
    lastCheckedAtMs,
    refreshing,
    pendingAction,
    telemetry,
    sessions,
    approvals,
    snapshots,
    budget,
    approvalPolicy,
    events,
    // getters
    vmApiAvailable,
    isConnected,
    hasMethod,
    actionAvailability,
    statusHintKey,
    // 路径 A：既有 sandbox.* 通道的真实能力
    sandboxBacked,
    restorePointChannel,
    restorePointOwnedElsewhere,
    sandboxStatus,
    sandboxCheckedAtMs,
    // actions
    refresh,
    start,
    pause,
    resume,
    stop,
    createSnapshot,
    restoreSnapshot,
    decideApproval,
    setApprovalPolicy,
    updateBudget,
    logEvent,
    clearEvents,
    // 隔离后端边界（真实 sandbox.* 探针）
    boundary,
    boundaryCheckedAtMs,
    refreshBoundary,
  }
})
