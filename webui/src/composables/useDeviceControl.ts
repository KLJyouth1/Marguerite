/**
 * useDeviceControl.ts — Marguerite 设备与系统操控的前端状态机。
 *
 * 设计见 docs/design/device-control-2026-11-30.md。
 *
 * 本模块**复用并扩展** `useAgentControl`，不另起一套控制权状态机：
 * - 控制权仍是 `idle / running / paused / user-control`（`transitionControl`），
 *   接管与停止仍是本地同步动作，永不等待后端；
 * - 本模块只加三样东西：动作分级（L0–L3，含 Rule of Two 升级）、
 *   审批队列（只记“已请求”，批准是后端事实）、执行门禁（`canExecute`）。
 *
 * 诚实边界：
 * - 本模块不执行任何真实设备动作。`executeDeviceAction` 只在宿主注入
 *   真实 invoke 后才调后端命令；未注入 invoke（默认）= 未接线，
 *   `canExecute` 直接返回不允许，不伪造任何“已操控桌面”的状态；
 * - 后端命令名只做映射表，不在这里 invoke 任何东西；
 * - L2/L3 没有有效审批记录就不得执行：门禁在前端判一遍，后端命令
 *   里还会再验一遍（`verify_approval`），前端说“已批准”不算数；
 * - 审批通过一次只管一次，不设“以后都允许”。
 *
 * 写法范例是 useToolchainProbe.ts：invoke 可注入、带超时、返回体校验、
 * 失败一律显式表达，绝不把未知写成另一种状态。
 */
import { computed, ref } from 'vue'
import type { ComputedRef, Ref } from 'vue'
import {
  controlToDollState,
  useAgentControl,
} from './useAgentControl'
import type {
  AgentControlEvent,
  AgentControlState,
  AgentControlTransition,
} from './useAgentControl'

export type { AgentControlState, AgentControlEvent, AgentControlTransition }

// ---------------------------------------------------------------------------
// 动作分级 L0–L3
// ---------------------------------------------------------------------------

export type DeviceRiskTier = 'L0' | 'L1' | 'L2' | 'L3'

export type DeviceActionKind =
  | 'window-list'
  | 'window-activate'
  | 'window-minimize'
  | 'window-close'
  | 'mouse-move'
  | 'mouse-click'
  | 'key-type'
  | 'screenshot'
  | 'file-read'
  | 'file-write'
  | 'file-delete'
  // L3 没有对应的设备命令：对外/敏感动作不走设备命令，走 MCP 服务通道。
  // 这里保留 kind，供分级与门禁在 invoke 之前就拦住它们。
  | 'send-message'
  | 'place-order'
  | 'make-payment'
  | 'submit-form'
  | 'sign-in'

/** 动作参数来源：`screen` = 来自屏幕内容（截图 OCR / 页面文字 / 第三方
 *  应用文本）——不可信输入，Rule of Two：升一档。 */
export type DeviceParamSource = 'user' | 'screen' | 'model'

export interface DeviceAction {
  kind: DeviceActionKind
  /** 目标：应用名、窗口标题片段或项目内路径。 */
  target: string
  label: string
  detail?: string
  paramSource?: DeviceParamSource
  /** 坐标动作（mouse-move / mouse-click） */
  x?: number
  y?: number
  /** 窗口动作用的 pid：来自 device_window_list 的真实结果；未解析时不传，
   *  后端会报“目标进程不存在”，不编造 pid。 */
  pid?: number
  /** 打字 / 写文件用的文本。 */
  text?: string
  /** L2/L3 执行时须带的后端审批 id（由宿主在 approval_decide 批准后填入）。 */
  approvalId?: string
}

/** 基础分级（与后端 `tier_of` 一致；L3 只有 kind，没有设备命令）。 */
export function classifyDeviceAction(action: DeviceAction): DeviceRiskTier {
  switch (action.kind) {
    case 'window-list':
    case 'screenshot':
    case 'file-read':
      return 'L0'
    case 'window-activate':
    case 'window-minimize':
    case 'mouse-move':
    case 'mouse-click':
    case 'key-type':
      return 'L1'
    case 'window-close':
    case 'file-write':
    case 'file-delete':
      return 'L2'
    case 'send-message':
    case 'place-order':
    case 'make-payment':
    case 'submit-form':
    case 'sign-in':
      return 'L3'
  }
}

/**
 * Rule of Two 升级：参数来自屏幕内容时升一档（L0→L1，L1→L2，L2/L3 不变）。
 * 与后端 `escalated_tier` 一致。
 */
export function escalatedTier(action: DeviceAction): DeviceRiskTier {
  const base = classifyDeviceAction(action)
  if (action.paramSource !== 'screen') return base
  if (base === 'L0') return 'L1'
  if (base === 'L1') return 'L2'
  return base
}

/** 该分级是否必须进审批卡。 */
export function tierNeedsApproval(tier: DeviceRiskTier): boolean {
  return tier === 'L2' || tier === 'L3'
}

/** 该动作是否必须进审批卡（含 Rule of Two 升级）。 */
export function actionNeedsApproval(action: DeviceAction): boolean {
  return tierNeedsApproval(escalatedTier(action))
}

export function tierLabel(tier: DeviceRiskTier): string {
  switch (tier) {
    case 'L0':
      return '观察'
    case 'L1':
      return '本地可逆'
    case 'L2':
      return '本地不可逆'
    case 'L3':
      return '对外 / 敏感'
  }
}

/** 动作 kind → 后端 Tauri 命令名。L3 没有命令，返回 null（invoke 之前拦住）。 */
export function deviceCommandFor(kind: DeviceActionKind): string | null {
  switch (kind) {
    case 'window-list':
      return 'device_window_list'
    case 'window-activate':
      return 'device_window_activate'
    case 'window-minimize':
      return 'device_window_minimize'
    case 'window-close':
      return 'device_window_close'
    case 'mouse-move':
      return 'device_mouse_move'
    case 'mouse-click':
      return 'device_mouse_click'
    case 'key-type':
      return 'device_key_type'
    case 'screenshot':
      return 'device_screenshot'
    case 'file-read':
      return 'device_file_read'
    case 'file-write':
      return 'device_file_write'
    case 'file-delete':
      return 'device_file_delete'
    case 'send-message':
    case 'place-order':
    case 'make-payment':
    case 'submit-form':
    case 'sign-in':
      return null
  }
}

/**
 * 设备控制专属横幅文案：与浏览器控制的 `controlBannerText` 同构，
 * 但说的是“桌面”不是“浏览器”——设备控制条不能谎报控制对象。
 */
export function deviceBannerText(state: AgentControlState): string {
  switch (state) {
    case 'running':
      return 'Mallow 正在控制桌面'
    case 'paused':
      return '已暂停 — Mallow 在等你'
    case 'user-control':
      return '你正在控制桌面 — Mallow 已让出控制权'
    case 'idle':
    default:
      return '未在控制桌面'
  }
}

// ---------------------------------------------------------------------------
// 审批队列（前端只记“已请求”，批准是后端事实）
// ---------------------------------------------------------------------------

export type DeviceApprovalStatus = 'pending' | 'approved' | 'denied' | 'expired'

export interface DeviceApprovalRequest {
  id: string
  action: DeviceAction
  tier: DeviceRiskTier
  status: DeviceApprovalStatus
  createdAt: string
  decidedAt: string | null
  /** 后端 approval_decide 批准后由宿主填入的审批 id；执行时凭它验。 */
  approvalId: string | null
}

/** 审批有效期（毫秒）：与后端 APPROVAL_TTL_SECS（300s）一致。 */
export const DEVICE_APPROVAL_TTL_MS = 300_000

export function isApprovalExpired(
  request: DeviceApprovalRequest,
  nowMs: number,
): boolean {
  return nowMs - Date.parse(request.createdAt) > DEVICE_APPROVAL_TTL_MS
}

// ---------------------------------------------------------------------------
// 执行：可注入的 invoke + 超时 + 返回体校验（永不抛错）
// ---------------------------------------------------------------------------

export type DeviceInvoke = (
  command: string,
  args?: Record<string, unknown>,
) => Promise<unknown>

export interface DeviceActionResult {
  ok: boolean
  detail: string
  data?: Record<string, unknown>
  screenshotBefore?: string | null
  screenshotAfter?: string | null
  executedAt: string
}

export interface DeviceExecuteOutcome {
  ok: boolean
  result: DeviceActionResult | null
  reason: string | null
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
}

/** 校验后端返回体：不是对象 / ok 不是布尔值 → 失败，不编造结果。 */
export function mapDeviceResult(raw: unknown): DeviceExecuteOutcome {
  if (!isRecord(raw) || typeof raw.ok !== 'boolean') {
    return {
      ok: false,
      result: null,
      reason: 'Device command returned an unexpected payload.',
    }
  }
  const result: DeviceActionResult = {
    ok: raw.ok,
    detail: typeof raw.detail === 'string' ? raw.detail : '',
    executedAt: new Date().toISOString(),
  }
  if (isRecord(raw.data)) result.data = raw.data
  if (typeof raw.screenshotBefore === 'string') result.screenshotBefore = raw.screenshotBefore
  if (typeof raw.screenshotAfter === 'string') result.screenshotAfter = raw.screenshotAfter
  return { ok: raw.ok, result, reason: raw.ok ? null : result.detail || 'Device command failed.' }
}

function withTimeout<T>(promise: Promise<T>, ms: number): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined
  const timeout = new Promise<never>((_, reject) => {
    timer = setTimeout(() => reject(new Error(`Device command timed out after ${ms}ms`)), ms)
  })
  return Promise.race([promise, timeout]).finally(() => {
    if (timer !== undefined) clearTimeout(timer)
  })
}

/** 动作 → invoke 参数（只传本动作需要的字段，不多传）。 */
export function deviceArgsFor(
  action: DeviceAction,
  sessionId: string,
): Record<string, unknown> {
  const base: Record<string, unknown> = { sessionId }
  switch (action.kind) {
    case 'window-list':
    case 'screenshot':
      return base
    case 'window-activate':
    case 'window-minimize':
      return {
        ...base,
        pid: action.pid ?? 0,
        expectTitleContains: action.target,
        target: action.target,
        approvalId: action.approvalId ?? null,
      }
    case 'window-close':
      return {
        ...base,
        pid: action.pid ?? 0,
        target: action.target,
        approvalId: action.approvalId ?? null,
      }
    case 'mouse-move':
      return { ...base, x: action.x ?? 0, y: action.y ?? 0 }
    case 'mouse-click':
      return {
        ...base,
        x: action.x ?? 0,
        y: action.y ?? 0,
        expectTitleContains: action.target,
        target: action.target,
      }
    case 'key-type':
      return { ...base, text: action.text ?? '' }
    case 'file-read':
      return { ...base, path: action.target }
    case 'file-write':
      return { ...base, path: action.target, text: action.text ?? '', approvalId: action.approvalId ?? null }
    case 'file-delete':
      return { ...base, path: action.target, approvalId: action.approvalId ?? null }
    default:
      return base
  }
}

// ---------------------------------------------------------------------------
// 响应式 composable
// ---------------------------------------------------------------------------

export interface UseDeviceControlOptions {
  /** 真实后端是否已接线。默认 false：未接线时开始控制与执行一律不允许。 */
  backendWired?: boolean
  /** 应用 allowlist（应用名或路径片段）：目标不在其中时执行不允许。 */
  allowedTargets?: string[]
  /** invoke 总超时（毫秒）。默认 20s（PowerShell 单次 15s + 余量）。 */
  timeoutMs?: number
  /** 外部通知：控制权每次变化后调用（宿主借此通知后端）。 */
  onChange?: (entry: { event: AgentControlEvent; from: AgentControlState; to: AgentControlState }) => void
  /** 控制会话 id：由宿主在 device_control_start 成功后填入，执行时随参数传给后端。 */
  sessionId?: string
  /** 外部通知：审批请求产生/变化时调用（宿主借此弹出审批卡 / 调 approval_decide）。 */
  onApproval?: (request: DeviceApprovalRequest) => void
}

export interface UseDeviceControl {
  /** 复用的控制权状态机（与 BrowserControlPanel 同一份语义）。 */
  control: ReturnType<typeof useAgentControl>
  backendWired: Ref<boolean>
  /** 当前操作（正在执行或等待审批的动作），无则 null。 */
  currentAction: Ref<DeviceAction | null>
  approvals: Ref<DeviceApprovalRequest[]>
  pendingApprovals: ComputedRef<DeviceApprovalRequest[]>
  lastOutcome: Ref<DeviceExecuteOutcome | null>
  dollState: ComputedRef<'idle' | 'working' | 'thinking' | 'listening'>
  bannerText: ComputedRef<string>
  isTargetAllowed: (target: string) => boolean
  /** 执行门禁：纯判定，不执行。返回 allowed=false 时附原因。 */
  canExecute: (action: DeviceAction) => { allowed: boolean; reason: string | null }
  requestApproval: (action: DeviceAction) => DeviceApprovalRequest
  markApprovalGranted: (id: string, approvalId: string) => DeviceApprovalRequest | null
  markApprovalDenied: (id: string) => DeviceApprovalRequest | null
  /** 执行一个动作：先过门禁，再调后端（未注入 invoke 时直接拒绝）。永不抛错。 */
  execute: (action: DeviceAction, invoke?: DeviceInvoke) => Promise<DeviceExecuteOutcome>
  /** 紧急停止：本地同步生效（复用 control.stop），并清空当前操作与待批请求。 */
  stopAll: () => AgentControlTransition
}

let approvalSeq = 0

export function useDeviceControl(options: UseDeviceControlOptions = {}): UseDeviceControl {
  const control = useAgentControl({
    onChange: (entry) => {
      options.onChange?.({ event: entry.event, from: entry.from, to: entry.to })
    },
  })
  const backendWired = ref(options.backendWired ?? false)
  const allowedTargets = options.allowedTargets ?? []
  const sessionId = options.sessionId ?? ''
  const timeoutMs = options.timeoutMs ?? 20_000
  const currentAction = ref<DeviceAction | null>(null)
  const approvals = ref<DeviceApprovalRequest[]>([])
  const lastOutcome = ref<DeviceExecuteOutcome | null>(null)

  const dollState = computed(() => controlToDollState(control.state.value))
  const bannerText = computed(() => deviceBannerText(control.state.value))
  const pendingApprovals = computed(() =>
    approvals.value.filter((a) => a.status === 'pending'),
  )

  function isTargetAllowed(target: string): boolean {
    if (allowedTargets.length === 0) return false
    const lower = target.toLowerCase()
    return allowedTargets.some((entry) => lower.includes(entry.toLowerCase()))
  }

  function canExecute(action: DeviceAction): { allowed: boolean; reason: string | null } {
    if (!backendWired.value) {
      return { allowed: false, reason: '设备控制未接线：后端命令尚未实现，无法执行。' }
    }
    if (control.state.value !== 'running') {
      return {
        allowed: false,
        reason: `当前不在 Mallow 控制中（${control.state.value}），只有 running 时才能执行设备动作。`,
      }
    }
    const command = deviceCommandFor(action.kind)
    if (command === null) {
      return {
        allowed: false,
        reason: `动作 ${action.kind} 是对外/敏感动作，不走设备命令，须走 MCP 服务通道与授权门。`,
      }
    }
    if (!isTargetAllowed(action.target)) {
      return { allowed: false, reason: `目标不在 allowlist 内：${action.target}` }
    }
    if (actionNeedsApproval(action)) {
      const granted = approvals.value.find(
        (a) =>
          a.status === 'approved' &&
          a.approvalId !== null &&
          a.action.kind === action.kind &&
          a.action.target === action.target,
      )
      if (!granted) {
        return {
          allowed: false,
          reason: `动作 ${action.label}（${escalatedTier(action)}）需要审批记录，尚未批准。`,
        }
      }
      if (isApprovalExpired(granted, Date.now())) {
        return { allowed: false, reason: '审批已过期（批准后 5 分钟内未使用），请重新申请审批。' }
      }
    }
    return { allowed: true, reason: null }
  }

  function requestApproval(action: DeviceAction): DeviceApprovalRequest {
    const request: DeviceApprovalRequest = {
      id: `apr-${Date.now()}-${(approvalSeq += 1)}`,
      action,
      tier: escalatedTier(action),
      status: 'pending',
      createdAt: new Date().toISOString(),
      decidedAt: null,
      approvalId: null,
    }
    approvals.value = [...approvals.value, request]
    options.onApproval?.(request)
    return request
  }

  function updateApproval(
    id: string,
    patch: Partial<DeviceApprovalRequest>,
  ): DeviceApprovalRequest | null {
    const found = approvals.value.find((a) => a.id === id)
    if (!found || found.status !== 'pending') return null
    const next = { ...found, ...patch, decidedAt: new Date().toISOString() }
    approvals.value = approvals.value.map((a) => (a.id === id ? next : a))
    options.onApproval?.(next)
    return next
  }

  function markApprovalGranted(id: string, approvalId: string): DeviceApprovalRequest | null {
    return updateApproval(id, { status: 'approved', approvalId })
  }

  function markApprovalDenied(id: string): DeviceApprovalRequest | null {
    return updateApproval(id, { status: 'denied', approvalId: null })
  }

  async function execute(
    action: DeviceAction,
    invoke?: DeviceInvoke,
  ): Promise<DeviceExecuteOutcome> {
    const gate = canExecute(action)
    if (!gate.allowed) {
      const outcome: DeviceExecuteOutcome = { ok: false, result: null, reason: gate.reason }
      lastOutcome.value = outcome
      return outcome
    }
    if (!invoke) {
      const outcome: DeviceExecuteOutcome = {
        ok: false,
        result: null,
        reason: '未注入 invoke：设备控制未接线，无法执行。',
      }
      lastOutcome.value = outcome
      return outcome
    }
    const command = deviceCommandFor(action.kind)
    if (command === null) {
      const outcome: DeviceExecuteOutcome = {
        ok: false,
        result: null,
        reason: `动作 ${action.kind} 没有对应的设备命令。`,
      }
      lastOutcome.value = outcome
      return outcome
    }
    currentAction.value = action
    try {
      const raw = await withTimeout(
        invoke(command, deviceArgsFor(action, sessionId)),
        timeoutMs,
      )
      const outcome = mapDeviceResult(raw)
      lastOutcome.value = outcome
      return outcome
    } catch (error) {
      const outcome: DeviceExecuteOutcome = {
        ok: false,
        result: null,
        reason: error instanceof Error ? error.message : 'Device command failed',
      }
      lastOutcome.value = outcome
      return outcome
    } finally {
      currentAction.value = null
    }
  }

  function stopAll(): AgentControlTransition {
    const result = control.stop()
    currentAction.value = null
    // 停止即作废全部待批请求：它们对应的动作不会再被执行。
    approvals.value = approvals.value.map((a) =>
      a.status === 'pending' ? { ...a, status: 'expired', decidedAt: new Date().toISOString() } : a,
    )
    return result
  }

  return {
    control,
    backendWired,
    currentAction,
    approvals,
    pendingApprovals,
    lastOutcome,
    dollState,
    bannerText,
    isTargetAllowed,
    canExecute,
    requestApproval,
    markApprovalGranted,
    markApprovalDenied,
    execute,
    stopAll,
  }
}
