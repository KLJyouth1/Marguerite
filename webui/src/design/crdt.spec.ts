import { describe, expect, it } from 'vitest'

import { CrdtDoc, compareOps, compareStamp, materializeText } from './crdt'
import { keyAfter, keyBetween } from './orderKey'
import type { DesignOp, PendingOp } from './types'

let seq = 0
function op<T extends PendingOp>(actor: string, body: T, clock?: number): DesignOp {
  seq += 1
  return { id: `${actor}:${clock ?? seq}`, actor, clock: clock ?? seq, ...body } as DesignOp
}

function replica(ops: DesignOp[]): CrdtDoc {
  const doc = new CrdtDoc()
  doc.applyBatch(ops)
  return doc
}

function textLayer(id: string, overrides: Record<string, unknown> = {}) {
  return {
    id,
    parent: 'artboard:main',
    order: 'i',
    kind: 'text' as const,
    name: id,
    x: 0,
    y: 0,
    width: 200,
    height: 40,
    visible: true,
    locked: false,
    opacity: 1,
    rotation: 0,
    radius: 0,
    fill: 'transparent',
    stroke: '',
    strokeWidth: 0,
    ...overrides,
  }
}

describe('crdt · 字段级 LWW', () => {
  it('并发改不同字段：两条都生效，谁也不覆盖谁', () => {
    seq = 0
    const ops = [
      op('human:anna', { k: 'ins', layer: textLayer('L1', { kind: 'rect' }) }),
      op('human:anna', { k: 'set', lid: 'L1', path: 'fill', value: 'ok' }),
      op('human:bob', { k: 'set', lid: 'L1', path: 'x', value: 240 }),
    ]
    const doc = replica(ops).materialize()
    expect(doc.layers.get('L1')?.fill).toBe('ok')
    expect(doc.layers.get('L1')?.x).toBe(240)
  })

  it('并发改同一字段：唯一赢家，且与到达顺序无关', () => {
    seq = 0
    const ops = [
      op('human:anna', { k: 'ins', layer: textLayer('L1', { kind: 'rect' }) }, 1),
      op('human:anna', { k: 'set', lid: 'L1', path: 'fill', value: 'ok' }, 2),
      op('human:bob', { k: 'set', lid: 'L1', path: 'fill', value: 'warn' }, 3),
    ]
    const forward = replica(ops).materialize()
    const backward = replica([...ops].reverse()).materialize()
    const shuffled = replica([ops[1], ops[2], ops[0]]).materialize()
    expect(forward.layers.get('L1')?.fill).toBe('warn')
    expect(backward.layers.get('L1')?.fill).toBe('warn')
    expect(shuffled.layers.get('L1')?.fill).toBe('warn')
  })

  it('同 clock 同字段：按 actor 字典序破平，两个副本一致', () => {
    seq = 0
    const ops = [
      op('human:anna', { k: 'ins', layer: textLayer('L1', { kind: 'rect' }) }, 1),
      op('human:anna', { k: 'set', lid: 'L1', path: 'radius', value: 4 }, 7),
      op('human:bob', { k: 'set', lid: 'L1', path: 'radius', value: 12 }, 7),
    ]
    const a = replica(ops).materialize()
    const b = replica([...ops].reverse()).materialize()
    expect(a.layers.get('L1')?.radius).toBe(b.layers.get('L1')?.radius)
    expect(a.layers.get('L1')?.radius).toBe(12) // 'human:bob' > 'human:anna'
  })

  it('删除是 LWW：删除后并发写字段不会把图层复活', () => {
    seq = 0
    const ops = [
      op('human:anna', { k: 'ins', layer: textLayer('L1') }, 1),
      op('human:anna', { k: 'del', lid: 'L1' }, 5),
      op('human:bob', { k: 'set', lid: 'L1', path: 'x', value: 10 }, 3),
    ]
    expect(replica(ops).materialize().layers.has('L1')).toBe(false)
    expect(replica([...ops].reverse()).materialize().layers.has('L1')).toBe(false)
  })

  it('撤销删除 = 用快照重新插入（更高 clock 才复活）', () => {
    seq = 0
    const base = [
      op('human:anna', { k: 'ins', layer: textLayer('L1') }, 1),
      op('human:anna', { k: 'del', lid: 'L1' }, 2),
    ]
    const resurrect = op('human:anna', { k: 'ins', layer: textLayer('L1') }, 3)
    expect(replica([...base, resurrect]).materialize().layers.has('L1')).toBe(true)
    // 更低的 clock 不能复活（避免旧撤销把删除覆盖回去）
    const stale = op('human:anna', { k: 'ins', layer: textLayer('L1') }, 1)
    expect(replica([...base, stale]).materialize().layers.has('L1')).toBe(false)
  })
})

describe('crdt · 文本字符级 RGA', () => {
  it('两人在同一位置并发插入：两段都保留，两个副本逐字符相等', () => {
    seq = 0
    const ops = [
      op('human:anna', { k: 'ins', layer: textLayer('T1') }, 1),
      op('human:anna', { k: 'tins', lid: 'T1', after: null, ids: ['base:1', 'base:2'], chars: ['A', 'B'] }, 2),
      op('human:anna', { k: 'tins', lid: 'T1', after: 'base:2', ids: ['anna:10', 'anna:11'], chars: ['X', 'Y'] }, 4),
      op('human:bob', { k: 'tins', lid: 'T1', after: 'base:2', ids: ['bob:10', 'bob:11'], chars: ['M', 'N'] }, 5),
    ]
    const forward = replica(ops).materialize()
    const backward = replica([...ops].reverse()).materialize()
    const jumbled = replica([ops[2], ops[0], ops[3], ops[1]]).materialize()
    const textOf = (doc: ReturnType<CrdtDoc['materialize']>) => doc.layers.get('T1')?.text
    expect(textOf(forward)).toBe(textOf(backward))
    expect(textOf(forward)).toBe(textOf(jumbled))
    const text = textOf(forward) ?? ''
    expect(text).toContain('AB')
    expect(text).toContain('XY')
    expect(text).toContain('MN')
    expect(text.length).toBe(6)
  })

  it('中间插入：同一前驱下按 (clock, actor) 降序，结果确定', () => {
    seq = 0
    const ops = [
      op('human:anna', { k: 'ins', layer: textLayer('T1') }, 1),
      op('human:anna', { k: 'tins', lid: 'T1', after: null, ids: ['a1', 'a2'], chars: ['a', 'b'] }, 2),
      op('human:bob', { k: 'tins', lid: 'T1', after: 'a1', ids: ['b1'], chars: ['-'] }, 3),
    ]
    expect(replica(ops).materialize().layers.get('T1')?.text).toBe('a-b')
  })

  it('A 撤销自己的输入不会抹掉 B 的字（撤销栈独立性）', () => {
    seq = 0
    const base = [
      op('human:anna', { k: 'ins', layer: textLayer('T1') }, 1),
      op('human:anna', { k: 'tins', lid: 'T1', after: null, ids: ['anna:1', 'anna:2', 'anna:3'], chars: ['A', 'A', 'A'] }, 2),
      op('human:bob', { k: 'tins', lid: 'T1', after: 'anna:3', ids: ['bob:1', 'bob:2', 'bob:3'], chars: ['B', 'B', 'B'] }, 3),
    ]
    expect(replica(base).materialize().layers.get('T1')?.text).toBe('AAABBB')
    // A 的逆 op：只 tombstone 自己的三个字符
    const undo = op('human:anna', { k: 'tdel', lid: 'T1', ids: ['anna:1', 'anna:2', 'anna:3'], deleted: true }, 9)
    const undone = replica([...base, undo]).materialize()
    expect(undone.layers.get('T1')?.text).toBe('BBB')
    expect(undone.layers.get('T1')?.textIds).toEqual(['bob:1', 'bob:2', 'bob:3'])
    // 逆 op 只来自 A：没有任何 bob: 前缀的 id 被写入
    expect(undo.k === 'tdel' && undo.ids.every((id) => id.startsWith('anna:'))).toBe(true)
    // 重做：A 的字回来，且仍在 B 前面（墓碑是结构锚点）
    const redo = op('human:anna', { k: 'tdel', lid: 'T1', ids: ['anna:1', 'anna:2', 'anna:3'], deleted: false }, 10)
    expect(replica([...base, undo, redo]).materialize().layers.get('T1')?.text).toBe('AAABBB')
  })

  it('删除中间字符后，后面别人的插入仍然可见（墓碑保留结构）', () => {
    seq = 0
    const ops = [
      op('human:anna', { k: 'ins', layer: textLayer('T1') }, 1),
      op('human:anna', { k: 'tins', lid: 'T1', after: null, ids: ['k1', 'k2'], chars: ['甲', '乙'] }, 2),
      op('human:bob', { k: 'tins', lid: 'T1', after: 'k2', ids: ['k3'], chars: ['丙'] }, 3),
      op('human:anna', { k: 'tdel', lid: 'T1', ids: ['k2'], deleted: true }, 4),
    ]
    expect(replica(ops).materialize().layers.get('T1')?.text).toBe('甲丙')
  })

  it('墓碑合并：两人同时删同一字符，之后仍能插在墓碑后面，副本一致', () => {
    seq = 0
    const ops = [
      op('human:anna', { k: 'ins', layer: textLayer('T1') }, 1),
      op('human:anna', { k: 'tins', lid: 'T1', after: null, ids: ['k1', 'k2'], chars: ['甲', '乙'] }, 2),
      // 同一字符被两人并发删除（同一个 LWW 目标，deleted=true 幂等）
      op('human:anna', { k: 'tdel', lid: 'T1', ids: ['k2'], deleted: true }, 3),
      op('human:bob', { k: 'tdel', lid: 'T1', ids: ['k2'], deleted: true }, 3),
      // 删除之后，另一个人仍然把新字插在被删字符后面：墓碑必须保留为锚点
      op('human:bob', { k: 'tins', lid: 'T1', after: 'k2', ids: ['b1'], chars: ['丙'] }, 4),
    ]
    const forward = replica(ops).materialize().layers.get('T1')
    const backward = replica([...ops].reverse()).materialize().layers.get('T1')
    expect(forward?.text).toBe('甲丙')
    expect(backward?.text).toBe('甲丙')
    expect(forward?.textIds).toEqual(backward?.textIds)
    expect(forward?.textIds).toEqual(['k1', 'b1'])
  })

  it('重复投递：同一批 op 重放三次，物化结果与 op 数都不变', () => {
    seq = 0
    const batch = [
      op('human:anna', { k: 'ins', layer: textLayer('T1') }, 1),
      op('human:anna', { k: 'tins', lid: 'T1', after: null, ids: ['x1', 'x2'], chars: ['A', 'B'] }, 2),
      op('human:bob', { k: 'tins', lid: 'T1', after: 'x2', ids: ['y1'], chars: ['C'] }, 3),
    ]
    const doc = new CrdtDoc()
    doc.applyBatch(batch)
    const once = JSON.stringify(doc.materialize().layers.get('T1'))
    const opCount = doc.allOps().length
    doc.applyBatch(batch)
    doc.applyBatch([...batch])
    expect(doc.allOps().length).toBe(opCount)
    expect(JSON.stringify(doc.materialize().layers.get('T1'))).toBe(once)
    expect(doc.materialize().layers.get('T1')?.text).toBe('ABC')
  })

  it('离线回放：断线期间本地 op + 远端 op，两种并入顺序结果一致', () => {
    seq = 0
    const base = [
      op('human:anna', { k: 'ins', layer: textLayer('T1') }, 1),
      op('human:anna', { k: 'tins', lid: 'T1', after: null, ids: ['b1', 'b2'], chars: ['甲', '乙'] }, 2),
    ]
    // 离线副本基于 base 本地编辑（seq 抢先，clock 也更高）
    const local = [
      op('human:anna', { k: 'tins', lid: 'T1', after: 'b2', ids: ['offline1'], chars: ['丙'] }, 9),
    ]
    // 同期远端（bob）也基于 base 改了同一段
    const remote = [
      op('human:bob', { k: 'tins', lid: 'T1', after: 'b1', ids: ['bob1'], chars: ['丁'] }, 3),
      op('human:bob', { k: 'tdel', lid: 'T1', ids: ['b2'], deleted: true }, 4),
    ]
    const offlineFirst = replica([...base, ...local, ...remote]).materialize().layers.get('T1')
    const onlineFirst = replica([...base, ...remote, ...local]).materialize().layers.get('T1')
    expect(offlineFirst?.text).toBe(onlineFirst?.text)
    expect(offlineFirst?.textIds).toEqual(onlineFirst?.textIds)
    // 本地离线写的"丙"和远端"丁"都在（乙被远端删掉）
    expect(offlineFirst?.text).toContain('丙')
    expect(offlineFirst?.text).toContain('丁')
    expect(offlineFirst?.text).not.toContain('乙')
  })

  it('随机 op 序列（50 seeds × 重复投递）：全部收敛且不丢可见字符', () => {
    seq = 0
    const seeds = 50
    let totalOps = 0
    for (let seed = 1; seed <= seeds; seed += 1) {
      // 线性同余随机源，保证可复现（不依赖 Math.random）
      let state = seed * 2654435761
      const rand = () => {
        state = (state * 1103515245 + 12345) % 2147483648
        return state / 2147483648
      }
      const ops: DesignOp[] = [op('human:anna', { k: 'ins', layer: textLayer('T1') }, 1)]
      const live: string[] = []
      const actors = ['human:anna', 'human:bob', 'agent:atlas', 'agent:vega']
      let clock = 1
      for (let step = 0; step < 24; step += 1) {
        clock += 1
        const actor = actors[Math.floor(rand() * actors.length)]
        if (live.length > 0 && rand() < 0.28) {
          const victim = live[Math.floor(rand() * live.length)]
          live.splice(live.indexOf(victim), 1)
          ops.push(op(actor, { k: 'tdel', lid: 'T1', ids: [victim], deleted: true }, clock))
        } else {
          const size = 1 + Math.floor(rand() * 3)
          const after = live.length === 0 || rand() < 0.25 ? null : live[Math.floor(rand() * live.length)]
          const ids = Array.from({ length: size }, (_, index) => `${actor}#${clock}:${index}`)
          const chars = Array.from({ length: size }, (_, index) => String.fromCharCode(0x4e00 + ((seed * 31 + step * 7 + index) % 500)))
          live.push(...ids)
          ops.push(op(actor, { k: 'tins', lid: 'T1', after, ids, chars }, clock))
        }
      }
      totalOps += ops.length
      const baseline = replica(ops).materialize().layers.get('T1')
      // 乱序 + 重复投递：把 op 打乱再整批投两遍
      const shuffled = [...ops]
      for (let i = shuffled.length - 1; i > 0; i -= 1) {
        const j = Math.floor(rand() * (i + 1))
        ;[shuffled[i], shuffled[j]] = [shuffled[j], shuffled[i]]
      }
      const delivered = replica([...shuffled, ...shuffled]).materialize().layers.get('T1')
      expect(delivered?.text).toBe(baseline?.text)
      expect(delivered?.textIds).toEqual(baseline?.textIds)
      expect(delivered?.text.length).toBeGreaterThan(0)
    }
    expect(totalOps).toBeGreaterThan(seeds * 10)
  })

  it('materializeText 空集合返回空串', () => {
    expect(materializeText(undefined)).toEqual({ text: '', ids: [] })
    expect(materializeText(new Map())).toEqual({ text: '', ids: [] })
  })
})

describe('crdt · 排序与比较', () => {
  it('op 全序稳定：同 clock 用 actor 与 id 兜底', () => {
    seq = 0
    const a = op('human:bob', { k: 'del', lid: 'L1' }, 3)
    const b = op('human:anna', { k: 'del', lid: 'L1' }, 3)
    expect(compareOps(a, b)).toBeGreaterThan(0)
    expect(compareStamp({ clock: 1, actor: 'z' }, { clock: 2, actor: 'a' })).toBeLessThan(0)
    expect(compareStamp({ clock: 2, actor: 'a' }, { clock: 2, actor: 'b' })).toBeLessThan(0)
  })

  it('物化只依赖 op 集合：200 次随机投递顺序结果一致', () => {
    seq = 0
    const ops: DesignOp[] = [
      op('human:anna', { k: 'ins', layer: textLayer('L1', { kind: 'rect' }) }, 1),
      op('agent:atlas', { k: 'ins', layer: textLayer('L2', { kind: 'rect' }) }, 2),
      op('human:bob', { k: 'set', lid: 'L1', path: 'x', value: 5 }, 3),
      op('agent:atlas', { k: 'set', lid: 'L1', path: 'x', value: 9 }, 4),
      op('human:bob', { k: 'set', lid: 'L2', path: 'fill', value: 'warn' }, 5),
      op('human:anna', { k: 'mv', lid: 'L2', parent: 'artboard:main', order: 'z' }, 6),
    ]
    const baseline = JSON.stringify(
      [...replica(ops).materialize().layers.entries()].map(([id, layer]) => [id, layer.x, layer.fill, layer.order]),
    )
    for (let seed = 0; seed < 200; seed += 1) {
      const shuffled = [...ops]
      let state = seed * 9301 + 49297
      for (let i = shuffled.length - 1; i > 0; i -= 1) {
        state = (state * 9301 + 49297) % 233280
        const j = Math.floor((state / 233280) * (i + 1))
        ;[shuffled[i], shuffled[j]] = [shuffled[j], shuffled[i]]
      }
      const result = JSON.stringify(
        [...replica(shuffled).materialize().layers.entries()].map(([id, layer]) => [id, layer.x, layer.fill, layer.order]),
      )
      expect(result).toBe(baseline)
    }
  })
})

describe('orderKey · 分数索引', () => {
  // 与 pyengine/tests/test_gateway/test_design.py 的同一组向量互相钉住
  it('顺序追加严格递增', () => {
    const keys: string[] = [keyAfter(null)]
    for (let i = 0; i < 20; i += 1) keys.push(keyAfter(keys[keys.length - 1]))
    expect(keys).toEqual([
      'i', 'j', 'k', 'l', 'm', 'n', 'o', 'p', 'q', 'r', 's',
      't', 'u', 'v', 'w', 'x', 'y', 'z', 'zi', 'zj', 'zk',
    ])
    expect([...keys].sort()).toEqual(keys)
  })

  it('两点之间插入严格位于中间', () => {
    expect(keyBetween('i', 'j')).toBe('ii')
    expect(keyBetween('ii', 'ij')).toBe('iii')
    expect(keyBetween(null, 'i')).toBe('9')
    expect(keyBetween('9', 'a')).toBe('9i')
    expect(keyBetween('i', null)).toBe('j')
    expect(keyBetween(null, null)).toBe('i')
  })

  it('非法区间直接报错，不静默返回垃圾', () => {
    expect(() => keyBetween('j', 'i')).toThrow(/区间非法/)
  })
})
