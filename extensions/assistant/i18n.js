/* Marguerite 助手 · 词条表（i18n）
 * 界面文案只在这一张表里维护：默认中文，可切英文，不新增第三语言。
 * 侧栏与设置页共用本文件；语言偏好写 localStorage（扩展页面同源），
 * 因此不需要 storage 权限，也不向站点页面暴露任何资源。
 *
 * 约定：
 *  - key 用「区域.语义」，值里的 {name} / {n} 由 t(key, vars) 填；
 *  - 缺词条时回落到中文并记进 misses（夹具据此断言「没有漏翻」）；
 *  - apply() 负责静态节点：data-i18n（文本）、data-i18n-html（带标记）、
 *    data-i18n-placeholder / -title / -aria-label / -alt（属性）。
 */
(() => {
  const STORAGE_KEY = "ma.lang";
  const LANGS = ["zh", "en"];

  const DICTS = {
    zh: {
      "head.name": "Marguerite 助手",
      "head.orbAlt": "助手形象",
      "head.stateConnecting": "正在连接…",
      "head.openSite": "打开官网",
      "tab.chat": "对话",
      "tab.links": "快捷入口",
      "thread.clear": "清空历史",
      "confirm.text": "清空后本账号的对话历史会从服务端删除，无法恢复。",
      "confirm.yes": "确认清空",
      "confirm.no": "取消",
      "composer.plus": "常用问题",
      "composer.placeholder": "问我产品怎么用",
      "composer.placeholderLoggedOut": "登录后即可对话",
      "composer.stop": "停止",
      "composer.send": "发送",
      "links.capsTitle": "我能帮你做什么",
      "links.linksTitle": "常用入口",
      "login.text": "登录后才能对话：助手只认你自己的账户会话，不读别人的数据。",
      "login.go": "去登录",
      "foot.default": "内容仅作产品使用帮助，不构成投资建议。",
      "foot.withCount": "内容仅作产品使用帮助，不构成投资建议。已对话 {n} 条。",
      "lang.toggle": "切换语言",
      "lang.switchTo": "EN",
      "state.connected": "已连接",
      "state.loggedOut": "未登录",
      "state.notAttached": "未接入",
      "err.unauthenticated.title": "未登录",
      "err.unauthenticated.text": "未登录：助手只读你自己的账户信息，登录后即可对话。",
      "err.unauthenticated.entry": "去登录",
      "err.forbidden.title": "无权限",
      "err.forbidden.text": "无权限：这个账号没有助手的访问权限，去个人中心确认当前登录的是哪个账号。",
      "err.forbidden.entry": "打开个人中心",
      "err.offline.title": "网络不可达",
      "err.offline.text": "网络不可达：页面里的助手桥连不上站点接口，检查网络后重试。",
      "err.offline.entry": "重试",
      "err.bridge.title": "页面桥不可用",
      "err.bridge.text": "页面桥不可用：侧栏连不上官网页面里的助手桥，打开站点页后再试。",
      "err.bridge.entry": "打开站点页",
      "err.ratelimit.title": "限流",
      "err.ratelimit.text": "限流：一分钟内问得太多，歇一分钟再重试。",
      "err.ratelimit.entry": "重试",
      "err.model.title": "模型不可用",
      "err.model.text": "模型不可用：助手没接上模型或模型返回异常，稍后重试。",
      "err.model.entry": "重试",
      "err.server.title": "服务端错误",
      "err.server.text": "服务端错误：站点接口暂不可用，稍后重试。",
      "err.server.entry": "重试",
      "link.account": "打开个人中心",
      "link.download": "打开下载页",
      "link.plans": "查看套餐与积分",
      "link.mcp": "查看 MCP 接入",
      "link.docs": "打开技术文档",
      "act.unsafeIgnored": "该动作链接不安全，已忽略。",
      "src.account": "本人账户摘要",
      "src.pricing": "官网定价配置",
      "src.download": "下载页版本与校验",
      "src.mcp": "MCP 接入页",
      "src.title": "来源",
      "hero.greetNamed": "你好，{name}。",
      "hero.greet": "你好。",
      "hero.intro": "我是 <b>Marguerite 助手</b>，形象叫 Mallow。",
      "hero.ask": "可以问我：<b>桌面端怎么下载</b>、<b>积分怎么用</b>、<b>设备授权到期</b>、<b>MCP 怎么接</b>。",
      "caps.fallbackLabel": "产品答疑",
      "caps.fallbackNote": "套餐、下载、设备与 MCP 接入",
      "chat.pending": "…",
      "chat.stopped": "已停止生成。",
      "chat.empty": "（空回复）",
      "clear.residual": "服务端仍返回了历史记录，这次清空没有生效。",
      "bridge.openedAccount": "已为你打开个人中心，登录后我就能回答了",
      "bridge.noSitePage": "当前没有打开官网页面",
      "bridge.noResponse": "页面里的助手桥没有响应",
      "bridge.unavailable": "页面里的助手桥不可用",
      "plus.sample": "桌面端怎么下载？装好后怎么登录？",
      "opt.pageTitle": "Marguerite 助手 · 设置",
      "opt.version": "扩展 {v}",
      "opt.howTitle": "怎么用",
      "opt.howBody": "先在浏览器打开 <b>marguerite.gxggm.com</b> 的任意页面并登录账户，再点工具栏图标打开侧栏。助手直接使用你在该站点的登录会话，不需要额外填 token。",
      "opt.openAccount": "登录个人中心",
      "opt.openDownload": "下载桌面端",
      "opt.openDocs": "技术文档",
      "opt.privacyTitle": "边界与隐私",
      "opt.privacy1": "只调用 <code>/api/superbrain/user/*</code>：普通账号的问答与本人对话历史。",
      "opt.privacy2": "不读取管理端数据、告警、探针、财务或其他用户信息。",
      "opt.privacy3": "对话按账号服务端隔离；扩展本身不把你的聊天写进浏览器存储。",
      "opt.privacy4": "回答仅作产品使用帮助，不构成投资建议，也不承诺收益。",
      "opt.faqTitle": "常见问题",
      "opt.faq1": "<b>侧栏显示未接入？</b>确认当前标签页是 marguerite.gxggm.com，并刷新一次页面让页面桥注入。",
      "opt.faq2": "<b>显示未登录？</b>点上方「登录个人中心」完成登录后重新打开侧栏。",
      "opt.faq3": "<b>问得太快？</b>每个账号每分钟有提问上限，歇一分钟即可。",
    },
    en: {
      "head.name": "Marguerite Assistant",
      "head.orbAlt": "Assistant avatar",
      "head.stateConnecting": "Connecting…",
      "head.openSite": "Open website",
      "tab.chat": "Chat",
      "tab.links": "Quick links",
      "thread.clear": "Clear history",
      "confirm.text": "Clearing deletes this account's chat history on the server. It cannot be undone.",
      "confirm.yes": "Confirm clear",
      "confirm.no": "Cancel",
      "composer.plus": "Common questions",
      "composer.placeholder": "Ask me how to use the product",
      "composer.placeholderLoggedOut": "Sign in to chat",
      "composer.stop": "Stop",
      "composer.send": "Send",
      "links.capsTitle": "What I can help with",
      "links.linksTitle": "Common destinations",
      "login.text": "Sign in to chat: the assistant only uses your own account session and never reads anyone else's data.",
      "login.go": "Sign in",
      "foot.default": "Product usage help only; not investment advice.",
      "foot.withCount": "Product usage help only; not investment advice. {n} messages so far.",
      "lang.toggle": "Switch language",
      "lang.switchTo": "中",
      "state.connected": "Connected",
      "state.loggedOut": "Not signed in",
      "state.notAttached": "Not connected",
      "err.unauthenticated.title": "Not signed in",
      "err.unauthenticated.text": "Not signed in: the assistant only reads your own account data. Sign in to chat.",
      "err.unauthenticated.entry": "Sign in",
      "err.forbidden.title": "No permission",
      "err.forbidden.text": "No permission: this account cannot use the assistant. Open your account page to check which account is signed in.",
      "err.forbidden.entry": "Open account",
      "err.offline.title": "Network unreachable",
      "err.offline.text": "Network unreachable: the page bridge cannot reach the site API. Check your network and retry.",
      "err.offline.entry": "Retry",
      "err.bridge.title": "Page bridge unavailable",
      "err.bridge.text": "Page bridge unavailable: the sidebar cannot reach the assistant bridge in a site page. Open a site page and retry.",
      "err.bridge.entry": "Open site page",
      "err.ratelimit.title": "Rate limited",
      "err.ratelimit.text": "Rate limited: too many questions in one minute. Wait a minute and retry.",
      "err.ratelimit.entry": "Retry",
      "err.model.title": "Model unavailable",
      "err.model.text": "Model unavailable: the assistant is not connected to a model or the model failed. Retry later.",
      "err.model.entry": "Retry",
      "err.server.title": "Server error",
      "err.server.text": "Server error: the site API is temporarily unavailable. Retry later.",
      "err.server.entry": "Retry",
      "link.account": "Open account",
      "link.download": "Open downloads",
      "link.plans": "View plans & credits",
      "link.mcp": "MCP setup",
      "link.docs": "Open docs",
      "act.unsafeIgnored": "This action link is unsafe and was ignored.",
      "src.account": "My account summary",
      "src.pricing": "Official pricing config",
      "src.download": "Download page version & checksum",
      "src.mcp": "MCP setup page",
      "src.title": "Sources",
      "hero.greetNamed": "Hi, {name}.",
      "hero.greet": "Hi.",
      "hero.intro": "I am the <b>Marguerite Assistant</b>, my avatar is called Mallow.",
      "hero.ask": "Ask me: <b>how to download the desktop app</b>, <b>how credits work</b>, <b>when device licences expire</b>, <b>how to connect MCP</b>.",
      "caps.fallbackLabel": "Product Q&A",
      "caps.fallbackNote": "Plans, downloads, devices and MCP setup",
      "chat.pending": "…",
      "chat.stopped": "Generation stopped.",
      "chat.empty": "(empty reply)",
      "clear.residual": "The server still returned history, so this clear did not take effect.",
      "bridge.openedAccount": "I opened your account page for you; sign in and I can answer",
      "bridge.noSitePage": "No site page is open",
      "bridge.noResponse": "The assistant bridge in the page did not respond",
      "bridge.unavailable": "The assistant bridge in the page is unavailable",
      "plus.sample": "How do I download the desktop app? How do I sign in after installing?",
      "opt.pageTitle": "Marguerite Assistant · Settings",
      "opt.version": "Extension {v}",
      "opt.howTitle": "How to use",
      "opt.howBody": "Open any page on <b>marguerite.gxggm.com</b>, sign in, then click the toolbar icon to open the sidebar. The assistant reuses your session on that site, so no token is needed.",
      "opt.openAccount": "Sign in to account",
      "opt.openDownload": "Download desktop app",
      "opt.openDocs": "Technical docs",
      "opt.privacyTitle": "Boundaries and privacy",
      "opt.privacy1": "Only calls <code>/api/superbrain/user/*</code>: Q&A and your own chat history.",
      "opt.privacy2": "Never reads admin data, alerts, probes, finance or other users' information.",
      "opt.privacy3": "Chats are isolated per account on the server; the extension never writes your chats into browser storage.",
      "opt.privacy4": "Answers are product usage help only: not investment advice, no return promises.",
      "opt.faqTitle": "FAQ",
      "opt.faq1": "<b>Sidebar says not connected?</b> Make sure the current tab is marguerite.gxggm.com and reload it once so the page bridge is injected.",
      "opt.faq2": "<b>Says not signed in?</b> Click “Sign in to account” above, finish signing in, then reopen the sidebar.",
      "opt.faq3": "<b>Too many questions?</b> Each account has a per-minute limit; wait a minute.",
    },
  };

  let lang = "zh";
  const misses = [];
  const listeners = [];

  function normalize(value) {
    return LANGS.indexOf(value) === -1 ? null : value;
  }

  function readStored() {
    try {
      return normalize(window.localStorage.getItem(STORAGE_KEY));
    } catch {
      return null;
    }
  }

  function writeStored(value) {
    try {
      window.localStorage.setItem(STORAGE_KEY, value);
    } catch {
      /* 无痕模式或 file:// 禁用存储时只保留本次页面的选择 */
    }
  }

  function fill(value, vars) {
    if (!vars) return value;
    return value.replace(/\{(\w+)\}/g, (whole, name) =>
      Object.prototype.hasOwnProperty.call(vars, name) ? String(vars[name]) : whole);
  }

  function t(key, vars) {
    const dict = DICTS[lang] || DICTS.zh;
    let value = dict[key];
    if (value === undefined) {
      misses.push(`${lang}:${key}`);
      value = DICTS.zh[key];
    }
    if (value === undefined) {
      misses.push(`zh:${key}`);
      return key;
    }
    return fill(value, vars);
  }

  function apply(root) {
    if (typeof document === "undefined") return;
    const scope = root || document;
    scope.querySelectorAll("[data-i18n]").forEach((node) => {
      const value = t(node.getAttribute("data-i18n"));
      if (node.hasAttribute("data-i18n-html")) node.innerHTML = value;
      else node.textContent = value;
    });
    ["placeholder", "title", "aria-label", "alt"].forEach((attr) => {
      scope.querySelectorAll(`[data-i18n-${attr}]`).forEach((node) => {
        node.setAttribute(attr, t(node.getAttribute(`data-i18n-${attr}`)));
      });
    });
    if (scope === document) {
      document.documentElement.lang = lang === "en" ? "en" : "zh-CN";
    }
  }

  function init() {
    lang = readStored() || "zh";
    apply(document);
    return lang;
  }

  function setLang(next) {
    const value = normalize(next);
    if (!value) return lang;
    lang = value;
    writeStored(value);
    apply(document);
    listeners.forEach((fn) => {
      try { fn(value); } catch { /* 单个订阅者出错不影响其他订阅者 */ }
    });
    return lang;
  }

  function toggle() {
    return setLang(lang === "zh" ? "en" : "zh");
  }

  function onChange(fn) {
    if (typeof fn === "function") listeners.push(fn);
  }

  window.MA_I18N = {
    STORAGE_KEY,
    LANGS,
    langs: DICTS,
    misses,
    t,
    apply,
    init,
    setLang,
    toggle,
    onChange,
    get lang() { return lang; },
  };
})();
