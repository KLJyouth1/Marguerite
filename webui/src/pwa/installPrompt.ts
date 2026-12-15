// 安装提示的持久化：用户关掉一次，就不再拿同一条提示打扰他。
//
// 只记一个布尔位（不记设备/浏览器信息）；localStorage 不可用（隐私模式）时
// 静默退化为「本次会话不再提示」，不抛错。
export const INSTALL_DISMISSED_KEY = 'marguerite.pwa.install-dismissed'

type DismissStore = Pick<Storage, 'getItem' | 'setItem'>

/** `beforeinstallprompt` 事件的最小契约（Chromium 私有事件，TS DOM 库未收录）。 */
export interface InstallPromptEvent extends Event {
  prompt: () => Promise<void>
  userChoice?: Promise<{ outcome: 'accepted' | 'dismissed' }>
}

export function isInstallDismissed(store: DismissStore | null | undefined): boolean {
  if (!store) return false
  try {
    return store.getItem(INSTALL_DISMISSED_KEY) === '1'
  } catch {
    return false
  }
}

export function rememberInstallDismissed(store: DismissStore | null | undefined): void {
  try {
    store?.setItem(INSTALL_DISMISSED_KEY, '1')
  } catch {
    /* 隐私模式：记不住就算了，本次会话已经关掉了 */
  }
}
