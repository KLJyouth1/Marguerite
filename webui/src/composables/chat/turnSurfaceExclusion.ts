import { computed, ref } from 'vue'

/**
 * 同一回合内"证据面"的展开互斥。
 *
 * 结论行下方同时存在三处可展开内容：证据明细（回执卡）、变更清单、缓存指标。
 * 三块都展开会把消息推到需要滚动的长度（审计 §11 `Q3`），所以约定：
 * **同一时刻只允许展开一个**；展开任意一个，其余自动收起。
 *
 * 以 `sessionKey + 起止时间` 作为回合键，跨消息不互相影响。
 */
export type TurnSurface = 'receipt' | 'changeset' | 'metrics'

const active = ref<{ key: string, surface: TurnSurface } | null>(null)

export function claimTurnSurface(key: string, surface: TurnSurface): void {
  if (!key) return
  active.value = { key, surface }
}

export function releaseTurnSurface(key: string, surface: TurnSurface): void {
  if (active.value?.key === key && active.value.surface === surface) active.value = null
}

export function useTurnSurface(key: () => string, surface: TurnSurface) {
  const isActive = computed(() => Boolean(active.value)
    && active.value?.key === key()
    && active.value?.surface === surface)
  return {
    isActive,
    claim: () => claimTurnSurface(key(), surface),
    release: () => releaseTurnSurface(key(), surface),
  }
}

/** 单测复位用：清空全局占用，避免用例间互相影响。 */
export function resetTurnSurface(): void {
  active.value = null
}
