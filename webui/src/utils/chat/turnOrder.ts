import type { ChatMessage } from '@/types/chat'

/** 同一回合可用的全部归属键：turnId、错误帧的 client id、用户行的 clientId。 */
function correlationKeys(message: ChatMessage): string[] {
  const keys: string[] = []
  const turnId = String(message.turnId || '').trim()
  if (turnId) keys.push(`turn:${turnId}`)
  const turnClientId = String(message.turnClientId || '').trim()
  if (turnClientId) keys.push(`client:${turnClientId}`)
  if (message.role === 'user') {
    const clientId = String(message.clientId || '').trim()
    if (clientId) keys.push(`client:${clientId}`)
  }
  return keys
}

/**
 * 同一回合恒定为「用户消息 → 错误/助手回复」。
 *
 * 只按回合归属（`turnId` / `clientMessageId`）分组，**不按时间戳排序**：
 * 即使错误/助手的 ts 比用户消息更早，它也只会落在自己回合的用户消息之后。
 * 这样发送、重试/幂等重放、离线补发、历史合并四条路径都共享同一套顺序。
 *
 * 同回合的 steer 用户行不会被提前：只把该回合的**第一条**用户消息移到组首，
 * 其余行保持相对顺序（用户 → 部分助手 → steer 用户 → 后续助手 不变）。
 */
export function normalizeTurnOrder(messages: ChatMessage[]): ChatMessage[] {
  if (messages.length < 2) return messages

  interface TurnGroup {
    key: string
    items: ChatMessage[]
  }
  const groups: TurnGroup[] = []
  const byKey = new Map<string, TurnGroup>()
  let currentGroup: TurnGroup | null = null

  const ensureGroup = (key: string): TurnGroup => {
    const existing = byKey.get(key)
    if (existing) return existing
    const group: TurnGroup = { key, items: [] }
    groups.push(group)
    byKey.set(key, group)
    return group
  }

  for (const message of messages) {
    const keys = correlationKeys(message)
    let group: TurnGroup | undefined
    for (const key of keys) {
      const existing = byKey.get(key)
      if (existing) {
        group = existing
        break
      }
    }
    if (!group) {
      if (keys.length > 0) {
        group = ensureGroup(keys[0])
      } else if (message.role === 'user') {
        group = ensureGroup(`user:${groups.length}`)
      } else {
        group = currentGroup ?? ensureGroup(`loose:${groups.length}`)
      }
    }
    // 一个用户行可能同时有 turnId 与 clientId：把两个键都指向同一组，
    // 让「turnId 错误」与「clientId 错误」都归到这条用户消息之后。
    for (const key of keys) byKey.set(key, group)
    group.items.push(message)
    if (keys.length > 0 || message.role === 'user') currentGroup = group
  }

  // 旧网关可能不给错误帧 turn_id：此时一个「只有错误、没有用户」的组
  // 后面紧跟一条无归属的用户消息，把它并回该组，保证用户仍排在错误之前。
  const coalesced: TurnGroup[] = []
  for (const group of groups) {
    const previous = coalesced[coalesced.length - 1]
    const isLoneUnkeyedUser = group.items.length === 1
      && group.items[0]?.role === 'user'
      && correlationKeys(group.items[0]).length === 0
    const previousHasUser = previous?.items.some(item => item.role === 'user') ?? false
    if (isLoneUnkeyedUser && previous && !previousHasUser) {
      previous.items.push(...group.items)
    } else {
      coalesced.push(group)
    }
  }

  let changed = coalesced.length !== groups.length
  for (const group of coalesced) {
    const firstUser = group.items.findIndex(item => item.role === 'user')
    if (firstUser > 0) {
      changed = true
      const [user] = group.items.splice(firstUser, 1)
      group.items.unshift(user)
    }
  }
  if (!changed) return messages
  return coalesced.flatMap(group => group.items)
}
