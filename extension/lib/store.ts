// 本地存储：能力开关、离线缓存、设备标识、本地只读审计记录。
// 注意：短期 API token 不在这里——只放 chrome.storage.session（见 lib/api.ts）。
// 本地审计记录是只读的（UI 不提供编辑/删除入口），上限 500 条，滚动淘汰最旧的。

import type { AuditEntry, CachedState, Capabilities } from './types';
import { DEFAULT_CAPABILITIES, EMPTY_CACHE } from './types';

const CAP_KEY = 'sb.capabilities';
const CACHE_KEY = 'sb.cache';
const DEVICE_KEY = 'sb.deviceId';
const AUDIT_KEY = 'sb.localAudit';
const NOTIFIED_KEY = 'sb.notifiedAlertIds';
const MAX_LOCAL_AUDIT = 500;

export async function getCapabilities(): Promise<Capabilities> {
  const out = await chrome.storage.local.get(CAP_KEY);
  const saved = out[CAP_KEY] as Partial<Capabilities> | undefined;
  return { ...DEFAULT_CAPABILITIES, ...(saved ?? {}) };
}

export async function setCapabilities(caps: Capabilities): Promise<void> {
  await chrome.storage.local.set({ [CAP_KEY]: caps });
}

export async function getCache(): Promise<CachedState> {
  const out = await chrome.storage.local.get(CACHE_KEY);
  const saved = out[CACHE_KEY] as CachedState | undefined;
  return saved ?? { ...EMPTY_CACHE };
}

export async function setCache(cache: CachedState): Promise<void> {
  await chrome.storage.local.set({ [CACHE_KEY]: cache });
}

/** 设备标识：本地随机 UUID，仅用于审计事件的 actor=extension 区分设备。不是密钥，不含任何账号信息。 */
export async function getDeviceId(): Promise<string> {
  const out = await chrome.storage.local.get(DEVICE_KEY);
  const existing = out[DEVICE_KEY];
  if (typeof existing === 'string' && existing.length > 0) return existing;
  const id = globalThis.crypto?.randomUUID
    ? globalThis.crypto.randomUUID()
    : `sb-${Date.now().toString(36)}-${Math.floor(Math.random() * 1e9).toString(36)}`;
  await chrome.storage.local.set({ [DEVICE_KEY]: id });
  return id;
}

export async function appendLocalAudit(entry: Omit<AuditEntry, 'id' | 'synced'> & { synced?: boolean }): Promise<AuditEntry> {
  const full: AuditEntry = {
    ...entry,
    id: `local-${Date.now()}-${Math.floor(Math.random() * 1e6)}`,
    synced: entry.synced ?? false,
  };
  const out = await chrome.storage.local.get(AUDIT_KEY);
  const list = (out[AUDIT_KEY] as AuditEntry[] | undefined) ?? [];
  list.push(full);
  const trimmed = list.slice(-MAX_LOCAL_AUDIT);
  await chrome.storage.local.set({ [AUDIT_KEY]: trimmed });
  return full;
}

export async function getLocalAudit(): Promise<AuditEntry[]> {
  const out = await chrome.storage.local.get(AUDIT_KEY);
  return ((out[AUDIT_KEY] as AuditEntry[] | undefined) ?? []).slice().reverse();
}

export async function getNotifiedAlertIds(): Promise<string[]> {
  const out = await chrome.storage.local.get(NOTIFIED_KEY);
  return ((out[NOTIFIED_KEY] as string[] | undefined) ?? []).slice(-200);
}

export async function setNotifiedAlertIds(ids: string[]): Promise<void> {
  await chrome.storage.local.set({ [NOTIFIED_KEY]: ids.slice(-200) });
}
