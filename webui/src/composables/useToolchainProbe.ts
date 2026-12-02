/**
 * useToolchainProbe.ts — CodingWorkspace 的工具链探测接线。
 *
 * 前端经 Tauri 命令 `toolchain_probe`（gui/src-tauri/src/lib.rs）拿真实
 * 探测结果，再映射进 CodingWorkspace 已有的目标卡片。设计见
 * docs/design/toolchain-detection-2026-11-30.md；实现说明见
 * docs/design/toolchain-probe-implementation-2026-11-30.md。
 *
 * 本模块刻意只导出纯函数（不包 Vue 响应式），以便无组件单测：
 * - `probeToolchains`：调 invoke + 超时 + 校验，永不抛错；
 * - `mapProbeResult`：把后端返回的未知 payload 校验成结构化结果；
 * - `applyProbeToTargets`：把探测结果合并进组件的目标卡片。
 *
 * 诚实规则：
 * - invoke 失败 / 超时 / 返回体非法时， outcome.ok 为 false，result 为
 *   全 `unchecked`，reason 写明原因——失败绝不写成 `missing`；
 * - 后端某目标返回空 checks 时，合并保留前端既有清单（不凭空清掉）；
 * - 不在 Tauri 壳内运行时没有 `window.__TAURI__`，默认 invoke 直接 reject，
 *   同样走失败分支（保持 unchecked）。
 */

/**
 * 默认 invoke：走运行时注入的 `window.__TAURI__` 全局（Tauri v2 +
 * `withGlobalTauri`，与 TitleBarControls / PetOverlayView 的既有探测一致）。
 * web 包刻意不安装 `@tauri-apps/api`（静态导入会让 `vite build` 失败）；
 * 壳外没有该全局 → reject，由 probeToolchains 的 catch 走失败分支。
 */
function defaultInvoke(
  command: string,
  args?: Record<string, unknown>,
): Promise<unknown> {
  const scope = window as unknown as {
    __TAURI__?: {
      core?: { invoke?: (cmd: string, args?: Record<string, unknown>) => Promise<unknown> }
    }
  }
  const core = scope.__TAURI__?.core
  const invokeFn = core?.invoke
  if (typeof invokeFn !== 'function') {
    return Promise.reject(
      new Error('toolchain_probe unavailable: not inside the Tauri shell'),
    )
  }
  return invokeFn.call(core, command, args)
}

export type ToolchainProbeTargetId = 'android' | 'wechat' | 'ios' | 'web'

export type ToolchainProbeState =
  | 'detected'
  | 'missing'
  | 'partial'
  | 'unsupported'
  | 'unchecked'

export interface ToolchainProbeCheck {
  label: string
  done: boolean
}

export interface ToolchainProbeTarget {
  id: ToolchainProbeTargetId
  state: ToolchainProbeState
  detail: string
  version?: string
  checks: ToolchainProbeCheck[]
}

export interface ToolchainProbeResult {
  probedAt: string
  targets: ToolchainProbeTarget[]
}

/** 可注入的 invoke（测试用假 invoke；默认走 `window.__TAURI__` 全局）。 */
export type ToolchainProbeInvoke = (
  command: string,
  args?: Record<string, unknown>,
) => Promise<unknown>

export interface ToolchainProbeOutcome {
  ok: boolean
  result: ToolchainProbeResult
  reason: string | null
}

export interface ToolchainProbeOptions {
  invoke?: ToolchainProbeInvoke
  /** invoke 总超时（毫秒）。后端每目标 10s、四目标并发，最坏约 10s。 */
  timeoutMs?: number
}

const PROBE_COMMAND = 'toolchain_probe'
const DEFAULT_TIMEOUT_MS = 30_000
const TARGET_IDS: ToolchainProbeTargetId[] = ['android', 'wechat', 'ios', 'web']

const PROBE_STATES: ToolchainProbeState[] = [
  'detected',
  'missing',
  'partial',
  'unsupported',
  'unchecked',
]

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
}

function isProbeState(value: unknown): value is ToolchainProbeState {
  return typeof value === 'string' && (PROBE_STATES as string[]).includes(value)
}

/** 探测未完成时的全 `unchecked` 结果（失败分支的返回值）。 */
function uncheckedResult(reason: string): ToolchainProbeResult {
  return {
    probedAt: new Date().toISOString(),
    targets: TARGET_IDS.map((id) => ({
      id,
      state: 'unchecked' as ToolchainProbeState,
      detail: `Not checked — probe did not complete: ${reason}`,
      checks: [],
    })),
  }
}

/** 校验单个目标；id 非法返回 null（丢弃该条）；state 非法则降为 unchecked。 */
function coerceTarget(raw: unknown): ToolchainProbeTarget | null {
  if (!isRecord(raw)) return null
  const id = raw.id
  if (id !== 'android' && id !== 'wechat' && id !== 'ios' && id !== 'web') return null
  const detail =
    typeof raw.detail === 'string' && raw.detail.length > 0
      ? raw.detail
      : 'Probe returned no detail for this target.'
  const rawState = raw.state
  const state: ToolchainProbeState = isProbeState(rawState) ? rawState : 'unchecked'
  const checks: ToolchainProbeCheck[] = Array.isArray(raw.checks)
    ? raw.checks.filter(isRecord).map((c) => ({
        label: typeof c.label === 'string' ? c.label : 'Check',
        done: c.done === true,
      }))
    : []
  const target: ToolchainProbeTarget = {
    id,
    // 未知 state 被降为 unchecked 时，detail 必须同步改写，否则
    // “detail 说已找到、state 却说未检测”会自相矛盾。
    state,
    detail: isProbeState(rawState)
      ? detail
      : `Not checked — probe returned an unknown state (${String(rawState)}).`,
    checks,
  }
  if (typeof raw.version === 'string' && raw.version.length > 0) {
    target.version = raw.version
  }
  return target
}

/**
 * 把后端返回的未知 payload 校验成结构化结果。
 * 非法返回体（不是对象 / 无 probedAt / targets 不是数组 / 无可用目标）
 * 一律判失败：ok:false + 全 unchecked + reason，不编造任何状态。
 */
export function mapProbeResult(raw: unknown): ToolchainProbeOutcome {
  if (!isRecord(raw) || typeof raw.probedAt !== 'string' || !Array.isArray(raw.targets)) {
    return {
      ok: false,
      result: uncheckedResult('probe returned an unexpected payload'),
      reason: 'Probe returned an unexpected payload (not a probe result).',
    }
  }
  const targets: ToolchainProbeTarget[] = []
  for (const entry of raw.targets) {
    const coerced = coerceTarget(entry)
    if (coerced) targets.push(coerced)
  }
  if (targets.length === 0) {
    return {
      ok: false,
      result: uncheckedResult('probe returned no usable targets'),
      reason: 'Probe returned no usable targets.',
    }
  }
  return { ok: true, result: { probedAt: raw.probedAt, targets }, reason: null }
}

function withTimeout<T>(promise: Promise<T>, ms: number): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined
  const timeout = new Promise<never>((_, reject) => {
    timer = setTimeout(() => reject(new Error(`Probe timed out after ${ms}ms`)), ms)
  })
  return Promise.race([promise, timeout]).finally(() => {
    if (timer !== undefined) clearTimeout(timer)
  })
}

/**
 * 调一次 `toolchain_probe`。永不抛错：invoke 失败、超时、返回体非法都
 * 以 `{ ok: false, result: 全 unchecked, reason }` 返回，调用方据此
 * 保持卡片 `unchecked` 并展示 reason。
 */
export async function probeToolchains(
  options: ToolchainProbeOptions = {},
): Promise<ToolchainProbeOutcome> {
  const invokeFn = options.invoke ?? defaultInvoke
  const timeoutMs = options.timeoutMs ?? DEFAULT_TIMEOUT_MS
  try {
    const raw = await withTimeout(invokeFn(PROBE_COMMAND), timeoutMs)
    return mapProbeResult(raw)
  } catch (error) {
    const reason = error instanceof Error ? error.message : 'Probe failed'
    return { ok: false, result: uncheckedResult(reason), reason }
  }
}

/** 合并用的目标卡片形状（与 CodingWorkspace 的 TargetStatus 结构一致）。 */
export interface ProbeTargetView {
  id: ToolchainProbeTargetId
  label: string
  subtitle: string
  toolchain: ToolchainProbeState
  toolchainDetail: string
  checklist: ToolchainProbeCheck[]
  lastBuild: string | null
  lastRun: string | null
}

/**
 * 把探测结果合并进当前卡片：按 id 匹配，只改命中的目标。
 * - toolchain / toolchainDetail 取后端值；
 * - 后端 checks 非空时替换清单；为空时保留前端既有清单（不凭空清掉）；
 * - 探测结果里没有的目标保持原样。
 */
export function applyProbeToTargets(
  current: ProbeTargetView[],
  result: ToolchainProbeResult,
): ProbeTargetView[] {
  const byId = new Map(result.targets.map((t) => [t.id, t]))
  return current.map((target) => {
    const probed = byId.get(target.id)
    if (!probed) return target
    return {
      ...target,
      toolchain: probed.state,
      toolchainDetail: probed.detail,
      checklist:
        probed.checks.length > 0
          ? probed.checks.map((c) => ({ label: c.label, done: c.done }))
          : target.checklist,
    }
  })
}
