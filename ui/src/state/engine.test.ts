import { describe, expect, it } from 'vitest'

import type { EngineStatus, NodeStatus } from '../api/types'
import {
  engineActions,
  engineErrorText,
  engineNodeMessage,
  engineView,
  shouldPollEngine,
} from './engine'

/*
 * Contract:
 * engineView(status: EngineStatus): {label:string, message:string|null, installedVersion:string|null}
 * engineNodeMessage(node: NodeStatus): string
 * engineActions(status: EngineStatus): Array<'download'|'remove'|'reinstall'>
 * engineErrorText(error: unknown): string|null
 * shouldPollEngine(status: EngineStatus): boolean
 */

const nodeOk: NodeStatus = { ok: true, version: '26.0.0', minimum: '22.19.0', error: null }
const status = (state: EngineStatus['state'], node: NodeStatus = nodeOk): EngineStatus => ({
  state,
  required_version: '1.12.0',
  installed_version: ['ready', 'outdated'].includes(state) ? '1.11.0' : null,
  node,
  error: state === 'failed' ? 'The install could not finish.' : null,
})

const engineSpecific = (text: string) =>
  expect(text).not.toMatch(/\bpi\b|@earendil-works\/pi-coding-agent/i)

describe('engineView', () => {
  it.each(['missing', 'installing', 'ready', 'outdated', 'failed'] as const)(
    'gives a non-empty neutral label and message for %s',
    (state) => {
      const view = engineView(status(state))
      expect(view.label.trim().length).toBeGreaterThan(0)
      if (view.message !== null) expect(view.message.trim().length).toBeGreaterThan(0)
      engineSpecific(view.label)
      if (view.message) engineSpecific(view.message)
    },
  )
})

describe('engineNodeMessage', () => {
  it('reports a valid Node.js version without package wording', () => {
    const message = engineNodeMessage(nodeOk)
    expect(message).toContain('26.0.0')
    engineSpecific(message)
  })

  it.each([
    { ok: false, version: null, minimum: '22.19.0', error: 'Node.js was not found.' },
    { ok: false, version: '20.1.0', minimum: '22.19.0', error: 'Node.js 22.19.0 or newer is required.' },
  ] satisfies NodeStatus[])('explains a missing or too-old Node.js: $error', (node) => {
    const message = engineNodeMessage(node)
    expect(message.trim().length).toBeGreaterThan(0)
    expect(message).toMatch(/node\.?js/i)
    engineSpecific(message)
  })
})

describe('engineActions and shouldPollEngine', () => {
  it('offers only status-appropriate install, remove and re-install choices', () => {
    expect(engineActions(status('missing'))).toEqual(['download'])
    expect(engineActions(status('installing'))).toEqual([])
    expect(engineActions(status('ready'))).toEqual(expect.arrayContaining(['remove', 'reinstall']))
    expect(engineActions(status('outdated'))).toEqual(expect.arrayContaining(['remove', 'reinstall']))
    expect(engineActions(status('failed'))).toEqual(['download'])
  })

  it('does not offer an install while Node.js is missing or too old', () => {
    const missingNode: NodeStatus = { ok: false, version: null, minimum: '22.19.0', error: 'Not found' }
    const oldNode: NodeStatus = { ok: false, version: '20.0.0', minimum: '22.19.0', error: 'Too old' }
    expect(engineActions(status('missing', missingNode))).toEqual([])
    expect(engineActions(status('missing', oldNode))).toEqual([])
  })

  it.each([
    ['missing', false],
    ['installing', true],
    ['ready', false],
    ['outdated', false],
    ['failed', false],
  ] as const)('polls %s: %s', (state, expected) => {
    expect(shouldPollEngine(status(state))).toBe(expected)
  })
})

describe('engineErrorText', () => {
  it('returns a safe error and omits concrete package wording', () => {
    const text = engineErrorText(new Error('Pi @earendil-works/pi-coding-agent could not start'))
    expect(text).toMatch(/could not start/i)
    engineSpecific(text ?? '')
  })

  it('returns no error for an empty value', () => {
    expect(engineErrorText(null)).toBeNull()
    expect(engineErrorText('  ')).toBeNull()
  })
})
