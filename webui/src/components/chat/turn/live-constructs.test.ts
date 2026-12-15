// @vitest-environment happy-dom
//
// 六构件的**实时轮**契约（R35）：ChatView 的实时气泡不再直接引用 turn 内部部件，
// 而是把同一批部件交给六个构件渲染。这里钉住的是「构件把哪个部件、用哪些 props
// 渲染出来，以及实时轮不渲染哪些已收口轮才有的块」。
//
// 被吸收部件在这里用桩替换：它们各自有单测，这里判的是构件的接线与 DOM 边界。
import { createApp, h, nextTick } from 'vue'
import { createI18n } from 'vue-i18n'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

import type { TurnAnswerModel, TurnHeadModel, TurnInterruptModel, TurnSpineModel, TurnTrayModel } from './types'

/**
 * 部件桩：声明与真实部件同名的 prop（含布尔类型），这样 `live` 这种裸属性会像
 * 真部件一样被转成 `true`，而不是落成空字符串 attr。`data-props` 把收到的 prop
 * 与其余 attr 一起序列化出来供断言。
 */
const STUB_PROPS = {
  live: Boolean,
  paused: Boolean,
  label: String,
  part: null,
  sources: null,
  timeline: Boolean,
  visible: Boolean,
  phaseLabel: String,
  seconds: Number,
  suspended: Boolean,
  suspendLabel: String,
  hint: String,
  title: String,
  variant: String,
  projection: null,
  timelineItems: null,
  stateScope: String,
  markActive: Boolean,
  plan: null,
  disabled: Boolean,
  pendingAction: null,
  editing: Boolean,
  artifacts: null,
  navigationArtifacts: null,
  sessionKey: String,
  authToken: String,
  preferWorkbench: Boolean,
  taskPanelAvailable: Boolean,
  approval: null,
  resolution: null,
  busy: Boolean,
  error: String,
  request: null,
  submitted: Boolean,
  docked: Boolean,
} as const

function stub(name: string, slots = '<slot />') {
  return {
    name: `${name}Stub`,
    inheritAttrs: false,
    props: STUB_PROPS,
    template: `<div data-stub="${name}" :data-props="JSON.stringify({ ...$props, ...$attrs })">${slots}</div>`,
  }
}

vi.mock('@/components/chat/parts/ThinkingMark.vue', () => ({ default: stub('ThinkingMark') }))
vi.mock('@/components/chat/HeartbeatWaitIndicator.vue', () => ({ default: stub('HeartbeatWaitIndicator') }))
vi.mock('./spine/ReasoningPart.vue', () => ({ default: stub('ReasoningPart') }))
vi.mock('./spine/AssistantActivityTimeline.vue', () => ({
  // 时间线桩自己给 interrupt 插槽喂一个「已裁决」的 part：真实时间线只会对
  // 已裁决的 interrupt 渲染这个插槽，构件据此把它折进活动脊。
  default: stub(
    'AssistantActivityTimeline',
    '<slot /><slot name="interrupt" :part="{ type: \'interrupt\', key: \'i1\', resolution: \'approved\' }" />',
  ),
}))
vi.mock('./spine/PlanCard.vue', () => ({ default: stub('PlanCard') }))
vi.mock('./answer/TextPart.vue', () => ({ default: stub('TextPart') }))
vi.mock('./tray/ChatArtifactList.vue', () => ({ default: stub('ChatArtifactList') }))
vi.mock('./interrupt/InterruptPart.vue', () => ({ default: stub('InterruptPart') }))
vi.mock('./interrupt/ApprovalCard.vue', () => ({ default: stub('ApprovalCard') }))
vi.mock('./interrupt/ClarifyCard.vue', () => ({ default: stub('ClarifyCard') }))

const { default: TurnHead } = await import('./TurnHead.vue')
const { default: TurnAnswer } = await import('./TurnAnswer.vue')
const { default: TurnSpine } = await import('./TurnSpine.vue')
const { default: TurnTray } = await import('./TurnTray.vue')
const { default: TurnInterrupt } = await import('./TurnInterrupt.vue')

const i18n = createI18n({
  legacy: false,
  locale: 'en',
  messages: {
    en: {
      chat: {
        roles: { assistant: 'Marguerite' },
        activityWorking: 'Working',
        activityItems: 'Activity · {count}',
        activityCompletedItems: 'Completed · {count}',
        workedForSeconds: 'Worked for {seconds}s',
        workedForMinutes: 'Worked for {minutes}m {seconds}s',
        activity: { liveStep: 'step {n}' },
      },
    },
  },
})

const mountedApps: ReturnType<typeof createApp>[] = []

function mount(component: unknown, props: Record<string, unknown>) {
  const host = document.createElement('div')
  document.body.appendChild(host)
  const app = createApp({ render: () => h(component as never, props) })
  mountedApps.push(app)
  app.use(i18n)
  app.mount(host)
  return host
}

function stubProps(host: HTMLElement, name: string): Record<string, unknown> {
  const node = host.querySelector(`[data-stub="${name}"]`)
  expect(node, `${name} 桩未渲染`).not.toBeNull()
  return JSON.parse(node!.getAttribute('data-props') ?? '{}')
}

function stubCount(host: HTMLElement, name: string): number {
  return host.querySelectorAll(`[data-stub="${name}"]`).length
}

beforeEach(() => {
  document.body.innerHTML = ''
})

afterEach(() => {
  while (mountedApps.length) mountedApps.pop()?.unmount()
  document.body.innerHTML = ''
})

describe('TurnHead · 实时轮', () => {
  it('只渲染 live 量子标与角色名，不渲染头像 / 时间 / 元信息', () => {
    const model: TurnHeadModel = { kind: 'live', paused: true, label: 'Waiting for approval' }
    const host = mount(TurnHead, { model })

    expect(host.querySelector('.msg-role-head--live')).not.toBeNull()
    expect(host.querySelector('.msg-role-avatar')).toBeNull()
    expect(host.querySelector('.msg-role-time')).toBeNull()
    expect(host.querySelector('.msg-role-name')?.textContent).toBe('Marguerite')
    expect(stubProps(host, 'ThinkingMark')).toMatchObject({
      live: true,
      paused: true,
      label: 'Waiting for approval',
    })
  })
})

describe('TurnAnswer · 实时轮', () => {
  it('答案正文住在 .live-answer 里，流式光标只在 showCaret 时出现', () => {
    const answerPart = { type: 'text', text: 'hello', key: 'a1' } as never
    const model: TurnAnswerModel = { kind: 'live', answerPart, showCaret: true }
    const host = mount(TurnAnswer, { model })

    const liveAnswer = host.querySelector('.live-answer')
    expect(liveAnswer).not.toBeNull()
    expect(liveAnswer?.querySelector('[data-stub="TextPart"]')).not.toBeNull()
    expect(stubProps(host, 'TextPart')).toMatchObject({ live: true, sources: [] })
    expect(host.querySelector('.stream-caret')).not.toBeNull()
    // 实时轮没有计划导语，也没有已收口轮的 .assistant-answer 包裹。
    expect(host.querySelector('.assistant-answer')).toBeNull()
    expect(host.querySelector('.plan-message-intro')).toBeNull()
  })

  it('没有答案正文时不渲染 .live-answer，也不渲染光标', () => {
    const model: TurnAnswerModel = { kind: 'live', answerPart: null, showCaret: false }
    const host = mount(TurnAnswer, { model })

    expect(host.querySelector('.live-answer')).toBeNull()
    expect(host.querySelector('.stream-caret')).toBeNull()
    expect(stubCount(host, 'TextPart')).toBe(0)
  })
})

describe('TurnSpine · 实时轮', () => {
  const timeline = {
    variant: 'checklist',
    projection: { statusSteps: [] },
    timelineItems: [],
    stateScope: 'stream',
    isToolGroupOpen: () => false,
    isToolItemOpen: () => false,
    toolGroupStatusText: () => '',
    toolStatusText: () => '',
    toolSecondaryText: () => '',
    toolElapsedText: () => '',
  } as never

  it('气泡内活动脊：等待指示 / 思考 / 时间线都住在同一个 live 折叠里', async () => {
    const model: TurnSpineModel = {
      kind: 'live',
      activity: {
        disclosure: {
          defaultOpen: true,
          lifecycle: 'working',
          stepCount: 2,
          failureCount: 0,
          phaseLabel: 'Running commands',
          elapsedLabel: '12s',
          stale: false,
        },
        heartbeat: {
          visible: true,
          phaseLabel: 'Waiting for the model',
          seconds: 7,
          suspended: false,
          suspendLabel: '',
          hint: '',
          title: 'queued behind another turn',
        },
        reasoning: {
          part: { type: 'reasoning', text: 'thinking', seconds: 3 } as never,
          live: true,
          markActive: false,
        },
        timelineVisible: true,
        timeline,
      },
    }
    const host = mount(TurnSpine, { model })
    await nextTick()

    expect(host.querySelector('.assistant-activity--live')).not.toBeNull()
    expect(stubProps(host, 'HeartbeatWaitIndicator')).toMatchObject({
      visible: true,
      phaseLabel: 'Waiting for the model',
      seconds: 7,
      title: 'queued behind another turn',
    })
    // 实时轮的 live 量子标归顶行：脊行的思考标必须走静态帧。
    expect(stubProps(host, 'ReasoningPart')).toMatchObject({ live: true, markActive: false })
    expect(stubProps(host, 'AssistantActivityTimeline')).toMatchObject({
      variant: 'checklist',
      stateScope: 'stream',
    })
    // 时间线把已裁决的 interrupt 通过插槽交回构件，构件把它折进活动脊。
    expect(stubCount(host, 'InterruptPart')).toBe(1)
    // 实时轮不渲染已收口轮的兼容路径与电脑操控卡。
    expect(host.querySelector('.plan-message-card')).toBeNull()
  })

  it('timelineVisible 为假时不渲染时间线', () => {
    const model: TurnSpineModel = {
      kind: 'live',
      activity: {
        disclosure: { defaultOpen: true, lifecycle: 'working', stepCount: 0, failureCount: 0 },
        heartbeat: { visible: false },
        reasoning: { part: null, live: true, markActive: false },
        timelineVisible: false,
        timeline,
      },
    }
    const host = mount(TurnSpine, { model })

    expect(host.querySelector('.assistant-activity--live')).not.toBeNull()
    expect(stubCount(host, 'AssistantActivityTimeline')).toBe(0)
    expect(stubCount(host, 'ReasoningPart')).toBe(0)
  })

  it('只给 plans 时只渲染实时计划卡（气泡外那一块），不渲染活动折叠', () => {
    const model: TurnSpineModel = {
      kind: 'live',
      plans: [{ key: 'live-plan', plan: { revisionId: 'r1' } as never, editing: true }],
      planActionsDisabled: false,
      planActionPending: null,
    }
    const host = mount(TurnSpine, { model })

    expect(host.querySelector('.assistant-activity')).toBeNull()
    expect(stubProps(host, 'PlanCard')).toMatchObject({ editing: true, disabled: false })
    // 实时计划卡不带已收口轮的 .plan-message-card 类（它住在气泡外，样式口径不同）。
    expect(host.querySelector('.plan-message-card')).toBeNull()
  })
})

describe('TurnTray · 实时轮', () => {
  it('只渲染产物卡，不渲染收口容器 / 本轮小结 / 来源 / 改动组', () => {
    const model: TurnTrayModel = {
      kind: 'live',
      artifacts: [],
      navigationArtifacts: [],
      sessionKey: 'agent:main:webchat:ui-1',
      authToken: 'token',
      preferWorkbench: false,
      taskPanelAvailable: true,
    }
    const host = mount(TurnTray, { model })

    expect(stubCount(host, 'ChatArtifactList')).toBe(1)
    expect(stubProps(host, 'ChatArtifactList')).toMatchObject({
      sessionKey: 'agent:main:webchat:ui-1',
      preferWorkbench: false,
      taskPanelAvailable: true,
    })
    expect(host.querySelector('.msg-ai-ending')).toBeNull()
    expect(host.querySelector('.turn-summary-footnote')).toBeNull()
  })
})

describe('TurnInterrupt · 待决裁决与回滚分支', () => {
  it('待决 interrupt 逐条渲染', () => {
    const model: TurnInterruptModel = {
      parts: [
        { key: 'i1', part: { type: 'interrupt', key: 'i1' } as never },
        { key: 'i2', part: { type: 'interrupt', key: 'i2' } as never },
      ],
    }
    const host = mount(TurnInterrupt, { model })

    expect(stubCount(host, 'InterruptPart')).toBe(2)
    expect(stubCount(host, 'ApprovalCard')).toBe(0)
    expect(stubCount(host, 'ClarifyCard')).toBe(0)
  })

  it('legacy 段（foldLiveTurn=0 回滚分支）渲染审批卡与澄清卡', () => {
    const model: TurnInterruptModel = {
      parts: [],
      legacy: {
        approvals: [
          {
            key: 'ap-1',
            approval: { id: 'ap-1', toolName: 'shell' } as never,
            resolution: null,
            busy: true,
            error: '',
          },
        ],
        clarify: {
          request: { intro: 'Need one more detail', fields: [] } as never,
          submitted: false,
          busy: false,
          error: '',
        },
      },
    }
    const host = mount(TurnInterrupt, { model })

    expect(stubCount(host, 'InterruptPart')).toBe(0)
    expect(stubProps(host, 'ApprovalCard')).toMatchObject({ busy: true })
    expect(stubProps(host, 'ClarifyCard')).toMatchObject({ submitted: false, busy: false })
  })

  it('legacy.clarify 为空时不渲染澄清卡', () => {
    const model: TurnInterruptModel = { parts: [], legacy: { approvals: [], clarify: null } }
    const host = mount(TurnInterrupt, { model })

    expect(stubCount(host, 'ClarifyCard')).toBe(0)
    expect(stubCount(host, 'ApprovalCard')).toBe(0)
  })
})
