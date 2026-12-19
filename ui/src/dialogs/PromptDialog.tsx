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
import { Label } from '@/components/ui/label'
import { ScrollArea } from '@/components/ui/scroll-area'
import { Switch } from '@/components/ui/switch'
import { Textarea } from '@/components/ui/textarea'
import type { Card } from '../api/types'
import { useApp } from '../state/store'

type Props = {
  card: Card
  open: boolean
  onOpenChange: (open: boolean) => void
}

export function PromptDialog({ card, open, onOpenChange }: Props) {
  const api = useApp((state) => state.api)
  const projectId = useApp((state) => state.detail?.project.id)
  const [prompt, setPrompt] = useState('')
  const [systemPrompt, setSystemPrompt] = useState('')
  const [replace, setReplace] = useState(card.replace_system_prompt)
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)

  useEffect(() => {
    if (!open || !api || !projectId) return
    setError('')
    setReplace(card.replace_system_prompt)
    void Promise.all([
      api.cardFile(projectId, card.id, 'prompt'),
      api.systemPrompt(projectId, card.id),
    ])
      .then(([own, full]) => {
        setPrompt(own)
        setSystemPrompt(full)
      })
      .catch((caught: unknown) => {
        setError(
          caught instanceof Error ? caught.message : 'Could not load prompts',
        )
      })
  }, [api, card, open, projectId])

  const save = async () => {
    if (!api || !projectId) return
    setBusy(true)
    setError('')
    try {
      await api.setPrompt(projectId, card.id, prompt)
      await api.updateCard(projectId, card.id, {
        replace_system_prompt: replace,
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
      <DialogContent className="sm:max-w-2xl">
        <DialogHeader>
          <DialogTitle>
            System prompt
          </DialogTitle>
          <DialogDescription>
            Customize this card's instructions without changing other cards.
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
              onChange={(event) => setPrompt(event.target.value)}
            />
          </div>
          <div className="flex items-center justify-between gap-4">
            <Label htmlFor={`replace-${card.id}`}>
              Replace the engine's prompt
            </Label>
            <Switch
              id={`replace-${card.id}`}
              checked={replace}
              onCheckedChange={setReplace}
            />
          </div>
          <div className="space-y-1">
            <Label>
              Full prompt sent to the agent
            </Label>
            <ScrollArea className="h-44 rounded-lg border p-3">
              <pre className="whitespace-pre-wrap font-mono text-xs">
                {systemPrompt}
              </pre>
            </ScrollArea>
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
          <Button disabled={busy} onClick={() => void save()}>
            {busy && <Loader2 className="animate-spin" />}
            Save
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}
