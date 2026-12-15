/* Marguerite 超脑 · 后台（service worker）
 *
 * 职责：定时拉状态与告警 → 写缓存 + 角标 + 桌面通知；能力开关与通知策略存**同一处**
 * （``sb.capabilities``），行为可解释：
 *  - 静默时段只压桌面通知，状态缓存与角标照常如实更新；
 *  - 重复告警去重按「告警 id + 类别」记在 ``sb.notifiedAlertIds``，可关；
 *  - 到期待升级的告警单独走升级通知（与普通告警通知分开去重）；
 *  - 网关不可达时保留最后已知状态并标 ``connected=false``，不显示成已连接。
 *
 * 鉴权口径不变：带扩展 token 就走 ``/extension/status``，否则走管理台同源会话。
 */
(() => {
  "use strict";

  /* 词条表与侧栏 / 设置页共用：service worker 里用 importScripts 载入，
   * 页面环境（夹具把本文件注入设置页时）已经由 <script> 载入过。 */
  if (typeof importScripts === "function" && typeof self.SB_I18N === "undefined") {
    importScripts("i18n.js");
  }
  const t = (key, vars) => (self.SB_I18N ? self.SB_I18N.t(key, vars) : key);

  const API = "https://marguerite.gxggm.com/api/superbrain";
  const ADMIN_URL = "https://marguerite.gxggm.com/admin/?view=guardian";

  const CAP_KEY = "sb.capabilities";
  const CACHE_KEY = "sb.cache";
  const DEVICE_KEY = "sb.deviceId";
  const AUDIT_KEY = "sb.localAudit";
  const NOTIFIED_KEY = "sb.notifiedAlertIds";
  const BACKOFF_KEY = "sb.heartbeatBackoff";
  const TOKEN_KEY = "sb.sessionToken";
  const TOKEN_LOCAL = "sb.tokenLocal";

  const HEARTBEAT = "sb-heartbeat";
  const HEARTBEAT_MINUTES = 1;
  const BACKOFF_BASE_MS = 60000;
  const BACKOFF_MAX_MS = 600000;
  const AUDIT_LIMIT = 500;
  const NOTIFIED_LIMIT = 200;
  const MAX_NOTIFICATIONS_PER_POLL = 3;

  /* 能力开关与通知策略同一处存储：改一个地方，行为跟着走。 */
  const DEFAULT_CAPABILITIES = {
    observe: true,
    notify: true,
    trigger: false,
    draftFix: true,
    killSwitch: false,
    quietHours: { enabled: false, start: "23:00", end: "07:00" },
    dedupe: true,
    escalateNotify: true,
  };

  const EMPTY_CACHE = {
    status: null,
    alerts: [],
    escalations: [],
    approvals: [],
    timeline: [],
    lastOkAt: null,
    connected: false,
  };

  /* ---------- 存储 ---------- */

  async function getCaps() {
    const stored = (await chrome.storage.local.get(CAP_KEY))[CAP_KEY];
    const caps = { ...DEFAULT_CAPABILITIES, ...(stored || {}) };
    caps.quietHours = { ...DEFAULT_CAPABILITIES.quietHours, ...((stored || {}).quietHours || {}) };
    return caps;
  }

  async function setCaps(caps) {
    await chrome.storage.local.set({ [CAP_KEY]: caps });
  }

  async function getCache() {
    return (await chrome.storage.local.get(CACHE_KEY))[CACHE_KEY] || { ...EMPTY_CACHE };
  }

  async function setCache(cache) {
    await chrome.storage.local.set({ [CACHE_KEY]: cache });
  }

  async function deviceId() {
    const stored = (await chrome.storage.local.get(DEVICE_KEY))[DEVICE_KEY];
    if (typeof stored === "string" && stored.length > 0) return stored;
    const id = globalThis.crypto && globalThis.crypto.randomUUID
      ? globalThis.crypto.randomUUID()
      : `sb-${Date.now().toString(36)}-${Math.floor(Math.random() * 1e9).toString(36)}`;
    await chrome.storage.local.set({ [DEVICE_KEY]: id });
    return id;
  }

  async function pushAudit(entry) {
    const item = {
      ...entry,
      id: `local-${Date.now()}-${Math.floor(Math.random() * 1e6)}`,
      synced: entry.synced ?? false,
    };
    const list = (await chrome.storage.local.get(AUDIT_KEY))[AUDIT_KEY] || [];
    list.push(item);
    await chrome.storage.local.set({ [AUDIT_KEY]: list.slice(-AUDIT_LIMIT) });
    return item;
  }

  async function readAudit() {
    return ((await chrome.storage.local.get(AUDIT_KEY))[AUDIT_KEY] || []).slice().reverse();
  }

  async function readNotified() {
    return ((await chrome.storage.local.get(NOTIFIED_KEY))[NOTIFIED_KEY] || []).slice(-NOTIFIED_LIMIT);
  }

  async function writeNotified(list) {
    await chrome.storage.local.set({ [NOTIFIED_KEY]: list.slice(-NOTIFIED_LIMIT) });
  }

  /* token 优先读会话；会话没有才读磁盘副本（侧栏负责把旧副本迁回会话）。 */
  async function readToken() {
    try {
      const session = (await chrome.storage.session.get(TOKEN_KEY))[TOKEN_KEY];
      if (typeof session === "string" && session.length > 0) return session;
    } catch {}
    try {
      const local = (await chrome.storage.local.get(TOKEN_LOCAL))[TOKEN_LOCAL];
      return typeof local === "string" && local.length > 0 ? local : null;
    } catch {
      return null;
    }
  }

  /* ---------- 归一化 ---------- */

  const asObject = (value) => (value && typeof value === "object" ? value : {});
  const asNumber = (value) => (typeof value === "number" ? value : undefined);

  function severityOf(raw) {
    if (raw === "page") return "critical";
    if (raw === "ticket") return "warning";
    return "info";
  }

  function killSwitchNote(mode, stopped) {
    if (mode === "defense_stopped") return "自动防御已停：防御器处于 log_only（只记录、不响应）。";
    if (mode === "manual") return "已接管：之后所有动作都要操作人点确认。";
    if (stopped) return "自动防御已停（log_only）。";
    return "";
  }

  function normalizeStatus(raw) {
    const data = asObject(raw);
    const ks = asObject(data.kill_switch);
    const mode = typeof data.kill_switch_mode === "string"
      ? data.kill_switch_mode
      : (typeof ks.mode === "string" ? ks.mode : undefined);
    const stopped = ks.defense_stopped === true || mode === "defense_stopped"
      || mode === "manual" || data.defense_effective_mode === "log_only";
    return {
      overall: "unknown",
      probes: [],
      killSwitchOn: stopped,
      killSwitchMode: mode,
      killSwitchNote: killSwitchNote(mode, stopped),
      updatedAt: "",
      alertsUnacknowledged: asNumber(data.alerts_unacknowledged),
      abnormalTimeline: asNumber(data.abnormal_timeline),
      dueEscalations: asNumber(data.due_escalations),
    };
  }

  function normalizeAlert(raw) {
    const data = asObject(raw);
    const id = typeof data.key === "string" ? data.key : "";
    const rootCause = typeof data.root_cause === "string" ? data.root_cause : "";
    return {
      id,
      severity: severityOf(data.severity),
      title: typeof data.name === "string" ? data.name : "",
      summary: rootCause,
      createdAt: typeof data.created_at === "string" ? data.created_at : "",
      rootCause: rootCause || undefined,
      dedupKey: id || undefined,
      acknowledgedAt: typeof data.acknowledged_at === "string" ? data.acknowledged_at : undefined,
    };
  }

  function normalizeAlerts(raw) {
    const data = asObject(raw);
    const pick = (list) => (Array.isArray(list) ? list : [])
      .map(normalizeAlert)
      .filter((item) => item.id.length > 0 && !item.acknowledgedAt);
    return { alerts: pick(data.alerts), escalations: pick(data.due_escalations) };
  }

  /* ---------- 请求 ---------- */

  async function request(path, init, authMode = "session") {
    const headers = { Accept: "application/json" };
    if (init && init.body) headers["Content-Type"] = "application/json";
    try {
      headers["x-superbrain-device"] = await deviceId();
    } catch {}
    if (authMode === "token") {
      const token = await readToken();
      if (!token) {
        return { ok: false, error: t("bg.tokenMissing"), httpStatus: 401 };
      }
      headers.Authorization = `Bearer ${token}`;
    }
    let res;
    try {
      res = await fetch(`${API}${path}`, { ...(init || {}), headers, credentials: "include" });
    } catch (err) {
      return {
        ok: false,
        error: t("bg.network", { detail: err instanceof Error ? err.message : "fetch 失败" }),
      };
    }
    if (!res.ok) {
      if (res.status === 401 || res.status === 403) {
        return {
          ok: false,
          error: t("bg.unauthorized"),
          httpStatus: res.status,
        };
      }
      if (res.status === 404) return { ok: false, error: t("bg.notFound"), httpStatus: 404 };
      return { ok: false, error: t("bg.httpError", { status: res.status }), httpStatus: res.status };
    }
    try {
      return { ok: true, data: await res.json() };
    } catch {
      return { ok: false, error: t("bg.unparsable") };
    }
  }

  const api = {
    getStatus: async () => {
      const res = await readToken()
        ? await request("/extension/status", undefined, "token")
        : await request("/status", undefined, "session");
      return res.ok ? { ok: true, data: normalizeStatus(res.data) } : res;
    },
    getAlerts: async () => {
      const res = await request("/alerts", undefined, (await readToken()) ? "token" : "session");
      return res.ok ? { ok: true, data: normalizeAlerts(res.data) } : res;
    },
    setKillSwitch: async (on, reason = "") => request(
      on ? "/kill-switch/stop-defense" : "/kill-switch/resume",
      { method: "POST", body: JSON.stringify({ reason }) },
      (await readToken()) ? "token" : "session",
    ),
  };

  async function audit(action, target, detail) {
    const id = await deviceId();
    await pushAudit({
      at: new Date().toISOString(),
      actor: "extension",
      deviceId: id,
      action,
      target,
      detail,
      synced: false,
    });
  }

  /* ---------- 退避 ---------- */

  async function readBackoff() {
    const stored = (await chrome.storage.local.get(BACKOFF_KEY))[BACKOFF_KEY];
    return {
      failures: stored && typeof stored.failures === "number" ? stored.failures : 0,
      nextAttemptAt: stored && typeof stored.nextAttemptAt === "number" ? stored.nextAttemptAt : 0,
    };
  }

  async function clearBackoff() {
    await chrome.storage.local.remove(BACKOFF_KEY);
  }

  async function bumpBackoff() {
    const failures = (await readBackoff()).failures + 1;
    const span = Math.min(BACKOFF_MAX_MS, BACKOFF_BASE_MS * (2 ** (failures - 1)));
    const jitter = Math.floor(Math.random() * span * 0.25);
    await chrome.storage.local.set({
      [BACKOFF_KEY]: { failures, nextAttemptAt: Date.now() + span + jitter },
    });
  }

  /* ---------- 通知策略 ---------- */

  function parseClock(text) {
    const match = /^(\d{1,2}):(\d{2})$/.exec(String(text || "").trim());
    if (!match) return null;
    const hour = Number(match[1]);
    const minute = Number(match[2]);
    if (hour > 23 || minute > 59) return null;
    return hour * 60 + minute;
  }

  /* 静默时段跨零点也能判（23:00–07:00）；起止相同视为不静默，避免误配成全天。 */
  function inQuietHours(caps, now = new Date()) {
    const quiet = (caps && caps.quietHours) || {};
    if (!quiet.enabled) return false;
    const start = parseClock(quiet.start);
    const end = parseClock(quiet.end);
    if (start === null || end === null || start === end) return false;
    const current = now.getHours() * 60 + now.getMinutes();
    return start < end ? (current >= start && current < end) : (current >= start || current < end);
  }

  async function notify(state, caps) {
    // 通知标题按当前语言取：语言偏好可能在上次轮询之后才改。
    if (self.SB_I18N) await self.SB_I18N.ready();
    const notified = await readNotified();
    const seen = new Set(notified);
    const queue = [];
    const push = (key, id, title, message) => {
      if (caps.dedupe !== false && seen.has(key)) return;
      queue.push({ key, id, title, message });
    };

    if (caps.escalateNotify !== false) {
      for (const item of state.escalations || []) {
        push(`esc:${item.id}`, `sb-escalate-${item.id}`,
          t("bg.notifyEscalate", { title: item.title }), (item.summary || "").slice(0, 120));
      }
    }
    for (const item of state.alerts || []) {
      if (item.severity !== "critical") continue;
      push(`alert:${item.id}`, `sb-alert-${item.id}`,
        t("bg.notifyAlert", { title: item.title }), (item.summary || "").slice(0, 120));
    }

    const created = [];
    for (const item of queue.slice(0, MAX_NOTIFICATIONS_PER_POLL)) {
      try {
        await chrome.notifications.create(item.id, {
          type: "basic",
          iconUrl: chrome.runtime.getURL("icon/128.png"),
          title: item.title,
          message: item.message,
          priority: 2,
        });
        created.push(item.key);
      } catch (err) {
        console.error("[superbrain] 浏览器通知创建失败", item.id, err);
      }
    }
    if (created.length) await writeNotified([...notified, ...created]);
    return created;
  }

  /* ---------- 轮询 ---------- */

  async function setBadge(text) {
    try {
      await chrome.action.setBadgeText({ text });
      if (text) await chrome.action.setBadgeBackgroundColor({ color: "#b91c1c" });
    } catch {}
  }

  async function poll(force = false) {
    const cache = await getCache();
    const caps = await getCaps();
    if (!caps.observe) {
      const next = { ...cache, connected: false, lastError: t("bg.observeOff") };
      await setCache(next);
      await setBadge("");
      return next;
    }
    if (!force) {
      const backoff = await readBackoff();
      if (Date.now() < backoff.nextAttemptAt) return cache;
    }

    const [status, alerts] = await Promise.all([api.getStatus(), api.getAlerts()]);
    if (!status.ok) {
      await bumpBackoff();
      // 离线：保留最后已知状态，只把 connected 打成 false，绝不显示成已连接。
      const next = { ...cache, connected: false, lastError: status.error };
      await setCache(next);
      await setBadge("");
      return next;
    }
    await clearBackoff();

    const next = {
      status: status.data,
      alerts: alerts.ok ? alerts.data.alerts : cache.alerts,
      escalations: alerts.ok ? alerts.data.escalations : (cache.escalations || []),
      approvals: [],
      timeline: [],
      lastOkAt: new Date().toISOString(),
      connected: true,
      lastError: alerts.ok ? undefined : t("bg.alertsUnavailable", { error: alerts.error }),
    };
    await setCache(next);
    // 角标如实反映未确认告警数：与通知策略无关，静默时段也照常更新。
    await setBadge(next.alerts.length > 0 ? String(next.alerts.length) : "");
    if (caps.notify && !inQuietHours(caps)) await notify(next, caps);
    return next;
  }

  function capabilityBlock(caps, name) {
    return name === "killSwitch" && !caps.killSwitch ? t("bg.killSwitchOff") : null;
  }

  async function boot() {
    await chrome.alarms.create(HEARTBEAT, { periodInMinutes: HEARTBEAT_MINUTES });
    try {
      await chrome.sidePanel.setPanelBehavior({ openPanelOnActionClick: true });
    } catch (err) {
      console.error("[superbrain] 设置侧栏行为失败", err);
    }
    await poll(true);
  }

  async function onMessage(message, _sender, sendResponse) {
    try {
      switch (message.type) {
        case "sb:get-state":
          sendResponse({ state: await getCache() });
          break;
        case "sb:refresh":
          sendResponse({ state: await poll(true) });
          break;
        case "sb:kill-switch": {
          const blocked = capabilityBlock(await getCaps(), "killSwitch");
          if (blocked) { sendResponse({ ok: false, error: blocked }); break; }
          if (!message.confirmed) {
            sendResponse({ ok: false, needsConfirm: true, error: t("bg.needConfirm") });
            break;
          }
          const res = await api.setKillSwitch(
            message.enabled,
            message.enabled ? "扩展端开启 kill-switch（停自动防御）" : "扩展端关闭 kill-switch（恢复自动防御）",
          );
          await audit("kill-switch", "superbrain", message.enabled
            ? "开启 kill-switch：停掉全部自动防御（stop-defense → log_only）"
            : "关闭 kill-switch：恢复自动防御（resume）");
          sendResponse({ ok: res.ok, error: res.ok ? undefined : res.error });
          if (res.ok) await poll(true);
          break;
        }
        case "sb:get-audit-log":
          sendResponse({ entries: await readAudit() });
          break;
        case "sb:get-capabilities":
          sendResponse({ capabilities: await getCaps() });
          break;
        case "sb:set-capabilities":
          await setCaps(message.capabilities || {});
          await audit("set-capabilities", "extension", "更新能力开关与通知策略");
          sendResponse({ ok: true });
          await poll(true);
          break;
        default:
          sendResponse({ ok: false, error: t("bg.unknownMessage") });
      }
    } catch (err) {
      sendResponse({ ok: false, error: err instanceof Error ? err.message : t("bg.handlerFailed") });
    }
  }

  chrome.runtime.onInstalled.addListener(() => { void boot(); });
  chrome.runtime.onStartup.addListener(() => { void boot(); });
  chrome.alarms.onAlarm.addListener((alarm) => {
    if (alarm && alarm.name === HEARTBEAT) void poll();
  });
  chrome.notifications.onClicked.addListener(async (id) => {
    await chrome.notifications.clear(id);
    await chrome.tabs.create({ url: ADMIN_URL });
  });
  chrome.runtime.onMessage.addListener((message, sender, sendResponse) => {
    void onMessage(message, sender, sendResponse);
    return true;
  });

  void boot();
})();
