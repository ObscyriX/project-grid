import { describe, expect, it } from 'vitest'

import { resetView } from './viewport'
import {
  VIEWPORTS_KEY,
  clearViewport,
  loadViewport,
  saveViewport,
  type ViewportStorage,
} from './viewportStore'

function memory(
  initial: Record<string, string> = {},
): ViewportStorage & { data: Record<string, string> } {
  const data = { ...initial }
  return {
    data,
    getItem: (key) => (key in data ? data[key] : null),
    setItem: (key, value) => {
      data[key] = value
    },
    removeItem: (key) => {
      delete data[key]
    },
  }
}

describe('viewportStore', () => {
  it('starts from the reset view when nothing is saved', () => {
    expect(loadViewport('alpha', memory())).toEqual(resetView())
  })

  it('keeps a view per project under aic.viewports, so a reload brings it back', () => {
    const storage = memory()
    saveViewport('alpha', { scale: 1.5, x: 10, y: -20 }, storage)
    saveViewport('beta', { scale: 0.75, x: 3, y: 4 }, storage)

    expect(Object.keys(storage.data)).toEqual([VIEWPORTS_KEY])
    expect(loadViewport('alpha', storage)).toEqual({ scale: 1.5, x: 10, y: -20 })
    expect(loadViewport('beta', storage)).toEqual({ scale: 0.75, x: 3, y: 4 })
    expect(loadViewport('missing', storage)).toEqual(resetView())
    expect(loadViewport('alpha', memory(storage.data))).toEqual({ scale: 1.5, x: 10, y: -20 })
  })

  it('clears one project view and leaves the others', () => {
    const storage = memory()
    saveViewport('alpha', { scale: 1.5, x: 10, y: -20 }, storage)
    saveViewport('beta', { scale: 0.75, x: 3, y: 4 }, storage)

    clearViewport('alpha', storage)
    expect(loadViewport('alpha', storage)).toEqual(resetView())
    expect(loadViewport('beta', storage)).toEqual({ scale: 0.75, x: 3, y: 4 })

    clearViewport('beta', storage)
    expect(loadViewport('beta', storage)).toEqual(resetView())
    expect(storage.data[VIEWPORTS_KEY]).toBeUndefined()
    clearViewport('missing', storage)
  })

  it('falls back to the reset view when the stored value is broken', () => {
    for (const broken of [
      'not json',
      '[]',
      'null',
      '{"alpha":{"scale":"big","x":0,"y":0}}',
      '{"alpha":{"scale":0,"x":0,"y":0}}',
      '{"alpha":{"scale":-1,"x":0,"y":0}}',
      '{"alpha":{"scale":1,"x":0}}',
      '{"alpha":{"scale":1,"x":"far","y":0}}',
    ]) {
      expect(loadViewport('alpha', memory({ [VIEWPORTS_KEY]: broken }))).toEqual(resetView())
    }

    const mixed = JSON.stringify({
      alpha: { scale: 1, x: 0, y: 0 },
      beta: { scale: 'broken', x: 0, y: 0 },
    })
    expect(loadViewport('alpha', memory({ [VIEWPORTS_KEY]: mixed }))).toEqual({
      scale: 1,
      x: 0,
      y: 0,
    })
    expect(loadViewport('beta', memory({ [VIEWPORTS_KEY]: mixed }))).toEqual(resetView())
  })

  it('saving repairs broken stored data and does not throw when storage is unavailable', () => {
    const storage = memory({ [VIEWPORTS_KEY]: 'not json' })
    saveViewport('alpha', { scale: 1.25, x: -5, y: 7 }, storage)
    expect(loadViewport('alpha', storage)).toEqual({ scale: 1.25, x: -5, y: 7 })

    const refusing: ViewportStorage = {
      getItem: () => {
        throw new Error('blocked')
      },
      setItem: () => {
        throw new Error('full')
      },
      removeItem: () => {
        throw new Error('blocked')
      },
    }
    expect(loadViewport('alpha', refusing)).toEqual(resetView())
    expect(() => saveViewport('alpha', { scale: 1, x: 0, y: 0 }, refusing)).not.toThrow()
    expect(() => clearViewport('alpha', refusing)).not.toThrow()
  })
})
