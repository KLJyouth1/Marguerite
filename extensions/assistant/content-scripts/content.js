/* Marguerite 助手 · 页面同源桥
 * 侧栏不能直接读站点会话 Cookie；由页面里的 fetch 代跑用户版接口。
 * 只代理 /api/superbrain/user/*（普通账号），不碰管理端接口。
 */
(() => {
  const BRIDGE_FLAG = "ma-bridge-ready";
  // 进行中的对话请求：requestId -> AbortController（侧栏点「停止」时按 id 取消）。
  const pending = new Map();

  const call = async (path, init) => {
    try {
      const res = await fetch(path, { credentials: "same-origin", ...init });
      if (!res.ok) return { ok: false, status: res.status };
      return { ok: true, data: await res.json() };
    } catch (err) {
      // 被取消与网络不通必须分开：前者是用户主动停的，不该按错误渲染。
      if (err && err.name === "AbortError") return { ok: false, status: 0, aborted: true };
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
    if (msg.type === "ma:clear-history") {
      call("/api/superbrain/user/history", {
        method: "DELETE",
        headers: { Accept: "application/json" },
      }).then(sendResponse);
      return true;
    }
    if (msg.type === "ma:account") {
      call("/api/superbrain/user/account", { headers: { Accept: "application/json" } })
        .then(sendResponse);
      return true;
    }
    if (msg.type === "ma:chat") {
      if (!msg.message) { sendResponse({ ok: false, status: 0 }); return true; }
      const requestId = String(msg.requestId || "");
      const controller = new AbortController();
      if (requestId) pending.set(requestId, controller);
      const init = { ...jsonInit("POST", { message: msg.message }), signal: controller.signal };
      call("/api/superbrain/user/chat", init).then((res) => {
        if (requestId) pending.delete(requestId);
        sendResponse(res);
      });
      return true;
    }
    if (msg.type === "ma:abort") {
      const requestId = String(msg.requestId || "");
      const controller = pending.get(requestId);
      if (controller) {
        pending.delete(requestId);
        controller.abort();
      }
      sendResponse({ ok: true, data: { aborted: Boolean(controller) } });
      return true;
    }
  });

  // 页面标识：让侧栏知道当前页面，便于给「你在哪一页」的提示。
  if (!window[BRIDGE_FLAG]) {
    window[BRIDGE_FLAG] = true;
  }
})();
