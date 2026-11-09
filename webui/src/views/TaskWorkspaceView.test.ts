// @vitest-environment happy-dom
import { createApp, defineComponent, h as vueH, nextTick, ref, type App } from 'vue'
import { afterEach, describe, expect, it, vi } from 'vitest'
import i18n from '@/i18n'

const h = vi.hoisted(() => ({
  call: null as unknown as ReturnType<typeof vi.fn>,
  toast: null as unknown as ReturnType<typeof vi.fn>,
}))

vi.mock('@/stores/rpc', () => {
  const call = vi.fn()
  h.call = call
  return {
    useRpcStore: () => ({
      call,
      supportsMethod: () => true,
    }),
  }
})

vi.mock('@/composables/useToasts', () => {
  const toast = vi.fn()
  h.toast = toast
  return { useToasts: () => ({ pushToast: toast }) }
})

vi.mock('@/composables/task/useTaskWorkspace', () => ({
  useTaskWorkspaceStore: () => ({
    bindToRpc: vi.fn(),
    sessionKey: 'session-a',
    taskId: 'task-a',
    steps: [],
    artifacts: [],
    status: 'idle',
    modeRoute: '',
    strategy: '',
    gate: null,
    refresh: vi.fn(),
  }),
}))

vi.mock('@/composables/task/useStepReview', () => ({
  createStepReview: () => ({ reviews: ref({}), setReview: vi.fn() }),
  stepReviewRunKey: () => 'run-a',
}))

vi.mock('@/composables/useActiveMode', () => ({
  activeMode: ref(null),
  switchError: ref(null),
}))

vi.mock('@/components/task/TaskHeader.vue', () => ({ default: defineComponent({ setup: () => () => vueH('div') }) }))
vi.mock('@/components/task/ModeImpactCard.vue', () => ({ default: defineComponent({ setup: () => () => vueH('div') }) }))
vi.mock('@/components/task/DeliverableGateCard.vue', () => ({ default: defineComponent({ setup: () => () => vueH('div') }) }))
vi.mock('@/components/task/StepList.vue', () => ({
  default: defineComponent({
    emits: ['open-artifact'],
    setup(_, { emit }) {
      return () => vueH('button', {
        'data-testid': 'open-artifact',
        onClick: () => emit('open-artifact', 'D:/missing.md'),
      })
    },
  }),
}))

import TaskWorkspaceView from './TaskWorkspaceView.vue'

let app: App<Element> | null = null
const flush = () => new Promise(resolve => setTimeout(resolve, 0))

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
  vi.clearAllMocks()
})

describe('TaskWorkspaceView artifact opening', () => {
  it('code!=0 时展示后端 message', async () => {
    h.call.mockResolvedValue({ code: 1404, message: 'artifact missing', data: null })
    h.toast.mockReset()
    const el = document.createElement('div')
    document.body.appendChild(el)
    app = createApp(TaskWorkspaceView)
    app.use(i18n)
    app.mount(el)
    await nextTick()

    el.querySelector<HTMLButtonElement>('[data-testid="open-artifact"]')!.click()
    await flush()

    expect(h.toast).toHaveBeenCalledWith(expect.stringContaining('artifact missing'), { tone: 'danger' })
  })
})
