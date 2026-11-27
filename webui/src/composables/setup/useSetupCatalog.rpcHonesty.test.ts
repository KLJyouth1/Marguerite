// @vitest-environment happy-dom
// 诚实性回归：onboarding 写方法的失败会被后端 resolve 成 `{ok:false,error,code}`
// （core/src/gateway/llm_profile.rs、gateway/onboarding.rs 的 Err 分支），
// 不会被 JSON-RPC 的 error 字段 reject。因此仅靠 try/catch 抓不到失败，
// 未判 `ok` 就会把失败当成功弹「已保存」。这里锁住这条判据。
import { afterEach, describe, expect, it, vi } from 'vitest'
import { createApp, nextTick } from 'vue'
import { createPinia } from 'pinia'
import i18n from '@/i18n'
import { useSetupCatalog } from './useSetupCatalog'

const rpcCall = vi.hoisted(() => vi.fn())
const pushToast = vi.hoisted(() => vi.fn())

vi.mock('@/stores/rpc', () => ({
  useRpcStore: () => ({
    isConnected: true,
    isConnecting: false,
    waitForConnection: vi.fn(async () => {}),
    supportsMethod: () => true,
    call: rpcCall,
    on: () => () => {},
  }),
}))

vi.mock('@/composables/useToasts', () => ({
  useToasts: () => ({ pushToast }),
}))

vi.mock('@/composables/useConfirm', () => ({
  useConfirm: () => ({ confirm: vi.fn(async () => true) }),
}))

async function mountCatalog() {
  let api!: ReturnType<typeof useSetupCatalog>
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp({
    setup() {
      api = useSetupCatalog()
      return () => null
    },
  })
  app.use(createPinia())
  app.mount(el)
  await nextTick()
  await Promise.resolve()
  await nextTick()
  return { api, app }
}

function toastTexts(): string[] {
  return pushToast.mock.calls.map(call => String(call[0]))
}

function hasDangerTone(): boolean {
  return pushToast.mock.calls.some(call => (call[1] as { tone?: string } | undefined)?.tone === 'danger')
}

afterEach(() => {
  rpcCall.mockReset()
  pushToast.mockClear()
  document.body.innerHTML = ''
})

describe('useSetupCatalog：写方法回 ok:false 时不得弹成功', () => {
  it('onboarding.search.configure 回 ok:false：返回 false、弹 danger、不弹 searchSaved', async () => {
    rpcCall.mockImplementation(async (method: string) => {
      if (method === 'onboarding.search.configure') return { ok: false, error: 'search boom', code: 'SEARCH_FAILED' }
      return {}
    })
    const { api, app } = await mountCatalog()

    const saved = await api.saveSearch({ reload: false })

    expect(saved).toBe(false)
    expect(toastTexts()).not.toContain(i18n.global.t('setup.toast.searchSaved'))
    expect(hasDangerTone()).toBe(true)
    app.unmount()
  })

  it('onboarding.imageGeneration.configure 回 ok:false：返回 false、弹 danger、不弹 imageSaved', async () => {
    rpcCall.mockImplementation(async (method: string) => {
      if (method === 'onboarding.imageGeneration.configure') return { ok: false, error: 'image boom', code: 'IMAGE_FAILED' }
      return {}
    })
    const { api, app } = await mountCatalog()

    const saved = await api.saveImage({ reload: false })

    expect(saved).toBe(false)
    expect(toastTexts()).not.toContain(i18n.global.t('setup.toast.imageSaved'))
    expect(hasDangerTone()).toBe(true)
    app.unmount()
  })
})
