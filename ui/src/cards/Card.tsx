import { useEffect, useState } from 'react'
import {
  Bot,
  Cpu,
  FileText,
  Loader2,
  Maximize2,
  Play,
  Settings,
  Square,
  Trash2,
  UserRoundPlus,
} from 'lucide-react'
import { toast } from 'sonner'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Card as UiCard,
  CardContent,
  CardFooter,
  CardHeader,
  CardTitle,
} from '@/components/ui/card'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/ui/tooltip'

import type { Card as CardData, CardStatus } from '../api/types'
import { useApp } from '../state/store'
import { formatElapsed } from '../state/elapsed'
import { streamTokensPerSec } from '../state/events'
import { formatTokens, formatTokensPerSec, middleTruncateModel } from '../state/format'
import { modelLabel } from '../state/models'
import { thinkingLabel } from '../state/thinking'
import { CardSettingsDialog } from '../dialogs/CardSettingsDialog'
import { ModelDialog } from '../dialogs/ModelDialog'
import { PromptDialog } from '../dialogs/PromptDialog'
import { CardModal } from './CardModal'
import { toolSummary } from './ActivityPanel'
import { RunnerCard } from './RunnerCard'
import { openQuestionsForCard } from '../state/questions'
import { QuestionCard } from './QuestionCard'

export function Card({ card }: { card: CardData }) {
  const kind = (card as CardData & { kind?: 'ai' | 'runner' }).kind
  if (kind === 'runner') return <RunnerCard card={card} />
  return <AiCard card={card} />
}

function AiCard({ card }: { card: CardData }) {
  const api = useApp((state) => state.api)
  const projectId = useApp((state) => state.detail?.project.id)
  const view = useApp((state) => state.views[card.id])
  const status = useApp((state) => state.detail?.status[card.id])
  const detail = useApp((state) => state.detail)
  const views = useApp((state) => state.views)
  const questionView = useApp((state) => state.questions)
  const expanded = useApp((state) => state.expanded === card.id)
  const [promptOpen, setPromptOpen] = useState(false)
  const [modelOpen, setModelOpen] = useState(false)
  const [settingsOpen, setSettingsOpen] = useState(false)
  const [confirm, setConfirm] = useState<'stop' | 'remove' | null>(null)
  const [busy, setBusy] = useState(false)
  const [now, setNow] = useState(() => Date.now())
  const state = view?.state ?? status?.state ?? 'stopped'
  const canStart = state === 'stopped' || state === 'failed'
  const lastError = view?.last_error ?? status?.last_error ?? null
  const runStartedMs = state === 'running' ? view?.run_started_ms ?? null : null
  const stateLabel = `${state.charAt(0).toUpperCase()}${state.slice(1)}`
  const deviceLabel = card.device === 'local' ? 'This machine' : card.device
  const collapsedLine = status?.action ?? lastError ??
    status?.last_reply?.split('\n')[0] ?? 'Ready'
  const totalTokens =
    (status?.input_tokens ?? view?.input_tokens ?? 0) +
    (status?.output_tokens ?? view?.output_tokens ?? 0)
  const statusRate = (
    status as (CardStatus & { tokens_per_sec?: number | null }) | undefined
  )?.tokens_per_sec
  const liveDeltaRate = view ? streamTokensPerSec(view, state === 'running' ? now : undefined) : 0
  const tokensPerSec =
    state === 'running' && typeof statusRate === 'number' && Number.isFinite(statusRate) && statusRate > 0
      ? statusRate
      : liveDeltaRate > 0
        ? liveDeltaRate
        : typeof statusRate === 'number' && Number.isFinite(statusRate)
          ? statusRate
          : 0

  // While a run is in progress the elapsed time counts up each second.
  useEffect(() => {
    if (runStartedMs === null) return
    queueMicrotask(() => setNow(Date.now()))
    const id = window.setInterval(() => setNow(Date.now()), 1000)
    return () => window.clearInterval(id)
  }, [runStartedMs])

  // The tool the card is working on now, or its most recent one, for the live snippet.
  const items = view?.items ?? []
  let liveTool: { name: string; args: unknown } | null = null
  for (let i = items.length - 1; i >= 0; i -= 1) {
    const item = items[i]
    if (item.kind === 'tool' && item.status === 'running') {
      liveTool = item
      break
    }
  }
  if (!liveTool) {
    for (let i = items.length - 1; i >= 0; i -= 1) {
      const item = items[i]
      if (item.kind === 'tool') {
        liveTool = item
        break
      }
    }
  }
  const liveSummary = liveTool ? toolSummary(liveTool.args) : ''
  const planTotal = view?.plan?.items.length ?? 0
  const planDone = view?.plan?.items.filter((item) => item.state === 'done').length ?? 0
  const workers = (detail?.project.cards ?? []).filter((item) => item.parent === card.id)
  const workerStates = workers.map(
    (worker) => views[worker.id]?.state ?? detail?.status[worker.id]?.state ?? 'stopped',
  )
  const workersRunning = workerStates.filter((workerState) => workerState === 'running').length
  const workersFailed = workerStates.filter((workerState) => workerState === 'failed').length
  const openQuestions = openQuestionsForCard(questionView, card.id)

  const mutate = async (action: () => Promise<unknown>) => {
    if (!api || !projectId) return
    setBusy(true)
    try {
      await action()
      await useApp.getState().refreshDetail()
    } catch (caught) {
      toast.error(caught instanceof Error ? caught.message : 'The request failed')
    } finally {
      setBusy(false)
    }
  }

  const confirmAction = async () => {
    if (!api || !projectId || !confirm) return
    await mutate(() =>
      confirm === 'stop'
        ? api.stopCard(projectId, card.id)
        : api.removeCard(projectId, card.id),
    )
    setConfirm(null)
  }

  const start = () => {
    if (!api || !projectId) return
    void mutate(() => api.startCard(projectId, card.id))
  }

  const abort = () => {
    if (!api || !projectId) return
    void mutate(() => api.abortCard(projectId, card.id))
  }

  return (
    <>
      <UiCard
        data-card={card.id}
        className="relative flex min-h-[212px] w-72 cursor-pointer flex-col"
        onClick={() => useApp.getState().expand(card.id)}
      >
        <CardHeader>
          <CardTitle className="flex min-w-0 items-center gap-2">
            <Bot className="size-4 shrink-0" />
            <span className="truncate">
              {card.name}
            </span>
            {card.created_by !== 'human' && (
              <Tooltip>
                <TooltipTrigger asChild>
                  <UserRoundPlus className="size-3 text-primary" />
                </TooltipTrigger>
                <TooltipContent>
                  Created by the lead
                </TooltipContent>
              </Tooltip>
            )}
          </CardTitle>
          <div className="flex items-center gap-2">
            <Badge
              variant={
                state === 'failed'
                  ? 'destructive'
                  : state === 'running'
                    ? 'default'
                    : 'outline'
              }
            >
              {stateLabel}
            </Badge>
            {state === 'running' && (
              <span className="flex items-center gap-1 text-xs tabular-nums text-muted-foreground">
                <Loader2 className="size-3 animate-spin text-primary" />
                {runStartedMs !== null && formatElapsed(now - runStartedMs)}
              </span>
            )}
            {state === 'idle' && lastError && (
              <Badge variant="destructive">
                Model error
              </Badge>
            )}
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <button
                  type="button"
                  disabled={busy}
                  onClick={(event) => event.stopPropagation()}
                  className="inline-flex h-5 items-center rounded-md border border-border bg-secondary px-1.5 text-[11px] font-medium text-secondary-foreground transition-colors hover:bg-accent disabled:opacity-50"
                  title="Switch device"
                >
                  {deviceLabel}
                </button>
              </DropdownMenuTrigger>
              <DropdownMenuContent
                align="end"
                onClick={(event) => event.stopPropagation()}
              >
                <DropdownMenuItem
                  disabled={card.device === 'local'}
                  onSelect={() => {
                    if (!api || !projectId || card.device === 'local') return
                    void mutate(() => api.updateCard(projectId, card.id, { device: 'local' }))
                  }}
                >
                  This machine
                </DropdownMenuItem>
                {(detail?.project.devices ?? []).map((item) => (
                  <DropdownMenuItem
                    key={item.id}
                    disabled={card.device === item.id}
                    onSelect={() => {
                      if (!api || !projectId || card.device === item.id) return
                      void mutate(() => api.updateCard(projectId, card.id, { device: item.id }))
                    }}
                  >
                    {item.id}
                  </DropdownMenuItem>
                ))}
              </DropdownMenuContent>
            </DropdownMenu>
          </div>
        </CardHeader>
        <CardContent className="flex-1 space-y-3">
          {state === 'running' && liveTool ? (
            <p className="truncate text-sm text-muted-foreground">
              <span className="font-mono">{liveTool.name}</span>
              {liveSummary && ` · ${liveSummary}`}
            </p>
          ) : (
            <p
              className={
                !status?.action && lastError
                  ? 'line-clamp-2 text-sm text-destructive'
                  : 'line-clamp-2 text-sm text-muted-foreground'
              }
            >
              {collapsedLine}
            </p>
          )}
          <div className="flex min-h-4 flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted-foreground">
            {planTotal > 0 && (
              <span className="flex items-center gap-1.5">
                {planDone}/{planTotal} steps
                <span
                  className="h-1 w-12 overflow-hidden rounded-full bg-muted"
                  aria-hidden="true"
                >
                  <span
                    className="block h-full rounded-full bg-primary transition-all"
                    style={{ width: `${Math.round((planDone / planTotal) * 100)}%` }}
                  />
                </span>
              </span>
            )}
            {workers.length > 0 && (
              <span>
                {workers.length} {workers.length === 1 ? 'worker' : 'workers'}
                {workersRunning > 0 && ` · ${workersRunning} running`}
                {workersFailed > 0 && ` · ${workersFailed} failed`}
              </span>
            )}
          </div>
        </CardContent>
        <CardFooter className="flex-col items-stretch gap-2 text-xs text-muted-foreground">
          <div className="flex items-center justify-between gap-2">
            <div className="flex gap-3 tabular-nums">
              <span>
                {formatTokens(totalTokens)} tokens
              </span>
              {(state === 'running' || tokensPerSec > 0) && (
                <Tooltip>
                  <TooltipTrigger asChild>
                    <span className={state === 'running' ? 'text-foreground' : ''}>
                      {formatTokensPerSec(tokensPerSec)}
                    </span>
                  </TooltipTrigger>
                  <TooltipContent>
                    {state === 'running'
                      ? 'Live response speed (estimated ~4 chars/token when streaming)'
                      : 'Last response speed (~4 chars/token)'}
                  </TooltipContent>
                </Tooltip>
              )}
            </div>
            <div
              className="flex items-center gap-1"
              onClick={(event) => event.stopPropagation()}
            >
              {canStart && (
                <Tooltip>
                  <TooltipTrigger asChild>
                    <Button
                      size="icon-xs"
                      variant="ghost"
                      disabled={busy}
                      aria-label="Start card"
                      onClick={start}
                    >
                      <Play />
                    </Button>
                  </TooltipTrigger>
                  <TooltipContent>Start</TooltipContent>
                </Tooltip>
              )}
              {state === 'running' && (
                <Button
                  size="xs"
                  variant="ghost"
                  disabled={busy}
                  onClick={abort}
                >
                  <Square />
                  Stop run
                </Button>
              )}
              <Tooltip>
                <TooltipTrigger asChild>
                  <Button
                    size="icon-xs"
                    variant="ghost"
                    onClick={(event) => {
                      event.stopPropagation()
                      useApp.getState().expand(card.id)
                    }}
                  >
                    <Maximize2 />
                    <span className="sr-only">
                      Open
                    </span>
                  </Button>
                </TooltipTrigger>
                <TooltipContent>
                  Open
                </TooltipContent>
              </Tooltip>
              <DropdownMenu>
                <Tooltip>
                  <TooltipTrigger asChild>
                    <DropdownMenuTrigger asChild>
                      <Button size="icon-xs" variant="ghost" aria-label="Actions">
                        <Cpu />
                      </Button>
                    </DropdownMenuTrigger>
                  </TooltipTrigger>
                  <TooltipContent>Actions</TooltipContent>
                </Tooltip>
                <DropdownMenuContent align="end">
                  <DropdownMenuLabel>Actions</DropdownMenuLabel>
                  <DropdownMenuItem onSelect={() => setPromptOpen(true)}>
                    <FileText />
                    System prompt
                  </DropdownMenuItem>
                  <DropdownMenuItem onSelect={() => setModelOpen(true)}>
                    <Cpu />
                    Model
                  </DropdownMenuItem>
                  <DropdownMenuItem onSelect={() => setSettingsOpen(true)}>
                    <Settings />
                    Settings
                  </DropdownMenuItem>
                  <DropdownMenuSeparator />
                  {(state === 'idle' || state === 'running') && (
                    <DropdownMenuItem
                      variant="destructive"
                      onSelect={() => setConfirm('stop')}
                    >
                      <Square />
                      Stop agent
                    </DropdownMenuItem>
                  )}
                  <DropdownMenuItem
                    variant="destructive"
                    onSelect={() => setConfirm('remove')}
                  >
                    <Trash2 />
                    Remove card
                  </DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>
            </div>
          </div>
          <Tooltip>
            <TooltipTrigger asChild>
              <button
                type="button"
                className="max-w-full cursor-pointer self-end truncate text-right text-muted-foreground"
                onClick={(event) => {
                  event.stopPropagation()
                  setModelOpen(true)
                }}
              >
                {middleTruncateModel(modelLabel(card.model), 30)}
                {card.thinking && ` · ${thinkingLabel(card.thinking)}`}
              </button>
            </TooltipTrigger>
            <TooltipContent>
              {card.model ?? 'default'}
            </TooltipContent>
          </Tooltip>
        </CardFooter>
      </UiCard>
      {openQuestions.length > 0 && (
        <div className="mt-2 w-72 space-y-2">
          {openQuestions.map((question) => (
            <QuestionCard key={question.id} question={question} compact />
          ))}
        </div>
      )}
      <CardModal
        card={card}
        open={expanded}
        onOpenChange={(next) => {
          if (!next) useApp.getState().expand(null)
        }}
        state={state}
        status={status}
        lastError={lastError}
        busy={busy}
        onStart={start}
        onAbort={abort}
        onPrompt={() => setPromptOpen(true)}
        onModel={() => setModelOpen(true)}
        onSettings={() => setSettingsOpen(true)}
        onStopAgent={() => setConfirm('stop')}
        onRemove={() => setConfirm('remove')}
      />
      <PromptDialog
        card={card}
        open={promptOpen}
        onOpenChange={setPromptOpen}
      />
      <ModelDialog
        card={card}
        open={modelOpen}
        onOpenChange={setModelOpen}
      />
      <CardSettingsDialog
        card={card}
        open={settingsOpen}
        onOpenChange={setSettingsOpen}
      />
      <Dialog
        open={confirm !== null}
        onOpenChange={(open) => {
          if (!open && !busy) setConfirm(null)
        }}
      >
        <DialogContent>
          <DialogHeader>
            <DialogTitle>
              {confirm === 'remove'
                ? `Remove card "${card.name}"?`
                : `Stop agent for "${card.name}"?`}
            </DialogTitle>
            <DialogDescription>
              {confirm === 'remove'
                ? `The card "${card.name}" will leave this project. Its files and chat stay on disk, and a later ` +
                  'card with the same name will use them again.'
                : `The agent for "${card.name}" will stop. Its chat and files will stay on disk.`}
            </DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button
              variant="outline"
              disabled={busy}
              onClick={() => setConfirm(null)}
            >
              Cancel
            </Button>
            <Button
              variant="destructive"
              disabled={busy}
              onClick={() => void confirmAction()}
            >
              {confirm === 'remove' ? 'Remove card' : 'Stop agent'}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  )
}
