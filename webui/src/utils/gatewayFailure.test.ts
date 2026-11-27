import { describe, expect, it } from 'vitest'
import { classifyGatewayFailure } from './gatewayFailure'

describe('classifyGatewayFailure', () => {
  it('classifies an offline browser as network unreachable', () => {
    const failure = classifyGatewayFailure({
      state: 'disconnected',
      health: 'unreachable',
      online: false,
    })
    expect(failure.kind).toBe('network_unreachable')
    expect(failure.titleKey).toBe('gatewayFailure.networkUnreachableTitle')
    expect(failure.actionKeys).toEqual(['gatewayFailure.retry', 'gatewayFailure.openConnectionSettings'])
  })

  it('classifies a dead local gateway as not running', () => {
    const failure = classifyGatewayFailure({
      state: 'disconnected',
      health: 'unreachable',
      errorText: 'WebSocket connection to ws://localhost:18790/ws failed',
      online: true,
    })
    expect(failure.kind).toBe('gateway_not_running')
    expect(failure.actionKeys).toContain('gatewayFailure.restartGateway')
    expect(failure.actionKeys).toContain('gatewayFailure.viewLogs')
  })

  it('classifies a slow WebSocket handshake as timeout, not a dead gateway', () => {
    const failure = classifyGatewayFailure({
      state: 'connecting',
      health: 'ok',
      gatewayVersion: '0.2.20',
      expectedVersion: '0.2.20',
      elapsedMs: 20_000,
    })
    expect(failure.kind).toBe('handshake_timeout')
    expect(failure.bodyKey).toBe('gatewayFailure.handshakeTimeoutBody')
    expect(failure.actionKeys).toEqual(['gatewayFailure.reconnect', 'gatewayFailure.viewLogs'])
  })

  it('classifies a reachable gateway with a different version as a version mismatch', () => {
    const failure = classifyGatewayFailure({
      state: 'connecting',
      health: 'ok',
      gatewayVersion: '0.2.13',
      expectedVersion: '0.2.20',
      elapsedMs: 1_000,
    })
    expect(failure.kind).toBe('version_mismatch')
    expect(failure.titleKey).toBe('gatewayFailure.versionMismatchTitle')
    expect(failure.actionKeys).toEqual(['gatewayFailure.reload', 'gatewayFailure.viewLogs'])
  })

  it('treats a dropped connection after a successful connect as a handshake timeout', () => {
    const failure = classifyGatewayFailure({
      state: 'disconnected',
      health: 'ok',
      gatewayVersion: '0.2.20',
      expectedVersion: '0.2.20',
      hasEverConnected: true,
    })
    expect(failure.kind).toBe('handshake_timeout')
  })

  it('does not claim a version mismatch when either version is unknown', () => {
    const failure = classifyGatewayFailure({
      state: 'connecting',
      health: 'ok',
      gatewayVersion: null,
      expectedVersion: '0.2.20',
      elapsedMs: 16_000,
    })
    expect(failure.kind).toBe('handshake_timeout')
  })

  // 真机回归（2026-11-13）：控制台打开后显示「网关未运行」，但 /api/health 实测 200。
  // 真实原因是这一页没有带网关 token，REST 全 401。用户按提示点「重启网关」永远修不好，
  // 因为网关本来就在跑。这条测试把那类误判钉住。
  it('separates an unauthorized gateway from a dead one', () => {
    const failure = classifyGatewayFailure({
      state: 'disconnected',
      health: 'unauthorized',
      errorText: 'Approvals snapshot failed: HTTP 401',
      online: true,
    })
    expect(failure.kind).toBe('unauthorized')
    expect(failure.titleKey).toBe('gatewayFailure.unauthorizedTitle')
    // 关键：不能给出「重启网关」这个无效动作。
    expect(failure.actionKeys).not.toContain('gatewayFailure.restartGateway')
  })

  it('treats a 401 error text as unauthorized even when the health probe is unreachable', () => {
    const failure = classifyGatewayFailure({
      state: 'disconnected',
      health: 'unreachable',
      errorText: 'sessions.list error: 401 Unauthorized',
      online: true,
    })
    expect(failure.kind).toBe('unauthorized')
  })

  it('never blames a dead gateway when the health probe succeeded', () => {
    // 兜底分支回归：health=ok 说明进程活着，此时任何「连不上」都不该说成「没运行」。
    const failure = classifyGatewayFailure({
      state: 'disconnected',
      health: 'ok',
      gatewayVersion: '0.2.24',
      expectedVersion: '0.2.24',
      errorText: 'waitForConnection timed out after 10000ms',
      online: true,
      hasEverConnected: false,
    })
    expect(failure.kind).not.toBe('gateway_not_running')
    expect(failure.actionKeys).not.toContain('gatewayFailure.restartGateway')
  })
})
