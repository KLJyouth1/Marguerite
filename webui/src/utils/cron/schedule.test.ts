import { describe, expect, it } from 'vitest'
import { parseCron } from './schedule'

describe('parseCron', () => {
  it('accepts valid steps, ranges and names while normalizing Sunday', () => {
    const parsed = parseCron('*/15 9-17 * jan,mar mon-fri,7')

    expect(parsed).not.toBeNull()
    expect([...parsed!.minute.set!]).toEqual([0, 15, 30, 45])
    expect([...parsed!.hour.set!]).toEqual([9, 10, 11, 12, 13, 14, 15, 16, 17])
    expect([...parsed!.month.set!].sort((a, b) => a - b)).toEqual([1, 3])
    expect(parsed!.dow.set!.has(0)).toBe(true)
    expect(parsed!.dow.set!.has(1)).toBe(true)
    expect(parsed!.dow.set!.has(5)).toBe(true)
    expect(parsed!.dow.set!.has(7)).toBe(false)
  })

  it.each([
    '1foo * * * *',
    '60 * * * *',
    '* 10-2 * * *',
    '*/0 * * * *',
    '*/foo * * * *',
    '1/2/3 * * * *',
    '1,,2 * * * *',
    '1-99 * * * *',
    '* * * * 8',
    '* * * * fri-sun',
  ])('rejects malformed or out-of-range expression: %s', (expression) => {
    expect(parseCron(expression)).toBeNull()
  })
})
