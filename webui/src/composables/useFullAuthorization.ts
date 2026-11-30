/**
 * useFullAuthorization.ts — Marguerite 审批卡“完全授权”开关。
 *
 * 背景（Noah 2026-11-29 接受的行为变更，见
 * docs/design/full-authorization-wiring-2026-11-30.md）：
 * CodingWorkspace 的 Run / Test 与 OfficeStudio 的 .docx / .pptx 导出
 * 目前先过审批卡（第 3 批合并时引入，ref #9）。用户可以显式打开
 * 这个“完全授权”开关，打开后审批卡不再拦截、操作直接执行。
 *
 * 安全红线（写死在本模块，不可绕过）：
 * - 默认关闭。存储缺失、非法值、存储不可用时一律回退关闭，绝不
 *   因偏好损坏而默认全开；没有任何代码路径把默认值写成开启。
 * - 开关文案必须写清风险（见 FULL_AUTHORIZATION_WARNING_*）：开启
 *   后审批卡不再拦截、操作直接执行、风险自担、可随时关闭。
 * - 前端跳过只是不再弹窗：后端裁决链路本身不动。本模块不调用、
 *   不改动 `approval_decide`（gui/src-tauri/src/lib.rs:732-738，
 *   #[tauri::command]，invoke_handler 注册见 :7126）；CodingWorkspace
 *   / OfficeStudio 的审批卡今天本就是前端卡片（不调 approval_decide），
 *   跳过它不等于绕过后端裁决——后端命令原样留在原地。
 * - 跳过也要留痕：每次跳过执行的动作都写入本地审批记录
 *   （何时、什么操作、在哪个面、开关何时被打开、由本机用户打开），
 *   记录只存元数据，不含任何密钥、文档内容与提示词。
 *
 * 存储选择（沿用仓库已有惯例，见 useToolchainDisplayPrefs.ts）：
 * 浏览器 localStorage，键带 `marguerite.` 前缀 + 版本号；不接入
 * Pinia `useAppStore`——CodingWorkspace / OfficeStudio 都是不依赖
 * Pinia 的纯组件，为一个开关引入 Pinia 会迫使组件与全部既有测试
 * 改动，爆炸半径远大于开关本身。未来设置页落地时再把这两个键
 * 收进统一设置 store（键带版本号就是为此留的口子）。
 *
 * “谁开的开关”：本层没有账号身份，记录能诚实给出的“谁”是“操作
 * 本机的用户”（actor: 'local-user'），加上开关被打开的时间
 * （enabledAt）。它标识的是本机上的一次人工开启动作，不是具名
 * 账号；绝不编造用户名。
 */
import { ref } from 'vue'
import type { Ref } from 'vue'

/** 偏好存储键：带 `marguerite.` 前缀与版本号，便于日后迁移。 */
export const FULL_AUTHORIZATION_PREFS_KEY = 'marguerite.approvals.full-authorization.v1'

/** 审批记录存储键：跳过执行的审计日志（只存元数据）。 */
export const FULL_AUTHORIZATION_AUDIT_KEY = 'marguerite.approvals.full-authorization.audit.v1'

/** 审计日志上限：只留最近 100 条，超出的从最旧的开始丢弃。 */
export const FULL_AUTHORIZATION_AUDIT_MAX_ENTRIES = 100

/** 开关开启时必须向用户展示的风险提示（标题 + 正文）。组件与
 *  接线文档共用这两处文案，不各自另写一份，避免说法漂移。 */
export const FULL_AUTHORIZATION_WARNING_TITLE = '完全授权已开启'

export const FULL_AUTHORIZATION_WARNING_BODY =
  '开启后，编程模式的 Run / Test 与办公模式的 .docx / .pptx 导出将不再弹出审批卡，而是直接执行。' +
  '被跳过的每次执行都会记入本地审批记录（时间、操作内容与开关开启时间），但不再有逐次确认——请确认你了解这一风险，风险自担。' +
  '随时可以关闭开关，关闭后立即恢复逐次审批。后端审批裁决本身没有被改动或绕过。'

/** 开关关闭状态下的说明（开关旁边常驻，不只在开启时出现）。 */
export const FULL_AUTHORIZATION_DESCRIPTION =
  '完全授权：开启后 Run / Test 与 .docx / .pptx 导出不再弹出审批卡，直接执行，风险自担；可随时关闭，关闭后立即恢复逐次审批。'

export interface FullAuthorizationPrefs {
  /** 是否跳过审批卡。默认 false（关闭）。 */
  enabled: boolean
  /** 开关被打开的时间（ISO 8601），关闭时为 null。审计记录引用它。 */
  enabledAt: string | null
}

export const DEFAULT_FULL_AUTHORIZATION_PREFS: FullAuthorizationPrefs = {
  enabled: false,
  enabledAt: null,
}

/** 一次被跳过的执行。只存元数据：无密钥、无文档内容、无提示词。 */
export interface FullAuthorizationAuditEntry {
  /** 跳过发生的时刻（ISO 8601）。 */
  at: string
  /** 被跳过审批后直接执行的动作。 */
  action: 'run' | 'test' | 'export-docx' | 'export-pptx'
  /** 动作发生的面。 */
  surface: 'coding' | 'office'
  /** 动作的上下文：coding 为项目 id，office 为“文档类型 · .格式”。 */
  detail: string
  /** 固定值：本次执行经由完全授权跳过审批卡。 */
  via: 'full-authorization'
  /** 记录里“谁开的开关”的诚实写法：本机用户（本层无账号身份）。 */
  actor: 'local-user'
  /** 跳过发生时开关是何时被打开的（ISO 8601）；与偏好里的 enabledAt 一致。 */
  enabledAt: string | null
}

export type FullAuthorizationSkipInput = Pick<
  FullAuthorizationAuditEntry,
  'action' | 'surface' | 'detail'
>

/** 可注入的最小存储面：只用 get/set，便于单测用假存储。 */
export type FullAuthorizationStorage = Pick<Storage, 'getItem' | 'setItem'>

function defaultStorage(): FullAuthorizationStorage | null {
  try {
    const storage = (globalThis as { localStorage?: FullAuthorizationStorage }).localStorage
    return storage ?? null
  } catch {
    return null
  }
}

function isIsoString(value: unknown): value is string {
  return typeof value === 'string' && value.length > 0 && !Number.isNaN(Date.parse(value))
}

/**
 * 把原始存储值解析为偏好。`null`（无记录）、非法 JSON、非对象、
 * `enabled` 不是 boolean、`enabledAt` 不是 ISO 字符串或 null 时，
 * 一律回退默认关闭。`enabled: true` 但 `enabledAt` 缺失/非法也回
 * 退关闭——开启态必须带开启时间，否则审计记录写不出“何时开的”。
 */
export function parseFullAuthorizationPrefs(raw: string | null): FullAuthorizationPrefs {
  if (raw === null) return { ...DEFAULT_FULL_AUTHORIZATION_PREFS }
  try {
    const parsed: unknown = JSON.parse(raw)
    if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) {
      return { ...DEFAULT_FULL_AUTHORIZATION_PREFS }
    }
    const record = parsed as { enabled?: unknown; enabledAt?: unknown }
    if (typeof record.enabled !== 'boolean') return { ...DEFAULT_FULL_AUTHORIZATION_PREFS }
    if (record.enabled) {
      if (!isIsoString(record.enabledAt)) return { ...DEFAULT_FULL_AUTHORIZATION_PREFS }
      return { enabled: true, enabledAt: record.enabledAt }
    }
    if (record.enabledAt !== undefined && record.enabledAt !== null) {
      return { ...DEFAULT_FULL_AUTHORIZATION_PREFS }
    }
    return { enabled: false, enabledAt: null }
  } catch {
    return { ...DEFAULT_FULL_AUTHORIZATION_PREFS }
  }
}

/** 读偏好：存储缺失或不可用时回退默认关闭。 */
export function readFullAuthorizationPrefs(
  storage: FullAuthorizationStorage | null = defaultStorage(),
): FullAuthorizationPrefs {
  if (!storage) return { ...DEFAULT_FULL_AUTHORIZATION_PREFS }
  try {
    return parseFullAuthorizationPrefs(storage.getItem(FULL_AUTHORIZATION_PREFS_KEY))
  } catch {
    return { ...DEFAULT_FULL_AUTHORIZATION_PREFS }
  }
}

/** 写偏好：存储不可用时静默忽略，不抛错（与 app.ts 惯例一致）。 */
export function writeFullAuthorizationPrefs(
  prefs: FullAuthorizationPrefs,
  storage: FullAuthorizationStorage | null = defaultStorage(),
): void {
  if (!storage) return
  try {
    storage.setItem(FULL_AUTHORIZATION_PREFS_KEY, JSON.stringify(prefs))
  } catch {
    // Persistence is best-effort; the in-session state still applies.
  }
}

function isAuditEntry(value: unknown): value is FullAuthorizationAuditEntry {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) return false
  const record = value as Record<string, unknown>
  return (
    isIsoString(record.at) &&
    (record.action === 'run' ||
      record.action === 'test' ||
      record.action === 'export-docx' ||
      record.action === 'export-pptx') &&
    (record.surface === 'coding' || record.surface === 'office') &&
    typeof record.detail === 'string' &&
    record.via === 'full-authorization' &&
    record.actor === 'local-user' &&
    (record.enabledAt === null || isIsoString(record.enabledAt))
  )
}

/**
 * 把原始存储值解析为审计日志。非法 JSON、非数组、条目结构不对时
 * 一律回退空记录——损坏的日志不阻塞开关本身，开关状态由偏好键
 * 单独决定。合法条目只保留最近 FULL_AUTHORIZATION_AUDIT_MAX_ENTRIES 条。
 */
export function parseFullAuthorizationAudit(raw: string | null): FullAuthorizationAuditEntry[] {
  if (raw === null) return []
  try {
    const parsed: unknown = JSON.parse(raw)
    if (!Array.isArray(parsed)) return []
    return parsed.filter(isAuditEntry).slice(-FULL_AUTHORIZATION_AUDIT_MAX_ENTRIES)
  } catch {
    return []
  }
}

/** 读审计日志：存储缺失或不可用时回空记录。 */
export function readFullAuthorizationAudit(
  storage: FullAuthorizationStorage | null = defaultStorage(),
): FullAuthorizationAuditEntry[] {
  if (!storage) return []
  try {
    return parseFullAuthorizationAudit(storage.getItem(FULL_AUTHORIZATION_AUDIT_KEY))
  } catch {
    return []
  }
}

/** 写审计日志：存储不可用时静默忽略，不抛错。 */
export function writeFullAuthorizationAudit(
  entries: FullAuthorizationAuditEntry[],
  storage: FullAuthorizationStorage | null = defaultStorage(),
): void {
  if (!storage) return
  try {
    storage.setItem(
      FULL_AUTHORIZATION_AUDIT_KEY,
      JSON.stringify(entries.slice(-FULL_AUTHORIZATION_AUDIT_MAX_ENTRIES)),
    )
  } catch {
    // Persistence is best-effort; the in-memory log still applies.
  }
}

/**
 * 完全授权开关 composable。
 *
 * - `enabled` / `enabledAt`：响应式开关状态，初始值来自存储；
 *   `setEnabled` / `toggle` 同步更新状态与存储。打开时记下打开
 *   时间，关闭时清掉——关闭后重新打开是新的开启时间。
 * - `isEnabledNow()`：每次调用都重读存储（回退到内存状态），供
 *   Run / 导出前的决策点使用：设置页与工作区同时挂载时，工作区
 *   不用等重新挂载就能感知开关变化；关开关后下一次执行立即恢复
 *   审批。
 * - `recordSkip()`：执行被跳过审批时调用，追加一条审计记录（含
 *   时间、动作、所在面、上下文与开关开启时间），内存与存储同步
 *   更新；存储写失败也不抛错、不阻塞执行本身。
 */
export function useFullAuthorization(
  storage: FullAuthorizationStorage | null = defaultStorage(),
): {
  enabled: Ref<boolean>
  enabledAt: Ref<string | null>
  setEnabled: (value: boolean) => void
  toggle: () => void
  isEnabledNow: () => boolean
  auditLog: Ref<FullAuthorizationAuditEntry[]>
  recordSkip: (input: FullAuthorizationSkipInput) => FullAuthorizationAuditEntry
  clearAuditLog: () => void
} {
  const initial = readFullAuthorizationPrefs(storage)
  const enabled = ref(initial.enabled)
  const enabledAt = ref<string | null>(initial.enabledAt)
  const auditLog = ref(readFullAuthorizationAudit(storage))

  function setEnabled(value: boolean): void {
    enabled.value = value
    enabledAt.value = value ? new Date().toISOString() : null
    writeFullAuthorizationPrefs({ enabled: enabled.value, enabledAt: enabledAt.value }, storage)
  }

  function toggle(): void {
    setEnabled(!enabled.value)
  }

  function isEnabledNow(): boolean {
    if (!storage) return enabled.value
    try {
      const stored = storage.getItem(FULL_AUTHORIZATION_PREFS_KEY)
      if (stored === null) return enabled.value
      const parsed = parseFullAuthorizationPrefs(stored)
      // 存储是事实来源：同步内存状态，避免 UI 与决策点说法不一。
      enabled.value = parsed.enabled
      enabledAt.value = parsed.enabledAt
      return parsed.enabled
    } catch {
      return enabled.value
    }
  }

  function recordSkip(input: FullAuthorizationSkipInput): FullAuthorizationAuditEntry {
    const entry: FullAuthorizationAuditEntry = {
      at: new Date().toISOString(),
      action: input.action,
      surface: input.surface,
      detail: input.detail,
      via: 'full-authorization',
      actor: 'local-user',
      enabledAt: enabledAt.value,
    }
    const next = [...auditLog.value, entry].slice(-FULL_AUTHORIZATION_AUDIT_MAX_ENTRIES)
    auditLog.value = next
    writeFullAuthorizationAudit(next, storage)
    return entry
  }

  function clearAuditLog(): void {
    auditLog.value = []
    writeFullAuthorizationAudit([], storage)
  }

  return {
    enabled,
    enabledAt,
    setEnabled,
    toggle,
    isEnabledNow,
    auditLog,
    recordSkip,
    clearAuditLog,
  }
}
