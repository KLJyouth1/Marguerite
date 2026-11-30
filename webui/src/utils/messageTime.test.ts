import { describe, expect, it, vi } from 'vitest'
import {
  chatDayKey,
  chatDayLabel,
  absoluteTime,
  fullTime,
  isoTime,
  localizedRelativeTime,
  messageDate,
  relativeTime,
  sessionListTime,
  sessionRelativeTime,
} from './messageTime'

const MS_2026 = Date.UTC(2026, 5, 23, 4, 10, 23) // 1750648223000, well above 1e12

describe('messageDate', () => {
  it('returns null for empty/missing values', () => {
    expect(messageDate(null)).toBeNull()
    expect(messageDate(undefined)).toBeNull()
    expect(messageDate('')).toBeNull()
  })

  it('returns null for an unparseable string instead of an Invalid Date', () => {
    expect(messageDate('not-a-date')).toBeNull()
  })

  it('treats a large number as epoch milliseconds', () => {
    expect(messageDate(MS_2026)?.getTime()).toBe(MS_2026)
  })

  it('promotes a sub-1e12 number from epoch SECONDS to milliseconds', () => {
    const seconds = Math.floor(MS_2026 / 1000)
    // The e2e fixtures seed seconds (Math.floor(Date.now()/1000)); without the
    // promotion this would resolve to ~1970 instead of the same instant.
    expect(messageDate(seconds)?.getTime()).toBe(MS_2026)
  })

  it('parses an ISO-8601 string with a Z designator', () => {
    expect(messageDate('2026-06-23T04:10:23.000Z')?.getTime()).toBe(MS_2026)
  })
})

describe('relativeTime', () => {
  const now = MS_2026

  it('is empty for missing or invalid timestamps', () => {
    expect(relativeTime(null, now)).toBe('')
    expect(relativeTime('garbage', now)).toBe('')
  })

  it('renders coarse buckets relative to the injected now', () => {
    expect(relativeTime(now - 5_000, now)).toBe('just now')
    expect(relativeTime(now - 5 * 60_000, now)).toBe('5m ago')
    expect(relativeTime(now - 2 * 3_600_000, now)).toBe('2h ago')
    expect(relativeTime(now - 23 * 3_600_000, now)).toBe('23h ago')
    expect(relativeTime(now - 86_400_000, now)).toBe('')
    expect(relativeTime(now - 3 * 86_400_000, now)).toBe('')
  })

  it('clamps a future timestamp (clock skew) to "just now"', () => {
    expect(relativeTime(now + 2 * 3_600_000, now)).toBe('just now')
  })

  it('does not render January 1970 for an epoch-SECONDS fixture value', () => {
    // Mirrors the e2e seed: Math.floor(Date.now()/1000) - 120.
    const seedSeconds = Math.floor(now / 1000) - 120
    expect(relativeTime(seedSeconds, now)).toBe('2m ago')
  })
})

describe('localizedRelativeTime', () => {
  const now = MS_2026

  it('is empty for missing or invalid timestamps', () => {
    expect(localizedRelativeTime(null, 'en', now)).toBe('')
    expect(localizedRelativeTime('garbage', 'en', now)).toBe('')
  })

  it('renders locale-aware buckets', () => {
    expect(localizedRelativeTime(now - 5 * 60_000, 'en', now)).toBe('5 minutes ago')
    expect(localizedRelativeTime(now - 5 * 60_000, 'zh-Hans', now)).toBe('5分钟前')
    expect(localizedRelativeTime(now - 2 * 3_600_000, 'en', now)).toBe('2 hours ago')
    expect(localizedRelativeTime(now - 3 * 86_400_000, 'en', now)).toBe('3 days ago')
  })

  it('clamps future timestamps and floors sub-minute ages to seconds', () => {
    expect(localizedRelativeTime(now + 60_000, 'en', now)).toBe('1 second ago')
    expect(localizedRelativeTime(now - 30_000, 'en', now)).toBe('30 seconds ago')
  })

  it('falls back to English for an invalid locale tag', () => {
    expect(localizedRelativeTime(now - 5 * 60_000, '!!bad!!', now)).toBe('5 minutes ago')
  })
})

describe('sessionRelativeTime (single source for session rows)', () => {
  const now = MS_2026

  it('is empty for missing or invalid timestamps', () => {
    expect(sessionRelativeTime(null, now)).toBe('')
    expect(sessionRelativeTime('garbage', now)).toBe('')
  })

  it('renders relative labels within the last 24h', () => {
    expect(sessionRelativeTime(now - 5_000, now)).toBe('just now')
    expect(sessionRelativeTime(now - 5 * 60_000, now)).toBe('5m ago')
    expect(sessionRelativeTime(now - 2 * 3_600_000, now)).toBe('2h ago')
    expect(sessionRelativeTime(now - 23 * 3_600_000, now)).toBe('23h ago')
  })

  it('switches to an absolute short date once the age passes 24h', () => {
    // The R65 rule: relative under a day, absolute beyond it — no drifting "Nd ago".
    const label = sessionRelativeTime(now - 3 * 86_400_000, now)
    expect(label).not.toMatch(/ago/)
    expect(label).toMatch(/\d/)
  })

  it('clamps a future timestamp to "just now" instead of a negative age', () => {
    expect(sessionRelativeTime(now + 3_600_000, now)).toBe('just now')
  })
})

describe('sessionListTime (unified sidebar rule)', () => {
  it('renders HH:MM for today, a relative label within 7 days, and a date beyond it', () => {
    const now = new Date()
    now.setHours(23, 50, 0, 0)
    const todayEarly = new Date(now)
    todayEarly.setHours(9, 5, 0, 0)

    const twoDaysAgo = new Date(now)
    twoDaysAgo.setDate(twoDaysAgo.getDate() - 2)
    twoDaysAgo.setHours(18, 0, 0, 0)

    const tenDaysAgo = new Date(now)
    tenDaysAgo.setDate(tenDaysAgo.getDate() - 10)
    tenDaysAgo.setHours(18, 0, 0, 0)

    expect(sessionListTime(todayEarly.getTime(), now.getTime())).toBe('09:05')
    expect(sessionListTime(twoDaysAgo.getTime(), now.getTime())).toMatch(/2d ago/)
    expect(sessionListTime(tenDaysAgo.getTime(), now.getTime())).not.toMatch(/ago/)
    expect(sessionListTime(tenDaysAgo.getTime(), now.getTime())).toMatch(/\d{4}/)
  })

  it('is empty for missing or invalid timestamps', () => {
    expect(sessionListTime(null)).toBe('')
    expect(sessionListTime('garbage')).toBe('')
  })
})

describe('absoluteTime', () => {
  it('is empty for missing timestamps', () => {
    expect(absoluteTime(null)).toBe('')
  })

  it('formats seconds and milliseconds for the same instant identically', () => {
    const ms = Date.now() - 90_000
    expect(absoluteTime(Math.floor(ms / 1000))).toBe(absoluteTime(ms))
  })

  it('produces a non-empty, digit-bearing local label', () => {
    expect(absoluteTime(Date.now())).toMatch(/\d/)
  })

  it('always includes the full local calendar year', () => {
    expect(absoluteTime(MS_2026)).toContain(String(new Date(MS_2026).getFullYear()))
  })
})

describe('isoTime / fullTime', () => {
  it('round-trips an instant to an ISO string', () => {
    expect(isoTime(MS_2026)).toBe(new Date(MS_2026).toISOString())
    expect(isoTime(Math.floor(MS_2026 / 1000))).toBe(new Date(MS_2026).toISOString())
  })

  it('is empty for missing timestamps', () => {
    expect(isoTime(null)).toBe('')
    expect(fullTime(null)).toBe('')
  })
})

describe('chatDayKey / chatDayLabel (local-day separator)', () => {
  it('splits on the local midnight, not UTC', () => {
    vi.useFakeTimers()
    vi.setSystemTime(new Date(2026, 10, 29, 9, 0, 0)) // 本地 2026-11-29 09:00
    const before = new Date(2026, 10, 29, 0, 2, 0).getTime() // 本地 00:02（UTC 还是前一天）
    const after = new Date(2026, 10, 29, 7, 58, 0).getTime() // 本地 07:58（UTC 还是前一天）
    expect(chatDayKey(before)).toBe('2026-11-29')
    expect(chatDayKey(after)).toBe('2026-11-29')
    expect(['今天', 'Today']).toContain(chatDayLabel(before)) // 测试环境 locale 可能是 en
    expect(['昨天', 'Yesterday']).toContain(chatDayLabel(new Date(2026, 10, 28, 23, 50, 0).getTime()))
    expect(chatDayKey(null)).toBe('')
    expect(chatDayLabel(null)).toBe('')
    vi.useRealTimers()
  })
})
