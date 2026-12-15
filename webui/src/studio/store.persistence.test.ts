// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'

const api = vi.hoisted(() => ({
  saveProject: vi.fn(),
  getProject: vi.fn(),
  startReview: vi.fn(),
  createProject: vi.fn(),
  importSpec: vi.fn(),
  savePrompt: vi.fn(),
  getJob: vi.fn(),
  createJob: vi.fn(),
  retryJob: vi.fn(),
  assemble: vi.fn(),
  selectClip: vi.fn(),
  disposeAsset: vi.fn(),
  extractFrame: vi.fn(),
  searchAssets: vi.fn(),
}))

vi.mock('./api', () => ({
  studioApi: api,
  StudioApiError: class StudioApiError extends Error {},
  isRetryableStudioError: () => false,
}))

import { useStudioStore } from './store'
import { createProject, normalizeProject, type StudioProject } from './model'

describe('studio viewport persistence', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    vi.useFakeTimers()
    api.saveProject.mockReset()
    api.getProject.mockReset()
    api.startReview.mockReset()
    api.createProject.mockReset()
    api.importSpec.mockReset()
    api.savePrompt.mockReset()
    api.getJob.mockReset()
    api.createJob.mockReset()
    api.retryJob.mockReset()
    api.assemble.mockReset()
    api.selectClip.mockReset()
    api.disposeAsset.mockReset()
    api.extractFrame.mockReset()
    api.searchAssets.mockReset()
    api.startReview.mockResolvedValue({ ok: true })
    api.saveProject.mockImplementation(async (project: { revision: number }, baseRevision: number) => ({
      ok: true,
      project: { ...project, revision: baseRevision + 1 },
    }))
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  it('pan and zoom enter the existing debounced save path with optimistic revisions', async () => {
    const store = useStudioStore()
    store.project = normalizeProject(createProject('viewport'))

    store.setViewport({ x: 18, y: 24, zoom: 1.5 })
    expect(store.project!.canvas.viewport).toEqual({ x: 18, y: 24, zoom: 1.5 })
    await vi.advanceTimersByTimeAsync(599)
    expect(api.saveProject).not.toHaveBeenCalled()

    await vi.advanceTimersByTimeAsync(1)
    expect(api.saveProject).toHaveBeenCalledTimes(1)
    expect(api.saveProject.mock.calls[0][0].canvas.viewport).toEqual({ x: 18, y: 24, zoom: 1.5 })
    expect(api.saveProject.mock.calls[0][1]).toBe(0)
    expect(store.project!.revision).toBe(1)

    store.setViewport({ zoom: 1.75 })
    await vi.advanceTimersByTimeAsync(600)
    expect(api.saveProject.mock.calls[1][1]).toBe(1)
    expect(store.project!.revision).toBe(2)
    expect(store.saveState).toBe('saved')
  })

  it('keeps edits made during an in-flight save and saves them against the new revision', async () => {
    let resolveFirst!: (value: { ok: boolean; project: StudioProject }) => void
    let firstPayload!: StudioProject
    api.saveProject.mockImplementationOnce((project: StudioProject) => {
      firstPayload = JSON.parse(JSON.stringify(project))
      return new Promise(resolve => { resolveFirst = resolve })
    })
    const store = useStudioStore()
    store.project = normalizeProject(createProject('in-flight-edit'))
    store.setViewport({ zoom: 1.5 })
    await vi.advanceTimersByTimeAsync(600)
    expect(api.saveProject).toHaveBeenCalledTimes(1)

    store.setViewport({ zoom: 1.75 })
    resolveFirst({ ok: true, project: { ...firstPayload, revision: 1 } })
    await vi.advanceTimersByTimeAsync(0)

    expect(store.project!.canvas.viewport.zoom).toBe(1.75)
    expect(store.project!.revision).toBe(2)
    expect(api.saveProject).toHaveBeenCalledTimes(2)
    expect(api.saveProject.mock.calls[1][0].canvas.viewport.zoom).toBe(1.75)
    expect(api.saveProject.mock.calls[1][1]).toBe(1)
  })

  it('automatic viewport framing does not defer the clip-selection refresh or schedule a PUT', async () => {
    const initial = normalizeProject(createProject('clip-auto-framing'))
    initial.id = 'st_clip_auto_frame'
    initial.revision = 1
    initial.shots[0].selectedClipAssetId = 'as_1'
    const serverAfterClip = JSON.parse(JSON.stringify(initial)) as StudioProject
    serverAfterClip.revision = 2
    serverAfterClip.shots[0].selectedClipAssetId = 'as_2'
    api.getProject
      .mockResolvedValueOnce({ ok: true, project: initial })
      .mockResolvedValue({ ok: true, project: serverAfterClip })
    api.selectClip.mockResolvedValue({ ok: true, shotId: initial.shots[0].id, selectedClipAssetId: 'as_2' })

    const store = useStudioStore()
    await store.openProject(initial.id)
    store.setViewport({ x: 120, y: 80, zoom: 0.8 }, { markDirty: false })
    await store.selectClip(initial.shots[0].id, 'as_2')

    expect(api.getProject).toHaveBeenCalledTimes(2)
    expect(store.project!.shots[0].selectedClipAssetId).toBe('as_2')
    await vi.advanceTimersByTimeAsync(1000)
    expect(api.saveProject).not.toHaveBeenCalled()
  })

  it('keeps a clip-selection refresh from being overwritten by an older in-flight save response', async () => {
    let resolveSave!: (value: { ok: boolean; project: StudioProject }) => void
    let savedPayload!: StudioProject
    api.saveProject.mockImplementationOnce((project: StudioProject) => {
      savedPayload = JSON.parse(JSON.stringify(project))
      return new Promise(resolve => { resolveSave = resolve })
    })
    const initial = normalizeProject(createProject('clip-refresh-race'))
    initial.id = 'st_clip_race'
    initial.revision = 1
    initial.shots[0].selectedClipAssetId = 'as_1'
    const serverAfterClip = JSON.parse(JSON.stringify(initial)) as StudioProject
    serverAfterClip.revision = 3
    serverAfterClip.shots[0].selectedClipAssetId = 'as_2'
    // 真实后端里 GET 发生在自动保存 PUT 落盘之后，因此刷新快照包含已保存的视口。
    serverAfterClip.canvas.viewport = { x: 0, y: 0, zoom: 1.25 }
    api.getProject
      .mockResolvedValueOnce({ ok: true, project: initial })
      .mockResolvedValue({ ok: true, project: serverAfterClip })
    api.selectClip.mockResolvedValue({ ok: true, shotId: initial.shots[0].id, selectedClipAssetId: 'as_2' })

    const store = useStudioStore()
    await store.openProject(initial.id)
    store.setViewport({ zoom: 1.25 })
    await vi.advanceTimersByTimeAsync(600)
    expect(api.saveProject).toHaveBeenCalledTimes(1)

    await store.selectClip(initial.shots[0].id, 'as_2')
    resolveSave({ ok: true, project: { ...savedPayload, revision: 2 } })
    await vi.advanceTimersByTimeAsync(0)

    expect(store.project!.shots[0].selectedClipAssetId).toBe('as_2')
    expect(store.project!.canvas.viewport.zoom).toBe(1.25)
  })

  it('ignores a save response from a project that is no longer selected', async () => {
    let resolveFirst!: (value: { ok: boolean; project: StudioProject }) => void
    let firstPayload!: StudioProject
    api.saveProject.mockImplementationOnce((project: StudioProject) => {
      firstPayload = JSON.parse(JSON.stringify(project))
      return new Promise(resolve => { resolveFirst = resolve })
    })
    const first = normalizeProject(createProject('first'))
    first.id = 'st_aaaaaaaa'
    const second = normalizeProject(createProject('second'))
    second.id = 'st_bbbbbbbb'
    api.getProject.mockResolvedValue({ ok: true, project: second })
    const store = useStudioStore()
    store.project = first
    store.setViewport({ zoom: 1.5 })
    await vi.advanceTimersByTimeAsync(600)

    await store.openProject(second.id)
    resolveFirst({ ok: true, project: { ...firstPayload, revision: 1 } })
    await vi.advanceTimersByTimeAsync(0)

    expect(store.project!.id).toBe(second.id)
    expect(store.project!.revision).toBe(second.revision)
  })

  it('ignores an older project response after a newer project was selected', async () => {
    const first = normalizeProject(createProject('first'))
    first.id = 'st_aaaaaaaa'
    const second = normalizeProject(createProject('second'))
    second.id = 'st_bbbbbbbb'
    let resolveFirst!: (value: { ok: boolean; project: StudioProject }) => void
    api.getProject.mockImplementation((id: string) => id === first.id
      ? new Promise(resolve => { resolveFirst = resolve })
      : Promise.resolve({ ok: true, project: second }))
    const store = useStudioStore()

    const openingFirst = store.openProject(first.id)
    await store.openProject(second.id)
    resolveFirst({ ok: true, project: first })

    expect(await openingFirst).toBe(false)
    expect(store.project!.id).toBe(second.id)
  })

  it.each(['createProject', 'createAcceptanceProject'] as const)('ignores an older %s response after another project was selected', async method => {
    const first = normalizeProject(createProject('created later'))
    first.id = 'st_aaaaaaaa'
    const second = normalizeProject(createProject('selected'))
    second.id = 'st_bbbbbbbb'
    let resolveCreate!: (value: { ok: boolean; project: StudioProject }) => void
    api.createProject.mockImplementation(() => new Promise(resolve => { resolveCreate = resolve }))
    api.getProject.mockResolvedValue({ ok: true, project: second })
    const store = useStudioStore()

    const creating = method === 'createProject'
      ? store.createProject('created later')
      : store.createAcceptanceProject()
    await store.openProject(second.id)
    resolveCreate({ ok: true, project: first })

    await creating
    expect(store.project!.id).toBe(second.id)
  })

  it('ignores an older import response after another project was selected', async () => {
    const first = normalizeProject(createProject('imported later'))
    first.id = 'st_aaaaaaaa'
    const second = normalizeProject(createProject('selected'))
    second.id = 'st_bbbbbbbb'
    let resolveImport!: (value: { ok: boolean; project: StudioProject; warnings: string[] }) => void
    api.importSpec.mockImplementation(() => new Promise(resolve => { resolveImport = resolve }))
    api.getProject.mockResolvedValue({ ok: true, project: second })
    const store = useStudioStore()

    const importing = store.importSpec('old.md')
    await store.openProject(second.id)
    resolveImport({ ok: true, project: first, warnings: ['old warning'] })

    await importing
    expect(store.project!.id).toBe(second.id)
    expect(store.importWarnings).toEqual([])
  })

  it('ignores a prompt save response and failure from a previously selected project', async () => {
    const first = normalizeProject(createProject('first'))
    first.id = 'st_aaaaaaaa'
    const second = normalizeProject(createProject('second'))
    second.id = 'st_bbbbbbbb'
    let rejectSave!: (error: Error) => void
    api.savePrompt.mockImplementation(() => new Promise((_, reject) => { rejectSave = reject }))
    api.getProject.mockResolvedValue({ ok: true, project: second })
    const store = useStudioStore()
    store.project = first
    store.selectedShotId = first.shots[0].id

    const saving = store.savePromptVersion()
    await store.openProject(second.id)
    rejectSave(new Error('old project save failed'))
    expect(await saving).toBe(false)

    expect(store.project!.id).toBe(second.id)
    expect(store.saveError).toBe('')
  })

  it('ignores generation polling results from a previously selected project', async () => {
    const first = normalizeProject(createProject('first'))
    first.id = 'st_aaaaaaaa'
    first.jobs.push({
      id: 'job_1', shotId: first.shots[0].id, promptVersionId: 'pv_1', prompt: 'prompt',
      status: 'running', progress: 0, attempts: 1, createdAt: '', updatedAt: '', log: [],
    })
    const second = normalizeProject(createProject('second'))
    second.id = 'st_bbbbbbbb'
    let resolveJob!: (value: { ok: boolean; job: Record<string, unknown> }) => void
    api.getJob.mockImplementation(() => new Promise(resolve => { resolveJob = resolve }))
    api.getProject.mockResolvedValue({ ok: true, project: second })
    const store = useStudioStore()
    store.project = first

    const polling = store.pollOnce()
    await store.openProject(second.id)
    resolveJob({ ok: true, job: { ...first.jobs[0], status: 'succeeded' } })
    await polling

    expect(store.project!.id).toBe(second.id)
    expect(store.project!.jobs).toEqual([])
    expect(api.getProject).toHaveBeenCalledTimes(1)
  })

  it('does not overlap generation polls for the same project', async () => {
    const data = normalizeProject(createProject('poll overlap'))
    data.jobs.push({
      id: 'job_1', shotId: data.shots[0].id, promptVersionId: 'pv_1', prompt: 'prompt',
      status: 'running', progress: 0, attempts: 1, createdAt: '', updatedAt: '', log: [],
    })
    let resolveFirst!: (value: { ok: boolean; job: Record<string, unknown> }) => void
    api.getJob.mockImplementationOnce(() => new Promise(resolve => { resolveFirst = resolve }))
      .mockResolvedValue({ ok: true, job: { ...data.jobs[0], progress: 10 } })
    const store = useStudioStore()
    store.project = data

    const first = store.pollOnce()
    await store.pollOnce()
    expect(api.getJob).toHaveBeenCalledTimes(1)

    resolveFirst({ ok: true, job: { ...data.jobs[0], progress: 20 } })
    await first
  })

  it('does not regress a terminal job when an older running response arrives', async () => {
    const data = normalizeProject(createProject('poll order'))
    data.jobs.push({
      id: 'job_1', shotId: data.shots[0].id, promptVersionId: 'pv_1', prompt: 'prompt',
      status: 'running', progress: 0, attempts: 1, createdAt: '', updatedAt: '', log: [],
    })
    const runningJob = { ...data.jobs[0] }
    let resolveJob!: (value: { ok: boolean; job: Record<string, unknown> }) => void
    api.getJob.mockImplementationOnce(() => new Promise(resolve => { resolveJob = resolve }))
    const store = useStudioStore()
    store.project = data

    const polling = store.pollOnce()
    store.project!.jobs[0].status = 'succeeded'
    resolveJob({ ok: true, job: { ...runningJob, progress: 50 } })
    await polling

    expect(store.project!.jobs[0].status).toBe('succeeded')
  })

  it('does not replace unsaved viewport edits when a generation job finishes', async () => {
    const data = normalizeProject(createProject('poll dirty edit'))
    data.jobs.push({
      id: 'job_1', shotId: data.shots[0].id, promptVersionId: 'pv_1', prompt: 'prompt',
      status: 'running', progress: 0, attempts: 1, createdAt: '', updatedAt: '', log: [],
    })
    let resolveJob!: (value: { ok: boolean; job: Record<string, unknown> }) => void
    api.getJob.mockImplementationOnce(() => new Promise(resolve => { resolveJob = resolve }))
    const serverProject = JSON.parse(JSON.stringify(data)) as StudioProject
    serverProject.revision = 1
    serverProject.jobs[0].status = 'succeeded'
    serverProject.jobs[0].progress = 100
    api.getProject.mockResolvedValue({ ok: true, project: serverProject })
    const store = useStudioStore()
    store.project = data

    const polling = store.pollOnce()
    store.setViewport({ zoom: 1.5 })
    resolveJob({ ok: true, job: { ...data.jobs[0], status: 'succeeded', progress: 100 } })
    await polling

    expect(store.project!.canvas.viewport.zoom).toBe(1.5)
  })

  it('ignores a refresh response from a previously selected project', async () => {
    const first = normalizeProject(createProject('first'))
    first.id = 'st_aaaaaaaa'
    const second = normalizeProject(createProject('second'))
    second.id = 'st_bbbbbbbb'
    let resolveRefresh!: (value: { ok: boolean; project: StudioProject }) => void
    api.getProject.mockImplementationOnce(() => new Promise(resolve => { resolveRefresh = resolve }))
      .mockResolvedValue({ ok: true, project: second })
    const store = useStudioStore()
    store.project = first

    const refreshing = store.refreshProject()
    await store.openProject(second.id)
    resolveRefresh({ ok: true, project: first })
    await refreshing

    expect(store.project!.id).toBe(second.id)
  })

  it('ignores a review response from a previously selected project', async () => {
    const first = normalizeProject(createProject('first'))
    first.id = 'st_aaaaaaaa'
    const second = normalizeProject(createProject('second'))
    second.id = 'st_bbbbbbbb'
    second.assets.push({
      id: 'as_old', kind: 'video' as const, name: 'old.mp4', relPath: 'old.mp4', bytes: 1,
      sha256: 'old', createdAt: '', origin: 'generation' as const, tags: [], text: '', lineage: {},
      review: { status: 'running' as const },
    })
    let resolveReview!: (value: { ok: boolean; project: StudioProject }) => void
    api.getProject.mockImplementationOnce(() => new Promise(resolve => { resolveReview = resolve }))
      .mockResolvedValue({ ok: true, project: first })
    const store = useStudioStore()
    store.project = second
    store.selectedAssetId = 'as_old'

    const reviewing = store.pollReview()
    await store.openProject(first.id)
    store.project!.assets.push({
      id: 'as_old', kind: 'video' as const, name: 'new.mp4', relPath: 'new.mp4', bytes: 1,
      sha256: 'new', createdAt: '', origin: 'generation' as const, tags: [], text: '', lineage: {},
    })
    expect(await store.runReview('as_old')).toBe(true)
    resolveReview({
      ok: true,
      project: {
        ...second,
        assets: second.assets.map(asset => ({
          ...asset,
          review: { ...asset.review, status: 'succeeded' },
        })),
      },
    })
    await reviewing

    expect(store.project!.id).toBe(first.id)
    api.getProject.mockResolvedValue({ ok: true, project: first })
    const callsBefore = api.getProject.mock.calls.length
    await vi.advanceTimersByTimeAsync(3000)
    expect(api.getProject).toHaveBeenCalledTimes(callsBefore + 1)
  })

  it('stops review polling when the studio view stops all polling', async () => {
    const store = useStudioStore()
    store.project = normalizeProject(createProject('review'))
    const asset = {
      id: 'as_review',
      kind: 'video' as const,
      name: 'review.mp4',
      relPath: 'review.mp4',
      bytes: 1,
      sha256: 'review',
      createdAt: '',
      origin: 'generation' as const,
      tags: [],
      text: '',
      lineage: {},
    }
    store.project.assets.push(asset)

    expect(await store.runReview(asset.id)).toBe(true)
    store.stopPolling()
    await vi.advanceTimersByTimeAsync(3000)

    expect(api.getProject).not.toHaveBeenCalled()
  })

  function projectWithAsyncOperations(id: string, title: string) {
    const project = normalizeProject(createProject(title))
    project.id = id
    const shot = project.shots[0]
    shot.promptVersions = [{
      id: 'pv_old', version: 1, text: 'old prompt', params: shot.stage, createdAt: '',
    } as any]
    shot.activePromptVersionId = 'pv_old'
    const asset = {
      id: 'as_old', kind: 'video' as const, name: 'old.mp4', relPath: 'old.mp4', bytes: 1,
      sha256: 'old', createdAt: '', origin: 'generation' as const, tags: [], text: '', lineage: {},
    }
    project.assets.push(asset)
    const job = {
      id: 'job_old', shotId: shot.id, promptVersionId: 'pv_old', prompt: 'old prompt',
      status: 'failed' as const, progress: 0, attempts: 1, createdAt: '', updatedAt: '', log: [],
    }
    project.jobs.push(job)
    shot.currentJobId = job.id
    return project
  }

  it.each(['generate', 'retry', 'runReview'] as const)(
    'ignores a stale %s completion after another project was selected',
    async operation => {
      let resolveOperation!: (value: Record<string, unknown>) => void
      const methods = { generate: api.createJob, retry: api.retryJob, runReview: api.startReview } as const
      methods[operation].mockImplementation(() => new Promise(resolve => { resolveOperation = resolve }))
      const first = projectWithAsyncOperations('st_aaaaaaaa', 'old')
      const second = normalizeProject(createProject('new'))
      second.id = 'st_bbbbbbbb'
      api.getProject.mockResolvedValue({ ok: true, project: second })
      const store = useStudioStore()
      store.project = first

      const pending = operation === 'generate'
        ? store.generate(first.shots[0].id)
        : operation === 'retry'
          ? store.retry('job_old')
          : store.runReview('as_old')
      await store.openProject(second.id)
      const before = JSON.stringify(store.project)
      const callsBefore = api.getProject.mock.calls.length
      resolveOperation(operation === 'runReview'
        ? { ok: true }
        : { ok: true, job: { ...first.jobs[0], status: 'queued' } })
      const result = await pending

      expect(JSON.stringify(store.project)).toBe(before)
      expect(store.notice).toBe('')
      await vi.advanceTimersByTimeAsync(3000)
      expect(api.getProject).toHaveBeenCalledTimes(callsBefore)
      expect(result).toBe(false)
      store.stopPolling()
    },
  )

  it.each(['renderAssembly', 'selectClip', 'disposeAsset', 'extractFrame'] as const)(
    'does not refresh or notify for a stale %s completion',
    async operation => {
      let resolveOperation!: (value: Record<string, unknown>) => void
      const methods = {
        renderAssembly: api.assemble,
        selectClip: api.selectClip,
        disposeAsset: api.disposeAsset,
        extractFrame: api.extractFrame,
      } as const
      methods[operation].mockImplementation(() => new Promise(resolve => { resolveOperation = resolve }))
      const first = projectWithAsyncOperations('st_aaaaaaaa', 'old')
      const second = normalizeProject(createProject('new'))
      second.id = 'st_bbbbbbbb'
      api.getProject.mockResolvedValue({ ok: true, project: second })
      const store = useStudioStore()
      store.project = first

      const pending = operation === 'renderAssembly'
        ? store.renderAssembly([{ shotId: first.shots[0].id, assetId: 'as_old' }])
        : operation === 'selectClip'
          ? store.selectClip(first.shots[0].id, 'as_old')
          : operation === 'disposeAsset'
            ? store.disposeAsset('as_old', 'accept')
            : store.extractFrame('as_old', first.shots[0].id)
      await store.openProject(second.id)
      const before = JSON.stringify(store.project)
      const callsBefore = api.getProject.mock.calls.length
      resolveOperation({ ok: true, asset: first.assets[0], shotId: first.shots[0].id, selectedClipAssetId: 'as_old' })
      const result = await pending

      expect(JSON.stringify(store.project)).toBe(before)
      expect(store.notice).toBe('')
      expect(api.getProject).toHaveBeenCalledTimes(callsBefore)
      expect(result).toBe(operation === 'selectClip' ? false : null)
    },
  )

  it.each(['success', 'failure'] as const)(
    'ignores a stale asset search %s after another project was selected',
    async outcome => {
      let resolveSearch!: (value: { ok: boolean; items: unknown[] }) => void
      let rejectSearch!: (error: Error) => void
      api.searchAssets.mockImplementation(() => new Promise((resolve, reject) => {
        resolveSearch = resolve
        rejectSearch = reject
      }))
      const first = projectWithAsyncOperations('st_aaaaaaaa', 'old')
      const second = normalizeProject(createProject('new'))
      second.id = 'st_bbbbbbbb'
      api.getProject.mockResolvedValue({ ok: true, project: second })
      const store = useStudioStore()
      store.project = first

      const searching = store.runSearch('old')
      await store.openProject(second.id)
      if (outcome === 'success') resolveSearch({ ok: true, items: [{ asset: first.assets[0], score: 1, matchedFields: [] }] })
      else rejectSearch(new Error('old search failed'))
      await searching

      expect(store.project!.id).toBe(second.id)
      expect(store.searchResults).toEqual([])
      expect(store.searchError).toBe('')
      expect(store.searching).toBe(false)
      expect(store.notice).toBe('')
    },
  )
})
