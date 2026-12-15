// @vitest-environment node
import { describe, expect, it } from 'vitest'
import {
  budgetUsage,
  createProject,
  deriveAssetCards,
  normalizeProject,
  promptVersionUsage,
  shotAttemptCount,
  shotCandidates,
  verdictRank,
  type Asset,
  type GenerationJob,
  type PromptVersion,
  type StageParams,
} from './model'
import { defaultStage } from './model'

function makeAsset(over: Partial<Asset> & { id: string }): Asset {
  return {
    kind: 'video',
    name: over.id,
    relPath: `${over.id}.mp4`,
    bytes: 1024,
    sha256: 'x',
    createdAt: '2026-12-01T00:00:00.000Z',
    origin: 'generation',
    tags: [],
    text: '',
    lineage: {},
    ...over,
  } as Asset
}

function makeJob(over: Partial<GenerationJob> & { id: string; shotId: string }): GenerationJob {
  return {
    promptVersionId: 'pv1',
    prompt: 'p',
    status: 'succeeded',
    progress: 100,
    attempts: 1,
    createdAt: '2026-12-01T00:00:00.000Z',
    updatedAt: '2026-12-01T00:00:00.000Z',
    log: [],
    ...over,
  } as GenerationJob
}

function makeVersion(over: Partial<PromptVersion> & { id: string; version: number }): PromptVersion {
  return { text: `t${over.version}`, lang: 'en', params: defaultStage(), compiledAt: '2026-12-01T00:00:00.000Z', ...over } as PromptVersion
}

describe('shotCandidates / shotAttemptCount', () => {
  it('counts only video assets whose lineage points back to the shot', () => {
    const p = normalizeProject(createProject('cands'))
    const shot = p.shots[0]
    p.assets.push(
      makeAsset({ id: 'a1', lineage: { shotId: shot.id } }),
      makeAsset({ id: 'a2', lineage: { shotId: shot.id } }),
      // 别的镜头的候选，不能混进来
      makeAsset({ id: 'a3', lineage: { shotId: 'other' } }),
      // 抽帧产物（image + frame）不是成片候选
      makeAsset({ id: 'a4', kind: 'image', origin: 'frame', lineage: { shotId: shot.id } }),
    )
    expect(shotCandidates(p, shot.id).map(a => a.id)).toEqual(['a1', 'a2'])
  })

  it('attempt count equals the number of jobs for the shot', () => {
    const p = normalizeProject(createProject('attempts'))
    const shot = p.shots[0]
    p.jobs.push(
      makeJob({ id: 'j1', shotId: shot.id, parentJobId: undefined, attempts: 1 }),
      makeJob({ id: 'j2', shotId: shot.id, parentJobId: 'j1', attempts: 2 }),
      makeJob({ id: 'j3', shotId: 'other' }),
    )
    expect(shotAttemptCount(p, shot.id)).toBe(2)
  })
})

describe('verdictRank', () => {
  it('orders PASS best, unreviewed last', () => {
    expect(verdictRank(makeAsset({ id: 'x', review: { status: 'succeeded', verdict: { code: 'PASS' } } }))).toBe(0)
    expect(verdictRank(makeAsset({ id: 'x', review: { status: 'succeeded', verdict: { code: 'FAIL' } } }))).toBe(3)
    expect(verdictRank(makeAsset({ id: 'x' }))).toBe(4)
    expect(verdictRank(makeAsset({ id: 'x', review: { status: 'succeeded' } }))).toBe(1)
  })
})

describe('budgetUsage', () => {
  function seeded() {
    const p = normalizeProject(createProject('budget'))
    const shot = p.shots[0]
    p.jobs.push(makeJob({ id: 'j1', shotId: shot.id }), makeJob({ id: 'j2', shotId: shot.id }))
    p.assets.push(makeAsset({ id: 'a1', lineage: { shotId: shot.id } }))
    return { p, shot }
  }

  it('reports unset when no caps', () => {
    const { p, shot } = seeded()
    const usage = budgetUsage(p, shot)
    expect(usage.status).toBe('unset')
    expect(usage.attempts).toBe(2)
    expect(usage.candidates).toBe(1)
    expect(usage.costUsd).toBeNull()
    expect(usage.costKnown).toBe(false)
    expect(usage.costUnknown).toBe(true)
  })

  it('flags exceeded once attempts reach the cap', () => {
    const { p, shot } = seeded()
    shot.budget = { maxAttempts: 2 }
    const usage = budgetUsage(p, shot)
    expect(usage.overAttempts).toBe(true)
    expect(usage.status).toBe('exceeded')
  })

  it('warns one short of the cap', () => {
    const { p, shot } = seeded()
    shot.budget = { maxAttempts: 3 }
    const usage = budgetUsage(p, shot)
    expect(usage.status).toBe('warn')
  })

  it('never claims a cost overrun without ledger data', () => {
    const { p, shot } = seeded()
    shot.budget = { maxCostUsd: 1 }
    const usage = budgetUsage(p, shot)
    expect(usage.overCost).toBe(false)
    expect(usage.costUsd).toBeNull()
    expect(usage.costReason).toBe('usage_unreported')
    // 只有成本上限、没有可判定的用量 → 仍是 ok（诚实：不可判定不等于超限）
    expect(usage.status).toBe('ok')
  })

  it('uses real per-job costs and keeps unknown pricing distinct from zero', () => {
    const { p, shot } = seeded()
    p.jobs[0].cost = { usd: 0.4, basis: 'catalog', priceSource: 'catalog', seconds: 4 }
    p.jobs[1].cost = { usd: 0, basis: 'unknown', priceSource: 'unknown', note: 'no price' }
    shot.budget = { maxCostUsd: 1 }
    const unknown = budgetUsage(p, shot)
    expect(unknown.recordedCostUsd).toBeCloseTo(0.4)
    expect(unknown.costUsd).toBe(0.4)
    expect(unknown.costKnown).toBe(false)
    expect(unknown.costReason).toBe('unpriced')
    expect(unknown.overCost).toBe(false)

    p.jobs[1].cost = { usd: 0.6, basis: 'provider-quote', priceSource: 'provider-quote' }
    const known = budgetUsage(p, shot)
    expect(known.costKnown).toBe(true)
    expect(known.costUsd).toBeCloseTo(1)
    expect(known.overCost).toBe(true)
    expect(known.status).toBe('exceeded')
  })

  it('normalizeProject cleans invalid or empty budgets to undefined', () => {
    const p = normalizeProject(createProject('norm'))
    const raw = {
      ...p,
      shots: [{ ...p.shots[0], budget: { maxAttempts: 0, maxCandidates: -2, maxCostUsd: 'x' } }],
    }
    const clean = normalizeProject(raw)
    expect(clean.shots[0].budget).toBeUndefined()
  })
})

describe('promptVersionUsage', () => {
  it('rolls up jobs and candidate verdicts per prompt version', () => {
    const p = normalizeProject(createProject('pv'))
    const shot = p.shots[0]
    shot.promptVersions = [makeVersion({ id: 'pv1', version: 1 }), makeVersion({ id: 'pv2', version: 2 })]
    p.jobs.push(makeJob({ id: 'j1', shotId: shot.id, promptVersionId: 'pv1' }))
    p.assets.push(
      makeAsset({ id: 'a1', lineage: { promptVersionId: 'pv1' }, review: { status: 'succeeded', verdict: { code: 'PASS' } } }),
      makeAsset({ id: 'a2', lineage: { promptVersionId: 'pv1' }, review: { status: 'succeeded', verdict: { code: 'RETRY' } } }),
      makeAsset({ id: 'a3', lineage: { promptVersionId: 'pv2' } }),
    )
    const v1 = promptVersionUsage(p, 'pv1')
    expect(v1.jobs).toBe(1)
    expect(v1.candidates).toBe(2)
    expect(v1.verdicts.sort()).toEqual(['PASS', 'RETRY'])
    expect(promptVersionUsage(p, 'pv2').candidates).toBe(1)
  })
})

describe('deriveAssetCards', () => {
  it('counts references from real shot fields and derives the style card', () => {
    const p = normalizeProject(createProject('cards'))
    const s1 = p.shots[0]
    const s2 = { ...s1, id: 'sh2', characters: ['ch1'], props: ['pr1'], locationId: 'loc1' }
    const s3 = { ...s1, id: 'sh3', characters: ['ch1'], locationId: 'loc1' }
    p.shots = [s1, s2, s3]
    p.brief.style = 'warm film grain'
    p.continuity = {
      characters: [{ id: 'ch1', name: 'Ada', referenceAssetIds: ['ref_a'], identityAnchors: ['mole under left eye'] }],
      props: [{ id: 'pr1', name: 'Letter', referenceAssetIds: [] }],
      locations: [{ id: 'loc1', name: 'Ferry', referenceAssetIds: ['ref_l'] }],
    }
    const cards = deriveAssetCards(p)
    const character = cards.find(c => c.kind === 'character')!
    expect(character.referenceCount).toBe(2)
    expect(character.anchors).toEqual(['mole under left eye'])
    expect(cards.find(c => c.kind === 'location')!.referenceCount).toBe(2)
    expect(cards.find(c => c.kind === 'prop')!.referenceCount).toBe(1)
    const style = cards.find(c => c.kind === 'style')!
    expect(style.derived).toBe(true)
    expect(style.referenceCount).toBe(3)
  })

  it('keeps a style card with zero references when brief.style is empty', () => {
    const p = normalizeProject(createProject('cards-empty'))
    const cards = deriveAssetCards(p)
    const style = cards.find(c => c.kind === 'style')!
    expect(style.referenceCount).toBe(0)
    expect(style.name).toBe('')
  })
})

describe('stage snapshot type guard', () => {
  it('StageParams defaults carry the negative field used by rollback', () => {
    const stage: StageParams = defaultStage()
    expect(typeof stage.negative).toBe('string')
  })
})
