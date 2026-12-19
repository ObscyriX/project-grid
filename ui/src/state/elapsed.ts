/** After this long with nothing from the model, the page says the model may be slow or stuck. */
export const WAIT_WARNING_MS = 20_000

/** How long something has taken, for a human: `0s`, `12s`, `1m 05s`, `1h 02m`. Never negative. */
export function formatElapsed(_ms: number): string {
  if (!Number.isFinite(_ms) || _ms < 0) return '0s'

  const totalSeconds = Math.floor(_ms / 1000)
  if (totalSeconds < 60) return `${totalSeconds}s`

  if (totalSeconds < 3600) {
    const minutes = Math.floor(totalSeconds / 60)
    const seconds = totalSeconds % 60
    return `${minutes}m ${String(seconds).padStart(2, '0')}s`
  }

  const hours = Math.floor(totalSeconds / 3600)
  const minutes = Math.floor((totalSeconds % 3600) / 60)
  return `${hours}h ${String(minutes).padStart(2, '0')}m`
}