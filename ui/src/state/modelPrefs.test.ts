import { describe, expect, it } from 'vitest'

import { MODEL_PREFS_KEY, createModelPrefs, type PrefsStorage } from './modelPrefs'

function memory(initial: Record<string, string> = {}): PrefsStorage & { data: Record<string, string> } {
  const data = { ...initial }
  return {
    data,
    getItem: (key) => (key in data ? data[key] : null),
    setItem: (key, value) => {
      data[key] = value
    },
  }
}

describe('createModelPrefs', () => {
  it('starts with nothing', () => {
    const prefs = createModelPrefs(memory())
    expect(prefs.recent()).toEqual([])
    expect(prefs.favorites()).toEqual([])
    expect(prefs.failures()).toEqual({})
  })

  it('keeps the last eight models chosen, newest first, each once', () => {
    const prefs = createModelPrefs(memory())
    for (const key of ['a', 'b', 'c', 'a']) prefs.noteUsed(key)
    expect(prefs.recent()).toEqual(['a', 'c', 'b'])
    for (let i = 0; i < 10; i += 1) prefs.noteUsed(`m${i}`)
    expect(prefs.recent()).toEqual(['m9', 'm8', 'm7', 'm6', 'm5', 'm4', 'm3', 'm2'])
  })

  it('adds and removes favourites', () => {
    const prefs = createModelPrefs(memory())
    expect(prefs.toggleFavorite('x')).toBe(true)
    expect(prefs.toggleFavorite('y')).toBe(true)
    expect(prefs.favorites()).toEqual(['x', 'y'])
    expect(prefs.toggleFavorite('x')).toBe(false)
    expect(prefs.favorites()).toEqual(['y'])
  })

  it('remembers what a model said when it failed, until it is cleared', () => {
    const prefs = createModelPrefs(memory())
    prefs.noteFailed('x', '404 not available', 1000)
    prefs.noteFailed('x', '405 not allowed', 2000)
    prefs.noteFailed('y', 'boom', 3000)
    expect(prefs.failures()).toEqual({ x: { text: '405 not allowed', at_ms: 2000 }, y: { text: 'boom', at_ms: 3000 } })
    prefs.clearFailed('x')
    prefs.clearFailed('never-failed')
    expect(prefs.failures()).toEqual({ y: { text: 'boom', at_ms: 3000 } })
  })

  it('keeps everything under one key, so a reload brings it back', () => {
    const storage = memory()
    const first = createModelPrefs(storage)
    first.noteUsed('a')
    first.toggleFavorite('b')
    first.noteFailed('c', 'boom', 5)
    expect(Object.keys(storage.data)).toEqual([MODEL_PREFS_KEY])

    const second = createModelPrefs(storage)
    expect(second.recent()).toEqual(['a'])
    expect(second.favorites()).toEqual(['b'])
    expect(second.failures()).toEqual({ c: { text: 'boom', at_ms: 5 } })
  })

  it('starts empty when what was saved cannot be read, and does not throw', () => {
    for (const broken of ['not json', '[]', '{"recent":"x","favorites":7,"failures":[]}', 'null']) {
      const prefs = createModelPrefs(memory({ [MODEL_PREFS_KEY]: broken }))
      expect(prefs.recent()).toEqual([])
      expect(prefs.favorites()).toEqual([])
      expect(prefs.failures()).toEqual({})
      prefs.noteUsed('a')
      expect(prefs.recent()).toEqual(['a'])
    }
  })

  it('carries on when the browser refuses to save', () => {
    const refusing: PrefsStorage = {
      getItem: () => {
        throw new Error('blocked')
      },
      setItem: () => {
        throw new Error('full')
      },
    }
    const prefs = createModelPrefs(refusing)
    prefs.noteUsed('a')
    expect(prefs.toggleFavorite('b')).toBe(true)
    expect(prefs.recent()).toEqual(['a'])
  })
})