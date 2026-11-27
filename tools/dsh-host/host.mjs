#!/usr/bin/env node
/**
 * Marguerite × dsh 插件宿主（stdio 单次请求协议）
 *
 * 背景：dsh（`@deepseek-ai/dsh`，repo `deepseek-ai/deepseek-harness`，MIT）的插件是
 * cordis 插件：`export default class extends Service`（服务型）或
 * `export default { name, inject, Config, apply(ctx, config) }`（函数型）。
 * 本宿主把「加载一个真包并调用它的一个方法」缩成一次 stdio 往返，让 Rust 侧
 * 不用嵌入 JS 运行时也能用上 dsh 生态的实现。
 *
 * 协议（stdin 一行 JSON，stdout 一行 JSON，进程随即退出）：
 *   请求  {"id":"1","plugin":"@deepseek-ai/dsh-token-meter","method":"estimateMessage","args":[{...}],"config":{}}
 *   成功  {"id":"1","ok":true,"value":...,"kind":"service","elapsed_ms":12}
 *   失败  {"id":"1","ok":false,"error":{"kind":"load|method|config|bad_request|runtime","message":"..."},"elapsed_ms":3}
 *
 * 约定：
 * - 失败**一律** `ok:false`，绝不返回伪造的空结果（失败关闭）。
 * - 超时只由 Rust 侧杀进程树兜底：同步 JS 方法一旦卡住会把事件循环一起占死，
 *   进程内的计时器根本不会触发，所以这里不做「到点自己退出」的假承诺。
 * - `DSH_PLUGIN_ROOT` 必填：node_modules 根目录（裸包名按它解析；
 *   也可给绝对路径直接指向一个包目录或 .mjs 文件）。
 */

import path from "node:path";
import { readFileSync, statSync } from "node:fs";
import { createRequire } from "node:module";
import { pathToFileURL } from "node:url";

const startedAt = Date.now();

/** 统一失败响应：任何异常都收敛成这个结构。 */
function failure(id, kind, message, extra = {}) {
  return {
    id: id ?? null,
    ok: false,
    error: { kind, message, ...extra },
    elapsed_ms: Date.now() - startedAt,
  };
}

async function readAll(stream) {
  const chunks = [];
  for await (const chunk of stream) chunks.push(chunk);
  return Buffer.concat(chunks).toString("utf8");
}

/**
 * 先在 `root/<spec>` 找，再退回 Node 的标准解析。
 *
 * 为什么要有第一条：`<root>` 未必叫 `node_modules`（测试夹具、锁版本后
 * 直接拷贝的插件目录都长这样），标准解析在这种情况下只会给出
 * `Cannot find module`，把「目录布局不同」伪装成「包不存在」。
 */
function resolveLocalEntry(root, spec) {
  const candidate = path.isAbsolute(spec) ? spec : path.join(root, spec);
  const stat = statSync(candidate);
  if (stat.isDirectory()) {
    const pkg = JSON.parse(readFileSync(path.join(candidate, "package.json"), "utf8"));
    const exported = pkg.exports?.["."] ?? pkg.exports;
    const main =
      typeof exported === "string"
        ? exported
        : exported?.default ?? pkg.main ?? "index.js";
    return path.join(candidate, main);
  }
  return candidate;
}

/** 裸包名 → 入口文件；绝对/相对路径同样支持（测试夹具走这条）。 */
async function loadModule(spec, root) {
  const require = createRequire(path.join(root, "noop.js"));
  let entry;
  try {
    entry = resolveLocalEntry(root, spec);
  } catch {
    entry = require.resolve(spec);
  }
  return { entry, module: await import(pathToFileURL(entry).href) };
}

/** cordis 的 Context：只有服务型插件需要；缺失时报清楚，不静默降级。 */
async function loadContext(root) {
  const { module } = await loadModule("@deepseek-ai/cordis", root);
  return new module.Context();
}

/** `class Foo extends Service` 与普通函数的区分：只看源码字面量，不猜原型链。 */
function isClass(value) {
  if (typeof value !== "function") return false;
  return /^class[\s{]/.test(Function.prototype.toString.call(value));
}

/**
 * 按插件形态准备调用目标。
 * - 服务型（class extends Service）：`new Cls(ctx, config)`，方法在实例上。
 * - 函数型（{ apply }）：执行 apply 拿 ctx，方法调用交给调用方按 `__describe` 使用。
 */
async function prepare(spec, root, config) {
  const { entry, module } = await loadModule(spec, root);
  const exported = module.default ?? module;

  if (isClass(exported)) {
    const ctx = await loadContext(root);
    const instance = new exported(ctx, config ?? {});
    return { kind: "service", entry, target: instance };
  }

  if (exported && typeof exported.apply === "function") {
    const ctx = await loadContext(root);
    await exported.apply(ctx, config ?? {});
    return {
      kind: "plugin",
      entry,
      target: {
        // 函数型插件没有「实例方法」这回事；`__describe` 让它可自证加载成功。
        __describe: () => ({
          name: exported.name ?? null,
          inject: exported.inject ?? null,
          has_config_schema: Boolean(exported.Config),
        }),
      },
    };
  }

  if (typeof exported === "function") {
    return { kind: "function", entry, target: { call: exported } };
  }

  return { kind: "module", entry, target: exported };
}

async function main() {
  const raw = await readAll(process.stdin);
  let req;
  try {
    req = JSON.parse(raw);
  } catch (error) {
    return failure(null, "bad_request", `请求不是合法 JSON: ${error.message}`);
  }

  const id = req.id ?? null;
  const op = req.op ?? "call";
  if (op === "ping") {
    return { id, ok: true, value: { pong: true, node: process.version }, elapsed_ms: 0 };
  }
  if (op !== "call") {
    return failure(id, "bad_request", `未知 op: ${op}`);
  }

  const plugin = req.plugin;
  const method = req.method ?? "__describe";
  if (typeof plugin !== "string" || plugin.length === 0) {
    return failure(id, "bad_request", "plugin 必填（包名或绝对路径）");
  }

  const root = process.env.DSH_PLUGIN_ROOT;
  if (!root) {
    return failure(id, "config", "DSH_PLUGIN_ROOT 未设置，无法解析插件包");
  }

  let prepared;
  try {
    prepared = await prepare(plugin, root, req.config);
  } catch (error) {
    // 包不存在 / 依赖缺失 / 构造期抛错都在这里；带上原始 message 便于定位。
    return failure(id, "load", error?.message ?? String(error), { plugin });
  }

  const fn = prepared.target?.[method];
  if (typeof fn !== "function") {
    return failure(id, "method", `插件 ${plugin} 没有可调用方法 ${method}`, {
      plugin,
      method,
      shape: prepared.kind,
    });
  }

  try {
    const value = await fn.apply(prepared.target, Array.isArray(req.args) ? req.args : []);
    return {
      id,
      ok: true,
      kind: prepared.kind,
      entry: prepared.entry,
      value: value === undefined ? null : value,
      elapsed_ms: Date.now() - startedAt,
    };
  } catch (error) {
    return failure(id, "runtime", error?.message ?? String(error), { plugin, method });
  }
}

main()
  .then((response) => {
    process.stdout.write(`${JSON.stringify(response)}\n`);
  })
  .catch((error) => {
    process.stdout.write(`${JSON.stringify(failure(null, "runtime", error?.message ?? String(error)))}\n`);
  });
