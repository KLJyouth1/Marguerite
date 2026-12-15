'use strict';
/* 扩展端到端夹具 · 共享库
 *
 * 给 extensions/assistant（用户版）与 extensions/superbrain（管理员版）的 DOM 夹具
 * 提供同一套页面内桩、同一套断言汇总口径与同一套退出码控制。
 *
 * 边界（先读再改）：
 *  - chrome.* 与 fetch 都是**页面内桩**，不是真实浏览器扩展运行时：
 *    不验证 service worker、清单权限、真实 cookie、真实跨源请求与 CSP。
 *  - 页面用 file:// 直接加载扩展的 sidepanel.html / options.html，
 *    相对资源（css / media）能加载，扩展 API 全部来自桩。
 *  - 任何断言失败、任何页面错误、任何外部网络请求都会让退出码非零。
 *  - 自证会红靠「注入故障桩数据」实现：产品代码在本任务里只读，
 *    所以故障注入等价于「实现回归」（例如 token 不再落盘）。
 */

const fs = require('fs');
const path = require('path');
const { pathToFileURL } = require('url');

const TESTS_DIR = path.resolve(__dirname, '..');
const EXT_DIR = path.resolve(TESTS_DIR, '..');
const REPO_ROOT = path.resolve(EXT_DIR, '..');
const OUT_DIR = path.join(TESTS_DIR, 'out');
const REPORT_MARK = '@@REPORT@@';

/* ---------- Playwright 依赖 ---------- */
/* 优先用仓库内 webui/node_modules/playwright（相对本文件解析，不写死本机绝对路径），
 * 失败再退回 require('playwright')。两者都拿不到时抛 PLAYWRIGHT_MISSING。 */
function loadPlaywright() {
  const candidates = [
    path.join(REPO_ROOT, 'webui', 'node_modules', 'playwright'),
    'playwright',
  ];
  const tried = [];
  for (const candidate of candidates) {
    try {
      const mod = require(candidate);
      return { chromium: mod.chromium, source: candidate };
    } catch (err) {
      tried.push(`${candidate}（${err && err.code ? err.code : err && err.message}）`);
    }
  }
  const error = new Error(`Playwright 不可用：${tried.join('；')}`);
  error.code = 'PLAYWRIGHT_MISSING';
  throw error;
}

function fileUrl(absPath) {
  return pathToFileURL(absPath).href;
}

function ensureOutDir() {
  fs.mkdirSync(OUT_DIR, { recursive: true });
  return OUT_DIR;
}

/* ---------- 页面内桩 ---------- */
/* 注意：本函数会被 Playwright 序列化后注入页面，**不得**引用外层作用域的任何变量。 */
function installStubs(opts) {
  const o = opts || {};
  const clone = (v) => JSON.parse(JSON.stringify(v === undefined ? null : v));
  const session = o.session || {};
  const local = o.local || {};
  const tabs = Array.isArray(o.tabs) ? o.tabs : [];
  const bridge = o.bridge || {};
  const routes = Array.isArray(o.routes) ? o.routes : [];
  const dropLocalSetKeys = Array.isArray(o.dropLocalSetKeys) ? o.dropLocalSetKeys : [];

  window.__store = { session, local };
  window.__fetches = [];
  window.__opened = [];
  window.__bridgeCalls = [];
  window.__messageListeners = [];
  window.__windows = [];
  window.__sidePanelOpens = [];

  const readBag = (bag, keys) => {
    if (keys === null || keys === undefined) return clone(bag);
    const list = Array.isArray(keys) ? keys : [keys];
    const out = {};
    list.forEach((k) => { if (k in bag) out[k] = clone(bag[k]); });
    return out;
  };

  const makeStore = (bag, isLocal) => ({
    get: async (keys) => readBag(bag, keys),
    set: async (obj) => {
      const next = clone(obj || {});
      // 故障注入：模拟「写入磁盘的那一步没了」（实现回归）。
      if (isLocal) dropLocalSetKeys.forEach((k) => { delete next[k]; });
      Object.assign(bag, next);
    },
    remove: async (keys) => {
      (Array.isArray(keys) ? keys : [keys]).forEach((k) => { delete bag[k]; });
    },
  });

  // 极简 match pattern：只支持 `*` 通配，够覆盖两版扩展用到的两种查询。
  const matchPattern = (pattern, url) => {
    const parts = String(pattern).split('*').map((p) => p.replace(/[.+?^${}()|[\]\\]/g, '\\$&'));
    return new RegExp(`^${parts.join('.*')}$`).test(String(url || ''));
  };

  window.chrome = {
    runtime: {
      getManifest: () => ({ version: o.manifestVersion || '0.0.0' }),
      lastError: null,
      sendMessage: (_msg, cb) => { if (typeof cb === 'function') cb({}); },
      getURL: (p) => p,
      onInstalled: { addListener: () => {} },
      onStartup: { addListener: () => {} },
      onMessage: { addListener: (fn) => { window.__messageListeners.push(fn); } },
    },
    storage: { session: makeStore(session, false), local: makeStore(local, true) },
    tabs: {
      // 两版调用风格不同：管理员版 await，助手版传回调，两种都支持。
      query: (info, cb) => {
        const q = info || {};
        let list = tabs.slice();
        if (typeof q.url === 'string') list = list.filter((t) => matchPattern(q.url, t.url));
        if (q.active === true) list = list.filter((t) => t.active === true);
        const out = clone(list);
        if (typeof cb === 'function') cb(out);
        return Promise.resolve(out);
      },
      sendMessage: (_tabId, message, cb) => {
        const msg = clone(message);
        window.__bridgeCalls.push(msg);
        const entry = bridge[msg && msg.type];
        const res = entry === undefined ? { ok: false, status: 0 } : clone(entry);
        if (typeof cb === 'function') cb(res);
        return Promise.resolve(res);
      },
      create: (props) => { window.__opened.push(props && props.url); },
    },
    sidePanel: {
      setPanelBehavior: async () => {},
      open: async (opts) => { window.__sidePanelOpens.push(clone(opts || {})); },
    },
    windows: {
      create: (props) => {
        window.__windows.push(clone(props || {}));
        return Promise.resolve({ id: 900 + window.__windows.length });
      },
      getCurrent: async () => ({ id: 1 }),
    },
    action: {
      onClicked: { addListener: () => {} },
      setBadgeText: async () => {},
      setBadgeBackgroundColor: async () => {},
    },
    alarms: { create: () => {}, onAlarm: { addListener: () => {} } },
    notifications: { create: () => {}, onClicked: { addListener: () => {} }, clear: () => {} },
  };

  // fetch 映射：按后缀命中，取最长后缀；命中不到一律 404（等于「接口不存在」）。
  window.fetch = async (url) => {
    const u = String(url);
    window.__fetches.push(u);
    const hits = routes
      .filter((r) => r && typeof r.suffix === 'string' && u.endsWith(r.suffix))
      .sort((a, b) => b.suffix.length - a.suffix.length);
    const route = hits[0];
    if (!route) return { ok: false, status: 404, json: async () => ({}) };
    const status = typeof route.status === 'number' ? route.status : 200;
    return {
      ok: status >= 200 && status < 300,
      status,
      json: async () => clone(route.body === undefined ? {} : route.body),
    };
  };
}

/* ---------- 断言汇总 ---------- */
function createReport(harnessName, meta) {
  const checks = [];
  const pageErrors = [];
  const report = {
    harness: harnessName,
    mutation: (meta && meta.mutation) || null,
    playwright: '',
    browser: '',
    checks,
    pageErrors,

    attachPage(page, label) {
      page.on('pageerror', (e) => pageErrors.push(`${label} pageerror: ${e.message}`));
      page.on('console', (m) => {
        if (m.type() === 'error') pageErrors.push(`${label} console: ${m.text()}`);
      });
    },

    record(name, ok, detail) {
      const pass = ok === true;
      checks.push({ name, ok: pass, detail: pass ? '' : String(detail === undefined ? '' : detail) });
      return pass;
    },

    /* 断言体抛异常也算失败（元素不存在 / 桩没给数据），不让夹具崩在半路。 */
    async expect(name, fn) {
      try {
        const ok = await fn();
        return report.record(name, ok === true, '断言结果为假');
      } catch (err) {
        return report.record(name, false, `执行异常：${err && err.message ? err.message : String(err)}`);
      }
    },

    expectEq(name, actual, expected) {
      const same = actual === expected || JSON.stringify(actual) === JSON.stringify(expected);
      return report.record(name, same, `实际=${JSON.stringify(actual)} 期望=${JSON.stringify(expected)}`);
    },

    async shot(page, fileName) {
      ensureOutDir();
      const target = path.join(OUT_DIR, fileName);
      await page.screenshot({ path: target });
      return target;
    },

    finalize() {
      const failed = checks.filter((c) => !c.ok);
      const payload = {
        harness: harnessName,
        mutation: report.mutation,
        total: checks.length,
        passed: checks.length - failed.length,
        failed: failed.length,
        failedNames: failed.map((c) => c.name),
        pageErrors,
        checks,
        playwright: report.playwright,
        browser: report.browser,
      };
      ensureOutDir();
      const file = path.join(
        OUT_DIR,
        `${harnessName}${report.mutation ? `.${report.mutation}` : ''}.report.json`,
      );
      fs.writeFileSync(file, `${JSON.stringify(payload, null, 2)}\n`, 'utf8');
      failed.forEach((c) => console.log(`[FAIL] ${c.name} :: ${c.detail}`));
      pageErrors.forEach((e) => console.log(`[FAIL] pageError :: ${e}`));
      const bad = failed.length > 0 || pageErrors.length > 0;
      console.log(
        `[${bad ? 'FAIL' : 'PASS'}] harness=${harnessName} mutation=${report.mutation || 'none'} ` +
        `assertions=${payload.passed}/${payload.total} pageErrors=${pageErrors.length} report=${file}`,
      );
      console.log(`${REPORT_MARK}${JSON.stringify(payload)}`);
      return bad ? 1 : 0;
    },
  };
  return report;
}

/* ---------- 驱动 ---------- */
/* def = { name, scenarios: [{ name, viewport?, build(), open(page), run(page, report) }],
 *         mutations: { 名称: { describe, expectRed, expectGreen, apply(scenarioName, stub) } } } */
async function runHarness(def, mutation) {
  const report = createReport(def.name, { mutation });
  const pw = loadPlaywright();
  report.playwright = pw.source;
  /* launchArgs 由各夹具按需声明（默认空数组）：管理员版的大屏 / 弹窗是 ES 模块，
   * file:// 下模块脚本要走同源，必须开 --allow-file-access-from-files 才加载得起来。 */
  const browser = await pw.chromium.launch({ headless: true, args: def.launchArgs || [] });
  report.browser = `chromium ${browser.version()}`;
  try {
    for (const scenario of def.scenarios) {
      const stub = typeof scenario.build === 'function' ? scenario.build() : {};
      const mut = mutation ? def.mutations[mutation] : null;
      if (mut && typeof mut.apply === 'function') mut.apply(scenario.name, stub);
      const page = await browser.newPage({ viewport: scenario.viewport || { width: 420, height: 900 } });
      report.attachPage(page, scenario.name);
      await page.addInitScript(installStubs, stub);
      try {
        await scenario.open(page);
        await scenario.run(page, report);
      } catch (err) {
        // 场景中途崩掉也要留痕并判红，不能让整个夹具静默退出 0。
        report.record(`${scenario.name}.scenarioAborted`, false,
          `场景中断：${err && err.message ? err.message : String(err)}`);
      }
      await page.close();
    }
  } finally {
    await browser.close();
  }
  return report.finalize();
}

/* ---------- 包内死文件（可达性分析） ---------- */
/* 判定口径：从 manifest 声明的入口出发，沿包内引用边求闭包，闭包之外的文件即死文件。
 *
 * 起点（manifest）：icons.*、action.default_popup / default_icon、side_panel.default_path、
 *   options_page、options_ui.page、background.service_worker、content_scripts[].js / .css、
 *   web_accessible_resources[].resources（`*` 通配按包内文件名展开），外加浏览器自己要读的
 *   manifest.json —— 它不是「谁也引用不到」的死文件。
 * 引用边（从每个可达文件的文本里抽）：
 *   HTML  src= / href=
 *   JS    import … from "…"、import "…"、import("…")、importScripts("…")、
 *         chrome.runtime.getURL("…")、new URL("…", import.meta.url)
 *   CSS   url(…)
 *   兜底  文本里任何「能解析成包内真实文件」的路径 token —— 用来接住间接引用
 *         （例如 content.js 的 FRAMES 表 + getURL(FRAMES[k])）。这条只会多认活文件、
 *         不会把活文件误判成死文件，所以永远朝保守方向偏。
 * 解析：前导 `/` 按包根（manifest 与 getURL / importScripts 都是包根相对）；其余先按
 *   「引用者所在目录」解析，解析不到再退回包根 —— 两条都试，同样是保守方向。
 *
 * 文件清单与文本都由调用方给（readText 对不存在的文件返回空串），所以可以在内存里
 * 用「现有文件 + 一个并不存在的合成文件」跑同一个检测器，证明它不是空转。 */
const REF_HTML_ATTR = /\b(?:src|href)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+))/gi;
const REF_CSS_URL = /\burl\(\s*(?:"([^"]*)"|'([^']*)'|([^)"'\s]+))\s*\)/gi;
const REF_IMPORT_FROM = /\bfrom\s*["']([^"']+)["']/g;
const REF_IMPORT_BARE = /\bimport\s*["']([^"']+)["']/g;
const REF_IMPORT_DYNAMIC = /\bimport\s*\(\s*["']([^"']+)["']\s*\)/g;
const REF_IMPORT_SCRIPTS = /\bimportScripts\s*\(\s*["']([^"']+)["']/g;
const REF_GET_URL = /\bgetURL\s*\(\s*["']([^"']+)["']\s*\)/g;
const REF_NEW_URL = /\bnew\s+URL\s*\(\s*["']([^"']+)["']\s*,\s*import\.meta\.url\s*\)/g;
const REF_PATH_TOKEN =
  /(?:[\w@.-]+\/)*[\w@.-]+\.(?:js|mjs|cjs|css|html|htm|json|png|jpe?g|gif|svg|webp|ico|md|woff2?|ttf|map)\b/g;

function listPackageFiles(dir) {
  const out = [];
  const walk = (current, rel) => {
    for (const entry of fs.readdirSync(current, { withFileTypes: true })) {
      const relPath = rel ? `${rel}/${entry.name}` : entry.name;
      const full = path.join(current, entry.name);
      if (entry.isDirectory()) walk(full, relPath);
      else if (entry.isFile()) out.push(relPath);
    }
  };
  walk(dir, '');
  return out.sort();
}

function readPackageText(dir) {
  return (rel) => {
    try {
      return fs.readFileSync(path.join(dir, rel), 'utf8');
    } catch (err) {
      return '';
    }
  };
}

function manifestEntryPaths(manifest) {
  const out = [];
  const push = (value) => { if (typeof value === 'string' && value) out.push(value); };
  const pushMap = (map) => { if (map && typeof map === 'object') Object.values(map).forEach(push); };
  const m = manifest || {};
  pushMap(m.icons);
  if (m.action) { push(m.action.default_popup); pushMap(m.action.default_icon); }
  if (m.side_panel) push(m.side_panel.default_path);
  push(m.options_page);
  if (m.options_ui) push(m.options_ui.page);
  if (m.background) push(m.background.service_worker);
  (m.content_scripts || []).forEach((cs) => {
    (cs.js || []).forEach(push);
    (cs.css || []).forEach(push);
  });
  (m.web_accessible_resources || []).forEach((war) => (war.resources || []).forEach(push));
  return out;
}

function expandEntryPath(pattern, fileSet) {
  if (!pattern.includes('*')) return fileSet.has(pattern) ? [pattern] : [];
  const source = pattern.split('*').map((p) => p.replace(/[.+?^${}()|[\]\\]/g, '\\$&')).join('.*');
  const re = new RegExp(`^${source}$`);
  return [...fileSet].filter((file) => re.test(file)).sort();
}

function extractReferenceEdges(rel, text) {
  const edges = [];
  const ext = path.posix.extname(rel).toLowerCase();
  const add = (ref, via) => { if (typeof ref === 'string' && ref.trim()) edges.push({ ref: ref.trim(), via }); };
  const each = (re, via, group) => {
    re.lastIndex = 0;
    let match = re.exec(text);
    while (match) {
      /* group === 0：整段匹配（路径 token 没有捕获组）；其余取第一个非空的捕获组。 */
      const value = group === 0
        ? match[0]
        : (match[1] !== undefined ? match[1] : match[2] !== undefined ? match[2] : match[3]);
      add(value, via);
      match = re.exec(text);
    }
  };
  if (ext === '.html' || ext === '.htm') each(REF_HTML_ATTR, 'html-src-href');
  if (ext === '.css') each(REF_CSS_URL, 'css-url');
  if (ext === '.js' || ext === '.mjs' || ext === '.cjs') {
    each(REF_IMPORT_FROM, 'js-import-from');
    each(REF_IMPORT_BARE, 'js-import-bare');
    each(REF_IMPORT_DYNAMIC, 'js-dynamic-import');
    each(REF_IMPORT_SCRIPTS, 'js-importScripts');
    each(REF_GET_URL, 'js-getURL');
    each(REF_NEW_URL, 'js-new-url');
  }
  each(REF_PATH_TOKEN, 'path-token', 0);
  return edges;
}

function resolveReference(fromRel, ref, fileSet) {
  const clean = String(ref).split('#')[0].split('?')[0].trim();
  if (!clean || clean.startsWith('//') || /^[a-z][a-z0-9+.-]*:/i.test(clean)) return [];
  const baseDir = path.posix.dirname(fromRel);
  const candidates = clean.startsWith('/')
    ? [path.posix.normalize(clean.slice(1))]
    : [
      path.posix.normalize(baseDir === '.' ? clean : `${baseDir}/${clean}`),
      path.posix.normalize(clean),
    ];
  return [...new Set(candidates.filter((candidate) => fileSet.has(candidate)))];
}

function analyzePackageDeadFiles({ files, manifest, readText }) {
  const list = [...new Set(files)].sort();
  const fileSet = new Set(list);
  const roots = [];
  const missingRoots = [];
  for (const pattern of manifestEntryPaths(manifest)) {
    const hits = expandEntryPath(pattern, fileSet);
    if (hits.length) roots.push(...hits);
    else missingRoots.push(pattern);
  }
  if (fileSet.has('manifest.json')) roots.push('manifest.json');

  const reachable = new Set();
  const queue = [];
  const edges = [];
  const seen = new Set();
  for (const root of roots) {
    if (!reachable.has(root)) { reachable.add(root); queue.push(root); }
  }
  while (queue.length) {
    const rel = queue.shift();
    const text = readText(rel);
    if (!text) continue;
    for (const edge of extractReferenceEdges(rel, text)) {
      for (const to of resolveReference(rel, edge.ref, fileSet)) {
        const key = `${rel} -> ${to} (${edge.via})`;
        if (!seen.has(key)) { seen.add(key); edges.push({ from: rel, to, via: edge.via, ref: edge.ref }); }
        if (!reachable.has(to)) { reachable.add(to); queue.push(to); }
      }
    }
  }

  return {
    files: list,
    roots: [...new Set(roots)].sort(),
    missingRoots,
    reachable: [...reachable].sort(),
    dead: list.filter((file) => !reachable.has(file)),
    edges,
  };
}

function argValue(argv, flag) {
  for (let i = 0; i < argv.length; i += 1) {
    const item = argv[i];
    if (item === flag) return argv[i + 1] === undefined ? '' : argv[i + 1];
    if (item.startsWith(`${flag}=`)) return item.slice(flag.length + 1);
  }
  return null;
}

/* 单个夹具的独立入口：node <harness>.cjs [--mutation=名称] [--list-mutations]
 * 退出码：0 全绿 / 1 有断言或页面错误 / 2 仪器或参数错误。 */
function runCli(def) {
  const argv = process.argv.slice(2);
  if (argv.includes('--list-mutations')) {
    Object.keys(def.mutations || {}).forEach((name) => {
      console.log(`${name}：${def.mutations[name].describe}`);
    });
    process.exit(0);
  }
  const mutation = argValue(argv, '--mutation');
  if (mutation && !(def.mutations && def.mutations[mutation])) {
    console.error(`[ERROR] 未知故障注入名：${mutation}`);
    process.exit(2);
  }
  runHarness(def, mutation || null)
    .then((code) => process.exit(code))
    .catch((err) => {
      console.error(`[ERROR] 夹具执行异常：${err && err.stack ? err.stack : String(err)}`);
      process.exit(2);
    });
}

module.exports = {
  TESTS_DIR,
  EXT_DIR,
  REPO_ROOT,
  OUT_DIR,
  REPORT_MARK,
  loadPlaywright,
  fileUrl,
  ensureOutDir,
  installStubs,
  createReport,
  runHarness,
  runCli,
  listPackageFiles,
  readPackageText,
  manifestEntryPaths,
  analyzePackageDeadFiles,
};
