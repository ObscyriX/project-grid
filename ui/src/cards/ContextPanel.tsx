import { useCallback, useEffect, useState } from 'react'
import { BookmarkPlus, ChevronDown, FileText, Globe } from 'lucide-react'
import { toast } from 'sonner'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from '@/components/ui/collapsible'
import { ScrollArea } from '@/components/ui/scroll-area'
import { Textarea } from '@/components/ui/textarea'

import type { CardFileName } from '../api/types'
import { useApp } from '../state/store'

type Tab = 'memory' | CardFileName

const TABS: { key: Tab; label: string }[] = [
  { key: 'notes', label: 'Notes' },
  { key: 'notes-detail', label: 'Detail' },
  { key: 'plan', label: 'Plan' },
  { key: 'memory', label: 'Shared memory' },
]

/**
 * Viewer for a card's own context files (`notes.md`, `notes-detail.md`, `plan.md`)
 * and the project's shared `memory.md`, plus a "Save to context" promote form.
 */
export function ContextPanel({ cardId }: { cardId: string }) {
  const api = useApp((state) => state.api)
  const projectId = useApp((state) => state.detail?.project.id ?? null)
  const [tab, setTab] = useState<Tab>('notes')
  const [text, setText] = useState('')
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState('')
  const [snippet, setSnippet] = useState('')
  const [saving, setSaving] = useState(false)
  const [open, setOpen] = useState(true)

  const load = useCallback(async () => {
    if (!api || !projectId) return
    setLoading(true)
    setError('')
    try {
      const next =
        tab === 'memory'
          ? await api.projectMemory(projectId)
          : await api.cardFile(projectId, cardId, tab)
      setText(next)
    } catch (caught) {
      setText('')
      setError(
        caught instanceof Error
          ? caught.message
          : `Could not load ${TABS.find((item) => item.key === tab)?.label.toLowerCase()}`,
      )
    } finally {
      setLoading(false)
    }
  }, [api, cardId, projectId, tab])

  useEffect(() => {
    queueMicrotask(() => void load())
  }, [load])

  const promote = async () => {
    if (!api || !projectId || !snippet.trim()) return
    setSaving(true)
    try {
      const updated = await api.promoteMemory(projectId, snippet.trim(), cardId)
      setSnippet('')
      if (tab === 'memory') setText(updated)
      toast.success('Saved to shared project memory')
    } catch (caught) {
      toast.error(caught instanceof Error ? caught.message : 'Could not save context')
    } finally {
      setSaving(false)
    }
  }

  return (
    <Card size="sm">
      <Collapsible open={open} onOpenChange={setOpen}>
        <CardHeader>
          <CollapsibleTrigger asChild>
            <Button
              variant="ghost"
              className="h-auto w-full justify-between p-0"
            >
              <CardTitle className="flex items-center gap-2">
                <FileText className="size-4" />
                Context
              </CardTitle>
              <ChevronDown className={open ? 'rotate-180' : ''} />
            </Button>
          </CollapsibleTrigger>
        </CardHeader>
        <CollapsibleContent>
          <CardContent className="space-y-2">
            <div className="grid grid-cols-2 gap-1 border-b pb-2">
              {TABS.map((entry) => (
                <Button
                  key={entry.key}
                  size="xs"
                  variant={tab === entry.key ? 'secondary' : 'ghost'}
                  className="justify-start"
                  onClick={() => setTab(entry.key)}
                >
                  {entry.key === 'memory' ? (
                    <Globe className="size-3" />
                  ) : (
                    <FileText className="size-3" />
                  )}
                  {entry.label}
                </Button>
              ))}
            </div>

            <ScrollArea className="h-52 rounded-md border bg-muted/20 p-2">
              {loading ? (
                <p className="text-xs text-muted-foreground">
                  Loading {TABS.find((item) => item.key === tab)?.label.toLowerCase()}…
                </p>
              ) : error ? (
                <Alert variant="destructive">
                  <AlertDescription className="space-y-2">
                    <p>{error}</p>
                    <Button size="xs" variant="outline" onClick={() => void load()}>
                      Retry
                    </Button>
                  </AlertDescription>
                </Alert>
              ) : text.trim() ? (
                <pre className="whitespace-pre-wrap break-words font-mono text-xs">
                  {text}
                </pre>
              ) : (
                <p className="text-xs text-muted-foreground">
                  No {tab === 'memory' ? 'shared memory' : TABS.find((item) => item.key === tab)?.label.toLowerCase()} saved yet.
                </p>
              )}
            </ScrollArea>

            <div className="space-y-1.5 border-t pt-2">
              <Textarea
                value={snippet}
                onChange={(event) => setSnippet(event.target.value)}
                placeholder="Paste a key finding to save to shared project memory…"
                className="min-h-16 text-xs"
              />
              <Button
                size="xs"
                disabled={saving || !snippet.trim()}
                onClick={() => void promote()}
              >
                <BookmarkPlus className="size-3.5" />
                Save to context
              </Button>
            </div>
          </CardContent>
        </CollapsibleContent>
      </Collapsible>
    </Card>
  )
}
