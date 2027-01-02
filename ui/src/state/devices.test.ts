import { describe, expect, it } from 'vitest'

import { deviceCheckView, type DeviceCheckState } from './devices'

/*
 * Contract:
 * DeviceCheckState is
 *   {state:'not-tested'} | {state:'checking'} |
 *   {state:'reachable', result:{ok:true, engine:string|null, error:null}} |
 *   {state:'failed', result:{ok:false, engine:null, error:string}}
 * deviceCheckView(check: DeviceCheckState): {label:string, detail:string}
 */

describe('deviceCheckView', () => {
  it.each<[DeviceCheckState, RegExp]>([
    [{ state: 'not-tested' }, /not tested/i],
    [{ state: 'checking' }, /checking/i],
    [{ state: 'reachable', result: { ok: true, engine: 'engine 3.0', error: null } }, /reachable|ready|available/i],
  ])('expresses status in words', (state, statusWord) => {
    const view = deviceCheckView(state)
    expect(view.label).toMatch(statusWord)
    expect(view.detail.trim().length).toBeGreaterThan(0)
  })

  it('includes the reachable version in the detail', () => {
    const view = deviceCheckView({
      state: 'reachable',
      result: { ok: true, engine: 'engine 3.0', error: null },
    })
    expect(view.detail).toContain('engine 3.0')
  })

  it('shows a failed check and its error in words', () => {
    const view = deviceCheckView({
      state: 'failed',
      result: { ok: false, engine: null, error: 'SSH connection refused' },
    })
    expect(view.label).toMatch(/failed|unavailable|not reachable/i)
    expect(view.detail).toContain('SSH connection refused')
  })
})
