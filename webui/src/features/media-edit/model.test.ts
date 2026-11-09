import { describe, expect, it } from 'vitest'
import {
  buildTimeline,
  findArtifactByPath,
  formatBytes,
  formatDuration,
  formatMs,
  formatPercent,
  formatSeconds,
  segmentReferenceText,
  shortSha,
  versionActionKey,
  type MediaEditPlan,
} from './model'

function plan(segments: Array<{ id: string, durationS: number }>): MediaEditPlan {
  return {
    planId: 'plan-1',
    intent: '剪成 60 秒精华',
    targetDurationS: 60,
    actualDurationS: 60,
    canvas: { width: 640, height: 360 },
    fps: 24,
    crf: 23,
    segments: segments.map((item, index) => ({
      id: item.id,
      order: index + 1,
      materialIndex: index % 3,
      source: `clip-${index}.mp4`,
      sourceInS: 0,
      sourceOutS: item.durationS,
      durationS: item.durationS,
      speed: 1,
      volume: 1,
      timelineStartS: 0,
      timelineEndS: item.durationS,
      rationale: '',
    })),
    subtitles: { mode: 'none', path: null, volume: null, looped: null, note: '' },
    music: { mode: 'none', path: null, volume: null, looped: null, note: '' },
    originalAudio: 'keep',
    degradations: [],
    notes: [],
    createdAt: '',
  }
}

describe('media edit model', () => {
  it('builds a proportional timeline from real durations', () => {
    const cells = buildTimeline(plan([
      { id: 'seg-01', durationS: 10 },
      { id: 'seg-02', durationS: 20 },
      { id: 'seg-03', durationS: 30 },
    ]))
    expect(cells).toHaveLength(3)
    expect(cells.reduce((sum, cell) => sum + cell.widthPct, 0)).toBeCloseTo(100, 5)
    expect(cells[0].widthPct).toBeCloseTo(16.6667, 3)
  })

  it('formats real durations without inventing values', () => {
    expect(formatSeconds(61.25)).toBe('1:01.250')
    expect(formatDuration(59.5)).toBe('59.5s')
    expect(formatDuration(61)).toBe('1m01s')
    expect(formatPercent(0.625)).toBe('62.5%')
    expect(shortSha('abcdef0123456789')).toBe('abcdef0123')
  })

  it('does not format missing measurements as zero', () => {
    for (const value of [null, undefined]) {
      expect(formatSeconds(value)).toBe('—')
      expect(formatDuration(value)).toBe('—')
      expect(formatBytes(value)).toBe('—')
      expect(formatMs(value)).toBe('—')
      expect(formatPercent(value)).toBe('—')
    }
    expect(formatSeconds(0)).toBe('0:00')
    expect(formatBytes(0)).toBe('0 B')
    expect(formatPercent(0)).toBe('0.0%')
  })

  it('finds the artifact by normalized path', () => {
    const artifacts = [
      { path: 'D:\\demo\\cut-v1.mp4', name: 'cut-v1' },
      { path: 'D:\\demo\\cut-v2.mp4', name: 'cut-v2' },
    ]
    expect(findArtifactByPath(artifacts, 'd:/demo/CUT-V1.MP4')?.name).toBe('cut-v1')
    expect(findArtifactByPath(artifacts, 'd:/demo/missing.mp4')).toBeNull()
  })

  it('references a segment with its real id and time range', () => {
    const segment = plan([{ id: 'seg-02', durationS: 8 }]).segments[0]
    const text = segmentReferenceText(segment, 2)
    expect(text).toContain('第 2 段')
    expect(text).toContain('seg-02')
    expect(text).toContain('0:00')
  })

  it('maps version actions to locale keys', () => {
    expect(versionActionKey('initial')).toBe('chat.mediaEdit.actionInitial')
    expect(versionActionKey('revise')).toBe('chat.mediaEdit.actionRevise')
    expect(versionActionKey('rollback')).toBe('chat.mediaEdit.actionRollback')
    expect(versionActionKey('unknown')).toBe('chat.mediaEdit.actionUnknown')
  })
})
