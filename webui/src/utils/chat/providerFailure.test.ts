import { describe, expect, it } from 'vitest'
import {
  classifyProviderFailure,
  errorDetailFromPayload,
  extractHttpStatus,
  extractProviderCode,
} from './providerFailure'

describe('providerFailure classification', () => {
  it('maps the six stable provider codes to actionable categories', () => {
    expect(classifyProviderFailure('AUTH_FAILED', '')).toBe('auth_invalid')
    expect(classifyProviderFailure('API_KEY_MISSING', '')).toBe('auth_invalid')
    expect(classifyProviderFailure('RATE_LIMITED', '')).toBe('rate_limited')
    expect(classifyProviderFailure('TIMEOUT', '')).toBe('timeout')
    expect(classifyProviderFailure('NETWORK', '')).toBe('provider_unreachable')
    expect(classifyProviderFailure('SERVER', '')).toBe('provider_unreachable')
    expect(classifyProviderFailure('OTHER', 'The model provider request failed.')).toBe('provider_unreachable')
    expect(classifyProviderFailure('OTHER', '')).toBe('unknown')
  })

  it('falls back to safe-message wording when the gateway omits a code', () => {
    expect(classifyProviderFailure(null, 'The model provider rejected the API key.')).toBe('auth_invalid')
    expect(classifyProviderFailure(null, 'The model provider rate-limited the request.')).toBe('rate_limited')
    expect(classifyProviderFailure(null, 'The model provider did not respond in time.')).toBe('timeout')
    expect(classifyProviderFailure(null, 'Could not reach the model provider.')).toBe('provider_unreachable')
    expect(classifyProviderFailure(null, 'Content policy rejected the request.')).toBe('refused')
    expect(classifyProviderFailure(null, 'something odd happened')).toBe('unknown')
  })

  it('extracts the internal code from the raw backend string', () => {
    expect(extractProviderCode('Chat completion failed: OTHER: The model provider request failed.'))
      .toBe('OTHER')
    expect(extractProviderCode('AUTH_FAILED: The model provider rejected the API key.')).toBe('AUTH_FAILED')
    expect(extractProviderCode('plain failure')).toBeNull()
  })

  it('extracts an HTTP status only when it is really present', () => {
    expect(extractHttpStatus('API error (503): upstream unavailable')).toBe('503')
    expect(extractHttpStatus('statusCode=429')).toBe('429')
    expect(extractHttpStatus('no status here')).toBeNull()
  })
})

describe('errorDetailFromPayload', () => {
  it('copies only fields the gateway really sent', () => {
    const detail = errorDetailFromPayload(
      { request_id: 'req-1', model: 'deepseek-v4-flash', status_code: 502 },
      'Chat completion failed: SERVER: upstream error (HTTP 502)',
      'saved',
    )
    expect(detail).toMatchObject({
      requestId: 'req-1',
      model: 'deepseek-v4-flash',
      status: '502',
      delivery: 'saved',
    })
    expect(detail.rawMessage).toContain('Chat completion failed')
  })

  it('carries the failing provider and the gateway retry verdict', () => {
    const detail = errorDetailFromPayload(
      { provider: 'DeepSeek', model: 'deepseek-v4.1-flash', http_status: 402, retryable: false },
      'The model provider rate-limited the request.',
      'saved',
    )
    expect(detail.provider).toBe('DeepSeek')
    expect(detail.status).toBe('402')
    expect(detail.retryable).toBe(false)
  })

  it('leaves retryability absent when the gateway did not decide', () => {
    const detail = errorDetailFromPayload({ model: 'm' }, 'boom', 'unknown')
    expect(detail.retryable).toBeUndefined()
  })

  it('leaves unknown fields absent and still records delivery + raw message', () => {
    const detail = errorDetailFromPayload(null, 'Chat completion failed: OTHER: The model provider request failed.', 'not_sent')
    expect(detail.requestId).toBeUndefined()
    expect(detail.model).toBeUndefined()
    expect(detail.status).toBeUndefined()
    expect(detail.delivery).toBe('not_sent')
    expect(detail.rawMessage).toContain('OTHER')
  })
})
