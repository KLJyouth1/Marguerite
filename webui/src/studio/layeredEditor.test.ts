import { describe, expect, it } from 'vitest'
import {
  backgroundUnchanged,
  DISCLOSURES,
  evidenceLine,
  metricsPassGate,
  MISSING_TEXT_BOX_HINT,
  validateLayeredSpec,
  type LayeredSpec,
} from './layeredEditor'

function spec(): LayeredSpec {
  return {
    sourceImage: 'poster.png',
    texts: [{ id: 'title', content: '第 1 集', color: 'auto', boxPx: { x0: 100, y0: 200, x1: 500, y1: 300 } }],
    subjects: [{ id: 'hero', boxPx: { x0: 0, y0: 0, x1: 200, y1: 400 } }],
    occluders: [{ x0: 10, y0: 10, x1: 50, y1: 50 }],
    inpaintRadiusPx: 3,
  }
}

describe('validateLayeredSpec', () => {
  it('accepts a fully annotated spec', () => {
    expect(validateLayeredSpec(spec())).toEqual([])
  })

  it('rejects a spec without text boxes (AC-10)', () => {
    const noTexts = spec()
    noTexts.texts = []
    expect(validateLayeredSpec(noTexts)).toEqual([{ kind: 'missing-text-box', target: 'texts' }])
    expect(MISSING_TEXT_BOX_HINT).toContain('手工标注')
  })

  it('rejects bad boxes and duplicate text ids', () => {
    const badBox = spec()
    badBox.texts[0].boxPx = { x0: 500, y0: 200, x1: 500, y1: 300 }
    expect(validateLayeredSpec(badBox)).toContainEqual({ kind: 'bad-box', target: 'title' })

    const dup = spec()
    dup.texts.push({ ...dup.texts[0] })
    expect(validateLayeredSpec(dup)).toContainEqual({ kind: 'duplicate-text-id', target: 'title' })

    const badOccluder = spec()
    badOccluder.occluders = [{ x0: 50, y0: 10, x1: 50, y1: 50 }]
    expect(validateLayeredSpec(badOccluder)).toContainEqual({
      kind: 'bad-box',
      target: 'occluder:0',
    })
  })
})

describe('quality gate and evidence line', () => {
  const metrics = { residualScore: 0, bgFitRmse: 0.288, occluderBgDiff: 0 }

  it('passes at the selftest baseline and fails on residual', () => {
    expect(metricsPassGate(metrics)).toBe(true)
    expect(metricsPassGate({ ...metrics, residualScore: 0.01 })).toBe(false)
    expect(metricsPassGate({ ...metrics, occluderBgDiff: 0.1 })).toBe(false)
  })

  it('renders the evidence line with background sha', () => {
    const line = evidenceLine(metrics, 'ab12cd34')
    expect(line).toContain('residual=0.0000')
    expect(line).toContain('bg_sha=ab12cd34')
  })
})

describe('background byte-level gate (AC-04)', () => {
  it('holds only for identical hashes', () => {
    expect(backgroundUnchanged('sha-a', 'sha-a')).toBe(true)
    expect(backgroundUnchanged('sha-a', 'sha-b')).toBe(false)
  })
})

describe('honest disclosures', () => {
  it('carries the three mandatory lines', () => {
    expect(DISCLOSURES).toHaveLength(3)
    expect(DISCLOSURES.some(line => line.includes('拟合非识别'))).toBe(true)
    expect(DISCLOSURES.some(line => line.includes('非 PS 原生文字层'))).toBe(true)
    expect(DISCLOSURES.some(line => line.includes('涂抹感'))).toBe(true)
  })
})
