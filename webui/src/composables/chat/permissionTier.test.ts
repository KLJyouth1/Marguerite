import { describe, expect, it } from 'vitest'
import {
  changesForTier,
  isElevatingChange,
  isPermissionElevation,
  permissionTier,
} from './permissionTier'

describe('permissionTier', () => {
  it('derives the tier from the two existing switches', () => {
    // plan 压过运行模式：只读档下即使运行模式是完全访问也仍然只读
    expect(permissionTier('full', 'plan')).toBe('readonly')
    expect(permissionTier('safe', 'plan')).toBe('readonly')
    expect(permissionTier('safe', 'default')).toBe('workspace')
    expect(permissionTier('full', 'default')).toBe('full')
  })

  it('orders the tiers from least to most privileged', () => {
    expect(isPermissionElevation('readonly', 'workspace')).toBe(true)
    expect(isPermissionElevation('readonly', 'full')).toBe(true)
    expect(isPermissionElevation('workspace', 'full')).toBe(true)
    expect(isPermissionElevation('full', 'workspace')).toBe(false)
    expect(isPermissionElevation('workspace', 'readonly')).toBe(false)
    expect(isPermissionElevation('full', 'readonly')).toBe(false)
    expect(isPermissionElevation('full', 'full')).toBe(false)
  })
})

describe('changesForTier', () => {
  it('only asks for plan when switching a writable tier to read-only', () => {
    expect(changesForTier('full', 'default', 'readonly')).toEqual({ collaborationMode: 'plan' })
    // 已经是只读：什么都不用改
    expect(changesForTier('safe', 'plan', 'readonly')).toEqual({})
  })

  it('leaves plan and drops to the sandbox when switching to workspace write', () => {
    expect(changesForTier('full', 'plan', 'workspace')).toEqual({
      collaborationMode: 'default',
      runMode: 'safe',
    })
    expect(changesForTier('safe', 'default', 'workspace')).toEqual({})
    // 从完全访问降到沙箱：只降运行模式
    expect(changesForTier('full', 'default', 'workspace')).toEqual({ runMode: 'safe' })
  })

  it('leaves plan and opens full access when switching to full', () => {
    expect(changesForTier('safe', 'plan', 'full')).toEqual({
      collaborationMode: 'default',
      runMode: 'full',
    })
    expect(changesForTier('full', 'plan', 'full')).toEqual({ collaborationMode: 'default' })
    expect(changesForTier('full', 'default', 'full')).toEqual({})
  })
})

describe('isElevatingChange', () => {
  const base = { runMode: 'safe' as const, collaborationMode: 'default' as const, approvalBypass: false }

  it('treats a higher tier as elevation and a lower tier as an ordinary change', () => {
    expect(isElevatingChange(base, { ...base, runMode: 'full' })).toBe(true)
    expect(isElevatingChange(base, { ...base, collaborationMode: 'plan' })).toBe(false)
    expect(
      isElevatingChange({ ...base, runMode: 'full' }, { ...base, runMode: 'safe' }),
    ).toBe(false)
  })

  it('treats turning approvals off as elevation, turning them back on as ordinary', () => {
    expect(isElevatingChange(base, { ...base, approvalBypass: true })).toBe(true)
    expect(
      isElevatingChange({ ...base, approvalBypass: true }, { ...base, approvalBypass: false }),
    ).toBe(false)
  })

  it('does not call an unchanged state an elevation', () => {
    expect(isElevatingChange(base, base)).toBe(false)
  })
})
