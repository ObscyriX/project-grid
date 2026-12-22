import { useEffect, useState, type PointerEvent as ReactPointerEvent } from 'react'
import { ListTodo, MessageSquare, PanelRightClose } from 'lucide-react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/ui/tooltip'

import { useApp } from '../state/store'
import { ProjectChatPanel } from './ProjectChatPanel'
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
 * canvas with two tabs: Chat (project-scoped multi-thread Project Assistant,
 * replacing docked Main) and Tasks (plans grouped by card, assignments, and
 * running tools).
 */
export function MainChatDrawer() {
  const detail = useApp((state) => state.detail)
  const activeTaskCount = useActiveTaskCount()
  const [open, setOpen] = useState(loadOpen)
  const [tab, setTab] = useState<Tab>(loadTab)
  const [width, setWidth] = useState(loadWidth)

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

  if (!detail?.project.id) return null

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

  return (
    <>
      {!open && (
        <aside className="flex w-10 shrink-0 flex-col items-center gap-2 border-l bg-card py-2">
          <Tooltip>
            <TooltipTrigger asChild>
              <Button
                size="icon-sm"
                variant="ghost"
                aria-label="Open User Chat"
                onClick={() => openTab('chat')}
              >
                <MessageSquare className="size-4" />
              </Button>
            </TooltipTrigger>
            <TooltipContent side="left">User Chat</TooltipContent>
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
      )}
      <aside
        style={{ width }}
        className={`relative h-full min-h-0 shrink-0 flex-col border-l bg-card ${
          open ? 'flex' : 'hidden'
        }`}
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
              <MessageSquare className="size-3.5" />
              <span>User Chat</span>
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
        <div className={tab === 'chat' ? 'flex min-h-0 flex-1 flex-col' : 'hidden'}>
          <ProjectChatPanel />
        </div>
        {tab === 'tasks' && <TasksContent />}
      </aside>
    </>
  )
}
