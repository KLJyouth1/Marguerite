/**
 * useAgentControl.test.ts — 控制权状态机、任务卡片、Heartbeat 节流。
 *
 * 覆盖任务书要求：接管、交还、停止、重复接管；任务卡片状态；
 * Heartbeat 节流。纯转换函数无组件单测；composable 部分用 Vue ref 测。
 *
 * Run: `npm run test:unit -- useAgentControl`（独立 harness，见 review/harness）。
 */
import { describe, expect, it } from 'vitest'
import {
  AGENT_CONTROL_HISTORY_LIMIT,
  controlBannerText,
  controlToDollState,
  isTaskActive,
  nextHeartbeatAt,
  shouldFireHeartbeat,
  taskStatusLabel,
  transitionControl,
  useAgentControl,
} from './useAgentControl'
import type { AgentControlState, AgentTaskItem } from './useAgentControl'

describe('transitionControl — 纯状态转换', () => {
  it('idle --start--> running', () => {
    expect(transitionControl('idle', 'start')).toEqual({
      state: 'running',
      changed: true,
      reason: null,
    })
  })

  it('running --pause--> paused --resume--> running', () => {
    expect(transitionControl('running', 'pause').state).toBe('paused')
    expect(transitionControl('paused', 'resume').state).toBe('running')
  })

  it('running/paused --take-control--> user-control', () => {
    expect(transitionControl('running', 'take-control').state).toBe('user-control')
    expect(transitionControl('paused', 'take-control').state).toBe('user-control')
  })

  it('重复接管是幂等的：user-control 再接管，状态不变、changed=false', () => {
    const result = transitionControl('user-control', 'take-control')
    expect(result).toEqual({
      state: 'user-control',
      changed: false,
      reason: 'Already in user control.',
    })
  })

  it('idle 时接管是空操作：无事可接管', () => {
    const result = transitionControl('idle', 'take-control')
    expect(result.changed).toBe(false)
    expect(result.state).toBe('idle')
  })

  it('交还有任务时回到 running，无任务时回到 idle，不凭空恢复任务', () => {
    expect(transitionControl('user-control', 'hand-back', true).state).toBe('running')
    expect(transitionControl('user-control', 'hand-back', false).state).toBe('idle')
    expect(transitionControl('user-control', 'hand-back').state).toBe('idle')
  })

  it('停止：从每个非 idle 状态都回到 idle；idle 再停是空操作', () => {
    for (const state of ['running', 'paused', 'user-control'] as AgentControlState[]) {
      const result = transitionControl(state, 'stop')
      expect(result.state).toBe('idle')
      expect(result.changed).toBe(true)
    }
    expect(transitionControl('idle', 'stop').changed).toBe(false)
  })

  it('非法转换是空操作且不抛错：idle 暂停/继续、running 开始/交还', () => {
    expect(transitionControl('idle', 'pause').changed).toBe(false)
    expect(transitionControl('idle', 'resume').changed).toBe(false)
    expect(transitionControl('running', 'start').changed).toBe(false)
    expect(transitionControl('running', 'hand-back').changed).toBe(false)
  })
})

describe('useAgentControl — 响应式 composable', () => {
  it('接管与停止同步立即生效，停止后清空当前任务', () => {
    const control = useAgentControl()
    control.start('task-1')
    expect(control.state.value).toBe('running')
    expect(control.activeTaskId.value).toBe('task-1')
    expect(control.dollState.value).toBe('working')

    control.takeControl()
    expect(control.state.value).toBe('user-control')
    expect(control.dollState.value).toBe('listening')
    expect(control.bannerText.value).toContain('你正在控制')

    control.handBack()
    expect(control.state.value).toBe('running')

    control.takeControl()
    control.stop()
    expect(control.state.value).toBe('idle')
    expect(control.activeTaskId.value).toBeNull()
    expect(control.dollState.value).toBe('idle')
  })

  it('交还无任务时回到 idle，有任务时回到 running', () => {
    const withTask = useAgentControl()
    withTask.start('task-1')
    withTask.takeControl()
    expect(withTask.handBack().state).toBe('running')

    const withoutTask = useAgentControl()
    withoutTask.start() // 未传 taskId：没有进行中的任务
    withoutTask.takeControl()
    expect(withoutTask.handBack().state).toBe('idle')
    expect(withoutTask.activeTaskId.value).toBeNull()
  })

  it('isAgentControlling / isUserControlling 随状态变化', () => {
    const control = useAgentControl()
    expect(control.isAgentControlling.value).toBe(false)
    control.start()
    expect(control.isAgentControlling.value).toBe(true)
    control.pause()
    expect(control.isAgentControlling.value).toBe(true)
    control.takeControl()
    expect(control.isAgentControlling.value).toBe(false)
    expect(control.isUserControlling.value).toBe(true)
  })

  it('历史记录只保留最近 AGENT_CONTROL_HISTORY_LIMIT 条', () => {
    const control = useAgentControl()
    for (let i = 0; i < AGENT_CONTROL_HISTORY_LIMIT + 10; i += 1) {
      control.start()
      control.stop()
    }
    expect(control.history.value.length).toBe(AGENT_CONTROL_HISTORY_LIMIT)
  })

  it('onChange 在每次 dispatch 后调用（含未改变的尝试）', () => {
    const seen: string[] = []
    const control = useAgentControl({ onChange: (e) => seen.push(`${e.event}:${e.to}`) })
    control.start()
    control.start() // 未改变，但仍记录
    expect(seen).toEqual(['start:running', 'start:running'])
  })
})

describe('controlToDollState / controlBannerText', () => {
  it('每个控制状态都有对应的娃娃表情与横幅文案', () => {
    expect(controlToDollState('running')).toBe('working')
    expect(controlToDollState('paused')).toBe('thinking')
    expect(controlToDollState('user-control')).toBe('listening')
    expect(controlToDollState('idle')).toBe('idle')
    expect(controlBannerText('running')).toContain('Mallow 正在控制')
    expect(controlBannerText('user-control')).toContain('你正在控制')
    expect(controlBannerText('idle')).toContain('未在控制')
  })
})

describe('任务卡片状态', () => {
  it('taskStatusLabel 覆盖全部 7 种状态，not-wired 明确标为未接线', () => {
    expect(taskStatusLabel('queued')).toBe('排队中')
    expect(taskStatusLabel('running')).toBe('进行中')
    expect(taskStatusLabel('paused')).toBe('已暂停')
    expect(taskStatusLabel('done')).toBe('已完成')
    expect(taskStatusLabel('failed')).toBe('失败')
    expect(taskStatusLabel('stopped')).toBe('已停止')
    expect(taskStatusLabel('not-wired')).toBe('未接线')
  })

  it('isTaskActive 只认 running / paused', () => {
    const running: AgentTaskItem = { id: 'a', title: 't', status: 'running' }
    const paused: AgentTaskItem = { id: 'b', title: 't', status: 'paused' }
    const wired: AgentTaskItem = { id: 'c', title: 't', status: 'not-wired' }
    const done: AgentTaskItem = { id: 'd', title: 't', status: 'done' }
    expect(isTaskActive(running)).toBe(true)
    expect(isTaskActive(paused)).toBe(true)
    expect(isTaskActive(wired)).toBe(false)
    expect(isTaskActive(done)).toBe(false)
  })
})

describe('Heartbeat 节流（shouldFireHeartbeat / nextHeartbeatAt）', () => {
  const MIN = 60_000
  const INTERVAL = 30 * MIN

  it('从未跑过 → 可以触发', () => {
    expect(shouldFireHeartbeat(null, 1_000_000, INTERVAL)).toBe(true)
  })

  it('间隔内 → 不触发；恰满间隔 → 触发', () => {
    expect(shouldFireHeartbeat(1_000_000, 1_000_000 + 29 * MIN, INTERVAL)).toBe(false)
    expect(shouldFireHeartbeat(1_000_000, 1_000_000 + INTERVAL, INTERVAL)).toBe(true)
    expect(shouldFireHeartbeat(1_000_000, 1_000_000 + 31 * MIN, INTERVAL)).toBe(true)
  })

  it('时钟回拨（now 早于 last）→ 不触发', () => {
    expect(shouldFireHeartbeat(2_000_000, 1_000_000, INTERVAL)).toBe(false)
  })

  it('interval <= 0 → 永不触发（未配置不是立即触发）', () => {
    expect(shouldFireHeartbeat(null, 1_000_000, 0)).toBe(false)
    expect(shouldFireHeartbeat(null, 1_000_000, -5)).toBe(false)
  })

  it('nextHeartbeatAt：未跑过或未配置时为 null，否则为 last + interval', () => {
    expect(nextHeartbeatAt(null, INTERVAL)).toBeNull()
    expect(nextHeartbeatAt(1_000_000, 0)).toBeNull()
    expect(nextHeartbeatAt(1_000_000, INTERVAL)).toBe(1_000_000 + INTERVAL)
  })
})
