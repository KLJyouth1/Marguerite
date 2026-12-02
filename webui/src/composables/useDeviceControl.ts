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
 * 2026-11-30 P7 修通（核对 `gui/src-tauri/src/device_control.rs` 后）：
 * - `deviceArgsFor` 一律用 Rust 参数原名（snake_case：`session_id` /
 *   `expect_title_contains` / `approval_id` / `project_root` /
 *   `allowed_apps`）。Tauri invoke 按 Rust 形参名精确反序列化，
 *   之前写法的 camelCase（`sessionId` 等）会因缺字段直接失败；
 *   只传 Rust 声明的参数，不多传；
 * - `device_window_list` 返回 `Vec<DeviceWindowView>`（不是
 *   `DeviceCommandResult`），`execute` 对它用 `mapDeviceWindowList`
 *   映射，之前经 `mapDeviceResult` 会一律判“非法返回体”；
 * - 补会话生命周期 `startSession` / `endSession`：之前前端没有任何
 *   地方建会话，`sessionId` 只能靠宿主从 options 塞入；现在
 *   composable 自己调 `device_control_start` / `device_control_stop`，
 *   `canExecute` 在会话未开始时直接拒绝。
 * - allowlist 只卡 L1 及以上：设计稿 §1 的 L0（观察）前提只有“控制
 *   会话进行中”，列窗口/截图的目标本来就不是单个应用，卡它等于
 *   让 L0 永远跑不通；Rule of Two 升档后按升级后分级判。
 * - `execute` 对 L2/L3 自动回填已批准记录的后端 approvalId：之前
 *   宿主只调 `markApprovalGranted` 的话，调用时 approvalId 仍是空，
 *   后端验审批必然拒绝。
 * 仍断着（须 Windows / 宿主合并，见
 * `docs/design/browser-device-wiring-2026-11-30.md`）：`device_control.rs`
 * 未接入 lib.rs invoke_handler、build.rs 清单与 capabilities；
 * `approval_decide` 的批准未写入设备命令的审批存储（后端 fail-closed）。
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

/**
 * `device_window_list` 的返回：`Vec<DeviceWindowView>`（Rust 侧
 * `#[serde(rename_all = "camelCase")]`，故字段是 `processName`）。
 */
export interface DeviceWindowInfo {
  pid: number
  processName: string
  title: string
}

export interface DeviceWindowListOutcome {
  ok: boolean
  windows: DeviceWindowInfo[]
  reason: string | null
}

function isDeviceWindowInfo(value: unknown): value is DeviceWindowInfo {
  if (!isRecord(value)) return false
  return (
    typeof value.pid === 'number' &&
    Number.isInteger(value.pid) &&
    typeof value.processName === 'string' &&
    typeof value.title === 'string'
  )
}

/**
 * 校验 `device_window_list` 的数组返回体：不是数组 / 任一条目非法
 * → 失败，不编造窗口列表。
 */
export function mapDeviceWindowList(raw: unknown): DeviceWindowListOutcome {
  if (!Array.isArray(raw)) {
    return { ok: false, windows: [], reason: 'Device window list returned an unexpected payload.' }
  }
  const windows: DeviceWindowInfo[] = []
  for (const item of raw) {
    if (!isDeviceWindowInfo(item)) {
      return { ok: false, windows: [], reason: 'Device window list contains an invalid entry.' }
    }
    windows.push({ pid: item.pid, processName: item.processName, title: item.title })
  }
  return { ok: true, windows, reason: null }
}

/** 动作 → invoke 参数（只传本动作需要的字段，不多传）。 */
export function deviceArgsFor(
  action: DeviceAction,
  sessionId: string,
): Record<string, unknown> {
  // 键名必须是 Rust 形参原名（snake_case）：Tauri invoke 按形参名精确
  // 反序列化，camelCase 会因缺字段失败。只传 Rust 声明的参数。
  // approval_id 在 Rust 侧是必填 String：缺失时传 ''，后端验审批会
  // 明确报“审批记录不存在”，而不是反序列化类型错；门禁已保证 L2/L3
  // 执行前必有已批准记录，见 execute 里对已批准记录的回填。
  const base: Record<string, unknown> = { session_id: sessionId }
  switch (action.kind) {
    case 'window-list':
    case 'screenshot':
      return base
    case 'window-activate':
      return {
        ...base,
        pid: action.pid ?? 0,
        expect_title_contains: action.target,
      }
    case 'window-minimize':
      return {
        ...base,
        pid: action.pid ?? 0,
      }
    case 'window-close':
      return {
        ...base,
        pid: action.pid ?? 0,
        target: action.target,
        approval_id: action.approvalId ?? '',
      }
    case 'mouse-move':
      return { ...base, x: action.x ?? 0, y: action.y ?? 0 }
    case 'mouse-click':
      return {
        ...base,
        x: action.x ?? 0,
        y: action.y ?? 0,
        expect_title_contains: action.target,
      }
    case 'key-type':
      return { ...base, text: action.text ?? '' }
    case 'file-read':
      return { ...base, path: action.target }
    case 'file-write':
      return { ...base, path: action.target, text: action.text ?? '', approval_id: action.approvalId ?? '' }
    case 'file-delete':
      return { ...base, path: action.target, approval_id: action.approvalId ?? '' }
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
  /** 当前控制会话 id（`startSession` 成功后填入；空串 = 未开始）。 */
  sessionId: Ref<string>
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
  /** 建控制会话：调 `device_control_start`，成功后把后端返回的
   *  sessionId 存下来；失败不改原有 sessionId（不把可用会话顶掉）。 */
  startSession: (
    projectRoot: string,
    allowedApps: string[],
    invoke?: DeviceInvoke,
  ) => Promise<{ ok: boolean; sessionId: string | null; reason: string | null }>
  /** 结束控制会话：调 `device_control_stop`；成功后清空 sessionId，
   *  失败时保留 sessionId 以便宿主重试。 */
  endSession: (invoke?: DeviceInvoke) => Promise<{ ok: boolean; reason: string | null }>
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
  // 会话 id 改为 ref：startSession 成功后写入，execute 与 canExecute
  // 读最新值；options.sessionId 只是初始值（宿主已建会话时可直接塞入）。
  const sessionId = ref(options.sessionId ?? '')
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

  /** 找一条可用于该动作的已批准记录（kind + target 一致、未过期）。 */
  function findGrantedApproval(action: DeviceAction): DeviceApprovalRequest | null {
    const granted = approvals.value.find(
      (a) =>
        a.status === 'approved' &&
        a.approvalId !== null &&
        a.action.kind === action.kind &&
        a.action.target === action.target,
    )
    if (!granted) return null
    if (isApprovalExpired(granted, Date.now())) return null
    return granted
  }

  function canExecute(action: DeviceAction): { allowed: boolean; reason: string | null } {
    if (!backendWired.value) {
      return { allowed: false, reason: '设备控制未接线：后端命令尚未实现，无法执行。' }
    }
    if (sessionId.value === '') {
      return { allowed: false, reason: '控制会话未开始：须先调 startSession 建立会话，再执行设备动作。' }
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
    // allowlist 只卡 L1 及以上：设计稿 §1 的 L0（观察）前提只有“控制
    // 会话进行中”，不要求目标进 allowlist——列窗口/截图的目标本来
    // 就不是单个应用（“全部窗口”“主屏”），卡它等于让 L0 永远跑不通。
    // Rule of Two 把 L0 升到 L1 后同样要过 allowlist（按升级后分级判）。
    if (escalatedTier(action) !== 'L0' && !isTargetAllowed(action.target)) {
      return { allowed: false, reason: `目标不在 allowlist 内：${action.target}` }
    }
    if (actionNeedsApproval(action)) {
      const granted = findGrantedApproval(action)
      if (!granted) {
        const expired = approvals.value.find(
          (a) =>
            a.status === 'approved' &&
            a.approvalId !== null &&
            a.action.kind === action.kind &&
            a.action.target === action.target &&
            isApprovalExpired(a, Date.now()),
        )
        if (expired) {
          return { allowed: false, reason: '审批已过期（批准后 5 分钟内未使用），请重新申请审批。' }
        }
        return {
          allowed: false,
          reason: `动作 ${action.label}（${escalatedTier(action)}）需要审批记录，尚未批准。`,
        }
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

  async function startSession(
    projectRoot: string,
    allowedApps: string[],
    invoke?: DeviceInvoke,
  ): Promise<{ ok: boolean; sessionId: string | null; reason: string | null }> {
    if (!backendWired.value) {
      return { ok: false, sessionId: null, reason: '设备控制未接线：后端命令尚未实现，无法建立会话。' }
    }
    if (!invoke) {
      return { ok: false, sessionId: null, reason: '未注入 invoke：设备控制未接线，无法建立会话。' }
    }
    try {
      const raw = await withTimeout(
        invoke('device_control_start', { project_root: projectRoot, allowed_apps: allowedApps }),
        timeoutMs,
      )
      const outcome = mapDeviceResult(raw)
      if (!outcome.ok || !outcome.result) {
        return { ok: false, sessionId: null, reason: outcome.reason }
      }
      // 后端 data 是 { sessionId }（DeviceCommandResult 的 data 字段，
      // Rust 侧 json!({ "sessionId": id })，camelCase）。
      const data = outcome.result.data
      const id = isRecord(data) && typeof data.sessionId === 'string' ? data.sessionId : ''
      if (id === '') {
        return { ok: false, sessionId: null, reason: '设备控制会话已开始，但后端未返回会话 id。' }
      }
      sessionId.value = id
      return { ok: true, sessionId: id, reason: null }
    } catch (error) {
      // F10：设备会话失败必须上报（用户触发的命令，不是可忽略探测）。
      console.warn('[useDeviceControl] startSession failed:', error)
      return {
        ok: false,
        sessionId: null,
        reason: error instanceof Error ? error.message : 'Device command failed',
      }
    }
  }

  async function endSession(
    invoke?: DeviceInvoke,
  ): Promise<{ ok: boolean; reason: string | null }> {
    if (!backendWired.value) {
      return { ok: false, reason: '设备控制未接线：后端命令尚未实现，无法结束会话。' }
    }
    if (sessionId.value === '') {
      return { ok: false, reason: '控制会话未开始，无需结束。' }
    }
    if (!invoke) {
      return { ok: false, reason: '未注入 invoke：设备控制未接线，无法结束会话。' }
    }
    try {
      const raw = await withTimeout(
        invoke('device_control_stop', { session_id: sessionId.value }),
        timeoutMs,
      )
      const outcome = mapDeviceResult(raw)
      if (!outcome.ok) return { ok: false, reason: outcome.reason }
      sessionId.value = ''
      return { ok: true, reason: null }
    } catch (error) {
      // F10：结束会话失败必须上报（用户触发的命令，不是可忽略探测）。
      console.warn('[useDeviceControl] endSession failed:', error)
      return {
        ok: false,
        reason: error instanceof Error ? error.message : 'Device command failed',
      }
    }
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
    // L2/L3：把已批准记录的后端 approvalId 回填进本次调用——宿主只须
    // 调 markApprovalGranted，不必再手动往 action 里塞 id；没回填到
    // （门禁已拦住）时 deviceArgsFor 传 ''，后端会明确拒绝。
    const granted = actionNeedsApproval(action) ? findGrantedApproval(action) : null
    const effective: DeviceAction =
      granted && granted.approvalId ? { ...action, approvalId: granted.approvalId } : action
    currentAction.value = action
    try {
      const raw = await withTimeout(
        invoke(command, deviceArgsFor(effective, sessionId.value)),
        timeoutMs,
      )
      // window-list 返回数组，不走 DeviceCommandResult 的映射。
      if (action.kind === 'window-list') {
        const listed = mapDeviceWindowList(raw)
        const outcome: DeviceExecuteOutcome = listed.ok
          ? {
              ok: true,
              result: {
                ok: true,
                detail: `列出 ${listed.windows.length} 个窗口`,
                data: { windows: listed.windows },
                executedAt: new Date().toISOString(),
              },
              reason: null,
            }
          : { ok: false, result: null, reason: listed.reason }
        lastOutcome.value = outcome
        return outcome
      }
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
    sessionId,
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
    startSession,
    endSession,
    execute,
    stopAll,
  }
}
