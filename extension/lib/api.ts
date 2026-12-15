// 超脑 API 客户端：只调 https://marguerite.gxggm.com/api/superbrain/* 下的**真实**端点。
// 端点来源：server/app/superbrain/alerts_api.py（已核实的服务端权威面）。
// 认证：
//   - 短期扩展 token：只放 chrome.storage.session，随浏览器会话失效，永不写入 local/sync。
//     它只能调 GET /extension/status（服务端 require_extension_token）。
//   - 其余端点（/status、/alerts、/kill-switch/*）在服务端要求 owner 会话，
//     故用 credentials:'include' 复用管理台登录态，不附加 Bearer，避免与 owner 鉴权冲突。
// 设备绑定：每个请求都带 x-superbrain-device（chrome.storage 持久化随机 UUID），
//   使 extension_tokens.py 的设备一致性校验真正生效。
// 任何网络/HTTP 失败都返回 { ok:false }，调用方按“未接通”展示，绝不编造状态。

import type { AlertItem, SuperbrainStatus } from './types';
import { getDeviceId } from './store';

export const API_BASE = 'https://marguerite.gxggm.com/api/superbrain';
const TOKEN_KEY = 'sb.sessionToken';

export type ApiResult<T> =
  | { ok: true; data: T }
  | { ok: false; error: string; httpStatus?: number };

// -- 服务端真实响应形状（只列本扩展用到的字段，均按可选处理） ----------------------

/** GET /status（owner 会话，alerts_api.py:125-139）。 */
interface ServerOwnerStatus {
  kill_switch?: {
    mode?: string;
    defense_effective_mode?: string;
    defense_stopped?: boolean;
  };
  alerts_unacknowledged?: number;
  abnormal_timeline?: number;
  due_escalations?: number;
}

/** GET /extension/status（扩展 token，alerts_api.py:142-153）。 */
interface ServerExtensionStatus {
  kill_switch_mode?: string;
  defense_effective_mode?: string;
  alerts_unacknowledged?: number;
  due_escalations?: number;
  mail_delivers?: boolean;
  device_id?: string | null;
}

/** GET /alerts 的单项（alerts.py:471-483 alert_public_view）。 */
interface ServerAlert {
  key?: string;
  name?: string;
  service?: string;
  severity?: string;
  root_cause?: string;
  created_at?: string;
  acknowledged_at?: string | null;
}

interface ServerAlertsResponse {
  alerts?: ServerAlert[];
}

// -- 纯函数适配器：服务端真实形状 → 扩展内部类型 ----------------------------------

function asRecord(value: unknown): Record<string, unknown> {
  return value && typeof value === 'object' ? (value as Record<string, unknown>) : {};
}

function num(value: unknown): number | undefined {
  return typeof value === 'number' ? value : undefined;
}

function severityFromServer(value: unknown): AlertItem['severity'] {
  if (value === 'page') return 'critical';
  if (value === 'ticket') return 'warning';
  // info 以及未知值一律按 info：不夸大严重度。
  return 'info';
}

function killSwitchNote(mode: string | undefined, stopped: boolean): string | undefined {
  if (mode === 'defense_stopped') return '自动防御已停：防御器处于 log_only（只记录、不响应）。';
  if (mode === 'manual') return '已接管：之后所有动作都要操作人点确认。';
  if (stopped) return '自动防御已停（log_only）。';
  return undefined;
}

/**
 * 把 /status 或 /extension/status 的原始响应映射为内部 SuperbrainStatus。
 * 纯函数：不读 chrome、不发请求，便于推理与测试。
 * overall 不编造：服务端两个端点都不返回健康结论，故恒为 'unknown'。
 */
export function adaptStatus(raw: unknown): SuperbrainStatus {
  const r = asRecord(raw);
  const ks = asRecord(r.kill_switch);

  const mode =
    typeof r.kill_switch_mode === 'string'
      ? r.kill_switch_mode
      : typeof ks.mode === 'string'
        ? ks.mode
        : undefined;

  const stopped =
    ks.defense_stopped === true ||
    mode === 'defense_stopped' ||
    mode === 'manual' ||
    r.defense_effective_mode === 'log_only';

  return {
    // 服务端不返回 overall / probes：不猜，统一 unknown（UI 显示「未知（服务端未提供）」）。
    overall: 'unknown',
    probes: [],
    killSwitchOn: stopped,
    killSwitchMode: mode,
    killSwitchNote: killSwitchNote(mode, stopped),
    updatedAt: '',
    alertsUnacknowledged: num(r.alerts_unacknowledged),
    abnormalTimeline: num(r.abnormal_timeline),
    dueEscalations: num(r.due_escalations),
  };
}

/** 把 /alerts 单项映射为内部 AlertItem（纯函数）。 */
export function adaptAlert(raw: unknown): AlertItem {
  const r = asRecord(raw);
  const key = typeof r.key === 'string' ? r.key : '';
  const rootCause = typeof r.root_cause === 'string' ? r.root_cause : '';
  return {
    id: key,
    severity: severityFromServer(r.severity),
    title: typeof r.name === 'string' ? r.name : '',
    summary: rootCause,
    createdAt: typeof r.created_at === 'string' ? r.created_at : '',
    rootCause: rootCause || undefined,
    dedupKey: key || undefined,
    acknowledgedAt: typeof r.acknowledged_at === 'string' ? r.acknowledged_at : undefined,
  };
}

/**
 * 把 /alerts 响应映射为内部未读告警列表（纯函数）。
 * 服务端 /alerts 返回全部告警（含已确认），这里按 acknowledged_at 过滤，
 * 与旧「unreadOnly=1」语义对齐，避免角标把已确认告警也算进去。
 */
export function adaptAlerts(raw: unknown): { alerts: AlertItem[] } {
  const r = asRecord(raw);
  const list = Array.isArray(r.alerts) ? r.alerts : [];
  const alerts = list
    .map(adaptAlert)
    .filter((a) => a.id.length > 0 && !a.acknowledgedAt);
  return { alerts };
}

// -- token 存取（只进 chrome.storage.session） ------------------------------------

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

// -- 请求核心 ---------------------------------------------------------------------

type AuthMode = 'session' | 'token';

async function call<T>(
  path: string,
  init?: RequestInit,
  auth: AuthMode = 'session',
): Promise<ApiResult<T>> {
  const headers: Record<string, string> = { Accept: 'application/json' };
  if (init?.body) headers['Content-Type'] = 'application/json';

  // 设备标识：服务端 require_extension_token 用它做设备一致性校验（alerts_api.py:83）。
  // 首次调用生成并持久化随机 UUID；storage 不可用时省略，服务端按无设备处理。
  try {
    headers['x-superbrain-device'] = await getDeviceId();
  } catch {
    // 忽略：不影响会话鉴权，仅丢失设备绑定维度。
  }

  if (auth === 'token') {
    const token = await getSessionToken();
    if (!token) {
      return { ok: false, error: '未设置扩展 token（在扩展设置页填写后重试）', httpStatus: 401 };
    }
    headers['Authorization'] = `Bearer ${token}`;
  }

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
      return {
        ok: false,
        error: '未登录或无权访问（请先在管理台登录 owner/管理员账号，或填写有效的扩展 token）',
        httpStatus: res.status,
      };
    }
    if (res.status === 404) {
      return { ok: false, error: '服务端未提供该接口（404）', httpStatus: 404 };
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
  /**
   * 状态：有短期 token 时走专为扩展设计的只读端点 /extension/status；
   * 无 token 时退回管理台 owner 会话的 /status。两者响应形状不同，交由 adaptStatus 归一。
   */
  getStatus: async (): Promise<ApiResult<SuperbrainStatus>> => {
    const token = await getSessionToken();
    const res = token
      ? await call<ServerExtensionStatus>('/extension/status', undefined, 'token')
      : await call<ServerOwnerStatus>('/status', undefined, 'session');
    if (!res.ok) return res;
    return { ok: true, data: adaptStatus(res.data) };
  },

  /** 未读告警：GET /alerts（owner 会话），客户端按 acknowledged_at 过滤已确认项。 */
  getAlerts: async (): Promise<ApiResult<{ alerts: AlertItem[] }>> => {
    const res = await call<ServerAlertsResponse>('/alerts', undefined, 'session');
    if (!res.ok) return res;
    return { ok: true, data: adaptAlerts(res.data) };
  },

  /**
   * kill-switch：映射依据见 server/app/superbrain/kill_switch.py。
   * - enabled=true（停掉全部自动防御）→ POST /kill-switch/stop-defense（防御器切 log_only）
   * - enabled=false（恢复常态）      → POST /kill-switch/resume
   * 服务端另有 POST /kill-switch/takeover（接管：所有动作需人工确认），属独立动作，本扩展暂不暴露。
   * 这些端点要求 owner 会话（alerts_api.py:233-248），故用 session 认证。
   */
  setKillSwitch: (enabled: boolean, reason = '') =>
    call<{ changed?: boolean; mode?: string; detail?: string }>(
      enabled ? '/kill-switch/stop-defense' : '/kill-switch/resume',
      { method: 'POST', body: JSON.stringify({ reason }) },
      'session',
    ),
};
