/* Marguerite 超脑 · 侧栏（Muse 形态）
 * 数据全部来自站点真实接口：token 走 /extension/status、/agent/chat、
 * /alerts、/alerts/digest、/alerts/{key}/acknowledge、
 * /alerts/{root_cause}/false-positive、/kill-switch/*；
 * 没有 token 时通过已登录的管理台页面代跑同请求。
 */
const API = "https://marguerite.gxggm.com/api/superbrain";
const TOKEN_KEY = "sb.sessionToken";
const TOKEN_LOCAL = "sb.tokenLocal";
const DEVICE_KEY = "sb.deviceId";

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

function startBlink() {
  if (blinkTimer) clearInterval(blinkTimer);
  const tick = () => {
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
  const prev = orb.dataset.state;
  setOrbState("working");
  orbImg.src = FRAMES.wave;
  setTimeout(() => setOrbState(prev === "alert" ? "alert" : "ok"), 1200);
}

/* ---------- 存储 ---------- */
async function loadToken() {
  try {
    const s = await chrome.storage.session.get(TOKEN_KEY);
    if (typeof s[TOKEN_KEY] === "string" && s[TOKEN_KEY]) return s[TOKEN_KEY];
  } catch {}
  try {
    const l = await chrome.storage.local.get(TOKEN_LOCAL);
    if (typeof l[TOKEN_LOCAL] === "string" && l[TOKEN_LOCAL]) return l[TOKEN_LOCAL];
  } catch {}
  return null;
}

async function saveToken(value) {
  try { await chrome.storage.session.set({ [TOKEN_KEY]: value }); } catch {}
  try { await chrome.storage.local.set({ [TOKEN_LOCAL]: value }); } catch {}
  token = value;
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
    return { ok: false, error: `网络不可达`, code: 0 };
  }
  if (!res.ok) {
    let detail = "";
    try { detail = (await res.json()).error || (await res.json()).detail || ""; } catch {}
    const map = {
      401: detail || "未接入：token 无效或没登录",
      403: detail || "这条 token 没有该权限",
      404: "接口不存在",
      429: detail || "操作太频繁，稍后再试",
    };
    return { ok: false, error: map[res.status] || `服务端返回 ${res.status}`, code: res.status };
  }
  try { return { ok: true, data: await res.json() }; } catch { return { ok: false, error: "响应无法解析", code: 0 }; }
}

/* 通过已登录的管理台页面代跑请求：扩展自己跨源拿不到 cookie，
 * 页面里的同源 fetch 才带得上会话与多因子状态。 */
async function pageBridge(type, payload) {
  let tabs = [];
  try {
    tabs = await chrome.tabs.query({ url: "https://marguerite.gxggm.com/admin/*" });
  } catch { return { ok: false, error: "没有可用的管理台标签页", code: 0 }; }
  if (!tabs.length) return { ok: false, error: "先在浏览器里打开管理台", code: 0 };
  for (const t of tabs) {
    const res = await new Promise((resolve) => {
      try {
        chrome.tabs.sendMessage(t.id, { type, ...(payload || {}) }, (r) => {
          if (chrome.runtime.lastError || !r) resolve(null);
          else resolve(r);
        });
      } catch { resolve(null); }
    });
    if (!res) continue;
    if (res.ok) return { ok: true, data: res.data };
    return { ok: false, error: res.status ? `管理台会话不可用（${res.status}）` : "请求没发出去", code: res.status || 0 };
  }
  return { ok: false, error: "管理台页面没响应，刷新一下页面", code: 0 };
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

function setStateLine(text, kind) {
  stateText.className = "state" + (kind ? ` is-${kind}` : "");
  stateText.innerHTML = `<span class="pulse"></span>${text}`;
}

function renderAlerts(list) {
  const box = el("alertList");
  if (!list || !list.length) {
    box.innerHTML = `<div class="empty">没有待批事项。超脑在按巡检节奏看着。</div>`;
    return;
  }
  box.innerHTML = list.map((a) => {
    const sev = a.severity || "info";
    const key = a.key || a.dedupKey || "";
    const rootCause = a.root_cause || a.rootCause || key;
    return `<div class="item">
      <span class="sev ${sev}"></span>
      <div><div class="t">${escapeHtml(a.name || a.title || "未命名事项")}</div>
      <div class="d">${escapeHtml(String(a.root_cause || a.summary || "").slice(0, 160))}</div>
      <div class="d">${fmtTime(a.created_at)}${a.acknowledged_at ? " · 已确认" : ""}</div>
      ${key ? `<div class="acts">
        <button class="mini" data-ack="${escapeHtml(key)}">确认</button>
        <button class="mini danger" data-fp="${escapeHtml(rootCause)}">误报</button>
      </div>` : ""}</div>
    </div>`;
  }).join("");
}

function renderTimeline(list) {
  const box = el("timeline");
  if (!list || !list.length) { box.innerHTML = `<div class="empty">还没有巡检记录。</div>`; return; }
  box.innerHTML = list.map((p) => `<div class="item">
      <span class="sev ${p.status === "ok" ? "info" : "warning"}"></span>
      <div><div class="t">${escapeHtml(p.service || "探针")}</div>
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
  el("sumKs").textContent = defenseOff ? "只记录" : "在线";
  el("sumMail").textContent = st.mail_delivers ? "已接通" : "未发出";
}

/* ---------- 拉状态 ---------- */
async function refresh(showSpinner = true) {
  if (busy) return;
  busy = true;
  if (showSpinner) setOrbState("connecting");

  let res = token ? await api("/extension/status") : { ok: false, code: 0 };
  let viaSession = false;
  if (!token || (res.code === 401 || res.code === 403)) {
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
      setOrbState("offline");
      setStateLine("token 已失效，去设置重新连接", "bad");
      el("footNote").textContent = "这条 token 无效或已过期（旧版本或已吊销），在值班面板重新签发一条即可。";
      renderAlerts([]);
      renderTimeline([]);
      busy = false;
      return;
    } else {
      res = bridged;
    }
  }
  if (!res.ok) {
    setOrbState("offline");
    setStateLine("未接入", "bad");
    el("footNote").textContent = `${res.error} · 先在管理台完成登录与多因子核验，或粘贴扩展 token`;
    renderAlerts([]);
    renderTimeline([]);
    busy = false;
    return;
  }

  status = res.data;
  const unacked = Number(status.alerts_unacknowledged || 0);
  const alerts = status.recent_alerts || (status.alerts || []).slice().reverse();
  const ksMode = status.kill_switch_mode || status.kill_switch?.mode || "";
  const defenseOff = ksMode === "defense_stopped" || ksMode === "manual" || status.defense_effective_mode === "log_only";

  renderAlerts(alerts.filter((a) => !a.acknowledged_at));
  renderTimeline(status.timeline || status.abnormal_timeline || []);
  setMetrics(status);

  el("ksLine").textContent = defenseOff
    ? `自动防御当前为 ${ksMode || "log_only"}：只记录不响应`
    : "自动防御正常：巡检与拦截都在线";

  if (unacked > 0) {
    alertFlash = true;
    setOrbState("alert");
    setStateLine(`已连接 · ${unacked} 条待处理`, "bad");
  } else {
    alertFlash = false;
    setOrbState("ok");
    setStateLine("已连接", "ok");
  }
  el("footNote").textContent = `最近同步 ${new Date().toLocaleTimeString("zh-CN", { hour12: false })} · ${token ? "扩展 token" : "管理台登录态"}`;
  const authLine = el("authLine");
  if (authLine) {
    authLine.textContent = viaSession
      ? "管理台登录态有效：owner · 多因子已核验"
      : "扩展 token 有效：绑定设备 " + (deviceId ? deviceId.slice(0, 8) : "");
  }
  busy = false;
}

/* ---------- 告警动作 ---------- */
async function ackAlert(key) {
  if (!key) return;
  setOrbState("working");
  const res = token
    ? await api(`/alerts/${encodeURIComponent(key)}/acknowledge`, { method: "POST" })
    : await pageBridge("sb:page-ack", { key });
  if (!res.ok) bubble(`确认没成功：${res.error}`, "sys");
  await refresh(false);
}

async function markFalsePositive(rootCause) {
  if (!rootCause) return;
  if (!confirm("把这条根因标为误报？之后同根因告警会自动降档一级。")) return;
  setOrbState("working");
  const body = { note: "扩展端标记误报" };
  const res = token
    ? await api(`/alerts/${encodeURIComponent(rootCause)}/false-positive`, {
        method: "POST", body: JSON.stringify(body),
      })
    : await pageBridge("sb:page-false-positive", { rootCause, note: body.note });
  if (!res.ok) bubble(`标记误报没成功：${res.error}`, "sys");
  await refresh(false);
}

async function loadDigest() {
  const box = el("digestBox");
  box.hidden = false;
  box.innerHTML = "读取晨报…";
  const res = token ? await api("/alerts/digest") : await pageBridge("sb:page-digest");
  if (!res.ok) {
    box.innerHTML = `<b>晨报没取到</b><div>${escapeHtml(res.error || "服务端无响应")}</div>`;
    return;
  }
  const d = res.data || {};
  const items = (d.items || []).slice(0, 8).map((a) =>
    `<li>${escapeHtml(a.name || "告警")} · ${escapeHtml(a.severity || "info")} · ${fmtTime(a.created_at)}</li>`
  ).join("");
  box.innerHTML = `<b>今日晨报</b>
    <div>待确认 ${Number(d.unacknowledged || 0)} · 待升级 ${Number(d.due_escalations || 0)}
    · 重复压制 ${Number(d.suppressed_duplicates || 0)} · 异常时间线 ${Number(d.abnormal_timeline || 0)}
    · 误报反馈 ${Number(d.false_positive_feedback || 0)}</div>
    ${items ? `<ul>${items}</ul>` : "<div>没有未确认告警。</div>"}
    <div style="margin-top:6px;color:var(--muted,#8d8d99);font-size:11px">生成于 ${fmtTime(d.generated_at)}</div>`;
}

/* ---------- 对话 ---------- */
function bubble(text, cls) {
  const div = document.createElement("div");
  div.className = `msg ${cls}`;
  div.textContent = text;
  el("thread").appendChild(div);
  el("thread").scrollTop = el("thread").scrollHeight;
  return div;
}

function renderHero() {
  const thread = el("thread");
  thread.innerHTML = "";
  const hero = document.createElement("div");
  hero.className = "hero";
  hero.innerHTML = `<img src="media/mallow-wave.png" alt="" />
    <p>我是<b>超脑</b>，替你看家。<br />可以问：<b>现在哪块不对</b>、<b>今天的告警</b>、<b>把巡检结论说清楚</b>。</p>`;
  thread.appendChild(hero);
}

async function sendMessage(text) {
  if (!text.trim()) return;
  bubble(text, "me");
  const pending = bubble("…", "ai");
  setOrbState("working");
  const res = token
    ? await api("/agent/chat", { method: "POST", body: JSON.stringify({ message: text }) })
    : await pageBridge("sb:page-chat", { message: text });
  pending.remove();
  if (res.ok) {
    bubble(res.data.reply || "（空回复）", "ai");
  } else {
    bubble(`没答上来：${res.error || `服务端 ${res.code || "无响应"}`}`, "sys");
  }
  refresh(false);
}

/* ---------- 初始化 ---------- */
async function init() {
  token = await loadToken();
  deviceId = await getDeviceId();
  el("deviceLine").textContent = `设备标识 ${deviceId}${token ? " · 已保存 token" : " · 尚未连接"}`;
  el("tokenInput").value = token || "";

  renderHero();
  startBlink();

  // 能力开关（与 options 页共用存储）
  try {
    const cap = (await chrome.storage.local.get("sb.capabilities"))["sb.capabilities"] || {};
    el("capObserve").checked = cap.observe !== false;
    el("capNotify").checked = cap.notify !== false;
  } catch {}

  el("capObserve").addEventListener("change", (e) => setCaps({ observe: e.target.checked }));
  el("capNotify").addEventListener("change", (e) => setCaps({ notify: e.target.checked }));

  document.querySelectorAll(".tab").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll(".tab").forEach((b) => b.classList.toggle("on", b === btn));
      document.querySelectorAll(".view").forEach((v) => v.classList.toggle("on", v.id === `view-${btn.dataset.view}`));
    });
  });

  el("composer").addEventListener("submit", (e) => {
    e.preventDefault();
    const input = el("chatInput");
    const text = input.value;
    input.value = "";
    sendMessage(text);
  });

  el("plusBtn").addEventListener("click", () => {
    const input = el("chatInput");
    input.value = "现在系统状态怎么样？还有哪些告警没处理？";
    input.focus();
  });

  el("alertList").addEventListener("click", (event) => {
    const ack = event.target.closest("[data-ack]");
    if (ack) { ackAlert(ack.getAttribute("data-ack")); return; }
    const fp = event.target.closest("[data-fp]");
    if (fp) markFalsePositive(fp.getAttribute("data-fp"));
  });

  el("digestBtn").addEventListener("click", loadDigest);
  el("refreshBtn").addEventListener("click", () => refresh(true));

  el("saveToken").addEventListener("click", async () => {
    const value = el("tokenInput").value.trim();
    if (!value) return;
    await saveToken(value);
    el("deviceLine").textContent = `设备标识 ${deviceId} · 已保存 token`;
    waveOnce();
    refresh(true);
  });

  el("copyDevice").addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(deviceId);
      el("deviceLine").textContent = `设备标识已复制：${deviceId}`;
    } catch {
      el("deviceLine").textContent = `设备标识（手动选中复制）：${deviceId}`;
    }
  });

  el("gotoIssue").addEventListener("click", () => {
    chrome.tabs.create({ url: "https://marguerite.gxggm.com/admin/guardian.html" });
  });

  el("clearToken").addEventListener("click", async () => {
    await saveToken("");
    try { await chrome.storage.session.remove(TOKEN_KEY); } catch {}
    try { await chrome.storage.local.remove(TOKEN_LOCAL); } catch {}
    token = null;
    el("tokenInput").value = "";
    el("deviceLine").textContent = `设备标识 ${deviceId} · 已断开`;
    setOrbState("offline");
    setStateLine("未接入", "bad");
    renderAlerts([]);
    renderTimeline([]);
  });

  el("ksOn").addEventListener("click", () => killSwitch(true));
  el("ksOff").addEventListener("click", () => killSwitch(false));

  el("openDesktop").addEventListener("click", () => {
    chrome.tabs.create({ url: "https://marguerite.gxggm.com/admin/?view=guardian" });
  });
  el("openGuardian").addEventListener("click", () => {
    chrome.tabs.create({ url: "https://marguerite.gxggm.com/admin/guardian.html" });
  });
  el("openReceipt").addEventListener("click", () => {
    chrome.tabs.create({ url: "https://marguerite.gxggm.com/receipt/admin" });
  });
  el("openAdmin").addEventListener("click", () => {
    chrome.tabs.create({ url: "https://marguerite.gxggm.com/admin/" });
  });
  el("openAccount").addEventListener("click", () => {
    chrome.tabs.create({ url: "https://marguerite.gxggm.com/account/" });
  });
  el("openAccount2").addEventListener("click", () => {
    chrome.tabs.create({ url: "https://marguerite.gxggm.com/account/?mode=login&next=%2Fadmin%2Flogin" });
  });

  refresh(true);
  setInterval(() => refresh(false), 60000);
}

async function setCaps(patch) {
  try {
    const cur = (await chrome.storage.local.get("sb.capabilities"))["sb.capabilities"] || {};
    const next = { ...cur, ...patch };
    await chrome.storage.local.set({ "sb.capabilities": next });
    chrome.runtime.sendMessage({ type: "sb:set-capabilities", capabilities: next }, () => void chrome.runtime.lastError);
  } catch {}
}

async function killSwitch(on) {
  const text = on
    ? "暂停自动防御？之后超脑只记录不响应，需要你在场确认。"
    : "恢复自动防御？超脑会重新按规则拦截。";
  if (!confirm(text)) return;
  setOrbState("working");
  const res = await api(on ? "/kill-switch/stop-defense" : "/kill-switch/resume", {
    method: "POST",
    body: JSON.stringify({ reason: on ? "扩展端暂停自动防御" : "扩展端恢复自动防御" }),
  });
  if (!res.ok) {
    bubble(`操作没成功：${res.error}`, "sys");
    document.querySelector('.tab[data-view="chat"]').click();
  }
  refresh(false);
}

init();
