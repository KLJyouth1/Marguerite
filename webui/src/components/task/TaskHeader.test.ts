// @vitest-environment happy-dom
import { afterEach, describe, expect, it } from 'vitest'
import { createApp, nextTick, type App } from 'vue'
import { createI18n } from 'vue-i18n'
import TaskHeader from './TaskHeader.vue'

const i18n = createI18n({
  legacy: false,
  locale: 'en',
  messages: {
    task: {
      title: 'Task',
      subtitle: 'Progress',
      refresh: 'Refresh',
      runStatus: { idle: 'Idle', running: 'Running', completed: 'Completed', partial: 'Partial', failed: 'Failed' },
    },
    workbench: { runtime: { quality: { verdictValue: { unverified: 'Not verified' } } } },
  },
})

const apps: App[] = []

async function mountHeader(status: 'completed', canClaimComplete?: boolean) {
  const root = document.createElement('div')
  document.body.appendChild(root)
  const app = createApp(TaskHeader, { status, canClaimComplete })
  app.use(i18n)
  app.mount(root)
  apps.push(app)
  await nextTick()
  return root
}

afterEach(() => {
  apps.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
})

describe('TaskHeader completion claim', () => {
  it('does not present legacy completed as verified when no completion evidence exists', async () => {
    const root = await mountHeader('completed', false)
    const badge = root.querySelector<HTMLElement>('[data-testid="task-completion-claim"]')!
    expect(badge.getAttribute('data-can-claim-complete')).toBe('false')
    expect(badge.textContent).toContain('Not verified')
    expect(badge.classList.contains('task-header__status--partial')).toBe(true)
    expect(badge.classList.contains('task-header__status--completed')).toBe(false)
  })

  it('keeps the passing gate completion badge when explicitly attested', async () => {
    const root = await mountHeader('completed', true)
    const badge = root.querySelector<HTMLElement>('[data-testid="task-completion-claim"]')!
    expect(badge.getAttribute('data-can-claim-complete')).toBe('true')
    expect(badge.textContent).toContain('Completed')
  })
})
