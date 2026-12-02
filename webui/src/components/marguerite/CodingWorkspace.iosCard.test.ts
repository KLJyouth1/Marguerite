// @vitest-environment happy-dom
/**
 * CodingWorkspace.iosCard.test.ts — iOS 卡片的显示开关是用户说了算。
 *
 * 背景（Noah：“要不要隐藏用户定”）：iOS Simulator 只在 macOS 上可用，
 * Windows 上探测结果固定是 `unsupported`。决定是默认显示该卡片（状态
 * 如实展示为 Not supported），用户可在卡片区旁的 “Show iOS card”
 * 复选框里自己隐藏；开关只决定渲染，不动探测逻辑。
 *
 * 锁定的行为：
 * - 默认显示 iOS 卡片，且宿主给出的 unsupported 结果渲染为
 *   “Not supported”徽章；
 * - 取消勾选后 iOS 卡片消失，其余三张卡片与探测逻辑不受影响；
 * - 偏好写入 localStorage 后重新挂载仍保持关闭；重新勾选即恢复；
 * - 非法偏好值回退默认显示；
 * - 开关是原生 checkbox，可被点击操作（键盘操作由原生 checkbox
 *   语义保证：可聚焦、可按空格切换，见 “keyboard-operable” 断言）。
 *
 * 写法沿用既有的 CodingWorkspace.toolchain.test.ts：同一 probe mock
 * 模式（默认永不 resolve），同一 mount 方式。
 *
 * Run from the webui: `npm run test:unit -- CodingWorkspace.iosCard`
 */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, mount } from '@vue/test-utils'
import type { VueWrapper } from '@vue/test-utils'
import i18n from '@/i18n'
import CodingWorkspace from './CodingWorkspace.vue'
import type { TargetStatus } from './CodingWorkspace.vue'
import { TOOLCHAIN_DISPLAY_PREFS_KEY } from '../../composables/useToolchainDisplayPrefs'

const { probeToolchainsMock } = vi.hoisted(() => ({
  probeToolchainsMock: vi.fn(),
}))

vi.mock('../../composables/useToolchainProbe', async (importOriginal) => {
  const actual = await importOriginal<typeof import('../../composables/useToolchainProbe')>()
  return {
    ...actual,
    probeToolchains: (...args: unknown[]) => probeToolchainsMock(...args),
  }
})

function mountWorkspace(props: { targets?: TargetStatus[] } = {}, attachTo?: HTMLElement) {
  return mount(CodingWorkspace, { props, attachTo, global: { plugins: [i18n] } })
}

/**
 * Set the iOS toggle to a value. `setChecked` is not part of
 * @vue/test-utils' public typings (vue-tsc rejects it), and a synthetic
 * `trigger('click')` does not flip a checkbox in happy-dom, so set the
 * property directly and dispatch the `change` event the component
 * actually listens to (`@change` reads `event.target.checked`).
 */
async function setIosChecked(wrapper: VueWrapper, value: boolean): Promise<void> {
  const toggle = wrapper.find('[data-testid="toolchain-show-ios"]')
  const input = toggle.element as HTMLInputElement
  if (input.checked !== value) {
    input.checked = value
    await toggle.trigger('change')
  }
}

/** Host-supplied results: iOS honestly unsupported, the other cards mixed. */
function hostTargets(): TargetStatus[] {
  return [
    {
      id: 'android', label: 'Android', subtitle: 'Gradle · emulator AVD · APK build',
      toolchain: 'detected', toolchainDetail: 'Probe ran: Gradle 8.5 found on PATH.',
      checklist: [{ label: 'Gradle installed', done: true }, { label: 'Emulator AVD configured', done: false }, { label: 'APK build', done: false }],
      lastBuild: null, lastRun: null,
    },
    {
      id: 'wechat', label: 'WeChat Mini Program', subtitle: 'Project config · preview QR · DevTools',
      toolchain: 'partial', toolchainDetail: 'Probe ran: DevTools found at a candidate path.',
      checklist: [{ label: 'project.config.json present', done: false }, { label: 'WeChat DevTools installed', done: true }, { label: 'Preview QR flow', done: false }],
      lastBuild: null, lastRun: null,
    },
    {
      id: 'ios', label: 'iOS Simulator', subtitle: 'Simulator list · build / run',
      toolchain: 'unsupported', toolchainDetail: 'iOS Simulator is only available on macOS (unsupported on this platform, not missing).',
      checklist: [{ label: 'Simulator runtime available', done: false }, { label: 'Xcode build', done: false }, { label: 'Run on simulator', done: false }],
      lastBuild: null, lastRun: null,
    },
    {
      id: 'web', label: 'Web / Desktop', subtitle: 'Tauri webui · existing desktop shell',
      toolchain: 'detected', toolchainDetail: 'Probe ran: node v22 + npm present.',
      checklist: [{ label: 'Node / npm available', done: true }, { label: 'WebUI source present', done: true }, { label: 'Tauri desktop shell', done: true }],
      lastBuild: null, lastRun: null,
    },
  ]
}

describe('CodingWorkspace — iOS card toggle (user decides)', () => {
  beforeEach(() => {
    probeToolchainsMock.mockReset()
    // Default: the probe never settles, so the mount-time probe changes
    // nothing in these tests — cards stay exactly as mounted.
    probeToolchainsMock.mockImplementation(() => new Promise(() => {}))
    localStorage.clear()
  })

  it('shows the iOS card by default with a Not supported badge', () => {
    const wrapper = mountWorkspace({ targets: hostTargets() })
    const toggle = wrapper.find('[data-testid="toolchain-show-ios"]')
    expect(toggle.exists()).toBe(true)
    expect((toggle.element as HTMLInputElement).checked).toBe(true)
    expect(wrapper.find('[data-testid="target-card-ios"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="target-status-ios"]').text()).toBe('Not supported')
  })

  it('shows the iOS card by default even with no host targets', () => {
    const wrapper = mountWorkspace()
    expect(wrapper.find('[data-testid="target-card-ios"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="target-status-ios"]').text()).toBe('Not checked')
  })

  it('unchecking hides only the iOS card; the other three are untouched', async () => {
    const wrapper = mountWorkspace({ targets: hostTargets() })
    await setIosChecked(wrapper, false)
    expect(wrapper.find('[data-testid="target-card-ios"]').exists()).toBe(false)
    expect(wrapper.find('[data-testid="target-status-ios"]').exists()).toBe(false)
    for (const id of ['android', 'wechat', 'web'] as const) {
      expect(wrapper.find(`[data-testid="target-card-${id}"]`).exists()).toBe(true)
    }
    expect(wrapper.find('[data-testid="target-status-android"]').text()).toBe('Detected')
    expect(wrapper.find('[data-testid="target-status-wechat"]').text()).toBe('Partial')
    expect(wrapper.find('[data-testid="target-status-web"]').text()).toBe('Detected')
    // 3 remaining cards × 3 checklist rows each.
    expect(wrapper.findAll('.target__check')).toHaveLength(9)
  })

  it('persists the hidden choice: a fresh mount stays hidden', async () => {
    const first = mountWorkspace({ targets: hostTargets() })
    await setIosChecked(first, false)
    expect(localStorage.getItem(TOOLCHAIN_DISPLAY_PREFS_KEY)).toBe('{"showIosCard":false}')
    first.unmount()
    const second = mountWorkspace({ targets: hostTargets() })
    expect((second.find('[data-testid="toolchain-show-ios"]').element as HTMLInputElement).checked).toBe(false)
    expect(second.find('[data-testid="target-card-ios"]').exists()).toBe(false)
    expect(second.find('[data-testid="target-card-android"]').exists()).toBe(true)
  })

  it('re-checking restores the iOS card with its probed state, no re-probe', async () => {
    probeToolchainsMock.mockResolvedValue({
      ok: true,
      result: {
        probedAt: '2026-11-30T00:53:20Z',
        targets: [
          {
            id: 'ios', state: 'unsupported',
            detail: 'iOS Simulator is only available on macOS (unsupported on this platform, not missing).',
            checks: [{ label: 'Simulator runtime available', done: false }],
          },
        ],
      },
      reason: null,
    })
    const wrapper = mountWorkspace()
    await flushPromises()
    await flushPromises()
    expect(probeToolchainsMock).toHaveBeenCalledTimes(1)
    expect(wrapper.find('[data-testid="target-status-ios"]').text()).toBe('Not supported')
    await setIosChecked(wrapper, false)
    expect(wrapper.find('[data-testid="target-card-ios"]').exists()).toBe(false)
    // Hiding is display-only: the probe is not re-run, and re-showing
    // restores the already-probed state from `targets`.
    await setIosChecked(wrapper, true)
    expect(wrapper.find('[data-testid="target-card-ios"]').exists()).toBe(true)
    expect(wrapper.find('[data-testid="target-status-ios"]').text()).toBe('Not supported')
    expect(probeToolchainsMock).toHaveBeenCalledTimes(1)
  })

  it('falls back to shown for an invalid stored preference', () => {
    for (const bad of [
      'not-json{',
      '{"showIosCard":"yes"}',
      '{"showIosCard":1}',
      '[]',
      '{}',
    ]) {
      localStorage.setItem(TOOLCHAIN_DISPLAY_PREFS_KEY, bad)
      const wrapper = mountWorkspace({ targets: hostTargets() })
      expect(wrapper.find('[data-testid="target-card-ios"]').exists()).toBe(true)
      expect((wrapper.find('[data-testid="toolchain-show-ios"]').element as HTMLInputElement).checked).toBe(true)
      wrapper.unmount()
      localStorage.clear()
    }
  })

  it('the toggle is a real checkbox: keyboard-focusable and change-driven', async () => {
    // attachTo is required for focus/activeElement to work in happy-dom:
    // a detached wrapper never becomes the document's active element.
    const wrapper = mountWorkspace({ targets: hostTargets() }, document.body)
    const toggle = wrapper.find('[data-testid="toolchain-show-ios"]')
    expect(toggle.element.tagName).toBe('INPUT')
    expect(toggle.attributes('type')).toBe('checkbox')
    expect(toggle.attributes('disabled')).toBeUndefined()
    // Keyboard-operable by native semantics: a real checkbox receives
    // focus and toggles on Space without any custom key handler, so
    // focusability + the change-driven hide/show below is the lock.
    // (A synthetic click does not flip a checkbox in happy-dom, so the
    // toggle itself is exercised via the change event, as in
    // setIosChecked — not via a click that proves nothing here.)
    ;(toggle.element as HTMLInputElement).focus()
    expect(document.activeElement).toBe(toggle.element)
    await setIosChecked(wrapper, false)
    expect(wrapper.find('[data-testid="target-card-ios"]').exists()).toBe(false)
    await setIosChecked(wrapper, true)
    expect(wrapper.find('[data-testid="target-card-ios"]').exists()).toBe(true)
    wrapper.unmount()
  })

  it('hiding the iOS card does not disturb project switching', async () => {
    const wrapper = mountWorkspace()
    await setIosChecked(wrapper, false)
    expect(wrapper.find('[data-testid="current-directory"]').text()).toContain('marguerite-android')
    await wrapper.find('[data-testid="project-wechat"]').trigger('click')
    expect(wrapper.find('[data-testid="current-directory"]').text()).toContain('marguerite-mini')
    expect(wrapper.find('[data-testid="target-card-ios"]').exists()).toBe(false)
  })
})
