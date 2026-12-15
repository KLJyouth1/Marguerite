#!/usr/bin/env node
'use strict';
/* 扩展端到端夹具统一入口
 *
 *   node extensions/tests/run.cjs               # 语法检查 + 两版夹具，任一失败非零退出
 *   node extensions/tests/run.cjs --self-test   # 正例（必须全绿）+ 负例（必须转红且子进程非零退出）
 *
 * 退出码：0 全绿 / 1 有断言或页面错误 / 2 仪器或参数错误（Playwright 缺失、未知参数等）。
 * 子进程退出码一律取 spawnSync 的 status，不经管道。
 * 每个子夹具带 CHILD_TIMEOUT_MS 挂死护栏：超时即杀并如实记仪器错误，绝不让整场静默卡死。
 */

const fs = require('fs');
const path = require('path');
const { spawnSync } = require('child_process');

const TESTS_DIR = __dirname;
const EXT_DIR = path.resolve(TESTS_DIR, '..');
const REPO_ROOT = path.resolve(EXT_DIR, '..');
const REPORT_MARK = '@@REPORT@@';

/* 挂死护栏：spawnSync 本身无超时，子夹具一旦挂死会让整场自证无限阻塞
 * （2026-12-15 实测：pending-card 子进程与 headless-shell 双双 0 CPU 卡了 23 分钟）。
 * 单个子夹具正常跑完在几分钟量级，15 分钟是宽裕上限：超时即杀并记仪器错误，
 * 把「无声卡死」变成「可见判红」——门禁只许收紧，这条只增不减。 */
const CHILD_TIMEOUT_MS = 15 * 60 * 1000;

const HARNESSES = [
  { name: 'superbrain', file: path.join(TESTS_DIR, 'superbrain.harness.cjs') },
  { name: 'assistant', file: path.join(TESTS_DIR, 'assistant.harness.cjs') },
];

function rel(file) {
  return path.relative(REPO_ROOT, file).replace(/\\/g, '/');
}

function listJs(dir) {
  const out = [];
  const walk = (current) => {
    for (const entry of fs.readdirSync(current, { withFileTypes: true })) {
      if (entry.name === 'out' || entry.name === 'node_modules') continue;
      const full = path.join(current, entry.name);
      if (entry.isDirectory()) walk(full);
      else if (/\.(js|cjs|mjs)$/.test(entry.name)) out.push(full);
    }
  };
  walk(dir);
  return out.sort();
}

/* 两版全部 JS 的语法检查（产品代码）+ 夹具自身。 */
function runSyntax() {
  const files = [
    ...listJs(path.join(EXT_DIR, 'assistant')),
    ...listJs(path.join(EXT_DIR, 'superbrain')),
    ...listJs(TESTS_DIR),
  ];
  let failed = 0;
  for (const file of files) {
    const res = spawnSync(process.execPath, ['--check', file], { encoding: 'utf8' });
    if (res.status === 0) {
      console.log(`[PASS] node --check ${rel(file)}`);
    } else {
      failed += 1;
      console.log(`[FAIL] node --check ${rel(file)} exit=${res.status}`);
      if (res.stderr) console.log(res.stderr.trim());
    }
  }
  console.log(`[SUMMARY] syntax files=${files.length} failed=${failed}`);
  return { total: files.length, failed };
}

function runChild(file, args) {
  const res = spawnSync(process.execPath, [file, ...args], {
    cwd: REPO_ROOT,
    encoding: 'utf8',
    maxBuffer: 32 * 1024 * 1024,
    timeout: CHILD_TIMEOUT_MS,
    killSignal: 'SIGKILL',
  });
  if (res.error) {
    const timedOut = res.error.code === 'ETIMEDOUT';
    const note = timedOut
      ? `子进程超时被杀（>${CHILD_TIMEOUT_MS / 1000}s），记为仪器错误而非断言结果：${path.basename(file)}`
      : String(res.error.message || res.error);
    return { status: null, stdout: '', stderr: note, report: null };
  }
  const stdout = res.stdout || '';
  const line = stdout.split(/\r?\n/).find((l) => l.startsWith(REPORT_MARK));
  let report = null;
  if (line) {
    try { report = JSON.parse(line.slice(REPORT_MARK.length)); } catch (err) { report = null; }
  }
  return { status: res.status, stdout, stderr: res.stderr || '', report };
}

function echo(res) {
  if (res.stdout) process.stdout.write(res.stdout);
  if (res.stderr) process.stderr.write(res.stderr);
}

function readings(res) {
  if (!res.report) return `childExit=${res.status} report=（无）`;
  return `childExit=${res.status} assertions=${res.report.passed}/${res.report.total} ` +
    `failed=${res.report.failed} pageErrors=${res.report.pageErrors.length}`;
}

function normalMode() {
  const syntax = runSyntax();
  let code = syntax.failed ? 1 : 0;
  for (const h of HARNESSES) {
    const res = runChild(h.file, []);
    echo(res);
    const ok = res.status === 0;
    console.log(`[${ok ? 'PASS' : 'FAIL'}] harness=${h.name} ${readings(res)}`);
    if (res.status === 2 || res.status === null) code = 2;
    else if (!ok && code !== 2) code = 1;
  }
  console.log(`[SUMMARY] mode=normal syntaxFailed=${syntax.failed} exit=${code}`);
  return code;
}

/* 自证会红：正例必须全绿；每个故障注入必须让 expectRed 里的断言转红、
 * expectGreen 里的断言保持绿，并且子进程必须非零退出。 */
function selfTestMode() {
  let ok = true;
  const positives = [];
  const negatives = [];

  console.log('---- 正例（同一批断言，故障注入关闭）----');
  for (const h of HARNESSES) {
    const res = runChild(h.file, []);
    echo(res);
    const green = res.status === 0 && Boolean(res.report) &&
      res.report.failed === 0 && res.report.pageErrors.length === 0;
    positives.push({ name: h.name, green });
    console.log(`[${green ? 'PASS' : 'FAIL'}] positive harness=${h.name} ${readings(res)}`);
    if (!green) ok = false;
  }

  console.log('---- 负例（注入故障桩数据，期望转红且子进程非零退出）----');
  for (const h of HARNESSES) {
    const mod = require(h.file);
    const mutations = mod.MUTATIONS || {};
    for (const name of Object.keys(mutations)) {
      const meta = mutations[name];
      const res = runChild(h.file, [`--mutation=${name}`]);
      echo(res);
      const failedNames = new Set(res.report ? res.report.failedNames : []);
      const missingRed = (meta.expectRed || []).filter((n) => !failedNames.has(n));
      const unexpectedRed = (meta.expectGreen || []).filter((n) => failedNames.has(n));
      const good = res.status !== null && res.status !== 0 && Boolean(res.report) &&
        missingRed.length === 0 && unexpectedRed.length === 0;
      negatives.push({ name: `${h.name}/${name}`, good });
      console.log(
        `[${good ? 'PASS' : 'FAIL'}] negative harness=${h.name} mutation=${name} ${readings(res)} ` +
        `red=[${[...failedNames].join(',')}] missingRed=[${missingRed.join(',')}] unexpectedRed=[${unexpectedRed.join(',')}]`,
      );
      if (!good) ok = false;
    }
  }

  const pGreen = positives.filter((p) => p.green).length;
  const nRed = negatives.filter((n) => n.good).length;
  console.log(
    `[SUMMARY] mode=self-test positive=${pGreen}/${positives.length} negative=${nRed}/${negatives.length} ` +
    `exit=${ok ? 0 : 1}（负例子进程退出码已逐条打印，全部必须非零）`,
  );
  return ok ? 0 : 1;
}

const argv = process.argv.slice(2);
if (argv.includes('--self-test')) {
  process.exit(selfTestMode());
} else if (argv.length > 0) {
  console.error(`[ERROR] 未知参数：${argv.join(' ')}`);
  process.exit(2);
} else {
  process.exit(normalMode());
}
