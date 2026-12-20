import { useState, type ReactNode } from 'react'
import {
  CheckCircle2,
  ChevronDown,
  Circle,
  Loader2,
  Square,
} from 'lucide-react'
import { toast } from 'sonner'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from '@/components/ui/collapsible'
import { ScrollArea } from '@/components/ui/scroll-area'

import type { Assignment, PlanItem } from '../api/types'
import { formatElapsed } from '../state/elapsed'
import { useApp } from '../state/store'

/** How many assignment rows render initially and load per scroll batch. */
const PAGE_SIZE = 25

function statusVariant(status: Assignment['status']): 'secondary' | 'outline' | 'destructive' {
  if (status === 'sent') return 'secondary'
  if (status === 'failed') return 'destructive'
  return 'outline'
}

function Section({ title, count, children }: { title: string; count?: number; children: ReactNode }) {
  const [open, setOpen] = useState(true)
  return (
    <Collapsible open={open} onOpenChange={setOpen}>
      <CollapsibleTrigger asChild>
        <button
          type="button"
          className="flex w-full items-center justify-between gap-2 py-1 text-xs font-medium text-muted-foreground hover:text-foreground"
        >
          <span>
            {title}
            {count !== undefined && count > 0 ? ` (${count})` : ''}
          </span>
          <ChevronDown className={open ? 'size-3.5 rotate-180' : 'size-3.5'} />
        </button>
      </CollapsibleTrigger>
      <CollapsibleContent className="space-y-2 pt-1">{children}</CollapsibleContent>
    </Collapsible>
  )
}

function AssignmentRow({ assignment, onOpen }: { assignment: Assignment; onOpen: () => void }) {
  return (
    <button
      type="button"
      onClick={onOpen}
      className="block w-full rounded-md border p-2 text-left hover:bg-muted/50"
    >
      <span className="flex items-center justify-between gap-2">
        <span className="truncate font-mono text-xs">
          {assignment.lead} → {assignment.worker}
        </span>
        <Badge variant={statusVariant(assignment.status)}>{assignment.status}</Badge>
      </span>
      <span className="mt-1 block truncate text-xs text-muted-foreground">{assignment.task}</span>
    </button>
  )
}

function PlanStateIcon({ state }: { state: PlanItem['state'] }) {
  if (state === 'done') return <CheckCircle2 className="mt-0.5 size-3.5 shrink-0 text-primary" />
  if (state === 'doing') return <Loader2 className="mt-0.5 size-3.5 shrink-0 animate-spin text-primary" />
  return <Circle className="mt-0.5 size-3.5 shrink-0 text-muted-foreground" />
}

function CardPlanGroup({
  cardName,
  done,
  total,
  items,
  onOpen,
}: {
  cardName: string
  done: number
  total: number
  items: PlanItem[]
  onOpen: () => void
}) {
  const [open, setOpen] = useState(true)
  return (
    <Collapsible open={open} onOpenChange={setOpen} className="rounded-md border p-2">
      <div className="flex items-center justify-between gap-2">
        <CollapsibleTrigger asChild>
          <button
            type="button"
            className="flex min-w-0 flex-1 items-center gap-1.5 text-left hover:text-foreground"
          >
            <ChevronDown className={open ? 'size-3.5 shrink-0 rotate-180 text-muted-foreground' : 'size-3.5 shrink-0 text-muted-foreground'} />
            <span className="truncate font-mono text-xs font-medium">{cardName}</span>
          </button>
        </CollapsibleTrigger>
        <button
          type="button"
          onClick={onOpen}
          className="shrink-0 text-xs text-muted-foreground hover:text-foreground"
        >
          {done}/{total}
        </button>
      </div>
      <div className="mt-1.5 h-1 overflow-hidden rounded bg-muted">
        <div
          className="h-full bg-primary"
          style={{ width: `${(done / total) * 100}%` }}
        />
      </div>
      <CollapsibleContent className="mt-2 space-y-1.5">
        {items.map((item, idx) => (
          <div key={idx} className="flex items-start gap-2 text-xs">
            <PlanStateIcon state={item.state} />
            <span
              className={
                item.state === 'done'
                  ? 'text-muted-foreground line-through'
                  : 'text-foreground'
              }
            >
              {item.text}
            </span>
          </div>
        ))}
      </CollapsibleContent>
    </Collapsible>
  )
}

/**
 * Returns the live count of active assignments and running tools across the open project.
 */
export function useActiveTaskCount(): number {
  const detail = useApp((state) => state.detail)
  const views = useApp((state) => state.views)
  const activeAssignments = (detail?.assignments ?? []).filter((a) => a.status === 'sent').length
  let runningTools = 0
  for (const view of Object.values(views)) {
    for (const item of view.items) {
      if (item.kind === 'tool' && item.status === 'running') runningTools += 1
    }
  }
  return activeAssignments + runningTools
}

/**
 * Body of the Tasks tab in the right-side panel: assignments, plans grouped
 * by card (with every todo/doing/done step), and running tools with Stop.
 * Reads directly from the store with zero extra LLM calls.
 */
export function TasksContent() {
  const api = useApp((state) => state.api)
  const detail = useApp((state) => state.detail)
  const views = useApp((state) => state.views)

  const projectId = detail?.project.id ?? null
  const cardName = (id: string) =>
    detail?.project.cards.find((card) => card.id === id)?.name ?? id
  const openCard = (id: string) => useApp.getState().expand(id)

  const [visibleCount, setVisibleCount] = useState(PAGE_SIZE)

  const assignments = detail?.assignments ?? []
  const sortedAssignments = [...assignments].sort((a, b) => {
    const aActive = a.status === 'sent' ? 1 : 0
    const bActive = b.status === 'sent' ? 1 : 0
    if (aActive !== bActive) return bActive - aActive
    if (b.created_ms !== a.created_ms) return b.created_ms - a.created_ms
    return b.id - a.id
  })
  const activeCount = assignments.filter((assignment) => assignment.status === 'sent').length
  const visibleAssignments = sortedAssignments.slice(0, visibleCount)
  const hasMore = sortedAssignments.length > visibleCount

  const plans: { cardId: string; done: number; total: number; items: PlanItem[] }[] = []
  const runningTools: { cardId: string; callId: string; name: string; at_ms: number }[] = []
  for (const [cardId, view] of Object.entries(views)) {
    if (view.plan && view.plan.items.length > 0) {
      plans.push({
        cardId,
        done: view.plan.items.filter((item) => item.state === 'done').length,
        total: view.plan.items.length,
        items: view.plan.items,
      })
    }
    for (const item of view.items) {
      if (item.kind === 'tool' && item.status === 'running') {
        runningTools.push({ cardId, callId: item.call_id, name: item.name, at_ms: item.at_ms })
      }
    }
  }
  plans.sort((a, b) => cardName(a.cardId).localeCompare(cardName(b.cardId)))

  const stop = async (cardId: string) => {
    if (!api || !projectId) return
    try {
      await api.abortCard(projectId, cardId)
      await useApp.getState().refreshDetail()
    } catch (caught) {
      toast.error(caught instanceof Error ? caught.message : 'Could not stop the run')
    }
  }

  const empty =
    assignments.length === 0 && plans.length === 0 && runningTools.length === 0

  return (
    <ScrollArea className="min-h-0 flex-1">
      <div className="space-y-4 px-3 py-3">
        {empty && (
          <p className="text-xs text-muted-foreground">
            No tasks yet. Assignments, plans for every card, and running tools show up here.
          </p>
        )}

        {runningTools.length > 0 && (
          <Section title="Running tools" count={runningTools.length}>
            {runningTools.map((tool) => (
              <div
                key={`${tool.cardId}:${tool.callId}`}
                className="flex items-center justify-between gap-2 rounded-md border p-2"
              >
                <button
                  type="button"
                  onClick={() => openCard(tool.cardId)}
                  className="min-w-0 flex-1 text-left"
                >
                  <span className="block truncate font-mono text-xs">{tool.name}</span>
                  <span className="block truncate text-xs text-muted-foreground">
                    {cardName(tool.cardId)} · {formatElapsed(Date.now() - tool.at_ms)}
                  </span>
                </button>
                <Button size="xs" variant="outline" onClick={() => void stop(tool.cardId)}>
                  <Square />
                  Stop
                </Button>
              </div>
            ))}
          </Section>
        )}

        {plans.length > 0 && (
          <Section title="Plans" count={plans.length}>
            {plans.map((plan) => (
              <CardPlanGroup
                key={plan.cardId}
                cardName={cardName(plan.cardId)}
                done={plan.done}
                total={plan.total}
                items={plan.items}
                onOpen={() => openCard(plan.cardId)}
              />
            ))}
          </Section>
        )}

        {sortedAssignments.length > 0 && (
          <Section title="Assignments" count={activeCount}>
            {visibleAssignments.map((assignment) => (
              <AssignmentRow
                key={assignment.id}
                assignment={assignment}
                onOpen={() => openCard(assignment.worker)}
              />
            ))}
            {hasMore && (
              <Button
                size="xs"
                variant="ghost"
                className="w-full"
                onClick={() => setVisibleCount((count) => count + PAGE_SIZE)}
              >
                Show more ({sortedAssignments.length - visibleCount} older)
              </Button>
            )}
          </Section>
        )}
      </div>
    </ScrollArea>
  )
}
