import { useCallback, useEffect, useState } from 'react'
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
import { Label } from '@/components/ui/label'
import { ScrollArea } from '@/components/ui/scroll-area'
import { Textarea } from '@/components/ui/textarea'
import type { Card } from '../api/types'
import { useApp } from '../state/store'
import { PromptsDialog } from './PromptsDialog'

type Props = {
  card: Card
  open: boolean
  onOpenChange: (open: boolean) => void
}

export function PromptDialog({ card, open, onOpenChange }: Props) {
  const api = useApp((state) => state.api)
  const projectId = useApp((state) => state.detail?.project.id)
  const [prompt, setPrompt] = useState('')
  const [savedPrompt, setSavedPrompt] = useState('')
  const [systemPrompt, setSystemPrompt] = useState('')
  const [loadError, setLoadError] = useState('')
  const [saveError, setSaveError] = useState('')
  const [loading, setLoading] = useState(false)
  const [busy, setBusy] = useState(false)
  const [projectPromptsOpen, setProjectPromptsOpen] = useState(false)

  const load = useCallback(async () => {
    if (!api || !projectId) return
    setLoading(true)
    setLoadError('')
    setSaveError('')
    try {
      const [own, full] = await Promise.all([
      api.cardFile(projectId, card.id, 'prompt'),
      api.systemPrompt(projectId, card.id),
      ])
      setPrompt(own)
      setSavedPrompt(own)
      setSystemPrompt(full)
    } catch (caught) {
      setLoadError(
        caught instanceof Error ? caught.message : 'Could not load prompts',
      )
    } finally {
      setLoading(false)
    }
  }, [api, card.id, projectId])

  useEffect(() => {
    if (open) queueMicrotask(() => void load())
  }, [load, open])

  const save = async () => {
    if (!api || !projectId) return
    setBusy(true)
    setSaveError('')
    try {
      await api.setPrompt(projectId, card.id, prompt)
      await useApp.getState().refreshDetail()
      setSavedPrompt(prompt)
      onOpenChange(false)
    } catch (caught) {
      setSaveError(caught instanceof Error ? caught.message : 'The request failed')
    } finally {
      setBusy(false)
    }
  }

  const closePrompt = (next: boolean) => {
    if (next) {
      onOpenChange(true)
      return
    }
    if (busy) return
    if (prompt !== savedPrompt) {
      if (!window.confirm('Close with unsaved card prompt edits? Unsaved edits will be discarded.')) {
        return
      }
    }
    onOpenChange(false)
  }

  const openProjectPrompts = () => {
    if (!projectId) return
    if (busy) return
    if (prompt !== savedPrompt) {
      if (!window.confirm('Close with unsaved card prompt edits? Unsaved edits will be discarded.')) {
        return
      }
    }
    onOpenChange(false)
    setProjectPromptsOpen(true)
  }

  return (
    <>
    <Dialog open={open} onOpenChange={closePrompt}>
      <DialogContent showCloseButton={!busy} className="sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>
            Card prompt
          </DialogTitle>
          <DialogDescription>
            Customize this card's own prompt. The engine's own prompt is always sent first and cannot be shown.
          </DialogDescription>
        </DialogHeader>
        <div className="space-y-3">
          <div className="space-y-1">
            <Label htmlFor={`prompt-${card.id}`}>
              Card prompt
            </Label>
            <Textarea
              id={`prompt-${card.id}`}
              className="min-h-32 font-mono"
              value={prompt}
              disabled={loading}
              onChange={(event) => setPrompt(event.target.value)}
              placeholder={loading ? 'Loading card prompt…' : 'No card-specific prompt yet'}
            />
          </div>
          <div className="space-y-1">
            <Label>
              Full text added after the engine's own prompt
            </Label>
            <ScrollArea className="h-44 rounded-lg border p-3">
              {loading ? (
                <p className="text-xs text-muted-foreground">
                  Loading the full prompt…
                </p>
              ) : (
                <pre className="whitespace-pre-wrap break-words font-mono text-xs">
                  {systemPrompt || 'No full prompt is available yet.'}
                </pre>
              )}
            </ScrollArea>
          </div>
          {projectId && (
            <Button
              type="button"
              variant="link"
              size="sm"
              className="h-auto px-0"
              onClick={openProjectPrompts}
            >
              Project prompts
            </Button>
          )}
        </div>
        {loadError && (
          <Alert variant="destructive">
            <AlertDescription className="space-y-2">
              <p>{loadError}</p>
              <Button size="xs" variant="outline" onClick={() => void load()}>
                Retry
              </Button>
            </AlertDescription>
          </Alert>
        )}
        {saveError && (
          <Alert variant="destructive">
            <AlertDescription>{saveError}</AlertDescription>
          </Alert>
        )}
        <DialogFooter>
          <Button
            variant="outline"
            disabled={busy}
            onClick={() => closePrompt(false)}
          >
            Cancel
          </Button>
          <Button disabled={busy || loading} onClick={() => void save()}>
            {busy && <Loader2 className="animate-spin" />}
            Save
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
    <PromptsDialog
      open={projectPromptsOpen}
      onOpenChange={setProjectPromptsOpen}
      project={projectId}
    />
    </>
  )
}
