import { createContext, useContext, useEffect, useMemo, useState } from 'react'
import type { PropsWithChildren } from 'react'
import { AlertCircle, RefreshCw, Square, TriangleAlert } from 'lucide-react'
import {
  useAuiState,
} from '@assistant-ui/react'
import { Alert, AlertDescription } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { WAIT_WARNING_MS, formatElapsed } from '../state/elapsed'
import type { CardView } from '../state/events'

type ChatRowsValue = {
  latestErrorId: string | null
  running: boolean
  retry: (() => Promise<void>) | null
  onChangeModel: () => void
  waiting: boolean
  runStartedMs: number | null
  stop: () => Promise<void>
}

const ChatRowsContext = createContext<ChatRowsValue | null>(null)

type ProviderProps = PropsWithChildren<{
  view: CardView
  onChangeModel: () => void
  onRetry: (() => Promise<void>) | null
  onStop: () => Promise<void>
}>

export function ChatRowsProvider({
  children,
  view,
  onChangeModel,
  onRetry,
  onStop,
}: ProviderProps) {
  const latestErrorId = useMemo(() => {
    for (let index = view.items.length - 1; index >= 0; index -= 1) {
      const item = view.items[index]
      if (item.kind === 'error') return item.id
    }
    return null
  }, [view.items])
  const value = useMemo<ChatRowsValue>(() => ({
    latestErrorId,
    running: view.running,
    retry: onRetry,
    onChangeModel,
    waiting: view.waiting,
    runStartedMs: view.run_started_ms,
    stop: onStop,
  }), [
    latestErrorId,
    onChangeModel,
    onRetry,
    onStop,
    view.run_started_ms,
    view.running,
    view.waiting,
  ])

  return (
    <ChatRowsContext.Provider value={value}>
      {children}
    </ChatRowsContext.Provider>
  )
}

export function ChatSystemMessage() {
  const rows = useContext(ChatRowsContext)
  const id = useAuiState((state) => state.message.id)
  const content = useAuiState((state) => state.message.content)
  const custom = useAuiState((state) => state.message.metadata.custom)
  if (!rows) return null

  const text = content
    .filter((part) => part.type === 'text')
    .map((part) => part.text)
    .join('')
  const kind = custom?.kind
  if (kind === 'error') {
    return (
      <Alert variant="destructive">
        <AlertCircle />
        <AlertDescription className="space-y-2">
          <p>
            {text}
          </p>
          {id === rows.latestErrorId && (
            <div className="flex flex-wrap gap-2">
              <Button
                size="sm"
                variant="outline"
                onClick={rows.onChangeModel}
              >
                Change model
              </Button>
              {rows.retry && (
                <Button
                  size="sm"
                  variant="outline"
                  disabled={rows.running}
                  onClick={() => void rows.retry?.()}
                >
                  <RefreshCw />
                  Retry
                </Button>
              )}
            </div>
          )}
        </AlertDescription>
      </Alert>
    )
  }
  if (kind === 'notice' && custom?.level === 'warning') {
    return (
      <Alert className="border-amber-500/50 text-amber-300">
        <TriangleAlert className="text-amber-400" />
        <AlertDescription>
          {text}
        </AlertDescription>
      </Alert>
    )
  }
  return (
    <p className="px-2 text-center text-xs text-muted-foreground">
      {text}
    </p>
  )
}

export function WaitingForModel() {
  const rows = useContext(ChatRowsContext)
  const [now, setNow] = useState(Date.now())

  useEffect(() => {
    if (!rows?.waiting) return
    setNow(Date.now())
    const timer = window.setInterval(() => setNow(Date.now()), 1000)
    return () => window.clearInterval(timer)
  }, [rows?.waiting])

  if (!rows?.waiting || rows.runStartedMs === null) return null
  const elapsed = Math.max(0, now - rows.runStartedMs)

  return (
    <div className="mx-2 mb-3 rounded-lg border px-3 py-2 text-sm">
      <div className="flex items-center gap-2">
        <span className="size-2 animate-pulse rounded-full bg-muted-foreground" />
        <span className="text-muted-foreground">
          Waiting for the model… {formatElapsed(elapsed)}
        </span>
        <Button
          size="xs"
          variant="ghost"
          className="ml-auto"
          onClick={() => void rows.stop()}
        >
          <Square />
          Stop
        </Button>
      </div>
      {elapsed >= WAIT_WARNING_MS && (
        <p className="mt-1 text-xs text-amber-300">
          Still waiting. The model may be slow or stuck.
        </p>
      )}
    </div>
  )
}
