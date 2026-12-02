// useMallowPet.test.ts — Mallow 升级第 4 路（桌宠与聊天页集成）。
//
// 覆盖：15 态 labels 穷举、摸摸头切态与回落、打招呼 / 深夜提醒的时段门、
// 真实事件打断短暂表达态、勿扰静默、既有 dwell / 事件兼容。
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import {
  MALLOW_PET_CELEBRATE_DWELL_MS,
  MALLOW_PET_DONE_DWELL_MS,
  MALLOW_PET_GREETING_MS,
  MALLOW_PET_PAT_MS,
  MALLOW_PET_STATE_LABELS,
  isMallowGreetingHour,
  isMallowLateNightHour,
  useMallowPet,
} from './useMallowPet'
import type { DollState } from '../components/marguerite/DollCompanion.vue'

/** 全项目统一的 15 态标准清单（不许自创别名）。 */
const FIFTEEN_STATES: DollState[] = [
  'idle',
  'listening',
  'thinking',
  'working',
  'done',
  'error',
  'celebrating',
  'looking',
  'puzzled',
  'dozing',
  'petted',
  'proud',
  'shy',
  'greeting',
  'attentive',
]

function memoryStorage(): Pick<Storage, 'getItem' | 'setItem'> {
  const store = new Map<string, string>()
  return {
    getItem: (key: string) => store.get(key) ?? null,
    setItem: (key: string, value: string) => {
      store.set(key, value)
    },
  }
}

describe('MALLOW_PET_STATE_LABELS（15 态穷举）', () => {
  it('恰好 15 态，不多不少', () => {
    expect(Object.keys(MALLOW_PET_STATE_LABELS).sort()).toEqual([...FIFTEEN_STATES].sort())
  })

  it('每态都有温柔的非空文案', () => {
    for (const state of FIFTEEN_STATES) {
      const label = MALLOW_PET_STATE_LABELS[state]
      expect(typeof label).toBe('string')
      expect(label.length).toBeGreaterThan(0)
    }
  })

  it('既有 7 态文案不变', () => {
    expect(MALLOW_PET_STATE_LABELS.idle).toBe('待机')
    expect(MALLOW_PET_STATE_LABELS.listening).toBe('倾听中')
    expect(MALLOW_PET_STATE_LABELS.thinking).toBe('思考中')
    expect(MALLOW_PET_STATE_LABELS.working).toBe('工作中')
    expect(MALLOW_PET_STATE_LABELS.done).toBe('已完成')
    expect(MALLOW_PET_STATE_LABELS.error).toBe('出错了')
    expect(MALLOW_PET_STATE_LABELS.celebrating).toBe('庆祝')
  })

  it('新表达态有文案', () => {
    expect(MALLOW_PET_STATE_LABELS.petted).toBe('被摸摸头，好开心')
    expect(MALLOW_PET_STATE_LABELS.greeting).toBe('在打招呼')
    expect(MALLOW_PET_STATE_LABELS.dozing).toBe('打盹中')
    expect(MALLOW_PET_STATE_LABELS.looking).toBe('在看你呢')
    expect(MALLOW_PET_STATE_LABELS.attentive).toBe('认真听着')
  })
})

describe('时段门（纯函数，只看真实时钟）', () => {
  it('打招呼只在早上 6–10 点（含端点）', () => {
    for (const h of [6, 7, 8, 9, 10]) expect(isMallowGreetingHour(h)).toBe(true)
    for (const h of [0, 5, 11, 22, 23]) expect(isMallowGreetingHour(h)).toBe(false)
    expect(isMallowGreetingHour(-1)).toBe(false)
    expect(isMallowGreetingHour(24)).toBe(false)
    expect(isMallowGreetingHour(8.5)).toBe(false)
    expect(isMallowGreetingHour(Number.NaN)).toBe(false)
  })

  it('深夜提醒只在 23–5 点（含端点）', () => {
    for (const h of [23, 0, 1, 4, 5]) expect(isMallowLateNightHour(h)).toBe(true)
    for (const h of [6, 12, 22]) expect(isMallowLateNightHour(h)).toBe(false)
    expect(isMallowLateNightHour(-1)).toBe(false)
    expect(isMallowLateNightHour(24)).toBe(false)
  })
})

describe('useMallowPet 短暂表达态', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  it('摸摸头：petted 1.5 秒后回落到之前的状态', () => {
    const pet = useMallowPet({ storage: memoryStorage() })
    expect(pet.pat()).toBe(true)
    expect(pet.dollState.value).toBe('petted')
    vi.advanceTimersByTime(MALLOW_PET_PAT_MS - 1)
    expect(pet.dollState.value).toBe('petted')
    vi.advanceTimersByTime(1)
    expect(pet.dollState.value).toBe('idle')
    pet.dispose()
  })

  it('摸摸头回落到进入前的工作态，不是硬回 idle', () => {
    const pet = useMallowPet({ storage: memoryStorage() })
    pet.applyAgentEvent({ type: 'agent-working' })
    expect(pet.dollState.value).toBe('working')
    pet.pat()
    expect(pet.dollState.value).toBe('petted')
    vi.advanceTimersByTime(MALLOW_PET_PAT_MS)
    expect(pet.dollState.value).toBe('working')
    pet.dispose()
  })

  it('重复摸头只续期，不把 petted 当成回落目标', () => {
    const pet = useMallowPet({ storage: memoryStorage() })
    pet.pat()
    vi.advanceTimersByTime(1000)
    pet.pat()
    vi.advanceTimersByTime(1000)
    expect(pet.dollState.value).toBe('petted')
    vi.advanceTimersByTime(MALLOW_PET_PAT_MS - 1000)
    expect(pet.dollState.value).toBe('idle')
    pet.dispose()
  })

  it('真实事件到达立即打断摸头，不等回落', () => {
    const pet = useMallowPet({ storage: memoryStorage() })
    pet.pat()
    expect(pet.dollState.value).toBe('petted')
    pet.applyAgentEvent({ type: 'agent-working' })
    expect(pet.dollState.value).toBe('working')
    vi.advanceTimersByTime(MALLOW_PET_PAT_MS)
    expect(pet.dollState.value).toBe('working')
    pet.dispose()
  })

  it('早上打招呼：greeting 2 秒后回落；非早上不触发', () => {
    const pet = useMallowPet({ storage: memoryStorage() })
    expect(pet.greetIfMorning(8)).toBe(true)
    expect(pet.dollState.value).toBe('greeting')
    vi.advanceTimersByTime(MALLOW_PET_GREETING_MS)
    expect(pet.dollState.value).toBe('idle')
    expect(pet.greetIfMorning(14)).toBe(false)
    expect(pet.dollState.value).toBe('idle')
    pet.dispose()
  })

  it('深夜提醒：dozing 粘住不动，直到下一个真实事件', () => {
    const pet = useMallowPet({ storage: memoryStorage() })
    expect(pet.restIfLateNight(23)).toBe(true)
    expect(pet.dollState.value).toBe('dozing')
    vi.advanceTimersByTime(60_000)
    expect(pet.dollState.value).toBe('dozing')
    pet.applyAgentEvent({ type: 'agent-idle' })
    expect(pet.dollState.value).toBe('idle')
    expect(pet.restIfLateNight(14)).toBe(false)
    expect(pet.dollState.value).toBe('idle')
    pet.dispose()
  })

  it('勿扰时摸头 / 打招呼 / 深夜提醒全部静默', () => {
    const pet = useMallowPet({ storage: memoryStorage() })
    pet.setDnd(true)
    expect(pet.pat()).toBe(false)
    expect(pet.greetIfMorning(8)).toBe(false)
    expect(pet.restIfLateNight(23)).toBe(false)
    expect(pet.dollState.value).toBe('idle')
    pet.dispose()
  })

  it('dispose 清掉摸头计时：到期不再回落', () => {
    const pet = useMallowPet({ storage: memoryStorage() })
    pet.pat()
    pet.dispose()
    vi.advanceTimersByTime(MALLOW_PET_PAT_MS)
    expect(pet.dollState.value).toBe('petted')
  })
})

describe('useMallowPet 既有行为兼容', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  it('done / celebrating 仍按原 dwell 回 idle', () => {
    const pet = useMallowPet({ storage: memoryStorage() })
    pet.applyAgentEvent({ type: 'agent-done' })
    expect(pet.dollState.value).toBe('done')
    vi.advanceTimersByTime(MALLOW_PET_DONE_DWELL_MS)
    expect(pet.dollState.value).toBe('idle')
    pet.applyAgentEvent({ type: 'agent-celebrated' })
    vi.advanceTimersByTime(MALLOW_PET_CELEBRATE_DWELL_MS)
    expect(pet.dollState.value).toBe('idle')
    pet.dispose()
  })

  it('未知事件仍被忽略，勿扰仍丢弃事件', () => {
    const pet = useMallowPet({ storage: memoryStorage() })
    expect(pet.applyAgentEvent({ type: 'agent-unknown' as never }).applied).toBe(false)
    expect(pet.dollState.value).toBe('idle')
    pet.setDnd(true)
    expect(pet.applyAgentEvent({ type: 'agent-working' }).applied).toBe(false)
    expect(pet.dollState.value).toBe('idle')
    pet.dispose()
  })
})
