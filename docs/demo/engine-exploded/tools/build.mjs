#!/usr/bin/env node
// 构建脚本：把 src/ 下的样式与脚本内联进单文件 index.html（离线自包含，双击可开）
// 用法：node tools/build.mjs
import { readFileSync, writeFileSync, statSync } from 'node:fs';
import { createHash } from 'node:crypto';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = dirname(dirname(fileURLToPath(import.meta.url)));
const read = (p) => readFileSync(join(root, p), 'utf8');

const files = ['src/styles.css', 'src/data.js', 'src/engine.js', 'src/ui.js', 'src/app.js'];
let html = read('src/index.template.html');

for (const f of files) {
  const marker = `/*INLINE:${f.split('/').pop()}*/`;
  if (!html.includes(marker)) throw new Error('缺少内联标记: ' + marker);
  html = html.split(marker).join(read(f));
}

if (/https?:\/\/|src=["']\.\.?\//.test(html.replace(/<meta[^>]*>/g, ''))) {
  // 允许 <meta> 内的 URL 字样（本文件没有），其余外部引用一律报错
  throw new Error('检测到疑似外部引用，构建中止');
}

const out = join(root, 'index.html');
writeFileSync(out, html, 'utf8');
const buf = readFileSync(out);
const sha = createHash('sha256').update(buf).digest('hex').slice(0, 16);
console.log(`built index.html  ${buf.length} bytes  sha256:${sha}`);
console.log(`sources: ${files.map((f) => f + '=' + statSync(join(root, f)).size).join(' ')}`);