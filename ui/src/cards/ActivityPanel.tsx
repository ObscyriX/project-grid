import { useState } from 'react'
import { ChevronDown, Copy, Loader2, Square, Wrench } from 'lucide-react'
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

function lineClass(line: string): string {
  if (line.startsWith('+++') || line.startsWith('---') || line.startsWith('@@')) {
    return 'text-primary font-medium'
  }
  if (line.startsWith('+') && !line.startsWith('+++')) return 'text-emerald-400'
  if (line.startsWith('-') && !line.startsWith('---')) return 'text-rose-400'
  if (/\b(FAILED|ERROR|error:|panic|panicked)\b/.test(line)) return 'text-rose-400'
  if (/\.\.\. ok$|\bPASS\b|\bpassed\b/.test(line)) return 'text-emerald-400'
  return ''
}

function HighlightedOutput({ text }: { text: string }) {
  const lines = text.split('\n')
  return (
    <pre className="whitespace-pre-wrap break-words font-mono text-xs">
      {lines.map((line, idx) => (
        <span key={idx} className={`block ${lineClass(line)}`}>
          {line || ' '}
        </span>
      ))}
    </pre>
  )
}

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

/** The full command (or the pretty JSON arguments) shown when a row is expanded. */
function fullCall(args: unknown): { label: string; text: string } {
  if (typeof args === 'string') return { label: 'Command', text: args }
  if (args !== null && typeof args === 'object') {
    const record = args as Record<string, unknown>
    for (const key of ['command', 'cmd']) {
      const value = record[key]
      if (typeof value === 'string') return { label: 'Command', text: value }
    }
  }
  try {
    return { label: 'Arguments', text: JSON.stringify(args, null, 2) }
  } catch {
    return { label: 'Arguments', text: String(args) }
  }
}

async function copyText(text: string, label: string): Promise<void> {
  try {
    if (!navigator.clipboard?.writeText) throw new Error('Clipboard is not available')
    await navigator.clipboard.writeText(text)
    toast.success(`${label} copied`)
  } catch {
    toast.error(`Could not copy ${label.toLowerCase()}`)
  }
}

function ToolRow({ tool, onAbort }: { tool: ToolItem; onAbort: () => void }) {
  const [open, setOpen] = useState(false)
  const summary = toolSummary(tool.args)
  const call = fullCall(tool.args)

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
          <span className="min-w-0 flex-1 truncate text-left font-mono text-xs">
            <span>{tool.name}</span>
            {summary && (
              <span className="text-muted-foreground">
                : {summary}
              </span>
            )}
          </span>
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
        <div className="space-y-1">
          <div className="flex items-center justify-between gap-2">
            <span className="text-[11px] font-medium uppercase tracking-wide text-muted-foreground">
              {call.label}
            </span>
            <Button
              size="xs"
              variant="ghost"
              onClick={() => void copyText(call.text, call.label)}
            >
              <Copy />
              Copy
            </Button>
          </div>
          <div className="min-w-0 max-h-40 overflow-auto rounded-md border bg-muted/30 p-2">
            <pre className="whitespace-pre-wrap break-words font-mono text-xs text-muted-foreground">
              {call.text}
            </pre>
          </div>
        </div>
        {tool.output && (
          <div className="space-y-1">
            <div className="flex items-center justify-between gap-2">
              <span className="text-[11px] font-medium uppercase tracking-wide text-muted-foreground">
                Output
              </span>
              <Button
                size="xs"
                variant="ghost"
                onClick={() => void copyText(tool.output, 'Output')}
              >
                <Copy />
                Copy
              </Button>
            </div>
            <div className="min-w-0 max-h-48 overflow-auto rounded-md border p-2">
              <HighlightedOutput text={tool.output} />
            </div>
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
  // Closed by default; the detailed list is only mounted after it is opened once.
  const [open, setOpen] = useState(false)
  const [loaded, setLoaded] = useState(false)
  const tools = [...(view?.items ?? [])]
    .filter((item) => item.kind === 'tool')
    .reverse()
  if (tools.length === 0) return null

  const runningTools = tools.filter((tool) => tool.status === 'running')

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
      <Collapsible
        open={open}
        onOpenChange={(next) => {
          setOpen(next)
          if (next) setLoaded(true)
        }}
      >
        <CardHeader>
          <CollapsibleTrigger asChild>
            <Button
              variant="ghost"
              className="h-auto w-full justify-between p-0"
            >
              <CardTitle className="flex items-center gap-2">
                <Wrench className="size-4" />
                Activity
                {runningTools.length > 0 && (
                  <Badge variant="secondary">
                    {runningTools.length} running
                  </Badge>
                )}
              </CardTitle>
              <ChevronDown className={open ? 'rotate-180' : ''} />
            </Button>
          </CollapsibleTrigger>
        </CardHeader>
        <CollapsibleContent>
          {loaded && (
            <CardContent className="space-y-2">
              {tools.map((tool) => (
                <ToolRow key={tool.id} tool={tool} onAbort={() => void abort()} />
              ))}
            </CardContent>
          )}
        </CollapsibleContent>
      </Collapsible>
      {!open && runningTools.length > 0 && (
        <CardContent className="space-y-2 pt-0">
          {runningTools.map((tool) => {
            const summary = toolSummary(tool.args)
            return (
              <div
                key={tool.id}
                className="flex items-center gap-2 rounded-md border px-2 py-1.5"
              >
                <Loader2 className="size-3.5 shrink-0 animate-spin text-primary" />
                <span className="min-w-0 flex-1 truncate font-mono text-xs">
                  <span>{tool.name}</span>
                  {summary && (
                    <span className="text-muted-foreground">
                      : {summary}
                    </span>
                  )}
                </span>
                <Button
                  size="xs"
                  variant="outline"
                  onClick={() => void abort()}
                >
                  <Square />
                  Stop
                </Button>
              </div>
            )
          })}
        </CardContent>
      )}
    </Card>
  )
}
