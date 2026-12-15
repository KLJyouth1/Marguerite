/* Marguerite 助手 · 页面同源桥
 * 侧栏不能直接读站点会话 Cookie；由页面里的 fetch 代跑用户版接口。
 * 只代理 /api/superbrain/user/*（普通账号），不碰管理端接口。
 */
(() => {
  const BRIDGE_FLAG = "ma-bridge-ready";

  const call = async (path, init) => {
    try {
      const res = await fetch(path, { credentials: "same-origin", ...init });
      if (!res.ok) return { ok: false, status: res.status };
      return { ok: true, data: await res.json() };
    } catch {
      return { ok: false, status: 0 };
    }
  };

  const jsonInit = (method, body) => ({
    method,
    headers: { "Content-Type": "application/json", Accept: "application/json" },
    body: JSON.stringify(body || {}),
  });

  chrome.runtime.onMessage.addListener((msg, _sender, sendResponse) => {
    if (!msg || typeof msg.type !== "string") return;
    if (msg.type === "ma:state") {
      call("/api/superbrain/user/state", { headers: { Accept: "application/json" } })
        .then(sendResponse);
      return true;
    }
    if (msg.type === "ma:history") {
      call("/api/superbrain/user/history", { headers: { Accept: "application/json" } })
        .then(sendResponse);
      return true;
    }
    if (msg.type === "ma:chat") {
      if (!msg.message) { sendResponse({ ok: false, status: 0 }); return true; }
      call("/api/superbrain/user/chat", jsonInit("POST", { message: msg.message }))
        .then(sendResponse);
      return true;
    }
  });

  // 页面标识：让侧栏知道当前页面，便于给「你在哪一页」的提示。
  if (!window[BRIDGE_FLAG]) {
    window[BRIDGE_FLAG] = true;
  }
})();
