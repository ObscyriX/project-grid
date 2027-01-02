import { useEffect, useState } from 'react'
import { Loader2, Settings } from 'lucide-react'
import { Alert, AlertDescription } from '@/components/ui/alert'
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
import type { Card } from '../api/types'
import { useApp } from '../state/store'
import { THINKING_LEVELS } from '../state/thinking'

type Props = {
  card: Card
  open: boolean
  onOpenChange: (open: boolean) => void
}

export function CardSettingsDialog({ card, open, onOpenChange }: Props) {
  const api = useApp((state) => state.api)
  const detail = useApp((state) => state.detail)
  const status = useApp((state) => state.detail?.status[card.id])
  const [name, setName] = useState(card.name)
  const [device, setDevice] = useState(card.device)
  const [workingDir, setWorkingDir] = useState(card.working_dir ?? '')
  const [tools, setTools] = useState((card.tools ?? []).join(', '))
  const [effort, setEffort] = useState<string | null>(card.thinking ?? null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')

  useEffect(() => {
    if (!open) return
    queueMicrotask(() => {
      setName(card.name)
      setDevice(card.device)
      setWorkingDir(card.working_dir ?? '')
      setTools((card.tools ?? []).join(', '))
      setEffort(card.thinking ?? null)
      setError('')
    })
  }, [card, open])

  const save = async () => {
    if (!api || !detail) return
    setBusy(true)
    setError('')
    try {
      const toolList = tools.split(',').map((tool) => tool.trim()).filter(Boolean)
      const effortChanged = (effort ?? null) !== (card.thinking ?? null)
      await api.updateCard(detail.project.id, card.id, {
        name: name.trim(),
        device,
        working_dir: workingDir.trim() || null,
        tools: toolList.length > 0 ? toolList : null,
      })
      if (effortChanged) {
        await api.setThinking(detail.project.id, card.id, effort ?? null)
      }
      await useApp.getState().refreshDetail()
      onOpenChange(false)
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : 'Could not update the card')
    } finally {
      setBusy(false)
    }
  }

  const agentRunning =
    device !== card.device &&
    (status?.state === 'running' || status?.state === 'idle')

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!busy) onOpenChange(next)
      }}
    >
      <DialogContent>
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <Settings />
            Card settings
          </DialogTitle>
          <DialogDescription>
            Change where this card runs, which tools it may use and its reasoning effort.
          </DialogDescription>
        </DialogHeader>
        <div className="space-y-3">
          <div className="space-y-1">
            <Label htmlFor={`card-name-${card.id}`}>
              Name
            </Label>
            <Input
              id={`card-name-${card.id}`}
              value={name}
              onChange={(event) => setName(event.target.value)}
            />
          </div>
          <div className="space-y-1">
            <Label htmlFor={`card-device-${card.id}`}>
              Device
            </Label>
            <Select value={device} onValueChange={setDevice}>
              <SelectTrigger id={`card-device-${card.id}`} className="w-full">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="local">
                  This machine
                </SelectItem>
                {detail?.project.devices.map((item) => (
                  <SelectItem key={item.id} value={item.id}>
                    {item.id}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
          </div>
          {agentRunning && (
            <Alert>
              <AlertDescription>
                Saving this device will stop the running agent for "{card.name}".
              </AlertDescription>
            </Alert>
          )}
          <div className="space-y-1">
            <Label htmlFor={`card-folder-${card.id}`}>
              Working folder
            </Label>
            <Input
              id={`card-folder-${card.id}`}
              value={workingDir}
              onChange={(event) => setWorkingDir(event.target.value)}
            />
            <p className="text-xs text-muted-foreground">
              Leave empty to use the project's working folder.
            </p>
          </div>
          <div className="space-y-1">
            <Label htmlFor={`card-tools-${card.id}`}>
              Tools
            </Label>
            <Input
              id={`card-tools-${card.id}`}
              value={tools}
              placeholder="read, write, bash"
              onChange={(event) => setTools(event.target.value)}
            />
            <p className="text-xs text-muted-foreground">
              Comma-separated. Leave empty to use the engine's default.
            </p>
          </div>
          <div className="space-y-1">
            <Label htmlFor={`card-thinking-${card.id}`}>
              Reasoning effort
            </Label>
            <Select
              value={effort ?? 'default'}
              onValueChange={(value) =>
                setEffort(value === 'default' ? null : value)
              }
            >
              <SelectTrigger id={`card-thinking-${card.id}`} className="w-full">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                {THINKING_LEVELS.map((item) => (
                  <SelectItem
                    key={item.value ?? 'default'}
                    value={item.value ?? 'default'}
                  >
                    {item.label}
                  </SelectItem>
                ))}
              </SelectContent>
            </Select>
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
            disabled={busy}
            onClick={() => onOpenChange(false)}
          >
            Cancel
          </Button>
          <Button
            disabled={busy || !name.trim()}
            onClick={() => void save()}
          >
            {busy && <Loader2 className="animate-spin" />}
            Save
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
