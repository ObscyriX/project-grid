import { useEffect, useState, type PointerEvent as ReactPointerEvent } from 'react'
import {
  Bot,
  ListTodo,
  Loader2,
  Maximize2,
  MessageSquarePlus,
  PanelRightClose,
} from 'lucide-react'
import { toast } from 'sonner'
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
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/ui/tooltip'

import { emptyCardView } from '../state/events'
import { useApp } from '../state/store'
import { CardChat } from '../chat/CardChat'
import { ModelDialog } from '../dialogs/ModelDialog'
import { TasksContent, useActiveTaskCount } from './TasksDrawer'

type Tab = 'chat' | 'tasks'

const OPEN_KEY = 'aic.mainDrawerOpen'
const TAB_KEY = 'aic.mainDrawerTab'
const WIDTH_KEY = 'aic.mainDrawerWidth'
const DEFAULT_WIDTH = 420
const MIN_WIDTH = 320
const MAX_WIDTH = 720

function clampWidth(value: number): number {
  return Math.min(MAX_WIDTH, Math.max(MIN_WIDTH, Math.round(value)))
}

function loadOpen(): boolean {
  try {
    return localStorage.getItem(OPEN_KEY) === 'true'
  } catch {
    return false
  }
}

function loadTab(): Tab {
  try {
    return localStorage.getItem(TAB_KEY) === 'tasks' ? 'tasks' : 'chat'
  } catch {
    return 'chat'
  }
}

function loadWidth(): number {
  try {
    const raw = Number(localStorage.getItem(WIDTH_KEY))
    return Number.isFinite(raw) && raw > 0 ? clampWidth(raw) : DEFAULT_WIDTH
  } catch {
    return DEFAULT_WIDTH
  }
}

/**
 * Collapsible, resizable VS Code-style panel docked on the right side of the
 * canvas with two tabs: Chat (reusing the lead card's own CardChat session, no
 * second agent or extra token cost) and Tasks (plans for every card grouped by
 * card, assignments, and running tools).
 */
export function MainChatDrawer() {
  const api = useApp((state) => state.api)
  const detail = useApp((state) => state.detail)
  const views = useApp((state) => state.views)
  const activeTaskCount = useActiveTaskCount()
  const [open, setOpen] = useState(loadOpen)
  const [tab, setTab] = useState<Tab>(loadTab)
  const [width, setWidth] = useState(loadWidth)
  const [modelOpen, setModelOpen] = useState(false)
  const [confirmNew, setConfirmNew] = useState(false)
  const [sessionBusy, setSessionBusy] = useState(false)

  useEffect(() => {
    try {
      localStorage.setItem(OPEN_KEY, String(open))
    } catch {
      // ignore storage errors
    }
  }, [open])

  useEffect(() => {
    try {
      localStorage.setItem(TAB_KEY, tab)
    } catch {
      // ignore storage errors
    }
  }, [tab])

  useEffect(() => {
    try {
      localStorage.setItem(WIDTH_KEY, String(width))
    } catch {
      // ignore storage errors
    }
  }, [width])

  const mainCard = detail?.project.cards.find((card) => card.parent === null) ?? null
  const projectId = detail?.project.id ?? null

  if (!mainCard || !projectId) return null

  const state = views[mainCard.id]?.state ?? detail?.status[mainCard.id]?.state ?? 'stopped'

  const openTab = (target: Tab) => {
    setTab(target)
    setOpen(true)
  }

  const startResize = (event: ReactPointerEvent<HTMLDivElement>) => {
    event.preventDefault()
    const startX = event.clientX
    const startWidth = width
    const onMove = (move: PointerEvent) => {
      setWidth(clampWidth(startWidth + (startX - move.clientX)))
    }
    const onUp = () => {
      window.removeEventListener('pointermove', onMove)
      window.removeEventListener('pointerup', onUp)
    }
    window.addEventListener('pointermove', onMove)
    window.addEventListener('pointerup', onUp)
  }

  const startNewSession = async () => {
    if (!api) return
    setSessionBusy(true)
    try {
      await api.newSession(projectId, mainCard.id)
      useApp.setState((current) => ({
        views: {
          ...current.views,
          [mainCard.id]: {
            ...(current.views[mainCard.id] ?? emptyCardView()),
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
    if (state === 'running') setConfirmNew(true)
    else void startNewSession()
  }

  if (!open) {
    return (
      <aside className="flex w-10 shrink-0 flex-col items-center gap-2 border-l bg-card py-2">
        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              size="icon-sm"
              variant="ghost"
              aria-label={`Open ${mainCard.name} chat`}
              onClick={() => openTab('chat')}
            >
              {state === 'running' ? (
                <Loader2 className="size-4 animate-spin text-primary" />
              ) : (
                <Bot className="size-4" />
              )}
            </Button>
          </TooltipTrigger>
          <TooltipContent side="left">{mainCard.name} chat</TooltipContent>
        </Tooltip>
        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              size="icon-sm"
              variant="ghost"
              aria-label="Open tasks"
              onClick={() => openTab('tasks')}
            >
              <ListTodo className="size-4" />
            </Button>
          </TooltipTrigger>
          <TooltipContent side="left">Tasks &amp; plans</TooltipContent>
        </Tooltip>
        {activeTaskCount > 0 && (
          <Badge variant="secondary" className="px-1.5 py-0 text-[10px]">
            {activeTaskCount}
          </Badge>
        )}
      </aside>
    )
  }

  return (
    <aside
      style={{ width }}
      className="relative flex h-full min-h-0 shrink-0 flex-col border-l bg-card"
    >
      <div
        role="separator"
        aria-orientation="vertical"
        aria-label="Resize right panel"
        onPointerDown={startResize}
        className="absolute inset-y-0 -left-1 z-10 w-2 cursor-col-resize hover:bg-primary/20"
      />
      <div className="flex items-center justify-between gap-2 border-b px-2 py-1.5">
        <div className="flex min-w-0 items-center gap-1">
          <button
            type="button"
            onClick={() => setTab('chat')}
            className={`flex items-center gap-1.5 rounded-md px-2 py-1 text-xs font-medium ${
              tab === 'chat'
                ? 'bg-muted text-foreground'
                : 'text-muted-foreground hover:text-foreground'
            }`}
          >
            {state === 'running' ? (
              <Loader2 className="size-3.5 animate-spin text-primary" />
            ) : (
              <Bot className="size-3.5" />
            )}
            <span className="truncate">{mainCard.name}</span>
          </button>
          <button
            type="button"
            onClick={() => setTab('tasks')}
            className={`flex items-center gap-1.5 rounded-md px-2 py-1 text-xs font-medium ${
              tab === 'tasks'
                ? 'bg-muted text-foreground'
                : 'text-muted-foreground hover:text-foreground'
            }`}
          >
            <ListTodo className="size-3.5" />
            <span>Tasks</span>
            {activeTaskCount > 0 && (
              <Badge variant="secondary" className="px-1 py-0 text-[10px]">
                {activeTaskCount}
              </Badge>
            )}
          </button>
        </div>
        <div className="flex shrink-0 items-center gap-0.5">
          {tab === 'chat' && (
            <>
              <Tooltip>
                <TooltipTrigger asChild>
                  <Button
                    size="icon-sm"
                    variant="ghost"
                    disabled={sessionBusy}
                    aria-label="New session"
                    onClick={askNewSession}
                  >
                    <MessageSquarePlus className="size-4" />
                  </Button>
                </TooltipTrigger>
                <TooltipContent>New session</TooltipContent>
              </Tooltip>
              <Tooltip>
                <TooltipTrigger asChild>
                  <Button
                    size="icon-sm"
                    variant="ghost"
                    aria-label={`Open ${mainCard.name} modal`}
                    onClick={() => useApp.getState().expand(mainCard.id)}
                  >
                    <Maximize2 className="size-4" />
                  </Button>
                </TooltipTrigger>
                <TooltipContent>Open full view</TooltipContent>
              </Tooltip>
            </>
          )}
          <Tooltip>
            <TooltipTrigger asChild>
              <Button
                size="icon-sm"
                variant="ghost"
                aria-label="Collapse right panel"
                onClick={() => setOpen(false)}
              >
                <PanelRightClose className="size-4" />
              </Button>
            </TooltipTrigger>
            <TooltipContent>Collapse</TooltipContent>
          </Tooltip>
        </div>
      </div>
      {tab === 'chat' ? (
        <div className="min-h-0 flex-1 overflow-hidden">
          <CardChat cardId={mainCard.id} onChangeModel={() => setModelOpen(true)} />
        </div>
      ) : (
        <TasksContent />
      )}
      <ModelDialog card={mainCard} open={modelOpen} onOpenChange={setModelOpen} />
      <Dialog open={confirmNew} onOpenChange={setConfirmNew}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Start a new session?</DialogTitle>
            <DialogDescription>
              {mainCard.name} is currently running. Starting a new session will stop the current run and clear the chat while keeping notes, plan, and scripts on disk.
            </DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button variant="outline" onClick={() => setConfirmNew(false)}>
              Cancel
            </Button>
            <Button disabled={sessionBusy} onClick={() => void startNewSession()}>
              New session
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </aside>
  )
}
