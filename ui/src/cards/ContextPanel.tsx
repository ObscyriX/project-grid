import { useCallback, useEffect, useState } from 'react'
import { BookmarkPlus, FileText, Globe } from 'lucide-react'
import { toast } from 'sonner'
import { Button } from '@/components/ui/button'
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
  const [snippet, setSnippet] = useState('')
  const [saving, setSaving] = useState(false)

  const load = useCallback(async () => {
    if (!api || !projectId) return
    setLoading(true)
    try {
      const next =
        tab === 'memory'
          ? await api.projectMemory(projectId)
          : await api.cardFile(projectId, cardId, tab)
      setText(next)
    } catch {
      setText('')
    } finally {
      setLoading(false)
    }
  }, [api, cardId, projectId, tab])

  useEffect(() => {
    void load()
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
    <div className="flex h-full min-h-0 flex-col gap-2">
      <div className="flex flex-wrap gap-1 border-b pb-2">
        {TABS.map((entry) => (
          <Button
            key={entry.key}
            size="xs"
            variant={tab === entry.key ? 'secondary' : 'ghost'}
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

      <ScrollArea className="min-h-0 flex-1 rounded-md border bg-muted/20 p-2">
        {loading ? (
          <p className="text-xs text-muted-foreground">Loading…</p>
        ) : text.trim() ? (
          <pre className="whitespace-pre-wrap break-words font-mono text-xs">{text}</pre>
        ) : (
          <p className="text-xs text-muted-foreground">Nothing saved here yet.</p>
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
    </div>
  )
}
