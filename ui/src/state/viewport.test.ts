import { describe, expect, it } from 'vitest'

import { MAX_ZOOM, MIN_ZOOM, clampZoom, panBy, resetView, zoomAt } from './viewport'

describe('clampZoom', () => {
  it('keeps scales inside the limits', () => {
    expect(clampZoom(MIN_ZOOM)).toBe(MIN_ZOOM)
    expect(clampZoom(MAX_ZOOM)).toBe(MAX_ZOOM)
    expect(clampZoom(1.25)).toBe(1.25)
    expect(clampZoom(MIN_ZOOM - 1)).toBe(MIN_ZOOM)
    expect(clampZoom(MAX_ZOOM + 1)).toBe(MAX_ZOOM)
  })

  it('falls back to 100% for a scale that is not a number', () => {
    expect(clampZoom(Number.NaN)).toBe(1)
    expect(clampZoom(Number.POSITIVE_INFINITY)).toBe(MAX_ZOOM)
    expect(clampZoom(Number.NEGATIVE_INFINITY)).toBe(MIN_ZOOM)
  })
})

describe('zoomAt', () => {
  it('keeps the point under the pointer fixed', () => {
    const view = { scale: 1, x: 20, y: -10 }
    const pointer = { x: 140, y: 90 }

    const zoomed = zoomAt(view, 2, pointer.x, pointer.y)

    const beforeX = (pointer.x - view.x) / view.scale
    const beforeY = (pointer.y - view.y) / view.scale
    const afterX = (pointer.x - zoomed.x) / zoomed.scale
    const afterY = (pointer.y - zoomed.y) / zoomed.scale

    expect(zoomed.scale).toBe(2)
    expect(afterX).toBeCloseTo(beforeX)
    expect(afterY).toBeCloseTo(beforeY)
  })

  it('clamps to the limits while still zooming around the pointer', () => {
    const view = { scale: 1, x: 0, y: 0 }
    const zoomedIn = zoomAt(view, 100, 50, 60)
    expect(zoomedIn.scale).toBe(MAX_ZOOM)
    expect((50 - zoomedIn.x) / zoomedIn.scale).toBeCloseTo(50)
    expect((60 - zoomedIn.y) / zoomedIn.scale).toBeCloseTo(60)

    const zoomedOut = zoomAt(view, 0.01, 50, 60)
    expect(zoomedOut.scale).toBe(MIN_ZOOM)
    expect((50 - zoomedOut.x) / zoomedOut.scale).toBeCloseTo(50)
    expect((60 - zoomedOut.y) / zoomedOut.scale).toBeCloseTo(60)
  })

  it('returns the same view when the scale does not change', () => {
    const view = { scale: 1.5, x: 12, y: 34 }
    expect(zoomAt(view, 1.5, 100, 100)).toEqual(view)
  })

  it('does not change the view it is given', () => {
    const view = { scale: 1, x: 0, y: 0 }
    zoomAt(view, 2, 10, 10)
    expect(view).toEqual({ scale: 1, x: 0, y: 0 })
  })
})

describe('panBy', () => {
  it('moves the view without changing the scale', () => {
    expect(panBy({ scale: 1.5, x: 10, y: -5 }, 30, 15)).toEqual({
      scale: 1.5,
      x: 40,
      y: 10,
    })
  })
})

describe('resetView', () => {
  it('returns to 100% at the top left', () => {
    expect(resetView()).toEqual({ scale: 1, x: 0, y: 0 })
  })
})
