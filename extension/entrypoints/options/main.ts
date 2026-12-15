// Options 页：能力开关、短期 API token 管理、设备标识、本地审计记录（只读）。
// Token 只放 chrome.storage.session，随浏览器会话失效；本页绝不把 token 写入 local/sync，
// 也不在界面上回显已保存的 token 明文（只显示“已设置 / 未设置”）。

import './style.css';
import { clearSessionToken, hasSessionToken, setSessionToken } from '../../lib/api';
import type { AuditEntry, Capabilities } from '../../lib/types';

function el<K extends keyof HTMLElementTagNameMap>(tag: K, text?: string, cls?: string): HTMLElementTagNameMap[K] {
  const n = document.createElement(tag);
  if (text !== undefined) n.textContent = text;
  if (cls) n.className = cls;
  return n;
}

function send<T>(msg: unknown): Promise<T> {
  return chrome.runtime.sendMessage(msg) as Promise<T>;
}

async function render(): Promise<void> {
  const app = document.querySelector<HTMLDivElement>('#app')!;
  app.innerHTML = '';
  app.appendChild(el('h1', 'Marguerite 超脑扩展设置'));

  const caps = (await send<{ capabilities: Capabilities }>({ type: 'sb:get-capabilities' })).capabilities;
  app.appendChild(el('h2', '能力开关（各自可开可关，关掉即失效，无需重装）'));
  const rows: [keyof Capabilities, string, string][] = [
    ['observe', '观察', '拉取超脑状态 / 告警'],
    ['notify', '通知', '浏览器通知 + 角标计数'],
    ['trigger', '触发维护动作', '服务端未提供接口，暂不可用（保留开关）'],
    ['draftFix', '起草修复', '服务端未提供接口，暂不可用（保留开关）'],
    ['killSwitch', 'kill-switch', '停掉 / 恢复自动防御（服务端 /kill-switch/*，默认关闭）'],
  ];
  for (const [key, label, desc] of rows) {
    const row = el('label', undefined, 'switch-row');
    const input = document.createElement('input');
    input.type = 'checkbox';
    input.checked = caps[key];
    input.addEventListener('change', () => {
      const next = { ...caps, [key]: input.checked };
      void send({ type: 'sb:set-capabilities', capabilities: next });
    });
    row.append(input, el('span', `${label}：${desc}`));
    app.appendChild(row);
  }

  app.appendChild(el('h2', '短期 API token（可选）'));
  app.appendChild(
    el(
      'p',
      '扩展优先复用管理台已登录的 owner 会话。只有在后端要求 token 时才需要填：短期 token 只能调 GET /api/superbrain/extension/status（只读状态）；只保存在 chrome.storage.session，随浏览器关闭失效；关闭浏览器后需重新填写。扩展里不存任何密钥、token 明文到持久存储。',
      'muted',
    ),
  );
  const tokenState = el('p', (await hasSessionToken()) ? '当前状态：已设置短期 token（随浏览器会话失效）' : '当前状态：未设置 token（使用管理台登录会话）');
  app.appendChild(tokenState);
  const input = document.createElement('input');
  input.type = 'password';
  input.placeholder = '粘贴短期 API token（粘贴后立即保存到会话存储）';
  input.autocomplete = 'off';
  input.className = 'token-input';
  const saveBtn = el('button', '保存到会话存储', 'btn primary');
  saveBtn.addEventListener('click', async () => {
    const v = input.value.trim();
    if (!v) return;
    await setSessionToken(v);
    input.value = '';
    tokenState.textContent = '当前状态：已设置短期 token（随浏览器会话失效）';
  });
  const clearBtn = el('button', '清除 token', 'btn');
  clearBtn.addEventListener('click', async () => {
    await clearSessionToken();
    tokenState.textContent = '当前状态：未设置 token（使用管理台登录会话）';
  });
  app.append(input, saveBtn, clearBtn);

  app.appendChild(el('h2', '设备标识'));
  const deviceId = await chrome.storage.local.get('sb.deviceId');
  app.appendChild(
    el('p', `本设备在审计事件中的标识：${String(deviceId['sb.deviceId'] ?? '尚未生成（首次请求时生成）')}`, 'muted'),
  );
  app.appendChild(
    el('p', '该标识随每次请求以 x-superbrain-device 头发送，用于服务端扩展 token 的设备一致性校验。审计事件格式：actor=extension + 此设备标识。吊销 token 请在管理台操作；卸载扩展即失效。', 'muted'),
  );

  app.appendChild(el('h2', '本地审计记录（只读）'));
  const entries = (await send<{ entries: AuditEntry[] }>({ type: 'sb:get-audit-log' })).entries;
  if (entries.length === 0) app.appendChild(el('p', '暂无记录。', 'muted'));
  for (const e of entries.slice(0, 50)) {
    const item = el('div', undefined, 'item');
    item.append(
      el('div', `${e.action} · ${e.target}`, 't'),
      el('div', `${new Date(e.at).toLocaleString('zh-CN')} · 本地记录（服务端未提供审计接口）`, 'muted'),
    );
    if (e.detail) item.appendChild(el('div', e.detail, 's'));
    app.appendChild(item);
  }

  app.appendChild(el('h2', '权限与红线'));
  const ul = el('ul');
  for (const line of [
    'host_permissions 仅 https://marguerite.gxggm.com/*；不读取其他网站的浏览数据；不注入非管理台页面。',
    '权限仅 storage / alarms / notifications / sidePanel；不申请 cookies。',
    '禁止远程代码：无 eval、无 new Function、无动态加载外部脚本。',
    '不替 Noah 点“确认身份”/输密码/过验证码；不自动发布内容。',
  ]) {
    ul.appendChild(el('li', line));
  }
  app.appendChild(ul);
}

void render();
