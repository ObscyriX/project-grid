import { useState } from 'react'
import { ChevronDown, Loader2, Square, Wrench } from 'lucide-react'
import { toast } from 'sonner'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from '@/components/ui/collapsible'
import type { ChatItem } from '../state/events'
import { useApp } from '../state/store'

type ToolItem = Extract<ChatItem, { kind: 'tool' }>

/** A concise one-line summary of a tool call's arguments: its command, a path or a url, or nothing. */
export function toolSummary(args: unknown): string {
  if (typeof args === 'string') return oneLine(args)
  if (args !== null && typeof args === 'object') {
    const record = args as Record<string, unknown>
    for (const key of [
      'command',
      'cmd',
      'path',
      'file_path',
      'filePath',
      'url',
      'pattern',
      'query',
    ]) {
      const value = record[key]
      if (typeof value === 'string' && value.trim() !== '') return oneLine(value)
    }
  }
  return ''
}

function oneLine(text: string): string {
  const flat = text.replace(/\s+/g, ' ').trim()
  return flat.length > 60 ? `${flat.slice(0, 60)}…` : flat
}

function ToolRow({ tool, onAbort }: { tool: ToolItem; onAbort: () => void }) {
  // Running tools open so their output so far is visible; finished ones stay collapsed.
  const [open, setOpen] = useState(tool.status === 'running')
  const summary = toolSummary(tool.args)

  return (
    <Collapsible open={open} onOpenChange={setOpen} className="rounded-lg border">
      <CollapsibleTrigger asChild>
        <Button
          variant="ghost"
          className="h-auto w-full justify-start gap-2 p-2"
        >
          <ChevronDown
            className={`size-3.5 shrink-0 text-muted-foreground transition-transform ${
              open ? 'rotate-180' : ''
            }`}
          />
          <span className="min-w-0 truncate font-mono text-xs">
            {tool.name}
          </span>
          {summary && (
            <span className="min-w-0 flex-1 truncate text-left text-xs text-muted-foreground">
              {summary}
            </span>
          )}
          <Badge
            variant={tool.status === 'error' ? 'destructive' : 'outline'}
            className="ml-auto shrink-0"
          >
            {tool.status === 'running' ? (
              <Loader2 className="animate-spin" />
            ) : (
              tool.status
            )}
          </Badge>
        </Button>
      </CollapsibleTrigger>
      <CollapsibleContent className="space-y-2 px-2 pb-2">
        <div className="min-w-0 max-h-40 overflow-auto rounded-md border bg-muted/30 p-2">
          <pre className="whitespace-pre-wrap break-words font-mono text-xs text-muted-foreground">
            {JSON.stringify(tool.args, null, 2)}
          </pre>
        </div>
        {tool.output && (
          <div className="min-w-0 max-h-48 overflow-auto rounded-md border p-2">
            <pre className="whitespace-pre-wrap break-words font-mono text-xs">
              {tool.output}
            </pre>
          </div>
        )}
        {tool.status === 'running' && (
          <Button
            size="xs"
            variant="outline"
            onClick={() => void onAbort()}
          >
            <Square />
            Stop
          </Button>
        )}
      </CollapsibleContent>
    </Collapsible>
  )
}

export function ActivityPanel({ cardId }: { cardId: string }) {
  const api = useApp((state) => state.api)
  const projectId = useApp((state) => state.detail?.project.id)
  const view = useApp((state) => state.views[cardId])
  const [open, setOpen] = useState(true)
  const tools = [...(view?.items ?? [])]
    .filter((item) => item.kind === 'tool')
    .reverse()
  if (tools.length === 0) return null

  const abort = async () => {
    if (!api || !projectId) return
    try {
      await api.abortCard(projectId, cardId)
      await useApp.getState().refreshDetail()
    } catch (caught) {
      toast.error(
        caught instanceof Error ? caught.message : 'Could not stop the run',
      )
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
                <Wrench className="size-4" />
                Activity
              </CardTitle>
              <ChevronDown className={open ? 'rotate-180' : ''} />
            </Button>
          </CollapsibleTrigger>
        </CardHeader>
        <CollapsibleContent>
          <CardContent className="space-y-3">
            {tools.map((tool) => (
              <ToolRow key={tool.id} tool={tool} onAbort={() => void abort()} />
            ))}
          </CardContent>
        </CollapsibleContent>
      </Collapsible>
    </Card>
  )
}