import { useEffect, useState } from 'react'
import { Loader2, Pencil, RefreshCw, Save, Trash2 } from 'lucide-react'
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Separator } from '@/components/ui/separator'
import type { EngineStatus, ProviderStatus } from '../api/types'
import {
  clearTokenAfter,
  gatewayAddressView,
  providerRowView,
  validateGatewayAddress,
  validateTokenField,
} from '../state/providers'
import { useApp } from '../state/store'

type Props = {
  open: boolean
  onOpenChange: (open: boolean) => void
}

type Removal = {
  kind: 'provider' | 'gateway'
  provider: ProviderStatus
}

function message(error: unknown, fallback: string): string {
  return error instanceof Error && error.message ? error.message : fallback
}

function BuiltInProviderRow({
  provider,
  token,
  disabled,
  busy,
  onTokenChange,
  onSave,
  onRemove,
}: {
  provider: ProviderStatus
  token: string
  disabled: boolean
  busy: boolean
  onTokenChange: (token: string) => void
  onSave: () => void
  onRemove: () => void
}) {
  const view = providerRowView(provider)
  const tokenValue = validateTokenField(token)
  const saveLabel = view.actions.includes('replace') ? 'Replace' : 'Save'

  return (
    <div className="rounded-lg border p-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <p className="font-medium">
            {provider.name}
          </p>
          <p className="text-xs text-muted-foreground">
            {view.status}
          </p>
        </div>
        <Button
          variant="ghost"
          size="sm"
          disabled={disabled || busy || !view.actions.includes('remove')}
          onClick={onRemove}
        >
          <Trash2 />
          Remove sign-in
        </Button>
      </div>
      <div className="mt-3 flex flex-col gap-2 sm:flex-row">
        <div className="min-w-0 flex-1">
          <Label className="sr-only" htmlFor={`provider-token-${provider.id}`}>
            {provider.name} token
          </Label>
          <Input
            id={`provider-token-${provider.id}`}
            type="password"
            autoComplete="off"
            value={token}
            disabled={disabled || busy}
            placeholder={`${provider.name} token`}
            onChange={(event) => onTokenChange(event.target.value)}
          />
        </div>
        <Button disabled={disabled || busy || !tokenValue} onClick={onSave}>
          {busy ? <Loader2 className="animate-spin" /> : <Save />}
          {saveLabel}
        </Button>
      </div>
    </div>
  )
}

function GatewayRow({
  provider,
  disabled,
  busy,
  onEdit,
  onRefresh,
  onRemove,
}: {
  provider: ProviderStatus
  disabled: boolean
  busy: boolean
  onEdit: () => void
  onRefresh: () => void
  onRemove: () => void
}) {
  const view = providerRowView(provider)
  const address = gatewayAddressView(provider.address ?? null)

  return (
    <div className="rounded-lg border p-3">
      <div className="flex flex-wrap items-start justify-between gap-3">
        <div className="min-w-0">
          <p className="font-medium">
            {provider.name}
          </p>
          <p className="break-all text-xs text-muted-foreground">
            {address ?? 'No address'}
          </p>
          <div className="mt-2 flex flex-wrap gap-2">
            <Badge variant="secondary">
              {view.status}
            </Badge>
            {view.modelCount !== null && (
              <Badge variant="outline">
                {view.modelCount} {view.modelCount === 1 ? 'model' : 'models'}
              </Badge>
            )}
          </div>
        </div>
        <div className="flex flex-wrap gap-1">
          {(view.actions.includes('edit') || view.actions.includes('save')) && (
            <Button variant="ghost" size="sm" disabled={disabled || busy} onClick={onEdit}>
              <Pencil />
              {view.actions.includes('edit') ? 'Edit' : 'Save'}
            </Button>
          )}
          {view.actions.includes('refresh-models') && (
            <Button variant="ghost" size="sm" disabled={disabled || busy} onClick={onRefresh}>
              {busy ? <Loader2 className="animate-spin" /> : <RefreshCw />}
              Refresh models
            </Button>
          )}
          {view.actions.includes('remove') && (
            <Button variant="ghost" size="sm" disabled={disabled || busy} onClick={onRemove}>
              <Trash2 />
              Remove
            </Button>
          )}
        </div>
      </div>
    </div>
  )
}

export function ProviderLoginDialog({ open, onOpenChange }: Props) {
  const api = useApp((state) => state.api)
  const [engine, setEngine] = useState<EngineStatus | null>(null)
  const [providers, setProviders] = useState<ProviderStatus[]>([])
  const [tokens, setTokens] = useState<Record<string, string>>({})
  const [gatewayName, setGatewayName] = useState('')
  const [gatewayAddress, setGatewayAddress] = useState('')
  const [gatewayToken, setGatewayToken] = useState('')
  const [editingGateway, setEditingGateway] = useState<string | null>(null)
  const [busy, setBusy] = useState('')
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState('')
  const [removal, setRemoval] = useState<Removal | null>(null)

  const resetGateway = (event: 'success' | 'close' = 'close') => {
    setGatewayName('')
    setGatewayAddress('')
    setGatewayToken((token) => clearTokenAfter(token, event))
    setEditingGateway(null)
  }

  useEffect(() => {
    if (!open || !api) return
    let active = true
    void Promise.resolve().then(() => {
      if (!active) return
      setLoading(true)
      setError('')
    })
    const engineRequest = api.engineStatus()
    const providerRequest = api.providers()
    void Promise.allSettled([engineRequest, providerRequest]).then((results) => {
      if (!active) return
      const [engineResult, providerResult] = results
      if (engineResult.status === 'fulfilled') setEngine(engineResult.value)
      if (providerResult.status === 'fulfilled') setProviders(providerResult.value)
      const errors = results
        .filter((result): result is PromiseRejectedResult => result.status === 'rejected')
        .map((result) => message(result.reason, 'Could not load provider settings'))
      setError(errors.join(' '))
      setLoading(false)
    })
    return () => {
      active = false
    }
  }, [api, open])

  useEffect(() => {
    if (open) return
    void Promise.resolve().then(() => {
      setTokens({})
      setGatewayName('')
      setGatewayAddress('')
      setGatewayToken((token) => clearTokenAfter(token, 'close'))
      setEditingGateway(null)
      setRemoval(null)
    })
  }, [open])

  const canManage = engine?.state === 'ready' && !loading
  const disabled = !canManage || !!busy
  const builtinProviders = providers.filter((provider) => provider.kind !== 'gateway')
  const gateways = providers.filter((provider) => provider.kind === 'gateway')
  const validName = gatewayName.trim()
  const validAddress = validateGatewayAddress(gatewayAddress)
  const validGatewayToken = validateTokenField(gatewayToken)
  const gatewayValid = !!validName && !!validAddress && !!validGatewayToken

  const reloadProviders = async () => {
    if (!api) return
    setProviders(await api.providers())
  }

  const close = () => {
    setTokens({})
    resetGateway()
    setRemoval(null)
    onOpenChange(false)
  }

  const saveProvider = async (provider: ProviderStatus) => {
    if (!api) return
    const token = validateTokenField(tokens[provider.id] ?? '')
    if (!token) return
    let outcome: 'success' | 'failure' = 'success'
    setBusy(`provider:${provider.id}`)
    setError('')
    try {
      await api.saveProviderToken(provider.id, token)
      await reloadProviders()
    } catch (caught) {
      outcome = 'failure'
      setError(message(caught, `Could not save the sign-in for ${provider.name}`))
    } finally {
      setTokens((current) => ({
        ...current,
        [provider.id]: clearTokenAfter(current[provider.id] ?? token, outcome),
      }))
      setBusy('')
    }
  }

  const saveGateway = async () => {
    if (!api || !validName || !validAddress || !validGatewayToken) return
    let outcome: 'success' | 'failure' = 'success'
    setBusy(editingGateway ? `gateway-edit:${editingGateway}` : 'gateway-create')
    setError('')
    try {
      const body = {
        name: validName,
        address: validAddress,
        token: validGatewayToken,
      }
      if (editingGateway) await api.updateGateway(editingGateway, body)
      else await api.createGateway(body)
      await reloadProviders()
      resetGateway('success')
    } catch (caught) {
      outcome = 'failure'
      setError(message(caught, 'Could not save the custom gateway'))
    } finally {
      setGatewayToken((token) => clearTokenAfter(token, outcome))
      setBusy('')
    }
  }

  const startGatewayEdit = (provider: ProviderStatus) => {
    setEditingGateway(provider.id)
    setGatewayName(provider.name)
    setGatewayAddress(gatewayAddressView(provider.address ?? null) ?? '')
    setGatewayToken('')
    setError('')
  }

  const refreshGateway = async (provider: ProviderStatus) => {
    if (!api) return
    let outcome: 'success' | 'failure' = 'success'
    setBusy(`gateway-refresh:${provider.id}`)
    setError('')
    try {
      await api.refreshGateway(provider.id)
      await reloadProviders()
    } catch (caught) {
      outcome = 'failure'
      setError(message(caught, `Could not refresh models for ${provider.name}`))
    } finally {
      setGatewayToken((token) => clearTokenAfter(token, outcome))
      setBusy('')
    }
  }

  const remove = async () => {
    if (!api || !removal) return
    let outcome: 'success' | 'failure' = 'success'
    setBusy(`remove:${removal.provider.id}`)
    setError('')
    try {
      if (removal.kind === 'gateway') await api.removeGateway(removal.provider.id)
      else await api.removeProviderToken(removal.provider.id)
      await reloadProviders()
      if (editingGateway === removal.provider.id) resetGateway('success')
      setRemoval(null)
    } catch (caught) {
      outcome = 'failure'
      setError(message(caught, `Could not remove ${removal.provider.name}`))
    } finally {
      setTokens((current) => {
        if (!removal || !current[removal.provider.id]) return current
        return {
          ...current,
          [removal.provider.id]: clearTokenAfter(current[removal.provider.id], outcome),
        }
      })
      setGatewayToken((token) => clearTokenAfter(token, outcome))
      setBusy('')
    }
  }

  return (
    <>
      <Dialog
        open={open}
        onOpenChange={(next) => {
          if (!busy && next) onOpenChange(true)
          else if (!busy) close()
        }}
      >
        <DialogContent className="max-h-[90vh] overflow-y-auto sm:max-w-2xl">
          <DialogHeader>
            <DialogTitle>
              Provider sign-ins
            </DialogTitle>
            <DialogDescription>
              Paste credentials for model providers or configure a custom gateway.
            </DialogDescription>
          </DialogHeader>
          {engine && engine.state !== 'ready' && (
            <Alert>
              <AlertTitle>
                Agent engine required
              </AlertTitle>
              <AlertDescription>
                Download the agent engine first. Provider changes are unavailable until it is ready.
              </AlertDescription>
            </Alert>
          )}
          {loading && (
            <p className="text-sm text-muted-foreground">
              Loading providers…
            </p>
          )}
          {error && (
            <Alert variant="destructive">
              <AlertDescription>
                {error}
              </AlertDescription>
            </Alert>
          )}
          <section className="space-y-3" aria-labelledby="providers-heading">
            <div>
              <h2 id="providers-heading" className="font-medium">
                Providers
              </h2>
              <p className="text-sm text-muted-foreground">
                Tokens are sent only to the local server and are not shown again.
              </p>
            </div>
            {builtinProviders.map((provider) => (
              <BuiltInProviderRow
                key={provider.id}
                provider={provider}
                token={tokens[provider.id] ?? ''}
                disabled={disabled}
                busy={busy === `provider:${provider.id}`}
                onTokenChange={(token) =>
                  setTokens((current) => ({ ...current, [provider.id]: token }))
                }
                onSave={() => void saveProvider(provider)}
                onRemove={() => setRemoval({ kind: 'provider', provider })}
              />
            ))}
          </section>
          <Separator />
          <section className="space-y-3" aria-labelledby="gateways-heading">
            <div>
              <h2 id="gateways-heading" className="font-medium">
                Custom gateways
              </h2>
              <p className="text-sm text-muted-foreground">
                Add an OpenAI-compatible address and discover its available models.
              </p>
            </div>
            {gateways.map((provider) => (
              <GatewayRow
                key={provider.id}
                provider={provider}
                disabled={disabled}
                busy={!!busy && busy.startsWith(`gateway-`)}
                onEdit={() => startGatewayEdit(provider)}
                onRefresh={() => void refreshGateway(provider)}
                onRemove={() => setRemoval({ kind: 'gateway', provider })}
              />
            ))}
            <div className="grid gap-3 rounded-lg border p-3 sm:grid-cols-2">
              <div className="space-y-1">
                <Label htmlFor="gateway-name">
                  Display name
                </Label>
                <Input
                  id="gateway-name"
                  value={gatewayName}
                  disabled={disabled}
                  onChange={(event) => setGatewayName(event.target.value)}
                />
              </div>
              <div className="space-y-1">
                <Label htmlFor="gateway-address">
                  Base address
                </Label>
                <Input
                  id="gateway-address"
                  value={gatewayAddress}
                  disabled={disabled}
                  placeholder="https://models.example/v1"
                  aria-invalid={gatewayAddress.length > 0 && !validAddress}
                  onChange={(event) => setGatewayAddress(event.target.value)}
                />
                {gatewayAddress.length > 0 && !validAddress && (
                  <p className="text-xs text-destructive">
                    Enter an HTTP or HTTPS address without embedded credentials.
                  </p>
                )}
              </div>
              <div className="space-y-1 sm:col-span-2">
                <Label htmlFor="gateway-token">
                  Token
                </Label>
                <Input
                  id="gateway-token"
                  type="password"
                  autoComplete="off"
                  value={gatewayToken}
                  disabled={disabled}
                  onChange={(event) => setGatewayToken(event.target.value)}
                />
                {editingGateway && (
                  <p className="text-xs text-muted-foreground">
                    Enter the token again to save changes.
                  </p>
                )}
              </div>
              <div className="flex flex-wrap justify-end gap-2 sm:col-span-2">
                {editingGateway && (
                  <Button variant="outline" disabled={disabled} onClick={() => resetGateway()}>
                    Cancel edit
                  </Button>
                )}
                <Button disabled={disabled || !gatewayValid} onClick={() => void saveGateway()}>
                  {busy.startsWith('gateway-edit:') || busy === 'gateway-create' ? (
                    <Loader2 className="animate-spin" />
                  ) : (
                    <Save />
                  )}
                  {editingGateway ? 'Save changes' : 'Add gateway'}
                </Button>
              </div>
            </div>
          </section>
          <p className="text-xs text-muted-foreground">
            Restart a running local card if it does not pick up a sign-in change.
          </p>
          <DialogFooter>
            <Button variant="outline" disabled={!!busy} onClick={close}>
              Close
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <Dialog
        open={removal !== null}
        onOpenChange={(next) => {
          if (!busy && !next) setRemoval(null)
        }}
      >
        <DialogContent>
          <DialogHeader>
            <DialogTitle>
              {removal?.kind === 'gateway'
                ? `Remove gateway ${removal.provider.name}?`
                : `Remove sign-in for ${removal?.provider.name}?`}
            </DialogTitle>
            <DialogDescription>
              {removal?.kind === 'gateway'
                ? "This removes the gateway's model configuration and sign-in. The agent engine and other providers and gateways are kept. Restart a running card if it is still using this gateway."
                : 'This removes only this provider sign-in. Other sign-ins are kept. Restart a running card if it is still using this sign-in.'}
            </DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button variant="outline" disabled={!!busy} onClick={() => setRemoval(null)}>
              Cancel
            </Button>
            <Button variant="destructive" disabled={!!busy} onClick={() => void remove()}>
              {!!busy && <Loader2 className="animate-spin" />}
              {removal?.kind === 'gateway' ? 'Remove gateway' : 'Remove sign-in'}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  )
}
