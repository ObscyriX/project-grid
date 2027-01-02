import type { ProviderStatus } from '../api/types'

export type ProviderAction = 'save' | 'replace' | 'edit' | 'refresh-models' | 'remove'

export function providerRowView(provider: ProviderStatus): {
  status: string
  signedIn: boolean
  modelCount: number | null
  actions: ProviderAction[]
} {
  if (!provider.signed_in) {
    return {
      status: 'Not signed in',
      signedIn: false,
      modelCount: null,
      actions: ['save'],
    }
  }

  return {
    status: 'Signed in',
    signedIn: true,
    modelCount: provider.model_count ?? null,
    actions:
      provider.kind === 'gateway'
        ? ['edit', 'refresh-models', 'remove']
        : ['replace', 'remove'],
  }
}

export function gatewayAddressView(address: string | null): string | null {
  const value = address?.trim() ?? ''
  return value || null
}

export function validateGatewayAddress(value: string): string | null {
  const address = value.trim()
  if (!/^https?:\/\//i.test(address) || address.includes('@')) return null

  try {
    const parsed = new URL(address)
    if (
      (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') ||
      !parsed.hostname ||
      parsed.username ||
      parsed.password
    ) {
      return null
    }
    return address
  } catch {
    return null
  }
}

export function validateTokenField(value: string): string | null {
  return value.trim() || null
}

export function clearTokenAfter(
  _token: string,
  _event: 'success' | 'failure' | 'close',
): '' {
  return ''
}
