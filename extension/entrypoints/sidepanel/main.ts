// Side panel：完整指挥台——时间线、审批、规则开关、审计日志、kill-switch。
// 修复草稿以统一 diff 形式展示；Noah 点批准后才由后端执行，扩展本身不改任何配置。
// 所有写操作经 background 走服务端 API + 审计；能力开关关闭时对应按钮禁用。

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
    const overall = state.status?.overall ?? 'down';
    banner.appendChild(el('span', `● ${overall === 'ok' ? '正常' : overall === 'degraded' ? '降级' : '异常'}`, `dot ${overall}`));
    banner.appendChild(el('span', `告警 ${state.alerts.length} · 待审批 ${state.approvals.length}`));
    if (state.status?.killSwitchOn) banner.appendChild(el('span', 'kill-switch 已开启', 'warn'));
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

function renderStatus(body: HTMLElement): void {
  if (!state?.connected || !state.status) {
    body.appendChild(el('p', '未接通：探针结果、健康时间线均不可用。扩展不编造状态。', 'muted'));
    return;
  }
  for (const p of state.status.probes) {
    const item = el('div', undefined, 'item');
    item.append(el('div', `${p.name}：${p.status}`, 't'));
    if (p.detail) item.appendChild(el('div', p.detail, 's'));
    if (p.checkedAt) item.appendChild(el('div', new Date(p.checkedAt).toLocaleString('zh-CN'), 'muted'));
    body.appendChild(item);
  }
  if (state.status.probes.length === 0) body.appendChild(el('p', '后端未返回探针结果。', 'muted'));
  body.appendChild(el('h2', '告警'));
  if (state.alerts.length === 0) body.appendChild(el('p', '暂无未读告警。', 'muted'));
  for (const a of state.alerts) {
    const item = el('div', undefined, 'item');
    item.append(el('div', `[${a.severity}] ${a.title}`, 't'), el('div', a.summary, 's'));
    if (a.rootCause) item.appendChild(el('div', `可能原因：${a.rootCause}`, 's'));
    body.appendChild(item);
  }
}

function approvalCard(body: HTMLElement, ap: CachedState['approvals'][number], showDiff: boolean): void {
  const item = el('div', undefined, 'item');
  item.append(el('div', ap.title, 't'), el('div', ap.summary, 's'));
  if (ap.expectedEffect) item.appendChild(el('div', `预期效果：${ap.expectedEffect}`, 's'));
  if (ap.risk) item.appendChild(el('div', `风险：${ap.risk}`, 's'));
  if (showDiff && ap.diff) item.appendChild(el('pre', ap.diff, 'diff'));
  const okBtn = el('button', showDiff ? '批准修复（后端执行）' : '批准', 'btn primary');
  okBtn.addEventListener('click', () => {
    okBtn.disabled = true;
    const msg = showDiff
      ? { type: 'sb:approve-fix', fixId: ap.id }
      : { type: 'sb:approve', approvalId: ap.id, kind: ap.kind };
    void send<{ ok: boolean; error?: string }>(msg).then((r) => {
      if (!r.ok) alert(`批准失败：${r.error ?? '未知错误'}`);
      void load();
    });
  });
  const noBtn = el('button', '驳回', 'btn');
  noBtn.addEventListener('click', () => {
    void send<{ ok: boolean; error?: string }>({ type: 'sb:reject', approvalId: ap.id }).then((r) => {
      if (!r.ok) alert(`驳回失败：${r.error ?? '未知错误'}`);
      void load();
    });
  });
  item.append(okBtn, noBtn);
  // 已批准的维护动作：单独的“触发执行”按钮（须先在设置页开启“触发维护动作”能力，默认关闭）。
  // 扩展不直连服务器 shell，只调后端已批准动作的触发接口。
  if (ap.kind === 'maintenance') {
    const triggerBtn = el('button', '触发执行（已批准的维护动作）', 'btn');
    triggerBtn.disabled = !(caps?.trigger ?? false);
    triggerBtn.title = caps?.trigger ? '触发后端执行该维护动作' : '须先在“规则开关”页开启“触发维护动作”能力';
    triggerBtn.addEventListener('click', () => {
      triggerBtn.disabled = true;
      void send<{ ok: boolean; error?: string }>({ type: 'sb:trigger-action', actionId: ap.id }).then((r) => {
        if (!r.ok) alert(`触发失败：${r.error ?? '未知错误'}`);
        void load();
      });
    });
    item.appendChild(triggerBtn);
  }
  body.appendChild(item);
}

function renderApprovals(body: HTMLElement): void {
  const list = (state?.approvals ?? []).filter((a) => a.kind !== 'fix');
  if (list.length === 0) {
    body.appendChild(el('p', '暂无待审批项。', 'muted'));
    return;
  }
  body.appendChild(el('p', '批准后由后端执行；删数据 / 退款 / 对外发布不在此列，必须 Noah 本人操作。', 'muted'));
  for (const ap of list) approvalCard(body, ap, false);
}

function renderFixes(body: HTMLElement): void {
  const list = (state?.approvals ?? []).filter((a) => a.kind === 'fix');
  body.appendChild(
    el('p', '修复建议由诊断结论起草：改哪个配置/规则、预期效果，以 diff 形式展示。Noah 点批准后才由后端执行；扩展本身不改任何配置。', 'muted'),
  );
  if (list.length === 0) {
    body.appendChild(el('p', '暂无修复草稿。', 'muted'));
    return;
  }
  if (caps && !caps.draftFix) body.appendChild(el('p', '起草修复能力已关闭：草稿仅展示，批准按钮已禁用。', 'warn'));
  for (const ap of list) approvalCard(body, ap, true);
}

function renderTimeline(body: HTMLElement): void {
  if (!state || state.timeline.length === 0) {
    body.appendChild(el('p', state?.connected ? '暂无时间线事件。' : '未接通，无法获取时间线。', 'muted'));
    return;
  }
  for (const t of state.timeline) {
    const item = el('div', undefined, 'item');
    item.append(
      el('div', t.title, 't'),
      el('div', `${new Date(t.at).toLocaleString('zh-CN')} · ${t.kind}`, 'muted'),
    );
    if (t.detail) item.appendChild(el('div', t.detail, 's'));
    body.appendChild(item);
  }
}

function renderAudit(body: HTMLElement): void {
  body.appendChild(el('p', '扩展本地只读记录（上限 500 条）；服务端审计事件以管理台审计日志为准。', 'muted'));
  if (auditLog.length === 0) {
    body.appendChild(el('p', '暂无本地审计记录。', 'muted'));
    return;
  }
  for (const e of auditLog.slice(0, 100)) {
    const item = el('div', undefined, 'item');
    item.append(
      el('div', `${e.action} · ${e.target}`, 't'),
      el('div', `${new Date(e.at).toLocaleString('zh-CN')} · actor=extension · ${e.synced ? '已同步服务端' : '未同步服务端'}`, 'muted'),
    );
    if (e.detail) item.appendChild(el('div', e.detail, 's'));
    body.appendChild(item);
  }
}

function renderSettings(body: HTMLElement): void {
  if (!caps) return;
  body.appendChild(el('p', '每个能力单独开关，关掉即失效，无需重装。', 'muted'));
  const rows: [keyof Capabilities, string, string][] = [
    ['observe', '观察', '拉取状态 / 告警 / 审批 / 时间线 / 审计'],
    ['notify', '通知', '浏览器通知 + 角标计数'],
    ['trigger', '触发维护动作', '执行已批准的低风险维护动作（默认关闭）'],
    ['draftFix', '起草修复', '展示修复草稿 diff、提交批准'],
  ];
  for (const [key, label, desc] of rows) {
    const row = el('label', undefined, 'switch-row');
    const input = document.createElement('input');
    input.type = 'checkbox';
    input.checked = caps[key];
    input.addEventListener('change', () => {
      const next = { ...caps, [key]: input.checked };
      void send({ type: 'sb:set-capabilities', capabilities: next }).then(() => void load());
    });
    row.append(input, el('span', `${label}：${desc}`));
    body.appendChild(row);
  }

  body.appendChild(el('h2', 'kill-switch'));
  body.appendChild(el('p', '一键停掉全部自动防御（回 log_only），一键接管（之后所有动作都要 Noah 点）。', 'muted'));
  const ksOn = state?.status?.killSwitchOn ?? false;
  const ksBtn = el('button', ksOn ? '关闭 kill-switch（恢复自动防御）' : '开启 kill-switch（停掉自动防御）', 'btn danger');
  ksBtn.addEventListener('click', () => {
    ksBtn.disabled = true;
    void send<{ ok: boolean; error?: string }>({ type: 'sb:kill-switch', enabled: !ksOn }).then((r) => {
      if (!r.ok) alert(`操作失败：${r.error ?? '未知错误'}`);
      void load();
    });
  });
  body.appendChild(ksBtn);

  body.appendChild(el('h2', '触发已批准的维护动作'));
  body.appendChild(
    el('p', '仅列出后端已批准的动作；扩展不直连服务器 shell。触发前须在上方开启“触发维护动作”能力。', 'muted'),
  );
  const triggerBtn = el('button', '刷新并查看可触发动作（见审批页）', 'btn');
  triggerBtn.disabled = !(caps.trigger ?? false);
  triggerBtn.addEventListener('click', () => { currentTab = 'approvals'; render(); });
  body.appendChild(triggerBtn);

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
