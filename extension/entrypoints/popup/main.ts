// Popup：快速状态——健康、未读告警数、最近动作。只读展示 + 刷新，不做写操作。

import './style.css';
import type { CachedState } from '../../lib/types';

function el<K extends keyof HTMLElementTagNameMap>(tag: K, text?: string, cls?: string): HTMLElementTagNameMap[K] {
  const n = document.createElement(tag);
  if (text !== undefined) n.textContent = text;
  if (cls) n.className = cls;
  return n;
}

function send<T>(msg: unknown): Promise<T> {
  return chrome.runtime.sendMessage(msg) as Promise<T>;
}

function render(state: CachedState): void {
  const app = document.querySelector<HTMLDivElement>('#app')!;
  app.innerHTML = '';
  app.appendChild(el('h1', 'Marguerite 超脑'));

  const status = el('div', undefined, 'status');
  if (!state.connected) {
    status.appendChild(el('span', '● ', 'dot disconnected'));
    status.appendChild(el('span', '未接通'));
    app.appendChild(status);
    app.appendChild(el('p', state.lastError ?? '后端无响应', 'muted'));
  } else {
    const overall = state.status?.overall ?? 'down';
    status.appendChild(el('span', '● ', `dot ${overall}`));
    status.appendChild(el('span', overall === 'ok' ? '正常' : overall === 'degraded' ? '降级' : '异常'));
    app.appendChild(status);
    if (state.status?.killSwitchOn) app.appendChild(el('p', 'kill-switch 已开启', 'warn'));
  }

  const row = el('div', undefined, 'row');
  row.appendChild(el('div', `未读告警：${state.alerts.length}`, 'stat'));
  row.appendChild(el('div', `待审批：${state.approvals.length}`, 'stat'));
  app.appendChild(row);

  app.appendChild(el('h2', '最近动作'));
  const list = el('div');
  const recent = state.timeline.slice(0, 3);
  if (recent.length === 0) list.appendChild(el('p', state.connected ? '暂无最近动作。' : '未接通，无法获取最近动作。', 'muted'));
  for (const t of recent) {
    const item = el('div', undefined, 'item');
    item.append(el('div', t.title, 't'), el('div', new Date(t.at).toLocaleString('zh-CN'), 'muted'));
    list.appendChild(item);
  }
  app.appendChild(list);

  const actions = el('div', undefined, 'actions');
  const refreshBtn = el('button', '刷新', 'btn primary');
  refreshBtn.addEventListener('click', () => void load(true));
  const panelBtn = el('button', '打开完整指挥台', 'btn');
  panelBtn.addEventListener('click', () => {
    void chrome.sidePanel.open({ windowId: chrome.windows.WINDOW_ID_CURRENT }).catch(() => {
      void chrome.tabs.create({ url: 'https://marguerite.gxggm.com/admin/?view=guardian' });
    });
  });
  const optsBtn = el('button', '设置', 'btn');
  optsBtn.addEventListener('click', () => void chrome.runtime.openOptionsPage());
  actions.append(refreshBtn, panelBtn, optsBtn);
  app.appendChild(actions);

  app.appendChild(
    el('p', state.lastOkAt ? `上次同步：${new Date(state.lastOkAt).toLocaleString('zh-CN')}` : '从未同步成功', 'muted'),
  );
}

async function load(forceRefresh: boolean): Promise<void> {
  try {
    const res = await send<{ state: CachedState }>({
      type: forceRefresh ? 'sb:refresh' : 'sb:get-state',
    });
    render(res.state);
  } catch {
    render({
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

void load(false);
