import { resetView, type Viewport } from './viewport'

/** Where each project's canvas view is kept in the browser's local storage. */
export const VIEWPORTS_KEY = 'aic.viewports'

export type ViewportStorage = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>

function defaultStorage(): ViewportStorage {
  if (typeof window === 'undefined') {
    return {
      getItem: () => null,
      setItem: () => {},
      removeItem: () => {},
    }
  }
  try {
    return window.localStorage
  } catch {
    return {
      getItem: () => null,
      setItem: () => {},
      removeItem: () => {},
    }
  }
}

function readAll(storage: ViewportStorage): Record<string, unknown> {
  try {
    const raw = storage.getItem(VIEWPORTS_KEY)
    if (!raw) return {}
    const parsed = JSON.parse(raw) as unknown
    if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) {
      return {}
    }
    return { ...(parsed as Record<string, unknown>) }
  } catch {
    return {}
  }
}

function isViewport(value: unknown): value is Viewport {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) return false
  const candidate = value as Record<string, unknown>
  return (
    typeof candidate.scale === 'number' &&
    Number.isFinite(candidate.scale) &&
    candidate.scale > 0 &&
    typeof candidate.x === 'number' &&
    Number.isFinite(candidate.x) &&
    typeof candidate.y === 'number' &&
    Number.isFinite(candidate.y)
  )
}

/** Loads a project's saved view, or the reset view when it is missing or broken. */
export function loadViewport(project: string, storage: ViewportStorage = defaultStorage()): Viewport {
  try {
    const saved = readAll(storage)[project]
    if (!isViewport(saved)) return resetView()
    return { scale: saved.scale, x: saved.x, y: saved.y }
  } catch {
    return resetView()
  }
}

/** Saves a project's view without disturbing the other projects' views. */
export function saveViewport(
  project: string,
  view: Viewport,
  storage: ViewportStorage = defaultStorage(),
): void {
  try {
    const all = readAll(storage)
    all[project] = { scale: view.scale, x: view.x, y: view.y }
    storage.setItem(VIEWPORTS_KEY, JSON.stringify(all))
  } catch {
    // The canvas still works when storage is unavailable.
  }
}

/** Removes a project's saved view, so the next load starts from the reset view. */
export function clearViewport(project: string, storage: ViewportStorage = defaultStorage()): void {
  try {
    const all = readAll(storage)
    if (!(project in all)) return
    delete all[project]
    if (Object.keys(all).length === 0) storage.removeItem(VIEWPORTS_KEY)
    else storage.setItem(VIEWPORTS_KEY, JSON.stringify(all))
  } catch {
    // Nothing to do when storage is unavailable.
  }
}
