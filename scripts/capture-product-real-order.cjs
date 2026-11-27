/**
 * 真实订单复验：用同源静态服务 + 真实 /api 代理，走 checkout 下单→沙箱支付→激活，
 * 再打开 product.html 验证购买态不是「购买态未接入」，并重拍 active / update_available 两态。
 *
 * 前置：后端已用隔离 DB 起在 API_BASE，且已有一个已上架商品（含 tier 与 1.x 版本）。
 * 用法：
 *   $env:PRODUCT_ID='...'; $env:TIER_ID='...'; $env:AUTHOR_TOKEN='...'; $env:ADMIN_TOKEN='...'
 *   node scripts/capture-product-real-order.cjs
 * 输出：docs/design/assets/website/product-state-active.png
 *       docs/design/assets/website/product-state-update_available.png
 *       docs/design/assets/website/product-real-order.json
 */
'use strict';

const { chromium } = require('../webui/node_modules/playwright');
const http = require('http');
const fs = require('fs');
const path = require('path');

const ROOT = path.resolve(__dirname, '..');
const SITE = path.join(ROOT, 'website');
const OUT = path.join(ROOT, 'docs', 'design', 'assets', 'website');
const API_BASE = (process.env.API_BASE || 'http://127.0.0.1:18899').replace(/\/$/, '');
const PRODUCT_ID = process.env.PRODUCT_ID || '';
const TIER_ID = process.env.TIER_ID || '';
const AUTHOR_TOKEN = process.env.AUTHOR_TOKEN || '';
const ADMIN_TOKEN = process.env.ADMIN_TOKEN || '';
const BUYER_EMAIL = process.env.BUYER_EMAIL || 'real-order@example.invalid';
const TOKEN_KEY = 'marguerite.market.buyer_token';

const MIME = {
  '.html': 'text/html; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.json': 'application/json; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.webp': 'image/webp',
  '.ico': 'image/x-icon',
  '.mp4': 'video/mp4',
};

function startServer() {
  return new Promise((resolve) => {
    const server = http.createServer((req, res) => {
      const url = new URL(req.url, 'http://127.0.0.1');
      if (url.pathname.startsWith('/api/')) {
        const target = new URL(API_BASE + url.pathname + url.search);
        const proxy = http.request({
          hostname: target.hostname, port: target.port, path: target.pathname + target.search,
          method: req.method, headers: { ...req.headers, host: target.host },
        }, (upstream) => {
          res.writeHead(upstream.statusCode || 502, upstream.headers);
          upstream.pipe(res);
        });
        proxy.on('error', () => { res.writeHead(502); res.end('proxy error'); });
        req.pipe(proxy);
        return;
      }
      const rel = url.pathname === '/' ? '/index.html' : url.pathname;
      const file = path.join(SITE, path.normalize(rel).replace(/^([/\\])+/, ''));
      if (!file.startsWith(SITE) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) {
        res.writeHead(404); res.end('not found'); return;
      }
      res.writeHead(200, { 'Content-Type': MIME[path.extname(file).toLowerCase()] || 'application/octet-stream' });
      fs.createReadStream(file).pipe(res);
    });
    server.listen(0, '127.0.0.1', () => resolve({ server, base: `http://127.0.0.1:${server.address().port}` }));
  });
}

async function shot(page, file) {
  for (let attempt = 0; attempt < 5; attempt += 1) {
    try {
      await page.screenshot({ path: file, animations: 'disabled' });
      return;
    } catch (error) {
      if (attempt === 4) throw error;
      await new Promise((resolve) => setTimeout(resolve, 300));
    }
  }
}

async function readState(page, productId) {
  return page.evaluate(async ({ key, id }) => {
    const token = window.localStorage.getItem(key) || '';
    const response = await fetch('/api/market/purchases/status?product_id=' + encodeURIComponent(id), {
      headers: { Accept: 'application/json', Authorization: 'Bearer ' + token },
    });
    const body = response.ok ? await response.json() : null;
    return { http: response.status, state: body && body.state, body };
  }, { key: TOKEN_KEY, id: productId });
}

async function main() {
  if (!PRODUCT_ID || !TIER_ID) throw new Error('缺少 PRODUCT_ID / TIER_ID');
  if (!AUTHOR_TOKEN) throw new Error('缺少 AUTHOR_TOKEN（用于上架第二版）');
  if (!ADMIN_TOKEN) throw new Error('缺少 ADMIN_TOKEN（用于发布第二版）');
  fs.mkdirSync(OUT, { recursive: true });

  const { server, base } = await startServer();
  const browser = await chromium.launch();
  const context = await browser.newContext({ viewport: { width: 1440, height: 1000 }, deviceScaleFactor: 1 });
  const page = await context.newPage();
  const consoleErrors = [];
  let orderResponseToken = '';
  page.on('console', (m) => { if (m.type() === 'error') consoleErrors.push(m.text()); });
  page.on('pageerror', (e) => consoleErrors.push('pageerror: ' + e.message));
  page.on('response', async (response) => {
    const url = response.url();
    if (response.request().method() === 'POST' && /\/api\/market\/orders$/.test(new URL(url).pathname)) {
      try {
        const body = await response.json();
        if (body && typeof body.buyer_token === 'string') orderResponseToken = body.buyer_token;
      } catch (error) { /* 非 JSON 响应不阻断 */ }
    }
  });

  const result = { startedAt: new Date().toISOString(), apiBase: API_BASE, productId: PRODUCT_ID, tierId: TIER_ID };

  await page.goto(`${base}/checkout.html?product=${encodeURIComponent(PRODUCT_ID)}&tier=${encodeURIComponent(TIER_ID)}`, { waitUntil: 'load' });
  await page.fill('#buyerEmail', BUYER_EMAIL);
  await page.click('[data-order-submit]');
  await page.waitForSelector('[data-order-created]:not([hidden])', { timeout: 20000 });
  await page.waitForTimeout(300);
  result.order = {
    no: (await page.textContent('[data-order-no]') || '').trim(),
    tokenFromOrderResponse: orderResponseToken.length,
  };
  const storedToken = await page.evaluate((key) => window.localStorage.getItem(key) || '', TOKEN_KEY);
  result.tokenKey = TOKEN_KEY;
  result.tokenLength = storedToken.length;
  result.tokenMatchesOrderResponse = storedToken === orderResponseToken && storedToken.length > 20;

  await page.click('[data-pay]');
  await page.waitForSelector('[data-paid]:not([hidden])', { timeout: 30000 });
  const licenseId = ((await page.textContent('[data-license-id]') || '').trim());
  result.licenseId = licenseId;
  await shot(page, path.join(OUT, 'checkout-real-order-1440.png'));

  /* 真实激活（HTTP，不是 UI 注入） */
  const activation = await fetch(`${API_BASE}/api/market/licenses/${encodeURIComponent(licenseId)}/activate`, {
    method: 'POST', headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({
      buyer_email: BUYER_EMAIL, device_fingerprint: 'real-order-device-0001',
      device_name: '真实订单复验机', client_version: '1.0.0',
    }),
  });
  result.activationHttp = activation.status;

  await page.goto(`${base}/product.html?id=${encodeURIComponent(PRODUCT_ID)}`, { waitUntil: 'load' });
  await page.waitForFunction(() => {
    const node = document.querySelector('[data-purchase]');
    return node && /已激活|已购|购买态未接入/.test(node.textContent || '');
  }, { timeout: 20000 });
  await page.evaluate(() => {
    const node = document.querySelector('[data-purchase]');
    if (node) node.scrollIntoView({ block: 'center' });
  });
  await page.waitForTimeout(400);
  const activeView = await page.evaluate(() => {
    const node = document.querySelector('[data-purchase]');
    return { text: node ? node.textContent.replace(/\s+/g, ' ').trim() : '', badge: (document.querySelector('[data-purchase] .pm-badge') || {}).textContent || '' };
  });
  const activeState = await readState(page, PRODUCT_ID);
  result.active = { uiBadge: activeView.badge, uiText: activeView.text, apiState: activeState.state, apiHttp: activeState.http };
  result.activePass = activeState.state === 'active' && /已激活/.test(activeView.badge) && !/购买态未接入/.test(activeView.text);
  await shot(page, path.join(OUT, 'product-state-active.png'));

  /* 真实上架第二版：购买版本 1.x → 最新 1.(x+1) */
  const meta = JSON.parse(process.env.NEXT_VERSION_META || '{"version":"1.2.0","changelog":"真实订单复验：新增批量导出"}');
  const bundle = new Blob([Buffer.from('PK\u0005\u0006' + '\u0000'.repeat(18), 'binary')], { type: 'application/zip' });
  const form = new FormData();
  form.append('metadata', JSON.stringify(meta));
  form.append('file', bundle, 'bundle-next.zip');
  const upload = await fetch(`${API_BASE}/api/market/products/${encodeURIComponent(PRODUCT_ID)}/versions`, {
    method: 'POST', headers: { Authorization: 'Bearer ' + AUTHOR_TOKEN }, body: form,
  });
  result.nextVersion = { version: meta.version, uploadHttp: upload.status };
  const publish = await fetch(`${API_BASE}/api/market/admin/products/${encodeURIComponent(PRODUCT_ID)}/publish`, {
    method: 'POST', headers: { Authorization: ADMIN_TOKEN },
  });
  result.nextVersion.publishHttp = publish.status;

  await page.reload({ waitUntil: 'load' });
  await page.waitForFunction(() => {
    const node = document.querySelector('[data-purchase]');
    return node && /已激活|已购|有新版本|购买态未接入/.test(node.textContent || '');
  }, { timeout: 20000 });
  await page.evaluate(() => {
    const node = document.querySelector('[data-purchase]');
    if (node) node.scrollIntoView({ block: 'center' });
  });
  await page.waitForTimeout(400);
  const updateView = await page.evaluate(() => {
    const node = document.querySelector('[data-purchase]');
    return { text: node ? node.textContent.replace(/\s+/g, ' ').trim() : '', badge: (document.querySelector('[data-purchase] .pm-badge') || {}).textContent || '' };
  });
  const updateState = await readState(page, PRODUCT_ID);
  const compare = (updateState.body && updateState.body.version) || {};
  const expectedCompare = `已购 ${compare.purchased || ''} → 最新 ${compare.latest || ''}`;
  result.update = {
    uiBadge: updateView.badge, uiText: updateView.text, apiState: updateState.state,
    purchased: compare.purchased, latest: compare.latest, expectedCompare,
    uiHasCompare: updateView.text.indexOf(expectedCompare) >= 0,
  };
  result.updatePass = updateState.state === 'update_available' && /有新版本/.test(updateView.badge)
    && result.update.uiHasCompare && !/购买态未接入/.test(updateView.text);
  await shot(page, path.join(OUT, 'product-state-update_available.png'));

  result.consoleErrors = consoleErrors;
  result.pass = result.tokenMatchesOrderResponse && result.activationHttp === 200
    && result.activePass && result.updatePass && consoleErrors.length === 0;
  result.source = 'real order: POST /api/market/orders + /pay + /licenses/{id}/activate (isolated DB), UI via checkout.html';
  fs.writeFileSync(path.join(OUT, 'product-real-order.json'), JSON.stringify(result, null, 2));

  await context.close();
  await browser.close();
  server.close();
  console.log(`[REAL_ORDER] token=${result.tokenLength} active=${result.active.apiState} update=${result.update.apiState} pass=${result.pass}`);
  return result.pass ? 0 : 1;
}

main().then((code) => process.exit(code)).catch((error) => {
  console.error(error);
  process.exit(1);
});
