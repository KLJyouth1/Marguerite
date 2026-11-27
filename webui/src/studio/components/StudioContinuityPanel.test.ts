// @vitest-environment happy-dom
import { beforeEach, describe, expect, it } from 'vitest'
import { createApp, nextTick, type App } from 'vue'
import { createI18n } from 'vue-i18n'
import { createPinia, getActivePinia, setActivePinia } from 'pinia'
import StudioContinuityPanel from './StudioContinuityPanel.vue'
import { useStudioStore } from '../store'
import { createProject, normalizeProject } from '../model'
import en from '../../locales/en.json'

function mount(): { app: App; el: HTMLElement } {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp(StudioContinuityPanel)
  app.use(getActivePinia()!)
  app.use(createI18n({ legacy: false, locale: 'en', messages: { en } }))
  app.mount(el)
  return { app, el }
}

function declaredProject() {
  const project = normalizeProject(createProject('continuity panel'))
  project.continuityStatus = 'declared'
  project.continuity = {
    characters: [{ id: 'char_1', name: 'Lin', referenceAssetIds: ['as_char'] }],
    props: [],
    locations: [{ id: 'loc_1', name: 'Radio room', referenceAssetIds: ['as_loc'] }],
  }
  const shot = project.shots[0]
  shot.locationId = 'loc_1'
  shot.firstFrameMode = 'none'
  shot.audioPlan = { ambience: 'rain', dialogue: 'none', music: 'none', sfx: 'none' }
  shot.audioStems = [{ id: 'stem_rain', track: 'ambience', status: 'planned' }]
  project.assets = [
    {
      id: 'clip_1',
      kind: 'video',
      name: 'shot.mp4',
      relPath: 'clip.mp4',
      bytes: 10,
      sha256: 'a'.repeat(64),
      createdAt: new Date().toISOString(),
      origin: 'generation',
      tags: [],
      text: '',
      lineage: { shotId: shot.id },
      review: { runId: 'run_1', runDir: 'run_1', status: 'succeeded', verdict: { code: 'pass' } },
    },
  ]
  shot.selectedClipAssetId = 'clip_1'
  return project
}

describe('StudioContinuityPanel', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    document.body.replaceChildren()
  })

  it('shows legacy projects as unlocked instead of pretending a contract', async () => {
    const store = useStudioStore()
    store.project = normalizeProject(createProject('legacy'))
    store.selectedShotId = store.project.shots[0].id
    const { app, el } = mount()
    await nextTick()
    expect(el.textContent).toContain('no continuity contract')
    expect(el.textContent).toContain('not presented as locked')
    app.unmount()
  })

  it('renders declared contract fields and audio stems from real project data', async () => {
    const store = useStudioStore()
    store.project = declaredProject()
    store.selectedShotId = store.project.shots[0].id
    const { app, el } = mount()
    await nextTick()
    const text = el.textContent || ''
    expect(text).toContain('Declared contract')
    expect(text).toContain('Radio room')
    expect(text).toContain('Ambience')
    expect(text).toContain('Planned')
    expect(text).toContain('succeeded')
    expect(text).toContain('Report')
    expect(text).toContain('This shot has all required fields.')
    app.unmount()
  })

  it('lists a missing first-frame policy as a local hint only', async () => {
    const store = useStudioStore()
    const project = declaredProject()
    delete project.shots[0].firstFrameMode
    store.project = project
    store.selectedShotId = project.shots[0].id
    const { app, el } = mount()
    await nextTick()
    expect(el.textContent).toContain('firstFrameMode')
    expect(el.textContent).toContain('server validates')
    app.unmount()
  })
})
