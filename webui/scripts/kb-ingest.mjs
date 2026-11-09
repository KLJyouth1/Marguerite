#!/usr/bin/env node
/**
 * 把清单里的文件批量摄取进**正在运行**的网关知识库（`kb.ingest_file`）。
 *
 * 为什么不用 RPC 之外的路子：知识库状态是网关进程内的单例，`store.json` 由它独占
 * 写入。直接改 JSON 会被下一次 `persist()` 覆盖，所以只能走网关自己的入口。
 *
 * 用法：
 *   node webui/scripts/kb-ingest.mjs --manifest <清单文件> --root <仓库绝对路径>
 *   node webui/scripts/kb-ingest.mjs --manifest m.txt --root D:/Downloads/Marguerite --dry
 *
 * 清单格式：每行一个相对 `--root` 的路径（UTF-8，`#` 开头为注释）。
 *
 * 语义要点：
 * - `kb.ingest_file` 按 **路径** 记来源（`sources[]` 存 mtime + 字节数），所以同一
 *   文件重复摄取是「替换」而不是「新增」；改完文件再跑一次即可增量更新。
 * - 被去噪器判空的文档不会登记来源，返回 `ok:true / ingested:false`。脚本把它归到
 *   `rejected`，不算失败 —— 这是产品在正常工作，不是错误。
 * - 任何 `ok:false` 归到 `failed`，最后以退出码 1 结束，避免「跑完就报成功」。
 */
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const WebSocket = require('ws');

function arg(name, fallback = '') {
  const i = process.argv.indexOf(`--${name}`);
  return i > 0 && process.argv[i + 1] ? process.argv[i + 1] : fallback;
}
const flag = (name) => process.argv.includes(`--${name}`);

const manifestPath = arg('manifest');
const rootDir = arg('root');
const port = Number(arg('port', '18790'));
const dry = flag('dry');
if (!manifestPath || !rootDir) {
  console.error('用法: node kb-ingest.mjs --manifest <清单> --root <绝对路径> [--port 18790] [--dry]');
  process.exit(2);
}

const tokenFile = path.join(process.env.LOCALAPPDATA || '', 'Marguerite', 'gateway-token');
const token = arg('token') || (fs.existsSync(tokenFile) ? fs.readFileSync(tokenFile, 'utf8').trim() : '');
if (!token) {
  console.error(`读不到网关令牌（${tokenFile}）；网关可能没在运行。`);
  process.exit(2);
}

const entries = fs
  .readFileSync(manifestPath, 'utf8')
  .split(/\r?\n/)
  .map((l) => l.trim())
  .filter((l) => l && !l.startsWith('#'));

if (dry) {
  console.log(`[dry] ${entries.length} 个文件，root=${rootDir}`);
  for (const rel of entries.slice(0, 10)) console.log('  ', rel);
  process.exit(0);
}

const ws = new WebSocket(`ws://127.0.0.1:${port}/ws`);
let seq = 0;
const pending = new Map();
let ready;
const readyP = new Promise((r) => (ready = r));

function call(method, params, timeoutMs = 30000) {
  return new Promise((resolve, reject) => {
    const id = `k${++seq}`;
    pending.set(id, { resolve, reject });
    ws.send(JSON.stringify({ type: 'req', id, method, params: params || {} }));
    setTimeout(() => {
      if (pending.has(id)) {
        pending.delete(id);
        reject(new Error(`timeout ${method}`));
      }
    }, timeoutMs);
  });
}

ws.on('message', (raw) => {
  let msg;
  try {
    msg = JSON.parse(raw.toString());
  } catch {
    return;
  }
  if (msg.type === 'event' && msg.event === 'connect.challenge') {
    pending.set('hs', { resolve: () => ready(), reject: () => ready() });
    ws.send(
      JSON.stringify({
        type: 'req',
        id: 'hs',
        method: 'connect',
        params: { minProtocol: 3, maxProtocol: 3, client: { name: 'kb-ingest' }, auth: { token } },
      }),
    );
    return;
  }
  const slot = pending.get(msg.id);
  if (!slot) return;
  pending.delete(msg.id);
  if (msg.ok === false) slot.reject(new Error(JSON.stringify(msg.error || msg)));
  else slot.resolve(msg.payload !== undefined ? msg.payload : msg);
});

ws.on('error', (e) => {
  console.error('WS 错误:', e.message);
  process.exit(1);
});

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

ws.on('open', async () => {
  try {
    await Promise.race([
      readyP,
      sleep(8000).then(() => {
        throw new Error('握手超时');
      }),
    ]);
    const before = await call('kb.status', {});
    console.log(`起始：docs=${before.documents} chunks=${before.chunks}`);

    const started = Date.now();
    const stats = { ingested: 0, replaced: 0, deduped: 0, rejected: 0, failed: 0 };
    const failures = [];

    for (let i = 0; i < entries.length; i++) {
      const rel = entries[i];
      const abs = path.join(rootDir, rel);
      if (!fs.existsSync(abs)) {
        stats.failed++;
        failures.push(`${rel}: 文件不存在`);
        continue;
      }
      let res;
      try {
        res = await call(
          'kb.ingest_file',
          { path: abs, root: rootDir, title: rel },
          60000,
        );
      } catch (e) {
        stats.failed++;
        failures.push(`${rel}: RPC ${e.message}`);
        continue;
      }
      if (res.ok === false) {
        stats.failed++;
        failures.push(`${rel}: ${res.code || 'ERR'} ${res.error || ''}`.trim());
      } else if (res.replaced_doc_id) {
        stats.replaced++;
      } else if (res.deduped || res.duplicate) {
        stats.deduped++;
      } else if (res.ingested === false) {
        stats.rejected++;
      } else {
        stats.ingested++;
      }
      if ((i + 1) % 40 === 0) {
        console.log(`  … ${i + 1}/${entries.length}  已入库=${stats.ingested} 去重=${stats.deduped} 判噪=${stats.rejected} 失败=${stats.failed}`);
      }
    }

    const after = await call('kb.status', {});
    const secs = ((Date.now() - started) / 1000).toFixed(1);
    console.log(
      `完成 ${entries.length} 个文件 / ${secs}s：新增 ${stats.ingested}、替换 ${stats.replaced}、去重 ${stats.deduped}、判噪 ${stats.rejected}、失败 ${stats.failed}`,
    );
    console.log(`知识库：docs ${before.documents} → ${after.documents}，chunks ${before.chunks} → ${after.chunks}`);
    for (const f of failures.slice(0, 20)) console.log('  ✗', f);
    if (failures.length > 20) console.log(`  … 另有 ${failures.length - 20} 条失败`);
    ws.close();
    process.exit(stats.failed > 0 ? 1 : 0);
  } catch (e) {
    console.error('摄取中止:', e.message);
    ws.close();
    process.exit(1);
  }
});
