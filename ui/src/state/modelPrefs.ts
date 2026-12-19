/** Where the picker's own memory is kept: the browser's local storage, or a stand-in in tests. */
export type PrefsStorage = Pick<Storage, 'getItem' | 'setItem'>

export interface ModelFailure {
  text: string
  at_ms: number
}

/** What this browser remembers about models. Keys are `provider/id`. Nothing here is sent to the server. */
export interface ModelPrefs {
  /** The last eight models chosen, newest first, each once. */
  recent(): string[]
  noteUsed(key: string): void
  /** In the order they were added. */
  favorites(): string[]
  /** Adds or removes a favourite. Returns whether it is one now. */
  toggleFavorite(key: string): boolean
  /** Models whose last call failed, with what the provider said. */
  failures(): Record<string, ModelFailure>
  noteFailed(key: string, text: string, at_ms: number): void
  clearFailed(key: string): void
}

export const MODEL_PREFS_KEY = 'aic.models'

export function createModelPrefs(_storage: PrefsStorage): ModelPrefs {
  let recent: string[] = []
  let favorites: string[] = []
  let failures: Record<string, ModelFailure> = {}

  try {
    const raw = _storage.getItem(MODEL_PREFS_KEY)
    if (raw) {
      const parsed = JSON.parse(raw) as unknown
      if (typeof parsed === 'object' && parsed !== null && !Array.isArray(parsed)) {
        const value = parsed as Record<string, unknown>

        if (Array.isArray(value.recent)) {
          const seen = new Set<string>()
          for (const key of value.recent) {
            if (typeof key !== 'string' || seen.has(key)) continue
            seen.add(key)
            recent.push(key)
            if (recent.length === 8) break
          }
        }

        if (Array.isArray(value.favorites)) {
          const seen = new Set<string>()
          for (const key of value.favorites) {
            if (typeof key !== 'string' || seen.has(key)) continue
            seen.add(key)
            favorites.push(key)
          }
        }

        if (typeof value.failures === 'object' && value.failures !== null && !Array.isArray(value.failures)) {
          const savedFailures = value.failures as Record<string, unknown>
          for (const [key, failure] of Object.entries(savedFailures)) {
            if (typeof failure !== 'object' || failure === null || Array.isArray(failure)) continue
            const candidate = failure as Record<string, unknown>
            if (
              typeof candidate.text === 'string' &&
              typeof candidate.at_ms === 'number' &&
              Number.isFinite(candidate.at_ms)
            ) {
              failures[key] = { text: candidate.text, at_ms: candidate.at_ms }
            }
          }
        }
      }
    }
  } catch {
    recent = []
    favorites = []
    failures = {}
  }

  function write(): void {
    try {
      _storage.setItem(
        MODEL_PREFS_KEY,
        JSON.stringify({ recent, favorites, failures }),
      )
    } catch {
      // Preferences are best-effort and remain available in memory.
    }
  }

  return {
    recent: () => [...recent],
    noteUsed: (key) => {
      recent = [key, ...recent.filter((item) => item !== key)].slice(0, 8)
      write()
    },
    favorites: () => [...favorites],
    toggleFavorite: (key) => {
      const index = favorites.indexOf(key)
      if (index >= 0) {
        favorites = favorites.filter((item) => item !== key)
        write()
        return false
      }
      favorites = [...favorites, key]
      write()
      return true
    },
    failures: () => {
      const copy: Record<string, ModelFailure> = {}
      for (const [key, failure] of Object.entries(failures)) {
        copy[key] = { ...failure }
      }
      return copy
    },
    noteFailed: (key, text, at_ms) => {
      failures = { ...failures, [key]: { text, at_ms } }
      write()
    },
    clearFailed: (key) => {
      if (!(key in failures)) return
      const next = { ...failures }
      delete next[key]
      failures = next
      write()
    },
  }
}