import type {
  AgentRunResult,
  AgentToolInfo,
  AskResult,
  BoardAgentRun,
  BoardTask,
  BoardTasksResponse,
  CapabilitiesInfo,
  ExpertAnalysis,
  ExpertChatResult,
  ExpertMode,
  ExpertRole,
  ExpertTeam,
  FileCard,
  FileDisplay,
  ForwardResultDTO,
  HarnessAdapter,
  HarnessResult,
  HealthStatus,
  InteractResult,
  KBChunk,
  KBIngestInput,
  KBIngestResult,
  MemoryItem,
  MemoryItemInput,
  MemoryLayerInfo,
  ModifyResult,
  ResearchMode,
  ResearchResult,
  StudioAssetsResponse,
  StudioAuditResponse,
  StudioProjectDetail,
  StudioProjectsResponse,
  TokenizeResult,
  TtcResult,
} from '../types/contract';

/**
 * Base URL for the Marguerite backend.
 * Defaults to the contract port (8011). Override with VITE_API_BASE for
 * production deployments or to route through the Vite dev proxy (set to '/api').
 */
const API_BASE: string = import.meta.env.VITE_API_BASE ?? 'http://localhost:8011/api';

export class ApiError extends Error {
  public readonly status: number;
  public readonly body: unknown;

  constructor(status: number, message: string, body?: unknown) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
    this.body = body;
  }
}

function buildQuery(params: Record<string, string | number | undefined>): string {
  const search = new URLSearchParams();
  for (const [key, value] of Object.entries(params)) {
    if (value !== undefined && value !== '') {
      search.append(key, String(value));
    }
  }
  const qs = search.toString();
  return qs.length > 0 ? `?${qs}` : '';
}

async function request<T>(url: string, init?: RequestInit): Promise<T> {
  let response: Response;
  try {
    response = await fetch(url, {
      method: init?.method ?? 'GET',
      headers: {
        'Content-Type': 'application/json',
        ...(init?.headers ?? {}),
      },
      body: init?.body,
      signal: init?.signal,
    });
  } catch (err) {
    if (err instanceof DOMException && err.name === 'AbortError') {
      throw err;
    }
    throw new ApiError(0, `Network error reaching backend at ${url}`);
  }

  const isJson = response.headers.get('content-type')?.includes('application/json');
  const payload = isJson ? await response.json().catch(() => undefined) : await response.text().catch(() => undefined);

  if (!response.ok) {
    const message =
      typeof payload === 'object' && payload !== null && 'detail' in payload
        ? String((payload as { detail: unknown }).detail)
        : typeof payload === 'string' && payload.length > 0
          ? payload
          : `Request failed (${response.status} ${response.statusText})`;
    throw new ApiError(response.status, message, payload);
  }

  return payload as T;
}

async function http<T>(path: string, init?: RequestInit): Promise<T> {
  return request<T>(`${API_BASE}${path}`, init);
}

/**
 * Endpoints outside the `/api` prefix (health, harness capabilities) resolve
 * against the server origin. `http()` concatenates strings, so the previous
 * `'../health'` produced `/api../health` — a 404 that made the Overview page
 * report the backend as unreachable.
 */
async function httpRoot<T>(path: string, init?: RequestInit): Promise<T> {
  const base = typeof window !== 'undefined' ? window.location.origin : 'http://localhost';
  const origin = new URL(API_BASE, base).origin;
  return request<T>(`${origin}${path}`, init);
}

function enc(id: string): string {
  return encodeURIComponent(id);
}

export const api = {
  /* ---------- Files ---------- */
  loadFile: (path: string): Promise<FileCard> =>
    http<FileCard>('/files/load', { method: 'POST', body: JSON.stringify({ path }) }),

  getFileDisplay: (fileId: string): Promise<FileDisplay> =>
    http<FileDisplay>(`/files/${enc(fileId)}`),

  modifyFile: (fileId: string, instruction: string): Promise<ModifyResult> =>
    http<ModifyResult>(`/files/${enc(fileId)}/modify`, {
      method: 'POST',
      body: JSON.stringify({ instruction }),
    }),

  collapseFile: (fileId: string, sectionIds: string[] | null): Promise<FileCard> =>
    http<FileCard>(`/files/${enc(fileId)}/collapse`, {
      method: 'POST',
      body: JSON.stringify({ section_ids: sectionIds }),
    }),

  askFile: (fileId: string, question: string): Promise<AskResult> =>
    http<AskResult>(`/files/${enc(fileId)}/ask`, {
      method: 'POST',
      body: JSON.stringify({ question }),
    }),

  interactFile: (fileId: string, message: string, sessionId: string | null): Promise<InteractResult> =>
    http<InteractResult>(`/files/${enc(fileId)}/interact`, {
      method: 'POST',
      body: JSON.stringify({ message, session_id: sessionId }),
    }),

  /* ---------- 7-layer memory ---------- */
  getMemoryLayers: (): Promise<MemoryLayerInfo[]> => http<MemoryLayerInfo[]>('/memory/layers'),

  storeMemory: (layer: string, item: MemoryItemInput): Promise<MemoryItem> =>
    http<MemoryItem>(`/memory/${enc(layer)}/store`, {
      method: 'POST',
      body: JSON.stringify(item),
    }),

  queryMemory: (layer: string, q: string): Promise<MemoryItem[]> =>
    http<MemoryItem[]>(`/memory/${enc(layer)}/query${buildQuery({ q })}`),

  /* ---------- Knowledge base ---------- */
  ingestKB: (body: KBIngestInput): Promise<KBIngestResult> =>
    http<KBIngestResult>('/kb/ingest', { method: 'POST', body: JSON.stringify(body) }),

  searchKB: (q: string, k = 5): Promise<KBChunk[]> =>
    http<KBChunk[]>(`/kb/search${buildQuery({ q, k })}`),

  /* ---------- Distilled experts ---------- */
  getExperts: (): Promise<ExpertRole[]> => http<ExpertRole[]>('/experts'),

  /** The 9 canonical modes (3 intensities × 3 working modes) for the selector. */
  getExpertModes: (): Promise<ExpertMode[]> => http<ExpertMode[]>('/experts/modes'),

  /** The eight expert teams (+ core group) with their member role ids. */
  getExpertTeams: (): Promise<ExpertTeam[]> => http<ExpertTeam[]>('/experts/teams'),

  analyzeExpert: (
    role: string,
    payload: Record<string, unknown>,
    mode = 'standard_ask',
  ): Promise<ExpertAnalysis> =>
    http<ExpertAnalysis>(`/experts/${enc(role)}/analyze`, {
      method: 'POST',
      body: JSON.stringify({ payload, mode }),
    }),

  /** Resolve @mentions in chat text and analyze each referenced expert under a mode. */
  chatExperts: (
    text: string,
    mode = 'standard_ask',
    defaultRole?: string | null,
  ): Promise<ExpertChatResult> =>
    http<ExpertChatResult>('/experts/chat', {
      method: 'POST',
      body: JSON.stringify({ text, mode, default_role: defaultRole ?? null }),
    }),

  /* ---------- Codex-class harness ---------- */
  getHarnessAdapters: (): Promise<HarnessAdapter[]> => http<HarnessAdapter[]>('/harness/adapters'),

  dispatchHarness: (task: string, adapter: string | null): Promise<HarnessResult> =>
    http<HarnessResult>('/harness/dispatch', {
      method: 'POST',
      body: JSON.stringify({ task, adapter }),
    }),

  /* ---------- Online research (联网) ---------- */
  research: (query: string, mode: ResearchMode = 'legacy', project_id?: string, use_history = false): Promise<ResearchResult> =>
    http<ResearchResult>('/research', { method: 'POST', body: JSON.stringify({ query, mode, project_id, use_history }) }),

  researchHistory: (project: string) => http<{ id: string; query: string }[]>(`/research/history/${enc(project)}`),
  saveResearch: (project: string, result: ResearchResult, selected_indices: number[]) =>
    http<{ id: string }>(`/research/history/${enc(project)}`, { method: 'POST', body: JSON.stringify({ result, selected_indices }) }),
  restoreResearch: (project: string, id: string) =>
    http<{ result: ResearchResult; selected_indices: number[] }>(`/research/history/${enc(project)}/${enc(id)}`),
  deleteResearch: (project: string, id: string) =>
    http<void>(`/research/history/${enc(project)}/${enc(id)}`, { method: 'DELETE' }),

  /* ---------- Studio（制片台）只读索引 ---------- */
  getStudioProjects: (): Promise<StudioProjectsResponse> =>
    http<StudioProjectsResponse>('/studio/projects'),

  getStudioProject: (projectId: string): Promise<StudioProjectDetail> =>
    http<StudioProjectDetail>(`/studio/projects/${enc(projectId)}`),

  getStudioAssets: (): Promise<StudioAssetsResponse> => http<StudioAssetsResponse>('/studio/assets'),

  getStudioAudit: (): Promise<StudioAuditResponse> => http<StudioAuditResponse>('/studio/audit'),

  /* ---------- Service introspection (overview dashboard) ----------
     /api/health lives under the API prefix; /harness/capabilities does not. */
  getHealth: (): Promise<HealthStatus> => http<HealthStatus>('/health'),

  getCapabilities: (): Promise<CapabilitiesInfo> => httpRoot<CapabilitiesInfo>('/harness/capabilities'),

  /* ---------- Agent loop / TTC / LLMLab (UPGRADE_PLAN_V2 pillars) ---------- */
  runAgent: (task: string, maxRounds = 8, maxRepairs = 3): Promise<AgentRunResult> =>
    http<AgentRunResult>('/agent/run', {
      method: 'POST',
      body: JSON.stringify({ task, max_rounds: maxRounds, max_repairs: maxRepairs }),
    }),

  getAgentTools: (): Promise<{ tools: AgentToolInfo[] }> => http('/agent/tools'),

  recentEvents: (n = 20): Promise<{ events: Array<{ type: string; ts: number; payload: Record<string, unknown> }> }> =>
    http(`/events/recent${buildQuery({ n })}`),

  ttcRun: (strategy: string, prompt: string, n = 3): Promise<TtcResult> =>
    http<TtcResult>('/ttc/run', {
      method: 'POST',
      body: JSON.stringify({ strategy, prompt, n }),
    }),

  llmlabTokenize: (text: string, vocabSize = 276): Promise<TokenizeResult> =>
    http<TokenizeResult>('/llmlab/tokenize', {
      method: 'POST',
      body: JSON.stringify({ text, vocab_size: vocabSize }),
    }),

  llmlabForward: (text: string, opts?: { dim?: number; heads?: number; layers?: number }): Promise<ForwardResultDTO> =>
    http<ForwardResultDTO>('/llmlab/forward', {
      method: 'POST',
      body: JSON.stringify({ text, dim: opts?.dim ?? 32, n_heads: opts?.heads ?? 4, n_layers: opts?.layers ?? 2 }),
    }),

  /* ---------- 智能体协作看板（agent-board）---------- */
  listBoardTasks: (): Promise<BoardTasksResponse> => http<BoardTasksResponse>('/board/tasks'),

  getBoardTask: (id: string): Promise<BoardTask> => http<BoardTask>(`/board/tasks/${enc(id)}`),

  submitBoardTask: (title: string, description: string, submittedBy: string, priority = 5): Promise<BoardTask> =>
    http<BoardTask>('/board/tasks', {
      method: 'POST',
      body: JSON.stringify({ title, description, submitted_by: submittedBy, priority }),
    }),

  claimBoardTask: (id: string, claimedBy: string): Promise<BoardTask> =>
    http<BoardTask>(`/board/tasks/${enc(id)}/claim`, {
      method: 'POST',
      body: JSON.stringify({ claimed_by: claimedBy }),
    }),

  deliverBoardTask: (id: string, deliveredBy: string, answer: string, artifact?: string | null): Promise<BoardTask> =>
    http<BoardTask>(`/board/tasks/${enc(id)}/deliver`, {
      method: 'POST',
      body: JSON.stringify({ delivered_by: deliveredBy, answer, artifact: artifact ?? null }),
    }),

  acceptBoardTask: (id: string, reviewedBy: string, verdict: string, note: string): Promise<BoardTask> =>
    http<BoardTask>(`/board/tasks/${enc(id)}/accept`, {
      method: 'POST',
      body: JSON.stringify({ reviewed_by: reviewedBy, verdict, note }),
    }),

  cancelBoardTask: (id: string, by: string, reason: string): Promise<BoardTask> =>
    http<BoardTask>(`/board/tasks/${enc(id)}/cancel`, {
      method: 'POST',
      body: JSON.stringify({ by, reason }),
    }),

  runBoardExpert: (id: string, role: string, mode = 'standard_ask'): Promise<{ task: BoardTask; analysis: ExpertAnalysis }> =>
    http<{ task: BoardTask; analysis: ExpertAnalysis }>(`/board/tasks/${enc(id)}/expert`, {
      method: 'POST',
      body: JSON.stringify({ role, mode }),
    }),

  runBoardAgent: (id: string, maxRounds = 8, maxRepairs = 3): Promise<{ task: BoardTask; run: BoardAgentRun; answer: string }> =>
    http<{ task: BoardTask; run: BoardAgentRun; answer: string }>(`/board/tasks/${enc(id)}/run`, {
      method: 'POST',
      body: JSON.stringify({ max_rounds: maxRounds, max_repairs: maxRepairs }),
    }),
};
