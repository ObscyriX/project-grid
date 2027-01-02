import { useEffect, useRef, useState } from 'react'
import type { PointerEvent as ReactPointerEvent } from 'react'
import { BookOpen, Copy, ChevronDown, FileText, FolderOpen, GitBranch, LayoutGrid, Loader2, Maximize2, MessageSquareOff, MonitorCog, MoreHorizontal, Plus, RefreshCw, RotateCcw, Settings, Trash2 } from 'lucide-react'
import { toast } from 'sonner'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Textarea } from '@/components/ui/textarea'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/ui/tooltip'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'

import { useApp } from '../state/store'
import { fitView, panBy, resetView, zoomAt, type Viewport } from '../state/viewport'
import { clearViewport, loadViewport, saveViewport } from '../state/viewportStore'
import { Card } from './Card'
import { MediaViewerCard } from './MediaViewerCard'
import { DevicesDialog } from '../shell/DevicesDialog'
import { SettingsDialog } from '../shell/SettingsDialog'
import { PromptsDialog } from '../dialogs/PromptsDialog'

type Props = {
  onNewProject: () => void
  onGit: () => void
}

export function Board({ onNewProject, onGit }: Props) {
  const api = useApp((state) => state.api)
  const detail = useApp((state) => state.detail)
  const projectId = detail?.project.id ?? null
  const [addOpen, setAddOpen] = useState(false)
  const [settingsOpen, setSettingsOpen] = useState(false)
  const [promptsOpen, setPromptsOpen] = useState(false)
  const [devicesOpen, setDevicesOpen] = useState(false)
  const [cloneOpen, setCloneOpen] = useState(false)
  const [cloneName, setCloneName] = useState('')
  const [cloneBusy, setCloneBusy] = useState(false)
  const [cloneError, setCloneError] = useState('')
  const [memoryOpen, setMemoryOpen] = useState(false)
  const [memoryText, setMemoryText] = useState('')
  const [memorySnippet, setMemorySnippet] = useState('')
  const [memoryBusy, setMemoryBusy] = useState(false)
  const [resetChatsOpen, setResetChatsOpen] = useState(false)
  const [resetBusy, setResetBusy] = useState(false)
  const [deleteOpen, setDeleteOpen] = useState(false)
  const [deleteConfirm, setDeleteConfirm] = useState('')
  const [deleteBusy, setDeleteBusy] = useState(false)
  const [deleteError, setDeleteError] = useState('')
  const [refreshBusy, setRefreshBusy] = useState(false)
  const [showMedia, setShowMedia] = useState(() => {
    try {
      return localStorage.getItem('grid.mediaViewerOpen') === 'true'
    } catch {
      return false
    }
  })
  const toggleMedia = () => {
    setShowMedia((prev) => {
      const next = !prev
      try {
        localStorage.setItem('grid.mediaViewerOpen', String(next))
      } catch {
        // ignore storage errors
      }
      return next
    })
  }
  const [name, setName] = useState('')
  const [parent, setParent] = useState('')
  const [device, setDevice] = useState('local')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const [viewState, setViewState] = useState<{ project: string | null; view: Viewport }>(() => ({
    project: projectId,
    view: projectId ? loadViewport(projectId) : resetView(),
  }))
  const view =
    viewState.project === projectId
      ? viewState.view
      : projectId
        ? loadViewport(projectId)
        : resetView()
  const [panning, setPanning] = useState(false)
  const canvasRef = useRef<HTMLDivElement | null>(null)
  const contentRef = useRef<HTMLDivElement | null>(null)
  const drag = useRef<{ lastX: number; lastY: number; pointerId: number } | null>(null)
  const hasCanvas = detail !== null

  useEffect(() => {
    const element = canvasRef.current
    if (!element) return
    const onWheel = (event: WheelEvent) => {
      if (!projectId) return
      event.preventDefault()
      const rect = element.getBoundingClientRect()
      const px = event.clientX - rect.left
      const py = event.clientY - rect.top
      const factor = Math.exp(-event.deltaY * 0.0015)
      setViewState((current) => {
        const base = current.project === projectId ? current.view : loadViewport(projectId)
        const next = zoomAt(base, base.scale * factor, px, py)
        saveViewport(projectId, next)
        return { project: projectId, view: next }
      })
    }
    element.addEventListener('wheel', onWheel, { passive: false })
    return () => element.removeEventListener('wheel', onWheel)
  }, [hasCanvas, projectId])

  if (!detail) {
    return (
      <div className="grid flex-1 place-items-center p-8">
        <div className="text-center">
          <h1 className="font-heading mb-2 text-xl">
            Welcome to Grid
          </h1>
          <p className="mb-4 text-sm text-muted-foreground">
            Create a project to start an agent card.
          </p>
          <Button onClick={onNewProject}>
            <Plus />
            New project
          </Button>
        </div>
      </div>
    )
  }

  const cards = detail.project.cards
  const roots = cards.filter((card) => !card.parent)
  // A worker with an assignment the lead is still waiting for ('sent') gets an animated connector.
  const activeAssignments = new Set(
    detail.assignments
      .filter((assignment) => assignment.status === 'sent')
      .map((assignment) => assignment.worker),
  )

  const changeView = (next: (current: Viewport) => Viewport, persist = true) => {
    if (!projectId) return
    setViewState((current) => {
      const base = current.project === projectId ? current.view : loadViewport(projectId)
      const value = next(base)
      if (persist) saveViewport(projectId, value)
      else clearViewport(projectId)
      return { project: projectId, view: value }
    })
  }

  const fitCards = () => {
    const canvas = canvasRef.current
    const content = contentRef.current
    if (!canvas || !content) return
    changeView(() =>
      fitView(canvas.clientWidth, canvas.clientHeight, content.offsetWidth, content.offsetHeight),
    )
  }

  const addCard = async () => {
    if (!api) return
    setBusy(true)
    setError('')
    try {
      await api.addCard(detail.project.id, {
        name: name.trim(),
        ...(parent && { parent }),
        ...(device !== 'local' && { device }),
      })
      await useApp.getState().refreshDetail()
      setAddOpen(false)
      setName('')
      setParent('')
      setDevice('local')
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : 'The request failed')
    } finally {
      setBusy(false)
    }
  }

  const startPan = (event: ReactPointerEvent<HTMLDivElement>) => {
    if (event.button !== 0) return
    const target = event.target as Element | null
    if (target?.closest('[data-card],button,a,input,textarea')) return
    const element = canvasRef.current
    if (!element || !target || !element.contains(target)) return
    element.setPointerCapture(event.pointerId)
    drag.current = {
      lastX: event.clientX,
      lastY: event.clientY,
      pointerId: event.pointerId,
    }
    setPanning(true)
  }

  const movePan = (event: ReactPointerEvent<HTMLDivElement>) => {
    const current = drag.current
    if (!current || current.pointerId !== event.pointerId) return
    const dx = event.clientX - current.lastX
    const dy = event.clientY - current.lastY
    current.lastX = event.clientX
    current.lastY = event.clientY
    changeView((value) => panBy(value, dx, dy))
  }

  const endPan = (event: ReactPointerEvent<HTMLDivElement>) => {
    const current = drag.current
    if (!current || current.pointerId !== event.pointerId) return
    drag.current = null
    setPanning(false)
    const element = canvasRef.current
    if (element?.hasPointerCapture(event.pointerId)) {
      element.releasePointerCapture(event.pointerId)
    }
  }

  return (
    <section className="flex min-h-0 min-w-0 max-w-full flex-1 flex-col overflow-hidden">
      <div className="flex min-h-12 shrink-0 flex-wrap items-center justify-between gap-2 border-b px-4 py-1.5">
        <div className="min-w-0">
          <h1 className="truncate font-heading font-medium">
            {detail.project.name}
          </h1>
        </div>
        <div className="flex min-w-0 items-center gap-2">
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <Button variant="outline" size="sm">
                Project
                <ChevronDown />
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" className="w-56">
              <DropdownMenuLabel>Project actions</DropdownMenuLabel>
              <DropdownMenuItem
                onSelect={async () => {
                  setMemoryOpen(true)
                  if (api && projectId) {
                    setMemoryBusy(true)
                    try {
                      setMemoryText(await api.projectMemory(projectId))
                    } catch {
                      setMemoryText('')
                    } finally {
                      setMemoryBusy(false)
                    }
                  }
                }}
              >
                <BookOpen />
                Memory
              </DropdownMenuItem>
              <DropdownMenuItem onSelect={() => setPromptsOpen(true)}>
                <FileText />
                Project prompts
              </DropdownMenuItem>
              <DropdownMenuItem
                onSelect={() => {
                  setCloneName(`${detail.project.name} Copy`)
                  setCloneError('')
                  setCloneOpen(true)
                }}
              >
                <Copy />
                Clone
              </DropdownMenuItem>
              <DropdownMenuItem onSelect={() => setSettingsOpen(true)}>
                <Settings />
                Project settings
              </DropdownMenuItem>
              <DropdownMenuItem onSelect={() => setDevicesOpen(true)}>
                <MonitorCog />
                Project devices
              </DropdownMenuItem>
              <DropdownMenuSeparator />
              <DropdownMenuLabel>Reset</DropdownMenuLabel>
              <DropdownMenuItem
                disabled={resetBusy}
                onSelect={() => {
                  if (!api || !projectId) return
                  setResetBusy(true)
                  void api
                    .resetProjectStatus(projectId)
                    .then(async (res) => {
                      await useApp.getState().refreshDetail()
                      toast.success(`Reset status on ${res.cards.length} card${res.cards.length === 1 ? '' : 's'}`)
                    })
                    .catch((caught) => {
                      toast.error(caught instanceof Error ? caught.message : 'Could not reset status')
                    })
                    .finally(() => setResetBusy(false))
                }}
              >
                <RotateCcw />
                Reset status
              </DropdownMenuItem>
              <DropdownMenuItem
                variant="destructive"
                disabled={resetBusy}
                onSelect={() => setResetChatsOpen(true)}
              >
                <MessageSquareOff />
                Reset chats
              </DropdownMenuItem>
              <DropdownMenuSeparator />
              <DropdownMenuItem
                variant="destructive"
                onSelect={() => {
                  setDeleteConfirm('')
                  setDeleteError('')
                  setDeleteOpen(true)
                }}
              >
                <Trash2 />
                Delete project
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
          <Button
            variant={showMedia ? 'secondary' : 'outline'}
            size="sm"
            className="max-[1100px]:hidden"
            onClick={toggleMedia}
          >
            <FolderOpen />
            Media
          </Button>
          <Button
            variant="outline"
            size="sm"
            className="max-[1100px]:hidden"
            disabled={refreshBusy}
            onClick={() => {
              setRefreshBusy(true)
              void Promise.all([
                useApp.getState().refreshProjects(),
                useApp.getState().refreshDetail(),
              ])
                .catch((caught) => {
                  toast.error(caught instanceof Error ? caught.message : 'Could not refresh cards')
                })
                .finally(() => setRefreshBusy(false))
            }}
            title="Refresh cards and project status"
          >
            <RefreshCw className={refreshBusy ? 'animate-spin' : undefined} />
            Refresh
          </Button>
          <Button
            variant="outline"
            size="sm"
            className="max-[1100px]:hidden"
            onClick={onGit}
          >
            <GitBranch />
            Git
          </Button>
          <DropdownMenu>
            <Tooltip>
              <TooltipTrigger asChild>
                <DropdownMenuTrigger asChild>
                  <Button
                    variant="outline"
                    size="icon-sm"
                    className="hidden max-[1100px]:inline-flex"
                    aria-label="More project actions"
                  >
                    <MoreHorizontal />
                  </Button>
                </DropdownMenuTrigger>
              </TooltipTrigger>
              <TooltipContent>More project actions</TooltipContent>
            </Tooltip>
            <DropdownMenuContent align="end" className="w-48">
              <DropdownMenuLabel>More project actions</DropdownMenuLabel>
              <DropdownMenuItem onSelect={toggleMedia}>
                <FolderOpen />
                Media
              </DropdownMenuItem>
              <DropdownMenuItem
                disabled={refreshBusy}
                onSelect={() => {
                  setRefreshBusy(true)
                  void Promise.all([
                    useApp.getState().refreshProjects(),
                    useApp.getState().refreshDetail(),
                  ])
                    .catch((caught) => {
                      toast.error(caught instanceof Error ? caught.message : 'Could not refresh cards')
                    })
                    .finally(() => setRefreshBusy(false))
                }}
              >
                <RefreshCw className={refreshBusy ? 'animate-spin' : undefined} />
                Refresh
              </DropdownMenuItem>
              <DropdownMenuItem onSelect={onGit}>
                <GitBranch />
                Git
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
          <Button size="sm" onClick={() => setAddOpen(true)}>
            <Plus />
            Add card
          </Button>
        </div>
      </div>
      {cards.length > 0 && (
        <div className="flex shrink-0 flex-wrap items-center justify-end gap-2 border-b bg-card/40 px-3 py-1.5">
          <span
            className="rounded-md border bg-background px-2 py-1 text-xs tabular-nums text-muted-foreground"
            aria-label={`Zoom ${Math.round(view.scale * 100)} percent`}
          >
            {Math.round(view.scale * 100)}%
          </span>
          <Tooltip>
            <TooltipTrigger asChild>
              <Button
                variant="outline"
                size="sm"
                className="max-[1100px]:hidden"
                onClick={fitCards}
              >
                <LayoutGrid />
                Auto-arrange
              </Button>
            </TooltipTrigger>
            <TooltipContent>
              Cards are arranged automatically. This fits them in view.
            </TooltipContent>
          </Tooltip>
          <Button
            variant="outline"
            size="sm"
            className="max-[1100px]:hidden"
            onClick={fitCards}
          >
            <Maximize2 />
            Fit cards
          </Button>
          <Button
            variant="outline"
            size="sm"
            className="max-[1100px]:hidden"
            onClick={() => changeView(() => resetView(), false)}
          >
            <RotateCcw />
            Reset view
          </Button>
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <Button
                variant="outline"
                size="sm"
                className="hidden max-[1100px]:inline-flex"
              >
                Canvas controls
                <ChevronDown />
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" className="w-48">
              <DropdownMenuItem
                title="Cards are arranged automatically. This fits them in view."
                onSelect={fitCards}
              >
                <LayoutGrid />
                Auto-arrange
              </DropdownMenuItem>
              <DropdownMenuItem onSelect={fitCards}>
                <Maximize2 />
                Fit cards
              </DropdownMenuItem>
              <DropdownMenuItem onSelect={() => changeView(() => resetView(), false)}>
                <RotateCcw />
                Reset view
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      )}
      <div
        ref={canvasRef}
        className={`relative min-h-0 min-w-0 max-w-full flex-1 touch-none overflow-hidden ${
          cards.length > 0
            ? panning
              ? 'cursor-grabbing select-none'
              : 'cursor-grab'
            : ''
        }`}
        style={{
          backgroundImage: 'radial-gradient(circle, var(--border) 1px, transparent 1px)',
          backgroundSize: '24px 24px',
        }}
        onPointerDown={startPan}
        onPointerMove={movePan}
        onPointerUp={endPan}
        onPointerCancel={endPan}
      >
        {cards.length === 0 ? (
          <div className="grid h-full place-items-center p-5">
            <div className="grid min-h-64 w-full max-w-xl place-items-center rounded-xl border border-dashed">
              <Button onClick={() => setAddOpen(true)}>
                <Plus />
                Add the first card
              </Button>
            </div>
          </div>
        ) : (
          <>
            <div
              ref={contentRef}
              className="absolute left-0 top-0 w-max"
              style={{
                transform: `translate(${view.x}px, ${view.y}px) scale(${view.scale})`,
                transformOrigin: '0 0',
              }}
            >
              <div className="flex w-max items-start gap-5 p-5">
                {roots.map((root) => (
                  <div key={root.id} className="flex flex-col items-center">
                    <Card card={root} />
                    {cards.some((card) => card.parent === root.id) && (
                      <div className="h-6 w-px bg-border" />
                    )}
                    <div className="flex items-start gap-4">
                      {cards
                        .filter((card) => card.parent === root.id)
                        .map((worker) => (
                          <div
                            key={worker.id}
                            className={`relative pt-4 before:absolute before:inset-x-0
                              before:top-0 before:h-px
                              after:absolute after:top-0 after:left-1/2 after:h-4
                              after:w-px
                              ${
                                activeAssignments.has(worker.id)
                                  ? 'before:animate-pulse before:bg-primary/70 after:animate-pulse after:bg-primary/70'
                                  : 'before:bg-border after:bg-border'
                              }`}
                          >
                            <Card card={worker} />
                          </div>
                        ))}
                    </div>
                  </div>
                ))}
              </div>
              {showMedia && (
                <div className="mt-6 flex justify-center">
                  <MediaViewerCard />
                </div>
              )}
            </div>
          </>
        )}
      </div>
      <SettingsDialog open={settingsOpen} onOpenChange={setSettingsOpen} />
      <PromptsDialog
        open={promptsOpen}
        onOpenChange={setPromptsOpen}
        project={projectId ?? undefined}
      />
      <DevicesDialog open={devicesOpen} onOpenChange={setDevicesOpen} />
      <Dialog open={resetChatsOpen} onOpenChange={setResetChatsOpen}>
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle>Reset all chats?</DialogTitle>
            <DialogDescription>
              This stops running agents and starts a fresh chat session on every card in {detail.project.name}. Notes, plans, and scripts stay on disk.
            </DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button variant="outline" onClick={() => setResetChatsOpen(false)} disabled={resetBusy}>
              Cancel
            </Button>
            <Button
              variant="destructive"
              disabled={resetBusy}
              onClick={() => {
                if (!api || !projectId) return
                setResetBusy(true)
                void api
                  .resetProjectChats(projectId)
                  .then(async (res) => {
                    setResetChatsOpen(false)
                    await useApp.getState().refreshDetail()
                    toast.success(`Reset chats on ${res.cards.length} card${res.cards.length === 1 ? '' : 's'}`)
                  })
                  .catch((caught) => {
                    toast.error(caught instanceof Error ? caught.message : 'Could not reset chats')
                  })
                  .finally(() => setResetBusy(false))
              }}
            >
              Reset chats
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <Dialog
        open={deleteOpen}
        onOpenChange={(open) => {
          if (!deleteBusy) {
            setDeleteConfirm('')
            setDeleteError('')
            setDeleteOpen(open)
          }
        }}
      >
        <DialogContent className="max-w-md">
          <DialogHeader>
            <DialogTitle>Delete {detail.project.name}?</DialogTitle>
            <DialogDescription>
              This permanently deletes every card, chat, note, plan, script, and the whole task
              history of {detail.project.name}, and stops its running cards. Your working folder
              and code repository are kept. This cannot be undone.
            </DialogDescription>
          </DialogHeader>
          <div className="space-y-2">
            <Label htmlFor="delete-confirm">
              Type the project ID{' '}
              <span className="font-mono">{projectId}</span> to confirm
            </Label>
            <Input
              id="delete-confirm"
              value={deleteConfirm}
              onChange={(event) => setDeleteConfirm(event.target.value)}
              placeholder={projectId ?? ''}
              autoComplete="off"
            />
            {deleteError && (
              <p className="text-xs text-destructive">{deleteError}</p>
            )}
          </div>
          <DialogFooter>
            <Button
              variant="outline"
              disabled={deleteBusy}
              onClick={() => setDeleteOpen(false)}
            >
              Cancel
            </Button>
            <Button
              variant="destructive"
              disabled={deleteBusy || deleteConfirm !== projectId || !api || !projectId}
              onClick={async () => {
                if (!api || !projectId || deleteConfirm !== projectId) return
                setDeleteBusy(true)
                setDeleteError('')
                const projectName = detail.project.name
                try {
                  await api.deleteProject(projectId)
                  setDeleteOpen(false)
                  await useApp.getState().refreshProjects()
                  toast.success(`Deleted project ${projectName}`)
                } catch (caught) {
                  setDeleteError(
                    caught instanceof Error ? caught.message : 'Could not delete project',
                  )
                } finally {
                  setDeleteBusy(false)
                }
              }}
            >
              {deleteBusy && <Loader2 className="animate-spin" />}
              Delete project
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <Dialog open={memoryOpen} onOpenChange={setMemoryOpen}>
        <DialogContent className="max-w-xl">
          <DialogHeader>
            <DialogTitle>Project memory</DialogTitle>
            <DialogDescription>
              Shared per-project notes (`memory.md`) stored for {detail.project.name}.
            </DialogDescription>
          </DialogHeader>
          <div className="max-h-64 overflow-auto rounded-md border bg-muted/20 p-3">
            {memoryBusy && !memoryText ? (
              <p className="text-xs text-muted-foreground">Loading…</p>
            ) : memoryText.trim() ? (
              <pre className="whitespace-pre-wrap break-words font-mono text-xs">
                {memoryText}
              </pre>
            ) : (
              <p className="text-xs text-muted-foreground">No shared memory saved yet.</p>
            )}
          </div>
          <div className="space-y-2">
            <Textarea
              value={memorySnippet}
              onChange={(event) => setMemorySnippet(event.target.value)}
              placeholder="Add an important fact or decision to remember for this project…"
              className="min-h-16 text-xs"
            />
          </div>
          <DialogFooter>
            <Button variant="outline" onClick={() => setMemoryOpen(false)}>
              Close
            </Button>
            <Button
              disabled={memoryBusy || !memorySnippet.trim() || !api || !projectId}
              onClick={async () => {
                if (!api || !projectId || !memorySnippet.trim()) return
                setMemoryBusy(true)
                try {
                  const updated = await api.promoteMemory(projectId, memorySnippet.trim(), 'human')
                  setMemoryText(updated)
                  setMemorySnippet('')
                } finally {
                  setMemoryBusy(false)
                }
              }}
            >
              Save to memory
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <Dialog
        open={cloneOpen}
        onOpenChange={(open) => {
          if (!cloneBusy) {
            setCloneError('')
            setCloneOpen(open)
          }
        }}
      >
        <DialogContent>
          <DialogHeader>
            <DialogTitle>Clone project without chat</DialogTitle>
            <DialogDescription>
              Copies cards, refined prompts, positions, and dependencies into a new project without chat logs or old notes.
            </DialogDescription>
          </DialogHeader>
          <div className="space-y-2">
            <Label htmlFor="clone-name">New project name</Label>
            <Input
              id="clone-name"
              value={cloneName}
              onChange={(event) => setCloneName(event.target.value)}
              placeholder="e.g. Bugfix Template"
            />
            {cloneError && (
              <p className="text-xs text-destructive">{cloneError}</p>
            )}
          </div>
          <DialogFooter>
            <Button
              variant="outline"
              disabled={cloneBusy}
              onClick={() => setCloneOpen(false)}
            >
              Cancel
            </Button>
            <Button
              disabled={cloneBusy || !cloneName.trim() || !api || !projectId}
              onClick={async () => {
                if (!api || !projectId) return
                setCloneBusy(true)
                setCloneError('')
                try {
                  const created = await api.cloneTemplate(projectId, cloneName.trim())
                  setCloneOpen(false)
                  await useApp.getState().refreshProjects()
                  await useApp.getState().openProject(created.id)
                } catch (caught) {
                  setCloneError(
                    caught instanceof Error ? caught.message : 'Could not clone project',
                  )
                } finally {
                  setCloneBusy(false)
                }
              }}
            >
              {cloneBusy && <Loader2 className="animate-spin" />}
              Clone
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
      <Dialog
        open={addOpen}
        onOpenChange={(open) => {
          if (!busy) {
            setError('')
            setAddOpen(open)
          }
        }}
      >
        <DialogContent>
          <DialogHeader>
            <DialogTitle>
              Add card
            </DialogTitle>
            <DialogDescription>
              Create a lead card or a worker under another card.
            </DialogDescription>
          </DialogHeader>
          <div className="space-y-3">
            <div className="space-y-1">
              <Label htmlFor="card-name">
                Name
              </Label>
              <Input
                id="card-name"
                value={name}
                onChange={(event) => setName(event.target.value)}
              />
            </div>
            <div className="space-y-1">
              <Label>
                Device
              </Label>
              <Select value={device} onValueChange={setDevice}>
                <SelectTrigger className="w-full">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="local">
                    This machine
                  </SelectItem>
                  {detail.project.devices.map((item) => (
                    <SelectItem key={item.id} value={item.id}>
                      {item.id}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
            <div className="space-y-1">
              <Label>
                Parent (optional)
              </Label>
              <Select
                value={parent || 'none'}
                onValueChange={(value) => {
                  setParent(value === 'none' ? '' : value)
                }}
              >
                <SelectTrigger className="w-full">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="none">
                    No parent
                  </SelectItem>
                  {cards.map((card) => (
                    <SelectItem key={card.id} value={card.id}>
                      {card.name}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            </div>
          </div>
          {error && (
            <Alert variant="destructive">
              <AlertDescription>
                {error}
              </AlertDescription>
            </Alert>
          )}
          <DialogFooter>
            <Button
              variant="outline"
              disabled={busy}
              onClick={() => setAddOpen(false)}
            >
              Cancel
            </Button>
            <Button
              disabled={busy || !name.trim()}
              onClick={() => void addCard()}
            >
              {busy && <Loader2 className="animate-spin" />}
              Add card
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </section>
  )
}
