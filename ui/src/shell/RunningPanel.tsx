import {
  memo,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from 'react'
import { AlertCircle, ExternalLink, RotateCw, Square } from 'lucide-react'

import { Alert, AlertDescription, AlertTitle } from '@/components/ui/alert'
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

import type {
  RunningBackground,
  RunningEngine,
  RunningRecent,
  RunningShell,
} from '../api/types'
import {
  pruneRunningRowErrors,
  runningSectionEmptyText,
  runningEngineAction,
  runningElapsed,
  runningRowKey,
} from '../state/running'
import { useApp } from '../state/store'

type StopDialog =
  | { kind: 'shell-ai'; rowId: string; project: string; card: string; label: string }
  | { kind: 'shell-runner'; rowId: string; project: string; card: string; label: string }
  | { kind: 'background'; rowId: string; id: string; label: string }
  | { kind: 'engine'; rowId: string; project: string; card: string; label: string }
  | { kind: 'engine-chat'; rowId: string; project: string; chat: string; label: string }

function formatElapsed(milliseconds: number): string {
  const seconds = Math.floor(milliseconds / 1000)
  if (seconds < 60) return `${seconds}s`
  const minutes = Math.floor(seconds / 60)
  if (minutes < 60) return `${minutes}m ${seconds % 60}s`
  const hours = Math.floor(minutes / 60)
  return `${hours}h ${minutes % 60}m`
}

function formatBytes(bytes: number | null): string {
  if (bytes === null) return 'memory —'
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KiB`
  if (bytes < 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MiB`
  return `${(bytes / (1024 * 1024 * 1024)).toFixed(1)} GiB`
}

function formatCpu(cpu: number | null): string {
  return cpu === null ? 'CPU —' : `CPU ${cpu.toFixed(1)}%`
}

function formatStarted(startedMs: number): string {
  return new Date(startedMs).toLocaleTimeString([], {
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  })
}

const OutputTail = memo(function OutputTail({
  text,
  live = false,
}: {
  text: string
  live?: boolean
}) {
  const ref = useRef<HTMLPreElement>(null)
  const atBottom = useRef(true)

  useEffect(() => {
    if (!live || !atBottom.current) return
    const element = ref.current
    if (element) element.scrollTop = element.scrollHeight
  }, [text, live])

  return (
    <pre
      ref={ref}
      onScroll={(event) => {
        const element = event.currentTarget
        atBottom.current =
          element.scrollHeight - element.scrollTop - element.clientHeight < 24
      }}
      className="max-h-32 min-h-8 overflow-auto whitespace-pre-wrap break-words rounded-md bg-muted/50 p-2 font-mono text-[11px] leading-relaxed"
    >
      {text || 'No output'}
    </pre>
  )
})

function Section({
  title,
  count,
  empty,
  className = '',
  children,
}: {
  title: string
  count: number
  empty: string
  className?: string
  children: ReactNode
}) {
  return (
    <section className={`min-w-0 rounded-xl border bg-card ${className}`}>
      <div className="flex h-10 items-center justify-between border-b px-3">
        <h2 className="font-heading text-sm font-semibold">{title}</h2>
        <Badge variant="secondary" className="tabular-nums">{count}</Badge>
      </div>
      {count === 0 ? (
        <div className="p-4 text-sm text-muted-foreground">{empty}</div>
      ) : (
        <div className="max-h-[420px] space-y-2 overflow-y-auto p-2">
          {children}
        </div>
      )}
    </section>
  )
}

export function RunningPanel() {
  const api = useApp((state) => state.api)
  const view = useApp((state) => state.running)
  const routeMissing = useApp((state) => state.runningRouteMissing)
  const runningError = useApp((state) => state.runningError)
  const [now, setNow] = useState(() => Date.now())
  const [stopDialog, setStopDialog] = useState<StopDialog | null>(null)
  const [stopping, setStopping] = useState(false)
  const [rowErrors, setRowErrors] = useState<Record<string, string>>({})
  const [openCardErrors, setOpenCardErrors] = useState<Record<string, string>>({})

  useEffect(() => {
    let timer: ReturnType<typeof setInterval> | null = null
    const start = () => {
      if (timer !== null || typeof document === 'undefined' || document.hidden) return
      setNow(Date.now())
      timer = setInterval(() => {
        if (typeof document !== 'undefined' && document.hidden) return
        setNow(Date.now())
      }, 1000)
    }
    const stop = () => {
      if (timer !== null) {
        clearInterval(timer)
        timer = null
      }
    }
    const handleVisibility = () => {
      if (document.hidden) stop()
      else {
        setNow(Date.now())
        start()
      }
    }
    start()
    document.addEventListener('visibilitychange', handleVisibility)
    return () => {
      stop()
      document.removeEventListener('visibilitychange', handleVisibility)
    }
  }, [])

  useEffect(() => {
    setRowErrors((current) => pruneRunningRowErrors(current, view))
  }, [view.shells, view.background, view.engines])

  const setRowError = (key: string, message: string) => {
    setRowErrors((current) => ({ ...current, [key]: message }))
  }

  const openCard = useCallback(async (project: string, card: string) => {
    const key = `${project}:${card}`
    setOpenCardErrors((current) => {
      const next = { ...current }
      delete next[key]
      return next
    })
    await useApp.getState().openProject(project)
    const state = useApp.getState()
    if (state.openId !== project) {
      setOpenCardErrors((current) => ({
        ...current,
        [key]: 'Project not found',
      }))
      return
    }
    if (!state.detail?.project.cards.some((item) => item.id === card)) {
      setOpenCardErrors((current) => ({
        ...current,
        [key]: 'Card not found',
      }))
      return
    }
    useApp.getState().closeRunning()
    useApp.getState().expand(card)
  }, [])

  const confirmStop = async () => {
    if (!stopDialog || !api) return
    setStopping(true)
    try {
      if (stopDialog.kind === 'shell-ai') {
        await api.abortCard(stopDialog.project, stopDialog.card)
        setRowErrors((current) => {
          const next = { ...current }
          delete next[runningRowKey('shell', stopDialog.rowId)]
          return next
        })
      } else if (stopDialog.kind === 'shell-runner') {
        await api.stopCard(stopDialog.project, stopDialog.card)
        setRowErrors((current) => {
          const next = { ...current }
          delete next[runningRowKey('shell', stopDialog.rowId)]
          return next
        })
      } else if (stopDialog.kind === 'background') {
        await api.stopBackgroundProcess(stopDialog.id)
        setRowErrors((current) => {
          const next = { ...current }
          delete next[runningRowKey('background', stopDialog.rowId)]
          return next
        })
      } else if (stopDialog.kind === 'engine-chat') {
        const answer = await api.abortProjectChat(stopDialog.project, stopDialog.chat)
        if (!answer.aborted) {
          setRowError(runningRowKey('engine', stopDialog.rowId), 'No reply is running.')
        } else {
          setRowErrors((current) => {
            const next = { ...current }
            delete next[runningRowKey('engine', stopDialog.rowId)]
            return next
          })
        }
      } else {
        await api.stopCard(stopDialog.project, stopDialog.card)
        setRowErrors((current) => {
          const next = { ...current }
          delete next[runningRowKey('engine', stopDialog.rowId)]
          return next
        })
      }
      await useApp.getState().refreshRunning(true, 'after-stop')
      setStopDialog(null)
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error)
      if (stopDialog.kind === 'shell-ai') {
        setRowError(runningRowKey('shell', stopDialog.rowId), message)
      } else if (stopDialog.kind === 'shell-runner') {
        setRowError(runningRowKey('shell', stopDialog.rowId), message)
      } else if (stopDialog.kind === 'background') {
        setRowError(runningRowKey('background', stopDialog.rowId), message)
      } else if (stopDialog.kind === 'engine-chat') {
        setRowError(runningRowKey('engine', stopDialog.rowId), message)
      } else {
        setRowError(runningRowKey('engine', stopDialog.rowId), message)
      }
      setStopDialog(null)
    } finally {
      setStopping(false)
    }
  }

  const shellRow = (shell: RunningShell) => {
    const key = runningRowKey('shell', shell.id)
    const openKey = `${shell.project_id}:${shell.card_id}`
    const elapsed = runningElapsed(shell.started_ms, now)
    return (
      <article key={shell.id} className="min-w-0 rounded-lg border p-3">
        <div className="flex min-w-0 items-start justify-between gap-2">
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-1.5 text-xs">
              <Badge variant="outline">{shell.source === 'ai' ? 'AI' : 'Runner'}</Badge>
              <span className="truncate font-medium">{shell.project_name} / {shell.card_name}</span>
            </div>
            <div className="mt-1 text-[11px] text-muted-foreground">
              {shell.source === 'runner' && shell.state === 'waiting for approval'
                ? 'waiting for approval'
                : shell.state} · {formatElapsed(elapsed)}
            </div>
          </div>
          <div className="flex shrink-0 gap-1">
            <Button
              size="sm"
              variant="ghost"
              onClick={() => void openCard(shell.project_id, shell.card_id)}
            >
              <ExternalLink /> Open card
            </Button>
            <Button
              size="sm"
              variant="outline"
              onClick={() => setStopDialog(
                shell.source === 'ai'
                  ? { kind: 'shell-ai', rowId: shell.id, project: shell.project_id, card: shell.card_id, label: shell.card_name }
                  : { kind: 'shell-runner', rowId: shell.id, project: shell.project_id, card: shell.card_id, label: shell.card_name },
              )}
            >
              <Square /> Stop run
            </Button>
          </div>
        </div>
        <code className="mt-2 block max-h-20 overflow-auto whitespace-pre-wrap break-words rounded-md bg-muted/50 p-2 font-mono text-xs">
          {shell.command}
        </code>
        <div className="mt-2">
          <OutputTail text={shell.output_tail} live />
        </div>
        {rowErrors[key] && (
          <Alert variant="destructive" className="mt-2">
            <AlertCircle />
            <AlertDescription>{rowErrors[key]}</AlertDescription>
          </Alert>
        )}
        {openCardErrors[openKey] && (
          <div className="mt-2 text-xs text-destructive">{openCardErrors[openKey]}</div>
        )}
      </article>
    )
  }

  const backgroundRow = (background: RunningBackground) => {
    const key = runningRowKey('background', background.id)
    const openKey = `${background.project_id}:${background.card_id}`
    return (
      <article key={background.id} className="min-w-0 rounded-lg border p-3">
        <div className="flex min-w-0 items-start justify-between gap-2">
          <div className="min-w-0">
            <div className="truncate text-sm font-medium">{background.name} · PID {background.pid}</div>
            <div className="mt-1 text-xs text-muted-foreground">
              {background.project_name} / {background.card_name}
            </div>
            <div className="mt-1 flex flex-wrap gap-x-3 text-xs text-muted-foreground">
              <span>{background.child_count} child{background.child_count === 1 ? '' : 'ren'}</span>
              <span>{formatCpu(background.cpu_percent)}</span>
              <span>{formatBytes(background.memory_bytes)}</span>
              <span>started {formatStarted(background.started_ms)}</span>
            </div>
          </div>
          <div className="flex shrink-0 gap-1">
            <Button
              size="sm"
              variant="ghost"
              onClick={() => void openCard(background.project_id, background.card_id)}
            >
              <ExternalLink /> Open card
            </Button>
            <Button
              size="sm"
              variant="outline"
              onClick={() => setStopDialog({
                kind: 'background',
                rowId: background.id,
                id: background.id,
                label: background.name,
              })}
            >
              <Square /> Stop
            </Button>
          </div>
        </div>
        {rowErrors[key] && (
          <Alert variant="destructive" className="mt-2">
            <AlertCircle />
            <AlertDescription>{rowErrors[key]}</AlertDescription>
          </Alert>
        )}
        {openCardErrors[openKey] && (
          <div className="mt-2 text-xs text-destructive">{openCardErrors[openKey]}</div>
        )}
      </article>
    )
  }

  const engineRow = (engine: RunningEngine) => {
    const key = runningRowKey('engine', engine.id)
    const openKey = `${engine.project_id}:${engine.card_id}`
    const action = runningEngineAction(engine)
    return (
      <article key={engine.id} className="min-w-0 rounded-lg border p-3">
        <div className="flex min-w-0 items-start justify-between gap-2">
          <div className="min-w-0">
            <div className="truncate text-sm font-medium">
              {engine.project_name} / {engine.card_name}
            </div>
            <div className="mt-1 flex flex-wrap gap-x-3 text-xs text-muted-foreground">
              <span>state: {engine.state}</span>
              <span>launcher PID {engine.pid}</span>
              <span>{formatCpu(engine.cpu_percent)}</span>
              <span>{formatBytes(engine.memory_bytes)}</span>
            </div>
            {!engine.tracking && (
              <div className="mt-2 text-xs text-destructive">
                Background processes of this card cannot be tracked.
              </div>
            )}
          </div>
          <div className="flex shrink-0 gap-1">
            {action.kind === 'card' && (
              <Button
                size="sm"
                variant="ghost"
                onClick={() => void openCard(engine.project_id, engine.card_id)}
              >
                <ExternalLink /> Open card
              </Button>
            )}
            <Button
              size="sm"
              variant="outline"
              onClick={() => setStopDialog(
                action.kind === 'chat'
                  ? {
                      kind: 'engine-chat',
                      rowId: engine.id,
                      project: action.project,
                      chat: action.chat,
                      label: engine.card_name,
                    }
                  : {
                      kind: 'engine',
                      rowId: engine.id,
                      project: action.project,
                      card: action.card,
                      label: engine.card_name,
                    },
              )}
            >
              <Square /> Stop agent
            </Button>
          </div>
        </div>
        {rowErrors[key] && (
          <Alert variant="destructive" className="mt-2">
            <AlertCircle />
            <AlertDescription>{rowErrors[key]}</AlertDescription>
          </Alert>
        )}
        {openCardErrors[openKey] && (
          <div className="mt-2 text-xs text-destructive">{openCardErrors[openKey]}</div>
        )}
      </article>
    )
  }

  const recentRow = (recent: RunningRecent) => {
    const openKey = `${recent.project_id}:${recent.card_id}`
    return (
      <article key={recent.id} className="min-w-0 rounded-lg border p-3">
        <div className="flex min-w-0 items-start justify-between gap-2">
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-1.5">
              <Badge
                variant={recent.result === 'stopped' ? 'secondary' : recent.result === 'error' ? 'destructive' : 'outline'}
              >
                {recent.result}
              </Badge>
              <span className="text-xs text-muted-foreground">
                {recent.source === 'ai' ? 'AI' : 'Runner'} · {formatElapsed(recent.duration_ms)}
              </span>
            </div>
            <div className="mt-1 truncate text-xs font-medium">
              {recent.project_name} / {recent.card_name}
            </div>
          </div>
          <Button
            size="sm"
            variant="ghost"
            onClick={() => void openCard(recent.project_id, recent.card_id)}
          >
            <ExternalLink /> Open card
          </Button>
        </div>
        <code className="mt-2 block max-h-20 overflow-auto whitespace-pre-wrap break-words rounded-md bg-muted/50 p-2 font-mono text-xs">
          {recent.command}
        </code>
        <div className="mt-2">
          <OutputTail text={recent.output_tail} />
        </div>
        {openCardErrors[openKey] && (
          <div className="mt-2 text-xs text-destructive">{openCardErrors[openKey]}</div>
        )}
      </article>
    )
  }

  const shellRows = useMemo(
    () => view.shells.map(shellRow),
    [view.shells, now, rowErrors, openCardErrors, openCard],
  )
  const backgroundRows = useMemo(
    () => view.background.map(backgroundRow),
    [view.background, rowErrors, openCardErrors, openCard],
  )
  const engineRows = useMemo(
    () => view.engines.map(engineRow),
    [view.engines, rowErrors, openCardErrors, openCard],
  )
  const recentRows = useMemo(
    () => view.recent.map(recentRow),
    [view.recent, openCardErrors, openCard],
  )

  const confirmTitle =
    stopDialog?.kind === 'shell-ai'
      ? 'Stop the whole run?'
      : stopDialog?.kind === 'shell-runner'
        ? 'Stop runner command?'
        : stopDialog?.kind === 'background'
          ? 'Stop background process?'
          : stopDialog?.kind === 'engine-chat'
            ? 'Stop the reply?'
          : 'Stop agent?'

  const confirmDescription =
    stopDialog?.kind === 'shell-ai'
      ? 'Stop the whole run for this card? The engine cannot stop only this command.'
      : stopDialog?.kind === 'shell-runner'
        ? `Stop only this command on ${stopDialog.label}?`
        : stopDialog?.kind === 'background'
          ? `Stop the tracked background process for ${stopDialog.label}?`
          : stopDialog?.kind === 'engine-chat'
            ? 'Stop the reply being written. It stays in User Chat.'
          : 'If the engine does not stop in time, Grid may also stop its leftover background processes.'

  if (routeMissing) {
    return (
      <div className="flex min-h-0 flex-1 items-start justify-center overflow-y-auto p-4">
        <Alert className="max-w-xl">
          <AlertCircle />
          <AlertTitle>Running page unavailable</AlertTitle>
          <AlertDescription className="flex flex-col gap-3">
            <span>This server does not have the Running page yet. Restart Grid after updating.</span>
            <Button
              size="sm"
              variant="outline"
              className="self-start"
              onClick={() => void useApp.getState().refreshRunning(false, 'retry')}
            >
              <RotateCw /> Retry
            </Button>
          </AlertDescription>
        </Alert>
      </div>
    )
  }

  return (
    <div className="min-h-0 flex-1 overflow-y-auto p-3 sm:p-4">
      <div className="mb-3 flex items-start justify-between gap-3">
        <div>
          <h1 className="font-heading text-lg font-semibold">Running</h1>
          <p className="text-xs text-muted-foreground">
            Process tracking is for this device. Cards on another device show reported commands, but their engines and leftover processes are not tracked here.
          </p>
        </div>
        {view.loading && (
          <Badge variant="secondary">Loading</Badge>
        )}
      </div>

      {view.stale && (
        <Alert variant="destructive" className="mb-3">
          <AlertCircle />
          <AlertTitle>Running snapshot is stale</AlertTitle>
          <AlertDescription className="flex items-center justify-between gap-3">
            <span>{runningError ?? 'The server could not refresh process state.'}</span>
            <Button
              size="sm"
              variant="outline"
              onClick={() => void useApp.getState().refreshRunning(false, 'retry')}
            >
              <RotateCw /> Retry
            </Button>
          </AlertDescription>
        </Alert>
      )}

      <div className="grid grid-cols-1 gap-3 xl:grid-cols-2">
        <Section
          title="Shells"
          count={view.shells.length}
          empty={runningSectionEmptyText(view, 'shells')}
          className="xl:col-start-1 xl:row-start-1"
        >
          {shellRows}
        </Section>
        <Section
          title="Background"
          count={view.background.length}
          empty={runningSectionEmptyText(view, 'background')}
          className="xl:col-start-2 xl:row-start-1"
        >
          {backgroundRows}
        </Section>
        <Section
          title="Engines"
          count={view.engines.length}
          empty={runningSectionEmptyText(view, 'engines')}
          className="xl:col-start-2 xl:row-start-2"
        >
          {engineRows}
        </Section>
        <Section
          title="Recent"
          count={view.recent.length}
          empty={runningSectionEmptyText(view, 'recent')}
          className="xl:col-start-1 xl:row-start-2"
        >
          {recentRows}
        </Section>
      </div>

      <Dialog open={stopDialog !== null} onOpenChange={(open) => !open && setStopDialog(null)}>
        <DialogContent className="sm:max-w-md">
          <DialogHeader>
            <DialogTitle>{confirmTitle}</DialogTitle>
            <DialogDescription>{confirmDescription}</DialogDescription>
          </DialogHeader>
          <DialogFooter>
            <Button variant="outline" onClick={() => setStopDialog(null)} disabled={stopping}>
              Cancel
            </Button>
            <Button variant="destructive" onClick={() => void confirmStop()} disabled={stopping}>
              Stop
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  )
}
