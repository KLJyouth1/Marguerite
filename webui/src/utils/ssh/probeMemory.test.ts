// @vitest-environment happy-dom

import { beforeEach, describe, expect, it } from 'vitest'
import { readSshProbeMemory, writeSshProbeRecord } from './probeMemory'

const KEY = 'marguerite.ssh.lastProbe.v1'

beforeEach(() => {
  localStorage.clear()
})

describe('ssh probe memory', () => {
  it('returns an empty map when nothing was recorded', () => {
    expect(readSshProbeMemory()).toEqual({})
  })

  it('round-trips a probe result per host', () => {
    writeSshProbeRecord('build@10.0.0.2', true, 'OK')
    writeSshProbeRecord('ops@10.0.0.9', false, 'timeout')

    const memory = readSshProbeMemory()
    expect(Object.keys(memory).sort()).toEqual(['build@10.0.0.2', 'ops@10.0.0.9'])
    expect(memory['build@10.0.0.2'].ok).toBe(true)
    expect(memory['build@10.0.0.2'].message).toBe('OK')
    expect(memory['ops@10.0.0.9'].ok).toBe(false)
    expect(memory['build@10.0.0.2'].at).toBeGreaterThan(0)
  })

  it('ignores corrupt storage instead of throwing', () => {
    localStorage.setItem(KEY, '{not json')
    expect(readSshProbeMemory()).toEqual({})

    localStorage.setItem(KEY, JSON.stringify({ host: { ok: 'yes', at: 1 } }))
    expect(readSshProbeMemory()).toEqual({})
  })

  it('drops records without a usable timestamp', () => {
    localStorage.setItem(KEY, JSON.stringify({ host: { ok: true } }))
    expect(readSshProbeMemory()).toEqual({})
  })
})
