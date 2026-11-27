// @vitest-environment happy-dom
// RPC 诚实性：`sessions.resume` / `sessions.replay` 的业务失败是 resolve 形态
// （`{ success:false, message, code }`），不是 reject。旧实现 await 后直接弹成功，
// 于是「恢复/回放失败」会被渲染成一条绿色成功提示。
import { createApp, nextTick, ref, type App } from 'vue'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { createI18n } from 'vue-i18n'

const h = vi.hoisted(() => ({
  call: vi.fn(),
  pushToast: vi.fn(),
}))

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({
    state: 'connected',
    call: h.call,
    on: () => () => {},
    supportsMethod: () => true,
  }),
}))

vi.mock('@/composables/useToasts', () => ({
  useToasts: () => ({ pushToast: h.pushToast }),
}))

vi.mock('@/composables/useConfirm', () => ({
  useConfirm: () => ({ confirm: vi.fn(async () => true) }),
}))

vi.mock('@/composables/useSessions', () => ({
  patchReasoningSettings: vi.fn(async () => ({ reasoningEffort: null, contextWindow: null })),
}))

vi.mock('@/composables/sessions/useSessionInspect', () => ({
  useSessionInspect: () => ({
    preview: ref(null),
    messages: ref([]),
    hasEarlier: ref(false),
    loading: ref(false),
    loadingEarlier: ref(false),
    loadEarlierError: ref(''),
    transcriptError: ref(''),
    canonicalAvailable: ref(false),
    canonicalComplete: ref(false),
    oldestCursor: ref(''),
    load: vi.fn(async () => undefined),
    loadEarlier: vi.fn(async () => undefined),
    retryHistory: vi.fn(async () => undefined),
    abortSession: vi.fn(async () => true),
    reset: vi.fn(),
  }),
}))

vi.mock('@/composables/sessions/useWorkspaceStatus', () => ({
  useWorkspaceStatus: () => ({
    status: ref(null),
    load: vi.fn(async () => undefined),
    reset: vi.fn(),
  }),
}))

vi.mock('@/composables/chat/useChatTextRendering', () => ({
  useChatTextRendering: () => ({
    renderMarkdown: (text: string) => text,
    stripDirectiveTags: (text: string) => text,
    stripTimePrefix: (text: string) => text,
  }),
}))

vi.mock('@/composables/run/useRunTrace', () => ({
  useRunTrace: () => ({}),
}))

vi.mock('@/components/run/RunTrace.vue', () => ({ default: { template: '<div />' } }))
vi.mock('@/components/HistoryLoadSentinel.vue', () => ({ default: { template: '<div />' } }))

import SessionInspectDrawer from './SessionInspectDrawer.vue'
import type { SessionItem } from '@/composables/useSessions'

const i18n = createI18n({
  legacy: false,
  locale: 'zh-Hans',
  missingWarn: false,
  fallbackWarn: false,
  messages: { 'zh-Hans': {} },
})

let app: App<Element> | null = null

const flush = () => new Promise(resolve => setTimeout(resolve, 0))

function item(): SessionItem {
  return {
    key: 'sess-1',
    title: 'Demo session',
    messageCount: 1,
    updatedAt: '2026-11-10T08:00:00Z',
    runStatus: 'idle',
    raw: {},
  } as unknown as SessionItem
}

async function mountDrawer(): Promise<HTMLElement> {
  const el = document.createElement('div')
  document.body.appendChild(el)
  app = createApp(SessionInspectDrawer, { open: true, item: item(), agentName: 'agent' })
  app.use(i18n)
  app.mount(el)
  await nextTick()
  await flush()
  return el
}

function buttonByText(el: HTMLElement, text: string): HTMLButtonElement | undefined {
  return Array.from(el.querySelectorAll<HTMLButtonElement>('button'))
    .find(button => (button.textContent || '').trim() === text)
}

function toasts(): Array<[string, { tone?: string } | undefined]> {
  return h.pushToast.mock.calls.map(call => [String(call[0]), call[1] as { tone?: string } | undefined])
}

const resumeCalls = () => h.call.mock.calls.filter(call => call[0] === 'sessions.resume')
const replayCalls = () => h.call.mock.calls.filter(call => call[0] === 'sessions.replay')

beforeEach(() => {
  document.body.innerHTML = ''
  h.call.mockReset().mockResolvedValue({ success: true, frameCount: 3 })
  h.pushToast.mockReset()
})

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
})

describe('SessionInspectDrawer 会话续跑 RPC 诚实性', () => {
  it('sessions.resume 回 success:false 时只报失败，不弹成功', async () => {
    h.call.mockImplementation(async (method: string) => {
      if (method === 'sessions.resume') return { success: false, message: 'no frames', code: 'RESUME_EMPTY' }
      return { success: true }
    })
    const el = await mountDrawer()
    const resume = buttonByText(el, 'cronSkills.list.resume')
    expect(resume, '抽屉底部必须有续跑按钮').toBeTruthy()
    resume!.click()
    await flush()

    expect(resumeCalls()).toHaveLength(1)
    const rows = toasts()
    expect(rows.some(([text]) => text.includes('no frames'))).toBe(true)
    expect(rows.some(([text, meta]) => meta?.tone !== 'danger' && text.includes('帧'))).toBe(false)
  })

  it('sessions.resume 回成功时弹成功', async () => {
    const el = await mountDrawer()
    buttonByText(el, 'cronSkills.list.resume')!.click()
    await flush()

    expect(resumeCalls()).toHaveLength(1)
    const rows = toasts()
    expect(rows.some(([text, meta]) => meta?.tone === 'ok' && text.includes('3 帧'))).toBe(true)
  })

  it('sessions.replay 回 success:false 时只报失败，不弹成功', async () => {
    h.call.mockImplementation(async (method: string) => {
      if (method === 'sessions.replay') return { success: false, message: 'replay off', code: 'REPLAY_DISABLED' }
      return { success: true }
    })
    const el = await mountDrawer()
    const replay = buttonByText(el, 'harness.detail.replay')
    expect(replay, '抽屉底部必须有回放按钮').toBeTruthy()
    replay!.click()
    await flush()

    expect(replayCalls()).toHaveLength(1)
    const rows = toasts()
    expect(rows.some(([text]) => text.includes('replay off'))).toBe(true)
    expect(rows.some(([text, meta]) => meta?.tone !== 'danger' && text.includes('只读'))).toBe(false)
  })
})
