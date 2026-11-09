import { describe, expect, it } from 'vitest'
import {
  clampRange,
  eventsInRange,
  normalizeTimelineResponse,
  scopeEvidenceText,
  tickIntervalMs,
  timelineDomain,
  zoomedPxPerSecond,
  type SessionTimelineEvent,
} from './timelineModel'
import { revertRequestParams, timelineRequestParams } from './useSessionTimeline'

describe('timeline range requests', () => {
  it('passes the selected range to the backend instead of filtering locally', () => {
    const params = timelineRequestParams('s1', { sinceMs: 1_700_000_000_000, untilMs: 1_700_000_100_000 })
    expect(params.sessionKey).toBe('s1')
    expect(params.since).toBe(1_700_000_000_000)
    expect(params.until).toBe(1_700_000_100_000)
  })

    it('does not send a range when none is selected', () => {
    expect(timelineRequestParams('s1', null)).toEqual({ sessionKey: 's1' })
  })

  it('range revert always carries both boundaries (no whole-session default)', () => {
    expect(revertRequestParams('s1', { sinceMs: 10, untilMs: 20 })).toEqual({
      sessionKey: 's1',
      since: 10,
      until: 20,
    })
  })
})

describe('timeline response normalization', () => {
  it('keeps backend scope counts as the only source of truth', () => {
    const response = normalizeTimelineResponse({
      ok: true,
      events: [
        { id: 'e1', lane: 'tool', ts: 1000, label: 'read_file', status: 'ok' },
        { id: 'e2', lane: 'failure', ts: 2000, label: 'boom', status: 'error' },
      ],
      totals: { events: 5, byKind: { tool: 3, failure: 2 } },
      scopeTotals: { events: 2, byKind: { tool: 1, failure: 1 }, excludedByRange: 3 },
      scope: { scoped: true, sinceMs: 900, untilMs: 2100 },
      capabilities: { view: true, revert: true, rerun: false, rerunReason: 'no executor' },
    })
    expect(response.ok).toBe(true)
    expect(response.totals.events).toBe(5)
    expect(response.scopeTotals.events).toBe(2)
    expect(response.scopeTotals.excludedByRange).toBe(3)
    expect(scopeEvidenceText(response.totals, response.scopeTotals)).toBe('2/5 · 排除 3')
    expect(response.capabilities.rerun).toBe(false)
    expect(response.capabilities.rerunReason).toBe('no executor')
  })

  it('drops malformed events without a numeric timestamp', () => {
    const response = normalizeTimelineResponse({
      ok: true,
      events: [{ id: 'bad', ts: 'x' }, { id: 'ok', ts: 1, lane: 'tool' }],
    })
    expect(response.events).toHaveLength(1)
    expect(response.events[0].id).toBe('ok')
  })

  it('keeps missing timestamps and elapsed times unknown instead of coercing them to zero', () => {
    const response = normalizeTimelineResponse({
      ok: true,
      events: [
        { id: 'missing-ts', ts: null },
        { id: 'ok', ts: 1, elapsedMs: null },
      ],
      scope: { scoped: true, sinceMs: null, untilMs: null },
    })

    expect(response.events.map(event => event.id)).toEqual(['ok'])
    expect(response.events[0].elapsedMs).toBeNull()
    expect(response.scope.sinceMs).toBeNull()
    expect(response.scope.untilMs).toBeNull()
  })

  it('surfaces an explicit failure instead of an empty success', () => {
    const response = normalizeTimelineResponse({ ok: false, code: 'INVALID_REQUEST', error: 'missing' })
    expect(response.ok).toBe(false)
    expect(response.code).toBe('INVALID_REQUEST')
  })
})

describe('timeline geometry', () => {
  it('filters preview events by the selected range', () => {
    const events = [
      { id: 'a', ts: 1000 },
      { id: 'b', ts: 2000 },
      { id: 'c', ts: 3000 },
    ] as unknown as SessionTimelineEvent[]
    expect(eventsInRange(events, { sinceMs: 1500, untilMs: 2500 }).map(event => event.id)).toEqual(['b'])
  })

  it('clamps the selection to the domain in either drag direction', () => {
    expect(clampRange(3000, 1000, 0, 5000)).toEqual({ sinceMs: 1000, untilMs: 3000 })
    expect(clampRange(-10, 9000, 0, 5000)).toEqual({ sinceMs: 0, untilMs: 5000 })
    expect(clampRange(-200, -100, 0, 5000)).toEqual({ sinceMs: 0, untilMs: 0 })
    expect(clampRange(6000, 7000, 0, 5000)).toEqual({ sinceMs: 5000, untilMs: 5000 })
  })

  it('keeps a non-zero domain for a single event', () => {
    const domain = timelineDomain([{ ts: 1000 }] as unknown as SessionTimelineEvent[])
    expect(domain.end).toBeGreaterThan(domain.start)
  })

  it('zoom and tick interval stay bounded', () => {
    expect(zoomedPxPerSecond(0)).toBe(0.2)
    expect(zoomedPxPerSecond(1000)).toBe(60)
    expect(tickIntervalMs(1)).toBeGreaterThan(0)
  })
})
