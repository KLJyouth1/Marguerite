/**
 * useMcpAuthorization.oauth.test.ts — `authorized` 受守卫写入入口的测试（2026-11-30）。
 *
 * 背景：第 12 批测试断言“store 没有任何把状态写成 authorized 的入口”，
 * 那是当时正确的红线。本批新增唯一合法写入入口
 * `markAuthorizedAfterVerification()`（设计文档 §0 / §8），
 * 该断言随新行为更新为：入口存在，但无只读核查证据时拒绝写入；
 * 有证据时只允许 requested → awaiting-provider / sandbox-pending → authorized
 * 的合法路径，非法跃迁一律拒绝。
 *
 * 本文件不发起网络请求；localStorage 用 jsdom 自带的。
 */
import { describe, expect, it, beforeEach } from 'vitest'
import { useMcpAuthorization } from './useMcpAuthorization'
import { MCP_SERVICE_ENDPOINTS } from './useMcpOAuth'
import type { VerificationEvidence } from './useMcpOAuth'

const auth = useMcpAuthorization()

function target(id = 'didi', name = '滴滴出行', status: 'verified' | 'guide' | 'pending' = 'verified') {
  return { id, name, scopes: '估价（只读）、行程查询（只读）', status, docsUrl: 'https://mcp.didichuxing.com/' }
}

function evidence(overrides: Partial<VerificationEvidence> = {}): VerificationEvidence {
  return {
    method: 'read-only-probe',
    endpoint: MCP_SERVICE_ENDPOINTS.didi.sandbox,
    permissions: ['read.estimate'],
    at: new Date().toISOString(),
    ...overrides,
  }
}

beforeEach(() => {
  auth.__resetForTests()
})

describe('markSandboxOAuthStarted：只做状态流转，不发请求', () => {
  it('sandbox-pending → awaiting-provider，仍不可调用', () => {
    auth.requestAuthorization(target())
    auth.markSandboxPending('didi')
    const record = auth.markSandboxOAuthStarted('didi')
    expect(record?.status).toBe('awaiting-provider')
    expect(record?.sandbox).toBe(true)
    expect(auth.canCallService('didi')).toBe(false)
  })

  it('不是 sandbox-pending 时是空操作', () => {
    auth.requestAuthorization(target())
    expect(auth.markSandboxOAuthStarted('didi')).toBeNull()
    expect(auth.statusOf('didi')).toBe('requested')
    expect(auth.markSandboxOAuthStarted('never-requested')).toBeNull()
  })

  it('无沙箱指引的服务进不了沙箱授权', () => {
    auth.requestAuthorization(target('amap', '高德地图'))
    expect(auth.markSandboxPending('amap')).toBeNull()
    expect(auth.markSandboxOAuthStarted('amap')).toBeNull()
  })
})

describe('markAuthorizedAfterVerification：合法路径', () => {
  it('awaiting-provider + 沙箱只读核查通过 → authorized，可调用，权限已记', () => {
    auth.requestAuthorization(target())
    auth.markAwaitingProvider('didi')
    const record = auth.markAuthorizedAfterVerification('didi', evidence())
    expect(record?.status).toBe('authorized')
    expect(record?.grantedPermissions).toEqual(['read.estimate'])
    expect(record?.environment).toBe('sandbox')
    expect(auth.canCallService('didi')).toBe(true)
  })

  it('sandbox-pending + 生产只读核查通过 → authorized 且 environment 为 production', () => {
    auth.requestAuthorization(target())
    auth.markSandboxPending('didi')
    const record = auth.markAuthorizedAfterVerification(
      'didi',
      evidence({ endpoint: MCP_SERVICE_ENDPOINTS.didi.production }),
    )
    expect(record?.status).toBe('authorized')
    expect(record?.environment).toBe('production')
    expect(auth.canCallService('didi')).toBe(true)
  })

  it('麦当劳同样可走合法路径（核查端点为官方地址）', () => {
    auth.requestAuthorization(target('mcdonalds-cn', '麦当劳中国'))
    auth.markSandboxPending('mcdonalds-cn')
    const record = auth.markAuthorizedAfterVerification(
      'mcdonalds-cn',
      evidence({
        endpoint: MCP_SERVICE_ENDPOINTS['mcdonalds-cn'].production,
        permissions: ['read.estimate', 'read.orders'],
      }),
    )
    expect(record?.status).toBe('authorized')
    expect(record?.grantedPermissions).toEqual(['read.estimate', 'read.orders'])
  })
})

describe('markAuthorizedAfterVerification：非法跃迁一律拒绝', () => {
  it('requested（无核查前置状态）→ authorized 被拒绝', () => {
    auth.requestAuthorization(target())
    expect(auth.markAuthorizedAfterVerification('didi', evidence())).toBeNull()
    expect(auth.statusOf('didi')).toBe('requested')
    expect(auth.canCallService('didi')).toBe(false)
  })

  it('not-requested / denied / revoked / not-wired → authorized 全部被拒绝', () => {
    expect(auth.markAuthorizedAfterVerification('didi', evidence())).toBeNull()
    auth.requestAuthorization(target())
    auth.deny('didi')
    expect(auth.markAuthorizedAfterVerification('didi', evidence())).toBeNull()
    expect(auth.statusOf('didi')).toBe('denied')

    auth.__resetForTests()
    auth.requestAuthorization(target())
    auth.revoke('didi')
    expect(auth.markAuthorizedAfterVerification('didi', evidence())).toBeNull()
    expect(auth.statusOf('didi')).toBe('revoked')

    auth.__resetForTests()
    auth.requestAuthorization(target('doordash', 'DoorDash', 'pending'))
    expect(auth.markAuthorizedAfterVerification('doordash', evidence())).toBeNull()
    expect(auth.statusOf('doordash')).toBe('not-wired')
  })

  it('证据 method 不是 read-only-probe 时拒绝', () => {
    auth.requestAuthorization(target())
    auth.markAwaitingProvider('didi')
    const bad = evidence({ method: 'user-clicked' as VerificationEvidence['method'] })
    expect(auth.markAuthorizedAfterVerification('didi', bad)).toBeNull()
    expect(auth.statusOf('didi')).toBe('awaiting-provider')
  })

  it('核查端点不是该服务核实过的地址时拒绝', () => {
    auth.requestAuthorization(target())
    auth.markAwaitingProvider('didi')
    expect(
      auth.markAuthorizedAfterVerification(
        'didi',
        evidence({ endpoint: 'https://example.com/evil' }),
      ),
    ).toBeNull()
    expect(auth.statusOf('didi')).toBe('awaiting-provider')
    // 麦当劳的地址也不能用来给滴滴写 authorized。
    expect(
      auth.markAuthorizedAfterVerification(
        'didi',
        evidence({ endpoint: MCP_SERVICE_ENDPOINTS['mcdonalds-cn'].production }),
      ),
    ).toBeNull()
  })

  it('权限列表为空时拒绝', () => {
    auth.requestAuthorization(target())
    auth.markAwaitingProvider('didi')
    expect(
      auth.markAuthorizedAfterVerification('didi', evidence({ permissions: [] })),
    ).toBeNull()
    expect(auth.statusOf('didi')).toBe('awaiting-provider')
  })

  it('拒绝写入时不追加历史、不改 updatedAt 之外的任何字段', () => {
    auth.requestAuthorization(target())
    auth.markAwaitingProvider('didi')
    const before = auth.recordOf('didi')
    const historyLength = before?.history.length
    expect(auth.markAuthorizedAfterVerification('didi', evidence({ permissions: [] }))).toBeNull()
    expect(auth.recordOf('didi')?.history.length).toBe(historyLength)
    expect(auth.recordOf('didi')?.grantedPermissions).toEqual([])
  })
})

describe('revokePermission：分权限可撤销', () => {
  function authorized() {
    auth.requestAuthorization(target())
    auth.markAwaitingProvider('didi')
    auth.markAuthorizedAfterVerification(
      'didi',
      evidence({ permissions: ['read.estimate', 'read.orders', 'write.order'] }),
    )
  }

  it('撤销某一项后该项消失，其余权限与 authorized 状态不受影响', () => {
    authorized()
    const record = auth.revokePermission('didi', 'write.order')
    expect(record?.grantedPermissions).toEqual(['read.estimate', 'read.orders'])
    expect(auth.statusOf('didi')).toBe('authorized')
    expect(auth.canCallService('didi')).toBe(true)
  })

  it('未授予的权限项撤销是空操作；非 authorized 状态撤销是空操作', () => {
    authorized()
    expect(auth.revokePermission('didi', 'write.cancel')).toBeNull()
    auth.__resetForTests()
    auth.requestAuthorization(target())
    expect(auth.revokePermission('didi', 'read.estimate')).toBeNull()
  })

  it('整服务 revoke 后仍可重新请求、重新核查、重新授权', () => {
    authorized()
    auth.revoke('didi')
    expect(auth.statusOf('didi')).toBe('revoked')
    expect(auth.canCallService('didi')).toBe(false)
    auth.requestAuthorization(target())
    auth.markAwaitingProvider('didi')
    expect(auth.markAuthorizedAfterVerification('didi', evidence())?.status).toBe('authorized')
  })
})

describe('入口存在但受守卫（取代第 12 批“无入口”断言）', () => {
  it('markAuthorizedAfterVerification 存在，但无核查证据时拒绝写入', () => {
    expect('markAuthorizedAfterVerification' in auth).toBe(true)
    expect('markSandboxOAuthStarted' in auth).toBe(true)
    // 旧断言的反面仍成立：不存在无条件写 authorized 的入口。
    expect('setAuthorized' in auth).toBe(false)
    expect('markAuthorized' in auth).toBe(false)
    expect('grantAuthorization' in auth).toBe(false)
  })
})
