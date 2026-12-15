// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { mount } from '@vue/test-utils'
import { createI18n } from 'vue-i18n'
import { createPinia, setActivePinia } from 'pinia'
import StudioSequencePreview from './StudioSequencePreview.vue'
import { useStudioStore } from '../store'
import { createProject, normalizeProject, type Asset } from '../model'
import en from '../../locales/en.json'

function videoAsset(id: string): Asset {
  return {
    id, kind: 'video', name: `${id}.mp4`, relPath: `assets/${id}.mp4`, bytes: 1,
    sha256: id, durationSec: 10, createdAt: '', origin: 'upload', tags: [], text: '', lineage: {},
  }
}

function fixture() {
  const project = normalizeProject(createProject('preview'))
  project.id = 'st_preview'
  project.assets = [videoAsset('as_a'), videoAsset('as_b')]
  project.sequence.tracks[0].clips = [
    {
      id: 'c_a', assetId: 'as_a', track: 'video', sourceIn: 1, sourceOut: 5,
      timelineStart: 0, duration: 4, enabled: true, volume: 0.4, muted: false,
    },
    {
      id: 'c_b', assetId: 'as_b', track: 'video', sourceIn: 2, sourceOut: 6,
      timelineStart: 4, duration: 4, enabled: true, volume: 1, muted: true,
    },
  ]
  return project
}

describe('StudioSequencePreview real media clock', () => {
  beforeEach(() => {
    setActivePinia(createPinia())
    vi.restoreAllMocks()
  })

  it('maps currentTime through sourceIn/timelineStart and advances to the next EDL clip', async () => {
    const store = useStudioStore()
    store.project = fixture()
    const wrapper = mount(StudioSequencePreview, {
      props: { sequenceTime: 0, playing: false },
      global: { plugins: [createI18n({ legacy: false, locale: 'en', messages: { en } })] },
    })
    const video = wrapper.get('[data-testid="studio-sequence-video"]').element as HTMLVideoElement
    Object.defineProperty(video, 'duration', { configurable: true, value: 10 })
    video.currentTime = 2.5
    await wrapper.get('video').trigger('timeupdate')
    const updates = wrapper.emitted('timeupdate') ?? []
    expect(updates[updates.length - 1]).toEqual([1.5])
    await wrapper.setProps({ sequenceTime: 1.5 })
    expect(wrapper.get('[data-testid="studio-sequence-time"]').text()).toContain('00:00:01:12')

    await wrapper.setProps({ sequenceTime: 4.1 })
    await wrapper.vm.$nextTick()
    const nextVideo = wrapper.get('[data-testid="studio-sequence-video"]').element as HTMLVideoElement
    expect(nextVideo).toBe(video)
    expect(nextVideo.getAttribute('src')).toContain('/as_b')
  })

  it('calls play/pause on the real media element and applies clip volume/mute', async () => {
    const store = useStudioStore()
    store.project = fixture()
    const play = vi.spyOn(HTMLMediaElement.prototype, 'play').mockResolvedValue(undefined)
    vi.spyOn(HTMLMediaElement.prototype, 'pause').mockImplementation(() => undefined)
    const wrapper = mount(StudioSequencePreview, {
      props: { sequenceTime: 0, playing: false },
      global: { plugins: [createI18n({ legacy: false, locale: 'en', messages: { en } })] },
    })
    await wrapper.setProps({ playing: true })
    await wrapper.vm.$nextTick()
    expect(play).toHaveBeenCalled()
    const video = wrapper.get('video').element as HTMLVideoElement
    expect(video.volume).toBeCloseTo(0.4)
    expect(video.muted).toBe(false)
    await wrapper.setProps({ sequenceTime: 4.1, playing: true })
    await wrapper.vm.$nextTick()
    const second = wrapper.get('video').element as HTMLVideoElement
    expect(second.muted).toBe(true)
    await wrapper.setProps({ playing: false })
  })

  it('distinguishes 401 and missing file from decode failure using a real error event + HEAD status', async () => {
    const store = useStudioStore()
    store.project = fixture()
    const head = vi.spyOn(globalThis, 'fetch').mockResolvedValue(new Response(null, { status: 401 }))
    const wrapper = mount(StudioSequencePreview, {
      props: { sequenceTime: 0, playing: false },
      global: { plugins: [createI18n({ legacy: false, locale: 'en', messages: { en } })] },
    })
    const video = wrapper.get('video').element as HTMLVideoElement
    Object.defineProperty(video, 'error', { configurable: true, value: { code: 4 } })
    await wrapper.get('video').trigger('error')
    await vi.waitFor(() => expect((wrapper.emitted('error') ?? []).slice(-1)[0]?.[0]).toContain('401/403'))
    expect(head).toHaveBeenCalled()

    head.mockResolvedValue(new Response(null, { status: 404 }))
    await wrapper.get('video').trigger('error')
    await vi.waitFor(() => expect((wrapper.emitted('error') ?? []).slice(-1)[0]?.[0]).toContain('missing'))
  })
})
