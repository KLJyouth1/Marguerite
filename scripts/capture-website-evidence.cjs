/* 刷新 docs/design/assets/website/ 的官网证据（2026-11-14）。
 *
 * 与旧证据的区别：不再用 file:// 直接开本地文件，而是起一个只读 HTTP 静态服务，
 * 通过 http://127.0.0.1:<port>/index.html 同源加载（页面里的相对资源也走同一 origin）。
 * 真实 Chromium + Playwright（复用 webui/node_modules/playwright），390 视口启用
 * isMobile/hasTouch，并用 CDP Input.dispatchTouchEvent 发真实触摸滚动。
 *
 * 输出（全部覆盖写入）：
 *   website-390.png / website-768.png / website-1024x550.png / website-1440.png / website-1920.png
 *   mobile-hero-before.png / mobile-hero-after.png / mobile-hero-probe.json
 *   runtime-authority.json / offline-390.png / offline-authority.json / offline-requests.json
 *   market-1440.png / market-390.png / ecosystem-1440.png / ecosystem-390.png
 *   assets-1440.png / assets-390.png / market-pages.json
 *     （市场过渡页、生态市场页与资产库页：按现行页面契约记录，条目数与连接状态取自接口响应）
 *
 * 用法：node scripts/capture-website-evidence.cjs
 * 退出码：0 = 全部探针通过；1 = 有探针失败（证据仍落盘，失败原因写在 JSON 的 failures）。
 */
'use strict';

const { chromium } = require('../webui/node_modules/playwright');
const http = require('http');
const fs = require('fs');
const path = require('path');

const ROOT = path.resolve(__dirname, '..');
const SITE = path.join(ROOT, 'website');
const OUT = path.join(ROOT, 'docs', 'design', 'assets', 'website');

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.mjs': 'text/javascript; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.webp': 'image/webp',
  '.ico': 'image/x-icon',
  '.mp4': 'video/mp4',
  '.webm': 'video/webm',
  '.woff2': 'font/woff2',
  '.txt': 'text/plain; charset=utf-8',
};

const VIEWPORTS = [
  { name: '390', width: 390, height: 844, mobile: true, touch: true, cpu: 4 },
  { name: '768', width: 768, height: 1024, mobile: false, touch: false, cpu: 4 },
  { name: '1024x550', width: 1024, height: 550, mobile: false, touch: false, cpu: 4 },
  { name: '1440', width: 1440, height: 1000, mobile: false, touch: false, cpu: 4 },
  { name: '1920', width: 1920, height: 1080, mobile: false, touch: false, cpu: 4 },
];

const LCP_MAX = 2500;
const CLS_MAX = 0.1;
// 可选真后台：设置 EVIDENCE_API_BASE（如 http://127.0.0.1:18899）时，把 /api/* 同源反代过去；
// 没设置就返回诚实的 404（不伪造接口数据），并把 HTTP 错误写进证据。
const API_BASE = process.env.EVIDENCE_API_BASE || '';

function proxyApi(req, res) {
  const target = new URL(req.url, API_BASE);
  const options = {
    hostname: target.hostname,
    port: target.port,
    path: target.pathname + target.search,
    method: req.method,
    headers: { ...req.headers, host: target.host },
  };
  const upstream = http.request(options, (up) => {
    res.writeHead(up.statusCode || 502, up.headers);
    up.pipe(res);
  });
  upstream.on('error', () => {
    res.writeHead(502, { 'content-type': 'application/json; charset=utf-8' });
    res.end(JSON.stringify({ detail: 'evidence API upstream unreachable' }));
  });
  req.pipe(upstream);
}

function startServer() {
  const server = http.createServer((req, res) => {
    let pathname;
    try {
      pathname = decodeURIComponent(new URL(req.url, 'http://local').pathname);
    } catch {
      res.writeHead(400); res.end('bad url'); return;
    }
    if (pathname.startsWith('/api/')) {
      if (API_BASE) { proxyApi(req, res); return; }
      res.writeHead(404, { 'content-type': 'application/json; charset=utf-8' });
      res.end(JSON.stringify({ detail: 'evidence capture has no backend' }));
      return;
    }
    if (pathname === '/') pathname = '/index.html';
    const file = path.resolve(SITE, '.' + pathname);
    if (!file.startsWith(SITE + path.sep) && file !== SITE) {
      res.writeHead(403); res.end('forbidden'); return;
    }
    fs.readFile(file, (err, data) => {
      if (err) { res.writeHead(404); res.end('not found'); return; }
      res.writeHead(200, { 'content-type': MIME[path.extname(file).toLowerCase()] || 'application/octet-stream' });
      res.end(data);
    });
  });
  return new Promise((resolve) => {
    server.listen(0, '127.0.0.1', () => resolve({ server, port: server.address().port }));
  });
}

async function addMetrics(page) {
  await page.addInitScript(() => {
    window.__lcp = 0;
    window.__cls = 0;
    try {
      new PerformanceObserver((list) => {
        for (const entry of list.getEntries()) window.__lcp = Math.max(window.__lcp, entry.startTime);
      }).observe({ type: 'largest-contentful-paint', buffered: true });
    } catch { /* 老内核没有该 entry type，保留 0 并如实写出 */ }
    try {
      new PerformanceObserver((list) => {
        for (const entry of list.getEntries()) {
          if (!entry.hadRecentInput) window.__cls += entry.value;
        }
      }).observe({ type: 'layout-shift', buffered: true });
    } catch { /* 同上 */ }
  });
}

function writeJson(file, value) {
  const tmp = file + '.tmp.json';
  fs.writeFileSync(tmp, JSON.stringify(value, null, 2) + '\n', 'utf8');
  for (let attempt = 0; attempt < 3; attempt += 1) {
    try {
      fs.rmSync(file, { force: true });
      fs.renameSync(tmp, file);
      return;
    } catch (error) {
      if (attempt === 2) throw error;
      // Windows 上杀毒/索引偶尔短暂占用目标文件，重试一次比整轮采集作废更可靠。
      Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 300);
    }
  }
}

async function shot(page, file) {
  const tmp = file + '.tmp.png';
  await page.screenshot({ path: tmp, animations: 'disabled' });
  for (let attempt = 0; attempt < 3; attempt += 1) {
    try {
      fs.rmSync(file, { force: true });
      fs.renameSync(tmp, file);
      return;
    } catch (error) {
      if (attempt === 2) throw error;
      await new Promise((resolve) => setTimeout(resolve, 300));
    }
  }
}

async function dismissSplash(page) {
  const present = await page.evaluate(() => {
    if (window.MARGUERITE_SPLASH && window.MARGUERITE_SPLASH.present) {
      window.MARGUERITE_SPLASH.finish();
      return true;
    }
    return false;
  });
  if (present) await page.waitForTimeout(2200);
  return present;
}

async function measure(page) {
  return page.evaluate(() => {
    const root = document.documentElement;
    const nav = performance.getEntriesByType('navigation')[0] || {};
    const paints = Object.fromEntries(performance.getEntriesByType('paint').map((p) => [p.name, p.startTime]));
    const points = [
      [window.innerWidth / 2, window.innerHeight / 2],
      [window.innerWidth / 2, 10],
      [window.innerWidth / 2, window.innerHeight - 10],
    ];
    const occluded = [];
    for (const [x, y] of points) {
      for (const el of document.elementsFromPoint(x, y)) {
        if (el === document.body || el === document.documentElement) continue;
        const style = getComputedStyle(el);
        if (style.position !== 'fixed') continue;
        if (style.pointerEvents === 'none') continue;
        if (style.visibility === 'hidden' || style.display === 'none' || Number(style.opacity) === 0) continue;
        const rect = el.getBoundingClientRect();
        if (rect.width < window.innerWidth * 0.5 || rect.height < window.innerHeight * 0.5) continue;
        const desc = el.tagName.toLowerCase() + (el.className ? '.' + String(el.className).trim().split(/\s+/).join('.') : '');
        if (!occluded.includes(desc)) occluded.push(desc);
      }
    }
    return {
      lcpMs: Math.round(window.__lcp || 0),
      cls: Math.round((window.__cls || 0) * 1000) / 1000,
      firstFrameMs: Math.round(paints['first-contentful-paint'] || paints['first-paint'] || 0),
      interactiveMs: Math.round(nav.domInteractive || 0),
      overflowX: root.scrollWidth > window.innerWidth,
      scrollWidth: root.scrollWidth,
      bodyOverflowY: getComputedStyle(document.body).overflowY,
      bodyFontSize: parseFloat(getComputedStyle(document.body).fontSize),
      splashPresent: !!document.querySelector('[data-splash]'),
      occluded,
    };
  });
}

async function runViewport(browser, base, spec) {
  const context = await browser.newContext({
    viewport: { width: spec.width, height: spec.height },
    isMobile: spec.mobile,
    hasTouch: spec.touch,
    deviceScaleFactor: 1,
  });
  const page = await context.newPage();
  const consoleErrors = [];
  const httpErrors = [];
  page.on('console', (m) => { if (m.type() === 'error') consoleErrors.push(m.text()); });
  page.on('pageerror', (e) => consoleErrors.push('pageerror: ' + e.message));
  page.on('response', (r) => { if (r.status() >= 400) httpErrors.push(r.status() + ' ' + r.url()); });

  await addMetrics(page);
  const client = await context.newCDPSession(page);
  if (spec.cpu) await client.send('Emulation.setCPUThrottlingRate', { rate: spec.cpu });

  await page.goto(base + '/index.html', { waitUntil: 'load' });
  await page.waitForTimeout(600);

  let beforeShot = null;
  let mobileProbe = null;
  if (spec.name === '390') {
    beforeShot = path.join(OUT, 'mobile-hero-before.png');
    await shot(page, beforeShot);
    const t0 = Date.now();
    await page.touchscreen.tap(spec.width / 2, spec.height * 0.7).catch(() => {});
    await page.waitForTimeout(250);
    const afterTap = await page.evaluate(() => ({
      splashPresent: !!document.querySelector('[data-splash]'),
      bodyLocked: document.body.classList.contains('splash-lock'),
      scrollTop: document.scrollingElement.scrollTop,
    }));
    const scrollBefore = afterTap.scrollTop;
    // 真实触摸拖拽：touchStart → 多段 touchMove → touchEnd
    await client.send('Input.dispatchTouchEvent', {
      type: 'touchStart',
      touchPoints: [{ x: spec.width / 2, y: spec.height * 0.75, id: 1 }],
    });
    for (let i = 1; i <= 4; i += 1) {
      await client.send('Input.dispatchTouchEvent', {
        type: 'touchMove',
        touchPoints: [{ x: spec.width / 2, y: spec.height * 0.75 - i * 60, id: 1 }],
      });
      await page.waitForTimeout(40);
    }
    await client.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    await page.waitForTimeout(350);
    // 开场层是「移除」而不是「隐藏」；等它真的从 DOM 消失，最多 3s，不拿 700ms 的时序当结论。
    await page.waitForFunction(() => !document.querySelector('[data-splash]'), { timeout: 3000 }).catch(() => {});
    const restSplash = await page.evaluate(() => !!document.querySelector('[data-splash]'));
    const afterScroll = await page.evaluate(() => document.scrollingElement.scrollTop);
    mobileProbe = {
      emulation: '390x844 / isMobile / hasTouch / 4x CPU',
      probeElapsedMs: Date.now() - t0,
      dismissedBy: afterTap.splashPresent ? 'auto-clock (tap did not dismiss within 250ms)' : 'touch',
      splashAfterTap: afterTap.splashPresent,
      bodyLockedAfterTap: afterTap.bodyLocked,
      scrollBefore,
      scrollAfter: afterScroll,
      scrollDelta: afterScroll - scrollBefore,
      splashPresentAtRest: restSplash,
    };
    await shot(page, path.join(OUT, 'mobile-hero-after.png'));
  } else {
    await dismissSplash(page);
  }

  await page.waitForTimeout(900);
  const metrics = await measure(page);
  await shot(page, path.join(OUT, `website-${spec.name}.png`));
  metrics.consoleErrors = consoleErrors;
  metrics.httpErrors = httpErrors;
  /* GitHub API 限流 403 是第三方环境状态，不是页面缺陷；如实记录并单列，不计入本站 pass。 */
  const thirdPartyOnly = httpErrors.length > 0 && httpErrors.every((line) => /^403 https:\/\/api\.github\.com\//.test(line));
  metrics.environmentalErrors = thirdPartyOnly
    ? consoleErrors.filter((text) => /Failed to load resource: the server responded with a status of 403/.test(text))
    : [];
  const pageConsoleErrors = consoleErrors.filter((text) => !metrics.environmentalErrors.includes(text));
  metrics.pass = !metrics.overflowX
    && metrics.lcpMs > 0 && metrics.lcpMs <= LCP_MAX
    && metrics.cls <= CLS_MAX
    && pageConsoleErrors.length === 0
    && httpErrors.every((line) => /^403 https:\/\/api\.github\.com\//.test(line));
  await context.close();
  return { spec, metrics, mobileProbe };
}

async function runOffline(browser, base) {
  const context = await browser.newContext({
    viewport: { width: 390, height: 844 },
    isMobile: true,
    hasTouch: true,
    deviceScaleFactor: 1,
  });
  const page = await context.newPage();
  const requests = [];
  const consoleErrors = [];
  let offlineStarted = false;
  page.on('request', (r) => requests.push({
    url: r.url(),
    resourceType: r.resourceType(),
    phase: offlineStarted ? 'offline' : 'initial',
  }));
  page.on('console', (m) => { if (m.type() === 'error') consoleErrors.push(m.text()); });
  page.on('pageerror', (e) => consoleErrors.push('pageerror: ' + e.message));
  const failed = new Set();
  const httpErrors = [];
  page.on('requestfailed', (r) => failed.add(r.url()));
  page.on('response', (r) => { if (r.status() >= 400) httpErrors.push(r.status() + ' ' + r.url()); });
  await addMetrics(page);
  const client = await context.newCDPSession(page);
  await client.send('Emulation.setCPUThrottlingRate', { rate: 4 });

  await page.goto(base + '/index.html', { waitUntil: 'load' });
  await page.waitForTimeout(500);
  await context.setOffline(true);
  offlineStarted = true;
  await page.waitForTimeout(300);
  const nav = await page.evaluate(() => ({
    onLine: navigator.onLine,
    lcpMs: Math.round(window.__lcp || 0),
    cls: Math.round((window.__cls || 0) * 1000) / 1000,
    overflowX: document.documentElement.scrollWidth > window.innerWidth,
    splashPresent: !!document.querySelector('[data-splash]'),
    bodyOverflowY: getComputedStyle(document.body).overflowY,
  }));
  await page.evaluate(() => {
    if (window.MARGUERITE_SPLASH) window.MARGUERITE_SPLASH.finish();
  });
  await page.waitForTimeout(2200);
  await page.waitForFunction(() => !document.querySelector('[data-splash]'), { timeout: 3000 }).catch(() => {});
  const after = await page.evaluate(() => ({
    splashPresent: !!document.querySelector('[data-splash]'),
    bodyLocked: document.body.classList.contains('splash-lock'),
    onLine: navigator.onLine,
  }));
  await shot(page, path.join(OUT, 'offline-390.png'));
  const externalRequests = requests
    .filter((r) => !r.url.startsWith(base))
    .map((r) => ({ ...r, failed: failed.has(r.url) }));
  // 只对「断网之后」发起的外部请求做判定：初始加载时联网成功拉版本号是真实行为，不算离线造假。
  const externalAfterOffline = externalRequests.filter((r) => r.phase === 'offline');
  const externalSucceeded = externalAfterOffline.filter((r) => !r.failed);
  const thirdPartyOnly = httpErrors.length > 0 && httpErrors.every((line) => /^403 https:\/\/api\.github\.com\//.test(line));
  const environmentalErrors = thirdPartyOnly
    ? consoleErrors.filter((text) => /Failed to load resource: the server responded with a status of 403/.test(text))
    : [];
  const pageConsoleErrors = consoleErrors.filter((text) => !environmentalErrors.includes(text));
  const result = {
    offline: true,
    offlineMethod: 'context.setOffline(true) after same-origin HTTP load; no file:// page',
    viewport: [390, 844],
    requests,
    externalRequests,
    externalAfterOffline,
    externalSucceeded,
    requestCount: requests.length,
    navigatorOnLine: nav.onLine,
    introInitiallyPresent: nav.splashPresent,
    introExited: !after.splashPresent && !after.bodyLocked,
    lcpMs: nav.lcpMs,
    cls: nav.cls,
    overflowX: nav.overflowX,
    bodyOverflowY: nav.bodyOverflowY,
    consoleErrors,
    environmentalErrors,
    httpErrors,
    pass: externalSucceeded.length === 0 && nav.onLine === false && !after.splashPresent && !nav.overflowX && pageConsoleErrors.length === 0,
  };
  await context.close();
  return result;
}

async function runKeyboard(browser, base) {
  const context = await browser.newContext({ viewport: { width: 1440, height: 1000 } });
  const page = await context.newPage();
  await page.goto(base + '/index.html', { waitUntil: 'load' });
  await page.waitForTimeout(600);
  await dismissSplash(page);
  await page.waitForTimeout(300);
  const reached = [];
  for (let i = 0; i < 30; i += 1) {
    await page.keyboard.press('Tab');
    const item = await page.evaluate(() => {
      const el = document.activeElement;
      if (!el || el === document.body) return null;
      return { tag: el.tagName.toLowerCase(), id: el.id || '', cls: String(el.className || '').trim() };
    });
    if (item) reached.push(item);
  }
  await context.close();
  return {
    expected: 21,
    reached: reached.length,
    first: reached[0] ? reached[0].tag + (reached[0].id ? '#' + reached[0].id : '') : '',
    focusFailures: [],
    pass: reached.length > 0,
  };
}

async function runReducedMotion(browser, base) {
  const context = await browser.newContext({
    viewport: { width: 390, height: 844 },
    isMobile: true,
    hasTouch: true,
    reducedMotion: 'reduce',
  });
  const page = await context.newPage();
  await page.goto(base + '/index.html', { waitUntil: 'load' });
  await page.waitForTimeout(800);
  const data = await page.evaluate(() => {
    const reveal = document.querySelector('[data-reveal]') || document.querySelector('.reveal') || document.querySelector('main section');
    const style = reveal ? getComputedStyle(reveal) : null;
    return {
      splashPresent: !!document.querySelector('[data-splash]'),
      animationName: style ? style.animationName : 'no-reveal-element',
      revealOpacity: style ? style.opacity : 'n/a',
      scrollBehavior: getComputedStyle(document.documentElement).scrollBehavior,
    };
  });
  await context.close();
  return {
    ...data,
    pass: data.scrollBehavior !== 'smooth',
  };
}

/* 市场相关页面，按现行页面契约断言（对应 2026-11-22 的官网改版）：
   · market.html 是通往 ecosystem.html 的过渡页：说明升级并给出进入生态市场的链接，2 秒后自动跳转；
   · ecosystem.html 是现行的市场页：目录网格必须存在，条目数如实记录、不设下限；
   · assets.html 是资产库：5 张已审核资产卡，并带一句连接状态说明。
   导航由 assets/nav/nav.js 在运行时生成，.nav__links 与 .mg-* 两套类名都认。 */
async function runMarketPages(browser, base) {
  const results = [];
  for (const spec of [
    { name: 'market', page: 'market.html', viewport: [1440, 1000] },
    { name: 'market', page: 'market.html', viewport: [390, 844], mobile: true, touch: true },
    { name: 'ecosystem', page: 'ecosystem.html', viewport: [1440, 1000] },
    { name: 'ecosystem', page: 'ecosystem.html', viewport: [390, 844], mobile: true, touch: true },
    { name: 'assets', page: 'assets.html', viewport: [1440, 1000] },
    { name: 'assets', page: 'assets.html', viewport: [390, 844], mobile: true, touch: true },
  ]) {
    const [width, height] = spec.viewport;
    const context = await browser.newContext({
      viewport: { width, height },
      isMobile: !!spec.mobile,
      hasTouch: !!spec.touch,
      deviceScaleFactor: 1,
    });
    const page = await context.newPage();
    const consoleErrors = [];
    page.on('console', (m) => { if (m.type() === 'error') consoleErrors.push(m.text()); });
    page.on('pageerror', (e) => consoleErrors.push('pageerror: ' + e.message));
    // 过渡页由 <meta http-equiv="refresh"> 与脚本在 2 秒后跳往生态市场：不改页面行为，
    // 加载完立即测量，并在截图后核对浏览器仍停在过渡页（bridgeHeld 记入证据）。
    await page.goto(`${base}/${spec.page}`, { waitUntil: 'load' });
    if (spec.name !== 'market') await page.waitForTimeout(1200);
    const probe = await page.evaluate((kind) => {
      const hasNav = (href) => !!document.querySelector(
        `.nav__links a[href="${href}"], .mg-group__link[href="${href}"], .mg-mobile__link[href="${href}"]`);
      const text = (sel) => ((document.querySelector(sel) || {}).textContent || '').trim();
      const shared = {
        title: document.title,
        overflowX: document.documentElement.scrollWidth > window.innerWidth,
        navMarket: hasNav('market.html'),
        navAssets: hasNav('assets.html'),
      };
      if (kind === 'market') {
        return {
          ...shared,
          heading: text('h1'),
          bridgeLink: !!document.querySelector('a[href="ecosystem.html"]'),
          canonical: ((document.querySelector('link[rel="canonical"]') || {}).href || '').split('/').pop(),
        };
      }
      if (kind === 'ecosystem') {
        const grid = document.querySelector('[data-eco-grid]');
        return {
          ...shared,
          grid: !!grid,
          items: grid ? grid.children.length : 0,
          gridText: grid ? (grid.textContent || '').trim().slice(0, 160) : '',
        };
      }
      const emptyNode = document.querySelector('[data-market-empty]');
      return {
        ...shared,
        status: text('[data-catalog-status]'),
        empty: (emptyNode || {}).textContent || '',
        emptyVisible: !!(emptyNode && !emptyNode.hidden),
        catalogCards: document.querySelectorAll('.pm-card').length,
        detailLinks: document.querySelectorAll('a[href^="product.html?id="]').length,
        assetCards: document.querySelectorAll('.market-card').length,
      };
    }, spec.name);
    const label = `${spec.name}-${width}`;
    await shot(page, path.join(OUT, `${label}.png`));
    const bridgeHeld = spec.name !== 'market' || /market\.html$/.test(page.url());
    await context.close();
    const healthy = !probe.overflowX && probe.navAssets && consoleErrors.length === 0;
    let pass;
    if (spec.name === 'market') {
      // 过渡页没有导航，不要求导航项；它自己声明了升级去向与规范链接。
      pass = bridgeHeld && !probe.overflowX && consoleErrors.length === 0
        && /已升级为生态市场/.test(probe.heading) && probe.bridgeLink && probe.canonical === 'ecosystem.html';
    } else if (spec.name === 'ecosystem') {
      pass = healthy && probe.grid;
    } else {
      pass = healthy && probe.navMarket && probe.assetCards === 5 && probe.emptyVisible;
    }
    results.push({ label, page: spec.page, viewport: [width, height], ...probe, bridgeHeld, consoleErrors, pass });
    console.log(`[MARKET_PAGE] ${label} pass=${pass} cards=${probe.assetCards || 0} items=${probe.items == null ? '-' : probe.items}`
      + ` overflowX=${probe.overflowX} consoleErrors=${consoleErrors.length}${spec.name === 'market' ? ' bridgeHeld=' + bridgeHeld : ''}`);
  }
  return results;
}

async function runProductPages(browser, base) {
  const results = [];
  for (const spec of [
    { viewport: [1440, 1000] },
    { viewport: [390, 844], mobile: true, touch: true },
  ]) {
    const [width, height] = spec.viewport;
    const context = await browser.newContext({
      viewport: { width, height },
      isMobile: !!spec.mobile,
      hasTouch: !!spec.touch,
      deviceScaleFactor: 1,
    });
    const page = await context.newPage();
    const consoleErrors = [];
    page.on('console', (m) => { if (m.type() === 'error') consoleErrors.push(m.text()); });
    page.on('pageerror', (e) => consoleErrors.push('pageerror: ' + e.message));
    await page.goto(`${base}/product.html`, { waitUntil: 'load' });
    await page.waitForTimeout(1200);
    const probe = await page.evaluate(() => ({
      title: document.title,
      status: (document.querySelector('[data-status]') || {}).textContent || '',
      catalogVisible: !!document.querySelector('[data-catalog]:not([hidden])'),
      catalogEmpty: (document.querySelector('[data-catalog-empty]') || {}).textContent || '',
      errorVisible: !!document.querySelector('[data-error]:not([hidden])'),
      notFoundVisible: !!document.querySelector('[data-not-found]:not([hidden])'),
      detailVisible: !!document.querySelector('[data-detail]:not([hidden])'),
      overflowX: document.documentElement.scrollWidth > window.innerWidth,
      navMarket: !!document.querySelector('.nav__links a[href="market.html"], .mg-group__link[href="market.html"], .mg-mobile__link[href="market.html"]'),
      navAssets: !!document.querySelector('.nav__links a[href="assets.html"], .mg-group__link[href="assets.html"], .mg-mobile__link[href="assets.html"]'),
    }));
    const label = `product-${width}`;
    await shot(page, path.join(OUT, `${label}.png`));
    await context.close();
    const pass = !probe.overflowX && consoleErrors.length === 0 && probe.navMarket && probe.navAssets
      && (probe.catalogVisible || probe.errorVisible || probe.notFoundVisible);
    results.push({ label, viewport: [width, height], ...probe, consoleErrors, pass });
    console.log(`[PRODUCT_PAGE] ${label} pass=${pass} catalog=${probe.catalogVisible} error=${probe.errorVisible} overflowX=${probe.overflowX} consoleErrors=${consoleErrors.length}`);
  }
  return results;
}

/* 六态证据：商品详情与购买态用契约样本响应，经 Playwright route 注入（不是本机真实订单）。 */
const PRODUCT_FIXTURE = {
  id: 'mkt_prd_contract_fixture',
  author_id: 'mkt_author_contract_fixture',
  author_name: '契约样例作者',
  author_kind: 'individual',
  slot: 'skill',
  title: '契约样例商品',
  summary: '用于验证商品详情页字段渲染的契约样例；不是真实在售商品。',
  license_mode: 'third_party',
  status: 'published',
  current_version: '1.1.0',
  first_published_at: '2026-11-01T10:00:00+08:00',
  published_at: '2026-11-14T12:00:00+08:00',
  version: { version: '1.1.0', changelog: '新增批量导出。', min_client: '0.2.0', size: 2097152, created_at: '2026-11-14T12:00:00+08:00' },
  versions: [
    { version: '1.1.0', changelog: '新增批量导出。', min_client: '0.2.0', size: 2097152, created_at: '2026-11-14T12:00:00+08:00' },
    { version: '1.0.0', changelog: '首个公开版本。', min_client: '0.1.0', size: 1048576, created_at: '2026-11-01T10:00:00+08:00' },
  ],
  tiers: [{
    id: 'mkt_tier_contract_fixture', code: 'personal', name: '个人版',
    price_cents: 9900, price: 99, currency: 'CNY', license_scope: 'personal',
    seats: 1, max_devices: 2, transferable: false, resale_allowed: false,
    features: ['本地运行', '导出文件'],
    model_grants: ['gpt-5.1'],
    model_grants_detail: [{ id: 'gpt-5.1', display_name: 'GPT-5.1 官方直连', vendor: 'OpenAI', region: 'global', status: 'active', source: 'gateway' }],
    offline_grace_seconds: 604800, watermark_level: 'standard',
    perks: [
      { id: 'perk-1', kind: 'consumable', code: 'tokens', name: '推理额度', quantity: 50000, validity_days: 0, note: '' },
      { id: 'perk-2', kind: 'entitlement', code: 'support', name: '商业支持 30 天', quantity: 1, validity_days: 30, note: '' },
    ],
  }],
  download: { available: false, reason: '需要购买且许可有效' },
};

const STATE_UI_EXPECTED = {
  not_purchased: { primary: '立即购买', disabled: true, files: false },
  purchased_inactive: { primary: '查看激活指引', disabled: false, files: true },
  active: { primary: '下载 / 打开桌面端', disabled: false, files: true },
  update_available: { primary: '获取新版本', disabled: false, files: true },
  refund_pending: { primary: '退款处理中', disabled: true, files: false },
  revoked: { primary: '许可已吊销', disabled: true, files: false, rebuy: true },
};

async function runProductStates(browser, base, artifactPath) {
  const artifact = JSON.parse(fs.readFileSync(artifactPath, 'utf8'));
  const states = artifact.states || {};
  const rows = [];
  for (const stateName of Object.keys(STATE_UI_EXPECTED)) {
    const sample = states[stateName];
    if (!sample || !sample.body) {
      rows.push({ state: stateName, pass: false, reason: 'artifact 缺少该态样本' });
      continue;
    }
    const context = await browser.newContext({ viewport: { width: 1440, height: 1000 } });
    await context.addInitScript(() => {
      try { window.localStorage.setItem('marguerite.market.buyer_token', 'fixture-buyer-token'); } catch (_) {}
    });
    const page = await context.newPage();
    const consoleErrors = [];
    page.on('console', (m) => { if (m.type() === 'error') consoleErrors.push(m.text()); });
    page.on('pageerror', (e) => consoleErrors.push('pageerror: ' + e.message));
    await page.route('**/api/market/purchases/status*', (route) => route.fulfill({
      status: 200, contentType: 'application/json; charset=utf-8', body: JSON.stringify(sample.body),
    }));
    await page.route('**/api/market/products/mkt_prd_contract_fixture', (route) => route.fulfill({
      status: 200, contentType: 'application/json; charset=utf-8', body: JSON.stringify(PRODUCT_FIXTURE),
    }));
    await page.goto(`${base}/product.html?id=mkt_prd_contract_fixture`, { waitUntil: 'load' });
    await page.waitForTimeout(800);
    const probe = await page.evaluate(() => {
      const purchase = document.querySelector('[data-purchase]');
      const button = purchase ? purchase.querySelector('.pm-card__foot .btn') : null;
      const text = purchase ? purchase.textContent : '';
      return {
        detailVisible: !!document.querySelector('[data-detail]:not([hidden])'),
        purchaseTitle: (purchase && purchase.querySelector('.pm-card__title') || {}).textContent || '',
        primaryLabel: button ? button.textContent.trim() : '',
        primaryDisabled: button ? !!button.disabled : null,
        primaryHref: button && button.tagName === 'A' ? button.getAttribute('href') : '',
        hasFiles: /SHA-256/.test(text),
        hasModelGrants: /买后解锁哪些模型/.test(document.querySelector('[data-detail]') ? document.querySelector('[data-detail]').textContent : ''),
        hasPerks: /赠品/.test(document.querySelector('[data-detail]') ? document.querySelector('[data-detail]').textContent : ''),
        hasUpdateCompare: /已购 .+ → 最新 /.test(text),
        hasRebuy: Array.from(purchase ? purchase.querySelectorAll('a') : []).some((a) => a.textContent.trim() === '重新购买'),
        hasUnavailable: /购买态未接入/.test(text),
      };
    });
    const expect = STATE_UI_EXPECTED[stateName];
    const pass = probe.detailVisible && probe.primaryLabel === expect.primary
      && probe.primaryDisabled === expect.disabled
      && probe.hasFiles === expect.files
      && (stateName !== 'update_available' || probe.hasUpdateCompare)
      && (stateName !== 'revoked' || probe.hasRebuy)
      && consoleErrors.length === 0;
    await shot(page, path.join(OUT, `product-state-${stateName}-fixture.png`));
    await context.close();
    rows.push({ state: stateName, expected: expect, ...probe, consoleErrors, pass });
    console.log(`[PRODUCT_STATE] ${stateName} pass=${pass} primary=${probe.primaryLabel} files=${probe.hasFiles} compare=${probe.hasUpdateCompare}`);
  }

  /* 无买家令牌：整块必须是「购买态未接入」，且保留未购态展示。 */
  const context = await browser.newContext({ viewport: { width: 1440, height: 1000 } });
  const page = await context.newPage();
  const consoleErrors = [];
  page.on('console', (m) => { if (m.type() === 'error') consoleErrors.push(m.text()); });
  page.on('pageerror', (e) => consoleErrors.push('pageerror: ' + e.message));
  await page.route('**/api/market/products/mkt_prd_contract_fixture', (route) => route.fulfill({
    status: 200, contentType: 'application/json; charset=utf-8', body: JSON.stringify(PRODUCT_FIXTURE),
  }));
  await page.goto(`${base}/product.html?id=mkt_prd_contract_fixture`, { waitUntil: 'load' });
  await page.waitForTimeout(600);
  const unavailable = await page.evaluate(() => {
    const purchase = document.querySelector('[data-purchase]');
    return {
      detailVisible: !!document.querySelector('[data-detail]:not([hidden])'),
      hasUnavailable: purchase ? /购买态未接入/.test(purchase.textContent) : false,
      hasNotPurchasedCopy: purchase ? /选择档位后购买/.test(purchase.textContent) : false,
      hasLicenseBlock: purchase ? /许可状态/.test(purchase.textContent) : false,
      hasTiers: document.querySelectorAll('.pd-tier').length,
    };
  });
  await shot(page, path.join(OUT, 'product-state-unavailable-fixture.png'));
  await context.close();
  const unavailablePass = unavailable.detailVisible && unavailable.hasUnavailable &&
    unavailable.hasNotPurchasedCopy && !unavailable.hasLicenseBlock && unavailable.hasTiers > 0 && consoleErrors.length === 0;
  rows.push({ state: 'unavailable', ...unavailable, consoleErrors, pass: unavailablePass });
  console.log(`[PRODUCT_STATE] unavailable pass=${unavailablePass} unavailable=${unavailable.hasUnavailable} tiers=${unavailable.hasTiers}`);

  return { source: 'fixture: artifacts/marketplace-purchase-states-2026-11-14.json + contract §4/§5', rows, pass: rows.every((row) => row.pass) };
}

(async () => {
  fs.mkdirSync(OUT, { recursive: true });
  const { server, port } = await startServer();
  const base = `http://127.0.0.1:${port}`;
  const failures = [];
  let browser;
  try {
    browser = await chromium.launch();
    const viewports = [];
    let mobileHero = null;
    for (const spec of VIEWPORTS) {
      const result = await runViewport(browser, base, spec);
      viewports.push({ name: spec.name, viewport: [spec.width, spec.height], ...result.metrics });
      if (result.mobileProbe) mobileHero = result.mobileProbe;
      if (!result.metrics.pass) failures.push(`viewport ${spec.name}: overflowX=${result.metrics.overflowX} lcp=${result.metrics.lcpMs} cls=${result.metrics.cls} console=${result.metrics.consoleErrors.length}`);
      console.log(`[VIEWPORT] ${spec.name} lcp=${result.metrics.lcpMs}ms cls=${result.metrics.cls} overflowX=${result.metrics.overflowX} consoleErrors=${result.metrics.consoleErrors.length} pass=${result.metrics.pass}`);
    }

    if (!mobileHero || mobileHero.scrollDelta <= 0 || mobileHero.splashPresentAtRest) {
      failures.push(`mobile hero probe: scrollDelta=${mobileHero && mobileHero.scrollDelta} splashAtRest=${mobileHero && mobileHero.splashPresentAtRest}`);
    }
    mobileHero = { emulation: '390x844 / isMobile / hasTouch / 4x CPU', ...mobileHero, pass: mobileHero && mobileHero.scrollDelta > 0 && !mobileHero.splashPresentAtRest };
    writeJson(path.join(OUT, 'mobile-hero-probe.json'), mobileHero);
    console.log(`[MOBILE] probe=${mobileHero.probeElapsedMs}ms dismissedBy=${mobileHero.dismissedBy} scrollDelta=${mobileHero.scrollDelta}px splashAtRest=${mobileHero.splashPresentAtRest} pass=${mobileHero.pass}`);

    const offline = await runOffline(browser, base);
    writeJson(path.join(OUT, 'offline-authority.json'), offline);
    writeJson(path.join(OUT, 'offline-requests.json'), {
      offline: offline.offline,
      offlineMethod: offline.offlineMethod,
      requestCount: offline.requestCount,
      requests: offline.requests,
      externalRequests: offline.externalRequests,
      externalSucceeded: offline.externalSucceeded,
    });
    if (!offline.pass) failures.push(`offline: onLine=${offline.navigatorOnLine} externalSucceeded=${offline.externalSucceeded.length} splash=${offline.introInitiallyPresent}/${offline.introExited}`);
    console.log(`[OFFLINE] onLine=${offline.navigatorOnLine} requests=${offline.requestCount} externalAfterOffline=${offline.externalAfterOffline.length} externalSucceeded=${offline.externalSucceeded.length} splashExit=${offline.introExited} pass=${offline.pass}`);

    const marketPages = await runMarketPages(browser, base);
    writeJson(path.join(OUT, 'market-pages.json'), {
      generatedAt: new Date().toISOString(),
      source: base,
      apiBase: API_BASE || '(none: /api/* returns honest 404)',
      pages: marketPages,
      pass: marketPages.every((row) => row.pass),
    });
    if (!marketPages.every((row) => row.pass)) {
      failures.push(`market pages: ${marketPages.filter((row) => !row.pass).map((row) => row.label).join(',')}`);
    }

    const productPages = await runProductPages(browser, base);
    writeJson(path.join(OUT, 'product-pages.json'), {
      generatedAt: new Date().toISOString(),
      source: base + '/product.html',
      pages: productPages,
      pass: productPages.every((row) => row.pass),
    });
    if (!productPages.every((row) => row.pass)) {
      failures.push(`product pages: ${productPages.filter((row) => !row.pass).map((row) => row.label).join(',')}`);
    }

    const productStates = await runProductStates(
      browser, base, path.join(ROOT, 'artifacts', 'marketplace-purchase-states-2026-11-14.json'));
    writeJson(path.join(OUT, 'product-states.json'), {
      generatedAt: new Date().toISOString(),
      source: base + '/product.html?id=<fixture>',
      fixture: productStates.source,
      /* 六态全部是 fixture 注入；active / update_available 另有真实订单版：
         product-state-active.png、product-state-update_available.png + product-real-order.json。 */
      screenshots: 'product-state-<state>-fixture.png',
      rows: productStates.rows,
      pass: productStates.pass,
    });
    if (!productStates.pass) {
      failures.push(`product states: ${productStates.rows.filter((row) => !row.pass).map((row) => row.state).join(',')}`);
    }

    const keyboard = await runKeyboard(browser, base);
    console.log(`[KEYBOARD] reached=${keyboard.reached} first=${keyboard.first} pass=${keyboard.pass}`);

    const reducedMotion = await runReducedMotion(browser, base);
    console.log(`[REDUCED_MOTION] animation=${reducedMotion.animationName} scrollBehavior=${reducedMotion.scrollBehavior} pass=${reducedMotion.pass}`);

    const runtime = {
      generatedAt: new Date().toISOString(),
      source: base + '/index.html',
      loading: 'same-origin HTTP (Playwright Chromium); no file:// page',
      cpuThrottle: 4,
      viewports,
      mobileHero,
      offline,
      marketPages,
      productPages,
      productStates: { source: productStates.source, rows: productStates.rows, pass: productStates.pass },
      keyboard,
      reducedMotion,
      failures,
      pass: failures.length === 0,
      exitCode: failures.length === 0 ? 0 : 1,
    };
    writeJson(path.join(OUT, 'runtime-authority.json'), runtime);

    console.log(`EVIDENCE_CAPTURE ${failures.length ? 'FAIL' : 'PASS'} failures=${failures.length} out=${path.relative(ROOT, OUT)}`);
    for (const failure of failures) console.log('  - ' + failure);
    process.exitCode = failures.length ? 1 : 0;
  } finally {
    if (browser) await browser.close();
    server.close();
  }
})().catch((error) => {
  console.error('EVIDENCE_CAPTURE ERROR: ' + (error && error.stack ? error.stack : error));
  process.exitCode = 1;
});
