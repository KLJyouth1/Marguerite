/* Marguerite 超脑 · 纯 SVG 图表原语
 *
 * 不引任何第三方库（MV3 不许远程代码，也不许打包步骤）：全部是字符串拼接出来的内联 SVG。
 * 颜色一律走 CSS 变量（--mq-*），这里不写死任何色值。
 * 「减少动态效果」下不动画：图元本身是静态的，动效只来自 ui.css 的脉冲，
 * 并在 prefers-reduced-motion 下整体关掉。
 *
 * 每个原语都返回一段 <svg role="img" aria-label="…">；没有数据时返回空串，
 * 由界面如实显示「暂无数据」，绝不画一条假的线。
 */

const esc = (value) => String(value === undefined || value === null ? "" : value)
  .replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

const numbers = (values) => (Array.isArray(values) ? values.map(Number).filter(Number.isFinite) : []);

export function prefersReducedMotion() {
  return Boolean(self.matchMedia && self.matchMedia("(prefers-reduced-motion: reduce)").matches);
}

const svg = (cls, w, h, label, body) =>
  `<svg class="chart ${cls}" viewBox="0 0 ${w} ${h}" width="${w}" height="${h}" `
  + `role="img" aria-label="${esc(label || "")}" focusable="false">${body}</svg>`;

/* ---------- sparkline ---------- */

export function sparkline(values, opts) {
  const o = opts || {};
  const list = numbers(values);
  if (list.length < 2) return "";
  const w = o.width || 120;
  const h = o.height || 28;
  const pad = 2;
  const min = Math.min(...list);
  const max = Math.max(...list);
  const span = max - min || 1;
  const points = list.map((v, i) => {
    const x = pad + (i / (list.length - 1)) * (w - pad * 2);
    const y = h - pad - ((v - min) / span) * (h - pad * 2);
    return `${x.toFixed(1)},${y.toFixed(1)}`;
  }).join(" ");
  return svg("chart--spark", w, h, o.label,
    `<polyline fill="none" stroke="var(--mq-blue-bright)" stroke-width="1.6" points="${points}" />`);
}

/* ---------- 柱状（分组） ---------- */

export function bars(groups, opts) {
  const o = opts || {};
  const rows = Array.isArray(groups) ? groups : [];
  if (!rows.length) return "";
  const w = o.width || 320;
  const h = o.height || 120;
  const padX = 4;
  const padY = 6;
  const seriesCount = Math.max(1, ...rows.map((r) => (Array.isArray(r.values) ? r.values.length : 0)));
  const max = Math.max(1, ...rows.flatMap((r) => numbers((r.values || []).map((v) => v && v.value))));
  const slot = (w - padX * 2) / rows.length;
  const barW = Math.max(2, (slot - 2) / seriesCount);
  let body = `<line x1="${padX}" y1="${h - padY}" x2="${w - padX}" y2="${h - padY}" stroke="var(--mq-blue)" stroke-width="1" />`;
  rows.forEach((row, i) => {
    (row.values || []).forEach((cell, j) => {
      const value = Number(cell && cell.value) || 0;
      const bh = ((h - padY * 2) * value) / max;
      const x = padX + i * slot + j * barW;
      const y = h - padY - bh;
      const cls = cell && cell.tone === "alt" ? "chart__bar chart__bar--alt" : "chart__bar";
      body += `<rect class="${cls}" x="${x.toFixed(1)}" y="${y.toFixed(1)}" width="${barW.toFixed(1)}" height="${bh.toFixed(1)}" />`;
    });
  });
  return svg("chart--bars", w, h, o.label, body);
}

/* ---------- 面积 ---------- */

export function area(values, opts) {
  const o = opts || {};
  const list = numbers(values);
  if (list.length < 2) return "";
  const w = o.width || 320;
  const h = o.height || 100;
  const pad = 4;
  const max = Math.max(1, ...list);
  const step = (w - pad * 2) / (list.length - 1);
  const line = list.map((v, i) => {
    const x = pad + i * step;
    const y = h - pad - ((h - pad * 2) * v) / max;
    return `${x.toFixed(1)},${y.toFixed(1)}`;
  });
  const path = `M${pad},${h - pad} L${line.join(" L")} L${w - pad},${h - pad} Z`;
  return svg("chart--area", w, h, o.label,
    `<path d="${path}" fill="var(--mq-blue)" fill-opacity="0.28" stroke="var(--mq-blue-bright)" stroke-width="1.4" />`);
}

/* ---------- 热力条 ---------- */

export function heatstrip(buckets, opts) {
  const o = opts || {};
  const rows = Array.isArray(buckets) ? buckets : [];
  if (!rows.length) return "";
  const cell = o.cell || 10;
  const gap = 2;
  const w = rows.length * (cell + gap);
  const h = cell;
  let body = "";
  rows.forEach((bucket, i) => {
    const up = Number(bucket && bucket.up) || 0;
    const total = Number(bucket && bucket.total) || 0;
    const level = total === 0 ? "none" : up >= total ? "up" : up > 0 ? "mid" : "down";
    body += `<rect class="chart__heat chart__heat--${level}" x="${i * (cell + gap)}" y="0" `
      + `width="${cell}" height="${cell}" data-level="${level}" />`;
  });
  return svg("chart--heat", w, h, o.label, body);
}

/* ---------- 环形 ---------- */

export function donut(value, total, opts) {
  const o = opts || {};
  const v = Number(value);
  const n = Number(total);
  if (!Number.isFinite(v) || !Number.isFinite(n) || n <= 0) return "";
  const size = o.size || 64;
  const stroke = 8;
  const r = (size - stroke) / 2;
  const c = 2 * Math.PI * r;
  const ratio = Math.max(0, Math.min(1, v / n));
  const dash = `${(c * ratio).toFixed(2)} ${c.toFixed(2)}`;
  return svg("chart--donut", size, size, o.label,
    `<circle cx="${size / 2}" cy="${size / 2}" r="${r}" fill="none" stroke="var(--mq-ink-raised)" stroke-width="${stroke}" />`
    + `<circle cx="${size / 2}" cy="${size / 2}" r="${r}" fill="none" stroke="var(--mq-blue-bright)" `
    + `stroke-width="${stroke}" stroke-dasharray="${dash}" transform="rotate(-90 ${size / 2} ${size / 2})" />`);
}

/* ---------- 时间线（只画轨道与点，文字由界面用 HTML 渲染） ---------- */

export function timeline(count, opts) {
  const o = opts || {};
  const n = Number(count);
  if (!Number.isFinite(n) || n <= 0) return "";
  const w = o.width || 16;
  const step = o.step || 22;
  const h = n * step;
  let body = `<line x1="${w / 2}" y1="4" x2="${w / 2}" y2="${h - 4}" stroke="var(--mq-blue)" stroke-width="1.4" />`;
  for (let i = 0; i < n; i += 1) {
    body += `<circle class="chart__dot" cx="${w / 2}" cy="${4 + i * step + 6}" r="3.5" />`;
  }
  return svg("chart--timeline", w, h, o.label, body);
}

/* ---------- 拓扑图 ---------- */

export function topology(model, opts) {
  const o = opts || {};
  const m = model || {};
  const services = Array.isArray(m.services) ? m.services : [];
  const probes = Array.isArray(m.probes) ? m.probes : [];
  const edges = Array.isArray(m.edges) ? m.edges : [];
  if (!services.length && !probes.length) return "";
  const w = o.width || 360;
  const rowH = 28;
  const rows = Math.max(services.length, probes.length, 1);
  const h = rows * rowH + 12;
  const leftX = 70;
  const rightX = w - 70;
  const yOf = (index, total) => (total <= 1 ? h / 2 : 12 + index * rowH + rowH / 2);
  let body = "";
  edges.forEach((edge) => {
    const si = services.indexOf(edge.to);
    const pi = probes.findIndex((p) => p && p.name === edge.from);
    if (si === -1 || pi === -1) return;
    body += `<line class="chart__edge" x1="${leftX}" y1="${yOf(pi, probes.length)}" `
      + `x2="${rightX}" y2="${yOf(si, services.length)}" stroke="var(--mq-blue)" stroke-width="1.2" />`;
  });
  services.forEach((name, i) => {
    const y = yOf(i, services.length);
    body += `<circle class="chart__node chart__node--service" cx="${rightX}" cy="${y}" r="6" />`
      + `<text class="chart__label" x="${rightX + 12}" y="${y + 4}" fill="var(--mq-petal)">${esc(name)}</text>`;
  });
  probes.forEach((probe, i) => {
    const y = yOf(i, probes.length);
    const cls = probe && probe.ok === false ? "chart__node chart__node--down" : "chart__node chart__node--probe";
    body += `<circle class="${cls}" cx="${leftX}" cy="${y}" r="6" />`
      + `<text class="chart__label" x="${leftX - 12}" y="${y + 4}" text-anchor="end" fill="var(--mq-petal)">${esc(probe && probe.name)}</text>`;
  });
  return svg("chart--topology", w, h, o.label, body);
}
