/**
 * VideoCanvas.test.ts — vitest-style tests for VideoCanvas.vue.
 *
 * Run from the Marguerite webui (once dropped in):
 *   npm run test:unit -- src/components/marguerite/VideoCanvas.test.ts
 *
 * These tests cover behaviour only — no backend, no generation, no media.
 * A node becomes `ready` only when the test (standing in for the host)
 * calls `markNodeReady`, exactly as the real host would after a
 * skill / MCP call returns a real asset.
 */
import { describe, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import VideoCanvas from './VideoCanvas.vue'
import type { VideoNode } from './VideoCanvas.vue'

function mountCanvas(props: Record<string, unknown> = {}) {
  return mount(VideoCanvas, { props: { projectTitle: 'Test project', ...props } })
}

/** Minimal seed that mirrors the component's own seed shape. */
function seedNodes(): VideoNode[] {
  return [
    { id: 'script-1', kind: 'script', title: 'Script 1', x: 0, y: 0, prompt: 'Opening beat.', status: 'ready', assets: ['script-01.txt'] },
    { id: 'character-1', kind: 'character', title: 'Momo', x: 280, y: 0, prompt: 'Doll lead.', status: 'ready', assets: ['momo-front.png'] },
    { id: 'shot-1', kind: 'shot', title: 'Shot 1', x: 0, y: 220, prompt: 'Wide shot.', status: 'ready', assets: ['shot-01.mp4'], camera: 'Wide', durationSec: 4, shotNumber: 1 },
    { id: 'shot-2', kind: 'shot', title: 'Shot 2', x: 280, y: 220, prompt: 'Medium shot.', status: 'ready', assets: ['shot-02.mp4'], camera: 'Medium', durationSec: 5, shotNumber: 2 },
    { id: 'audio-1', kind: 'audio', title: 'Score', x: 560, y: 220, prompt: 'Soft piano.', status: 'ready', assets: ['score.wav'] },
  ]
}

describe('VideoCanvas — linking', () => {
  it('creates a link between two different nodes via createLink', () => {
    const wrapper = mountCanvas({ initialNodes: seedNodes(), initialLinks: [] })
    const vm = wrapper.vm as unknown as {
      createLink: (from: string, to: string) => unknown
      links: Array<{ from: string; to: string }>
    }
    const link = vm.createLink('script-1', 'shot-1')
    expect(link).not.toBeNull()
    expect(vm.links).toHaveLength(1)
    expect(vm.links[0]).toMatchObject({ from: 'script-1', to: 'shot-1' })
    expect(wrapper.emitted('link-created')).toHaveLength(1)
  })

  it('does not link a node to itself', () => {
    const wrapper = mountCanvas({ initialNodes: seedNodes(), initialLinks: [] })
    const vm = wrapper.vm as unknown as {
      createLink: (from: string, to: string) => unknown
      links: unknown[]
    }
    expect(vm.createLink('shot-1', 'shot-1')).toBeNull()
    expect(vm.links).toHaveLength(0)
  })

  it('does not duplicate an existing link', () => {
    const wrapper = mountCanvas({
      initialNodes: seedNodes(),
      initialLinks: [{ id: 'link-1', from: 'script-1', to: 'shot-1' }],
    })
    const vm = wrapper.vm as unknown as {
      createLink: (from: string, to: string) => unknown
      links: unknown[]
    }
    vm.createLink('script-1', 'shot-1')
    expect(vm.links).toHaveLength(1)
  })

  it('renders an SVG edge for each link', () => {
    const wrapper = mountCanvas({
      initialNodes: seedNodes(),
      initialLinks: [{ id: 'link-1', from: 'script-1', to: 'shot-1' }],
    })
    expect(wrapper.findAll('[data-testid="edges-svg"] path')).toHaveLength(1)
  })

  it('click-to-connect: connect button arms linking, clicking a target creates the link', async () => {
    const wrapper = mountCanvas({ initialNodes: seedNodes(), initialLinks: [] })
    await wrapper.find('[data-testid="connect-script-1-btn"]').trigger('click')
    expect(wrapper.find('[data-testid="link-hint"]').exists()).toBe(true)
    await wrapper.find('[data-testid="node-shot-1"]').trigger('click')
    const vm = wrapper.vm as unknown as { links: Array<{ from: string; to: string }> }
    expect(vm.links).toHaveLength(1)
    expect(vm.links[0]).toMatchObject({ from: 'script-1', to: 'shot-1' })
  })
})

describe('VideoCanvas — regenerate one shot', () => {
  it('regenerating one shot resets only that shot', () => {
    const wrapper = mountCanvas({
      initialNodes: seedNodes(),
      initialLinks: [
        { id: 'link-1', from: 'script-1', to: 'shot-1' },
        { id: 'link-2', from: 'shot-1', to: 'shot-2' },
        { id: 'link-3', from: 'shot-2', to: 'audio-1' },
      ],
    })
    const vm = wrapper.vm as unknown as {
      regenerateShot: (id: string) => unknown
      nodes: VideoNode[]
      links: unknown[]
    }
    const before = new Map(vm.nodes.map((n) => [n.id, { status: n.status, assets: [...n.assets], prompt: n.prompt }]))

    vm.regenerateShot('shot-1')

    const shot1 = vm.nodes.find((n) => n.id === 'shot-1')!
    expect(shot1.status).toBe('draft')
    expect(shot1.assets).toEqual([])
    // Prompt / camera / duration / position are kept — only status + assets reset.
    expect(shot1.prompt).toBe('Wide shot.')
    expect(shot1.camera).toBe('Wide')
    expect(shot1.durationSec).toBe(4)

    // Neighbours untouched: script, character, shot 2 and audio keep
    // their status, prompt and assets exactly.
    for (const id of ['script-1', 'character-1', 'shot-2', 'audio-1']) {
      const node = vm.nodes.find((n) => n.id === id)!
      const snap = before.get(id)!
      expect(node.status).toBe(snap.status)
      expect(node.assets).toEqual(snap.assets)
      expect(node.prompt).toBe(snap.prompt)
    }
    // Links untouched.
    expect(vm.links).toHaveLength(3)
    expect(wrapper.emitted('regenerate-requested')).toEqual([[{ nodeId: 'shot-1' }]])
  })

  it('regenerate button exists only on shot nodes', () => {
    const wrapper = mountCanvas({ initialNodes: seedNodes(), initialLinks: [] })
    expect(wrapper.find('[data-testid="regenerate-shot-1-btn"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="regenerate-shot-2-btn"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="regenerate-script-1-btn"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="regenerate-audio-1-btn"]').exists()).toBe(false)
  })

  it('regenerateShot on a non-shot node is a no-op', () => {
    const wrapper = mountCanvas({ initialNodes: seedNodes(), initialLinks: [] })
    const vm = wrapper.vm as unknown as {
      regenerateShot: (id: string) => unknown
      nodes: VideoNode[]
    }
    expect(vm.regenerateShot('script-1')).toBeNull()
    expect(vm.nodes.find((n) => n.id === 'script-1')!.status).toBe('ready')
  })

  it('requesting generation marks only that node generating and emits — it invents no assets', () => {
    const wrapper = mountCanvas({ initialNodes: seedNodes(), initialLinks: [] })
    const vm = wrapper.vm as unknown as {
      requestGeneration: (id: string) => void
      nodes: VideoNode[]
    }
    // Reset shot-1 to draft with no assets first, as regenerate would.
    vm.regenerateShot('shot-1')
    vm.requestGeneration('shot-1')
    const shot1 = vm.nodes.find((n) => n.id === 'shot-1')!
    expect(shot1.status).toBe('generating')
    expect(shot1.assets).toEqual([])
    expect(wrapper.emitted('request-generation')).toEqual([
      [{ nodeId: 'shot-1', kind: 'shot', prompt: 'Wide shot.' }],
    ])
    // Neighbour still ready with its assets.
    expect(vm.nodes.find((n) => n.id === 'shot-2')!.assets).toEqual(['shot-02.mp4'])
  })
})

describe('VideoCanvas — storyboard', () => {
  it('lists one panel per shot, in shot order, with camera / duration / status', () => {
    const wrapper = mountCanvas({ initialNodes: seedNodes(), initialLinks: [] })
    const panels = wrapper.findAll('[data-testid^="storyboard-panel-"]')
    expect(panels).toHaveLength(2)
    expect(panels[0].text()).toContain('Shot 1')
    expect(panels[0].text()).toContain('Wide')
    expect(panels[0].text()).toContain('00:04')
    expect(panels[0].text()).toContain('ready')
    expect(panels[1].text()).toContain('00:05')
  })

  it('clicking a storyboard panel focuses its node', async () => {
    const wrapper = mountCanvas({ initialNodes: seedNodes(), initialLinks: [] })
    await wrapper.find('[data-testid="storyboard-panel-shot-2"]').trigger('click')
    const vm = wrapper.vm as unknown as { focusedNodeId: string | null }
    expect(vm.focusedNodeId).toBe('shot-2')
    expect(wrapper.find('[data-testid="node-shot-2"]').classes()).toContain('is-focused')
    expect(wrapper.find('[data-testid="storyboard-panel-shot-2"]').classes()).toContain('is-focused')
    expect(wrapper.emitted('node-focus')).toEqual([[{ nodeId: 'shot-2' }]])
  })

  it('storyboard total timecode is the sum of shot durations', () => {
    const wrapper = mountCanvas({ initialNodes: seedNodes(), initialLinks: [] })
    expect(wrapper.find('[data-testid="storyboard"]').text()).toContain('00:09')
  })
})

describe('VideoCanvas — timeline', () => {
  it('renders video, audio and subtitle tracks with clips', () => {
    const wrapper = mountCanvas({ initialNodes: seedNodes(), initialLinks: [] })
    expect(wrapper.find('[data-testid="track-video"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="track-audio"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="track-subtitles"]').exists()).toBe(true)
    expect(wrapper.findAll('[data-testid^="clip-"]')).not.toHaveLength(0)
    expect(wrapper.find('[data-testid="playhead"]').exists()).toBe(true)
  })

  it('shows trim handles on clips (visual only)', () => {
    const wrapper = mountCanvas({ initialNodes: seedNodes(), initialLinks: [] })
    expect(wrapper.find('.vc-trim--left').exists()).toBe(true)
    expect(wrapper.find('.vc-trim--right').exists()).toBe(true)
  })
})

describe('VideoCanvas — character sheet', () => {
  it('starts unlocked with empty turnaround slots', () => {
    const wrapper = mountCanvas()
    for (const slot of ['front', 'side', 'back']) {
      expect(wrapper.find(`[data-testid="turnaround-${slot}"]`).text()).toContain('No reference yet')
    }
    expect(wrapper.find('[data-testid="character-lock-note"]').exists()).toBe(false)
  })

  it('locking the reference blocks turnaround changes', async () => {
    const wrapper = mountCanvas()
    const vm = wrapper.vm as unknown as {
      setTurnaround: (slot: string, label: string) => void
      toggleCharacterLock: () => void
      character: { locked: boolean; turnarounds: Record<string, string | null> }
    }
    vm.setTurnaround('front', 'momo-front.png')
    expect(vm.character.turnarounds.front).toBe('momo-front.png')
    vm.toggleCharacterLock()
    expect(vm.character.locked).toBe(true)
    vm.setTurnaround('front', 'different.png')
    expect(vm.character.turnarounds.front).toBe('momo-front.png')
    await wrapper.vm.$nextTick()
    expect(wrapper.find('[data-testid="character-lock-note"]').exists()).toBe(true)
  })
})

describe('VideoCanvas — export (honest states only)', () => {
  it('starts idle with no file presented as ready', () => {
    const wrapper = mountCanvas({ initialNodes: seedNodes(), initialLinks: [] })
    expect(wrapper.find('[data-testid="export-status"]').text()).toContain('idle')
    expect(wrapper.find('[data-testid="export-file"]').exists()).toBe(false)
  })

  it('queueing with ready shots moves to queued and emits the ready shot ids', async () => {
    const wrapper = mountCanvas({ initialNodes: seedNodes(), initialLinks: [] })
    await wrapper.find('[data-testid="export-queue-btn"]').trigger('click')
    expect(wrapper.find('[data-testid="export-status"]').text()).toContain('queued')
    expect(wrapper.emitted('export-requested')).toEqual([[{ readyShotIds: ['shot-1', 'shot-2'] }]])
  })

  it('queueing with no ready shots fails honestly instead of pretending to export', async () => {
    const nodes = seedNodes().map((n) => ({ ...n, status: 'draft' as const, assets: [] as string[] }))
    const wrapper = mountCanvas({ initialNodes: nodes, initialLinks: [] })
    await wrapper.find('[data-testid="export-queue-btn"]').trigger('click')
    expect(wrapper.find('[data-testid="export-status"]').text()).toContain('failed')
    expect(wrapper.find('[data-testid="export-error"]').text()).toContain('Nothing ready to export')
    expect(wrapper.emitted('export-requested')).toBeUndefined()
  })

  it('ready requires a real file name — setExportStatus("ready") without one is ignored', () => {
    const wrapper = mountCanvas({ initialNodes: seedNodes(), initialLinks: [] })
    const vm = wrapper.vm as unknown as {
      setExportStatus: (s: string, f?: string | null) => void
      markExportReady: (f: string) => void
      exportState: { status: string; fileName: string | null }
    }
    vm.setExportStatus('generating')
    expect(vm.exportState.status).toBe('generating')
    vm.setExportStatus('ready')
    expect(vm.exportState.status).toBe('generating')
    vm.markExportReady('marguerite-cut-01.mp4')
    expect(vm.exportState.status).toBe('ready')
    expect(vm.exportState.fileName).toBe('marguerite-cut-01.mp4')
  })

  it('failure is reported with an error and no file', async () => {
    const wrapper = mountCanvas({ initialNodes: seedNodes(), initialLinks: [] })
    await wrapper.find('[data-testid="export-fail-btn"]').trigger('click')
    expect(wrapper.find('[data-testid="export-status"]').text()).toContain('failed')
    expect(wrapper.find('[data-testid="export-error"]').text()).toContain('no output was produced')
    expect(wrapper.find('[data-testid="export-file"]').exists()).toBe(false)
  })
})

describe('VideoCanvas — timecodes', () => {
  it('formats durations as mm:ss', () => {
    const wrapper = mountCanvas({ initialNodes: seedNodes(), initialLinks: [] })
    const vm = wrapper.vm as unknown as { formatTimecode: (s: number) => string }
    expect(vm.formatTimecode(0)).toBe('00:00')
    expect(vm.formatTimecode(65)).toBe('01:05')
    expect(vm.formatTimecode(599)).toBe('09:59')
  })
})
