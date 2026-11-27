import { describe, expect, it } from 'vitest'
import {
  BLOCKED_CODES,
  BLOCKED_DISPLAY_KEY,
  BLOCKED_PARAM_KEY,
  fillParams,
  resolveBlockedOn,
} from './orchestrationBlocked'

describe('orchestrationBlocked', () => {
  it('七码表顺序即契约：与后端 BlockedCode::ALL 同序', () => {
    expect(BLOCKED_CODES).toEqual([
      'dependency',
      'await_approval',
      'await_user_input',
      'resource',
      'tool_retry',
      'contract_unmet',
      'unknown',
    ])
  })

  it('七码逐一原样返回（不被误判成 unknown）', () => {
    for (const code of BLOCKED_CODES) {
      const r = resolveBlockedOn({ code, params: { x: 1 } })
      expect(r?.code).toBe(code)
      expect(r?.params).toEqual({ x: 1 })
    }
  })

  it('两个映射表的键集合与 BLOCKED_CODES 完全一致（漏一个码就红）', () => {
    expect(Object.keys(BLOCKED_DISPLAY_KEY).sort()).toEqual([...BLOCKED_CODES].sort())
    expect(Object.keys(BLOCKED_PARAM_KEY).sort()).toEqual([...BLOCKED_CODES].sort())
    // 展示键必须纯 ASCII：中文句子的键名等于把文案写进了代码。
    for (const key of Object.values(BLOCKED_DISPLAY_KEY)) expect(key).toMatch(/^[A-Za-z_]+$/)
  })

  it('未知码降级到 unknown，并保留原码与原 params（不许空白）', () => {
    const r = resolveBlockedOn({ code: 'future_code', params: { x: 1 } })
    expect(r?.code).toBe('unknown')
    expect(r?.rawCode).toBe('future_code')
    expect(r?.params).toEqual({ x: 1, rawCode: 'future_code' })
  })

  it('后端已给 params.rawCode 时不覆盖它', () => {
    const r = resolveBlockedOn({ code: 'weird', params: { rawCode: 'inner_code' } })
    expect(r?.code).toBe('unknown')
    expect(r?.rawCode).toBe('inner_code')
    expect(r?.params.rawCode).toBe('inner_code')
  })

  it('旧帧字符串 → unknown + 原串（不解析自然语言）', () => {
    const r = resolveBlockedOn('等待用户批准写文件')
    expect(r?.code).toBe('unknown')
    expect(r?.rawCode).toBe('等待用户批准写文件')
  })

  it('空对象 / 空 code → unknown 但 rawCode 为空（渲染 —，不编造原因）', () => {
    for (const raw of [{}, { code: '' }, { code: '   ' }]) {
      const r = resolveBlockedOn(raw)
      expect(r?.code).toBe('unknown')
      expect(r?.rawCode).toBe('')
    }
  })

  it('null / 键不存在 → null（不渲染阻塞行，行高 48）', () => {
    expect(resolveBlockedOn(null)).toBeNull()
    expect(resolveBlockedOn(undefined)).toBeNull()
  })

  it('params 非对象时按空处理，不抛异常', () => {
    const r = resolveBlockedOn({ code: 'dependency', params: 'oops' })
    expect(r?.params).toEqual({})
  })

  it('fillParams 缺键补 —（否则 {memberId} 会原样吐到界面上）', () => {
    expect(fillParams('dependency', {})).toEqual({ memberId: '—' })
    expect(fillParams('await_approval', { action: ' write_file ' })).toEqual({ action: 'write_file' })
    expect(fillParams('resource', { reason: 42 })).toEqual({ reason: '42' })
    // 无插值参数的码返回空对象，而不是塞一个无关键。
    expect(fillParams('tool_retry', { foo: 'bar' })).toEqual({})
  })
})
