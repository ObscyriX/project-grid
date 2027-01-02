export const THEME_KEY = 'aic.theme'

export type ThemeChoice = 'light' | 'dark' | 'system'
export type ResolvedTheme = 'light' | 'dark'

export interface ThemeStorage {
  getItem(key: string): string | null
  setItem(key: string, value: string): void
}

function browserStorage(): ThemeStorage | undefined {
  try {
    return typeof localStorage === 'undefined' ? undefined : localStorage
  } catch {
    return undefined
  }
}

export function resolveTheme(
  choice: ThemeChoice,
  system: ResolvedTheme,
): ResolvedTheme {
  return choice === 'system' ? system : choice
}

export function loadThemeChoice(storage?: ThemeStorage): ThemeChoice {
  try {
    const value = (storage ?? browserStorage())?.getItem(THEME_KEY)
    return value === 'light' || value === 'dark' || value === 'system'
      ? value
      : 'system'
  } catch {
    return 'system'
  }
}

export function saveThemeChoice(
  choice: ThemeChoice,
  storage?: ThemeStorage,
): void {
  try {
    ;(storage ?? browserStorage())?.setItem(THEME_KEY, choice)
  } catch {
    // A local choice still remains valid for the current tab.
  }
}
