// @vitest-environment happy-dom
//
// 成员行活性事实（REQ-RUN-03 [P0]：名称 / 状态 / 开始时间 / 当前步骤 / 最后心跳 /
// 已耗时 / 判定依据缺一不可）。
//
// 锁的是三条会被「顺手省掉」的规则：
//   1. 有活性卡片 → 行上必须出现开始时间与最后心跳；疑似卡住时必须写出判定依据；
//   2. 没有卡片 → 整行不出现（不写「—」冒充「没有心跳」：是「本次没有这张卡」）；
//   3. 字段缺失 → 单个读数写「—」，但行本身仍然出现（卡片在，只是没给这个数）。
import { describe, expect, it } from 'vitest'
import { createApp, h } from 'vue'
import i18n from '@/i18n'
import OrchestrationRunCard from './OrchestrationRunCard.vue'
import type { OrchestrationLivenessCard } from '@/composables/chat/useOrchestrationLiveness'
import type {
  OrchestrationMember,
  OrchestrationRun,
  OrchestrationToolRow,
} from '@/composables/chat/useOrchestrationRuns'

function member(id: string, overrides: Partial<OrchestrationMember> = {}): OrchestrationMember {
  return {
    id,
    role: id,
    roleLabel: id,
    task: '生成 HTML 网页',
    status: 'running',
    startedAtMs: 1_000,
    elapsedMs: null,
    summary: '',
    tools: [],
    ...overrides,
  }
}

function tool(overrides: Partial<OrchestrationToolRow> = {}): OrchestrationToolRow {
  return {
    id: `tool-${Math.random()}`,
    tool: 'web_search',
    argsPreview: '{"query":"three.js island"}',
    outputPreview: '',
    status: 'ok',
    elapsedMs: 693,
    at: '12:00:00',
    ...overrides,
  }
}

function run(members: OrchestrationMember[]): OrchestrationRun {
  return {
    runId: 'orch-1',
    form: 'expert',
    goal: '做一个唯美的空岛+树的 WEB 3D 演示页面',
    status: 'running',
    startedAtMs: 0,
    endedAtMs: null,
    memberEstimate: members.length,
    members,
    synthesizing: false,
    reply: '',
    error: '',
  }
}

function mount(r: OrchestrationRun, memberCards?: Record<string, OrchestrationLivenessCard>) {
  const el = document.createElement('div')
  document.body.appendChild(el)
  const app = createApp({
    render: () => h(OrchestrationRunCard, { run: r, now: 130_000, memberCards }),
  })
  app.use(i18n)
  app.mount(el)
  return { app, el }
}

function row(el: HTMLElement, index = 0): HTMLElement {
  return el.querySelectorAll<HTMLElement>('[data-testid="orchestration-agent"]')[index]!
}

describe('OrchestrationRunCard —— 成员行活性事实', () => {
  it('有活性卡片：行上出现开始时间与最后心跳，行高升到 72px 档', () => {
    const m = member('researcher')
    const { app, el } = mount(run([m]), {
      researcher: {
        runId: 'researcher',
        startedAtMs: Date.UTC(2026, 0, 1, 12, 0, 1),
        heartbeatAgeSeconds: 42.4,
      },
    })

    const facts = row(el).querySelector('[data-testid="agent-liveness"]')!
    expect(facts).not.toBeNull()
    expect(facts.textContent).toContain(i18n.global.t('chat.orchestration.liveness.startedAt'))
    expect(facts.textContent).toContain(i18n.global.t('chat.orchestration.liveness.lastHeartbeat'))
    expect(facts.textContent).toContain('42s')
    expect(row(el).getAttribute('data-row-h')).toBe('72')
    app.unmount()
  })

  it('没有活性卡片：整行不出现，也不把行高抬起来', () => {
    const { app, el } = mount(run([member('researcher')]))
    expect(row(el).querySelector('[data-testid="agent-liveness"]')).toBeNull()
    expect(row(el).getAttribute('data-row-h')).toBe('48')
    app.unmount()
  })

  it('卡片在但没给心跳秒数：读数写「—」，行仍然出现', () => {
    const { app, el } = mount(run([member('researcher')]), {
      researcher: { runId: 'researcher', startedAtMs: 1_000 },
    })
    const facts = row(el).querySelector('[data-testid="agent-liveness"]')!
    expect(facts).not.toBeNull()
    expect(facts.textContent).toContain('—')
    app.unmount()
  })

  it('疑似卡住：判定依据（无心跳时长 + 阈值 + 期间无进展的证据）写在行上', () => {
    const { app, el } = mount(run([member('frontend')]), {
      frontend: {
        runId: 'frontend',
        heartbeatAgeSeconds: 95,
        stallCode: 'RUN_STALLED',
        stallReason: 'No heartbeat for 95s (threshold 90s)',
        evidenceSummary: ['no file writes', 'no tool calls'],
      },
    })

    const stall = row(el).querySelector('[data-testid="agent-stall"]')!
    expect(stall.textContent).toContain('No heartbeat for 95s')
    expect(stall.textContent).toContain('no file writes · no tool calls')
    // 原始码只进 title，不当成文案给用户看。
    expect(stall.getAttribute('title')).toBe('RUN_STALLED')
    app.unmount()
  })

  it('没有 stallCode 时不写判定依据行（不把正常心跳说成卡住）', () => {
    const { app, el } = mount(run([member('frontend')]), {
      frontend: { runId: 'frontend', heartbeatAgeSeconds: 3 },
    })
    expect(row(el).querySelector('[data-testid="agent-stall"]')).toBeNull()
    app.unmount()
  })

  it('当前步骤取最近一次工具调用；仍在跑的那条优先', () => {
    const m = member('researcher', {
      tools: [
        tool({ tool: 'web_search', status: 'ok' }),
        tool({ tool: 'file.write', status: 'running' }),
        tool({ tool: 'shell', status: 'ok' }),
      ],
    })
    const { app, el } = mount(run([m]))
    expect(row(el).querySelector('[data-testid="agent-step"]')?.textContent?.trim())
      .toBe('file.write')
    app.unmount()
  })

  it('没有工具行时不出现「当前步骤」（不写「无」）', () => {
    const { app, el } = mount(run([member('researcher')]))
    expect(row(el).querySelector('[data-testid="agent-step"]')).toBeNull()
    app.unmount()
  })

  it('别的成员 / 别的 run 的卡片不会被贴到这一行上', () => {
    const { app, el } = mount(run([member('a'), member('b')]), {
      b: { runId: 'b', heartbeatAgeSeconds: 7 },
    })
    expect(row(el, 0).querySelector('[data-testid="agent-liveness"]')).toBeNull()
    expect(row(el, 1).querySelector('[data-testid="agent-liveness"]')).not.toBeNull()
    app.unmount()
  })
})
