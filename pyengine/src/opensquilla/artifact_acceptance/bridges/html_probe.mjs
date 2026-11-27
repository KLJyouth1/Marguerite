/**
 * HTML 产物验收探针（Node + Playwright）。
 *
 * 为什么用 Node 而不是 Python：本仓 `webui/node_modules/playwright` 已随前端依赖存在，
 * 复用它不需要额外下载浏览器；Python 侧只负责调度与归类。
 *
 * 协议：`node html_probe.mjs <request.json>`，结果以单个 JSON 打到 stdout。
 * 请求：{ url, viewport:{width,height}, evidenceDir, allowNetwork, maxScreenshots, mobile }
 * 响应：{ ok, findings:[], notChecked:[], checks:[], meta:{} }
 *
 * 这里只做**测量**，不做「好不好看」的判断。每条 finding 都带坐标或计数，
 * 让驳回方（dual_review）能用独立方法复核。
 */

import fs from 'node:fs';
import path from 'node:path';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);

/** file:///D:/x/y.js → D:\x\y.js（仅用于判断「文件到底在不在盘上」）。 */
function fileUrlToLocalPath(raw) {
  if (!/^file:/i.test(raw)) return null;
  try {
    let p = decodeURIComponent(new URL(raw).pathname);
    if (/^\/[A-Za-z]:/.test(p)) p = p.slice(1);
    return p;
  } catch {
    return null;
  }
}

function loadPlaywright() {
  const tried = [];
  const explicit = process.env.OPENSSQUILLA_PLAYWRIGHT_PATH;
  const roots = [
    explicit,
    ...(process.env.NODE_PATH || '').split(path.delimiter).filter(Boolean),
    process.cwd(),
  ].filter(Boolean);
  for (const root of roots) {
    try {
      return { pw: require(require.resolve('playwright', { paths: [root] })), from: root };
    } catch (err) {
      tried.push(`playwright@${root}`);
    }
    try {
      return { pw: require(require.resolve('playwright-core', { paths: [root] })), from: root };
    } catch (err) {
      tried.push(`playwright-core@${root}`);
    }
  }
  try {
    return { pw: require('playwright'), from: 'node_modules' };
  } catch (err) {
    tried.push('playwright@bare');
  }
  return { pw: null, tried };
}

const PLACEHOLDER_PATTERNS = [
  [/lorem\s+ipsum/i, 'Lorem ipsum 占位文案'],
  [/\bTODO\b/, 'TODO 未完成标记'],
  [/\bFIXME\b/, 'FIXME 未修复标记'],
  [/\bTBD\b/, 'TBD 待定标记'],
  [/\bxxx\b/i, 'xxx 占位符'],
  [/待补充|待填写|待完善|此处填写/, '中文占位文案'],
  [/示例文本|示例内容|占位文本|占位内容/, '中文示例/占位文案'],
  [/\{\{.*?\}\}/, '未替换的模板占位符'],
  [/点击(?:此处)?添加/, '编辑器占位提示'],
  [/your text here/i, '英文占位提示'],
];

// 证据文件名要人能认：<code>__<序号>__<选择器>，全部压成 ASCII 短横线。
// base64 命名虽然稳定，但用户点开证据目录时看到的是乱码串，等于证据不可读。
function shotFileName(code, selector, seq, prefix = '') {
  const slug = `${prefix ? `${prefix}-` : ''}${code}__${String(seq).padStart(2, '0')}__${selector}`
    .replace(/[^A-Za-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
    .toLowerCase()
    .slice(0, 80);
  return `${slug || 'shot'}.png`;
}

function classify(req, raw, pageErrors, consoleErrors, resourceErrors, blockedExternal, opts = {}) {
  const label = opts.label || '';
  const geometryOnly = Boolean(opts.geometryOnly);
  const findings = [];
  const checks = [];
  const notChecked = [];
  const shotTargets = [];
  const push = (code, status, detail) => checks.push({ code, status, detail });
  const finding = (code, location, message, evidence, severity = 'error', remedy = '') =>
    findings.push({
      code,
      location: label ? `${label} ${location}` : location,
      message,
      severity,
      evidence: label ? { ...evidence, viewportLabel: label } : evidence,
      remedy,
      _shot: null,
    });

  const { viewport, doc, items, bodyText } = raw;

  // 1. 横向滚动溢出
  const overflowX = doc.scrollWidth - doc.clientWidth;
  if (overflowX > 1) {
    finding(
      'html.horizontal_overflow',
      'html > body',
      `页面横向滚动 ${overflowX}px（scrollWidth=${doc.scrollWidth}, clientWidth=${doc.clientWidth}）`,
      { scrollWidth: doc.scrollWidth, clientWidth: doc.clientWidth, overflowPx: overflowX },
      'error',
      '收窄超宽元素（width/max-width/min-width/负 margin）或给容器加 max-width:100%',
    );
    push('html.horizontal_overflow', 'fail', `overflow ${overflowX}px`);
    const worst = items
      .filter((it) => it.rect.right > viewport.width + 1 && it.rect.width > 0)
      .sort((a, b) => b.rect.right - a.rect.right)
      .slice(0, 3);
    if (worst.length) shotTargets.push({ code: 'html.horizontal_overflow', selectors: worst.map((i) => i.selector) });
  } else {
    push('html.horizontal_overflow', 'pass', '无横向滚动');
  }

  // 2. 元素超出视口
  const offscreen = items.filter(
    (it) => it.rect.width > 0 && (it.rect.right > viewport.width + 1 || it.rect.x < -1),
  );
  if (offscreen.length) {
    const top = offscreen.slice(0, 8);
    for (const it of top) {
      finding(
        'html.element_offscreen',
        it.selector,
        `元素超出视口：left=${Math.round(it.rect.x)}, right=${Math.round(it.rect.right)}, viewport=${viewport.width}`,
        { rect: it.rect, viewport: viewport.width, overflowRightPx: Math.round(Math.max(0, it.rect.right - viewport.width)) },
        'error',
        '调整定位/宽度或改用响应式换行',
      );
    }
    push('html.element_offscreen', 'fail', `${offscreen.length} 个元素越界`);
    shotTargets.push({ code: 'html.element_offscreen', selectors: top.map((i) => i.selector) });
  } else {
    push('html.element_offscreen', 'pass', '无越界元素');
  }

  // 3. 文字被截断（scrollWidth > clientWidth 且 overflow 隐藏）
  const clipped = items.filter((it) => {
    if (!it.text) return false;
    // sr-only（无障碍隐藏文字）的典型实现就是 1px 宽/高 + overflow:hidden。
    // 真实产物 4/4 处「文字被截断」都是这种 label —— 量具误判，不是截断。
    if (it.rect.width <= 1 || it.rect.height <= 1) return false;
    const hiddenX = ['hidden', 'clip'].includes(it.overflowX);
    const hiddenY = ['hidden', 'clip'].includes(it.overflowY);
    const clipX = hiddenX && it.scroll.width > it.scroll.clientWidth + 1;
    const clipY = hiddenY && it.scroll.height > it.scroll.clientHeight + 1;
    return clipX || clipY;
  });
  if (clipped.length) {
    for (const it of clipped.slice(0, 12)) {
      // 消息必须点名真正触发的那个轴：之前无论横竖都写成
      // 「scrollWidth=260 > clientWidth=260」，等于给了一份自相矛盾的证据。
      const clipX = it.scroll.width > it.scroll.clientWidth + 1;
      const axis = clipX
        ? `横向 scrollWidth=${it.scroll.width} > clientWidth=${it.scroll.clientWidth}`
        : `纵向 scrollHeight=${it.scroll.height} > clientHeight=${it.scroll.clientHeight}`;
      finding(
        'html.text_clipped',
        it.selector,
        `文字被截断：「${it.text.slice(0, 40)}」${axis}`,
        {
          selector: it.selector,
          text: it.text.slice(0, 120),
          scrollWidth: it.scroll.width,
          clientWidth: it.scroll.clientWidth,
          scrollHeight: it.scroll.height,
          clientHeight: it.scroll.clientHeight,
          overflowX: it.overflowX,
          overflowY: it.overflowY,
          textOverflow: it.textOverflow,
          lineClamp: it.lineClamp,
          display: it.display,
          title: it.title,
          rangeRect: it.rangeRect,
          rect: it.rect,
        },
        'error',
        '放大容器、允许换行，或确认是「有意省略」并补 title 属性',
      );
    }
    push('html.text_clipped', 'fail', `${clipped.length} 处截断`);
    shotTargets.push({ code: 'html.text_clipped', selectors: clipped.slice(0, 8).map((i) => i.selector) });
  } else {
    push('html.text_clipped', 'pass', '无文字截断');
  }

  // 移动视口复用同一个 classify，但只跑几何三项：控制台/404/占位这些在桌面
  // 已经判过一遍，重复跑只会让同一个问题出现两次。
  if (geometryOnly) {
    return { findings, checks, notChecked, shotTargets };
  }

  // 4. 资源 404 / 加载失败
  if (resourceErrors.length) {
    for (const err of resourceErrors.slice(0, 20)) {
      finding(
        'html.resource_error',
        err.url,
        `资源加载失败：HTTP ${err.status || 'ERROR'} ${err.url}`,
        { url: err.url, status: err.status, resourceType: err.resourceType, error: err.error || '' },
        'error',
        '修正路径或移除失效引用',
      );
    }
    push('html.resource_error', 'fail', `${resourceErrors.length} 个资源失败`);
  } else {
    push('html.resource_error', 'pass', '无资源 404');
  }

  // 5. 空链接
  const emptyAnchors = items.filter((it) => it.tag === 'a' && (it.href === null || it.href === '' || it.href === '#'));
  if (emptyAnchors.length) {
    finding(
      'html.empty_anchor',
      emptyAnchors[0].selector,
      `${emptyAnchors.length} 个链接的 href 为空或 "#"`,
      { count: emptyAnchors.length, selectors: emptyAnchors.slice(0, 20).map((i) => i.selector) },
      'error',
      '给出真实目标或改成 <button>',
    );
    push('html.empty_anchor', 'fail', `${emptyAnchors.length} 个空链接`);
  } else {
    push('html.empty_anchor', 'pass', '无空链接');
  }

  // 6. 占位文案
  const placeholders = [];
  for (const [re, label] of PLACEHOLDER_PATTERNS) {
    const m = bodyText.match(re);
    if (m) placeholders.push({ label, sample: bodyText.slice(Math.max(0, m.index - 30), m.index + 60) });
  }
  if (placeholders.length) {
    finding(
      'html.placeholder_copy',
      'body',
      `页面含 ${placeholders.length} 类占位文案：${placeholders.map((p) => p.label).join('、')}`,
      { matches: placeholders.slice(0, 10) },
      'error',
      '替换为真实文案',
    );
    push('html.placeholder_copy', 'fail', `${placeholders.length} 类占位`);
  } else {
    push('html.placeholder_copy', 'pass', '无占位文案');
  }

  // 7. 图片缺 alt
  const imgs = items.filter((it) => it.tag === 'img');
  const noAlt = imgs.filter((it) => it.alt === null);
  if (noAlt.length) {
    finding(
      'html.image_missing_alt',
      noAlt[0].selector,
      `${noAlt.length} 张图片完全没有 alt 属性`,
      { count: noAlt.length, selectors: noAlt.slice(0, 20).map((i) => i.selector), srcs: noAlt.slice(0, 20).map((i) => i.src) },
      'error',
      '补 alt（装饰性图片用 alt=""）',
    );
    push('html.image_missing_alt', 'fail', `${noAlt.length} 张缺 alt`);
  } else {
    push('html.image_missing_alt', 'pass', `${imgs.length} 张图片均有 alt`);
  }

  // 8. 图片 0 尺寸
  // 「未加载完」不等于「破图」：真实产物上 4/4 处 0 尺寸都是 600KB+ 的真实 PNG，
  // 只是还没解码完。只有 complete === true 且 naturalWidth 仍为 0 才是真破图。
  const pendingImages = imgs.filter((it) => it.complete === false);
  const zero = imgs.filter(
    (it) => it.complete !== false && (it.naturalWidth === 0 || it.naturalHeight === 0),
  );
  if (pendingImages.length) {
    notChecked.push({
      code: 'html.images_pending_load',
      reason: `${pendingImages.length} 张图片在采集时仍未加载完（多为 lazy/大图），未按破图判定`,
    });
  }
  if (zero.length) {
    for (const it of zero.slice(0, 10)) {
      finding(
        'html.image_zero_size',
        it.selector,
        `图片未加载或尺寸为 0：${it.src}`,
        { src: it.src, naturalWidth: it.naturalWidth, naturalHeight: it.naturalHeight, rect: it.rect },
        'error',
        '修正图片路径或替换占位图',
      );
    }
    push('html.image_zero_size', 'fail', `${zero.length} 张图片尺寸为 0`);
  } else {
    push('html.image_zero_size', 'pass', '无 0 尺寸图片');
  }

  // 9. 控制台报错
  const errors = [...consoleErrors, ...pageErrors];
  if (errors.length) {
    for (const err of errors.slice(0, 20)) {
      finding('html.console_error', err.where || 'console', `控制台报错：${err.text}`, { text: err.text, where: err.where }, 'error', '修复运行时异常');
    }
    push('html.console_error', 'fail', `${errors.length} 条报错`);
  } else {
    push('html.console_error', 'pass', '无控制台报错');
  }

  // 10. 首屏关键内容缺失
  const firstScreen = items.filter(
    (it) =>
      it.rect.y < viewport.height &&
      it.rect.bottom > 0 &&
      (it.text.trim().length >= 12 ||
        ['h1', 'h2', 'h3'].includes(it.tag) ||
        (it.tag === 'img' && it.naturalWidth > 0)),
  );
  if (!firstScreen.length) {
    finding(
      'html.first_screen_empty',
      'viewport(0,0)-' + `${viewport.width},${viewport.height}`,
      '首屏没有任何标题、正文或有效图片',
      { viewport, bodyTextLength: bodyText.length, itemCount: items.length },
      'error',
      '补齐首屏主标题与关键内容',
    );
    push('html.first_screen_empty', 'fail', '首屏为空');
  } else {
    push('html.first_screen_empty', 'pass', `${firstScreen.length} 个首屏内容元素`);
  }

  // 11. 外部资源未加载（离线导致，必须如实记为未覆盖而不是判 404）
  if (blockedExternal.length) {
    notChecked.push({
      code: 'html.external_resources',
      reason: `离线模式拦截了 ${blockedExternal.length} 个外部请求（未联网核验其可用性）`,
    });
  }

  // 12. 响应式：移动端视口未检查（单次只跑一个视口）
  notChecked.push({
    code: 'html.mobile_viewport',
    reason: '本次只检查桌面视口；移动端需单独跑 --viewport 390x844',
  });

  return { findings, checks, notChecked, shotTargets };
}

async function main() {
  const requestPath = process.argv[2];
  if (!requestPath) {
    process.stdout.write(JSON.stringify({ ok: false, error: 'missing request json path' }));
    return;
  }
  const request = JSON.parse(fs.readFileSync(requestPath, 'utf8'));
  const { pw, from, tried } = loadPlaywright();
  if (!pw) {
    process.stdout.write(
      JSON.stringify({
        ok: false,
        reason: 'playwright unavailable',
        tried: tried || [],
        notChecked: [
          { code: 'html.browser', reason: `未找到 Playwright：已尝试 ${(tried || []).join(', ')}` },
        ],
      }),
    );
    return;
  }

  const viewport = request.viewport || { width: 1440, height: 900 };
  const evidenceDir = request.evidenceDir || '';
  const maxScreenshots = request.maxScreenshots ?? 20;
  const allowNetwork = Boolean(request.allowNetwork);

  const resourceErrors = [];
  const consoleErrors = [];
  const pageErrors = [];
  const blockedExternal = [];
  const fileOriginRestricted = [];
  const abortedRequests = [];
  let shotCount = 0;

  const browser = await pw.chromium.launch({ headless: true });
  const context = await browser.newContext({ viewport });
  const page = await context.newPage();

  page.on('response', (resp) => {
    const status = resp.status();
    if (status >= 400) {
      resourceErrors.push({ url: resp.url(), status, resourceType: resp.request().resourceType() });
    }
  });
  page.on('requestfailed', (req) => {
    const url = req.url();
    const error = req.failure()?.errorText || 'request failed';
    // 1) ERR_ABORTED 是浏览器主动中断（媒体预加载、导航切换），不是加载失败。
    //    真实产物里 1.19MB 的 focus-pulse.mp3 就是这么被误报的。
    //    排除不等于隐身：记进 notChecked，报告里仍看得到「有几条被跳过了」。
    if (/ERR_ABORTED/.test(error)) {
      abortedRequests.push({ url, error });
      return;
    }
    // 2) 离线模式主动 abort 的外部请求不是「资源加载失败」——它连请求都没发出去。
    if (!allowNetwork && /^https?:/i.test(url)) {
      if (!blockedExternal.some((item) => item.url === url)) blockedExternal.push({ url });
      return;
    }
    // 3) file:// 下 ES module / fetch 会被 CORS 拦；文件明明在盘上，不能算资源缺失。
    const localPath = fileUrlToLocalPath(url);
    if (localPath && fs.existsSync(localPath)) {
      fileOriginRestricted.push({ url, error });
      return;
    }
    resourceErrors.push({
      url,
      status: 0,
      resourceType: req.resourceType(),
      error,
    });
  });
  page.on('console', (msg) => {
    if (msg.type() === 'error') consoleErrors.push({ text: msg.text(), where: 'console' });
  });
  page.on('pageerror', (err) => {
    pageErrors.push({ text: String(err && err.message ? err.message : err), where: 'pageerror' });
  });

  await context.route('**/*', (route) => {
    const url = route.request().url();
    if (!allowNetwork && /^https?:/i.test(url)) {
      blockedExternal.push({ url });
      route.abort().catch(() => {});
      return;
    }
    route.continue().catch(() => {});
  });

  let raw = null;
  let navError = null;
  // 采集函数只碰 DOM、不捕获外部变量，因此可以被序列化并在移动视口复用。
  let collectRef = null;
  try {
    await page.goto(request.url, { waitUntil: 'load', timeout: 20000 });
    await page.waitForTimeout(400);
    collectRef = () => {
      const de = document.documentElement;
      const vw = window.innerWidth;
      const vh = window.innerHeight;
      const all = Array.from(document.querySelectorAll('body *')).slice(0, 3000);
      const ownText = (el) =>
        Array.from(el.childNodes)
          .filter((n) => n.nodeType === 3)
          .map((n) => n.textContent || '')
          .join('')
          .trim();
      const selectorOf = (el) => {
        const parts = [];
        let cur = el;
        let depth = 0;
        while (cur && cur.nodeType === 1 && depth < 4) {
          let part = cur.tagName.toLowerCase();
          if (cur.id) {
            parts.unshift(`#${CSS.escape(cur.id)}`);
            break;
          }
          const parent = cur.parentElement;
          if (parent) {
            const sameTag = Array.from(parent.children).filter((c) => c.tagName === cur.tagName);
            if (sameTag.length > 1) part += `:nth-of-type(${sameTag.indexOf(cur) + 1})`;
          }
          parts.unshift(part);
          cur = cur.parentElement;
          depth += 1;
        }
        return parts.join(' > ');
      };
      const items = [];
      for (const el of all) {
        const s = getComputedStyle(el);
        if (s.display === 'none' || s.visibility === 'hidden' || parseFloat(s.opacity || '1') === 0) continue;
        const r = el.getBoundingClientRect();
        if (r.width <= 0 || r.height <= 0) continue;
        const text = ownText(el);
        const isImg = el.tagName === 'IMG';
        const isSvg = el.tagName.toLowerCase() === 'svg';
        if (!text && !isImg && !isSvg) continue;
        let rangeRect = null;
        if (text) {
          const range = document.createRange();
          range.selectNodeContents(el);
          const rr = range.getBoundingClientRect();
          rangeRect = { left: rr.left, top: rr.top, right: rr.right, bottom: rr.bottom, width: rr.width, height: rr.height };
        }
        items.push({
          selector: selectorOf(el),
          tag: el.tagName.toLowerCase(),
          id: el.id || '',
          text: text.slice(0, 200),
          rect: { x: r.x, y: r.y, width: r.width, height: r.height, right: r.right, bottom: r.bottom },
          scroll: { width: el.scrollWidth, height: el.scrollHeight, clientWidth: el.clientWidth, clientHeight: el.clientHeight },
          overflowX: s.overflowX,
          overflowY: s.overflowY,
          textOverflow: s.textOverflow,
          lineClamp: s.webkitLineClamp || s.lineClamp,
          display: s.display,
          whiteSpace: s.whiteSpace,
          title: el.getAttribute('title') || '',
          rangeRect,
          alt: isImg ? el.getAttribute('alt') : null,
          complete: isImg ? el.complete : null,
          naturalWidth: isImg ? el.naturalWidth : null,
          naturalHeight: isImg ? el.naturalHeight : null,
          src: isImg ? el.currentSrc || el.src || '' : '',
          href: el.tagName === 'A' ? el.getAttribute('href') : null,
        });
      }
      return {
        viewport: { width: vw, height: vh },
        doc: {
          scrollWidth: de.scrollWidth,
          clientWidth: de.clientWidth,
          scrollHeight: de.scrollHeight,
          clientHeight: de.clientHeight,
        },
        items,
        bodyText: document.body ? document.body.innerText.slice(0, 200000) : '',
      };
    };
    raw = await page.evaluate(collectRef);
  } catch (err) {
    navError = String(err && err.message ? err.message : err);
  }

  if (!raw) {
    await browser.close().catch(() => {});
    process.stdout.write(
      JSON.stringify({
        ok: false,
        reason: 'navigation failed',
        error: navError,
        notChecked: [{ code: 'html.browser', reason: `页面无法加载：${navError}` }],
      }),
    );
    return;
  }

  // 控制台噪声：`Failed to load resource` / `net::ERR_*` 已经由 requestfailed 通道单独判定
  // （重复记一遍会让同一个问题报两次）；file:// 下加载 ES module / fetch 被 CORS 拦是浏览器
  // 安全策略，不是产物缺陷 —— 真实产物上 6/35 个页面的「控制台报错」全是这两类。
  const noisePattern = /Failed to load resource|net::ERR_|CORS policy|origin 'null'/i;
  const droppedConsole = consoleErrors.filter((item) => noisePattern.test(item.text));
  const keptConsole = consoleErrors.filter((item) => !noisePattern.test(item.text));
  const result = classify(request, raw, pageErrors, keptConsole, resourceErrors, blockedExternal);
  if (droppedConsole.length) {
    result.notChecked.push({
      code: 'html.console_noise',
      reason: `已排除 ${droppedConsole.length} 条资源/CORS 噪声（file:// 与离线模式下不构成缺陷）`,
    });
  }
  if (fileOriginRestricted.length) {
    result.notChecked.push({
      code: 'html.file_origin_restricted',
      reason: `已排除 ${fileOriginRestricted.length} 个「文件在盘上但被 file:// 策略拦下」的资源，需 http 服务才能验`,
    });
  }
  if (abortedRequests.length) {
    result.notChecked.push({
      code: 'html.requests_aborted',
      reason: `已排除 ${abortedRequests.length} 个浏览器主动中断（ERR_ABORTED）的请求，未按加载失败判定`,
    });
  }

  // 截图证据：只给几何类问题拍，避免大页面几十张图拖慢验收。
  if (evidenceDir && result.shotTargets.length && shotCount < maxScreenshots) {
    fs.mkdirSync(evidenceDir, { recursive: true });
    const shotMap = new Map();
    for (const target of result.shotTargets) {
      for (const selector of target.selectors) {
        if (shotCount >= maxScreenshots) break;
        const key = `${target.code}|${selector}`;
        const file = path.join(evidenceDir, shotFileName(target.code, selector, shotCount));
        try {
          const locator = page.locator(selector).first();
          await locator.scrollIntoViewIfNeeded({ timeout: 1500 }).catch(() => {});
          await locator.screenshot({ path: file, timeout: 2500 });
          shotMap.set(key, file);
          shotCount += 1;
        } catch (err) {
          // 截不到不是缺陷本身，但要让调用方知道证据缺图。
          shotMap.set(key, null);
        }
      }
    }
    for (const f of result.findings) {
      // 精确命中优先（同一个 code 有多个元素时各拍各的），否则退到该 code 的第一张图。
      // 早期实现要求 location 与 selector 完全相等，导致「页面级横向溢出」这类
      // location 是 html > body、而截图目标是具体超宽元素的缺陷，永远拿不到证据。
      const target = result.shotTargets.find((t) => t.code === f.code);
      if (!target) continue;
      for (const sel of [f.location, ...target.selectors]) {
        const shot = shotMap.get(`${f.code}|${sel}`);
        if (shot) {
          f.evidence = { ...f.evidence, screenshot: shot };
          break;
        }
      }
      delete f._shot;
    }
  }

  // 移动视口：桌面通过不等于手机通过。窄屏横向溢出是用户最容易看见、
  // 而桌面截图永远看不出来的那类缺陷，所以默认真跑一遍。
  if (request.mobile !== false && collectRef) {
    const MOBILE = { width: 390, height: 844 };
    const label = `mobile(${MOBILE.width}px)`;
    try {
      await page.setViewportSize(MOBILE);
      await page.reload({ waitUntil: 'load', timeout: 20000 });
      await page.waitForTimeout(300);
      const mobileRaw = await page.evaluate(collectRef);
      const mobile = classify(
        request,
        mobileRaw,
        pageErrors,
        consoleErrors,
        resourceErrors,
        blockedExternal,
        { label, geometryOnly: true },
      );
      result.findings.push(...mobile.findings);
      for (const check of mobile.checks) {
        const existing = result.checks.find((c) => c.code === check.code);
        if (!existing) {
          result.checks.push(check);
          continue;
        }
        if (check.status === 'fail') existing.status = 'fail';
        existing.detail = `${existing.detail} / ${label}: ${check.detail}`;
      }
      if (evidenceDir && mobile.shotTargets.length && shotCount < maxScreenshots) {
        fs.mkdirSync(evidenceDir, { recursive: true });
        const mobileShots = new Map();
        for (const target of mobile.shotTargets) {
          for (const selector of target.selectors) {
            if (shotCount >= maxScreenshots) break;
            const file = path.join(evidenceDir, shotFileName(target.code, selector, shotCount, 'mobile'));
            try {
              const locator = page.locator(selector).first();
              await locator.scrollIntoViewIfNeeded({ timeout: 1500 }).catch(() => {});
              await locator.screenshot({ path: file, timeout: 2500 });
              shotCount += 1;
              mobileShots.set(`${target.code}|${selector}`, file);
            } catch (err) {
              // 截图失败不是缺陷本身，只是证据缺图。
            }
          }
        }
        for (const f of mobile.findings) {
          const target = mobile.shotTargets.find((t) => t.code === f.code);
          if (!target) continue;
          const exact = target.selectors.find((s) => f.location === `${label} ${s}`);
          const shot = mobileShots.get(`${f.code}|${exact ?? target.selectors[0]}`);
          if (shot) f.evidence = { ...f.evidence, screenshot: shot };
        }
      }
      result.notChecked = result.notChecked.filter((n) => n.code !== 'html.mobile_viewport');
    } catch (err) {
      result.notChecked.push({
        code: 'html.mobile_viewport',
        reason: `移动视口检查失败：${String(err && err.message ? err.message : err)}`,
      });
    }
  }

  await browser.close().catch(() => {});

  process.stdout.write(
    JSON.stringify({
      ok: true,
      playwrightFrom: from,
      checks: result.checks,
      findings: result.findings,
      notChecked: result.notChecked,
      meta: {
        url: request.url,
        viewport,
        mobileChecked: request.mobile !== false,
        itemCount: raw.items.length,
        blockedExternalCount: blockedExternal.length,
        screenshots: shotCount,
      },
    }),
  );
}

main().catch((err) => {
  process.stdout.write(JSON.stringify({ ok: false, reason: 'probe crashed', error: String(err && err.stack ? err.stack : err) }));
});
