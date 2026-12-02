// useMallowGrowth.test.ts — Mallow 养成系统 scratch harness（vitest）。
//
// 只测 useMallowGrowth.ts 的纯逻辑 + 注入式 storage，不碰真实 localStorage、
// 不联网。跑法（参考 whale-removal-harness 的搭法）：把本文件与
// useMallowGrowth.ts 拷进一个最小 vitest harness 的 webui/src/composables/
// 下，`npx vitest run webui/src/composables/useMallowGrowth.test.ts`。

import { describe, expect, it } from 'vitest'
import {
  DEFAULT_MALLOW_GROWTH_STATE,
  MALLOW_GROWTH_STORAGE_KEY,
  greetingForHour,
  loadMallowGrowth,
  progressFor,
  saveMallowGrowth,
  shouldRemindRest,
  stageFor,
  useMallowGrowth,
} from './useMallowGrowth'
import type { MallowGrowthState } from './useMallowGrowth'

/** 内存版 Storage：与真实 localStorage 同接口，隔离测试。 */
function memoryStorage(initial?: Record<string, string>): Map<string, string> {
  return new Map(Object.entries(initial ?? {}))
}

function storageLike(map: Map<string, string>): Pick<Storage, 'getItem' | 'setItem'> {
  return {
    getItem: (key: string) => map.get(key) ?? null,
    setItem: (key: string, value: string) => {
      map.set(key, value)
    },
  }
}

function throwingStorage(): Pick<Storage, 'getItem' | 'setItem'> {
  return {
    getItem: () => {
      throw new Error('storage unavailable')
    },
    setItem: () => {
      throw new Error('storage unavailable')
    },
  }
}

function state(over: Partial<MallowGrowthState>): MallowGrowthState {
  return {
    affection: 0,
    pats: 0,
    tasksDone: 0,
    streakDays: 0,
    lastActiveDay: '',
    unlockedOutfits: [],
    ...over,
  }
}

/** 固定本地日期：用中午 12 点构造，避开时区/夏令时边界。 */
function noon(day: string): Date {
  return new Date(`${day}T12:00:00`)
}

describe('默认值', () => {
  it('空 storage 读出全零默认值', () => {
    expect(loadMallowGrowth(storageLike(memoryStorage()))).toEqual(
      DEFAULT_MALLOW_GROWTH_STATE,
    )
  })

  it('storage 为 null / undefined 时回落默认值，不抛错', () => {
    expect(loadMallowGrowth(null)).toEqual(DEFAULT_MALLOW_GROWTH_STATE)
    expect(loadMallowGrowth(undefined)).toEqual(DEFAULT_MALLOW_GROWTH_STATE)
  })

  it('默认状态是 seed，进度为 0', () => {
    const s = state({})
    expect(stageFor(s)).toBe('seed')
    expect(progressFor(s)).toBe(0)
  })
})

describe('读写 round-trip', () => {
  it('save 后 load 原样读回', () => {
    const map = memoryStorage()
    const storage = storageLike(map)
    const saved = state({
      affection: 42,
      pats: 12,
      tasksDone: 7,
      streakDays: 4,
      lastActiveDay: '2026-11-30',
      unlockedOutfits: ['daisy-crown', 'star-pin'],
    })
    expect(saveMallowGrowth(saved, storage)).toBe(true)
    expect(map.get(MALLOW_GROWTH_STORAGE_KEY)).toBe(JSON.stringify(saved))
    expect(loadMallowGrowth(storage)).toEqual(saved)
  })

  it('存储键名前缀为 marguerite.mallow.', () => {
    expect(MALLOW_GROWTH_STORAGE_KEY).toBe('marguerite.mallow.growth.v1')
    expect(MALLOW_GROWTH_STORAGE_KEY.startsWith('marguerite.mallow.')).toBe(true)
  })

  it('写失败静默返回 false，不抛错', () => {
    expect(() => saveMallowGrowth(state({}), throwingStorage())).not.toThrow()
    expect(saveMallowGrowth(state({}), throwingStorage())).toBe(false)
    expect(() => loadMallowGrowth(throwingStorage())).not.toThrow()
    expect(loadMallowGrowth(throwingStorage())).toEqual(DEFAULT_MALLOW_GROWTH_STATE)
  })
})

describe('非法数据回落', () => {
  it('损坏的 JSON 回落默认值', () => {
    const map = memoryStorage({ [MALLOW_GROWTH_STORAGE_KEY]: '{not json' })
    expect(loadMallowGrowth(storageLike(map))).toEqual(DEFAULT_MALLOW_GROWTH_STATE)
  })

  it('非对象 JSON（数组/数字/字符串）回落默认值', () => {
    for (const raw of ['[]', '42', '"hello"', 'null']) {
      const map = memoryStorage({ [MALLOW_GROWTH_STORAGE_KEY]: raw })
      expect(loadMallowGrowth(storageLike(map))).toEqual(DEFAULT_MALLOW_GROWTH_STATE)
    }
  })

  it('非法字段逐项回落，合法字段保留', () => {
    const map = memoryStorage({
      [MALLOW_GROWTH_STORAGE_KEY]: JSON.stringify({
        affection: -5,
        pats: 2.5,
        tasksDone: 'many',
        streakDays: 3,
        lastActiveDay: 'yesterday',
        unlockedOutfits: ['daisy-crown', 'not-an-outfit', 'daisy-crown', 7],
      }),
    })
    expect(loadMallowGrowth(storageLike(map))).toEqual(
      state({
        affection: 0,
        pats: 0,
        tasksDone: 0,
        streakDays: 3,
        lastActiveDay: '',
        // streakDays 3 已达 star-pin 里程碑，读入时按真实计数补齐；
        // daisy-crown 本身合法，保留
        unlockedOutfits: ['daisy-crown', 'star-pin'],
      }),
    )
  })

  it('合法的 lastActiveDay 保留', () => {
    const map = memoryStorage({
      [MALLOW_GROWTH_STORAGE_KEY]: JSON.stringify(state({ lastActiveDay: '2026-11-29' })),
    })
    expect(loadMallowGrowth(storageLike(map)).lastActiveDay).toBe('2026-11-29')
  })
})

describe('连续天数计算', () => {
  it('首次访问：streak=1，亲密度 +3，记下当天', () => {
    const g = useMallowGrowth({
      storage: storageLike(memoryStorage()),
      now: () => noon('2026-11-30'),
    })
    g.recordVisit()
    expect(g.state.value.streakDays).toBe(1)
    expect(g.state.value.affection).toBe(3)
    expect(g.state.value.lastActiveDay).toBe('2026-11-30')
  })

  it('同一天重复访问不重复计', () => {
    const g = useMallowGrowth({
      storage: storageLike(memoryStorage()),
      now: () => noon('2026-11-30'),
    })
    g.recordVisit()
    g.recordVisit()
    g.recordVisit()
    expect(g.state.value.streakDays).toBe(1)
    expect(g.state.value.affection).toBe(3)
  })

  it('跨天连续访问：streak +1，每天各 +3 亲密度', () => {
    let day = '2026-11-30'
    const g = useMallowGrowth({
      storage: storageLike(memoryStorage()),
      now: () => noon(day),
    })
    g.recordVisit()
    day = '2026-12-01'
    g.recordVisit()
    day = '2026-12-02'
    g.recordVisit()
    expect(g.state.value.streakDays).toBe(3)
    expect(g.state.value.affection).toBe(9)
    expect(g.state.value.lastActiveDay).toBe('2026-12-02')
  })

  it('断档后重新计：隔 2 天 streak 回到 1', () => {
    let day = '2026-11-30'
    const g = useMallowGrowth({
      storage: storageLike(memoryStorage()),
      now: () => noon(day),
    })
    g.recordVisit()
    day = '2026-12-01'
    g.recordVisit()
    expect(g.state.value.streakDays).toBe(2)
    day = '2026-12-04' // 断档 2 天
    g.recordVisit()
    expect(g.state.value.streakDays).toBe(1)
    expect(g.state.value.lastActiveDay).toBe('2026-12-04')
  })

  it('跨月、跨年连续不断档', () => {
    let day = '2026-12-31'
    const g = useMallowGrowth({
      storage: storageLike(memoryStorage()),
      now: () => noon(day),
    })
    g.recordVisit()
    day = '2027-01-01'
    g.recordVisit()
    expect(g.state.value.streakDays).toBe(2)
  })

  it('recordVisit 会持久化：重建后 streak 与日期都在', () => {
    const map = memoryStorage()
    const storage = storageLike(map)
    const g = useMallowGrowth({ storage, now: () => noon('2026-11-30') })
    g.recordVisit()
    const reloaded = loadMallowGrowth(storage)
    expect(reloaded.streakDays).toBe(1)
    expect(reloaded.lastActiveDay).toBe('2026-11-30')
    expect(reloaded.affection).toBe(3)
  })
})

describe('阶段进阶阈值', () => {
  it('seed：初始与阈值之下', () => {
    expect(stageFor(state({ affection: 29, streakDays: 2 }))).toBe('seed')
    expect(stageFor(state({ affection: 0, streakDays: 0 }))).toBe('seed')
  })

  it('sprout：亲密度 ≥30 即进阶（即使 streak 不足）', () => {
    expect(stageFor(state({ affection: 30, streakDays: 0 }))).toBe('sprout')
  })

  it('sprout：连续 3 天即进阶（即使亲密度不足）', () => {
    expect(stageFor(state({ affection: 0, streakDays: 3 }))).toBe('sprout')
  })

  it('bloom 需要两者同时满足：只满足其一仍是 sprout', () => {
    expect(stageFor(state({ affection: 100, streakDays: 6 }))).toBe('sprout')
    expect(stageFor(state({ affection: 99, streakDays: 7 }))).toBe('sprout')
    expect(stageFor(state({ affection: 100, streakDays: 7 }))).toBe('bloom')
    expect(stageFor(state({ affection: 150, streakDays: 30 }))).toBe('bloom')
  })

  it('progress：seed 取两条进度较大者；sprout 取两条平均值；bloom 为 1', () => {
    expect(progressFor(state({ affection: 15, streakDays: 0 }))).toBeCloseTo(0.5)
    // 只凭连续 3 天进 sprout：(0 + 3/7) / 2
    expect(progressFor(state({ affection: 0, streakDays: 3 }))).toBeCloseTo(3 / 14)
    // sprout 后：亲密度 60/100=0.6，天数 3/7，平均值
    expect(progressFor(state({ affection: 60, streakDays: 3 }))).toBeCloseTo(
      (0.6 + 3 / 7) / 2,
    )
    expect(progressFor(state({ affection: 100, streakDays: 7 }))).toBe(1)
    expect(progressFor(state({ affection: 200, streakDays: 30 }))).toBe(1)
  })

  it('composable 的 stage/progress 随真实记录联动', () => {
    const g = useMallowGrowth({ storage: storageLike(memoryStorage()) })
    expect(g.stage.value).toBe('seed')
    for (let i = 0; i < 15; i++) g.recordPat() // 15×2=30 亲密度
    expect(g.stage.value).toBe('sprout')
    expect(g.progress.value).toBeGreaterThan(0)
    expect(g.progress.value).toBeLessThan(1)
  })
})

describe('里程碑解锁条件', () => {
  it('10 次摸摸 → daisy-crown；9 次不解锁', () => {
    const g = useMallowGrowth({ storage: storageLike(memoryStorage()) })
    for (let i = 0; i < 9; i++) g.recordPat()
    expect(g.state.value.unlockedOutfits).not.toContain('daisy-crown')
    g.recordPat()
    expect(g.state.value.unlockedOutfits).toContain('daisy-crown')
  })

  it('连续 3 天 → star-pin；2 天不解锁', () => {
    let day = '2026-11-30'
    const g = useMallowGrowth({
      storage: storageLike(memoryStorage()),
      now: () => noon(day),
    })
    g.recordVisit()
    day = '2026-12-01'
    g.recordVisit()
    expect(g.state.value.unlockedOutfits).not.toContain('star-pin')
    day = '2026-12-02'
    g.recordVisit()
    expect(g.state.value.unlockedOutfits).toContain('star-pin')
  })

  it('完成 20 个任务 → golden-ribbon；19 个不解锁', () => {
    const g = useMallowGrowth({ storage: storageLike(memoryStorage()) })
    for (let i = 0; i < 19; i++) g.recordTaskDone()
    expect(g.state.value.unlockedOutfits).not.toContain('golden-ribbon')
    g.recordTaskDone()
    expect(g.state.value.unlockedOutfits).toContain('golden-ribbon')
  })

  it('到达 bloom → cloud-cape；只满足其一不解锁', () => {
    expect(
      stageFor(state({ affection: 100, streakDays: 6, unlockedOutfits: [] })),
    ).toBe('sprout')
    const g = useMallowGrowth({ storage: storageLike(memoryStorage()) })
    // 20 个任务 = 100 亲密度，再连访 7 天
    for (let i = 0; i < 20; i++) g.recordTaskDone()
    expect(g.state.value.unlockedOutfits).not.toContain('cloud-cape')
    let day = '2026-11-24'
    const g2 = useMallowGrowth({
      storage: storageLike(memoryStorage()),
      now: () => noon(day),
    })
    for (let i = 0; i < 20; i++) g2.recordTaskDone()
    for (let i = 0; i < 7; i++) {
      g2.recordVisit()
      day = `2026-11-${25 + i}`
    }
    expect(g2.stage.value).toBe('bloom')
    expect(g2.state.value.unlockedOutfits).toContain('cloud-cape')
  })

  it('已解锁的装扮不会重复出现、不会丢失', () => {
    const g = useMallowGrowth({ storage: storageLike(memoryStorage()) })
    for (let i = 0; i < 12; i++) g.recordPat()
    const once = [...g.state.value.unlockedOutfits]
    g.recordPat()
    expect(g.state.value.unlockedOutfits).toEqual(once)
    expect(once.filter((o) => o === 'daisy-crown')).toHaveLength(1)
  })
})

describe('亲密度只增不减', () => {
  it('recordPat +2、recordTaskDone +5、recordVisit 首日 +3', () => {
    const g = useMallowGrowth({
      storage: storageLike(memoryStorage()),
      now: () => noon('2026-11-30'),
    })
    g.recordPat()
    expect(g.state.value.affection).toBe(2)
    g.recordTaskDone()
    expect(g.state.value.affection).toBe(7)
    g.recordVisit()
    expect(g.state.value.affection).toBe(10)
  })

  it('任意顺序的真实记录都不会让亲密度下降', () => {
    const g = useMallowGrowth({
      storage: storageLike(memoryStorage()),
      now: () => noon('2026-11-30'),
    })
    let prev = 0
    for (let i = 0; i < 30; i++) {
      if (i % 3 === 0) g.recordPat()
      else if (i % 3 === 1) g.recordTaskDone()
      else g.recordVisit()
      expect(g.state.value.affection).toBeGreaterThanOrEqual(prev)
      prev = g.state.value.affection
    }
  })

  it('非法存档不会把亲密度读成负数', () => {
    const map = memoryStorage({
      [MALLOW_GROWTH_STORAGE_KEY]: JSON.stringify({ affection: -100 }),
    })
    expect(loadMallowGrowth(storageLike(map)).affection).toBe(0)
  })
})

describe('问候与深夜提醒', () => {
  it('greetingForHour：早上 6–10 点', () => {
    for (const h of [6, 7, 8, 9, 10]) expect(greetingForHour(h)).toBe('morning')
    expect(greetingForHour(5)).not.toBe('morning')
    expect(greetingForHour(11)).not.toBe('morning')
  })

  it('greetingForHour：下午 11–17、晚上 18–22、深夜 23–5', () => {
    for (const h of [11, 14, 17]) expect(greetingForHour(h)).toBe('afternoon')
    for (const h of [18, 20, 22]) expect(greetingForHour(h)).toBe('evening')
    for (const h of [23, 0, 1, 3, 5]) expect(greetingForHour(h)).toBe('late-night')
  })

  it('greetingForHour：非法小时返回 null', () => {
    expect(greetingForHour(-1)).toBeNull()
    expect(greetingForHour(24)).toBeNull()
    expect(greetingForHour(6.5)).toBeNull()
    expect(greetingForHour(Number.NaN)).toBeNull()
  })

  it('shouldRemindRest：深夜 23–5 为 true，其余为 false', () => {
    for (const h of [23, 0, 1, 2, 3, 4, 5]) expect(shouldRemindRest(h)).toBe(true)
    for (const h of [6, 10, 12, 18, 22]) expect(shouldRemindRest(h)).toBe(false)
    expect(shouldRemindRest(24)).toBe(false)
    expect(shouldRemindRest(-1)).toBe(false)
  })

  it('深夜问候与提醒一致：late-night 当且仅当 shouldRemindRest', () => {
    for (let h = 0; h < 24; h++) {
      expect(greetingForHour(h) === 'late-night').toBe(shouldRemindRest(h))
    }
  })
})
