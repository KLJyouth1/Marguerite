// Popup：快速状态——健康、未读告警数、最近动作。只读展示 + 刷新，不做写操作。
// 服务端未提供时间线 / 审批接口：对应区域显式标注未部署，不显示伪造数据。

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

function statusLabel(overall: string): string {
  if (overall === 'ok') return '正常';
  if (overall === 'degraded') return '降级';
  if (overall === 'down') return '异常';
  if (overall === 'unknown') return '未知（服务端未提供）';
  return '未接通';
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
    const overall = state.status?.overall ?? 'unknown';
    status.appendChild(el('span', '● ', `dot ${overall}`));
    status.appendChild(el('span', statusLabel(overall)));
    app.appendChild(status);
    if (state.status?.killSwitchOn) {
      app.appendChild(el('p', state.status.killSwitchNote ?? 'kill-switch 已开启', 'warn'));
    }
  }

  const row = el('div', undefined, 'row');
  row.appendChild(el('div', `未读告警：${state.alerts.length}`, 'stat'));
  row.appendChild(el('div', '待审批：服务端未提供', 'stat'));
  app.appendChild(row);

  app.appendChild(el('h2', '最近动作'));
  app.appendChild(el('p', '服务端未提供时间线接口（/timeline），最近动作不可用。', 'muted'));

  const actions = el('div', undefined, 'actions');
  const refreshBtn = el('button', '刷新', 'btn primary');
  refreshBtn.addEventListener('click', () => void load(true));
  const panelBtn = el('button', '打开完整指挥台', 'btn');
  panelBtn.addEventListener('click', () => {
    // popup 内的点击是真实用户手势，可直接打开侧栏（P1-1 保留的唯一直接入口）。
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
