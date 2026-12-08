// Content script：仅注入 https://marguerite.gxggm.com/admin/*（见 wxt.config.ts）。
// 在管理台挂一个超脑浮层：状态灯、告警列表、审批队列。
// 铁律：只挂自己的容器（Shadow DOM 隔离样式），不改动管理台原有 DOM 结构，
// 不读页面其他内容，不替用户点任何管理台按钮，不代填任何表单。
// 所有数据经 background 拉取；所有写操作经 background 走服务端 API + 审计。

import type { CachedState } from '../lib/types';

const HOST_ID = 'marguerite-superbrain-overlay';

const STYLE = `
:host { all: initial; }
.sb-panel { position: fixed; right: 16px; bottom: 16px; z-index: 2147483647;
  width: 320px; max-height: 70vh; overflow: auto; font-family: system-ui, sans-serif;
  font-size: 13px; line-height: 1.5; color: #1f2937; background: #fff;
  border: 1px solid #d1d5db; border-radius: 12px; box-shadow: 0 8px 30px rgba(0,0,0,.18); }
.sb-head { display: flex; align-items: center; gap: 8px; padding: 10px 12px;
  border-bottom: 1px solid #e5e7eb; position: sticky; top: 0; background: #fff; }
.sb-dot { width: 10px; height: 10px; border-radius: 50%; background: #9ca3af; flex: none; }
.sb-dot.ok { background: #16a34a; } .sb-dot.degraded { background: #d97706; }
.sb-dot.down, .sb-dot.disconnected { background: #dc2626; }
.sb-title { font-weight: 700; flex: 1; }
.sb-body { padding: 10px 12px; }
.sb-sec { font-weight: 700; margin: 10px 0 4px; }
.sb-item { border: 1px solid #e5e7eb; border-radius: 8px; padding: 8px; margin: 6px 0; }
.sb-item .t { font-weight: 600; }
.sb-item .s { color: #4b5563; }
.sb-btn { cursor: pointer; border: 1px solid #d1d5db; background: #f9fafb; border-radius: 6px;
  padding: 3px 8px; margin: 4px 4px 0 0; font-size: 12px; }
.sb-btn.primary { background: #111827; color: #fff; border-color: #111827; }
.sb-btn:disabled { opacity: .5; cursor: default; }
.sb-muted { color: #6b7280; }
.sb-toggle { cursor: pointer; border: none; background: none; font-size: 16px; }
.sb-collapsed .sb-body { display: none; }
.sb-diff { white-space: pre-wrap; font-family: monospace; font-size: 11px;
  background: #f9fafb; border: 1px solid #e5e7eb; border-radius: 6px; padding: 6px;
  max-height: 160px; overflow: auto; }
`;

function el<K extends keyof HTMLElementTagNameMap>(tag: K, text?: string, cls?: string): HTMLElementTagNameMap[K] {
  const n = document.createElement(tag);
  if (text !== undefined) n.textContent = text;
  if (cls) n.className = cls;
  return n;
}

function send<T>(msg: unknown): Promise<T> {
  return chrome.runtime.sendMessage(msg) as Promise<T>;
}

function render(host: HTMLElement, shadow: ShadowRoot, state: CachedState): void {
  shadow.innerHTML = '';
  const style = document.createElement('style');
  style.textContent = STYLE;
  shadow.appendChild(style);

  const panel = el('div', undefined, 'sb-panel');
  const head = el('div', undefined, 'sb-head');
  const dot = el('span', undefined, 'sb-dot');
  const overall = state.connected && state.status ? state.status.overall : 'disconnected';
  dot.classList.add(overall);
  const title = el('span', '超脑', 'sb-title');
  const statusText = el(
    'span',
    !state.connected ? '未接通' : state.status?.overall === 'ok' ? '正常' : state.status?.overall === 'degraded' ? '降级' : '异常',
    'sb-muted',
  );
  const toggle = el('button', '–', 'sb-toggle');
  toggle.title = '折叠 / 展开超脑浮层';
  toggle.addEventListener('click', () => panel.classList.toggle('sb-collapsed'));
  head.append(dot, title, statusText, toggle);
  panel.appendChild(head);

  const body = el('div', undefined, 'sb-body');
  if (!state.connected) {
    const p = el('p', state.lastError ? `未接通：${state.lastError}` : '未接通：后端无响应', 'sb-muted');
    body.appendChild(p);
    const retry = el('button', '重试连接', 'sb-btn primary');
    retry.addEventListener('click', () => void refresh(host, shadow));
    body.appendChild(retry);
  } else {
    if (state.status?.killSwitchOn) {
      body.appendChild(el('p', 'kill-switch 已开启：自动防御已回 log_only。', 'sb-muted'));
    }
    body.appendChild(el('div', `告警（${state.alerts.length}）`, 'sb-sec'));
    if (state.alerts.length === 0) body.appendChild(el('p', '暂无未读告警。', 'sb-muted'));
    for (const a of state.alerts.slice(0, 5)) {
      const item = el('div', undefined, 'sb-item');
      item.append(el('div', `[${a.severity}] ${a.title}`, 't'), el('div', a.summary, 's'));
      body.appendChild(item);
    }
    body.appendChild(el('div', `待审批（${state.approvals.length}）`, 'sb-sec'));
    if (state.approvals.length === 0) body.appendChild(el('p', '暂无待审批项。', 'sb-muted'));
    for (const ap of state.approvals.slice(0, 5)) {
      const item = el('div', undefined, 'sb-item');
      item.append(el('div', ap.title, 't'), el('div', ap.summary, 's'));
      if (ap.kind === 'fix' && ap.diff) {
        const pre = el('pre', ap.diff, 'sb-diff');
        item.appendChild(pre);
        const okBtn = el('button', '批准修复（后端执行）', 'sb-btn primary');
        okBtn.addEventListener('click', () => {
          okBtn.disabled = true;
          void send<{ ok: boolean; error?: string }>({ type: 'sb:approve-fix', fixId: ap.id }).then((r) => {
            if (!r.ok) alert(`批准失败：${r.error ?? '未知错误'}`);
            void refresh(host, shadow);
          });
        });
        item.appendChild(okBtn);
      } else {
        const okBtn = el('button', '批准', 'sb-btn primary');
        okBtn.addEventListener('click', () => {
          okBtn.disabled = true;
          void send<{ ok: boolean; error?: string }>({ type: 'sb:approve', approvalId: ap.id, kind: ap.kind }).then((r) => {
            if (!r.ok) alert(`批准失败：${r.error ?? '未知错误'}`);
            void refresh(host, shadow);
          });
        });
        const noBtn = el('button', '驳回', 'sb-btn');
        noBtn.addEventListener('click', () => {
          void send<{ ok: boolean; error?: string }>({ type: 'sb:reject', approvalId: ap.id }).then((r) => {
            if (!r.ok) alert(`驳回失败：${r.error ?? '未知错误'}`);
            void refresh(host, shadow);
          });
        });
        item.append(okBtn, noBtn);
      }
      body.appendChild(item);
    }
    const openBtn = el('button', '打开完整指挥台（侧边栏）', 'sb-btn primary');
    openBtn.addEventListener('click', () => void send({ type: 'sb:open-sidepanel' }).catch(() => undefined));
    body.appendChild(openBtn);
  }
  const updated = el('p', state.lastOkAt ? `上次同步：${new Date(state.lastOkAt).toLocaleString('zh-CN')}` : '从未同步成功', 'sb-muted');
  body.appendChild(updated);
  panel.appendChild(body);
  shadow.appendChild(panel);
}

async function refresh(host: HTMLElement, shadow: ShadowRoot): Promise<void> {
  try {
    const res = await send<{ state: CachedState }>({ type: 'sb:get-state' });
    render(host, shadow, res.state);
  } catch {
    render(host, shadow, {
      status: null,
      alerts: [],
      approvals: [],
      timeline: [],
      lastOkAt: null,
      connected: false,
      lastError: '扩展后台无响应',
    });
  }
}

export default defineContentScript({
  matches: ['https://marguerite.gxggm.com/admin/*'],
  main() {
    if (document.getElementById(HOST_ID)) return; // 只挂一个容器
    const host = document.createElement('div');
    host.id = HOST_ID;
    document.documentElement.appendChild(host);
    const shadow = host.attachShadow({ mode: 'closed' });
    void refresh(host, shadow);
    window.setInterval(() => void refresh(host, shadow), 60_000);
  },
});
