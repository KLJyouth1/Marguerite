// 外壳状态视频的状态来源：只映射真实信号，不发明业务状态。
import { describe, expect, it } from 'vitest'

import { deriveAgentAvatarState, type AgentAvatarStateSource } from './useAgentAvatarState'
import type { AgentRunPhase } from '@/stores/agentRun'

function source(
  partial: Partial<{
    approvals: number
    connection: 'disconnected' | 'connecting' | 'connected'
    runPhase: AgentRunPhase
  }>,
): AgentAvatarStateSource {
  return {
    approvalCount: () => partial.approvals ?? 0,
    connection: () => partial.connection ?? 'connected',
    runPhase: () => partial.runPhase ?? 'idle',
  }
}

describe('deriveAgentAvatarState', () => {
  it('puts pending approvals first: the agent is waiting on a human', () => {
    expect(deriveAgentAvatarState(source({ approvals: 2, connection: 'connected' }))).toBe('waiting')
    // 断线时仍要先喊「等你确认」：挂起审批比连接状态更需要人。
    expect(deriveAgentAvatarState(source({ approvals: 1, connection: 'disconnected' }))).toBe('waiting')
  })

  it('surfaces the shared run phase so the shell can show working / done', () => {
    expect(deriveAgentAvatarState(source({ runPhase: 'thinking' }))).toBe('thinking')
    expect(deriveAgentAvatarState(source({ runPhase: 'working' }))).toBe('working')
    expect(deriveAgentAvatarState(source({ runPhase: 'waiting' }))).toBe('waiting')
    expect(deriveAgentAvatarState(source({ runPhase: 'done' }))).toBe('done')
    expect(deriveAgentAvatarState(source({ runPhase: 'error' }))).toBe('error')
  })

  it('lets a dropped connection outrank a finished run', () => {
    expect(deriveAgentAvatarState(source({ runPhase: 'done', connection: 'disconnected' }))).toBe('error')
  })

  it('shows thinking while the transport is still connecting', () => {
    expect(deriveAgentAvatarState(source({ connection: 'connecting' }))).toBe('thinking')
  })

  it('reports a dropped connection instead of pretending to be idle', () => {
    expect(deriveAgentAvatarState(source({ connection: 'disconnected' }))).toBe('error')
  })

  it('is idle when connected with nothing in flight', () => {
    expect(deriveAgentAvatarState(source({ connection: 'connected' }))).toBe('idle')
  })
})
