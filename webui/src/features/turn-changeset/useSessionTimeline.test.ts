import { describe, expect, it, vi } from 'vitest'
import { useSessionTimeline } from './useSessionTimeline'

function responseWithScope() {
  return {
    ok: true,
    events: [
      { id: 'in-1', lane: 'tool', ts: 1500, label: 'write_file', status: 'ok' },
      { id: 'in-2', lane: 'failure', ts: 1800, label: 'boom', status: 'error' },
    ],
    totals: { events: 9, byKind: { tool: 7, failure: 2 } },
    scopeTotals: { events: 2, byKind: { tool: 1, failure: 1 }, excludedByRange: 7 },
    scope: { scoped: true, sinceMs: 1000, untilMs: 2000 },
    capabilities: { view: true, revert: true, rerun: false, rerunReason: 'no executor' },
  }
}

describe('useSessionTimeline', () => {
  it('sends the selected range to the backend and reports backend scope counts', async () => {
    const calls: Array<{ method: string, params?: Record<string, unknown> }> = []
    const rpc = {
      supportsMethod: () => true,
      call: vi.fn(async (method: string, params?: Record<string, unknown>) => {
        calls.push({ method, params })
        return responseWithScope()
      }),
    }
    const timeline = useSessionTimeline({ rpc, sessionKey: () => 's1' })
    await timeline.load({ sinceMs: 1000, untilMs: 2000 })

    expect(calls[0].method).toBe('sessions.timeline')
    expect(calls[0].params).toMatchObject({ sessionKey: 's1', since: 1000, until: 2000 })
    expect(timeline.state.value).toBe('list')
    expect(timeline.response.value?.scopeTotals.events).toBe(2)
    expect(timeline.response.value?.totals.events).toBe(9)
    expect(timeline.scopedView.value).toBe(true)
  })

  it('revert goes through the scoped backend endpoint with both boundaries', async () => {
    const calls: Array<{ method: string, params?: Record<string, unknown> }> = []
    const rpc = {
      supportsMethod: () => true,
      call: vi.fn(async (method: string, params?: Record<string, unknown>) => {
        calls.push({ method, params })
        return {
          ok: true,
          reverted: 2,
          alreadyReverted: 0,
          failed: 0,
          failures: [],
          paths: 2,
          candidates: 3,
          totalSessionChanges: 8,
          excludedByRange: 5,
        }
      }),
    }
    const timeline = useSessionTimeline({ rpc, sessionKey: () => 's1' })
    const result = await timeline.revertRange({ sinceMs: 1000, untilMs: 2000 })

    expect(calls[0].method).toBe('sessions.timeline.revert')
    expect(calls[0].params).toMatchObject({ sessionKey: 's1', since: 1000, until: 2000 })
    expect(result?.candidates).toBe(3)
    expect(result?.excludedByRange).toBe(5)
    expect(result?.reverted).toBe(2)
  })

  it('degrades honestly when the backend has no timeline method', async () => {
    const rpc = { supportsMethod: () => false, call: vi.fn() }
    const timeline = useSessionTimeline({ rpc, sessionKey: () => 's1' })
    await timeline.load(null)
    expect(timeline.state.value).toBe('degraded')
    expect(rpc.call).not.toHaveBeenCalled()
  })
})
