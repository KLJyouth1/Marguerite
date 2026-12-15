import { describe, expect, it } from 'vitest'
import {
  EXPECTED_SESSION_UNRESTORED_FIELDS,
  sessionExportBoundary,
  sessionImportWasPartial,
  unrestoredFieldList,
} from './sessionPortability'

describe('session portability honesty', () => {
  it('never upgrades subset metadata into a lossless backup', () => {
    expect(sessionExportBoundary({ portability: 'subset', fullFidelity: false })).toMatchObject({ subset: true })
    expect(sessionExportBoundary({})).toMatchObject({ subset: false, sensitiveWarning: null })
    expect(sessionExportBoundary({ sensitiveContentWarning: ' secrets possible ' }).sensitiveWarning)
      .toBe(' secrets possible ')
  })

  it('keeps the explicit backend omission list and falls back to known fields on old gateways', () => {
    expect(unrestoredFieldList({ notRestoredFields: ['agentId', 'state', 'agentId'] })).toEqual(['agentId', 'state'])
    expect(unrestoredFieldList({})).toEqual([...EXPECTED_SESSION_UNRESTORED_FIELDS])
    expect(unrestoredFieldList({ notRestoredFields: 'not-an-array' })).toContain('turnAttempts')
  })

  it('treats omitted messages and skipped sessions as partial even if partial is false', () => {
    expect(sessionImportWasPartial({ partial: false, omittedMessages: 3 })).toBe(true)
    expect(sessionImportWasPartial({ partial: false, skipped: [{ reason: 'bad' }] })).toBe(true)
    expect(sessionImportWasPartial({ partial: false, omittedMessages: 0, skipped: [] })).toBe(false)
  })
})
