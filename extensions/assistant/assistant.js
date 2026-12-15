/* Marguerite 助手 · 侧栏
 * 所有数据都走页面同源桥（content script）→ /api/superbrain/user/*。
 * 不读取管理端接口，不保存聊天到浏览器扩展存储（服务端按账号隔离）。
 * 界面文案全部走词条表（i18n.js）：默认中文，可切英文。
 */
const SITE = "https://marguerite.gxggm.com";
const FRAMES = {
  idle: "media/mallow-idle.png",
  blink: "media/mallow-blink.png",
  wave: "media/mallow-wave.png",
  alert: "media/mallow-alert.png",
};
const t = window.MA_I18N.t;

const el = (id) => document.getElementById(id);
const orb = el("orb");
const orbImg = el("orbImg");
const stateText = el("stateText");

let state = null;
let loggedIn = false;
let busy = false;
let activeTurn = null;
let turnSeq = 0;

/* ---------- 形象 ---------- */
function setOrb(status) {
  orb.dataset.state = status;
  orbImg.src = status === "bad" ? FRAMES.alert : status === "ok" ? FRAMES.idle : FRAMES.wave;
}

/* 状态行与页脚按词条键记录：切换语言时能原样重画。 */
let stateKey = "head.stateConnecting";
let stateKind = "";
let footNote = { key: "foot.default", vars: null, suffix: "" };

function renderStateLine() {
  stateText.className = "state" + (stateKind ? ` is-${stateKind}` : "");
  stateText.innerHTML = `<span class="pulse"></span>${t(stateKey)}`;
}
function setState(key, kind) {
  stateKey = key;
  stateKind = kind || "";
  renderStateLine();
}
function renderFootNote() {
  el("footNote").textContent = t(footNote.key, footNote.vars) + footNote.suffix;
}
function setFootNote(key, vars, suffix) {
  footNote = { key, vars: vars || null, suffix: suffix || "" };
  renderFootNote();
}

/* 「减少动态效果」下不眨眼：定时器照跑，但一帧都不换。 */
const reduceMotion = () =>
  Boolean(window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches);
setInterval(() => {
  if (reduceMotion()) return;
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

async function bridge(type, payload, opts) {
  const tab = await pickTab();
  if (!tab) {
    // 侧栏自己能开页：没有站点标签页时直接开个人中心，别让用户去地址栏敲。
    if (opts && opts.openIfMissing) {
      chrome.tabs.create({ url: `${SITE}/account/` });
      return { ok: false, status: 0, bridge: true, error: t("bridge.openedAccount") };
    }
    return { ok: false, status: 0, bridge: true, error: t("bridge.noSitePage") };
  }
  return new Promise((resolve) => {
    try {
      chrome.tabs.sendMessage(tab.id, { type, ...(payload || {}) }, (res) => {
        // 桥层失败（页面没注入 content script / 通道断了）与「站点接口失败」是两层，
        // 必须带 bridge 标记，交给分级表区分，不能与网络不可达共用一句文案。
        if (chrome.runtime.lastError || !res) {
          resolve({ ok: false, status: 0, bridge: true, error: t("bridge.noResponse") });
          return;
        }
        resolve(res);
      });
    } catch {
      resolve({ ok: false, status: 0, bridge: true, error: t("bridge.unavailable") });
    }
  });
}

/* ---------- 失败分级（REQ-EXT-05） ----------
 * 七级各有独立文案与下一步入口；判定只看「失败发生在哪一层 + HTTP 状态码」。
 * 任何一级都不得退化成同一句笼统文案——包括「刷新一下页面再试」这种跨级说法。
 * 文案按词条键存，渲染时才取值：切换语言后已渲染的入口不会停在旧语言。 */
const ERROR_LEVELS = {
  unauthenticated: { entryKind: "login", entryHref: "/account/?mode=login" },
  forbidden: { entryKind: "open", entryHref: "/account/" },
  offline: { entryKind: "retry" },
  bridge: { entryKind: "open", entryHref: "/" },
  ratelimit: { entryKind: "retry" },
  model: { entryKind: "retry" },
  server: { entryKind: "retry" },
};

function errorMeta(level) {
  const base = ERROR_LEVELS[level] || ERROR_LEVELS.server;
  const name = ERROR_LEVELS[level] ? level : "server";
  return {
    level: name,
    title: t(`err.${name}.title`),
    text: t(`err.${name}.text`),
    entry: { kind: base.entryKind, label: t(`err.${name}.entry`), href: base.entryHref },
  };
}

function classifyError(res) {
  if (res && res.bridge) return "bridge";
  const status = res ? Number(res.status) || 0 : 0;
  if (status === 401) return "unauthenticated";
  if (status === 403) return "forbidden";
  if (status === 429) return "ratelimit";
  // 502 / 503 是服务端对「模型侧失败」的固定口径（MODEL_UNREACHABLE / MODEL_NOT_CONFIGURED）。
  if (status === 502 || status === 503) return "model";
  // content script 的 fetch 抛错才会回 status 0：站点网络不通。
  if (status === 0) return "offline";
  return "server";
}

/* ---------- 动作按钮 ---------- */
/* 服务端会给出结构化动作；模型没给时，按回复里出现的站内路径兜底，
   保证「去个人中心看」这类回答永远可点，而不是一句纯文本。 */
const KNOWN_LINKS = [
  ["/account/", "link.account"],
  ["/download.html", "link.download"],
  ["/pro.html#plans", "link.plans"],
  ["/mcp.html", "link.mcp"],
  ["/docs.html", "link.docs"],
];

function deriveActions(reply) {
  const text = String(reply || "");
  const out = [];
  KNOWN_LINKS.forEach(([href, labelKey]) => {
    if (text.includes(href) && out.length < 3) out.push({ type: "open_url", href, label: t(labelKey) });
  });
  return out;
}

/* 动作链接白名单：只认站内相对路径与 https:// 绝对地址。
 * javascript: / data: / vbscript: 与 //host 协议相对链接一律拒绝——
 * 协议相对交给 new URL(href, SITE) 会被解析成站外 origin（//evil.example/x →
 * https://evil.example/x），拼回站点前缀也只是个「看起来像站内」的畸形 URL，
 * 不是用户以为的站内入口，所以连按钮都不许渲染。 */
const BLOCKED_SCHEMES = ["javascript:", "data:", "vbscript:"];

function safeActionUrl(href) {
  const value = String(href === null || href === undefined ? "" : href).trim();
  if (!value) return "";
  const lower = value.toLowerCase();
  if (lower.startsWith("//")) return "";
  if (BLOCKED_SCHEMES.some((scheme) => lower.startsWith(scheme))) return "";
  if (lower.startsWith("https://")) return value;
  if (value.startsWith("/")) return SITE + value;
  // 其它带方案的绝对地址（http: / mailto: / file: …）不是站内入口，一并拒绝。
  if (/^[a-z][a-z0-9+.-]*:/i.test(value)) return "";
  return `${SITE}/${value}`;
}

function openHref(href) {
  const url = safeActionUrl(href);
  if (!url) return;
  chrome.tabs.create({ url });
}

function renderActions(actions, afterNode) {
  if (!actions || !actions.length) return;
  const box = document.createElement("div");
  box.className = "acts";
  actions.forEach((action) => {
    if (!safeActionUrl(action && action.href)) {
      // 被拒绝的动作不许渲染成可点按钮：只留一条如实说明。
      const note = document.createElement("div");
      note.className = "act-ignored";
      note.setAttribute("data-act-label", String((action && action.label) || ""));
      note.textContent = t("act.unsafeIgnored");
      box.appendChild(note);
      return;
    }
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "act";
    // 认识的目标（站内固定入口）用词条表的名字，这样切到英文后按钮也跟得上；
    // 不认识的目标原样显示服务端给的 label。
    btn.textContent = labelForAction(action) || action.label;
    btn.addEventListener("click", () => openHref(action.href));
    box.appendChild(btn);
  });
  afterNode.insertAdjacentElement("afterend", box);
}

function labelForAction(action) {
  const href = String((action && action.href) || "");
  if (!href) return "";
  const path = href.startsWith(SITE) ? href.slice(SITE.length) : href;
  const hit = KNOWN_LINKS.find(([known]) => known === path);
  return hit ? t(hit[1]) : "";
}

/* ---------- 来源（REQ-EXT-02） ----------
 * 来源由服务端按「这轮回答实际引用了哪些注入值」给出（响应里的 sources 字段）：
 *  - 响应里**存在 sources 键**（哪怕是空数组）→ 只按服务端给的渲染，空数组就一个都不渲染。
 *    显式空 ≠ 字段缺失：空数组是服务端在声明「这轮没有引用任何注入事实」，
 *    此时绝不能再用关键词去猜——模型编造的价格会被挂上「官网定价」标签，溯源不诚实。
 *  - 只有响应里**根本没有 sources 键**（线上旧服务端）时，才回落到下面的关键词规则。
 * 服务端来的 kind 只认四个已知值（未知一律忽略），href 同样要过 safeActionUrl() 白名单。 */
const SOURCE_RULES = [
  { key: "account", labelKey: "src.account", href: "/account/",
    test: (text) => /额度|余额|积分|到期|设备授权|赠送|账户/.test(text) },
  { key: "pricing", labelKey: "src.pricing", href: "/pro.html#plans",
    test: (text) => /价格|套餐|档位|活动|优惠|￥|¥|\d+\s*元/.test(text) || text.includes("/pro.html") },
  { key: "download", labelKey: "src.download", href: "/download.html",
    test: (text) => /下载|安装包|版本|校验|SHA-?256/i.test(text) || text.includes("/download.html") },
  { key: "mcp", labelKey: "src.mcp", href: "/mcp.html#start",
    test: (text) => /mcp/i.test(text) || text.includes("/mcp.html") },
];

function deriveSources(reply) {
  const text = String(reply || "");
  return SOURCE_RULES.filter((rule) => rule.test(text));
}

/* 把服务端给的 sources 映射成可渲染的来源；返回 null 表示「响应里没有 sources 键」，
 * 交由调用方决定要不要回落关键词规则。未知 kind 与过不了白名单的 href 一律丢弃。 */
function sourcesFromServer(data) {
  if (!data || !Object.prototype.hasOwnProperty.call(data, "sources")) return null;
  const list = Array.isArray(data.sources) ? data.sources : [];
  const out = [];
  list.forEach((item) => {
    const kind = item && typeof item.kind === "string" ? item.kind : "";
    const rule = SOURCE_RULES.find((known) => known.key === kind);
    if (!rule) return;
    const href = item && typeof item.href === "string" ? item.href : "";
    if (!safeActionUrl(href)) return;
    if (out.some((picked) => picked.key === kind)) return;
    out.push({ key: kind, labelKey: rule.labelKey, href });
  });
  return out;
}

function renderSources(data, reply, afterNode) {
  const fromServer = sourcesFromServer(data);
  const sources = fromServer === null ? deriveSources(reply) : fromServer;
  if (!sources.length) return null;
  const box = document.createElement("div");
  box.className = "srcs";
  const title = document.createElement("span");
  title.className = "srcs-title";
  title.textContent = t("src.title");
  box.appendChild(title);
  sources.forEach((source) => {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "src";
    btn.dataset.src = source.key;
    btn.textContent = t(source.labelKey);
    btn.addEventListener("click", () => openHref(source.href));
    box.appendChild(btn);
  });
  afterNode.insertAdjacentElement("afterend", box);
  return box;
}

/* ---------- 渲染 ---------- */
function escapeHtml(s) {
  return String(s).replace(/[&<>"']/g, (c) => ({
    "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;",
  }[c]));
}

/* 回复的轻量结构化渲染：把模型的纯文本变成块，不再是整段文字墙。
 * 只认三种结构，其余一律按行原样成段（内容全部走 textContent，不注入 HTML）：
 *  - 连续「- / • / ·」行合并成 <ul><li>；
 *  - 「下一步：」开头的行单独成 .next 动作行；
 *  - 首行「结论短语 — 正文」的结论短语（≤24 字）加粗。 */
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

/* 失败分级渲染：文案取该级自己的，入口按钮也取该级自己的。
   重试类入口回调调用方（重新拉状态 / 重新发同一句），不凭空造动作。 */
function renderError(res, opts) {
  const meta = errorMeta(classifyError(res));
  const node = bubble(meta.text, "sys");
  node.dataset.level = meta.level;
  const box = document.createElement("div");
  box.className = "fixes";
  box.dataset.level = meta.level;
  const btn = document.createElement("button");
  btn.type = "button";
  btn.className = "fix";
  btn.dataset.kind = meta.entry.kind;
  btn.textContent = meta.entry.label;
  btn.addEventListener("click", () => {
    if (meta.entry.kind === "retry") {
      if (opts && typeof opts.retry === "function") opts.retry();
      return;
    }
    openHref(meta.entry.href);
  });
  box.appendChild(btn);
  node.insertAdjacentElement("afterend", box);
  return { level: meta.level, node, box };
}

function buildHero(name) {
  const hero = document.createElement("div");
  hero.className = "hero";
  hero.innerHTML = `<img src="media/mallow-wave.png" alt="" />
    <p>${name ? escapeHtml(t("hero.greetNamed", { name })) : escapeHtml(t("hero.greet"))}${t("hero.intro")}<br />
    ${t("hero.ask")}</p>`;
  return hero;
}

function renderHero(name) {
  const thread = el("thread");
  thread.innerHTML = "";
  thread.appendChild(buildHero(name));
}

/* 切换语言时只换掉问候卡，不动已经落地的对话气泡（对话内容不是界面文案）。 */
function refreshHero() {
  const thread = el("thread");
  const old = thread.querySelector(".hero");
  if (!old) return;
  const name = state && state.identity && state.identity.name ? state.identity.name : "";
  old.replaceWith(buildHero(name));
}

function renderCaps(caps) {
  const box = el("caps");
  box.innerHTML = (caps || []).map((c) =>
    `<div class="cap"><b>${escapeHtml(c.label)}</b><span>${escapeHtml(c.note || "")}</span></div>`
  ).join("") || `<div class="cap"><b>${escapeHtml(t("caps.fallbackLabel"))}</b><span>${escapeHtml(t("caps.fallbackNote"))}</span></div>`;
}

function renderLinks(links) {
  const box = el("links");
  box.innerHTML = (links || []).map((l, index) =>
    `<button type="button" class="link" data-link="${index}"><span><b>${escapeHtml(l.label)}</b><br /><span>${escapeHtml(l.note || "")}</span></span><span>→</span></button>`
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
  el("chatInput").placeholder = show ? t("composer.placeholderLoggedOut") : t("composer.placeholder");
}

function setBusy(on) {
  busy = on;
  el("stopBtn").hidden = !on;
  el("sendBtn").disabled = on;
}

function renderHistory(items) {
  el("thread").innerHTML = "";
  items.forEach((m) => bubble(m.body || "", m.role === "user" ? "me" : "ai"));
}

/* ---------- 数据 ---------- */
async function loadState() {
  setOrb("connecting");
  setState("head.stateConnecting");
  const res = await bridge("ma:state", null, { openIfMissing: true });
  if (res.ok) {
    loggedIn = true;
    state = res.data || {};
    const name = state.identity && state.identity.name ? state.identity.name : "";
    setOrb("ok");
    setState("state.connected", "ok");
    renderHero(name);
    renderCaps(state.capabilities);
    renderLinks(state.links);
    showLogin(false);
    setFootNote("foot.withCount", { n: (state.counts && state.counts.messages) || 0 });
    restoreHistory();
    return;
  }
  loggedIn = false;
  setOrb("bad");
  const level = classifyError(res);
  setState(level === "unauthenticated" ? "state.loggedOut" : "state.notAttached", "bad");
  const meta = errorMeta(level);
  setFootNote(`err.${meta.level}.text`, null, res.error ? ` ${res.error}` : "");
  showLogin(true);
  renderHero("");
  renderError(res, { retry: () => loadState() });
  restoreHistory();
}

async function restoreHistory() {
  const res = await bridge("ma:history");
  if (!res.ok) {
    // 状态已经失败过时不再叠一条同级错误；已登录时历史读不到必须看得见。
    if (loggedIn) renderError(res, { retry: () => restoreHistory() });
    return;
  }
  const items = (res.data && res.data.messages) || [];
  if (!items.length) return;
  renderHistory(items);
}

/* 停止生成：通知页面桥用 AbortController 取消进行中的请求，
   已渲染的内容（提问气泡）保留，悬挂的「…」气泡必须撤掉，界面回到可输入。 */
function stopGenerating() {
  const turn = activeTurn;
  if (!turn || turn.aborted) return;
  turn.aborted = true;
  activeTurn = null;
  turn.pending.remove();
  setBusy(false);
  setOrb("ok");
  bridge("ma:abort", { requestId: turn.id });
  bubble(t("chat.stopped"), "sys");
  el("chatInput").focus();
}

async function sendMessage(text, opts) {
  const options = opts || {};
  const question = String(text || "").trim();
  if (!question || busy) return;
  if (!loggedIn) { showLogin(true); return; }
  if (!options.retry) bubble(question, "me");
  const turn = { id: `turn-${++turnSeq}`, question, pending: bubble(t("chat.pending"), "ai"), aborted: false };
  activeTurn = turn;
  setBusy(true);
  setOrb("connecting");
  const res = await bridge("ma:chat", { message: question, requestId: turn.id });
  if (turn.aborted) return; // 停止后迟到的响应一律丢弃：不补气泡、不改状态
  turn.pending.remove();
  activeTurn = null;
  setBusy(false);
  if (res.aborted) {
    setOrb("ok");
    bubble(t("chat.stopped"), "sys");
    return;
  }
  if (res.ok) {
    setOrb("ok");
    const data = res.data || {};
    const reply = data.reply || t("chat.empty");
    const node = bubble(reply, "ai");
    const anchor = renderSources(data, reply, node) || node;
    const actions = data.actions && data.actions.length
      ? data.actions
      : deriveActions(reply);
    renderActions(actions, anchor);
    return;
  }
  setOrb("bad");
  if (classifyError(res) === "unauthenticated") {
    loggedIn = false;
    showLogin(true);
  }
  const err = renderError(res, {
    retry: () => {
      err.node.remove();
      err.box.remove();
      sendMessage(question, { retry: true });
    },
  });
}

/* 清空历史：经内容脚本同源桥调 DELETE /api/superbrain/user/history。
   清空后回读一次，服务端若仍返回记录就如实渲染并说明，不假装清干净。 */
async function clearHistory() {
  el("clearConfirm").hidden = true;
  const res = await bridge("ma:clear-history");
  if (!res.ok) {
    renderError(res, { retry: () => clearHistory() });
    return;
  }
  if (state && state.counts) state.counts.messages = 0;
  renderHero(state && state.identity && state.identity.name ? state.identity.name : "");
  setFootNote("foot.withCount", { n: 0 });
  const check = await bridge("ma:history");
  const items = (check.ok && check.data && check.data.messages) || [];
  if (items.length) {
    renderHistory(items);
    bubble(t("clear.residual"), "sys");
  }
}

/* 切换语言：静态节点由词条表重画，状态相关区块按缓存重画一次。 */
function rerenderForLanguage() {
  document.title = t("head.name");
  renderStateLine();
  renderFootNote();
  showLogin(!loggedIn);
  if (state) {
    renderCaps(state.capabilities);
    renderLinks(state.links);
  }
  refreshHero();
}

/* ---------- 初始化 ---------- */
function init() {
  window.MA_I18N.init();
  window.MA_I18N.onChange(rerenderForLanguage);

  const tabButtons = Array.from(document.querySelectorAll(".tab"));
  const activateTab = (btn) => {
    tabButtons.forEach((b) => {
      b.classList.toggle("on", b === btn);
      b.setAttribute("aria-selected", b === btn ? "true" : "false");
    });
    document.querySelectorAll(".view").forEach((v) => v.classList.toggle("on", v.id === `view-${btn.dataset.view}`));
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
    input.value = "";
    sendMessage(text);
  });

  el("plusBtn").addEventListener("click", () => {
    const input = el("chatInput");
    input.value = t("plus.sample");
    input.focus();
  });

  el("stopBtn").addEventListener("click", stopGenerating);

  el("clearHistoryBtn").addEventListener("click", () => {
    el("clearConfirm").hidden = false;
  });
  el("clearConfirmNo").addEventListener("click", () => {
    el("clearConfirm").hidden = true;
  });
  el("clearConfirmYes").addEventListener("click", () => {
    clearHistory();
  });

  el("goLogin").addEventListener("click", () => {
    chrome.tabs.create({ url: `${SITE}/account/?mode=login` });
  });
  el("openSite").addEventListener("click", () => {
    chrome.tabs.create({ url: SITE + "/" });
  });
  el("langBtn").addEventListener("click", () => {
    window.MA_I18N.toggle();
  });

  loadState();
}

init();
