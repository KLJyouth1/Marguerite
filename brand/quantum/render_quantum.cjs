/* Export quantum mark stills + demo screenshot + 6 s GIF frames. */
const fs = require('fs');
const path = require('path');
const { execFileSync } = require('child_process');
const { pathToFileURL } = require('url');
const { chromium } = require('playwright');

const ROOT = __dirname;
const PNG = path.join(ROOT, 'png');
const PREVIEW = path.join(ROOT, 'preview');
const FRAMES = path.join(ROOT, '.frames');
const CHROME = 'E:\\caches\\ms-playwright\\chromium-1223\\chrome-win64\\chrome.exe';

for (const dir of [PNG, PREVIEW, FRAMES]) fs.mkdirSync(dir, { recursive: true });

function url(file, query) {
  return pathToFileURL(path.join(ROOT, file)).href + (query ? '?' + query : '');
}

(async () => {
  const browser = await chromium.launch({ executablePath: CHROME });
  const page = await browser.newPage({ viewport: { width: 512, height: 512 }, deviceScaleFactor: 1 });

  const cases = [
    ['quantum-large-dark-1024.png', 'large', 1024, 'dark', 5.28],
    ['quantum-large-light-1024.png', 'large', 1024, 'light', 5.28],
    ['quantum-medium-dark-256.png', 'medium', 256, 'dark', 5.28],
    ['quantum-medium-light-256.png', 'medium', 256, 'light', 5.28],
    ['quantum-small-dark-64.png', 'small', 64, 'dark', 5.28],
    ['quantum-small-light-64.png', 'small', 64, 'light', 5.28],
    ['quantum-micro-dark-24.png', 'micro', 24, 'dark', 2.0],
    ['quantum-micro-light-24.png', 'micro', 24, 'light', 2.0],
    ['quantum-micro-dark-16.png', 'micro', 16, 'dark', 2.0]
  ];

  for (const [name, preset, size, theme, t] of cases) {
    await page.setViewportSize({ width: size, height: size });
    await page.goto(url('export.html', [
      'preset=' + preset, 'size=' + size, 'theme=' + theme, 't=' + t
    ].join('&')), { waitUntil: 'load' });
    await page.waitForFunction('window.__ready === true');
    const data = await page.evaluate(() => document.getElementById('mark').toDataURL('image/png'));
    fs.writeFileSync(path.join(PNG, name), Buffer.from(data.split(',')[1], 'base64'));
    console.log('still', name, size + 'x' + size);
  }

  // demo screenshot
  await page.setViewportSize({ width: 1600, height: 1200 });
  await page.goto(url('index.html', 'freeze=5.28'), { waitUntil: 'load' });
  await page.waitForTimeout(1800);
  await page.screenshot({ path: path.join(PREVIEW, 'quantum-grid.png'), fullPage: false });
  console.log('preview quantum-grid.png');

  // 6 s / 12 fps loop
  await page.setViewportSize({ width: 360, height: 360 });
  await page.goto(url('gif.html', 'size=360'), { waitUntil: 'load' });
  await page.waitForFunction('window.__ready === true');
  for (let i = 0; i < 72; i++) {
    const t = (i / 72) * 6;
    const data = await page.evaluate((time) => window.__frame(time), t);
    fs.writeFileSync(path.join(FRAMES, 'frame-' + String(i).padStart(3, '0') + '.png'), Buffer.from(data.split(',')[1], 'base64'));
  }
  console.log('frames', 72);

  await browser.close();
  execFileSync('python', [path.join(ROOT, 'make_quantum_gif.py')], { stdio: 'inherit' });
  execFileSync('python', [path.join(ROOT, 'make_quantum_previews.py')], { stdio: 'inherit' });
  fs.rmSync(FRAMES, { recursive: true, force: true });
  console.log('done');
})().catch((err) => {
  console.error(err);
  process.exit(1);
});
