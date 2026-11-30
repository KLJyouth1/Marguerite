/**
 * useDeviceAudit.test.ts — 审计台账只记真实操作。
 *
 * 覆盖任务书要求：审计台账只记真实操作；`done` 必须有证据，
 * 无证据的 `done` 降级为未执行；回放只看不重做。
 *
 * Run: `npm run test:unit -- useDeviceAudit`（独立 harness，见 review/harness）。
 */
import { describe, expect, it } from 'vitest'
import {
  DEVICE_AUDIT_LIMIT,
  appendEntry,
  auditResultLabel,
  downgradeDishonestEntry,
  entryFromResult,
  entryFromUserEvent,
  evidenceGaps,
  filterEntries,
  isHonestEntry,
  replayEntry,
  summarizeLedger,
  useDeviceAudit,
} from './useDeviceAudit'
import type { DeviceAuditEntry } from './useDeviceAudit'
import type { DeviceAction } from './useDeviceControl'

const CLICK: DeviceAction = { kind: 'mouse-click', target: '微信开发者工具', label: '点击运行按钮', x: 100, y: 200 }
const DELETE_FILE: DeviceAction = { kind: 'file-delete', target: 'C:/proj/old.txt', label: '删除旧文件' }
const LIST: DeviceAction = { kind: 'window-list', target: '全部窗口', label: '列出窗口' }

function honestDone(overrides: Partial<DeviceAuditEntry> = {}): DeviceAuditEntry {
  return {
    id: 'audit-1',
    at: new Date().toISOString(),
    action: CLICK,
    tier: 'L1',
    result: 'done',
    source: 'agent',
    approvalId: null,
    screenshotBefore: '/data/shot-before.png',
    screenshotAfter: '/data/shot-after.png',
    detail: '已点击：100,200',
    ...overrides,
  }
}

describe('isHonestEntry / downgradeDishonestEntry — done 的硬证据是后端返回 + 审批', () => {
  it('L1 的 done 有截图即诚实', () => {
    expect(isHonestEntry(honestDone())).toBe(true)
    expect(downgradeDishonestEntry(honestDone()).result).toBe('done')
  })

  it('L1 的 done 无截图仍诚实，但标出“无截图存证”的证据缺口', () => {
    const entry = honestDone({ screenshotBefore: null, screenshotAfter: null })
    expect(isHonestEntry(entry)).toBe(true)
    expect(downgradeDishonestEntry(entry).result).toBe('done')
    expect(evidenceGaps(entry)).toEqual(['无截图存证'])
    expect(evidenceGaps(honestDone())).toEqual([])
  })

  it('L2 的 done 有截图但无审批记录 → 降级为未执行', () => {
    const entry = honestDone({
      action: DELETE_FILE,
      tier: 'L2',
      approvalId: null,
    })
    expect(isHonestEntry(entry)).toBe(false)
    expect(downgradeDishonestEntry(entry).result).toBe('not-executed')
  })

  it('L2 的 done 有截图又有审批记录即诚实', () => {
    const entry = honestDone({
      action: DELETE_FILE,
      tier: 'L2',
      approvalId: 'apr-backend-1',
    })
    expect(isHonestEntry(entry)).toBe(true)
  })

  it('L0 的 done 不需要截图（观察类动作无截图也诚实）', () => {
    const entry = honestDone({
      action: LIST,
      tier: 'L0',
      screenshotBefore: null,
      screenshotAfter: null,
    })
    expect(isHonestEntry(entry)).toBe(true)
  })

  it('denied 必须写清原因，否则不诚实', () => {
    const entry = honestDone({ result: 'denied', detail: '' })
    expect(isHonestEntry(entry)).toBe(false)
    const withReason = honestDone({ result: 'denied', detail: '用户拒绝：删文件风险高' })
    expect(isHonestEntry(withReason)).toBe(true)
  })

  it('failed / stopped / not-executed 不要求证据', () => {
    expect(isHonestEntry(honestDone({ result: 'failed' }))).toBe(true)
    expect(isHonestEntry(honestDone({ result: 'stopped' }))).toBe(true)
    expect(isHonestEntry(honestDone({ result: 'not-executed' }))).toBe(true)
  })
})

describe('entryFromResult — 只记真实发生的操作', () => {
  it('门禁拒绝（未执行）记 not-executed，不写成 done', () => {
    const entry = entryFromResult(DELETE_FILE, false, false, '需要审批记录，尚未批准')
    expect(entry.result).toBe('not-executed')
    expect(entry.source).toBe('agent')
  })

  it('后端返回失败记 failed', () => {
    const entry = entryFromResult(CLICK, true, false, '目标窗口不在前台', {
      screenshotBefore: '/data/before.png',
    })
    expect(entry.result).toBe('failed')
  })

  it('后端成功记 done；无截图的成功保留 done，但标出证据缺口', () => {
    const withShot = entryFromResult(CLICK, true, true, '已点击', {
      screenshotBefore: '/data/before.png',
      screenshotAfter: '/data/after.png',
    })
    expect(withShot.result).toBe('done')
    const withoutShot = entryFromResult(CLICK, true, true, '已点击')
    expect(withoutShot.result).toBe('done')
    expect(evidenceGaps(withoutShot)).toEqual(['无截图存证'])
  })

  it('L2 成功必须带审批 id，否则降级', () => {
    const entry = entryFromResult(DELETE_FILE, true, true, '已移入回收站', {
      screenshotAfter: '/data/after.png',
    })
    expect(entry.result).toBe('not-executed')
    const approved = entryFromResult(DELETE_FILE, true, true, '已移入回收站', {
      screenshotAfter: '/data/after.png',
      approvalId: 'apr-backend-1',
    })
    expect(approved.result).toBe('done')
    expect(approved.approvalId).toBe('apr-backend-1')
  })
})

describe('entryFromUserEvent — 用户真实动作', () => {
  it('接管/停止记为用户来源的 done', () => {
    const entry = entryFromUserEvent('接管控制', '用户在控制条点了接管控制')
    expect(entry.source).toBe('user')
    expect(entry.result).toBe('done')
    expect(entry.tier).toBe('L0')
  })
})

describe('appendEntry / filterEntries / summarizeLedger', () => {
  it('追加式记入，超上限丢最旧的', () => {
    let list: DeviceAuditEntry[] = []
    for (let i = 0; i < DEVICE_AUDIT_LIMIT + 5; i += 1) {
      list = appendEntry(list, honestDone({ id: `audit-${i}` }))
    }
    expect(list.length).toBe(DEVICE_AUDIT_LIMIT)
    expect(list[0].id).toBe('audit-5')
    expect(list[list.length - 1].id).toBe(`audit-${DEVICE_AUDIT_LIMIT + 4}`)
  })

  it('按分级与结果筛选', () => {
    const entries = [
      honestDone({ id: 'a', tier: 'L1' }),
      honestDone({ id: 'b', tier: 'L2', action: DELETE_FILE, approvalId: 'apr-1' }),
      honestDone({ id: 'c', tier: 'L1', result: 'failed' }),
    ]
    expect(filterEntries(entries, { tier: 'L2' }).map((e) => e.id)).toEqual(['b'])
    expect(filterEntries(entries, { result: 'failed' }).map((e) => e.id)).toEqual(['c'])
    expect(filterEntries(entries, { tier: 'L1', result: 'done' }).map((e) => e.id)).toEqual(['a'])
    expect(filterEntries(entries, {}).length).toBe(3)
  })

  it('汇总只数已记入的条目', () => {
    const entries = [
      honestDone({ id: 'a' }),
      honestDone({ id: 'b', result: 'failed' }),
      honestDone({ id: 'c', result: 'denied', detail: '用户拒绝' }),
      honestDone({ id: 'd', result: 'not-executed' }),
    ]
    expect(summarizeLedger(entries)).toEqual({
      total: 4,
      done: 1,
      failed: 1,
      denied: 1,
      stopped: 0,
      notExecuted: 1,
    })
  })

  it('auditResultLabel 五种结果文案齐全', () => {
    expect(auditResultLabel('done')).toBe('已完成')
    expect(auditResultLabel('failed')).toBe('失败')
    expect(auditResultLabel('denied')).toBe('已拒绝')
    expect(auditResultLabel('stopped')).toBe('已停止')
    expect(auditResultLabel('not-executed')).toBe('未执行')
  })
})

describe('replayEntry — 回放只看不重做', () => {
  it('回放带当时截图，不含任何执行字段', () => {
    const data = replayEntry(honestDone())
    expect(data.title).toBe('点击运行按钮')
    expect(data.screenshots).toEqual(['/data/shot-before.png', '/data/shot-after.png'])
    expect(data.result).toBe('done')
    expect('execute' in data).toBe(false)
  })

  it('无截图时 screenshots 为空数组，不编造占位图', () => {
    const data = replayEntry(honestDone({ screenshotBefore: null, screenshotAfter: null, tier: 'L0', action: LIST }))
    expect(data.screenshots).toEqual([])
  })
})

describe('useDeviceAudit — 响应式台账', () => {
  it('recordFromResult / recordUserEvent / clear 全流程', () => {
    const audit = useDeviceAudit()
    audit.recordFromResult(CLICK, true, true, '已点击', {
      screenshotAfter: '/data/after.png',
    })
    audit.recordUserEvent('停止任务', '用户在控制条点了停止', 'stopped')
    expect(audit.entries.value.length).toBe(2)
    expect(audit.summary.value.done).toBe(1)
    expect(audit.summary.value.stopped).toBe(1)
    audit.clear()
    expect(audit.entries.value.length).toBe(0)
    expect(audit.summary.value.total).toBe(0)
  })
})
