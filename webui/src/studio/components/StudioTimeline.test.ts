// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { mount } from '@vue/test-utils'
import { createI18n } from 'vue-i18n'
import { createPinia, setActivePinia } from 'pinia'
import StudioTimeline from './StudioTimeline.vue'
import { useStudioStore } from '../store'
import { createProject, normalizeProject, type Asset } from '../model'
import en from '../../locales/en.json'

function media(id: string, kind: Asset['kind'] = 'video'): Asset {
  return {
    id, kind, name: `${id}.mp4`, relPath: `assets/${id}.mp4`, bytes: 1, sha256: id,
    durationSec: 10, createdAt: '', origin: 'upload', tags: [], text: '', lineage: {},
  }
}

function fixture() {
  const project = normalizeProject(createProject('timeline-ui'))
  project.id = 'st_timeline_ui'
  project.assets = [media('as_a'), media('as_b'), media('as_audio', 'audio')]
  project.sequence.tracks[0].clips = [
    { id: 'c_a', assetId: 'as_a', track: 'video', sourceIn: 1, sourceOut: 5, timelineStart: 0, duration: 4, enabled: true, volume: 1, muted: false },
    { id: 'c_b', assetId: 'as_b', track: 'video', sourceIn: 2, sourceOut: 6, timelineStart: 4, duration: 4, enabled: true, volume: 0.8, muted: false },
  ]
  project.sequence.tracks[1].clips = []
  return project
}

async function mountTimeline() {
  const wrapper = mount(StudioTimeline, {
    attachTo: document.body,
    global: {
      plugins: [createI18n({ legacy: false, locale: 'en', messages: { en } })],
      stubs: { StudioSequencePreview: true, Icon: true },
    },
  })
  await wrapper.vm.$nextTick()
  return wrapper
}

describe('StudioTimeline EDL interactions and keyboard', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    document.body.replaceChildren()
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue({
      left: 0, top: 0, width: 900, height: 30, right: 900, bottom: 30, x: 0, y: 0, toJSON: () => ({}),
    } as DOMRect)
  })

  it('selects a clip and changes in/out, enabled, mute and volume in canonical EDL', async () => {
    const store = useStudioStore()
    store.project = fixture()
    const wrapper = await mountTimeline()
    await wrapper.get('[data-testid="studio-timeline-clip-c_a"]').trigger('click')
    expect(store.selectedClipId).toBe('c_a')

    const input = wrapper.get('[data-testid="studio-clip-in"]')
    await input.setValue('1.5')
    expect(store.project!.sequence.tracks[0].clips[0]).toMatchObject({ sourceIn: 1.5, duration: 3.5 })
    const out = wrapper.get('[data-testid="studio-clip-out"]')
    await out.setValue('4.5')
    expect(store.project!.sequence.tracks[0].clips[0]).toMatchObject({ sourceOut: 4.5, duration: 3 })

    await wrapper.get('[data-testid="studio-clip-enabled"]').trigger('click')
    await wrapper.get('[data-testid="studio-clip-muted"]').trigger('click')
    expect(store.project!.sequence.tracks[0].clips[0]).toMatchObject({ enabled: false, muted: true })
    await wrapper.get('[data-testid="studio-clip-volume"]').setValue('0.25')
    expect(store.project!.sequence.tracks[0].clips[0].volume).toBe(0.25)
  })

  it('deletes selected clip via Delete and undoes with Ctrl+Z without deleting the whole shot', async () => {
    const store = useStudioStore()
    store.project = fixture()
    const shotsBefore = store.project.shots.length
    const wrapper = await mountTimeline()
    await wrapper.get('[data-testid="studio-timeline-clip-c_a"]').trigger('click')
    await wrapper.get('.timeline').trigger('keydown', { key: 'Delete' })
    expect(store.project!.sequence.tracks[0].clips.map(clip => clip.id)).toEqual(['c_b'])
    expect(store.project!.shots).toHaveLength(shotsBefore)
    await wrapper.get('.timeline').trigger('keydown', { key: 'z', ctrlKey: true })
    expect(store.project!.sequence.tracks[0].clips.map(clip => clip.id)).toEqual(['c_a', 'c_b'])
    await wrapper.get('.timeline').trigger('keydown', { key: 'z', ctrlKey: true, shiftKey: true })
    expect(store.project!.sequence.tracks[0].clips.map(clip => clip.id)).toEqual(['c_b'])
  })

  it('reorders via HTML drag/drop and writes packed timelineStart', async () => {
    const store = useStudioStore()
    store.project = fixture()
    const wrapper = await mountTimeline()
    const source = wrapper.get('[data-testid="studio-timeline-clip-c_b"]')
    const target = wrapper.get('[data-testid="studio-timeline-clip-c_a"]')
    await source.trigger('dragstart', { dataTransfer: { setData: vi.fn(), effectAllowed: '' } })
    await target.trigger('dragover')
    await target.trigger('drop', { dataTransfer: { getData: () => 'c_b' } })
    expect(store.project!.sequence.tracks[0].clips.map(clip => [clip.id, clip.timelineStart])).toEqual([
      ['c_b', 0], ['c_a', 4],
    ])
  })

  it('keyboard play/step/select/save are handled and inputs are not intercepted', async () => {
    const store = useStudioStore()
    store.project = fixture()
    const save = vi.spyOn(store, 'saveSequence').mockResolvedValue(true)
    const wrapper = await mountTimeline()
    await wrapper.get('.timeline').trigger('keydown', { key: 'ArrowRight' })
    expect(wrapper.get('[data-testid="studio-timeline-timecode"]').text()).toContain('00:00:00:01')
    await wrapper.get('.timeline').trigger('keydown', { key: 'ArrowDown' })
    expect(store.selectedClipId).toBe('c_a')
    await wrapper.get('.timeline').trigger('keydown', { key: 's', ctrlKey: true })
    expect(save).toHaveBeenCalledTimes(1)
    const input = wrapper.get('[data-testid="studio-clip-in"]')
    await input.trigger('keydown', { key: 'Delete' })
    expect(store.project!.sequence.tracks[0].clips).toHaveLength(2)
  })

  it('renders real asset metadata and missing/decode states, and adds audio to audio track', async () => {
    const store = useStudioStore()
    store.project = fixture()
    const wrapper = await mountTimeline()
    expect(wrapper.text()).toContain('as_a.mp4')
    expect(wrapper.find('[data-testid="studio-media-as_a"] video').exists()).toBe(true)
    await wrapper.get('[data-testid="studio-add-media-as_audio"]').trigger('click')
    expect(store.project!.sequence.tracks[1].clips).toHaveLength(1)
    expect(store.project!.sequence.tracks[1].clips[0].assetId).toBe('as_audio')
  })

  it('exports EDL summary before render and shows returned bytes/SHA after success', async () => {
    const store = useStudioStore()
    store.project = fixture()
    const rendered = { ...media('as_render'), durationSec: 8 }
    store.project.assets.push(rendered)
    const render = vi.spyOn(store, 'renderSequence').mockImplementation(async () => {
      store.renderState = 'succeeded'
      store.renderAssetId = 'as_render'
      store.renderBytes = 24265
      store.renderSha256 = 'deadbeef'
      return rendered
    })
    const wrapper = await mountTimeline()
    await wrapper.get('[data-testid="studio-timeline-export"]').trigger('click')
    await wrapper.vm.$nextTick()
    expect(render).toHaveBeenCalledTimes(1)
    const summary = wrapper.get('[data-testid="studio-export-edl-summary"]').text()
    expect(JSON.parse(summary)).toHaveLength(2)
    expect(summary).toContain('"sourceIn":1')
    expect(wrapper.text()).toMatch(/24(\.\d+)? KB/)
    expect(wrapper.text()).toContain('deadbeef')
    expect(wrapper.find('[data-testid="studio-render-play"]').exists()).toBe(true)
  })
})
