/* Marguerite 助手 · 侧栏
 * 所有数据都走页面同源桥（content script）→ /api/superbrain/user/*。
 * 不读取管理端接口，不保存聊天到浏览器扩展存储（服务端按账号隔离）。
 */
const SITE = "https://marguerite.gxggm.com";
const FRAMES = {
  idle: "media/mallow-idle.png",
  blink: "media/mallow-blink.png",
  wave: "media/mallow-wave.png",
  alert: "media/mallow-alert.png",
};

const el = (id) => document.getElementById(id);
const orb = el("orb");
const orbImg = el("orbImg");
const stateText = el("stateText");

let state = null;
let loggedIn = false;
let busy = false;

/* ---------- 形象 ---------- */
function setOrb(status) {
  orb.dataset.state = status;
  orbImg.src = status === "bad" ? FRAMES.alert : status === "ok" ? FRAMES.idle : FRAMES.wave;
}
function setState(text, kind) {
  stateText.className = "state" + (kind ? ` is-${kind}` : "");
  stateText.innerHTML = `<span class="pulse"></span>${text}`;
}
setInterval(() => {
  if (orb.dataset.state === "ok") {
    orbImg.src = FRAMES.blink;
    setTimeout(() => { if (orb.dataset.state === "ok") orbImg.src = FRAMES.idle; }, 240);
  }
}, 4300);

/* ---------- 页面同源桥 ---------- */
function pickTab() {
  return new Promise((resolve) => {
    chrome.tabs.query({ active: true, currentWindow: true }, (tabs) => {
      const active = tabs && tabs[0];
      if (active && active.id && String(active.url || "").startsWith(SITE)) {
        resolve(active);
        return;
      }
      chrome.tabs.query({ url: `${SITE}/*` }, (all) => {
        resolve(all && all.length ? all[0] : null);
      });
    });
  });
}

async function bridge(type, payload) {
  const tab = await pickTab();
  if (!tab) return { ok: false, status: 0, error: "先在浏览器打开 marguerite.gxggm.com 的页面" };
  return new Promise((resolve) => {
    try {
      chrome.tabs.sendMessage(tab.id, { type, ...(payload || {}) }, (res) => {
        if (chrome.runtime.lastError || !res) {
          resolve({ ok: false, status: 0, error: "页面桥没响应，刷新一下页面再试" });
          return;
        }
        resolve(res);
      });
    } catch {
      resolve({ ok: false, status: 0, error: "页面桥不可用，刷新一下页面再试" });
    }
  });
}

/* ---------- 渲染 ---------- */
function escapeHtml(s) {
  return String(s).replace(/[&<>"']/g, (c) => ({
    "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;",
  }[c]));
}

function bubble(text, cls) {
  const div = document.createElement("div");
  div.className = `msg ${cls}`;
  div.textContent = text;
  el("thread").appendChild(div);
  el("thread").scrollTop = el("thread").scrollHeight;
  return div;
}

function renderHero(name) {
  const thread = el("thread");
  thread.innerHTML = "";
  const hero = document.createElement("div");
  hero.className = "hero";
  hero.innerHTML = `<img src="media/mallow-wave.png" alt="" />
    <p>${name ? `你好，${escapeHtml(name)}。` : "你好。"}我是 <b>Marguerite 助手</b>，形象叫 Mallow。<br />
    可以问我：<b>桌面端怎么下载</b>、<b>积分怎么用</b>、<b>设备授权到期</b>、<b>MCP 怎么接</b>。</p>`;
  thread.appendChild(hero);
}

function renderCaps(caps) {
  const box = el("caps");
  box.innerHTML = (caps || []).map((c) =>
    `<div class="cap"><b>${escapeHtml(c.label)}</b><span>${escapeHtml(c.note || "")}</span></div>`
  ).join("") || `<div class="cap"><b>产品答疑</b><span>套餐、下载、设备与 MCP 接入</span></div>`;
}

function renderLinks(links) {
  const box = el("links");
  box.innerHTML = (links || []).map((l, index) =>
    `<button class="link" data-link="${index}"><span><b>${escapeHtml(l.label)}</b><br /><span>${escapeHtml(l.note || "")}</span></span><span>→</span></button>`
  ).join("");
  box.querySelectorAll("[data-link]").forEach((btn) => {
    btn.addEventListener("click", () => {
      const item = (links || [])[Number(btn.getAttribute("data-link"))];
      if (item && item.href) chrome.tabs.create({ url: SITE + item.href });
    });
  });
}

function showLogin(show) {
  el("loginCard").hidden = !show;
  el("chatInput").disabled = show;
  el("chatInput").placeholder = show ? "登录后即可对话" : "问我产品怎么用";
}

/* ---------- 数据 ---------- */
async function loadState() {
  setOrb("connecting");
  setState("正在连接…");
  const res = await bridge("ma:state");
  if (res.ok) {
    loggedIn = true;
    state = res.data || {};
    const name = state.identity && state.identity.name ? state.identity.name : "";
    setOrb("ok");
    setState("已连接", "ok");
    renderHero(name);
    renderCaps(state.capabilities);
    renderLinks(state.links);
    showLogin(false);
    el("footNote").textContent = `内容仅作产品使用帮助，不构成投资建议。已对话 ${(state.counts && state.counts.messages) || 0} 条。`;
    restoreHistory();
    return;
  }
  loggedIn = false;
  setOrb("bad");
  if (res.status === 401) {
    setState("未登录", "bad");
    el("footNote").textContent = "登录后助手只读你自己的账户信息；不会读取别人的数据。";
  } else {
    setState("未接入", "bad");
    el("footNote").textContent = res.error || "站点接口暂不可用";
  }
  showLogin(true);
  renderHero("");
  restoreHistory();
}

async function restoreHistory() {
  const res = await bridge("ma:history");
  if (!res.ok || !res.data) return;
  const items = res.data.messages || [];
  if (!items.length) return;
  el("thread").innerHTML = "";
  items.forEach((m) => bubble(m.body || "", m.role === "user" ? "me" : "ai"));
}

async function sendMessage(text) {
  if (!text.trim() || busy) return;
  if (!loggedIn) { showLogin(true); return; }
  busy = true;
  bubble(text, "me");
  const pending = bubble("…", "ai");
  setOrb("connecting");
  const res = await bridge("ma:chat", { message: text });
  pending.remove();
  setOrb("ok");
  if (res.ok) {
    bubble(res.data.reply || "（空回复）", "ai");
  } else if (res.status === 401) {
    loggedIn = false;
    showLogin(true);
    bubble("登录已失效，请重新登录后再问。", "sys");
  } else if (res.status === 429) {
    bubble("问得太快了，歇一分钟再试。", "sys");
  } else if (res.status === 503) {
    bubble("助手暂时没有接上模型，请联系站方。", "sys");
  } else {
    bubble(`没答上来：${res.error || `服务端 ${res.status || "无响应"}`}`, "sys");
  }
  busy = false;
}

/* ---------- 初始化 ---------- */
function init() {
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
    input.value = "桌面端怎么下载？装好后怎么登录？";
    input.focus();
  });

  el("goLogin").addEventListener("click", () => {
    chrome.tabs.create({ url: `${SITE}/account/?mode=login` });
  });
  el("openSite").addEventListener("click", () => {
    chrome.tabs.create({ url: SITE + "/" });
  });

  loadState();
}

init();
