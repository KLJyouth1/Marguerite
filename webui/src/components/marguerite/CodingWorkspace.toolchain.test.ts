// @vitest-environment happy-dom
/**
 * CodingWorkspace.toolchain.test.ts — toolchain cards are honest by default.
 *
 * Context (GAP-AUDIT C4, 2026-11-29): the old defaults hardcoded probe
 * outcomes — Android/WeChat 'missing', Web/Desktop 'detected' — with no
 * probe behind them. No detection channel exists in the repo (verified
 * 2026-11-30: webui has no @tauri-apps/api, no invoke() usage; the
 * gateway doctor.status / Tauri doctor_check check config/api_key/mcp/
 * skills/sandbox/engine only; lib.rs has zero gradle/simctl/xcrun/
 * WeChat/node/npm probing), so the fix is the honest minimal one:
 * every default card reads "Not checked" (unknown, not missing), and
 * real results can only arrive via the `targets` prop from a host.
 *
 * Update (2026-11-30, toolchain_probe): the probe is now wired —
 * CodingWorkspace calls the Tauri `toolchain_probe` command on mount
 * (unless a host passes `targets`) via useToolchainProbe. The note copy
 * changed from "not wired in this layer" to the probe description, but
 * every honesty assertion below still holds: defaults stay Not checked,
 * a failed probe never becomes Missing, and host-supplied results
 * (now including 'unsupported') still render.
 *
 * Run from the webui: `npm run test:unit -- CodingWorkspace.toolchain`
 */
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { flushPromises, mount } from '@vue/test-utils'
import i18n from '@/i18n'
import CodingWorkspace from './CodingWorkspace.vue'
import type { TargetStatus } from './CodingWorkspace.vue'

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

function mountWorkspace(props: { targets?: TargetStatus[] } = {}) {
  return mount(CodingWorkspace, { props, global: { plugins: [i18n] } })
}

const CARD_IDS = ['android', 'wechat', 'ios', 'web'] as const

describe('CodingWorkspace — toolchain cards default to Not checked', () => {
  beforeEach(() => {
    probeToolchainsMock.mockReset()
    // Default: the probe never settles, so the mount-time probe changes
    // nothing in these tests — cards stay exactly as mounted.
    probeToolchainsMock.mockImplementation(() => new Promise(() => {}))
  })

  it('shows all four targets as Not checked by default', () => {
    const wrapper = mountWorkspace()
    for (const id of CARD_IDS) {
      const badge = wrapper.find(`[data-testid="target-status-${id}"]`)
      expect(badge.exists()).toBe(true)
      expect(badge.text()).toBe('Not checked')
    }
  })

  it('never renders a Detected or Missing badge by default', () => {
    // NOTE: the words "Detected"/"Missing" still occur in the explanatory
    // note ("'Missing' is only shown when a probe ran..."), so assert on
    // the badges themselves, not on the whole cards block.
    const wrapper = mountWorkspace()
    for (const id of CARD_IDS) {
      const badge = wrapper.find(`[data-testid="target-status-${id}"]`).text()
      expect(badge).not.toBe('Detected')
      expect(badge).not.toBe('Missing')
      expect(badge).not.toBe('Partial')
    }
  })

  it('says the status is unknown, not missing, on every default card', () => {
    const wrapper = mountWorkspace()
    for (const id of CARD_IDS) {
      const card = wrapper.find(`[data-testid="target-card-${id}"]`)
      const detail = card.find('.target__detail').text()
      expect(detail).toContain('Not checked')
      // Android/WeChat/Web say "unknown, not missing"; iOS says
      // "unsupported, not missing" — both refuse the missing label.
      expect(detail.includes('unknown') || detail.includes('unsupported')).toBe(true)
      expect(detail).toContain('not missing')
    }
    expect(wrapper.find('.target__detail').text()).not.toContain('not detected')
  })

  it('renders checklist items as unknown (?) by default, never as done', () => {
    const wrapper = mountWorkspace()
    const cards = wrapper.find('[data-testid="target-cards"]')
    const marks = cards.findAll('.target__check')
    expect(marks.length).toBe(12)
    for (const mark of marks) {
      expect(mark.text()).toBe('?')
      expect(mark.classes()).toContain('target__check--unknown')
      expect(mark.classes()).not.toContain('target__check--done')
    }
  })

  it('explains that the probe runs on mount and Not checked means unknown', () => {
    const wrapper = mountWorkspace()
    const note = wrapper.find('[data-testid="target-detection-note"]')
    expect(note.exists()).toBe(true)
    expect(note.text()).toContain('toolchain_probe')
    expect(note.text()).toContain('unknown, not missing')
    expect(note.text()).toContain('Missing')
  })

  it('terminal seeds no longer claim a probe outcome', () => {
    const wrapper = mountWorkspace()
    const terminal = wrapper.find('[data-testid="terminal-pane"]')
    expect(terminal.text()).toContain('not checked in this layer')
    expect(terminal.text()).not.toContain('not detected')
    expect(terminal.text()).not.toContain('toolchain detected')
  })

  it('host-supplied probe results still render (override path preserved)', () => {
    const wrapper = mountWorkspace({
      targets: [
        {
          id: 'android', label: 'Android', subtitle: 'Gradle · emulator AVD · APK build',
          toolchain: 'missing', toolchainDetail: 'Probe ran: gradle not found on PATH.',
          checklist: [{ label: 'Gradle installed', done: false }],
          lastBuild: null, lastRun: null,
        },
        {
          id: 'ios', label: 'iOS Simulator', subtitle: 'Simulator list · build / run',
          toolchain: 'unsupported', toolchainDetail: 'iOS Simulator is only available on macOS (unsupported on this platform, not missing).',
          checklist: [{ label: 'Simulator runtime available', done: false }],
          lastBuild: null, lastRun: null,
        },
        {
          id: 'web', label: 'Web / Desktop', subtitle: 'Tauri webui · existing desktop shell',
          toolchain: 'detected', toolchainDetail: 'Probe ran: node v22 + npm present.',
          checklist: [{ label: 'Node / npm available', done: true }],
          lastBuild: null, lastRun: null,
        },
      ],
    })
    expect(wrapper.find('[data-testid="target-status-android"]').text()).toBe('Missing')
    expect(wrapper.find('[data-testid="target-status-ios"]').text()).toBe('Not supported')
    expect(wrapper.find('[data-testid="target-status-web"]').text()).toBe('Detected')
    expect(wrapper.find('[data-testid="target-card-web"]').find('.target__check').text()).toBe('✓')
    // Unsupported checklist rows render as not-applicable, never as done.
    expect(wrapper.find('[data-testid="target-card-ios"]').find('.target__check').text()).toBe('–')
    expect(wrapper.find('[data-testid="target-card-ios"]').find('.target__check').classes()).toContain('target__check--unknown')
  })

  it('project switching still works after the honesty fix', async () => {
    const wrapper = mountWorkspace()
    expect(wrapper.find('[data-testid="current-directory"]').text()).toContain('marguerite-android')
    await wrapper.find('[data-testid="project-wechat"]').trigger('click')
    expect(wrapper.find('[data-testid="current-directory"]').text()).toContain('marguerite-mini')
  })

  it('auto-probes on mount and maps real results into the cards', async () => {
    probeToolchainsMock.mockResolvedValue({
      ok: true,
      result: {
        probedAt: '2026-11-30T00:53:20Z',
        targets: [
          {
            id: 'android', state: 'detected', detail: 'Gradle 8.5 found on PATH.',
            version: '8.5', checks: [{ label: 'Gradle installed', done: true }],
          },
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
    expect(wrapper.find('[data-testid="target-status-android"]').text()).toBe('Detected')
    expect(wrapper.find('[data-testid="target-status-ios"]').text()).toBe('Not supported')
    // Targets the probe did not return stay Not checked.
    expect(wrapper.find('[data-testid="target-status-wechat"]').text()).toBe('Not checked')
    expect(wrapper.find('[data-testid="target-probed-at"]').text()).toContain('2026-11-30T00:53:20Z')
  })

  it('a failed probe keeps cards Not checked and shows the reason', async () => {
    probeToolchainsMock.mockResolvedValue({
      ok: false,
      result: { probedAt: '2026-11-30T00:53:20Z', targets: [] },
      reason: 'Probe failed: window.__TAURI_INTERNALS__ is not defined',
    })
    const wrapper = mountWorkspace()
    await flushPromises()
    await flushPromises()
    expect(wrapper.find('[data-testid="target-probe-error"]').text()).toContain('__TAURI_INTERNALS__')
    for (const id of CARD_IDS) {
      expect(wrapper.find(`[data-testid="target-status-${id}"]`).text()).toBe('Not checked')
    }
  })

  it('does not auto-probe when the host supplies targets', async () => {
    const wrapper = mountWorkspace({
      targets: [
        {
          id: 'web', label: 'Web / Desktop', subtitle: 'Tauri webui · existing desktop shell',
          toolchain: 'detected', toolchainDetail: 'Probe ran: node v22 + npm present.',
          checklist: [{ label: 'Node / npm available', done: true }],
          lastBuild: null, lastRun: null,
        },
      ],
    })
    await flushPromises()
    expect(probeToolchainsMock).not.toHaveBeenCalled()
    expect(wrapper.find('[data-testid="target-status-web"]').text()).toBe('Detected')
  })

  it('manual re-check runs the probe on demand', async () => {
    probeToolchainsMock.mockResolvedValue({
      ok: true,
      result: {
        probedAt: '2026-11-30T00:53:20Z',
        targets: [
          {
            id: 'web', state: 'detected', detail: 'Node v22.12.0 and npm 10.9.0 found on PATH.',
            version: '22.12.0', checks: [{ label: 'Node available', done: true }],
          },
        ],
      },
      reason: null,
    })
    const wrapper = mountWorkspace({
      targets: [
        {
          id: 'web', label: 'Web / Desktop', subtitle: 'Tauri webui · existing desktop shell',
          toolchain: 'unchecked', toolchainDetail: 'Not checked — host supplied.',
          checklist: [{ label: 'Node / npm available', done: false }],
          lastBuild: null, lastRun: null,
        },
      ],
    })
    await flushPromises()
    expect(probeToolchainsMock).not.toHaveBeenCalled()
    await wrapper.find('[data-testid="target-reprobe"]').trigger('click')
    await flushPromises()
    await flushPromises()
    expect(probeToolchainsMock).toHaveBeenCalledTimes(1)
    expect(wrapper.find('[data-testid="target-status-web"]').text()).toBe('Detected')
  })
})
