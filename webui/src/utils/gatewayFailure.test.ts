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
})
