import { useState } from 'react'
import {
  ChevronDown,
  FileKey2,
  FlaskConical,
  Laptop,
  Loader2,
  Pencil,
  Plus,
  Trash2,
  X,
} from 'lucide-react'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from '@/components/ui/collapsible'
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
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import type { Device } from '../api/types'
import { deviceCheckView, type DeviceCheckState } from '../state/devices'
import { useApp } from '../state/store'

type Props = {
  open: boolean
  onOpenChange: (open: boolean) => void
}

/** The sample shown in the collapsible SSH hint. */
const SSH_CONFIG_HINT = `# ~/.ssh/config
Host build-box
  User dev
  Port 2222
  IdentityFile ~/.ssh/id_ed25519

# Grid connects with BatchMode=yes, so login must never ask:
# the key above (or an ssh-agent entry) has to work without a password.`

export function DevicesDialog({ open, onOpenChange }: Props) {
  const api = useApp((state) => state.api)
  const detail = useApp((state) => state.detail)
  const [name, setName] = useState('')
  const [host, setHost] = useState('')
  const [hostTouched, setHostTouched] = useState(false)
  const [os, setOs] = useState<'linux' | 'windows'>('linux')
  const [engineCommand, setEngineCommand] = useState('')
  const [editingId, setEditingId] = useState<string | null>(null)
  const [checks, setChecks] = useState<Record<string, DeviceCheckState>>({})
  const [busy, setBusy] = useState('')
  const [error, setError] = useState('')
  const [removeId, setRemoveId] = useState<string | null>(null)
  const [hintOpen, setHintOpen] = useState(false)
  const devices = detail?.project.devices ?? []

  const nameValid = /^[A-Za-z0-9_-]+$/.test(name.trim())
  const nameInvalid = name.trim().length > 0 && !nameValid
  const hostValid = host.trim().length > 0
  const hostInvalid = hostTouched && !hostValid

  const resetForm = () => {
    setName('')
    setHost('')
    setHostTouched(false)
    setOs('linux')
    setEngineCommand('')
    setEditingId(null)
  }

  const startEdit = (device: Device) => {
    setEditingId(device.id)
    setName(device.id)
    setHost(device.host)
    setHostTouched(false)
    setOs(device.os === 'windows' ? 'windows' : 'linux')
    setEngineCommand((device.engine_command ?? []).join(' '))
    setError('')
  }

  const test = async (id: string) => {
    if (!api || !detail) return
    setChecks((current) => ({ ...current, [id]: { state: 'checking' } }))
    setError('')
    try {
      const result = await api.checkDevice(detail.project.id, id)
      setChecks((current) => ({
        ...current,
        [id]: result.ok
          ? { state: 'reachable', result: { ...result, ok: true, error: null } }
          : {
              state: 'failed',
              result: {
                ...result,
                ok: false,
                engine: null,
                error: result.error ?? 'The device did not respond',
              },
            },
      }))
    } catch (caught) {
      const message =
        caught instanceof Error ? caught.message : 'The device check failed'
      setError(message)
      setChecks((current) => ({
        ...current,
        [id]: {
          state: 'failed',
          result: { ok: false, engine: null, error: message },
        },
      }))
    }
  }

  const add = async () => {
    if (!api || !detail || !nameValid || !hostValid) return
    setBusy('add')
    setError('')
    try {
      const command = engineCommand.trim().split(/\s+/).filter(Boolean)
      const id = editingId ?? name.trim()
      await api.setDevice(detail.project.id, id, {
        host: host.trim(),
        os,
        engine_command: command.length > 0 ? command : null,
      })
      await useApp.getState().refreshDetail()
      setChecks((current) => {
        const next = { ...current }
        delete next[id]
        return next
      })
      resetForm()
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : 'Could not add the device')
    } finally {
      setBusy('')
    }
  }

  const remove = async (id: string) => {
    if (!api || !detail) return
    setBusy(`remove:${id}`)
    setError('')
    try {
      await api.removeDevice(detail.project.id, id)
      await useApp.getState().refreshDetail()
      setChecks((current) => {
        const next = { ...current }
        delete next[id]
        return next
      })
      if (editingId === id) resetForm()
      setRemoveId(null)
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : 'Could not remove the device')
    } finally {
      setBusy('')
    }
  }

  const canAdd =
    busy !== 'add' &&
    name.trim().length > 0 &&
    nameValid &&
    hostValid
  const addBlockedReason =
    busy === 'add'
      ? 'Saving…'
      : !name.trim()
        ? 'Enter a device name'
        : !nameValid
          ? 'The name may use letters, digits, - and _ only'
          : !hostValid
            ? 'Enter the SSH host'
            : ''

  return (
    <>
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!busy) onOpenChange(next)
      }}
    >
      <DialogContent className="sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>
            Project devices
          </DialogTitle>
          <DialogDescription>
            Choose where this project's cards can run and verify the agent engine.
          </DialogDescription>
        </DialogHeader>
        <div className="space-y-2">
          <p className="text-sm text-muted-foreground">
            Nothing is installed remotely: the engine must already be there, and
            SSH uses passwordless key auth (<code className="font-mono">BatchMode=yes</code>) —
            no password is stored.
          </p>
          <Collapsible open={hintOpen} onOpenChange={setHintOpen}>
            <CollapsibleTrigger asChild>
              <Button
                variant="destructive"
                size="sm"
                className="h-auto gap-2 px-2 text-xs text-muted-foreground"
              >
                <FileKey2 />
                Sample ~/.ssh/config
                <ChevronDown
                  className={hintOpen ? 'size-3.5 rotate-180' : 'size-3.5'}
                />
              </Button>
            </CollapsibleTrigger>
            <CollapsibleContent>
              <pre className="overflow-x-auto rounded-lg border bg-muted/30 p-3 font-mono text-xs text-muted-foreground">
                {SSH_CONFIG_HINT}
              </pre>
            </CollapsibleContent>
          </Collapsible>
        </div>
        <div className="space-y-2">
          {[
            {
              id: 'local',
              host: 'The Grid server runs here',
              os: '',
            },
            ...devices,
          ].map((device) => {
            const check = checks[device.id] ?? { state: 'not-tested' as const }
            const checkView = deviceCheckView(check)
            const usedBy = (detail?.project.cards ?? []).filter(
              (card) => card.device === device.id,
            )
            return (
              <div key={device.id} className="rounded-lg border p-3">
                <div className="flex flex-wrap items-center gap-3">
                  <Laptop className="size-4 shrink-0" />
                  <div className="min-w-32 flex-1">
                    <p className="font-medium">
                      {device.id === 'local' ? 'This machine' : device.id}
                    </p>
                    <p className="text-xs text-muted-foreground">
                      {device.id === 'local'
                        ? device.host
                        : `${device.host} · ${device.os}`}
                      {editingId === device.id ? ' · editing' : ''}
                    </p>
                  </div>
                  <Button
                    variant="outline"
                    size="sm"
                    disabled={checks[device.id]?.state === 'checking' || !!busy}
                    onClick={() => void test(device.id)}
                  >
                    {checks[device.id]?.state === 'checking' ? (
                      <Loader2 className="animate-spin" />
                    ) : (
                      <FlaskConical />
                    )}
                    Test
                  </Button>
                  {device.id !== 'local' && (
                    <>
                      <Button
                        variant="ghost"
                        size="sm"
                        disabled={!!busy}
                        onClick={() => {
                          if (editingId === device.id) resetForm()
                          else startEdit(device)
                        }}
                      >
                        {editingId === device.id ? <X /> : <Pencil />}
                        {editingId === device.id ? 'Cancel' : 'Edit'}
                      </Button>
                      <Button
                        variant="ghost"
                        size="sm"
                        disabled={
                          busy === `remove:${device.id}` || usedBy.length > 0
                        }
                        title={
                          usedBy.length > 0
                            ? `Used by ${usedBy.map((card) => card.name).join(', ')}`
                            : undefined
                        }
                        onClick={() => setRemoveId(device.id)}
                      >
                        {busy === `remove:${device.id}` ? (
                          <Loader2 className="animate-spin" />
                        ) : (
                          <Trash2 />
                        )}
                        Remove
                      </Button>
                    </>
                  )}
                </div>
                <div className="mt-2 flex flex-wrap items-center gap-2 text-xs">
                  <Badge
                    variant={check.state === 'failed' ? 'destructive' : 'secondary'}
                  >
                    {checkView.label}
                  </Badge>
                  <span className="min-w-0 flex-1 text-muted-foreground">
                    {checkView.detail}
                  </span>
                </div>
                {device.id !== 'local' && usedBy.length > 0 && (
                  <p className="mt-2 text-xs text-muted-foreground">
                    Cannot remove: used by {usedBy.map((card) => card.name).join(', ')}.
                  </p>
                )}
              </div>
            )
          })}
        </div>
        <div className="grid gap-3 rounded-lg border p-3 sm:grid-cols-2">
          <div className="space-y-1">
            <Label htmlFor="device-name">
              Name
            </Label>
            <Input
              id="device-name"
              value={name}
              disabled={editingId !== null}
              aria-invalid={nameInvalid}
              onChange={(event) => setName(event.target.value)}
            />
            {nameInvalid && (
              <p className="text-xs text-destructive">
                Letters, digits, - and _ only.
              </p>
            )}
          </div>
          <div className="space-y-1">
            <Label htmlFor="device-host">
              SSH host
            </Label>
            <Input
              id="device-host"
              value={host}
              placeholder="dev@build-box or an alias from ~/.ssh/config"
              aria-invalid={hostInvalid}
              onChange={(event) => setHost(event.target.value)}
              onBlur={() => setHostTouched(true)}
            />
            {hostInvalid && (
              <p className="text-xs text-destructive">
                Enter the SSH host.
              </p>
            )}
          </div>
          <div className="space-y-1">
            <Label>
              System
            </Label>
            <Select value={os} onValueChange={(value) => {
              if (value === 'linux' || value === 'windows') setOs(value)
            }}>
              <SelectTrigger className="w-full">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="linux">
                  Linux
                </SelectItem>
                <SelectItem value="windows">
                  Windows
                </SelectItem>
              </SelectContent>
            </Select>
          </div>
          <div className="space-y-1">
            <Label htmlFor="device-command">
              Engine command (optional)
            </Label>
            <Input
              id="device-command"
              placeholder="Leave empty to use the agent engine on PATH"
              value={engineCommand}
              onChange={(event) => setEngineCommand(event.target.value)}
            />
          </div>
          <div className="flex flex-wrap items-center gap-2 sm:col-span-2 sm:justify-end">
            {editingId !== null && (
              <Button
                variant="outline"
                disabled={busy === 'add'}
                onClick={resetForm}
              >
                Cancel
              </Button>
            )}
            <Button
              variant={canAdd ? 'default' : 'outline'}
              disabled={!canAdd}
              title={!canAdd ? addBlockedReason : undefined}
              onClick={() => void add()}
            >
              {busy === 'add' ? (
                <Loader2 className="animate-spin" />
              ) : editingId !== null ? (
                <Pencil />
              ) : (
                <Plus />
              )}
              {editingId !== null ? 'Save changes' : 'Add device'}
            </Button>
          </div>
        </div>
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
            disabled={!!busy}
            onClick={() => onOpenChange(false)}
          >
            Close
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
    <Dialog
      open={removeId !== null}
      onOpenChange={(next) => {
        if (!busy && !next) setRemoveId(null)
      }}
    >
      <DialogContent className="max-w-md">
        <DialogHeader>
          <DialogTitle>Remove {removeId}?</DialogTitle>
          <DialogDescription>
            This removes the device from this project. Project files and cards
            are kept, but the device will no longer be available to the cards.
          </DialogDescription>
        </DialogHeader>
        {error && (
          <Alert variant="destructive">
            <AlertDescription>{error}</AlertDescription>
          </Alert>
        )}
        <DialogFooter>
          <Button
            variant="outline"
            disabled={!!busy}
            onClick={() => setRemoveId(null)}
          >
            Cancel
          </Button>
          <Button
            variant="destructive"
            disabled={!removeId || !!busy}
            onClick={() => {
              if (removeId) void remove(removeId)
            }}
          >
            {busy.startsWith('remove:') && <Loader2 className="animate-spin" />}
            Remove device
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
    </>
  )
}
