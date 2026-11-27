// 沙箱执行后端能力探测（`sandbox.provider.capabilities`，core/src/gateway/sandbox.rs）。
//
// 三种口径：local → 单份能力报告；docker → 能力 + probe 探测详情；
// auto → { selected, providers:[local,docker], isolated:false, note }。
// 字段语义刻意分开：supported=此刻能否真正执行；isolated=有无宿主之外的隔离
// 边界（本地进程后端恒 false）；detected=外部运行时是否被探测到。
import { useRpcStore } from '@/stores/rpc'

export type SandboxBackendChoice = 'local' | 'docker' | 'auto'

export interface DockerProbeInfo {
  found: boolean
  version: string | null
  error: string | null
  checked_at: string
}

export interface SandboxProviderCapabilities {
  backend: string
  supported: boolean
  isolated: boolean
  detected: boolean
  execution: boolean
  snapshot: boolean
  restore: boolean
  graphical: boolean
  pty: boolean
  persistentHome: boolean
  takeover: boolean
  status: 'supported' | 'unsupported' | string
  reason: string
  platform: string
  /** 仅 docker 口径返回。 */
  probe?: DockerProbeInfo | null
}

export interface SandboxAutoSelection {
  selected: string
  providers: SandboxProviderCapabilities[]
  isolated: boolean
  note: string
}

export type SandboxProviderReport = SandboxProviderCapabilities | SandboxAutoSelection

export function isAutoSelection(report: SandboxProviderReport): report is SandboxAutoSelection {
  return Array.isArray((report as SandboxAutoSelection).providers)
}

export function fetchSandboxProviderCapabilities(
  backend: SandboxBackendChoice,
  refresh = false,
): Promise<SandboxProviderReport> {
  const rpc = useRpcStore()
  return rpc.call<SandboxProviderReport>('sandbox.provider.capabilities', { backend, refresh })
}