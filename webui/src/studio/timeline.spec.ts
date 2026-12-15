import { describe, expect, it } from 'vitest'
import { createSequence, type SequenceClip, type SequenceTrack } from './edl'
import {
  clipAtTime,
  clipEnd,
  formatTimecode,
  moveClipBefore,
  orderedTrackClips,
  packTrackClips,
  sequenceDuration,
  sequenceTimeFromSource,
  sourceTimeAtSequence,
} from './timeline'

function clip(id: string, start: number, duration: number, sourceIn = 0): SequenceClip {
  return {
    id,
    assetId: `as_${id}`,
    track: 'video',
    sourceIn,
    sourceOut: sourceIn + duration,
    timelineStart: start,
    duration,
    enabled: true,
    volume: 1,
    muted: false,
  }
}

describe('sequence timeline mapping', () => {
  it('uses max timeline end across tracks and finds only enabled clips under the playhead', () => {
    const sequence = createSequence()
    sequence.tracks[0].clips = [clip('v1', 0, 2), clip('v2', 2, 3)]
    sequence.tracks[1].clips = [{ ...clip('a1', 1, 4), track: 'audio' }]
    expect(sequenceDuration(sequence)).toBe(5)
    expect(clipAtTime(sequence, 2.1)?.id).toBe('v2')
    expect(clipAtTime(sequence, 1.5, 'audio')?.id).toBe('a1')
    sequence.tracks[0].clips[1].enabled = false
    expect(clipAtTime(sequence, 2.1)).toBeNull()
  })

  it('maps sequence time to source currentTime using sourceIn and timelineStart', () => {
    const item = clip('v1', 4, 3, 1.5)
    expect(sourceTimeAtSequence(item, 5)).toBe(2.5)
    expect(sequenceTimeFromSource(item, 2.5)).toBe(5)
    expect(clipEnd(item)).toBe(7)
  })

  it('packs reordered clips from zero without changing their source ranges', () => {
    const clips = [clip('a', 0, 2, 1), clip('b', 8, 3, 2)]
    const reordered = moveClipBefore(clips, 'b', 'a')
    expect(reordered.map(item => item.id)).toEqual(['b', 'a'])
    expect(packTrackClips(reordered)).toMatchObject([
      { id: 'b', timelineStart: 0, sourceIn: 2, sourceOut: 5, duration: 3 },
      { id: 'a', timelineStart: 3, sourceIn: 1, sourceOut: 3, duration: 2 },
    ])
  })

  it('orders malformed/missing starts deterministically instead of producing NaN positions', () => {
    const track = {
      id: 'video', kind: 'video', index: 0,
      clips: [clip('a', 4, 1), { ...clip('b', 0, 1), timelineStart: Number.NaN }],
    } as unknown as SequenceTrack
    expect(orderedTrackClips(track).map(item => item.id)).toEqual(['b', 'a'])
  })

  it('formats timecode from sequence fps and real seconds', () => {
    expect(formatTimecode(0, 24)).toBe('00:00:00:00')
    expect(formatTimecode(1.5, 24)).toBe('00:00:01:12')
    expect(formatTimecode(61.25, 24)).toBe('00:01:01:06')
  })
})
