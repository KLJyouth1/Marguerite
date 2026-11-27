import { describe, expect, it } from 'vitest'

import { isLocalGateway, resolveRemoteEndpoints } from './remoteGateway'

describe('resolveRemoteEndpoints', () => {
  it('derives health and ws endpoints from an https origin', () => {
    expect(resolveRemoteEndpoints('https://team.example.com')).toEqual({
      baseUrl: 'https://team.example.com',
      healthUrl: 'https://team.example.com/api/health',
      wsUrl: 'wss://team.example.com/ws',
    })
  })

  it('keeps a reverse-proxy path prefix', () => {
    expect(resolveRemoteEndpoints('https://example.com/gw/')).toEqual({
      baseUrl: 'https://example.com/gw',
      healthUrl: 'https://example.com/gw/api/health',
      wsUrl: 'wss://example.com/gw/ws',
    })
  })

  it('accepts a pasted websocket endpoint without doubling /ws', () => {
    expect(resolveRemoteEndpoints('wss://team.example.com/gw/ws')).toEqual({
      baseUrl: 'https://team.example.com/gw',
      healthUrl: 'https://team.example.com/gw/api/health',
      wsUrl: 'wss://team.example.com/gw/ws',
    })
  })

  it('accepts a websocket root', () => {
    expect(resolveRemoteEndpoints('ws://10.0.0.8:18790/ws')).toEqual({
      baseUrl: 'http://10.0.0.8:18790',
      healthUrl: 'http://10.0.0.8:18790/api/health',
      wsUrl: 'ws://10.0.0.8:18790/ws',
    })
  })

  it('rejects empty or unsupported schemes', () => {
    expect(resolveRemoteEndpoints('')).toBeNull()
    expect(resolveRemoteEndpoints('team.example.com')).toBeNull()
    expect(resolveRemoteEndpoints('ftp://team.example.com')).toBeNull()
  })

  it('detects the local gateway', () => {
    expect(isLocalGateway('ws://127.0.0.1:18790/ws', '127.0.0.1:18790')).toBe(true)
    expect(isLocalGateway('ws://127.0.0.1:18790/ws', 'localhost:18790')).toBe(true)
    expect(isLocalGateway('ws://localhost:18790/ws', 'localhost:18790')).toBe(true)
    expect(isLocalGateway('wss://team.example.com/ws', '127.0.0.1:18790')).toBe(false)
  })
})
