import { describe, expect, it } from 'vitest'
import {
  assertValidSequence,
  legacySequence,
  normalizeSequence,
  orderedSequenceClips,
  sequenceToAssemblyItems,
  sequenceClips,
  validateSequence,
  type SequenceAssetLike,
  type SequenceShotLike,
  type StudioSequence,
} from './edl'
import { createProject, normalizeProject } from './model'

const shots: SequenceShotLike[] = [
  { id: 'sh_1', durationSec: 4, selectedClipAssetId: 'as_a' },
  { id: 'sh_2', durationSec: 3, selectedClipAssetId: 'as_b' },
]

const assets: SequenceAssetLike[] = [
  {
    id: 'as_a', kind: 'video', relPath: 'st_aa/assets/a.mp4', durationSec: 10,
    createdAt: '2026-12-01T00:00:00Z', lineage: { shotId: 'sh_1' },
  },
  {
    id: 'as_b', kind: 'video', relPath: 'st_aa/assets/b.mp4', durationSec: 8,
    createdAt: '2026-12-02T00:00:00Z', lineage: { shotId: 'sh_2' },
  },
  {
    id: 'as_audio', kind: 'audio', relPath: 'st_aa/assets/a.wav', durationSec: 20,
    createdAt: '2026-12-02T00:00:00Z', lineage: {},
  },
]

function videoClip(overrides: Record<string, unknown> = {}) {
  return {
    id: 'clip_1',
    assetId: 'as_a',
    shotId: 'sh_1',
    track: 'video',
    sourceIn: 1,
    sourceOut: 4,
    timelineStart: 0,
    duration: 3,
    enabled: true,
    volume: 0.8,
    muted: false,
    ...overrides,
  }
}

function projectWithClip(overrides: Record<string, unknown> = {}): {
  schemaVersion: number
  id: string
  shots: SequenceShotLike[]
  assets: SequenceAssetLike[]
  sequence: StudioSequence
} {
  return {
    schemaVersion: 2,
    id: 'st_aa',
    shots,
    assets,
    sequence: {
      id: 'seq_main',
      version: 1,
      fps: 24,
      timeUnit: 'seconds',
      tracks: [
        { id: 'video', kind: 'video', index: 0, clips: [videoClip(overrides)] },
        { id: 'audio', kind: 'audio', index: 1, clips: [] },
      ],
    },
  }
}

describe('EDL legacy migration', () => {
  it('v1 缺 sequence 时按镜头顺序和 selectedClipAssetId 生成首尾相接 clips，且不改选片/lineage', () => {
    const legacyAssets = JSON.parse(JSON.stringify(assets))
    const legacyShots = JSON.parse(JSON.stringify(shots))
    const sequence = legacySequence(legacyAssets, legacyShots)
    const clips = sequenceClips(sequence)

    expect(clips.map(clip => [clip.assetId, clip.shotId])).toEqual([
      ['as_a', 'sh_1'],
      ['as_b', 'sh_2'],
    ])
    expect(clips.map(clip => [clip.timelineStart, clip.duration, clip.sourceIn, clip.sourceOut])).toEqual([
      [0, 10, 0, 10],
      [10, 8, 0, 8],
    ])
    expect(clips.every(clip => clip.enabled && !clip.muted && clip.volume === 1)).toBe(true)
    expect(legacyShots[0].selectedClipAssetId).toBe('as_a')
    expect(legacyAssets[0].lineage).toEqual({ shotId: 'sh_1' })
  })

  it('显式 selectedClipAssetId 即使缺少 lineage.shotId 也优先于候选过滤', () => {
    const unlinked = [{ ...assets[0], lineage: {} }]
    const sequence = legacySequence(unlinked, [shots[0]])
    expect(sequenceClips(sequence).map(clip => clip.assetId)).toEqual(['as_a'])
  })

  it('selected clip 缺失时沿用旧 UI 的本镜最近视频候选；没有候选的镜头不凭空造 clip', () => {
    const sequence = legacySequence(assets, [
      { id: 'sh_1', selectedClipAssetId: 'as_ghost' },
      { id: 'sh_empty' },
    ])
    expect(sequenceClips(sequence).map(clip => [clip.shotId, clip.assetId])).toEqual([
      ['sh_1', 'as_a'],
    ])
  })

  it('normalizeProject 保留 selectedClipAssetId、候选资产和 lineage，并可重复 normalize 幂等', () => {
    const raw = {
      ...createProject('legacy'),
      schemaVersion: 1,
      revision: 9,
      shots: [{ ...shots[0], promptVersions: [] }],
      assets,
      sequence: undefined,
    }
    const once = normalizeProject(raw)
    const twice = normalizeProject(JSON.parse(JSON.stringify(once)))

    expect(once.schemaVersion).toBe(2)
    expect(once.revision).toBe(9)
    expect(once.shots[0].selectedClipAssetId).toBe('as_a')
    expect(once.assets.map(asset => asset.id)).toEqual(['as_a', 'as_b', 'as_audio'])
    expect(once.assets[0].lineage).toEqual({ shotId: 'sh_1' })
    expect(twice.sequence).toEqual(once.sequence)
    expect(twice.shots[0].selectedClipAssetId).toBe('as_a')
  })
})

describe('EDL normalization and persistence shape', () => {
  it('缺省 sourceIn/timelineStart/enabled/volume/muted 使用显式默认值，不复制资产元数据', () => {
    const sequence = normalizeSequence({
      tracks: [{ id: 'video', kind: 'video', clips: [{ id: 'c1', assetId: 'as_a', sourceOut: 3 }] }],
    }, assets, shots)
    const clip = sequence.tracks[0].clips[0]
    expect(clip).toMatchObject({
      sourceIn: 0,
      sourceOut: 3,
      timelineStart: 0,
      duration: 3,
      enabled: true,
      volume: 1,
      muted: false,
      track: 'video',
    })
    expect('sha256' in clip).toBe(false)
    expect('relPath' in clip).toBe(false)
    expect('lineage' in clip).toBe(false)
  })

  it('支持旧扁平 clips 与帧单位输入；帧按 fps 换算成秒', () => {
    const flat = normalizeSequence({
      fps: 24,
      timeUnit: 'frames',
      clips: [{
        id: 'c1', assetId: 'as_a', track: 'video', shotId: 'sh_1',
        sourceIn: 24, sourceOut: 96, timelineStart: 0, duration: 72,
      }],
    }, assets, shots)
    expect(flat.timeUnit).toBe('seconds')
    expect(sequenceClips(flat)[0]).toMatchObject({
      sourceIn: 1, sourceOut: 4, timelineStart: 0, duration: 3,
    })

    const nested = normalizeSequence({
      tracks: [{ id: 'v1', kind: 'video', clips: [{
        id: 'c2', assetId: 'as_a', sourceIn: 0, sourceOut: 2,
        timelineStart: 1, duration: 2,
      }] }],
    }, assets, shots)
    expect(nested.tracks[0].clips[0].track).toBe('v1')
  })

  it('保存→读取的顺序、裁剪、静音、启用和音量逐项保持；禁用片段不参与重叠判定', () => {
    const project = projectWithClip()
    project.sequence.tracks[0].clips = [
      videoClip({ id: 'c2', sourceIn: 2, sourceOut: 5, timelineStart: 3, muted: true, enabled: false, volume: 0.2 }),
      videoClip({ id: 'c1', sourceIn: 1, sourceOut: 3, timelineStart: 0, duration: 2, muted: false, enabled: true, volume: 0.7 }),
    ]
    const normalized = normalizeProject(project)
    const serialized = JSON.parse(JSON.stringify(normalized))
    const reread = normalizeProject(serialized)
    expect(orderedSequenceClips(reread.sequence).map(clip => ({
      id: clip.id,
      sourceIn: clip.sourceIn,
      sourceOut: clip.sourceOut,
      timelineStart: clip.timelineStart,
      duration: clip.duration,
      muted: clip.muted,
      enabled: clip.enabled,
      volume: clip.volume,
    }))).toEqual([
      { id: 'c1', sourceIn: 1, sourceOut: 3, timelineStart: 0, duration: 2, muted: false, enabled: true, volume: 0.7 },
      { id: 'c2', sourceIn: 2, sourceOut: 5, timelineStart: 3, duration: 3, muted: true, enabled: false, volume: 0.2 },

    ])
    expect(validateSequence(reread)).toEqual([])
    expect(sequenceToAssemblyItems(reread.sequence)).toEqual([
      { shotId: 'sh_1', assetId: 'as_a' },
    ])
  })
})

describe('EDL validation', () => {
  it('未知 asset、重复 clip id、未知 shot 和非法轨道有明确 code/path', () => {
    const project = projectWithClip()
    project.sequence.tracks[0].clips = [
      videoClip({ id: 'same', assetId: 'as_ghost', shotId: 'sh_ghost', track: 'v99' }),
      videoClip({ id: 'same', track: 'v99', timelineStart: 20 }),
    ]
    const issues = validateSequence(project)
    const codes = issues.map(issue => issue.code)
    expect(codes).toEqual(expect.arrayContaining([
      'ASSET_UNKNOWN', 'SHOT_UNKNOWN', 'TRACK_INVALID', 'CLIP_ID_DUPLICATE',
    ]))
    expect(issues.some(issue => issue.path.includes('clips[0]') && issue.message.includes('as_ghost'))).toBe(true)
    expect(validateSequence({ ...project, shots: [] }).map(issue => issue.code)).toContain('SHOT_UNKNOWN')
  })

  it.each([
    ['negative duration', { duration: -1, sourceOut: 3 }, 'DURATION_NEGATIVE'],
    ['zero duration', { duration: 0, sourceOut: 1, sourceIn: 1 }, 'DURATION_ZERO'],
    ['sourceOut <= sourceIn', { sourceIn: 4, sourceOut: 4 }, 'SOURCE_RANGE_INVALID'],
    ['sourceOut beyond media', { sourceIn: 9, sourceOut: 11, duration: 2 }, 'SOURCE_OUT_OF_BOUNDS'],
    ['sourceIn negative', { sourceIn: -1, sourceOut: 2 }, 'SOURCE_IN_INVALID'],
    ['timelineStart negative', { timelineStart: -1 }, 'TIMELINE_START_INVALID'],
    ['duration/source mismatch', { duration: 2 }, 'DURATION_MISMATCH'],
    ['volume out of range', { volume: 1.5 }, 'VOLUME_INVALID'],
    ['unsupported transition', { transition: { type: 'spin' } }, 'TRANSITION_INVALID'],
  ])('拒绝%s', (_name, patch, code) => {
    const issues = validateSequence(projectWithClip(patch))
    expect(issues.map(issue => issue.code)).toContain(code)
  })

  it('同轨启用片段重叠报错，跨视频/音频轨不互判；禁用片段不阻塞', () => {
    const overlap = projectWithClip()
    overlap.sequence.tracks[0].clips = [
      videoClip({ id: 'c1', timelineStart: 0 }),
      videoClip({ id: 'c2', timelineStart: 2, sourceIn: 0, sourceOut: 1, duration: 1 }),
    ]
    expect(validateSequence(overlap).map(issue => issue.code)).toContain('CLIP_OVERLAP')

    const crossTrack = projectWithClip()
    crossTrack.sequence.tracks[1].clips = [{
      id: 'a1', assetId: 'as_audio', track: 'audio', sourceIn: 0, sourceOut: 3,
      timelineStart: 0, duration: 3, enabled: true, volume: 1, muted: false,
    }]
    expect(validateSequence(crossTrack)).toEqual([])
  })

  it('长片段后接多个短片段时仍能检出全部后续重叠', () => {
    const project = projectWithClip()
    project.sequence.tracks[0].clips = [
      videoClip({ id: 'long', sourceIn: 0, sourceOut: 10, duration: 10, timelineStart: 0 }),
      videoClip({ id: 'short1', sourceIn: 0, sourceOut: 1, duration: 1, timelineStart: 10 }),
      videoClip({ id: 'short2', sourceIn: 0, sourceOut: 1, duration: 1, timelineStart: 10.5 }),
    ]
    // short1 与 long 首尾相接不重叠；short2 与 short1 重叠。
    // 再加一个落在 long 区间内的片段，确保比较对象始终是最晚结束的 long。
    project.sequence.tracks[0].clips.splice(1, 0,
      videoClip({ id: 'inside', sourceIn: 0, sourceOut: 1, duration: 1, timelineStart: 9 }))
    const overlaps = validateSequence(project).filter(issue => issue.code === 'CLIP_OVERLAP')
    expect(overlaps.length).toBeGreaterThanOrEqual(2)
    expect(overlaps.some(issue => issue.message.includes('inside') && issue.message.includes('long'))).toBe(true)
    expect(overlaps.some(issue => issue.message.includes('short2'))).toBe(true)
  })

  it('没有 sequence 字段的 v1 项目对象也按旧选片迁移并通过校验', () => {
    const project: Omit<ReturnType<typeof projectWithClip>, 'sequence'> & { sequence?: unknown } = {
      ...projectWithClip(),
    }
    delete project.sequence
    expect(validateSequence(project)).toEqual([])
    const migrated = assertValidSequence(project)
    expect(sequenceClips(migrated).map(clip => clip.assetId)).toEqual(['as_a', 'as_b'])
  })

  it('视频轨拒绝音频、音频轨拒绝视频；缺失 relPath 报媒体缺失', () => {
    const wrong = projectWithClip()
    wrong.sequence.tracks[0].clips = [videoClip({ assetId: 'as_audio' })]
    expect(validateSequence(wrong).map(issue => issue.code)).toContain('TRACK_ASSET_KIND')

    const assetsWithoutPath = assets.map(asset => ({ ...asset }))
    assetsWithoutPath[0].relPath = ''
    expect(validateSequence({ ...projectWithClip(), assets: assetsWithoutPath }).map(issue => issue.code))
      .toContain('MEDIA_MISSING')
  })

  it.each([
    [{ fps: 0, tracks: [] }, 'FPS_INVALID'],
    [{ fps: '24', tracks: [] }, 'FPS_INVALID'],
    [{ timeUnit: 'milliseconds', tracks: [] }, 'NORMALIZATION_INVALID'],
    [{ tracks: [{ id: 'v1', kind: 'subtitle', clips: [] }] }, 'TRACK_KIND_INVALID'],
  ])('非法 sequence 元数据不被默认值洗白：%j', (raw, code) => {
    const issues = validateSequence(raw, assets, shots)
    expect(issues.map(issue => issue.code)).toContain(code)
  })

  it('空壳 EDL 按 v1 选片派生；显式空 tracks 则保持清空', () => {
    expect(sequenceClips(normalizeSequence({}, assets, shots)).map(clip => clip.assetId))
      .toEqual(['as_a', 'as_b'])
    expect(validateSequence({}, assets, shots)).toEqual([])
  })

  it('显式空 tracks 表示用户清空时间线，不重新迁移旧 selectedClipAssetId', () => {
    const project = projectWithClip()
    project.sequence.tracks[0].clips = []
    const issues = validateSequence(project)
    expect(issues).toEqual([])
    expect(sequenceClips(normalizeSequence(project.sequence, project.assets, project.shots))).toEqual([])
  })

  it('assertValidSequence 抛出字段级 issue，非法 sequence 不会被默认值洗白', () => {
    expect(() => assertValidSequence(projectWithClip({ assetId: 'as_ghost' })))
      .toThrow(/ASSET_UNKNOWN|未知 asset/)
    const invalid = normalizeSequence({ tracks: 'bad' }, assets, shots)
    expect(invalid.normalizationErrors?.join()).toContain('tracks 必须是数组')
    expect(validateSequence(invalid).map(issue => issue.code)).toContain('NORMALIZATION_INVALID')
  })
})
