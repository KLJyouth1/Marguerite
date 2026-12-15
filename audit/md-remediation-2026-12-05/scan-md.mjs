#!/usr/bin/env node
// Read-only Markdown issue scanner for the md-remediation scope.
// Usage: node scan-md.mjs <scopeFile> [--json <outFile>]
import fs from 'node:fs';
import path from 'node:path';

const ROOT = 'D:\\Downloads\\Marguerite';
const args = process.argv.slice(2);
const scopeFile = args[0];
if (!scopeFile) { console.error('usage: node scan-md.mjs <scopeFile> [--json <out>]'); process.exit(2); }
const jsonIdx = args.indexOf('--json');
const jsonOut = jsonIdx >= 0 ? args[jsonIdx + 1] : null;
const files = fs.readFileSync(scopeFile, 'utf8').split(/\r?\n/).filter(Boolean);

const inlineRe = /\[[^\]]*\]\(\s*<?([^)\s>]+)>?\s*\)/g;
const refRe = /^\s*\[[^\]]+\]:\s*<?(\S+)>?/gm;
const absRe = /(?:[A-Za-z]:\\Users\\[^\s`'"<>\]]+|[A-Za-z]:\\(?:Downloads|DeepSeek)[^\s`'"<>\]]*)/g;
const markerRe = /\b(TODO|FIXME|XXX|HACK)\b|占位|待补|待续|未完成|暂未实现|未实现|待实现/g;

let totalBroken = 0, totalFileUrls = 0, totalAbs = 0, totalMarkers = 0;
const details = [];
for (const rel of files) {
  const abs = path.join(ROOT, rel);
  if (!fs.existsSync(abs)) continue;
  const raw = fs.readFileSync(abs, 'utf8');
  const lines = raw.split(/\r?\n/);
  const broken = [], fileUrls = [], absPaths = [];
  const seen = new Set();
  const check = (target, lineNo, kind) => {
    if (typeof target !== 'string') return;
    let t = target.trim().replace(/^<|>$/g, '');
    if (!t || t.startsWith('#')) return;
    if (/^(https?:|mailto:|tel:|data:|javascript:)/i.test(t)) return;
    if (/^file:/i.test(t)) { fileUrls.push({ line: lineNo, target: t.slice(0, 180) }); return; }
    if (t.startsWith('//')) return;
    const hash = t.indexOf('#'); if (hash >= 0) t = t.slice(0, hash);
    if (!t) return;
    let dec = t; try { dec = decodeURIComponent(t); } catch {}
    let resolved = dec.startsWith('/') ? path.join(ROOT, dec.slice(1)) : path.resolve(path.dirname(abs), dec);
    const q = resolved.indexOf('?'); if (q >= 0) resolved = resolved.slice(0, q);
    const key = resolved + '|' + lineNo;
    if (seen.has(key)) return; seen.add(key);
    if (!fs.existsSync(resolved)) broken.push({ line: lineNo, target: target.slice(0, 180), kind });
  };
  lines.forEach((ln, i) => {
    for (const m of ln.matchAll(inlineRe)) check(m[1], i + 1, 'inline');
    for (const m of ln.matchAll(refRe)) check(m[1], i + 1, 'ref');
  });
  lines.forEach((ln, i) => {
    for (const m of ln.matchAll(absRe)) absPaths.push({ line: i + 1, text: m[0].slice(0, 160) });
  });
  const markers = (raw.match(markerRe) || []).length;
  totalBroken += broken.length; totalFileUrls += fileUrls.length; totalAbs += absPaths.length; totalMarkers += markers;
  if (broken.length || fileUrls.length || absPaths.length || markers) {
    details.push({ p: rel, broken, fileUrls, absPaths, markers });
  }
}
const summary = { files: files.length, broken: totalBroken, fileUrls: totalFileUrls, absPaths: totalAbs, markers: totalMarkers, details };
const text = 'files=' + summary.files + ' broken=' + summary.broken + ' fileUrls=' + summary.fileUrls + ' absPaths=' + summary.absPaths + ' markers=' + summary.markers;
console.log(text);
if (jsonOut) fs.writeFileSync(jsonOut, JSON.stringify(summary, null, 1));
