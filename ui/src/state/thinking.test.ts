import { describe, expect, it } from 'vitest'

import { THINKING_LEVELS, thinkingLabel } from './thinking'

describe('THINKING_LEVELS', () => {
  it('lists Default followed by the seven reasoning-effort levels', () => {
    expect(THINKING_LEVELS).toEqual([
      { value: null, label: 'Default' },
      { value: 'off', label: 'Off' },
      { value: 'minimal', label: 'Minimal' },
      { value: 'low', label: 'Low' },
      { value: 'medium', label: 'Medium' },
      { value: 'high', label: 'High' },
      { value: 'xhigh', label: 'Extra high' },
      { value: 'max', label: 'Max' },
    ])
  })
})

describe('thinkingLabel', () => {
  it('turns a saved level into its display word, with default for none', () => {
    expect(thinkingLabel(null)).toBe('default')
    for (const level of ['off', 'minimal', 'low', 'medium', 'high', 'xhigh', 'max']) {
      expect(thinkingLabel(level)).toBe(level)
    }
  })
})
