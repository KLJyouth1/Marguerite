// @vitest-environment happy-dom
import { describe, it, expect, beforeEach } from 'vitest'
import i18n, { loadLocaleMessages } from '@/i18n'
import { desktopActionFailure, localizeRpcError, requireRpcSuccess, saveFailedMessage } from '@/lib/rpcErrors'
import { describeError } from '@/lib/describeError'

beforeEach(() => {
  i18n.global.locale.value = 'en'
})

function rpcErr(code: string | undefined, message = 'boom'): Error {
  const e = new Error(message) as Error & { code?: string }
  if (code) e.code = code
  return e
}

describe('localizeRpcError', () => {
  it('maps a known stable code to a localized lead plus the English detail', () => {
    const out = localizeRpcError(rpcErr('onboarding.provider.invalid', 'model is required'))
    expect(out).toContain("Couldn't save the provider")
    expect(out).toContain('model is required')
  })

  it('falls back to the raw message for an unknown or missing code', () => {
    expect(localizeRpcError(rpcErr(undefined, 'raw detail'))).toBe('raw detail')
    expect(localizeRpcError(rpcErr('some.unmapped.code', 'raw detail'))).toBe('raw detail')
  })

  it('localizes the lead in zh-Hans', async () => {
    await loadLocaleMessages('zh-Hans')
    i18n.global.locale.value = 'zh-Hans'
    expect(localizeRpcError(rpcErr('onboarding.channel.not_found', 'gone'))).toContain('该渠道已不存在')
  })
})

describe('describeError sidecar availability', () => {
  it.each(['SIDECAR_STARTING', 'SIDECAR_UNAVAILABLE'])('%s is retryable availability, not an unsupported version', code => {
    const out = describeError(rpcErr(code, 'engine reconnecting'))
    expect(out.title).toMatch(/Python engine/i)
    expect(out.title).not.toMatch(/doesn.t support|does not support|unsupported|不支持/i)
    expect(`${out.title} ${out.hint}`).toMatch(/starting|not ready|interrupted|reconnect|retry|启动|未就绪|中断|重试/i)
    expect(out.detail).toContain('engine reconnecting')
  })

  it('keeps METHOD_NOT_FOUND as the unsupported-version control', () => {
    const out = describeError(rpcErr('METHOD_NOT_FOUND', 'missing'))
    expect(out.title).toMatch(/doesn.t support|does not support|不支持/i)
    expect(out.hint).toMatch(/upgrade|升级/i)
  })
})

describe('saveFailedMessage', () => {
  it('prefixes the localized save-failed label', () => {
    expect(saveFailedMessage(rpcErr(undefined, 'oops'))).toBe('Save failed: oops')
  })

  it('uses the localized prefix in zh-Hans', async () => {
    await loadLocaleMessages('zh-Hans')
    i18n.global.locale.value = 'zh-Hans'
    expect(saveFailedMessage(rpcErr(undefined, 'oops'))).toBe('保存失败: oops')
  })
})

describe('requireRpcSuccess', () => {
  it('throws the backend error for ok:false', () => {
    expect(() => requireRpcSuccess({ ok: false, error: 'read-only store' }, 'rename failed'))
      .toThrow('read-only store')
  })

  it('throws a backend error code even when ok is omitted', () => {
    expect(() => requireRpcSuccess({ code: 'local_model.save_failed' }, 'download failed'))
      .toThrow('local_model.save_failed')
  })

  it('accepts an explicit success response', () => {
    expect(() => requireRpcSuccess({ ok: true, code: 0 }, 'ignored')).not.toThrow()
  })
})

describe('desktopActionFailure', () => {
  it('returns the real receipt failure and nested detail', () => {
    expect(desktopActionFailure({
      action: 'click',
      receipt: { ok: false, detail: { error: 'target is disabled' } },
    })).toBe('click: target is disabled')
  })

  it('recognizes a top-level error code', () => {
    expect(desktopActionFailure({ action: 'focus', code: 'WINDOW_NOT_FOUND' }))
      .toBe('focus: WINDOW_NOT_FOUND')
  })

  it('does not turn a successful receipt into a failure', () => {
    expect(desktopActionFailure({ action: 'click', receipt: { ok: true } })).toBeNull()
  })
})
