/* Marguerite 超脑 · 页面内小挂件（Muse 形态：头像 + 状态 + 一句话）
 * 只做入口，不重复管理台面板的内容。点一下跳到值班面板。
 * 另外承担「页面同源代跑」：扩展自己跨源拿不到管理台 cookie，
 * 由已登录页面里的 fetch 带会话、CSRF 与多因子状态。
 */
(() => {
  const HOST_ID = "marguerite-superbrain-orb";
  // 清掉旧版本留下的白底浮层，避免新旧两个挂件同时出现
  document.getElementById("marguerite-superbrain-overlay")?.remove();
  if (document.getElementById(HOST_ID)) return;

  const host = document.createElement("div");
  host.id = HOST_ID;
  const root = host.attachShadow({ mode: "open" });

  root.innerHTML = `
    <style>
      :host { all: initial; }
      .wrap {
        position: fixed; right: 18px; bottom: 18px; z-index: 2147483647;
        display: flex; align-items: center; gap: 9px;
        padding: 7px 13px 7px 7px;
        background: rgba(19,19,21,.94);
        border: 1px solid #34343c; border-radius: 999px;
        box-shadow: 0 10px 30px rgba(0,0,0,.45);
        color: #ececf1; cursor: pointer; user-select: none;
        font: 12.5px/1.4 "Segoe UI","PingFang SC",system-ui,sans-serif;
        backdrop-filter: blur(8px);
        transition: transform .18s ease, border-color .18s ease;
      }
      .wrap:hover { transform: translateY(-1px); border-color: #4a4a56; }
      .wrap:focus-visible { outline: 2px solid #c9a86a; outline-offset: 2px; }
      .orb { position: relative; width: 28px; height: 28px; flex: 0 0 28px; }
      .orb img {
        width: 28px; height: 28px; border-radius: 50%; object-fit: cover;
        animation: breathe 4.2s ease-in-out infinite;
      }
      .dot {
        position: absolute; right: -1px; bottom: -1px; width: 9px; height: 9px;
        border-radius: 50%; background: #6b6b76; border: 2px solid #131315;
      }
      .dot.ok { background: #4ade80; box-shadow: 0 0 7px rgba(74,222,128,.75); }
      .dot.bad { background: #f87171; }
      .dot.wait { background: #fbbf24; animation: pulse 1.4s ease-in-out infinite; }
      .txt { display: flex; flex-direction: column; line-height: 1.25; }
      .t1 { font-weight: 600; }
      .t2 { color: #b9b9c3; font-size: 11px; }
      @keyframes breathe { 0%,100% { transform: scale(1); } 50% { transform: scale(1.06); } }
      @keyframes pulse { 0%,100% { opacity: .4; } 50% { opacity: 1; } }
      @media (prefers-reduced-motion: reduce) {
        *, *::before, *::after { animation: none !important; transition: none !important; }
      }
    </style>
    <div class="wrap" id="wrap" role="button" tabindex="0" title="打开超脑值班面板">
      <span class="orb">
        <img id="img" src="" alt="" />
        <span class="dot wait" id="dot"></span>
      </span>
      <span class="txt"><span class="t1" id="name">超脑</span><span class="t2" id="sub">正在连接…</span></span>
    </div>`;

  const img = root.getElementById("img");
  const dot = root.getElementById("dot");
  const sub = root.getElementById("sub");
  const nameNode = root.getElementById("name");
  const wrap = root.getElementById("wrap");

  /* 页面挂件只有这几句文案：内容脚本拿不到扩展页面的 i18n.js（不向站点暴露资源），
   * 所以自带一张小表，读同一个 sb.lang 键。 */
  const WIDGET_TEXT = {
    zh: {
      name: "超脑",
      connecting: "正在连接…",
      notAttached: "未接入",
      connected: "已连接",
      pending: "{n} 条待处理",
      title: "打开超脑值班面板",
    },
    en: {
      name: "Superbrain",
      connecting: "Connecting…",
      notAttached: "Not connected",
      connected: "Connected",
      pending: "{n} pending",
      title: "Open duty console",
    },
  };
  let lang = "zh";
  const wt = (key, vars) => {
    const dict = WIDGET_TEXT[lang] || WIDGET_TEXT.zh;
    let value = dict[key];
    if (value === undefined) value = WIDGET_TEXT.zh[key];
    if (value === undefined) return key;
    if (!vars) return value;
    return value.replace(/\{(\w+)\}/g, (whole, name) =>
      Object.prototype.hasOwnProperty.call(vars, name) ? String(vars[name]) : whole);
  };

  const FRAMES = {
    idle: "media/mallow-idle.png",
    blink: "media/mallow-blink.png",
    wave: "media/mallow-wave.png",
    alert: "media/mallow-alert.png",
  };
  const src = (k) => chrome.runtime.getURL(FRAMES[k]);
  img.src = src("idle");

  /* 「减少动态效果」下不眨眼：定时器照跑，但一帧都不换。 */
  const reduceMotion = () =>
    Boolean(window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches);

  let stateName = "wait";
  let lastKey = "connecting";
  let lastVars = null;
  setInterval(() => {
    if (reduceMotion()) return;
    if (stateName === "ok" || stateName === "work") {
      img.src = src("blink");
      setTimeout(() => { img.src = src(stateName === "ok" ? "idle" : "wave"); }, 250);
    }
  }, 4200);

  function apply(state, key, vars) {
    stateName = state;
    lastKey = key;
    lastVars = vars || null;
    dot.className = `dot ${state}`;
    img.src = src(state === "alert" ? "alert" : state === "work" ? "wave" : "idle");
    sub.textContent = wt(key, lastVars);
  }

  function applyLang() {
    nameNode.textContent = wt("name");
    wrap.title = wt("title");
    wrap.setAttribute("aria-label", wt("title"));
    sub.textContent = wt(lastKey, lastVars);
  }

  try {
    chrome.storage.local.get("sb.lang", (stored) => {
      if (chrome.runtime.lastError) return;
      const next = stored && stored["sb.lang"];
      if (next === "en" || next === "zh") {
        lang = next;
        applyLang();
      }
    });
    chrome.storage.onChanged.addListener((changes, area) => {
      if (area !== "local" || !changes["sb.lang"]) return;
      const next = changes["sb.lang"].newValue;
      if (next !== "en" && next !== "zh") return;
      lang = next;
      applyLang();
    });
  } catch {
    /* 读不到存储就保持默认中文 */
  }
  applyLang();

  chrome.runtime.sendMessage({ type: "sb:get-state" }, (res) => {
    if (chrome.runtime.lastError || !res) { apply("bad", "notAttached"); return; }
    const st = res.state;
    if (!st || !st.connected) { apply("bad", "notAttached"); return; }
    const n = st.status?.alertsUnacknowledged || 0;
    apply(n > 0 ? "alert" : "ok", n > 0 ? "pending" : "connected", { n });
  });

  const openDuty = () => {
    window.open("https://marguerite.gxggm.com/admin/?view=guardian", "_blank", "noopener");
  };
  wrap.addEventListener("click", openDuty);
  wrap.addEventListener("keydown", (event) => {
    if (event.key !== "Enter" && event.key !== " ") return;
    event.preventDefault();
    openDuty();
  });

  /* ---------- 同源代跑 ---------- */
  const adminSession = async () => {
    try {
      const r = await fetch("/api/admin/session", { credentials: "same-origin" });
      return r.ok ? await r.json() : {};
    } catch { return {}; }
  };

  const sameOrigin = async (path, init) => {
    try {
      const r = await fetch(path, { credentials: "same-origin", ...init });
      if (!r.ok) return { ok: false, status: r.status };
      return { ok: true, data: await r.json() };
    } catch {
      return { ok: false, status: 0 };
    }
  };

  const adminWrite = async (path, body) => {
    const s = await adminSession();
    return sameOrigin(path, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Accept: "application/json",
        "X-Admin-CSRF": (s && s.csrf_token) || "",
      },
      body: JSON.stringify(body || {}),
    });
  };

  /* 只有查询参数、没有请求体的写端点（如 /defense/unban?ip=…）。 */
  const adminPost = async (path) => {
    const s = await adminSession();
    return sameOrigin(path, {
      method: "POST",
      headers: {
        Accept: "application/json",
        "X-Admin-CSRF": (s && s.csrf_token) || "",
      },
    });
  };

  /* ---------- 浏览器助理：观察 + 单步执行 ----------
   * 只在管理台页面里做，扩展侧必须先过打字确认才会发消息过来；这里再核一遍目标：
   * 路径要能重新解析、指纹要还对得上、密码框一律不碰、禁用元素不点。
   * 执行前后各取一次页面读数，由扩展侧比对——没变就如实记「未变更」。 */
  const OBSERVE_LIMIT = 60;
  const OBSERVE_SELECTOR = [
    "a[href]", "button", "input", "select", "textarea",
    "[role=button]", "[role=link]", "[role=tab]", "[role=menuitem]",
    "[tabindex]:not([tabindex='-1'])",
  ].join(",");

  const isVisible = (node) => {
    const rect = node.getBoundingClientRect();
    if (rect.width <= 0 || rect.height <= 0) return false;
    const style = window.getComputedStyle(node);
    return style.visibility !== "hidden" && style.display !== "none";
  };

  const isSecret = (node) =>
    String(node.getAttribute("type") || "").toLowerCase() === "password";

  const textOf = (node) => {
    const own = (node.textContent || "").replace(/\s+/g, " ").trim();
    const label = node.getAttribute("aria-label") || node.getAttribute("title") || "";
    /* 密码框的 value 绝不外泄：观察结果里只标 secret，不带值。 */
    const value = typeof node.value === "string" && !isSecret(node) ? node.value.trim() : "";
    return (own || label || value).slice(0, 80);
  };

  const fingerprintOf = (node) =>
    `${node.tagName.toLowerCase()}|${node.getAttribute("type") || ""}|${textOf(node)}`;

  const cssPath = (node) => {
    if (node.id) return `#${CSS.escape(node.id)}`;
    const parts = [];
    let cur = node;
    let depth = 0;
    while (cur && cur.nodeType === 1 && depth < 6) {
      const tag = cur.tagName.toLowerCase();
      if (cur.id) { parts.unshift(`#${CSS.escape(cur.id)}`); break; }
      const parent = cur.parentElement;
      if (!parent) { parts.unshift(tag); break; }
      const same = Array.from(parent.children).filter((c) => c.tagName === cur.tagName);
      const nth = same.indexOf(cur) + 1;
      parts.unshift(same.length > 1 ? `${tag}:nth-of-type(${nth})` : tag);
      cur = parent;
      depth += 1;
    }
    return parts.join(" > ");
  };

  const digestOf = (node) => ({
    url: location.href,
    title: document.title,
    domSize: document.getElementsByTagName("*").length,
    activeTag: document.activeElement ? document.activeElement.tagName.toLowerCase() : "",
    value: node && typeof node.value === "string" && !isSecret(node) ? node.value.slice(0, 120) : "",
    disabled: Boolean(node && node.disabled),
    checked: Boolean(node && node.checked),
    ariaPressed: (node && node.getAttribute("aria-pressed")) || "",
    text: node ? textOf(node) : "",
  });

  const observe = () => {
    const nodes = Array.from(document.querySelectorAll(OBSERVE_SELECTOR))
      .filter(isVisible)
      .slice(0, OBSERVE_LIMIT);
    return {
      url: location.href,
      title: document.title,
      count: nodes.length,
      items: nodes.map((node, index) => ({
        index,
        tag: node.tagName.toLowerCase(),
        role: node.getAttribute("role") || "",
        type: node.getAttribute("type") || "",
        text: textOf(node),
        disabled: Boolean(node.disabled),
        secret: isSecret(node),
        path: cssPath(node),
        fingerprint: fingerprintOf(node),
      })),
    };
  };

  const willNavigate = (node) => {
    const tag = node.tagName;
    const type = String(node.getAttribute("type") || "").toLowerCase();
    if (tag === "A") return Boolean(node.getAttribute("href"));
    if (tag === "INPUT") return type === "submit";
    if (tag === "BUTTON") {
      return (type || "submit") === "submit" && Boolean(node.form);
    }
    return false;
  };

  const act = async (msg) => {
    const kind = msg.kind === "fill" ? "fill" : "click";
    const path = String(msg.path || "");
    if (!path) return { ok: false, status: 0, reason: "NO_TARGET" };
    let node = null;
    try { node = document.querySelector(path); } catch (err) { node = null; }
    if (!node) return { ok: false, status: 0, reason: "STALE" };
    if (fingerprintOf(node) !== String(msg.fingerprint || "")) {
      return { ok: false, status: 0, reason: "STALE" };
    }
    if (isSecret(node)) return { ok: false, status: 0, reason: "SECRET_FIELD" };
    if (node.disabled) return { ok: false, status: 0, reason: "DISABLED" };

    const before = digestOf(node);
    const navigating = kind === "click" && willNavigate(node);
    if (kind === "click") {
      node.click();
    } else {
      const value = String(msg.value === undefined || msg.value === null ? "" : msg.value).slice(0, 500);
      const proto = node.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
      const setter = Object.getOwnPropertyDescriptor(proto, "value");
      if (setter && setter.set) setter.set.call(node, value);
      else node.value = value;
      node.dispatchEvent(new Event("input", { bubbles: true }));
      node.dispatchEvent(new Event("change", { bubbles: true }));
    }
    const immediate = digestOf(node);
    if (navigating) {
      /* 会跳转的动作立即应答：文档马上要换，等不到「之后」的读数。 */
      return { ok: true, data: { kind, path, before, after: immediate, navigating: true } };
    }
    await new Promise((resolve) => setTimeout(resolve, 120));
    return { ok: true, data: { kind, path, before, after: digestOf(node), navigating: false } };
  };

  chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
    if (!msg || typeof msg.type !== "string") return;
    if (msg.type === "sb:page-status") {
      sameOrigin("/api/superbrain/status", { headers: { Accept: "application/json" } })
        .then(sendResponse);
      return true;
    }
    if (msg.type === "sb:page-alerts") {
      sameOrigin("/api/superbrain/alerts", { headers: { Accept: "application/json" } })
        .then(sendResponse);
      return true;
    }
    if (msg.type === "sb:page-digest") {
      sameOrigin("/api/superbrain/alerts/digest", { headers: { Accept: "application/json" } })
        .then(sendResponse);
      return true;
    }
    if (msg.type === "sb:page-capabilities") {
      // 能力契约：只读端点，走管理台同源会话（服务端没上线时 404，扩展侧降级到内置默认契约）。
      sameOrigin("/api/superbrain/capabilities", { headers: { Accept: "application/json" } })
        .then(sendResponse);
      return true;
    }
    if (msg.type === "sb:page-series") {
      // 时序读数：只读端点；服务端没上线时 404，扩展侧如实显示「暂无数据」。
      const hours = Number(msg.hours) > 0 ? Number(msg.hours) : 24;
      sameOrigin(`/api/superbrain/status/series?hours=${hours}`, { headers: { Accept: "application/json" } })
        .then(sendResponse);
      return true;
    }
    if (msg.type === "sb:page-defense-snapshot") {
      // 三张只读聚合快照：走管理台同源会话（扩展 token 也可直连，这里是回落通道）。
      sameOrigin("/api/superbrain/defense/snapshot", { headers: { Accept: "application/json" } })
        .then(sendResponse);
      return true;
    }
    if (msg.type === "sb:page-evidence-snapshot") {
      sameOrigin("/api/superbrain/evidence/snapshot", { headers: { Accept: "application/json" } })
        .then(sendResponse);
      return true;
    }
    if (msg.type === "sb:page-models-snapshot") {
      sameOrigin("/api/superbrain/models/snapshot", { headers: { Accept: "application/json" } })
        .then(sendResponse);
      return true;
    }
    if (msg.type === "sb:page-takeover") {
      // 人工接管：owner 会话 + CSRF，扩展自己不带任何凭据。
      adminWrite("/api/superbrain/kill-switch/takeover", { reason: msg.reason || "扩展端人工接管" })
        .then(sendResponse);
      return true;
    }
    if (msg.type === "sb:page-revoke-all") {
      // 吊销全部扩展 token：只认 owner 会话，所以必须走页面同源代跑。
      adminPost("/api/superbrain/tokens/revoke-all").then(sendResponse);
      return true;
    }
    if (msg.type === "sb:page-unban") {
      // 解封一条 IP：审批人由服务端从已认证身份推导，扩展**不带** approver。
      if (!msg.ip) { sendResponse({ ok: false, status: 0, reason: "NO_TARGET" }); return true; }
      adminPost(`/api/superbrain/defense/unban?ip=${encodeURIComponent(msg.ip)}`).then(sendResponse);
      return true;
    }
    if (msg.type === "sb:page-observe") {
      // 浏览器助理 · 观察：只读列出当前页面里可见的可交互元素。
      sendResponse({ ok: true, data: observe() });
      return true;
    }
    if (msg.type === "sb:page-act") {
      // 浏览器助理 · 单步执行：扩展侧已过打字确认；这里再核目标、核指纹、拒密码框。
      act(msg).then(sendResponse);
      return true;
    }
    if (msg.type === "sb:page-ack") {
      if (!msg.key) { sendResponse({ ok: false, status: 0 }); return true; }
      adminWrite(`/api/superbrain/alerts/${encodeURIComponent(msg.key)}/acknowledge`, {})
        .then(sendResponse);
      return true;
    }
    if (msg.type === "sb:page-false-positive") {
      if (!msg.rootCause) { sendResponse({ ok: false, status: 0 }); return true; }
      adminWrite(
        `/api/superbrain/alerts/${encodeURIComponent(msg.rootCause)}/false-positive`,
        { note: msg.note || "扩展端标记误报" }
      ).then(sendResponse);
      return true;
    }
    if (msg.type === "sb:page-kill-switch") {
      // 管理台登录态下也能操作 kill-switch：与确认/误报同一条同源代跑通道，
      // 仍然要 owner 会话 + CSRF，扩展自己不带任何凭据。
      adminWrite(
        msg.on ? "/api/superbrain/kill-switch/stop-defense" : "/api/superbrain/kill-switch/resume",
        { reason: msg.reason || "扩展端操作" }
      ).then(sendResponse);
      return true;
    }
    if (msg.type === "sb:page-diagnose") {
      // 规则诊断是只读端点（不调模型、不修东西），但只认 owner 会话，
      // 所以和 kill-switch 一样走管理台同源代跑。
      adminWrite("/api/superbrain/diagnose", {
        error_text: msg.errorText || "", code: msg.code || "",
        log_lines: [], trace_id: "", timestamp: "",
      }).then(sendResponse);
      return true;
    }
    if (msg.type === "sb:page-escalate-due") {
      // 手动触发一次到期升级扫描（owner-only 端点，走管理台会话 + CSRF）。
      adminWrite("/api/superbrain/alerts/escalate-due", {}).then(sendResponse);
      return true;
    }
    if (msg.type === "sb:page-maintenance") {
      sameOrigin("/api/superbrain/maintenance/status", { headers: { Accept: "application/json" } })
        .then(sendResponse);
      return true;
    }
    if (msg.type === "sb:page-integrity") {
      sameOrigin("/api/superbrain/integrity/status", { headers: { Accept: "application/json" } })
        .then(sendResponse);
      return true;
    }
    if (msg.type === "sb:page-agents") {
      sameOrigin("/api/superbrain/agents", { headers: { Accept: "application/json" } })
        .then(sendResponse);
      return true;
    }
    if (msg.type === "sb:page-chat") {
      adminSession().then((s) => sameOrigin("/api/superbrain/agent/chat", {
        method: "POST",
        headers: {
          "Content-Type": "application/json",
          Accept: "application/json",
          "X-Admin-CSRF": (s && s.csrf_token) || "",
        },
        body: JSON.stringify({ message: msg.message }),
      })).then(sendResponse);
      return true;
    }
    if (msg.type === "sb:page-action-read") {
      // 对话里的只读动作卡：点一下就真的执行（只读端点，owner 会话 + CSRF）。
      if (!msg.action) { sendResponse({ ok: false, status: 0 }); return true; }
      adminWrite("/api/superbrain/agent/actions/read", {
        action: msg.action, target: msg.target || "",
      }).then(sendResponse);
      return true;
    }
    if (msg.type === "sb:page-action-write") {
      // 对话里的写动作待批卡：只有人工点了确认（confirmed === true）才发得出去；
      // 没有确认就不发任何写请求。
      if (!msg.action || msg.confirmed !== true) {
        sendResponse({ ok: false, status: 0, reason: "CONFIRMATION_REQUIRED" });
        return true;
      }
      adminWrite("/api/superbrain/agent/actions/write", {
        action: msg.action, target: msg.target || "",
        reason: msg.reason || "对话动作卡人工确认",
        approved_by: msg.approvedBy || "",
        confirmed: true,
      }).then(sendResponse);
      return true;
    }
  });

  document.documentElement.appendChild(host);
})();
