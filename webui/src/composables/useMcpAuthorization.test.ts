// @vitest-environment happy-dom
/**
 * useMcpAuthorization.test.ts — MCP 授权诚实状态机的测试。
 *
 * 锁定的红线（见 docs/design/mcp-authorization-flow-2026-11-29.md §0 / §4）：
 * - 默认未授权；请求只记录请求本身，不向任何服务发请求；
 * - 没有真实核查调用，就永远到不了 authorized（没有任何代码路径写入它）；
 * - 沙箱 ≠ 真实授权：滴滴 / 麦当劳的沙箱终点是 sandbox-pending；
 * - 撤销后本地立即停用；损坏的本地记录丢弃重建，不抛错、不伪造状态。
 *
 * 本文件不挂载任何组件、不发起网络请求；localStorage 用 jsdom 自带的。
 * 每个用例前清掉单例与本地记录，避免互相污染。
 */
import { describe, expect, it, beforeEach } from 'vitest'
import {
  MCP_AUTHORIZATION_STORAGE_KEY,
  MCP_SANDBOX_GUIDES,
  useMcpAuthorization,
} from './useMcpAuthorization'

const auth = useMcpAuthorization()

function target(id = 'didi', name = '滴滴出行', status: 'verified' | 'guide' | 'pending' = 'verified') {
  return { id, name, scopes: '估价（只读）、行程查询（只读）', status, docsUrl: 'https://mcp.didichuxing.com/' }
}

beforeEach(() => {
  auth.__resetForTests()
})

describe('默认状态', () => {
  it('未请求过的服务是 not-requested，且不可调用', () => {
    expect(auth.statusOf('didi')).toBe('not-requested')
    expect(auth.recordOf('didi')).toBeNull()
    expect(auth.canCallService('didi')).toBe(false)
    expect(auth.records.value).toHaveLength(0)
  })
})

describe('requestAuthorization：只记录请求', () => {
  it('请求后是 requested，带时间、范围与历史，不可调用', () => {
    const record = auth.requestAuthorization(target())
    expect(record.status).toBe('requested')
    expect(record.scopes).toBe('估价（只读）、行程查询（只读）')
    expect(record.sandbox).toBe(false)
    expect(record.updatedAt).toBeTruthy()
    expect(record.history).toHaveLength(1)
    expect(record.history[0].status).toBe('requested')
    expect(auth.statusOf('didi')).toBe('requested')
    expect(auth.canCallService('didi')).toBe(false)
    expect(auth.records.value).toHaveLength(1)
  })

  it('重复请求不产生第二条历史', () => {
    auth.requestAuthorization(target())
    const again = auth.requestAuthorization(target())
    expect(again.history).toHaveLength(1)
    expect(auth.records.value).toHaveLength(1)
  })

  it('目录待核实项记 not-wired，诚实说明无可用入口', () => {
    const record = auth.requestAuthorization(target('doordash', 'DoorDash', 'pending'))
    expect(record.status).toBe('not-wired')
    expect(record.history[0].note).toContain('无可用授权入口')
    expect(auth.canCallService('doordash')).toBe(false)
  })

  it('请求后状态持久化到 localStorage，刷新后可恢复', () => {
    auth.requestAuthorization(target())
    const raw = localStorage.getItem(MCP_AUTHORIZATION_STORAGE_KEY)
    expect(raw).toBeTruthy()
    const parsed = JSON.parse(raw as string)
    expect(parsed.version).toBe(1)
    expect(parsed.records.didi.status).toBe('requested')
    expect(parsed.records.didi.scopes).toBe('估价（只读）、行程查询（只读）')
    // 模拟刷新：内存清掉后从 localStorage 重读。
    auth.__reloadForTests()
    expect(auth.statusOf('didi')).toBe('requested')
  })

  it('本地记录损坏时丢弃重建，不抛错、不伪造状态', () => {
    localStorage.setItem(MCP_AUTHORIZATION_STORAGE_KEY, '{not json')
    auth.__reloadForTests()
    expect(auth.statusOf('didi')).toBe('not-requested')
    expect(auth.records.value).toHaveLength(0)
    // 损坏后仍可正常请求。
    expect(auth.requestAuthorization(target()).status).toBe('requested')
  })
})

describe('awaiting-provider：打开 ≠ 完成', () => {
  it('requested → awaiting-provider，仍不可调用', () => {
    auth.requestAuthorization(target())
    const record = auth.markAwaitingProvider('didi')
    expect(record?.status).toBe('awaiting-provider')
    expect(record?.history).toHaveLength(2)
    expect(auth.canCallService('didi')).toBe(false)
  })

  it('未请求过时 markAwaitingProvider 是空操作', () => {
    expect(auth.markAwaitingProvider('didi')).toBeNull()
    expect(auth.statusOf('didi')).toBe('not-requested')
  })
})

describe('sandbox-pending：沙箱 ≠ 真实授权', () => {
  it('滴滴可进沙箱，终点是 sandbox-pending 且标 sandbox', () => {
    auth.requestAuthorization(target())
    const record = auth.markSandboxPending('didi')
    expect(record?.status).toBe('sandbox-pending')
    expect(record?.sandbox).toBe(true)
    expect(auth.canCallService('didi')).toBe(false)
    expect(MCP_SANDBOX_GUIDES.didi.docsUrl).toBe('https://mcp.didichuxing.com/')
    expect(MCP_SANDBOX_GUIDES.didi.warning).toContain('未接真实 OAuth')
  })

  it('麦当劳可进沙箱，指引含 Token 申请与凭据警告', () => {
    auth.requestAuthorization(target('mcdonalds-cn', '麦当劳中国'))
    const record = auth.markSandboxPending('mcdonalds-cn')
    expect(record?.status).toBe('sandbox-pending')
    expect(MCP_SANDBOX_GUIDES['mcdonalds-cn'].warning).toContain('未接真实 OAuth')
    expect(MCP_SANDBOX_GUIDES['mcdonalds-cn'].steps.join('')).toContain('Token')
  })

  it('没有沙箱指引的服务进不了 sandbox-pending', () => {
    auth.requestAuthorization(target('amap', '高德地图'))
    expect(auth.markSandboxPending('amap')).toBeNull()
    expect(auth.statusOf('amap')).toBe('requested')
  })
})

describe('deny / revoke', () => {
  it('requested → denied，历史保留，不可调用', () => {
    auth.requestAuthorization(target())
    const record = auth.deny('didi')
    expect(record?.status).toBe('denied')
    expect(record?.history).toHaveLength(2)
    expect(auth.canCallService('didi')).toBe(false)
  })

  it('sandbox-pending → revoked，本地立即停用', () => {
    auth.requestAuthorization(target())
    auth.markSandboxPending('didi')
    const record = auth.revoke('didi')
    expect(record?.status).toBe('revoked')
    expect(auth.canCallService('didi')).toBe(false)
    // 已撤销后再次撤销是空操作，不追加历史。
    expect(auth.revoke('didi')).toBeNull()
    expect(record?.history).toHaveLength(3)
  })

  it('终态上 deny / revoke 都是空操作', () => {
    auth.requestAuthorization(target())
    auth.deny('didi')
    expect(auth.deny('didi')).toBeNull()
    expect(auth.revoke('didi')).toBeNull()
    expect(auth.statusOf('didi')).toBe('denied')
  })

  it('revoke 后可重新请求（重新走官方授权）', () => {
    auth.requestAuthorization(target())
    auth.revoke('didi')
    const record = auth.requestAuthorization(target())
    expect(record.status).toBe('requested')
    expect(record.history).toHaveLength(1)
  })
})

describe('绝不伪造已授权', () => {
  it('走完所有可达流转，canCallService 始终为 false', () => {
    const flows: Array<Array<'request' | 'await' | 'sandbox' | 'deny' | 'revoke'>> = [
      ['request'],
      ['request', 'await'],
      ['request', 'sandbox'],
      ['request', 'await', 'deny'],
      ['request', 'sandbox', 'revoke'],
      ['request', 'deny'],
      ['request', 'revoke'],
    ]
    for (const flow of flows) {
      auth.__resetForTests()
      for (const step of flow) {
        if (step === 'request') auth.requestAuthorization(target())
        if (step === 'await') auth.markAwaitingProvider('didi')
        if (step === 'sandbox') auth.markSandboxPending('didi')
        if (step === 'deny') auth.deny('didi')
        if (step === 'revoke') auth.revoke('didi')
      }
      expect(auth.canCallService('didi')).toBe(false)
      expect(auth.statusOf('didi')).not.toBe('authorized')
    }
  })

  it('store 没有任何把状态写成 authorized 的入口', () => {
    expect('setAuthorized' in auth).toBe(false)
    expect('markAuthorized' in auth).toBe(false)
    expect('grantAuthorization' in auth).toBe(false)
  })
})
