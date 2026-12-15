// 状态视频的状态映射（纯数据 / 纯函数，node 环境即可验证）。
//
// 这里锁的是「同源」硬约束：六个状态只允许指向既有光谱通道，不允许出现新色值；
// 素材名与 i18n 键必须一一对应，未知状态一律落 idle（仪表不能因为脏数据空白）。
import { describe, expect, it } from 'vitest'

import {
  AGENT_AVATAR_STATES,
  AGENT_AVATAR_STATE_META,
  avatarPosterUrl,
  avatarStateMeta,
  avatarVideoUrl,
  isAgentAvatarState,
  normalizeAgentAvatarState,
} from './avatarStates'

describe('agent avatar state meta', () => {
  it('maps all six states and only reuses the spectral channel tokens', () => {
    expect(AGENT_AVATAR_STATES).toHaveLength(6)
    for (const state of AGENT_AVATAR_STATES) {
      const meta = AGENT_AVATAR_STATE_META[state]
      expect(meta.state).toBe(state)
      // 不新造色值：tone 必须是 var(--mv-chan-*) 光谱通道。
      expect(meta.tone).toMatch(/^var\(--mv-chan-[a-z]+\)$/)
      expect(meta.media).toBe(state)
      expect(meta.i18n).toBe(state)
    }
  })

  it('only breathes when there is nothing to progress, only spins while running', () => {
    expect(AGENT_AVATAR_STATE_META.idle.breath).toBe(true)
    expect(AGENT_AVATAR_STATE_META.thinking.breath).toBe(true)
    expect(AGENT_AVATAR_STATE_META.working.running).toBe(true)
    // 等待确认是「环脉冲」而不是旋转：不呼吸、不旋转。
    expect(AGENT_AVATAR_STATE_META.waiting.breath).toBe(false)
    expect(AGENT_AVATAR_STATE_META.waiting.running).toBe(false)
    expect(AGENT_AVATAR_STATE_META.done.breath).toBe(false)
    expect(AGENT_AVATAR_STATE_META.error.running).toBe(false)
  })

  it('normalizes unknown states to idle instead of rendering a blank meter', () => {
    expect(isAgentAvatarState('working')).toBe(true)
    expect(isAgentAvatarState('bogus')).toBe(false)
    expect(normalizeAgentAvatarState('bogus')).toBe('idle')
    expect(normalizeAgentAvatarState(null)).toBe('idle')
    expect(avatarStateMeta(undefined).state).toBe('idle')
  })

  it('derives both media URLs from the state and the shared static-asset base', () => {
    expect(avatarVideoUrl('thinking')).toContain('media/avatar/thinking.mp4')
    expect(avatarPosterUrl('waiting')).toContain('media/avatar/waiting.poster.jpg')
  })
})
