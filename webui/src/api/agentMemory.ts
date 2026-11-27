/**
 * Agent 记忆子系统 REST 客户端（`/api/memory/*`）。
 *
 * 与内容检索（`/api/search/*`）是两套不同的东西：
 * - `/api/search` 索引的是"内容"（案例、插件、代码、素材、画布节点）；
 * - `/api/memory` 存的是"Agent 的判断与任务态"（带来源、版本、过期与上下文预算）。
 *
 * 读写都带来源：写入缺 `source.kind` + `source.ref` 时后端 400，这里不替它兜底。
 */
import { request } from '@/studio/api'

/** 列表查询默认页大小（调用方未传 limit 时）。 */
const MEMORY_LIST_LIMIT = 40
/** 搜索查询默认条数上限（调用方未传 limit 时）。 */
const MEMORY_SEARCH_LIMIT = 20

export type MemoryKind = 'decision' | 'fact' | 'task' | 'project' | 'ephemeral'

/** 展示顺序按重要度排（决策 > 事实 > 任务 > 项目 > 临时），与后端上下文权重一致。 */
export const MEMORY_KINDS: MemoryKind[] = ['decision', 'fact', 'task', 'project', 'ephemeral']

export type MemoryStatus = 'active' | 'expired' | 'superseded' | 'archived'

export interface MemoryProvenance {
  sourceKind: string
  sourceRef: string
  session: string
  turn: string
  createdBy: string
  updatedBy: string
}

export interface MemoryRevision {
  version: number
  title: string
  body: string
  actor: string
  reason: string
  changedAt: number
  sourceRef: string
}

export interface MemoryItem {
  id: string
  kind: MemoryKind
  scope: string
  project: string
  taskId: string
  title: string
  body: string
  contentHash: string
  version: number
  status: string
  supersedes: string | null
  confidence: number
  pinned: boolean
  ttlSeconds: number | null
  /** Unix 秒；`null` 表示永不过期（`project` 类默认如此）。 */
  expiresAt: number | null
  createdAt: number
  updatedAt: number
  tags: string[]
  provenance: MemoryProvenance
  /** 仅 `/search` 返回。 */
  score?: number
  /** 仅 `/items/{id}` 返回。 */
  history?: MemoryRevision[]
}

export interface MemoryListResult {
  ok: boolean
  total: number
  items: MemoryItem[]
}

export interface MemorySearchResult {
  ok: boolean
  query: string
  total: number
  items: MemoryItem[]
}

export interface MemoryStats {
  ok: boolean
  counts: Record<string, number>
  total: number
  tasks: number
  graphs: number
  cache: { entries: number; hits: number; lookups: number; hitRate: number }
  dbBytes: number
  dbPath: string
  generation: string
}

export interface MemoryContextItem {
  id: string
  title: string
  kind: MemoryKind
  sourceRef: string
}

export interface TaskContext {
  ok: boolean
  taskId: string
  text: string
  chars: number
  cacheHit: boolean
  items: MemoryContextItem[]
  truncated: boolean
  cacheKey: string
}

export interface SweepResult {
  ok: boolean
  expired: number
  at: number
}

export interface ListParams {
  kinds?: MemoryKind[]
  project?: string
  taskId?: string
  /** 额外纳入的状态（默认只有 `active`）：`expired`/`superseded`。 */
  include?: MemoryStatus[]
  limit?: number
  offset?: number
}

export interface SearchParams {
  q: string
  kinds?: MemoryKind[]
  project?: string
  includeExpired?: boolean
  limit?: number
}

function withParams(path: string, params: Record<string, string | number | undefined>): string {
  const query = new URLSearchParams()
  for (const [key, value] of Object.entries(params)) {
    if (value === undefined || value === '') continue
    query.set(key, String(value))
  }
  const encoded = query.toString()
  return encoded ? `${path}?${encoded}` : path
}

export function listMemory(params: ListParams = {}): Promise<MemoryListResult> {
  return request<MemoryListResult>(
    withParams('/api/memory/items', {
      kinds: params.kinds?.length ? params.kinds.join(',') : undefined,
      project: params.project,
      taskId: params.taskId,
      include: params.include?.length ? params.include.join(',') : undefined,
      limit: params.limit ?? MEMORY_LIST_LIMIT,
      offset: params.offset ?? 0,
    }),
  )
}

export function searchMemory(params: SearchParams): Promise<MemorySearchResult> {
  return request<MemorySearchResult>(
    withParams('/api/memory/search', {
      q: params.q,
      kinds: params.kinds?.length ? params.kinds.join(',') : undefined,
      project: params.project,
      includeExpired: params.includeExpired ? '1' : undefined,
      limit: params.limit ?? MEMORY_SEARCH_LIMIT,
    }),
  )
}

export function getMemory(itemId: string): Promise<{ ok: boolean; item: MemoryItem }> {
  return request<{ ok: boolean; item: MemoryItem }>(`/api/memory/items/${encodeURIComponent(itemId)}`)
}

export function memoryStats(): Promise<MemoryStats> {
  return request<MemoryStats>('/api/memory/stats')
}

export function memoryContext(params: {
  taskId: string
  budgetChars?: number
  project?: string
}): Promise<TaskContext> {
  return request<TaskContext>(
    withParams('/api/memory/context', {
      taskId: params.taskId,
      budgetChars: params.budgetChars,
      project: params.project,
    }),
  )
}

export function sweepMemory(): Promise<SweepResult> {
  return request<SweepResult>('/api/memory/sweep', { method: 'POST', body: '{}' })
}
