// @vitest-environment happy-dom
/**
 * VideoCanvas.test.ts — 三方合并后 VideoCanvas.vue 的测试（37 项源测试 + 2 项合并新增 = 39 项）。
 *
 * 来源：
 * - A 批 VideoCanvas.test.ts（25 项）：基线行为 + A6 project-changed。helper 重命名为
 *   mountCanvasA / seedNodesA，其余逐字保留。
 * - 设计版 tests/video.test.ts（8 项）：状态栏 / 微光 / 故事板复制。helper 与类型重命名为
 *   mountCanvasDesign / CanvasVmDesign；唯一改动：raw 源码导入路径由
 *   '../webui/src/components/marguerite/VideoCanvas.vue?raw' 改为 './VideoCanvas.vue?raw'
 *   （合并测试与组件同目录，路径本身变了，断言内容不变）。
 * - 生成版 VideoCanvas.video-gen.test.ts（4 项）：markNodeGenerating。helper 与类型重命名为
 *   mountCanvasGen / nodeStatusGen / CanvasVmGen，其余逐字保留。
 *
 * 合并后新增（§M）：2 项，证明此前三路各自缺失、合并后才同时成立的契约。
 *
 * 改过的断言：除上述 raw 导入路径外，无。 三份源测试的断言一字未动。
 */
import { describe, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import i18n from '@/i18n'
import zhHans from '@/locales/zh-Hans.json'
import VideoCanvas from './VideoCanvas.vue'
import type { VideoNode } from './VideoCanvas.vue'

type CanvasVmMerged = {
  nodes: Array<{ id: string; kind: string; status: string }>
  character: { locked: boolean; turnarounds: Record<string, string | null> }
  markNodeGenerating(id: string): void
  markNodeReady(id: string, assets: string[]): void
  markNodeFailed(id: string): void
  requestGeneration(id: string): void
  regenerateShot(id: string): unknown
}

function mountCanvasA(props: Record<string, unknown> = {}) {
  return mount(VideoCanvas, {
    props: { projectTitle: 'Test project', ...props },
    global: { plugins: [i18n] },
  })
}

/** Minimal seed that mirrors the component's own seed shape. */
function seedNodesA(): VideoNode[] {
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
    const wrapper = mountCanvasA({ initialNodes: seedNodesA(), initialLinks: [] })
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
    const wrapper = mountCanvasA({ initialNodes: seedNodesA(), initialLinks: [] })
    const vm = wrapper.vm as unknown as {
      createLink: (from: string, to: string) => unknown
      links: unknown[]
    }
    expect(vm.createLink('shot-1', 'shot-1')).toBeNull()
    expect(vm.links).toHaveLength(0)
  })

  it('does not duplicate an existing link', () => {
    const wrapper = mountCanvasA({
      initialNodes: seedNodesA(),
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
    const wrapper = mountCanvasA({
      initialNodes: seedNodesA(),
      initialLinks: [{ id: 'link-1', from: 'script-1', to: 'shot-1' }],
    })
    expect(wrapper.findAll('[data-testid="edges-svg"] path')).toHaveLength(1)
  })

  it('click-to-connect: connect button arms linking, clicking a target creates the link', async () => {
    const wrapper = mountCanvasA({ initialNodes: seedNodesA(), initialLinks: [] })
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
    const wrapper = mountCanvasA({
      initialNodes: seedNodesA(),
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
    const wrapper = mountCanvasA({ initialNodes: seedNodesA(), initialLinks: [] })
    expect(wrapper.find('[data-testid="regenerate-shot-1-btn"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="regenerate-shot-2-btn"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="regenerate-script-1-btn"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="regenerate-audio-1-btn"]').exists()).toBe(false)
  })

  it('regenerateShot on a non-shot node is a no-op', () => {
    const wrapper = mountCanvasA({ initialNodes: seedNodesA(), initialLinks: [] })
    const vm = wrapper.vm as unknown as {
      regenerateShot: (id: string) => unknown
      nodes: VideoNode[]
    }
    expect(vm.regenerateShot('script-1')).toBeNull()
    expect(vm.nodes.find((n) => n.id === 'script-1')!.status).toBe('ready')
  })

  it('requesting generation marks only that node generating and emits — it invents no assets', () => {
    const wrapper = mountCanvasA({ initialNodes: seedNodesA(), initialLinks: [] })
    const vm = wrapper.vm as unknown as {
      regenerateShot: (id: string) => unknown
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
    const wrapper = mountCanvasA({ initialNodes: seedNodesA(), initialLinks: [] })
    const panels = wrapper.findAll('[data-testid^="storyboard-panel-"]')
    expect(panels).toHaveLength(2)
    expect(panels[0].text()).toContain('Shot 1')
    expect(panels[0].text()).toContain('Wide')
    expect(panels[0].text()).toContain('00:04')
    expect(panels[0].text()).toContain('ready')
    expect(panels[1].text()).toContain('00:05')
  })

  it('clicking a storyboard panel focuses its node', async () => {
    const wrapper = mountCanvasA({ initialNodes: seedNodesA(), initialLinks: [] })
    await wrapper.find('[data-testid="storyboard-panel-shot-2"]').trigger('click')
    const vm = wrapper.vm as unknown as { focusedNodeId: string | null }
    expect(vm.focusedNodeId).toBe('shot-2')
    expect(wrapper.find('[data-testid="node-shot-2"]').classes()).toContain('is-focused')
    expect(wrapper.find('[data-testid="storyboard-panel-shot-2"]').classes()).toContain('is-focused')
    expect(wrapper.emitted('node-focus')).toEqual([[{ nodeId: 'shot-2' }]])
  })

  it('storyboard total timecode is the sum of shot durations', () => {
    const wrapper = mountCanvasA({ initialNodes: seedNodesA(), initialLinks: [] })
    expect(wrapper.find('[data-testid="storyboard"]').text()).toContain('00:09')
  })
})

describe('VideoCanvas — timeline', () => {
  it('renders video, audio and subtitle tracks with clips', () => {
    const wrapper = mountCanvasA({ initialNodes: seedNodesA(), initialLinks: [] })
    expect(wrapper.find('[data-testid="track-video"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="track-audio"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="track-subtitles"]').exists()).toBe(true)
    expect(wrapper.findAll('[data-testid^="clip-"]')).not.toHaveLength(0)
    expect(wrapper.find('[data-testid="playhead"]').exists()).toBe(true)
  })

  it('shows trim handles on clips (visual only)', () => {
    const wrapper = mountCanvasA({ initialNodes: seedNodesA(), initialLinks: [] })
    expect(wrapper.find('.vc-trim--left').exists()).toBe(true)
    expect(wrapper.find('.vc-trim--right').exists()).toBe(true)
  })
})

describe('VideoCanvas — character sheet', () => {
  it('starts unlocked with empty turnaround slots', () => {
    const wrapper = mountCanvasA()
    for (const slot of ['front', 'side', 'back']) {
      expect(wrapper.find(`[data-testid="turnaround-${slot}"]`).text()).toContain('No reference yet')
    }
    expect(wrapper.find('[data-testid="character-lock-note"]').exists()).toBe(false)
  })

  it('locking the reference blocks turnaround changes', async () => {
    const wrapper = mountCanvasA()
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
    const wrapper = mountCanvasA({ initialNodes: seedNodesA(), initialLinks: [] })
    expect(wrapper.find('[data-testid="export-status"]').text()).toContain('idle')
    expect(wrapper.find('[data-testid="export-file"]').exists()).toBe(false)
  })

  it('queueing with ready shots moves to queued and emits the ready shot ids', async () => {
    const wrapper = mountCanvasA({ initialNodes: seedNodesA(), initialLinks: [] })
    await wrapper.find('[data-testid="export-queue-btn"]').trigger('click')
    expect(wrapper.find('[data-testid="export-status"]').text()).toContain('queued')
    expect(wrapper.emitted('export-requested')).toEqual([[{ readyShotIds: ['shot-1', 'shot-2'] }]])
  })

  it('queueing with no ready shots fails honestly instead of pretending to export', async () => {
    const nodes = seedNodesA().map((n) => ({ ...n, status: 'draft' as const, assets: [] as string[] }))
    const wrapper = mountCanvasA({ initialNodes: nodes, initialLinks: [] })
    await wrapper.find('[data-testid="export-queue-btn"]').trigger('click')
    expect(wrapper.find('[data-testid="export-status"]').text()).toContain('failed')
    expect(wrapper.find('[data-testid="export-error"]').text()).toContain('Nothing ready to export')
    expect(wrapper.emitted('export-requested')).toBeUndefined()
  })

  it('ready requires a real file name — setExportStatus("ready") without one is ignored', () => {
    const wrapper = mountCanvasA({ initialNodes: seedNodesA(), initialLinks: [] })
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
    const wrapper = mountCanvasA({ initialNodes: seedNodesA(), initialLinks: [] })
    await wrapper.find('[data-testid="export-fail-btn"]').trigger('click')
    expect(wrapper.find('[data-testid="export-status"]').text()).toContain('failed')
    expect(wrapper.find('[data-testid="export-error"]').text()).toContain('no output was produced')
    expect(wrapper.find('[data-testid="export-file"]').exists()).toBe(false)
  })
})

describe('VideoCanvas — timecodes', () => {
  it('formats durations as mm:ss', () => {
    const wrapper = mountCanvasA({ initialNodes: seedNodesA(), initialLinks: [] })
    const vm = wrapper.vm as unknown as { formatTimecode: (s: number) => string }
    expect(vm.formatTimecode(0)).toBe('00:00')
    expect(vm.formatTimecode(65)).toBe('01:05')
    expect(vm.formatTimecode(599)).toBe('09:59')
  })
})

describe('VideoCanvas — project-changed (host persistence)', () => {
  it('does not emit on mount: the seed / restored project must not overwrite storage', async () => {
    const wrapper = mountCanvasA({ initialNodes: seedNodesA(), initialLinks: [] })
    await wrapper.vm.$nextTick()
    expect(wrapper.emitted('project-changed')).toBeUndefined()
  })

  it('emits a plain snapshot when a link is created', async () => {
    const wrapper = mountCanvasA({ initialNodes: seedNodesA(), initialLinks: [] })
    const vm = wrapper.vm as unknown as {
      createLink: (from: string, to: string) => unknown
    }
    vm.createLink('script-1', 'shot-1')
    await wrapper.vm.$nextTick()
    const emitted = wrapper.emitted('project-changed')
    expect(emitted).toHaveLength(1)
    const payload = emitted![0][0] as { nodes: unknown[]; links: Array<{ from: string; to: string }> }
    expect(payload.nodes).toHaveLength(5)
    expect(payload.links).toHaveLength(1)
    expect(payload.links[0]).toMatchObject({ from: 'script-1', to: 'shot-1' })
  })

  it('emits when a node is added', async () => {
    const wrapper = mountCanvasA({ initialNodes: seedNodesA(), initialLinks: [] })
    const vm = wrapper.vm as unknown as {
      addNode: (kind: string) => unknown
      nodes: unknown[]
    }
    vm.addNode('shot')
    await wrapper.vm.$nextTick()
    const emitted = wrapper.emitted('project-changed')
    expect(emitted).toHaveLength(1)
    const payload = emitted![0][0] as { nodes: unknown[]; links: unknown[] }
    expect(payload.nodes).toHaveLength(6)
    expect(payload.links).toHaveLength(0)
  })
})

type CanvasVmDesign = {
  requestGeneration: (id: string) => void
  regenerateShot: (id: string) => unknown
  markNodeReady: (id: string, assets: string[]) => void
  toggleSteps: () => void
  copyStep: (id: string) => void
  showSteps: boolean
  copiedStepId: string | null
  copyFailedId: string | null
  generationStatus: string
}

function mountCanvasDesign() {
  return mount(VideoCanvas, {
    props: { projectTitle: 'Test project' },
    global: { plugins: [i18n] },
  })
}

describe('VideoCanvas — generation status (ref #2)', () => {
  it('status line is the single outlet: ready count by default', () => {
    const w = mountCanvasDesign()
    const status = w.find('[data-testid="generation-status"]')
    expect(status.exists()).toBe(true)
    expect(status.text()).toContain('已就绪 0 / 2 镜')
    expect(w.find('[data-testid="generation-steps"]').exists()).toBe(false)
  })

  it('requesting generation names the shot and shows a shimmer placeholder', async () => {
    const w = mountCanvasDesign()
    const vm = w.vm as unknown as CanvasVmDesign
    vm.requestGeneration('node-shot-1')
    await w.vm.$nextTick()
    expect(vm.generationStatus).toContain('正在生成第 1 镜')
    expect(w.find('[data-testid="generation-status"]').text()).toContain('正在生成第 1 镜')
    expect(w.find('[data-testid="node-shimmer-node-shot-1"]').exists()).toBe(true)
    // The other shot is untouched: no shimmer there.
    expect(w.find('[data-testid="node-shimmer-node-shot-2"]').exists()).toBe(false)
    expect(w.emitted('request-generation')).toBeTruthy()
    // Host reports back: shimmer goes away, status becomes ready.
    vm.markNodeReady('node-shot-1', ['shot-01 frame'])
    await w.vm.$nextTick()
    expect(w.find('[data-testid="node-shimmer-node-shot-1"]').exists()).toBe(false)
    expect(vm.generationStatus).toContain('已就绪 1 / 2 镜')
  })

  it('status expands to the step list; clicking a step focuses the node', async () => {
    const w = mountCanvasDesign()
    const vm = w.vm as unknown as CanvasVmDesign
    vm.toggleSteps()
    await w.vm.$nextTick()
    const steps = w.find('[data-testid="generation-steps"]')
    expect(steps.exists()).toBe(true)
    const items = steps.findAll('[data-testid^="generation-step-"]')
    expect(items).toHaveLength(2)
    expect(items[0].text()).toContain('Shot 1')
    await items[1].trigger('click')
    expect(w.emitted('node-focus')).toBeTruthy()
    expect(w.emitted('node-focus')![0]).toEqual([{ nodeId: 'node-shot-2' }])
  })
})

describe('VideoCanvas — trajectory cards (ref §5.2)', () => {
  it('storyboard panels show step numbers and a copy action', () => {
    i18n.global.setLocaleMessage('zh-Hans', zhHans)
    i18n.global.locale.value = 'zh-Hans'
    const w = mountCanvasDesign()
    const panel = w.find('[data-testid="storyboard-panel-node-shot-1"]')
    expect(panel.exists()).toBe(true)
    expect(panel.text()).toContain('第 1 / 2 步')
    expect(w.find('[data-testid="copy-step-node-shot-1-btn"]').exists()).toBe(true)
  })

  it('copy without a clipboard honestly reports unavailable (jsdom has none)', async () => {
    const w = mountCanvasDesign()
    const vm = w.vm as unknown as CanvasVmDesign
    // happy-dom ships a navigator.clipboard, jsdom does not. Remove it so the
    // "clipboard unavailable" fallback is actually the branch under test.
    Object.defineProperty(navigator, 'clipboard', { value: undefined, configurable: true })
    expect((navigator as unknown as { clipboard?: unknown }).clipboard).toBeUndefined()
    vm.copyStep('node-shot-1')
    await w.vm.$nextTick()
    expect(vm.copyFailedId).toBe('node-shot-1')
    expect(vm.copiedStepId).toBeNull()
    expect(w.find('[data-testid="copy-step-node-shot-1-btn"]').text()).toContain('剪贴板不可用')
  })

  it('clicking a storyboard panel still focuses its node', async () => {
    const w = mountCanvasDesign()
    await w.find('[data-testid="storyboard-panel-node-shot-2"]').trigger('click')
    expect(w.emitted('node-focus')).toBeTruthy()
  })
})

describe('VideoCanvas — unchanged honest behaviour', () => {
  it('regenerating one shot touches only that shot', async () => {
    const w = mountCanvasDesign()
    const vm = w.vm as unknown as CanvasVmDesign
    vm.markNodeReady('node-shot-1', ['a'])
    vm.markNodeReady('node-shot-2', ['b'])
    vm.regenerateShot('node-shot-1')
    await w.vm.$nextTick()
    const shot1 = w.find('[data-testid="node-status-node-shot-1"]')
    const shot2 = w.find('[data-testid="node-status-node-shot-2"]')
    expect(shot1.text()).toBe('draft')
    expect(shot2.text()).toBe('ready')
    expect(w.emitted('regenerate-requested')).toBeTruthy()
  })

  it('header is a scrim, not a decorative gradient (source check)', async () => {
    const raw = await import('./VideoCanvas.vue?raw')
    expect(raw.default).not.toContain('linear-gradient(180deg, #1a1712')
    expect(raw.default).toContain('backdrop-filter: blur(20px)')
  })
})

type CanvasVmGen = {
  markNodeGenerating(id: string): void
  markNodeReady(id: string, assets: string[]): void
  markNodeFailed(id: string): void
  requestGeneration(id: string): void
  regenerateShot(id: string): unknown
  nodes: Array<{ id: string; status: string; assets: string[] }>
}

function mountCanvasGen() {
  return mount(VideoCanvas, { attachTo: document.body, global: { plugins: [i18n] } })
}

function nodeStatusGen(wrapper: ReturnType<typeof mountCanvasGen>, id: string) {
  return wrapper.find(`[data-testid="node-status-${id}"]`).text()
}

describe('VideoCanvas — markNodeGenerating（本次新增）', () => {
  it('markNodeGenerating 把节点标为 generating（重生成期间不再看起来空闲）', async () => {
    const wrapper = mountCanvasGen()
    const vm = wrapper.vm as unknown as CanvasVmGen
    expect(nodeStatusGen(wrapper, 'node-shot-1')).toBe('draft')
    vm.markNodeGenerating('node-shot-1')
    await wrapper.vm.$nextTick()
    expect(nodeStatusGen(wrapper, 'node-shot-1')).toBe('generating')
  })

  it('markNodeGenerating 对不存在的节点静默忽略，不抛错', () => {
    const wrapper = mountCanvasGen()
    const vm = wrapper.vm as unknown as CanvasVmGen
    expect(() => vm.markNodeGenerating('no-such-node')).not.toThrow()
  })

  it('Generate 仍只 emit request-generation、节点变 generating；host 回调 markNodeReady 后变 ready', async () => {
    const wrapper = mountCanvasGen()
    const vm = wrapper.vm as unknown as CanvasVmGen
    await wrapper.find('[data-testid="generate-node-character-1-btn"]').trigger('click')
    expect(wrapper.emitted('request-generation')).toBeTruthy()
    expect(wrapper.emitted('request-generation')?.[0]).toEqual([
      { nodeId: 'node-character-1', kind: 'character', prompt: expect.any(String) },
    ])
    expect(nodeStatusGen(wrapper, 'node-character-1')).toBe('generating')
    vm.markNodeReady('node-character-1', ['character-front.png'])
    await wrapper.vm.$nextTick()
    expect(nodeStatusGen(wrapper, 'node-character-1')).toBe('ready')
    expect(wrapper.find('[data-testid="node-assets-node-character-1"]').text()).toContain('character-front.png')
  })

  it('Regenerate this shot：节点重置为 draft、assets 清空、emit 后 host 可标回 generating', async () => {
    const wrapper = mountCanvasGen()
    const vm = wrapper.vm as unknown as CanvasVmGen
    vm.markNodeReady('node-shot-1', ['shot-1.png'])
    await wrapper.vm.$nextTick()
    expect(nodeStatusGen(wrapper, 'node-shot-1')).toBe('ready')
    await wrapper.find('[data-testid="regenerate-node-shot-1-btn"]').trigger('click')
    expect(wrapper.emitted('regenerate-requested')).toBeTruthy()
    expect(wrapper.emitted('regenerate-requested')?.[0]).toEqual([{ nodeId: 'node-shot-1' }])
    expect(nodeStatusGen(wrapper, 'node-shot-1')).toBe('draft')
    expect(wrapper.find('[data-testid="node-assets-node-shot-1"]').text()).toContain('No assets yet')
    // host 侧（useVideoGeneration）此时调 markNodeGenerating：
    vm.markNodeGenerating('node-shot-1')
    await wrapper.vm.$nextTick()
    expect(nodeStatusGen(wrapper, 'node-shot-1')).toBe('generating')
  })
})

describe('VideoCanvas — 合并契约（ModesView 三方合并版的全部约定）', () => {
  it('暴露合并版 ModesView + useVideoGeneration 需要的全部接口', () => {
    const wrapper = mount(VideoCanvas, {
    props: { projectTitle: 'Test project' },
    global: { plugins: [i18n] },
  })
    const vm = wrapper.vm as unknown as CanvasVmMerged
    // props：initialNodes / initialLinks 由 A 批与生成版测试覆盖；这里只验 expose 面。
    expect(Array.isArray(vm.nodes)).toBe(true)
    expect(vm.nodes.length).toBeGreaterThan(0)
    expect(typeof vm.markNodeGenerating).toBe('function')
    expect(typeof vm.markNodeReady).toBe('function')
    expect(typeof vm.markNodeFailed).toBe('function')
    expect(vm.character).toBeTruthy()
    expect(vm.character.turnarounds).toBeTruthy()
  })

  it('重生成路径：regenerate → markNodeGenerating → 状态 generating 且发 project-changed、状态栏跟进', async () => {
    const wrapper = mount(VideoCanvas, {
    props: { projectTitle: 'Test project' },
    global: { plugins: [i18n] },
  })
    const vm = wrapper.vm as unknown as CanvasVmMerged
    vm.markNodeReady('node-shot-1', ['shot-1.png'])
    await wrapper.vm.$nextTick()
    expect(wrapper.find('[data-testid="node-status-node-shot-1"]').text()).toBe('ready')
    // regenerate：节点回 draft（A 批行为），host 随即标回 generating（生成版行为）。
    vm.regenerateShot('node-shot-1')
    vm.markNodeGenerating('node-shot-1')
    await wrapper.vm.$nextTick()
    expect(wrapper.find('[data-testid="node-status-node-shot-1"]').text()).toBe('generating')
    // 状态栏（设计版）跟进为“正在生成第 1 镜”。
    expect(wrapper.find('[data-testid="generation-status"]').text()).toContain('正在生成第 1 镜')
    // 微光占位（设计版）出现。
    expect(wrapper.find('[data-testid="node-shimmer-node-shot-1"]').exists()).toBe(true)
    // project-changed（A6）因节点状态变化而发出——持久化在重生成期间不断链。
    expect(wrapper.emitted('project-changed')).toBeTruthy()
  })
})
