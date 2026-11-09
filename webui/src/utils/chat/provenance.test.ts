import { describe, expect, it } from 'vitest'
import { SUBAGENT_RELAY_BADGE, provenanceBadge } from './provenance'

describe('provenanceBadge', () => {
  it('normalises only declared enum synonyms', () => {
    expect(provenanceBadge('local_exec')?.kind).toBe('local_exec')
    expect(provenanceBadge('local-exec')?.kind).toBe('local_exec')
    expect(provenanceBadge('TOOL_RECEIPT')?.kind).toBe('tool_receipt')
    expect(provenanceBadge('subagent')?.kind).toBe('agent_relay')
    expect(provenanceBadge('model_claim')?.kind).toBe('model_claim')
  })

  it('degrades to null when the backend says nothing', () => {
    // 口径：字段缺席不推断、不回填 —— 绝不默认成 model_claim。
    expect(provenanceBadge(undefined)).toBeNull()
    expect(provenanceBadge(null)).toBeNull()
    expect(provenanceBadge('')).toBeNull()
    expect(provenanceBadge('   ')).toBeNull()
    expect(provenanceBadge(42)).toBeNull()
    expect(provenanceBadge('guessed_by_ui')).toBeNull()
  })

  it('marks relayed and self-reported sources as unverified', () => {
    expect(provenanceBadge('agent_relay')?.unverified).toBe(true)
    expect(provenanceBadge('model_claim')?.unverified).toBe(true)
    expect(provenanceBadge('local_exec')?.unverified).toBe(false)
    expect(provenanceBadge('tool_receipt')?.unverified).toBe(false)
  })

  it('keeps the subagent relay badge structural, not inferred from content', () => {
    expect(SUBAGENT_RELAY_BADGE.kind).toBe('agent_relay')
    expect(SUBAGENT_RELAY_BADGE.labelKey).toBe('chat.provenance.agentRelay')
  })
})
