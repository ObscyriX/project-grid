import { describe, expect, it } from 'vitest'

import {
  formatTokens,
  formatTokensPerSec,
  middleTruncateModel,
} from './format'

describe('formatTokens', () => {
  it('writes counts below a thousand as whole numbers', () => {
    expect(formatTokens(0)).toBe('0')
    expect(formatTokens(1)).toBe('1')
    expect(formatTokens(999)).toBe('999')
  })

  it('writes thousands with a k suffix', () => {
    expect(formatTokens(1_000)).toBe('1k')
    expect(formatTokens(1_500)).toBe('1.5k')
    expect(formatTokens(45_200)).toBe('45.2k')
    expect(formatTokens(45_000)).toBe('45k')
    expect(formatTokens(999_000)).toBe('999k')
  })

  it('writes millions with an M suffix', () => {
    expect(formatTokens(1_000_000)).toBe('1M')
    expect(formatTokens(1_240_000)).toBe('1.24M')
    expect(formatTokens(1_200_000)).toBe('1.2M')
    expect(formatTokens(12_345_678)).toBe('12.35M')
  })

  it('rolls over to the next unit at rounding boundaries', () => {
    expect(formatTokens(999_950)).toBe('1M')
    expect(formatTokens(999_999)).toBe('1M')
    expect(formatTokens(999_995_000)).toBe('1B')
    expect(formatTokens(2_500_000_000)).toBe('2.5B')
  })

  it('treats nonsense and negative counts as zero', () => {
    expect(formatTokens(-5)).toBe('0')
    expect(formatTokens(Number.NaN)).toBe('0')
    expect(formatTokens(Number.POSITIVE_INFINITY)).toBe('0')
  })
})

describe('formatTokensPerSec', () => {
  it('writes slow rates with one decimal', () => {
    expect(formatTokensPerSec(1)).toBe('1 tok/s')
    expect(formatTokensPerSec(42.3)).toBe('42.3 tok/s')
    expect(formatTokensPerSec(42.34)).toBe('42.3 tok/s')
    expect(formatTokensPerSec(99.99)).toBe('100 tok/s')
  })

  it('writes faster rates as whole numbers or with a k suffix', () => {
    expect(formatTokensPerSec(100)).toBe('100 tok/s')
    expect(formatTokensPerSec(123.4)).toBe('123 tok/s')
    expect(formatTokensPerSec(1_500)).toBe('1.5k tok/s')
  })

  it('writes zero and nonsense as zero', () => {
    expect(formatTokensPerSec(0)).toBe('0 tok/s')
    expect(formatTokensPerSec(-3)).toBe('0 tok/s')
    expect(formatTokensPerSec(Number.NaN)).toBe('0 tok/s')
  })
})

describe('middleTruncateModel', () => {
  it('leaves short labels untouched', () => {
    expect(middleTruncateModel('default')).toBe('default')
    expect(middleTruncateModel('contact/tokenrouter · small', 40)).toBe(
      'contact/tokenrouter · small',
    )
    expect(middleTruncateModel('', 20)).toBe('')
  })

  it('keeps the dotted route visible when shortening a long gateway model', () => {
    const label =
      'contact/tokenrouter · deepseek-v4.1-flash-1214-free'
    const shortened = middleTruncateModel(label, 36)
    expect(shortened.length).toBeLessThanOrEqual(36)
    expect(shortened.startsWith('contact/tokenrouter · ')).toBe(true)
    expect(shortened).toContain('…')
    expect(shortened.endsWith('4-free')).toBe(true)
  })

  it('keeps the provider prefix of a raw provider/id model', () => {
    const shortened = middleTruncateModel(
      'anthropic/claude-sonnet-5-with-a-very-long-suffix',
      24,
    )
    expect(shortened.length).toBeLessThanOrEqual(24)
    expect(shortened.startsWith('anthropic/')).toBe(true)
    expect(shortened).toContain('…')
  })

  it('keeps a two-part gateway route on a raw path', () => {
    const shortened = middleTruncateModel(
      'contact/tokenrouter/deepseek-v4.1-flash-1214-free',
      32,
    )
    expect(shortened.length).toBeLessThanOrEqual(32)
    expect(shortened.startsWith('contact/tokenrouter/')).toBe(true)
    expect(shortened).toContain('…')
  })

  it('cuts from the middle of a label with no provider', () => {
    const shortened = middleTruncateModel('claude-sonnet-5-long-name', 16)
    expect(shortened.length).toBeLessThanOrEqual(16)
    expect(shortened).toContain('…')
    expect(shortened.startsWith('claude')).toBe(true)
    expect(shortened.endsWith('name')).toBe(true)
  })

  it('never grows past the requested width even when the provider is long', () => {
    const shortened = middleTruncateModel(
      'very-long-provider/very-long-model-name',
      12,
    )
    expect(shortened.length).toBeLessThanOrEqual(12)
    expect(shortened.endsWith('…')).toBe(true)
  })
})
