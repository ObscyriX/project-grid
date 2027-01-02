import { useCallback, useEffect, useRef, useState } from 'react'
import type { ReactNode } from 'react'
import {
  AlertTriangle,
  Check,
  ChevronDown,
  Circle,
  Loader2,
  ListTodo,
  X,
} from 'lucide-react'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from '@/components/ui/collapsible'
import type { Plan } from '../api/types'
import { useApp } from '../state/store'

type TaskState = 'pending' | 'running' | 'done' | 'failed' | 'needs_review'

function normalizeState(raw: string): TaskState {
  const value = raw.trim().toLowerCase().replace(/[\s-]+/g, '_')
  if (value === 'done' || value === 'completed') return 'done'
  if (value === 'doing' || value === 'running' || value === 'in_progress') {
    return 'running'
  }
  if (value === 'failed' || value === 'error') return 'failed'
  if (
    value === 'needs_review' ||
    value === 'review' ||
    value === 'needs_review_required' ||
    value === 'awaiting_review'
  ) {
    return 'needs_review'
  }
  return 'pending'
}

function assignmentState(status: string): TaskState {
  if (status === 'sent') return 'running'
  if (status === 'reported') return 'done'
  if (status === 'failed') return 'failed'
  return normalizeState(status)
}

const STATE_STYLES: Record<
  TaskState,
  { label: string; className: string; icon: ReactNode }
> = {
  pending: {
    label: 'Pending',
    className: 'text-muted-foreground',
    icon: <Circle className="size-3.5" />,
  },
  running: {
    label: 'Running',
    className: 'text-primary',
    icon: <Loader2 className="size-3.5 animate-spin" />,
  },
  done: {
    label: 'Done',
    className: 'text-chart-2',
    icon: <Check className="size-3.5" />,
  },
  failed: {
    label: 'Failed',
    className: 'text-destructive',
    icon: <X className="size-3.5" />,
  },
  needs_review: {
    label: 'Needs review',
    className: 'text-chart-3',
    icon: <AlertTriangle className="size-3.5" />,
  },
}

function StateLabel({ state }: { state: TaskState }) {
  const style = STATE_STYLES[state]
  return (
    <span
      className={`flex shrink-0 items-center gap-1 text-xs font-medium ${style.className}`}
    >
      {style.icon}
      {style.label}
    </span>
  )
}

function ExpandableText({ text }: { text: string }) {
  const [expanded, setExpanded] = useState(false)
  return (
    <button
      type="button"
      className="flex min-w-0 flex-1 items-start gap-1 text-left"
      aria-expanded={expanded}
      title={expanded ? 'Show less' : 'Show full text'}
      onClick={(event) => {
        event.stopPropagation()
        setExpanded((current) => !current)
      }}
    >
      <span
        className={
          expanded
            ? 'min-w-0 flex-1 whitespace-pre-wrap break-words'
            : 'min-w-0 flex-1 truncate'
        }
      >
        {text}
      </span>
      <ChevronDown
        className={`mt-1 size-3 shrink-0 text-muted-foreground transition-transform ${
          expanded ? 'rotate-180' : ''
        }`}
      />
    </button>
  )
}

export function PlanPanel({ cardId }: { cardId: string }) {
  const api = useApp((state) => state.api)
  const projectId = useApp((state) => state.detail?.project.id)
  const view = useApp((state) => state.views[cardId])
  const detailAssignments = useApp((state) => state.detail?.assignments ?? [])
  const parent = useApp((state) =>
    state.detail?.project.cards.find((card) => card.id === cardId)?.parent,
  )
  const assignments = parent
    ? detailAssignments.filter((assignment) => assignment.worker === cardId)
    : view?.assignments ?? []
  const [loadedPlan, setLoadedPlan] = useState<Plan | null>(null)
  const requested = useRef(false)
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState('')
  const [open, setOpen] = useState(true)

  const load = useCallback(() => {
    if (view?.plan || !api || !projectId) return
    requested.current = true
    setLoading(true)
    setError('')
    void api.plan(projectId, cardId)
      .then(setLoadedPlan)
      .catch((caught: unknown) => {
        requested.current = false
        setError(
          caught instanceof Error ? caught.message : 'Could not load the plan',
        )
      })
      .finally(() => setLoading(false))
  }, [api, cardId, projectId, view?.plan])

  useEffect(() => {
    if (!requested.current) queueMicrotask(load)
  }, [load])

  const plan = view?.plan ?? loadedPlan
  if (!plan && assignments.length === 0 && !loading && !error) return null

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
                <ListTodo className="size-4" />
                Plan
              </CardTitle>
              <ChevronDown className={open ? 'rotate-180' : ''} />
            </Button>
          </CollapsibleTrigger>
        </CardHeader>
        <CollapsibleContent>
          <CardContent className="space-y-3">
            {loading && (
              <p className="text-xs text-muted-foreground">Loading plan…</p>
            )}
            {error && (
              <Alert variant="destructive">
                <AlertDescription className="space-y-2">
                  <p>{error}</p>
                  <Button size="xs" variant="outline" onClick={load}>
                    Retry
                  </Button>
                </AlertDescription>
              </Alert>
            )}
            {plan && (
              <>
                <ul className="space-y-1.5">
                  {plan.items.map((item, index) => (
                    <li
                      key={`${item.state}-${index}`}
                      className="flex items-start gap-2 text-sm"
                    >
                      <StateLabel state={normalizeState(item.state)} />
                      <ExpandableText text={item.text} />
                    </li>
                  ))}
                </ul>
                {view?.plan && (
                  <p className="text-xs text-muted-foreground">
                    Updated {new Date(view.plan.at_ms).toLocaleTimeString()}
                  </p>
                )}
              </>
            )}
            {assignments.length > 0 && (
              <div className="space-y-2 border-t pt-3">
                {assignments.map((assignment) => (
                  <div key={assignment.id} className="space-y-1">
                    <div className="flex items-start gap-2 text-xs">
                      <StateLabel state={assignmentState(assignment.status)} />
                      <ExpandableText text={assignment.task} />
                    </div>
                  </div>
                ))}
              </div>
            )}
          </CardContent>
        </CollapsibleContent>
      </Collapsible>
    </Card>
  )
}
