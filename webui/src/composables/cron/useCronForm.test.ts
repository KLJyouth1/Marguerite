// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest'
import { createApp, defineComponent, h, type App } from 'vue'

const mocks = vi.hoisted(() => ({
  call: vi.fn(),
  pushToast: vi.fn(),
}))

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({ call: mocks.call }),
}))
vi.mock('vue-router', () => ({
  useRoute: () => ({ query: {} }),
}))
vi.mock('@/composables/useToasts', () => ({
  useToasts: () => ({ pushToast: mocks.pushToast }),
}))
vi.mock('@/composables/useProjectWorkspaces', () => ({
  useProjectWorkspaces: () => ({
    workspaces: { value: [] },
    isLoading: { value: false },
    hasLoaded: { value: true },
    loadWorkspaces: vi.fn(async () => undefined),
  }),
}))

import { useCronForm } from './useCronForm'

let app: App | null = null

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
  vi.useRealTimers()
  mocks.call.mockReset()
  mocks.pushToast.mockReset()
})

function mountForm(options: { afterSaved: () => void }) {
  const host = document.createElement('div')
  document.body.appendChild(host)
  let form!: ReturnType<typeof useCronForm>
  app = createApp(defineComponent({
    setup() {
      form = useCronForm(options)
      return () => h('div')
    },
  }))
  app.mount(host)
  return form
}

function fillValidReminder(form: ReturnType<typeof useCronForm>) {
  form.openPanel(null)
  form.form.name = 'job-a'
  form.form.type = 'every'
  form.form.every = '60'
  form.form.payloadKind = 'reminder'
}

describe('useCronForm preview scheduling', () => {
  it('cancels the previous valid preview when input becomes invalid', async () => {
    vi.useFakeTimers()
    const host = document.createElement('div')
    document.body.appendChild(host)
    let form!: ReturnType<typeof useCronForm>
    app = createApp(defineComponent({
      setup() {
        form = useCronForm({ afterSaved: vi.fn() })
        return () => h('div')
      },
    }))
    app.mount(host)

    form.renderCronExplain('0 8 * * *')
    form.renderCronExplain('not-a-cron-expression')
    await vi.advanceTimersByTimeAsync(60)

    expect(form.cronExplainInvalid.value).toBe(true)
    expect(form.cronExplainUpcoming.value).toEqual([])
  })
})

describe('useCronForm save honesty', () => {
  it('cron.create 回 ok:false 时弹 danger 带真实原因，不再说「已创建」', async () => {
    mocks.call.mockResolvedValue({
      ok: false,
      error: { code: 'cron.agent_scope_conflict', message: '该提醒归属其他 bot，当前上下文不能修改' },
    })
    const afterSaved = vi.fn()
    const form = mountForm({ afterSaved })
    fillValidReminder(form)

    await form.saveJob()

    expect(afterSaved).not.toHaveBeenCalled()
    const tones = mocks.pushToast.mock.calls.map(call => (call[1] as { tone?: string } | undefined)?.tone)
    expect(tones).not.toContain('ok')
    const danger = mocks.pushToast.mock.calls.find(call => (call[1] as { tone?: string } | undefined)?.tone === 'danger')
    expect((danger?.[1] as { tone?: string } | undefined)?.tone).toBe('danger')
    expect(String(danger![0])).toContain('该提醒归属其他 bot')
  })

  it('gateway 正常回 ok:true 时仍弹成功并关闭面板', async () => {
    mocks.call.mockResolvedValue({ ok: true, id: 'job-a' })
    const afterSaved = vi.fn()
    const form = mountForm({ afterSaved })
    fillValidReminder(form)

    await form.saveJob()

    expect(afterSaved).toHaveBeenCalledTimes(1)
    const tones = mocks.pushToast.mock.calls.map(call => (call[1] as { tone?: string } | undefined)?.tone)
    expect(tones).toContain('ok')
  })
})
