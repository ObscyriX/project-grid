/** Formatting helpers for token counts, token rates and model names. */

function trimFixed(value: number, digits: number): string {
  const fixed = value.toFixed(digits)
  return fixed.includes('.')
    ? fixed.replace(/0+$/, '').replace(/\.$/, '')
    : fixed
}

/** Writes a token count compactly: `45.2k`, `1.24M`. */
export function formatTokens(tokens: number): string {
  if (!Number.isFinite(tokens) || tokens <= 0) return '0'
  if (tokens >= 999_995_000) return `${trimFixed(tokens / 1_000_000_000, 2)}B`
  if (tokens >= 999_950) return `${trimFixed(tokens / 1_000_000, 2)}M`
  if (tokens >= 1_000) return `${trimFixed(tokens / 1_000, 1)}k`
  return Math.round(tokens).toString()
}

/** Writes a token rate, for example `42.3 tok/s`; zero or nonsense is `0 tok/s`. */
export function formatTokensPerSec(tokensPerSec: number): string {
  if (!Number.isFinite(tokensPerSec) || tokensPerSec <= 0) return '0 tok/s'
  if (tokensPerSec >= 1_000) {
    return `${formatTokens(tokensPerSec)} tok/s`
  }
  if (tokensPerSec >= 100) {
    return `${Math.round(tokensPerSec)} tok/s`
  }
  return `${trimFixed(tokensPerSec, 1)} tok/s`
}

/**
 * Splits a model label into the provider prefix to keep and the model name to
 * shorten. `contact/tokenrouter · deepseek-...` keeps `contact/tokenrouter · `;
 * a raw `provider/id` keeps `provider/`.
 */
function splitModelLabel(label: string): { prefix: string; rest: string } {
  const dot = label.indexOf(' · ')
  if (dot >= 0) {
    return { prefix: label.slice(0, dot + 3), rest: label.slice(dot + 3) }
  }
  const parts = label.split('/')
  if (parts.length >= 3) {
    // A gateway path: the route (first two parts) is the provider prefix.
    return {
      prefix: `${parts.slice(0, 2).join('/')}/`,
      rest: parts.slice(2).join('/'),
    }
  }
  if (parts.length === 2) {
    return { prefix: `${parts[0]}/`, rest: parts[1] }
  }
  return { prefix: '', rest: label }
}

function shortenMiddle(text: string, maxLength: number): string {
  if (text.length <= maxLength) return text
  if (maxLength <= 1) return '…'
  const room = maxLength - 1
  const head = Math.ceil(room / 2)
  const tail = room - head
  return `${text.slice(0, head)}…${tail > 0 ? text.slice(-tail) : ''}`
}

/**
 * Shortens a model label from the middle so the provider/route stays visible
 * and the distinguishing end of the model name remains too. The result is
 * never longer than `maxLength` (unless the label itself is shorter).
 */
export function middleTruncateModel(label: string, maxLength = 28): string {
  if (!label) return ''
  if (maxLength < 1) return '…'
  if (label.length <= maxLength) return label

  const { prefix, rest } = splitModelLabel(label)
  if (prefix.length === 0) return shortenMiddle(rest, maxLength)

  if (prefix.length >= maxLength) {
    return `${prefix.slice(0, maxLength - 1)}…`
  }
  if (rest.length === 0) return `${prefix.slice(0, maxLength - 1)}…`

  const room = maxLength - prefix.length - 1
  if (room <= 0) return `${prefix.slice(0, maxLength - 1)}…`
  if (rest.length <= room) return `${prefix}${rest}`
  return `${prefix}${shortenMiddle(rest, room)}`
}
