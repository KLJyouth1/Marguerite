/**
 * codingWorkspaceBridge.ts — Coding 模式到网关的**只读优先**接线层（工单 #39）。
 *
 * 存在的理由（审计 D:/temp/video-upgrade/audit-code-office.md §3 TOP1/TOP2）：
 * /modes/coding 的 CodingWorkspace 此前是演示壳——硬编码三个假项目、零 RPC 调用，
 * 而真实能力（`workspace.file.*`、`sandbox.path.list`、`sandbox.terminal.*`）全在
 * /editor、/terminal 里。本层把**既有** RPC 面复用过来，不自建方法（core 的
 * gateway/methods.rs 属禁改面，模式专用执行面缺失已登记 D:/temp/lanes/t6/NEEDS-RPC.md）。
 *
 * 诚实契约（本仓库 §3 架构不变量口径）：
 * - 每个函数**不抛异常**，一律返回 `{ ok:false, code, error }`，调用方按 code 区分
 *   「方法不存在/未连接」与「这次失败了」，绝不把失败渲染成空结果或成功；
 * - 读不到就是读不到：空目录与请求失败是两个状态；
 * - 不伪造 cwd / 文件内容 / 终端输出，缺字段留空串，由 UI 显式标注未确认。
 *
 * 依赖注入：`call` 由调用方传入（组件侧 = `rpc.call`，测试侧 = fake），
 * 本模块不 import pinia / 网关客户端，因此在无网关环境（纯前端测试、SSR）里可静态审计。
 */

/** 最小化的 RPC 调用器形状，与 `useRpcStore().call` 兼容。 */
export type RpcCall = (
  method: string,
  params?: Record<string, unknown>,
) => Promise<Record<string, unknown>>

/** 统一信封：成功带数据，失败带 code + 人话 error。 */
export type BridgeResult<T> = { ok: true } & T | { ok: false; code: BridgeCode; error: string }

/**
 * 无数据载荷的成功信封。
 *
 * 不能用 `Record<string, never>`：它与 `{ ok: true }` 求交后要求 `ok` 自身也满足
 * 索引签名（`never`），任何成功返回都会判成类型错误。
 */
export type NoPayload = object

export type BridgeCode =
  /** 网关未连接 / 客户端未初始化（不是「没有数据」）。 */
  | 'NOT_CONNECTED'
  /** 该网关没有这个方法（旧内核、能力缺失）。 */
  | 'METHOD_UNAVAILABLE'
  /** 调用发出但失败（超时、后端报错、异常）。 */
  | 'CALL_FAILED'
  /** 后端明确拒绝（路径越界、参数非法）。 */
  | 'DENIED'
  /** 后端回了个看不懂的结构。 */
  | 'BAD_RESPONSE'

/** 把任意异常映射为诚实的 code + 文案（`Method not found` 是网关原文）。 */
export function describeRpcError(error: unknown): { code: BridgeCode; error: string } {
  const message = error instanceof Error ? error.message : String(error)
  if (/method not found/i.test(message)) {
    return { code: 'METHOD_UNAVAILABLE', error: `网关未提供该方法：${message}` }
  }
  if (/not connected|not initialized|disconnected/i.test(message)) {
    return { code: 'NOT_CONNECTED', error: `网关未连接：${message}` }
  }
  return { code: 'CALL_FAILED', error: message || '未知错误' }
}

/** 后端业务信封里的错误（`{ok:false, code, error}`）优先保留原 code。 */
function envelopeFailure(data: Record<string, unknown>, method: string): { code: BridgeCode; error: string } {
  const rawCode = typeof data.code === 'string' ? data.code : ''
  const rawError = typeof data.error === 'string' ? data.error : ''
  if (/not connected|not initialized/i.test(rawError)) return { code: 'NOT_CONNECTED', error: rawError }
  if (rawCode) return { code: 'DENIED', error: `${method} 被拒绝（${rawCode}）：${rawError || '无原因'}` }
  return { code: 'CALL_FAILED', error: rawError || `${method} 失败，未返回原因` }
}

function asRecord(value: unknown): Record<string, unknown> {
  return value && typeof value === 'object' ? (value as Record<string, unknown>) : {}
}

function asString(value: unknown): string {
  return typeof value === 'string' ? value : ''
}

/** `workspace.status`：真实工作区根 + 是否已绑定项目。 */
export interface WorkspaceStatusData {
  root: string
  bound: boolean
  guidance: string
}

export async function fetchWorkspaceStatus(
  call: RpcCall,
  params: Record<string, unknown> = {},
): Promise<BridgeResult<WorkspaceStatusData>> {
  try {
    const data = asRecord(await call('workspace.status', params))
    if (data.ok === false) {
      const failure = envelopeFailure(data, 'workspace.status')
      return { ok: false, ...failure }
    }
    return {
      ok: true,
      root: asString(data.root),
      bound: data.bound === true,
      guidance: asString(data.guidance),
    }
  } catch (error) {
    // 错误同时结构化返回给调用方渲染；这里留后台诊断痕迹，避免静默吞掉 RPC 异常。
    console.warn('[coding-workspace] RPC 调用失败，已返回结构化错误', error)
    return { ok: false, ...describeRpcError(error) }
  }
}

/** `workspaces.list`：真实项目工作区台账（替代硬编码演示项目）。 */
export interface WorkspaceProject {
  id: string
  name: string
  path: string
  lastOpenedAt: string
}

export async function fetchWorkspaceProjects(call: RpcCall): Promise<BridgeResult<{ projects: WorkspaceProject[] }>> {
  try {
    const data = asRecord(await call('workspaces.list'))
    if (data.ok === false) {
      const failure = envelopeFailure(data, 'workspaces.list')
      return { ok: false, ...failure }
    }
    const rows = Array.isArray(data.workspaces) ? data.workspaces : null
    if (!rows) return { ok: false, code: 'BAD_RESPONSE', error: 'workspaces.list 未返回 workspaces 数组' }
    const projects = rows
      .map((row): WorkspaceProject => {
        const item = asRecord(row)
        const path = asString(item.path)
        return {
          id: asString(item.id) || path,
          name: asString(item.name) || path.split(/[\\/]/).filter(Boolean).pop() || path,
          path,
          lastOpenedAt: asString(item.lastOpenedAt) || asString(item.last_opened_at),
        }
      })
      .filter((project) => project.path !== '')
    return { ok: true, projects }
  } catch (error) {
    // 错误同时结构化返回给调用方渲染；这里留后台诊断痕迹，避免静默吞掉 RPC 异常。
    console.warn('[coding-workspace] RPC 调用失败，已返回结构化错误', error)
    return { ok: false, ...describeRpcError(error) }
  }
}

/** `sandbox.path.list`：目录条目（`kind` 归一为 file | directory）。 */
export interface TreeEntry {
  name: string
  path: string
  kind: 'file' | 'directory'
}

export async function fetchDirectory(
  call: RpcCall,
  params: { path?: string; basePath?: string },
): Promise<BridgeResult<{ entries: TreeEntry[] }>> {
  try {
    const payload: Record<string, unknown> = {}
    if (params.path) payload.path = params.path
    if (params.basePath) payload.basePath = params.basePath
    const data = asRecord(await call('sandbox.path.list', payload))
    if (data.ok === false) {
      const failure = envelopeFailure(data, 'sandbox.path.list')
      return { ok: false, ...failure }
    }
    const rows = Array.isArray(data.entries) ? data.entries : null
    if (!rows) return { ok: false, code: 'BAD_RESPONSE', error: 'sandbox.path.list 未返回 entries 数组' }
    const entries = rows
      .map((row): TreeEntry | null => {
        const item = asRecord(row)
        if (item.hidden === true) return null
        const name = asString(item.name)
        const path = asString(item.path)
        if (!name && !path) return null
        return {
          name: name || path.split(/[\\/]/).filter(Boolean).pop() || path,
          path: path || name,
          kind: item.kind === 'file' ? 'file' : 'directory',
        }
      })
      .filter((entry): entry is TreeEntry => entry !== null)
    return { ok: true, entries }
  } catch (error) {
    // 错误同时结构化返回给调用方渲染；这里留后台诊断痕迹，避免静默吞掉 RPC 异常。
    console.warn('[coding-workspace] RPC 调用失败，已返回结构化错误', error)
    return { ok: false, ...describeRpcError(error) }
  }
}

/** `workspace.file.read`：真实文件内容（截断与否如实带出）。 */
export async function readFile(
  call: RpcCall,
  params: { path: string; projectPath?: string },
): Promise<BridgeResult<{ content: string; truncated: boolean }>> {
  try {
    const payload: Record<string, unknown> = { path: params.path }
    if (params.projectPath) payload.projectPath = params.projectPath
    const data = asRecord(await call('workspace.file.read', payload))
    if (data.ok === false) {
      const failure = envelopeFailure(data, 'workspace.file.read')
      return { ok: false, ...failure }
    }
    const content = typeof data.content === 'string' ? data.content : null
    if (content === null) {
      return { ok: false, code: 'BAD_RESPONSE', error: 'workspace.file.read 未返回 content' }
    }
    return { ok: true, content, truncated: data.truncated === true }
  } catch (error) {
    // 错误同时结构化返回给调用方渲染；这里留后台诊断痕迹，避免静默吞掉 RPC 异常。
    console.warn('[coding-workspace] RPC 调用失败，已返回结构化错误', error)
    return { ok: false, ...describeRpcError(error) }
  }
}

/** `workspace.file.write`：真实落盘（成功必须回 ok:true）。 */
export async function writeFile(
  call: RpcCall,
  params: { path: string; content: string; projectPath?: string },
): Promise<BridgeResult<{ path: string }>> {
  try {
    const payload: Record<string, unknown> = { path: params.path, content: params.content }
    if (params.projectPath) payload.projectPath = params.projectPath
    const data = asRecord(await call('workspace.file.write', payload))
    if (data.ok === false) {
      const failure = envelopeFailure(data, 'workspace.file.write')
      return { ok: false, ...failure }
    }
    return { ok: true, path: asString(data.path) || params.path }
  } catch (error) {
    // 错误同时结构化返回给调用方渲染；这里留后台诊断痕迹，避免静默吞掉 RPC 异常。
    console.warn('[coding-workspace] RPC 调用失败，已返回结构化错误', error)
    return { ok: false, ...describeRpcError(error) }
  }
}

/* ── 执行通道：常驻 PTY（sandbox.terminal.*，与 /terminal 同一面）─────
 *
 * 为什么用它而不是新增 code.run：core 里 `code_exec_tool` 只在 agent 工具面，
 * 没有模式级 RPC；`sandbox.terminal.spawn/input/read/kill` 是已注册且有真实
 * 跨平台实现（行模式 + Windows ConPTY，见 core/src/domain/capabilities.rs
 * tool.terminal=Real）的通道。模式专用执行 RPC 的缺口登记在 NEEDS-RPC.md。 */

export interface ShellSession {
  terminalId: string
  cwd: string
  shellLabel: string
  cursor: number
  running: boolean
  warning: string
}

export async function spawnShell(
  call: RpcCall,
  params: { cwd?: string; root?: string } = {},
): Promise<BridgeResult<ShellSession>> {
  try {
    const payload: Record<string, unknown> = {}
    if (params.cwd) payload.cwd = params.cwd
    if (params.root) payload.root = params.root
    const data = asRecord(await call('sandbox.terminal.spawn', Object.keys(payload).length ? payload : undefined))
    if (data.ok !== true) {
      const failure = envelopeFailure(data, 'sandbox.terminal.spawn')
      return { ok: false, ...failure }
    }
    const terminal = asRecord(data.terminal)
    const terminalId = asString(terminal.id)
    if (!terminalId) {
      return { ok: false, code: 'BAD_RESPONSE', error: 'sandbox.terminal.spawn 成功但未返回 terminal.id' }
    }
    return {
      ok: true,
      terminalId,
      cwd: asString(terminal.cwd),
      shellLabel: asString(terminal.shellLabel),
      cursor: typeof terminal.cursor === 'number' ? terminal.cursor : 0,
      running: terminal.running !== false,
      warning: asString(data.warning),
    }
  } catch (error) {
    // 错误同时结构化返回给调用方渲染；这里留后台诊断痕迹，避免静默吞掉 RPC 异常。
    console.warn('[coding-workspace] RPC 调用失败，已返回结构化错误', error)
    return { ok: false, ...describeRpcError(error) }
  }
}

/** 向 PTY 写一整行（自动补 `\n`，空行拒绝——避免往真终端里打空回车）。 */
export async function sendShellLine(
  call: RpcCall,
  params: { terminalId: string; line: string },
): Promise<BridgeResult<NoPayload>> {
  const line = params.line.replace(/\r?\n$/, '')
  if (!params.terminalId) {
    return { ok: false, code: 'DENIED', error: '没有终端会话，命令未发送' }
  }
  if (!line.trim()) {
    return { ok: false, code: 'DENIED', error: '命令为空，未向终端发送任何内容' }
  }
  try {
    const data = asRecord(await call('sandbox.terminal.input', { terminalId: params.terminalId, data: `${line}\n` }))
    if (data.ok !== true) {
      const failure = envelopeFailure(data, 'sandbox.terminal.input')
      return { ok: false, ...failure }
    }
    return { ok: true }
  } catch (error) {
    // 错误同时结构化返回给调用方渲染；这里留后台诊断痕迹，避免静默吞掉 RPC 异常。
    console.warn('[coding-workspace] RPC 调用失败，已返回结构化错误', error)
    return { ok: false, ...describeRpcError(error) }
  }
}

export interface ShellOutput {
  output: string
  cursor: number
  running: boolean
  /** 后端明说的丢弃字节数（>0 = 输出不完整，不能当成全量）。 */
  lost: number
}

export async function readShell(
  call: RpcCall,
  params: { terminalId: string; cursor: number },
): Promise<BridgeResult<ShellOutput>> {
  try {
    const data = asRecord(await call('sandbox.terminal.read', { terminalId: params.terminalId, cursor: params.cursor }))
    if (data.ok !== true) {
      const failure = envelopeFailure(data, 'sandbox.terminal.read')
      return { ok: false, ...failure }
    }
    return {
      ok: true,
      output: asString(data.output),
      cursor: typeof data.cursor === 'number' ? data.cursor : params.cursor,
      running: data.running === true,
      lost: typeof data.lost === 'number' ? data.lost : 0,
    }
  } catch (error) {
    // 错误同时结构化返回给调用方渲染；这里留后台诊断痕迹，避免静默吞掉 RPC 异常。
    console.warn('[coding-workspace] RPC 调用失败，已返回结构化错误', error)
    return { ok: false, ...describeRpcError(error) }
  }
}

export async function killShell(
  call: RpcCall,
  params: { terminalId: string },
): Promise<BridgeResult<NoPayload>> {
  try {
    const data = asRecord(await call('sandbox.terminal.kill', { terminalId: params.terminalId }))
    if (data.ok !== true) {
      const failure = envelopeFailure(data, 'sandbox.terminal.kill')
      return { ok: false, ...failure }
    }
    return { ok: true }
  } catch (error) {
    // 错误同时结构化返回给调用方渲染；这里留后台诊断痕迹，避免静默吞掉 RPC 异常。
    console.warn('[coding-workspace] RPC 调用失败，已返回结构化错误', error)
    return { ok: false, ...describeRpcError(error) }
  }
}

/* ── 目录条目 → 组件 FileNode 形状（平铺按路径深度缩进即可）────────── */

export interface BridgeFileNode {
  name: string
  path: string
  kind: 'file' | 'dir'
  children?: BridgeFileNode[]
}

/**
 * 把 `sandbox.path.list` 的**单层**条目转成一层节点。
 *
 * 刻意不做递归：递归列目录会对每个子目录再发一次 RPC，一个 node_modules
 * 就能把网关打满。展开由用户点击驱动（loadMore / enterDir）。
 */
export function entriesToNodes(entries: TreeEntry[]): BridgeFileNode[] {
  return entries
    .map((entry) => ({
      name: entry.name,
      path: entry.path,
      kind: entry.kind === 'directory' ? ('dir' as const) : ('file' as const),
      ...(entry.kind === 'directory' ? { children: [] as BridgeFileNode[] } : {}),
    }))
    .sort((a, b) => {
      if (a.kind !== b.kind) return a.kind === 'dir' ? -1 : 1
      return a.name.localeCompare(b.name)
    })
}

/** 条目里是否还有未展开的目录（用于「展开以加载更多」这类诚实提示）。 */
export function hasUnexploredDir(nodes: BridgeFileNode[]): boolean {
  return nodes.some((node) => node.kind === 'dir' && node.children !== undefined && node.children.length === 0)
}
