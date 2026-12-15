/**
 * 制片台 REST 客户端（同源，走工作台网关的 `/api/*` 侧车兜底代理）。
 *
 * 与工作台其它 REST 调用同口径：`credentials: 'same-origin'` +
 * `Authorization: Bearer <wsToken>`。令牌只从 sessionStorage 读，不回显。
 */
import type { Asset, GenerationJob, RenderResponse, StudioProject, VideoCapabilities } from './model'
import type {
  BudgetResponse,
  MetricsResponse,
  WorkflowRunRequest,
  WorkflowRunResponse,
} from './operations'

/** Task11 后端额外返回的同源播放地址；鉴权 query 仍由 assetUrl 统一生成。 */
export type StudioRenderProcess = {
  tool: 'ffmpeg' | 'ffprobe'
  returnCode: number | null
  timedOut: boolean
  timeoutSec: number
}

export type StudioRenderJob = RenderResponse['renderJob'] & {
  idempotencyKey?: string | null
  sequenceSnapshot?: StudioProject['sequence']
  artifactStatus?: 'missing' | 'invalid'
  artifactInvalidReason?: string
  lastFfmpeg?: StudioRenderProcess | null
  attemptHistory?: Array<{
    attempt: number
    status: string
    errorCode?: string
    errorMessage?: string
    ffmpeg?: StudioRenderProcess
    finishedAt?: string
  }>
}

export type StudioRenderResponse = Omit<RenderResponse, 'renderJob' | 'job' | 'asset'> & {
  playbackUrl: string | null
  renderJob: StudioRenderJob
  job: StudioRenderJob
  asset: (Asset & {
    invalidReason?: string
    invalidatedAt?: string
  }) | null
}

const TOKEN_KEY = 'marguerite.wsToken'

export function authHeaders(): Record<string, string> {
  let token = ''
  try {
    token = sessionStorage.getItem(TOKEN_KEY) || ''
  } catch {
    console.warn('[F10] swallowed error at webui/src/studio/api.ts:15')
    token = ''
  }
  return token ? { Authorization: `Bearer ${token}` } : {}
}

/**
 * 失败归因：501 不等于「侧车未运行」。
 *
 * 现场（2026-11-23）实测三种都会表现为「制片台打不开」：
 * - 纯 Rust 托管：`/api/{*path}` 落到 `api_unimplemented` → 501 `{error:"not_implemented"}`
 * - 侧车在线但网关没拿到共享 token / 会话失效 → 401
 * - 侧车在线但连接被拒/超时 → 502/503/504
 * 文案如果一律写成「侧车未运行」，排障会往完全错误的方向走。
 */
export type StudioApiFailure =
  | 'endpoint_unsupported'
  | 'unauthorized'
  | 'sidecar_unreachable'
  | 'gateway_unreachable'
  | 'business'
  | 'http'

export class StudioApiError extends Error {
  status: number
  body: unknown
  /** 机器可读归因，UI 用它决定文案与下一步动作。 */
  code: StudioApiFailure
  /** 409 REVISION_CONFLICT 时服务端当前 revision（若响应提供）。 */
  currentRevision: number | null
  /** 出错的 REST 路径，便于用户/日志定位是哪个端点。 */
  endpoint: string
  /** 后端机器可读错误码，例如 RETRY_BUDGET_EXCEEDED。 */
  backendCode: string
  /** 409 预算拒绝时后端返回的同一份 evaluate_retry 快照。 */
  budgetGate: Record<string, unknown> | null

  constructor(
    message: string,
    status: number,
    body: unknown,
    code: StudioApiFailure = 'http',
    endpoint = '',
  ) {
    super(message)
    this.name = 'StudioApiError'
    this.status = status
    this.body = body
    this.code = code
    this.endpoint = endpoint
    const revision = body && typeof body === 'object'
      ? (body as { currentRevision?: unknown }).currentRevision
      : undefined
    this.currentRevision = typeof revision === 'number' && Number.isFinite(revision)
      ? revision
      : null
    const payload = body && typeof body === 'object' ? body as Record<string, unknown> : {}
    this.backendCode = typeof payload.error === 'string' ? payload.error : ''
    this.budgetGate = payload.budget && typeof payload.budget === 'object' && !Array.isArray(payload.budget)
      ? payload.budget as Record<string, unknown>
      : null
  }
}

function classifyFailure(status: number): StudioApiFailure {
  if (status === 501) return 'endpoint_unsupported'
  if (status === 401 || status === 403) return 'unauthorized'
  if (status === 502 || status === 503 || status === 504) return 'sidecar_unreachable'
  if (status === 0) return 'gateway_unreachable'
  return 'http'
}

/**
 * 侧车冷启动期间，REST 会先回 501（纯 Rust 通配兜底）或 502/503/504。
 * 这些不是「功能不存在」，而是「还没起来」——调用方应退避重试，而不是把
 * 错误永久钉在页面上。401 不在此列：令牌问题重试多少次都一样。
 */
export function isRetryableStudioError(error: unknown): boolean {
  if (!(error instanceof StudioApiError)) return false
  return (
    error.code === 'endpoint_unsupported' ||
    error.code === 'sidecar_unreachable' ||
    error.code === 'gateway_unreachable'
  )
}

export async function request<T>(path: string, init: RequestInit = {}): Promise<T> {
  let response: Response
  try {
    response = await fetch(path, {
      ...init,
      credentials: 'same-origin',
      headers: {
        ...(init.body ? { 'Content-Type': 'application/json' } : {}),
        ...authHeaders(),
        ...((init.headers as Record<string, string>) || {}),
      },
    })
  } catch (cause) {
    // F10：连接失败是用户可见错误，保留底层原因供排障，不静默。
    console.warn('[F10] studio api fetch failed', path, cause)
    throw new StudioApiError('网关连接失败', 0, null, 'gateway_unreachable', path)
  }
  const text = await response.text()
  let body: unknown = null
  try {
    body = text ? JSON.parse(text) : null
  } catch {
    console.warn('[F10] swallowed error at webui/src/studio/api.ts:47')
    body = text
  }
  if (!response.ok) {
    const payload = body as { error?: string; message?: string } | null
    const code = classifyFailure(response.status)
    const message =
      payload?.message ||
      payload?.error ||
      (code === 'unauthorized'
        ? '未授权或会话令牌已失效'
        : code === 'sidecar_unreachable'
          ? '侧车不可达（连接被拒或超时）'
          : code === 'endpoint_unsupported'
            ? '制片台接口在当前部署不可用'
            : `HTTP ${response.status}`)
    throw new StudioApiError(message, response.status, body, code, path)
  }
  // 网关业务失败常以 HTTP 200 + {ok:false} 返回；只看状态码会 fail-open。
  if (body && typeof body === 'object' && (body as { ok?: unknown }).ok === false) {
    const payload = body as { error?: string; message?: string }
    throw new StudioApiError(
      payload.message || payload.error || '业务失败（ok:false）',
      response.status,
      body,
      'business',
      path,
    )
  }
  return body as T
}

export const studioApi = {
  capabilities: () => request<{ ok: boolean; video: VideoCapabilities }>('/api/studio/capabilities'),

  listProjects: () =>
    request<{ ok: boolean; projects: { id: string; title: string; revision: number }[] }>(
      '/api/studio/projects',
    ),

  createProject: (title: string) =>
    request<{ ok: boolean; project: StudioProject }>('/api/studio/projects', {
      method: 'POST',
      body: JSON.stringify({ title }),
    }),

  getProject: (id: string) =>
    request<{ ok: boolean; project: StudioProject }>(`/api/studio/projects/${encodeURIComponent(id)}`),

  saveProject: (project: StudioProject, baseRevision: number) =>    request<{ ok: boolean; project: StudioProject }>(
      `/api/studio/projects/${encodeURIComponent(project.id)}`,
      { method: 'PUT', body: JSON.stringify({ ...project, baseRevision }) },
    ),

  importSpec: (path: string) =>
    request<{ ok: boolean; project: StudioProject; warnings: string[] }>('/api/studio/import-spec', {
      method: 'POST',
      body: JSON.stringify({ path }),
    }),

  savePrompt: (
    projectId: string,
    shotId: string,
    payload: { text: string; params: unknown; note?: string; lang?: string },
  ) =>
    request<{ ok: boolean; project: StudioProject; version: { id: string; version: number } }>(
      `/api/studio/projects/${encodeURIComponent(projectId)}/shots/${encodeURIComponent(shotId)}/prompt`,
      { method: 'POST', body: JSON.stringify(payload) },
    ),

  createJob: (projectId: string, shotId: string, promptVersionId: string) =>
    request<{ ok: boolean; job: GenerationJob }>(
      `/api/studio/projects/${encodeURIComponent(projectId)}/jobs`,
      { method: 'POST', body: JSON.stringify({ shotId, promptVersionId }) },
    ),

  getJob: (jobId: string, projectId: string) =>
    request<{ ok: boolean; job: GenerationJob }>(
      `/api/studio/jobs/${encodeURIComponent(jobId)}?projectId=${encodeURIComponent(projectId)}`,
    ),

  /** force 是后端唯一接受的显式覆盖参数；普通重试绝不带它。 */
  retryJob: (jobId: string, projectId: string, options: { force?: boolean } = {}) =>
    request<{ ok: boolean; job: GenerationJob }>(
      `/api/studio/jobs/${encodeURIComponent(jobId)}/retry?projectId=${encodeURIComponent(projectId)}`,
      { method: 'POST', body: JSON.stringify(options.force ? { force: true } : {}) },
    ),

  getMetrics: (projectId: string) =>
    request<MetricsResponse>(`/api/studio/projects/${encodeURIComponent(projectId)}/metrics`),

  getBudget: (projectId: string, shotId = '') =>
    request<BudgetResponse>(
      `/api/studio/projects/${encodeURIComponent(projectId)}/budget${shotId ? `?shotId=${encodeURIComponent(shotId)}` : ''}`,
    ),

  runWorkflow: (projectId: string, payload: WorkflowRunRequest = {}) =>
    request<WorkflowRunResponse>(
      `/api/studio/projects/${encodeURIComponent(projectId)}/workflow/run`,
      { method: 'POST', body: JSON.stringify(payload) },
    ),

  /** 真正拼接：后端用 ffmpeg 按 items 顺序落一个 MP4 并登记资产。 */
  assemble: (projectId: string, items: { shotId: string; assetId: string }[]) =>
    request<{ ok: boolean; asset: Asset; durationSec: number | null; shotIds: string[] }>(
      `/api/studio/projects/${encodeURIComponent(projectId)}/assemble`,
      { method: 'POST', body: JSON.stringify({ items }) },
    ),

  /** 按 canonical sequence.tracks[].clips[] 真实渲染；baseRevision 可选但建议传。 */
  renderSequence: (
    projectId: string,
    payload: {
      sequence?: StudioProject['sequence']
      baseRevision?: number
      idempotencyKey?: string
      width?: number
      height?: number
    } = {},
  ) =>
    request<StudioRenderResponse>(
      `/api/studio/projects/${encodeURIComponent(projectId)}/render`,
      { method: 'POST', body: JSON.stringify(payload) },
    ),

  getRender: (projectId: string, renderId: string) =>
    request<StudioRenderResponse>(
      `/api/studio/projects/${encodeURIComponent(projectId)}/renders/${encodeURIComponent(renderId)}`,
    ),

  retryRender: (projectId: string, renderId: string) =>
    request<StudioRenderResponse>(
      `/api/studio/projects/${encodeURIComponent(projectId)}/renders/${encodeURIComponent(renderId)}/retry`,
      { method: 'POST' },
    ),

  /** 选定/清除某镜的成片。清除传 clear:true —— 后端删字段，不写 null。 */
  selectClip: (projectId: string, shotId: string, assetId: string | null) =>
    request<{ ok: boolean; shotId: string; selectedClipAssetId: string | null }>(
      `/api/studio/projects/${encodeURIComponent(projectId)}/shots/${encodeURIComponent(shotId)}/selected-clip`,
      { method: 'POST', body: JSON.stringify(assetId ? { assetId } : { clear: true }) },
    ),

  /** 复用后端已有 path 导入；当前端点不是 multipart 上传，UI 必须如实标注。 */
  importAsset: (projectId: string, path: string, kind: 'video' | 'image' | 'audio') =>
    request<{ ok: boolean; asset: Asset }>(
      `/api/studio/projects/${encodeURIComponent(projectId)}/assets`,
      { method: 'POST', body: JSON.stringify({ path, kind }) },
    ),

  searchAssets: (projectId: string, query: string) =>
    request<{ ok: boolean; items: { asset: Asset; score: number; matchedFields: string[] }[] }>(
      `/api/studio/projects/${encodeURIComponent(projectId)}/assets?q=${encodeURIComponent(query)}`,
    ),

  /** 审片：后台跑量具，返回 runId；结论随后从项目里的 asset.review 读。 */
  startReview: (projectId: string, assetId: string, specPath = '') =>
    request<{ ok: boolean; assetId: string; runId: string; status: string }>(
      `/api/studio/projects/${encodeURIComponent(projectId)}/assets/${encodeURIComponent(assetId)}/review`,
      { method: 'POST', body: JSON.stringify({ specPath }) },
    ),

  /** 时长不符处置：accept / crop / rerun。crop 会生成新资产，原片保留。 */
  disposeAsset: (
    projectId: string,
    assetId: string,
    payload: { action: 'accept' | 'crop' | 'rerun'; targetSec?: number },
  ) =>
    request<{
      ok: boolean
      asset: Asset
      derived?: Asset
      requiresGeneration?: boolean
      shotId?: string
    }>(
      `/api/studio/projects/${encodeURIComponent(projectId)}/assets/${encodeURIComponent(assetId)}/disposition`,
      { method: 'POST', body: JSON.stringify(payload) },
    ),

  /** 抽帧作首帧（图生视频）：默认取末帧。 */
  extractFrame: (
    projectId: string,
    assetId: string,
    payload: { shotId: string; atSec?: number | 'end' },
  ) =>
    request<{ ok: boolean; asset: Asset; shotId: string }>(
      `/api/studio/projects/${encodeURIComponent(projectId)}/assets/${encodeURIComponent(assetId)}/frame`,
      { method: 'POST', body: JSON.stringify(payload) },
    ),

  /** 把一张已有的图直接指定为某镜头的首帧（不重新抽帧，不多出一份资产）。 */
  setFirstFrame: (projectId: string, assetId: string, shotId: string) =>
    request<{ ok: boolean; shotId: string; firstFrameAssetId: string }>(
      `/api/studio/projects/${encodeURIComponent(projectId)}/assets/${encodeURIComponent(assetId)}/first-frame`,
      { method: 'POST', body: JSON.stringify({ shotId }) },
    ),

  /** 断开首帧：后端删字段并把策略写回 none，不写 null。 */
  clearFirstFrame: (projectId: string, assetId: string, shotId: string) =>
    request<{ ok: boolean; shotId: string; firstFrameAssetId: null }>(
      `/api/studio/projects/${encodeURIComponent(projectId)}/assets/${encodeURIComponent(assetId)}/first-frame`,
      { method: 'POST', body: JSON.stringify({ shotId, clear: true }) },
    ),
}
