import { useState } from 'react'
import {
  Bot,
  Cpu,
  FileText,
  MessageSquarePlus,
  Play,
  Settings,
  Square,
  Trash2,
} from 'lucide-react'
import { toast } from 'sonner'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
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

import type { Card as CardData, CardState, CardStatus } from '../api/types'
import { emptyCardView } from '../state/events'
import { modelLabel } from '../state/models'
import { formatTokens, formatTokensPerSec } from '../state/format'
import { thinkingLabel } from '../state/thinking'
import { useApp } from '../state/store'
import { CardChat } from '../chat/CardChat'
import { ActivityPanel } from './ActivityPanel'
import { ContextPanel } from './ContextPanel'
import { PlanPanel } from './PlanPanel'
import { ScriptsPanel } from './ScriptsPanel'
import { RunnerCard } from './RunnerCard'
import { openQuestionsForCard } from '../state/questions'
import { QuestionCard } from './QuestionCard'

type Props = {
  card: CardData
  open: boolean
  onOpenChange: (open: boolean) => void
  state: CardState
  status: CardStatus | undefined
  lastError: string | null
  busy: boolean
  onStart: () => void
  onAbort: () => void
  onPrompt: () => void
  onModel: () => void
  onSettings: () => void
  onStopAgent: () => void
  onRemove: () => void
}

export function CardModal(props: Props) {
  const kind = (props.card as CardData & { kind?: 'ai' | 'runner' }).kind
  if (kind === 'runner') {
    return (
      <Dialog open={props.open} onOpenChange={props.onOpenChange}>
        <DialogContent
          className="max-h-[90vh] w-[calc(100vw-2rem)] max-w-[720px] overflow-y-auto"
        >
          <DialogHeader>
            <DialogTitle>{props.card.name}</DialogTitle>
            <DialogDescription>Runner command status and output.</DialogDescription>
          </DialogHeader>
          <RunnerCard card={props.card} />
        </DialogContent>
      </Dialog>
    )
  }
  return <AiCardModal {...props} />
}

function AiCardModal({
  card,
  open,
  onOpenChange,
  state,
  status,
  lastError,
  busy,
  onStart,
  onPrompt,
  onModel,
  onSettings,
  onStopAgent,
  onRemove,
}: Props) {
  const canStart = state === 'stopped' || state === 'failed'
  const api = useApp((state) => state.api)
  const detail = useApp((state) => state.detail)
  const questionView = useApp((state) => state.questions)
  const projectId = detail?.project.id
  const openQuestions = openQuestionsForCard(questionView, card.id)
  const stateLabel = `${state.charAt(0).toUpperCase()}${state.slice(1)}`
  const deviceLabel = card.device === 'local' ? 'This machine' : card.device
  const failureDetail = lastError ?? status?.detail ?? null
  const [confirmNew, setConfirmNew] = useState(false)
  const [sessionBusy, setSessionBusy] = useState(false)
  const [deviceBusy, setDeviceBusy] = useState(false)

  const switchDevice = async (nextDevice: string) => {
    if (!api || !projectId || card.device === nextDevice) return
    setDeviceBusy(true)
    try {
      await api.updateCard(projectId, card.id, { device: nextDevice })
      await useApp.getState().refreshDetail()
    } catch (caught) {
      toast.error(caught instanceof Error ? caught.message : 'Could not switch device')
    } finally {
      setDeviceBusy(false)
    }
  }

  const startNewSession = async () => {
    if (!api || !projectId) return
    setSessionBusy(true)
    try {
      await api.newSession(projectId, card.id)
      // The chat is cleared; the plan, the assignments, the cost and the event
      // number stay, so later events still fold in and nothing older is fetched again.
      useApp.setState((current) => ({
        views: {
          ...current.views,
          [card.id]: {
            ...(current.views[card.id] ?? emptyCardView()),
            items: [],
            running: false,
            waiting: false,
            run_started_ms: null,
            last_error: null,
          },
        },
      }))
      await useApp.getState().refreshDetail()
    } catch (caught) {
      toast.error(
        caught instanceof Error ? caught.message : 'Could not start a new session',
      )
    } finally {
      setSessionBusy(false)
      setConfirmNew(false)
    }
  }

  const askNewSession = () => {
    setConfirmNew(true)
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent
        onOpenAutoFocus={(event) => event.preventDefault()}
        className="flex h-[90vh] w-[calc(100vw-2rem)] max-w-[1200px] flex-col gap-3 overflow-hidden sm:max-w-[1200px]"
      >
        <DialogHeader className="shrink-0 gap-2 border-b pb-3 pr-10">
          <DialogTitle className="flex min-w-0 items-center gap-2">
            <Bot className="size-4 shrink-0" />
            <span className="truncate">
              {card.name}
            </span>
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
            {state === 'idle' && lastError && (
              <Badge variant="destructive">
                Model error
              </Badge>
            )}
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <button
                  type="button"
                  disabled={busy || deviceBusy}
                  className="inline-flex h-5 items-center rounded-md border border-border bg-secondary px-1.5 text-[11px] font-medium text-secondary-foreground transition-colors hover:bg-accent disabled:opacity-50"
                  title="Switch device"
                >
                  {deviceLabel}
                </button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="start">
                <DropdownMenuItem
                  disabled={card.device === 'local'}
                  onSelect={() => void switchDevice('local')}
                >
                  This machine
                </DropdownMenuItem>
                {(detail?.project.devices ?? []).map((item) => (
                  <DropdownMenuItem
                    key={item.id}
                    disabled={card.device === item.id}
                    onSelect={() => void switchDevice(item.id)}
                  >
                    {item.id}
                  </DropdownMenuItem>
                ))}
              </DropdownMenuContent>
            </DropdownMenu>
          </DialogTitle>
          <DialogDescription className="sr-only">
            The card's chat, plan, activity and scripts.
          </DialogDescription>
          <div className="flex flex-wrap items-center gap-3 text-xs text-muted-foreground">
            <Tooltip>
              <TooltipTrigger asChild>
                <button
                  type="button"
                  className="max-w-64 cursor-pointer truncate font-mono text-left hover:text-foreground"
                  onClick={onModel}
                >
                  {modelLabel(card.model)}
                </button>
              </TooltipTrigger>
              <TooltipContent>
                {card.model ?? 'default'}
              </TooltipContent>
            </Tooltip>
            {card.thinking && (
              <span title="Reasoning effort">
                {thinkingLabel(card.thinking)}
              </span>
            )}
            <span>
              {formatTokens((status?.input_tokens ?? 0) + (status?.output_tokens ?? 0))} tokens
            </span>
            {state === 'running' && (status?.tokens_per_sec ?? 0) > 0 && (
              <span>
                {formatTokensPerSec(status?.tokens_per_sec ?? 0)}
              </span>
            )}
            <div className="ml-auto flex items-center gap-1">
              <Button
                size="xs"
                variant="ghost"
                disabled={busy || sessionBusy}
                onClick={askNewSession}
              >
                <MessageSquarePlus />
                New session
              </Button>
              {canStart && (
                <Button
                  size="xs"
                  variant="ghost"
                  disabled={busy}
                  onClick={onStart}
                >
                  <Play />
                  Start
                </Button>
              )}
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
                  <DropdownMenuItem onSelect={onPrompt}>
                    <FileText />
                    System prompt
                  </DropdownMenuItem>
                  <DropdownMenuItem onSelect={onModel}>
                    <Cpu />
                    Model
                  </DropdownMenuItem>
                  <DropdownMenuItem onSelect={onSettings}>
                    <Settings />
                    Settings
                  </DropdownMenuItem>
                  <DropdownMenuSeparator />
                  {(state === 'idle' || state === 'running') && (
                    <DropdownMenuItem
                      variant="destructive"
                      onSelect={onStopAgent}
                    >
                      <Square />
                      Stop agent
                    </DropdownMenuItem>
                  )}
                  <DropdownMenuItem variant="destructive" onSelect={onRemove}>
                    <Trash2 />
                    Remove card
                  </DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>
            </div>
          </div>
        </DialogHeader>
        <div className="grid min-h-0 flex-1 gap-3 overflow-y-auto xl:grid-cols-[minmax(0,1fr)_340px] xl:overflow-hidden">
          <div className="flex h-[48vh] min-h-0 flex-col overflow-hidden rounded-lg border xl:h-auto">
            {state === 'failed' && failureDetail && (
              <Alert variant="destructive" className="shrink-0 rounded-none border-x-0 border-t-0">
                <AlertDescription className="whitespace-pre-wrap break-words">
                  {failureDetail}
                </AlertDescription>
              </Alert>
            )}
            {openQuestions.map((question) => (
              <div key={question.id} className="shrink-0 border-b p-2">
                <QuestionCard question={question} />
              </div>
            ))}
            <div className="min-h-0 flex-1">
              <CardChat cardId={card.id} onChangeModel={onModel} />
            </div>
          </div>
          <aside className="space-y-3 xl:min-h-0 xl:overflow-y-auto xl:pr-1">
            <PlanPanel cardId={card.id} />
            <ActivityPanel cardId={card.id} />
            <ScriptsPanel cardId={card.id} />
            <ContextPanel cardId={card.id} />
          </aside>
        </div>
        <Dialog
          open={confirmNew}
          onOpenChange={(open) => {
            if (!open && !sessionBusy) setConfirmNew(false)
          }}
        >
          <DialogContent>
            <DialogHeader>
              <DialogTitle>
                Start a new session for "{card.name}"?
              </DialogTitle>
              <DialogDescription>
                {state === 'running'
                  ? 'The run in progress is stopped and the chat is cleared. The notes, the plan and the scripts stay on disk.'
                  : 'The chat is cleared. The notes, the plan and the scripts stay on disk.'}
              </DialogDescription>
            </DialogHeader>
            <DialogFooter>
              <Button
                variant="outline"
                disabled={sessionBusy}
                onClick={() => setConfirmNew(false)}
              >
                Cancel
              </Button>
              <Button
                variant="destructive"
                disabled={sessionBusy}
                onClick={() => void startNewSession()}
              >
                New session
              </Button>
            </DialogFooter>
          </DialogContent>
        </Dialog>
      </DialogContent>
    </Dialog>
  )
}
