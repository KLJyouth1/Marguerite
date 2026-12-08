// Background service worker：常驻心跳 + 告警轮询 + 角标 + 离线缓存 + 审计中枢。
// 心跳：chrome.alarms 每 1 分钟拉一次超脑状态（observe 能力关闭时不拉取）。
// 断开后端时缓存 connected=false，各界面诚实显示“未接通”，绝不编造状态。
// 所有写操作（批准 / 触发 / kill-switch）都经本文件统一走服务端 API + 审计，
// 并在能力开关关闭时直接拒绝（不发请求）。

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
import type { CachedState, ExtensionMessage } from '../lib/types';

const HEARTBEAT_ALARM = 'sb-heartbeat';
const ADMIN_URL = 'https://marguerite.gxggm.com/admin/?view=guardian';

async function refreshState(): Promise<CachedState> {
  const caps = await getCapabilities();
  const prev = await getCache();
  if (!caps.observe) {
    // 观察能力关闭：停止拉取，保留上次缓存但标记为“观察已关闭”。
    const next: CachedState = { ...prev, connected: false, lastError: '观察能力已在扩展设置中关闭' };
    await setCache(next);
    await chrome.action.setBadgeText({ text: '' });
    return next;
  }

  const [statusRes, alertsRes, approvalsRes, timelineRes] = await Promise.all([
    api.getStatus(),
    api.getAlerts(),
    api.getApprovals(),
    api.getTimeline(),
  ]);

  if (!statusRes.ok) {
    const next: CachedState = {
      ...prev,
      connected: false,
      lastError: statusRes.error,
    };
    await setCache(next);
    await chrome.action.setBadgeText({ text: '' });
    return next;
  }

  const next: CachedState = {
    status: statusRes.data,
    alerts: alertsRes.ok ? alertsRes.data.alerts : prev.alerts,
    approvals: approvalsRes.ok ? approvalsRes.data.items : prev.approvals,
    timeline: timelineRes.ok ? timelineRes.data.events : prev.timeline,
    lastOkAt: new Date().toISOString(),
    connected: true,
  };
  await setCache(next);

  // 角标：未读告警数（notify 能力关闭时不显示角标、不发通知）。
  const unread = next.alerts.length;
  if (caps.notify) {
    await chrome.action.setBadgeText({ text: unread > 0 ? String(unread) : '' });
    await chrome.action.setBadgeBackgroundColor({ color: '#b91c1c' });
    await maybeNotify(next);
  } else {
    await chrome.action.setBadgeText({ text: '' });
  }
  return next;
}

/** 新 critical 告警只通知一次（按 id 去重）；同一根因 1 小时内后端已去重，这里不再重复发。 */
async function maybeNotify(state: CachedState): Promise<void> {
  const notified = await getNotifiedAlertIds();
  const fresh = state.alerts.filter(
    (a) => a.severity === 'critical' && !notified.includes(a.id),
  );
  for (const alert of fresh.slice(0, 3)) {
    try {
      await chrome.notifications.create(`sb-alert-${alert.id}`, {
        type: 'basic',
        iconUrl: chrome.runtime.getURL('icon/128.png'),
        title: `超脑告警：${alert.title}`,
        message: alert.summary.slice(0, 120),
        priority: 2,
      });
    } catch {
      // 通知失败不影响心跳。
    }
  }
  if (fresh.length > 0) {
    await setNotifiedAlertIds([...notified, ...fresh.map((a) => a.id)]);
  }
}

function requireCapability(
  caps: { trigger: boolean; draftFix: boolean },
  kind: 'trigger' | 'draftFix',
): string | null {
  if (kind === 'trigger' && !caps.trigger) return '触发维护动作能力已关闭（在扩展设置页开启后重试）';
  if (kind === 'draftFix' && !caps.draftFix) return '起草修复能力已关闭（在扩展设置页开启后重试）';
  return null;
}

export default defineBackground(() => {
  chrome.runtime.onInstalled.addListener(async () => {
    await chrome.alarms.create(HEARTBEAT_ALARM, { periodInMinutes: 1 });
    await refreshState();
  });

  chrome.runtime.onStartup.addListener(async () => {
    await chrome.alarms.create(HEARTBEAT_ALARM, { periodInMinutes: 1 });
    await refreshState();
  });

  chrome.alarms.onAlarm.addListener(async (alarm) => {
    if (alarm.name === HEARTBEAT_ALARM) await refreshState();
  });

  chrome.notifications.onClicked.addListener(async (notificationId) => {
    await chrome.notifications.clear(notificationId);
    await chrome.tabs.create({ url: ADMIN_URL });
  });

  chrome.runtime.onMessage.addListener((msg: ExtensionMessage, sender, sendResponse) => {
    void (async () => {
      try {
        switch (msg.type) {
          case 'sb:open-sidepanel': {
            if (sender.tab?.id !== undefined) {
              await chrome.sidePanel.open({ tabId: sender.tab.id });
              sendResponse({ ok: true });
            } else {
              sendResponse({ ok: false, error: '无关联标签页，无法打开侧边栏' });
            }
            break;
          }
          case 'sb:get-state': {
            sendResponse({ state: await getCache() });
            break;
          }
          case 'sb:refresh': {
            sendResponse({ state: await refreshState() });
            break;
          }
          case 'sb:approve': {
            const res = await api.approve(msg.approvalId);
            await recordAudit('approve', `approval:${msg.approvalId}`, `批准${msg.kind}：${msg.approvalId}`);
            sendResponse({ ok: res.ok, error: res.ok ? undefined : res.error });
            if (res.ok) await refreshState();
            break;
          }
          case 'sb:reject': {
            const res = await api.reject(msg.approvalId, msg.reason);
            await recordAudit('reject', `approval:${msg.approvalId}`, `驳回审批：${msg.approvalId}`);
            sendResponse({ ok: res.ok, error: res.ok ? undefined : res.error });
            if (res.ok) await refreshState();
            break;
          }
          case 'sb:trigger-action': {
            const caps = await getCapabilities();
            const blocked = requireCapability(caps, 'trigger');
            if (blocked) {
              sendResponse({ ok: false, error: blocked });
              break;
            }
            const res = await api.triggerAction(msg.actionId);
            await recordAudit('trigger-action', `action:${msg.actionId}`, `触发已批准的维护动作：${msg.actionId}`);
            sendResponse({ ok: res.ok, error: res.ok ? undefined : res.error });
            if (res.ok) await refreshState();
            break;
          }
          case 'sb:approve-fix': {
            const caps = await getCapabilities();
            const blocked = requireCapability(caps, 'draftFix');
            if (blocked) {
              sendResponse({ ok: false, error: blocked });
              break;
            }
            const res = await api.approveFix(msg.fixId);
            await recordAudit(
              'approve-fix',
              `fix:${msg.fixId}`,
              `批准修复草稿：${msg.fixId}（仅批准，后端执行，扩展本身不改任何配置）`,
            );
            sendResponse({ ok: res.ok, error: res.ok ? undefined : res.error });
            if (res.ok) await refreshState();
            break;
          }
          case 'sb:kill-switch': {
            const res = await api.setKillSwitch(msg.enabled);
            await recordAudit(
              'kill-switch',
              'superbrain',
              msg.enabled ? '开启 kill-switch：全部自动防御回 log_only' : '关闭 kill-switch：恢复自动防御',
            );
            sendResponse({ ok: res.ok, error: res.ok ? undefined : res.error });
            if (res.ok) await refreshState();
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
            await refreshState();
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
