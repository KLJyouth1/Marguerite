// @vitest-environment happy-dom
//
// useMallowPetAgentFeed.test.ts — 「网关真实事件 → 桌宠事件」翻译自检。
//
// 覆盖：已知 to_state 映射、未知状态不发明、回合边界终止判定、
// 终止事件去重（防养成重复计数）、原文透传不编造、取消订阅。
import { beforeEach, describe, expect, it } from 'vitest'
import { useMallowPetAgentFeed, type MallowPetEventSource } from './useMallowPetAgentFeed'

interface FakeSource {
  source: MallowPetEventSource
  subscribed: Set<string>
  emit: (event: string, payload: unknown) => void
}

function fakeSource(): FakeSource {
  const handlers = new Map<string, Set<(payload: unknown) => void>>()
  const subscribed = new Set<string>()
  const source: MallowPetEventSource = {
    on(event, handler) {
      subscribed.add(event)
      if (!handlers.has(event)) handlers.set(event, new Set())
      handlers.get(event)!.add(handler)
      return () => {
        handlers.get(event)?.delete(handler)
      }
    },
  }
  const emit = (event: string, payload: unknown): void => {
    const set = handlers.get(event)
    if (!set || set.size === 0) throw new Error(`事件未被订阅：${event}`)
    for (const handler of [...set]) handler(payload)
  }
  return { source, subscribed, emit }
}

describe('useMallowPetAgentFeed — 真实事件翻译', () => {
  let fake: FakeSource

  beforeEach(() => {
    fake = fakeSource()
  })

  it('只订阅 RpcEventMap 里真实存在的事件名', () => {
    useMallowPetAgentFeed(fake.source).subscribe()
    expect([...fake.subscribed].sort()).toEqual([
      'session.event.state_change',
      'session.event.task_group.done',
      'session.event.task_group.failed',
      'session.event.tool_use_start',
      'sessions.changed',
      'task.running',
    ])
  })

  it('state_change 的已知 to_state 各自映射到对应桌宠事件', () => {
    const feed = useMallowPetAgentFeed(fake.source)
    feed.subscribe()

    fake.emit('session.event.state_change', { to_state: 'thinking', session_key: 's1' })
    expect(feed.event.value?.type).toBe('agent-thinking')

    for (const state of ['streaming', 'tool_calling', 'tool_use', 'running']) {
      fake.emit('session.event.state_change', { to_state: state })
      expect(feed.event.value?.type, `${state} 必须映射成 agent-working`).toBe('agent-working')
    }
  })

  it('toState 驼峰别名与 to_state 等价', () => {
    const feed = useMallowPetAgentFeed(fake.source)
    feed.subscribe()
    fake.emit('session.event.state_change', { toState: 'thinking' })
    expect(feed.event.value?.type).toBe('agent-thinking')
  })

  it('未知 to_state / 缺字段 / 非对象 payload 一律不产生事件（不发明状态）', () => {
    const feed = useMallowPetAgentFeed(fake.source)
    feed.subscribe()
    fake.emit('session.event.state_change', { to_state: 'teleporting' })
    fake.emit('session.event.state_change', { session_key: 's1' })
    fake.emit('session.event.state_change', 'thinking')
    fake.emit('session.event.state_change', null)
    expect(feed.event.value).toBeNull()
  })

  it('回合边界：turn_start → working；turn_end + idle → done；turn_end + error → error 并透传原文', () => {
    const feed = useMallowPetAgentFeed(fake.source)
    feed.subscribe()

    fake.emit('sessions.changed', { occasion: 'turn_start', run_status: 'running' })
    expect(feed.event.value?.type).toBe('agent-working')

    fake.emit('sessions.changed', { occasion: 'turn_end', run_status: 'idle' })
    expect(feed.event.value?.type).toBe('agent-done')

    fake.emit('sessions.changed', { occasion: 'turn_start' })
    fake.emit('sessions.changed', {
      occasion: 'turn_end',
      run_status: 'error',
      terminal_message: '网关超时',
    })
    expect(feed.event.value?.type).toBe('agent-error')
    expect(feed.event.value?.message).toBe('网关超时')
  })

  it('没有 occasion 的 sessions.changed 不做终止判定（不凭空造一次完成）', () => {
    const feed = useMallowPetAgentFeed(fake.source)
    feed.subscribe()
    fake.emit('sessions.changed', { run_status: 'idle' })
    fake.emit('sessions.changed', { occasion: 'renamed' })
    expect(feed.event.value).toBeNull()
  })

  it('task.running / tool_use_start → working；task_group.done → done；task_group.failed → error', () => {
    const feed = useMallowPetAgentFeed(fake.source)
    feed.subscribe()

    fake.emit('task.running', { task_id: 't1' })
    expect(feed.event.value?.type).toBe('agent-working')
    expect(feed.event.value?.taskId).toBe('t1')

    fake.emit('session.event.tool_use_start', { tool: 'read_file' })
    expect(feed.event.value?.type).toBe('agent-working')

    fake.emit('session.event.task_group.done', { group_id: 'g1' })
    expect(feed.event.value?.type).toBe('agent-done')

    fake.emit('session.event.state_change', { to_state: 'running' })
    fake.emit('session.event.task_group.failed', { terminal_reason: '子任务失败' })
    expect(feed.event.value?.type).toBe('agent-error')
    expect(feed.event.value?.message).toBe('子任务失败')
  })

  it('同一回合的 turn_end(done) 与 task_group.done 只放行一次（防养成重复计数）', () => {
    const feed = useMallowPetAgentFeed(fake.source)
    feed.subscribe()

    fake.emit('sessions.changed', { occasion: 'turn_end', run_status: 'idle', turn_id: 'turn-1' })
    const first = feed.event.value
    expect(first?.type).toBe('agent-done')

    fake.emit('session.event.task_group.done', { turn_id: 'turn-1' })
    expect(feed.event.value).toBe(first)
  })

  it('没有 id 的终止事件也只放行一次（armed 守卫，与 key 守卫互补）', () => {
    const feed = useMallowPetAgentFeed(fake.source)
    feed.subscribe()

    // 两个终止事件都不带 turn_id / task_id：此时只有 armed 守卫能拦住第二次放行。
    fake.emit('sessions.changed', { occasion: 'turn_end', run_status: 'idle' })
    const first = feed.event.value
    expect(first?.type).toBe('agent-done')

    fake.emit('session.event.task_group.done', { group_id: 'g1' })
    expect(feed.event.value).toBe(first)
  })

  it('新回合开始后重新上膛，下一次终止能放行', () => {
    const feed = useMallowPetAgentFeed(fake.source)
    feed.subscribe()

    fake.emit('sessions.changed', { occasion: 'turn_end', run_status: 'idle', turn_id: 'turn-1' })
    expect(feed.event.value?.type).toBe('agent-done')

    fake.emit('session.event.state_change', { to_state: 'running' })
    expect(feed.event.value?.type).toBe('agent-working')

    fake.emit('sessions.changed', { occasion: 'turn_end', run_status: 'idle', turn_id: 'turn-2' })
    expect(feed.event.value?.type).toBe('agent-done')
  })

  it('相同 turn_id 的重复终止即使被重新上膛也不放行', () => {
    const feed = useMallowPetAgentFeed(fake.source)
    feed.subscribe()

    fake.emit('sessions.changed', { occasion: 'turn_end', run_status: 'idle', turn_id: 'turn-1' })
    const first = feed.event.value
    fake.emit('session.event.state_change', { to_state: 'running' })
    fake.emit('session.event.task_group.done', { turn_id: 'turn-1' })
    expect(feed.event.value?.type).toBe('agent-working')
    expect(feed.event.value).not.toBe(first)
  })

  it('不编造字段：payload 里没有 message / taskId 就不带，at 是收到事件的 ISO 时间', () => {
    const feed = useMallowPetAgentFeed(fake.source)
    feed.subscribe()
    const before = Date.now()
    fake.emit('session.event.state_change', { to_state: 'thinking' })
    const after = Date.now()

    const event = feed.event.value
    expect(event?.type).toBe('agent-thinking')
    expect(Object.prototype.hasOwnProperty.call(event, 'message')).toBe(false)
    expect(Object.prototype.hasOwnProperty.call(event, 'taskId')).toBe(false)
    const at = Date.parse(event?.at ?? '')
    expect(Number.isNaN(at)).toBe(false)
    expect(at).toBeGreaterThanOrEqual(before - 1000)
    expect(at).toBeLessThanOrEqual(after + 1000)
  })

  it('取消订阅后不再产生事件，重复取消不抛错', () => {
    const feed = useMallowPetAgentFeed(fake.source)
    const unsubscribe = feed.subscribe()
    unsubscribe()
    unsubscribe()
    expect(() => fake.emit('session.event.state_change', { to_state: 'thinking' })).toThrow(
      /未被订阅/,
    )
    expect(feed.event.value).toBeNull()
  })
})
