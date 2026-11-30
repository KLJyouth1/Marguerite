// useMallowPet.test.ts — Mallow 桌宠状态机自检。
//
// 断言重点（设计稿 §3）：状态只认真实事件；未知事件忽略；done/celebrating
// 只 dwell 后回 idle；error 粘性；勿扰丢弃事件不补发；偏好损坏回退默认值；
// 拖拽夹取与贴边是纯函数。
//
// Run: `npm run test -- useMallowPet`（独立 harness，见 review/harness）。
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import {
  MALLOW_PET_DONE_DWELL_MS,
  MALLOW_PET_CELEBRATE_DWELL_MS,
  MALLOW_PET_STORAGE_KEY,
  clampPetPosition,
  defaultPetPosition,
  loadMallowPetPreferences,
  saveMallowPetPreferences,
  snapPetPosition,
  useMallowPet,
  type MallowPetAgentEvent,
} from './useMallowPet'

function memoryStorage(initial: Record<string, string> = {}): Storage {
  const store = new Map<string, string>(Object.entries(initial))
  return {
    getItem: (k: string) => store.get(k) ?? null,
    setItem: (k: string, v: string) => {
      store.set(k, v)
    },
    removeItem: (k: string) => {
      store.delete(k)
    },
    clear: () => store.clear(),
    key: (i: number) => [...store.keys()][i] ?? null,
    get length() {
      return store.size
    },
  } as Storage
}

const VIEWPORT = { width: 1920, height: 1080 }

describe('useMallowPet — 状态只映射真实事件', () => {
  beforeEach(() => {
    vi.useFakeTimers()
  })
  afterEach(() => {
    vi.useRealTimers()
  })

  it('无事件时是待机，不会自己变成 thinking/working/done', () => {
    const pet = useMallowPet({ storage: memoryStorage() })
    expect(pet.dollState.value).toBe('idle')
    expect(pet.statusText.value).toBe('Mallow：待机')
    pet.dispose()
  })

  it.each([
    ['agent-listening', 'listening'],
    ['agent-thinking', 'thinking'],
    ['agent-working', 'working'],
    ['agent-done', 'done'],
    ['agent-error', 'error'],
    ['agent-celebrated', 'celebrating'],
    ['agent-idle', 'idle'],
  ] as Array<[MallowPetAgentEvent['type'], string]>)('%s → %s', (type, state) => {
    const pet = useMallowPet({ storage: memoryStorage() })
    const outcome = pet.applyAgentEvent({ type })
    expect(outcome.applied).toBe(true)
    expect(outcome.reason).toBeNull()
    expect(pet.dollState.value).toBe(state)
    expect(pet.lastEvent.value?.type).toBe(type)
    pet.dispose()
  })

  it('未知事件原样忽略：不改状态、不记 lastEvent、不抛错', () => {
    const pet = useMallowPet({ storage: memoryStorage() })
    pet.applyAgentEvent({ type: 'agent-working' })
    const outcome = pet.applyAgentEvent({ type: 'agent-teleported' } as unknown as MallowPetAgentEvent)
    expect(outcome.applied).toBe(false)
    expect(outcome.reason).toBe('unknown-event-ignored')
    expect(pet.dollState.value).toBe('working')
    expect(pet.lastEvent.value?.type).toBe('agent-working')
    expect(pet.applyAgentEvent(null).applied).toBe(false)
    expect(pet.applyAgentEvent(undefined).applied).toBe(false)
    pet.dispose()
  })

  it('done 只停留 4 秒后回待机；期间来新事件不被误写回待机', () => {
    const pet = useMallowPet({ storage: memoryStorage() })
    pet.applyAgentEvent({ type: 'agent-done' })
    expect(pet.dollState.value).toBe('done')
    vi.advanceTimersByTime(MALLOW_PET_DONE_DWELL_MS - 1)
    expect(pet.dollState.value).toBe('done')
    vi.advanceTimersByTime(1)
    expect(pet.dollState.value).toBe('idle')

    pet.applyAgentEvent({ type: 'agent-done' })
    vi.advanceTimersByTime(1000)
    pet.applyAgentEvent({ type: 'agent-working' })
    vi.advanceTimersByTime(MALLOW_PET_DONE_DWELL_MS)
    expect(pet.dollState.value).toBe('working')
    pet.dispose()
  })

  it('celebrating 只停留 3 秒后回待机', () => {
    const pet = useMallowPet({ storage: memoryStorage() })
    pet.applyAgentEvent({ type: 'agent-celebrated' })
    expect(pet.dollState.value).toBe('celebrating')
    vi.advanceTimersByTime(MALLOW_PET_CELEBRATE_DWELL_MS)
    expect(pet.dollState.value).toBe('idle')
    pet.dispose()
  })

  it('error 是粘性的：时间过去仍是 error，直到下一个真实事件或手动清除', () => {
    const pet = useMallowPet({ storage: memoryStorage() })
    pet.applyAgentEvent({ type: 'agent-error', message: '网关超时' })
    vi.advanceTimersByTime(60_000)
    expect(pet.dollState.value).toBe('error')
    expect(pet.clearError()).toBe(true)
    expect(pet.dollState.value).toBe('idle')
    expect(pet.clearError()).toBe(false)
    pet.applyAgentEvent({ type: 'agent-error' })
    pet.applyAgentEvent({ type: 'agent-thinking' })
    expect(pet.dollState.value).toBe('thinking')
    pet.dispose()
  })

  it('勿扰期间事件直接丢弃、不补发；关勿扰后新事件才生效', () => {
    const pet = useMallowPet({ storage: memoryStorage() })
    pet.setDnd(true)
    const outcome = pet.applyAgentEvent({ type: 'agent-working' })
    expect(outcome.applied).toBe(false)
    expect(outcome.reason).toBe('do-not-disturb')
    expect(pet.dollState.value).toBe('idle')
    expect(pet.lastEvent.value).toBeNull()
    expect(pet.statusText.value).toContain('勿扰中')
    pet.setDnd(false)
    pet.applyAgentEvent({ type: 'agent-working' })
    expect(pet.dollState.value).toBe('working')
    pet.dispose()
  })

  it('进勿扰立即静止：进行中的 done 不等 dwell，直接回待机', () => {
    const pet = useMallowPet({ storage: memoryStorage() })
    pet.applyAgentEvent({ type: 'agent-done' })
    pet.setDnd(true)
    expect(pet.dollState.value).toBe('idle')
    vi.advanceTimersByTime(MALLOW_PET_DONE_DWELL_MS)
    expect(pet.dollState.value).toBe('idle')
    pet.dispose()
  })
})

describe('useMallowPet — 模式换装与偏好', () => {
  it('setMode 只接受四种模式，非法值拒绝且保持原模式', () => {
    const pet = useMallowPet({ storage: memoryStorage() })
    expect(pet.setMode('video')).toBe(true)
    expect(pet.mode.value).toBe('video')
    expect(pet.setMode('whale')).toBe(false)
    expect(pet.mode.value).toBe('video')
    expect(pet.setMode(undefined)).toBe(false)
    pet.dispose()
  })

  it('偏好 round-trip：隐藏/位置/模式/勿扰都存得住、读得回', () => {
    const storage = memoryStorage()
    const pet = useMallowPet({ storage, viewport: VIEWPORT })
    pet.setMode('coding')
    pet.setDnd(true)
    pet.hidePet()
    expect(pet.persistPreferences()).toBe(true)
    const loaded = loadMallowPetPreferences(storage)
    expect(loaded).toEqual({
      visible: false,
      position: { x: pet.position.value.x, y: pet.position.value.y },
      mode: 'coding',
      dnd: true,
    })
    const pet2 = useMallowPet({ storage })
    expect(pet2.mode.value).toBe('coding')
    expect(pet2.dnd.value).toBe(true)
    expect(pet2.visible.value).toBe(false)
    pet.dispose()
    pet2.dispose()
  })

  it('偏好损坏回退：坏 JSON / 非法模式 / 非法位置逐项回默认值', () => {
    const badJson = memoryStorage({ [MALLOW_PET_STORAGE_KEY]: '{not json' })
    expect(loadMallowPetPreferences(badJson)).toEqual({
      visible: true,
      position: null,
      mode: 'home',
      dnd: false,
    })
    const badFields = memoryStorage({
      [MALLOW_PET_STORAGE_KEY]: JSON.stringify({
        visible: 'yes',
        position: { x: 'a', y: null },
        mode: 'whale',
        dnd: 1,
      }),
    })
    expect(loadMallowPetPreferences(badFields)).toEqual({
      visible: true,
      position: null,
      mode: 'home',
      dnd: false,
    })
    expect(loadMallowPetPreferences(null)).toEqual({
      visible: true,
      position: null,
      mode: 'home',
      dnd: false,
    })
  })

  it('storage 不可用时读写都不抛错，返回 false / 默认值', () => {
    const throwing = {
      getItem: () => {
        throw new Error('denied')
      },
      setItem: () => {
        throw new Error('denied')
      },
    } as unknown as Storage
    expect(loadMallowPetPreferences(throwing)).toEqual({
      visible: true,
      position: null,
      mode: 'home',
      dnd: false,
    })
    expect(saveMallowPetPreferences({ visible: true, position: null, mode: 'home', dnd: false }, throwing)).toBe(false)
  })

  it('隐藏/恢复只改 visible 并持久化，不改状态与模式', () => {
    const storage = memoryStorage()
    const pet = useMallowPet({ storage })
    pet.applyAgentEvent({ type: 'agent-thinking' })
    pet.hidePet()
    expect(pet.visible.value).toBe(false)
    expect(pet.dollState.value).toBe('thinking')
    pet.restorePet()
    expect(pet.visible.value).toBe(true)
    expect(pet.dollState.value).toBe('thinking')
    expect(JSON.parse(storage.getItem(MALLOW_PET_STORAGE_KEY) as string).visible).toBe(true)
    pet.dispose()
  })
})

describe('useMallowPet — 位置、贴边与拖拽', () => {
  it('缺省位置是视口右下角（留 24px 边距）；无视口回退 (640, 480)', () => {
    expect(defaultPetPosition(VIEWPORT)).toEqual({ x: 1920 - 168 - 24, y: 1080 - 208 - 24 })
    expect(defaultPetPosition(null)).toEqual({ x: 640, y: 480 })
    expect(defaultPetPosition({ width: 0, height: 0 })).toEqual({ x: 640, y: 480 })
  })

  it('clamp：位置不许跑出视口', () => {
    expect(clampPetPosition({ x: -50, y: -20 }, VIEWPORT)).toEqual({ x: 0, y: 0 })
    expect(clampPetPosition({ x: 5000, y: 5000 }, VIEWPORT)).toEqual({ x: 1920 - 168, y: 1080 - 208 })
    expect(clampPetPosition({ x: 100, y: 100 }, VIEWPORT)).toEqual({ x: 100, y: 100 })
  })

  it('snap：离边 ≤16px 就吸到边上，远了不动', () => {
    expect(snapPetPosition({ x: 10, y: 100 }, VIEWPORT)).toEqual({ x: 0, y: 100 })
    expect(snapPetPosition({ x: 1920 - 168 - 5, y: 1080 - 208 - 8 }, VIEWPORT)).toEqual({
      x: 1920 - 168,
      y: 1080 - 208,
    })
    expect(snapPetPosition({ x: 100, y: 100 }, VIEWPORT)).toEqual({ x: 100, y: 100 })
  })

  it('拖拽流程：begin → update 跟手 → end 贴边并持久化；隐藏时不能开始拖', () => {
    const storage = memoryStorage()
    const pet = useMallowPet({ storage, viewport: VIEWPORT, position: { x: 100, y: 100 } })
    expect(pet.beginDrag(120, 130)).toBe(true)
    expect(pet.dragging.value).toBe(true)
    const moved = pet.updateDrag(200, 200, VIEWPORT)
    expect(moved).toEqual({ x: 180, y: 170 })
    const end = pet.endDrag(VIEWPORT)
    expect(end).toEqual({ x: 180, y: 170 })
    expect(pet.dragging.value).toBe(false)
    expect(pet.updateDrag(300, 300, VIEWPORT)).toBeNull()
    const saved = JSON.parse(storage.getItem(MALLOW_PET_STORAGE_KEY) as string)
    expect(saved.position).toEqual({ x: 180, y: 170 })
    pet.hidePet()
    expect(pet.beginDrag(200, 200)).toBe(false)
    pet.dispose()
  })

  it('拖到右边缘松手会吸边', () => {
    const pet = useMallowPet({ storage: memoryStorage(), viewport: VIEWPORT, position: { x: 100, y: 100 } })
    pet.beginDrag(110, 110)
    pet.updateDrag(1920 - 168 - 10 + 10, 200, VIEWPORT)
    const end = pet.endDrag(VIEWPORT)
    expect(end.x).toBe(1920 - 168)
    pet.dispose()
  })
})
