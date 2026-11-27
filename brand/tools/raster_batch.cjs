// Batch SVG rasteriser: one browser, many exact-size outputs.
// usage: node raster_batch.cjs jobs.json
// job: { "svg": "...", "out": "...", "width": 512, "height": 512, "bg": "#0B0E14" }
const { chromium } = require('playwright');
const fs = require('fs');
const path = require('path');

(async () => {
  const jobs = JSON.parse(fs.readFileSync(process.argv[2], 'utf8'));
  const browser = await chromium.launch();
  const page = await browser.newPage({ deviceScaleFactor: 1 });
  for (const job of jobs) {
    const svg = fs.readFileSync(job.svg, 'utf8');
    const nativeW = parseFloat((svg.match(/<svg[^>]*\bwidth="([\d.]+)"/) || [])[1] || '1024');
    const nativeH = parseFloat((svg.match(/<svg[^>]*\bheight="([\d.]+)"/) || [])[1] || '1024');
    const targetW = job.width || nativeW;
    const targetH = job.height || nativeH * (targetW / nativeW);
    fs.mkdirSync(path.dirname(job.out), { recursive: true });
    await page.setViewportSize({ width: Math.ceil(targetW) + 8, height: Math.ceil(targetH) + 8 });
    await page.setContent(
      `<html><head><style>html,body{margin:0;padding:0;background:${job.bg || 'transparent'};}` +
      `svg{display:block;width:${targetW}px;height:${targetH}px;}</style></head><body>${svg}</body></html>`,
      { waitUntil: 'load' }
    );
    const el = await page.$('svg');
    await el.screenshot({ path: job.out, omitBackground: !job.bg });
    console.log(`${job.out} ${Math.round(targetW)}x${Math.round(targetH)}`);
  }
  await browser.close();
})().catch((err) => { console.error(err); process.exit(1); });
