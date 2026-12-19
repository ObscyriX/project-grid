/** The view of the card canvas: how far it is scaled and where its origin sits. */
export interface Viewport {
  scale: number
  x: number
  y: number
}

export const MIN_ZOOM = 0.5
export const MAX_ZOOM = 2

/** Keeps a scale inside the allowed range. A scale that is not a number becomes 100%. */
export function clampZoom(scale: number): number {
  if (Number.isNaN(scale)) return 1
  return Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, scale))
}

/** Returns the initial view: 100% at the top left. */
export function resetView(): Viewport {
  return { scale: 1, x: 0, y: 0 }
}

/** Zooms to `nextScale` while keeping the canvas point under the pointer (`px`, `py`) in place. */
export function zoomAt(
  view: Viewport,
  nextScale: number,
  px: number,
  py: number,
): Viewport {
  const scale = clampZoom(nextScale)
  if (scale === view.scale) return view
  const ratio = scale / view.scale
  return {
    scale,
    x: px - (px - view.x) * ratio,
    y: py - (py - view.y) * ratio,
  }
}

/** Moves the view by a screen-space offset, keeping the scale. */
export function panBy(view: Viewport, dx: number, dy: number): Viewport {
  return { ...view, x: view.x + dx, y: view.y + dy }
}

/**
 * Scales and centres the content so all of it fits inside the canvas with a small margin.
 * The scale never goes above 100%. Unusable sizes fall back to the reset view.
 */
export function fitView(
  canvasWidth: number,
  canvasHeight: number,
  contentWidth: number,
  contentHeight: number,
  margin = 24,
): Viewport {
  const usableWidth = canvasWidth - margin * 2
  const usableHeight = canvasHeight - margin * 2
  if (
    !Number.isFinite(usableWidth) ||
    !Number.isFinite(usableHeight) ||
    usableWidth <= 0 ||
    usableHeight <= 0 ||
    !Number.isFinite(contentWidth) ||
    !Number.isFinite(contentHeight) ||
    contentWidth <= 0 ||
    contentHeight <= 0
  ) {
    return resetView()
  }
  const scale = Math.min(1, usableWidth / contentWidth, usableHeight / contentHeight)
  if (!Number.isFinite(scale) || scale <= 0) return resetView()
  return {
    scale,
    x: (canvasWidth - contentWidth * scale) / 2,
    y: (canvasHeight - contentHeight * scale) / 2,
  }
}
