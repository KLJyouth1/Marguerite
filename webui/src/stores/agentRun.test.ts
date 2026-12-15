// 共享 run 状态（外壳状态视频的 working / done 来源）。
//
// 锁两件事：① 映射只从真实 runStatus 推出，用户取消不喊 error；② done 4s 自动退役，
// error 保持到下一轮 run 开始（否则一次失败会被下一帧 idle 抹掉）。
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'

import {
  AGENT_RUN_DONE_DECAY_MS,
  isLiveRunPhase,
  nextAgentRunPhase,
  useAgentRunStore,
} from './agentRun'

describe('nextAgentRunPhase', () => {
  it('maps live run states onto the meter phases', () => {
    expect(nextAgentRunPhase('idle', 'queued')).toBe('thinking')
    expect(nextAgentRunPhase('thinking', 'running')).toBe('working')
    expect(nextAgentRunPhase('working', 'approval_pending')).toBe('waiting')
  })

  it('treats a failure as an error but a user stop as a plain stop', () => {
    expect(nextAgentRunPhase('working', 'failed')).toBe('error')
    expect(nextAgentRunPhase('working', 'timeout')).toBe('error')
    // 用户主动停止 / 被打断不是故障：不亮红灯。
    expect(nextAgentRunPhase('working', 'cancelled')).toBe('idle')
    expect(nextAgentRunPhase('working', 'interrupted')).toBe('idle')
  })

  it('only lights done when a live run settles into idle', () => {
    expect(nextAgentRunPhase('working', 'idle')).toBe('done')
    expect(nextAgentRunPhase('waiting', 'idle')).toBe('done')
    // 从来没跑过：idle 就是 idle，不是 done。
    expect(nextAgentRunPhase('idle', 'idle')).toBe('idle')
  })

  it('keeps an error visible until the next run starts', () => {
    expect(nextAgentRunPhase('error', 'idle')).toBe('error')
    expect(nextAgentRunPhase('error', 'queued')).toBe('thinking')
  })

  it('classifies live phases', () => {
    expect(isLiveRunPhase('thinking')).toBe(true)
    expect(isLiveRunPhase('working')).toBe(true)
    expect(isLiveRunPhase('waiting')).toBe(true)
    expect(isLiveRunPhase('done')).toBe(false)
    expect(isLiveRunPhase('error')).toBe(false)
  })
})

describe('agentRun store', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    vi.useFakeTimers()
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  it('walks a full turn: thinking → working → done → idle', () => {
    const store = useAgentRunStore()
    expect(store.phase).toBe('idle')

    store.applyRunStatus('queued')
    expect(store.phase).toBe('thinking')

    store.applyRunStatus('running')
    expect(store.phase).toBe('working')

    store.applyRunStatus('idle')
    expect(store.phase).toBe('done')

    vi.advanceTimersByTime(AGENT_RUN_DONE_DECAY_MS)
    expect(store.phase).toBe('idle')
  })

  it('does not restart the done decay when the same phase is written twice', () => {
    const store = useAgentRunStore()
    store.applyRunStatus('running')
    store.applyRunStatus('idle')
    expect(store.phase).toBe('done')

    vi.advanceTimersByTime(AGENT_RUN_DONE_DECAY_MS - 100)
    store.applyRunStatus('idle')
    expect(store.phase).toBe('done')

    vi.advanceTimersByTime(100)
    expect(store.phase).toBe('idle')
  })

  it('holds a failure until reset or the next run', () => {
    const store = useAgentRunStore()
    store.applyRunStatus('running')
    store.applyRunStatus('failed')
    expect(store.phase).toBe('error')

    vi.advanceTimersByTime(AGENT_RUN_DONE_DECAY_MS * 3)
    expect(store.phase).toBe('error')

    store.reset()
    expect(store.phase).toBe('idle')
    expect(store.source).toBeNull()
  })
})
