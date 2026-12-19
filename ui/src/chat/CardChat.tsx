import { useCallback, useMemo } from 'react'
import { AssistantRuntimeProvider, useExternalStoreRuntime } from '@assistant-ui/react'
import type { ExternalStoreAdapter, ThreadMessageLike } from '@assistant-ui/react'
import { toast } from 'sonner'
import { Thread } from '@/components/assistant-ui/elements/thread.aui'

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
        <Thread
          autoFocus={false}
          components={{
            SystemMessage: ChatSystemMessage,
            BeforeComposer: WaitingForModel,
          }}
        />
      </AssistantRuntimeProvider>
    </ChatRowsProvider>
  )
}
