// @vitest-environment happy-dom
import { afterEach, beforeEach, describe, expect, it } from 'vitest'
import { createApp, nextTick, type App } from 'vue'

import i18n from '@/i18n'
import {
  emptyBriefSections,
  type BriefRecord,
  type BriefSections,
} from '@/composables/chat/useBriefState'
import TaskBriefCard from './TaskBriefCard.vue'

function record(overrides: Partial<BriefRecord> = {}): BriefRecord {
  return {
    briefId: 'brief-1',
    sessionKey: 'agent:main:webchat:conv-1',
    revision: 1,
    profileId: 'default',
    verbatim: 'please ship the background panel by friday',
    brief: emptyBriefSections(),
    phase: 'draft',
    runId: '',
    taskId: '',
    conflict: false,
    errorCode: '',
    updatedAt: Date.now(),
    ...overrides,
  }
}

function filledBrief(): BriefSections {
  return {
    goal: 'Ship the panel',
    background: 'Redesign week',
    resources: [{ label: 'Spec', ref: 'docs/spec.md' }],
    constraints: [{ text: 'No new RPC', kind: 'hard' }],
    steps: [
      { title: 'Build card', detail: 'vue component', parallelizable: true },
      { title: 'Wire events', detail: '', parallelizable: false },
    ],
    acceptance: [{ text: 'gates green' }],
    deliverableFormat: 'PR + logs',
    openQuestions: [{ text: 'Dark mode?', blocking: true }],
  }
}

let apps: App[] = []

function mountCard(props: Record<string, unknown>) {
  const root = document.createElement('div')
  document.body.appendChild(root)
  const app = createApp(TaskBriefCard, props as never)
  app.use(i18n)
  app.mount(root)
  apps.push(app)
  return { app, root }
}

async function click(el: Element) {
  ;(el as HTMLElement).click()
  await nextTick()
  await nextTick()
}

beforeEach(() => {
  i18n.global.locale.value = 'en'
  i18n.global.mergeLocaleMessage('en', {
    chat: {
      brief: {
        label: 'Task brief',
        trigger: 'Generate task brief',
        verbatimLabel: 'Your original request',
        empty: 'Not provided',
        revision: 'rev {n}',
        conflict: 'Another update changed this brief. Reload before editing.',
        executingNote: 'Brief confirmed — progress follows the activity stream.',
        doneNote: 'Brief completed.',
        parallelBadge: 'Parallelizable',
        blockingBadge: 'Blocking',
        rowTitle: 'Title',
        rowDetail: 'Detail',
        rowRef: 'Reference',
        rowKind: 'Kind',
        working: { distill: 'Distilling…', update: 'Saving…', confirm: 'Confirming…', reload: 'Reloading…' },
        phase: { draft: 'Draft', edited: 'Edited', confirmed: 'Confirmed', executing: 'Executing', done: 'Done' },
        sections: {
          goal: 'Goal',
          background: 'Background',
          resources: 'Resources',
          constraints: 'Constraints & red lines',
          steps: 'Steps',
          acceptance: 'Acceptance',
          deliverable: 'Deliverable format',
          openQuestions: 'Open questions',
        },
        actions: {
          expand: 'Expand brief',
          collapse: 'Collapse brief',
          confirmRun: 'Confirm & run',
          regenerate: 'Regenerate',
          edit: 'Edit',
          save: 'Save',
          cancel: 'Cancel',
          reload: 'Reload latest',
          addRow: 'Add item',
          removeRow: 'Remove',
        },
        errors: {
          llmUnavailable: 'The distillation model is unavailable right now — retry when ready.',
          methodUnavailable: 'This gateway build does not expose brief methods. Restart with the latest build.',
          unknown: 'The brief request failed. Try again.',
        },
      },
    },
  })
})

afterEach(() => {
  apps.forEach(app => app.unmount())
  apps = []
  document.body.innerHTML = ''
})

describe('TaskBriefCard', () => {
  it('starts collapsed to a one-line answer-first summary (process ≠ answer)', async () => {
    const { root } = mountCard({ brief: record({ brief: filledBrief() }) })
    const summary = root.querySelector('[data-testid="brief-summary"]')
    expect(summary?.textContent?.trim()).toBe('Ship the panel')
    const toggle = root.querySelector('[data-testid="brief-toggle"]')
    expect(toggle?.getAttribute('aria-expanded')).toBe('false')
    await click(toggle!)
    expect(root.querySelector('[data-testid="brief-toggle"]')?.getAttribute('aria-expanded')).toBe('true')
  })

  it('shows an executable-at-a-glance summary without opening every section', () => {
    const { root } = mountCard({ brief: record({ brief: filledBrief() }) })
    const glance = root.querySelector('[data-testid="brief-glance"]')
    expect(glance).not.toBeNull()
    expect(glance?.textContent).toContain('2')
    expect(glance?.textContent).toContain('1')
    expect(glance?.textContent).toContain('PR + logs')
    // 详情使用 v-show 保留编辑状态；折叠时步骤在隐藏容器中，序号在展开用例里验证。
    const body = root.querySelector('[id^="brief-card-body-"]') as HTMLElement | null
    expect(body?.style.display).toBe('none')
  })

  it('numbers execution steps after expanding the contract', async () => {
    const { root } = mountCard({ brief: record({ brief: filledBrief() }) })
    await click(root.querySelector('[data-testid="brief-toggle"]')!)
    const stepNumbers = root.querySelectorAll('[data-testid="brief-step-index"]')
    expect(stepNumbers).toHaveLength(2)
    expect(Array.from(stepNumbers).map(el => el.textContent?.trim())).toEqual(['1', '2'])
  })

  it('falls back to the truncated verbatim when no goal distilled yet', () => {
    const { root } = mountCard({ brief: record() })
    expect(root.querySelector('[data-testid="brief-summary"]')?.textContent)
      .toContain('please ship the background panel')
  })

  it('renders every empty section as honest “Not provided” (no fake placeholders)', () => {
    const { root } = mountCard({ brief: record() })
    const empties = root.querySelectorAll('[data-testid^="brief-empty-"]')
    expect(empties.length).toBe(5) // resources/constraints/steps/acceptance/openQuestions
    empties.forEach(el => expect(el.textContent).toContain('Not provided'))
    const goal = root.querySelector('[data-testid="brief-section-goal"]')
    expect(goal?.textContent).toContain('Not provided')
  })

  it('shows the verbatim quote line and parallel/blocking markers', () => {
    const { root } = mountCard({ brief: record({ brief: filledBrief() }) })
    expect(root.querySelector('[data-testid="brief-verbatim"] blockquote')?.textContent)
      .toContain('please ship the background panel by friday')
    expect(root.querySelector('[data-testid="brief-parallel-badge"]')).not.toBeNull()
    expect(root.querySelector('[data-testid="brief-blocking-badge"]')?.textContent)
      .toContain('Blocking')
  })

  it('inline edit round-trip: goal textarea → save emits {briefId, sections}', async () => {
    const updates: Array<[string, BriefSections]> = []
    const { root } = mountCard({
      brief: record({ brief: filledBrief() }),
      onUpdate: (id: string, sections: BriefSections) => { updates.push([id, sections]) },
    })
    await click(root.querySelector('[data-testid="brief-edit-goal"]')!)
    const area = root.querySelector('[data-testid="brief-input-goal"]') as HTMLTextAreaElement
    expect(area.value).toBe('Ship the panel')
    area.value = 'Ship the panel tonight'
    area.dispatchEvent(new Event('input'))
    await nextTick()
    await click(root.querySelector('[data-testid="brief-save"]')!)
    expect(updates).toHaveLength(1)
    expect(updates[0][0]).toBe('brief-1')
    expect(updates[0][1].goal).toBe('Ship the panel tonight')
    // untouched sections travel along so brief.update stays whole-object.
    expect(updates[0][1].steps).toHaveLength(2)
  })

  it('list editing: add / remove rows for steps before saving', async () => {
    const updates: Array<[string, BriefSections]> = []
    const { root } = mountCard({
      brief: record({ brief: filledBrief() }),
      onUpdate: (id: string, sections: BriefSections) => { updates.push([id, sections]) },
    })
    await click(root.querySelector('[data-testid="brief-edit-steps"]')!)
    await click(root.querySelector('[data-testid="brief-add-steps"]')!)
    expect(root.querySelectorAll('[data-testid^="brief-row-steps-"]').length).toBe(3)
    const checkboxes = root.querySelectorAll<HTMLInputElement>(
      '[data-testid^="brief-row-steps-"] input[type="checkbox"]',
    )
    checkboxes[2].checked = true
    checkboxes[2].dispatchEvent(new Event('change'))
    await nextTick()
    await click(root.querySelector('[data-testid="brief-save"]')!)
    expect(updates[0][1].steps).toHaveLength(3)
    expect(updates[0][1].steps[2]).toEqual({ title: '', detail: '', parallelizable: true })
  })

  it('confirm emits with the briefId; pending action swaps label and locks buttons', async () => {
    const confirms: string[] = []
    const brief = record({
      brief: { ...filledBrief(), openQuestions: [{ text: 'Optional?', blocking: false }] },
      phase: 'edited',
    })
    const { app, root } = mountCard({
      brief,
      pendingAction: null,
      onConfirm: (id: string) => { confirms.push(id) },
    })
    const confirmBtn = root.querySelector<HTMLButtonElement>('[data-testid="brief-confirm"]')!
    expect(confirmBtn.disabled).toBe(false)
    await click(confirmBtn)
    expect(confirms).toEqual(['brief-1'])
    app.unmount()
    apps = apps.filter(instance => instance !== app)

    const { root: busyRoot } = mountCard({ brief, pendingAction: 'confirm' })
    const busyBtn = busyRoot.querySelector<HTMLButtonElement>('[data-testid="brief-confirm"]')!
    expect(busyBtn.disabled).toBe(true)
    expect(busyBtn.textContent).toContain('Confirming…')
  })

  it('blocks confirm while any blocking question has no explicit resolution/answer', async () => {
    const confirms: string[] = []
    const { root } = mountCard({
      brief: record({ brief: filledBrief(), phase: 'edited' }),
      onConfirm: (id: string) => { confirms.push(id) },
    })
    const button = root.querySelector<HTMLButtonElement>('[data-testid="brief-confirm"]')!
    expect(button.disabled).toBe(true)
    await click(button)
    expect(confirms).toEqual([])
    expect(root.querySelector('[data-testid="brief-blocking-unresolved"]')?.textContent)
      .toContain('Blocking: Dark mode?')
  })

  it('does not infer resolution from an answer-like field absent from the verified contract', () => {
    const question = { text: 'Unanswered on the wire', blocking: true }
    const { root } = mountCard({
      brief: record({
        brief: { ...filledBrief(), openQuestions: [question] },
        phase: 'edited',
      }),
    })
    expect(root.querySelector<HTMLButtonElement>('[data-testid="brief-confirm"]')?.disabled).toBe(true)
  })

  it('does not trust unverified resolved/answer extras before the full resolution contract is confirmed', async () => {
    const confirms: string[] = []
    const { root } = mountCard({
      brief: record({
        brief: {
          ...filledBrief(),
          openQuestions: [{
            text: 'Unverified extra fields must not bypass the block',
            blocking: true,
            resolved: true,
            answer: 'some text',
          }],
        } as unknown as BriefSections,
        phase: 'edited',
      }),
      onConfirm: (id: string) => { confirms.push(id) },
    })
    const button = root.querySelector<HTMLButtonElement>('[data-testid="brief-confirm"]')!
    expect(button.disabled).toBe(true)
    await click(button)
    expect(confirms).toEqual([])
  })

  it('allows confirmation when there are only non-blocking questions', async () => {
    const confirms: string[] = []
    const { root } = mountCard({
      brief: record({
        brief: { ...filledBrief(), openQuestions: [{ text: 'Optional', blocking: false }] },
        phase: 'edited',
      }),
      onConfirm: (id: string) => { confirms.push(id) },
    })
    const button = root.querySelector<HTMLButtonElement>('[data-testid="brief-confirm"]')!
    expect(button.disabled).toBe(false)
    await click(button)
    expect(confirms).toEqual(['brief-1'])
  })

  it('stubs without a briefId cannot confirm or edit, but keep retry via regenerate', async () => {
    const regenerates: string[] = []
    const { root } = mountCard({
      brief: record({ briefId: '', errorCode: 'llm_unavailable', verbatim: 'retry me' }),
      onRegenerate: (id: string) => { regenerates.push(id) },
    })
    expect(root.querySelector<HTMLButtonElement>('[data-testid="brief-confirm"]')?.disabled).toBe(true)
    expect(root.querySelector('[data-testid="brief-edit-goal"]')).toBeNull()
    const error = root.querySelector('[data-testid="brief-error"]')
    expect(error?.getAttribute('data-code')).toBe('llm_unavailable')
    expect(error?.textContent).toContain('distillation model is unavailable')
    await click(root.querySelector('[data-testid="brief-regenerate"]')!)
    expect(regenerates).toEqual([''])
  })

  it('old-gateway records degrade with a restart-hint instead of a hard error', () => {
    const { root } = mountCard({
      brief: record({ briefId: '', errorCode: 'method_not_found', verbatim: 'hi' }),
    })
    expect(root.querySelector('[data-testid="brief-error"]')?.textContent)
      .toContain('does not expose brief methods')
  })

  it('revision conflict blocks editing and offers reload with the briefId', async () => {
    const reloads: string[] = []
    const brief = record({ brief: filledBrief(), conflict: true })
    const { root } = mountCard({
      brief,
      onReload: (id: string) => { reloads.push(id) },
    })
    // Banner + reload affordance render for real briefs under conflict.
    expect(root.querySelector('[data-testid="brief-conflict"]')).not.toBeNull()
    await click(root.querySelector('[data-testid="brief-reload"]')!)
    expect(reloads).toEqual(['brief-1'])
    // Editing is locked out while conflicted (a blind save would overwrite).
    expect(root.querySelector<HTMLButtonElement>('[data-testid="brief-edit-goal"]')?.disabled).toBe(true)
    expect(root.querySelector<HTMLButtonElement>('[data-testid="brief-confirm"]')?.disabled).toBe(true)
  })

  it('executing/done phases replace action buttons with a run note', () => {
    const { root } = mountCard({
      brief: record({ phase: 'executing', runId: 'run-abc-123456', brief: filledBrief() }),
    })
    expect(root.querySelector('[data-testid="brief-confirm"]')).toBeNull()
    expect(root.querySelector('[data-testid="brief-regenerate"]')).toBeNull()
    const note = root.querySelector('[data-testid="brief-executing-note"]')
    expect(note?.textContent).toContain('progress follows the activity stream')
    expect(note?.textContent).toContain('run-abc-')
  })
})
