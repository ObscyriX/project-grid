import { useCallback, useEffect, useMemo, useState } from 'react'
import { AssistantRuntimeProvider, useExternalStoreRuntime } from '@assistant-ui/react'
import type { ExternalStoreAdapter, ThreadMessageLike } from '@assistant-ui/react'
import { Unlock } from 'lucide-react'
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

const EMPTY_VIEW = emptyCardView()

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
  // A worker card starts locked again whenever another card is shown.
  useEffect(() => {
    setDirectChat(false)
  }, [cardId])
  const locked = isWorker && !directChat
  const messages = useMemo(() => toThreadMessages(view.items), [view.items])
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
            // A locked worker card keeps its composer out of reach.
            locked && '[&_[data-slot=aui\\_composer-shell]]:hidden',
          ]
            .filter(Boolean)
            .join(' ')}
        >
          <Thread
            autoFocus={false}
            components={{
              SystemMessage: ChatSystemMessage,
              BeforeComposer: WaitingForModel,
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