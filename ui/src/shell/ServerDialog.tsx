import { useEffect, useState } from 'react'
import { Check, Copy, Loader2, Wifi } from 'lucide-react'
import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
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
import { Switch } from '@/components/ui/switch'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/ui/tooltip'
import type { ServerInfo } from '../api/types'
import { useApp } from '../state/store'

type Props = {
  open: boolean
  onOpenChange: (open: boolean) => void
}

const warning =
  'The connection is not encrypted. Anyone who can watch the network can take the access ' +
  'token and run commands on this device through the agents. On an untrusted network, use an ' +
  'SSH port forward.'

export function ServerDialog({ open, onOpenChange }: Props) {
  const api = useApp((state) => state.api)
  const [info, setInfo] = useState<ServerInfo | null>(null)
  const [confirm, setConfirm] = useState(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [copied, setCopied] = useState('')
  const token = sessionStorage.getItem('aic.token') ?? ''

  useEffect(() => {
    if (!open || !api) return
    void api
      .serverInfo()
      .then(setInfo)
      .catch((caught: unknown) => {
        setError(caught instanceof Error ? caught.message : 'Could not load server settings')
      })
  }, [api, open])

  const setLan = async (lan: boolean) => {
    if (!api) return
    setBusy(true)
    setError('')
    try {
      setInfo(await api.setLan(lan))
      setConfirm(false)
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : 'Could not update network access')
      try {
        setInfo(await api.serverInfo())
      } catch {
        // Keep the last known switch state when a retry cannot reach the server.
      }
    } finally {
      setBusy(false)
    }
  }

  const copy = async (url: string) => {
    setError('')
    try {
      await navigator.clipboard.writeText(url)
      setCopied(url)
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : 'Could not copy the address')
    }
  }

  const addresses = (info?.lan_urls ?? []).map(
    (address) => `${address}/?token=${encodeURIComponent(token)}`,
  )

  return (
    <>
      <Dialog
        open={open}
        onOpenChange={(next) => {
          if (!busy) {
            if (!next) setError('')
            onOpenChange(next)
          }
        }}
      >
        <DialogContent className="sm:max-w-2xl">
          <DialogHeader>
            <DialogTitle className="flex items-center gap-2">
              <Wifi />
              Network access
            </DialogTitle>
            <DialogDescription>
              Allow other devices on this network to open the page.
            </DialogDescription>
          </DialogHeader>
          <div className="flex items-center justify-between gap-4 rounded-lg border p-3">
            <Label htmlFor="network-access">
              Let other devices on this network open this page
            </Label>
            <Switch
              id="network-access"
              checked={info?.lan ?? false}
              disabled={busy || !info}
              onCheckedChange={(checked) => {
                if (checked) setConfirm(true)
                else void setLan(false)
              }}
            />
          </div>
          <Alert variant="destructive">
            <AlertTitle>
              Network warning
            </AlertTitle>
            <AlertDescription>
              {warning}
            </AlertDescription>
          </Alert>
          {info?.lan && (
            <div className="space-y-2">
              {addresses.map((address) => (
                <div key={address} className="flex gap-2">
                  <Input readOnly value={address} aria-label="Network address" />
                  <Tooltip>
                    <TooltipTrigger asChild>
                      <Button
                        variant="outline"
                        size="icon"
                        aria-label="Copy network address"
                        onClick={() => void copy(address)}
                      >
                        {copied === address ? <Check /> : <Copy />}
                      </Button>
                    </TooltipTrigger>
                    <TooltipContent>
                      {copied === address ? 'Copied' : 'Copy network address'}
                    </TooltipContent>
                  </Tooltip>
                </div>
              ))}
            </div>
          )}
          {error && (
            <Alert variant="destructive">
              <AlertDescription>
                {error}
              </AlertDescription>
            </Alert>
          )}
          <DialogFooter>
            <Button
              variant="outline"
              disabled={busy}
              onClick={() => onOpenChange(false)}
            >
              Close
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <Dialog
        open={confirm}
        onOpenChange={(next) => {
          if (!busy) setConfirm(next)
        }}
      >
        <DialogContent>
          <DialogHeader>
            <DialogTitle>
              Enable network access?
            </DialogTitle>
            <DialogDescription>
              Other devices on this network will be able to open the page with the access token
              and use the agents.
            </DialogDescription>
          </DialogHeader>
          <Alert variant="destructive">
            <AlertDescription>
              {warning}
            </AlertDescription>
          </Alert>
          <DialogFooter>
            <Button
              variant="outline"
              disabled={busy}
              onClick={() => setConfirm(false)}
            >
              Cancel
            </Button>
            <Button
              variant="destructive"
              disabled={busy}
              onClick={() => void setLan(true)}
            >
              {busy && <Loader2 className="animate-spin" />}
              Enable
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  )
}
