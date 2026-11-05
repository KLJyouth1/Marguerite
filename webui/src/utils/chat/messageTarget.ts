import type { ChatRenderedMessage } from '@/types/chat'

export function findMessageTargetIndex(
  messages: readonly ChatRenderedMessage[],
  target: string,
): number {
  return messages.findIndex(message => {
    if (message.messageId === target || message.id === target) return true
    return message.toolCalls?.some(call => call.toolId === target) ?? false
  })
}

export async function ensureMessageTargetLoaded(options: {
  target: string
  messages: () => readonly ChatRenderedMessage[]
  hasMore: () => boolean
  loadEarlier: () => Promise<void>
  maxPages?: number
}): Promise<number> {
  const maxPages = options.maxPages ?? 500
  let index = findMessageTargetIndex(options.messages(), options.target)
  let pages = 0
  while (index < 0 && options.hasMore() && pages < maxPages) {
    await options.loadEarlier()
    pages += 1
    index = findMessageTargetIndex(options.messages(), options.target)
  }
  return index
}
