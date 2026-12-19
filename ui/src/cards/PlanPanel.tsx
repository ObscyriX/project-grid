import { useEffect, useRef, useState } from 'react'
import { Check, ChevronDown, ListTodo } from 'lucide-react'
import { toast } from 'sonner'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Card, CardContent, CardHeader, CardTitle } from '@/components/ui/card'
import {
  Collapsible,
  CollapsibleContent,
  CollapsibleTrigger,
} from '@/components/ui/collapsible'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/ui/tooltip'
import type { Plan } from '../api/types'
import { useApp } from '../state/store'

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
  const [open, setOpen] = useState(true)

  useEffect(() => {
    if (
      requested.current ||
      view?.plan ||
      !api ||
      !projectId
    ) {
      return
    }
    requested.current = true
    void api.plan(projectId, cardId)
      .then(setLoadedPlan)
      .catch((caught: unknown) => {
        toast.error(
          caught instanceof Error ? caught.message : 'Could not load the plan',
        )
      })
  }, [api, cardId, projectId, view?.plan])

  const plan = view?.plan ?? loadedPlan
  if (!plan && assignments.length === 0) return null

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
            {plan && (
              <>
                <ul className="space-y-1">
                  {plan.items.map((item, index) => (
                    <li
                      key={`${item.state}-${index}`}
                      className="flex items-start gap-2 text-sm"
                    >
                      <span className="mt-0.5">
                        {item.state === 'done' ? (
                          <Check className="size-4 text-primary" />
                        ) : item.state === 'doing' ? (
                          '◉'
                        ) : (
                          '○'
                        )}
                      </span>
                      <Tooltip>
                        <TooltipTrigger asChild>
                          <span className="min-w-0 flex-1 truncate">
                            {item.text}
                          </span>
                        </TooltipTrigger>
                        <TooltipContent className="max-w-md">
                          {item.text}
                        </TooltipContent>
                      </Tooltip>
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
                    <div className="flex items-center justify-between gap-2 text-xs">
                      <Tooltip>
                        <TooltipTrigger asChild>
                          <span className="min-w-0 flex-1 truncate">
                            {assignment.task}
                          </span>
                        </TooltipTrigger>
                        <TooltipContent className="max-w-md">
                          {assignment.task}
                        </TooltipContent>
                      </Tooltip>
                      <Badge variant="outline">
                        {assignment.status}
                      </Badge>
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
