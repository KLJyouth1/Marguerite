// @vitest-environment happy-dom
/**
 * BootOrchestra 首启可用性契约（2026-11-02）：
 *   1. 首启（无 seen 标记）挂载即渲染「继续 / 跳过」按钮 + 键位提示，不等网关就绪；
 *   2. 两个按钮点击后立即进入（300ms 淡出后移除），并写入首次播放标记；
 *   3. 最长 3s 自动淡出：即使网关始终不就绪，3s 时层已不存在；
 *   4. 第二次启动（已有 seen 标记）不再全屏播放；
 *   5. 非模态：输入框内的 Enter 不被本层抢走（Esc 仍可关闭）。
 */
import { createApp, nextTick, type App } from 'vue'
import { createI18n } from 'vue-i18n'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import {
  BOOT_ORCHESTRA_EXIT_MS,
  BOOT_ORCHESTRA_MAX_MS,
  BOOT_ORCHESTRA_SEEN_KEY,
} from './bootSequence'
import BootOrchestra from './BootOrchestra.vue'

const storeStub = vi.hoisted(() => ({ bootAnimation: 'full' as 'off' | 'minimal' | 'full' }))

vi.mock('@/stores/app', () => ({
  useAppStore: () => storeStub,
}))

// Gateway never becomes ready: 这正是「最长 3s 自动淡出」要覆盖的最慢路径。
vi.mock('@/composables/useGatewayReadiness', () => ({
  useGatewayReadiness: () => ({
    isReady: { value: false },
    readiness: { value: 'connecting' },
    status: { value: null },
    loading: { value: false },
    refresh: () => Promise.resolve(),
  }),
}))

const i18n = createI18n({
  legacy: false,
  locale: 'en',
  missingWarn: false,
  fallbackWarn: false,
  messages: {
    en: {
      boot: {
        orchestraAria: 'Marguerite starting up',
        orchestraTagline: 'Agents waking as one orchestra.',
        continue: 'Continue',
        skip: 'Skip',
        keyHint: 'Enter / Esc to skip',
      },
    },
  },
})

let app: App<Element> | null = null

beforeEach(() => {
  vi.useFakeTimers()
  localStorage.clear()
  storeStub.bootAnimation = 'full'
})

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
  vi.useRealTimers()
})

async function mount(): Promise<void> {
  const el = document.createElement('div')
  document.body.appendChild(el)
  app = createApp(BootOrchestra)
  app.use(i18n)
  app.mount(el)
  await nextTick()
}

function overlay(): HTMLElement | null {
  return document.body.querySelector<HTMLElement>('[data-testid="boot-orch"]')
}

function control(id: 'boot-orch-continue' | 'boot-orch-skip'): HTMLButtonElement | null {
  return document.body.querySelector<HTMLButtonElement>(`[data-testid="${id}"]`)
}

async function advance(ms: number): Promise<void> {
  await vi.advanceTimersByTimeAsync(ms)
  await nextTick()
}

describe('BootOrchestra first-run affordance', () => {
  it('renders skip/continue and the key hint immediately, before gateway readiness', async () => {
    await mount()
    expect(overlay()).not.toBeNull()
    expect(control('boot-orch-continue')?.textContent?.trim()).toBe('Continue')
    expect(control('boot-orch-skip')?.textContent?.trim()).toBe('Skip')
    expect(overlay()!.textContent).toContain('Enter / Esc to skip')
  })

  it('is interactive from the first frame: clicking skip enters at once and records the seen flag', async () => {
    await mount()
    control('boot-orch-skip')!.click()
    await nextTick()
    expect(localStorage.getItem(BOOT_ORCHESTRA_SEEN_KEY)).toBe('1')
    await advance(BOOT_ORCHESTRA_EXIT_MS)
    expect(overlay()).toBeNull()
  })

  it('continue also enters at once', async () => {
    await mount()
    control('boot-orch-continue')!.click()
    await nextTick()
    await advance(BOOT_ORCHESTRA_EXIT_MS)
    expect(overlay()).toBeNull()
  })

  it('auto-fades within the 3s budget even when the gateway never becomes ready', async () => {
    await mount()
    expect(overlay()).not.toBeNull()
    // 2.7s：开始淡出；3.0s：整层已移除。
    await advance(BOOT_ORCHESTRA_MAX_MS)
    await advance(BOOT_ORCHESTRA_EXIT_MS)
    expect(overlay()).toBeNull()
  })

  it('does not replay on the second launch (seen flag already present)', async () => {
    localStorage.setItem(BOOT_ORCHESTRA_SEEN_KEY, '1')
    await mount()
    expect(overlay()).toBeNull()
  })

  it('dismisses on Escape', async () => {
    await mount()
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }))
    await nextTick()
    await advance(BOOT_ORCHESTRA_EXIT_MS)
    expect(overlay()).toBeNull()
  })

  it('leaves Enter inside an editable field to the underlying composer', async () => {
    await mount()
    const textarea = document.createElement('textarea')
    document.body.appendChild(textarea)
    textarea.focus()
    textarea.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true }))
    await nextTick()
    // 事件从输入框冒泡到 window：本层不应因此关闭。
    expect(overlay()).not.toBeNull()
    expect(overlay()!.classList.contains('is-exiting')).toBe(false)
  })
})
