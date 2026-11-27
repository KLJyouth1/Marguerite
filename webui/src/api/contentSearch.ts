/**
 * 统一内容检索 REST 客户端（`/api/search/*`）。
 *
 * 五类内容（提示词案例、插件、工程代码、媒体、画布节点）共用同一份索引；
 * `/artifacts`、`/studio`、画布三个入口调的都是这里，不存在"各搜各的"。
 */
import { request } from '@/studio/api'

export type ContentType = 'skill' | 'plugin' | 'code' | 'media' | 'canvas'

export const CONTENT_TYPES: ContentType[] = ['skill', 'plugin', 'code', 'media', 'canvas']

export interface ContentHit {
  id: string
  type: ContentType
  project: string
  title: string
  path: string
  score: number
  matchedFields: string[]
  snippet: string
  meta: Record<string, unknown>
  updatedAt: number
}

export interface ContentSearchResult {
  ok: boolean
  query: string
  total: number
  limit: number
  offset: number
  items: ContentHit[]
  tookMs: number
  backend: string
}

export interface ContentSearchStats {
  ok: boolean
  docs: number
  byType: Record<string, number>
  byProject: Record<string, number>
  indexBytes: number
  dbPath: string
  fts: boolean
  backend: string
  lastBuild: { elapsedMs?: number; builtAt?: string; docs?: number }
}

export interface ContentReindexResult {
  ok: boolean
  docs: number
  added: number
  updated: number
  removed: number
  skipped: number
  elapsedMs: number
  full: boolean
}

export interface SearchParams {
  q: string
  types?: ContentType[]
  project?: string
  since?: number
  until?: number
  limit?: number
  offset?: number
}

export function searchContent(params: SearchParams): Promise<ContentSearchResult> {
  const query = new URLSearchParams()
  query.set('q', params.q)
  if (params.types?.length) query.set('types', params.types.join(','))
  if (params.project) query.set('project', params.project)
  if (typeof params.since === 'number') query.set('since', String(params.since))
  if (typeof params.until === 'number') query.set('until', String(params.until))
  if (params.limit) query.set('limit', String(params.limit))
  if (params.offset) query.set('offset', String(params.offset))
  return request<ContentSearchResult>(`/api/search?${query.toString()}`)
}

export function contentSearchStats(): Promise<ContentSearchStats> {
  return request<ContentSearchStats>('/api/search/stats')
}

export function reindexContent(full = false): Promise<ContentReindexResult> {
  return request<ContentReindexResult>('/api/search/reindex', {
    method: 'POST',
    body: JSON.stringify({ full }),
  })
}
