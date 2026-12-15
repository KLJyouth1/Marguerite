// @vitest-environment happy-dom
// 群聊面板的真实数据路径：建群（匹配分/置信度/退化）→ 成员 → 取授权 → 回报轮次。
import { createApp, nextTick, type App } from 'vue'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import GroupPanel from './GroupPanel.vue'

const h = vi.hoisted(() => ({
  call: null as unknown as ReturnType<typeof vi.fn>,
  state: null as unknown as { value: string },
}))

vi.mock('@/stores/rpc', async () => {
  const { ref, computed } = await import('vue')
  const state = ref('connected')
  const call = vi.fn()
  const store = {
    state,
    call,
    get isConnected() {
      return state.value === 'connected'
    },
    waitForConnection: vi.fn(),
    on: vi.fn(() => () => {}),
    isConnecting: computed(() => state.value === 'connecting'),
  }
  h.call = call as unknown as ReturnType<typeof vi.fn>
  h.state = state as unknown as { value: string }
  return { useRpcStore: () => store }
})

const matchFixture = {
  scores: [
    { id: 'manager', scoreBp: 5000, nameHits: 1, descriptionHits: 0, keywordHits: 2, toolHits: 0 },
    { id: 'coder', scoreBp: 4200, nameHits: 0, descriptionHits: 1, keywordHits: 1, toolHits: 1 },
  ],
  coverageBp: 5000,
  marginBp: 1600,
  confidenceBp: 7000,
  thresholdBp: 6000,
  level: 'deterministic',
  llmCalls: 0,
  llmTokens: 0,
  reasonCode: 'deterministic_confident',
  reason: 'ok',
}

const snapshotFixture = {
  id: 'grp.1',
  goal: 'fix a bug',
  roles: [
    {
      id: 'm',
      name: 'Manager',
      kind: 'manager',
      modelFamily: 'anthropic',
      systemPrompt: 'p1',
      toolDomains: ['plan'],
    },
    {
      id: 'w',
      name: 'Worker',
      kind: 'actor',
      modelFamily: 'openai',
      systemPrompt: 'p2',
      toolDomains: ['read'],
    },
  ],
  limits: {
    maxGroupTurns: 12,
    maxAgentTurns: 6,
    maxTaskTokens: 60000,
    maxHandoffTokens: 600,
    noNewEvidenceLimit: 2,
    maxConsecutiveSpeaks: 2,
    verifierRatioBp: 3000,
  },
  turns: [],
  tokensUsed: 0,
  actorTokens: 0,
  verifierTokens: 0,
  evidenceCount: 0,
  noNewEvidenceStreak: 0,
  deterministicChecks: null,
  verifierAdmission: null,
  exit: null,
  notes: [],
}

const grantFixture = {
  turnIndex: 0,
  speaker: 'm',
  kind: 'manager',
  handoff: {
    goal: 'do it',
    outputFormat: 'json',
    toolBoundary: ['plan'],
    budgetTokens: 4000,
  },
  handoffTokens: 42,
  reasonCode: 'manager_opens',
  reason: 'first turn',
  remainingGroupTurns: 11,
  remainingTokens: 60000,
}

let app: App<Element> | null = null

async function flush() {
  await nextTick()
  await new Promise((resolve) => setTimeout(resolve, 10))
  await nextTick()
}

function element<T extends Element>(selector: string): T {
  const found = document.querySelector<T>(selector)
  if (!found) throw new Error(`element not found: ${selector}`)
  return found
}

function maybe<T extends Element>(selector: string): T | null {
  return document.querySelector<T>(selector)
}

async function click(target: Element) {
  ;(target as HTMLElement).click()
  await flush()
}

async function typeGoal(value: string) {
  const input = element<HTMLInputElement>('[data-testid="group-goal"]')
  input.value = value
  input.dispatchEvent(new Event('input', { bubbles: true }))
  await flush()
}

beforeEach(async () => {
  h.state.value = 'connected'
  h.call.mockReset()
  h.call.mockImplementation((method: string) => {
    if (method === 'group.create') {
      return Promise.resolve({
        ok: true,
        degraded: false,
        groupId: 'grp.1',
        group: snapshotFixture,
        match: matchFixture,
      })
    }
    if (method === 'group.turn') {
      return Promise.resolve({
        ok: true,
        groupId: 'grp.1',
        verifierAdmission: null,
        outcome: null,
        grant: grantFixture,
        exit: null,
        group: snapshotFixture,
      })
    }
    if (method === 'group.close') {
      return Promise.resolve({
        ok: true,
        groupId: 'grp.1',
        group: { ...snapshotFixture, exit: 'closed' },
      })
    }
    return Promise.resolve({ ok: true, groups: [] })
  })
  const host = document.createElement('div')
  document.body.appendChild(host)
  app = createApp(GroupPanel)
  app.mount(host)
  await flush()
})

afterEach(() => {
  app?.unmount()
  app = null
  document.body.innerHTML = ''
})

describe('GroupPanel: 建群与匹配读数', () => {
  it('建群后显示匹配分、置信度与成员', async () => {
    await typeGoal('fix a bug')
    await click(element('[data-testid="group-create"]'))

    expect(h.call).toHaveBeenCalledWith('group.create', { goal: 'fix a bug' })
    expect(element('[data-testid="group-confidence"]').textContent?.trim()).toBe('7000')
    expect(element('[data-testid="group-threshold"]').textContent?.trim()).toBe('6000')
    expect(element('[data-testid="group-coverage"]').textContent?.trim()).toBe('5000')
    expect(element('[data-testid="group-margin"]').textContent?.trim()).toBe('1600')
    expect(element('[data-testid="group-level"]').textContent?.trim()).toBe('deterministic')
    expect(element('[data-testid="group-llm-calls"]').textContent?.trim()).toBe('0')

    const scores = document.querySelectorAll('[data-testid="group-scores"] .group__score')
    expect(scores).toHaveLength(2)
    expect(scores[0]?.textContent).toContain('manager')
    expect(scores[0]?.textContent).toContain('5000')

    const members = document.querySelectorAll('[data-testid="group-members"] [data-role]')
    expect(members).toHaveLength(2)
    expect(members[0]?.getAttribute('data-role')).toBe('m')
    expect(members[0]?.textContent).toContain('Manager')
    expect(members[0]?.textContent).toContain('anthropic')
    expect(maybe('[data-testid="group-degraded"]')).toBeNull()
  })

  it('置信度不足时显示退化且不渲染成员', async () => {
    h.call.mockImplementation((method: string) => {
      if (method === 'group.create') {
        return Promise.resolve({
          ok: true,
          degraded: true,
          group: null,
          match: { ...matchFixture, confidenceBp: 1200, reasonCode: 'low_confidence' },
          soloRole: { id: 'coder', name: 'Coder', kind: 'actor', modelFamily: 'openai', systemPrompt: 'p', toolDomains: ['read'] },
          reason: 'degraded',
        })
      }
      return Promise.resolve({ ok: true, groups: [] })
    })

    await typeGoal('zzz')
    await click(element('[data-testid="group-create"]'))

    expect(element('[data-testid="group-degraded"]')).toBeTruthy()
    expect(element('[data-testid="group-confidence"]').textContent?.trim()).toBe('1200')
    expect(element('[data-testid="group-solo-role"]').textContent).toContain('coder')
    expect(maybe('[data-testid="group-members"]')).toBeNull()
  })

  it('建群失败时显示真实错误且不渲染成员', async () => {
    h.call.mockImplementation(() => Promise.reject(new Error('GROUP_INVALID: 建群被拒')))
    await typeGoal('fix a bug')
    await click(element('[data-testid="group-create"]'))

    expect(element('[data-testid="group-create-error"]').textContent).toContain('GROUP_INVALID')
    expect(maybe('[data-testid="group-members"]')).toBeNull()
  })

  it('未连接时显示网关提示且按钮不可用', async () => {
    h.state.value = 'disconnected'
    await flush()
    expect(element('[data-testid="group-disconnected"]')).toBeTruthy()
    expect(element<HTMLButtonElement>('[data-testid="group-create"]').disabled).toBe(true)
  })
})

describe('GroupPanel: 轮次与交接四件', () => {
  it('推进一轮后显示结构化交接四件', async () => {
    await typeGoal('fix a bug')
    await click(element('[data-testid="group-create"]'))
    await click(element('[data-testid="group-next"]'))

    expect(h.call).toHaveBeenCalledWith('group.turn', { groupId: 'grp.1' })
    expect(element('[data-testid="group-grant-speaker"]').textContent).toContain('m')
    expect(element('[data-testid="group-handoff-goal"]').textContent?.trim()).toBe('do it')
    expect(element('[data-testid="group-handoff-format"]').textContent?.trim()).toBe('json')
    expect(element('[data-testid="group-handoff-tools"]').textContent?.trim()).toBe('plan')
    expect(element('[data-testid="group-handoff-budget"]').textContent?.trim()).toBe('4000')
    expect(element('[data-testid="group-grant-reason"]').textContent).toContain('manager_opens')
  })

  it('回报后轮次列表增加且新证据可见', async () => {
    h.call.mockImplementation((method: string, params?: Record<string, unknown>) => {
      if (method === 'group.create') {
        return Promise.resolve({
          ok: true,
          degraded: false,
          groupId: 'grp.1',
          group: snapshotFixture,
          match: matchFixture,
        })
      }
      if (method === 'group.turn') {
        // 与后端真实语义一致：带 report 的调用先记录上一轮，再返回再下一位的授权。
        const reported = !!params?.report
        return Promise.resolve({
          ok: true,
          groupId: 'grp.1',
          verifierAdmission: null,
          outcome: reported ? { turnIndex: 0, newEvidence: 1, tokensUsed: 120, exit: null } : null,
          grant: reported
            ? { ...grantFixture, turnIndex: 1, speaker: 'w', kind: 'actor' }
            : grantFixture,
          exit: null,
          group: reported
            ? {
                ...snapshotFixture,
                tokensUsed: 120,
                evidenceCount: 1,
                turns: [
                  {
                    index: 0,
                    speaker: 'm',
                    kind: 'manager',
                    handoffTokens: 42,
                    tokens: 120,
                    newEvidence: 1,
                    toolCalls: 0,
                    summary: 'split into two steps',
                  },
                ],
              }
            : snapshotFixture,
        })
      }
      return Promise.resolve({ ok: true, groups: [] })
    })

    await typeGoal('fix a bug')
    await click(element('[data-testid="group-create"]'))
    await click(element('[data-testid="group-next"]'))

    const summary = element<HTMLInputElement>('[data-testid="group-report-summary"]')
    summary.value = 'split into two steps'
    summary.dispatchEvent(new Event('input', { bubbles: true }))
    const evidence = element<HTMLInputElement>('[data-testid="group-report-evidence"]')
    evidence.value = 'e1 e2'
    evidence.dispatchEvent(new Event('input', { bubbles: true }))
    await flush()

    await click(element('[data-testid="group-report-submit"]'))

    expect(h.call).toHaveBeenLastCalledWith('group.turn', {
      groupId: 'grp.1',
      report: {
        speaker: 'm',
        summary: 'split into two steps',
        evidence: ['e1', 'e2'],
        tokens: 0,
        toolCalls: 0,
      },
    })

    const turns = document.querySelectorAll('[data-testid="group-turns"] [data-turn]')
    expect(turns).toHaveLength(1)
    expect(turns[0]?.textContent).toContain('split into two steps')
    expect(element('[data-testid="group-grant-speaker"]').textContent).toContain('w')
  })

  it('关闭群后显示终止原因', async () => {
    await typeGoal('fix a bug')
    await click(element('[data-testid="group-create"]'))
    await click(element('[data-testid="group-close"]'))

    expect(h.call).toHaveBeenCalledWith('group.close', { groupId: 'grp.1' })
    expect(element('[data-testid="group-exit"]').textContent).toContain('closed')
  })

  it('推进被拒时显示真实错误', async () => {
    await typeGoal('fix a bug')
    await click(element('[data-testid="group-create"]'))
    h.call.mockImplementation(() => Promise.reject(new Error('GROUP_TURN_REJECTED: 本轮被拒')))
    await click(element('[data-testid="group-next"]'))

    expect(element('[data-testid="group-turn-error"]').textContent).toContain('GROUP_TURN_REJECTED')
  })
})
