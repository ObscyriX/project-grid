import type { DeviceCheck } from '../api/types'

export type DeviceCheckState =
  | { state: 'not-tested' }
  | { state: 'checking' }
  | {
      state: 'reachable'
      result: DeviceCheck & {
        ok: true
        engine: string | null
        error: null
      }
    }
  | {
      state: 'failed'
      result: DeviceCheck & {
        ok: false
        engine: null
        error: string
      }
    }

export function deviceCheckView(check: DeviceCheckState): {
  label: string
  detail: string
} {
  if (check.state === 'not-tested') {
    return {
      label: 'Not tested',
      detail: 'The connection has not been checked.',
    }
  }
  if (check.state === 'checking') {
    return {
      label: 'Checking',
      detail: 'Checking the device connection and agent engine.',
    }
  }
  if (check.state === 'reachable') {
    return {
      label: 'Reachable',
      detail: check.result.engine ?? 'The agent engine is available.',
    }
  }
  return {
    label: 'Not reachable',
    detail: check.result.error,
  }
}
