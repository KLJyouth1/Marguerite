#!/usr/bin/env node
// 只读校验脚本：抽取 code-wiki/ 内所有 `path:line` 引用，
// 核验目标文件存在、行号在文件范围内、文中声称的符号是否出现在该行 ±2 行窗口内。
// 用法：node verify-code-wiki.mjs [--json <outFile>]
// 输出：stdout 一行统计 + 明细 JSON（默认 reports/code-wiki-refs-verify.json）。
//
// 说明（启发式，结果需人工复核）：
//  * 路径解析：全路径（含 `/`）按仓库根解析；`dir/name` 先试 core/src/<dir>/<name>；
//    裸文件名（无 `/`）按「当前上下文目录 → 仓库根 → core/src → git ls-files 唯一命中」依次尝试。
//  * 上下文目录：来自标题内的 `core/src/xxx/` 路径，或最近一次全路径引用所在目录。
//  * 符号：同一行里该引用之前最近的一个 `` `标识符` ``；±2 行窗口内子串命中 = hit，
//    整文件内命中但窗口外 = drift，整文件内未命中 = miss，文件无法解析 = unresolved。
//  * 纯 `:NNN`（无路径）不计入 path:line 校验，单列为 bareLine。

import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { execFileSync } from 'node:child_process';

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..');
const WIKI = path.join(ROOT, 'code-wiki');
const args = process.argv.slice(2);
const jsonIdx = args.indexOf('--json');
const jsonOut = jsonIdx >= 0 ? args[jsonIdx + 1]
  : path.join(ROOT, 'audit', 'md-remediation-2026-12-05', 'reports', 'code-wiki-refs-verify.json');

const EXT = '(?:rs|py|ts|tsx|vue|js|mjs|json|toml|yaml|yml|sh|ps1|cmd|bat|md|html|css|proto|sql|ini|go)';
const refRe = new RegExp('`([A-Za-z0-9_@./-]+)\\.' + EXT + ':(\\d{1,5})(?:-(\\d{1,5}))?`', 'g');
const bareLineRe = /`(?::(\d{1,5})(?:-(\d{1,5}))?)`/g;           // 纯 `:NNN` 无路径
const dirRe = /([A-Za-z0-9_@./-]+[A-Za-z0-9_])\//;               // 标题里的目录
const codeRe = /`([^`\n]+)`/g;
const identRe = /^[A-Za-z_][A-Za-z0-9_]*(\(.*\))?$/;             // 符号候选（纯标识符或 func(…)）

// 构建 git 跟踪文件 basename 索引（裸文件名消歧用）
let index = new Map();
try {
  const out = execFileSync('git', ['-C', ROOT, 'ls-files'], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
  for (const line of out.split(/\r?\n/)) {
    if (!line) continue;
    const base = path.basename(line);
    if (!index.has(base)) index.set(base, []);
    index.get(base).push(line.replace(/\\/g, '/'));
  }
} catch (e) {
  index = new Map();
}

const exists = (p) => { try { return fs.existsSync(p); } catch { return false; } };

function resolveRef(ref, currentDir) {
  // 返回仓库相对路径（POSIX 风格）或 null
  const candidates = [];
  if (ref.includes('/')) {
    candidates.push(ref);                        // 全路径，仓库根
    candidates.push('core/src/' + ref);          // 单层目录，core/src 下
    candidates.push('core/src/' + ref.replace(/^.*\//, path.posix.basename(ref))); // 裸名兜底
  } else {
    if (currentDir) candidates.push(currentDir.replace(/\/$/, '') + '/' + ref);
    candidates.push(ref);                        // 仓库根
    candidates.push('core/src/' + ref);
    const hits = index.get(ref) || [];
    if (hits.length === 1) candidates.push(hits[0]);
  }
  for (const c of candidates) {
    if (exists(path.join(ROOT, c))) return c.replace(/\\/g, '/');
  }
  return null;
}

function extractDirFromHeading(line) {
  // 优先 core/src/…/ 这类含斜杠目录；其次 webui|gui|tui|pyengine|server|workbench|scripts|docs|.github 前缀
  const m = line.match(/`([A-Za-z0-9_@./-]+\/)/);
  if (m) return m[1];
  const m2 = line.match(/(?:core\/src\/[\w./-]+\/|webui\/[\w./-]*\/?|gui\/[\w./-]*\/?|tui\/[\w./-]*\/?|pyengine\/[\w./-]*\/?|server\/[\w./-]*\/?|workbench\/[\w./-]*\/?|scripts\/[\w./-]*\/?|docs\/[\w./-]*\/?|\.github\/[\w./-]*\/?)/);
  if (m2) return m2[0];
  return null;
}

function coreToken(span) {
  const m = span.match(/^[A-Za-z_][A-Za-z0-9_]*/);
  return m ? m[0] : null;
}

const files = fs.readdirSync(WIKI).filter((f) => f.endsWith('.md')).sort();
const details = [];
let total = 0, hit = 0, drift = 0, miss = 0, unresolved = 0, bareLineCount = 0, noSymbol = 0;

for (const f of files) {
  const raw = fs.readFileSync(path.join(WIKI, f), 'utf8');
  const lines = raw.split(/\r?\n/);
  let currentDir = null;

  lines.forEach((ln, i) => {
    const mdLine = i + 1;
    // 标题更新上下文目录
    if (/^#{1,6}\s/.test(ln)) {
      const d = extractDirFromHeading(ln);
      if (d) currentDir = d.endsWith('/') ? d : d + '/';
    }

    // 裸行号计数（无路径，不纳入 path:line 校验）
    for (const _ of ln.matchAll(bareLineRe)) bareLineCount++;

    // 收集该行所有 code span，区分 ref 与 symbol
    const spans = [];
    for (const m of ln.matchAll(codeRe)) spans.push(m[1]);
    const symbols = [];
    for (const s of spans) {
      if (identRe.test(s)) symbols.push(coreToken(s));
    }

    // 本行 ref 及解析
    const refs = [];
    refRe.lastIndex = 0;
    for (const m of ln.matchAll(refRe)) {
      refs.push({ path: m[1] + '.' + m[2], start: parseInt(m[3], 10), text: m[0] });
    }

    // 全路径 ref 更新上下文目录
    for (const r of refs) {
      if (r.path.includes('/')) {
        const d = path.posix.dirname(r.path) + '/';
        if (exists(path.join(ROOT, d))) currentDir = d;
      } else if (exists(path.join(ROOT, 'core/src', r.path))) {
        currentDir = 'core/src/' + path.posix.dirname(r.path) + '/';
      }
    }

    for (const r of refs) {
      total++;
      // 符号：本行第一个标识符类 code span（表格第一列或行内 `` `符号` `` 形式）
      const symbol = symbols.length ? symbols[0] : null;
      const resolved = resolveRef(r.path, currentDir);
      const entry = { file: f, mdLine, ref: r.text, path: r.path, startLine: r.start, symbol, resolved, status: 'unresolved' };
      if (!resolved) { unresolved++; details.push(entry); continue; }
      const abs = path.join(ROOT, resolved);
      if (!exists(abs)) { unresolved++; details.push(entry); continue; }
      if (!symbol) { noSymbol++; entry.status = 'no-symbol'; details.push(entry); continue; }

      const target = fs.readFileSync(abs, 'utf8').split(/\r?\n/);
      const lo = Math.max(1, r.start - 2);
      const hi = Math.min(target.length, r.start + 2);
      const window = target.slice(lo - 1, hi).join('\n');
      if (window.includes(symbol)) {
        hit++; entry.status = 'hit'; details.push(entry); continue;
      }
      // 整文件找首次出现
      let foundLine = -1;
      for (let k = 0; k < target.length; k++) {
        if (target[k].includes(symbol)) { foundLine = k + 1; break; }
      }
      if (foundLine >= 0) {
        drift++;
        entry.status = 'drift'; entry.actualLine = foundLine; entry.delta = foundLine - r.start;
        details.push(entry); continue;
      }
      miss++; entry.status = 'miss'; details.push(entry);
    }
  });
}

const summary = { total, hit, drift, miss, unresolved, noSymbol, bareLineCount, filesScanned: files.length, details };
fs.mkdirSync(path.dirname(jsonOut), { recursive: true });
fs.writeFileSync(jsonOut, JSON.stringify(summary, null, 2), 'utf8');
console.log('total=' + total + ' hit=' + hit + ' drift=' + drift + ' miss=' + miss + ' unresolved=' + unresolved + ' noSymbol=' + noSymbol + ' bareLine=' + bareLineCount + ' files=' + files.length + ' json=' + jsonOut);
