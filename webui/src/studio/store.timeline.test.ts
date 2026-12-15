// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'

const { api } = vi.hoisted(() => ({
  api: {
    saveProject: vi.fn(),
    getProject: vi.fn(),
    renderSequence: vi.fn(),
    getRender: vi.fn(),
    retryRender: vi.fn(),
    createProject: vi.fn(),
    importAsset: vi.fn(),
  },
}))

vi.mock('./api', () => ({
  studioApi: api,
  StudioApiError: class StudioApiError extends Error {
    status = 500
    currentRevision: number | null = null
    code = 'http'
  },
  isRetryableStudioError: () => false,
}))

import { useStudioStore } from './store'
import { createProject, normalizeProject, type Asset, type StudioProject } from './model'

function asset(id: string, kind: Asset['kind'] = 'video', durationSec = 10): Asset {
  return {
    id,
    kind,
    name: `${id}.mp4`,
    relPath: `st_timeline/assets/${id}.mp4`,
    bytes: 100,
    sha256: id,
    durationSec,
    createdAt: '2026-12-05T00:00:00Z',
    origin: 'upload',
    tags: [],
    text: '',
    lineage: {},
    status: 'ready',
  }
}

function fixture(): StudioProject {
  const raw = createProject('timeline')
  raw.id = 'st_timeline'
  raw.revision = 4
  raw.assets = [asset('as_a'), asset('as_b'), asset('as_audio', 'audio', 8)]
  raw.sequence.tracks[0].clips = [
    {
      id: 'c_a', assetId: 'as_a', track: 'video', sourceIn: 1, sourceOut: 5,
      timelineStart: 0, duration: 4, enabled: true, volume: 1, muted: false,
    },
    {
      id: 'c_b', assetId: 'as_b', track: 'video', sourceIn: 2, sourceOut: 6,
      timelineStart: 4, duration: 4, enabled: true, volume: 0.8, muted: false,
    },
  ]
  raw.sequence.tracks[1].clips = []
  return normalizeProject(raw)
}

function renderJob(status: string, overrides: Record<string, unknown> = {}) {
  return {
    id: 'rd_1', kind: 'sequence_render', status, progress: status === 'succeeded' ? 100 : 0,
    attempts: 1, edlHash: 'e', renderHash: 'r', expectedDurationSec: 8,
    durationToleranceSec: 0.05, durationToleranceReason: '24fps', shotIds: [],
    sourceAssetIds: [], clipIds: [], createdAt: '', updatedAt: '', ...overrides,
  }
}

describe('Studio sequence editing actions', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    vi.clearAllMocks()
    api.saveProject.mockImplementation(async (data: StudioProject, baseRevision: number) => ({
      ok: true,
      project: { ...JSON.parse(JSON.stringify(data)) as StudioProject, revision: baseRevision + 1 },
    }))
  })

  it('selects, reorders and packs clips; undo/redo restores exact EDL snapshots', () => {
    const store = useStudioStore()
    store.project = fixture()
    store.selectSequenceClip('c_b')
    expect(store.selectedAssetId).toBe('as_b')

    expect(store.reorderSequenceClip('c_b', 'c_a')).toBe(true)
    expect(store.project!.sequence.tracks[0].clips.map(clip => [clip.id, clip.timelineStart])).toEqual([
      ['c_b', 0], ['c_a', 4],
    ])
    expect(store.undoSequenceEdit()).toBe(true)
    expect(store.project!.sequence.tracks[0].clips.map(clip => [clip.id, clip.timelineStart])).toEqual([
      ['c_a', 0], ['c_b', 4],
    ])
    expect(store.redoSequenceEdit()).toBe(true)
    expect(store.project!.sequence.tracks[0].clips[0].id).toBe('c_b')
  })

  it('trims in/out and keeps duration equal to sourceOut-sourceIn; mute/volume/enabled/delete persist in EDL', () => {
    const store = useStudioStore()
    store.project = fixture()
    store.updateSequenceClip('c_a', { sourceIn: 1.5, sourceOut: 4 })
    expect(store.project!.sequence.tracks[0].clips[0]).toMatchObject({
      sourceIn: 1.5, sourceOut: 4, duration: 2.5,
    })
    store.updateSequenceClip('c_a', { muted: true, volume: 0.25, enabled: false })
    expect(store.project!.sequence.tracks[0].clips[0]).toMatchObject({
      muted: true, volume: 0.25, enabled: false,
    })
    store.deleteSequenceClip('c_a')
    expect(store.project!.sequence.tracks[0].clips.map(clip => [clip.id, clip.timelineStart])).toEqual([
      ['c_b', 0],
    ])
  })

  it('keeps conflict draft visible and exports it without issuing an overwrite or fake copy', () => {
    const store = useStudioStore()
    store.project = fixture()
    store.conflictDraft = fixture()
    store.conflictDraft.sequence.tracks[0].clips[0].muted = true
    store.saveState = 'conflict'
    store.conflictRevision = 9
    const click = vi.fn()
    const anchor = { href: '', download: '', click } as unknown as HTMLAnchorElement
    vi.spyOn(document, 'createElement').mockReturnValue(anchor)
    const createObjectURL = vi.spyOn(URL, 'createObjectURL').mockReturnValue('blob:draft')
    const revokeObjectURL = vi.spyOn(URL, 'revokeObjectURL').mockImplementation(() => undefined)

    const filename = store.exportConflictDraft()
    expect(filename).toContain('conflict.json')
    expect(click).toHaveBeenCalledTimes(1)
    expect(createObjectURL).toHaveBeenCalled()
    expect(revokeObjectURL).toHaveBeenCalledWith('blob:draft')
    expect(api.saveProject).not.toHaveBeenCalled()
    expect(store.conflictDraft?.sequence.tracks[0].clips[0].muted).toBe(true)
  })

  it('adds existing audio to audio track and rejects unknown-duration video instead of inventing 5s', () => {
    const store = useStudioStore()
    const project = fixture()
    project.assets.push({ ...asset('as_unknown'), durationSec: null })
    store.project = project
    expect(store.addAssetToSequence('as_unknown', 'video')).toBeNull()
    const id = store.addAssetToSequence('as_audio', 'audio')
    expect(id).not.toBeNull()
    expect(store.project!.sequence.tracks[1].clips[0]).toMatchObject({
      assetId: 'as_audio', track: 'audio', sourceIn: 0, sourceOut: 8, timelineStart: 0,
    })
  })
})

describe('Studio sequence render lifecycle', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    vi.useFakeTimers()
    vi.clearAllMocks()
    api.saveProject.mockImplementation(async (data: StudioProject, baseRevision: number) => ({
      ok: true,
      project: { ...JSON.parse(JSON.stringify(data)) as StudioProject, revision: baseRevision + 1 },
    }))
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  it('saves EDL before render, polls queued/running, and adds only a ready returned asset', async () => {
    const store = useStudioStore()
    const initial = fixture()
    api.getProject.mockResolvedValueOnce({ ok: true, project: initial })
    await store.openProject(initial.id)
    const rendered = { ...asset('as_render'), kind: 'video', durationSec: 8, bytes: 24265, sha256: 'deadbeef' }
    api.renderSequence.mockResolvedValue({
      ok: true, renderJob: renderJob('queued'), job: renderJob('queued'),
      asset: null, playbackUrl: null, edlHash: 'e', shotIds: [], sourceAssetIds: [],
    })
    api.getRender
      .mockResolvedValueOnce({
        ok: true, renderJob: renderJob('running'), job: renderJob('running'),
        asset: null, playbackUrl: null, edlHash: 'e', shotIds: [], sourceAssetIds: [],
      })
      .mockResolvedValueOnce({
        ok: true, renderJob: renderJob('succeeded', { assetId: 'as_render', durationSec: 8, bytes: 24265, sha256: 'deadbeef' }),
        job: renderJob('succeeded'), asset: rendered, playbackUrl: '/api/studio/media/st_timeline/as_render',
        edlHash: 'e', shotIds: [], sourceAssetIds: [], durationSec: 8,
      })

    const pending = store.renderSequence()
    await vi.advanceTimersByTimeAsync(0)
    expect(api.saveProject).toHaveBeenCalledTimes(1)
    expect(api.renderSequence).toHaveBeenCalledTimes(1)
    const payload = api.renderSequence.mock.calls[0][1]
    expect(payload.baseRevision).toBe(5)
    expect(payload.sequence.tracks[0].clips[0].sourceIn).toBe(1)
    await vi.advanceTimersByTimeAsync(0)
    expect(store.renderState).toBe('running')
    await vi.advanceTimersByTimeAsync(1500)
    const result = await pending
    expect(result?.id).toBe('as_render')
    expect(store.renderState).toBe('succeeded')
    expect(store.renderAssetId).toBe('as_render')
    expect(store.renderSha256).toBe('deadbeef')
    expect(store.project!.assets.some(item => item.id === 'as_render')).toBe(true)
    expect(store.renderError).toBe('')
  })

  it('surfaces failed job error and does not add an asset', async () => {
    const store = useStudioStore()
    store.project = fixture()
    api.renderSequence.mockResolvedValue({
      ok: true,
      renderJob: renderJob('failed', { errorCode: 'RENDER_FFMPEG_UNAVAILABLE', errorMessage: 'ffmpeg missing' }),
      job: renderJob('failed'), asset: null, playbackUrl: null, edlHash: 'e', shotIds: [], sourceAssetIds: [],
    })
    const result = await store.renderSequence()
    expect(result).toBeNull()
    expect(store.renderState).toBe('failed')
    expect(store.renderError).toContain('RENDER_FFMPEG_UNAVAILABLE')
    expect(store.project!.assets).toHaveLength(3)
  })

  it('does not claim success when job succeeded but returned asset is not ready', async () => {
    const store = useStudioStore()
    store.project = fixture()
    const unverified = { ...asset('as_bad'), status: 'unverified' as const }
    api.renderSequence.mockResolvedValue({
      ok: true, renderJob: renderJob('succeeded', { assetId: 'as_bad' }), job: renderJob('succeeded'),
      asset: unverified, playbackUrl: null, edlHash: 'e', shotIds: [], sourceAssetIds: [],
    })
    await store.renderSequence()
    expect(store.renderState).toBe('unknown')
    expect(store.renderAssetId).toBe('')
    expect(store.project!.assets.some(item => item.id === 'as_bad')).toBe(false)
  })
})
