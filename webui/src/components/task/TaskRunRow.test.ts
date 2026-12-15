// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from 'vitest'
import { createApp, nextTick, type App } from 'vue'
import { createI18n } from 'vue-i18n'
import TaskRunRow from './TaskRunRow.vue'
import {
  RUN_NOW_MS,
  missingFieldsCard,
  runningCard,
  terminalUnverifiedCard,
  unknownWireCard,
} from '@/fixtures/taskRunLiveness'

const i18n = createI18n({
  legacy: false,
  locale: 'en',
  messages: {
    en: {
      workbench: {
        runtime: {
          quality: {
            verdictValue: { passed: 'Verified', failed: 'Verification failed', unverified: 'Not verified', unknown: 'Inconclusive' },
          },
        },
      },
      engineHealth: {
        runDiag: { runs: { noEvidence: 'no evidence' } },
      },
    },
  },
})

const apps: App[] = []

function mountRow(card: unknown, nowMs = RUN_NOW_MS) {
  const root = document.createElement('table')
  const body = document.createElement('tbody')
  root.appendChild(body)
  document.body.appendChild(root)
  const app = createApp(TaskRunRow, { card, nowMs })
  app.use(i18n)
  app.mount(body)
  apps.push(app)
  return root
}

afterEach(() => {
  apps.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
})

describe('TaskRunRow', () => {
  it('renders real run identity/state/step/heartbeat/elapsed/evidence at a fixed now', async () => {
    const root = mountRow(runningCard)
    await nextTick()
    const row = root.querySelector('[data-testid="task-run-row"]')!
    expect(row.getAttribute('data-state')).toBe('running')
    expect(root.querySelector('[data-testid="run-row-id"]')?.textContent).toContain('run-running')
    expect(root.querySelector('[data-testid="run-row-state"]')?.textContent).toContain('running')
    expect(root.querySelector('[data-testid="run-row-step"]')?.textContent).toContain('2/5')
    expect(root.querySelector('[data-testid="run-row-heartbeat"]')?.textContent).toContain('5s')
    expect(root.querySelector('[data-testid="run-row-elapsed"]')?.textContent).toContain('1m 5s')
    expect(root.querySelector('[data-testid="run-row-evidence"]')?.textContent).toContain('alive')
    expect(root.querySelector('[data-testid="run-row-verdict"]')?.textContent).toContain('unverified')
  })

  it('renders — for every missing field and does not invent 0/100%/title', async () => {
    const root = mountRow(missingFieldsCard)
    await nextTick()
    for (const name of ['step', 'heartbeat', 'elapsed', 'stall', 'evidence']) {
      expect(root.querySelector(`[data-testid="run-row-${name}"]`)?.textContent?.trim()).toBe('—')
    }
    expect(root.textContent).not.toContain('currentStepTitle')
  })

  it('keeps an invalid backend state unknown and exposes rawState', async () => {
    const root = mountRow(unknownWireCard)
    await nextTick()
    const row = root.querySelector('[data-testid="task-run-row"]')!
    expect(row.getAttribute('data-state')).toBe('unknown')
    expect(row.getAttribute('data-raw-state')).toBe('mystery')
    expect(root.querySelector('[data-testid="run-row-state"]')?.textContent).toContain('unknown')
    expect(root.querySelector('[data-testid="run-row-state"]')?.textContent).toContain('mystery')
  })

  it('never turns succeeded+unverified into a completion/verified claim', async () => {
    const root = mountRow(terminalUnverifiedCard)
    await nextTick()
    const completion = root.querySelector('[data-testid="run-row-completion"]')!
    expect(completion.getAttribute('data-can-claim-complete')).toBe('false')
    expect(completion.textContent?.trim()).toBe('Not verified')
  })
})
