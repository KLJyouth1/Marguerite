export type SandboxRunMode = 'safe' | 'full'
export type SandboxSetupState = 'not_setup' | 'setting_up' | 'ready' | 'failed' | 'unavailable'

export interface SandboxSetupStatusPayload {
  state: SandboxSetupState
  platform: string
  message: string
  requiresAdmin: boolean
  detail?: string
  /** Backend reason code: not_installed/broken/cannot_install/sidecar_offline… */
  reasonCode?: string
  /** Names the actual probe evidence; absent on older gateways. */
  verifiedBy?: string
  probeVersion?: number
}

export const SANDBOX_RUN_MODES: readonly SandboxRunMode[] = ['safe', 'full']

export function isSandboxRunMode(value: unknown): value is SandboxRunMode {
  return value === 'safe' || value === 'full'
}

export function isRecognizedSandboxRunMode(value: unknown): boolean {
  return isSandboxRunMode(value)
    || value === 'standard'
    || value === 'trusted'
    || value === 'managed'
    || value === 'bypass'
}

export function normalizeSandboxRunMode(value: unknown, fallback: SandboxRunMode = 'safe'): SandboxRunMode {
  if (value === 'full' || value === 'bypass') return 'full'
  if (isRecognizedSandboxRunMode(value)) return 'safe'
  return fallback
}

export interface SandboxProviderReport {
  backend: string
  /** 此刻能否真正执行（Docker 缺失 = false） */
  supported: boolean
  /** 是否有宿主机之外的隔离边界（local-process 恒 false） */
  isolated: boolean
  /** 外部运行时是否被探测到 */
  detected: boolean
  execution: boolean
  snapshot: boolean
  restore: boolean
  graphical: boolean
  pty: boolean
  persistentHome: boolean
  takeover: boolean
  /** 机器可读状态：supported / unsupported */
  status: 'supported' | 'unsupported'
  /** unsupported 时的真实原因 */
  reason: string
  platform: string
}

export interface SandboxCapabilityReport {
  available: boolean
  backend: string
  platform: string
  code: string
  reason: string
  /** OS 级隔离运行时标识（如 "not_bundled"/"windows-native"）；与策略层可用性区分。 */
  isolation?: string
  /** 真实运行时分类：ready/not_installed/cannot_install/broken（旧网关可能缺字段）。 */
  isolationState?: string
  isolationDetail?: string
  setupSupported: boolean
  restartRequired: boolean
  probeVersion: number
  capabilities: string[]
  /** 可替换后端的能力报告（local-process / docker），如实显示 unsupported */
  providers?: SandboxProviderReport[]
  /** 真实生效的执行入口：legacy（默认）/ local-process / docker-unsupported */
  executionBackend?: string
  executionBackendWarning?: string | null
}

export interface SandboxFilePolicy {
  customDenyWritePaths: string[]
  recursiveDeleteBackupEnabled: boolean
  backupQuotaBytes: number
}

export interface SandboxCommandPolicy {
  requireApprovalPrefixes: string[][]
  autoAllowPrefixes: string[][]
  systemTools: 'auto' | 'prompt' | 'disabled'
}

export interface SandboxNetworkPolicy {
  blockAllNetwork: boolean
  allowDomains: string[]
  denyDomains: string[]
}

export interface SandboxRuntimePolicy {
  enabled: boolean
  python: boolean
  node: boolean
  gitBash: boolean
}

export interface SandboxPolicy {
  schemaVersion: 2
  policyVersion: number
  files: SandboxFilePolicy
  commands: SandboxCommandPolicy
  network: SandboxNetworkPolicy
  runtimes: SandboxRuntimePolicy
}

export interface SandboxTokenRecord {
  publicId: string
  name: string
  capabilities: string[]
  createdAt: number
  lastUsedAt: number | null
  lastPeer: string | null
}

export interface SandboxRuntimeVersion {
  version: string
  available: boolean
}

export interface SandboxPolicyDefaults {
  builtinDenyWritePaths: string[]
  runtimeTarget: string | null
  runtimeVersions: Partial<Record<'python' | 'node' | 'gitBash', SandboxRuntimeVersion>>
}
