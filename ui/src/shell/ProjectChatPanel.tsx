import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import {
  Brain,
  Check,
  ChevronDown,
  ChevronsUpDown,
  Copy,
  Loader2,
  MessageSquarePlus,
  Pencil,
  RefreshCw,
  Search,
  Send,
  Square,
  Star,
  Trash2,
  X,
} from 'lucide-react'
import { toast } from 'sonner'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from '@/components/ui/popover'
import { ScrollArea } from '@/components/ui/scroll-area'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { Switch } from '@/components/ui/switch'
import { Textarea } from '@/components/ui/textarea'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/ui/tooltip'

import type { ModelInfo, ProjectChat, ProjectChatSummary } from '../api/types'
import { formatElapsed } from '../state/elapsed'
import { formatTokensPerSec } from '../state/format'
import {
  describeModel,
  filterModels,
  groupModels,
  modelLabel,
  type ModelEntry,
} from '../state/models'
import { useApp } from '../state/store'
import { THINKING_LEVELS } from '../state/thinking'

const MESSAGE_PAGE_SIZE = 50

const QUICK_PROMPTS = [
  'Show status of all cards',
  'Why did a card fail?',
  'List plans',
]

function formatTime(atMs: number): string {
  try {
    return new Date(atMs).toLocaleTimeString([], {
      hour: '2-digit',
      minute: '2-digit',
    })
  } catch {
    return ''
  }
}

type PickerRowProps = {
  entry: ModelEntry
  selected: string | null
  favorite: boolean
  failure: string | null
  onSelect: (key: string) => void
  onFavorite: (key: string) => void
}

function PickerModelRow({
  entry,
  selected,
  favorite,
  failure,
  onSelect,
  onFavorite,
}: PickerRowProps) {
  const isSelected = selected === entry.key
  return (
    <div
      role="option"
      aria-selected={isSelected}
      className={`flex cursor-pointer items-start gap-1.5 rounded-md px-1.5 py-1.5 text-xs hover:bg-muted${isSelected ? ' bg-muted/70' : ''}`}
      onClick={() => onSelect(entry.key)}
    >
      <button
        type="button"
        className="mt-0.5 shrink-0 text-muted-foreground hover:text-foreground"
        aria-label={favorite ? 'Remove favourite' : 'Add favourite'}
        onClick={(event) => {
          event.stopPropagation()
          onFavorite(entry.key)
        }}
      >
        <Star
          className={
            favorite ? 'size-3.5 fill-current text-amber-400' : 'size-3.5'
          }
        />
      </button>
      <Tooltip>
        <TooltipTrigger asChild>
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-1.5">
              <span className="truncate font-medium">{entry.name}</span>
              <Badge variant="outline" className="shrink-0 px-1 py-0 text-[10px]">
                {entry.upstream}
              </Badge>
              {entry.free && (
                <Badge
                  variant="secondary"
                  className="shrink-0 px-1 py-0 text-[10px]"
                >
                  free
                </Badge>
              )}
              {isSelected && <Check className="ml-auto size-3.5 shrink-0" />}
            </div>
            {failure && (
              <p className="mt-0.5 truncate text-[10px] text-destructive">
                {failure}
              </p>
            )}
          </div>
        </TooltipTrigger>
        <TooltipContent side="left" className="max-w-xs break-all text-xs">
          {entry.key}
        </TooltipContent>
      </Tooltip>
    </div>
  )
}

type ModelPickerProps = {
  value: string | null
  defaultLabel: string
  models: ModelInfo[]
  loading: boolean
  error: string
  disabled: boolean
  onRetry: () => void
  onSelect: (value: string | null) => void
}

function ChatModelPicker({
  value,
  defaultLabel,
  models,
  loading,
  error,
  disabled,
  onRetry,
  onSelect,
}: ModelPickerProps) {
  const modelPrefs = useApp((state) => state.modelPrefs)
  const [open, setOpen] = useState(false)
  const [query, setQuery] = useState('')
  const [freeOnly, setFreeOnly] = useState(false)
  const [, refreshPrefs] = useState(0)
  const inputRef = useRef<HTMLInputElement>(null)

  useEffect(() => {
    if (!open) return
    setQuery('')
    const timer = window.setTimeout(() => {
      inputRef.current?.focus()
    }, 0)
    return () => window.clearTimeout(timer)
  }, [open])

  const filtered = useMemo(
    () => filterModels(models, query, freeOnly),
    [models, query, freeOnly],
  )
  const groups = useMemo(() => groupModels(filtered), [filtered])
  const entries = useMemo(
    () => filtered.map((m) => describeModel(m.provider, m.id)),
    [filtered],
  )
  const byKey = useMemo(
    () => new Map(entries.map((entry) => [entry.key, entry])),
    [entries],
  )

  const recentKeys = modelPrefs.recent()
  const favoriteKeysList = modelPrefs.favorites()
  const failures = modelPrefs.failures()
  const favoriteSet = useMemo(() => new Set(favoriteKeysList), [favoriteKeysList])

  const recentEntries = recentKeys
    .map((key) => byKey.get(key))
    .filter((entry): entry is ModelEntry => !!entry)
  const favoriteEntries = favoriteKeysList
    .map((key) => byKey.get(key))
    .filter((entry): entry is ModelEntry => !!entry)

  const triggerText = value ? modelLabel(value) : `Default (${defaultLabel})`

  const handleSelect = (next: string | null) => {
    onSelect(next)
    setOpen(false)
  }

  const handleFavorite = (key: string) => {
    modelPrefs.toggleFavorite(key)
    refreshPrefs((count) => count + 1)
  }

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <Tooltip>
        <TooltipTrigger asChild>
          <PopoverTrigger asChild>
            <Button
              type="button"
              variant="ghost"
              size="xs"
              disabled={disabled}
              aria-label="Choose chat model"
              className="h-6 max-w-52 justify-between gap-1 px-1.5 text-[11px] font-normal text-muted-foreground hover:text-foreground"
            >
              <span className="truncate">{triggerText}</span>
              <ChevronsUpDown className="size-3 shrink-0 opacity-60" />
            </Button>
          </PopoverTrigger>
        </TooltipTrigger>
        <TooltipContent side="top">
          {value ?? `Default (${defaultLabel})`}
        </TooltipContent>
      </Tooltip>
      <PopoverContent align="start" side="top" className="w-80 gap-2 p-2">
        <div className="flex items-center gap-1.5">
          <div className="relative flex-1">
            <Search className="pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2 text-muted-foreground" />
            <Input
              ref={inputRef}
              value={query}
              placeholder="Search models…"
              aria-label="Search chat models"
              onChange={(event) => setQuery(event.target.value)}
              className="h-7 pr-7 pl-7 text-xs"
            />
            {query && (
              <button
                type="button"
                aria-label="Clear search"
                onClick={() => setQuery('')}
                className="absolute top-1/2 right-1.5 -translate-y-1/2 text-muted-foreground hover:text-foreground"
              >
                <X className="size-3.5" />
              </button>
            )}
          </div>
          <label className="flex shrink-0 cursor-pointer items-center gap-1.5 text-[11px] text-muted-foreground">
            <span>Free</span>
            <Switch
              checked={freeOnly}
              onCheckedChange={setFreeOnly}
              aria-label="Free models only"
            />
          </label>
        </div>

        <div className="flex items-center justify-between px-1 text-[10px] text-muted-foreground">
          <span>
            {loading
              ? 'Loading models…'
              : `${filtered.length} of ${models.length} models`}
          </span>
          {error && (
            <button
              type="button"
              onClick={onRetry}
              className="inline-flex items-center gap-1 text-destructive hover:underline"
            >
              <RefreshCw className="size-3" />
              Retry
            </button>
          )}
        </div>

        <ScrollArea className="h-64 pr-1">
          {loading ? (
            <div className="flex items-center justify-center gap-2 py-8 text-xs text-muted-foreground">
              <Loader2 className="size-3.5 animate-spin" />
              <span>Loading models…</span>
            </div>
          ) : (
            <div className="space-y-2" role="listbox" aria-label="Models">
              {!query && !freeOnly && (
                <div
                  role="option"
                  aria-selected={value === null}
                  className={`flex cursor-pointer items-center gap-2 rounded-md px-2 py-1.5 text-xs hover:bg-muted${value === null ? ' bg-muted/70' : ''}`}
                  onClick={() => handleSelect(null)}
                >
                  <span className="truncate font-medium">
                    Default ({defaultLabel})
                  </span>
                  {value === null && <Check className="ml-auto size-3.5 shrink-0" />}
                </div>
              )}

              {recentEntries.length > 0 && (
                <section className="space-y-0.5">
                  <h4 className="px-1.5 py-0.5 text-[10px] font-medium uppercase tracking-wide text-muted-foreground">
                    Recent ({recentEntries.length})
                  </h4>
                  {recentEntries.map((entry) => (
                    <PickerModelRow
                      key={`recent-${entry.key}`}
                      entry={entry}
                      selected={value}
                      favorite={favoriteSet.has(entry.key)}
                      failure={failures[entry.key]?.text ?? null}
                      onSelect={handleSelect}
                      onFavorite={handleFavorite}
                    />
                  ))}
                </section>
              )}

              {favoriteEntries.length > 0 && (
                <section className="space-y-0.5">
                  <h4 className="px-1.5 py-0.5 text-[10px] font-medium uppercase tracking-wide text-muted-foreground">
                    Favourites ({favoriteEntries.length})
                  </h4>
                  {favoriteEntries.map((entry) => (
                    <PickerModelRow
                      key={`fav-${entry.key}`}
                      entry={entry}
                      selected={value}
                      favorite={favoriteSet.has(entry.key)}
                      failure={failures[entry.key]?.text ?? null}
                      onSelect={handleSelect}
                      onFavorite={handleFavorite}
                    />
                  ))}
                </section>
              )}

              {groups.map((group) => (
                <section key={group.label} className="space-y-0.5">
                  <h4 className="flex items-center justify-between px-1.5 py-0.5 text-[10px] font-medium uppercase tracking-wide text-muted-foreground">
                    <span className="truncate">{group.label}</span>
                    <span className="shrink-0">{group.entries.length}</span>
                  </h4>
                  {group.entries.map((entry) => (
                    <PickerModelRow
                      key={entry.key}
                      entry={entry}
                      selected={value}
                      favorite={favoriteSet.has(entry.key)}
                      failure={failures[entry.key]?.text ?? null}
                      onSelect={handleSelect}
                      onFavorite={handleFavorite}
                    />
                  ))}
                </section>
              ))}

              {error && models.length === 0 && (
                <p className="py-6 text-center text-xs text-destructive">
                  {error}
                </p>
              )}

              {!error && filtered.length === 0 && (
                <p className="py-6 text-center text-xs text-muted-foreground">
                  No models found
                </p>
              )}
            </div>
          )}
        </ScrollArea>
      </PopoverContent>
    </Popover>
  )
}

/**
 * VS Code-style multi-thread Project Assistant chat, saved per project under
 * `<project>/chats/<id>.json`. Discuss requirements naturally and it can plan
 * workflows, create cards, and write their prompts.
 */
export function ProjectChatPanel() {
  const api = useApp((state) => state.api)
  const projectId = useApp((state) => state.detail?.project.id ?? null)
  const modelPrefs = useApp((state) => state.modelPrefs)
  const leadCard = useApp(
    (state) =>
      state.detail?.project.cards.find((c) => c.parent === null) ?? null,
  )
  const [threads, setThreads] = useState<ProjectChatSummary[]>([])
  const [activeChat, setActiveChat] = useState<ProjectChat | null>(null)
  const [models, setModels] = useState<ModelInfo[]>([])
  const [modelsLoading, setModelsLoading] = useState(false)
  const [modelsError, setModelsError] = useState('')
  const [input, setInput] = useState('')
  const [loading, setLoading] = useState(false)
  const [sending, setSending] = useState(false)
  const [pendingUserText, setPendingUserText] = useState<string | null>(null)
  const [streamingThinking, setStreamingThinking] = useState('')
  const [streamingText, setStreamingText] = useState('')
  const [streamStartMs, setStreamStartMs] = useState<number | null>(null)
  const [streamNowMs, setStreamNowMs] = useState<number>(() => Date.now())
  const [messageSpeeds, setMessageSpeeds] = useState<Record<string, { rate: number; elapsedMs: number }>>({})
  const [thinkingOpenMap, setThinkingOpenMap] = useState<Record<string, boolean>>({})
  const [visibleCount, setVisibleCount] = useState(MESSAGE_PAGE_SIZE)
  const streamCharsRef = useRef(0)
  const firstDeltaMsRef = useRef<number | null>(null)
  const [renaming, setRenaming] = useState(false)
  const [renameValue, setRenameValue] = useState('')
  const [confirmDelete, setConfirmDelete] = useState(false)
  const [copiedKey, setCopiedKey] = useState<string | null>(null)
  const [savingThinking, setSavingThinking] = useState(false)
  const lastActiveThinkingRef = useRef<string>('medium')
  const sendSeqRef = useRef(0)
  const abortControllerRef = useRef<AbortController | null>(null)
  const activeStreamChatIdRef = useRef<string | null>(null)
  const bottomRef = useRef<HTMLDivElement>(null)
  const scrollContainerRef = useRef<HTMLDivElement>(null)
  const stickToBottomRef = useRef(true)
  const activeChatIdRef = useRef<string | null>(null)
  const chatThinking = activeChat?.thinking ?? null

  useEffect(() => {
    activeChatIdRef.current = activeChat?.id ?? null
  }, [activeChat?.id])

  useEffect(() => {
    if (chatThinking && chatThinking !== 'off') {
      lastActiveThinkingRef.current = chatThinking
    }
  }, [chatThinking])

  const refreshThreads = useCallback(
    async (selectId?: string) => {
      if (!api || !projectId) return
      setLoading(true)
      try {
        const list = await api.projectChats(projectId)
        setThreads(list)
        const target = selectId ?? list[0]?.id ?? null
        if (target) {
          const full = await api.projectChat(projectId, target)
          setActiveChat(full)
        } else {
          setActiveChat(null)
        }
      } catch (caught) {
        setThreads([])
        setActiveChat(null)
        toast.error(
          caught instanceof Error ? caught.message : 'Could not load chats',
        )
      } finally {
        setLoading(false)
      }
    },
    [api, projectId],
  )

  const loadModels = useCallback(async () => {
    if (!api || !projectId || !leadCard) return
    setModelsLoading(true)
    setModelsError('')
    try {
      const list = await api.models(projectId, leadCard.id)
      setModels(list)
    } catch (caught) {
      setModels([])
      setModelsError(
        caught instanceof Error ? caught.message : 'Could not load models',
      )
    } finally {
      setModelsLoading(false)
    }
  }, [api, projectId, leadCard])

  useEffect(() => {
    setRenaming(false)
    setConfirmDelete(false)
    setVisibleCount(MESSAGE_PAGE_SIZE)
    void refreshThreads()
  }, [refreshThreads])

  useEffect(() => {
    void loadModels()
  }, [loadModels])

  useEffect(() => {
    if (!sending) return
    setStreamNowMs(Date.now())
    const id = window.setInterval(() => setStreamNowMs(Date.now()), 500)
    return () => window.clearInterval(id)
  }, [sending])

  useEffect(() => {
    const viewport =
      scrollContainerRef.current?.querySelector<HTMLElement>(
        '[data-slot="scroll-area-viewport"], [data-radix-scroll-area-viewport]',
      ) ?? null
    if (!viewport) return
    const onScroll = () => {
      const distanceFromBottom =
        viewport.scrollHeight - viewport.scrollTop - viewport.clientHeight
      stickToBottomRef.current = distanceFromBottom < 64
    }
    viewport.addEventListener('scroll', onScroll, { passive: true })
    return () => viewport.removeEventListener('scroll', onScroll)
  }, [activeChat?.id])

  useEffect(() => {
    stickToBottomRef.current = true
    bottomRef.current?.scrollIntoView({ behavior: 'auto', block: 'end' })
  }, [activeChat?.id, pendingUserText])

  useEffect(() => {
    if (!stickToBottomRef.current) return
    bottomRef.current?.scrollIntoView({ behavior: 'auto', block: 'end' })
  }, [activeChat?.messages.length, streamingThinking, streamingText])

  if (!api || !projectId) return null

  const createNewChat = async () => {
    setLoading(true)
    setConfirmDelete(false)
    setRenaming(false)
    try {
      const created = await api.createProjectChat(
        projectId,
        `Chat ${threads.length + 1}`,
      )
      setActiveChat(created)
      setThreads((current) => [
        {
          id: created.id,
          title: created.title,
          model: created.model,
          created_ms: created.created_ms,
          updated_ms: created.updated_ms,
          message_count: 0,
        },
        ...current,
      ])
    } catch (caught) {
      toast.error(
        caught instanceof Error ? caught.message : 'Could not create chat',
      )
    } finally {
      setLoading(false)
    }
  }

  const selectThread = async (id: string) => {
    setLoading(true)
    setConfirmDelete(false)
    setRenaming(false)
    setVisibleCount(MESSAGE_PAGE_SIZE)
    try {
      const full = await api.projectChat(projectId, id)
      setActiveChat(full)
    } catch (caught) {
      toast.error(
        caught instanceof Error ? caught.message : 'Could not load chat',
      )
    } finally {
      setLoading(false)
    }
  }

  const startRename = () => {
    if (!activeChat) return
    setConfirmDelete(false)
    setRenameValue(activeChat.title)
    setRenaming(true)
  }

  const submitRename = async () => {
    if (!activeChat) return
    const nextTitle = renameValue.trim()
    if (!nextTitle || nextTitle === activeChat.title) {
      setRenaming(false)
      return
    }
    try {
      const updated = await api.renameProjectChat(
        projectId,
        activeChat.id,
        nextTitle,
      )
      setActiveChat(updated)
      setThreads((current) =>
        current.map((t) =>
          t.id === updated.id ? { ...t, title: updated.title } : t,
        ),
      )
      setRenaming(false)
    } catch (caught) {
      toast.error(
        caught instanceof Error ? caught.message : 'Could not rename chat',
      )
    }
  }

  const changeModel = async (nextModel: string | null) => {
    if (!activeChat) return
    try {
      const updated = await api.setProjectChatModel(
        projectId,
        activeChat.id,
        nextModel,
      )
      setActiveChat(updated)
      setThreads((current) =>
        current.map((t) =>
          t.id === updated.id ? { ...t, model: updated.model } : t,
        ),
      )
      if (nextModel) modelPrefs.noteUsed(nextModel)
    } catch (caught) {
      toast.error(
        caught instanceof Error ? caught.message : 'Could not change model',
      )
    }
  }

  const deleteActive = async () => {
    if (!activeChat) return
    try {
      await api.deleteProjectChat(projectId, activeChat.id)
      const remaining = threads.filter((t) => t.id !== activeChat.id)
      setThreads(remaining)
      setConfirmDelete(false)
      if (remaining[0]) {
        const next = await api.projectChat(projectId, remaining[0].id)
        setActiveChat(next)
      } else {
        setActiveChat(null)
      }
    } catch (caught) {
      toast.error(
        caught instanceof Error ? caught.message : 'Could not delete chat',
      )
    }
  }

  const sendText = async (raw: string) => {
    const text = raw.trim()
    if (!text) return
    const reqId = ++sendSeqRef.current
    const controller = new AbortController()
    abortControllerRef.current = controller
    streamCharsRef.current = 0
    firstDeltaMsRef.current = null
    setStreamStartMs(Date.now())
    setStreamNowMs(Date.now())
    setSending(true)
    setPendingUserText(text)
    setStreamingThinking('')
    setStreamingText('')
    setInput('')
    try {
      let target = activeChat
      if (!target) {
        const title = text.length > 28 ? `${text.slice(0, 28)}…` : text
        target = await api.createProjectChat(projectId, title)
        if (sendSeqRef.current !== reqId) return
        setActiveChat(target)
      }
      activeStreamChatIdRef.current = target.id
      const { chat: updated } = await api.sendProjectChatMessageStream(
        projectId,
        target.id,
        text,
        {
          onThinkingDelta: (delta) => {
            if (sendSeqRef.current === reqId) {
              if (firstDeltaMsRef.current === null) firstDeltaMsRef.current = Date.now()
              streamCharsRef.current += delta.length
              setStreamingThinking((prev) => prev + delta)
            }
          },
          onTextDelta: (delta) => {
            if (sendSeqRef.current === reqId) {
              if (firstDeltaMsRef.current === null) firstDeltaMsRef.current = Date.now()
              streamCharsRef.current += delta.length
              setStreamingText((prev) => prev + delta)
            }
          },
        },
        controller.signal,
      )
      if (sendSeqRef.current !== reqId) return
      const lastMsg = updated.messages[updated.messages.length - 1]
      if (lastMsg && lastMsg.role === 'assistant' && firstDeltaMsRef.current !== null && streamCharsRef.current > 0) {
        const elapsedMs = Math.max(250, Date.now() - firstDeltaMsRef.current)
        const rate = (streamCharsRef.current / 4) / (elapsedMs / 1000)
        const msgKey = `${lastMsg.at_ms}-${updated.messages.length - 1}`
        setMessageSpeeds((current) => ({ ...current, [msgKey]: { rate, elapsedMs } }))
      }
      if (activeChatIdRef.current === target.id) {
        setActiveChat(updated)
      }
      await useApp.getState().refreshDetail()
      const list = await api.projectChats(projectId)
      if (sendSeqRef.current !== reqId) return
      setThreads(list)
    } catch (caught) {
      if (sendSeqRef.current !== reqId) return
      if (caught instanceof DOMException && caught.name === 'AbortError') return
      setInput(text)
      toast.error(
        caught instanceof Error ? caught.message : 'Could not send message',
      )
    } finally {
      if (sendSeqRef.current === reqId) {
        abortControllerRef.current = null
        activeStreamChatIdRef.current = null
        setPendingUserText(null)
        setStreamingThinking('')
        setStreamingText('')
        setSending(false)
      }
    }
  }

  const stopSending = () => {
    if (!sending) return
    const targetChatId = activeStreamChatIdRef.current ?? activeChat?.id ?? null
    const draft = pendingUserText ?? ''
    sendSeqRef.current += 1
    abortControllerRef.current?.abort()
    abortControllerRef.current = null
    activeStreamChatIdRef.current = null
    if (targetChatId) {
      void api.abortProjectChat(projectId, targetChatId).catch(() => {})
    }
    setPendingUserText(null)
    setStreamingThinking('')
    setStreamingText('')
    setSending(false)
    if (draft && !input.trim()) {
      setInput(draft)
    }
    toast.info('Stopped')
  }

  const changeThinking = async (level: string | null) => {
    if (!activeChat) return
    setSavingThinking(true)
    try {
      const updated = await api.setProjectChatThinking(
        projectId,
        activeChat.id,
        level,
      )
      setActiveChat(updated)
      setThreads((current) =>
        current.map((t) =>
          t.id === updated.id ? { ...t, thinking: updated.thinking } : t,
        ),
      )
    } catch (caught) {
      toast.error(
        caught instanceof Error ? caught.message : 'Could not update thinking level',
      )
    } finally {
      setSavingThinking(false)
    }
  }

  const copyMessage = async (key: string, text: string) => {
    try {
      await navigator.clipboard.writeText(text)
      setCopiedKey(key)
      window.setTimeout(() => {
        setCopiedKey((current) => (current === key ? null : current))
      }, 1500)
    } catch {
      toast.error('Could not copy message')
    }
  }

  const allMessages = activeChat?.messages ?? []
  const hiddenCount = Math.max(0, allMessages.length - visibleCount)
  const visibleMessages = hiddenCount > 0 ? allMessages.slice(hiddenCount) : allMessages
  const hasMessages =
    allMessages.length > 0 || pendingUserText !== null

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex items-center gap-1.5 border-b px-2 py-1.5">
        {renaming ? (
          <form
            className="flex min-w-0 flex-1 items-center gap-1"
            onSubmit={(event) => {
              event.preventDefault()
              void submitRename()
            }}
          >
            <Input
              autoFocus
              value={renameValue}
              aria-label="Rename project chat"
              onChange={(event) => setRenameValue(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === 'Escape') setRenaming(false)
              }}
              className="h-7 min-w-0 flex-1 text-xs"
            />
            <Button
              size="icon-xs"
              variant="ghost"
              type="submit"
              aria-label="Save chat name"
            >
              <Check className="size-3.5" />
            </Button>
            <Button
              size="icon-xs"
              variant="ghost"
              type="button"
              aria-label="Cancel rename"
              onClick={() => setRenaming(false)}
            >
              <X className="size-3.5" />
            </Button>
          </form>
        ) : (
          <Select
            value={activeChat?.id ?? ''}
            onValueChange={(value) => void selectThread(value)}
            disabled={threads.length === 0 || loading}
          >
            <SelectTrigger className="h-7 min-w-0 flex-1 text-xs">
              <SelectValue
                placeholder={threads.length === 0 ? 'New chat' : 'Select chat'}
              />
            </SelectTrigger>
            <SelectContent>
              {threads.map((thread) => (
                <SelectItem
                  key={thread.id}
                  value={thread.id}
                  className="text-xs"
                >
                  {thread.title} ({thread.message_count})
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
        )}

        {!renaming && activeChat && (
          <Tooltip>
            <TooltipTrigger asChild>
              <Button
                size="icon-xs"
                variant="ghost"
                disabled={loading || sending}
                aria-label="Rename project chat"
                onClick={startRename}
              >
                <Pencil className="size-3.5" />
              </Button>
            </TooltipTrigger>
            <TooltipContent>Rename chat</TooltipContent>
          </Tooltip>
        )}

        <Tooltip>
          <TooltipTrigger asChild>
            <Button
              size="icon-xs"
              variant="ghost"
              disabled={loading || sending}
              aria-label="New project chat"
              onClick={() => void createNewChat()}
            >
              <MessageSquarePlus className="size-3.5" />
            </Button>
          </TooltipTrigger>
          <TooltipContent>New chat</TooltipContent>
        </Tooltip>

        {activeChat && !confirmDelete && (
          <Tooltip>
            <TooltipTrigger asChild>
              <Button
                size="icon-xs"
                variant="ghost"
                disabled={loading || sending}
                aria-label="Delete project chat"
                onClick={() => setConfirmDelete(true)}
              >
                <Trash2 className="size-3.5" />
              </Button>
            </TooltipTrigger>
            <TooltipContent>Delete chat</TooltipContent>
          </Tooltip>
        )}

        {activeChat && confirmDelete && (
          <div className="flex shrink-0 items-center gap-1">
            <Button
              size="xs"
              variant="destructive"
              className="h-6 px-1.5 text-[10px]"
              disabled={loading || sending}
              onClick={() => void deleteActive()}
            >
              Delete
            </Button>
            <Button
              size="icon-xs"
              variant="ghost"
              aria-label="Cancel delete"
              onClick={() => setConfirmDelete(false)}
            >
              <X className="size-3.5" />
            </Button>
          </div>
        )}
      </div>

      <div ref={scrollContainerRef} className="flex min-h-0 flex-1 flex-col">
        <ScrollArea className="min-h-0 flex-1 px-3 py-3">
        {!hasMessages ? (
          <div className="space-y-3 py-6 text-center text-xs text-muted-foreground">
            <p className="font-medium text-foreground">User Chat</p>
            <p>
              Chat naturally about what you want to build or debug in this
              project. I can design the workflow, create agent cards, and write
              their prompts.
            </p>
            <div className="flex flex-wrap justify-center gap-1.5 pt-1">
              {QUICK_PROMPTS.map((prompt) => (
                <Button
                  key={prompt}
                  type="button"
                  size="xs"
                  variant="outline"
                  disabled={sending}
                  className="text-[11px]"
                  onClick={() => void sendText(prompt)}
                >
                  {prompt}
                </Button>
              ))}
            </div>
          </div>
        ) : (
          <div className="space-y-3">
            {hiddenCount > 0 && (
              <div className="flex justify-center">
                <Button
                  type="button"
                  size="xs"
                  variant="outline"
                  onClick={() => setVisibleCount((count) => count + MESSAGE_PAGE_SIZE)}
                >
                  Show earlier messages ({hiddenCount} more)
                </Button>
              </div>
            )}
            {visibleMessages.map((msg, idx) => {
              const absoluteIdx = hiddenCount + idx
              const msgKey = `${msg.at_ms}-${absoluteIdx}`
              const copied = copiedKey === msgKey
              return (
                <div
                  key={msgKey}
                  className={
                    msg.role === 'user'
                      ? 'group ml-6 rounded-lg bg-primary/15 px-3 py-2 text-xs'
                      : 'group mr-2 rounded-lg border bg-muted/30 px-3 py-2 text-xs'
                  }
                >
                  <div className="mb-1 flex items-center justify-between gap-2 text-[10px] font-medium uppercase tracking-wide text-muted-foreground">
                    <span>
                      {msg.role === 'user' ? 'You' : 'Assistant'}
                      {msg.at_ms ? (
                        <span className="ml-1.5 font-normal normal-case">
                          {formatTime(msg.at_ms)}
                        </span>
                      ) : null}
                      {msg.role === 'assistant' && messageSpeeds[msgKey] && (
                        <span className="ml-1.5 font-normal normal-case tabular-nums">
                          · {formatTokensPerSec(messageSpeeds[msgKey].rate)} · {formatElapsed(messageSpeeds[msgKey].elapsedMs)}
                        </span>
                      )}
                    </span>
                    <button
                      type="button"
                      aria-label="Copy message"
                      onClick={() => void copyMessage(msgKey, msg.text)}
                      className="opacity-0 transition-opacity group-hover:opacity-100 hover:text-foreground"
                    >
                      {copied ? (
                        <Check className="size-3" />
                      ) : (
                        <Copy className="size-3" />
                      )}
                    </button>
                  </div>
                  {msg.role === 'assistant' && msg.thinking && (
                    <div className="mb-1.5 rounded border border-border/60 bg-background/50">
                      <button
                        type="button"
                        onClick={() =>
                          setThinkingOpenMap((current) => ({
                            ...current,
                            [msgKey]: !current[msgKey],
                          }))
                        }
                        className="flex w-full items-center gap-1 px-2 py-1 text-[10px] font-medium text-muted-foreground hover:text-foreground"
                      >
                        <Brain className="size-3" />
                        <span>Thought</span>
                        <ChevronDown
                          className={`ml-auto size-3 transition-transform ${
                            thinkingOpenMap[msgKey] ? 'rotate-180' : ''
                          }`}
                        />
                      </button>
                      {thinkingOpenMap[msgKey] && (
                        <pre className="whitespace-pre-wrap break-words border-t border-border/50 px-2 py-1.5 font-sans text-[11px] text-muted-foreground">
                          {msg.thinking}
                        </pre>
                      )}
                    </div>
                  )}
                  <pre className="whitespace-pre-wrap break-words font-sans text-xs">
                    {msg.text}
                  </pre>
                </div>
              )
            })}

            {pendingUserText !== null && (
              <>
                <div className="ml-6 rounded-lg bg-primary/15 px-3 py-2 text-xs opacity-80">
                  <div className="mb-1 text-[10px] font-medium uppercase tracking-wide text-muted-foreground">
                    You
                  </div>
                  <pre className="whitespace-pre-wrap break-words font-sans text-xs">
                    {pendingUserText}
                  </pre>
                </div>
                <div className="mr-2 space-y-2 rounded-lg border bg-muted/30 px-3 py-2 text-xs">
                  <div className="flex items-center justify-between gap-2 text-muted-foreground">
                    <span className="flex items-center gap-2">
                      <Loader2 className="size-3.5 animate-spin" />
                      <span>{streamingText ? 'Replying…' : 'Thinking…'}</span>
                      {streamStartMs !== null && (
                        <span className="tabular-nums text-[10px]">
                          {formatElapsed(Math.max(0, streamNowMs - streamStartMs))}
                          {firstDeltaMsRef.current !== null && streamCharsRef.current > 0
                            ? ` · ${formatTokensPerSec((streamCharsRef.current / 4) / Math.max(0.25, (streamNowMs - firstDeltaMsRef.current) / 1000))}`
                            : ''}
                        </span>
                      )}
                    </span>
                    <Button
                      type="button"
                      size="xs"
                      variant="outline"
                      onClick={stopSending}
                    >
                      <Square className="size-3" />
                      Stop
                    </Button>
                  </div>
                  {streamingThinking && (
                    <div className="rounded border border-border/60 bg-background/50">
                      <div className="flex items-center gap-1 px-2 py-1 text-[10px] font-medium text-muted-foreground">
                        <Brain className="size-3" />
                        <span>Thinking</span>
                      </div>
                      <pre className="max-h-40 overflow-y-auto whitespace-pre-wrap break-words border-t border-border/50 px-2 py-1.5 font-sans text-[11px] text-muted-foreground">
                        {streamingThinking}
                      </pre>
                    </div>
                  )}
                  {streamingText && (
                    <pre className="whitespace-pre-wrap break-words font-sans text-xs text-foreground">
                      {streamingText}
                    </pre>
                  )}
                </div>
              </>
            )}
            <div ref={bottomRef} />
          </div>
        )}
      </ScrollArea>
      </div>

      <form
        className="flex shrink-0 flex-col gap-1.5 border-t p-2"
        onSubmit={(event) => {
          event.preventDefault()
          void sendText(input)
        }}
      >
        <Textarea
          value={input}
          onChange={(event) => setInput(event.target.value)}
          onKeyDown={(event) => {
            if (event.key === 'Enter' && !event.shiftKey) {
              event.preventDefault()
              void sendText(input)
            }
          }}
          placeholder="Describe your goal, ask a question, or design a workflow…"
          className="min-h-16 text-xs"
        />
        <div className="flex flex-wrap items-center justify-between gap-1.5">
          <div className="flex min-w-0 flex-wrap items-center gap-1.5">
            <ChatModelPicker
              value={activeChat?.model ?? null}
              defaultLabel={leadCard?.name ?? 'Main'}
              models={models}
              loading={modelsLoading}
              error={modelsError}
              disabled={!activeChat || loading || sending}
              onRetry={() => void loadModels()}
              onSelect={(next) => void changeModel(next)}
            />
            {activeChat && (
              <div className="flex items-center gap-1">
                <Tooltip>
                  <TooltipTrigger asChild>
                    <label className="flex cursor-pointer items-center gap-1 text-[11px] text-muted-foreground">
                      <Brain className="size-3.5" />
                      <Switch
                        checked={chatThinking !== 'off'}
                        disabled={savingThinking || sending}
                        aria-label="Enable thinking"
                        onCheckedChange={(checked) => {
                          void changeThinking(
                            checked ? lastActiveThinkingRef.current : 'off',
                          )
                        }}
                      />
                    </label>
                  </TooltipTrigger>
                  <TooltipContent side="top">
                    Enable / disable thinking for this chat
                  </TooltipContent>
                </Tooltip>
                <Select
                  value={chatThinking ?? 'default'}
                  disabled={savingThinking || sending}
                  onValueChange={(value) => {
                    void changeThinking(value === 'default' ? null : value)
                  }}
                >
                  <SelectTrigger
                    aria-label="Thinking level"
                    className="h-6 w-24 text-[11px]"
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
              </div>
            )}
          </div>
          {sending ? (
            <Button
              size="xs"
              type="button"
              variant="outline"
              onClick={stopSending}
            >
              <Square className="size-3" />
              Stop
            </Button>
          ) : (
            <Button size="xs" type="submit" disabled={!input.trim()}>
              <Send className="size-3" />
              Send
            </Button>
          )}
        </div>
      </form>
    </div>
  )
}
