import { useEffect, useMemo, useState } from 'react'
import { Loader2, Square } from 'lucide-react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Card as UiCard,
  CardContent,
  CardFooter,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'

import type { Card as CardData } from '../api/types'
import { formatElapsed } from '../state/elapsed'
import { useApp } from '../state/store'

export function RunnerCard({ card }: { card: CardData }) {
  const api = useApp((state) => state.api)
  const projectId = useApp((state) => state.detail?.project.id)
  const taskGroups = useApp((state) => state.tasks.groups)
  const running = useApp((state) => state.running.shells)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [now, setNow] = useState(() => Date.now())

  const task = useMemo(() => {
    const tasks = taskGroups.flatMap((group) => group.tasks)
    return tasks
      .filter((item) => item.card_id === card.id && (item.state === 'running' || item.state === 'waiting_answer'))
      .sort((a, b) => (b.started_at_ms ?? 0) - (a.started_at_ms ?? 0))[0] ?? null
  }, [card.id, taskGroups])
  const shell = running.find((item) =>
    item.project_id === projectId &&
    item.card_id === card.id &&
    item.source === 'runner',
  ) ?? null
  const waiting = task?.waiting_detail === 'waiting for approval' ||
    shell?.state === 'waiting for approval'
  const state = waiting
    ? 'waiting for approval'
    : task?.state === 'running'
      ? 'running'
      : task?.state ?? 'idle'
  const detail = waiting
    ? 'waiting for approval'
    : task?.waiting_detail ?? task?.title ?? shell?.command ?? 'No command running'
  const started = task?.started_at_ms ?? shell?.started_ms ?? null
  const output = shell?.output_tail ??
    (task?.result && task.result.includes('output_tail')
      ? task.result
      : task?.result ?? task?.error ?? '')

  useEffect(() => {
    if (started === null) return
    const timer = window.setInterval(() => setNow(Date.now()), 1000)
    return () => window.clearInterval(timer)
  }, [started])

  const stop = async () => {
    if (!api || !projectId) return
    setBusy(true)
    setError(null)
    try {
      await api.stopCard(projectId, card.id)
      await useApp.getState().refreshRunning(false, 'after-stop')
      await useApp.getState().refreshTasks()
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : 'Could not stop runner')
    } finally {
      setBusy(false)
    }
  }

  return (
    <UiCard
      data-card={card.id}
      className="relative flex min-h-[212px] w-72 cursor-pointer flex-col"
      onClick={() => useApp.getState().expand(card.id)}
    >
      <CardHeader>
        <CardTitle className="truncate">{card.name}</CardTitle>
        <div className="flex items-center gap-2">
          <Badge variant={waiting ? 'secondary' : state === 'failed' ? 'destructive' : 'outline'}>
            {waiting && <Loader2 className="mr-1 size-3 animate-spin" />}
            {state}
          </Badge>
          <span className="text-xs text-muted-foreground">
            {card.device === 'local' ? 'This machine' : card.device}
          </span>
        </div>
      </CardHeader>
      <CardContent className="flex-1 space-y-2">
        <p className="line-clamp-2 text-sm text-muted-foreground">{detail}</p>
        {started !== null && (
          <p className="text-xs tabular-nums text-muted-foreground">
            {formatElapsed(Math.max(0, now - started))}
          </p>
        )}
        <pre className="max-h-20 min-h-8 overflow-auto whitespace-pre-wrap break-words rounded-md bg-muted/50 p-2 font-mono text-[11px]">
          {output || 'No output'}
        </pre>
        {error && <p role="alert" className="text-xs text-destructive">{error}</p>}
      </CardContent>
      <CardFooter className="justify-end">
        {(state === 'running' || waiting) && (
          <Button
            size="xs"
            variant="outline"
            disabled={busy}
            onClick={(event) => {
              event.stopPropagation()
              void stop()
            }}
          >
            <Square />
            Stop
          </Button>
        )}
      </CardFooter>
    </UiCard>
  )
}
