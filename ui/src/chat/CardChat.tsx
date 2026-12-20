import { useCallback, useEffect, useMemo, useState } from 'react'
import { AssistantRuntimeProvider, useExternalStoreRuntime } from '@assistant-ui/react'
import type { ExternalStoreAdapter, ThreadMessageLike } from '@assistant-ui/react'
import { Loader2, Square, Unlock } from 'lucide-react'
import { toast } from 'sonner'
import { Thread } from '@/components/assistant-ui/elements/thread.aui'
import { Button } from '@/components/ui/button'

import { useApp } from '../state/store'
import { emptyCardView, lastUserText } from '../state/events'
import {
  ChatRowsProvider,
  ChatSystemMessage,
  WaitingForModel,
} from './ChatRows'
import { toThreadMessages } from './convert'

type Props = {
  cardId: string
  onChangeModel: () => void
}

type ThreadPart = Exclude<ThreadMessageLike['content'], string>[number]

const EMPTY_VIEW = emptyCardView()

const NO_REPLY_PLACEHOLDER = '(no reply text)'
const EMPTY_REPLY_TEXT = 'Worker finished with no text output'

function toolNames(parts: readonly ThreadPart[]): string[] {
  const names: string[] = []
  for (const part of parts) {
    if (part.type === 'tool-call') {
      const record = part as unknown as { toolName?: string }
      names.push(record.toolName ?? 'tool')
    }
  }
  return names
}

function toolSummaryLine(names: string[]): string {
  const counts = new Map<string, number>()
  for (const name of names) {
    counts.set(name, (counts.get(name) ?? 0) + 1)
  }
  return [...counts.entries()]
    .map(([name, count]) => (count > 1 ? `${name} ×${count}` : name))
    .join(', ')
}

function emptyReplyText(names: string[]): string {
  if (names.length === 0) return EMPTY_REPLY_TEXT
  return `${EMPTY_REPLY_TEXT}\n\nTools used: ${toolSummaryLine(names)}`
}

/**
 * Replaces the engine's `(no reply text)` placeholder and gives an empty
 * assistant reply a clear message plus a summary of the tools it ran.
 */
function polishMessages(messages: ThreadMessageLike[]): ThreadMessageLike[] {
  return messages.map((message) => {
    if (typeof message.content === 'string') {
      if (!message.content.includes(NO_REPLY_PLACEHOLDER)) return message
      return {
        ...message,
        content: message.content.replaceAll(
          NO_REPLY_PLACEHOLDER,
          EMPTY_REPLY_TEXT,
        ),
      }
    }

    const parts = message.content
    const names = toolNames(parts)
    const running = message.status?.type === 'running'
    let changed = false
    let nextParts: ThreadPart[] = parts.map((part): ThreadPart => {
      if (part.type !== 'text') return part
      const raw = (part as unknown as { text: string }).text
      let text = raw.replaceAll(NO_REPLY_PLACEHOLDER, EMPTY_REPLY_TEXT)
      if (message.role === 'assistant' && !running && text.trim() === '') {
        text = emptyReplyText(names)
      }
      if (text === raw) return part
      changed = true
      return { ...part, text } as ThreadPart
    })

    if (
      message.role === 'assistant' &&
      !running &&
      !nextParts.some(
        (part) =>
          part.type === 'text' &&
          ((part as unknown as { text?: string }).text ?? '').trim() !== '',
      )
    ) {
      nextParts = [{ type: 'text', text: emptyReplyText(names) } as ThreadPart, ...nextParts]
      changed = true
    }

    return changed ? { ...message, content: nextParts } : message
  })
}

/** The waiting row without its own stop button; the chat has one clear Stop control. */
function WaitingWithoutStop() {
  return (
    <div className="[&_button]:hidden">
      <WaitingForModel />
    </div>
  )
}

export function CardChat({ cardId, onChangeModel }: Props) {
  const api = useApp((state) => state.api)
  const projectId = useApp((state) => state.detail?.project.id)
  const storedView = useApp((state) => state.views[cardId])
  const view = storedView ?? EMPTY_VIEW
  const isWorker = useApp(
    (state) =>
      state.detail?.project.cards.find((card) => card.id === cardId)?.parent !=
      null,
  )
  const [directChat, setDirectChat] = useState(false)
  const [stopping, setStopping] = useState(false)
  // A worker card starts locked again whenever another card is shown.
  useEffect(() => {
    setDirectChat(false)
  }, [cardId])
  const locked = isWorker && !directChat
  const messages = useMemo(
    () => polishMessages(toThreadMessages(view.items)),
    [view.items],
  )
  const retryText = lastUserText(view)
  const retry = useCallback(async () => {
    if (!retryText || !api || !projectId) return
    try {
      await api.sendMessage(projectId, cardId, retryText)
      await useApp.getState().refreshDetail()
    } catch (caught) {
      toast.error(
        caught instanceof Error ? caught.message : 'Could not retry the message',
      )
      throw caught
    }
  }, [api, cardId, projectId, retryText])
  const stop = useCallback(async () => {
    if (!api || !projectId) return
    try {
      await api.abortCard(projectId, cardId)
      await useApp.getState().refreshDetail()
    } catch (caught) {
      toast.error(
        caught instanceof Error ? caught.message : 'Could not stop the run',
      )
      throw caught
    }
  }, [api, cardId, projectId])
  const stopFromControl = useCallback(async () => {
    setStopping(true)
    try {
      await stop()
    } catch {
      // The error was already shown as a toast.
    } finally {
      setStopping(false)
    }
  }, [stop])
  const adapter = useMemo<ExternalStoreAdapter<ThreadMessageLike>>(() => ({
    messages,
    isRunning: view?.running ?? false,
    convertMessage: (message) => message,
    onNew: async (message) => {
      if (!api || !projectId) throw new Error('The project is not open')
      const text = message.content
        .filter((part) => part.type === 'text')
        .map((part) => part.text)
        .join('\n')
      try {
        await api.sendMessage(projectId, cardId, text)
        await useApp.getState().refreshDetail()
      } catch (caught) {
        toast.error(caught instanceof Error ? caught.message : 'Could not send the message')
        throw caught
      }
    },
    onCancel: async () => {
      if (!api || !projectId) return
      try {
        await api.abortCard(projectId, cardId)
        await useApp.getState().refreshDetail()
      } catch (caught) {
        toast.error(caught instanceof Error ? caught.message : 'Could not stop the run')
        throw caught
      }
    },
  }), [api, cardId, messages, projectId, view?.running])
  const runtime = useExternalStoreRuntime(adapter)

  return (
    <ChatRowsProvider
      view={view}
      onChangeModel={onChangeModel}
      onRetry={retryText ? retry : null}
      onStop={stop}
    >
      <AssistantRuntimeProvider runtime={runtime}>
        <div
          className={[
            'relative flex h-full min-h-0 flex-col',
            // Bottom padding for the message list, so the composer never
            // overlaps the last line of a reply.
            '[&_[data-slot=aui\\_message-group]]:mb-24',
            // The chat shows one Stop control above the thread, not one in the
            // composer and another in the waiting row.
            '[&_.aui-composer-cancel]:hidden',
            // A locked worker card keeps its composer out of reach.
            locked && '[&_[data-slot=aui\\_composer-shell]]:hidden',
          ]
            .filter(Boolean)
            .join(' ')}
        >
          {view.running && (
            <div className="flex shrink-0 items-center justify-between gap-2 border-b bg-muted/30 px-3 py-1.5">
              <span className="flex items-center gap-1.5 text-xs text-muted-foreground">
                <Loader2 className="size-3.5 animate-spin text-primary" />
                Run in progress
              </span>
              <Button
                size="xs"
                variant="outline"
                disabled={stopping}
                onClick={() => void stopFromControl()}
              >
                <Square />
                Stop
              </Button>
            </div>
          )}
          <Thread
            autoFocus={false}
            components={{
              SystemMessage: ChatSystemMessage,
              BeforeComposer: WaitingWithoutStop,
            }}
          />
          {locked && (
            <div className="absolute inset-x-0 bottom-0 z-10 bg-background px-4 pb-4 pt-3 md:pb-6">
              <div className="mx-auto w-full max-w-2xl rounded-2xl border bg-muted/30 px-3 py-2.5">
                <p className="text-xs text-muted-foreground">
                  This is a worker card. Messages sent here go straight to the
                  worker; Main only sees the worker&apos;s next assignment report.
                </p>
                <Button
                  size="sm"
                  variant="outline"
                  className="mt-2"
                  onClick={() => setDirectChat(true)}
                >
                  <Unlock />
                  Enable direct chat
                </Button>
              </div>
            </div>
          )}
        </div>
      </AssistantRuntimeProvider>
    </ChatRowsProvider>
  )
}
