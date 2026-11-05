import { reactive, onScopeDispose } from 'vue'

/**
 * Chat-surface command registry.
 *
 * The command palette is global, but several actions only exist while the chat
 * view is mounted (focus composer / jump to latest / select messages). Rather
 * than threading refs through App, ChatView registers real handlers here and
 * the palette renders the matching rows only when a handler is present.
 */
export type ChatCommandId =
  | 'focus-composer'
  | 'jump-latest'
  | 'select-messages'
  | 'export-markdown'
  | 'copy-last-reply'

const handlers = reactive(new Map<ChatCommandId, () => void>())

export function registerChatCommands(next: Partial<Record<ChatCommandId, () => void>>) {
  const ids = Object.keys(next) as ChatCommandId[]
  for (const id of ids) {
    const handler = next[id]
    if (handler) handlers.set(id, handler)
  }
  onScopeDispose(() => {
    for (const id of ids) handlers.delete(id)
  })
}

export function hasChatCommand(id: ChatCommandId): boolean {
  return handlers.has(id)
}

export function runChatCommand(id: ChatCommandId): void {
  handlers.get(id)?.()
}
