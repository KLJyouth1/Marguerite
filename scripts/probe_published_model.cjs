#!/usr/bin/env node
'use strict';
/**
 * 桌面端视角：把官网网关「已发布」的模型通过 `providers.validate` 真实验证一遍。
 *
 * 只做**只读验证**（不写 custom_providers.json / models.json）：目的是证明
 * 桌面端后端能连到官网网关、拿到发布身份、并按自有模型名完成握手与一次真实对话。
 *
 * 环境变量：
 *   DESKTOP_GATEWAY_PORT  桌面网关端口（默认 18790）
 *   MGW_BASE              官网网关 OpenAI 兼容地址，例如 http://127.0.0.1:12345/v1
 *   MGW_KEY               `mgw_...` 网关密钥（只走环境变量，不落盘）
 *   MGW_MODEL             对外模型 ID（发布后的 public_id 或别名）
 *
 * 输出：一行 JSON（含 valid / modelsCount / category / latencyMs / attempts），
 *       失败退出码非 0。证据里不会出现密钥。
 */
const path = require('path');
const { readToken } = require('./lib/gateway_token.cjs');
const WebSocket = require(path.join(__dirname, '..', 'webui', 'node_modules', 'ws'));

const port = Number(process.env.DESKTOP_GATEWAY_PORT || 18790);
const base = String(process.env.MGW_BASE || '').trim();
const key = String(process.env.MGW_KEY || '').trim();
const model = String(process.env.MGW_MODEL || '').trim();

if (!base || !key || !model) {
  console.log(JSON.stringify({ ok: false, error: 'MISSING_ENV: 需要 MGW_BASE / MGW_KEY / MGW_MODEL' }));
  process.exit(2);
}

const token = readToken(port);
if (!token) {
  console.log(JSON.stringify({ ok: false, error: `NO_TOKEN: 端口 ${port} 没有可用网关 token` }));
  process.exit(2);
}

const ws = new WebSocket(`ws://127.0.0.1:${port}/ws`);
const timer = setTimeout(() => {
  console.log(JSON.stringify({ ok: false, error: 'TIMEOUT: 桌面网关 30s 未返回验证结果' }));
  try { ws.terminate(); } catch (_) { /* ignore */ }
  process.exit(3);
}, 30000);

let nextId = 1;
function call(method, params) {
  const id = String(nextId++);
  ws.send(JSON.stringify({ type: 'req', id, method, params }));
  return new Promise((resolve, reject) => {
    const onMessage = (raw) => {
      let frame;
      try { frame = JSON.parse(raw.toString()); } catch (_) { return; }
      if (!frame || frame.id !== id) return;
      ws.off('message', onMessage);
      if (frame.type === 'res' && frame.ok === false) {
        reject(new Error(frame.error && frame.error.message ? frame.error.message : 'RPC_FAILED'));
        return;
      }
      resolve(frame.payload);
    };
    ws.on('message', onMessage);
  });
}

ws.on('open', async () => {
  try {
    await call('connect', { auth: { token }, protocol: { min: 3, max: 3 } });
    const result = await call('providers.validate', {
      protocol: 'openai',
      baseUrl: base,
      apiKey: key,
      model,
      timeoutSecs: 20,
    });
    const attempts = Array.isArray(result && result.attempts) ? result.attempts : [];
    const summary = {
      ok: true,
      valid: Boolean(result && result.valid),
      modelsCount: result && result.modelsCount,
      category: result && result.category,
      latencyMs: result && result.latencyMs,
      via: result && result.via,
      attempts: attempts.map((item) => ({
        step: item && item.step,
        url: item && item.url,
        status: item && item.status,
        latencyMs: item && item.latencyMs,
        modelsCount: item && item.modelsCount,
        error: item && item.error,
      })),
    };
    console.log(JSON.stringify(summary));
    clearTimeout(timer);
    ws.close();
    process.exit(summary.valid ? 0 : 1);
  } catch (error) {
    console.log(JSON.stringify({ ok: false, error: String(error && error.message ? error.message : error) }));
    clearTimeout(timer);
    try { ws.terminate(); } catch (_) { /* ignore */ }
    process.exit(1);
  }
});

ws.on('error', (error) => {
  console.log(JSON.stringify({ ok: false, error: `WS_ERROR: ${error && error.message ? error.message : error}` }));
  clearTimeout(timer);
  process.exit(3);
});
