// @vitest-environment happy-dom
//
// 产出文件的验收角标（设计稿 §4.4 / REQ-CHAT-07「完成不得越过证据」）。
//
// 三条不能被「顺手美化」掉的规则：
//   1. 只有后端登记了**真实指纹**的文件才显示「已验收」；`<absent>` 哨兵不算；
//   2. 验收后被改动 / 新增 / 删除的文件必须点名，且优先于「已验收」；
//   3. 后端没给账本时不显示角标 —— 缺省不等于「未验收」，更不等于「已验收」。
import { describe, expect, it } from 'vitest'
import { createApp, h } from 'vue'
import i18n from '@/i18n'
import OrchestrationRunCard from './OrchestrationRunCard.vue'
import type {
  OrchestrationMember,
  OrchestrationRun,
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
    summary: '改完',
    tools: [],
    ...overrides,
  }
}

function run(members: OrchestrationMember[]): OrchestrationRun {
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
  }
}

function mount(r: OrchestrationRun) {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp({ render: () => h(OrchestrationRunCard, { run: r, now: 130_000 }) })
  app.use(i18n)
  app.mount(el)
  return { app, el }
}

function fileRow(el: HTMLElement, path: string): HTMLElement {
  const row = [...el.querySelectorAll<HTMLElement>('.orch-run__file')]
    .find(node => node.querySelector('.orch-run__file-path')?.textContent?.trim() === path)
  if (!row) throw new Error(`file row not found: ${path}`)
  return row
}

function badge(el: HTMLElement, path: string): HTMLElement | null {
  return fileRow(el, path).querySelector<HTMLElement>('[data-testid="agent-file-acceptance"]')
}

describe('OrchestrationRunCard —— 产物验收角标', () => {
  it('登记了真实指纹 → 「已验收」，指纹进 title', () => {
    const { app, el } = mount(run([member({
      artifacts: ['src/a.ts'],
      productDigest: { acceptedAtMs: 1, files: [{ path: 'src/a.ts', sha256: 'abc123' }] },
    })]))
    const mark = badge(el, 'src/a.ts')!
    expect(mark).not.toBeNull()
    expect(mark.getAttribute('data-state')).toBe('accepted')
    expect(mark.textContent).toContain(i18n.global.t('chat.orchestration.runFileAccepted'))
    expect(mark.getAttribute('title')).toBe('abc123')
    app.unmount()
  })

  it('验收后被改动 → 「验收后被改动」，优先于已验收', () => {
    const { app, el } = mount(run([member({
      artifacts: ['src/a.ts'],
      productDigest: { acceptedAtMs: 1, files: [{ path: 'src/a.ts', sha256: 'abc123' }] },
      productChanged: ['src/a.ts'],
    })]))
    const mark = badge(el, 'src/a.ts')!
    expect(mark.getAttribute('data-state')).toBe('changed')
    expect(mark.textContent).toContain(i18n.global.t('chat.orchestration.runFileChangedAfterAccept'))
    app.unmount()
  })

  it('验收时被改动的文件不在 artifacts 里也必须列出来', () => {
    const { app, el } = mount(run([member({
      artifacts: ['src/a.ts'],
      productDigest: { acceptedAtMs: 1, files: [{ path: 'src/a.ts', sha256: 'abc' }] },
      productChanged: ['src/deleted.ts'],
    })]))
    expect(badge(el, 'src/deleted.ts')?.getAttribute('data-state')).toBe('changed')
    app.unmount()
  })

  it('`<absent>` 哨兵不算已验收（验收时文件不存在）', () => {
    const { app, el } = mount(run([member({
      artifacts: ['src/a.ts'],
      productDigest: { acceptedAtMs: 1, files: [{ path: 'src/a.ts', sha256: '<absent>' }] },
    })]))
    expect(badge(el, 'src/a.ts')).toBeNull()
    app.unmount()
  })

  it('后端没给账本 → 不显示角标（缺省 ≠ 未验收）', () => {
    const { app, el } = mount(run([member({ artifacts: ['src/a.ts'] })]))
    expect(badge(el, 'src/a.ts')).toBeNull()
    app.unmount()
  })

  it('账本里有、artifacts 里没有的路径也列出（验收过的东西不能凭空消失）', () => {
    const { app, el } = mount(run([member({
      artifacts: [],
      productDigest: { acceptedAtMs: 1, files: [{ path: 'src/only-in-ledger.ts', sha256: 'abc' }] },
    })]))
    expect(badge(el, 'src/only-in-ledger.ts')?.getAttribute('data-state')).toBe('accepted')
    app.unmount()
  })
})
