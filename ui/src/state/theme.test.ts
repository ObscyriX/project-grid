import { describe, expect, it } from 'vitest'

import {
  THEME_KEY,
  loadThemeChoice,
  resolveTheme,
  saveThemeChoice,
  type ThemeStorage,
} from './theme'

/*
 * Contract:
 * resolveTheme(choice:'light'|'dark'|'system', system:'light'|'dark'): 'light'|'dark'
 * loadThemeChoice(storage?: ThemeStorage): 'light'|'dark'|'system'
 * saveThemeChoice(choice, storage?: ThemeStorage): void
 * THEME_KEY = 'aic.theme'; values are stored as the plain choice string.
 */

function memory(initial: Record<string, string> = {}): ThemeStorage & { data: Record<string, string> } {
  const data = { ...initial }
  return {
    data,
    getItem: (key) => (key in data ? data[key] : null),
    setItem: (key, value) => {
      data[key] = value
    },
  }
}

describe('resolveTheme', () => {
  it.each([
    ['light', 'light', 'light'],
    ['light', 'dark', 'light'],
    ['dark', 'light', 'dark'],
    ['dark', 'dark', 'dark'],
    ['system', 'light', 'light'],
    ['system', 'dark', 'dark'],
  ] as const)('resolves %s with a %s system preference to %s', (choice, system, expected) => {
    expect(resolveTheme(choice, system)).toBe(expected)
  })
})

describe('loadThemeChoice', () => {
  it('defaults missing, unknown and broken stored values to System', () => {
    expect(loadThemeChoice(memory())).toBe('system')
    expect(loadThemeChoice(memory({ [THEME_KEY]: 'sepia' }))).toBe('system')
    expect(loadThemeChoice(memory({ [THEME_KEY]: '{broken' }))).toBe('system')
  })

  it.each(['light', 'dark', 'system'] as const)('loads the saved %s choice', (choice) => {
    expect(loadThemeChoice(memory({ [THEME_KEY]: choice }))).toBe(choice)
  })

  it('falls back to System when storage cannot be read', () => {
    const refusing: ThemeStorage = {
      getItem: () => { throw new Error('blocked') },
      setItem: () => {},
    }
    expect(loadThemeChoice(refusing)).toBe('system')
  })
})

describe('saveThemeChoice', () => {
  it('keeps the plain choice under aic.theme so a reload returns it', () => {
    const storage = memory()
    saveThemeChoice('dark', storage)
    expect(storage.data).toEqual({ [THEME_KEY]: 'dark' })
    expect(loadThemeChoice(storage)).toBe('dark')
  })

  it('does not throw when storage cannot be written', () => {
    const refusing: ThemeStorage = {
      getItem: () => null,
      setItem: () => { throw new Error('full') },
    }
    expect(() => saveThemeChoice('light', refusing)).not.toThrow()
  })
})
