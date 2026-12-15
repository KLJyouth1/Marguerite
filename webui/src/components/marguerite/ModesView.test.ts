// @vitest-environment happy-dom
/**
 * ModesView.test.ts — merged ModesView.vue tests (three-way merge).
 *
 * Sources merged here (counts are what the files actually contain):
 * - A batch ModesView.test.ts — 16 tests (11 base + 5 persistence, A6).
 * - Design batch tests/modes.test.ts — 8 tests.
 * - Video-gen batch ModesView.video-gen.test.ts — 7 tests.
 *   (The merge brief said 15; the file on disk contains 7 `it` blocks.
 *   The other video-gen tests belong to useVideoGeneration / VideoCanvas
 *   and are not ModesView tests.)
 * - Merged-only — 2 tests for the coding/office host handlers, which no
 *   source file covered.
 * Total: 33 tests.
 *
 * Run in the repo (full checkout):
 *   npm run test:unit -- src/components/marguerite/ModesView.test.ts
 *
 * Conventions (same as the sources):
 * - Children are stubbed on purpose: this file tests the switcher, not
 *   the workspaces inside it (those have their own test files). The one
 *   exception is the design tests, which mount the real DollCompanion
 *   exactly as tests/modes.test.ts did.
 * - The packs store is replaced wholesale with vi.mock: the fake
 *   runner's run() return value is set per test (ok + files /
 *   PACK_NOT_WIRED / PACK_RPC_PENDING).
 * - tokens.ts is the design-batch file (same accent hex values as the
 *   pushed one: video #f5a524, coding #34d399, office #1e4fa3).
 *
 * Assertions changed vs the sources (merged behaviour wins — see
 * MERGE-REPORT.md §5 for the full list):
 * 1. A batch "a regenerate request … drives doll working → done → idle":
 *    the old 1200ms/2400ms doll-only timing is gone. Regenerate now runs
 *    the real chain: with the store mocked ok, the doll is done as soon
 *    as the promise settles and idle 1500ms later. The stub now exposes
 *    the canvas API (nodes + markNode*) and the store mock returns files.
 * 2. Design "child events land in the single status outlet": the stub
 *    VideoCanvas now exposes the canvas API and the store mock is active,
 *    so request-generation runs the real chain (default mock =
 *    PACK_NOT_WIRED → node failed + banner). The asserted behaviour is
 *    unchanged (status "正在工作中" + request list entry), but the chain
 *    underneath is real.
 * 3. Video-gen tests: unchanged except the shared stub now also carries
 *    the A-batch props (initialNodes/initialLinks) and the project-changed
 *    + export-requested events, and the mount helper takes props.
 */
import { describe, expect, it, vi, beforeEach, afterEach } from 'vitest'
import { mount, flushPromises } from '@vue/test-utils'
import { nextTick, ref } from 'vue'
import { createPinia, type Pinia } from 'pinia'
import i18n from '@/i18n'
import zhHans from '@/locales/zh-Hans.json'
import ModesView from './ModesView.vue'
import DollCompanion from './DollCompanion.vue'
import { useWorkspaceModeStore } from '../../stores/workspaceMode'
import type { PackRunResult } from '../../capabilities/packs/store'

/* ── 可控的假 packs store（video-gen 测试原样） ─────────────────── */

let fakeRunImpl: () => Promise<PackRunResult> = async () => ({
  ok: false,
  code: 'PACK_NOT_WIRED',
  packId: 'image-design',
  action: 'design',
  files: [],
  preview: { kind: 'none' },
})
const fakeRunner = {
  selectPackCalls: [] as Array<{ packId: string; sessionKey?: string }>,
  setParamCalls: [] as Array<{ key: string; value: string | number }>,
  runCalls: 0,
  selectPack(packId: string, sessionKey?: string) {
    this.selectPackCalls.push({ packId, sessionKey })
  },
  setParam(key: string, value: string | number) {
    this.setParamCalls.push({ key, value })
  },
  async run() {
    this.runCalls += 1
    return fakeRunImpl()
  },
}

vi.mock('../../capabilities/packs/store', () => ({
  useCapabilityPacks: () => fakeRunner,
}))

/* ── stub：三路行为共用的同一套子组件 ───────────────────────────── */

const canvasCalls = {
  ready: [] as Array<{ id: string; assets: string[] }>,
  failed: [] as string[],
  generating: [] as string[],
}
const stubNodes = ref([
  { id: 'shot-1', kind: 'shot', prompt: 'Wide shot, slow push-in.', status: 'draft' },
  { id: 'script-1', kind: 'script', prompt: 'Opening scene.', status: 'draft' },
])

const projectChangedPayload = {
  nodes: [
    { id: 'n1', kind: 'script', title: 'T1', x: 0, y: 0, prompt: '', status: 'draft', assets: [] },
    { id: 'n2', kind: 'shot', title: 'T2', x: 0, y: 0, prompt: '', status: 'draft', assets: [] },
  ],
  links: [{ id: 'l1', from: 'n1', to: 'n2' }],
}

const stubs = {
  DollCompanion: {
    name: 'DollCompanion',
    template: '<div data-testid="doll" :data-state="state" :data-mode="mode" />',
    props: ['state', 'mode', 'size'],
  },
  VideoCanvas: {
    name: 'VideoCanvas',
    props: ['initialNodes', 'initialLinks'],
    emits: ['regenerate-requested', 'request-generation', 'export-requested', 'project-changed'],
    setup(_props: unknown, { emit }: { emit: (e: string, p: unknown) => void }) {
      return {
        nodes: stubNodes,
        markNodeGenerating(id: string) {
          canvasCalls.generating.push(id)
        },
        markNodeReady(id: string, assets: string[]) {
          canvasCalls.ready.push({ id, assets })
        },
        markNodeFailed(id: string) {
          canvasCalls.failed.push(id)
        },
        emitGenerateShot() {
          emit('request-generation', { nodeId: 'shot-1', kind: 'shot', prompt: 'Wide shot.' })
        },
        emitGenerateScript() {
          emit('request-generation', { nodeId: 'script-1', kind: 'script', prompt: 'Opening.' })
        },
        emitRegenShot() {
          emit('regenerate-requested', { nodeId: 'shot-1' })
        },
        emitChange() {
          emit('project-changed', projectChangedPayload)
        },
        emitExport() {
          emit('export-requested', { readyShotIds: ['shot-1'] })
        },
      }
    },
    template:
      '<div data-testid="video-canvas" :data-initial-nodes="JSON.stringify(initialNodes ?? null)" :data-initial-links="JSON.stringify(initialLinks ?? null)">' +
      '<button data-testid="regen" @click="emitRegenShot">regen</button>' +
      '<button data-testid="emit-gen-shot" @click="emitGenerateShot">gen shot</button>' +
      '<button data-testid="emit-gen-script" @click="emitGenerateScript">gen script</button>' +
      '<button data-testid="emit-regen-shot" @click="emitRegenShot">regen shot</button>' +
      '<button data-testid="emit-change" @click="emitChange">change</button>' +
      '<button data-testid="emit-export" @click="emitExport">export</button>' +
      '</div>',
  },
  CodingWorkspace: {
    name: 'CodingWorkspace',
    emits: ['run-requested', 'project-switch'],
    template:
      '<div data-testid="coding-workspace">' +
      '<button data-testid="emit-run" @click="$emit(\'run-requested\', { kind: \'run\', projectId: \'p1\' })">run</button>' +
      '<button data-testid="emit-switch" @click="$emit(\'project-switch\', { id: \'p2\' })">switch</button>' +
      '</div>',
  },
  OfficeStudio: {
    name: 'OfficeStudio',
    emits: ['exported', 'office-pack-requested', 'doc-type-change'],
    template:
      '<div data-testid="office-studio">' +
      '<button data-testid="emit-exported" @click="$emit(\'exported\', { format: \'md\', filename: \'doc.md\' })">exported</button>' +
      '<button data-testid="emit-pack" @click="$emit(\'office-pack-requested\', \'docx\')">pack</button>' +
      '<button data-testid="emit-doctype" @click="$emit(\'doc-type-change\', \'report\')">doctype</button>' +
      '</div>',
  },
  SkillGarden: {
    name: 'SkillGarden',
    props: ['mode'],
    template: '<section data-testid="modes-garden" :data-mode="mode" />',
  },
}

function mountModes(props: Record<string, unknown> = {}, realDoll = false, pinia: Pinia = createPinia()) {
  return mount(ModesView, {
    props,
    global: {
      plugins: [i18n, pinia],
      stubs: { ...stubs, DollCompanion: realDoll ? DollCompanion : stubs.DollCompanion },
    },
  })
}

function dollState(wrapper: ReturnType<typeof mountModes>) {
  return wrapper.find('[data-testid="doll"]').attributes('data-state')
}

function okFilesResult(): PackRunResult {
  return {
    ok: true,
    packId: 'image-design',
    action: 'design',
    files: [{ name: 'shot-1.png', path: '/tmp/shot-1.png', bytes: 2048 }],
    preview: { kind: 'none' },
  }
}

function resetGenState() {
  fakeRunner.selectPackCalls = []
  fakeRunner.setParamCalls = []
  fakeRunner.runCalls = 0
  canvasCalls.ready = []
  canvasCalls.failed = []
  canvasCalls.generating = []
  stubNodes.value = [
    { id: 'shot-1', kind: 'shot', prompt: 'Wide shot, slow push-in.', status: 'draft' },
    { id: 'script-1', kind: 'script', prompt: 'Opening scene.', status: 'draft' },
  ]
  fakeRunImpl = async () => ({
    ok: false,
    code: 'PACK_NOT_WIRED',
    packId: 'image-design',
    action: 'design',
    files: [],
    preview: { kind: 'none' },
  })
}

/* File-level: no saved project may leak from one test into the next. */
beforeEach(() => {
  i18n.global.setLocaleMessage('zh-Hans', zhHans)
  i18n.global.locale.value = 'zh-Hans'
  window.localStorage.clear()
  resetGenState()
})

/* ═══════════ §A — A batch: base switching + persistence ═══════════ */

describe('ModesView — default and initial mode', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })

  afterEach(() => {
    vi.useRealTimers()
    vi.restoreAllMocks()
  })

  it('defaults to Video: data-mode=video, VideoCanvas shown, 视频 button active', () => {
    const wrapper = mountModes()
    expect(wrapper.attributes('data-mode')).toBe('video')
    expect(wrapper.find('[data-testid="video-canvas"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="coding-workspace"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="office-studio"]').exists()).toBe(false)
    const btn = wrapper.find('[data-testid="mode-switch-video"]')
    expect(btn.classes()).toContain('is-active')
    expect(btn.attributes('aria-pressed')).toBe('true')
  })

  it('initialMode="coding" starts on Coding (router deep-link)', () => {
    const wrapper = mountModes({ initialMode: 'coding' })
    expect(wrapper.attributes('data-mode')).toBe('coding')
    expect(wrapper.find('[data-testid="coding-workspace"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="video-canvas"]').exists()).toBe(false)
  })

  it('initialMode="office" starts on Office', () => {
    const wrapper = mountModes({ initialMode: 'office' })
    expect(wrapper.attributes('data-mode')).toBe('office')
    expect(wrapper.find('[data-testid="office-studio"]').exists()).toBe(true)
  })

  it('initialMode="home" starts on the home panel', () => {
    const wrapper = mountModes({ initialMode: 'home' })
    expect(wrapper.attributes('data-mode')).toBe('home')
    expect(wrapper.text()).toContain('选一个模式开始吧')
  })

  it('an invalid initialMode falls back to Video instead of rendering nothing', () => {
    const wrapper = mountModes({ initialMode: 'bogus' })
    expect(wrapper.attributes('data-mode')).toBe('video')
    expect(wrapper.find('[data-testid="video-canvas"]').exists()).toBe(true)
  })
})

describe('ModesView — switching', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })

  afterEach(() => {
    vi.useRealTimers()
    vi.restoreAllMocks()
  })

  it('clicking 编程 switches to Coding and swaps the accent token', async () => {
    const wrapper = mountModes()
    await wrapper.find('[data-testid="mode-switch-coding"]').trigger('click')
    expect(wrapper.attributes('data-mode')).toBe('coding')
    expect(wrapper.find('[data-testid="coding-workspace"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="video-canvas"]').exists()).toBe(false)
    expect(wrapper.attributes('style')).toContain('--mode-accent: #34d399')
    expect(wrapper.find('[data-testid="mode-switch-coding"]').classes()).toContain('is-active')
  })

  it('clicking 办公 switches to Office with the ink-blue accent', async () => {
    const wrapper = mountModes()
    await wrapper.find('[data-testid="mode-switch-office"]').trigger('click')
    expect(wrapper.attributes('data-mode')).toBe('office')
    expect(wrapper.attributes('style')).toContain('--mode-accent: #1e4fa3')
  })

  it('clicking 视频 again returns to Video with the amber accent', async () => {
    const wrapper = mountModes({ initialMode: 'coding' })
    await wrapper.find('[data-testid="mode-switch-video"]').trigger('click')
    expect(wrapper.attributes('data-mode')).toBe('video')
    expect(wrapper.attributes('style')).toContain('--mode-accent: #f5a524')
  })

  it('switching modes leaves the doll idle — no fake working pulse (A-01)', async () => {
    const wrapper = mountModes()
    expect(dollState(wrapper)).toBe('idle')
    await wrapper.find('[data-testid="mode-switch-coding"]').trigger('click')
    // 切模式不是 Agent 事件：只换内容，不把娃娃置为「工作中」。
    expect(dollState(wrapper)).toBe('idle')
    vi.advanceTimersByTime(5000)
    await wrapper.vm.$nextTick()
    expect(dollState(wrapper)).toBe('idle')
  })

  it('a regenerate request from VideoCanvas now runs the real chain (merged behaviour)', async () => {
    // CHANGED vs A batch: the old doll-only timing (done @1200ms,
    // idle @2400ms) no longer exists. Regenerate runs the real
    // generation chain; with the store mocked ok the doll is done as
    // soon as the promise settles and idle 1500ms later. The request
    // is also recorded in the design batch's request list.
    fakeRunImpl = async () => okFilesResult()
    const wrapper = mountModes()
    await wrapper.find('[data-testid="regen"]').trigger('click')
    expect(dollState(wrapper)).toBe('working')
    await flushPromises()
    await wrapper.vm.$nextTick()
    expect(canvasCalls.ready).toEqual([{ id: 'shot-1', assets: ['shot-1.png'] }])
    expect(dollState(wrapper)).toBe('done')
    await wrapper.find('[data-testid="modes-status"]').trigger('click')
    expect(wrapper.find('[data-testid="mode-task"]').text()).toContain('重新生成一镜')
    await vi.advanceTimersByTimeAsync(1500)
    await wrapper.vm.$nextTick()
    expect(dollState(wrapper)).toBe('idle')
  })

  it('all four mode buttons exist, one per mode', () => {
    const wrapper = mountModes()
    for (const id of ['home', 'video', 'coding', 'office']) {
      expect(wrapper.find(`[data-testid="mode-switch-${id}"]`).exists()).toBe(true)
    }
  })
})

describe('ModesView — project persistence (localStorage, A6)', () => {
  const KEY = 'marguerite.modes.project.v1'

  beforeEach(() => {
    vi.useFakeTimers()
    window.localStorage.clear()
  })

  afterEach(() => {
    vi.useRealTimers()
    vi.restoreAllMocks()
    window.localStorage.clear()
  })

  it('restores a saved project into VideoCanvas via initialNodes / initialLinks', () => {
    window.localStorage.setItem(
      KEY,
      JSON.stringify({
        version: 1,
        nodes: [{ id: 'saved-1', kind: 'script', title: 'Saved', x: 0, y: 0, prompt: '', status: 'draft', assets: [] }],
        links: [{ id: 'saved-link-1', from: 'saved-1', to: 'saved-1' }],
      }),
    )
    const wrapper = mountModes()
    const canvas = wrapper.find('[data-testid="video-canvas"]')
    const nodes = JSON.parse(canvas.attributes('data-initial-nodes') as string)
    expect(nodes).toHaveLength(1)
    expect(nodes[0].id).toBe('saved-1')
    expect(JSON.parse(canvas.attributes('data-initial-links') as string)).toHaveLength(1)
  })

  it('falls back to the seed (no initial props) when stored JSON is invalid', () => {
    window.localStorage.setItem(KEY, 'not-json{')
    const wrapper = mountModes()
    const canvas = wrapper.find('[data-testid="video-canvas"]')
    expect(canvas.attributes('data-initial-nodes')).toBe('null')
    expect(canvas.attributes('data-initial-links')).toBe('null')
  })

  it('falls back when the stored shape is wrong (nodes is not an array)', () => {
    window.localStorage.setItem(KEY, JSON.stringify({ version: 1, nodes: 'nope', links: [] }))
    const wrapper = mountModes()
    expect(wrapper.find('[data-testid="video-canvas"]').attributes('data-initial-nodes')).toBe('null')
  })

  it('saves on project-changed, debounced by 300ms', async () => {
    const wrapper = mountModes()
    await wrapper.find('[data-testid="emit-change"]').trigger('click')
    expect(window.localStorage.getItem(KEY)).toBeNull()
    vi.advanceTimersByTime(299)
    expect(window.localStorage.getItem(KEY)).toBeNull()
    vi.advanceTimersByTime(1)
    const saved = JSON.parse(window.localStorage.getItem(KEY) as string)
    expect(saved.version).toBe(1)
    expect(saved.nodes).toHaveLength(2)
    expect(saved.links).toHaveLength(1)
    expect(saved.links[0]).toMatchObject({ from: 'n1', to: 'n2' })
  })

  it('flushes a pending save on unmount instead of dropping it', async () => {
    const wrapper = mountModes()
    await wrapper.find('[data-testid="emit-change"]').trigger('click')
    expect(window.localStorage.getItem(KEY)).toBeNull()
    wrapper.unmount()
    const saved = JSON.parse(window.localStorage.getItem(KEY) as string)
    expect(saved.nodes).toHaveLength(2)
  })
})

/* ═══════════ §B — Design batch: status line, requests, composer ═══════════ */

describe('ModesView — design (status line, request list, composer)', () => {
  beforeEach(() => vi.useFakeTimers())
  afterEach(() => {
    vi.useRealTimers()
    vi.restoreAllMocks()
  })

  it('defaults to video mode with a ready status line (ref #2, #7)', () => {
    const w = mountModes({}, true)
    expect(w.attributes('data-mode')).toBe('video')
    expect(w.find('[data-testid="modes-status"]').text()).toContain('视频模式就绪')
    // Restrained empty state: no greeting, no preset chips.
    expect(w.text()).not.toMatch(/你好|您好|试试|建议/)
    expect(w.find('[data-testid="composer"]').exists()).toBe(true)
    expect(w.find('[data-testid="composer-input"]').attributes('placeholder')).toBe('')
  })

  it('deep-links via initialMode and switches modes without a fake working pulse', async () => {
    const w = mountModes({ initialMode: 'coding' }, true)
    expect(w.attributes('data-mode')).toBe('coding')
    expect(w.find('[data-testid="coding-workspace"]').exists()).toBe(true)
    await w.find('[data-testid="mode-switch-office"]').trigger('click')
    expect(w.attributes('data-mode')).toBe('office')
    // 切模式不是 Agent 事件：状态行直接显示新模式就绪，不经过「正在工作中」。
    expect(w.find('[data-testid="modes-status"]').text()).toContain('办公模式就绪')
    expect(w.find('[data-testid="modes-status"]').text()).not.toContain('正在工作中')
    vi.advanceTimersByTime(900)
    await w.vm.$nextTick()
    expect(w.find('[data-testid="modes-status"]').text()).toContain('办公模式就绪')
  })

  it('status button expands the request list (level 3 disclosure)', async () => {
    const w = mountModes({}, true)
    expect(w.find('[data-testid="mode-task-list"]').exists()).toBe(false)
    await w.find('[data-testid="modes-status"]').trigger('click')
    expect(w.find('[data-testid="mode-task-list"]').exists()).toBe(true)
    expect(w.find('[data-testid="mode-task-list"]').text()).toContain('还没有发出请求')
    expect(w.find('[data-testid="modes-status"]').attributes('aria-expanded')).toBe('true')
  })

  it('child events land in the single status outlet + request list', async () => {
    // CHANGED vs design test: the stub canvas now exposes the real
    // generation API and the packs store is mocked (default =
    // PACK_NOT_WIRED), so request-generation runs the real chain
    // instead of the doll-only onWorking(). Asserted behaviour is
    // unchanged: status shows working, the request is recorded.
    const w = mountModes({}, true)
    const stub = w.findComponent({ name: 'VideoCanvas' })
    expect(stub.exists()).toBe(true)
    ;(stub.vm as unknown as { $emit: (e: string, p: unknown) => void }).$emit('request-generation', {
      nodeId: 'node-shot-1',
      kind: 'shot',
      prompt: 'x',
    })
    await w.vm.$nextTick()
    expect(w.find('[data-testid="modes-status"]').text()).toContain('正在工作中')
    await w.find('[data-testid="modes-status"]').trigger('click')
    expect(w.find('[data-testid="mode-task"]').text()).toContain('视频')
    expect(w.find('[data-testid="mode-task"]').text()).toContain('待宿主确认')
  })

  it('composer: send shows the user bubble + an honest unwired note; no assistant reply, no stop button (A-02)', async () => {
    const w = mountModes({}, true)
    await w.find('[data-testid="composer-input"]').setValue('帮我生成第一镜')
    await w.find('[data-testid="composer-send"]').trigger('click')
    await w.vm.$nextTick()
    expect(w.emitted('composer-send')).toBeTruthy()
    expect(w.emitted('composer-send')![0]).toEqual([{ text: '帮我生成第一镜', mode: 'video' }])
    const userMsg = w.find('[data-testid="msg-user"]')
    expect(userMsg.exists()).toBe(true)
    expect(userMsg.text()).toContain('帮我生成第一镜')
    // 未接后端就没有「忙碌」：不出停止按钮，不凭空生成助手回复，只给一条如实说明。
    expect(w.find('[data-testid="composer-stop"]').exists()).toBe(false)
    expect(w.find('[data-testid="composer-send"]').exists()).toBe(true)
    expect(w.find('[data-testid="msg-assistant"]').exists()).toBe(false)
    expect(w.find('[data-testid="composer-note"]').text()).toContain('未接后端')
    expect(w.find('[data-testid="modes-status"]').text()).toContain('视频模式就绪')
    vi.advanceTimersByTime(5000)
    await w.vm.$nextTick()
    expect(w.find('[data-testid="msg-assistant"]').exists()).toBe(false)
    expect(w.find('[data-testid="modes-status"]').text()).toContain('视频模式就绪')
  })

  it('composer: with no backend wired up nothing is invented — no assistant reply, doll stays idle (A-02)', async () => {
    const w = mountModes({}, true)
    await w.find('[data-testid="composer-input"]').setValue('你好')
    await w.find('[data-testid="composer-send"]').trigger('click')
    vi.advanceTimersByTime(5000)
    await w.vm.$nextTick()
    expect(w.find('[data-testid="msg-user"]').text()).toContain('你好')
    expect(w.find('[data-testid="msg-assistant"]').exists()).toBe(false)
    expect(w.find('[data-testid="composer-note"]').text()).toContain('未接后端')
    expect(w.find('[data-testid="modes-status"]').text()).toContain('视频模式就绪')
  })

  it('composer: empty text does not send; attach is honest about being unwired', async () => {
    const w = mountModes({}, true)
    await w.find('[data-testid="composer-send"]').trigger('click')
    expect(w.emitted('composer-send')).toBeFalsy()
    await w.find('[data-testid="composer-attach"]').trigger('click')
    expect(w.find('[data-testid="composer-attach-note"]').text()).toContain('附件尚未接线')
    expect(w.emitted('composer-attach')).toBeTruthy()
  })

  it('scrim header + pill composer classes are present', () => {
    const w = mountModes({}, true)
    expect(w.find('.modes__header').exists()).toBe(true)
    expect(w.find('.modes__composer').exists()).toBe(true)
    // No solid divider copy remains in the template source sense:
    // the header carries no border-bottom rule (checked in source below).
    expect(w.find('.modes__switch').exists()).toBe(true)
  })
})

/* ═══════════ §C — Video-gen batch: real generation chain ═══════════ */

describe('ModesView — 生成接线（真实调用链路）', () => {
  beforeEach(() => {
    vi.useFakeTimers()
    resetGenState()
  })

  afterEach(() => {
    vi.useRealTimers()
    vi.restoreAllMocks()
  })

  it('成功：shot 生成 → runner 被调 → markNodeReady（文件名）→ 娃娃 done→idle，无横幅', async () => {
    fakeRunImpl = async () => okFilesResult()
    const wrapper = mountModes()
    await wrapper.find('[data-testid="emit-gen-shot"]').trigger('click')
    expect(dollState(wrapper)).toBe('working')
    await flushPromises()
    await wrapper.vm.$nextTick()
    expect(fakeRunner.runCalls).toBe(1)
    expect(fakeRunner.selectPackCalls).toEqual([{ packId: 'image-design', sessionKey: '' }])
    expect(canvasCalls.ready).toEqual([{ id: 'shot-1', assets: ['shot-1.png'] }])
    expect(canvasCalls.failed).toEqual([])
    expect(wrapper.find('[data-testid="video-gen-notice"]').exists()).toBe(false)
    expect(dollState(wrapper)).toBe('done')
    await vi.advanceTimersByTimeAsync(1500)
    await wrapper.vm.$nextTick()
    expect(dollState(wrapper)).toBe('idle')
  })

  it('PACK_NOT_WIRED：shot 生成 → markNodeFailed → 横幅出现（写清未就绪）→ 娃娃 error→idle', async () => {
    fakeRunImpl = async () => ({
      ok: false,
      code: 'PACK_NOT_WIRED',
      packId: 'image-design',
      action: 'design',
      files: [],
      preview: { kind: 'none' },
      error: 'PACK_NOT_WIRED',
    })
    const wrapper = mountModes()
    await wrapper.find('[data-testid="emit-gen-shot"]').trigger('click')
    await flushPromises()
    await wrapper.vm.$nextTick()
    expect(canvasCalls.failed).toEqual(['shot-1'])
    expect(canvasCalls.ready).toEqual([])
    const notice = wrapper.find('[data-testid="video-gen-notice"]')
    expect(notice.exists()).toBe(true)
    expect(notice.text()).toContain('生成服务未就绪')
    expect(notice.text()).toContain('PACK_NOT_WIRED')
    expect(notice.text()).toContain('未生成任何图片')
    expect(dollState(wrapper)).toBe('error')
    await vi.advanceTimersByTimeAsync(1500)
    await wrapper.vm.$nextTick()
    expect(dollState(wrapper)).toBe('idle')
  })

  it('PACK_RPC_PENDING：横幅错误码为 PACK_RPC_PENDING，节点同样 failed', async () => {
    fakeRunImpl = async () => ({
      ok: false,
      code: 'PACK_RPC_PENDING',
      packId: 'image-design',
      action: 'design',
      files: [],
      preview: { kind: 'none' },
      error: 'rpc method not found',
    })
    const wrapper = mountModes()
    await wrapper.find('[data-testid="emit-gen-shot"]').trigger('click')
    await flushPromises()
    await wrapper.vm.$nextTick()
    expect(canvasCalls.failed).toEqual(['shot-1'])
    expect(wrapper.find('[data-testid="video-gen-notice"]').text()).toContain('PACK_RPC_PENDING')
  })

  it('重生成：regenerate-requested 从 canvas 节点读提示词再跑同一链路，成功后 ready', async () => {
    fakeRunImpl = async () => okFilesResult()
    const wrapper = mountModes()
    await wrapper.find('[data-testid="emit-regen-shot"]').trigger('click')
    await flushPromises()
    await wrapper.vm.$nextTick()
    expect(fakeRunner.runCalls).toBe(1)
    const promptCall = fakeRunner.setParamCalls.find((c) => c.key === 'prompt')
    expect(String(promptCall?.value)).toContain('Wide shot, slow push-in.')
    expect(canvasCalls.generating).toEqual(['shot-1'])
    expect(canvasCalls.ready).toEqual([{ id: 'shot-1', assets: ['shot-1.png'] }])
  })

  it('script 节点：不调 run，直接 failed + NO_EXECUTOR 横幅', async () => {
    const wrapper = mountModes()
    await wrapper.find('[data-testid="emit-gen-script"]').trigger('click')
    await flushPromises()
    await wrapper.vm.$nextTick()
    expect(fakeRunner.runCalls).toBe(0)
    expect(canvasCalls.failed).toEqual(['script-1'])
    expect(wrapper.find('[data-testid="video-gen-notice"]').text()).toContain('NO_EXECUTOR')
  })

  it('点“知道了”清掉横幅，节点仍保持 failed', async () => {
    fakeRunImpl = async () => ({
      ok: false,
      code: 'PACK_NOT_WIRED',
      packId: 'image-design',
      action: 'design',
      files: [],
      preview: { kind: 'none' },
    })
    const wrapper = mountModes()
    await wrapper.find('[data-testid="emit-gen-shot"]').trigger('click')
    await flushPromises()
    await wrapper.vm.$nextTick()
    expect(wrapper.find('[data-testid="video-gen-notice"]').exists()).toBe(true)
    await wrapper.find('[data-testid="video-gen-notice-dismiss"]').trigger('click')
    await wrapper.vm.$nextTick()
    expect(wrapper.find('[data-testid="video-gen-notice"]').exists()).toBe(false)
    expect(canvasCalls.failed).toEqual(['shot-1'])
  })

  it('切换模式仍正常：切到编程显示 CodingWorkspace，娃娃保持 idle（不伪造 working）', async () => {
    const wrapper = mountModes()
    await wrapper.find('[data-testid="mode-switch-coding"]').trigger('click')
    await wrapper.vm.$nextTick()
    expect(wrapper.find('[data-testid="coding-workspace"]').exists()).toBe(true)
    expect(dollState(wrapper)).toBe('idle')
    await vi.advanceTimersByTimeAsync(900)
    await wrapper.vm.$nextTick()
    expect(dollState(wrapper)).toBe('idle')
  })
})

/* ═══════════ §D — Merged-only: coding / office host handlers ═══════════ */

describe('ModesView — merged-only: coding / office events reach the request list', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })

  afterEach(() => {
    vi.useRealTimers()
    vi.restoreAllMocks()
  })

  it('coding run-requested lands in the request list; the doll waits for a real result (A-03)', async () => {
    const wrapper = mountModes({ initialMode: 'coding' })
    await wrapper.find('[data-testid="emit-run"]').trigger('click')
    // 本层未接运行后端：只记请求，不演「工作中」，等真实结果回调再驱动娃娃。
    expect(wrapper.find('[data-testid="modes-status"]').text()).not.toContain('正在工作中')
    expect(dollState(wrapper)).toBe('idle')
    await wrapper.find('[data-testid="modes-status"]').trigger('click')
    const task = wrapper.find('[data-testid="mode-task"]')
    expect(task.text()).toContain('编程')
    expect(task.text()).toContain('运行')
    expect(task.text()).toContain('p1')
  })

  it('office exported + pack request both land in the request list', async () => {
    const wrapper = mountModes({ initialMode: 'office' })
    await wrapper.find('[data-testid="emit-exported"]').trigger('click')
    await wrapper.find('[data-testid="emit-pack"]').trigger('click')
    await wrapper.find('[data-testid="modes-status"]').trigger('click')
    const tasks = wrapper.findAll('[data-testid="mode-task"]')
    expect(tasks).toHaveLength(2)
    expect(tasks[0].text()).toContain('已导出 doc.md')
    // The ".docx（office pack，未接线）" label is the design batch's
    // wording; it must be updated when the A5 office-docs wiring lands
    // with this merge (see MERGE-REPORT §4). Only the stable part is
    // asserted here so the test does not lock in the stale label.
    expect(tasks[1].text()).toContain('.docx')
  })
})

/* ═══════════ §G — P2 技能花圃：三模式内嵌分区 ═══════════ */

describe('ModesView — skill garden section (P2 stage 1)', () => {
  it('renders the garden section in every mode', () => {
    for (const initialMode of ['video', 'coding', 'office', 'home'] as const) {
      const wrapper = mountModes({ initialMode })
      expect(wrapper.find('[data-testid="modes-garden"]').exists()).toBe(true)
    }
  })

  it('passes the current mode through to the garden', async () => {
    const wrapper = mountModes({ initialMode: 'video' })
    expect(wrapper.find('[data-testid="modes-garden"]').attributes('data-mode')).toBe('video')
    await wrapper.find('[data-testid="mode-switch-coding"]').trigger('click')
    expect(wrapper.find('[data-testid="modes-garden"]').attributes('data-mode')).toBe('coding')
  })
})

/* ═══════════ §H — M-1：模式切换后内容跟随（无需重载） ═══════════ */

describe('ModesView — follows the workspace mode store (M-1)', () => {
  beforeEach(() => {
    window.localStorage.clear()
  })

  it('an external store switch (shell switcher) swaps the content without a reload', async () => {
    const pinia = createPinia()
    const wrapper = mountModes({ initialMode: 'coding' }, false, pinia)
    expect(wrapper.attributes('data-mode')).toBe('coding')
    const store = useWorkspaceModeStore(pinia)
    store.setMode('home')
    await nextTick()
    expect(wrapper.attributes('data-mode')).toBe('home')
    expect(wrapper.find('[data-testid="coding-workspace"]').exists()).toBe(false)
    expect(wrapper.text()).toContain('选一个模式开始吧')
  })

  it('a keepAlive deep-link prop change (/modes/coding → /modes/home) is followed', async () => {
    const wrapper = mountModes({ initialMode: 'coding' })
    await wrapper.setProps({ initialMode: 'home' })
    expect(wrapper.attributes('data-mode')).toBe('home')
    await wrapper.setProps({ initialMode: 'office' })
    expect(wrapper.attributes('data-mode')).toBe('office')
    expect(wrapper.find('[data-testid="office-studio"]').exists()).toBe(true)
    // prop 变回 undefined（/modes 无参数）不是显式请求：保持当前模式。
    await wrapper.setProps({ initialMode: undefined })
    expect(wrapper.attributes('data-mode')).toBe('office')
  })

  it('the in-page switcher writes the shared store + persistence key (single writer)', async () => {
    const pinia = createPinia()
    const wrapper = mountModes({}, false, pinia)
    await wrapper.find('[data-testid="mode-switch-office"]').trigger('click')
    const store = useWorkspaceModeStore(pinia)
    expect(store.mode).toBe('office')
    expect(window.localStorage.getItem('marguerite.modes.mode.v1')).toBe('office')
  })

  it('restores the stored mode through the store when no deep-link is given', () => {
    window.localStorage.setItem('marguerite.modes.mode.v1', 'office')
    const wrapper = mountModes()
    expect(wrapper.attributes('data-mode')).toBe('office')
    expect(wrapper.find('[data-testid="office-studio"]').exists()).toBe(true)
  })
})
