import { describe, expect, it } from 'vitest'
import { classifyIsolationRuntime } from './capabilityRuntimeState'

describe('isolation runtime capability state', () => {
  it('keeps not_installed distinct from needs_target and failed', () => {
    expect(classifyIsolationRuntime({
      capability: { isolationState: 'not_installed' },
      setup: { state: 'not_setup', reasonCode: 'not_installed' },
    }).state).toBe('not_installed')

    expect(classifyIsolationRuntime({
      setup: { state: 'failed', reasonCode: 'sidecar_offline' },
    }).state).toBe('needs_target')

    expect(classifyIsolationRuntime({
      setup: { state: 'failed', reasonCode: 'broken' },
    }).state).toBe('failed')

    expect(classifyIsolationRuntime({ checkFailed: true }).state).toBe('failed')
  })

  it('does not turn policy available or a ready label into verified without probe evidence', () => {
    const legacyReady = classifyIsolationRuntime({
      capability: { available: true, code: 'ready', isolationState: 'ready' },
      setup: { state: 'ready', reasonCode: 'ready' },
    })
    expect(legacyReady.state).toBe('unverified')
    expect(legacyReady.verificationSource).toBe('')

    const verified = classifyIsolationRuntime({
      capability: { available: true, code: 'ready', isolationState: 'ready' },
      setup: {
        state: 'ready', reasonCode: 'ready', verifiedBy: 'pyengine-marker', probeVersion: 2,
      },
    })
    expect(verified).toMatchObject({
      state: 'verified', verificationSource: 'pyengine-marker', probeVersion: 2,
    })
  })

  it('does not infer a verification timestamp or success from unknown payloads', () => {
    expect(classifyIsolationRuntime({ setup: { state: 'ready' } })).toMatchObject({
      state: 'unverified', probeVersion: null,
    })
    expect(classifyIsolationRuntime({})).toMatchObject({
      state: 'unverified', reasonCode: '', verificationSource: '',
    })
  })
})
