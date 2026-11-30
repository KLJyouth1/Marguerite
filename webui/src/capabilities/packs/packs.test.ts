import { describe, expect, it } from 'vitest'
import { CAPABILITY_PACKS, findPack } from './registry'
import { validatePack } from './schema'
import {
  AUTO_SELECT_CONFIDENCE,
  decideStickySelection,
  detectPackIntent,
} from './intents'

describe('capability pack schema', () => {
  it('declares a complete schema for every registered pack', () => {
    for (const pack of CAPABILITY_PACKS) {
      expect(validatePack(pack), pack.id).toEqual([])
    }
  })

  it('keeps ids unique and covers the seven requested domains', () => {
    const ids = CAPABILITY_PACKS.map(pack => pack.id)
    expect(new Set(ids).size).toBe(ids.length)
    expect(CAPABILITY_PACKS.map(pack => pack.domain)).toEqual([
      'ark',
      'ark',
      'ark',
      'ark',
      'ark',
      'three-d',
      'audio',
      'office',
      'image',
      'database',
      'backend',
      'frontend',
    ])
  })

  it('marks exactly four packs as wired and eight as declared', () => {
    const wired = CAPABILITY_PACKS.filter(pack => pack.status === 'wired').map(pack => pack.id)
    const declared = CAPABILITY_PACKS.filter(pack => pack.status === 'declared').map(pack => pack.id)
    expect(wired).toEqual(['three-d-gaussian', 'audio-editing', 'office-docs', 'image-design'])
    expect(declared).toEqual([
      'ark-direction',
      'ark-requirements',
      'ark-develop',
      'ark-test',
      'ark-accept',
      'database-design',
      'backend-dev',
      'frontend-dev',
    ])
  })

  it('image-design is wired and its design action produces files', () => {
    const pack = findPack('image-design')
    expect(pack?.status).toBe('wired')
    expect(pack?.actions[0].producesFiles).toBe(true)
    expect(pack?.blockers).toBeUndefined()
  })

  it('gives every declared pack an explicit blockers list', () => {
    for (const pack of CAPABILITY_PACKS.filter(item => item.status === 'declared')) {
      expect(pack.blockers?.length, pack.id).toBeGreaterThan(0)
      for (const blocker of pack.blockers!) {
        expect(blocker.missing.trim(), pack.id).not.toBe('')
        expect(blocker.reasonKey.trim(), pack.id).not.toBe('')
      }
    }
  })

  it('previews inside the conversation, never a new route', () => {
    for (const pack of CAPABILITY_PACKS) {
      expect(pack.preview.inChat, pack.id).toBe(true)
    }
  })
})

describe('intent selection', () => {
  it('selects the audio pack for the acceptance sentence', () => {
    const match = detectPackIntent('把这段音频剪成 30 秒')
    expect(match?.packId).toBe('audio-editing')
    expect(match?.action).toBe('trim')
    expect(match?.confidence).toBeGreaterThanOrEqual(AUTO_SELECT_CONFIDENCE)
    expect(match?.matched).toContain('剪成')
  })

  it('selects the office pack for deck/spreadsheet requests', () => {
    expect(detectPackIntent('帮我做个 10 页的 PPT')?.packId).toBe('office-docs')
    expect(detectPackIntent('把这份数据导出成 Excel')?.packId).toBe('office-docs')
  })

  it('selects the 3D pack for splat/scene requests', () => {
    expect(detectPackIntent('用高斯泼溅重建这个 3D 场景')?.packId).toBe('three-d-gaussian')
  })

  it('returns null for small talk so a pinned pack is not swapped', () => {
    expect(detectPackIntent('谢谢，先这样')).toBeNull()
  })
})

describe('sticky selection (protects prefix cache)', () => {
  it('selects on the first confident turn', () => {
    const candidate = detectPackIntent('把这段音频剪成 30 秒')
    expect(decideStickySelection({ currentPackId: null, candidate }).action).toBe('select')
  })

  it('keeps the pinned pack when the same domain is mentioned again', () => {
    const candidate = detectPackIntent('再把它剪成 15 秒')
    expect(decideStickySelection({ currentPackId: 'audio-editing', candidate })).toEqual({
      action: 'keep',
      reason: 'same-pack',
    })
  })

  it('keeps the pinned pack for unrelated chatter', () => {
    expect(decideStickySelection({ currentPackId: 'audio-editing', candidate: null })).toEqual({
      action: 'keep',
      reason: 'no-signal',
    })
  })

  it('switches only on a clearly different, stronger task type', () => {
    const candidate = detectPackIntent('现在帮我生成 excel 表格')
    expect(decideStickySelection({ currentPackId: 'audio-editing', candidate }).action).toBe('switch')
  })

  it('does not switch on a weak secondary signal', () => {
    const candidate = {
      ...detectPackIntent('顺便提一句 3d')!,
    }
    expect(decideStickySelection({ currentPackId: 'audio-editing', candidate }).action).toBe('keep')
  })
})

describe('pack lookup', () => {
  it('resolves wired packs by id', () => {
    expect(findPack('audio-editing')?.preview.kind).toBe('audio')
    expect(findPack('office-docs')?.preview.kind).toBe('slides')
    expect(findPack('three-d-gaussian')?.degradation.mode).toBe('plan-only')
  })
})
