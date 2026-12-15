// Side panel：完整指挥台——状态、告警、未部署能力标注、本地审计、kill-switch、规则开关。
// 服务端真实端点只有 /status、/extension/status、/alerts、/kill-switch/*、/tokens*；
// 审批 / 修复 / 时间线 / 触发动作等接口未提供，对应页只做标注、禁用按钮、绝不发请求。
// kill-switch 为高风险动作：须先开启对应能力，并在本页做二次确认后才发送。

import './style.css';
import type { AuditEntry, CachedState, Capabilities } from '../../lib/types';

type Tab = 'status' | 'approvals' | 'fixes' | 'timeline' | 'audit' | 'settings';

let currentTab: Tab = 'status';
let state: CachedState | null = null;
let caps: Capabilities | null = null;
let auditLog: AuditEntry[] = [];

function el<K extends keyof HTMLElementTagNameMap>(tag: K, text?: string, cls?: string): HTMLElementTagNameMap[K] {
  const n = document.createElement(tag);
  if (text !== undefined) n.textContent = text;
  if (cls) n.className = cls;
  return n;
}

function send<T>(msg: unknown): Promise<T> {
  return chrome.runtime.sendMessage(msg) as Promise<T>;
}

const SEVERITY_LABEL: Record<string, string> = {
  critical: '严重',
  warning: '警告',
  info: '提示',
};

function statusLabel(overall: string): string {
  if (overall === 'ok') return '正常';
  if (overall === 'degraded') return '降级';
  if (overall === 'down') return '异常';
  if (overall === 'unknown') return '未知（服务端未提供）';
  return '未接通';
}

async function load(): Promise<void> {
  try {
    const [s, c, a] = await Promise.all([
      send<{ state: CachedState }>({ type: 'sb:get-state' }),
      send<{ capabilities: Capabilities }>({ type: 'sb:get-capabilities' }),
      send<{ entries: AuditEntry[] }>({ type: 'sb:get-audit-log' }),
    ]);
    state = s.state;
    caps = c.capabilities;
    auditLog = a.entries;
  } catch {
    state = {
      status: null, alerts: [], approvals: [], timeline: [],
      lastOkAt: null, connected: false, lastError: '扩展后台无响应',
    };
  }
  render();
}

function render(): void {
  const app = document.querySelector<HTMLDivElement>('#app')!;
  app.innerHTML = '';
  app.appendChild(el('h1', 'Marguerite 超脑指挥台'));

  if (!state) return;
  const banner = el('div', undefined, 'banner');
  if (!state.connected) {
    banner.appendChild(el('span', '● 未接通', 'dot disconnected'));
    banner.appendChild(el('span', state.lastError ?? '后端无响应'));
    const retry = el('button', '重试', 'btn small');
    retry.addEventListener('click', () => void refreshNow());
    banner.appendChild(retry);
  } else {
    const overall = state.status?.overall ?? 'unknown';
    banner.appendChild(el('span', `● ${statusLabel(overall)}`, `dot ${overall}`));
    banner.appendChild(el('span', `未读告警 ${state.alerts.length} · 待审批：服务端未提供`));
    if (state.status?.killSwitchOn) {
      banner.appendChild(el('span', state.status.killSwitchNote ?? 'kill-switch 已开启', 'warn'));
    }
  }
  app.appendChild(banner);

  const tabs = el('div', undefined, 'tabs');
  const labels: [Tab, string][] = [
    ['status', '状态'],
    ['approvals', '审批'],
    ['fixes', '修复草稿'],
    ['timeline', '时间线'],
    ['audit', '审计日志'],
    ['settings', '规则开关'],
  ];
  for (const [tab, label] of labels) {
    const b = el('button', label, `tab${tab === currentTab ? ' active' : ''}`);
    b.addEventListener('click', () => { currentTab = tab; render(); });
    tabs.appendChild(b);
  }
  app.appendChild(tabs);

  const body = el('div', undefined, 'tabbody');
  if (currentTab === 'status') renderStatus(body);
  if (currentTab === 'approvals') renderApprovals(body);
  if (currentTab === 'fixes') renderFixes(body);
  if (currentTab === 'timeline') renderTimeline(body);
  if (currentTab === 'audit') renderAudit(body);
  if (currentTab === 'settings') renderSettings(body);
  app.appendChild(body);

  app.appendChild(el('p', state.lastOkAt ? `上次同步：${new Date(state.lastOkAt).toLocaleString('zh-CN')}` : '从未同步成功', 'muted'));
}

/** 服务端未提供的接口：显式标注 + 禁用按钮，绝不发请求、绝不伪造结果。 */
function renderNotDeployed(body: HTMLElement, what: string, paths: string): void {
  body.appendChild(el('p', `服务端未提供该接口（${paths}），${what}功能未部署。`, 'warn'));
  const btn = el('button', '不可用（服务端未提供接口）', 'btn');
  btn.disabled = true;
  body.appendChild(btn);
}

function renderStatus(body: HTMLElement): void {
  if (!state?.connected || !state.status) {
    body.appendChild(el('p', '未接通：状态与告警均不可用。扩展不编造状态。', 'muted'));
    return;
  }
  body.appendChild(el('h2', '服务端计数'));
  const facts: string[] = [];
  if (typeof state.status.alertsUnacknowledged === 'number') facts.push(`未确认告警 ${state.status.alertsUnacknowledged}`);
  if (typeof state.status.abnormalTimeline === 'number') facts.push(`异常时间线 ${state.status.abnormalTimeline}`);
  if (typeof state.status.dueEscalations === 'number') facts.push(`到期升级 ${state.status.dueEscalations}`);
  body.appendChild(el('p', facts.length > 0 ? facts.join(' · ') : '服务端未返回计数。', 'muted'));
  if (state.status.killSwitchMode) {
    body.appendChild(el('p', `kill-switch 模式：${state.status.killSwitchMode}`, 'muted'));
    if (state.status.killSwitchNote) body.appendChild(el('p', state.status.killSwitchNote, 'warn'));
  }

  body.appendChild(el('h2', '探针结果'));
  if (state.status.probes.length === 0) {
    body.appendChild(el('p', '服务端未提供探针结果（/status 只返回计数与 kill-switch 状态）。', 'muted'));
  }
  for (const p of state.status.probes) {
    const item = el('div', undefined, 'item');
    item.append(el('div', `${p.name}：${p.status}`, 't'));
    if (p.detail) item.appendChild(el('div', p.detail, 's'));
    if (p.checkedAt) item.appendChild(el('div', new Date(p.checkedAt).toLocaleString('zh-CN'), 'muted'));
    body.appendChild(item);
  }

  body.appendChild(el('h2', '未读告警'));
  if (state.alerts.length === 0) body.appendChild(el('p', '服务端未返回未确认告警。', 'muted'));
  for (const a of state.alerts) {
    const item = el('div', undefined, 'item');
    item.append(
      el('div', `[${SEVERITY_LABEL[a.severity] ?? a.severity}] ${a.title}`, 't'),
      el('div', a.summary, 's'),
    );
    if (a.rootCause) item.appendChild(el('div', `根因：${a.rootCause}`, 's'));
    if (a.createdAt) item.appendChild(el('div', new Date(a.createdAt).toLocaleString('zh-CN'), 'muted'));
    body.appendChild(item);
  }
}

function renderApprovals(body: HTMLElement): void {
  renderNotDeployed(body, '审批', '/approvals、/approvals/{id}/approve|reject');
}

function renderFixes(body: HTMLElement): void {
  renderNotDeployed(body, '修复草稿', '/fixes/{id}/approve');
}

function renderTimeline(body: HTMLElement): void {
  renderNotDeployed(body, '时间线', '/timeline');
}

function renderAudit(body: HTMLElement): void {
  body.appendChild(el('p', '扩展本地只读记录（上限 500 条，仅存本机；服务端未提供审计接口，不回传服务端）。', 'muted'));
  if (auditLog.length === 0) {
    body.appendChild(el('p', '暂无本地审计记录。', 'muted'));
    return;
  }
  for (const e of auditLog.slice(0, 100)) {
    const item = el('div', undefined, 'item');
    item.append(
      el('div', `${e.action} · ${e.target}`, 't'),
      el('div', `${new Date(e.at).toLocaleString('zh-CN')} · actor=extension · 本地记录`, 'muted'),
    );
    if (e.detail) item.appendChild(el('div', e.detail, 's'));
    body.appendChild(item);
  }
}

function renderSettings(body: HTMLElement): void {
  if (!caps) return;
  body.appendChild(el('p', '每个能力单独开关，关掉即失效，无需重装。', 'muted'));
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
      const next = { ...caps!, [key]: input.checked };
      void send({ type: 'sb:set-capabilities', capabilities: next }).then(() => void load());
    });
    row.append(input, el('span', `${label}：${desc}`));
    body.appendChild(row);
  }

  body.appendChild(el('h2', 'kill-switch'));
  body.appendChild(
    el(
      'p',
      '开启 = 停掉全部自动防御（POST /kill-switch/stop-defense，防御器回 log_only）；关闭 = 恢复自动防御（POST /kill-switch/resume）。该动作为高风险操作，需二次确认；服务端该端点要求 owner 会话。',
      'muted',
    ),
  );
  if (state?.status?.killSwitchMode) {
    body.appendChild(el('p', `当前模式：${state.status.killSwitchMode}`, 'muted'));
  }
  const ksOn = state?.status?.killSwitchOn ?? false;
  const confirmWrap = el('div');

  const ksBtn = el('button', ksOn ? '关闭 kill-switch（恢复自动防御）' : '开启 kill-switch（停掉自动防御）', 'btn danger');
  ksBtn.disabled = !(caps.killSwitch ?? false);
  ksBtn.title = caps.killSwitch ? '二次确认后执行' : '须先在上方开启“kill-switch”能力';
  ksBtn.addEventListener('click', () => {
    // service worker 里不能用 window.confirm：在本页展开确认行，用户点“确认”后才发 confirmed=true。
    confirmWrap.innerHTML = '';
    confirmWrap.appendChild(
      el('p', ksOn ? '确认恢复自动防御（resume）？' : '确认停掉全部自动防御（stop-defense → log_only）？', 'warn'),
    );
    const yes = el('button', '确认', 'btn danger');
    yes.addEventListener('click', () => {
      yes.disabled = true;
      void send<{ ok: boolean; error?: string }>({
        type: 'sb:kill-switch',
        enabled: !ksOn,
        confirmed: true,
      }).then((r) => {
        if (!r.ok) {
          confirmWrap.innerHTML = '';
          confirmWrap.appendChild(el('p', `操作失败：${r.error ?? '未知错误'}`, 'warn'));
        }
        void load();
      });
    });
    const no = el('button', '取消', 'btn');
    no.addEventListener('click', () => { confirmWrap.innerHTML = ''; });
    confirmWrap.append(yes, no);
  });
  body.append(ksBtn, confirmWrap);

  body.appendChild(el('h2', '触发已批准的维护动作'));
  renderNotDeployed(body, '触发维护动作', '/actions/{id}/trigger');

  const optsBtn = el('button', '打开扩展设置页（token 与更多选项）', 'btn');
  optsBtn.addEventListener('click', () => void chrome.runtime.openOptionsPage());
  body.appendChild(optsBtn);
}

async function refreshNow(): Promise<void> {
  try {
    const res = await send<{ state: CachedState }>({ type: 'sb:refresh' });
    state = res.state;
  } catch {
    // 保持旧状态展示
  }
  render();
}

void load();
window.setInterval(() => void load(), 60_000);
