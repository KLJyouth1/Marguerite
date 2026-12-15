// @vitest-environment happy-dom
//
// 成员详情四页签 + 答复不重复（设计稿 §4.6）。
//
// 这里锁的是三件事：
//   1. 页签顺序固定（思考 / 工具 / 结论 / 产物），计数来自真实数据；
//   2. 触顶必须写明（产物 32 条 / 思考 6000 字 / 工具 40 条 / 思考轮 40 轮 / 结论 1200 字），
//      不让清单假装完整；
//   3. 正文里已经有答复时块内不重复渲染。
import { describe, expect, it } from 'vitest'
import { createApp, h, nextTick } from 'vue'
import i18n from '@/i18n'
import OrchestrationRunCard from './OrchestrationRunCard.vue'
import type {
  OrchestrationMember,
  OrchestrationRun,
  OrchestrationToolRow,
} from '@/composables/chat/useOrchestrationRuns'
import {
  BACKEND_MEMBER_ARTIFACTS,
  BACKEND_MEMBER_SUMMARY_CHARS,
  BACKEND_MEMBER_THINKING_CHARS,
  MAX_THINKING_ROUNDS,
  MAX_TOOLS_PER_MEMBER,
} from '@/composables/chat/useOrchestrationRuns'

function member(overrides: Partial<OrchestrationMember> = {}): OrchestrationMember {
  return {
    id: 'm1',
    role: 'coder',
    roleLabel: '工程师',
    task: '改代码',
    status: 'ok',
    startedAtMs: 1_000,
    elapsedMs: 1_200,
    summary: '改完了',
    tools: [],
    ...overrides,
  }
}

function tool(overrides: Partial<OrchestrationToolRow> = {}): OrchestrationToolRow {
  return {
    id: `tool-${Math.random()}`,
    tool: 'read_file',
    argsPreview: '{"path":"src/a.ts"}',
    outputPreview: 'ok',
    status: 'ok',
    elapsedMs: 12,
    at: '12:00:00',
    ...overrides,
  }
}

function run(members: OrchestrationMember[], overrides: Partial<OrchestrationRun> = {}): OrchestrationRun {
  return {
    runId: 'orch-1',
    form: 'expert',
    goal: 'g',
    status: 'completed',
    startedAtMs: 0,
    endedAtMs: 130_000,
    memberEstimate: members.length,
    members,
    synthesizing: false,
    reply: '',
    error: '',
    ...overrides,
  }
}

function mount(r: OrchestrationRun, extra: Record<string, unknown> = {}) {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp({
    render: () => h(OrchestrationRunCard, { run: r, now: 130_000, ...extra }),
  })
  app.use(i18n)
  app.mount(el)
  return { app, el }
}

async function openMember(el: HTMLElement, index = 0) {
  // 已结束的编排卡默认收起：先展开，再点成员行。
  if (!el.querySelector('[data-testid="orchestration-roster"]')) {
    el.querySelector<HTMLButtonElement>('.orch-run__toggle')?.click()
    await nextTick()
  }
  const rows = el.querySelectorAll<HTMLButtonElement>('[data-testid="orchestration-agent"]')
  rows[index]?.click()
  await nextTick()
  return el.querySelector<HTMLElement>('[data-testid="orchestration-member-detail"]')!
}

function tabIds(detail: HTMLElement): string[] {
  return Array.from(detail.querySelectorAll('[role="tab"]'))
    .map(tab => tab.getAttribute('data-testid') || '')
}

function activeTab(detail: HTMLElement): string {
  return detail.querySelector('[role="tab"][aria-selected="true"]')?.getAttribute('data-testid') || ''
}

function panel(detail: HTMLElement, id: string): HTMLElement {
  return detail.querySelector<HTMLElement>(`[data-testid="member-panel-${id}"]`)!
}

describe('OrchestrationRunCard —— 成员详情四页签', () => {
  it('renders the four tabs in a fixed order with counts from real data', async () => {
    const { app, el } = mount(run([member({
      thinkingRounds: [{ round: 1, text: 'a' }, { round: 2, text: 'b' }],
      tools: [tool(), tool()],
      artifacts: ['src/a.ts'],
    })]))
    const detail = await openMember(el)

    expect(tabIds(detail)).toEqual([
      'member-tab-thinking',
      'member-tab-tools',
      'member-tab-outcome',
      'member-tab-products',
    ])
    const counts = Array.from(detail.querySelectorAll('[role="tab"]'))
      .map(tab => tab.querySelector('.orch-detail__tab-count')?.textContent ?? null)
    expect(counts).toEqual(['2', '2', null, '1'])
    app.unmount()
  })

  it('opens on the outcome for a settled member and on tools while it is still running', async () => {
    const settled = mount(run([member({ tools: [tool()] })]))
    expect(activeTab(await openMember(settled.el))).toBe('member-tab-outcome')
    settled.app.unmount()

    const running = mount(run([member({ status: 'running', elapsedMs: null, tools: [tool()] })], {
      status: 'running',
      endedAtMs: null,
    }))
    expect(activeTab(await openMember(running.el))).toBe('member-tab-tools')
    running.app.unmount()
  })

  it('switches panels without unmounting them', async () => {
    const { app, el } = mount(run([member({ tools: [tool()], artifacts: ['src/a.ts'] })]))
    const detail = await openMember(el)

    expect(panel(detail, 'outcome').style.display).not.toBe('none')
    expect(panel(detail, 'products').style.display).toBe('none')

    detail.querySelector<HTMLButtonElement>('[data-testid="member-tab-products"]')?.click()
    await nextTick()
    expect(activeTab(detail)).toBe('member-tab-products')
    expect(panel(detail, 'products').style.display).not.toBe('none')
    expect(panel(detail, 'outcome').style.display).toBe('none')
    // 工具卡仍在 DOM 里：切页签不丢已展开的状态。
    expect(detail.querySelectorAll('[data-testid="tool-invocation"]')).toHaveLength(1)
    app.unmount()
  })

  it('shows paths, acceptance state and the backend fingerprint in the products tab', async () => {
    const { app, el } = mount(run([member({
      artifacts: ['src/a.ts'],
      productDigest: { acceptedAtMs: 1, files: [{ path: 'src/a.ts', sha256: 'abcdef0123456789' }] },
      productChanged: ['src/deleted.ts'],
    })]))
    const detail = await openMember(el)
    const products = panel(detail, 'products')

    const paths = Array.from(products.querySelectorAll('.orch-products__path')).map(n => n.textContent)
    expect(paths).toEqual(['src/a.ts', 'src/deleted.ts'])
    const marks = Array.from(products.querySelectorAll('[data-testid="member-file-acceptance"]'))
    expect(marks.map(m => m.getAttribute('data-state'))).toEqual(['accepted', 'changed'])
    const sha = products.querySelector('.orch-products__sha')!
    expect(sha.textContent).toBe('abcdef012345')
    expect(sha.getAttribute('title')).toBe('abcdef0123456789')
    app.unmount()
  })

  it('states every cap it hit instead of pretending the list is complete', async () => {
    const { app, el } = mount(run([member({
      summary: '结'.repeat(BACKEND_MEMBER_SUMMARY_CHARS),
      artifacts: ['src/a.ts'],
      artifactsTruncated: true,
      thinkingRounds: Array.from({ length: MAX_THINKING_ROUNDS }, (_, i) => ({
        round: i + 1,
        text: i === 0 ? '想'.repeat(BACKEND_MEMBER_THINKING_CHARS) : '短',
      })),
      tools: Array.from({ length: MAX_TOOLS_PER_MEMBER }, () => tool()),
    })]))
    const detail = await openMember(el)
    const text = detail.textContent || ''

    expect(text).toContain(i18n.global.t('chat.orchestration.runMemberProductsTruncated', { n: BACKEND_MEMBER_ARTIFACTS }))
    expect(text).toContain(i18n.global.t('chat.orchestration.runMemberThinkingCapped', { n: BACKEND_MEMBER_THINKING_CHARS }))
    expect(text).toContain(i18n.global.t('chat.orchestration.runMemberRoundsCapped', { n: MAX_THINKING_ROUNDS }))
    expect(text).toContain(i18n.global.t('chat.orchestration.runMemberToolsCapped', { n: MAX_TOOLS_PER_MEMBER }))
    expect(text).toContain(i18n.global.t('chat.orchestration.runMemberSummaryCapped', { n: BACKEND_MEMBER_SUMMARY_CHARS }))
    app.unmount()
  })

  it('writes explicit empty states instead of leaving blank panels', async () => {
    const { app, el } = mount(run([member({ summary: '', tools: [] })]))
    const detail = await openMember(el)

    expect(panel(detail, 'thinking').textContent)
      .toContain(i18n.global.t('chat.orchestration.runMemberNoThinking'))
    expect(panel(detail, 'tools').textContent)
      .toContain(i18n.global.t('chat.orchestration.runMemberNoTools'))
    expect(panel(detail, 'outcome').textContent)
      .toContain(i18n.global.t('chat.orchestration.runMemberNoOutcome'))
    expect(panel(detail, 'products').textContent)
      .toContain(i18n.global.t('chat.orchestration.runMemberNoProducts'))
    app.unmount()
  })
})

describe('OrchestrationRunCard —— 答复不重复', () => {
  it('renders the reply only when the turn text does not already carry it', () => {
    const r = run([member()], { reply: '全部完成' })

    const shown = mount(r)
    expect(shown.el.querySelector('.orch-run__reply')).not.toBeNull()
    shown.app.unmount()

    const hidden = mount(r, { replyAlreadyInChat: true })
    expect(hidden.el.querySelector('.orch-run__reply')).toBeNull()
    hidden.app.unmount()
  })
})
