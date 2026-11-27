// MCP 宿主运行时状态（`mcp.servers.status`，core/src/gateway/mcp.rs）。
//
// 与 `mcp.servers.list`（配置清单）不同：这里读的是宿主进程的真实运行态
// （running/ready/pid/idleSecs/lastError）。后端明确 callVerified=false ——
// 「握手通过」不等于「调用验证过」，界面必须原样传达这条诚实性注记。
import { useRpcStore } from '@/stores/rpc'

export type McpHostState = 'not_started' | 'failed' | 'ready' | 'not_ready'

export interface McpServerHostRow {
  name: string
  endpoint: string | null
  enabled: boolean
  running: boolean
  ready: boolean
  pid: number | null
  /** 未启动时后端返回 null（不是 0）。 */
  initializeCount: number | null
  generation: number | null
  idleSecs: number | null
  lastError: string | null
  tools: string[]
  callVerified: boolean
  status: McpHostState
  /** 后端给出的人话状态（含「未验证调用」口径）。 */
  statusText: string
}

export interface McpServersStatusReport {
  ok: boolean
  servers?: McpServerHostRow[]
  callVerified?: boolean
  note?: string
  error?: string
}

export function fetchMcpServersStatus(): Promise<McpServersStatusReport> {
  const rpc = useRpcStore()
  return rpc.call<McpServersStatusReport>('mcp.servers.status', {})
}