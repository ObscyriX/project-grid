import { useEffect, useState } from 'react'
import { Download, Loader2, RefreshCw, Trash2 } from 'lucide-react'
import { Alert, AlertDescription } from '@/components/ui/alert'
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
import type { EngineStatus } from '../api/types'
import {
  engineActions,
  engineErrorText,
  engineNodeMessage,
  engineView,
  shouldPollEngine,
} from '../state/engine'
import { useApp } from '../state/store'

type Props = {
  open: boolean
  onOpenChange: (open: boolean) => void
}

export function EngineInstallDialog({ open, onOpenChange }: Props) {
  const api = useApp((state) => state.api)
  const [status, setStatus] = useState<EngineStatus | null>(null)
  const [loading, setLoading] = useState(false)
  const [busy, setBusy] = useState<'install' | 'remove' | ''>('')
  const [error, setError] = useState('')
  const [confirmRemove, setConfirmRemove] = useState(false)

  useEffect(() => {
    if (!open || !api) return
    let active = true
    void Promise.resolve().then(() => {
      if (!active) return
      setLoading(true)
      setError('')
    })
    void api
      .engineStatus()
      .then((next) => {
        if (active) setStatus(next)
      })
      .catch((caught: unknown) => {
        if (active) {
          setError(engineErrorText(caught) ?? 'Could not load the engine status')
        }
      })
      .finally(() => {
        if (active) setLoading(false)
      })
    return () => {
      active = false
    }
  }, [api, open])

  useEffect(() => {
    if (!open || !api || !status || !shouldPollEngine(status)) return
    let active = true
    let timer: ReturnType<typeof setTimeout> | undefined

    const poll = async () => {
      try {
        const next = await api.engineStatus()
        if (!active) return
        setStatus(next)
        if (shouldPollEngine(next)) timer = setTimeout(poll, 1000)
      } catch (caught) {
        if (!active) return
        setError(engineErrorText(caught) ?? 'Could not refresh the engine status')
        timer = setTimeout(poll, 1000)
      }
    }

    timer = setTimeout(poll, 1000)
    return () => {
      active = false
      if (timer) clearTimeout(timer)
    }
  }, [api, open, status])

  const install = async () => {
    if (!api) return
    setBusy('install')
    setError('')
    try {
      setStatus(await api.installEngine())
    } catch (caught) {
      setError(engineErrorText(caught) ?? 'Could not download the agent engine')
    } finally {
      setBusy('')
    }
  }

  const remove = async () => {
    if (!api) return
    setBusy('remove')
    setError('')
    try {
      await api.removeEngine()
      setStatus(await api.engineStatus())
      setConfirmRemove(false)
    } catch (caught) {
      setError(engineErrorText(caught) ?? 'Could not remove the agent engine')
    } finally {
      setBusy('')
    }
  }

  const view = status ? engineView(status) : null
  const actions = status ? engineActions(status) : []
  const installedVersion = view?.installedVersion

  return (
    <>
      <Dialog
        open={open}
        onOpenChange={(next) => {
          if (!busy) onOpenChange(next)
        }}
      >
        <DialogContent className="sm:max-w-xl">
          <DialogHeader>
            <DialogTitle>
              Agent engine
            </DialogTitle>
            <DialogDescription>
              Download, check, remove or re-install the engine used by local cards.
            </DialogDescription>
          </DialogHeader>
          <div className="rounded-lg border p-4">
            <div className="flex flex-wrap items-center gap-2">
              <Badge variant={status?.state === 'failed' ? 'destructive' : 'secondary'}>
                {loading ? 'Checking' : view?.label ?? 'Unavailable'}
              </Badge>
              {installedVersion && (
                <span className="text-sm text-muted-foreground">
                  Version {installedVersion}
                </span>
              )}
            </div>
            <p className="mt-3 text-sm text-muted-foreground">
              {loading
                ? 'Checking the agent engine status…'
                : view?.message ?? 'The engine status is not available.'}
            </p>
            {status && (
              <p className="mt-2 text-sm text-muted-foreground">
                {engineNodeMessage(status.node)}
              </p>
            )}
          </div>
          {error && (
            <Alert variant="destructive">
              <AlertDescription>
                {error}
              </AlertDescription>
            </Alert>
          )}
          <div className="flex flex-wrap justify-end gap-2">
            {actions.includes('remove') && (
              <Button
                variant="destructive"
                disabled={!!busy || loading}
                onClick={() => setConfirmRemove(true)}
              >
                <Trash2 />
                Remove engine
              </Button>
            )}
            {actions.includes('download') && (
              <Button disabled={!!busy || loading} onClick={() => void install()}>
                {busy === 'install' ? (
                  <Loader2 className="animate-spin" />
                ) : (
                  <Download />
                )}
                Download engine
              </Button>
            )}
            {actions.includes('reinstall') && (
              <Button disabled={!!busy || loading} onClick={() => void install()}>
                {busy === 'install' ? (
                  <Loader2 className="animate-spin" />
                ) : (
                  <RefreshCw />
                )}
                Re-install engine
              </Button>
            )}
          </div>
          <DialogFooter>
            <Button
              variant="outline"
              disabled={!!busy}
              onClick={() => onOpenChange(false)}
            >
              Close
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <Dialog
        open={confirmRemove}
        onOpenChange={(next) => {
          if (!busy) setConfirmRemove(next)
        }}
      >
        <DialogContent>
          <DialogHeader>
            <DialogTitle>
              Remove agent engine?
            </DialogTitle>
            <DialogDescription>
              This removes the portable engine and affects local cards. Provider sign-ins are
              kept, and nothing is installed or removed on another device. You can download the
              engine again later.
            </DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button
              variant="outline"
              disabled={!!busy}
              onClick={() => setConfirmRemove(false)}
            >
              Cancel
            </Button>
            <Button
              variant="destructive"
              disabled={!!busy}
              onClick={() => void remove()}
            >
              {busy === 'remove' && <Loader2 className="animate-spin" />}
              Remove engine
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  )
}
