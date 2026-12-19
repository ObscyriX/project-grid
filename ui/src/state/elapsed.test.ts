import { describe, expect, it } from 'vitest'

import { WAIT_WARNING_MS, formatElapsed } from './elapsed'

describe('formatElapsed', () => {
  it('writes seconds, then minutes, then hours', () => {
    expect(formatElapsed(0)).toBe('0s')
    expect(formatElapsed(999)).toBe('0s')
    expect(formatElapsed(12_400)).toBe('12s')
    expect(formatElapsed(59_999)).toBe('59s')
    expect(formatElapsed(60_000)).toBe('1m 00s')
    expect(formatElapsed(65_000)).toBe('1m 05s')
    expect(formatElapsed(3_599_000)).toBe('59m 59s')
    expect(formatElapsed(3_720_000)).toBe('1h 02m')
  })

  it('never goes below zero, for clocks that disagree', () => {
    expect(formatElapsed(-5_000)).toBe('0s')
    expect(formatElapsed(Number.NaN)).toBe('0s')
  })

  it('warns after twenty seconds', () => {
    expect(WAIT_WARNING_MS).toBe(20_000)
  })
})