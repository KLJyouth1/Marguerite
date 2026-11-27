// Render a fixed-size HTML page to PNG (for the brand sheet).
const { chromium } = require('playwright');
const path = require('path');

(async () => {
  const [htmlPath, outPath, wArg, hArg] = process.argv.slice(2);
  const width = parseInt(wArg || '1600', 10);
  const height = parseInt(hArg || '1200', 10);
  const browser = await chromium.launch();
  const page = await browser.newPage({ viewport: { width, height }, deviceScaleFactor: 1 });
  await page.goto('file://' + path.resolve(htmlPath), { waitUntil: 'load' });
  await page.evaluate(() => document.fonts.ready);
  await page.waitForTimeout(250);
  await page.screenshot({ path: outPath, clip: { x: 0, y: 0, width, height } });
  console.log(outPath);
  await browser.close();
})().catch((err) => { console.error(err); process.exit(1); });
