#!/usr/bin/env node
'use strict';
/* 真实 Chrome 扩展运行时取证（Task 15）
 *
 * 为什么要有这个脚本：
 *   extensions/tests/{run.cjs, assistant.harness.cjs, superbrain.harness.cjs} 里的
 *   `chrome.*` 与 `fetch` 都是**页面内桩**，不能证明真实扩展运行时成立。
 *   本脚本用 Playwright 拉起**真实 Chromium**，加载两版扩展（加载手段见下方「加载方式」），
 *   在真实 service worker、真实内容脚本、真实站点页面里取证；每条事实都要有读数。
 *
 * 前置：
 *   - Node ≥ 22（要自建浏览器级 CDP 连接，用到全局 `WebSocket`；本次实测 v24.11.1）。
 *   - Playwright：优先 `require('<仓库根>/webui/node_modules/playwright')`（由本文件相对解析，
 *     不写死本机绝对路径），失败再 `require('playwright')`；两者都拿不到时以退出码 2 结束，
 *     绝不退回桩夹具冒充通过。
 *   - 浏览器：Playwright 自带的**完整 Chromium**（本次实测 chromium-1223 / Chromium 148，
 *     以报告 `sessions.*.readings.browser` 的当次读数为准）。扩展只在**新版无头**下可用：
 *     默认无头走的是 chrome-headless-shell，那个二进制不支持扩展，所以按
 *     `channel: 'chromium'`（新版无头）→ 有头模式的顺序尝试。
 *   - 网络：**不需要网络，且全程离线**。站点请求全部由 `context.route` 离线 fulfill；
 *     非站点 http(s) 请求一律 abort 并记账；再叠一条 DNS 黑洞
 *     （`--host-resolver-rules`）保证任何漏网的请求也出不去。
 *     `chrome-extension://` 资源请求**不拦截**，交给浏览器按 manifest 的
 *     `web_accessible_resources` 真实放行/拒绝。
 *   - 浏览器临时档案写在系统临时目录（每轮新建，不碰仓库）；报告写
 *     `extensions/tests/out/chrome-runtime.report.json`（该目录已被 .gitignore 忽略）。
 *
 * 加载方式（确定性，**不**用 `--load-extension`）：
 *   用 `--load-extension` 时 service worker 可能在监听挂上之前就已出生，启动期控制台读数不完整
 *   —— 同一份代码两次跑结果不同，就是这个竞态。固定顺序改为：
 *     ① 拉起浏览器，去掉 Playwright 默认的 `--disable-extensions`（否则扩展系统整个是关的，
 *        `Extensions.loadUnpacked` 会「成功」但 service worker 根本不启动）；
 *     ② 读 `<userDataDir>/DevToolsActivePort` 拿到浏览器级 CDP 的 WebSocket 地址，另开一条
 *        flatten 连接发 `Target.setAutoAttach({ autoAttach: true, waitForDebuggerOnStart: true,
 *        flatten: true })`（浏览器级自动附加只支持 flatten）；
 *     ③ 监听就绪**之后**，再用 Playwright 的浏览器级 CDP 会话（pipe）发
 *        `Extensions.loadUnpacked({ path })` —— 扩展此刻才被安装，service worker 一定在监听之后创建；
 *     ④ 对每个 `Target.attachedToTarget` 的 target，先 `Runtime.enable` + `Log.enable`，
 *        再 `Runtime.runIfWaitingForDebugger` 放行 —— 目标在执行任何脚本之前都处于暂停态。
 *   `--enable-unsafe-extension-debugging` 是 `Extensions.loadUnpacked` 的前置开关，不再只是诊断用。
 *
 * 控制台零错误的口径：启动期读数来自 ② 那条浏览器级 CDP 连接（`Runtime.consoleAPICalled` /
 *   `Runtime.exceptionThrown` / `Log.entryAdded`），只统计扩展加载阶段（phase=launch）里初始
 *   service worker 那一代的消息。只有同时满足「attachedToTarget 的 waitingForDebugger 为 true」
 *   「Runtime / Log 在放行前已 enable」才算从出生起监听；否则记 UNVERIFIED（不假装零错误）。
 *
 * 用法：
 *   node extensions/tests/chrome-runtime.cjs
 *
 * 退出码：
 *   0 = 七条事实全部 [PASS]
 *   1 = 有 [FAIL]（含「浏览器起来了但扩展没被加载」这种真实缺陷）
 *   2 = 仪器/环境错误（Playwright 缺失，或带扩展的浏览器根本起不来）
 *   3 = 没有 [FAIL] 但有 [UNVERIFIED]（未验证 ≠ 通过，所以也必须非零）
 *   优先级：有 FAIL → 1；否则起不来浏览器 → 2；否则有 UNVERIFIED → 3；否则 0。
 *
 * 进度与超时：每一步都往 stderr 打 `[进度]`；任何一步都可能因为上下文被销毁而永不返回，
 * 所以统一加超时，超时按「读数缺失」记账（对应事实记 UNVERIFIED），不让脚本无声挂死。
 */

const fs = require('fs');
const os = require('os');
const path = require('path');

const TESTS_DIR = __dirname;
const EXT_DIR = path.resolve(TESTS_DIR, '..');
const REPO_ROOT = path.resolve(EXT_DIR, '..');
const OUT_DIR = path.join(TESTS_DIR, 'out');
const REPORT_FILE = path.join(OUT_DIR, 'chrome-runtime.report.json');

const SITE_HOST = 'marguerite.gxggm.com';
const ADMIN_URL = `https://${SITE_HOST}/admin/?view=guardian`;
const ACCOUNT_URL = `https://${SITE_HOST}/account`;

const EXTENSIONS = [
  { key: 'assistant', label: '用户版 assistant', dir: path.join(EXT_DIR, 'assistant') },
  { key: 'superbrain', label: '管理员版 superbrain', dir: path.join(EXT_DIR, 'superbrain') },
];

/* 启动策略按顺序尝试；全部失败就如实记录，不退回桩。 */
const STRATEGIES = [
  { name: 'channel=chromium（新版无头，Playwright 扩展文档推荐）', headless: true, options: { channel: 'chromium' } },
  { name: '有头模式（headless=false）', headless: false, options: {} },
];

/* 离线保证：没被 context.route 拦下的请求也出不去。 */
const OFFLINE_ARG = '--host-resolver-rules="MAP * ~NOTFOUND"';
/* `Extensions.loadUnpacked` 的前置开关：不开它浏览器会直接答「Method not available」。 */
const EXTENSION_DEBUG_ARG = '--enable-unsafe-extension-debugging';
/* 浏览器级 CDP 走自建的 flatten 连接；端口 0 由浏览器自选，真实端口读 DevToolsActivePort。 */
const REMOTE_DEBUG_ARG = '--remote-debugging-port=0';
/* Playwright 默认带 `--disable-extensions`：扩展系统整个是关的，CDP 加载会「成功」但 SW 不启动。 */
const IGNORED_DEFAULT_ARGS = ['--disable-extensions'];

const PHASE_LEGEND = {
  launch: '浏览器拉起 + 扩展加载 + service worker 启动期 —— 控制台零错误以这一段为准（浏览器级 CDP 监听在加载扩展之前就已挂好）',
  'sw-probe': '在 service worker 里主动调用 chrome.* 取证（权限 / 存储 / 词条表）',
  'page-inject': '真实站点页面加载 + 内容脚本注入 + 挂件交互（真实按键）',
  'page-probe': '故意发起的「应当被浏览器拒绝」的探针（页面取扩展资源），产生的控制台报错属预期噪声',
  'ext-pages': '真实扩展页面（工具栏弹窗 / 值班大屏）打开与渲染取证；大屏由 service worker 调 chrome.windows.create 真开出窗口',
};

/* ---------- 小工具 ---------- */

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

function progress(message) {
  console.error(`[进度] ${message}`);
}

/* 统一超时：迟到的失败由这里的兜底吞掉，避免 unhandledRejection 把进程打挂。 */
function withTimeout(promise, ms, label) {
  let timer = null;
  const wrapped = Promise.resolve(promise);
  wrapped.catch(() => {});
  const guard = new Promise((_, reject) => {
    timer = setTimeout(() => {
      const err = new Error(`${label} 超时（${ms}ms）`);
      err.code = 'PROBE_TIMEOUT';
      reject(err);
    }, ms);
  });
  return Promise.race([wrapped, guard]).finally(() => {
    if (timer) clearTimeout(timer);
  });
}

/* 探针没跑成（超时 / 上下文被销毁）时的读数占位：对应事实记 UNVERIFIED，不记 FAIL。 */
const probeError = (message) => ({ __error: String(message) });
const isUsable = (reading) => reading !== null && reading !== undefined
  && !(typeof reading === 'object' && reading.__error);

function fmt(value) {
  if (value === undefined) return 'undefined';
  if (typeof value === 'string') return value;
  try {
    return JSON.stringify(value);
  } catch {
    return String(value);
  }
}

function loadPlaywright() {
  const candidates = [
    path.join(REPO_ROOT, 'webui', 'node_modules', 'playwright'),
    'playwright',
  ];
  const tried = [];
  for (const candidate of candidates) {
    try {
      const mod = require(candidate);
      let version = null;
      try {
        version = require(path.join(candidate, 'package.json')).version;
      } catch { /* 拿不到版本号不影响取证 */ }
      return { chromium: mod.chromium, source: candidate, version };
    } catch (err) {
      tried.push(`${candidate}（${err && err.code ? err.code : (err && err.message) || err}）`);
    }
  }
  const error = new Error(`Playwright 不可用：${tried.join('；')}`);
  error.code = 'PLAYWRIGHT_MISSING';
  error.tried = tried;
  throw error;
}

/* ---------- 结果登记 ---------- */

const checks = [];

/* sub：读数可用时按判据给 true/false；读数缺失（探针没跑成）时给 undefined → UNVERIFIED。 */
function sub(name, reading, predicate, note) {
  return {
    name,
    ok: isUsable(reading) ? Boolean(predicate(reading)) : undefined,
    reading: reading === undefined ? null : reading,
    note: note || '',
  };
}

function record(id, title, subs, detail) {
  const failed = subs.filter((s) => s.ok === false);
  const missing = subs.filter((s) => s.ok === undefined);
  let status = 'PASS';
  if (failed.length) status = 'FAIL';
  else if (missing.length) status = 'UNVERIFIED';
  checks.push({
    id,
    title,
    status,
    detail: detail || '',
    subs: subs.map((s) => ({
      name: s.name,
      ok: s.ok === undefined ? null : s.ok,
      reading: s.reading === undefined ? null : s.reading,
      note: s.note || '',
    })),
  });
  console.log(`[${status}] ${id} · ${title}`);
  if (detail) console.log(`    说明：${detail}`);
  for (const s of subs) {
    const mark = s.ok === true ? '成立' : s.ok === false ? '不成立' : '未验证';
    console.log(`    · ${s.name}：${mark}；读数 ${fmt(s.reading)}`);
    if (s.note) console.log(`      备注：${s.note}`);
  }
  return status;
}

/* ---------- 离线站点夹具（route fulfill，不联网） ---------- */

const ADMIN_HTML = `<!doctype html>
<html lang="zh-CN">
<head><meta charset="utf-8"><title>探针管理台</title></head>
<body>
<h1>探针管理台（离线 fulfill）</h1>
<a id="probe-link" href="/account">个人中心</a>
</body>
</html>`;

const SITE_HTML = `<!doctype html>
<html lang="zh-CN">
<head><meta charset="utf-8"><title>探针站点页</title></head>
<body>
<h1>探针站点页（离线 fulfill）</h1>
<a id="probe-link" href="/">首页</a>
</body>
</html>`;

const json = (status, data) => ({
  status,
  contentType: 'application/json; charset=utf-8',
  body: JSON.stringify(data),
});

function siteResponse(url) {
  const p = url.pathname;
  if (p === '/favicon.ico') return { status: 204, contentType: 'text/plain', body: '' };
  if (p === '/admin' || p === '/admin/') {
    return { status: 200, contentType: 'text/html; charset=utf-8', body: ADMIN_HTML };
  }
  if (p === '/api/superbrain/status') {
    return json(200, {
      kill_switch: { mode: 'auto', defense_stopped: false },
      alerts_unacknowledged: 0,
      abnormal_timeline: 0,
      due_escalations: 0,
    });
  }
  if (p === '/api/superbrain/alerts') return json(200, { alerts: [], due_escalations: [] });
  if (p === '/api/version') {
    return json(200, { version: '0.0.0-probe', commit_sha: 'probe0000000', build_time: '2026-12-14T00:00:00+08:00' });
  }
  if (p === '/api/superbrain/user/state') {
    return json(200, { ok: true, probe: 'assistant-user-state', history: [] });
  }
  if (p === '/api/admin/session') return json(200, { csrf_token: 'probe-csrf' });
  if (p === '/account' || p === '/') {
    return { status: 200, contentType: 'text/html; charset=utf-8', body: SITE_HTML };
  }
  return json(404, { detail: 'probe-404' });
}

async function installRoutes(state, context) {
  const stats = { intercepted: 0, byPath: {}, blocked: [] };
  state.routes = stats;
  const handler = async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    stats.intercepted += 1;
    if (url.hostname !== SITE_HOST) {
      stats.blocked.push({ url: request.url(), resourceType: request.resourceType() });
      try {
        await route.abort('blockedbyclient');
      } catch { /* 路由已失效 */ }
      return;
    }
    const key = `${url.pathname}${url.search ? '?' + url.search : ''}`;
    stats.byPath[key] = (stats.byPath[key] || 0) + 1;
    const res = siteResponse(url);
    try {
      await route.fulfill({
        status: res.status,
        contentType: res.contentType,
        headers: { 'cache-control': 'no-store' },
        body: res.body,
      });
    } catch { /* 路由已失效 */ }
  };
  await withTimeout(context.route(/^https?:\/\//, handler), 10000, '注册离线路由');
}

/* ---------- 浏览器级 CDP：启动期从出生捕获 ---------- */

/* 端口传 0 时由浏览器自选，避免抢端口；真实端口与 ws 路径由 Chrome 写进 user-data-dir。 */
async function readDevToolsActivePort(userDataDir) {
  const file = path.join(userDataDir, 'DevToolsActivePort');
  for (let i = 0; i < 300; i += 1) {
    try {
      const lines = fs.readFileSync(file, 'utf8').trim().split(/\r?\n/);
      if (lines.length >= 2 && Number(lines[0]) > 0) {
        return { port: Number(lines[0]), wsPath: lines[1] };
      }
    } catch { /* 浏览器还没写出来 */ }
    await sleep(100);
  }
  throw new Error('30 秒内没等到 DevToolsActivePort（浏览器级 CDP 端口未知）');
}

/* 自建 flatten 连接：Playwright 的 CDPSession 只能给自身会话发命令，
 * 没法给自动附加出来的子会话发命令，所以启动期取证必须自己握一条 WebSocket。 */
async function openBrowserCdp(url) {
  const ws = new WebSocket(url);
  await new Promise((resolve, reject) => {
    const onOpen = () => { ws.removeEventListener('error', onError); resolve(); };
    const onError = () => { ws.removeEventListener('open', onOpen); reject(new Error(`连不上浏览器级 CDP：${url}`)); };
    ws.addEventListener('open', onOpen, { once: true });
    ws.addEventListener('error', onError, { once: true });
  });

  let nextId = 0;
  const pending = new Map();
  const listeners = new Set();

  ws.addEventListener('message', (ev) => {
    let msg = null;
    try { msg = JSON.parse(ev.data); } catch { return; }
    if (msg.id !== undefined) {
      const entry = pending.get(msg.id);
      if (!entry) return;
      pending.delete(msg.id);
      if (msg.error) entry.reject(new Error(`${entry.method}：${msg.error.message}`));
      else entry.resolve(msg.result);
      return;
    }
    for (const listener of listeners) listener(msg);
  });
  ws.addEventListener('close', () => {
    for (const entry of pending.values()) {
      entry.reject(new Error(`${entry.method}：浏览器级 CDP 连接已关闭`));
    }
    pending.clear();
  });

  const send = (method, params = {}, sessionId) => {
    const promise = new Promise((resolve, reject) => {
      const id = ++nextId;
      pending.set(id, { resolve, reject, method });
      const payload = { id, method, params };
      if (sessionId) payload.sessionId = sessionId;
      try {
        ws.send(JSON.stringify(payload));
      } catch (err) {
        pending.delete(id);
        reject(err);
      }
    });
    promise.catch(() => { /* 迟到的失败由调用方的 try/catch 接管 */ });
    return promise;
  };

  return {
    send,
    onEvent(listener) { listeners.add(listener); },
    close() { try { ws.close(); } catch { /* 已经关了 */ } },
  };
}

/* 启动期取证器：先挂监听，再加载扩展 —— service worker 一定在监听之后创建，
 * 且在执行任何脚本之前处于暂停态，所以启动期控制台从出生起完整。 */
async function startStartupRecorder(state, context, userDataDir) {
  const active = await readDevToolsActivePort(userDataDir);
  const cdp = await openBrowserCdp(`ws://127.0.0.1:${active.port}${active.wsPath}`);
  const sessions = new Map();

  const pushMessage = (rec, entry) => {
    state.console.push({
      scope: 'sw', ext: state.key, gen: rec.gen, phase: state.phase, via: 'cdp', ...entry,
    });
  };

  cdp.onEvent((msg) => {
    if (msg.method === 'Target.attachedToTarget') {
      const { targetInfo, sessionId, waitingForDebugger } = msg.params;
      const rec = {
        sessionId,
        gen: (state.generation += 1),
        type: targetInfo.type,
        url: targetInfo.url,
        targetId: targetInfo.targetId,
        waitingForDebugger: waitingForDebugger === true,
        runtimeEnabled: false,
        logEnabled: false,
        resumed: false,
      };
      sessions.set(sessionId, rec);
      /* 顺序固定：先开监听再放行；非 service worker 的目标也必须放行，否则页面会一直卡在暂停态。 */
      void (async () => {
        if (targetInfo.type === 'service_worker') {
          try { await cdp.send('Runtime.enable', {}, sessionId); rec.runtimeEnabled = true; }
          catch (err) { state.errors.push(`Runtime.enable 失败：${String((err && err.message) || err)}`); }
          try { await cdp.send('Log.enable', {}, sessionId); rec.logEnabled = true; }
          catch (err) { state.errors.push(`Log.enable 失败：${String((err && err.message) || err)}`); }
        }
        try { await cdp.send('Runtime.runIfWaitingForDebugger', {}, sessionId); rec.resumed = true; }
        catch (err) {
          state.errors.push(`Runtime.runIfWaitingForDebugger 失败：${String((err && err.message) || err)}`);
        }
      })();
      return;
    }
    const rec = sessions.get(msg.sessionId);
    if (!rec || rec.type !== 'service_worker') return;
    if (msg.method === 'Runtime.consoleAPICalled') {
      const text = (msg.params.args || [])
        .map((a) => (a.value !== undefined ? String(a.value) : (a.description || a.type)))
        .join(' ');
      pushMessage(rec, { type: msg.params.type, text });
    } else if (msg.method === 'Runtime.exceptionThrown') {
      const details = msg.params.exceptionDetails || {};
      const description = details.exception && details.exception.description;
      pushMessage(rec, { type: 'pageerror', text: description || details.text || '未知异常' });
    } else if (msg.method === 'Log.entryAdded') {
      const entry = msg.params.entry || {};
      pushMessage(rec, { type: entry.level, text: entry.text || '', source: entry.source || null });
    }
  });

  await cdp.send('Target.setAutoAttach', { autoAttach: true, waitForDebuggerOnStart: true, flatten: true });

  return {
    sessions,
    /* 加载扩展走 Playwright 的浏览器级会话（pipe）：`Extensions` 域只在 pipe 连接上可用。 */
    async loadUnpacked(dir) {
      const browser = context.browser();
      if (!browser) throw new Error('context.browser() 为 null，拿不到 pipe 上的浏览器级 CDP 会话');
      const pipe = await browser.newBrowserCDPSession();
      try {
        return await pipe.send('Extensions.loadUnpacked', { path: dir });
      } finally {
        await pipe.detach().catch(() => {});
      }
    },
    close() { cdp.close(); },
  };
}

/* 初始 service worker 的那一代：从出生起监听的证据就在这条记录里。 */
function findBirthRecord(recorder, extId) {
  const prefix = extId ? `chrome-extension://${extId}/` : 'chrome-extension://';
  for (const rec of recorder.sessions.values()) {
    if (rec.type === 'service_worker' && rec.url.indexOf(prefix) === 0) return rec;
  }
  return null;
}

/* ---------- service worker / 页面辅助 ---------- */

async function waitForServiceWorker(context, timeout) {
  const existing = context.serviceWorkers()[0];
  if (existing) return existing;
  try {
    return await context.waitForEvent('serviceworker', { timeout });
  } catch {
    return null;
  }
}

async function swEval(worker, fn, arg, timeoutMs = 15000) {
  try {
    const value = await withTimeout(worker.evaluate(fn, arg), timeoutMs, 'service worker 求值');
    return { ok: true, value };
  } catch (err) {
    return { ok: false, error: String((err && err.message) || err) };
  }
}

async function pageEval(page, fn, arg, timeoutMs = 15000) {
  try {
    const value = await withTimeout(page.evaluate(fn, arg), timeoutMs, '页面求值');
    return { ok: true, value };
  } catch (err) {
    return { ok: false, error: String((err && err.message) || err) };
  }
}

/* 扩展没被加载时的诊断：读 chrome://extensions 的真实状态，并用 CDP 取浏览器给的报错文本。 */
async function diagnoseLoad(state, context, extDir, options = {}) {
  const out = { extensionsPage: null, cdpLoadUnpacked: null };
  let present = false;
  try {
    const page = await context.newPage();
    await withTimeout(page.goto('chrome://extensions/'), 20000, '打开 chrome://extensions');
    const info = await pageEval(page, async () => {
      const list = await chrome.developerPrivate.getExtensionsInfo();
      return list.map((e) => ({
        id: e.id,
        name: e.name,
        state: e.state,
        location: e.location,
        manifestErrors: (e.manifestErrors || []).map((x) => x.message),
        runtimeErrors: (e.runtimeErrors || []).map((x) => ({ message: x.message, severity: x.severity })),
      }));
    });
    out.extensionsPage = info.ok ? info.value : probeError(info.error);
    present = Array.isArray(out.extensionsPage) && out.extensionsPage.length > 0;
    await page.close().catch(() => {});
  } catch (err) {
    out.extensionsPage = probeError(String((err && err.message) || err));
  }

  /* 只有确认「扩展不在 chrome://extensions 里」才调 CDP，避免诊断调用自己把扩展装上。 */
  if (!present) {
    if (options.cdpLoadAlreadyTried) {
      out.cdpLoadUnpacked = { skipped: '本轮已用 Extensions.loadUnpacked 加载过，不重复调用' };
    } else {
      try {
        const browser = context.browser();
        if (!browser) {
          out.cdpLoadUnpacked = probeError('context.browser() 为 null，拿不到浏览器级 CDP 会话');
        } else {
          const cdp = await withTimeout(browser.newBrowserCDPSession(), 15000, '建立浏览器级 CDP 会话');
          try {
            const res = await withTimeout(
              cdp.send('Extensions.loadUnpacked', { path: extDir }),
              20000,
              'Extensions.loadUnpacked（诊断）',
            );
            out.cdpLoadUnpacked = { ok: true, result: res };
          } catch (err) {
            out.cdpLoadUnpacked = { ok: false, error: String((err && err.message) || err) };
          }
          await cdp.detach().catch(() => {});
        }
      } catch (err) {
        out.cdpLoadUnpacked = probeError(String((err && err.message) || err));
      }
    }
  } else {
    out.cdpLoadUnpacked = { skipped: '扩展已在 chrome://extensions 里，不重复调用' };
  }
  out.extensionPresentInExtensionsPage = present;
  return out;
}

async function openPage(state, context, url, label) {
  const page = await context.newPage();
  const entry = { label, url, console: [], pageErrors: [] };
  page.on('console', (msg) => {
    let location = '';
    try { location = (msg.location() && msg.location().url) || ''; } catch { location = ''; }
    const rec = {
      scope: 'page', ext: state.key, page: label, phase: state.phase,
      type: msg.type(), text: msg.text(), location,
    };
    entry.console.push(rec);
    state.console.push(rec);
  });
  page.on('pageerror', (err) => {
    const rec = {
      scope: 'page', ext: state.key, page: label, phase: state.phase,
      type: 'pageerror', text: String((err && err.message) || err), location: '',
    };
    entry.pageErrors.push(rec);
    state.console.push(rec);
  });
  await withTimeout(page.goto(url, { waitUntil: 'domcontentloaded' }), 45000, `打开页面 ${url}`);
  state.pages.push(entry);
  return { page, entry };
}

/* chrome.windows.create 开出来的窗口不走 openPage，单独挂监听并登记。 */
function attachPageRecorder(state, page, label, url) {
  const entry = { label, url, console: [], pageErrors: [] };
  page.on('console', (msg) => {
    let location = '';
    try { location = (msg.location() && msg.location().url) || ''; } catch { location = ''; }
    const rec = {
      scope: 'page', ext: state.key, page: label, phase: state.phase,
      type: msg.type(), text: msg.text(), location,
    };
    entry.console.push(rec);
    state.console.push(rec);
  });
  page.on('pageerror', (err) => {
    const rec = {
      scope: 'page', ext: state.key, page: label, phase: state.phase,
      type: 'pageerror', text: String((err && err.message) || err), location: '',
    };
    entry.pageErrors.push(rec);
    state.console.push(rec);
  });
  state.pages.push(entry);
  return entry;
}

/* 把某个页面在某个阶段的控制台读数分类：未捕获异常 / 控制台 error（含资源 URL）。 */
function classifyErrors(state, label, phase) {
  const all = state.console.filter(
    (e) => e.scope === 'page' && e.page === label && e.phase === phase
      && (e.type === 'error' || e.type === 'pageerror'),
  );
  return {
    pageErrors: all.filter((e) => e.type === 'pageerror').map((e) => ({ type: e.type, text: e.text })),
    consoleErrors: all.filter((e) => e.type === 'error').map((e) => ({ text: e.text, url: e.location || '' })),
  };
}

function pageErrorsOf(state, label, phase) {
  return state.console.filter(
    (e) => e.scope === 'page' && e.page === label && e.phase === phase
      && (e.type === 'error' || e.type === 'pageerror'),
  );
}

/* ---------- 单个扩展的取证会话 ---------- */

async function runSession(chromium, ext) {
  const state = {
    key: ext.key,
    label: ext.label,
    dir: ext.dir,
    attempts: [],
    browserStarted: false,
    launched: false,
    extensionLoaded: false,
    launch: null,
    loadDiagnostics: null,
    generation: 0,
    phase: 'launch',
    console: [],
    pages: [],
    routes: null,
    errors: [],
    instrumentError: null,
    cdpLoad: null,
    startupSessions: [],
    sw: {
      started: false, url: null, extId: null, initialGen: null, initialFromBirth: false,
      startupCapture: null,
    },
    readings: {},
  };

  /* --- 拉起浏览器（不带 --load-extension），先挂监听再加载扩展 --- */
  let context = null;
  let recorder = null;
  for (const strategy of STRATEGIES) {
    progress(`${ext.key}：尝试启动策略「${strategy.name}」`);
    const userDataDir = fs.mkdtempSync(path.join(os.tmpdir(), `marguerite-ext-${ext.key}-`));
    const args = [
      '--no-first-run',
      '--no-default-browser-check',
      EXTENSION_DEBUG_ARG,
      REMOTE_DEBUG_ARG,
      OFFLINE_ARG,
    ];
    let attemptContext = null;
    let attemptRecorder = null;
    try {
      attemptContext = await withTimeout(
        chromium.launchPersistentContext(userDataDir, {
          ...strategy.options,
          headless: strategy.headless,
          args,
          ignoreDefaultArgs: IGNORED_DEFAULT_ARGS,
        }),
        120000,
        `拉起浏览器（${strategy.name}）`,
      );
      state.browserStarted = true;
      state.phase = 'launch';
      await installRoutes(state, attemptContext);
      progress(`${ext.key}：浏览器已拉起、离线路由已注册，先挂浏览器级 CDP 监听`);

      try {
        attemptRecorder = await withTimeout(
          startStartupRecorder(state, attemptContext, userDataDir),
          30000,
          '挂浏览器级 CDP 自动附加监听',
        );
      } catch (err) {
        state.instrumentError = `挂浏览器级 CDP 监听失败：${String((err && err.message) || err)}`;
        throw err;
      }

      progress(`${ext.key}：监听已就绪，开始加载扩展（Extensions.loadUnpacked）`);
      let loadResult = null;
      try {
        loadResult = await withTimeout(
          attemptRecorder.loadUnpacked(ext.dir),
          30000,
          'Extensions.loadUnpacked',
        );
      } catch (err) {
        const text = String((err && err.message) || err);
        state.cdpLoad = { ok: false, error: text };
        state.loadDiagnostics = { cdpLoadUnpacked: { ok: false, error: text } };
        const failure = new Error(`浏览器拒绝了 Extensions.loadUnpacked：${text}`);
        failure.extensionNotLoaded = true;
        throw failure;
      }
      state.cdpLoad = { ok: true, id: loadResult && loadResult.id ? loadResult.id : null };

      const sw = await waitForServiceWorker(attemptContext, 30000);
      if (!sw) {
        const diag = await diagnoseLoad(state, attemptContext, ext.dir, { cdpLoadAlreadyTried: true });
        state.loadDiagnostics = diag;
        const present = diag.extensionPresentInExtensionsPage === true;
        const err = new Error(
          `30 秒内没有出现扩展 service worker（chrome://extensions 里${present ? '有' : '没有'}该扩展）`,
        );
        err.extensionNotLoaded = !present;
        throw err;
      }
      state.attempts.push({ strategy: strategy.name, headless: strategy.headless, args, userDataDir, ok: true });
      context = attemptContext;
      recorder = attemptRecorder;
      state.launched = true;
      state.extensionLoaded = true;
      state.launch = { strategy: strategy.name, headless: strategy.headless, args, userDataDir };
      break;
    } catch (err) {
      progress(`${ext.key}：策略失败 —— ${String((err && err.message) || err)}`);
      state.attempts.push({
        strategy: strategy.name,
        headless: strategy.headless,
        args,
        userDataDir,
        ok: false,
        error: String((err && err.message) || err),
        extensionNotLoaded: Boolean(err && err.extensionNotLoaded),
      });
      if (attemptRecorder) attemptRecorder.close();
      if (attemptContext) {
        try { await withTimeout(attemptContext.close(), 15000, '关闭失败的上下文'); } catch { /* 已经关了 */ }
      }
      if (err && err.extensionNotLoaded) {
        progress(`${ext.key}：扩展根本没被浏览器接受（manifest 层面），换启动方式也救不了，其余策略不再重试`);
        break;
      }
    }
  }

  if (!context) return state;

  try {
    /* --- 浏览器版本读数 --- */
    const probePage = context.pages()[0] || await context.newPage();
    try {
      const cdp = await withTimeout(context.newCDPSession(probePage), 15000, '建立 CDP 会话');
      const ver = await withTimeout(cdp.send('Browser.getVersion'), 15000, 'Browser.getVersion');
      state.readings.browser = {
        product: ver.product,
        revision: ver.revision,
        userAgent: ver.userAgent,
        jsVersion: ver.jsVersion,
      };
      await cdp.detach().catch(() => {});
    } catch (err) {
      const ua = await pageEval(probePage, () => navigator.userAgent);
      state.readings.browser = {
        userAgent: ua.ok ? ua.value : null,
        cdpError: String((err && err.message) || err),
      };
    }
    progress(`${ext.key}：浏览器版本 ${fmt(state.readings.browser.product || state.readings.browser.userAgent)}`);

    /* --- service worker 读数 --- */
    const worker = await waitForServiceWorker(context, 30000);
    if (!worker) throw new Error('扩展 service worker 不可用');
    state.sw.started = true;
    state.sw.url = worker.url();
    const idMatch = /^chrome-extension:\/\/([a-p]{32})\//.exec(state.sw.url || '');
    state.sw.extId = idMatch ? idMatch[1] : null;
    const birth = findBirthRecord(recorder, state.sw.extId);
    if (birth) {
      /* 放行是监听链的最后一步：等它落地，enable 标记才是最终值。 */
      const deadline = Date.now() + 10000;
      while (!birth.resumed && Date.now() < deadline) await sleep(50);
    }
    state.sw.initialGen = birth ? birth.gen : null;
    state.sw.initialFromBirth = Boolean(
      birth && birth.waitingForDebugger && birth.runtimeEnabled && birth.logEnabled && birth.resumed,
    );
    state.sw.startupCapture = birth ? {
      attachedWhileWaitingForDebugger: birth.waitingForDebugger,
      runtimeEnabledBeforeResume: birth.runtimeEnabled,
      logEnabledBeforeResume: birth.logEnabled,
      resumedAfterEnable: birth.resumed,
      cdpLoadId: state.cdpLoad && state.cdpLoad.id ? state.cdpLoad.id : null,
    } : null;
    state.readings.initialWorkerUrl = state.sw.url;
    progress(`${ext.key}：service worker 已就绪 ${state.sw.url}（监听从出生起=${state.sw.initialFromBirth}）`);

    /* 启动期要观察完整：等 boot() 落地后再切到取证阶段。 */
    if (ext.key === 'superbrain') {
      const deadline = Date.now() + 20000;
      let settled = false;
      while (Date.now() < deadline && !settled) {
        const r = await swEval(worker, async () => {
          const alarms = await chrome.alarms.getAll().catch(() => []);
          const cache = (await chrome.storage.local.get('sb.cache'))['sb.cache'];
          return {
            alarm: alarms.some((a) => a.name === 'sb-heartbeat'),
            cacheWritten: Boolean(cache && typeof cache === 'object'),
            connected: cache ? cache.connected : null,
            lastError: cache ? cache.lastError || null : null,
            lastOkAt: cache ? cache.lastOkAt || null : null,
          };
        });
        if (r.ok && r.value.alarm && r.value.cacheWritten) {
          state.readings.boot = r.value;
          settled = true;
          break;
        }
        await sleep(250);
      }
      if (!settled) state.readings.boot = probeError('20 秒内没等到心跳闹钟与状态缓存落地');
      await sleep(600);
    } else {
      await sleep(900);
    }

    const manifestRead = await swEval(worker, () => {
      const m = chrome.runtime.getManifest();
      return {
        id: chrome.runtime.id,
        name: m.name,
        version: m.version,
        manifestVersion: m.manifest_version,
      };
    });
    state.readings.swManifest = manifestRead.ok ? manifestRead.value : probeError(manifestRead.error);

    /* --- service worker 内取证（权限 / 存储 / 词条表） --- */
    state.phase = 'sw-probe';
    progress(`${ext.key}：service worker 内取证（权限 / 存储 / 词条表）`);

    const perms = await swEval(worker, async () => {
      const m = chrome.runtime.getManifest();
      const out = {
        manifestPermissions: m.permissions || [],
        manifestHostPermissions: m.host_permissions || [],
        manifestWebAccessibleResources: m.web_accessible_resources || null,
        api: {
          alarms: typeof chrome.alarms,
          notifications: typeof chrome.notifications,
          sidePanel: typeof chrome.sidePanel,
          storage: typeof chrome.storage,
          storageLocal: typeof (chrome.storage && chrome.storage.local),
          storageSession: typeof (chrome.storage && chrome.storage.session),
          tabs: typeof chrome.tabs,
        },
      };
      if (chrome.alarms) {
        try {
          await chrome.alarms.create('sb-probe-alarm', { delayInMinutes: 30 });
          const all = await chrome.alarms.getAll();
          out.alarmsCreated = all.some((a) => a.name === 'sb-probe-alarm');
          out.alarmsAll = all.map((a) => ({
            name: a.name,
            periodInMinutes: a.periodInMinutes === undefined ? null : a.periodInMinutes,
          }));
          await chrome.alarms.clear('sb-probe-alarm');
        } catch (err) {
          out.alarmsError = String((err && err.message) || err);
        }
      }
      if (chrome.notifications) {
        try {
          const id = await chrome.notifications.create('sb-probe-notification', {
            type: 'basic',
            iconUrl: chrome.runtime.getURL('icon/128.png'),
            title: '探针通知',
            message: '真实扩展运行时取证',
          });
          out.notificationsCreated = id;
          out.notificationsCreatedOk = true;
          if (id) await chrome.notifications.clear(id).catch(() => {});
        } catch (err) {
          out.notificationsCreatedOk = false;
          out.notificationsError = String((err && err.message) || err);
        }
      }
      if (chrome.sidePanel && chrome.sidePanel.getPanelBehavior) {
        try {
          out.sidePanelBehavior = await chrome.sidePanel.getPanelBehavior();
        } catch (err) {
          out.sidePanelError = String((err && err.message) || err);
        }
      }
      return out;
    });
    state.readings.permissions = perms.ok ? perms.value : probeError(perms.error);

    if (ext.key === 'superbrain') {
      const i18n = await swEval(worker, async () => {
        const out = {
          inServiceWorker: typeof document === 'undefined',
          importScriptsType: typeof importScripts,
          sbI18nType: typeof self.SB_I18N,
        };
        if (typeof self.SB_I18N === 'undefined') return out;
        const api = self.SB_I18N;
        out.storageKey = api.STORAGE_KEY;
        out.LANGS = api.LANGS;
        out.dictKeys = Object.keys(api.langs);
        out.zhKeyCount = Object.keys(api.langs.zh).length;
        out.enKeyCount = Object.keys(api.langs.en).length;
        out.zhAppName = api.langs.zh['app.name'];
        out.enAppName = api.langs.en['app.name'];
        await api.ready();
        out.langAfterReady = api.lang;
        out.tZh = api.t('state.connected');
        await api.setLang('en');
        out.langAfterSetEn = api.lang;
        out.tEn = api.t('state.connected');
        out.storedAfterSetEn = (await chrome.storage.local.get('sb.lang'))['sb.lang'];
        await api.setLang('zh');
        out.langAfterSetZh = api.lang;
        out.tBackZh = api.t('state.connected');
        out.storedAfterSetZh = (await chrome.storage.local.get('sb.lang'))['sb.lang'];
        out.misses = api.misses.slice(0, 10);
        return out;
      });
      state.readings.i18n = i18n.ok ? i18n.value : probeError(i18n.error);

      const storage = await swEval(worker, async () => {
        const out = {
          localType: typeof (chrome.storage && chrome.storage.local),
          sessionType: typeof (chrome.storage && chrome.storage.session),
        };
        if (!chrome.storage || !chrome.storage.local) return out;
        await chrome.storage.local.set({ 'sb.lang': 'en' });
        out.localWrite = 'en';
        out.localReadBack = (await chrome.storage.local.get('sb.lang'))['sb.lang'];
        await chrome.storage.local.set({ 'sb.lang': 'zh' });
        out.localReadBackAfterRestore = (await chrome.storage.local.get('sb.lang'))['sb.lang'];
        out.localKeys = Object.keys(await chrome.storage.local.get(null)).sort();
        if (chrome.storage.session) {
          await chrome.storage.session.set({ 'sb.sessionToken': 'probe-session-token' });
          out.sessionWrite = 'probe-session-token';
          out.sessionReadBack = (await chrome.storage.session.get('sb.sessionToken'))['sb.sessionToken'];
          out.sessionKeys = Object.keys(await chrome.storage.session.get(null)).sort();
          const onDisk = (await chrome.storage.local.get('sb.tokenLocal'))['sb.tokenLocal'];
          out.tokenLocalOnDisk = onDisk === undefined ? null : onDisk;
          await chrome.storage.session.remove('sb.sessionToken');
          const after = (await chrome.storage.session.get('sb.sessionToken'))['sb.sessionToken'];
          out.sessionAfterRemove = after === undefined ? null : after;
        }
        return out;
      });
      state.readings.storage = storage.ok ? storage.value : probeError(storage.error);

      /* 另起一次独立求值，证明读回的是存储本身而不是闭包里的残留。 */
      const reread = await swEval(worker, async () => (await chrome.storage.local.get('sb.lang'))['sb.lang']);
      state.readings.storageIndependentRead = reread.ok ? reread.value : probeError(reread.error);
    } else {
      state.readings.i18n = null;
      state.readings.storage = null;
      state.readings.storageIndependentRead = null;
    }

    /* --- 真实站点页面 + 内容脚本 --- */
    state.phase = 'page-inject';
    const pageUrl = ext.key === 'superbrain' ? ADMIN_URL : ACCOUNT_URL;
    const pageLabel = ext.key === 'superbrain' ? 'admin' : 'account';
    progress(`${ext.key}：打开真实站点页面 ${pageUrl}`);
    const { page, entry } = await openPage(state, context, pageUrl, pageLabel);

    if (ext.key === 'superbrain') {
      await page.waitForFunction(
        () => Boolean(document.getElementById('marguerite-superbrain-orb')),
        null,
        { timeout: 15000 },
      ).catch(() => {});
    }
    await sleep(600);

    const mainWorld = await pageEval(page, () => ({
      href: location.href,
      chromeType: typeof window.chrome,
      chromeRuntimeType: typeof (window.chrome && window.chrome.runtime),
      getUrlType: typeof (window.chrome && window.chrome.runtime && window.chrome.runtime.getURL),
      bridgeFlagInPageWorld: window['ma-bridge-ready'] === true,
      extensionUrlHits: (() => {
        const hits = [];
        document.querySelectorAll('*').forEach((el) => {
          ['src', 'href', 'data', 'poster', 'srcset', 'action'].forEach((attr) => {
            const v = el.getAttribute ? el.getAttribute(attr) : null;
            if (typeof v === 'string' && v.indexOf('chrome-extension://') === 0) {
              hits.push({ tag: el.tagName, attr, value: v });
            }
          });
        });
        return hits;
      })(),
      outerHtmlHasExtensionUrl: document.documentElement.outerHTML.indexOf('chrome-extension://') >= 0,
    }));
    state.readings.pageMainWorld = mainWorld.ok ? mainWorld.value : probeError(mainWorld.error);

    if (ext.key === 'superbrain') {
      const readWidget = () => {
        const host = document.getElementById('marguerite-superbrain-orb');
        if (!host) return { injected: false };
        const root = host.shadowRoot;
        if (!root) return { injected: true, shadowRoot: false };
        const wrap = root.getElementById('wrap');
        const name = root.getElementById('name');
        const sub = root.getElementById('sub');
        const img = root.getElementById('img');
        const dot = root.getElementById('dot');
        return {
          injected: true,
          shadowRoot: true,
          parentTag: host.parentElement ? host.parentElement.tagName : null,
          wrap: wrap ? {
            role: wrap.getAttribute('role'),
            tabIndex: wrap.tabIndex,
            title: wrap.title,
            ariaLabel: wrap.getAttribute('aria-label'),
          } : null,
          name: name ? name.textContent : null,
          sub: sub ? sub.textContent : null,
          dotClass: dot ? dot.className : null,
          imgSrc: img ? img.src : null,
          imgNaturalWidth: img ? img.naturalWidth : null,
          imgComplete: img ? img.complete : null,
        };
      };
      const readFocus = () => {
        const host = document.getElementById('marguerite-superbrain-orb');
        const docActive = document.activeElement;
        const inner = host && host.shadowRoot ? host.shadowRoot.activeElement : null;
        const out = {
          docActiveTag: docActive ? docActive.tagName : null,
          docActiveId: docActive ? docActive.id : null,
          hostFocused: docActive === host,
          innerId: inner ? inner.id : null,
        };
        if (inner) {
          const cs = getComputedStyle(inner);
          out.focusVisible = inner.matches(':focus-visible');
          out.outlineStyle = cs.outlineStyle;
          out.outlineWidth = cs.outlineWidth;
          out.outlineColor = cs.outlineColor;
          out.outlineOffset = cs.outlineOffset;
        }
        return out;
      };

      const w0 = await pageEval(page, readWidget);
      state.readings.widgetDefault = w0.ok ? w0.value : probeError(w0.error);

      /* 语言切换：写 chrome.storage.local 的 sb.lang，内容脚本靠
       * chrome.storage.onChanged 真实重画挂件。 */
      progress(`${ext.key}：写 sb.lang=en，看挂件是否靠 chrome.storage.onChanged 重画`);
      await swEval(worker, async (v) => { await chrome.storage.local.set({ 'sb.lang': v }); }, 'en');
      await page.waitForFunction(() => {
        const host = document.getElementById('marguerite-superbrain-orb');
        const root = host && host.shadowRoot;
        const name = root && root.getElementById('name');
        return Boolean(name && name.textContent === 'Superbrain');
      }, null, { timeout: 8000 }).catch(() => {});
      const w1 = await pageEval(page, readWidget);
      state.readings.widgetEnglish = w1.ok ? w1.value : probeError(w1.error);

      await swEval(worker, async (v) => { await chrome.storage.local.set({ 'sb.lang': v }); }, 'zh');
      await page.waitForFunction(() => {
        const host = document.getElementById('marguerite-superbrain-orb');
        const root = host && host.shadowRoot;
        const name = root && root.getElementById('name');
        return Boolean(name && name.textContent === '超脑');
      }, null, { timeout: 8000 }).catch(() => {});
      const w2 = await pageEval(page, readWidget);
      state.readings.widgetBackToChinese = w2.ok ? w2.value : probeError(w2.error);

      /* 键盘可达：真实 Tab 键，一格一格按到挂件上。 */
      progress(`${ext.key}：真实 Tab 键逐格按到挂件上`);
      await withTimeout(page.bringToFront(), 10000, '页面置前').catch(() => {});
      const focusTrail = [];
      let focusReading = null;
      for (let i = 1; i <= 12; i += 1) {
        await withTimeout(page.keyboard.press('Tab'), 10000, '按 Tab').catch(() => {});
        const r = await pageEval(page, readFocus);
        const value = r.ok ? r.value : { __error: r.error };
        focusTrail.push({
          presses: i,
          docActiveId: value.docActiveId === undefined ? null : value.docActiveId,
          innerId: value.innerId === undefined ? null : value.innerId,
        });
        focusReading = value;
        if (value.innerId === 'wrap') break;
      }
      state.readings.keyboard = {
        tabPresses: focusTrail.length,
        trail: focusTrail,
        reachedWidget: Boolean(focusReading && focusReading.innerId === 'wrap'),
        focus: focusReading,
      };
    }

    /* 内容脚本注入证明：从 service worker 用 chrome.tabs.sendMessage 让页面里的
     * 内容脚本真的同源 fetch 一次（离线 fulfill），拿回它的响应。 */
    progress(`${ext.key}：service worker → chrome.tabs.sendMessage → 内容脚本同源代跑`);
    const bridge = await swEval(worker, async ({ pattern, type }) => {
      const tabs = await chrome.tabs.query({ url: pattern });
      if (!tabs.length) return { ok: false, reason: '没有匹配的站点标签页', tabCount: 0 };
      const tab = tabs[0];
      try {
        const reply = await chrome.tabs.sendMessage(tab.id, { type });
        return { ok: true, tabId: tab.id, tabUrl: tab.url, reply };
      } catch (err) {
        return { ok: false, tabId: tab.id, tabUrl: tab.url, reason: String((err && err.message) || err) };
      }
    }, {
      pattern: ext.key === 'superbrain'
        ? `https://${SITE_HOST}/admin/*`
        : `https://${SITE_HOST}/*`,
      type: ext.key === 'superbrain' ? 'sb:page-status' : 'ma:state',
    });
    state.readings.bridge = bridge.ok ? bridge.value : probeError(bridge.error);

    state.readings.pageConsoleInject = {
      errors: pageErrorsOf(state, pageLabel, 'page-inject').map((e) => ({ type: e.type, text: e.text })),
      allMessages: entry.console.map((e) => ({ phase: e.phase, type: e.type, text: e.text })),
    };

    /* --- 探针：页面能不能拿到扩展资源（manifest 真实放行/拒绝） --- */
    state.phase = 'page-probe';
    progress(`${ext.key}：探针阶段（页面取扩展资源 / 权限范围）`);
    const extBase = `chrome-extension://${state.sw.extId}/`;
    const controlResource = 'icon/128.png';
    const control = await swEval(worker, async (p) => {
      try {
        const res = await fetch(chrome.runtime.getURL(p));
        const buf = await res.arrayBuffer();
        return { ok: res.ok, status: res.status, bytes: buf.byteLength };
      } catch (err) {
        return { ok: false, error: String((err && err.message) || err) };
      }
    }, controlResource);
    state.readings.extensionResourceControl = {
      context: 'service worker 内部（对照组：资源确实存在且可取）',
      resource: controlResource,
      result: control.ok ? control.value : probeError(control.error),
    };

    const pageFetch = async (targetPage, resource) => {
      const r = await pageEval(targetPage, async (u) => {
        try {
          const res = await fetch(u, { cache: 'no-store' });
          const buf = await res.arrayBuffer();
          return { ok: res.ok, status: res.status, bytes: buf.byteLength };
        } catch (err) {
          return { ok: false, error: String((err && err.message) || err) };
        }
      }, extBase + resource);
      return r.ok ? r.value : probeError(r.error);
    };

    /* 完整 URL 版探针：开了 use_dynamic_url 之后资源 URL 的主机名是每会话随机 UUID，
     * 不再是「扩展 ID + 资源路径」，所以不能走 extBase 拼接。 */
    const pageFetchUrl = async (targetPage, url) => {
      const r = await pageEval(targetPage, async (u) => {
        try {
          const res = await fetch(u, { cache: 'no-store' });
          const buf = await res.arrayBuffer();
          return { ok: res.ok, status: res.status, bytes: buf.byteLength };
        } catch (err) {
          return { ok: false, error: String((err && err.message) || err) };
        }
      }, url);
      return r.ok ? r.value : probeError(r.error);
    };

    state.readings.pageResourceProbe = {
      resource: controlResource,
      pageUrl,
      result: await pageFetch(page, controlResource),
    };

    if (ext.key === 'superbrain') {
      /* 管理员版：浏览器只接受站点根 match pattern（`/admin/*` 这类子路径写法会被判非法、
       * 整包拒载），所以真实约束是「matches = 站点根 + use_dynamic_url」：
       *   - 站点页面猜得到的静态路径（扩展 ID + 资源路径）必须被浏览器真实拒绝；
       *   - 只有 chrome.runtime.getURL 给出的动态 URL 能取到，而它只有注入到 /admin/* 的内容脚本拿得到。 */
      const warResource = 'media/mallow-idle.png';
      const adminProbe = await pageFetch(page, warResource);
      const { page: plainPage } = await openPage(state, context, ACCOUNT_URL, 'account');
      await sleep(300);
      const plainProbe = await pageFetch(plainPage, warResource);
      const dynamicRead = await swEval(worker, (p) => chrome.runtime.getURL(p), warResource);
      const dynamicUrl = dynamicRead.ok && typeof dynamicRead.value === 'string' ? dynamicRead.value : null;
      const dynamicAdmin = dynamicUrl ? await pageFetchUrl(page, dynamicUrl) : probeError('拿不到动态 URL');
      const dynamicPlain = dynamicUrl ? await pageFetchUrl(plainPage, dynamicUrl) : probeError('拿不到动态 URL');
      const permsReading = isUsable(state.readings.permissions) ? state.readings.permissions : {};
      const warEntry = Array.isArray(permsReading.manifestWebAccessibleResources)
        ? permsReading.manifestWebAccessibleResources[0]
        : null;
      state.readings.warScope = {
        resource: warResource,
        staticGuessUrl: extBase + warResource,
        manifestMatches: warEntry ? warEntry.matches || null : null,
        manifestUseDynamicUrl: warEntry ? warEntry.use_dynamic_url === true : null,
        staticGuess: {
          adminPage: { pageUrl: ADMIN_URL, result: adminProbe },
          nonAdminPage: { pageUrl: ACCOUNT_URL, result: plainProbe },
        },
        dynamicUrl: {
          url: dynamicUrl,
          adminPage: { pageUrl: ADMIN_URL, result: dynamicAdmin },
          nonAdminPage: { pageUrl: ACCOUNT_URL, result: dynamicPlain },
        },
        nonAdminPageConsoleErrors: pageErrorsOf(state, 'account', 'page-probe').map((e) => ({ type: e.type, text: e.text })),
      };
      await plainPage.close().catch(() => {});
    } else {
      state.readings.warScope = null;
    }
    state.readings.pageConsoleProbe = {
      errors: pageErrorsOf(state, pageLabel, 'page-probe').map((e) => ({ type: e.type, text: e.text })),
    };

    /* --- 真实扩展页面：工具栏弹窗 + 值班大屏（chrome.windows.create 真开出窗口） --- */
    if (ext.key === 'superbrain') {
      state.phase = 'ext-pages';
      progress(`${ext.key}：打开工具栏弹窗（真实扩展页面）`);
      const extBase = `chrome-extension://${state.sw.extId}/`;
      const { page: popupPage } = await openPage(state, context, `${extBase}popup.html`, 'popup');
      await sleep(1800);
      const popupRead = await pageEval(popupPage, () => {
        const node = (id) => document.getElementById(id);
        const action = node('actionBox');
        return {
          title: document.title,
          lamp: node('stateText') ? node('stateText').textContent : '',
          alert: node('alertBody') ? node('alertBody').textContent : '',
          entries: ['openSidepanel', 'openDashboard', 'openAdmin'].map((id) => Boolean(node(id))),
          actionState: action ? action.getAttribute('data-state') : null,
          actionApproval: action ? action.getAttribute('data-approval') : null,
          actionType: action ? action.getAttribute('data-type') : null,
          bodyLength: document.body.textContent.trim().length,
          misses: window.SB_I18N ? window.SB_I18N.misses.slice(0, 10) : null,
        };
      });
      state.readings.popup = {
        dom: popupRead.ok ? popupRead.value : probeError(popupRead.error),
        console: classifyErrors(state, 'popup', 'ext-pages'),
      };
      await popupPage.close().catch(() => {});

      progress(`${ext.key}：service worker 调 chrome.windows.create 真开出值班大屏窗口`);
      const dashPromise = context.waitForEvent('page', { timeout: 25000 }).catch(() => null);
      const created = await swEval(worker, async () => {
        try {
          const win = await chrome.windows.create({
            url: chrome.runtime.getURL('dashboard.html'),
            type: 'popup',
            width: 1180,
            height: 820,
          });
          return { ok: true, id: win && win.id, type: win && win.type };
        } catch (err) {
          return { ok: false, error: String((err && err.message) || err) };
        }
      });
      const dashPage = await dashPromise;
      let dashDom = probeError('chrome.windows.create 没有开出可观测的页面');
      let dashUrl = null;
      if (dashPage) {
        dashUrl = dashPage.url();
        attachPageRecorder(state, dashPage, 'dashboard', dashUrl);
        await sleep(2000);
        const read = await pageEval(dashPage, () => {
          const node = (id) => document.getElementById(id);
          const badge = node('contractBadge');
          return {
            title: document.title,
            tiles: document.querySelectorAll('#kpiTiles .tile').length,
            contractSource: badge ? badge.getAttribute('data-source') : null,
            contractText: badge ? badge.textContent : '',
            probesEmpty: Boolean(document.querySelector('#bodyProbes [data-empty]')),
            alertsEmpty: Boolean(document.querySelector('#bodyAlerts [data-empty]')),
            dueEmpty: Boolean(document.querySelector('#bodyDue [data-empty]')),
            emptyText: node('bodyProbes') ? node('bodyProbes').textContent : '',
            bodyLength: document.body.textContent.trim().length,
            misses: window.SB_I18N ? window.SB_I18N.misses.slice(0, 10) : null,
          };
        });
        dashDom = read.ok ? read.value : probeError(read.error);
      }
      state.readings.dashboardWindow = {
        created: created.ok ? created.value : probeError(created.error),
        url: dashUrl,
      };
      state.readings.dashboard = {
        dom: dashDom,
        console: classifyErrors(state, 'dashboard', 'ext-pages'),
      };
      state.readings.adminBridgeConsole = classifyErrors(state, pageLabel, 'ext-pages');
      if (dashPage) await dashPage.close().catch(() => {});

      progress(`${ext.key}：service worker 调 chrome.windows.create 真开出操控台窗口`);
      const hubPromise = context.waitForEvent('page', { timeout: 25000 }).catch(() => null);
      const hubCreated = await swEval(worker, async () => {
        try {
          const win = await chrome.windows.create({
            url: chrome.runtime.getURL('hub.html'),
            type: 'popup',
            width: 1280,
            height: 860,
          });
          return { ok: true, id: win && win.id, type: win && win.type };
        } catch (err) {
          return { ok: false, error: String((err && err.message) || err) };
        }
      });
      const hubPage = await hubPromise;
      let hubDom = probeError('chrome.windows.create 没有开出可观测的页面');
      let hubUrl = null;
      if (hubPage) {
        hubUrl = hubPage.url();
        attachPageRecorder(state, hubPage, 'hub', hubUrl);
        await sleep(2200);
        const read = await pageEval(hubPage, () => {
          const node = (id) => document.getElementById(id);
          const badge = node('contractBadge');
          return {
            title: document.title,
            contractSource: badge ? badge.getAttribute('data-source') : null,
            contractText: badge ? badge.textContent : '',
            cardsEmpty: ['bodyDefense', 'bodyEvidence', 'bodyModels']
              .filter((id) => Boolean(document.querySelector(`#${id} [data-empty]`))).length,
            actionRows: document.querySelectorAll('#actionList .hub__action').length,
            assistantHidden: node('asstBox') ? node('asstBox').hidden : null,
            bodyLength: document.body.textContent.trim().length,
            misses: window.SB_I18N ? window.SB_I18N.misses.slice(0, 10) : null,
          };
        });
        hubDom = read.ok ? read.value : probeError(read.error);
      }
      state.readings.hubWindow = {
        created: hubCreated.ok ? hubCreated.value : probeError(hubCreated.error),
        url: hubUrl,
      };
      state.readings.hub = {
        dom: hubDom,
        console: classifyErrors(state, 'hub', 'ext-pages'),
      };
      if (hubPage) await hubPage.close().catch(() => {});
    }

    await page.close().catch(() => {});
    progress(`${ext.key}：会话取证结束`);
  } catch (err) {
    state.errors.push(String((err && err.stack) || err));
    progress(`${ext.key}：会话中断 —— ${String((err && err.message) || err)}`);
  } finally {
    if (recorder) {
      state.startupSessions = Array.from(recorder.sessions.values()).map((rec) => ({
        gen: rec.gen,
        type: rec.type,
        url: rec.url,
        waitingForDebugger: rec.waitingForDebugger,
        runtimeEnabled: rec.runtimeEnabled,
        logEnabled: rec.logEnabled,
        resumed: rec.resumed,
      }));
      recorder.close();
    }
    try { await withTimeout(context.close(), 20000, '关闭上下文'); } catch { /* 已经关了 */ }
  }

  return state;
}

/* ---------- 六条事实的判定 ---------- */

/* 会话三态：浏览器没起来 / 监听挂不上（仪器错误）/ 浏览器起来了但扩展没被加载（真实缺陷）/ 可取证。 */
function sessionMode(st) {
  if (!st.browserStarted || st.instrumentError) return 'no-browser';
  if (!st.extensionLoaded) return 'not-loaded';
  return 'ready';
}

function startupReading(state) {
  if (!state.sw.initialFromBirth || state.sw.initialGen === null) return null;
  const all = state.console.filter(
    (e) => e.scope === 'sw' && e.phase === 'launch' && e.gen === state.sw.initialGen,
  );
  return {
    basis: '浏览器级 CDP 自动附加（waitForDebuggerOnStart）：service worker 在执行任何脚本前被暂停，'
      + 'Runtime / Log 在放行前已开启，所以启动期读数从出生起完整',
    workerGeneration: state.sw.initialGen,
    capture: state.sw.startupCapture,
    messages: all.map((e) => ({ type: e.type, text: e.text })),
    errors: all.filter((e) => e.type === 'error' || e.type === 'pageerror').map((e) => ({ type: e.type, text: e.text })),
  };
}

function buildChecks(sessions) {
  const a = sessions.assistant;
  const s = sessions.superbrain;

  /* 事实 1：真实加载 + service worker 启动 + 控制台零错误 */
  {
    const subs = [];
    for (const st of [a, s]) {
      const mode = sessionMode(st);
      if (mode === 'no-browser') {
        subs.push({
          name: `${st.key}：扩展在真实 Chromium 里加载成功`,
          ok: undefined,
          reading: { attempts: st.attempts, instrumentError: st.instrumentError },
          note: st.instrumentError
            ? `仪器错误：${st.instrumentError}`
            : '带扩展的浏览器起不来（仪器/环境问题），详见 attempts',
        });
        subs.push({
          name: `${st.key}：service worker 启动期控制台零错误`,
          ok: undefined,
          reading: null,
          note: '浏览器没起来，没有读数',
        });
        continue;
      }
      if (mode === 'not-loaded') {
        subs.push({
          name: `${st.key}：扩展在真实 Chromium 里加载成功（service worker 已启动）`,
          ok: false,
          reading: {
            strategy: st.launch ? st.launch.strategy : (st.attempts[st.attempts.length - 1] || {}).strategy,
            args: st.launch ? st.launch.args : (st.attempts[st.attempts.length - 1] || {}).args,
            attempts: st.attempts,
            loadDiagnostics: st.loadDiagnostics,
          },
          note: '浏览器起来了，但扩展根本没被加载：chrome://extensions 里没有它，'
            + 'CDP Extensions.loadUnpacked 给出浏览器侧的 manifest 报错文本',
        });
        subs.push({
          name: `${st.key}：service worker 启动期控制台零错误`,
          ok: undefined,
          reading: null,
          note: '扩展没被加载就没有 service worker，这一条无从取证',
        });
        continue;
      }
      const manifest = st.readings.swManifest;
      subs.push(sub(
        `${st.key}：扩展在真实 Chromium 里加载成功（service worker 已启动）`,
        manifest,
        (m) => st.sw.started === true && Boolean(m.id),
      ));
      subs[subs.length - 1].reading = {
        strategy: st.launch.strategy,
        headless: st.launch.headless,
        serviceWorkerUrl: st.sw.url,
        manifest,
      };

      const startup = startupReading(st);
      subs.push({
        name: `${st.key}：service worker 启动期控制台零错误（监听从出生起）`,
        ok: startup ? startup.errors.length === 0 : undefined,
        reading: startup ? {
          initialFromBirth: true,
          basis: startup.basis,
          workerGeneration: startup.workerGeneration,
          capture: startup.capture,
          startupMessages: startup.messages,
          startupErrorCount: startup.errors.length,
        } : {
          initialFromBirth: st.sw.initialFromBirth,
          capture: st.sw.startupCapture,
          launchPhaseMessages: st.console
            .filter((e) => e.scope === 'sw' && e.phase === 'launch')
            .map((e) => ({ gen: e.gen, type: e.type, text: e.text })),
        },
        note: startup
          ? '启动期报错以这一段为准'
          : 'service worker 没有在「暂停态 + Runtime/Log 已开」下被捕获，启动期读数不完整，只能算未验证',
      });
    }
    record('fact1', '两版扩展真实加载 + service worker 启动 + 控制台零错误', subs);
  }

  /* 事实 2：管理员版 importScripts("i18n.js") 在 service worker 里真的生效 */
  {
    const subs = [];
    const mode = sessionMode(s);
    if (mode !== 'ready') {
      const why = mode === 'no-browser' ? '浏览器起不来' : '扩展没被浏览器接受（见 fact1 的 loadDiagnostics）';
      subs.push({ name: 'service worker 里能读到 i18n 词条表', ok: undefined, reading: { attempts: s.attempts }, note: why });
      subs.push({ name: 'service worker 里能切换语言', ok: undefined, reading: null, note: why });
    } else {
      const i = s.readings.i18n;
      subs.push(sub(
        'service worker 上下文里 importScripts 生效并载入 SB_I18N',
        i,
        (v) => v.inServiceWorker === true && v.importScriptsType === 'function' && v.sbI18nType === 'object',
      ));
      subs.push(sub(
        '词条表可读（两种语言、key 集合对齐）',
        i,
        (v) => Array.isArray(v.dictKeys) && v.dictKeys.length === 2
          && v.zhKeyCount > 0 && v.zhKeyCount === v.enKeyCount,
      ));
      subs.push(sub(
        '语言切换能力生效（setLang → 词条随之变化并写回存储）',
        i,
        (v) => v.langAfterSetEn === 'en' && v.tEn !== v.tZh && v.storedAfterSetEn === 'en'
          && v.langAfterSetZh === 'zh' && v.tBackZh === v.tZh && v.storedAfterSetZh === 'zh',
      ));
    }
    record('fact2', '管理员版 service worker 的 importScripts("i18n.js") 真的生效', subs);
  }

  /* 事实 3：chrome.storage.local 写读 sb.lang + chrome.storage.session 可用 */
  {
    const subs = [];
    const mode = sessionMode(s);
    if (mode !== 'ready') {
      const why = mode === 'no-browser' ? '浏览器起不来' : '扩展没被浏览器接受（见 fact1 的 loadDiagnostics）';
      subs.push({ name: 'chrome.storage.local 写入并读回 sb.lang', ok: undefined, reading: { attempts: s.attempts }, note: why });
      subs.push({ name: 'chrome.storage.session 可用', ok: undefined, reading: null, note: why });
    } else {
      const st = s.readings.storage;
      const reread = s.readings.storageIndependentRead;
      subs.push({
        name: 'chrome.storage.local 写入并读回 sb.lang（另有一次独立求值复核）',
        ok: isUsable(st) && isUsable(reread)
          ? (st.localReadBack === 'en' && st.localReadBackAfterRestore === 'zh' && reread === 'zh')
          : undefined,
        reading: { storage: st, independentRead: reread },
      });
      subs.push(sub(
        'chrome.storage.session 可用（token 默认只存会话的存储层前提）',
        st,
        (v) => v.sessionType === 'object' && v.sessionReadBack === 'probe-session-token'
          && v.tokenLocalOnDisk === null,
      ));
    }
    record('fact3', 'chrome.storage.local 写读 sb.lang + chrome.storage.session 可用', subs);
  }

  /* 事实 4：manifest 权限实际放行/拒绝 */
  {
    const subs = [];
    const sMode = sessionMode(s);
    if (sMode !== 'ready') {
      const why = sMode === 'no-browser' ? '浏览器起不来' : '扩展没被浏览器接受（见 fact1 的 loadDiagnostics）';
      subs.push({ name: '管理员版 chrome.alarms / notifications / sidePanel / storage 存在', ok: undefined, reading: { attempts: s.attempts }, note: why });
      subs.push({ name: '管理员版 web_accessible_resources：matches 是站点根 + use_dynamic_url；猜得到的静态路径真实被拒', ok: undefined, reading: null, note: why });
    } else {
      const p = s.readings.permissions;
      subs.push(sub(
        '管理员版 chrome.alarms / notifications / sidePanel / storage 存在（并实调）',
        p,
        (v) => v.api.alarms === 'object' && v.api.notifications === 'object'
          && v.api.sidePanel === 'object' && v.api.storage === 'object',
      ));
      const war = s.readings.warScope;
      const warProbes = war ? [
        war.staticGuess && war.staticGuess.adminPage ? war.staticGuess.adminPage.result : null,
        war.staticGuess && war.staticGuess.nonAdminPage ? war.staticGuess.nonAdminPage.result : null,
        war.dynamicUrl && war.dynamicUrl.adminPage ? war.dynamicUrl.adminPage.result : null,
        war.dynamicUrl && war.dynamicUrl.nonAdminPage ? war.dynamicUrl.nonAdminPage.result : null,
      ] : [];
      const warUsable = warProbes.length === 4 && warProbes.every(isUsable);
      subs.push({
        name: '管理员版 web_accessible_resources：matches 是站点根 + use_dynamic_url；'
          + '猜得到的静态路径真实被拒，动态 URL 真实可取',
        ok: warUsable
          ? (Array.isArray(war.manifestMatches) && war.manifestMatches.length === 1
            && war.manifestMatches[0] === `https://${SITE_HOST}/*`
            && war.manifestUseDynamicUrl === true
            && war.staticGuess.adminPage.result.ok === false
            && war.staticGuess.nonAdminPage.result.ok === false
            && war.dynamicUrl.adminPage.result.ok === true
            && war.dynamicUrl.nonAdminPage.result.ok === true)
          : undefined,
        reading: war,
        note: '浏览器只接受站点根 match pattern（`/admin/*` 这类子路径写法判非法、整包拒载）；'
          + '静态路径两个页面都被拒才说明浏览器真的在按 manifest 把关；'
          + '动态 URL 两个站点页面都取得到，是「matches = 站点根」的真实暴露面 —— '
          + '能拿到它的只有注入到 /admin/* 的内容脚本',
      });
    }
    const aMode = sessionMode(a);
    if (aMode !== 'ready') {
      const why = aMode === 'no-browser' ? '浏览器起不来' : '扩展没被浏览器接受（见 fact1 的 loadDiagnostics）';
      subs.push({ name: '用户版没有 chrome.storage', ok: undefined, reading: { attempts: a.attempts }, note: why });
      subs.push({ name: '用户版没有 web_accessible_resources，页面取不到扩展资源', ok: undefined, reading: null, note: why });
    } else {
      const p = a.readings.permissions;
      subs.push(sub(
        '用户版没有 chrome.storage（Task 10 已移除该权限）',
        p,
        (v) => v.api.storage === 'undefined' && v.api.storageLocal === 'undefined',
      ));
      const mw = a.readings.pageMainWorld;
      subs.push(sub(
        '用户版没有 web_accessible_resources：页面里 chrome.runtime.getURL 不可用',
        mw,
        (v) => v.chromeRuntimeType === 'undefined' && v.getUrlType === 'undefined'
          && (!isUsable(p) || p.manifestWebAccessibleResources === null),
      ));
      const control = a.readings.extensionResourceControl;
      const probe = a.readings.pageResourceProbe;
      subs.push({
        name: '用户版页面真实取不到扩展资源（对照组：service worker 内部可取）',
        ok: isUsable(control) && isUsable(probe)
          ? (probe.result.ok === false && control.result.ok === true)
          : undefined,
        reading: { pageProbe: probe, control },
        note: '对照组成立才说明「取不到」是 manifest 拒绝，而不是资源不存在或探针坏了',
      });
    }
    record('fact4', 'manifest 权限实际放行/拒绝（浏览器侧，不是静态对账）', subs);
  }

  /* 事实 5：管理员版挂件在真实管理台页面注入 + i18n 切换 + 键盘可达 */
  {
    const subs = [];
    const mode = sessionMode(s);
    if (mode !== 'ready') {
      const why = mode === 'no-browser' ? '浏览器起不来' : '扩展没被浏览器接受（见 fact1 的 loadDiagnostics）';
      subs.push({ name: '挂件注入到真实管理台页面', ok: undefined, reading: { attempts: s.attempts }, note: why });
      subs.push({ name: '挂件 i18n 切换成立', ok: undefined, reading: null, note: why });
      subs.push({ name: '挂件键盘可达且有可见焦点环', ok: undefined, reading: null, note: why });
    } else {
      const w0 = s.readings.widgetDefault;
      const w1 = s.readings.widgetEnglish;
      const w2 = s.readings.widgetBackToChinese;
      subs.push(sub(
        '挂件注入到真实管理台页面（shadow DOM 打开）',
        w0,
        (v) => v.injected === true && v.shadowRoot === true && Boolean(v.wrap),
      ));
      subs.push({
        name: '挂件 i18n：默认中文 → sb.lang=en 变英文 → 写回 zh 变回中文',
        ok: isUsable(w0) && isUsable(w1) && isUsable(w2)
          ? (w0.name === '超脑' && w1.name === 'Superbrain'
            && Boolean(w1.wrap) && w1.wrap.title === 'Open duty console' && w2.name === '超脑')
          : undefined,
        reading: { default: w0, english: w1, backToChinese: w2 },
      });
      const kb = s.readings.keyboard;
      subs.push(sub(
        '键盘可达：真实 Tab 能到达挂件控件',
        kb,
        (v) => v.reachedWidget === true,
      ));
      subs.push(sub(
        '可见焦点环：outline 非 none 且宽度 ≥ 2px',
        kb,
        (v) => v.reachedWidget === true && Boolean(v.focus) && v.focus.outlineStyle !== 'none'
          && parseFloat(v.focus.outlineWidth) >= 2 && v.focus.focusVisible === true,
      ));
      subs.push(sub(
        '挂件头像来自扩展资源且真的加载成功',
        w0,
        (v) => typeof v.imgSrc === 'string'
          && v.imgSrc.indexOf('chrome-extension://') === 0
          && v.imgSrc.indexOf('/media/mallow-') > 0
          && v.imgNaturalWidth > 0,
        '头像必须真的解码出来（naturalWidth > 0），不能只是 src 写对了',
      ));
      subs.push(sub(
        '挂件头像走动态 URL（站点页面猜不到，不是「扩展 ID + 资源路径」）',
        w0,
        (v) => typeof v.imgSrc === 'string'
          && v.imgSrc.indexOf('chrome-extension://') === 0
          && Boolean(s.sw.extId)
          && v.imgSrc.indexOf(`chrome-extension://${s.sw.extId}/`) !== 0,
        'use_dynamic_url 生效时资源 URL 的主机名是每会话随机 UUID；'
          + '一旦退回静态路径，这条与 fact4 的静态探针会同时转红',
      ));
      const bridge = s.readings.bridge;
      subs.push(sub(
        '内容脚本同源代跑可用（service worker → chrome.tabs.sendMessage → 页面 fetch）',
        bridge,
        (v) => v.ok === true && Boolean(v.reply && v.reply.ok === true),
      ));
      const errs = s.readings.pageConsoleInject;
      subs.push(sub(
        '注入期页面控制台零 error / 零未捕获异常',
        errs,
        (v) => v.errors.length === 0,
      ));
    }
    record('fact5', '管理员版内容脚本挂件在真实管理台页面上注入成功 + i18n + 键盘可达', subs);
  }

  /* 事实 6：用户版内容脚本注入成功，且未向页面暴露任何扩展资源 */
  {
    const subs = [];
    const mode = sessionMode(a);
    if (mode !== 'ready') {
      const why = mode === 'no-browser' ? '浏览器起不来' : '扩展没被浏览器接受（见 fact1 的 loadDiagnostics）';
      subs.push({ name: '用户版内容脚本注入成功', ok: undefined, reading: { attempts: a.attempts }, note: why });
      subs.push({ name: '未向页面暴露任何扩展资源', ok: undefined, reading: null, note: why });
    } else {
      const bridge = a.readings.bridge;
      subs.push(sub(
        '用户版内容脚本注入成功（service worker → chrome.tabs.sendMessage → 页面同源 fetch）',
        bridge,
        (v) => v.ok === true && Boolean(v.reply && v.reply.ok === true),
      ));
      const mw = a.readings.pageMainWorld;
      subs.push(sub(
        '页面主世界拿不到 chrome.runtime / getURL',
        mw,
        (v) => v.chromeRuntimeType === 'undefined' && v.getUrlType === 'undefined',
        '内容脚本跑在隔离世界，ma-bridge-ready 标记本就不该出现在页面主世界',
      ));
      subs.push(sub(
        '页面 DOM 未引用任何 chrome-extension:// 资源',
        mw,
        (v) => Array.isArray(v.extensionUrlHits) && v.extensionUrlHits.length === 0
          && v.outerHtmlHasExtensionUrl === false,
      ));
      const control = a.readings.extensionResourceControl;
      const probe = a.readings.pageResourceProbe;
      subs.push({
        name: '页面真实取不到扩展资源（对照组：service worker 内部可取）',
        ok: isUsable(control) && isUsable(probe)
          ? (probe.result.ok === false && control.result.ok === true)
          : undefined,
        reading: { pageProbe: probe, control },
      });
      const errs = a.readings.pageConsoleInject;
      subs.push(sub(
        '注入期页面控制台零 error / 零未捕获异常',
        errs,
        (v) => v.errors.length === 0,
      ));
    }
    record('fact6', '用户版内容脚本在站点页面注入成功，且未向页面暴露任何扩展资源', subs);
  }

  /* 事实 7：工具栏弹窗 / 值班大屏 / 操控台在真实扩展运行时能打开，端点缺失时降级不白屏 */
  {
    const subs = [];
    const mode = sessionMode(s);
    if (mode !== 'ready') {
      const why = mode === 'no-browser' ? '浏览器起不来' : '扩展没被浏览器接受（见 fact1 的 loadDiagnostics）';
      subs.push({ name: '工具栏弹窗在真实扩展里加载并渲染', ok: undefined, reading: { attempts: s.attempts }, note: why });
      subs.push({ name: 'chrome.windows.create 真开出值班大屏窗口', ok: undefined, reading: null, note: why });
      subs.push({ name: '大屏渲染 + 契约端点缺失时降级不白屏', ok: undefined, reading: null, note: why });
      subs.push({ name: '弹窗与大屏页面无控制台错误', ok: undefined, reading: null, note: why });
      subs.push({ name: 'chrome.windows.create 真开出操控台窗口', ok: undefined, reading: null, note: why });
      subs.push({ name: '操控台渲染 + 快照端点缺失时降级不白屏', ok: undefined, reading: null, note: why });
      subs.push({ name: '操控台页面零未捕获异常', ok: undefined, reading: null, note: why });
    } else {
      const popup = s.readings.popup;
      const dash = s.readings.dashboard;
      const win = s.readings.dashboardWindow;
      subs.push(sub(
        '工具栏弹窗在真实扩展里加载并渲染（状态灯 / 告警 / 三个入口 / 一个动作）',
        popup ? popup.dom : null,
        (v) => v.bodyLength > 0 && v.entries.every(Boolean) && Boolean(v.lamp)
          && Boolean(v.alert) && Boolean(v.actionState),
      ));
      subs.push(sub(
        'chrome.windows.create 真开出值班大屏窗口（type=popup，URL 是 dashboard.html）',
        win,
        (v) => Boolean(v.created) && v.created.ok === true && v.created.type === 'popup'
          && typeof v.url === 'string' && v.url.endsWith('/dashboard.html'),
      ));
      subs.push(sub(
        '大屏渲染且契约端点缺失时降级不白屏（内置默认契约 + 时序「暂无数据」）',
        dash ? dash.dom : null,
        (v) => v.tiles === 6 && v.contractSource === 'builtin' && v.contractText.length > 0
          && v.probesEmpty && v.alertsEmpty && v.dueEmpty && v.bodyLength > 0,
      ));

      const popupConsole = popup ? popup.console : null;
      const dashConsole = dash ? dash.console : null;
      subs.push({
        name: '弹窗与大屏页面无未捕获异常、无控制台 error',
        ok: isUsable(popupConsole) && isUsable(dashConsole)
          ? (popupConsole.pageErrors.length === 0 && popupConsole.consoleErrors.length === 0
            && dashConsole.pageErrors.length === 0 && dashConsole.consoleErrors.length === 0)
          : undefined,
        reading: { popup: popupConsole, dashboard: dashConsole },
      });

      const hub = s.readings.hub;
      const hubWin = s.readings.hubWindow;
      subs.push(sub(
        'chrome.windows.create 真开出操控台窗口（type=popup，URL 是 hub.html）',
        hubWin,
        (v) => Boolean(v.created) && v.created.ok === true && v.created.type === 'popup'
          && typeof v.url === 'string' && v.url.endsWith('/hub.html'),
      ));
      subs.push(sub(
        '操控台渲染且快照端点缺失时降级不白屏（三张能力卡「暂无数据」+ 内置默认契约 + 动作台有行）',
        hub ? hub.dom : null,
        (v) => v.cardsEmpty === 3 && v.contractSource === 'builtin' && v.contractText.length > 0
          && v.actionRows > 0 && v.assistantHidden === true && v.bodyLength > 0
          && Array.isArray(v.misses) && v.misses.length === 0,
      ));

      const hubConsole = hub ? hub.console : null;
      const hubExpectedPaths = [
        '/api/superbrain/capabilities', '/api/superbrain/status/series',
        '/api/superbrain/defense/snapshot', '/api/superbrain/evidence/snapshot',
        '/api/superbrain/models/snapshot', '/api/superbrain/status',
        '/api/superbrain/extension/status', '/api/superbrain/alerts',
      ];
      subs.push({
        name: '操控台页面零未捕获异常，且只出现「离线夹具预期端点」这一类网络日志',
        ok: isUsable(hubConsole)
          ? (hubConsole.pageErrors.length === 0
            && hubConsole.consoleErrors.every((e) => /Failed to load resource/i.test(e.text)
              && hubExpectedPaths.some((path) => String(e.url).includes(path))))
          : undefined,
        reading: hubConsole,
        note: '离线夹具故意不提供契约 / 时序 / 三张快照端点，用来取证降级路径；除此之外任何 error / 未捕获异常都判红',
      });

      const adminBridge = s.readings.adminBridgeConsole;
      const expectedPaths = [
        '/api/superbrain/capabilities', '/api/superbrain/status/series',
        '/api/superbrain/defense/snapshot', '/api/superbrain/evidence/snapshot',
        '/api/superbrain/models/snapshot',
      ];
      subs.push({
        name: '管理台页面在取证阶段只出现「契约 / 时序端点 404」这一类预期网络日志',
        ok: isUsable(adminBridge)
          ? (adminBridge.pageErrors.length === 0
            && adminBridge.consoleErrors.every((e) => /Failed to load resource/i.test(e.text)
              && expectedPaths.some((p) => String(e.url).includes(p))))
          : undefined,
        reading: adminBridge,
        note: '离线夹具故意不提供契约 / 时序 / 三张快照端点，用来取证降级路径；除此之外任何 error / 未捕获异常都判红',
      });
    }
    record('fact7', '工具栏弹窗 / 值班大屏 / 操控台在真实扩展运行时能打开 + 端点缺失时降级不白屏', subs);
  }
}

/* ---------- 主流程 ---------- */

async function main() {
  const report = {
    task: 'Task 15 · 真实 Chrome 扩展运行时取证',
    generatedAt: new Date().toISOString(),
    env: {
      node: process.version,
      platform: `${process.platform} ${process.arch}`,
      cwd: process.cwd(),
      playwrightSource: null,
      playwrightVersion: null,
      offline: {
        siteFulfilledByRoute: `https://${SITE_HOST}/**`,
        otherHttpAborted: true,
        dnsBlackholeArg: OFFLINE_ARG,
        extensionSchemeIntercepted: false,
      },
      phaseLegend: PHASE_LEGEND,
    },
    sessions: {},
    checks,
    console: [],
    summary: null,
  };

  let chromium = null;
  let instrumentError = null;
  try {
    const pw = loadPlaywright();
    chromium = pw.chromium;
    report.env.playwrightSource = pw.source;
    report.env.playwrightVersion = pw.version;
    progress(`Playwright 来源 ${pw.source}（${pw.version}）`);
    if (typeof WebSocket !== 'function') {
      throw new Error('当前 Node 没有全局 WebSocket（需 Node ≥ 22），没法自建浏览器级 CDP 连接');
    }
  } catch (err) {
    instrumentError = String((err && err.message) || err);
    report.env.playwrightError = instrumentError;
    report.env.playwrightTried = (err && err.tried) || [];
  }

  const sessions = {};
  if (chromium) {
    for (const ext of EXTENSIONS) {
      sessions[ext.key] = await runSession(chromium, ext);
    }
  } else {
    for (const ext of EXTENSIONS) {
      sessions[ext.key] = {
        key: ext.key,
        label: ext.label,
        dir: ext.dir,
        attempts: [{ strategy: '未尝试', ok: false, error: instrumentError }],
        browserStarted: false,
        launched: false,
        extensionLoaded: false,
        launch: null,
        loadDiagnostics: null,
        generation: 0,
        phase: 'launch',
        console: [],
        pages: [],
        routes: null,
        errors: [],
        instrumentError: null,
        cdpLoad: null,
        startupSessions: [],
        sw: { started: false, initialGen: null, initialFromBirth: false, startupCapture: null },
        readings: {},
      };
    }
  }

  buildChecks(sessions);

  const pass = checks.filter((c) => c.status === 'PASS').length;
  const fail = checks.filter((c) => c.status === 'FAIL').length;
  const unverified = checks.filter((c) => c.status === 'UNVERIFIED').length;
  const browserNotStarted = EXTENSIONS
    .filter((ext) => !sessions[ext.key].browserStarted)
    .map((ext) => ext.key);
  const instrumentSessions = EXTENSIONS
    .filter((ext) => sessions[ext.key].instrumentError)
    .map((ext) => ext.key);
  const extensionNotLoaded = EXTENSIONS
    .filter((ext) => sessions[ext.key].browserStarted && !sessions[ext.key].extensionLoaded)
    .map((ext) => ext.key);

  let exitCode = 0;
  if (fail > 0) exitCode = 1;
  else if (instrumentError || browserNotStarted.length || instrumentSessions.length) exitCode = 2;
  else if (unverified > 0) exitCode = 3;

  for (const ext of EXTENSIONS) {
    const st = sessions[ext.key];
    report.sessions[ext.key] = {
      label: st.label,
      dir: path.relative(REPO_ROOT, st.dir).replace(/\\/g, '/'),
      browserStarted: st.browserStarted,
      extensionLoaded: st.extensionLoaded,
      launch: st.launch,
      attempts: st.attempts,
      loadDiagnostics: st.loadDiagnostics,
      instrumentError: st.instrumentError,
      cdpLoad: st.cdpLoad,
      startupSessions: st.startupSessions,
      serviceWorker: st.sw,
      readings: st.readings,
      routes: st.routes,
      errors: st.errors,
      pages: st.pages.map((p) => ({ label: p.label, url: p.url })),
    };
    report.console.push(...st.console);
  }

  report.summary = {
    total: checks.length,
    pass,
    fail,
    unverified,
    browserNotStarted,
    instrumentSessions,
    extensionNotLoaded,
    instrumentError,
    exitCode,
    note: '退出码：0 全 PASS / 1 有 FAIL / 2 仪器或环境错误 / 3 无 FAIL 但有 UNVERIFIED',
  };

  fs.mkdirSync(OUT_DIR, { recursive: true });
  fs.writeFileSync(REPORT_FILE, `${JSON.stringify(report, null, 2)}\n`, 'utf8');

  console.log(`[SUMMARY] total=${checks.length} pass=${pass} fail=${fail} unverified=${unverified} `
    + `browserNotStarted=${browserNotStarted.join(',') || 'none'} `
    + `extensionNotLoaded=${extensionNotLoaded.join(',') || 'none'} `
    + `instrumentError=${instrumentError || instrumentSessions.length ? 'yes' : 'no'} exitCode=${exitCode}`);
  console.log(`[REPORT] ${path.relative(REPO_ROOT, REPORT_FILE).replace(/\\/g, '/')}`);
  return exitCode;
}

main()
  .then((code) => {
    process.exitCode = code;
  })
  .catch((err) => {
    console.log(`[FAIL] 脚本自身崩溃：${String((err && err.stack) || err)}`);
    console.log('[SUMMARY] total=0 pass=0 fail=1 unverified=0 exitCode=2');
    process.exitCode = 2;
  });
