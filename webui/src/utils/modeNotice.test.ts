import { describe, expect, it } from 'vitest'
import { noticeText, type AppNotice } from './modeNotice'

/** 极简替身：只模拟 vue-i18n 的 `t` / `te` 语义（键存在才返回值）。 */
function translator(catalog: Record<string, string>) {
  return {
    tr: (key: string, params?: Record<string, unknown>) => {
      const template = catalog[key]
      if (template === undefined) return key
      return template.replace(/\{(\w+)\}/g, (_m, name: string) => String(params?.[name] ?? `{${name}}`))
    },
    has: (key: string) => key in catalog,
  }
}

const aliasCatalog = translator({
  'mode.aliasNotice.alias_deprecated':
    '别名 {input} 指向 {kind}：Bloom 下复杂扇出任务才会走蜂群，其余走双领队。需要保证蜂群请用 omni-transcend。',
})
const dispatchCatalog = translator({
  'chat.orchestration.notice.cost_gate': '成本闸未通过（{reason}）：角色 {roles} 个、估算成员 {members} 个。',
})

describe('noticeText', () => {
  it('命中翻译时走表并插值 params', () => {
    const n: AppNotice = {
      code: 'alias_deprecated',
      input: 'swarm',
      kind: 'bloom',
      message: '后端兜底',
      params: { input: 'swarm', kind: 'bloom' },
    }
    const text = noticeText(n, aliasCatalog.tr, aliasCatalog.has, 'mode.aliasNotice.')
    expect(text).toContain('别名 swarm 指向 bloom')
    expect(text).not.toContain('后端兜底')
  })

  it('未知识别码落后端 message，不为空', () => {
    const n: AppNotice = { code: 'future_notice', message: '后端原句' }
    const text = noticeText(n, aliasCatalog.tr, aliasCatalog.has, 'mode.aliasNotice.')
    expect(text).toBe('后端原句')
  })

  it('message 也空时回退 code 本身，绝不返回空串', () => {
    const n: AppNotice = { code: 'future_notice' }
    expect(noticeText(n, aliasCatalog.tr, aliasCatalog.has, 'mode.aliasNotice.')).toBe('future_notice')
  })

  it('null / 无 code → 空串（渲染层整行不渲染，不留空行）', () => {
    expect(noticeText(null, aliasCatalog.tr, aliasCatalog.has, 'mode.aliasNotice.')).toBe('')
    expect(noticeText({ code: '  ' }, aliasCatalog.tr, aliasCatalog.has, 'mode.aliasNotice.')).toBe('')
  })

  it('键还没加的码落 message 兜底，carrier 落地前不会白屏', () => {
    const n: AppNotice = { code: 'future_code', message: '成本闸未通过：退双领队并行。' }
    expect(noticeText(n, aliasCatalog.tr, aliasCatalog.has, 'mode.aliasNotice.')).toBe(
      '成本闸未通过：退双领队并行。',
    )
  })

  it('cost_gate：reason 映射成人话；estimate 为 null 时只显示成员数、不含金额', () => {
    const gateway = translator({
      'chat.orchestration.notice.cost_gate': '这次会开 {members} 个成员（角色 {roles} 个）。细节见运行记录。',
      'chat.orchestration.notice.reason.cost_gate.cost_above_cap':
        '预估成本超出上限，已降到双领队并行：这次会开 {members} 个成员（角色 {roles} 个）。',
      'chat.orchestration.notice.swarm_cost': '这次会开 {members} 个成员。',
    })
    const n: AppNotice = {
      code: 'cost_gate',
      params: { reason: 'cost_above_cap', roles: 2, members: 6, estimate: null },
    }
    const text = noticeText(n, gateway.tr, gateway.has, 'chat.orchestration.notice.')
    expect(text).toContain('预估成本超出上限')
    expect(text).toContain('6')
    expect(text).toContain('2')
    // 后端没有「按成员数估钱」的模型，estimate 恒为 null —— 文案里不许出现金额或货币符号。
    expect(text).not.toMatch(/[$€£¥]/)
  })

  it('未知 reason → 通用降级（成员数 + 细节见运行记录），不把 reason 原码给用户看', () => {
    const gateway = translator({
      'chat.orchestration.notice.cost_gate': '这次会开 {members} 个成员（角色 {roles} 个）。细节见运行记录。',
      'chat.orchestration.notice.reason.cost_gate.cost_above_cap': '预估成本超出上限：这次会开 {members} 个成员。',
    })
    const n: AppNotice = {
      code: 'cost_gate',
      params: { reason: 'future_reason', roles: 2, members: 6, estimate: null },
    }
    const text = noticeText(n, gateway.tr, gateway.has, 'chat.orchestration.notice.')
    expect(text).toContain('这次会开 6 个成员')
    expect(text).toContain('细节见运行记录')
    expect(text).not.toContain('future_reason')
  })

  it('estimate 将来变成数字时文案不变（格式由前端决定，后端只给数）', () => {
    const gateway = translator({
      'chat.orchestration.notice.cost_gate': '这次会开 {members} 个成员（角色 {roles} 个）。细节见运行记录。',
    })
    const params = { reason: 'roles_below_threshold', roles: 2, members: 6 }
    const nullText = noticeText(
      { code: 'cost_gate', params: { ...params, estimate: null } },
      gateway.tr,
      gateway.has,
      'chat.orchestration.notice.',
    )
    const numberText = noticeText(
      { code: 'cost_gate', params: { ...params, estimate: 0.42 } },
      gateway.tr,
      gateway.has,
      'chat.orchestration.notice.',
    )
    expect(numberText).toBe(nullText)
    expect(numberText).not.toMatch(/[$€£¥]/)
  })

  it('前缀是参数不是常量：同一份 notice 在两个 carrier 下各查各表', () => {
    const n: AppNotice = { code: 'cost_gate', params: { reason: 'cost_above_cap', roles: 2, members: 14 } }
    // 派发决策表的键存在 → 走表
    expect(noticeText(n, dispatchCatalog.tr, dispatchCatalog.has, 'chat.orchestration.notice.')).toContain(
      '成本闸未通过（cost_above_cap）',
    )
    // 放到别名前缀下查不到 → 回退 code（写死前缀这条会红：要么串表，要么空白）
    expect(noticeText(n, dispatchCatalog.tr, dispatchCatalog.has, 'mode.aliasNotice.')).toBe('cost_gate')
  })

  it('翻译返回空串时仍继续兜底，而不是相信空串', () => {
    const hollow = translator({ 'mode.aliasNotice.empty_one': '' })
    const n: AppNotice = { code: 'empty_one', message: '兜底句' }
    expect(noticeText(n, hollow.tr, hollow.has, 'mode.aliasNotice.')).toBe('兜底句')
  })
})
