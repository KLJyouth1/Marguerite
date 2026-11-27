'use strict';
/**
 * 网关 token 路径解析（所有脚本共用）。
 *
 * 背景：数据目录可被 `MARGUERITE_DATA_DIR` 整体改到别处（隔离运行 / Safe Mode /
 * 测试）。此时 `%LOCALAPPDATA%\Marguerite\gateway-token` 是**另一份**旧 token，
 * 按旧路径读到的凭据调接口会全部 401，且重试不会消失。网关启动时会按端口写一份
 * 实例指针（只含 port / dataDir / tokenPath，不含 token 本身），这里按下列优先级取：
 *
 *   1. `MARGUERITE_DATA_DIR`（显式隔离，最高优先级）
 *   2. 实例指针 `%LOCALAPPDATA%\Marguerite\instances\<port>.json` 的 tokenPath
 *   3. 旧路径 `%LOCALAPPDATA%\Marguerite\gateway-token`
 *
 * 只换取 token 的路径，不改变任何断言 / 阈值 / 判定逻辑。
 */
const fs = require('fs');
const path = require('path');

/** 本实例指针文件路径（按端口区分）。 */
function pointerPath(port) {
  return path.join(process.env.LOCALAPPDATA || '', 'Marguerite', 'instances', `${port}.json`);
}

/** 旧路径（没有指针、也没设置 MARGUERITE_DATA_DIR 时的回落）。 */
function legacyTokenPath() {
  return path.join(process.env.LOCALAPPDATA || '', 'Marguerite', 'gateway-token');
}

/**
 * 解析 token 文件路径。返回的路径**不保证存在**（与旧行为一致，由调用方处理）。
 * @param {number|string} port 网关端口（脚本实际连接的那个）
 * @returns {string}
 */
function resolveTokenPath(port) {
  const fromEnv = (process.env.MARGUERITE_DATA_DIR || '').trim();
  if (fromEnv) return path.join(fromEnv, 'gateway-token');

  try {
    const pointer = JSON.parse(fs.readFileSync(pointerPath(port), 'utf8'));
    if (pointer && typeof pointer.tokenPath === 'string' && pointer.tokenPath) {
      if (fs.existsSync(pointer.tokenPath)) return pointer.tokenPath;
    }
    // 指针存在但 token 还没落盘（首启窗口）：按它声明的数据目录取，别退回旧路径。
    if (pointer && typeof pointer.dataDir === 'string' && pointer.dataDir) {
      return path.join(pointer.dataDir, 'gateway-token');
    }
  } catch {
    // 指针不存在 / 不是合法 JSON：走旧路径。
  }
  return legacyTokenPath();
}

/**
 * 读取 token（失败返回空串，调用方沿用既有的“空 token → 401”行为）。
 * @param {number|string} port
 * @returns {string}
 */
function readToken(port) {
  try {
    return fs.readFileSync(resolveTokenPath(port), 'utf8').trim();
  } catch {
    return '';
  }
}

module.exports = { resolveTokenPath, readToken, pointerPath, legacyTokenPath };
