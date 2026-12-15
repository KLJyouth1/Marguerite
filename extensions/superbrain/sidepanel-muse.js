/* Marguerite 超脑 · 侧栏（Muse 形态）
 * 数据全部来自站点真实接口：token 走 /extension/status、/agent/chat、
 * /alerts、/alerts/digest、/alerts/{key}/acknowledge、
 * /alerts/{root_cause}/false-positive、/kill-switch/*；
 * 没有 token 时通过已登录的管理台页面代跑同请求。
 *
 * 本文件在既有能力之上补齐：
 *  - 动作审计回执（确认 / 误报 / kill-switch / 升级扫描 / 对话写动作统一走回执组件）；
 *  - 对话动作卡（只读动作由扩展执行并回填真实结果；写动作只出待批卡）；
 *  - 7 级错误分级（每级一句说明 + 一个下一步入口）；
 *  - 生成可停止、回答带可点来源；
 *  - 离线保留最后已知状态并标注「数据为 X 分钟前」。
 */
const API = "https://marguerite.gxggm.com/api/superbrain";
const SITE = "https://marguerite.gxggm.com";
const TOKEN_KEY = "sb.sessionToken";
const TOKEN_LOCAL = "sb.tokenLocal";
const DEVICE_KEY = "sb.deviceId";
const PERSIST_KEY = "sb.persistToken";
const CAP_KEY = "sb.capabilities";
const RECEIPT_KEY = "sb.receipts";
const LAST_KNOWN_KEY = "sb.lastKnown";
/* 回执条数上限固定为 20：本地只留最近 20 条，写满就丢最旧的。 */
const RECEIPT_LIMIT = 20;
/* 界面文案一律走词条表（i18n.js）：默认中文，可切英文。 */
const t = self.SB_I18N.t;

const el = (id) => document.getElementById(id);
const orb = el("orb");
const orbImg = el("orbImg");
const stateText = el("stateText");

let token = null;
let deviceId = "";
let status = null;
let busy = false;
let blinkTimer = null;
let alertFlash = false;
let tokenPersisted = false;
let legacyTokenMigrated = false;
let detailKey = null;

/* ---------- 形象：按状态换帧 + 动作 ---------- */
const FRAMES = {
  idle: "media/mallow-idle.png",
  blink: "media/mallow-blink.png",
  wave: "media/mallow-wave.png",
  alert: "media/mallow-alert.png",
};

function setOrbState(state) {
  orb.dataset.state = state;
  if (state === "offline") {
    orbImg.src = FRAMES.idle;
  } else if (state === "alert") {
    orbImg.src = FRAMES.alert;
  } else if (state === "working") {
    orbImg.src = FRAMES.wave;
  } else {
    orbImg.src = FRAMES.idle;
  }
}

/* 「减少动态效果」下不眨眼、不挥手：定时器照跑，但一帧都不换。 */
const reduceMotion = () =>
  Boolean(self.matchMedia && self.matchMedia("(prefers-reduced-motion: reduce)").matches);

function startBlink() {
  if (blinkTimer) clearInterval(blinkTimer);
  const tick = () => {
    if (reduceMotion()) return;
    const s = orb.dataset.state;
    if (s === "ok" || s === "working") {
      orbImg.src = FRAMES.blink;
      setTimeout(() => {
        if (orb.dataset.state === "ok") orbImg.src = FRAMES.idle;
        else if (orb.dataset.state === "working") orbImg.src = FRAMES.wave;
      }, 260);
    }
  };
  blinkTimer = setInterval(tick, 4200);
}

function waveOnce() {
  if (reduceMotion()) return;
  const prev = orb.dataset.state;
  setOrbState("working");
  orbImg.src = FRAMES.wave;
  setTimeout(() => setOrbState(prev === "alert" ? "alert" : "ok"), 1200);
}

/* ---------- 存储 ---------- */
/* ---------- 存储 ----------
 * token 默认**只**放 chrome.storage.session：关掉浏览器即失效，磁盘上不留副本。
 * 「记住这台设备」是显式开关（sb.persistToken），开了才写 storage.local。
 * 旧版本无条件落盘：读到这种副本时，本次会话继续可用，但立刻把磁盘副本删掉。 */
async function loadToken() {
  try {
    const s = await chrome.storage.session.get(TOKEN_KEY);
    if (typeof s[TOKEN_KEY] === "string" && s[TOKEN_KEY]) return s[TOKEN_KEY];
  } catch {}
  try {
    const l = await chrome.storage.local.get([TOKEN_LOCAL, PERSIST_KEY]);
    tokenPersisted = l[PERSIST_KEY] === true;
    const stored = typeof l[TOKEN_LOCAL] === "string" ? l[TOKEN_LOCAL] : "";
    if (!stored) return null;
    if (tokenPersisted) return stored;
    try { await chrome.storage.session.set({ [TOKEN_KEY]: stored }); } catch {}
    await chrome.storage.local.remove(TOKEN_LOCAL);
    legacyTokenMigrated = true;
    return stored;
  } catch {}
  return null;
}

async function saveToken(value, persist) {
  const clean = value || "";
  try { await chrome.storage.session.set({ [TOKEN_KEY]: clean }); } catch {}
  try {
    if (clean && persist) {
      await chrome.storage.local.set({ [TOKEN_LOCAL]: clean, [PERSIST_KEY]: true });
      tokenPersisted = true;
    } else {
      await chrome.storage.local.remove(TOKEN_LOCAL);
      await chrome.storage.local.set({ [PERSIST_KEY]: false });
      tokenPersisted = false;
    }
  } catch {}
  token = clean || null;
}

function tokenLine() {
  if (!token) return t("token.device", { id: deviceId });
  const mode = tokenPersisted ? t("token.persisted") : t("token.session");
  const migrated = legacyTokenMigrated ? t("token.migrated") : "";
  return t("token.line", { id: deviceId, mode, migrated });
}

async function getDeviceId() {
  try {
    const l = await chrome.storage.local.get(DEVICE_KEY);
    if (typeof l[DEVICE_KEY] === "string" && l[DEVICE_KEY]) return l[DEVICE_KEY];
    const id = crypto.randomUUID ? crypto.randomUUID() : `sb-${Date.now().toString(36)}`;
    await chrome.storage.local.set({ [DEVICE_KEY]: id });
    return id;
  } catch { return ""; }
}

/* ---------- 错误分级（7 级） ----------
 * 每级一句说明 + 一个下一步入口；七级文案互不相同，不许用同一句笼统文案盖住多级。
 * 文案按词条键存、渲染时才取值：切换语言后已渲染的入口不会停在旧语言。 */
const ERROR_LEVELS = {
  unauthenticated: { kind: "open", url: `${SITE}/account/?mode=login&next=%2Fadmin%2Flogin` },
  forbidden: { kind: "open", url: `${SITE}/admin/?view=guardian` },
  network: { kind: "retry" },
  bridge: { kind: "open", url: `${SITE}/admin/` },
  ratelimit: { kind: "retry" },
  model: { kind: "open", url: `${SITE}/admin/?view=guardian` },
  server: { kind: "retry" },
};

function errorMeta(level) {
  const name = ERROR_LEVELS[level] ? level : "server";
  const base = ERROR_LEVELS[name];
  return {
    level: name,
    title: t(`err.${name}.title`),
    text: t(`err.${name}.text`),
    action: { kind: base.kind, label: t(`err.${name}.action`), url: base.url },
  };
}

function levelOfStatus(status, bodyCode) {
  if (status === 401) return "unauthenticated";
  if (status === 403) return "forbidden";
  if (status === 429) return "ratelimit";
  const code = String(bodyCode || "");
  if ((status === 502 || status === 503) && code.startsWith("MODEL_")) return "model";
  return "server";
}

function errorCardHtml(res, retryOp) {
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

/* 最近一次错误卡的入参留在内存里：切换语言时原样重画，不重新发请求。 */
let lastErrorBox = null;

function showError(box, res, retryOp) {
  if (!box) return;
  lastErrorBox = { box, res, retryOp };
  box.hidden = false;
  box.className = "err-card";
  box.setAttribute("data-level", (res && res.level) || "server");
  box.innerHTML = errorCardHtml(res, retryOp);
}

function hideError(box) {
  if (!box) return;
  if (lastErrorBox && lastErrorBox.box === box) lastErrorBox = null;
  box.hidden = true;
  box.innerHTML = "";
  box.removeAttribute("data-level");
}

function appendErrorBubble(res, retryOp) {
  const div = document.createElement("div");
  div.className = "err-card";
  div.setAttribute("data-level", (res && res.level) || "server");
  div.innerHTML = errorCardHtml(res, retryOp);
  el("thread").appendChild(div);
  el("thread").scrollTop = el("thread").scrollHeight;
  return div;
}

/* ---------- 请求 ---------- */
async function api(path, opts = {}) {
  const headers = { Accept: "application/json" };
  if (opts.body) headers["Content-Type"] = "application/json";
  if (deviceId) headers["x-superbrain-device"] = deviceId;
  if (token) headers.Authorization = `Bearer ${token}`;
  let res;
  try {
    res = await fetch(`${API}${path}`, { ...opts, headers, credentials: "include" });
  } catch (err) {
    if (opts.signal && opts.signal.aborted) return { ok: false, aborted: true };
    return { ok: false, level: "network", detail: t("net.gatewayUnreachable"), code: 0, status: 0 };
  }
  if (!res.ok) {
    let body = {};
    try { body = (await res.json()) || {}; } catch {}
    const level = levelOfStatus(res.status, body.code);
    return {
      ok: false,
      level,
      code: res.status,
      status: res.status,
      detail: body.error || body.detail || t("net.serverReturned", { status: res.status }),
    };
  }
  try {
    return { ok: true, data: await res.json() };
  } catch {
    return { ok: false, level: "server", detail: t("net.unparsable"), code: 0, status: 0 };
  }
}

/* 通过已登录的管理台页面代跑请求：扩展自己跨源拿不到 cookie，
 * 页面里的同源 fetch 才带得上会话与多因子状态。 */
async function pageBridge(type, payload, signal) {
  if (signal && signal.aborted) return { ok: false, aborted: true };
  let tabs = [];
  try {
    tabs = await chrome.tabs.query({ url: `${SITE}/admin/*` });
  } catch {
    return { ok: false, level: "bridge", detail: t("net.tabListFailed"), code: 0, status: 0 };
  }
  if (!tabs.length) {
    return { ok: false, level: "bridge", detail: t("net.noAdminTab"), code: 0, status: 0 };
  }
  for (const t of tabs) {
    const res = await new Promise((resolve) => {
      let settled = false;
      const finish = (value) => { if (!settled) { settled = true; resolve(value); } };
      if (signal) signal.addEventListener("abort", () => finish(null), { once: true });
      try {
        chrome.tabs.sendMessage(t.id, { type, ...(payload || {}) }, (r) => {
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
    const detail = status
      ? t("net.adminReturned", { status })
      : t("net.adminTabSilent");
    return { ok: false, level, detail, code: status, status };
  }
  return { ok: false, level: "bridge", detail: t("net.adminTabSilent"), code: 0, status: 0 };
}

/* ---------- 渲染 ---------- */
/* /status 与会话态的字段名和扩展口径不同，这里统一 */
function normalizeSessionStatus(d) {
  d = d || {};
  const ks = d.kill_switch || {};
  const mail = d.mail || {};
  const alerts = (d.alerts || []).filter((a) => !a.acknowledged_at).slice(-8).reverse();
  const timeline = (d.abnormal_timeline || []).slice(-6).map((e) => ({
    service: e.service, status: e.status, created_at: e.created_at,
  }));
  return {
    alerts_unacknowledged: typeof d.alerts_unacknowledged === "number"
      ? d.alerts_unacknowledged : alerts.length,
    due_escalations: typeof d.due_escalations === "number" ? d.due_escalations : 0,
    kill_switch_mode: d.kill_switch_mode || ks.mode || "",
    defense_effective_mode: d.defense_effective_mode || "",
    mail_delivers: typeof d.mail_delivers === "boolean"
      ? d.mail_delivers : mail.delivers_mail === true,
    recent_alerts: alerts.length ? alerts : (d.recent_alerts || []),
    timeline: timeline.length ? timeline : (d.timeline || []),
    probes: d.probes || [],
  };
}

function fmtTime(iso) {
  if (!iso) return "";
  const d = new Date(iso);
  if (isNaN(d)) return iso;
  const p = (n) => String(n).padStart(2, "0");
  return `${d.getMonth() + 1}/${d.getDate()} ${p(d.getHours())}:${p(d.getMinutes())}`;
}

/* 状态行按词条键记录：切换语言时能原样重画。 */
let stateKey = "state.connecting";
let stateVars = null;
let stateKind = "";

function renderStateLine() {
  stateText.className = "state" + (stateKind ? ` is-${stateKind}` : "");
  stateText.innerHTML = `<span class="pulse"></span>${t(stateKey, stateVars)}`;
}

function setStateLine(key, vars, kind) {
  stateKey = key;
  stateVars = vars || null;
  stateKind = kind || "";
  renderStateLine();
}

/* 页脚同样按词条键记录：切换语言时能原样重画。 */
let footNote = { key: "common.dash", vars: null, suffix: "" };

function renderFootNote() {
  el("footNote").textContent = t(footNote.key, footNote.vars) + footNote.suffix;
}

function setFootNote(key, vars, suffix) {
  footNote = { key, vars: vars || null, suffix: suffix || "" };
  renderFootNote();
}

/* 身份行与设备行同样按词条键记录：切换语言时能原样重画。 */
let authNote = { key: "settings.authLine", vars: null };
let deviceMode = "token";

function renderAuthLine() {
  const node = el("authLine");
  if (node) node.textContent = t(authNote.key, authNote.vars);
}

function setAuthLine(key, vars) {
  authNote = { key, vars: vars || null };
  renderAuthLine();
}

function renderDeviceLine() {
  if (deviceMode === "copied") el("deviceLine").textContent = t("token.copied", { id: deviceId });
  else if (deviceMode === "manual") el("deviceLine").textContent = t("token.copyManual", { id: deviceId });
  else el("deviceLine").textContent = tokenLine();
}

function renderAlerts(list) {
  const box = el("alertList");
  if (!list || !list.length) {
    box.innerHTML = `<div class="empty">${escapeHtml(t("list.empty"))}</div>`;
    return;
  }
  box.innerHTML = list.map((a) => {
    const sev = a.severity || "info";
    const key = a.key || a.dedupKey || "";
    const rootCause = a.root_cause || a.rootCause || key;
    const title = a.name || a.title || t("list.untitled");
    return `<div class="item is-clickable" data-key="${escapeHtml(key)}">
      <span class="sev ${sev}"></span>
      <div><div class="t" role="button" tabindex="0" data-detail-open="${escapeHtml(key)}">${escapeHtml(title)}</div>
      <div class="d">${escapeHtml(String(a.root_cause || a.summary || "").slice(0, 160))}</div>
      <div class="d">${fmtTime(a.created_at)}${a.acknowledged_at ? escapeHtml(t("list.acked")) : ""}${escapeHtml(t("list.hint"))}</div>
      ${key ? `<div class="acts">
        <button type="button" class="mini" data-ack="${escapeHtml(key)}">${escapeHtml(t("list.ack"))}</button>
        <button type="button" class="mini danger" data-fp="${escapeHtml(rootCause)}">${escapeHtml(t("list.falsePositive"))}</button>
      </div>` : ""}</div>
    </div>`;
  }).join("");
}

/* ---------- 告警下钻 ----------
 * 详情全部来自既有只读端点：GET /alerts（告警全量 + 异常时间线证据 + 误报记录）。
 * 规则诊断 POST /diagnose 只认 owner 会话，所以固定走管理台同源代跑。 */
function severityLabel(sev) {
  const key = {
    critical: "sev.critical", page: "sev.page", ticket: "sev.ticket",
    warning: "sev.warning", info: "sev.info",
  }[sev];
  return key ? t(key) : sev || "";
}

function alertKeyOf(a) {
  return (a && (a.key || a.dedupKey)) || "";
}

function findAlert(key) {
  if (!status) return null;
  const pools = [status.recent_alerts || [], status.alerts || []];
  for (const pool of pools) {
    const hit = pool.find((a) => alertKeyOf(a) === key);
    if (hit) return hit;
  }
  return null;
}

async function fetchAlertContext() {
  const res = token ? await api("/alerts") : await pageBridge("sb:page-alerts");
  return res.ok ? (res.data || {}) : null;
}

function detailHtml(alert, ctx) {
  const key = alertKeyOf(alert);
  const rootCause = alert.root_cause || alert.rootCause || "";
  const delivery = [alert.delivered_via, alert.delivery_reason].filter(Boolean).join(" · ");
  const ack = alert.acknowledged_at
    ? t("detail.acked", { time: fmtTime(alert.acknowledged_at) })
    : t("detail.unacked");
  return `
    <div class="detail__head">
      <button type="button" class="btn" data-detail-back>${escapeHtml(t("detail.back"))}</button>
      <span class="sev ${alert.severity || "info"}"></span>
      <b>${escapeHtml(alert.name || alert.title || t("detail.untitled"))}</b>
    </div>
    <div class="detail__meta">${escapeHtml(alert.service || "")} · ${escapeHtml(alert.env || "")}/${escapeHtml(alert.region || "")} · ${escapeHtml(severityLabel(alert.severity))} · ${escapeHtml(t("detail.owner", { owner: alert.owner || "noah" }))}</div>
    <div class="detail__sec"><b>${escapeHtml(t("detail.rootCause"))}</b><p>${escapeHtml(rootCause || t("detail.rootCauseMissing"))}</p></div>
    <div class="detail__sec"><b>${escapeHtml(t("detail.runbook"))}</b><p>${escapeHtml(alert.runbook || t("detail.runbookMissing"))}</p></div>
    <div class="detail__sec"><b>${escapeHtml(t("detail.delivery"))}</b><p>${escapeHtml(delivery || t("detail.deliveryMissing"))} · ${escapeHtml(t("detail.suppressed", { n: Number(alert.suppressed_count || 0) }))} · ${escapeHtml(ack)}</p></div>
    <div class="detail__sec"><b>${escapeHtml(t("detail.sameRoot", { n: ctx.sameRoot.length }))}</b>${
      ctx.sameRoot.length
        ? `<ul>${ctx.sameRoot.slice(-6).map((a) => `<li>${escapeHtml(a.name || "")} · ${fmtTime(a.created_at)}${a.acknowledged_at ? escapeHtml(t("list.acked")) : ""}</li>`).join("")}</ul>`
        : `<p>${escapeHtml(t("detail.sameRootEmpty"))}</p>`}</div>
    <div class="detail__sec"><b>${escapeHtml(t("detail.timeline", { n: ctx.timeline.length }))}</b>${
      ctx.timeline.length
        ? `<ul>${ctx.timeline.slice(-6).map((e) => `<li>${escapeHtml(e.status || "")} · ${fmtTime(e.created_at)}<br />${escapeHtml(String(e.evidence || "").slice(0, 200))}</li>`).join("")}</ul>`
        : `<p>${escapeHtml(t("detail.timelineEmpty"))}</p>`}</div>
    <div class="detail__sec"><b>${escapeHtml(t("detail.falsePositives", { n: ctx.falsePositives.length }))}</b>${
      ctx.falsePositives.length
        ? `<ul>${ctx.falsePositives.slice(-5).map((e) => `<li>${fmtTime(e.at)} · ${escapeHtml(e.by || "")} · ${escapeHtml(e.from_severity || "")}→${escapeHtml(e.to_severity || "")}${e.note ? ` · ${escapeHtml(e.note)}` : ""}</li>`).join("")}</ul>`
        : `<p>${escapeHtml(t("detail.falsePositivesEmpty"))}</p>`}</div>
    ${ctx.full ? "" : `<div class="detail__note">${escapeHtml(t("detail.readonlyNote"))}</div>`}
    <div class="row-actions">
      <button type="button" class="mini" data-ack="${escapeHtml(key)}">${escapeHtml(t("list.ack"))}</button>
      <button type="button" class="mini danger" data-fp="${escapeHtml(rootCause)}">${escapeHtml(t("list.falsePositive"))}</button>
      <button type="button" class="mini" data-diagnose="${escapeHtml(key)}">${escapeHtml(t("detail.diagnose"))}</button>
    </div>
    <div class="detail__diag" id="diagBox"></div>`;
}

async function openAlertDetail(key, opts) {
  if (!key) return;
  detailKey = key;
  const box = el("alertDetail");
  el("alertList").hidden = true;
  box.hidden = false;
  box.innerHTML = `<div class="empty">${escapeHtml(t("detail.loading"))}</div>`;

  const context = await fetchAlertContext();
  const alerts = (context && context.alerts) || [];
  const alert = alerts.find((a) => alertKeyOf(a) === key) || findAlert(key);
  if (!alert) {
    box.innerHTML = `<div class="empty">${escapeHtml(t("detail.gone"))}<div class="row-actions"><button type="button" class="btn" data-detail-back>${escapeHtml(t("detail.backPlain"))}</button></div></div>`;
    return;
  }
  const rootCause = alert.root_cause || alert.rootCause || "";
  box.innerHTML = detailHtml(alert, {
    full: Boolean(context),
    sameRoot: alerts.filter((a) => (a.root_cause || a.rootCause || "") === rootCause && alertKeyOf(a) !== key),
    timeline: ((context && context.abnormal_timeline) || []).filter((e) => e.service === alert.service),
    falsePositives: ((context && context.false_positive_log) || []).filter((e) => (e.root_cause || "") === rootCause),
  });
  // 用户主动打开时才把焦点搬进详情；刷新带出来的详情不抢焦点。
  if (opts && opts.focus) {
    const back = box.querySelector("[data-detail-back]");
    if (back) back.focus();
  }
}

function closeAlertDetail() {
  const key = detailKey;
  detailKey = null;
  el("alertDetail").hidden = true;
  el("alertDetail").innerHTML = "";
  el("alertList").hidden = false;
  // 焦点回到刚才那一行标题，键盘用户不用从头 Tab 一遍。
  if (key) {
    const opener = document.querySelector(`[data-detail-open="${CSS.escape(String(key))}"]`);
    if (opener) opener.focus();
  }
}

async function runDiagnose(key) {
  const box = el("diagBox");
  if (!box) return;
  box.innerHTML = escapeHtml(t("diag.running"));
  const alert = findAlert(key) || {};
  const res = await pageBridge("sb:page-diagnose", {
    errorText: `${alert.service || ""} ${alert.root_cause || alert.rootCause || ""}`.trim(),
  });
  if (!res.ok) {
    box.innerHTML = `<div class="err-card" data-level="${escapeHtml(res.level || "bridge")}">${errorCardHtml(res, "refresh")}</div>`;
    return;
  }
  const d = res.data || {};
  const steps = Array.isArray(d.verify_steps) ? d.verify_steps.slice(0, 5) : [];
  box.innerHTML = `<b>${escapeHtml(t("diag.title"))}</b>
    <div>${escapeHtml(t("diag.verdict", { verdict: String(d.verdict || t("diag.undetermined")) }))}${d.confidence ? ` · ${escapeHtml(t("diag.confidence", { confidence: String(d.confidence) }))}` : ""}</div>
    ${d.fingerprint ? `<div>${escapeHtml(t("diag.fingerprint", { fingerprint: String(d.fingerprint) }))}</div>` : ""}
    ${steps.length ? `<ul>${steps.map((s) => `<li>${escapeHtml(String(s))}</li>`).join("")}</ul>` : ""}`;
}

function renderTimeline(list) {
  const box = el("timeline");
  if (!list || !list.length) { box.innerHTML = `<div class="empty">${escapeHtml(t("timeline.empty"))}</div>`; return; }
  box.innerHTML = list.map((p) => `<div class="item">
      <span class="sev ${p.status === "ok" ? "info" : "warning"}"></span>
      <div><div class="t">${escapeHtml(p.service || t("timeline.probe"))}</div>
      <div class="d">${escapeHtml(p.status || "")} ${fmtTime(p.created_at)}</div></div>
    </div>`).join("");
}

function escapeHtml(s) {
  return String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}

function setMetrics(st) {
  const ks = st.kill_switch_mode || "";
  const defenseOff = ks === "defense_stopped" || ks === "manual" || st.defense_effective_mode === "log_only";
  el("sumAlerts").textContent = String(Number(st.alerts_unacknowledged || 0));
  el("sumDue").textContent = String(Number(st.due_escalations || 0));
  el("sumKs").textContent = defenseOff ? t("metric.logOnly") : t("metric.online");
  el("sumMail").textContent = st.mail_delivers ? t("metric.mailOn") : t("metric.mailOff");
}

/* ---------- 待升级 ----------
 * /status 只给计数；清单来自 GET /alerts 的 due_escalations（与计数同源）。
 * 计数 > 0 才多打一次请求，平时不增加负载。 */
async function renderDueSection(dueCount, offline) {
  const box = el("dueList");
  if (!box) return;
  if (offline) {
    box.innerHTML = `<div class="empty">${escapeHtml(t("list.dueOffline"))}</div>`;
    return;
  }
  if (!dueCount) {
    box.innerHTML = `<div class="empty">${escapeHtml(t("list.dueEmpty"))}</div>`;
    return;
  }
  const context = await fetchAlertContext();
  const due = (context && context.due_escalations) || [];
  if (!due.length) {
    box.innerHTML = `<div class="empty">${escapeHtml(t("list.dueUnreadable", { n: dueCount }))}</div>`;
    return;
  }
  box.innerHTML = due.map((a) => {
    const key = alertKeyOf(a);
    return `<div class="item is-clickable" data-key="${escapeHtml(key)}">
      <span class="sev ${a.severity || "info"}"></span>
      <div><div class="t" role="button" tabindex="0" data-detail-open="${escapeHtml(key)}">${escapeHtml(a.name || t("list.dueUntitled"))}</div>
      <div class="d">${escapeHtml(String(a.root_cause || "").slice(0, 160))}</div>
      <div class="d">${fmtTime(a.created_at)}${escapeHtml(t("list.dueHint"))}</div></div>
    </div>`;
  }).join("");
}

/* ---------- 系统体检（只读） ----------
 * 维护 / 完整性 / 名册三个端点都只认 owner 会话，所以固定走管理台同源代跑；
 * 读不到时如实说明，不假装有数据。版本端点是公开的，直接取。 */
function summarize(v) {
  if (v === null || v === undefined) return t("common.dash");
  if (typeof v === "boolean") return v ? t("common.yes") : t("common.no");
  if (typeof v === "number" || typeof v === "string") return String(v);
  if (Array.isArray(v)) return t("common.items", { n: v.length });
  if (typeof v === "object") {
    return Object.entries(v).map(([k, x]) => `${k}=${summarize(x)}`).join(" · ").slice(0, 160);
  }
  return String(v);
}

function lockedHtml() {
  return `<div>${escapeHtml(t("system.locked"))}</div>`;
}

function setCard(id, html) {
  const card = el(id);
  const body = card && card.querySelector(".row-note");
  if (body) body.innerHTML = html;
}

/* 维护卡字段来自 app.state.superbrain["maintenance"]，目前只接了备份策略；
 * 其余键原样显示，不替接线方猜字段名。 */
const MAINT_LABELS = { backup_policy: "maint.backupPolicy" };

function renderMaintenanceCard(data) {
  const d = data || {};
  if (d.status && d.status !== "已接通") return `<div>${escapeHtml(d.note || d.status)}</div>`;
  const rows = Object.entries(d)
    .filter(([k]) => k !== "status")
    .map(([k, v]) => `<div class="kv"><span>${escapeHtml(MAINT_LABELS[k] ? t(MAINT_LABELS[k]) : k)}</span><b>${escapeHtml(summarize(v))}</b></div>`)
    .join("");
  return rows || `<div>${escapeHtml(t("maint.empty"))}</div>`;
}

function renderIntegrityCard(d) {
  const data = d || {};
  if (data.status !== "已接通") return `<div>${escapeHtml(data.reason || data.status || t("integrity.notConnected"))}</div>`;
  const modified = data.modified || [];
  const added = data.added || [];
  const removed = data.removed || [];
  const diffs = modified.length + added.length + removed.length;
  const list = [
    ...modified.slice(0, 5).map((p) => `<li>${escapeHtml(t("integrity.modified", { path: p }))}</li>`),
    ...added.slice(0, 3).map((p) => `<li>${escapeHtml(t("integrity.added", { path: p }))}</li>`),
    ...removed.slice(0, 3).map((p) => `<li>${escapeHtml(t("integrity.removed", { path: p }))}</li>`),
  ].join("");
  return `<div class="kv"><span>${escapeHtml(t("integrity.result"))}</span><b>${escapeHtml(data.clean ? t("integrity.clean") : t("integrity.diff", { n: diffs }))}</b></div>
    <div class="kv"><span>${escapeHtml(t("integrity.counts"))}</span><b>${Number(data.total_baseline || 0)} / ${Number(data.total_current || 0)}</b></div>
    <div class="kv"><span>${escapeHtml(t("integrity.commit"))}</span><b>${escapeHtml(String(data.baseline_commit_sha || "unknown").slice(0, 12))}</b></div>
    <div class="kv"><span>${escapeHtml(t("integrity.checkedAt"))}</span><b>${escapeHtml(fmtTime(data.checked_at) || t("common.dash"))}</b></div>
    ${list ? `<ul class="diff">${list}</ul>` : ""}`;
}

function renderAgentsCard(list) {
  const rows = Array.isArray(list) ? list : [];
  if (!rows.length) return `<div>${escapeHtml(t("agents.empty"))}</div>`;
  return rows.map((a) => `<div class="agent">
      <div class="agent__head"><b>${escapeHtml(a.name || a.id || "")}</b><span class="tag">${escapeHtml(a.status || t("agents.notConnected"))}</span></div>
      <div class="agent__duty">${escapeHtml(String(a.duty || "").slice(0, 90))}</div>
    </div>`).join("");
}

async function loadVersion() {
  try {
    const res = await fetch(`${SITE}/api/version`, { headers: { Accept: "application/json" } });
    if (!res.ok) return null;
    return await res.json();
  } catch { return null; }
}

async function loadSystem() {
  const note = el("sysNote");
  if (note) note.textContent = t("system.loading");
  const [maint, integ, agents] = await Promise.all([
    pageBridge("sb:page-maintenance"),
    pageBridge("sb:page-integrity"),
    pageBridge("sb:page-agents"),
  ]);
  const locked = !maint.ok && !integ.ok && !agents.ok;
  if (note) {
    note.textContent = locked ? t("system.locked") : t("system.readonlyNote");
  }
  setCard("cardMaintenance", maint.ok ? renderMaintenanceCard(maint.data) : lockedHtml());
  setCard("cardIntegrity", integ.ok ? renderIntegrityCard(integ.data) : lockedHtml());
  setCard("cardAgents", agents.ok ? renderAgentsCard(agents.data) : lockedHtml());
  const v = await loadVersion();
  const line = el("sysVersion");
  if (line) {
    line.textContent = v
      ? t("system.version", {
        version: v.version || "unknown",
        commit: String(v.commit_sha || "unknown").slice(0, 12),
        build: v.build_time || "unknown",
      })
      : t("system.versionUnreadable");
  }
}

/* ---------- 最后已知状态（离线用） ---------- */
async function saveLastKnown(data) {
  try {
    await chrome.storage.local.set({ [LAST_KNOWN_KEY]: { status: data, at: new Date().toISOString() } });
  } catch {}
}

async function loadLastKnown() {
  try {
    const raw = (await chrome.storage.local.get(LAST_KNOWN_KEY))[LAST_KNOWN_KEY];
    return raw && raw.status ? raw : null;
  } catch { return null; }
}

function minutesSince(iso) {
  const at = new Date(iso).getTime();
  if (!isFinite(at)) return 0;
  return Math.max(0, Math.round((Date.now() - at) / 60000));
}

/* ---------- 拉状态 ---------- */
function renderStatus(data, offline) {
  const unacked = Number(data.alerts_unacknowledged || 0);
  const alerts = data.recent_alerts || (data.alerts || []).slice().reverse();
  const ksMode = data.kill_switch_mode || (data.kill_switch && data.kill_switch.mode) || "";
  const defenseOff = ksMode === "defense_stopped" || ksMode === "manual" || data.defense_effective_mode === "log_only";

  renderAlerts(alerts.filter((a) => !a.acknowledged_at));
  renderTimeline(data.timeline || data.abnormal_timeline || []);
  setMetrics(data);
  void renderDueSection(Number(data.due_escalations || 0), offline);

  el("ksLine").textContent = defenseOff
    ? t("status.defenseOff", { mode: ksMode || "log_only" })
    : t("status.defenseOn");
  return { unacked, defenseOff };
}

/* 离线：保留最后已知状态并标注「数据为 X 分钟前」，绝不显示成已连接。 */
let offlineState = null;

async function renderOffline(res, opts = {}) {
  offlineState = { res, opts };
  const level = res.level || "server";
  const meta = errorMeta(level);
  const last = await loadLastKnown();
  setOrbState("offline");
  showError(el("errBox"), res, "refresh");
  if (last && last.status) {
    renderStatus(last.status, true);
    setStateLine("state.offline", { n: minutesSince(last.at) }, "bad");
    setFootNote("status.offlineFoot", {
      title: meta.title,
      detail: res.detail || meta.text,
      time: fmtTime(last.at),
    });
  } else {
    renderAlerts([]);
    renderTimeline([]);
    el("dueList").innerHTML = `<div class="empty">${escapeHtml(t("common.dash"))}</div>`;
    setStateLine(`err.${meta.level}.title`, null, "bad");
    setFootNote(`err.${meta.level}.text`, null, res.detail ? ` · ${res.detail}` : "");
  }
  if (opts.tokenInvalid) {
    setFootNote(footNote.key, footNote.vars, `${footNote.suffix}${t("net.reissueHint")}`);
  }
  const authLine = el("authLine");
  if (authLine) setAuthLine("settings.authLine");
  if (detailKey) closeAlertDetail();
}

async function refresh(showSpinner = true) {
  if (busy) return;
  busy = true;
  if (showSpinner) setOrbState("connecting");

  let res = token ? await api("/extension/status") : { ok: false, code: 0, level: "bridge", detail: "" };
  let viaSession = false;
  if (!token || res.code === 401 || res.code === 403) {
    const bridged = await pageBridge("sb:page-status");
    if (bridged.ok) {
      res = { ok: true, data: normalizeSessionStatus(bridged.data) };
      viaSession = true;
      if (!res.data.recent_alerts.length && res.data.alerts_unacknowledged > 0) {
        const bridgedAlerts = await pageBridge("sb:page-alerts");
        if (bridgedAlerts.ok) {
          res.data.recent_alerts = (bridgedAlerts.data.alerts || [])
            .filter((a) => !a.acknowledged_at).slice(-8).reverse();
        }
      }
    } else if (token) {
      // token 失效且管理台登录态也用不了：按错误分级如实说，不假装在线。
      await renderOffline({ ...res, detail: res.detail || t("net.tokenInvalid") }, { tokenInvalid: true });
      busy = false;
      return;
    } else {
      res = bridged;
    }
  }
  if (!res.ok) {
    await renderOffline(res);
    busy = false;
    return;
  }

  status = res.data;
  offlineState = null;
  const { unacked } = renderStatus(status, false);
  await saveLastKnown(status);
  hideError(el("errBox"));

  if (unacked > 0) {
    alertFlash = true;
    setOrbState("alert");
    setStateLine("state.connectedPending", { n: unacked }, "bad");
  } else {
    alertFlash = false;
    setOrbState("ok");
    setStateLine("state.connected", null, "ok");
  }
  setFootNote(
    token ? "status.lastSyncToken" : "status.lastSyncSession",
    { time: new Date().toLocaleTimeString("zh-CN", { hour12: false }) },
  );
  setAuthLine(
    viaSession ? "status.authSession" : "status.authToken",
    { id: deviceId ? deviceId.slice(0, 8) : "" },
  );
  // 详情开着时跟着刷新（确认 / 误报之后状态要立刻变）。
  if (detailKey) void openAlertDetail(detailKey);
  busy = false;
}

/* ---------- 动作审计回执 ----------
 * 四类动作（确认 / 误报 / kill-switch / 升级扫描）与对话写动作卡统一走这里：
 * 回执含 动作、对象、时间、操作人、结果；同一「动作 + 对象」只留一条，
 * 重试复用同一条并累加尝试次数，不重复计数。 */
function actorLabel() {
  return token
    ? t("actor.token", { id: (deviceId || "").slice(0, 8) })
    : t("actor.session");
}

async function loadReceipts() {
  try {
    const raw = (await chrome.storage.local.get(RECEIPT_KEY))[RECEIPT_KEY];
    if (!Array.isArray(raw)) return [];
    // 读的时候也按上限裁一次：旧版本或异常写入的超长清单不许把界面撑爆。
    return raw.slice(-RECEIPT_LIMIT);
  } catch { return []; }
}

async function saveReceipts(list) {
  const trimmed = list.slice(-RECEIPT_LIMIT);
  try { await chrome.storage.local.set({ [RECEIPT_KEY]: trimmed }); } catch {}
  return trimmed;
}

function receiptKey(action, target) {
  return `${action}|${target || ""}`;
}

/* 回执的动作名按词条重取：切换语言后旧回执的标题也跟着变，
 * 落盘里的 actionLabel 只当未知动作的兜底。 */
const RECEIPT_ACTION_KEYS = {
  ack: "action.ack",
  "false-positive": "action.falsePositive",
  "kill-switch-stop": "action.killSwitchStop",
  "kill-switch-resume": "action.killSwitchResume",
  escalate: "action.escalate",
};

function receiptLabel(r) {
  const action = String(r.action || "");
  if (RECEIPT_ACTION_KEYS[action]) return t(RECEIPT_ACTION_KEYS[action]);
  if (action.startsWith("write:")) return t("action.writeCard", { type: action.slice(6) });
  return r.actionLabel || action;
}

/* 固定对象的回执（自动防御 / 到期待升级）按词条重取，其余按落盘里的原样显示。 */
function receiptTarget(r) {
  const key = { defense: "action.targetDefense", due: "action.targetDue" }[r.target];
  if (key) return t(key);
  return r.targetLabel || t("receipt.noTarget");
}

function renderReceipts(list) {
  const box = el("receiptList");
  if (!box) return;
  if (!list.length) {
    box.innerHTML = `<div class="empty">${escapeHtml(t("approvals.receiptsEmpty"))}</div>`;
    return;
  }
  box.innerHTML = list.slice().reverse().map((r) => {
    const cls = r.result === "ok" ? "ok" : r.result === "noop" ? "noop" : "bad";
    const resultText = r.result === "ok" ? t("receipt.ok") : r.result === "noop" ? t("receipt.noop") : t("receipt.failed");
    return `<div class="item receipt" data-receipt="${escapeHtml(r.id)}" data-action="${escapeHtml(r.action)}" data-result="${escapeHtml(r.result)}">
      <span class="sev ${cls}"></span>
      <div>
        <div class="t">${escapeHtml(receiptLabel(r))}</div>
        <div class="d">${escapeHtml(t("receipt.target"))}${escapeHtml(receiptTarget(r))}</div>
        <div class="d">${escapeHtml(t("receipt.time"))}${escapeHtml(fmtTime(r.at))}</div>
        <div class="d">${escapeHtml(t("receipt.actor"))}${escapeHtml(r.actor || "")}</div>
        <div class="d">${escapeHtml(t("receipt.result"))}${escapeHtml(resultText)}${r.attempts > 1 ? escapeHtml(t("receipt.attempts", { n: r.attempts })) : ""}${r.summary ? ` · ${escapeHtml(r.summary)}` : ""}</div>
        ${r.reason ? `<div class="d">${escapeHtml(t("receipt.reason"))}${escapeHtml(r.reason)}</div>` : ""}
        ${r.result === "failed" ? `<div class="acts"><button type="button" class="mini" data-retry="${escapeHtml(r.id)}">${escapeHtml(t("receipt.retry"))}</button></div>` : ""}
      </div>
    </div>`;
  }).join("");
}

function writeEvidenceSummary(ev) {
  if (!ev || !ev.kind) return "";
  if (ev.kind === "alert_acknowledged") return t("evidence.alertAcked", { time: fmtTime(ev.acknowledged_at) });
  if (ev.kind === "defense_mode_changed") {
    return t("evidence.defenseChanged", { from: ev.previous_mode || "?", to: ev.mode_after || "?" });
  }
  if (ev.kind === "files_deleted") {
    return t("evidence.filesDeleted", { count: Number(ev.deleted_count || 0), bytes: Number(ev.freed_bytes || 0) });
  }
  return String(ev.kind);
}

/* 写动作成功路径必须带外部副作用证据；只有回读、没证据的一律记「未变更」。 */
function judgeWriteEvidence(res) {
  const ev = (res && res.data && res.data.evidence) || null;
  if (!ev || !ev.kind) {
    return { result: "noop", reason: t("evidence.missing") };
  }
  if (ev.kind === "noop") return { result: "noop", reason: ev.reason || t("evidence.noop") };
  return { result: "ok", summary: writeEvidenceSummary(ev) };
}

function actionSpec(action, target) {
  switch (action) {
    case "ack":
      return {
        action, actionLabel: t("action.ack"), target, targetLabel: target,
        exec: () => (token
          ? api(`/alerts/${encodeURIComponent(target)}/acknowledge`, { method: "POST" })
          : pageBridge("sb:page-ack", { key: target })),
        judge: (res) => {
          const alert = (res && res.data && res.data.alert) || {};
          return alert.acknowledged_at
            ? { result: "ok", summary: t("action.ackSummary", { time: fmtTime(alert.acknowledged_at) }) }
            : { result: "noop", reason: t("action.ackNoTime") };
        },
      };
    case "false-positive":
      // 发给服务端的 note / reason 是审计载荷，不随界面语言变。
      return {
        action, actionLabel: t("action.falsePositive"), target, targetLabel: target,
        exec: () => (token
          ? api(`/alerts/${encodeURIComponent(target)}/false-positive`, {
              method: "POST", body: JSON.stringify({ note: "扩展端标记误报" }),
            })
          : pageBridge("sb:page-false-positive", { rootCause: target, note: "扩展端标记误报" })),
        judge: (res) => {
          const entry = (res && res.data && res.data.false_positive) || {};
          return entry.root_cause
            ? { result: "ok", summary: t("action.fpSummary", { from: entry.from_severity || "?", to: entry.to_severity || "?" }) }
            : { result: "noop", reason: t("action.fpNoEntry") };
        },
      };
    case "kill-switch-stop":
    case "kill-switch-resume": {
      const on = action === "kill-switch-stop";
      const reason = on ? "扩展端暂停自动防御" : "扩展端恢复自动防御";
      return {
        action, actionLabel: on ? t("action.killSwitchStop") : t("action.killSwitchResume"),
        target: "defense", targetLabel: t("action.targetDefense"),
        exec: () => (token
          ? api(on ? "/kill-switch/stop-defense" : "/kill-switch/resume", {
              method: "POST", body: JSON.stringify({ reason }),
            })
          : pageBridge("sb:page-kill-switch", { on, reason })),
        judge: (res) => {
          const data = (res && res.data) || {};
          return data.changed === true
            ? { result: "ok", summary: t("action.ksSummary", { mode: data.mode || "" }) }
            : { result: "noop", reason: data.detail || t("action.ksNoop") };
        },
      };
    }
    case "escalate":
      return {
        action, actionLabel: t("action.escalate"), target: "due", targetLabel: t("action.targetDue"),
        exec: () => pageBridge("sb:page-escalate-due"),
        judge: (res) => {
          const items = (res && res.data && res.data.escalated) || [];
          if (!items.length) return { result: "noop", reason: t("action.escalateNone") };
          const sent = items.filter((i) => i.delivered).length;
          return { result: "ok", summary: t("action.escalateSummary", { total: items.length, sent }) };
        },
      };
    default: {
      if (!action.startsWith("write:")) return null;
      const type = action.slice(6);
      return {
        action, actionLabel: t("action.writeCard", { type }), target, targetLabel: target || t("action.noTarget"),
        exec: () => pageBridge("sb:page-action-write", {
          action: type,
          target,
          reason: "对话动作卡人工确认",
          // 审批人由服务端按已认证身份推导：扩展不传 approvedBy，也不能代他人审批。
          confirmed: true,
        }),
        judge: judgeWriteEvidence,
      };
    }
  }
}

async function runAction(spec) {
  if (!spec) return { ok: false, entry: null, res: { level: "server", detail: t("action.unknown") } };
  let list = await loadReceipts();
  const key = receiptKey(spec.action, spec.target);
  let entry = list.find((r) => receiptKey(r.action, r.target) === key);
  if (!entry) {
    entry = {
      id: `${spec.action}-${Date.now().toString(36)}`,
      action: spec.action,
      actionLabel: spec.actionLabel,
      target: spec.target || "",
      targetLabel: spec.targetLabel || spec.target || "—",
      at: new Date().toISOString(),
      actor: actorLabel(),
      result: "pending",
      reason: "",
      summary: "",
      attempts: 0,
    };
    list.push(entry);
  }
  entry.attempts += 1;
  entry.at = new Date().toISOString();
  entry.actor = actorLabel();
  entry.result = "pending";
  entry.reason = "";
  entry.summary = "";
  list = await saveReceipts(list);
  renderReceipts(list);

  let res;
  try {
    res = await spec.exec();
  } catch (err) {
    res = { ok: false, level: "server", detail: err && err.message ? err.message : String(err) };
  }

  if (!res || !res.ok) {
    const meta = errorMeta((res && res.level) || "server");
    entry.result = "failed";
    entry.reason = `${meta.title}：${(res && res.detail) || ""}`;
  } else {
    const judged = spec.judge ? spec.judge(res) : { result: "ok", summary: "" };
    entry.result = judged.result;
    entry.summary = judged.summary || "";
    entry.reason = judged.reason || "";
  }
  list = await saveReceipts(list);
  renderReceipts(list);
  return { ok: entry.result !== "failed", entry, res };
}

async function retryReceipt(id) {
  const list = await loadReceipts();
  const entry = list.find((r) => r.id === id);
  if (!entry) return;
  const spec = actionSpec(entry.action, entry.target);
  if (!spec) {
    bubble(t("receipt.unknownAction"), "sys");
    return;
  }
  // 重试复用同一对象：同一条回执、同一目标，不新增第二条。
  const outcome = await runAction({ ...spec, target: entry.target, targetLabel: entry.targetLabel });
  if (!outcome.ok) showError(el("errBox"), outcome.res, "refresh");
  await refresh(false);
}

/* ---------- 告警动作 ---------- */
async function ackAlert(key) {
  if (!key) return;
  setOrbState("working");
  const outcome = await runAction(actionSpec("ack", key));
  if (!outcome.ok) showError(el("errBox"), outcome.res, "refresh");
  await refresh(false);
}

async function markFalsePositive(rootCause) {
  if (!rootCause) return;
  if (!confirm(t("confirm.falsePositive"))) return;
  setOrbState("working");
  const outcome = await runAction(actionSpec("false-positive", rootCause));
  if (!outcome.ok) showError(el("errBox"), outcome.res, "refresh");
  await refresh(false);
}

/* 最近一次升级扫描的结果留在内存里：切换语言时原样重画，不再触发第二次扫描。 */
let lastEscalateItems = null;

function renderEscalate(items) {
  const box = el("escalateBox");
  const list = Array.isArray(items) ? items : [];
  box.innerHTML = list.length
    ? `<b>${escapeHtml(t("escalate.scanned", { n: list.length }))}</b><ul>${list.slice(0, 6).map((r) =>
        `<li>${escapeHtml(r.alert_key || "")} · ${escapeHtml(r.action || "")} · ${r.delivered ? escapeHtml(t("escalate.sent")) : escapeHtml(r.reason || t("escalate.unsent"))}</li>`).join("")}</ul>`
    : `<b>${escapeHtml(t("escalate.done"))}</b><div>${escapeHtml(t("escalate.none"))}</div>`;
}

async function escalateDue() {
  const box = el("escalateBox");
  box.hidden = false;
  box.innerHTML = escapeHtml(t("escalate.running"));
  const outcome = await runAction(actionSpec("escalate", "due"));
  if (!outcome.ok) {
    lastEscalateItems = null;
    box.innerHTML = `<b>${escapeHtml(t("escalate.failed"))}</b><div>${escapeHtml((outcome.res && outcome.res.detail) || t("escalate.needAdmin"))}</div>`;
    showError(el("errBox"), outcome.res, "escalate");
    return;
  }
  lastEscalateItems = ((outcome.res && outcome.res.data && outcome.res.data.escalated) || []);
  renderEscalate(lastEscalateItems);
  refresh(false);
}

/* 最近一次晨报数据留在内存里：切换语言时原样重画，不再多打一次接口。 */
let lastDigestData = null;

function renderDigest(d) {
  const box = el("digestBox");
  const data = d || {};
  const items = (data.items || []).slice(0, 8).map((a) =>
    `<li>${escapeHtml(a.name || t("digest.alert"))} · ${escapeHtml(a.severity || "info")} · ${fmtTime(a.created_at)}</li>`
  ).join("");
  box.innerHTML = `<b>${escapeHtml(t("digest.title"))}</b>
    <div>${escapeHtml(t("digest.counts", {
      alerts: Number(data.unacknowledged || 0),
      due: Number(data.due_escalations || 0),
      suppressed: Number(data.suppressed_duplicates || 0),
      timeline: Number(data.abnormal_timeline || 0),
      feedback: Number(data.false_positive_feedback || 0),
    }))}</div>
    ${items ? `<ul>${items}</ul>` : `<div>${escapeHtml(t("digest.empty"))}</div>`}
    <div style="margin-top:6px;color:var(--muted,#8d8d99);font-size:11px">${escapeHtml(t("digest.generatedAt", { time: fmtTime(data.generated_at) }))}</div>`;
}

async function loadDigest() {
  const box = el("digestBox");
  box.hidden = false;
  box.innerHTML = escapeHtml(t("digest.loading"));
  const res = token ? await api("/alerts/digest") : await pageBridge("sb:page-digest");
  if (!res.ok) {
    lastDigestData = null;
    box.innerHTML = `<div class="err-card" data-level="${escapeHtml(res.level || "server")}">${errorCardHtml(res, "digest")}</div>`;
    return;
  }
  lastDigestData = res.data || {};
  renderDigest(lastDigestData);
}

/* ---------- 对话 ---------- */

/* 回复的轻量结构化渲染：把模型的纯文本变成块，不再是整段文字墙。
 * 只认三种结构，其余一律按行原样成段（内容全部走 textContent，不注入 HTML）：
 *  - 连续「- / • / ·」行合并成 <ul><li>；
 *  - 「下一步：」开头的行单独成 .next 动作行；
 *  - 首行「结论短语 — 正文」的结论短语（≤24 字）加粗。
 * 中英文同规则（词条里「下一步」对应 Next step）。 */
const BULLET_LINE = /^[-•·]\s+(.+)$/;
const NEXT_LINE = /^(?:下一步|Next steps?|下一步动作)\s*[:：]\s*(.*)$/i;
const VERDICT_LINE = /^([^—\n]{2,24})\s*—\s*(.+)$/;

function renderRich(node, text) {
  const lines = String(text).split(/\r?\n/);
  let list = null;
  const flushList = () => { if (list) { node.appendChild(list); list = null; } };
  lines.forEach((raw, index) => {
    const line = raw.trim();
    if (!line) { flushList(); return; }
    const bullet = line.match(BULLET_LINE);
    if (bullet) {
      if (!list) list = document.createElement("ul");
      const li = document.createElement("li");
      li.textContent = bullet[1];
      list.appendChild(li);
      return;
    }
    flushList();
    const div = document.createElement("div");
    const next = line.match(NEXT_LINE);
    if (next) {
      div.className = "next";
      div.textContent = line;
      node.appendChild(div);
      return;
    }
    const verdict = index === 0 ? line.match(VERDICT_LINE) : null;
    if (verdict) {
      const b = document.createElement("b");
      // [^—\n] 字符类含空格，贪婪匹配会把破折号前的空格吞进结论短语，必须 trim。
      b.textContent = verdict[1].trim();
      div.appendChild(b);
      div.appendChild(document.createTextNode(` — ${verdict[2]}`));
    } else {
      div.textContent = line;
    }
    node.appendChild(div);
  });
  flushList();
}

function bubble(text, cls) {
  const div = document.createElement("div");
  div.className = `msg ${cls}`;
  if (cls === "ai") {
    div.classList.add("rich");
    renderRich(div, text);
  } else {
    div.textContent = text;
  }
  el("thread").appendChild(div);
  el("thread").scrollTop = el("thread").scrollHeight;
  return div;
}

function buildHero() {
  const hero = document.createElement("div");
  hero.className = "hero";
  hero.innerHTML = `<img src="media/mallow-wave.png" alt="" />
    <p>${t("chat.hero")}</p>`;
  return hero;
}

function renderHero() {
  const thread = el("thread");
  thread.innerHTML = "";
  thread.appendChild(buildHero());
}

/* 切换语言时只换掉问候卡，不动已经落地的对话气泡（对话内容不是界面文案）。 */
function refreshHero() {
  const thread = el("thread");
  const old = thread.querySelector(".hero");
  if (old) old.replaceWith(buildHero());
}

/* 动作白名单在扩展侧再判一遍：服务端把写动作标成只读也不认。 */
const READ_ACTION_KEYS = {
  run_probe: "card.read.run_probe",
  check_integrity: "card.read.check_integrity",
  check_maintenance: "card.read.check_maintenance",
  list_roster: "card.read.list_roster",
};
const WRITE_ACTION_KEYS = {
  ack_alert: "card.write.ack_alert",
  stop_defense: "card.write.stop_defense",
  cleanup: "card.write.cleanup",
};

function cardLabel(type, kind) {
  const key = kind === "write" ? WRITE_ACTION_KEYS[type] : READ_ACTION_KEYS[type];
  return key ? t(key) : "";
}

const chatCards = new Map();
let cardSeq = 0;

function actionCardHtml(card, cardId) {
  // 白名单内的动作一律用词条表的名字：服务端给的 label 只当兜底。
  const label = cardLabel(card.type, card.kind) || card.label || card.type;
  if (card.kind === "write") {
    return `<div class="act-card is-pending" data-card="${cardId}" data-kind="write" data-type="${escapeHtml(card.type)}" data-state="pending">
      <div class="act-card__head"><span class="tag">${escapeHtml(t("card.tagPending"))}</span>${escapeHtml(label)}</div>
      <div class="act-card__impact">${escapeHtml(t("card.impact", { impact: card.impact || t("card.impactUnknown") }))}</div>
      ${card.target ? `<div class="act-card__note">${escapeHtml(t("card.target", { target: card.target }))}</div>` : ""}
      <div class="act-card__note">${escapeHtml(t("card.noWriteYet"))}</div>
      <div class="act-card__note">${escapeHtml(t("card.ownerApproves"))}</div>
      <div class="row-actions">
        <button type="button" class="mini danger" data-card-confirm="${cardId}">${escapeHtml(t("card.confirm"))}</button>
        <button type="button" class="mini" data-card-cancel="${cardId}">${escapeHtml(t("card.cancel"))}</button>
      </div>
      <div class="act-card__result" data-card-result></div>
    </div>`;
  }
  return `<div class="act-card is-read" data-card="${cardId}" data-kind="read" data-type="${escapeHtml(card.type)}" data-state="ready">
    <div class="act-card__head"><span class="tag">${escapeHtml(t("card.tagRead"))}</span>${escapeHtml(label)}</div>
    <div class="act-card__note">${escapeHtml(t("card.readNote"))}</div>
    <div class="row-actions"><button type="button" class="mini" data-card-run="${cardId}">${escapeHtml(t("card.run"))}</button></div>
    <div class="act-card__result" data-card-result></div>
  </div>`;
}

function appendActionCards(cards) {
  const thread = el("thread");
  (cards || []).forEach((raw) => {
    const type = String((raw && raw.type) || "");
    const isRead = Object.prototype.hasOwnProperty.call(READ_ACTION_KEYS, type);
    const isWrite = Object.prototype.hasOwnProperty.call(WRITE_ACTION_KEYS, type);
    if (!isRead && !isWrite) return; // 不认识的动作一律不渲染，更不会执行
    const card = {
      type,
      kind: isWrite ? "write" : "read",
      label: raw.label || "",
      target: raw.target || "",
      impact: raw.impact || "",
    };
    const cardId = `card-${++cardSeq}`;
    chatCards.set(cardId, card);
    const holder = document.createElement("div");
    holder.innerHTML = actionCardHtml(card, cardId);
    thread.appendChild(holder.firstElementChild);
  });
  thread.scrollTop = thread.scrollHeight;
}

function renderActionResult(payload) {
  const result = (payload && payload.result) || {};
  const lines = [];
  if (Array.isArray(result.probes)) {
    result.probes.forEach((p) => lines.push(`${p.name}：${p.ok ? t("result.reachable") : t("result.unreachable")}（${p.detail || ""}）`));
  } else if (Array.isArray(result.agents)) {
    result.agents.forEach((a) => lines.push(`${a.name || a.id}：${a.status || t("result.notConnected")}`));
  } else if (result.status) {
    lines.push(t("result.status", { status: result.status }));
    if (result.clean !== undefined && result.clean !== null) {
      lines.push(t("result.clean", { value: result.clean ? t("common.yes") : t("common.no") }));
    }
    ["modified", "added", "removed"].forEach((k) => {
      if (Array.isArray(result[k]) && result[k].length) lines.push(`${k}：${t("common.items", { n: result[k].length })}`);
    });
    Object.keys(result)
      .filter((k) => !["status", "clean", "modified", "added", "removed", "reason", "note"].includes(k))
      .forEach((k) => lines.push(`${k}：${summarize(result[k])}`));
  } else {
    lines.push(summarize(result));
  }
  return lines.length
    ? `<ul>${lines.map((line) => `<li>${escapeHtml(String(line).slice(0, 220))}</li>`).join("")}</ul>`
    : `<div>${escapeHtml(t("result.empty"))}</div>`;
}

function appendResultBubble(card, payload) {
  const div = document.createElement("div");
  div.className = "msg result";
  div.setAttribute("data-real", "1");
  div.setAttribute("data-action", card.type);
  div.innerHTML = `<span class="tag">${escapeHtml(t("result.measured"))}</span>${escapeHtml(cardLabel(card.type, card.kind) || card.label || card.type)}
    <div class="act-card__result">${renderActionResult(payload)}</div>`;
  el("thread").appendChild(div);
  el("thread").scrollTop = el("thread").scrollHeight;
  return div;
}

async function runReadCard(cardId) {
  const card = chatCards.get(cardId);
  if (!card) return;
  const box = document.querySelector(`[data-card="${cardId}"] [data-card-result]`);
  if (box) box.textContent = t("card.running");
  const res = await pageBridge("sb:page-action-read", { action: card.type, target: card.target });
  if (!res.ok) {
    card.error = res;
    if (box) {
      box.innerHTML = `<div class="err-card" data-level="${escapeHtml(res.level || "server")}">${errorCardHtml(res, "refresh")}</div>`;
    }
    return;
  }
  if (box) box.textContent = t("card.readDone");
  const cardEl = document.querySelector(`[data-card="${cardId}"]`);
  if (cardEl) cardEl.setAttribute("data-state", "done");
  appendResultBubble(card, res.data || {});
}

function cancelCard(cardId) {
  const cardEl = document.querySelector(`[data-card="${cardId}"]`);
  if (!cardEl) return;
  cardEl.setAttribute("data-state", "cancelled");
  const actions = cardEl.querySelector(".row-actions");
  if (actions) actions.remove();
  const box = cardEl.querySelector("[data-card-result]");
  if (box) box.textContent = t("card.cancelled");
}

async function confirmWriteCard(cardId) {
  const card = chatCards.get(cardId);
  if (!card) return;
  const label = cardLabel(card.type, card.kind) || card.label || card.type;
  const tip = card.type === "cleanup"
    ? t("card.confirmCleanup")
    : t("card.confirmGeneric", { label, impact: card.impact || t("card.impactUnknown") });
  if (!confirm(tip)) return;
  const box = document.querySelector(`[data-card="${cardId}"] [data-card-result]`);
  if (box) box.textContent = t("card.running");
  const outcome = await runAction(actionSpec(`write:${card.type}`, card.target));
  const cardEl = document.querySelector(`[data-card="${cardId}"]`);
  if (!outcome.ok) {
    card.error = outcome.res || { level: "server" };
    if (box) {
      box.innerHTML = `<div class="err-card" data-level="${escapeHtml((outcome.res && outcome.res.level) || "server")}">${errorCardHtml(outcome.res, "refresh")}</div>`;
    }
    if (cardEl) cardEl.setAttribute("data-state", "failed");
    await refresh(false);
    return;
  }
  card.error = null;
  const text = outcome.entry.result === "ok"
    ? t("card.done", { summary: outcome.entry.summary || "" })
    : t("card.noop", { reason: outcome.entry.reason || "" });
  if (box) box.textContent = text;
  if (cardEl) cardEl.setAttribute("data-state", outcome.entry.result);
  await refresh(false);
}

function appendSources(sources) {
  const list = (sources || []).filter(
    (s) => s && typeof s.href === "string" && s.href.startsWith("/") && !s.href.startsWith("//"),
  );
  if (!list.length) return;
  const div = document.createElement("div");
  div.className = "src";
  div.innerHTML = `<span class="tag">${escapeHtml(t("sources.tag"))}</span>${list
    .map((s) => `<button type="button" class="mini" data-src="${escapeHtml(s.href)}">${escapeHtml(s.label || s.href)}</button>`)
    .join("")}`;
  el("thread").appendChild(div);
  el("thread").scrollTop = el("thread").scrollHeight;
}

let chatBusy = false;
let chatAbort = null;
let chatPending = null;
let lastUserText = "";

async function sendMessage(text) {
  if (!text || !text.trim() || chatBusy) return;
  chatBusy = true;
  lastUserText = text;
  el("chatInput").disabled = true;
  el("sendBtn").disabled = true;
  el("stopBtn").hidden = false;
  bubble(text, "me");
  chatPending = bubble(t("chat.pending"), "ai");
  setOrbState("working");
  chatAbort = new AbortController();
  const res = token
    ? await api("/agent/chat", {
        method: "POST",
        body: JSON.stringify({ message: text }),
        signal: chatAbort.signal,
      })
    : await pageBridge("sb:page-chat", { message: text }, chatAbort.signal);
  const aborted = Boolean(res && res.aborted);
  chatAbort = null;
  chatBusy = false;
  el("chatInput").disabled = false;
  el("sendBtn").disabled = false;
  el("stopBtn").hidden = true;
  // 不留悬挂的「…」气泡；已经落地的内容原样保留。
  if (chatPending) { chatPending.remove(); chatPending = null; }
  if (aborted) {
    bubble(t("chat.stopped"), "sys");
    return;
  }
  if (res.ok) {
    const data = res.data || {};
    bubble(data.reply || t("chat.empty"), "ai");
    appendActionCards(data.actions);
    appendSources(data.sources);
  } else {
    appendErrorBubble(res, "chat");
  }
  refresh(false);
}

function stopGeneration() {
  if (chatAbort) chatAbort.abort();
}

function retryOp(op) {
  if (op === "digest") { loadDigest(); return; }
  if (op === "escalate") { escalateDue(); return; }
  if (op === "chat") { if (lastUserText) sendMessage(lastUserText); return; }
  refresh(true);
}

/* ---------- 通知策略（与能力开关存同一处） ---------- */
async function loadCaps() {
  try {
    const cap = (await chrome.storage.local.get(CAP_KEY))[CAP_KEY] || {};
    const quiet = cap.quietHours || {};
    el("capObserve").checked = cap.observe !== false;
    el("capNotify").checked = cap.notify !== false;
    el("quietEnabled").checked = quiet.enabled === true;
    el("quietStart").value = quiet.start || "23:00";
    el("quietEnd").value = quiet.end || "07:00";
    el("dedupe").checked = cap.dedupe !== false;
    el("escalateNotify").checked = cap.escalateNotify !== false;
    const line = el("notifyLine");
    if (line) {
      const quietText = el("quietEnabled").checked
        ? t("policy.quiet", { start: el("quietStart").value, end: el("quietEnd").value })
        : t("policy.quietOff");
      line.textContent = `${quietText} · ${el("dedupe").checked ? t("policy.dedupeOn") : t("policy.dedupeOff")} · ${el("escalateNotify").checked ? t("policy.escalateOn") : t("policy.escalateOff")}`;
    }
  } catch {}
}

async function savePolicy() {
  await setCaps({
    quietHours: {
      enabled: el("quietEnabled").checked,
      start: el("quietStart").value || "23:00",
      end: el("quietEnd").value || "07:00",
    },
    dedupe: el("dedupe").checked,
    escalateNotify: el("escalateNotify").checked,
  });
  await loadCaps();
}

/* ---------- 切换语言 ----------
 * 静态节点由词条表重画；已经渲染出来的动态区块按内存里的数据原样重画，
 * 不重新发请求、不重新触发动作（升级扫描、对话、详情都只读缓存）。 */
function refreshChatCards() {
  document.querySelectorAll("#thread [data-card]").forEach((node) => {
    const cardId = node.getAttribute("data-card");
    const card = chatCards.get(cardId);
    if (!card) return;
    const current = node.getAttribute("data-state");
    const oldResult = node.querySelector("[data-card-result]");
    const resultText = oldResult ? oldResult.textContent : "";
    const hadActions = Boolean(node.querySelector(".row-actions"));
    const holder = document.createElement("div");
    holder.innerHTML = actionCardHtml(card, cardId);
    const fresh = holder.firstElementChild;
    fresh.setAttribute("data-state", current);
    const box = fresh.querySelector("[data-card-result]");
    if (box) {
      // 失败卡按存下来的入参重画（文案跟着语言走）；其余原样搬回结果区的文字。
      if (card.error) {
        box.innerHTML = `<div class="err-card" data-level="${escapeHtml(card.error.level || "server")}">${errorCardHtml(card.error, "refresh")}</div>`;
      } else if (resultText) {
        box.textContent = resultText;
      }
    }
    if (!hadActions) {
      const actions = fresh.querySelector(".row-actions");
      if (actions) actions.remove();
    }
    node.replaceWith(fresh);
  });
}

function rerenderForLanguage() {
  document.title = t("app.pageTitle");
  renderStateLine();
  renderFootNote();
  renderAuthLine();
  renderDeviceLine();
  refreshHero();
  refreshChatCards();
  if (lastErrorBox && lastErrorBox.box && !lastErrorBox.box.hidden) {
    showError(lastErrorBox.box, lastErrorBox.res, lastErrorBox.retryOp);
  }
  if (lastDigestData && !el("digestBox").hidden) renderDigest(lastDigestData);
  if (lastEscalateItems && !el("escalateBox").hidden) renderEscalate(lastEscalateItems);
  if (offlineState) {
    void renderOffline(offlineState.res, offlineState.opts);
  } else if (status) {
    renderStatus(status, false);
  }
  void loadReceipts().then(renderReceipts);
  void loadCaps();
  if (el("view-system").classList.contains("on")) void loadSystem();
  if (detailKey) void openAlertDetail(detailKey);
}

/* ---------- 初始化 ---------- */
async function init() {
  await self.SB_I18N.ready();
  self.SB_I18N.onChange(rerenderForLanguage);

  token = await loadToken();
  deviceId = await getDeviceId();
  deviceMode = "token";
  renderDeviceLine();
  el("tokenInput").value = token || "";
  const persistBox = el("persistToken");
  if (persistBox) persistBox.checked = tokenPersisted;

  renderHero();
  startBlink();
  renderReceipts(await loadReceipts());

  // 能力开关与通知策略（与 options 页共用同一处存储）
  await loadCaps();

  el("capObserve").addEventListener("change", (e) => setCaps({ observe: e.target.checked }));
  el("capNotify").addEventListener("change", (e) => setCaps({ notify: e.target.checked }));
  ["quietEnabled", "quietStart", "quietEnd", "dedupe", "escalateNotify"].forEach((id) => {
    const node = el(id);
    if (node) node.addEventListener("change", savePolicy);
  });
  if (persistBox) {
    // 开关即时生效：已连接时立刻在「仅本次会话」与「记住这台设备」之间迁移。
    persistBox.addEventListener("change", async () => {
      if (!token) return;
      legacyTokenMigrated = false;
      await saveToken(token, persistBox.checked);
      deviceMode = "token";
      renderDeviceLine();
    });
  }

  const tabButtons = Array.from(document.querySelectorAll(".tab"));
  const activateTab = (btn) => {
    tabButtons.forEach((b) => {
      b.classList.toggle("on", b === btn);
      b.setAttribute("aria-selected", b === btn ? "true" : "false");
    });
    document.querySelectorAll(".view").forEach((v) => v.classList.toggle("on", v.id === `view-${btn.dataset.view}`));
    if (btn.dataset.view === "system") loadSystem();
  };
  tabButtons.forEach((btn, index) => {
    btn.addEventListener("click", () => activateTab(btn));
    // 页签左右键可切换（Tab 键也逐个可达，Enter / 空格触发原生 click）。
    btn.addEventListener("keydown", (e) => {
      if (e.key !== "ArrowRight" && e.key !== "ArrowLeft") return;
      e.preventDefault();
      const step = e.key === "ArrowRight" ? 1 : tabButtons.length - 1;
      const next = tabButtons[(index + step) % tabButtons.length];
      next.focus();
      activateTab(next);
    });
  });

  el("composer").addEventListener("submit", (e) => {
    e.preventDefault();
    const input = el("chatInput");
    const text = input.value;
    if (!text.trim() || chatBusy) return;
    input.value = "";
    sendMessage(text);
  });

  el("stopBtn").addEventListener("click", stopGeneration);
  el("langBtn").addEventListener("click", () => {
    void self.SB_I18N.toggle();
  });

  el("plusBtn").addEventListener("click", () => {
    const input = el("chatInput");
    input.value = t("plus.sample");
    input.focus();
  });

  const onAlertClick = (event) => {
    if (event.target.closest("[data-detail-back]")) { closeAlertDetail(); return; }
    const ack = event.target.closest("[data-ack]");
    if (ack) { ackAlert(ack.getAttribute("data-ack")); return; }
    const fp = event.target.closest("[data-fp]");
    if (fp) { markFalsePositive(fp.getAttribute("data-fp")); return; }
    const diag = event.target.closest("[data-diagnose]");
    if (diag) { runDiagnose(diag.getAttribute("data-diagnose")); return; }
    const item = event.target.closest("[data-key]");
    if (item) { openAlertDetail(item.getAttribute("data-key"), { focus: true }); }
  };
  // 列表项标题可聚焦：Enter / 空格打开详情，焦点随即落到详情的返回键。
  const onAlertKeydown = (event) => {
    if (event.key !== "Enter" && event.key !== " ") return;
    const opener = event.target.closest("[data-detail-open]");
    if (!opener) return;
    event.preventDefault();
    openAlertDetail(opener.getAttribute("data-detail-open"), { focus: true });
  };
  ["alertList", "alertDetail", "dueList"].forEach((id) => {
    el(id).addEventListener("click", onAlertClick);
    el(id).addEventListener("keydown", onAlertKeydown);
  });
  el("escalateBtn").addEventListener("click", escalateDue);
  el("sysRefresh").addEventListener("click", loadSystem);
  el("sysOpenAdmin").addEventListener("click", () => {
    chrome.tabs.create({ url: `${SITE}/admin/?view=guardian` });
  });

  el("receiptList").addEventListener("click", (event) => {
    const retry = event.target.closest("[data-retry]");
    if (retry) retryReceipt(retry.getAttribute("data-retry"));
  });

  el("thread").addEventListener("click", (event) => {
    const run = event.target.closest("[data-card-run]");
    if (run) { runReadCard(run.getAttribute("data-card-run")); return; }
    const ok = event.target.closest("[data-card-confirm]");
    if (ok) { confirmWriteCard(ok.getAttribute("data-card-confirm")); return; }
    const cancel = event.target.closest("[data-card-cancel]");
    if (cancel) { cancelCard(cancel.getAttribute("data-card-cancel")); return; }
    const src = event.target.closest("[data-src]");
    if (src) {
      const href = src.getAttribute("data-src") || "";
      if (href.startsWith("/") && !href.startsWith("//")) chrome.tabs.create({ url: `${SITE}${href}` });
    }
  });

  // 错误分级卡的下一步入口：去登录 / 打开管理台 / 去签发 / 重试。
  document.addEventListener("click", (event) => {
    const open = event.target.closest("[data-err-open]");
    if (open) { chrome.tabs.create({ url: open.getAttribute("data-err-open") }); return; }
    const retry = event.target.closest("[data-err-retry]");
    if (retry) retryOp(retry.getAttribute("data-err-retry"));
  });

  el("digestBtn").addEventListener("click", loadDigest);
  el("refreshBtn").addEventListener("click", () => refresh(true));

  el("saveToken").addEventListener("click", async () => {
    const value = el("tokenInput").value.trim();
    if (!value) return;
    legacyTokenMigrated = false;
    await saveToken(value, persistBox ? persistBox.checked : false);
    deviceMode = "token";
    renderDeviceLine();
    waveOnce();
    refresh(true);
  });

  el("copyDevice").addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(deviceId);
      deviceMode = "copied";
    } catch {
      deviceMode = "manual";
    }
    renderDeviceLine();
  });

  el("gotoIssue").addEventListener("click", () => {
    chrome.tabs.create({ url: `${SITE}/admin/guardian.html` });
  });

  el("clearToken").addEventListener("click", async () => {
    legacyTokenMigrated = false;
    await saveToken("", false);
    try { await chrome.storage.session.remove(TOKEN_KEY); } catch {}
    token = null;
    el("tokenInput").value = "";
    if (persistBox) persistBox.checked = false;
    deviceMode = "token";
    renderDeviceLine();
    setOrbState("offline");
    setStateLine("state.notAttached", null, "bad");
    renderAlerts([]);
    renderTimeline([]);
    if (detailKey) closeAlertDetail();
  });

  el("ksOn").addEventListener("click", () => killSwitch(true));
  el("ksOff").addEventListener("click", () => killSwitch(false));

  el("openDesktop").addEventListener("click", () => {
    chrome.tabs.create({ url: `${SITE}/admin/?view=guardian` });
  });
  // 值班大屏：独立窗口（chrome.windows.create 不需要任何额外权限）。
  el("openDashboard").addEventListener("click", () => {
    chrome.windows.create({
      url: chrome.runtime.getURL("dashboard.html"),
      type: "popup",
      width: 1180,
      height: 820,
    });
  });
  // 操控台：能力卡 + 动作台 + 浏览器助理（同一套 lib/ 分层，同样不需要额外权限）。
  el("openHub").addEventListener("click", () => {
    chrome.windows.create({
      url: chrome.runtime.getURL("hub.html"),
      type: "popup",
      width: 1280,
      height: 860,
    });
  });
  el("openGuardian").addEventListener("click", () => {
    chrome.tabs.create({ url: `${SITE}/admin/guardian.html` });
  });
  el("openReceipt").addEventListener("click", () => {
    chrome.tabs.create({ url: `${SITE}/receipt/admin` });
  });
  el("openAdmin").addEventListener("click", () => {
    chrome.tabs.create({ url: `${SITE}/admin/` });
  });
  el("openAccount").addEventListener("click", () => {
    chrome.tabs.create({ url: `${SITE}/account/` });
  });
  el("openAccount2").addEventListener("click", () => {
    chrome.tabs.create({ url: `${SITE}/account/?mode=login&next=%2Fadmin%2Flogin` });
  });

  refresh(true);
  setInterval(() => refresh(false), 60000);
}

async function setCaps(patch) {
  try {
    const cur = (await chrome.storage.local.get(CAP_KEY))[CAP_KEY] || {};
    const next = { ...cur, ...patch };
    await chrome.storage.local.set({ [CAP_KEY]: next });
    chrome.runtime.sendMessage({ type: "sb:set-capabilities", capabilities: next }, () => void chrome.runtime.lastError);
  } catch {}
}

async function killSwitch(on) {
  const text = on ? t("confirm.killSwitchStop") : t("confirm.killSwitchResume");
  if (!confirm(text)) return;
  setOrbState("working");
  // 没有扩展 token 时走管理台同源代跑：否则「管理台登录态」模式下这两个按钮
  // 会直接 401，而面板自己显示的正是「管理台登录态」。
  const outcome = await runAction(actionSpec(on ? "kill-switch-stop" : "kill-switch-resume", "defense"));
  if (!outcome.ok) {
    showError(el("errBox"), outcome.res, "refresh");
    const tab = document.querySelector('.tab[data-view="approvals"]');
    if (tab) tab.click();
  }
  refresh(false);
}

init();
