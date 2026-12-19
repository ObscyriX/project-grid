import { useState } from 'react'
import { FlaskConical, Laptop, Loader2, Plus, Trash2 } from 'lucide-react'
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
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import type { DeviceCheck } from '../api/types'
import { useApp } from '../state/store'

type Props = {
  open: boolean
  onOpenChange: (open: boolean) => void
}

type CheckState =
  | { state: 'checking' }
  | { state: 'done'; result: DeviceCheck }

export function DevicesDialog({ open, onOpenChange }: Props) {
  const api = useApp((state) => state.api)
  const detail = useApp((state) => state.detail)
  const [name, setName] = useState('')
  const [host, setHost] = useState('')
  const [os, setOs] = useState<'linux' | 'windows'>('linux')
  const [engineCommand, setEngineCommand] = useState('')
  const [checks, setChecks] = useState<Record<string, CheckState>>({})
  const [busy, setBusy] = useState('')
  const [error, setError] = useState('')
  const devices = detail?.project.devices ?? []

  const test = async (id: string) => {
    if (!api || !detail) return
    setChecks((current) => ({ ...current, [id]: { state: 'checking' } }))
    setError('')
    try {
      const result = await api.checkDevice(detail.project.id, id)
      setChecks((current) => ({ ...current, [id]: { state: 'done', result } }))
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : 'The device check failed')
      setChecks((current) => ({
        ...current,
        [id]: {
          state: 'done',
          result: {
            ok: false,
            engine: null,
            error: caught instanceof Error ? caught.message : 'The device check failed',
          },
        },
      }))
    }
  }

  const add = async () => {
    if (!api || !detail) return
    setBusy('add')
    setError('')
    try {
      const command = engineCommand.trim().split(/\s+/).filter(Boolean)
      await api.setDevice(detail.project.id, name.trim(), {
        host: host.trim(),
        os,
        engine_command: command.length > 0 ? command : null,
      })
      await useApp.getState().refreshDetail()
      setName('')
      setHost('')
      setEngineCommand('')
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
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : 'Could not remove the device')
    } finally {
      setBusy('')
    }
  }

  const checkText = (id: string) => {
    const check = checks[id]
    if (!check || check.state === 'checking') return null
    return check.result.ok
      ? check.result.engine ?? 'Engine responded'
      : check.result.error ?? 'The engine did not respond'
  }

  const checkSucceeded = (id: string) => {
    const check = checks[id]
    return check?.state === 'done' && check.result.ok
  }

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!busy) onOpenChange(next)
      }}
    >
      <DialogContent className="sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>
            Devices
          </DialogTitle>
          <DialogDescription>
            Choose where this project's cards can run and verify each engine.
          </DialogDescription>
        </DialogHeader>
        <p className="text-sm text-muted-foreground">
          Nothing is installed remotely: the engine must already be there, and SSH must log in
          without asking.
        </p>
        <div className="space-y-2">
          {[
            {
              id: 'local',
              host: 'Where the core runs',
              os: '',
            },
            ...devices,
          ].map((device) => (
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
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    disabled={busy === `remove:${device.id}`}
                    onClick={() => void remove(device.id)}
                  >
                    {busy === `remove:${device.id}` ? (
                      <Loader2 className="animate-spin" />
                    ) : (
                      <Trash2 />
                    )}
                    <span className="sr-only">
                      Remove {device.id}
                    </span>
                  </Button>
                )}
              </div>
              {checkText(device.id) && (
                <Badge
                  className="mt-3 whitespace-normal"
                  variant={checkSucceeded(device.id)
                      ? 'secondary'
                      : 'destructive'}
                >
                  {checkText(device.id)}
                </Badge>
              )}
            </div>
          ))}
        </div>
        <div className="grid gap-3 rounded-lg border p-3 sm:grid-cols-2">
          <div className="space-y-1">
            <Label htmlFor="device-name">
              Name
            </Label>
            <Input
              id="device-name"
              value={name}
              onChange={(event) => setName(event.target.value)}
            />
            <p className="text-xs text-muted-foreground">
              Letters, digits, - and _ only.
            </p>
          </div>
          <div className="space-y-1">
            <Label htmlFor="device-host">
              SSH host
            </Label>
            <Input
              id="device-host"
              value={host}
              onChange={(event) => setHost(event.target.value)}
            />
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
              placeholder="pi --flag"
              value={engineCommand}
              onChange={(event) => setEngineCommand(event.target.value)}
            />
          </div>
          <Button
            className="sm:col-span-2 sm:justify-self-end"
            disabled={
              busy === 'add' ||
              !name.trim() ||
              !/^[A-Za-z0-9_-]+$/.test(name.trim()) ||
              !host.trim()
            }
            onClick={() => void add()}
          >
            {busy === 'add' ? <Loader2 className="animate-spin" /> : <Plus />}
            Add device
          </Button>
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
  )
}
