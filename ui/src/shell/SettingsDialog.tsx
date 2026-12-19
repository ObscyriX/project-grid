import { useEffect, useState } from 'react'
import { Loader2 } from 'lucide-react'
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
import { Switch } from '@/components/ui/switch'
import { useApp } from '../state/store'

type Props = {
  open: boolean
  onOpenChange: (open: boolean) => void
}

export function SettingsDialog({ open, onOpenChange }: Props) {
  const api = useApp((state) => state.api)
  const project = useApp((state) => state.detail?.project)
  const [name, setName] = useState('')
  const [group, setGroup] = useState('')
  const [workingDir, setWorkingDir] = useState('')
  const [remote, setRemote] = useState('')
  const [leadCanAdd, setLeadCanAdd] = useState(false)
  const [maxCards, setMaxCards] = useState(0)
  const [maxRunning, setMaxRunning] = useState(0)
  const [recommended, setRecommended] = useState<{
    max_cards: number
    max_running: number
  } | null>(null)
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)

  useEffect(() => {
    if (!open || !project || !api) return
    setName(project.name)
    setGroup(project.group ?? '')
    setWorkingDir(project.working_dir ?? '')
    setRemote(project.remote ?? '')
    setLeadCanAdd(project.lead_can_add_cards)
    setMaxCards(project.limits.max_cards)
    setMaxRunning(project.limits.max_running)
    setError('')
    void api
      .recommendedLimits()
      .then(setRecommended)
      .catch((caught: unknown) => {
        setError(
          caught instanceof Error
            ? caught.message
            : 'Could not load recommended limits',
        )
      })
  }, [api, open, project])

  const save = async () => {
    if (!api || !project) return
    setBusy(true)
    setError('')
    try {
      await api.updateProject(project.id, {
        name: name.trim(),
        group: group.trim() || null,
        working_dir: workingDir.trim() || null,
        remote: remote.trim() || null,
        lead_can_add_cards: leadCanAdd,
        limits: { max_cards: maxCards, max_running: maxRunning },
      })
      await useApp.getState().refreshDetail()
      onOpenChange(false)
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : 'The request failed')
    } finally {
      setBusy(false)
    }
  }

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!busy) onOpenChange(next)
      }}
    >
      <DialogContent>
        <DialogHeader>
          <DialogTitle>
            Project settings
          </DialogTitle>
          <DialogDescription>
            Change how this project and its cards run.
          </DialogDescription>
        </DialogHeader>
        {!project ? (
          <p className="text-muted-foreground">
            Open a project first.
          </p>
        ) : (
          <div className="space-y-3">
            <div className="space-y-1">
              <Label htmlFor="settings-name">
                Name
              </Label>
              <Input
                id="settings-name"
                value={name}
                onChange={(event) => setName(event.target.value)}
              />
            </div>
            <div className="space-y-1">
              <Label htmlFor="settings-group">
                Group
              </Label>
              <Input
                id="settings-group"
                value={group}
                onChange={(event) => setGroup(event.target.value)}
              />
            </div>
            <div className="space-y-1">
              <Label htmlFor="settings-dir">
                Working folder
              </Label>
              <Input
                id="settings-dir"
                value={workingDir}
                onChange={(event) => setWorkingDir(event.target.value)}
              />
            </div>
            <div className="space-y-1">
              <Label htmlFor="settings-remote">
                Remote
              </Label>
              <Input
                id="settings-remote"
                value={remote}
                onChange={(event) => setRemote(event.target.value)}
              />
            </div>
            <div className="grid grid-cols-2 gap-3">
              <div className="space-y-1">
                <Label htmlFor="max-cards">
                  Maximum cards
                </Label>
                <Input
                  id="max-cards"
                  type="number"
                  min={1}
                  value={maxCards}
                  onChange={(event) => {
                    setMaxCards(event.target.valueAsNumber)
                  }}
                />
                <p className="text-xs text-muted-foreground">
                  Recommended: {recommended?.max_cards ?? '…'}
                </p>
              </div>
              <div className="space-y-1">
                <Label htmlFor="max-running">
                  Maximum running
                </Label>
                <Input
                  id="max-running"
                  type="number"
                  min={1}
                  value={maxRunning}
                  onChange={(event) => {
                    setMaxRunning(event.target.valueAsNumber)
                  }}
                />
                <p className="text-xs text-muted-foreground">
                  Recommended: {recommended?.max_running ?? '…'}
                </p>
              </div>
            </div>
            <div className="flex items-center justify-between">
              <Label htmlFor="lead-add">
                Lead may add cards
              </Label>
              <Switch
                id="lead-add"
                checked={leadCanAdd}
                onCheckedChange={setLeadCanAdd}
              />
            </div>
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
            onClick={() => onOpenChange(false)}
            disabled={busy}
          >
            Cancel
          </Button>
          <Button
            onClick={() => void save()}
            disabled={
              busy ||
              !project ||
              !name.trim() ||
              !Number.isFinite(maxCards) ||
              maxCards < 1 ||
              !Number.isFinite(maxRunning) ||
              maxRunning < 1
            }
          >
            {busy && <Loader2 className="animate-spin" />}
            Save
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
