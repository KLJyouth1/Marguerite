// 超脑 API 客户端：只调 https://marguerite.gxggm.com/api/superbrain/*。
// 认证：优先复用页面已登录的 owner 会话（fetch credentials: 'include'）；
// 若管理台发了短期 API token，token 只放 chrome.storage.session，随浏览器会话失效，
// 永不写入 chrome.storage.local / sync，永不打印、永不进审计 detail。
// 任何网络/HTTP 失败都返回 { ok: false }，调用方按“未接通”展示，绝不编造状态。
// 本文件不含任何 eval / new Function / 动态加载外部脚本。

import type {
  AlertItem,
  ApprovalItem,
  SuperbrainStatus,
  TimelineEvent,
} from './types';

export const API_BASE = 'https://marguerite.gxggm.com/api/superbrain';
const TOKEN_KEY = 'sb.sessionToken';

export type ApiResult<T> =
  | { ok: true; data: T }
  | { ok: false; error: string; httpStatus?: number };

async function getSessionToken(): Promise<string | null> {
  try {
    const out = await chrome.storage.session.get(TOKEN_KEY);
    const v = out[TOKEN_KEY];
    return typeof v === 'string' && v.length > 0 ? v : null;
  } catch {
    return null;
  }
}

/** 保存短期 token：只进 chrome.storage.session。调用方须在 UI 明确告知“随浏览器关闭失效”。 */
export async function setSessionToken(token: string): Promise<void> {
  await chrome.storage.session.set({ [TOKEN_KEY]: token });
}

export async function clearSessionToken(): Promise<void> {
  await chrome.storage.session.remove(TOKEN_KEY);
}

export async function hasSessionToken(): Promise<boolean> {
  return (await getSessionToken()) !== null;
}

async function call<T>(path: string, init?: RequestInit): Promise<ApiResult<T>> {
  const token = await getSessionToken();
  const headers: Record<string, string> = { Accept: 'application/json' };
  if (init?.body) headers['Content-Type'] = 'application/json';
  if (token) headers['Authorization'] = `Bearer ${token}`;
  let res: Response;
  try {
    res = await fetch(`${API_BASE}${path}`, {
      ...init,
      headers,
      // 复用管理台已登录的 owner 会话；不申请 cookies 权限，不读 cookie。
      credentials: 'include',
    });
  } catch (e) {
    return { ok: false, error: `网络不可达：${e instanceof Error ? e.message : 'fetch 失败'}` };
  }
  if (!res.ok) {
    if (res.status === 401 || res.status === 403) {
      return { ok: false, error: '未登录或无权访问（请先在管理台登录 owner/管理员账号）', httpStatus: res.status };
    }
    if (res.status === 404) {
      return { ok: false, error: '超脑接口未部署（404），后端 Phase 1 尚未接通', httpStatus: 404 };
    }
    return { ok: false, error: `后端返回 HTTP ${res.status}`, httpStatus: res.status };
  }
  try {
    const data = (await res.json()) as T;
    return { ok: true, data };
  } catch {
    return { ok: false, error: '后端返回了无法解析的响应' };
  }
}

export const api = {
  getStatus: () => call<SuperbrainStatus>('/status'),
  getAlerts: () => call<{ alerts: AlertItem[] }>('/alerts?unreadOnly=1'),
  getApprovals: () => call<{ items: ApprovalItem[] }>('/approvals'),
  getTimeline: () => call<{ events: TimelineEvent[] }>('/timeline?limit=50'),
  getAudit: () => call<{ events: unknown[] }>('/audit?limit=100'),
  approve: (id: string) =>
    call<{ ok: boolean }>(`/approvals/${encodeURIComponent(id)}/approve`, { method: 'POST', body: '{}' }),
  reject: (id: string, reason?: string) =>
    call<{ ok: boolean }>(`/approvals/${encodeURIComponent(id)}/reject`, {
      method: 'POST',
      body: JSON.stringify({ reason: reason ?? '' }),
    }),
  triggerAction: (id: string) =>
    call<{ ok: boolean }>(`/actions/${encodeURIComponent(id)}/trigger`, { method: 'POST', body: '{}' }),
  approveFix: (id: string) =>
    call<{ ok: boolean }>(`/fixes/${encodeURIComponent(id)}/approve`, { method: 'POST', body: '{}' }),
  setKillSwitch: (enabled: boolean) =>
    call<{ ok: boolean }>('/kill-switch', { method: 'POST', body: JSON.stringify({ enabled }) }),
  /** 扩展动作记服务端审计事件。detail 由调用方提供，禁止含 token/密钥。 */
  audit: (event: { action: string; target: string; deviceId: string; detail?: string }) =>
    call<{ ok: boolean }>('/audit', {
      method: 'POST',
      body: JSON.stringify({ actor: 'extension', ...event }),
    }),
};
