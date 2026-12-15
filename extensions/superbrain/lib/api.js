/* Marguerite 超脑 · 统一请求层
 *
 * 两条路收敛成一个 call(method, path, body)：
 *   - 有扩展 token → 直连 https://marguerite.gxggm.com/api/superbrain{path}
 *   - 没有 token（或 token 401/403）→ 已登录管理台页面同源代跑（chrome.tabs.sendMessage）
 * 两条路的失败都落回**既有 7 级错误分级**（unauthenticated / forbidden / network /
 * bridge / ratelimit / model / server），词条键沿用 err.<level>.title|text|action 与 net.*，
 * 不另起一套分级。
 *
 * 桥消息与路径的对应表是显式的：内容脚本没有的端点一律判 bridge 级，
 * 绝不退化成「扩展自己跨源直连」（那只会 401，还可能把登录态暴露给错误通道）。
 */

import { t } from "./contract.js";

export const API = "https://marguerite.gxggm.com/api/superbrain";
export const SITE = "https://marguerite.gxggm.com";
export const ADMIN_TAB_PATTERN = `${SITE}/admin/*`;

export const TOKEN_KEY = "sb.sessionToken";
export const TOKEN_LOCAL = "sb.tokenLocal";
export const PERSIST_KEY = "sb.persistToken";
export const DEVICE_KEY = "sb.deviceId";

/* ---------- 既有 7 级错误分级（与侧栏同一套：级别名、词条键、下一步入口都一致） ---------- */

export const ERROR_LEVELS = {
  unauthenticated: { kind: "open", url: `${SITE}/account/?mode=login&next=%2Fadmin%2Flogin` },
  forbidden: { kind: "open", url: `${SITE}/admin/?view=guardian` },
  network: { kind: "retry" },
  bridge: { kind: "open", url: `${SITE}/admin/` },
  ratelimit: { kind: "retry" },
  model: { kind: "open", url: `${SITE}/admin/?view=guardian` },
  server: { kind: "retry" },
};

export const ERROR_LEVEL_NAMES = Object.keys(ERROR_LEVELS);

export function levelOfStatus(status, bodyCode) {
  if (status === 401) return "unauthenticated";
  if (status === 403) return "forbidden";
  if (status === 429) return "ratelimit";
  const code = String(bodyCode || "");
  if ((status === 502 || status === 503) && code.startsWith("MODEL_")) return "model";
  return "server";
}

export function errorMeta(level) {
  const name = ERROR_LEVELS[level] ? level : "server";
  const base = ERROR_LEVELS[name];
  return {
    level: name,
    title: t(`err.${name}.title`),
    text: t(`err.${name}.text`),
    action: { kind: base.kind, label: t(`err.${name}.action`), url: base.url },
  };
}

export function escapeHtml(value) {
  return String(value === undefined || value === null ? "" : value)
    .replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}

/** 错误卡：与侧栏同一套结构（标题 / 说明 / 一个下一步入口）。 */
export function errorCardHtml(res, retryOp) {
  const meta = errorMeta((res && res.level) || "server");
  const detail = (res && res.detail) || "";
  const button = meta.action.kind === "retry"
    ? `<button type="button" class="mini" data-err-retry="${escapeHtml(retryOp || "refresh")}">${escapeHtml(meta.action.label)}</button>`
    : `<button type="button" class="mini" data-err-open="${escapeHtml(meta.action.url)}">${escapeHtml(meta.action.label)}</button>`;
  return `<div class="err-card__title">${escapeHtml(meta.title)}</div>
    <div class="err-card__text">${escapeHtml(meta.text)}</div>
    ${detail ? `<div class="err-card__text">${escapeHtml(detail)}</div>` : ""}
    <div class="row-actions">${button}</div>`;
}

/* ---------- 存储：token 与设备标识 ---------- */

export async function readToken() {
  try {
    const session = (await chrome.storage.session.get(TOKEN_KEY))[TOKEN_KEY];
    if (typeof session === "string" && session) return session;
  } catch { /* 会话存储不可用就当作没 token */ }
  try {
    const local = await chrome.storage.local.get([TOKEN_LOCAL, PERSIST_KEY]);
    if (local[PERSIST_KEY] !== true) return null;
    const stored = local[TOKEN_LOCAL];
    return typeof stored === "string" && stored ? stored : null;
  } catch {
    return null;
  }
}

export async function readDeviceId() {
  try {
    const stored = (await chrome.storage.local.get(DEVICE_KEY))[DEVICE_KEY];
    return typeof stored === "string" ? stored : "";
  } catch {
    return "";
  }
}

/* ---------- 路径 → 桥消息（显式对应表） ---------- */

function hoursOf(path) {
  const m = /[?&]hours=(\d+)/.exec(String(path || ""));
  const n = m ? Number(m[1]) : 24;
  return Number.isFinite(n) && n > 0 ? n : 24;
}

function ipOf(path) {
  const m = /[?&]ip=([^&]+)/.exec(String(path || ""));
  if (!m) return "";
  try { return decodeURIComponent(m[1]); } catch { return m[1]; }
}

const BRIDGE_ROUTES = [
  { method: "GET", re: /^\/extension\/status$/, type: "sb:page-status" },
  { method: "GET", re: /^\/status$/, type: "sb:page-status" },
  { method: "GET", re: /^\/alerts$/, type: "sb:page-alerts" },
  { method: "GET", re: /^\/alerts\/digest$/, type: "sb:page-digest" },
  { method: "GET", re: /^\/capabilities$/, type: "sb:page-capabilities" },
  { method: "GET", re: /^\/defense\/snapshot$/, type: "sb:page-defense-snapshot" },
  { method: "GET", re: /^\/evidence\/snapshot$/, type: "sb:page-evidence-snapshot" },
  { method: "GET", re: /^\/models\/snapshot$/, type: "sb:page-models-snapshot" },
  {
    method: "GET", re: /^\/status\/series(\?.*)?$/, type: "sb:page-series",
    payload: (m, body, path) => ({ hours: hoursOf(path) }),
  },
  {
    method: "POST", re: /^\/alerts\/([^/]+)\/acknowledge$/, type: "sb:page-ack",
    payload: (m) => ({ key: decodeURIComponent(m[1]) }),
  },
  {
    method: "POST", re: /^\/alerts\/([^/]+)\/false-positive$/, type: "sb:page-false-positive",
    payload: (m, body) => ({ rootCause: decodeURIComponent(m[1]), note: (body && body.note) || "" }),
  },
  {
    method: "POST", re: /^\/kill-switch\/(stop-defense|resume)$/, type: "sb:page-kill-switch",
    payload: (m, body) => ({ on: m[1] === "stop-defense", reason: (body && body.reason) || "" }),
  },
  {
    method: "POST", re: /^\/kill-switch\/takeover$/, type: "sb:page-takeover",
    payload: (m, body) => ({ reason: (body && body.reason) || "" }),
  },
  { method: "POST", re: /^\/tokens\/revoke-all$/, type: "sb:page-revoke-all" },
  {
    method: "POST", re: /^\/defense\/unban(\?.*)?$/, type: "sb:page-unban",
    payload: (m, body, path) => ({ ip: ipOf(path) }),
  },
  { method: "POST", re: /^\/alerts\/escalate-due$/, type: "sb:page-escalate-due" },
  {
    method: "POST", re: /^\/diagnose$/, type: "sb:page-diagnose",
    payload: (m, body) => ({ errorText: (body && body.error_text) || "", code: (body && body.code) || "" }),
  },
  {
    method: "POST", re: /^\/agent\/chat$/, type: "sb:page-chat",
    payload: (m, body) => ({ message: (body && body.message) || "" }),
  },
  {
    method: "POST", re: /^\/agent\/actions\/read$/, type: "sb:page-action-read",
    payload: (m, body) => ({ action: (body && body.action) || "", target: (body && body.target) || "" }),
  },
  {
    method: "POST", re: /^\/agent\/actions\/write$/, type: "sb:page-action-write",
    // 写动作只有经动作总线批准后才会走到这里，confirmed 恒为 true（内容脚本同样会再核一次）。
    payload: (m, body) => ({
      action: (body && body.action) || "",
      target: (body && body.target) || "",
      reason: (body && body.reason) || "",
      confirmed: true,
    }),
  },
  { method: "GET", re: /^\/maintenance\/status$/, type: "sb:page-maintenance" },
  { method: "GET", re: /^\/integrity\/status$/, type: "sb:page-integrity" },
  { method: "GET", re: /^\/agents$/, type: "sb:page-agents" },
];

export function bridgeRoute(method, path) {
  const upper = String(method || "GET").toUpperCase();
  const clean = String(path || "");
  for (const entry of BRIDGE_ROUTES) {
    if (entry.method !== upper) continue;
    const match = entry.re.exec(clean);
    if (match) return { type: entry.type, entry, match, path: clean };
  }
  return null;
}

/* 桥载荷：由路由表条目 + 路径匹配 + 请求体推导（路径参数与 body 都可能参与）。 */
export function bridgePayload(route, body) {
  if (!route || !route.entry || !route.entry.payload) return {};
  return route.entry.payload(route.match, body || {}, route.path);
}

/* ---------- 页面同源代跑 ---------- */

export async function bridge(type, payload, signal) {
  if (signal && signal.aborted) return { ok: false, aborted: true };
  let tabs = [];
  try {
    tabs = await chrome.tabs.query({ url: ADMIN_TAB_PATTERN });
  } catch {
    return { ok: false, level: "bridge", detail: t("net.tabListFailed"), code: 0, status: 0 };
  }
  if (!tabs.length) {
    return { ok: false, level: "bridge", detail: t("net.noAdminTab"), code: 0, status: 0 };
  }
  for (const tab of tabs) {
    const res = await new Promise((resolve) => {
      let settled = false;
      const finish = (value) => { if (!settled) { settled = true; resolve(value); } };
      if (signal) signal.addEventListener("abort", () => finish(null), { once: true });
      try {
        chrome.tabs.sendMessage(tab.id, { type, ...(payload || {}) }, (r) => {
          if (chrome.runtime.lastError || !r) finish(null);
          else finish(r);
        });
      } catch { finish(null); }
    });
    if (signal && signal.aborted) return { ok: false, aborted: true };
    if (!res) continue;
    if (res.ok) return { ok: true, data: res.data };
    const status = res.status || 0;
    const level = status === 401 ? "unauthenticated"
      : status === 403 ? "forbidden"
      : status === 429 ? "ratelimit"
      : status >= 500 ? "server"
      : "bridge";
    return {
      ok: false,
      level,
      detail: status ? t("net.adminReturned", { status }) : t("net.adminTabSilent"),
      /* 内容脚本自己给的拒绝原因（STALE / DISABLED / SECRET_FIELD / NO_TARGET）：
       * 界面据此如实说明「为什么没执行」，不拿一句笼统的「页面没响应」糊过去。 */
      reason: res.reason || "",
      code: status,
      status,
    };
  }
  return { ok: false, level: "bridge", detail: t("net.adminTabSilent"), code: 0, status: 0 };
}

/* ---------- 直连（扩展 token） ---------- */

async function direct(method, path, body, token, deviceId, signal) {
  const headers = { Accept: "application/json" };
  if (body !== undefined && body !== null) headers["Content-Type"] = "application/json";
  if (deviceId) headers["x-superbrain-device"] = deviceId;
  if (token) headers.Authorization = `Bearer ${token}`;
  let res;
  try {
    res = await fetch(`${API}${path}`, {
      method,
      headers,
      credentials: "include",
      signal,
      body: body === undefined || body === null ? undefined : JSON.stringify(body),
    });
  } catch (err) {
    if (signal && signal.aborted) return { ok: false, aborted: true };
    return { ok: false, level: "network", detail: t("net.gatewayUnreachable"), code: 0, status: 0 };
  }
  if (!res.ok) {
    let parsed = {};
    try { parsed = (await res.json()) || {}; } catch { parsed = {}; }
    return {
      ok: false,
      level: levelOfStatus(res.status, parsed.code),
      code: res.status,
      status: res.status,
      detail: parsed.error || parsed.detail || t("net.serverReturned", { status: res.status }),
    };
  }
  try {
    return { ok: true, data: await res.json() };
  } catch {
    return { ok: false, level: "server", detail: t("net.unparsable"), code: 0, status: 0 };
  }
}

/**
 * call(method, path, body, opts)
 *   path 相对 /api/superbrain，例如 "/status/series?hours=24"
 *   opts.signal 可选（AbortSignal）
 * 返回 { ok:true, data } 或 { ok:false, level, detail, code, status }（与侧栏 api() 同形）。
 */
export async function call(method, path, body, opts) {
  const o = opts || {};
  const upper = String(method || "GET").toUpperCase();
  const clean = String(path || "");
  const route = bridgeRoute(upper, clean);
  const token = await readToken();

  if (token) {
    const deviceId = await readDeviceId();
    const res = await direct(upper, clean, body, token, deviceId, o.signal);
    if (res.ok) return res;
    // token 失效时回落管理台同源代跑：与侧栏 refresh() 同一口径，不假装在线。
    if (route && (res.status === 401 || res.status === 403)) {
      return bridge(route.type, bridgePayload(route, body), o.signal);
    }
    return res;
  }
  if (!route) {
    return { ok: false, level: "bridge", detail: t("net.bridgeUnsupported"), code: 0, status: 0 };
  }
  return bridge(route.type, bridgePayload(route, body), o.signal);
}

/** 站点级只读端点（不在 /api/superbrain 下，例如 /api/version）。 */
export async function siteJson(path) {
  try {
    const res = await fetch(`${SITE}${path}`, { headers: { Accept: "application/json" } });
    if (!res.ok) return null;
    return await res.json();
  } catch {
    return null;
  }
}

/* ---------- 响应归一化 ----------
 * /extension/status（token）与 /status（管理台同源会话）字段名不同，这里统一成一套。 */
export function normalizeStatus(raw) {
  const d = raw || {};
  const ks = d.kill_switch || {};
  const mail = d.mail || {};
  const alerts = (Array.isArray(d.alerts) ? d.alerts : []).filter((a) => a && !a.acknowledged_at);
  const timeline = Array.isArray(d.abnormal_timeline) ? d.abnormal_timeline : [];
  return {
    alerts_unacknowledged: typeof d.alerts_unacknowledged === "number" ? d.alerts_unacknowledged : alerts.length,
    due_escalations: typeof d.due_escalations === "number" ? d.due_escalations : 0,
    kill_switch_mode: d.kill_switch_mode || ks.mode || "",
    defense_effective_mode: d.defense_effective_mode || "",
    mail_delivers: typeof d.mail_delivers === "boolean" ? d.mail_delivers : mail.delivers_mail === true,
    recent_alerts: alerts.length ? alerts : (Array.isArray(d.recent_alerts) ? d.recent_alerts : []),
    timeline: timeline.length ? timeline : (Array.isArray(d.timeline) ? d.timeline : []),
    probes: Array.isArray(d.probes) ? d.probes : [],
  };
}
