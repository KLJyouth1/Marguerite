#!/usr/bin/env node
// 真实浏览器测量 + 截图：用仓库已有的 playwright（.tmp/npmci/node_modules）驱动本机 Chromium/Chrome。
// 不联网安装任何东西；页面以 file:// 打开，等价于"双击 index.html"。
import { createRequire } from 'node:module';
import { writeFileSync, mkdirSync, existsSync } from 'node:fs';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const require = createRequire(import.meta.url);
const root = dirname(dirname(fileURLToPath(import.meta.url)));

const PW_CANDIDATES = [
  'D:/Downloads/Marguerite/.tmp/npmci/node_modules/playwright',
  process.env.PW_PATH
].filter(Boolean);
let pw = null, pwPath = null;
for (const p of PW_CANDIDATES) {
  try { pw = require(p); pwPath = p; break; } catch (e) { /* next */ }
}
if (!pw) { console.error('无法加载 playwright（未联网安装）'); process.exit(2); }

const INDEX = join(root, 'index.html');
const FILE_URL = pathToFileURL(INDEX).href;
const SHOTS = join(root, 'shots');
if (!existsSync(SHOTS)) mkdirSync(SHOTS, { recursive: true });

const out = { ranAt: new Date().toISOString(), pwPath, fileUrl: FILE_URL, runs: {}, screenshots: [] };
const log = (...a) => console.log(...a);

async function launch() {
  const { chromium } = pw;
  try {
    return { browser: await chromium.launch(), mode: 'bundled-chromium' };
  } catch (e) {
    const exe = 'C:/Program Files/Google/Chrome/Application/chrome.exe';
    return { browser: await chromium.launch({ executablePath: exe }), mode: 'system-chrome' };
  }
}

const fpsStats = (arr) => {
  if (!arr.length) return null;
  const s = arr.slice().sort((a, b) => a - b);
  const avg = arr.reduce((a, b) => a + b, 0) / arr.length;
  return {
    frames: arr.length,
    avgFrameMs: +avg.toFixed(2),
    fps: +(1000 / avg).toFixed(1),
    p95FrameMs: +s[Math.floor(s.length * 0.95)].toFixed(2),
    worstFrameMs: +s[s.length - 1].toFixed(2)
  };
};

async function openPage(browser, vp, query = '', reduced = false) {
  const ctx = await browser.newContext({
    viewport: vp, deviceScaleFactor: 1,
    reducedMotion: reduced ? 'reduce' : 'no-preference'
  });
  const page = await ctx.newPage();
  const rec = { requests: [], pageErrors: [], consoleErrors: [] };
  page.on('request', (r) => rec.requests.push(r.url()));
  page.on('pageerror', (e) => rec.pageErrors.push(String(e)));
  page.on('console', (m) => { if (m.type() === 'error') rec.consoleErrors.push(m.text()); });
  await page.goto(FILE_URL + query, { waitUntil: 'load' });
  await page.waitForFunction('window.__DEMO__ && window.__DEMO__.ready === true', null, { timeout: 20000 });
  await page.waitForTimeout(500);
  return { ctx, page, rec };
}

const sampleFrames = (page, ms) => page.evaluate((ms) => new Promise((res) => {
  const t = []; let last = performance.now(); const t0 = last;
  function f(now) { t.push(now - last); last = now; if (now - t0 < ms) requestAnimationFrame(f); else res(t); }
  requestAnimationFrame(f);
}), ms);

async function run() {
  const { browser, mode } = await launch();
  out.browserMode = mode;
  out.browserVersion = await browser.version();

  /* ================= 桌面 1440x900 ================= */
  {
    const vp = { width: 1440, height: 900 };
    const { ctx, page, rec } = await openPage(browser, vp);
    const t = Date.now();
    const info = await page.evaluate(() => {
      const nav = performance.getEntriesByType('navigation')[0] || {};
      const fcp = performance.getEntriesByName('first-contentful-paint')[0];
      return {
        firstFrameMs: window.__DEMO__.firstFrameMs,
        fcpMs: fcp ? +fcp.startTime.toFixed(1) : null,
        domInteractiveMs: nav.domInteractive ? +nav.domInteractive.toFixed(1) : null,
        loadEventEndMs: nav.loadEventEnd ? +nav.loadEventEnd.toFixed(1) : null,
        readyAtMs: +performance.now().toFixed(1),
        caps: window.__DEMO__.caps,
        degradeReason: window.__DEMO__.degradeReason || null,
        quads: window.__DEMO__.probe().quads,
        canvasSize: window.__DEMO__.probe().size,
        drawMs: +window.__DEMO__.probe().drawMs.toFixed(2),
        title: document.title
      };
    });

    const idle = await sampleFrames(page, 2000);
    await page.evaluate(() => {
      window.__ramp = setInterval(() => {
        const v = (Math.sin(performance.now() / 500) + 1) / 2;
        window.__DEMO__.setExplode(v);
      }, 16);
    });
    const busy = await sampleFrames(page, 2000);
    await page.evaluate(() => clearInterval(window.__ramp));

    /* 拆解 0 / 100：几何分离与"不飞出视口"检查 */
    const geo = await page.evaluate(async () => {
      const nextFrame = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
      const snap = async (v) => {
        window.__DEMO__.setExplode(v / 100);
        await nextFrame();
        const p = window.__DEMO__.probe();
        const ids = Object.keys(p.boxes);
        const cs = ids.map((id) => p.boxes[id]);
        const span = {
          minX: Math.min(...cs.map((b) => b.x0)), maxX: Math.max(...cs.map((b) => b.x1)),
          minY: Math.min(...cs.map((b) => b.y0)), maxY: Math.max(...cs.map((b) => b.y1))
        };
        const centers = cs.map((b) => b.cx).sort((a, b) => a - b);
        let minGap = Infinity;
        for (let i = 1; i < centers.length; i++) minGap = Math.min(minGap, centers[i] - centers[i - 1]);
        return { explode: v, parts: ids.length, span, minCenterGapPx: +minGap.toFixed(1), canvas: p.size };
      };
      const a = await snap(0), b = await snap(50), c = await snap(100);
      window.__DEMO__.setExplode(0.35);
      await nextFrame();
      return { at0: a, at50: b, at100: c };
    });

    /* 中央 -> 左栏 双向联动：真实点击画布 */
    const before = await page.evaluate(() => window.__DEMO__.state.selected);
    const box = await page.locator('#stage').boundingBox();
    let clickedTo = null;
    for (const [fx, fy] of [[0.5, 0.5], [0.42, 0.48], [0.6, 0.52], [0.35, 0.5], [0.66, 0.47]]) {
      await page.mouse.click(box.x + box.width * fx, box.y + box.height * fy);
      const sel = await page.evaluate(() => window.__DEMO__.state.selected);
      if (sel !== before) { clickedTo = { sel, fx, fy }; break; }
    }
    const treeSel = await page.evaluate(() => {
      const el = document.querySelector('.titem[aria-selected="true"]');
      return el ? el.dataset.id : null;
    });
    /* 左栏 -> 中央：点击零件树条目 */
    await page.locator('.titem[data-id="comb-liner"]').click();
    const afterTree = await page.evaluate(() => ({
      selected: window.__DEMO__.state.selected,
      pTitle: document.getElementById('pTitle').textContent,
      sparkShown: !!document.getElementById('chMax').textContent
    }));

    /* 时间轴拖段：拖动第 2 段，检查工况数值变化 */
    const segBefore = await page.evaluate(() => ({ seg: [...window.__DEMO__.state.seg], n1: window.__DEMO__.state.n1 }));
    const seg2 = await page.locator('.seg').nth(1).boundingBox();
    await page.mouse.move(seg2.x + seg2.width * 0.2, seg2.y + seg2.height / 2);
    await page.mouse.down();
    await page.mouse.move(seg2.x + seg2.width * 0.85, seg2.y + seg2.height / 2, { steps: 12 });
    await page.mouse.up();
    const segAfter = await page.evaluate(() => ({ seg: [...window.__DEMO__.state.seg], n1: window.__DEMO__.state.n1, activeSeg: window.__DEMO__.state.activeSeg }));

    /* 键盘：方向键调滑块 */
    await page.focus('#explode');
    const ex0 = await page.evaluate(() => Number(document.getElementById('explode').value));
    await page.keyboard.press('ArrowRight');
    await page.keyboard.press('ArrowRight');
    const ex1 = await page.evaluate(() => Number(document.getElementById('explode').value));

    /* 键盘走查：Tab 逐步记录焦点 */
    await page.evaluate(() => { document.body.setAttribute('tabindex', '-1'); document.body.focus(); document.body.removeAttribute('tabindex'); });
    const stops = [];
    for (let i = 0; i < 34; i++) {
      await page.keyboard.press('Tab');
      const d = await page.evaluate(() => {
        const a = document.activeElement;
        if (!a || a === document.body) return { tag: 'BODY', id: null, cls: '', label: '' };
        return {
          tag: a.tagName, id: a.id || null, cls: String(a.className || ''),
          label: (a.getAttribute('aria-label') || a.textContent || '').trim().replace(/\s+/g, ' ').slice(0, 26)
        };
      });
      stops.push(d);
    }
    /* Enter 选部件 */
    await page.evaluate(() => {
      const it = document.querySelector('.titem[data-id="lpt-r2"]');
      document.querySelectorAll('.titem').forEach((n) => (n.tabIndex = -1));
      it.tabIndex = 0; it.focus();
    });
    await page.keyboard.press('Enter');
    const enterSel = await page.evaluate(() => window.__DEMO__.state.selected);

    /* 复原到展示状态并截图 */
    await page.evaluate(() => { window.__DEMO__.setExplode(0.35); window.__DEMO__.select('fan-rotor'); });
    await page.waitForTimeout(600);
    const shot1 = join(SHOTS, 'desktop-1440.png');
    await page.screenshot({ path: shot1 });
    out.screenshots.push({ path: 'shots/desktop-1440.png', viewport: vp });

    await page.evaluate(() => window.__DEMO__.setExplode(0));
    await page.waitForTimeout(350);
    await page.screenshot({ path: join(SHOTS, 'explode-0.png') });
    await page.evaluate(() => window.__DEMO__.setExplode(1));
    await page.waitForTimeout(350);
    await page.screenshot({ path: join(SHOTS, 'explode-100.png') });
    out.screenshots.push({ path: 'shots/explode-0.png', viewport: vp }, { path: 'shots/explode-100.png', viewport: vp });

    const required = await page.evaluate(() => ({
      disclaimer: document.body.innerText.includes('演示参数，非真实机型数据'),
      degradeText: document.body.innerText.includes('当前设备不支持 3D，已降级为静态视图'),
      treeItems: document.querySelectorAll('.titem').length,
      segs: document.querySelectorAll('.seg').length,
      tabs: document.querySelectorAll('.tab').length
    }));

    const final = await page.evaluate(() => ({
      pageErrors: window.__DEMO__.errors.slice(),
      frames: window.__DEMO__.frames
    }));

    const externalReqs = rec.requests.filter((u) => !u.startsWith('file:'));
    out.runs.desktop1440 = {
      viewport: vp,
      info,
      fpsIdle: fpsStats(idle),
      fpsInteracting: fpsStats(busy),
      geometry: geo,
      linkSelect: { before, clickedTo, treeSelected: treeSel, afterTreeClick: afterTree },
      timelineDrag: { before: segBefore, after: segAfter },
      keyboardSlider: { before: ex0, after: ex1 },
      keyboardWalkthrough: { stops: stops.length, sequence: stops },
      enterSelect: enterSel,
      required,
      requests: { total: rec.requests.length, external: externalReqs.length, externalList: externalReqs },
      pageErrors: rec.pageErrors.concat(final.pageErrors),
      consoleErrors: rec.consoleErrors,
      measuredInMs: Date.now() - t
    };
    await ctx.close();
  }

  /* ================= 移动 390x844 ================= */
  {
    const vp = { width: 390, height: 844 };
    const { ctx, page, rec } = await openPage(browser, vp);
    const overflow = await page.evaluate(() => {
      const de = document.documentElement;
      const bad = [];
      document.querySelectorAll('*').forEach((n) => {
        const r = n.getBoundingClientRect();
        if (r.width > 0 && r.right > window.innerWidth + 0.6) {
          bad.push({ tag: n.tagName, id: n.id || null, cls: String(n.className || '').slice(0, 30), right: +r.right.toFixed(1) });
        }
      });
      return {
        innerWidth: window.innerWidth,
        docScrollWidth: de.scrollWidth,
        bodyScrollWidth: document.body.scrollWidth,
        clientWidth: de.clientWidth,
        overflowPx: de.scrollWidth - window.innerWidth,
        offenders: bad.slice(0, 12)
      };
    });
    const panels = await page.evaluate(() => ['tree', 'view', 'params'].map((p) => {
      const n = document.getElementById('panel-' + p);
      return { panel: p, display: getComputedStyle(n).display };
    }));
    const idleM = await sampleFrames(page, 2000);
    await page.screenshot({ path: join(SHOTS, 'mobile-390.png') });
    out.screenshots.push({ path: 'shots/mobile-390.png', viewport: vp });
    /* 切换到参数面板截图（证明可切换纵向布局） */
    await page.locator('.mobswitch button[data-panel="params"]').click();
    await page.waitForTimeout(300);
    await page.screenshot({ path: join(SHOTS, 'mobile-390-params.png') });
    out.screenshots.push({ path: 'shots/mobile-390-params.png', viewport: vp });

    const externalReqs = rec.requests.filter((u) => !u.startsWith('file:'));
    out.runs.mobile390 = {
      viewport: vp,
      overflow,
      panels,
      fpsIdle: fpsStats(idleM),
      requests: { total: rec.requests.length, external: externalReqs.length, externalList: externalReqs },
      pageErrors: rec.pageErrors,
      consoleErrors: rec.consoleErrors
    };
    await ctx.close();
  }

  /* ================= 降级视图（?degrade=1） ================= */
  {
    const vp = { width: 1440, height: 900 };
    const { ctx, page, rec } = await openPage(browser, vp, '?degrade=1');
    const d = await page.evaluate(() => {
      const layer = document.getElementById('degrade');
      const img = document.getElementById('degradeImg');
      const note = layer.querySelector('.degrade-note b');
      return {
        visible: getComputedStyle(layer).display !== 'none',
        text: note.textContent,
        imgLen: (img.getAttribute('src') || '').length,
        imgRendered: img.complete && img.naturalWidth > 0,
        canvasPainted: !!document.getElementById('stage').width,
        degradeReason: window.__DEMO__.degradeReason
      };
    });
    await page.waitForTimeout(300);
    await page.screenshot({ path: join(SHOTS, 'degrade-1440.png') });
    out.screenshots.push({ path: 'shots/degrade-1440.png', viewport: vp });
    out.runs.degrade = { viewport: vp, ...d, pageErrors: rec.pageErrors, consoleErrors: rec.consoleErrors };
    await ctx.close();
  }

  /* ================= prefers-reduced-motion ================= */
  {
    const vp = { width: 1440, height: 900 };
    const { ctx, page } = await openPage(browser, vp, '', true);
    const a = await page.evaluate(() => window.__DEMO__.state.spinAngle);
    await page.waitForTimeout(700);
    const b = await page.evaluate(() => window.__DEMO__.state.spinAngle);
    out.runs.reducedMotion = { spinBefore: a, spinAfter700ms: b, frozen: Math.abs(b - a) < 1e-9 };
    await ctx.close();
  }

  writeFileSync(join(root, 'tools', 'measure.json'), JSON.stringify(out, null, 2), 'utf8');
  log('=== SUMMARY ===');
  log('browser:', out.browserMode, out.browserVersion, 'via', pwPath);
  const d1 = out.runs.desktop1440, m1 = out.runs.mobile390;
  log('desktop firstFrameMs:', d1.info.firstFrameMs, 'fcp:', d1.info.fcpMs, 'quads:', d1.info.quads, 'drawMs:', d1.info.drawMs);
  log('desktop fps idle:', d1.fpsIdle.fps, 'interacting:', d1.fpsInteracting.fps, 'p95:', d1.fpsInteracting.p95FrameMs);
  log('external requests desktop/mobile:', d1.requests.external, m1.requests.external, 'total:', d1.requests.total, m1.requests.total);
  log('pageErrors desktop/mobile:', d1.pageErrors.length, m1.pageErrors.length, 'consoleErrors:', d1.consoleErrors.length, m1.consoleErrors.length);
  log('mobile overflow px:', m1.overflow.overflowPx, 'docScrollWidth:', m1.overflow.docScrollWidth, 'offenders:', m1.overflow.offenders.length);
  log('keyboard stops:', d1.keyboardWalkthrough.stops, 'slider 35->', d1.keyboardSlider.after);
  log('degrade:', out.runs.degrade.visible, out.runs.degrade.imgRendered, out.runs.degrade.text);
  log('reducedMotion frozen:', out.runs.reducedMotion.frozen);
  await browser.close();
}

run().catch((e) => { console.error('MEASURE_FAILED', e && e.stack || e); process.exit(1); });