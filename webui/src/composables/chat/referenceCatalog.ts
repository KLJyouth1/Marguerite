import type { Attachment } from '@/types/chat'
import type { ContextRefItem } from './contextRefs'

export type ReferenceCategory = 'all' | 'skill' | 'mcp' | 'plugin' | 'artifact' | 'attachment'

export interface ReferenceCandidate {
  kind: string
  id: string
  label: string
  description?: string
  ref?: ContextRefItem
  attachmentId?: number
}

export interface ReferenceRpc {
  call: <T = unknown>(method: string, params?: Record<string, unknown>) => Promise<T>
  isConnected: boolean
  waitForConnection: (timeout?: number) => Promise<unknown>
}

export interface ReferenceFetchContext {
  workspaceId?: string
  sessionKey?: string
  query?: string
  attachments?: Attachment[]
}

type Row = Record<string, unknown>
const str = (row: Row, key: string): string => typeof row[key] === 'string' ? row[key] as string : ''
const rows = <T = Row>(value: unknown): T[] => Array.isArray(value) ? value as T[] : []
const ARTIFACT_LIST_LIMIT = 50
const CONTEXT_CATALOG_LIMIT = 12
const REFERENCE_PROBE_LIMIT = 30

function candidate(kind: string, id: string, label: string, description = ''): ReferenceCandidate {
  return {
    kind,
    id,
    label,
    description,
    ref: { kind, id, label, description },
  }
}

async function call<T>(rpc: ReferenceRpc, method: string, params: Record<string, unknown> = {}): Promise<T> {
  if (!rpc.isConnected) await rpc.waitForConnection(8_000)
  return rpc.call<T>(method, params)
}

/** 从真实目录构造输入框候选；空目录与加载失败分开呈现。 */
export async function fetchReferenceCandidates(
  rpc: ReferenceRpc,
  category: ReferenceCategory,
  context: ReferenceFetchContext,
): Promise<{ candidates: ReferenceCandidate[]; errors: string[] }> {
  const all = category === 'all'
  const jobs: Array<Promise<void>> = []
  const candidates: ReferenceCandidate[] = []
  const errors: string[] = []
  const capture = (label: string, job: Promise<void>) => {
    jobs.push(job.catch(error => { errors.push(`${label}: ${error instanceof Error ? error.message : String(error)}`) }))
  }

  if (all || category === 'skill') {
    capture('技能目录加载失败', call<Row>(rpc, 'skills.list').then(res => {
      for (const skill of rows<Row>(res.skills)) {
        const id = str(skill, 'name')
        if (id) candidates.push(candidate('skill', id, id, str(skill, 'description_zh') || str(skill, 'description')))
      }
    }))
  }
  if (all || category === 'mcp') {
    capture('MCP 目录加载失败', call<Row>(rpc, 'mcp.servers.list').then(res => {
      for (const server of rows<Row>(res.servers)) {
        const id = str(server, 'name')
        if (!id) continue
        const endpoint = str(server, 'url') || str(server, 'command')
        // 引用不会热启用 MCP：停用服务本轮确实拿不到工具，文案不能承诺做不到的事。
        const disabled = server.enabled === false ? '已停用 · 本轮不可用' : ''
        candidates.push(candidate('mcp', id, id, [endpoint, disabled].filter(Boolean).join(' · ')))
      }
    }))
  }
  if (all || category === 'plugin') {
    capture('插件目录加载失败', call<Row>(rpc, 'plugins.coverage').then(res => {
      for (const plugin of rows<Row>(res.plugins)) {
        const id = str(plugin, 'id')
        const skills = rows<string>(plugin.skills).filter(Boolean)
        if (!id || plugin.effectiveEnabled !== true || !skills.length) continue
        candidates.push(candidate('plugin', id, id, str(plugin, 'description') || `展开 ${skills.length} 个声明技能`))
      }
    }))
  }
  if (all || category === 'artifact') {
    capture('产物目录加载失败', call<Row>(rpc, 'artifacts.list', { allSessions: true, limit: ARTIFACT_LIST_LIMIT }).then(res => {
      for (const artifact of rows<Row>(res.artifacts)) {
        const id = str(artifact, 'id')
        if (!id || artifact.present === false) continue
        const item = candidate('artifact', id, str(artifact, 'name') || id, str(artifact, 'path'))
        item.ref = { ...item.ref!, path: str(artifact, 'path') }
        candidates.push(item)
      }
    }))
  }
  if (all || category === 'attachment') {
    for (const attachment of context.attachments || []) {
      if (!['inline', 'staged'].includes(attachment.kind)) continue
      candidates.push({
        kind: 'attachment',
        id: String(attachment.local_id),
        label: attachment.name,
        description: attachment.mime,
        attachmentId: attachment.local_id,
      })
    }
  }
  if (all) {
    capture('上下文目录加载失败', call<Row>(rpc, 'context.references', {
      q: context.query?.trim() || '',
      workspaceId: context.workspaceId,
      sessionKey: context.sessionKey,
      limit: CONTEXT_CATALOG_LIMIT,
    }).then(res => {
      for (const group of rows<Row>(res.groups)) {
        const groupKind = str(group, 'id')
        for (const item of rows<Row>(group.items)) {
          const kind = str(item, 'kind') || groupKind
          const id = str(item, 'id')
          if (!id) continue
          const ref = candidate(kind, id, str(item, 'label') || id, str(item, 'subtitle'))
          ref.ref = { ...ref.ref!, path: str(item, 'path') || undefined }
          candidates.push(ref)
        }
      }
    }))
    capture('专家目录加载失败', call<Row>(rpc, 'experts.list').then(res => {
      for (const expert of rows<Row>(res.experts)) {
        const id = str(expert, 'id')
        if (id) candidates.push({ kind: 'expert', id, label: str(expert, 'label') || id, description: str(expert, 'lineage') })
      }
    }))
    capture('智能体目录加载失败', call<Row>(rpc, 'agents.list').then(res => {
      for (const agent of rows<Row>(res.agents)) {
        const id = str(agent, 'id')
        if (id) candidates.push({ kind: 'agent', id, label: str(agent, 'name') || id })
      }
    }))
  }
  await Promise.all(jobs)
  return { candidates, errors }
}

function unavailable(ref: ContextRefItem, reason: string, code?: string): ContextRefItem {
  return { ...ref, unavailable: true, unavailableReason: reason, unavailableCode: code }
}

function available(ref: ContextRefItem): ContextRefItem {
  return { ...ref, unavailable: false, unavailableReason: undefined, unavailableCode: undefined }
}

/**
 * 引用失效原因码 → i18n 键；映射不了（后端只回 reason/id、或后端错误串）返回 null。
 * 调用方据此改说通用句：原始字符串只留在 title/诊断里，绝不拼进用户句子里。
 */
export function unavailableReferenceReasonKey(code?: string): string | null {
  switch (code) {
    case 'artifact_missing':
      return 'chat.references.unavailableCodes.artifactMissing'
    case 'mcp_missing':
      return 'chat.references.unavailableCodes.mcpMissing'
    case 'plugin_missing':
      return 'chat.references.unavailableCodes.pluginMissing'
    case 'session_missing':
      return 'chat.references.unavailableCodes.sessionMissing'
    case 'reference_missing':
      return 'chat.references.unavailableCodes.referenceMissing'
    default:
      return null
  }
}

/** 恢复后按稳定 id 重新核验；请求失败时保留原状态，绝不把断网误判为删除。 */
export async function validateReferencesWithRpc(
  rpc: ReferenceRpc,
  refs: ContextRefItem[],
  context: Pick<ReferenceFetchContext, 'workspaceId' | 'sessionKey'> = {},
): Promise<ContextRefItem[]> {
  let mcpServers: Promise<Row[]> | null = null
  let plugins: Promise<Row[]> | null = null
  if (refs.some(ref => ref.kind === 'mcp')) {
    mcpServers = call<Row>(rpc, 'mcp.servers.list').then(res => rows<Row>(res.servers))
  }
  if (refs.some(ref => ref.kind === 'plugin')) {
    plugins = call<Row>(rpc, 'plugins.coverage').then(res => rows<Row>(res.plugins))
  }

  return Promise.all(refs.map(async ref => {
    try {
      if (ref.kind === 'skill') {
        const res = await call<Row>(rpc, 'skills.get', { name: ref.id })
        return res.error ? unavailable(ref, str(res, 'error')) : available(ref)
      }
      if (ref.kind === 'artifact') {
        const res = await call<Row>(rpc, 'artifacts.get', { id: ref.id })
        if (res.error) return unavailable(ref, str(res, 'error'))
        return res.present === false ? unavailable(ref, '产物文件已不在磁盘上', 'artifact_missing') : available(ref)
      }
      if (ref.kind === 'mcp') {
        const found = (await mcpServers!)?.some(row => str(row, 'name') === ref.id)
        return found ? available(ref) : unavailable(ref, 'MCP 服务不存在或已移除', 'mcp_missing')
      }
      if (ref.kind === 'plugin') {
        const found = (await plugins!)?.some(row => str(row, 'id') === ref.id && row.effectiveEnabled === true)
        return found ? available(ref) : unavailable(ref, '插件不存在、已停用或已移除', 'plugin_missing')
      }
      if (ref.kind === 'session') {
        const res = await call<Row>(rpc, 'sessions.preview', { keys: [ref.id] })
        const found = rows<Row>(res.previews).some(preview => str(preview, 'key') === ref.id)
        return found ? available(ref) : unavailable(ref, '历史会话不存在或已移除', 'session_missing')
      }
      if (['file', 'folder', 'rule'].includes(ref.kind)) {
        const res = await call<Row>(rpc, 'context.references', {
          q: ref.id,
          workspaceId: context.workspaceId,
          sessionKey: context.sessionKey,
          limit: REFERENCE_PROBE_LIMIT,
        })
        const found = rows<Row>(res.groups).some(group => rows<Row>(group.items).some(item => {
          const kind = str(item, 'kind') || str(group, 'id')
          return kind === ref.kind && str(item, 'id') === ref.id
        }))
        return found ? available(ref) : unavailable(ref, '引用对象不存在或已移除', 'reference_missing')
      }
      return ref
    } catch (error) {
      // 探测失败不改变引用本身（宁可不标注，也不误判为失效），但要留下探测失败原因。
      console.warn('[reference-catalog] 引用可用性探测失败，保留原引用', ref.kind, ref.id, error)
      return ref
    }
  }))
}
