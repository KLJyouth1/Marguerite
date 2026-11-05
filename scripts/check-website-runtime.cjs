'use strict';
/* file: 离线、Banner 矩形/关闭/过期、license 与 market 的真实浏览器门禁。 */
const { chromium } = require('../webui/node_modules/playwright');
const fs = require('fs');
const path = require('path');
const ROOT = path.resolve(__dirname, '..');
const OUT = path.join(__dirname, 'evidence');
const PAGES = ['index.html', 'index.en.html', 'docs.html', 'omnipilot.html', 'field-notes.html', 'changelog.html', 'download.html', 'license.html', 'market.html'];
function url(name) {
  return 'file:///' + path.join(ROOT, 'website', name).replace(/\\/g, '/') + (name === 'index.html' ? '?splash=0' : '');
}
function intersection(a, b) {
  if (!a || !b) return null;
  const width = Math.max(0, Math.min(a.x + a.width, b.x + b.width) - Math.max(a.x, b.x));
  const height = Math.max(0, Math.min(a.y + a.height, b.y + b.height) - Math.max(a.y, b.y));
  return width * height;
}
(async () => {
  fs.mkdirSync(OUT, { recursive: true });
  const browser = await chromium.launch({ headless: true });
  const report = { pages: [], checks: {}, requests: {} };
  for (const [width, height, label] of [[1440, 1000, 'desktop-1440'], [390, 844, 'mobile-390']]) {
    for (const name of PAGES) {
      if (label === 'mobile-390' && !['index.html', 'license.html', 'market.html', 'docs.html'].includes(name)) continue;
      const context = await browser.newContext({ viewport: { width, height }, reducedMotion: 'reduce', deviceScaleFactor: 1 });
      await context.setOffline(true);
      await context.addInitScript(() => { window.MARGUERITE_PRICING_AT = '2026-11-15T12:00:00+08:00'; });
      const page = await context.newPage();
      const requests = [], errors = [];
      page.on('request', request => requests.push(request.url()));
      page.on('pageerror', error => errors.push('pageerror: ' + error.message));
      page.on('console', message => { if (message.type() === 'error') errors.push('console: ' + message.text()); });
      await page.goto(url(name), { waitUntil: 'domcontentloaded', timeout: 15000 });
      await page.evaluate(async () => {
        await document.fonts.ready;
        document.querySelectorAll('video').forEach(video => { video.pause(); try { video.currentTime = 0; } catch (_) {} });
      });
      await page.waitForTimeout(400);
      const metrics = await page.evaluate(() => {
        const rect = selector => {
          const element = document.querySelector(selector);
          if (!element) return null;
          const box = element.getBoundingClientRect();
          return { x: box.x, y: box.y, width: box.width, height: box.height };
        };
        return {
          campaignDom: document.querySelectorAll('[data-campaign-id]').length,
          banner: rect('[data-campaign-mount]'), video: rect('.hero__media'),
          tiers: document.querySelectorAll('[data-tier-id]').length,
          badges: document.querySelectorAll('.tier-card__badge').length,
          marketCards: document.querySelectorAll('.market-card').length,
          summary: !!document.querySelector('#site-index'),
          overflowX: document.documentElement.scrollWidth > innerWidth
        };
      });
      const external = requests.filter(value => /^https?:/i.test(value));
      const row = { name, label, metrics, external, errors, requestCount: requests.length };
      report.pages.push(row);
      report.requests[name + '@' + label] = requests;
      console.log(`FILE_OFFLINE ${name} ${label} external=${external.length} errors=${errors.length} overflow=${metrics.overflowX} campaignDom=${metrics.campaignDom}`);
      if (name === 'index.html') {
        metrics.intersectionArea = intersection(metrics.banner, metrics.video);
        console.log(`BANNER_VIDEO ${label} intersectionArea=${metrics.intersectionArea}`);
        await page.screenshot({ path: path.join(OUT, `after-${label}.png`), animations: 'disabled' });
        if (label === 'desktop-1440') {
          await page.click('[data-campaign-close]');
          await page.waitForTimeout(100);
          const closed = await page.evaluate(() => ({
            dom: document.querySelectorAll('[data-campaign-id]').length,
            stored: localStorage.getItem('marguerite.campaign.closed')
          }));
          await page.reload({ waitUntil: 'domcontentloaded', timeout: 15000 });
          await page.waitForTimeout(150);
          const afterReload = await page.evaluate(() => document.querySelectorAll('[data-campaign-id]').length);
          report.checks.closePersistence = { closed, afterReload };
          console.log(`BANNER_CLOSE domAfterClose=${closed.dom} domAfterReload=${afterReload} stored=${closed.stored}`);
        }
      }
      if (name === 'license.html') await page.screenshot({ path: path.join(OUT, `license-${label}.png`), animations: 'disabled' });
      if (name === 'market.html') await page.screenshot({ path: path.join(OUT, `market-${label}.png`), animations: 'disabled' });
      await context.close();
    }
  }
  {
    const context = await browser.newContext({ viewport: { width: 1440, height: 1000 }, reducedMotion: 'reduce' });
    await context.setOffline(true);
    await context.addInitScript(() => { window.MARGUERITE_PRICING_AT = '2027-01-01T00:00:00+08:00'; });
    const page = await context.newPage();
    await page.goto(url('index.html'), { waitUntil: 'domcontentloaded', timeout: 15000 });
    await page.waitForTimeout(150);
    report.checks.expiredCampaignDom = await page.evaluate(() => document.querySelectorAll('[data-campaign-id]').length);
    console.log(`CAMPAIGN_EXPIRED_DOM count=${report.checks.expiredCampaignDom}`);
    await context.close();
  }
  await browser.close();
  fs.writeFileSync(path.join(OUT, 'website-browser.json'), JSON.stringify(report, null, 2));
  const failed = report.pages.some(row => row.external.length || row.errors.length || row.metrics.overflowX) ||
    report.pages.some(row => row.name === 'index.html' && row.metrics.intersectionArea !== 0) ||
    report.pages.some(row => row.name === 'license.html' && (row.metrics.tiers !== 4 || row.metrics.badges < 1)) ||
    report.pages.some(row => row.name === 'market.html' && row.metrics.marketCards !== 5) ||
    report.checks.expiredCampaignDom !== 0 || !report.checks.closePersistence || report.checks.closePersistence.afterReload !== 0;
  console.log(`BROWSER_GATE ${failed ? 'FAIL' : 'PASS'}`);
  process.exit(failed ? 1 : 0);
})().catch(error => { console.error(error); process.exit(1); });
