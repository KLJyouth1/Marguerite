// Background service worker：常驻心跳 + 告警轮询 + 角标 + 离线缓存 + 审计中枢。
// 心跳：chrome.alarms 每 1 分钟触发一次；失败时按指数退避 + jitter 拉长间隔（上限 10 分钟），
//       成功后复位（observe 能力关闭时不拉取）。
// 断开后端时缓存 connected=false，各界面诚实显示“未接通”，绝不编造状态。
// 写操作只剩 kill-switch（服务端真实端点）：经本文件统一走 API + 本地审计，
// 且必须通过能力开关 + 二次确认；审批/触发/修复等接口服务端未提供，扩展不发任何请求。

import { api } from '../lib/api';
import { recordAudit } from '../lib/audit';
import {
  getCache,
  getCapabilities,
  getLocalAudit,
  getNotifiedAlertIds,
  setCache,
  setCapabilities,
  setNotifiedAlertIds,
} from '../lib/store';
import type { CachedState, Capabilities, ExtensionMessage } from '../lib/types';

const HEARTBEAT_ALARM = 'sb-heartbeat';
const HEARTBEAT_MINUTES = 1;
const ADMIN_URL = 'https://marguerite.gxggm.com/admin/?view=guardian';

// 指数退避状态：{ failures, nextAttemptAt }，存 chrome.storage.local。
const BACKOFF_KEY = 'sb.heartbeatBackoff';
const BASE_BACKOFF_MS = 60_000; // 1 分钟
const MAX_BACKOFF_MS = 600_000; // 10 分钟上限

interface BackoffState {
  failures: number;
  nextAttemptAt: number;
}

async function readBackoff(): Promise<BackoffState> {
  const out = await chrome.storage.local.get(BACKOFF_KEY);
  const v = out[BACKOFF_KEY] as Partial<BackoffState> | undefined;
  return {
    failures: typeof v?.failures === 'number' ? v.failures : 0,
    nextAttemptAt: typeof v?.nextAttemptAt === 'number' ? v.nextAttemptAt : 0,
  };
}

async function resetBackoff(): Promise<void> {
  await chrome.storage.local.remove(BACKOFF_KEY);
}

/** 失败一次：按 2^(n-1) 放大基础间隔并加 0–25% jitter，封顶 10 分钟。 */
async function bumpBackoff(): Promise<void> {
  const cur = await readBackoff();
  const failures = cur.failures + 1;
  const base = Math.min(MAX_BACKOFF_MS, BASE_BACKOFF_MS * 2 ** (failures - 1));
  const jitter = Math.floor(Math.random() * base * 0.25);
  await chrome.storage.local.set({
    [BACKOFF_KEY]: { failures, nextAttemptAt: Date.now() + base + jitter },
  });
}

async function refreshState(force = false): Promise<CachedState> {
  const prev = await getCache();
  const caps = await getCapabilities();
  if (!caps.observe) {
    // 观察能力关闭：停止拉取，保留上次缓存但标记为“观察已关闭”。
    const next: CachedState = { ...prev, connected: false, lastError: '观察能力已在扩展设置中关闭' };
    await setCache(next);
    await chrome.action.setBadgeText({ text: '' });
    return next;
  }

  // 手动刷新可绕过退避；定时心跳尊重退避窗口，避免后端故障时形成固定压力。
  if (!force) {
    const backoff = await readBackoff();
    if (Date.now() < backoff.nextAttemptAt) return prev;
  }

  const [statusRes, alertsRes] = await Promise.all([api.getStatus(), api.getAlerts()]);

  if (!statusRes.ok) {
    await bumpBackoff();
    const next: CachedState = { ...prev, connected: false, lastError: statusRes.error };
    await setCache(next);
    await chrome.action.setBadgeText({ text: '' });
    return next;
  }
  await resetBackoff();

  const next: CachedState = {
    status: statusRes.data,
    alerts: alertsRes.ok ? alertsRes.data.alerts : prev.alerts,
    // 服务端未提供审批/时间线接口：保持为空，UI 明确标注未部署。
    approvals: [],
    timeline: [],
    lastOkAt: new Date().toISOString(),
    connected: true,
    lastError: alertsRes.ok ? undefined : `告警接口不可用：${alertsRes.error}`,
  };
  await setCache(next);

  // 角标：未读告警数（notify 能力关闭时不显示角标、不发通知）。
  if (caps.notify) {
    const unread = next.alerts.length;
    await chrome.action.setBadgeText({ text: unread > 0 ? String(unread) : '' });
    await chrome.action.setBadgeBackgroundColor({ color: '#b91c1c' });
    await maybeNotify(next);
  } else {
    await chrome.action.setBadgeText({ text: '' });
  }
  return next;
}

/** 新 critical 告警只通知一次（按 id 去重）；只有通知创建成功才记入 notified 集合。 */
async function maybeNotify(state: CachedState): Promise<void> {
  const notified = await getNotifiedAlertIds();
  const fresh = state.alerts.filter(
    (a) => a.severity === 'critical' && !notified.includes(a.id),
  );
  const succeeded: string[] = [];
  for (const alert of fresh.slice(0, 3)) {
    try {
      await chrome.notifications.create(`sb-alert-${alert.id}`, {
        type: 'basic',
        iconUrl: chrome.runtime.getURL('icon/128.png'),
        title: `超脑告警：${alert.title}`,
        message: alert.summary.slice(0, 120),
        priority: 2,
      });
      succeeded.push(alert.id);
    } catch (e) {
      // 通知创建失败：绝不把该 id 写入 notified 集合，否则这条 critical 告警会被永久漏报。
      console.error('[superbrain] 浏览器通知创建失败', alert.id, e);
    }
  }
  if (succeeded.length > 0) {
    await setNotifiedAlertIds([...notified, ...succeeded]);
  }
}

/** 能力门控（参照原 trigger/draftFix 写法；审批/触发/修复接口未部署，只剩 killSwitch）。 */
function requireCapability(caps: Capabilities, kind: 'killSwitch'): string | null {
  if (kind === 'killSwitch' && !caps.killSwitch) {
    return 'kill-switch 能力已关闭（在扩展设置页“规则开关”中开启后重试）';
  }
  return null;
}

async function setupAlarmAndPanel(): Promise<void> {
  await chrome.alarms.create(HEARTBEAT_ALARM, { periodInMinutes: HEARTBEAT_MINUTES });
  // 打开侧栏必须发生在真实用户手势的同步调用栈内。content→sendMessage 不携带 user activation，
  // 故不再在消息回调里调 sidePanel.open()；改由工具栏图标点击打开（Chrome 116+）。
  try {
    await chrome.sidePanel.setPanelBehavior({ openPanelOnActionClick: true });
  } catch (e) {
    console.error('[superbrain] 设置侧栏行为失败', e);
  }
  await refreshState(true);
}

export default defineBackground(() => {
  chrome.runtime.onInstalled.addListener(async () => {
    await setupAlarmAndPanel();
  });

  chrome.runtime.onStartup.addListener(async () => {
    await setupAlarmAndPanel();
  });

  chrome.alarms.onAlarm.addListener(async (alarm) => {
    if (alarm.name === HEARTBEAT_ALARM) await refreshState();
  });

  chrome.notifications.onClicked.addListener(async (notificationId) => {
    await chrome.notifications.clear(notificationId);
    await chrome.tabs.create({ url: ADMIN_URL });
  });

  chrome.runtime.onMessage.addListener((msg: ExtensionMessage, _sender, sendResponse) => {
    void (async () => {
      try {
        switch (msg.type) {
          case 'sb:get-state': {
            sendResponse({ state: await getCache() });
            break;
          }
          case 'sb:refresh': {
            sendResponse({ state: await refreshState(true) });
            break;
          }
          case 'sb:kill-switch': {
            const caps = await getCapabilities();
            const blocked = requireCapability(caps, 'killSwitch');
            if (blocked) {
              sendResponse({ ok: false, error: blocked });
              break;
            }
            // 二次确认：service worker 里不能用 window.confirm，故由 UI 先确认，
            // 消息里带 confirmed=true 才放行；未确认直接拒绝。
            if (!msg.confirmed) {
              sendResponse({ ok: false, needsConfirm: true, error: '需要二次确认后才能执行 kill-switch' });
              break;
            }
            const res = await api.setKillSwitch(
              msg.enabled,
              msg.enabled ? '扩展端开启 kill-switch（停自动防御）' : '扩展端关闭 kill-switch（恢复自动防御）',
            );
            await recordAudit(
              'kill-switch',
              'superbrain',
              msg.enabled
                ? '开启 kill-switch：停掉全部自动防御（stop-defense → log_only）'
                : '关闭 kill-switch：恢复自动防御（resume）',
            );
            sendResponse({ ok: res.ok, error: res.ok ? undefined : res.error });
            if (res.ok) await refreshState(true);
            break;
          }
          case 'sb:get-audit-log': {
            sendResponse({ entries: await getLocalAudit() });
            break;
          }
          case 'sb:get-capabilities': {
            sendResponse({ capabilities: await getCapabilities() });
            break;
          }
          case 'sb:set-capabilities': {
            await setCapabilities(msg.capabilities);
            await recordAudit('set-capabilities', 'extension', '更新能力开关');
            sendResponse({ ok: true });
            await refreshState(true);
            break;
          }
          default: {
            sendResponse({ ok: false, error: '未知消息类型' });
          }
        }
      } catch (e) {
        sendResponse({ ok: false, error: e instanceof Error ? e.message : '后台处理失败' });
      }
    })();
    return true; // 异步 sendResponse
  });
});
