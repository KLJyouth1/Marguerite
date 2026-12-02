// @vitest-environment happy-dom

import { createApp, nextTick } from 'vue'
import { afterEach, describe, expect, it } from 'vitest'
import i18n from '@/i18n'
import type { CriticReview } from '@/api/governance'
import ReviewCard from './ReviewCard.vue'

const mounted: Array<ReturnType<typeof createApp>> = []

afterEach(() => {
  mounted.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
})

function review(overrides: Partial<CriticReview> = {}): CriticReview {
  return {
    id: 'rev-1',
    session: 'ws.s1',
    task: 'write the release notes',
    artifact: 'notes.md body',
    artifact_sha256: 'abc',
    executor_model: 'deepseek-v4-flash',
    critic_model: 'deepseek-v4-pro',
    heterogeneous_model: true,
    context_isolated: true,
    status: 'completed',
    sent_back: false,
    verdict: { approved: true, summary: 'solid', issues: [] },
    resolution: null,
    resolved_reason: null,
    created_at_ms: 0,
    resolved_at_ms: null,
    ...overrides,
  }
}

function mount(props: Record<string, unknown> = {}, listeners: Record<string, unknown> = {}) {
  i18n.global.locale.value = 'en'
  const root = document.createElement('div')
  document.body.appendChild(root)
  const app = createApp(ReviewCard, { ...props, ...listeners })
  app.use(i18n)
  app.mount(root)
  mounted.push(app)
  return root
}

describe('ReviewCard', () => {
  it('renders nothing without a review (host decides the empty state)', async () => {
    const root = mount({ review: null })
    await nextTick()
    expect(root.querySelector('.critic-card')).toBeNull()
  })

  it('marks an approved review as approved with the critic model visible', async () => {
    const root = mount({ review: review() })
    await nextTick()
    expect(root.querySelector('.critic-card__verdict--ok')?.textContent).toContain('Approved')
    expect(root.textContent).toContain('deepseek-v4-pro')
    expect(root.querySelector('.critic-card__actions')).toBeNull()
  })

  it('shows every issue with its evidence for a sent-back review and offers resolution', async () => {
    const root = mount({
      review: review({
        verdict: {
          approved: false,
          summary: 'missing pieces',
          issues: [
            { severity: 'critical', kind: 'scope', evidence: '§3 unimplemented', suggestion: 'implement' },
            { severity: 'minor', kind: 'style', evidence: 'line 42', suggestion: '' },
          ],
        },
        sent_back: true,
      }),
    })
    await nextTick()
    expect(root.querySelector('.critic-card__verdict--bad')?.textContent).toContain('Sent back')
    const issues = Array.from(root.querySelectorAll('.critic-card__issue'))
    expect(issues).toHaveLength(2)
    expect(issues[0]?.textContent).toContain('§3 unimplemented')
    // 证据强制可见；空 suggestion 不渲染占位行。
    expect(issues[1]?.querySelector('.critic-card__issue-suggestion')).toBeNull()
    const buttons = Array.from(root.querySelectorAll('button.critic-card__btn'))
    expect(buttons).toHaveLength(2)
  })

  it('emits rework resolution with the review id', async () => {
    const resolutions: Array<{ id: string; resolution: string }> = []
    const root = mount({ review: review({ sent_back: true }) }, {
      onResolve: (p: { id: string; resolution: string }) => resolutions.push(p),
    })
    await nextTick()
    const buttons = Array.from(root.querySelectorAll('button.critic-card__btn'))
    ;(buttons[0] as HTMLButtonElement).click()
    await nextTick()
    expect(resolutions).toEqual([{ id: 'rev-1', resolution: 'rework' }])
  })

  it('disables resolution buttons while busy', async () => {
    const resolutions: unknown[] = []
    const root = mount({ review: review({ sent_back: true }), busy: true }, {
      onResolve: (p: unknown) => resolutions.push(p),
    })
    await nextTick()
    const buttons = Array.from(root.querySelectorAll('button.critic-card__btn'))
    expect(buttons.every(b => (b as HTMLButtonElement).disabled)).toBe(true)
    ;(buttons[0] as HTMLButtonElement).click()
    await nextTick()
    expect(resolutions).toEqual([])
  })
})
