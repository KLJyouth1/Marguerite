// @vitest-environment happy-dom

import { createApp, nextTick } from 'vue'
import { afterEach, describe, expect, it } from 'vitest'
import i18n from '@/i18n'
import type { Blueprint } from '@/api/governance'
import BlueprintCard from './BlueprintCard.vue'

const mounted: Array<ReturnType<typeof createApp>> = []

afterEach(() => {
  mounted.splice(0).forEach(app => app.unmount())
  document.body.innerHTML = ''
  window.prompt = () => null
})

function blueprint(overrides: Partial<Blueprint> = {}): Blueprint {
  return {
    id: 'bp-1',
    session: 'ws.s1',
    task: 'ship the feature',
    kind: 'complex',
    status: 'draft',
    version: 1,
    goal: 'land W2',
    steps: [{ title: 'draft', detail: 'write the plan' }],
    constraints: ['no regressions'],
    acceptance: ['gate green'],
    risks: ['scope creep'],
    created_at_ms: 0,
    decided_at_ms: null,
    decided_by: null,
    revision_note: null,
    ...overrides,
  }
}

function mount(props: Record<string, unknown> = {}, listeners: Record<string, unknown> = {}) {
  i18n.global.locale.value = 'en'
  const root = document.createElement('div')
  document.body.appendChild(root)
  const app = createApp(BlueprintCard, { ...props, ...listeners })
  app.use(i18n)
  app.mount(root)
  mounted.push(app)
  return root
}

describe('BlueprintCard', () => {
  it('renders nothing without a blueprint', async () => {
    const root = mount({ blueprint: null })
    await nextTick()
    expect(root.querySelector('.bp-card')).toBeNull()
  })

  it('renders the skeleton (goal/steps/constraints/acceptance/risks) for a draft', async () => {
    const root = mount({ blueprint: blueprint() })
    await nextTick()
    expect(root.querySelector('.bp-card__status--partial')?.textContent).toContain('Draft')
    expect(root.querySelector('.bp-card__goal')?.textContent).toContain('land W2')
    expect(root.querySelectorAll('.bp-card__step')).toHaveLength(1)
    expect(root.textContent).toContain('no regressions')
    expect(root.textContent).toContain('gate green')
    expect(root.textContent).toContain('scope creep')
  })

  it('emits approve for a draft and hides approve once approved', async () => {
    const approved: string[] = []
    const root = mount({ blueprint: blueprint() }, { onApprove: (id: string) => approved.push(id) })
    await nextTick()
    const buttons = Array.from(root.querySelectorAll('button'))
    expect(buttons.length).toBe(3)
    const approveBtn = buttons.find(b => b.textContent?.includes('Approve')) as HTMLButtonElement
    approveBtn.click()
    await nextTick()
    expect(approved).toEqual(['bp-1'])

    const root2 = mount({ blueprint: blueprint({ status: 'approved' }) })
    await nextTick()
    const buttons2 = Array.from(root2.querySelectorAll('button')).map(b => b.textContent ?? '')
    expect(buttons2.some(txt => txt.includes('Approve'))).toBe(false)
    expect(buttons2.some(txt => txt.includes('Reject'))).toBe(true)
    expect(root2.querySelector('.bp-card__status--ok')?.textContent).toContain('Approved')
  })

  it('collects a revision note and emits revise; empty note emits nothing', async () => {
    const revisions: Array<{ id: string; note: string }> = []
    const root = mount({ blueprint: blueprint() }, {
      onRevise: (p: { id: string; note: string }) => revisions.push(p),
    })
    await nextTick()
    const buttons = Array.from(root.querySelectorAll('button'))
    const reviseBtn = buttons.find(b => b.textContent?.includes('Revise')) as HTMLButtonElement

    window.prompt = () => '  tighten scope  '
    reviseBtn.click()
    await nextTick()
    expect(revisions).toEqual([{ id: 'bp-1', note: 'tighten scope' }])

    window.prompt = () => '   '
    reviseBtn.click()
    await nextTick()
    expect(revisions).toHaveLength(1)
  })
})
