#!/usr/bin/env node
'use strict';
/* 分发一致性校验（REQ-EXT-10）
 *
 *   node extensions/tests/verify-distribution.cjs              # 只读校验：四处对齐才 exit 0
 *   node extensions/tests/verify-distribution.cjs --pack       # 按当前源码重打包到 extension-dist/，再校验
 *   node extensions/tests/verify-distribution.cjs --self-test  # 正例全绿 + 每个反例必须转红且子进程非零
 *   node extensions/tests/verify-distribution.cjs --root <目录> # 校验另一棵目录树（自检的负例用）
 *
 * 四处：两版 manifest 版本号 · extensions/README.md 登记 · 官网下载页登记（版本 + SHA-256）·
 * 可分发 zip 的 SHA-256。
 *
 * zip 不从磁盘上的旧产物推断，而是按当前源码**确定性重算**（固定时间戳、按路径字节序排序、
 * stored 不压缩），所以「源码改了却没重打包 / 没更新登记值」一定转红；磁盘上若已有
 * extension-dist/<zip>，它的 SHA-256 也必须与重算值一致。
 *
 * 退出码：0 一致 / 1 有漂移 / 2 参数或仪器错误。结论行是 ASCII，报告另附 @@DIST@@ JSON。
 */

const fs = require('fs');
const os = require('os');
const path = require('path');
const crypto = require('crypto');
const { spawnSync } = require('child_process');

const REPORT_MARK = '@@DIST@@';
const EXT_DIR = path.resolve(__dirname, '..');
const DEFAULT_ROOT = path.resolve(EXT_DIR, '..');

const EXTENSIONS = [
  { key: 'assistant', dir: 'assistant' },
  { key: 'superbrain', dir: 'superbrain' },
];

const DIST_BEGIN = '<!-- DIST:BEGIN';
const DIST_END = '<!-- DIST:END -->';
const SHA_RE = /\b[0-9a-f]{64}\b/i;

/* ---------- 确定性 zip（stored，不压缩） ---------- */
const DOS_TIME = 0x0000; // 00:00:00
const DOS_DATE = 0x0021; // 1980-01-01

const CRC_TABLE = (() => {
  const table = new Int32Array(256);
  for (let i = 0; i < 256; i += 1) {
    let c = i;
    for (let k = 0; k < 8; k += 1) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    table[i] = c;
  }
  return table;
})();

function crc32(buf) {
  let crc = -1;
  for (let i = 0; i < buf.length; i += 1) crc = CRC_TABLE[(crc ^ buf[i]) & 0xff] ^ (crc >>> 8);
  return (crc ^ -1) >>> 0;
}

function collectFiles(dir) {
  const out = [];
  const walk = (current, rel) => {
    const entries = fs.readdirSync(current, { withFileTypes: true });
    for (const entry of entries) {
      const relPath = rel ? `${rel}/${entry.name}` : entry.name;
      const full = path.join(current, entry.name);
      if (entry.isDirectory()) walk(full, relPath);
      else if (entry.isFile()) out.push({ name: relPath, data: fs.readFileSync(full) });
    }
  };
  walk(dir, '');
  return out.sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
}

function buildZip(files) {
  const locals = [];
  const centrals = [];
  let offset = 0;
  for (const file of files) {
    const nameBuf = Buffer.from(file.name, 'utf8');
    const crc = crc32(file.data);
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(20, 4);
    local.writeUInt16LE(0x0800, 6); // 文件名按 UTF-8
    local.writeUInt16LE(0, 8); // stored
    local.writeUInt16LE(DOS_TIME, 10);
    local.writeUInt16LE(DOS_DATE, 12);
    local.writeUInt32LE(crc, 14);
    local.writeUInt32LE(file.data.length, 18);
    local.writeUInt32LE(file.data.length, 22);
    local.writeUInt16LE(nameBuf.length, 26);
    local.writeUInt16LE(0, 28);
    locals.push(local, nameBuf, file.data);

    const central = Buffer.alloc(46);
    central.writeUInt32LE(0x02014b50, 0);
    central.writeUInt16LE(20, 4);
    central.writeUInt16LE(20, 6);
    central.writeUInt16LE(0x0800, 8);
    central.writeUInt16LE(0, 10);
    central.writeUInt16LE(DOS_TIME, 12);
    central.writeUInt16LE(DOS_DATE, 14);
    central.writeUInt32LE(crc, 16);
    central.writeUInt32LE(file.data.length, 20);
    central.writeUInt32LE(file.data.length, 24);
    central.writeUInt16LE(nameBuf.length, 28);
    central.writeUInt16LE(0, 30);
    central.writeUInt16LE(0, 32);
    central.writeUInt16LE(0, 34);
    central.writeUInt16LE(0, 36);
    central.writeUInt32LE(0, 38);
    central.writeUInt32LE(offset, 42);
    centrals.push(central, nameBuf);

    offset += local.length + nameBuf.length + file.data.length;
  }
  const localBuf = Buffer.concat(locals);
  const centralBuf = Buffer.concat(centrals);
  const eocd = Buffer.alloc(22);
  eocd.writeUInt32LE(0x06054b50, 0);
  eocd.writeUInt16LE(0, 4);
  eocd.writeUInt16LE(0, 6);
  eocd.writeUInt16LE(files.length, 8);
  eocd.writeUInt16LE(files.length, 10);
  eocd.writeUInt32LE(centralBuf.length, 12);
  eocd.writeUInt32LE(localBuf.length, 16);
  eocd.writeUInt16LE(0, 20);
  return Buffer.concat([localBuf, centralBuf, eocd]);
}

function sha256(buf) {
  return crypto.createHash('sha256').update(buf).digest('hex');
}

/* ---------- 读入四处 ---------- */
function manifestPaths(manifest) {
  const out = [];
  const push = (value) => { if (typeof value === 'string' && value && !value.includes('*')) out.push(value); };
  Object.values(manifest.icons || {}).forEach(push);
  if (manifest.side_panel) push(manifest.side_panel.default_path);
  if (manifest.options_ui) push(manifest.options_ui.page);
  push(manifest.options_page);
  if (manifest.action) push(manifest.action.default_popup);
  if (manifest.background) push(manifest.background.service_worker);
  (manifest.content_scripts || []).forEach((cs) => (cs.js || []).forEach(push));
  (manifest.web_accessible_resources || []).forEach((war) => (war.resources || []).forEach(push));
  return out;
}

function parseReadme(text) {
  const rows = {};
  const begin = text.indexOf(DIST_BEGIN);
  const end = text.indexOf(DIST_END);
  if (begin === -1 || end === -1 || end < begin) return null;
  const block = text.slice(begin, end);
  for (const line of block.split(/\r?\n/)) {
    const trimmed = line.trim();
    if (!trimmed.startsWith('|')) continue;
    const cells = trimmed.split('|').slice(1, -1).map((c) => c.trim());
    if (cells.length !== 7) continue;
    const dir = cells[0].replace(/`/g, '');
    if (!EXTENSIONS.some((e) => e.dir === dir)) continue;
    rows[dir] = {
      version: cells[1],
      zip: cells[2].replace(/`/g, ''),
      sha256: cells[3].replace(/`/g, '').toLowerCase(),
      bytes: Number(cells[4].replace(/[,_\s]/g, '')),
      files: Number(cells[5].replace(/[,_\s]/g, '')),
      pagePolicy: cells[6],
    };
  }
  return rows;
}

/* 下载页登记：zip 文件名必须与它的 SHA-256 出现在同一张卡片里（<article> 边界内），
 * 一张卡里登记多个包时取离文件名最近的那个哈希。 */
function parsePage(text, zipName) {
  const hit = { present: false, sha256: '', linked: false };
  const index = text.indexOf(zipName);
  if (index === -1) return hit;
  hit.present = true;
  const articleStart = text.lastIndexOf('<article', index);
  const articleEnd = text.indexOf('</article>', index);
  const start = articleStart === -1 ? Math.max(0, index - 1200) : articleStart;
  const end = articleEnd === -1 ? Math.min(text.length, index + 1200) : articleEnd;
  const scope = text.slice(start, end);
  let best = null;
  const re = new RegExp(SHA_RE.source, 'gi');
  let match = re.exec(scope);
  while (match) {
    const distance = Math.abs(start + match.index - index);
    if (!best || distance < best.distance) best = { distance, value: match[0].toLowerCase() };
    match = re.exec(scope);
  }
  hit.sha256 = best ? best.value : '';
  hit.linked = new RegExp(`href="[^"]*${zipName.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}"`).test(text);
  return hit;
}

function loadInputs(root) {
  const inputs = { root, readme: null, page: '', extensions: {} };
  const readmePath = path.join(root, 'extensions', 'README.md');
  const pagePath = path.join(root, 'website', 'download.html');
  if (!fs.existsSync(readmePath)) throw new Error(`缺少 ${readmePath}`);
  if (!fs.existsSync(pagePath)) throw new Error(`缺少 ${pagePath}`);
  const readmeText = fs.readFileSync(readmePath, 'utf8');
  inputs.readme = parseReadme(readmeText);
  inputs.page = fs.readFileSync(pagePath, 'utf8');
  for (const ext of EXTENSIONS) {
    const dir = path.join(root, 'extensions', ext.dir);
    if (!fs.existsSync(dir)) throw new Error(`缺少扩展目录 ${dir}`);
    const manifest = JSON.parse(fs.readFileSync(path.join(dir, 'manifest.json'), 'utf8'));
    const files = collectFiles(dir);
    const zip = buildZip(files);
    inputs.extensions[ext.dir] = {
      manifest,
      files,
      zip,
      sha256: sha256(zip),
      bytes: zip.length,
      diskZip: null,
    };
    const distZip = path.join(root, 'extension-dist', `marguerite-${ext.dir}-extension-${manifest.version}-chrome.zip`);
    if (fs.existsSync(distZip)) {
      const raw = fs.readFileSync(distZip);
      inputs.extensions[ext.dir].diskZip = { path: distZip, sha256: sha256(raw), bytes: raw.length };
    }
  }
  return inputs;
}

/* ---------- 判定 ---------- */
function check(inputs) {
  const errors = [];
  const readings = {};
  const rows = inputs.readme;
  if (!rows) {
    errors.push(`extensions/README.md 里找不到 ${DIST_BEGIN} … ${DIST_END} 登记块`);
  }
  for (const ext of EXTENSIONS) {
    const data = inputs.extensions[ext.dir];
    const version = String(data.manifest.version || '');
    const expectedZip = `marguerite-${ext.dir}-extension-${version}-chrome.zip`;
    readings[ext.dir] = {
      version,
      zip: expectedZip,
      sha256: data.sha256,
      bytes: data.bytes,
      files: data.files.length,
    };

    if (!/^\d+(\.\d+)*$/.test(version)) errors.push(`${ext.dir}: manifest 版本号不是数字点分形式：${version}`);

    const row = rows ? rows[ext.dir] : null;
    if (rows && !row) errors.push(`${ext.dir}: README 登记块里没有这一行`);
    if (row) {
      if (row.version !== version) errors.push(`${ext.dir}: README 版本 ${row.version} ≠ manifest ${version}`);
      if (row.zip !== expectedZip) errors.push(`${ext.dir}: README zip 文件名 ${row.zip} ≠ 按版本推导的 ${expectedZip}`);
      if (row.sha256 !== data.sha256) errors.push(`${ext.dir}: README SHA-256 ${row.sha256} ≠ 当前源码打包值 ${data.sha256}`);
      if (row.bytes !== data.bytes) errors.push(`${ext.dir}: README 字节数 ${row.bytes} ≠ 当前源码打包值 ${data.bytes}`);
      if (row.files !== data.files.length) errors.push(`${ext.dir}: README 文件数 ${row.files} ≠ 当前源码打包值 ${data.files.length}`);
    }

    const page = parsePage(inputs.page, expectedZip);
    if (!page.present) {
      errors.push(`${ext.dir}: 官网下载页没有登记 ${expectedZip}`);
    } else {
      if (page.sha256 !== data.sha256) {
        errors.push(`${ext.dir}: 下载页 SHA-256 ${page.sha256 || '（缺失）'} ≠ 当前源码打包值 ${data.sha256}`);
      }
      const expectsLink = Boolean(row && row.pagePolicy.includes('下载链接'));
      if (expectsLink && !page.linked) errors.push(`${ext.dir}: README 登记「有下载链接」，下载页却没有指向 ${expectedZip} 的链接`);
      if (!expectsLink && page.linked) errors.push(`${ext.dir}: README 登记「不公开下载」，下载页却出现了 ${expectedZip} 的链接`);
    }

    if (data.diskZip && data.diskZip.sha256 !== data.sha256) {
      errors.push(`${ext.dir}: extension-dist 里的产物 SHA-256 ${data.diskZip.sha256} ≠ 当前源码打包值 ${data.sha256}（需重新 --pack）`);
    }

    const names = new Set(data.files.map((f) => f.name));
    manifestPaths(data.manifest).forEach((p) => {
      if (!names.has(p)) errors.push(`${ext.dir}: manifest 引用的 ${p} 不在打包文件里`);
    });
  }
  return { errors, readings };
}

/* ---------- 打包 ---------- */
function pack(root, inputs) {
  const distDir = path.join(root, 'extension-dist');
  fs.mkdirSync(distDir, { recursive: true });
  const written = [];
  for (const ext of EXTENSIONS) {
    const data = inputs.extensions[ext.dir];
    const file = path.join(distDir, `marguerite-${ext.dir}-extension-${data.manifest.version}-chrome.zip`);
    fs.writeFileSync(file, data.zip);
    written.push({ dir: ext.dir, file, sha256: data.sha256, bytes: data.bytes, files: data.files.length });
  }
  return written;
}

function printReadmeBlock(inputs) {
  console.log('---- 贴进 extensions/README.md 的登记块 ----');
  console.log(DIST_BEGIN + ' 由 verify-distribution.cjs --pack 实测生成；改任一格都会让校验转红 -->');
  console.log('| 扩展目录 | 版本 | zip 文件名 | SHA-256 | 字节 | 文件数 | 官网下载页 |');
  console.log('|---|---|---|---|---|---|---|');
  for (const ext of EXTENSIONS) {
    const data = inputs.extensions[ext.dir];
    const policy = ext.dir === 'assistant' ? '有下载链接' : '只登记校验值（管理后台分发）';
    console.log(
      `| \`${ext.dir}\` | ${data.manifest.version} | \`marguerite-${ext.dir}-extension-${data.manifest.version}-chrome.zip\` ` +
      `| \`${data.sha256}\` | ${data.bytes} | ${data.files.length} | ${policy} |`,
    );
  }
  console.log(DIST_END);
}

/* ---------- 自检：正例全绿，每个反例必须转红且子进程非零 ---------- */
function mutate(inputs, name) {
  const next = JSON.parse(JSON.stringify({
    root: inputs.root,
    readme: inputs.readme,
    page: inputs.page,
    extensions: Object.fromEntries(Object.entries(inputs.extensions).map(([dir, data]) => [dir, {
      manifest: data.manifest,
      names: data.files.map((f) => f.name),
      sha256: data.sha256,
      bytes: data.bytes,
      diskSha: data.diskZip ? data.diskZip.sha256 : null,
    }])),
  }));
  const a = next.extensions.assistant;
  const s = next.extensions.superbrain;
  switch (name) {
    case 'manifest-version':
      a.manifest.version = '9.9.9';
      break;
    case 'readme-sha':
      next.readme.superbrain.sha256 = 'f'.repeat(64);
      break;
    case 'readme-version': {
      /* 反例必须与当前 manifest 版本**必然不同**：写死某个版本号会在升版后
       * 恰好等于真实登记值，反例不再是漂移，自检就会因为「负例没转红」而假绿。
       * 这里按 manifest 现值取一个不同的版本，判据不放宽。 */
      const current = String(inputs.extensions.assistant.manifest.version || '');
      next.readme.assistant.version = current === '9.9.9' ? '9.9.8' : '9.9.9';
      break;
    }
    case 'page-sha':
      next.page = next.page.replace(a.sha256, '0'.repeat(64));
      break;
    case 'page-unregistered':
      next.page = next.page.split('marguerite-assistant-extension-').join('marguerite-assistant-extension-x');
      break;
    case 'zip-content':
      a.names = a.names.filter((n) => n !== 'i18n.js');
      break;
    default:
      throw new Error(`未知反例：${name}`);
  }
  return next;
}

function checkMutated(inputs, name) {
  const mutated = mutate(inputs, name);
  /* 把反例还原成 check() 认识的形状：只改登记值 / 文件清单 / 磁盘产物，不重新读盘。 */
  const fake = {
    root: mutated.root,
    readme: mutated.readme,
    page: mutated.page,
    extensions: {},
  };
  for (const ext of EXTENSIONS) {
    const src = inputs.extensions[ext.dir];
    const info = mutated.extensions[ext.dir];
    const files = src.files.filter((f) => info.names.includes(f.name));
    const zip = buildZip(files);
    fake.extensions[ext.dir] = {
      manifest: info.manifest,
      files,
      zip,
      sha256: sha256(zip),
      bytes: zip.length,
      diskZip: info.diskSha ? { path: '', sha256: info.diskSha, bytes: 0 } : null,
    };
  }
  return check(fake);
}

function copyTree(src, dst) {
  fs.cpSync(src, dst, { recursive: true });
}

function selfTest(root) {
  let ok = true;
  const inputs = loadInputs(root);
  const positive = check(inputs);
  const positiveOk = positive.errors.length === 0;
  console.log(`[${positiveOk ? 'PASS' : 'FAIL'}] positive errors=${positive.errors.length}`);
  positive.errors.forEach((e) => console.log(`  - ${e}`));
  if (!positiveOk) ok = false;

  /* 内存反例：每一处漂移都必须被 check() 抓到。 */
  const names = [
    'manifest-version', 'readme-sha', 'readme-version',
    'page-sha', 'page-unregistered', 'zip-content',
  ];
  const inMemory = [];
  for (const name of names) {
    const result = checkMutated(inputs, name);
    const caught = result.errors.length > 0;
    console.log(`[${caught ? 'PASS' : 'FAIL'}] negative ${name} errors=${result.errors.length} :: ${result.errors[0] || '（没抓到）'}`);
    inMemory.push({ name, caught, errors: result.errors.length });
    if (!caught) ok = false;
  }

  /* 真实子进程反例：把树拷到临时目录、人为改版本号，退出码必须非零。 */
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), 'marguerite-dist-'));
  let childExit = null;
  let childErrors = 0;
  try {
    const tree = path.join(tmp, 'repo');
    fs.mkdirSync(path.join(tree, 'website'), { recursive: true });
    fs.mkdirSync(path.join(tree, 'extensions'), { recursive: true });
    copyTree(path.join(root, 'extensions', 'assistant'), path.join(tree, 'extensions', 'assistant'));
    copyTree(path.join(root, 'extensions', 'superbrain'), path.join(tree, 'extensions', 'superbrain'));
    fs.copyFileSync(path.join(root, 'extensions', 'README.md'), path.join(tree, 'extensions', 'README.md'));
    fs.copyFileSync(path.join(root, 'website', 'download.html'), path.join(tree, 'website', 'download.html'));
    const manifestPath = path.join(tree, 'extensions', 'assistant', 'manifest.json');
    const manifest = JSON.parse(fs.readFileSync(manifestPath, 'utf8'));
    manifest.version = '9.9.9';
    fs.writeFileSync(manifestPath, `${JSON.stringify(manifest, null, 2)}\n`, 'utf8');
    const res = spawnSync(process.execPath, [__filename, '--root', tree], { encoding: 'utf8', maxBuffer: 32 * 1024 * 1024 });
    childExit = res.status;
    const line = (res.stdout || '').split(/\r?\n/).find((l) => l.startsWith(REPORT_MARK));
    if (line) {
      try { childErrors = JSON.parse(line.slice(REPORT_MARK.length)).errors.length; } catch { childErrors = 0; }
    }
    const good = res.status !== 0 && res.status !== null;
    console.log(`[${good ? 'PASS' : 'FAIL'}] negative subprocess（改 assistant manifest 版本号）childExit=${res.status} errors=${childErrors}`);
    if (!good) ok = false;
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }

  const payload = {
    ok,
    mode: 'self-test',
    positive: { ok: positiveOk, errors: positive.errors.length },
    negatives: inMemory,
    subprocess: { childExit, errors: childErrors },
  };
  console.log(`${REPORT_MARK}${JSON.stringify(payload)}`);
  console.log(`[SUMMARY] mode=self-test positive=${positiveOk ? 1 : 0}/1 negatives=${inMemory.filter((n) => n.caught).length}/${inMemory.length} subprocessExit=${childExit} exit=${ok ? 0 : 1}`);
  return ok ? 0 : 1;
}

/* ---------- 入口 ---------- */
function main() {
  const argv = process.argv.slice(2);
  let root = DEFAULT_ROOT;
  let packMode = false;
  let selfTestMode = false;
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '--pack') packMode = true;
    else if (arg === '--self-test') selfTestMode = true;
    else if (arg === '--root') {
      root = path.resolve(argv[i + 1] || '');
      i += 1;
    } else if (arg.startsWith('--root=')) {
      root = path.resolve(arg.slice('--root='.length));
    } else {
      console.error(`[ERROR] 未知参数：${arg}`);
      return 2;
    }
  }
  if (selfTestMode) return selfTest(root);

  const inputs = loadInputs(root);
  if (packMode) {
    const written = pack(root, inputs);
    written.forEach((w) => {
      console.log(`[PACK] ${w.file} sha256=${w.sha256} bytes=${w.bytes} files=${w.files}`);
      // 刚写下去的就是磁盘产物：磁盘一致性这一项按新产物判，不拿旧文件说事。
      inputs.extensions[w.dir].diskZip = { path: w.file, sha256: w.sha256, bytes: w.bytes };
    });
    printReadmeBlock(inputs);
  }
  const result = check(inputs);
  for (const ext of EXTENSIONS) {
    const r = result.readings[ext.dir];
    console.log(`[READ] ${ext.dir} version=${r.version} zip=${r.zip} sha256=${r.sha256} bytes=${r.bytes} files=${r.files}`);
  }
  result.errors.forEach((e) => console.log(`[FAIL] ${e}`));
  const ok = result.errors.length === 0;
  console.log(`${REPORT_MARK}${JSON.stringify({ ok, mode: packMode ? 'pack' : 'check', errors: result.errors, readings: result.readings })}`);
  console.log(`[${ok ? 'PASS' : 'FAIL'}] distribution errors=${result.errors.length} exit=${ok ? 0 : 1}`);
  return ok ? 0 : 1;
}

try {
  process.exit(main());
} catch (err) {
  console.error(`[ERROR] 分发校验无法执行：${err && err.message ? err.message : String(err)}`);
  process.exit(2);
}
