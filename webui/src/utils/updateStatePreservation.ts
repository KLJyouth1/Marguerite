/**
 * 更新前后的界面状态保护。
 *
 * 用户反馈「更新后布局/主题/会话状态被重置」。更新本身只替换程序文件，
 * 但 WebView 存储被回收、或安装器清理用户数据目录时，浏览器本地的偏好会丢。
 * 这里在安装前把**界面偏好**快照到同一个 localStorage 的独立键，
 * 启动后只补「缺失」的键，绝不覆盖用户更新后刚改的新值。
 *
 * 会话记录（任务/任务记录）不在浏览器里，由 Rust 侧
 * `backup_user_state` / `restore_missing_user_state` 对 `sessions.db` 做同样
 * 的「缺什么补什么」，两边口径一致。
 */

export const UPDATE_UI_STATE_SNAPSHOT_KEY = 'marguerite.update.ui-state'

/** 只保护界面偏好；业务数据与会话不进 localStorage 快照。 */
const PRESERVED_KEYS = [
  'marguerite-theme',
  'marguerite-locale',
  'marguerite-boot-animation',
  'marguerite.sidebar.width.v1',
  'marguerite.sidebar.iconRail.v1',
  'marguerite-right-sidebar-tabs',
] as const

export interface UiStateSnapshot {
  at: number
  values: Record<string, string>
}

function safeStorage(storage?: Storage | null): Storage | null {
  if (storage) return storage
  if (typeof localStorage === 'undefined') return null
  return localStorage
}

export function readUiStateSnapshot(storage?: Storage | null): UiStateSnapshot | null {
  const store = safeStorage(storage)
  if (!store) return null
  try {
    const raw = store.getItem(UPDATE_UI_STATE_SNAPSHOT_KEY)
    if (!raw) return null
    const parsed = JSON.parse(raw) as Partial<UiStateSnapshot>
    if (!parsed || typeof parsed !== 'object' || !parsed.values) return null
    if (typeof parsed.values !== 'object') return null
    return {
      at: typeof parsed.at === 'number' ? parsed.at : 0,
      values: parsed.values as Record<string, string>,
    }
  } catch {
    return null
  }
}

/** 安装前调用：把当前界面偏好写进快照（幂等，重复调用只覆盖快照本身）。 */
export function snapshotUiState(storage?: Storage | null): UiStateSnapshot {
  const store = safeStorage(storage)
  const values: Record<string, string> = {}
  if (store) {
    for (const key of PRESERVED_KEYS) {
      try {
        const value = store.getItem(key)
        if (value !== null) values[key] = value
      } catch {
        // 存储被禁用：跳过这一项，不阻断更新。
      }
    }
    try {
      store.setItem(
        UPDATE_UI_STATE_SNAPSHOT_KEY,
        JSON.stringify({ at: Date.now(), values }),
      )
    } catch {
      // 快照写不进去时更新仍可继续；Rust 侧仍会备份会话数据。
    }
  }
  return { at: Date.now(), values }
}

/**
 * 启动后调用：只恢复**当前缺失**的键。返回实际恢复的键名，便于诊断日志
 * 与测试断言；用户已改过的新值不会被旧快照覆盖。
 */
export function restoreMissingUiState(storage?: Storage | null): string[] {
  const store = safeStorage(storage)
  const snapshot = readUiStateSnapshot(store)
  if (!store || !snapshot) return []
  const restored: string[] = []
  for (const [key, value] of Object.entries(snapshot.values)) {
    try {
      if (store.getItem(key) === null) {
        store.setItem(key, value)
        restored.push(key)
      }
    } catch {
      // 单项失败不阻断其余键。
    }
  }
  return restored
}

export function clearUiStateSnapshot(storage?: Storage | null): void {
  const store = safeStorage(storage)
  if (!store) return
  try {
    store.removeItem(UPDATE_UI_STATE_SNAPSHOT_KEY)
  } catch {
    // ignore
  }
}
