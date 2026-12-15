// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'

const { api, MockStudioApiError } = vi.hoisted(() => {
  class StudioApiError extends Error {
    status = 500
    currentRevision: number | null = null
  }
  return {
    api: { saveProject: vi.fn(), getProject: vi.fn() },
    MockStudioApiError: StudioApiError,
  }
})

vi.mock('./api', () => ({
  studioApi: api,
  StudioApiError: MockStudioApiError,
  isRetryableStudioError: () => false,
}))

import { useStudioStore } from './store'
import { createProject, normalizeProject, type StudioProject } from './model'

function projectWithoutAssets(): StudioProject {
  const raw = createProject('edl-store')
  raw.id = 'st_edlstore'
  raw.revision = 3
  raw.assets = []
  return normalizeProject(raw)
}

function projectWithAsset(): StudioProject {
  const raw = createProject('edl-store')
  raw.id = 'st_edlstore'
  raw.revision = 3
  delete (raw as Partial<StudioProject>).sequence // 模拟 v1：没有 sequence 字段
  raw.assets = [{
    id: 'as_a',
    kind: 'video',
    name: 'a.mp4',
    relPath: `${raw.id}/assets/a.mp4`,
    bytes: 1,
    sha256: 'x',
    durationSec: 10,
    createdAt: '2026-12-01T00:00:00Z',
    origin: 'generation',
    tags: [],
    text: '',
    lineage: { shotId: raw.shots[0].id },
  }]
  raw.shots[0].selectedClipAssetId = 'as_a'
  return normalizeProject(raw)
}

describe('studio store EDL persistence', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    vi.useFakeTimers()
    api.saveProject.mockReset()
    api.getProject.mockReset()
    api.saveProject.mockImplementation(async (data: StudioProject, baseRevision: number) => ({
      ok: true,
      project: { ...JSON.parse(JSON.stringify(data)), revision: baseRevision + 1 },
    }))
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  it('保存发送 canonical sequence 与 baseRevision，响应 normalize 后保留裁剪/静音/启用状态', async () => {
    const store = useStudioStore()
    const initial = projectWithAsset()
    api.getProject.mockResolvedValueOnce({ ok: true, project: initial })
    await store.openProject(initial.id)
    const clip = store.project!.sequence.tracks[0].clips[0]
    expect(clip).toBeDefined()

    store.previewSequenceMutation(sequence => {
      const target = sequence.tracks[0].clips[0]
      target.sourceIn = 1
      target.sourceOut = 4
      target.duration = 3
      target.muted = true
      target.enabled = false
      target.volume = 0.4
      target.timelineStart = 0
    })
    // 高频 preview 不安排保存。
    await vi.advanceTimersByTimeAsync(2000)
    expect(api.saveProject).not.toHaveBeenCalled()

    store.endSequenceGesture()
    await vi.advanceTimersByTimeAsync(600)
    expect(store.saveError).toBe('')
    expect(store.saveState).toBe('saved')
    expect(api.saveProject).toHaveBeenCalledTimes(1)
    const [payload, baseRevision] = api.saveProject.mock.calls[0]
    expect(baseRevision).toBe(3)
    expect(payload.schemaVersion).toBe(2)
    expect(payload.baseRevision).toBeUndefined()
    expect(payload.sequence.tracks[0].clips[0]).toMatchObject({
      sourceIn: 1,
      sourceOut: 4,
      duration: 3,
      muted: true,
      enabled: false,
      volume: 0.4,
    })
    expect(store.project!.sequence.tracks[0].clips[0]).toMatchObject({ muted: true, enabled: false })
    expect(store.project!.revision).toBe(4)
    expect(store.saveState).toBe('saved')
  })

  it('未知 asset 在本地保存前报错且不发 PUT', async () => {
    const store = useStudioStore()
    store.project = projectWithoutAssets()
    store.project.sequence.tracks[0].clips = [{
      id: 'c1', assetId: 'as_ghost', shotId: store.project.shots[0].id, track: 'video',
      sourceIn: 0, sourceOut: 2, timelineStart: 0, duration: 2,
      enabled: true, volume: 1, muted: false,
    }]
    const saved = await store.saveSequence()
    expect(saved).toBe(false)
    expect(api.saveProject).not.toHaveBeenCalled()
    expect(store.saveState).toBe('error')
    expect(store.saveError).toContain('ASSET_UNKNOWN')
  })

  it('409 后读取服务端版本失败仍保留冲突草稿并显示读取错误', async () => {
    const store = useStudioStore()
    const initial = projectWithAsset()
    const conflict = new MockStudioApiError('REVISION_CONFLICT')
    conflict.status = 409
    conflict.currentRevision = 8
    api.saveProject.mockRejectedValueOnce(conflict)
    api.getProject
      .mockResolvedValueOnce({ ok: true, project: initial })
      .mockRejectedValueOnce(new Error('GET failed'))
    await store.openProject(initial.id)
    store.endSequenceGesture()
    await vi.advanceTimersByTimeAsync(600)

    expect(store.saveState).toBe('conflict')
    expect(store.conflictRevision).toBe(8)
    expect(store.conflictDraft).not.toBeNull()
    expect(store.saveError).toContain('GET failed')
  })

  it('409 保留冲突草稿和 currentRevision，拉取服务端版本后不覆盖它；再次编辑不会自动重发', async () => {
    const store = useStudioStore()
    const initial = projectWithAsset()
    const server = structuredClone(initial)
    server.revision = 8
    server.title = 'server newer'
    server.sequence.tracks[0].clips[0].muted = false
    const conflict = new MockStudioApiError('REVISION_CONFLICT')
    conflict.status = 409
    conflict.currentRevision = 8
    api.saveProject.mockRejectedValueOnce(conflict)
    api.getProject
      .mockResolvedValueOnce({ ok: true, project: initial })
      .mockResolvedValueOnce({ ok: true, project: server })
    await store.openProject(initial.id)

    store.previewSequenceMutation(sequence => {
      sequence.tracks[0].clips[0].muted = true
    })
    store.endSequenceGesture()
    await vi.advanceTimersByTimeAsync(600)

    expect(api.saveProject).toHaveBeenCalledTimes(1)
    expect(store.saveState).toBe('conflict')
    expect(store.conflictRevision).toBe(8)
    expect(store.conflictDraft?.sequence.tracks[0].clips[0].muted).toBe(true)
    expect(store.project!.title).toBe('server newer')
    expect(store.project!.sequence.tracks[0].clips[0].muted).toBe(false)
    expect(store.project!.revision).toBe(8)
    expect(store.saveError).toContain('8')

    // openProject 的 generation 已使旧请求失效；冲突态 touch 不自动排队覆盖。
    store.endSequenceGesture()
    await vi.advanceTimersByTimeAsync(2000)
    expect(api.saveProject).toHaveBeenCalledTimes(1)
  })
})
