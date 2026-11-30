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
 * Run from the webui: `npm run test:unit -- CodingWorkspace.toolchain`
 */
import { describe, expect, it } from 'vitest'
import { mount } from '@vue/test-utils'
import CodingWorkspace from './CodingWorkspace.vue'
import type { TargetStatus } from './CodingWorkspace.vue'

function mountWorkspace(props: { targets?: TargetStatus[] } = {}) {
  return mount(CodingWorkspace, { props })
}

const CARD_IDS = ['android', 'wechat', 'ios', 'web'] as const

describe('CodingWorkspace — toolchain cards default to Not checked', () => {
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

  it('explains that detection is not wired in this layer', () => {
    const wrapper = mountWorkspace()
    const note = wrapper.find('[data-testid="target-detection-note"]')
    expect(note.exists()).toBe(true)
    expect(note.text()).toContain('not wired in this layer')
    expect(note.text()).toContain('unknown, not missing')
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
          id: 'web', label: 'Web / Desktop', subtitle: 'Tauri webui · existing desktop shell',
          toolchain: 'detected', toolchainDetail: 'Probe ran: node v22 + npm present.',
          checklist: [{ label: 'Node / npm available', done: true }],
          lastBuild: null, lastRun: null,
        },
      ],
    })
    expect(wrapper.find('[data-testid="target-status-android"]').text()).toBe('Missing')
    expect(wrapper.find('[data-testid="target-status-web"]').text()).toBe('Detected')
    expect(wrapper.find('[data-testid="target-card-web"]').find('.target__check').text()).toBe('✓')
  })

  it('project switching still works after the honesty fix', async () => {
    const wrapper = mountWorkspace()
    expect(wrapper.find('[data-testid="current-directory"]').text()).toContain('marguerite-android')
    await wrapper.find('[data-testid="project-wechat"]').trigger('click')
    expect(wrapper.find('[data-testid="current-directory"]').text()).toContain('marguerite-mini')
  })
})
