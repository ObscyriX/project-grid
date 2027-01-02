import { useCallback, useEffect, useState } from 'react'
import { Bell, Check, CheckCheck, ShieldAlert, X } from 'lucide-react'
import { toast } from 'sonner'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { ScrollArea } from '@/components/ui/scroll-area'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/ui/tooltip'

import type { ApprovalMode, PendingApproval } from '../api/types'
import { useApp } from '../state/store'
import { openQuestionCount } from '../state/questions'
import { QuestionCard } from '../cards/QuestionCard'

const POLL_MS = 4000

const MODES: { value: ApprovalMode; label: string }[] = [
  { value: 'auto', label: 'Auto' },
  { value: 'assisted', label: 'Assisted' },
  { value: 'manual', label: 'Manual' },
]

/**
 * Header notification button with unread badge and a Jira-style approval tray
 * showing pending human-in-the-loop requests across all projects.
 */
export function ApprovalsBell() {
  const api = useApp((state) => state.api)
  const questionView = useApp((state) => state.questions)
  const [open, setOpen] = useState(false)
  const [mode, setMode] = useState<ApprovalMode>('assisted')
  const [items, setItems] = useState<PendingApproval[]>([])
  const [busyId, setBusyId] = useState<number | null>(null)
  const [modeBusy, setModeBusy] = useState(false)

  const refresh = useCallback(async () => {
    if (!api) return
    try {
      const data = await api.approvals()
      setMode(data.mode)
      setItems(data.items)
    } catch {
      // Ignore transient poll errors.
    }
  }, [api])

  useEffect(() => {
    const initial = window.setTimeout(() => void refresh(), 0)
    const timer = setInterval(() => {
      if (typeof document !== 'undefined' && document.visibilityState === 'hidden') return
      void refresh()
    }, POLL_MS)
    return () => {
      window.clearTimeout(initial)
      clearInterval(timer)
    }
  }, [refresh])

  const changeMode = async (next: ApprovalMode) => {
    if (!api) return
    setModeBusy(true)
    try {
      const saved = await api.setApprovalMode(next)
      setMode(saved)
    } catch (caught) {
      toast.error(caught instanceof Error ? caught.message : 'Could not update approval mode')
    } finally {
      setModeBusy(false)
    }
  }

  const decide = async (
    id: number,
    decision: 'allow' | 'allow_similar' | 'reject',
  ) => {
    if (!api) return
    setBusyId(id)
    try {
      await api.decideApproval(id, { decision })
      setItems((current) => current.filter((item) => item.id !== id))
    } catch (caught) {
      toast.error(caught instanceof Error ? caught.message : 'Could not send decision')
    } finally {
      setBusyId(null)
    }
  }

  return (
    <>
      <Tooltip>
        <TooltipTrigger asChild>
          <Button
            size="sm"
            variant="ghost"
            className="relative gap-1.5"
            aria-label="Approvals"
            onClick={() => {
              setOpen(true)
              void refresh()
            }}
          >
            <Bell className="size-4" />
            <span className="text-xs">Approvals</span>
            {(items.length + openQuestionCount(questionView)) > 0 && (
              <Badge variant="destructive" className="px-1.5 py-0 text-[10px]">
                {items.length + openQuestionCount(questionView)}
              </Badge>
            )}
          </Button>
        </TooltipTrigger>
        <TooltipContent>Review pending approvals</TooltipContent>
      </Tooltip>

      <Dialog open={open} onOpenChange={setOpen}>
        <DialogContent className="max-w-xl">
          <DialogHeader>
            <DialogTitle className="flex items-center gap-2">
              <ShieldAlert className="size-4 text-primary" />
              Approvals
            </DialogTitle>
            <DialogDescription>
              Review approval requests across all projects and cards.
            </DialogDescription>
          </DialogHeader>

          <div className="flex items-center gap-1.5 rounded-md border bg-muted/40 p-1">
            {MODES.map((entry) => (
              <Button
                key={entry.value}
                size="xs"
                variant={mode === entry.value ? 'default' : 'ghost'}
                disabled={modeBusy}
                className="flex-1"
                onClick={() => void changeMode(entry.value)}
              >
                {entry.label}
              </Button>
            ))}
          </div>

          <ScrollArea className="max-h-96">
            {questionView.questions.length > 0 && (
              <div className="mb-3 space-y-2 pr-2">
                {questionView.questions.map((question) => (
                  <QuestionCard key={question.id} question={question} compact />
                ))}
              </div>
            )}
            {items.length === 0 ? (
              <p className="py-8 text-center text-xs text-muted-foreground">
                No pending approvals right now.
              </p>
            ) : (
              <div className="space-y-3 pr-2">
                {items.map((item) => (
                  <div
                    key={item.id}
                    className="rounded-lg border bg-card p-3 shadow-sm"
                  >
                    <div className="flex items-center justify-between gap-2">
                      <div className="flex min-w-0 items-center gap-1.5">
                        <Badge variant="outline" className="font-mono text-[10px]">
                          {item.project}/{item.card}
                        </Badge>
                        <Badge
                          variant={item.risk === 'high' ? 'destructive' : 'secondary'}
                          className="text-[10px]"
                        >
                          {item.risk}
                        </Badge>
                      </div>
                      <span className="font-mono text-[10px] text-muted-foreground">
                        #{item.id}
                      </span>
                    </div>
                    <p className="mt-2 text-sm font-medium">{item.action}</p>
                    {item.preview && (
                      <pre className="mt-2 max-h-32 overflow-auto rounded bg-muted p-2 font-mono text-xs whitespace-pre-wrap break-words">
                        {item.preview}
                      </pre>
                    )}
                    <div className="mt-3 flex flex-wrap items-center gap-2">
                      <Button
                        size="xs"
                        disabled={busyId === item.id}
                        onClick={() => void decide(item.id, 'allow')}
                      >
                        <Check className="size-3.5" />
                        Approve
                      </Button>
                      <Button
                        size="xs"
                        variant="secondary"
                        disabled={busyId === item.id}
                        onClick={() => void decide(item.id, 'allow_similar')}
                      >
                        <CheckCheck className="size-3.5" />
                        Allow similar
                      </Button>
                      <Button
                        size="xs"
                        variant="outline"
                        disabled={busyId === item.id}
                        onClick={() => void decide(item.id, 'reject')}
                      >
                        <X className="size-3.5" />
                        Reject
                      </Button>
                    </div>
                  </div>
                ))}
              </div>
            )}
          </ScrollArea>
        </DialogContent>
      </Dialog>
    </>
  )
}
