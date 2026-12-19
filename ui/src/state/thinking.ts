/** The reasoning-effort choices a card can have, in the order they are shown. */
export const THINKING_LEVELS: { value: string | null; label: string }[] = [
  { value: null, label: 'Default' },
  { value: 'off', label: 'Off' },
  { value: 'minimal', label: 'Minimal' },
  { value: 'low', label: 'Low' },
  { value: 'medium', label: 'Medium' },
  { value: 'high', label: 'High' },
  { value: 'xhigh', label: 'Extra high' },
  { value: 'max', label: 'Max' },
]

/** What a card shows for its saved reasoning effort, or `default` when none is set. */
export function thinkingLabel(level: string | null): string {
  return level || 'default'
}
