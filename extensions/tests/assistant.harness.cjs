'use strict';
/* 用户版（extensions/assistant）端到端 DOM 夹具
 *
 * 覆盖：未登录态（登录卡 + 输入禁用）、已登录态（问候 / 能力卡 / 快捷入口）、
 * 发送消息后渲染回复与动作按钮、动作按钮点击打开正确 URL（只认站内相对路径与
 * https://；javascript: / data: / vbscript: / // 协议相对一律拒绝且不渲染可点按钮）、
 * 站内路径兜底按钮、无站点标签页时自动开个人中心、
 * 账户态读取失败时的错误文案，以及页面同源桥对账户摘要接口失败的如实回传。
 *
 * 本轮新增（REQ-EXT-02 / 05 / 06）：
 *  - 七级失败分级：每级一条文案断言 + 一条入口断言 + 一条「入口真的可点」断言，
 *    另加一条「七级文案互不相同」断言；
 *  - 生成可中断：停止按钮出现、桥层请求被取消、无悬挂「…」气泡、提问保留、
 *    迟到回复被丢弃、停止后仍可继续发问；
 *  - 来源：跟随服务端按「实际引用」给出的 sources——引用了真实价格 / 版本就带可点来源，
 *    引用了账户数据就标注「本人账户摘要」，闲聊与**模型编造的价格**（服务端 sources: []）
 *    一个来源入口都不渲染；未知 kind 与过不了白名单的 href 一律忽略；
 *    响应里没有 sources 键（旧服务端）时关键词回落仍生效；
 *  - 历史清空：二次确认、DELETE 经桥发出、界面清空、刷新后仍为空；
 *  - 桥层取消：真实 content script 用 AbortController 取消进行中的 fetch。
 *
 * 已知边界：侧栏当前不直接调用 `ma:account`（本人账户摘要由服务端注入对话提示），
 * 所以「账户摘要接口失败」在 UI 层的可观测断言落在 `ma:state` 失败文案上，
 * 桥层则用真实的 content script 断言 `ma:account` 失败时如实回传 {ok:false,status}。
 *
 * 故障注入的口径：夹具只能改**桩数据**（lib/harness.cjs 的既定机制），
 * 所以「实现回归」一律以桩数据的形式注入（例如页面桥忽略取消、历史删除不生效）。
 * 断言「扩展发出了什么请求」这类事实（DELETE 的方法、fetch 收到了 signal）
 * 桩数据改不了，只能由产品代码回归触发——这类断言在自检里登记为 expectGreen。
 */

const fs = require('fs');
const path = require('path');
const { spawnSync } = require('child_process');
const lib = require('./lib/harness.cjs');

const ASSISTANT_DIR = path.join(lib.EXT_DIR, 'assistant');
const SIDE = lib.fileUrl(path.join(ASSISTANT_DIR, 'sidepanel.html'));
const OPTS = lib.fileUrl(path.join(ASSISTANT_DIR, 'options.html'));
const CONTENT_SCRIPT = path.join(ASSISTANT_DIR, 'content-scripts', 'content.js');
const MANIFEST = JSON.parse(fs.readFileSync(path.join(ASSISTANT_DIR, 'manifest.json'), 'utf8'));
const DIST_SCRIPT = path.join(lib.TESTS_DIR, 'verify-distribution.cjs');
const DIST_MARK = '@@DIST@@';

const SITE = 'https://marguerite.gxggm.com';
const ISO = '2026-12-13T04:00:00+08:00';
const QUESTION = '桌面端怎么下载？';

/* ---------- 桩数据 ---------- */
const siteTab = () => ({ id: 11, url: `${SITE}/account/`, active: true });
const otherTab = () => ({ id: 12, url: 'https://example.com/', active: true });

const state = () => ({
  identity: { name: '小满', email_verified: true },
  persona: '你是 Marguerite 助手，形象叫 Mallow。',
  capabilities: [
    { key: 'answer', label: '产品答疑', note: '套餐、积分、设备授权与账户规则' },
    { key: 'install', label: '下载安装', note: '桌面端下载、校验与首次登录' },
    { key: 'mcp', label: 'MCP 接入', note: '申请、领 Key、连接与常见错误' },
    { key: 'troubleshoot', label: '常见故障', note: '按症状给可执行的排查步骤' },
  ],
  links: [
    { label: '个人中心', href: '/account/', note: '订单、额度、设备与资料' },
    { label: '下载与安装', href: '/download.html', note: 'Windows 桌面端与校验' },
    { label: '套餐与积分', href: '/pro.html#plans', note: '价格、权益与购买' },
    { label: '技术文档', href: '/docs.html', note: 'API、部署与接入' },
    { label: '官方 MCP', href: '/mcp.html', note: '股票研究与模拟盘' },
  ],
  counts: { messages: 3 },
  now: ISO,
});

const emptyHistory = () => ({ ok: true, data: { messages: [] } });
/* 新服务端形状：每条 chat 响应都带 sources（本轮回答实际引用的注入事实；空数组 = 没引用）。 */
const chatReply = (reply, sources) => ({
  ok: true,
  data: { reply, actions: [], at: ISO, sources: sources === undefined ? [] : sources },
});
/* 旧服务端形状：响应里根本没有 sources 键 → 客户端回落关键词规则（兼容断言用）。 */
const chatReplyLegacy = (reply) => ({ ok: true, data: { reply, actions: [], at: ISO } });

/* 首轮回复带六个动作：两个合法（站内路径 / https）、四个故意违规。
 * 违规项覆盖四条拒绝规则：javascript:、data:、// 协议相对、
 * 以及「带首尾空白的大写 vbscript:」（大小写不敏感 + 去空白后再判）。
 * 回复引用了真实版本号 → 服务端按实际引用给出 download 来源。 */
const UNSAFE_ACTION_LABELS = ['恶意脚本', '数据链接', '协议相对', '带空白的大写脚本'];
const chatWithActions = () => ({
  ok: true,
  data: {
    reply: '可以 — 桌面端在 /download.html 下载。\n- 当前版本 0.2.22\n- 装好后用同一账号登录即可\n下一步：点下面的下载页按钮。',
    actions: [
      { type: 'open_url', href: '/account/', label: '打开个人中心' },
      { type: 'open_url', href: `${SITE}/download.html`, label: '打开下载页' },
      { type: 'open_url', href: 'javascript:alert(1)', label: '恶意脚本' },
      { type: 'open_url', href: 'data:text/html,<script>alert(1)</script>', label: '数据链接' },
      { type: 'open_url', href: '//evil.example.com/x', label: '协议相对' },
      { type: 'open_url', href: '  VBScript:msgbox(1)  ', label: '带空白的大写脚本' },
    ],
    sources: [{ kind: 'download', href: '/download.html', matched: ['0.2.22'] }],
    at: ISO,
  },
});

/* 第二轮回复不带动作，只在正文里出现站内路径：必须由前端兜底出按钮（最多 3 个）。
 * 正文没有引用任何注入值 → 服务端 sources 为空数组（关键词不再猜来源）。 */
const chatFallback = () => ({
  ok: true,
  data: {
    reply: '额度在 /account/ 看，下载在 /download.html，套餐在 /pro.html#plans，MCP 在 /mcp.html，文档在 /docs.html。',
    actions: [],
    sources: [],
    at: ISO,
  },
});

/* 七级失败：顺序有讲究——未登录会禁用输入框，必须放最后一轮。 */
const ERROR_CASES = [
  { key: 'offline', question: '失败-网络不可达', res: { ok: false, status: 0 },
    title: '网络不可达', entry: { kind: 'retry', label: '重试' } },
  { key: 'ratelimit', question: '失败-限流', res: { ok: false, status: 429 },
    title: '限流', entry: { kind: 'retry', label: '重试' } },
  { key: 'model', question: '失败-模型不可用', res: { ok: false, status: 503 },
    title: '模型不可用', entry: { kind: 'retry', label: '重试' } },
  { key: 'server', question: '失败-服务端错误', res: { ok: false, status: 500 },
    title: '服务端错误', entry: { kind: 'retry', label: '重试' } },
  { key: 'forbidden', question: '失败-无权限', res: { ok: false, status: 403 },
    title: '无权限', entry: { kind: 'open', label: '打开个人中心', url: `${SITE}/account/` } },
  { key: 'bridge', question: '失败-页面桥不可用', res: { ok: false, status: 500 }, down: true,
    title: '页面桥不可用', entry: { kind: 'open', label: '打开站点页', url: `${SITE}/` } },
  { key: 'unauthenticated', question: '失败-未登录', res: { ok: false, status: 401 },
    title: '未登录', entry: { kind: 'login', label: '去登录', url: `${SITE}/account/?mode=login` } },
];

const STOP_Q1 = '停止测试问题';
const STOP_Q2 = '停止后的新问题';
const STOP_REPLY = '这是被停止的那轮回复';
const AFTER_STOP_REPLY = '停止后的新回复';

const Q_FACT = '专业版多少钱？桌面端什么版本？';
const FACT_REPLY = '专业版 ¥199/月；桌面端当前版本 0.2.22，校验值见下载页。';
const FACT_SOURCES = [
  { kind: 'pricing', href: '/pro.html#plans', matched: ['199'] },
  { kind: 'download', href: '/download.html', matched: ['0.2.22'] },
];
const Q_ACCOUNT = '我的额度还剩多少？';
const ACCOUNT_REPLY = '你当期额度还剩 1200 积分，设备授权 2026-12-31 到期。';
const ACCOUNT_SOURCES = [{ kind: 'account', href: '/account/', matched: ['1200'] }];
const Q_PLAIN = '你好呀';
const PLAIN_REPLY = '你好，我在。';
/* 模型编造的价格：回复里出现「价格」字样与一个事实块里没有的价格，
   但服务端判定这轮没有引用任何注入事实 → sources: []。
   客户端必须一个来源入口都不渲染（这正是本次要修的不诚实）。 */
const Q_FABRICATED = '专业版现在多少钱？';
const FABRICATED_REPLY = '专业版现在是 88 元/月，价格很划算。';
/* 未知 kind 与过不了白名单的 href：一律忽略，只渲染认识的 mcp 入口。 */
const Q_UNKNOWN = 'MCP 怎么接？';
const UNKNOWN_REPLY = 'MCP 接入步骤见接入页。';
const UNKNOWN_SOURCES = [
  { kind: 'weather', href: '/weather.html', matched: [] },
  { kind: 'pricing', href: 'javascript:alert(1)', matched: [] },
  { kind: 'mcp', href: '/mcp.html#start', matched: ['CONNECT'] },
];
/* 旧服务端：响应里根本没有 sources 键 → 关键词回落仍生效（兼容断言）。 */
const Q_LEGACY = '桌面端怎么下载？';
const LEGACY_REPLY = '在下载页下载安装包，版本与校验值都在下载页。';

const CLEAR_SEED = [
  { role: 'user', body: '历史问题', at: ISO },
  { role: 'assistant', body: '历史回答', at: ISO },
];

/* 每个场景的桩对象留一份引用：open() 需要在页面里装「页面级假服务端」，
   而故障注入是在 build() 之后、open() 之前改同一份桩对象的。 */
const stubRefs = {};

function buildStub(key) {
  const stub = {
    manifestVersion: MANIFEST.version,
    session: {},
    local: {},
    tabs: [siteTab()],
    bridge: {},
    routes: [],
  };
  if (key === 'logged-out') {
    stub.bridge = { 'ma:state': { ok: false, status: 401 }, 'ma:history': { ok: false, status: 401 } };
  } else if (key === 'logged-in') {
    stub.bridge = {
      'ma:state': { ok: true, data: state() },
      'ma:history': emptyHistory(),
      'ma:chat': chatWithActions(),
    };
  } else if (key === 'fallback') {
    stub.bridge = {
      'ma:state': { ok: true, data: state() },
      'ma:history': emptyHistory(),
      'ma:chat': chatFallback(),
    };
  } else if (key === 'no-site-tab') {
    stub.tabs = [otherTab()];
  } else if (key === 'account-failure') {
    stub.bridge = { 'ma:state': { ok: false, status: 500 }, 'ma:history': { ok: false, status: 500 } };
  } else if (key === 'bridge') {
    stub.tabs = [];
    stub.routes = [{ suffix: '/api/superbrain/user/account', status: 500, body: { detail: 'boom' } }];
  } else if (key === 'options') {
    stub.tabs = [];
  } else if (key === 'errors') {
    stub.bridge = {
      'ma:state': { ok: true, data: state() },
      'ma:history': emptyHistory(),
      'ma:chat': { ok: false, status: 500 },
    };
    stub.chatByMessage = {};
    ERROR_CASES.forEach((c) => { stub.chatByMessage[c.question] = c.res; });
    stub.downMessages = ERROR_CASES.filter((c) => c.down).map((c) => c.question);
    stub.holdMessages = [];
    stub.abortIgnored = false;
  } else if (key === 'stop') {
    stub.bridge = {
      'ma:state': { ok: true, data: state() },
      'ma:history': emptyHistory(),
      'ma:chat': chatReply(STOP_REPLY),
    };
    stub.chatByMessage = { [STOP_Q2]: chatReply(AFTER_STOP_REPLY) };
    stub.downMessages = [];
    stub.holdMessages = [STOP_Q1];
    stub.abortIgnored = false;
    stub.chatInstant = false;
  } else if (key === 'sources') {
    stub.bridge = {
      'ma:state': { ok: true, data: state() },
      'ma:history': emptyHistory(),
      'ma:chat': chatReply('兜底回复', []),
    };
    stub.chatByMessage = {
      [Q_FACT]: chatReply(FACT_REPLY, FACT_SOURCES),
      [Q_ACCOUNT]: chatReply(ACCOUNT_REPLY, ACCOUNT_SOURCES),
      [Q_PLAIN]: chatReply(PLAIN_REPLY, []),
      [Q_FABRICATED]: chatReply(FABRICATED_REPLY, []),
      [Q_UNKNOWN]: chatReply(UNKNOWN_REPLY, UNKNOWN_SOURCES),
      [Q_LEGACY]: chatReplyLegacy(LEGACY_REPLY),
    };
    stub.downMessages = [];
    stub.holdMessages = [];
    stub.abortIgnored = false;
  } else if (key === 'clear-history') {
    stub.bridge = {
      'ma:state': { ok: true, data: state() },
      'ma:history': { ok: true, data: { messages: CLEAR_SEED } },
      'ma:chat': chatReply('清空后的新回复'),
    };
    stub.ignoreDelete = false;
  } else if (key === 'bridge-chat') {
    stub.tabs = [];
    stub.noSignal = false;
    stub.clearStatus = 200;
  }
  stubRefs[key] = stub;
  return stub;
}

/* ---------- 页面级假服务端（必须自包含：会被序列化后注入页面） ---------- */

/* 对话闸门：按提问文本给不同响应；可让某句「生成中」（挂起）、
   让某句模拟页面桥没响应（lastError）、让页面桥忽略取消。 */
function installGate(opts) {
  const o = opts || {};
  const byMessage = o.byMessage || {};
  const downMessages = Array.isArray(o.downMessages) ? o.downMessages : [];
  const holdMessages = Array.isArray(o.holdMessages) ? o.holdMessages : [];
  const orig = window.chrome.tabs.sendMessage;
  const held = {};
  window.__held = held;
  window.__releaseChat = (id) => {
    const item = held[String(id)];
    if (!item) return false;
    delete held[String(id)];
    item.deliver(item.res);
    return true;
  };
  window.chrome.tabs.sendMessage = (tabId, message, cb) => {
    const msg = JSON.parse(JSON.stringify(message || {}));
    if (msg.type === 'ma:abort') {
      const key = String(msg.requestId || '');
      const item = held[key];
      orig(tabId, message, cb);
      if (item && !o.abortIgnored) {
        delete held[key];
        item.deliver({ ok: false, status: 0, aborted: true });
      }
      return Promise.resolve({ ok: true });
    }
    if (msg.type !== 'ma:chat') return orig(tabId, message, cb);
    if (downMessages.indexOf(msg.message) !== -1) {
      window.__bridgeCalls.push(msg);
      window.chrome.runtime.lastError = { message: 'Could not establish connection.' };
      try { if (typeof cb === 'function') cb(undefined); } finally { window.chrome.runtime.lastError = null; }
      return Promise.resolve(undefined);
    }
    let captured = null;
    orig(tabId, message, (res) => { captured = res; });
    const res = Object.prototype.hasOwnProperty.call(byMessage, msg.message) ? byMessage[msg.message] : captured;
    if (holdMessages.indexOf(msg.message) === -1) {
      if (typeof cb === 'function') cb(res);
      return Promise.resolve(res);
    }
    held[String(msg.requestId || '')] = {
      res,
      deliver: (value) => { if (typeof cb === 'function') cb(value); },
    };
    return Promise.resolve(res);
  };
}

/* 历史假服务端：ma:history 读当前消息，ma:clear-history 真删；
   ignoreDelete 模拟「删除没生效」（服务端仍返回旧记录）。 */
function installHistoryServer(opts) {
  const o = opts || {};
  window.__serverMessages = Array.isArray(o.messages) ? o.messages.slice() : [];
  const orig = window.chrome.tabs.sendMessage;
  window.chrome.tabs.sendMessage = (tabId, message, cb) => {
    const msg = JSON.parse(JSON.stringify(message || {}));
    if (msg.type === 'ma:history') {
      window.__bridgeCalls.push(msg);
      const res = { ok: true, data: { messages: window.__serverMessages.slice() } };
      if (typeof cb === 'function') cb(res);
      return Promise.resolve(res);
    }
    if (msg.type === 'ma:clear-history') {
      window.__bridgeCalls.push(msg);
      const deleted = o.ignoreDelete ? 0 : window.__serverMessages.length;
      if (!o.ignoreDelete) window.__serverMessages = [];
      const res = { ok: true, data: { deleted, at: '2026-12-13T04:00:00+08:00' } };
      if (typeof cb === 'function') cb(res);
      return Promise.resolve(res);
    }
    return orig(tabId, message, cb);
  };
}

/* 桥层 fetch 桩：对话请求一直挂着，直到 signal 被 abort；
   noSignal 模拟「桥层没把取消信号交给 fetch」，clearStatus 模拟服务端拒绝清空。 */
function installSignalFetch(opts) {
  const o = opts || {};
  window.__fetchLog = [];
  const abortError = () => {
    try { return new DOMException('The operation was aborted.', 'AbortError'); } catch (err) {
      const e = new Error('aborted');
      e.name = 'AbortError';
      return e;
    }
  };
  window.fetch = (url, init) => {
    const options = init || {};
    const rawSignal = options.signal || null;
    const signal = o.noSignal ? null : rawSignal;
    const entry = {
      url: String(url),
      method: String(options.method || 'GET').toUpperCase(),
      hasSignal: Boolean(signal),
      aborted: false,
    };
    if (signal) signal.addEventListener('abort', () => { entry.aborted = true; });
    window.__fetchLog.push(entry);
    if (!String(url).endsWith(String(o.pendingSuffix || ''))) {
      const status = typeof o.clearStatus === 'number' ? o.clearStatus : 200;
      return Promise.resolve({
        ok: status >= 200 && status < 300,
        status,
        json: async () => ({ deleted: 2, at: '2026-12-13T04:00:00+08:00' }),
      });
    }
    return new Promise((_resolve, reject) => {
      if (!signal) return; // 没给 signal 就永远挂着：桥层没法取消
      if (signal.aborted) { reject(abortError()); return; }
      signal.addEventListener('abort', () => reject(abortError()));
    });
  };
}

const opened = (page) => page.evaluate(() => window.__opened.slice());

/* 点击后只看**新增**的打开记录：只看「最后一个」会被之前点击留下的同 URL 骗过去
 * （自证会红时实测踩到过一次：动作 href 被换成 javascript: 后一个标签页都没开，
 * 断言却因为上一条链接点击刚好打开过同一个 URL 而空转通过）。 */
async function clickAndCapture(page, selector, index) {
  const before = (await opened(page)).length;
  await page.locator(selector).nth(index || 0).click();
  await page.waitForTimeout(150);
  const list = await opened(page);
  return { before, after: list.length, added: list.slice(before), all: list };
}

/* 按按钮文字点（不靠下标）：某个动作被拒后按钮会变少，下标会点错人。 */
async function clickActionByText(page, text) {
  const before = (await opened(page)).length;
  await page.locator('.acts .act', { hasText: text }).first().click({ timeout: 3000 });
  await page.waitForTimeout(150);
  const list = await opened(page);
  return { before, after: list.length, added: list.slice(before), all: list };
}

async function send(page, text) {
  await page.fill('#chatInput', text);
  await page.click('#composer .send');
  await page.waitForTimeout(400);
}

async function lastSources(page) {
  return page.$$eval('#thread .srcs', (boxes) => {
    if (!boxes.length) return [];
    const box = boxes[boxes.length - 1];
    return Array.from(box.querySelectorAll('.src')).map((b) => ({
      text: b.textContent,
      key: b.dataset.src || '',
    }));
  });
}

/* ---------- 场景 ---------- */
async function runLoggedOut(page, t) {
  await page.waitForTimeout(600);
  await t.expect('loggedOutStateLine', async () => (await page.textContent('#stateText')).includes('未登录'));
  await t.expect('loggedOutLoginCardShown', () =>
    page.$eval('#loginCard', (el) => el.hidden === false));
  await t.expect('loggedOutLoginCardVisible', async () => {
    await page.click('.tab[data-view="links"]');
    await page.waitForTimeout(150);
    return page.isVisible('#loginCard');
  });
  await t.expect('loggedOutInputDisabled', () => page.$eval('#chatInput', (el) => el.disabled === true));
  await t.expect('loggedOutPlaceholder', () =>
    page.$eval('#chatInput', (el) => el.placeholder === '登录后即可对话'));
  await t.expect('loggedOutFootNote', async () =>
    (await page.textContent('#footNote')).includes('只读你自己的账户信息'));
  await t.expect('loggedOutHero', async () => (await page.textContent('#thread')).includes('你好。'));
  await t.expect('loggedOutNoChatCall', async () => {
    await page.evaluate(() => {
      const form = document.getElementById('composer');
      if (form && typeof form.requestSubmit === 'function') form.requestSubmit();
    });
    await page.waitForTimeout(150);
    return page.evaluate(() => !window.__bridgeCalls.some((m) => m.type === 'ma:chat'));
  });

  // 未登录态的正文色对：状态行、错误文案、登录卡正文与主按钮。
  const rows = await readContrast(page, ['.state.is-bad', '.msg.sys', '.login-card p', '.btn.primary', '.foot']);
  logContrast('assistant/logged-out', rows);
  await t.record('contrastLoggedOutAtLeastAA',
    rows.length === 5 && rows.every((r) => r.ratio >= CONTRAST_MIN),
    `rows=${rows.length}/5 不达标=${JSON.stringify(rows.filter((r) => r.ratio < CONTRAST_MIN))}`);
}

async function runLoggedIn(page, t) {
  await page.waitForTimeout(600);
  await t.expect('loggedInStateLine', async () => (await page.textContent('#stateText')).includes('已连接'));
  await t.expect('loggedInOrbOk', () => page.$eval('#orb', (el) => el.dataset.state === 'ok'));
  await t.expect('loggedInGreeting', async () => {
    const text = await page.textContent('#thread');
    return text.includes('你好，小满。') && text.includes('Marguerite 助手');
  });

  await page.click('.tab[data-view="links"]');
  await page.waitForTimeout(200);
  await t.expect('loggedInCaps', async () => {
    const caps = await page.$$eval('#caps .cap', (els) => els.map((e) => e.textContent));
    return caps.length === 4 && caps.join('|').includes('产品答疑');
  });
  await t.expect('loggedInLinks', async () =>
    (await page.$$eval('#links .link', (els) => els.length)) === 5);
  await t.expect('loggedInLinkOpensSitePath', async () => {
    const hit = await clickAndCapture(page, '#links .link', 0);
    return hit.added.length === 1 && hit.added[0] === `${SITE}/account/`;
  });
  await t.expect('loggedInLoginCardHidden', () =>
    page.$eval('#loginCard', (el) => el.hidden === true));
  await t.expect('loggedInInputEnabled', () => page.$eval('#chatInput', (el) => el.disabled === false));
  await t.expect('loggedInFootNote', async () =>
    (await page.textContent('#footNote')).includes('已对话 3 条'));

  await page.click('.tab[data-view="chat"]');
  await page.waitForTimeout(150);

  await send(page, QUESTION);
  await t.expect('chatUserBubble', async () => {
    const mine = await page.$$eval('#thread .msg.me', (els) => els.map((e) => e.textContent));
    return mine.length === 1 && mine[0] === QUESTION;
  });
  await t.expect('chatReplyBubble', async () => {
    const ai = await page.$$eval('#thread .msg.ai', (els) => els.map((e) => e.textContent));
    return ai.length === 1 && ai[0].includes('装好后用同一账号登录');
  });
  await t.expect('chatPendingRemoved', () =>
    page.$$eval('#thread .msg.ai', (els) => els.every((e) => e.textContent.trim() !== '…')));
  /* 回复结构化渲染：首行「结论短语 —」加粗、连续「- 」行合成列表、「下一步：」独立动作行。 */
  const richInfo = await page.evaluate(() => {
    const ai = Array.from(document.querySelectorAll('#thread .msg.ai'));
    const last = ai[ai.length - 1];
    if (!last) return { cls: "", b: null, lis: -1, next: false };
    const b = last.querySelector('b');
    return {
      cls: String(last.className),
      b: b ? b.textContent : null,
      lis: last.querySelectorAll('ul li').length,
      next: Boolean(last.querySelector('.next')),
    };
  });
  await t.expectEq('chatRichStructure',
    [richInfo.cls, richInfo.b, richInfo.lis, richInfo.next],
    ['msg ai rich', '可以', 2, true]);
  await t.expect('chatBridgeCalled', () => page.evaluate(() =>
    window.__bridgeCalls.some((m) => m.type === 'ma:chat' && m.message === '桌面端怎么下载？')));
  await t.expectEq('chatActionButtons',
    await page.$$eval('.acts .act', (els) => els.map((e) => e.textContent)),
    ['打开个人中心', '打开下载页']);
  await t.expectEq('chatActionUnsafeIgnored',
    await page.$$eval('.acts .act-ignored', (els) => els.map((e) => e.getAttribute('data-act-label'))),
    UNSAFE_ACTION_LABELS);

  await t.expect('actionButtonOpensSitePath', async () => {
    const hit = await clickActionByText(page, '打开个人中心');
    return hit.added.length === 1 && hit.added[0] === `${SITE}/account/`;
  });
  await t.expect('actionButtonOpensHttps', async () => {
    const hit = await clickActionByText(page, '打开下载页');
    return hit.added.length === 1 && hit.added[0] === `${SITE}/download.html`;
  });

  /* 被拒绝的链接：不渲染任何可点控件、留一条如实说明（走词条表）、
   * 全程没有站外 URL 被打开。 */
  const rejected = async (label) => {
    const info = await page.evaluate(({ label: l, site }) => {
      const buttons = Array.from(document.querySelectorAll('.acts .act')).map((b) => b.textContent);
      const notes = Array.from(document.querySelectorAll('.acts .act-ignored')).map((n) => ({
        label: n.getAttribute('data-act-label') || '',
        text: n.textContent,
        tag: n.tagName,
        clickable: n.tagName === 'BUTTON' || n.tagName === 'A' || n.hasAttribute('data-act-href'),
      }));
      const note = notes.find((n) => n.label === l) || null;
      const offsite = (window.__opened || []).filter((u) => {
        try { return new URL(u).origin !== site; } catch (err) { return true; }
      });
      return { hasButton: buttons.includes(l), note, offsite };
    }, { label, site: SITE });
    const expectedText = await page.evaluate(() => window.MA_I18N.t('act.unsafeIgnored'));
    return !info.hasButton
      && Boolean(info.note)
      && info.note.clickable === false
      && info.note.text === expectedText
      && info.offsite.length === 0;
  };
  await t.expect('actionRejectsJavascript', () => rejected('恶意脚本'));
  await t.expect('actionRejectsData', () => rejected('数据链接'));
  await t.expect('actionRejectsProtocolRelative', () => rejected('协议相对'));
  await t.expect('actionRejectsVbscriptAndTrim', () => rejected('带空白的大写脚本'));
}

async function runFallback(page, t) {
  await page.waitForTimeout(600);
  await send(page, '额度在哪看？');
  await t.expectEq('fallbackActionButtons',
    await page.$$eval('.acts .act', (els) => els.map((e) => e.textContent)),
    ['打开个人中心', '打开下载页', '查看套餐与积分']);
  await t.expect('fallbackActionOpensSitePath', async () => {
    const hit = await clickAndCapture(page, '.acts .act', 0);
    return hit.added.length === 1 && hit.added[0] === `${SITE}/account/`;
  });
}

async function runNoSiteTab(page, t) {
  await page.waitForTimeout(600);
  await t.expect('noSiteTabOpensAccount', async () => (await opened(page)).includes(`${SITE}/account/`));
  await t.expect('noSiteTabStateLine', async () => (await page.textContent('#stateText')).includes('未接入'));
  await t.expect('noSiteTabFootNote', async () =>
    (await page.textContent('#footNote')).includes('已为你打开个人中心'));
  await t.expect('noSiteTabLoginCardShown', () =>
    page.$eval('#loginCard', (el) => el.hidden === false));
}

async function runAccountFailure(page, t) {
  await page.waitForTimeout(600);
  await t.expect('accountFailureStateLine', async () => {
    const line = await page.textContent('#stateText');
    return line.includes('未接入') && !line.includes('已连接');
  });
  await t.expect('accountFailureFootNote', async () =>
    (await page.textContent('#footNote')).includes('站点接口暂不可用'));
  await t.expect('accountFailureLoginCardShown', () =>
    page.$eval('#loginCard', (el) => el.hidden === false));
  await t.expect('accountFailureInputDisabled', () =>
    page.$eval('#chatInput', (el) => el.disabled === true));
  await t.expect('accountFailureNoAccountCall', () =>
    page.evaluate(() => !window.__bridgeCalls.some((m) => m.type === 'ma:account')));
}

/* 桥层：加载真实 content script，断言账户摘要接口失败时如实回传，不吞错。 */
async function runBridge(page, t) {
  await page.addScriptTag({ path: CONTENT_SCRIPT });
  const res = await page.evaluate(async () => {
    const listener = window.__messageListeners[0];
    if (typeof listener !== 'function') return { __error: '页面桥没有注册监听器' };
    return await new Promise((resolve) => {
      listener({ type: 'ma:account' }, null, (payload) => resolve(payload));
    });
  });
  await t.expect('bridgeAccountEndpointCalled', () =>
    page.evaluate(() => window.__fetches.includes('/api/superbrain/user/account')));
  t.record('bridgeAccountFailureIsFaithful',
    Boolean(res) && res.ok === false && res.status === 500 && Object.keys(res).length === 2,
    `实际=${JSON.stringify(res)}`);
}

/* 桥层取消与清空：真实 content script + 会认 signal 的 fetch 桩。 */
async function runBridgeChat(page, t) {
  const stub = stubRefs['bridge-chat'] || {};
  await page.addScriptTag({ path: CONTENT_SCRIPT });
  await page.evaluate(installSignalFetch, {
    pendingSuffix: '/api/superbrain/user/chat',
    noSignal: Boolean(stub.noSignal),
    clearStatus: stub.clearStatus,
  });
  const chatPromise = page.evaluate(async () => {
    const listener = window.__messageListeners[0];
    if (typeof listener !== 'function') return { __error: '页面桥没有注册监听器' };
    return await new Promise((resolve) => {
      listener({ type: 'ma:chat', message: '桥层取消测试', requestId: 'r1' }, null, resolve);
    });
  });
  await page.waitForTimeout(150);
  await page.evaluate(async () => {
    const listener = window.__messageListeners[0];
    await new Promise((resolve) => listener({ type: 'ma:abort', requestId: 'r1' }, null, resolve));
  });
  const res = await Promise.race([
    chatPromise,
    new Promise((resolve) => setTimeout(() => resolve({ __timeout: true }), 1500)),
  ]);
  t.record('bridgeChatAbortIsFaithful',
    Boolean(res) && res.ok === false && res.status === 0 && res.aborted === true,
    `实际=${JSON.stringify(res)}`);
  await t.expect('bridgeChatFetchGotAbort', () => page.evaluate(() =>
    window.__fetchLog.some((e) => e.url.endsWith('/api/superbrain/user/chat')
      && e.method === 'POST' && e.aborted === true)));

  const clearRes = await page.evaluate(async () => {
    const listener = window.__messageListeners[0];
    return await new Promise((resolve) => listener({ type: 'ma:clear-history' }, null, resolve));
  });
  await t.expect('bridgeClearHistoryUsesDelete', () => page.evaluate(() =>
    window.__fetchLog.some((e) => e.url.endsWith('/api/superbrain/user/history') && e.method === 'DELETE')));
  t.record('bridgeClearHistoryReturnsOk',
    Boolean(clearRes) && clearRes.ok === true && Boolean(clearRes.data) && clearRes.data.deleted === 2,
    `实际=${JSON.stringify(clearRes)}`);
}

async function runOptions(page, t) {
  await page.waitForTimeout(400);
  await t.expect('optionsVersionLine', async () =>
    (await page.textContent('#verLine')).includes(`扩展 ${MANIFEST.version}`));
  await t.expect('optionsOpenAccount', async () => {
    const hit = await clickAndCapture(page, '#openAccount', 0);
    return hit.added.length === 1 && hit.added[0] === `${SITE}/account/`;
  });
  await t.expect('optionsOpenDownload', async () => {
    const hit = await clickAndCapture(page, '#openDownload', 0);
    return hit.added.length === 1 && hit.added[0] === `${SITE}/download.html`;
  });
  await t.expect('optionsOpenDocs', async () => {
    const hit = await clickAndCapture(page, '#openDocs', 0);
    return hit.added.length === 1 && hit.added[0] === `${SITE}/docs.html`;
  });
  // 设置页只做说明与入口，不读写任何账号数据。
  await t.expect('optionsNoStorageWrite', () => page.evaluate(() =>
    Object.keys(window.__store.local).length === 0 && Object.keys(window.__store.session).length === 0));
}

/* 七级失败：每级一条文案、一条入口、一条「入口真的可点」断言，最后加一条互不相同。 */
async function runErrors(page, t) {
  await page.waitForTimeout(500);
  const texts = [];
  for (const c of ERROR_CASES) {
    await page.fill('#chatInput', c.question);
    await page.click('#composer .send');
    await page.waitForTimeout(250);
    const info = await page.evaluate(() => {
      const sys = document.querySelectorAll('#thread .msg.sys');
      const node = sys[sys.length - 1];
      const boxes = document.querySelectorAll('#thread .fixes');
      const box = boxes[boxes.length - 1];
      return {
        level: node ? node.dataset.level || '' : '',
        text: node ? node.textContent : '',
        entry: box ? Array.from(box.querySelectorAll('.fix')).map((b) => ({
          text: b.textContent,
          kind: b.dataset.kind || '',
        })) : [],
      };
    });
    texts.push(info.text);
    await t.expect(`err_${c.key}_text`, async () => info.level === c.key && info.text.includes(c.title));
    await t.expect(`err_${c.key}_entry`, async () => info.entry.length === 1
      && info.entry[0].text === c.entry.label && info.entry[0].kind === c.entry.kind);

    const fixCount = await page.locator('#thread .fixes .fix').count();
    if (c.entry.url) {
      const before = (await opened(page)).length;
      if (fixCount > 0) await page.locator('#thread .fixes .fix').last().click();
      await page.waitForTimeout(150);
      const added = (await opened(page)).slice(before);
      await t.expect(`err_${c.key}_works`, async () => added.length === 1 && added[0] === c.entry.url);
    } else {
      const before = await page.evaluate((q) =>
        window.__bridgeCalls.filter((m) => m.type === 'ma:chat' && m.message === q).length, c.question);
      if (fixCount > 0) await page.locator('#thread .fixes .fix').last().click();
      await page.waitForTimeout(250);
      const after = await page.evaluate((q) =>
        window.__bridgeCalls.filter((m) => m.type === 'ma:chat' && m.message === q).length, c.question);
      await t.expect(`err_${c.key}_works`, async () => after === before + 1);
    }
  }
  await t.expect('errLevelsDistinct', async () =>
    texts.length === ERROR_CASES.length && new Set(texts).size === ERROR_CASES.length);
}

/* 生成可中断：停止按钮、取消请求、无悬挂气泡、保留已渲染内容、迟到回复被丢弃。 */
async function runStop(page, t) {
  await page.waitForTimeout(500);
  await page.fill('#chatInput', STOP_Q1);
  await page.click('#composer .send');
  await page.waitForTimeout(200);
  await t.expect('stopButtonShown', () => page.isVisible('#stopBtn'));
  const requestId = await page.evaluate(() => {
    const calls = window.__bridgeCalls.filter((m) => m.type === 'ma:chat');
    const last = calls[calls.length - 1];
    return last ? String(last.requestId || '') : '';
  });
  if (await page.isVisible('#stopBtn')) await page.click('#stopBtn');
  await page.waitForTimeout(200);
  await t.expect('stopSendsAbort', () => page.evaluate((id) =>
    window.__bridgeCalls.some((m) => m.type === 'ma:abort' && String(m.requestId || '') === id), requestId));
  await t.expect('stopCancelsBridgeRequest', () =>
    page.evaluate(() => Object.keys(window.__held).length === 0));
  await t.expect('stopNoPendingBubble', () =>
    page.$$eval('#thread .msg.ai', (els) => els.every((e) => e.textContent.trim() !== '…')));
  await t.expect('stopKeepsUserBubble', async () => {
    const mine = await page.$$eval('#thread .msg.me', (els) => els.map((e) => e.textContent));
    return mine.length === 1 && mine[0] === STOP_Q1;
  });
  await t.expect('stopNoteShown', async () => (await page.textContent('#thread')).includes('已停止生成'));
  await t.expect('stopBackToInput', async () =>
    (await page.$eval('#chatInput', (el) => el.disabled === false)) &&
    (await page.$eval('#sendBtn', (el) => el.disabled === false)) &&
    (await page.$eval('#stopBtn', (el) => el.hidden === true)));

  const aiBefore = await page.$$eval('#thread .msg.ai', (els) => els.length);
  const boxesBefore = await page.$$eval('#thread .srcs, #thread .acts', (els) => els.length);
  await page.evaluate((id) => window.__releaseChat(id), requestId);
  await page.waitForTimeout(250);
  const aiAfter = await page.$$eval('#thread .msg.ai', (els) => els.length);
  const boxesAfter = await page.$$eval('#thread .srcs, #thread .acts', (els) => els.length);
  await t.expect('stopIgnoresLateReply', async () => aiAfter === aiBefore && boxesAfter === boxesBefore);

  await page.fill('#chatInput', STOP_Q2);
  await page.click('#composer .send');
  await page.waitForTimeout(300);
  await t.expect('stopCanSendAgain', async () => {
    const ai = await page.$$eval('#thread .msg.ai', (els) => els.map((e) => e.textContent));
    return ai.some((text) => text.includes(AFTER_STOP_REPLY));
  });
}

/* 来源：跟随服务端按「实际引用」给出的 sources；服务端给空数组就一个都不渲染。 */
async function runSources(page, t) {
  await page.waitForTimeout(500);
  await page.fill('#chatInput', Q_FACT);
  await page.click('#composer .send');
  await page.waitForTimeout(300);
  const fact = await lastSources(page);
  await t.expect('sourcesFactChips', async () => {
    const labels = fact.map((s) => s.text);
    return labels.includes('官网定价配置') && labels.includes('下载页版本与校验')
      && !labels.includes('本人账户摘要');
  });
  await t.expect('sourcesFactOpensPricing', async () => {
    const index = fact.findIndex((s) => s.key === 'pricing');
    if (index < 0) return false;
    const before = (await opened(page)).length;
    await page.locator('#thread .srcs').last().locator('.src').nth(index).click();
    await page.waitForTimeout(150);
    const added = (await opened(page)).slice(before);
    return added.length === 1 && added[0] === `${SITE}/pro.html#plans`;
  });

  await page.fill('#chatInput', Q_ACCOUNT);
  await page.click('#composer .send');
  await page.waitForTimeout(300);
  const account = await lastSources(page);
  await t.expect('sourcesAccountBadge', async () => account.length === 1
    && account[0].key === 'account' && account[0].text === '本人账户摘要');
  await t.expect('sourcesAccountOpensAccount', async () => {
    if (account.length !== 1) return false;
    const before = (await opened(page)).length;
    await page.locator('#thread .srcs').last().locator('.src').nth(0).click();
    await page.waitForTimeout(150);
    const added = (await opened(page)).slice(before);
    return added.length === 1 && added[0] === `${SITE}/account/`;
  });

  const boxesBefore = await page.$$eval('#thread .srcs', (els) => els.length);
  await page.fill('#chatInput', Q_PLAIN);
  await page.click('#composer .send');
  await page.waitForTimeout(300);
  const boxesAfter = await page.$$eval('#thread .srcs', (els) => els.length);
  await t.expect('sourcesAbsentForChitchat', async () => boxesAfter === boxesBefore);

  /* 关键断言：服务端 sources: [] 但回复里出现「价格」（模型编造）→ 一个来源入口都不许渲染。
     同时核对这一轮真的渲染出来了，否则「没渲染来源」可能只是这一轮根本没发出去。 */
  const srcButtonsBefore = await page.$$eval('#thread .src', (els) => els.length);
  await page.fill('#chatInput', Q_FABRICATED);
  await page.click('#composer .send');
  await page.waitForTimeout(300);
  const fabricated = await page.evaluate(() => {
    const ai = Array.from(document.querySelectorAll('#thread .msg.ai'));
    const last = ai[ai.length - 1];
    const boxes = document.querySelectorAll('#thread .srcs');
    return {
      reply: last ? last.textContent : '',
      after: last && last.nextElementSibling ? last.nextElementSibling.className : '',
      boxes: boxes.length,
      srcButtons: document.querySelectorAll('#thread .src').length,
    };
  });
  await t.expect('sourcesEmptyOverridesKeywords', async () =>
    fabricated.reply.includes('88 元')
    && fabricated.after !== 'srcs'
    && fabricated.boxes === boxesAfter
    && fabricated.srcButtons === srcButtonsBefore,
    JSON.stringify(fabricated));

  /* 未知 kind 一律忽略；服务端来的 href 同样要过 safeActionUrl() 白名单（javascript: 不渲染）。 */
  await page.fill('#chatInput', Q_UNKNOWN);
  await page.click('#composer .send');
  await page.waitForTimeout(300);
  const unknown = await lastSources(page);
  await t.expect('sourcesUnknownKindIgnored', async () => unknown.length === 1
    && unknown[0].key === 'mcp' && unknown[0].text === 'MCP 接入页', JSON.stringify(unknown));
  await t.expect('sourcesUnsafeHrefIgnored', async () => {
    if (unknown.length !== 1) return false;
    const before = (await opened(page)).length;
    await page.locator('#thread .srcs').last().locator('.src').nth(0).click();
    await page.waitForTimeout(150);
    const all = await opened(page);
    const added = all.slice(before);
    const offsite = all.filter((u) => {
      try { return new URL(u).origin !== SITE; } catch (err) { return true; }
    });
    return added.length === 1 && added[0] === `${SITE}/mcp.html#start` && offsite.length === 0;
  });

  /* 兼容：响应里没有 sources 键（线上旧服务端）→ 关键词回落仍生效。 */
  await page.fill('#chatInput', Q_LEGACY);
  await page.click('#composer .send');
  await page.waitForTimeout(300);
  const legacy = await lastSources(page);
  await t.expect('sourcesFallbackWithoutServerField', async () =>
    legacy.some((s) => s.key === 'download' && s.text === '下载页版本与校验'),
    JSON.stringify(legacy));
}

/* 历史清空：二次确认 → DELETE 经桥发出 → 界面清空 → 刷新后仍为空。 */
async function runClearHistory(page, t) {
  await page.waitForTimeout(500);
  await t.expect('clearSeedRendered', async () => {
    const msgs = await page.$$eval('#thread .msg', (els) => els.map((e) => e.textContent));
    return msgs.length === 2 && msgs[0] === '历史问题' && msgs[1] === '历史回答';
  });
  const noDeleteYet = () => page.evaluate(() =>
    !window.__bridgeCalls.some((m) => m.type === 'ma:clear-history'));

  await page.click('#clearHistoryBtn');
  await page.waitForTimeout(150);
  await t.expect('clearConfirmRequiresSecondClick', async () =>
    (await page.isVisible('#clearConfirm')) && (await noDeleteYet()));

  await page.click('#clearConfirmNo');
  await page.waitForTimeout(150);
  await t.expect('clearCancelKeepsHistory', async () =>
    (await page.$eval('#clearConfirm', (el) => el.hidden === true)) &&
    (await page.$$eval('#thread .msg', (els) => els.length)) === 2 &&
    (await noDeleteYet()));

  await page.click('#clearHistoryBtn');
  await page.waitForTimeout(120);
  await page.click('#clearConfirmYes');
  await page.waitForTimeout(350);
  await t.expect('clearIssuesDelete', () => page.evaluate(() =>
    window.__bridgeCalls.some((m) => m.type === 'ma:clear-history')));
  await t.expect('clearHistoryUiEmpty', async () =>
    (await page.$$eval('#thread .msg', (els) => els.length)) === 0);
  await t.expect('clearNoResidualWarning', async () =>
    !(await page.textContent('#thread')).includes('这次清空没有生效'));

  // 刷新后服务端状态由页面里那台假服务端说了算：把当前剩余消息原样带过去。
  const serverMessages = await page.evaluate(() => window.__serverMessages.slice());
  const stub = stubRefs['clear-history'] || {};
  await page.addInitScript(installHistoryServer, {
    messages: serverMessages,
    ignoreDelete: Boolean(stub.ignoreDelete),
  });
  await page.reload({ waitUntil: 'load' });
  await page.waitForTimeout(500);
  await t.expect('clearAfterReloadEmpty', async () =>
    (await page.$$eval('#thread .msg', (els) => els.length)) === 0 &&
    (await page.evaluate(() => window.__bridgeCalls.some((m) => m.type === 'ma:history'))));
}

/* ---------- 可访问性 / 对比度 / 词条表 / 权限 / 分发 断言辅助 ----------
 * 这些函数全部自包含（会被序列化后注入页面），不得引用外层作用域。 */

const CONTRAST_MIN = 4.5;

/* 取「文字色 + 实际背景色」：背景向上找第一个不透明的 background-color；
 * 遇到渐变时取渐变里最亮的色标（浅色文字在亮底上最不利），再逐层合成。 */
function probeContrast(selector) {
  const node = document.querySelector(selector);
  if (!node) return null;
  const parse = (value) => {
    const m = /rgba?\(([^)]+)\)/.exec(value || '');
    if (!m) return null;
    const parts = m[1].split(',').map((p) => parseFloat(p));
    return { r: parts[0], g: parts[1], b: parts[2], a: parts.length > 3 ? parts[3] : 1 };
  };
  const over = (fg, bg) => ({
    r: fg.r * fg.a + bg.r * (1 - fg.a),
    g: fg.g * fg.a + bg.g * (1 - fg.a),
    b: fg.b * fg.a + bg.b * (1 - fg.a),
    a: 1,
  });
  const lum = (c) => {
    const ch = [c.r, c.g, c.b].map((v) => {
      const s = v / 255;
      return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * ch[0] + 0.7152 * ch[1] + 0.0722 * ch[2];
  };
  const style = getComputedStyle(node);
  const fgRaw = parse(style.color);
  if (!fgRaw) return null;
  const stack = [];
  let walker = node;
  while (walker && walker.nodeType === 1) {
    const s = getComputedStyle(walker);
    const image = s.backgroundImage;
    if (image && image !== 'none' && image.indexOf('gradient') !== -1) {
      const stops = (image.match(/rgba?\([^)]+\)/g) || []).map(parse).filter(Boolean);
      if (stops.length) {
        stack.push(stops.slice().sort((a, b) => lum(b) - lum(a))[0]);
        break;
      }
    }
    const color = parse(s.backgroundColor);
    if (color && color.a > 0) {
      stack.push(color);
      if (color.a >= 1) break;
    }
    walker = walker.parentElement;
  }
  let bg = { r: 0, g: 0, b: 0, a: 1 };
  for (let i = stack.length - 1; i >= 0; i -= 1) bg = over(stack[i], bg);
  const fg = over(fgRaw, bg);
  const hi = Math.max(lum(fg), lum(bg));
  const lo = Math.min(lum(fg), lum(bg));
  return {
    selector,
    fg: style.color,
    bg: `rgb(${Math.round(bg.r)}, ${Math.round(bg.g)}, ${Math.round(bg.b)})`,
    ratio: (hi + 0.05) / (lo + 0.05),
    fontSize: style.fontSize,
    fontWeight: style.fontWeight,
  };
}

async function readContrast(page, selectors) {
  const rows = [];
  for (const selector of selectors) {
    // probeContrast 自包含：作为「要在页面里跑的函数」交给 evaluate，不靠闭包。
    const row = await page.evaluate(probeContrast, selector);
    if (row) rows.push(row);
  }
  return rows;
}

function logContrast(name, rows) {
  rows.forEach((r) => {
    console.log(`[READ] contrast ${name} ${r.selector} ${r.fg} on ${r.bg} = ${r.ratio.toFixed(2)}:1 (${r.fontSize}/${r.fontWeight})`);
  });
}

/* 逐个 Tab 直到焦点落在选择器上：返回按了几次 Tab（0 表示失败）。 */
async function tabUntil(page, selector, max) {
  const limit = max || 40;
  for (let i = 0; i <= limit; i += 1) {
    const hit = await page.evaluate((s) => Boolean(document.activeElement && document.activeElement.matches(s)), selector);
    if (hit) return i;
    await page.keyboard.press('Tab');
  }
  return 0;
}

async function readFocusRing(page) {
  return page.evaluate(() => {
    const node = document.activeElement;
    if (!node || node.nodeType !== 1) return null;
    const s = getComputedStyle(node);
    return {
      tag: node.tagName.toLowerCase(),
      id: node.id || '',
      cls: typeof node.className === 'string' ? node.className : '',
      outlineStyle: s.outlineStyle,
      outlineWidth: parseFloat(s.outlineWidth) || 0,
      outlineColor: s.outlineColor,
    };
  });
}

function ringIsVisible(ring) {
  return Boolean(ring) && ring.outlineStyle !== 'none' && ring.outlineWidth >= 2;
}

/* 可见的交互控件：既要有可访问名称，也要能进 Tab 序列。
 * 名称口径按 ARIA：aria-label → aria-labelledby → 包住的 <label> 文本 → 自身文本 → title → placeholder。 */
function probeControls() {
  const out = [];
  document.querySelectorAll('button, input, select, textarea, a[href], [tabindex]').forEach((node) => {
    if (node.disabled) return;
    const style = getComputedStyle(node);
    if (style.display === 'none' || style.visibility === 'hidden') return;
    if (node.closest('[hidden]')) return;
    const rect = node.getBoundingClientRect();
    if (!rect.width || !rect.height) return;
    const labelled = node.getAttribute('aria-labelledby');
    const labelNode = labelled ? document.getElementById(labelled) : null;
    const wrapping = node.closest('label');
    const name = (
      node.getAttribute('aria-label')
      || (labelNode ? labelNode.textContent : '')
      || (wrapping ? wrapping.textContent : '')
      || (node.textContent || '').trim()
      || node.getAttribute('title')
      || node.getAttribute('placeholder')
      || ''
    ).trim();
    out.push({
      tag: node.tagName.toLowerCase(),
      id: node.id || '',
      cls: typeof node.className === 'string' ? node.className : '',
      name,
      tabIndex: node.tabIndex,
    });
  });
  return out;
}

async function watchOrbSwaps(page, ms) {
  await page.evaluate(() => {
    window.__orbSwaps = 0;
    const img = document.getElementById('orbImg');
    new MutationObserver(() => { window.__orbSwaps += 1; })
      .observe(img, { attributes: true, attributeFilter: ['src'] });
    document.getElementById('orb').dataset.state = 'ok';
  });
  await page.waitForTimeout(ms);
  return page.evaluate(() => window.__orbSwaps);
}

function runDist(args) {
  const res = spawnSync(process.execPath, [DIST_SCRIPT, ...args], {
    cwd: lib.REPO_ROOT,
    encoding: 'utf8',
    maxBuffer: 32 * 1024 * 1024,
  });
  const stdout = res.stdout || '';
  const line = stdout.split(/\r?\n/).find((l) => l.startsWith(DIST_MARK));
  let report = null;
  if (line) {
    try { report = JSON.parse(line.slice(DIST_MARK.length)); } catch (err) { report = null; }
  }
  return { status: res.status, report, stdout, stderr: res.stderr || '' };
}

/* ---------- 场景：键盘路径 + 焦点环 + 可访问名称 + 对比度 ---------- */
const CONTRAST_AFTER_SEND = [
  '.state', '.foot', '.hero', '.msg.me', '.msg.ai', '.srcs-title', '.src', '.act',
  '.ghost', '.section-title', '.cap span', '.link span', '.tab.on', '#chatInput',
];
const CONTRAST_AFTER_ERROR = ['.msg.sys', '.fix', '.confirm p', '.btn.danger'];

async function runA11yKeyboard(page, t) {
  await page.waitForTimeout(700);

  const tabs = await tabUntil(page, '#tab-links');
  await t.expect('kbdTabReachesLinksTab', () => tabs > 0);
  const tabRing = await readFocusRing(page);
  await t.expect('kbdTabHasFocusRing', () => ringIsVisible(tabRing), JSON.stringify(tabRing));
  await page.keyboard.press('Enter');
  await page.waitForTimeout(200);
  await t.expect('kbdEnterSwitchesTab', async () =>
    (await page.isVisible('#view-links')) && !(await page.isVisible('#view-chat')));

  const linkTabs = await tabUntil(page, '#links .link');
  await t.expect('kbdTabReachesLink', () => linkTabs > 0);
  const linkRing = await readFocusRing(page);
  await t.expect('kbdLinkHasFocusRing', () => ringIsVisible(linkRing), JSON.stringify(linkRing));
  const before = (await opened(page)).length;
  await page.keyboard.press('Enter');
  await page.waitForTimeout(200);
  await t.expect('kbdEnterTriggersLink', async () =>
    (await opened(page)).slice(before).join('|') === `${SITE}/account/`);

  await tabUntil(page, '#tab-chat');
  await page.keyboard.press('Enter');
  await page.waitForTimeout(200);
  await t.expect('kbdBackToChatTab', async () => (await page.isVisible('#view-chat')));

  const inputTabs = await tabUntil(page, '#chatInput');
  await t.expect('kbdTabReachesInput', () => inputTabs > 0);
  const inputRing = await readFocusRing(page);
  await t.expect('kbdInputHasFocusRing', () => ringIsVisible(inputRing), JSON.stringify(inputRing));
  await page.keyboard.type(QUESTION);
  await page.keyboard.press('Enter');
  await page.waitForTimeout(500);
  await t.expect('kbdEnterSendsMessage', async () => {
    const mine = await page.$$eval('#thread .msg.me', (els) => els.map((e) => e.textContent));
    const ai = await page.$$eval('#thread .msg.ai', (els) => els.map((e) => e.textContent));
    return mine.length === 1 && mine[0] === QUESTION && ai.length === 1 && ai[0].includes('装好后用同一账号登录');
  });

  const actTabs = await tabUntil(page, '.acts .act');
  await t.expect('kbdTabReachesActionButton', () => actTabs > 0);
  const actRing = await readFocusRing(page);
  await t.expect('kbdActionHasFocusRing', () => ringIsVisible(actRing), JSON.stringify(actRing));
  const beforeAct = (await opened(page)).length;
  await page.keyboard.press('Enter');
  await page.waitForTimeout(200);
  await t.expect('kbdEnterTriggersAction', async () =>
    (await opened(page)).slice(beforeAct).join('|') === `${SITE}/account/`);

  // 键盘走一遍「清空历史」的二次确认：打开确认框再取消，不发任何删除请求。
  await tabUntil(page, '#clearHistoryBtn');
  await page.keyboard.press('Enter');
  await page.waitForTimeout(150);
  await t.expect('kbdOpensClearConfirm', () => page.isVisible('#clearConfirm'));
  const cancelTabs = await tabUntil(page, '#clearConfirmNo');
  await t.expect('kbdTabReachesCancel', () => cancelTabs > 0);
  await page.keyboard.press('Enter');
  await page.waitForTimeout(150);
  await t.expect('kbdCancelClosesConfirm', () => page.evaluate(() =>
    document.getElementById('clearConfirm').hidden === true
    && !window.__bridgeCalls.some((m) => m.type === 'ma:clear-history')));

  const controls = await page.evaluate(probeControls);
  const unnamed = controls.filter((c) => !c.name);
  const unfocusable = controls.filter((c) => c.tabIndex < 0);
  await t.record('controlsHaveAccessibleNames', unnamed.length === 0,
    `无名控件：${JSON.stringify(unnamed)}`);
  await t.record('controlsAreKeyboardReachable', unfocusable.length === 0,
    `进不了 Tab 序列：${JSON.stringify(unfocusable)}`);

  const rows = await readContrast(page, CONTRAST_AFTER_SEND);
  logContrast('assistant/after-send', rows);
  await t.record('contrastAfterSendAtLeastAA',
    rows.length === CONTRAST_AFTER_SEND.length && rows.every((r) => r.ratio >= CONTRAST_MIN),
    `rows=${rows.length}/${CONTRAST_AFTER_SEND.length} 不达标=${JSON.stringify(rows.filter((r) => r.ratio < CONTRAST_MIN))}`);

  // 再让一次对话失败，量一下错误文案与重试入口的对比度。
  await page.evaluate(() => {
    const orig = window.chrome.tabs.sendMessage;
    window.chrome.tabs.sendMessage = (tabId, message, cb) => {
      if (message && message.type === 'ma:chat') {
        const res = { ok: false, status: 500 };
        if (typeof cb === 'function') cb(res);
        return Promise.resolve(res);
      }
      return orig(tabId, message, cb);
    };
  });
  await tabUntil(page, '#chatInput');
  await page.keyboard.type('键盘触发失败');
  await page.keyboard.press('Enter');
  await page.waitForTimeout(400);
  await t.expect('kbdErrorRendersWithEntry', () => page.evaluate(() => {
    const nodes = document.querySelectorAll('#thread .msg.sys');
    const last = nodes[nodes.length - 1];
    return Boolean(last) && last.dataset.level === 'server'
      && Boolean(document.querySelector('#thread .fixes .fix[data-kind="retry"]'));
  }));
  const errRows = await readContrast(page, CONTRAST_AFTER_ERROR);
  logContrast('assistant/after-error', errRows);
  await t.record('contrastAfterErrorAtLeastAA',
    errRows.length === CONTRAST_AFTER_ERROR.length && errRows.every((r) => r.ratio >= CONTRAST_MIN),
    `rows=${errRows.length}/${CONTRAST_AFTER_ERROR.length} 不达标=${JSON.stringify(errRows.filter((r) => r.ratio < CONTRAST_MIN))}`);

  // 对照组：默认动效下形象确实会眨眼（否则「减少动效后不眨眼」那条断言是空的）。
  const swaps = await watchOrbSwaps(page, 5200);
  await t.expect('blinkRunsWithoutReducedMotion', () => swaps >= 1, `swaps=${swaps}`);
}

/* ---------- 场景：减少动效 + 词条切换 ---------- */
/* 只查界面自己的文案：能力卡与快捷入口的名字是服务端给的（本人账户数据），
 * 问候卡里的称呼也是账户名，都不算界面文案——问候卡另用一条断言查它的固定句子。 */
const CHROME_SELECTORS = [
  '.tab', '#langBtn', '#openSite', '#plusBtn', '#sendBtn', '#clearHistoryBtn',
  '#stateText', '#footNote', '.section-title', '#chatInput',
];

async function runA11yMotionI18n(page, t) {
  await page.waitForTimeout(700);

  const motion = await page.evaluate(() => {
    const names = ['.pulse', '.orb-dot', '.orb-img', '.state .pulse'];
    return names.map((s) => {
      const node = document.querySelector(s);
      return { selector: s, animationName: node ? getComputedStyle(node).animationName : 'missing' };
    });
  });
  await t.expect('reducedMotionStopsAnimations', () =>
    motion.every((m) => m.animationName === 'none'), JSON.stringify(motion));
  const swaps = await watchOrbSwaps(page, 5200);
  await t.expect('reducedMotionStopsBlink', () => swaps === 0, `swaps=${swaps}`);

  // 动效关掉，功能不变：照样能切页签、发消息、点动作按钮。
  await page.click('.tab[data-view="links"]');
  await page.waitForTimeout(200);
  await t.expect('reducedMotionKeepsTabs', () => page.isVisible('#view-links'));
  await page.click('.tab[data-view="chat"]');
  await page.waitForTimeout(150);
  await send(page, QUESTION);
  await t.expect('reducedMotionKeepsChat', async () => {
    const ai = await page.$$eval('#thread .msg.ai', (els) => els.map((e) => e.textContent));
    return ai.length === 1 && ai[0].includes('装好后用同一账号登录');
  });
  const hit = await clickAndCapture(page, '.acts .act', 0);
  await t.expect('reducedMotionKeepsActions', () =>
    hit.added.length === 1 && hit.added[0] === `${SITE}/account/`);

  /* ---- 词条表 ---- */
  await t.expect('i18nDefaultIsChinese', () => page.evaluate(() =>
    document.documentElement.lang === 'zh-CN'
    && document.querySelector('#tab-chat').getAttribute('aria-label') === '对话'
    && document.getElementById('stateText').textContent.includes('已连接')));
  await t.expect('i18nHasExactlyTwoLanguages', () => page.evaluate(() => {
    const keys = Object.keys(window.MA_I18N.langs);
    return keys.length === 2 && keys.includes('zh') && keys.includes('en');
  }));
  await t.expect('i18nKeySetsMatchAndNonEmpty', () => page.evaluate(() => {
    const { zh, en } = window.MA_I18N.langs;
    const zk = Object.keys(zh).sort();
    const ek = Object.keys(en).sort();
    if (zk.length !== ek.length || zk.some((k, i) => k !== ek[i])) return false;
    return zk.every((k) => typeof zh[k] === 'string' && zh[k].trim() !== ''
      && typeof en[k] === 'string' && en[k].trim() !== '');
  }));

  await page.click('#langBtn');
  await page.waitForTimeout(250);
  await t.expect('i18nSwitchesToEnglish', () => page.evaluate(() => {
    const tab = document.querySelector('#tab-chat').getAttribute('aria-label');
    const state = document.getElementById('stateText').textContent;
    const foot = document.getElementById('footNote').textContent;
    const btn = document.getElementById('langBtn').textContent.trim();
    const placeholder = document.getElementById('chatInput').getAttribute('placeholder');
    return document.documentElement.lang === 'en' && tab === 'Chat'
      && state.includes('Connected') && foot.includes('not investment advice')
      && btn === '中' && placeholder === 'Ask me how to use the product';
  }));
  const cjk = await page.evaluate((selectors) => {
    const re = /[\u4e00-\u9fff]/;
    const bad = [];
    selectors.forEach((s) => document.querySelectorAll(s).forEach((node) => {
      // 语言键的可见文字是「下一个语言的名字」（英文态下就是「中」），不参与这条判定。
      const own = node.id === 'langBtn' ? '' : (node.textContent || '');
      const text = own
        + (node.getAttribute('aria-label') || '')
        + (node.getAttribute('title') || '')
        + (node.getAttribute('placeholder') || '');
      if (re.test(text)) bad.push({ selector: s, id: node.id || '', text: text.slice(0, 90) });
    }));
    return bad;
  }, CHROME_SELECTORS);
  await t.record('i18nChromeHasNoChinese', cjk.length === 0, JSON.stringify(cjk));
  const hero = await page.evaluate(() => {
    const node = document.querySelector('#thread .hero p');
    return node ? node.textContent : '';
  });
  await t.record('i18nHeroFixedCopyEnglish',
    hero.includes('Marguerite Assistant') && hero.includes('Mallow') && hero.includes('Ask me'),
    hero);

  // 英文态下新发一轮：认识的目标（站内固定入口）与来源必须走词条表；
  // 被拒绝的链接必须显示词条表里的英文说明（不是硬编码中文）。
  await send(page, '英文态下的新问题');
  await t.expect('i18nActionsAndSourcesEnglish', () => page.evaluate(() => {
    const acts = Array.from(document.querySelectorAll('.acts .act')).slice(-2).map((n) => n.textContent);
    const ignored = Array.from(document.querySelectorAll('.acts .act-ignored')).slice(-4).map((n) => n.textContent);
    const srcs = Array.from(document.querySelectorAll('.srcs .src')).slice(-1).map((n) => n.textContent);
    return acts.length === 2 && acts[0] === 'Open account' && acts[1] === 'Open downloads'
      && ignored.length === 4
      && ignored.every((text) => text === 'This action link is unsafe and was ignored.')
      && srcs.length === 1 && srcs[0] === 'Download page version & checksum';
  }));
  await t.expect('i18nNoMissingKeys', () => page.evaluate(() => window.MA_I18N.misses.length === 0),
    'misses 见页面 window.MA_I18N.misses');

  await page.click('#langBtn');
  await page.waitForTimeout(250);
  await t.expect('i18nSwitchesBackToChinese', () => page.evaluate(() =>
    document.documentElement.lang === 'zh-CN'
    && document.querySelector('#tab-chat').getAttribute('aria-label') === '对话'
    && document.getElementById('stateText').textContent.includes('已连接')));
}

/* ---------- 场景：权限与暴露资源 ---------- */
const ASSISTANT_SOURCES = ['assistant.js', 'options.js', 'background.js', 'content-scripts/content.js', 'i18n.js'];
const PERMISSION_WHITELIST = ['sidePanel'];
const WAR_WHITELIST = [];

async function runPermissions(page, t) {
  const perms = (MANIFEST.permissions || []).slice().sort();
  await t.expectEq('permissionsMatchWhitelist', perms, PERMISSION_WHITELIST.slice().sort());
  await t.expect('permissionsNoStorage', () => !perms.includes('storage'));
  await t.expectEq('hostPermissionsSingleSite', MANIFEST.host_permissions || [],
    ['https://marguerite.gxggm.com/*']);
  await t.expectEq('webAccessibleResourcesEmpty', MANIFEST.web_accessible_resources || [], WAR_WHITELIST);

  const sources = ASSISTANT_SOURCES.map((name) => ({
    name,
    text: fs.readFileSync(path.join(ASSISTANT_DIR, name), 'utf8'),
  }));
  await t.expect('noChromeStorageCallSite', () =>
    sources.every((s) => !s.text.includes('chrome.storage')),
    `命中：${sources.filter((s) => s.text.includes('chrome.storage')).map((s) => s.name).join(',')}`);
  await t.expect('noGetUrlCallSite', () =>
    sources.every((s) => !s.text.includes('chrome.runtime.getURL')),
    `命中：${sources.filter((s) => s.text.includes('chrome.runtime.getURL')).map((s) => s.name).join(',')}`);
  await t.expect('sidePanelCallSiteExists', () =>
    sources.some((s) => s.text.includes('chrome.sidePanel')));
}

/* ---------- 场景：分发一致性（正反两侧读数） ---------- */
async function runDistribution(page, t) {
  const positive = runDist([]);
  await t.expect('distributionCheckExitZero', () => positive.status === 0,
    `exit=${positive.status} ${positive.stderr}`);
  await t.expect('distributionCheckReportClean', () =>
    Boolean(positive.report) && positive.report.ok === true && positive.report.errors.length === 0,
    JSON.stringify(positive.report && positive.report.errors));
  await t.expect('distributionAssistantReading', () =>
    Boolean(positive.report)
    && positive.report.readings.assistant.version === MANIFEST.version
    && /^[0-9a-f]{64}$/.test(positive.report.readings.assistant.sha256));

  const negative = runDist(['--self-test']);
  await t.expect('distributionSelfTestExitZero', () => negative.status === 0,
    `exit=${negative.status} ${negative.stderr}`);
  await t.expect('distributionNegativesAllRed', () =>
    Boolean(negative.report)
    && negative.report.positive.ok === true
    && negative.report.negatives.length >= 6
    && negative.report.negatives.every((n) => n.caught === true),
    JSON.stringify(negative.report && negative.report.negatives));
  await t.expect('distributionNegativeSubprocessNonZero', () =>
    Boolean(negative.report) && negative.report.subprocess.childExit !== 0
    && negative.report.subprocess.childExit !== null,
    JSON.stringify(negative.report && negative.report.subprocess));
}

/* ---------- 场景：包内死文件棘轮（基线只许收缩） ---------- */
/* 判定口径见 lib/harness.cjs 的 analyzePackageDeadFiles：manifest 入口 → 引用边闭包，闭包之外即死文件。
 * 用户版当前实测 0 个死文件（18 个文件全部可达），所以基线是空的 —— 也就是说这条断言现在等于
 * 「包里不许出现任何死文件」：以后谁把没人引用的构建产物混进来，这里立刻转红。
 * 若将来确需登记基线（例如又一次混入早期产物），必须写明每一条为什么在基线里；
 * 用户允许清理后，从包里删文件 → 同步从本基线删掉对应条目 → 重新打包并更新登记值。 */
const DEAD_FILE_BASELINE = [];
/* 合成死文件：磁盘上并不存在，只放进内存清单里，用来证明检测器不是空转。 */
const SYNTHETIC_DEAD_FILE = 'chunks/dead-synthetic-XYZ.js';

async function runDeadFiles(page, t) {
  const files = lib.listPackageFiles(ASSISTANT_DIR);
  const readText = lib.readPackageText(ASSISTANT_DIR);
  const analysis = lib.analyzePackageDeadFiles({ files, manifest: MANIFEST, readText });
  const baseline = DEAD_FILE_BASELINE.map((entry) => entry.path);
  const newDead = analysis.dead.filter((file) => !baseline.includes(file));
  console.log(
    `[dead-files] files=${analysis.files.length} roots=${analysis.roots.length} ` +
    `reachable=${analysis.reachable.length} dead=${analysis.dead.length} baseline=${baseline.length} ` +
    `:: ${analysis.dead.join(', ') || '（无）'}`,
  );

  // 棘轮：基线之外出现任何新死文件 → 立刻转红。
  t.record('deadFilesWithinBaseline', newDead.length === 0,
    `基线之外的新死文件：${newDead.join(', ')}；当前死文件全集：${analysis.dead.join(', ') || '（无）'}`);

  // 基线诚实性：只能是精确的包内相对路径（不许通配 / 前导斜杠 / 上跳），
  // 且每一条都必须「现在仍然是死文件」—— 清理或接线之后必须同步从基线删条目（只许收缩）。
  const withWhy = (p) => {
    const entry = DEAD_FILE_BASELINE.find((item) => item.path === p);
    return entry ? `${p}（${entry.why}）` : p;
  };
  const inexact = baseline.filter((p) => !p || p.includes('*') || p.startsWith('/') || p.includes('..'));
  const missing = baseline.filter((p) => !analysis.files.includes(p));
  const alive = baseline.filter((p) => analysis.files.includes(p) && !analysis.dead.includes(p));
  t.record('deadFileBaselineEntriesStillDead',
    inexact.length === 0 && missing.length === 0 && alive.length === 0,
    `非精确条目：${inexact.join(', ') || '（无）'}；包里已不存在：${missing.map(withWhy).join(', ') || '（无）'}；` +
    `已被引用（应从基线删除）：${alive.map(withWhy).join(', ') || '（无）'}`);

  // 自证会咬人：同一个检测器 + 内存清单（现有文件 + 一个不存在的合成文件），
  // 合成文件必须被判死，且不得连带改变其余文件的判定（死文件集合只多这一个）；
  // 同时它必须落在「基线之外」—— 也就是同一条棘轮判据会因此转红。
  const withSynthetic = lib.analyzePackageDeadFiles({
    files: files.concat([SYNTHETIC_DEAD_FILE]),
    manifest: MANIFEST,
    readText,
  });
  const syntheticNewDead = withSynthetic.dead.filter((file) => !baseline.includes(file));
  t.record('deadFileDetectorFlagsSyntheticFile',
    withSynthetic.dead.includes(SYNTHETIC_DEAD_FILE)
    && withSynthetic.dead.length === analysis.dead.length + 1
    && analysis.dead.every((file) => withSynthetic.dead.includes(file))
    && syntheticNewDead.length === 1 && syntheticNewDead[0] === SYNTHETIC_DEAD_FILE,
    `合成死文件 ${SYNTHETIC_DEAD_FILE} 判定：dead=${withSynthetic.dead.join(', ') || '（无）'}；` +
    `基线之外=${syntheticNewDead.join(', ') || '（无）'}`);
}

/* ---------- 故障注入（自证会红） ---------- */
const MUTATIONS = {
  'action-protocol': {
    describe: '动作协议：首轮对话的站内动作 href 换成 javascript:（模拟动作白名单失效）',
    expectRed: ['actionButtonOpensSitePath', 'chatActionButtons', 'chatActionUnsafeIgnored'],
    expectGreen: [
      'actionButtonOpensHttps', 'loggedInGreeting',
      'actionRejectsJavascript', 'actionRejectsData',
      'actionRejectsProtocolRelative', 'actionRejectsVbscriptAndTrim',
    ],
    apply(scenario, stub) {
      if (scenario !== 'logged-in') return;
      stub.bridge['ma:chat'].data.actions[0].href = 'javascript:alert(1)';
    },
  },
  'action-unsafe-allowed': {
    describe: '动作协议收紧失效：把 javascript: / data: / 协议相对 / vbscript: 的 href 全换成站内路径（模拟客户端不再拒绝）',
    expectRed: [
      'actionRejectsJavascript', 'actionRejectsData',
      'actionRejectsProtocolRelative', 'actionRejectsVbscriptAndTrim',
      'chatActionButtons', 'chatActionUnsafeIgnored',
    ],
    expectGreen: ['actionButtonOpensSitePath', 'actionButtonOpensHttps', 'loggedInGreeting'],
    apply(scenario, stub) {
      if (scenario !== 'logged-in') return;
      stub.bridge['ma:chat'].data.actions.forEach((action, index) => {
        if (index >= 2) action.href = '/account/';
      });
    },
  },
  'login-gate': {
    describe: '未登录门禁：未登录场景的 ma:state 改为成功（模拟登录态判断失效）',
    expectRed: [
      'loggedOutStateLine', 'loggedOutLoginCardShown', 'loggedOutLoginCardVisible',
      'loggedOutInputDisabled', 'loggedOutPlaceholder', 'loggedOutFootNote', 'loggedOutHero',
    ],
    expectGreen: ['loggedInGreeting', 'loggedInCaps', 'loggedInInputEnabled'],
    apply(scenario, stub) {
      if (scenario !== 'logged-out') return;
      stub.bridge['ma:state'] = { ok: true, data: state() };
      stub.bridge['ma:history'] = emptyHistory();
    },
  },
  'fallback-actions': {
    describe: '站内路径兜底：回复去掉全部站内路径（模拟兜底按钮失效）',
    expectRed: ['fallbackActionButtons', 'fallbackActionOpensSitePath'],
    expectGreen: ['loggedInGreeting', 'chatActionButtons'],
    apply(scenario, stub) {
      if (scenario !== 'fallback') return;
      stub.bridge['ma:chat'].data.reply = '额度、下载与套餐都在站内，自己找一下。';
    },
  },
  'no-site-tab': {
    describe: '无站点标签页：补一个站点标签页（模拟自动开个人中心失效）',
    expectRed: ['noSiteTabOpensAccount', 'noSiteTabStateLine', 'noSiteTabFootNote'],
    expectGreen: ['noSiteTabLoginCardShown', 'loggedInGreeting'],
    apply(scenario, stub) {
      if (scenario !== 'no-site-tab') return;
      stub.tabs = [siteTab()];
      stub.bridge['ma:state'] = { ok: false, status: 401 };
      stub.bridge['ma:history'] = { ok: false, status: 401 };
    },
  },
  'account-failure': {
    describe: '账户态读取失败文案：失败场景的 ma:state 改为成功（模拟错误文案被吞掉）',
    expectRed: [
      'accountFailureStateLine', 'accountFailureFootNote',
      'accountFailureLoginCardShown', 'accountFailureInputDisabled',
    ],
    expectGreen: ['loggedOutStateLine', 'bridgeAccountFailureIsFaithful', 'accountFailureNoAccountCall'],
    apply(scenario, stub) {
      if (scenario !== 'account-failure') return;
      stub.bridge['ma:state'] = { ok: true, data: state() };
      stub.bridge['ma:history'] = emptyHistory();
    },
  },
  'error-grading': {
    describe: '失败分级：七级失败全部塌成服务端错误（模拟跨级笼统文案回归）',
    expectRed: [
      'err_offline_text', 'err_ratelimit_text', 'err_model_text',
      'err_forbidden_text', 'err_forbidden_entry', 'err_forbidden_works',
      'err_bridge_text', 'err_bridge_entry', 'err_bridge_works',
      'err_unauthenticated_text', 'err_unauthenticated_entry', 'err_unauthenticated_works',
      'errLevelsDistinct',
    ],
    expectGreen: [
      'err_server_text', 'err_server_entry', 'err_server_works',
      'loggedInGreeting', 'loggedOutStateLine', 'accountFailureFootNote',
    ],
    apply(scenario, stub) {
      if (scenario !== 'errors') return;
      Object.keys(stub.chatByMessage || {}).forEach((k) => {
        stub.chatByMessage[k] = { ok: false, status: 500 };
      });
      stub.downMessages = [];
    },
  },
  'error-grading-open': {
    describe: '失败分级：七级失败全部塌成无权限（模拟入口与文案被统一成一级）',
    expectRed: [
      'err_offline_text', 'err_offline_entry', 'err_offline_works',
      'err_ratelimit_text', 'err_ratelimit_entry', 'err_ratelimit_works',
      'err_model_text', 'err_model_entry', 'err_model_works',
      'err_server_text', 'err_server_entry', 'err_server_works',
      'err_bridge_text', 'err_bridge_entry', 'err_bridge_works',
      'err_unauthenticated_text', 'err_unauthenticated_entry', 'err_unauthenticated_works',
      'errLevelsDistinct',
    ],
    expectGreen: ['err_forbidden_text', 'err_forbidden_entry', 'err_forbidden_works', 'loggedInGreeting'],
    apply(scenario, stub) {
      if (scenario !== 'errors') return;
      Object.keys(stub.chatByMessage || {}).forEach((k) => {
        stub.chatByMessage[k] = { ok: false, status: 403 };
      });
      stub.downMessages = [];
    },
  },
  'stop-abort-ignored': {
    describe: '生成可中断：页面桥忽略取消（模拟请求没被真正取消）',
    expectRed: ['stopCancelsBridgeRequest'],
    expectGreen: [
      'stopButtonShown', 'stopSendsAbort', 'stopNoPendingBubble', 'stopKeepsUserBubble',
      'stopNoteShown', 'stopBackToInput', 'stopIgnoresLateReply', 'stopCanSendAgain',
    ],
    apply(scenario, stub) {
      if (scenario !== 'stop') return;
      stub.abortIgnored = true;
    },
  },
  'stop-instant-reply': {
    describe: '生成可中断：对话立即返回（模拟生成中不提供停止入口）',
    expectRed: ['stopButtonShown', 'stopSendsAbort', 'stopNoteShown'],
    expectGreen: [
      'stopNoPendingBubble', 'stopKeepsUserBubble', 'stopBackToInput',
      'stopIgnoresLateReply', 'stopCanSendAgain',
    ],
    apply(scenario, stub) {
      if (scenario !== 'stop') return;
      stub.chatInstant = true;
    },
  },
  sources: {
    describe: '来源：事实与账户两轮的服务端 sources 被清空（模拟服务端溯源判定失效）',
    expectRed: [
      'sourcesFactChips', 'sourcesFactOpensPricing',
      'sourcesAccountBadge', 'sourcesAccountOpensAccount',
    ],
    expectGreen: [
      'sourcesAbsentForChitchat', 'sourcesEmptyOverridesKeywords',
      'sourcesUnknownKindIgnored', 'sourcesUnsafeHrefIgnored',
      'sourcesFallbackWithoutServerField', 'loggedInGreeting', 'chatActionButtons',
    ],
    apply(scenario, stub) {
      if (scenario !== 'sources') return;
      [Q_FACT, Q_ACCOUNT].forEach((question) => {
        const entry = (stub.chatByMessage || {})[question];
        if (entry && entry.data) entry.data.sources = [];
      });
    },
  },
  'sources-keyword-fallback': {
    describe: '来源：编造价格那一轮丢掉 sources 键（模拟客户端退回关键词猜测）',
    expectRed: ['sourcesEmptyOverridesKeywords'],
    expectGreen: [
      'sourcesFactChips', 'sourcesFactOpensPricing', 'sourcesAccountBadge',
      'sourcesAccountOpensAccount', 'sourcesAbsentForChitchat',
      'sourcesUnknownKindIgnored', 'sourcesUnsafeHrefIgnored',
      'sourcesFallbackWithoutServerField', 'loggedInGreeting', 'chatActionButtons',
    ],
    apply(scenario, stub) {
      if (scenario !== 'sources') return;
      const entry = (stub.chatByMessage || {})[Q_FABRICATED];
      if (entry && entry.data) delete entry.data.sources;
    },
  },
  'clear-history': {
    describe: '历史清空：服务端删除不生效（模拟清空后仍返回旧记录）',
    expectRed: ['clearHistoryUiEmpty', 'clearNoResidualWarning', 'clearAfterReloadEmpty'],
    expectGreen: [
      'clearSeedRendered', 'clearConfirmRequiresSecondClick',
      'clearCancelKeepsHistory', 'clearIssuesDelete',
    ],
    apply(scenario, stub) {
      if (scenario !== 'clear-history') return;
      stub.ignoreDelete = true;
    },
  },
  'bridge-abort': {
    describe: '桥层取消：fetch 收不到取消信号且服务端拒绝清空（模拟桥层没有真正中止）',
    expectRed: ['bridgeChatAbortIsFaithful', 'bridgeChatFetchGotAbort', 'bridgeClearHistoryReturnsOk'],
    expectGreen: ['bridgeClearHistoryUsesDelete', 'bridgeAccountFailureIsFaithful'],
    apply(scenario, stub) {
      if (scenario !== 'bridge-chat') return;
      stub.noSignal = true;
      stub.clearStatus = 405;
    },
  },
};

const DEF = {
  name: 'assistant',
  scenarios: [
    { name: 'logged-out', build: () => buildStub('logged-out'), open: (page) => page.goto(SIDE, { waitUntil: 'load' }), run: runLoggedOut },
    { name: 'logged-in', build: () => buildStub('logged-in'), open: (page) => page.goto(SIDE, { waitUntil: 'load' }), run: runLoggedIn },
    { name: 'fallback', build: () => buildStub('fallback'), open: (page) => page.goto(SIDE, { waitUntil: 'load' }), run: runFallback },
    { name: 'no-site-tab', build: () => buildStub('no-site-tab'), open: (page) => page.goto(SIDE, { waitUntil: 'load' }), run: runNoSiteTab },
    { name: 'account-failure', build: () => buildStub('account-failure'), open: (page) => page.goto(SIDE, { waitUntil: 'load' }), run: runAccountFailure },
    { name: 'bridge', build: () => buildStub('bridge'), open: (page) => page.goto('about:blank'), run: runBridge },
    { name: 'options', viewport: { width: 620, height: 900 }, build: () => buildStub('options'), open: (page) => page.goto(OPTS, { waitUntil: 'load' }), run: runOptions },
    { name: 'errors', build: () => buildStub('errors'), open: async (page) => {
      const stub = stubRefs['errors'] || {};
      await page.addInitScript(installGate, {
        byMessage: stub.chatByMessage || {},
        downMessages: stub.downMessages || [],
        holdMessages: stub.holdMessages || [],
        abortIgnored: Boolean(stub.abortIgnored),
      });
      await page.goto(SIDE, { waitUntil: 'load' });
    }, run: runErrors },
    { name: 'stop', build: () => buildStub('stop'), open: async (page) => {
      const stub = stubRefs['stop'] || {};
      await page.addInitScript(installGate, {
        byMessage: stub.chatByMessage || {},
        downMessages: stub.downMessages || [],
        holdMessages: stub.chatInstant ? [] : (stub.holdMessages || []),
        abortIgnored: Boolean(stub.abortIgnored),
      });
      await page.goto(SIDE, { waitUntil: 'load' });
    }, run: runStop },
    { name: 'sources', build: () => buildStub('sources'), open: async (page) => {
      const stub = stubRefs['sources'] || {};
      await page.addInitScript(installGate, {
        byMessage: stub.chatByMessage || {},
        downMessages: stub.downMessages || [],
        holdMessages: stub.holdMessages || [],
        abortIgnored: Boolean(stub.abortIgnored),
      });
      await page.goto(SIDE, { waitUntil: 'load' });
    }, run: runSources },
    { name: 'clear-history', build: () => buildStub('clear-history'), open: async (page) => {
      const stub = stubRefs['clear-history'] || {};
      await page.addInitScript(installHistoryServer, {
        messages: CLEAR_SEED,
        ignoreDelete: Boolean(stub.ignoreDelete),
      });
      await page.goto(SIDE, { waitUntil: 'load' });
    }, run: runClearHistory },
    { name: 'bridge-chat', build: () => buildStub('bridge-chat'), open: (page) => page.goto('about:blank'), run: runBridgeChat },
    { name: 'a11y-keyboard', build: () => buildStub('logged-in'), open: (page) => page.goto(SIDE, { waitUntil: 'load' }), run: runA11yKeyboard },
    { name: 'a11y-motion-i18n', build: () => buildStub('logged-in'), open: async (page) => {
      await page.emulateMedia({ reducedMotion: 'reduce' });
      await page.goto(SIDE, { waitUntil: 'load' });
    }, run: runA11yMotionI18n },
    { name: 'permissions', build: () => buildStub('options'), open: (page) => page.goto('about:blank'), run: runPermissions },
    { name: 'distribution', build: () => buildStub('options'), open: (page) => page.goto('about:blank'), run: runDistribution },
    { name: 'dead-files', build: () => ({}), open: (page) => page.goto('about:blank'), run: runDeadFiles },
  ],
  mutations: MUTATIONS,
};

module.exports = { ...DEF, MUTATIONS };

if (require.main === module) lib.runCli(DEF);
