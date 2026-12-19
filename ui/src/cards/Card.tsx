import { useState } from 'react'
import {
  Bot,
  ChevronDown,
  Cpu,
  FileText,
  Play,
  Settings,
  Square,
  Trash2,
  UserRoundPlus,
} from 'lucide-react'
import { toast } from 'sonner'
import { Alert, AlertDescription } from '@/components/ui/alert'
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
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/ui/tooltip'

import type { Card as CardData } from '../api/types'
import { useApp } from '../state/store'
import { modelLabel } from '../state/models'
import { CardChat } from '../chat/CardChat'
import { CardSettingsDialog } from '../dialogs/CardSettingsDialog'
import { ModelDialog } from '../dialogs/ModelDialog'
import { PromptDialog } from '../dialogs/PromptDialog'
import { ActivityPanel } from './ActivityPanel'
import { PlanPanel } from './PlanPanel'
import { ScriptsPanel } from './ScriptsPanel'

export function Card({ card }: { card: CardData }) {
  const api = useApp((state) => state.api)
  const projectId = useApp((state) => state.detail?.project.id)
  const view = useApp((state) => state.views[card.id])
  const status = useApp((state) => state.detail?.status[card.id])
  const expanded = useApp((state) => state.expanded === card.id)
  const [promptOpen, setPromptOpen] = useState(false)
  const [modelOpen, setModelOpen] = useState(false)
  const [settingsOpen, setSettingsOpen] = useState(false)
  const [confirm, setConfirm] = useState<'stop' | 'remove' | null>(null)
  const [busy, setBusy] = useState(false)
  const state = view?.state ?? status?.state ?? 'stopped'
  const canStart = state === 'stopped' || state === 'failed'
  const lastError = view?.last_error ?? status?.last_error ?? null
  const collapsedLine = status?.action ?? lastError ??
    status?.last_reply?.split('\n')[0] ?? 'Ready'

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
        className={
          expanded
            ? 'relative w-[calc(100vw-320px)] max-w-[900px] min-w-72'
            : 'relative w-72 cursor-pointer'
        }
        onClick={() => {
          if (!expanded) useApp.getState().expand(card.id)
        }}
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
              {state}
            </Badge>
            {state === 'idle' && lastError && (
              <Badge variant="destructive">
                model error
              </Badge>
            )}
            {card.device !== 'local' && (
              <Badge variant="secondary">
                {card.device}
              </Badge>
            )}
          </div>
          {expanded && (
            <Button
              variant="ghost"
              size="icon-xs"
              className="absolute right-3 top-3"
              onClick={(event) => {
                event.stopPropagation()
                useApp.getState().expand(null)
              }}
            >
              <ChevronDown />
              <span className="sr-only">
                Collapse
              </span>
            </Button>
          )}
        </CardHeader>
        <CardContent className="space-y-3">
          {!expanded && (
            <p
              className={
                !status?.action && lastError
                  ? 'truncate text-sm text-destructive'
                  : 'truncate text-sm text-muted-foreground'
              }
            >
              {collapsedLine}
            </p>
          )}
          {state === 'failed' && (status?.detail || view?.detail) && (
            <Alert variant="destructive">
              <AlertDescription>
                {status?.detail ?? view?.detail}
              </AlertDescription>
            </Alert>
          )}
          {expanded && (
            <div className="grid gap-4">
              <div className="h-[480px] overflow-hidden rounded-lg border">
                <CardChat
                  cardId={card.id}
                  onChangeModel={() => setModelOpen(true)}
                />
              </div>
              <div className="grid gap-3 md:grid-cols-3">
                <PlanPanel cardId={card.id} />
                <ActivityPanel cardId={card.id} />
                <ScriptsPanel cardId={card.id} />
              </div>
            </div>
          )}
        </CardContent>
        <CardFooter className="flex-col items-stretch gap-2 text-xs text-muted-foreground">
          <div className="flex items-center justify-between gap-2">
            <div className="flex gap-3">
              <span>
                ${(status?.cost ?? 0).toFixed(3)}
              </span>
              <span>
                {(status?.input_tokens ?? 0) + (status?.output_tokens ?? 0)} tokens
              </span>
            </div>
            <div
              className="flex items-center gap-1"
              onClick={(event) => event.stopPropagation()}
            >
              {canStart && (
                <Button
                  size="icon-xs"
                  variant="ghost"
                  disabled={busy}
                  onClick={start}
                >
                  <Play />
                  <span className="sr-only">
                    Start
                  </span>
                </Button>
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
              <DropdownMenu>
                <DropdownMenuTrigger asChild>
                  <Button size="icon-xs" variant="ghost">
                    <Cpu />
                    <span className="sr-only">
                      Card actions
                    </span>
                  </Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end">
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
                  {(state === 'idle' || state === 'running') && (
                    <DropdownMenuItem onSelect={() => setConfirm('stop')}>
                      <Square />
                      Stop agent
                    </DropdownMenuItem>
                  )}
                  <DropdownMenuItem
                    variant="destructive"
                    onSelect={() => setConfirm('remove')}
                  >
                    <Trash2 />
                    Remove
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
                style={{ direction: 'rtl' }}
                onClick={(event) => {
                  event.stopPropagation()
                  setModelOpen(true)
                }}
              >
                {modelLabel(card.model)}
              </button>
            </TooltipTrigger>
            <TooltipContent>
              {card.model ?? 'default'}
            </TooltipContent>
          </Tooltip>
        </CardFooter>
      </UiCard>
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
              {confirm === 'remove' ? 'Remove card?' : 'Stop agent?'}
            </DialogTitle>
            <DialogDescription>
              {confirm === 'remove'
                ? 'The card will leave the project. Its files and chat stay on disk, and a later ' +
                  'card with the same name will use them again.'
                : 'The agent will stop. Its chat and files will stay on disk.'}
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
              {confirm === 'remove' ? 'Remove' : 'Stop agent'}
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </>
  )
}
