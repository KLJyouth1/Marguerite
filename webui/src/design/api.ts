/**
 * 设计稿画布 REST 客户端（同源，走工作台网关的 `/api/design/*` 侧车路由）。
 *
 * 复用 `@/studio/api` 的 `request`：同一套 `credentials: same-origin` +
 * `Authorization: Bearer <wsToken>`，错误对象带 status 与 body（暂停/终止的 409/410
 * 需要靠 status 区分"被拒"与"参数错"）。
 */
import { request } from '@/studio/api'

import type {
  ActorRecord,
  CursorAnchor,
  DesignOp,
  DocMeta,
  PendingOp,
  PresenceRecord,
  VersionRecord,
} from './types'

export interface DocSummary {
  id: string
  title: string
  rev: number
  updatedAt: string
  actors: number
}

export interface OpsResponse {
  ok: boolean
  ops: DesignOp[]
  since: number
  next: number
  rev: number
  serverTime: number
}

export interface PresenceSnapshot {
  ok: boolean
  serverTime: number
  presence: PresenceRecord[]
  actors: ActorRecord[]
  rev: number
}

export interface PresencePayload {
  actor: string
  label?: string
  kind?: 'human' | 'agent'
  level?: number
  color?: string
  cursor?: { x: number; y: number } | null
  /** 光标相对图层的偏移；服务端只做透传与校验，不参与合并。 */
  anchor?: CursorAnchor | null
  selection?: string[]
  editing?: { lid: string; path: string } | null
  tool?: string
  sentAt?: number
}

export const designApi = {
  listDocs: () => request<{ ok: boolean; docs: DocSummary[] }>('/api/design/docs'),

  createDoc: (title: string) =>
    request<{ ok: boolean; doc: DocMeta }>('/api/design/docs', {
      method: 'POST',
      body: JSON.stringify({ title }),
    }),

  getDoc: (docId: string) =>
    request<{ ok: boolean; doc: DocMeta; ops: DesignOp[] }>(
      `/api/design/docs/${encodeURIComponent(docId)}`,
    ),

  appendOps: (docId: string, actor: string, ops: PendingOp[] | DesignOp[]) =>
    request<{ ok: boolean; accepted: DesignOp[]; rev: number }>(
      `/api/design/docs/${encodeURIComponent(docId)}/ops`,
      { method: 'POST', body: JSON.stringify({ actor, ops }) },
    ),

  /** 长轮询：`wait` 秒内没有新 op 就返回空数组。 */
  pollOps: (docId: string, since: number, wait: number, signal?: AbortSignal) =>
    request<OpsResponse>(
      `/api/design/docs/${encodeURIComponent(docId)}/ops?since=${since}&wait=${wait}`,
      { signal },
    ),

  join: (docId: string, actor: Partial<ActorRecord> & { id: string }) =>
    request<{ ok: boolean; actor: ActorRecord }>(
      `/api/design/docs/${encodeURIComponent(docId)}/join`,
      { method: 'POST', body: JSON.stringify(actor) },
    ),

  sendPresence: (docId: string, payload: PresencePayload) =>
    request<{ ok: boolean; presence: PresenceRecord; serverTime: number }>(
      `/api/design/docs/${encodeURIComponent(docId)}/presence`,
      { method: 'POST', body: JSON.stringify(payload) },
    ),

  getPresence: (docId: string) =>
    request<PresenceSnapshot>(`/api/design/docs/${encodeURIComponent(docId)}/presence`),

  lifecycle: (docId: string, actorId: string, action: 'pause' | 'resume' | 'takeover' | 'terminate', by: string) =>
    request<{ ok: boolean; actor: ActorRecord }>(
      `/api/design/docs/${encodeURIComponent(docId)}/agents/${encodeURIComponent(actorId)}/lifecycle`,
      { method: 'POST', body: JSON.stringify({ action, by }) },
    ),

  /** 智能体入口：语义命令 → CRDT op（服务端翻译，客户端不需要模拟智能体）。 */
  agentCommand: (docId: string, actor: string, payload: Record<string, unknown>) =>
    request<{ ok: boolean; accepted: DesignOp[]; rev: number; presence: PresenceRecord }>(
      `/api/design/docs/${encodeURIComponent(docId)}/agent`,
      { method: 'POST', body: JSON.stringify({ actor, ...payload }) },
    ),

  listVersions: (docId: string) =>
    request<{ ok: boolean; versions: VersionRecord[] }>(
      `/api/design/docs/${encodeURIComponent(docId)}/versions`,
    ),

  createVersion: (docId: string, label: string, author: string) =>
    request<{ ok: boolean; version: VersionRecord }>(
      `/api/design/docs/${encodeURIComponent(docId)}/versions`,
      { method: 'POST', body: JSON.stringify({ label, author }) },
    ),

  exportTokens: (docId: string) =>
    request<{
      ok: boolean
      docId: string
      rev: number
      generatedAt: string
      tokens: Record<string, Record<string, unknown>>
    }>(`/api/design/docs/${encodeURIComponent(docId)}/export/tokens.json`),
}
