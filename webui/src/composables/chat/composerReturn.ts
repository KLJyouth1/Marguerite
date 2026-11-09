const COMPOSER_RETURN_KEY = 'marguerite.chat.composer-return'

export interface ComposerReturnState {
  fullPath: string
  selectionStart: number
}

export function rememberComposerReturn(state: ComposerReturnState): void {
  try {
    sessionStorage.setItem(COMPOSER_RETURN_KEY, JSON.stringify(state))
  } catch (error) {
    // Route navigation still works when session storage is unavailable.
    console.warn('[composer-return] sessionStorage 写入失败，返回定位不保留', error)
  }
}

export function consumeComposerReturn(fullPath: string): ComposerReturnState | null {
  try {
    const raw = sessionStorage.getItem(COMPOSER_RETURN_KEY)
    if (!raw) return null
    const state = JSON.parse(raw) as Partial<ComposerReturnState>
    if (state.fullPath !== fullPath) return null
    sessionStorage.removeItem(COMPOSER_RETURN_KEY)
    return {
      fullPath: state.fullPath,
      selectionStart: Math.max(0, Math.floor(Number(state.selectionStart) || 0)),
    }
  } catch (error) {
    // 读到损坏/不可用的草稿返回点：按「没有记录」处理，但要留下原因。
    console.warn('[composer-return] 恢复返回定位失败，按无记录处理', error)
    return null
  }
}
