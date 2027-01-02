import { describe, expect, it } from 'vitest'

import type { ProviderStatus } from '../api/types'
import {
  clearTokenAfter,
  gatewayAddressView,
  providerRowView,
  validateGatewayAddress,
  validateTokenField,
} from './providers'

/*
 * Contract:
 * providerRowView(provider: ProviderStatus): {status:string, signedIn:boolean, modelCount:number|null,
 *   actions:Array<'save'|'replace'|'edit'|'refresh-models'|'remove'>}
 * gatewayAddressView(address: string|null): string|null
 * validateGatewayAddress(value: string): string|null (trimmed valid address, otherwise null)
 * validateTokenField(value: string): string|null (trimmed token, otherwise null)
 * clearTokenAfter(token: string, event: 'success'|'failure'|'close'): ''
 */

const builtin = (signed_in: boolean): ProviderStatus => ({
  kind: 'builtin',
  id: 'anthropic',
  name: 'Anthropic',
  address: null,
  signed_in,
  model_count: null,
})

const gateway = (signed_in = true): ProviderStatus => ({
  kind: 'gateway',
  id: 'company',
  name: 'Company',
  address: ' https://models.example/v1 ',
  signed_in,
  model_count: 7,
})

describe('providerRowView', () => {
  it('offers Save when not signed in and Replace and Remove when signed in', () => {
    const signedOut = providerRowView(builtin(false))
    expect(signedOut.status).toMatch(/not signed in|signed out/i)
    expect(signedOut).toMatchObject({ signedIn: false, actions: ['save'] })

    const signedIn = providerRowView(builtin(true))
    expect(signedIn.status).toMatch(/signed in/i)
    expect(signedIn).toMatchObject({
      signedIn: true,
      actions: expect.arrayContaining(['replace', 'remove']),
    })
  })

  it('keeps gateway model count and offers edit, refresh and remove only while saved', () => {
    expect(providerRowView(gateway())).toMatchObject({
      signedIn: true,
      modelCount: 7,
      actions: expect.arrayContaining(['edit', 'refresh-models', 'remove']),
    })
    expect(providerRowView(gateway(false)).actions).toEqual(['save'])
  })
})

describe('gatewayAddressView', () => {
  it('trims a saved address and leaves no address as absent', () => {
    expect(gatewayAddressView('  https://models.example/v1  ')).toBe('https://models.example/v1')
    expect(gatewayAddressView(null)).toBeNull()
    expect(gatewayAddressView('   ')).toBeNull()
  })
})

describe('validateGatewayAddress', () => {
  it('trims and accepts only HTTP or HTTPS addresses', () => {
    expect(validateGatewayAddress('  http://localhost:8080/v1  ')).toBe('http://localhost:8080/v1')
    expect(validateGatewayAddress('  https://models.example/v1  ')).toBe('https://models.example/v1')
  })

  it.each([
    '',
    '   ',
    'ftp://models.example/v1',
    'models.example/v1',
    'file:///models.json',
    'https://user:secret@models.example/v1',
    'https://models.example/v1@evil.example',
  ])('rejects an empty, non-HTTP or credential-bearing address: %s', (value) => {
    expect(validateGatewayAddress(value)).toBeNull()
  })
})

describe('validateTokenField', () => {
  it('returns a trimmed non-empty token and rejects blanks', () => {
    expect(validateTokenField('  secret token  ')).toBe('secret token')
    expect(validateTokenField('')).toBeNull()
    expect(validateTokenField('   ')).toBeNull()
  })
})

describe('clearTokenAfter', () => {
  it.each(['success', 'failure', 'close'] as const)('clears the token after %s', (event) => {
    expect(clearTokenAfter('secret', event)).toBe('')
  })
})
