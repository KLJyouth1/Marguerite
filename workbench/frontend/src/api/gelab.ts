import { fetchWithAuth } from './auth';

/**
 * GELab-Zero API（Workbench 前端）。
 *
 * 与 `client.ts` 同一套约定：`API_BASE` 默认 `http://localhost:8011/api`
 *（`VITE_API_BASE` 可覆盖，开发时可设 `/api` 走 Vite 代理）；请求失败抛
 * `ApiError`（status 0 = 后端不可达）。合入仓库时把这三个方法与三个类型
 * 原样搬进 `api/client.ts` / `types/contract.ts` 即可（见 api-patch-gelab.md）。
 *
 * 诚实约定：后端只返回真实探测状态；这里不做任何“看起来通了”的加工。
 * 后端不可达时抛错，面板据此显示“后端未接通”，不编状态。
 */

export type GelabOverall = 'not_configured' | 'unreachable' | 'ready';

export interface GelabStatus {
  overall: GelabOverall;
  ollama_reachable: boolean | null;
  model_present: boolean | null;
  devices: string[];
  adb_status: string;
  detail: string;
  checked_at: string;
  config_version: string;
  model: string;
  provider: string;
  endpoint: string;
}

export interface GelabTaskSubmission {
  id: string;
  /** 未就绪 → not_connected；就绪 → queued（占位，未执行）。 */
  status: 'not_connected' | 'queued';
  state: string;
  instruction: string;
  device_id: string | null;
  detail: string;
  created_at: string;
}

export interface GelabMcpStatus {
  status: 'not_connected' | 'not_verified';
  server_url: string;
  privacy_mode: string;
  known_tools: string[];
  expected_tool_categories: string[];
  detail: string;
  privacy_notice: string;
}

const API_BASE: string = import.meta.env.VITE_API_BASE ?? 'http://localhost:8011/api';

export class GelabApiError extends Error {
  public readonly status: number;

  constructor(status: number, message: string) {
    super(message);
    this.name = 'GelabApiError';
    this.status = status;
  }
}

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  let response: Response;
  try {
    response = await fetchWithAuth(`${API_BASE}${path}`, {
      method: init?.method ?? 'GET',
      headers: { 'Content-Type': 'application/json', ...(init?.headers ?? {}) },
      body: init?.body,
      signal: init?.signal,
    });
  } catch {
    throw new GelabApiError(0, `无法连接后端 ${API_BASE}${path}（后端未启动或未接通）`);
  }
  const isJson = response.headers.get('content-type')?.includes('application/json');
  const payload = isJson ? await response.json().catch(() => undefined) : await response.text().catch(() => undefined);
  if (!response.ok) {
    const message =
      typeof payload === 'object' && payload !== null && 'detail' in payload
        ? String((payload as { detail: unknown }).detail)
        : `请求失败（${response.status} ${response.statusText}）`;
    throw new GelabApiError(response.status, message);
  }
  return payload as T;
}

export const gelabApi = {
  getStatus: (): Promise<GelabStatus> => request<GelabStatus>('/gelab/status'),

  submitTask: (instruction: string, deviceId?: string | null): Promise<GelabTaskSubmission> =>
    request<GelabTaskSubmission>('/gelab/tasks', {
      method: 'POST',
      body: JSON.stringify({ instruction, device_id: deviceId ?? null }),
    }),

  getMcp: (): Promise<GelabMcpStatus> => request<GelabMcpStatus>('/gelab/mcp'),
};
