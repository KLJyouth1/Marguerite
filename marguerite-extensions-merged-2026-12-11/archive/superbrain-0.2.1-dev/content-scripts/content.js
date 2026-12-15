/* Marguerite 超脑 · 页面内小挂件（Muse 形态：头像 + 状态 + 一句话）
 * 只做入口，不重复管理台面板的内容。点一下跳到值班面板。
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
      .t2 { color: #8d8d99; font-size: 11px; }
      @keyframes breathe { 0%,100% { transform: scale(1); } 50% { transform: scale(1.06); } }
      @keyframes pulse { 0%,100% { opacity: .4; } 50% { opacity: 1; } }
    </style>
    <div class="wrap" title="打开超脑值班面板">
      <span class="orb">
        <img id="img" src="" alt="" />
        <span class="dot wait" id="dot"></span>
      </span>
      <span class="txt"><span class="t1">超脑</span><span class="t2" id="sub">正在连接…</span></span>
    </div>`;

  const img = root.getElementById("img");
  const dot = root.getElementById("dot");
  const sub = root.getElementById("sub");

  const FRAMES = {
    idle: "media/mallow-idle.png",
    blink: "media/mallow-blink.png",
    wave: "media/mallow-wave.png",
    alert: "media/mallow-alert.png",
  };
  const src = (k) => chrome.runtime.getURL(FRAMES[k]);
  img.src = src("idle");

  let stateName = "wait";
  setInterval(() => {
    if (stateName === "ok" || stateName === "work") {
      img.src = src("blink");
      setTimeout(() => { img.src = src(stateName === "ok" ? "idle" : "wave"); }, 250);
    }
  }, 4200);

  function apply(state, text) {
    stateName = state;
    dot.className = `dot ${state}`;
    img.src = src(state === "alert" ? "alert" : state === "work" ? "wave" : "idle");
    sub.textContent = text;
  }

  chrome.runtime.sendMessage({ type: "sb:get-state" }, (res) => {
    if (chrome.runtime.lastError || !res) { apply("bad", "未接入"); return; }
    const st = res.state;
    if (!st || !st.connected) { apply("bad", "未接入"); return; }
    const n = st.status?.alertsUnacknowledged || 0;
    apply(n > 0 ? "alert" : "ok", n > 0 ? `${n} 条待处理` : "已连接");
  });

  root.querySelector(".wrap").addEventListener("click", () => {
    window.open("https://marguerite.gxggm.com/admin/?view=guardian", "_blank", "noopener");
  });

  /* 代理侧栏的请求：页面里的同源 fetch 才有登录态，扩展自己跨源拿不到 cookie */
  chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
    if (!msg || typeof msg.type !== "string") return;
    if (msg.type === "sb:page-status") {
      fetch("/api/superbrain/status", { credentials: "same-origin", headers: { Accept: "application/json" } })
        .then((r) => (r.ok ? r.json().then((d) => sendResponse({ ok: true, data: d }))
                           : sendResponse({ ok: false, status: r.status })))
        .catch(() => sendResponse({ ok: false, status: 0 }));
      return true;
    }
    if (msg.type === "sb:page-alerts") {
      fetch("/api/superbrain/alerts", { credentials: "same-origin", headers: { Accept: "application/json" } })
        .then((r) => (r.ok ? r.json().then((d) => sendResponse({ ok: true, data: d }))
                           : sendResponse({ ok: false, status: r.status })))
        .catch(() => sendResponse({ ok: false, status: 0 }));
      return true;
    }
    if (msg.type === "sb:page-chat") {
      fetch("/api/admin/session", { credentials: "same-origin" })
        .then((r) => (r.ok ? r.json() : {}))
        .catch(() => ({}))
        .then((s) => fetch("/api/superbrain/agent/chat", {
          method: "POST",
          credentials: "same-origin",
          headers: {
            "Content-Type": "application/json",
            Accept: "application/json",
            "X-Admin-CSRF": (s && s.csrf_token) || "",
          },
          body: JSON.stringify({ message: msg.message }),
        }))
        .then((r) => (r.ok ? r.json().then((d) => sendResponse({ ok: true, data: d }))
                           : sendResponse({ ok: false, status: r.status })))
        .catch(() => sendResponse({ ok: false, status: 0 }));
      return true;
    }
  });

  document.documentElement.appendChild(host);
})();
