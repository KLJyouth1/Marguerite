import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { assetUrl, reviewFileUrl } from './model'

const values = new Map<string, string>()

beforeEach(() => {
  values.clear()
  vi.stubGlobal('sessionStorage', {
    getItem: (key: string) => values.get(key) ?? null,
    setItem: (key: string, value: string) => values.set(key, value),
    removeItem: (key: string) => values.delete(key),
    clear: () => values.clear(),
  })
})

afterEach(() => {
  vi.unstubAllGlobals()
})

describe('studio media URLs', () => {

  it('carries the same-origin gateway token so <img>/<video> do not 401', () => {
    values.set('marguerite.wsToken', 'tok en/+')
    expect(assetUrl('st_1', 'as_1')).toBe(
      '/api/studio/media/st_1/as_1?token=tok%20en%2F%2B',
    )
    expect(reviewFileUrl('st_1', 'as_1', 'run 1', 'sheet.png')).toBe(
      '/api/studio/reviews/st_1/as_1/run 1/sheet.png?token=tok%20en%2F%2B',
    )
  })

  it('keeps the bare path when no token is available', () => {
    expect(assetUrl('st_1', 'as_1')).toBe('/api/studio/media/st_1/as_1')
  })
})