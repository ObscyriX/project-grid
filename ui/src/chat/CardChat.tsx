import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { AssistantRuntimeProvider, useExternalStoreRuntime } from '@assistant-ui/react'
import type { ExternalStoreAdapter, ThreadMessageLike } from '@assistant-ui/react'
import { Brain, Eye, EyeOff, Loader2, Paperclip, Square, Unlock, X } from 'lucide-react'
import { toast } from 'sonner'
import { Thread } from '@/components/assistant-ui/elements/thread.aui'
import { Button } from '@/components/ui/button'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { Switch } from '@/components/ui/switch'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/ui/tooltip'
import type { AttachmentInfo } from '../api/types'

import { useApp } from '../state/store'
import { emptyCardView, lastUserText } from '../state/events'
import { THINKING_LEVELS } from '../state/thinking'
import {
  ChatRowsProvider,
  ChatSystemMessage,
  WaitingForModel,
} from './ChatRows'
import { filterChatItemsByTaskId, toThreadMessages } from './convert'
import { openQuestionsForCard } from '../state/questions'
import { QuestionCard } from '../cards/QuestionCard'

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

const SHOW_THINKING_KEY = 'aic.showThinking'

function loadShowThinking(): boolean {
  try {
    return localStorage.getItem(SHOW_THINKING_KEY) !== 'false'
  } catch {
    return true
  }
}

export function CardChat({ cardId, onChangeModel }: Props) {
  const api = useApp((state) => state.api)
  const projectId = useApp((state) => state.detail?.project.id)
  const storedView = useApp((state) => state.views[cardId])
  const view = storedView ?? EMPTY_VIEW
  const card = useApp((state) =>
    state.detail?.project.cards.find((item) => item.id === cardId) ?? null,
  )
  const questionView = useApp((state) => state.questions)
  const chatTaskId = useApp((state) => state.chatTaskId)
  const taskGroups = useApp((state) => state.tasks.groups)
  const isWorker = card?.parent != null
  const openQuestions = openQuestionsForCard(questionView, cardId)
  const recentTasks = useMemo(() =>
    taskGroups
      .flatMap((group) => group.tasks)
      .filter((task) => task.card_id === cardId)
      .sort((a, b) => (b.updated_at_ms - a.updated_at_ms) || a.title.localeCompare(b.title))
      .slice(0, 8),
  [cardId, taskGroups])
  const savedThinking = card?.thinking ?? null
  const [directChat, setDirectChat] = useState(false)
  const [stopping, setStopping] = useState(false)
  const [savingThinking, setSavingThinking] = useState(false)
  const [showThinking, setShowThinking] = useState(loadShowThinking)
  const lastActiveThinkingRef = useRef<string>('medium')
  const [attachments, setAttachments] = useState<AttachmentInfo[]>([])
  const [uploading, setUploading] = useState(false)
  const fileInputRef = useRef<HTMLInputElement | null>(null)
  useEffect(() => {
    if (savedThinking && savedThinking !== 'off') {
      lastActiveThinkingRef.current = savedThinking
    }
  }, [savedThinking])
  useEffect(() => {
    try {
      localStorage.setItem(SHOW_THINKING_KEY, String(showThinking))
    } catch {
      // ignore storage errors
    }
  }, [showThinking])
  // A worker card starts locked again whenever another card is shown.
  useEffect(() => {
    queueMicrotask(() => {
      setDirectChat(false)
      setAttachments([])
    })
  }, [cardId])

  const changeThinking = async (level: string | null) => {
    if (!api || !projectId) return
    setSavingThinking(true)
    try {
      await api.setThinking(projectId, cardId, level)
      await useApp.getState().refreshDetail()
    } catch (caught) {
      toast.error(
        caught instanceof Error ? caught.message : 'Could not update thinking level',
      )
    } finally {
      setSavingThinking(false)
    }
  }

  const handleAttach = async (file: File | undefined) => {
    if (!file || !api || !projectId) return
    setUploading(true)
    try {
      const base64 = await new Promise<string>((resolve, reject) => {
        const reader = new FileReader()
        reader.onload = () => {
          const result = String(reader.result ?? '')
          const comma = result.indexOf(',')
          resolve(comma >= 0 ? result.slice(comma + 1) : result)
        }
        reader.onerror = () => reject(new Error('Could not read file'))
        reader.readAsDataURL(file)
      })
      const saved = await api.uploadAttachment(projectId, cardId, file.name, base64)
      setAttachments((current) => [...current, saved])
      toast.success(`Attached ${saved.name}`)
    } catch (caught) {
      toast.error(caught instanceof Error ? caught.message : 'Could not attach file')
    } finally {
      setUploading(false)
      if (fileInputRef.current) fileInputRef.current.value = ''
    }
  }
  const locked = isWorker && !directChat
  const messages = useMemo(
    () => polishMessages(toThreadMessages(
      filterChatItemsByTaskId(view.items, chatTaskId),
      { showThinking, taskId: chatTaskId },
    )),
    [chatTaskId, showThinking, view.items],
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
      const rawText = message.content
        .filter((part) => part.type === 'text')
        .map((part) => part.text)
        .join('\n')
      const attachLines = attachments.map(
        (file) => `[Attached file: ${file.name} (${file.path})]`,
      )
      const text =
        attachLines.length > 0
          ? `${rawText}\n\n${attachLines.join('\n')}`.trim()
          : rawText
      try {
        await api.sendMessage(projectId, cardId, text)
        setAttachments([])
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
  }), [api, attachments, cardId, messages, projectId, view.running])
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
            // The app-owned Attach file control below is the only attachment
            // entry point in card chat.
            '[&_.aui-composer-add-attachment]:hidden',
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
                Stop run
              </Button>
            </div>
          )}
          <div className="flex shrink-0 flex-wrap items-center gap-2 border-b px-3 py-1.5">
            <label htmlFor={`chat-task-${cardId}`} className="text-[11px] font-medium text-muted-foreground">
              Chat
            </label>
            <select
              id={`chat-task-${cardId}`}
              value={chatTaskId ?? 'direct'}
              onChange={(event) => {
                useApp.getState().selectChatTask(
                  event.target.value === 'direct' ? null : event.target.value,
                )
              }}
              className="h-7 max-w-64 rounded-md border bg-background px-2 text-xs"
            >
              <option value="direct">Direct chat</option>
              {recentTasks.map((task) => (
                <option key={task.id} value={task.id}>{task.title}</option>
              ))}
            </select>
          </div>
          {openQuestions.length > 0 && (
            <div className="shrink-0 space-y-2 border-b p-3">
              {openQuestions.map((question) => (
                <QuestionCard key={question.id} question={question} />
              ))}
            </div>
          )}
          <p className="shrink-0 border-b px-3 py-1 text-[11px] text-muted-foreground">
            A plain chat message goes to the card&apos;s direct chat and does not answer this question.
          </p>
          <Thread
            autoFocus={false}
            components={{
              SystemMessage: ChatSystemMessage,
              BeforeComposer: WaitingForModel,
            }}
          />
          {!locked && (
            <div className="flex shrink-0 flex-wrap items-center gap-1.5 border-t bg-muted/20 px-3 py-1.5">
              <input
                ref={fileInputRef}
                type="file"
                accept="image/*,.pdf,.xlsx,.xls,.csv,.txt,.md,.json,audio/*,video/*"
                className="hidden"
                onChange={(event) => void handleAttach(event.target.files?.[0])}
              />
              <Button
                size="xs"
                variant="outline"
                disabled={uploading}
                onClick={() => fileInputRef.current?.click()}
              >
                {uploading ? <Loader2 className="size-3 animate-spin" /> : <Paperclip className="size-3" />}
                Attach file
              </Button>
              <div
                className="ml-auto flex flex-wrap items-center gap-2"
                role="group"
                aria-labelledby={`reasoning-group-${cardId}`}
              >
                <span
                  id={`reasoning-group-${cardId}`}
                  className="flex items-center gap-1 text-[11px] font-medium text-foreground"
                >
                  <Brain className="size-3.5" />
                  Reasoning
                </span>
                <label className="flex cursor-pointer items-center gap-1.5 text-[11px] text-muted-foreground">
                  <span>Enable</span>
                  <Switch
                    checked={savedThinking !== 'off'}
                    disabled={savingThinking}
                    aria-label="Enable reasoning"
                    onCheckedChange={(checked) => {
                      void changeThinking(
                        checked ? lastActiveThinkingRef.current : 'off',
                      )
                    }}
                  />
                </label>
                <Select
                  value={savedThinking ?? 'default'}
                  disabled={savingThinking}
                  onValueChange={(value) => {
                    void changeThinking(value === 'default' ? null : value)
                  }}
                >
                  <SelectTrigger
                    aria-label="Reasoning level"
                    className="h-6 w-28 text-[11px]"
                  >
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    {THINKING_LEVELS.map((item) => (
                      <SelectItem
                        key={item.value ?? 'default'}
                        value={item.value ?? 'default'}
                        className="text-xs"
                      >
                        {item.label}
                      </SelectItem>
                    ))}
                  </SelectContent>
                </Select>
                <Tooltip>
                  <TooltipTrigger asChild>
                    <Button
                      size="xs"
                      variant={showThinking ? 'secondary' : 'ghost'}
                      onClick={() => setShowThinking((current) => !current)}
                    >
                      {showThinking ? <Eye className="size-3.5" /> : <EyeOff className="size-3.5" />}
                      {showThinking ? 'Hide reasoning' : 'Show reasoning'}
                    </Button>
                  </TooltipTrigger>
                  <TooltipContent>
                    {showThinking ? 'Hide reasoning in chat' : 'Show reasoning in chat'}
                  </TooltipContent>
                </Tooltip>
              </div>
              {attachments.map((file, idx) => (
                <span
                  key={`${file.path}-${idx}`}
                  className="inline-flex items-center gap-1 rounded border bg-background px-1.5 py-0.5 text-[11px]"
                >
                  <span className="max-w-36 truncate">{file.name}</span>
                  <Tooltip>
                    <TooltipTrigger asChild>
                      <button
                        type="button"
                        aria-label={`Remove ${file.name}`}
                        onClick={() =>
                          setAttachments((current) => current.filter((_, i) => i !== idx))
                        }
                        className="text-muted-foreground hover:text-foreground"
                      >
                        <X className="size-3" />
                      </button>
                    </TooltipTrigger>
                    <TooltipContent>Remove {file.name}</TooltipContent>
                  </Tooltip>
                </span>
              ))}
            </div>
          )}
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
