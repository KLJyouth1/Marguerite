import { describe, expect, it } from 'vitest'
import {
  evidenceGaps,
  failureHasEscape,
  INTERPOLATION_LABEL,
  requiresActionEvidence,
  routeUpscaleChannel,
  sizeInflation,
  upscaleLabel,
  upscaleVerdict,
  validateGraph,
  type RunReportRow,
  type UpscaleAcceptance,
  type WorkflowEdge,
  type WorkflowNodeContract,
} from './mediaWorkflow'

function node(
  id: string,
  classType: string,
  inputs: Record<string, boolean> = {},
  outputs: string[] = [],
): WorkflowNodeContract {
  return {
    id,
    classType,
    inputs,
    outputs,
    failure: { maxRetries: 0, fallbackClassType: null, manualTakeover: true },
  }
}

const edge = (from: string, to: string): WorkflowEdge => ({ from, to })

const KNOWN = new Set(['screenplay.export', 'prompt.build', 'exec.render', 'ffmpeg.render'])

describe('requiresActionEvidence', () => {
  it('marks action semantics and their dotted entries', () => {
    expect(requiresActionEvidence('run')).toBe(true)
    expect(requiresActionEvidence('exec.render')).toBe(true)
    expect(requiresActionEvidence('download.model')).toBe(true)
    expect(requiresActionEvidence('screenplay.export')).toBe(false)
    expect(requiresActionEvidence('executive')).toBe(false)
  })
})

describe('validateGraph', () => {
  it('accepts a three-node chain and returns topological order', () => {
    const nodes = [
      node('a', 'screenplay.export', {}, ['script']),
      // 输入覆盖校验要求每条入边的源节点输出能覆盖目标节点的必选输入：
      // c 的 script 输入由 b 的输出承接。
      node('b', 'prompt.build', { script: true }, ['script']),
      node('c', 'exec.render', { script: true }),
    ]
    const result = validateGraph(nodes, [edge('a', 'b'), edge('b', 'c')], KNOWN)
    expect(result).toEqual({ ok: true, order: ['a', 'b', 'c'] })
  })

  it('rejects cycles with the stuck node', () => {
    const nodes = [node('a', 'exec.render', {}, ['x']), node('b', 'exec.render', { x: true }, ['y'])]
    const result = validateGraph(nodes, [edge('a', 'b'), edge('b', 'a')], KNOWN)
    expect(result.ok).toBe(false)
    if (!result.ok) expect(result.issues.some(issue => issue.kind === 'cycle')).toBe(true)
  })

  it('rejects edges whose output misses a required input', () => {
    const nodes = [node('a', 'screenplay.export', {}, ['beats']), node('b', 'prompt.build', { script: true })]
    const result = validateGraph(nodes, [edge('a', 'b')], KNOWN)
    expect(result.ok).toBe(false)
    if (!result.ok) {
      expect(result.issues).toContainEqual({
        kind: 'uncovered-input',
        from: 'a',
        to: 'b',
        field: 'script',
      })
    }
  })

  it('rejects unregistered executors and missing failure branches', () => {
    const bare: WorkflowNodeContract = {
      ...node('x', 'realesrgan.upscale'),
      failure: { maxRetries: 2, fallbackClassType: null, manualTakeover: false },
    }
    const result = validateGraph([bare], [], KNOWN)
    expect(result.ok).toBe(false)
    if (!result.ok) {
      expect(result.issues.map(issue => issue.kind)).toEqual([
        'unregistered-executor',
        'missing-failure-branch',
      ])
    }
    expect(failureHasEscape(bare.failure)).toBe(false)
  })
})

describe('evidenceGaps', () => {
  it('flags succeeded action rows without evidence token', () => {
    const rows: RunReportRow[] = [
      { nodeId: 'gen', classType: 'run.model', status: 'succeeded', artifactSha256: 'aa', elapsedMs: 10 },
      { nodeId: 'cut', classType: 'exec.render', status: 'succeeded', evidenceToken: 'ev-1', artifactSha256: 'bb', elapsedMs: 20 },
      { nodeId: 'txt', classType: 'screenplay.export', status: 'succeeded', artifactSha256: 'cc', elapsedMs: 5 },
    ]
    expect(evidenceGaps(rows).map(row => row.nodeId)).toEqual(['gen'])
  })
})

describe('upscale honesty', () => {
  const base: UpscaleAcceptance = {
    channel: 'lanczos',
    scale: 2,
    srcWidth: 1280,
    srcHeight: 720,
    actualWidth: 2560,
    actualHeight: 1440,
    srcFps: 30,
    actualFps: 30,
    srcDurationSec: 10,
    actualDurationSec: 10,
    laplacianSrc: 100,
    laplacianDst: 120,
    ssim: null,
    srcHasAudio: true,
    audioKept: true,
    srcSizeBytes: 1000,
    actualSizeBytes: 2500,
    interpolationLabeled: true,
  }

  it('routes to lanczos without GPU', () => {
    expect(routeUpscaleChannel(false, true, true)).toBe('lanczos')
    expect(routeUpscaleChannel(true, true, false)).toBe('realesrgan')
    expect(routeUpscaleChannel(true, false, true)).toBe('comfy-upscale')
    expect(upscaleLabel('lanczos')).toBe(INTERPOLATION_LABEL)
  })

  it('accepts a fully labeled interpolation pass', () => {
    expect(upscaleVerdict(base)).toEqual([])
    expect(sizeInflation(base)).toBeCloseTo(2.5)
  })

  it('flags unlabeled interpolation, resolution, drift, sharpness and audio defects', () => {
    expect(upscaleVerdict({ ...base, interpolationLabeled: false })).toContainEqual(
      expect.objectContaining({ kind: 'label' }),
    )
    expect(upscaleVerdict({ ...base, actualWidth: 1920 })).toContainEqual(
      expect.objectContaining({ kind: 'resolution' }),
    )
    expect(upscaleVerdict({ ...base, actualDurationSec: 10.2 })).toContainEqual(
      expect.objectContaining({ kind: 'frames' }),
    )
    expect(upscaleVerdict({ ...base, laplacianDst: 90 })).toContainEqual(
      expect.objectContaining({ kind: 'sharpness' }),
    )
    expect(upscaleVerdict({ ...base, audioKept: false })).toContainEqual(
      expect.objectContaining({ kind: 'audio' }),
    )
  })
})
