'use strict';
// Shared helpers for harness watch (read-only). Never writes into monitored roots.
const fs = require('fs');
const path = require('path');
const crypto = require('crypto');

function norm(p) {
  return p.replace(/\\/g, '/');
}

function rxList(list) {
  return (list || []).map((s) => new RegExp(s));
}

function matchAny(rel, regs) {
  for (const r of regs) {
    if (r.test(rel)) return true;
  }
  return false;
}

// Walk a root, applying excludes/allows on normalized relative paths.
// Excludes are skipped unless an allow regex also matches.
function walk(root, excludeSrc, allowSrc, errors) {
  const excludes = rxList(excludeSrc);
  const allows = rxList(allowSrc);
  const files = [];
  const stack = [{ abs: root, rel: '' }];
  while (stack.length) {
    const cur = stack.pop();
    let entries;
    try {
      entries = fs.readdirSync(cur.abs, { withFileTypes: true });
    } catch (e) {
      errors.push({ rel: cur.rel || '.', error: e.message });
      continue;
    }
    for (const ent of entries) {
      const rel = cur.rel ? cur.rel + '/' + ent.name : ent.name;
      const abs = path.join(cur.abs, ent.name);
      if (ent.isDirectory()) {
        const probe = rel + '/';
        if (matchAny(probe, excludes) && !matchAny(probe, allows)) continue;
        stack.push({ abs, rel });
      } else if (ent.isFile()) {
        if (matchAny(rel, excludes) && !matchAny(rel, allows)) continue;
        try {
          const st = fs.statSync(abs);
          files.push({ rel, abs, size: st.size, mtimeMs: st.mtimeMs });
        } catch (e) {
          errors.push({ rel, error: e.message });
        }
      } else if (ent.isSymbolicLink()) {
        if (matchAny(rel, excludes) && !matchAny(rel, allows)) continue;
        try {
          files.push({ rel, abs, symlink: true, link: fs.readlinkSync(abs) });
        } catch (e) {
          errors.push({ rel, error: e.message });
        }
      }
    }
  }
  files.sort((a, b) => (a.rel < b.rel ? -1 : a.rel > b.rel ? 1 : 0));
  return files;
}

function sha256File(abs) {
  return new Promise((resolve, reject) => {
    const h = crypto.createHash('sha256');
    const s = fs.createReadStream(abs);
    s.on('data', (d) => h.update(d));
    s.on('end', () => resolve(h.digest('hex')));
    s.on('error', reject);
  });
}

function humanBytes(n) {
  if (n >= 1024 ** 3) return (n / 1024 ** 3).toFixed(2) + ' GB';
  if (n >= 1024 ** 2) return (n / 1024 ** 2).toFixed(1) + ' MB';
  if (n >= 1024) return (n / 1024).toFixed(1) + ' KB';
  return n + ' B';
}

function tsCompact(d) {
  const p = (n) => String(n).padStart(2, '0');
  return (
    d.getFullYear() +
    p(d.getMonth() + 1) +
    p(d.getDate()) +
    '-' +
    p(d.getHours()) +
    p(d.getMinutes()) +
    p(d.getSeconds())
  );
}

function tsIso(d) {
  const p = (n) => String(n).padStart(2, '0');
  const off = -d.getTimezoneOffset();
  const sign = off >= 0 ? '+' : '-';
  const oh = p(Math.floor(Math.abs(off) / 60));
  const om = p(Math.abs(off) % 60);
  return (
    d.getFullYear() +
    '-' +
    p(d.getMonth() + 1) +
    '-' +
    p(d.getDate()) +
    'T' +
    p(d.getHours()) +
    ':' +
    p(d.getMinutes()) +
    ':' +
    p(d.getSeconds()) +
    sign +
    oh +
    ':' +
    om
  );
}

// --- monitored roots -------------------------------------------------------
// owner: null = external/unknown; string = declared owner (self line)
const ROOT_DEFS = [
  {
    id: 'third_party__harness',
    label: 'vendored deepseek-harness 全家族（含 harness-core=deepseek-ai/deepseek-harness）',
    path: 'D:/Downloads/Marguerite/third_party/harness',
    owner: null,
    group: 'repo-harness',
    excludes: ['(^|/)node_modules/.+'],
    allows: [],
  },
  {
    id: 'third_party__deepseek-auto-evolving-harness',
    label: 'deepseek-auto-evolving-harness（liuchen6667 克隆）',
    path: 'D:/Downloads/Marguerite/third_party/deepseek-auto-evolving-harness',
    owner: null,
    group: 'repo-harness',
    excludes: ['(^|/)node_modules/.+'],
    allows: [],
  },
  {
    id: 'research__deepseek-harness',
    label: 'D:\\_research\\deepseek-harness（deepseek-ai/deepseek-harness 独立克隆）',
    path: 'D:/_research/deepseek-harness',
    owner: null,
    group: 'repo-harness',
    excludes: ['(^|/)node_modules/.+'],
    allows: [],
  },
  {
    id: 'research__Tianshu-harness',
    label: 'D:\\_research\\Tianshu-harness（huiliyi37/Tianshu-harness，同名 harness 但非 DeepSeek）',
    path: 'D:/_research/Tianshu-harness',
    owner: null,
    group: 'repo-harness',
    excludes: ['(^|/)node_modules/.+'],
    allows: [],
  },
  {
    id: 'marguerite__wt-harness',
    label: 'D:\\Downloads\\Marguerite-wt-harness（Marguerite 的 harness 分支 worktree）',
    path: 'D:/Downloads/Marguerite-wt-harness',
    owner: null,
    group: 'repo-harness',
    excludes: ['(^|/)node_modules/.+'],
    allows: [],
  },
  {
    id: 'E__DeepSeek',
    label: 'E:\\DeepSeek（DSH 灰度版运行树；写入方登记为 trae-deepseek）',
    path: 'E:/DeepSeek',
    owner: 'trae-deepseek',
    group: 'E',
    excludes: [
      '(^|/)dsh-home/(sessions|attachments|storages|cache|crafts|llm-deepseek)/',
      '(^|/)dsh-canary/dsh-home/(sessions|attachments|storages|cache|crafts|llm-deepseek)/',
      '(^|/)node_modules/(?!@deepseek-ai(/|$)).+',
      '(^|/)\\.screenshots/.+',
    ],
    allows: ['(^|/)node_modules/@deepseek-ai(/|$)'],
  },
];

module.exports = {
  ROOT_DEFS,
  norm,
  walk,
  sha256File,
  humanBytes,
  tsCompact,
  tsIso,
  matchAny,
  rxList,
};
