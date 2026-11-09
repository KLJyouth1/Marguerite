// @vitest-environment happy-dom
import { afterEach, describe, expect, it, vi } from 'vitest'
import { createApp, defineComponent, h, type App } from 'vue'

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({ call: vi.fn() }),
}))
vi.mock('vue-router', () => ({
  useRoute: () => ({ query: {} }),
}))
vi.mock('@/composables/useToasts', () => ({
  useToasts: () => ({ pushToast: vi.fn() }),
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
})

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
