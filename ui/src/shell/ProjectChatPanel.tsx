import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import {
  Brain,
  Check,
  ChevronsUpDown,
  Loader2,
  MessageSquarePlus,
  Pencil,
  RefreshCw,
  Search,
  Send,
  Star,
  Trash2,
  X,
} from 'lucide-react'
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

import { ProjectChatThread } from '../chat/ProjectChatThread'
import { ApiError } from '../api/client'
import type {
  ModelInfo,
  ProjectChat,
  ProjectChatMessage,
  ProjectChatSummary,
} from '../api/types'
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
import {
  canSelectChatModel,
  canStartSend,
  mergeOlderMessages,
  reduceStream,
  retryText,
  type ProjectChatStreamView,
} from '../state/projectChat'

const MESSAGE_PAGE_SIZE = 50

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
  onOpen: () => void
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
  onOpen,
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
    <Popover
      open={open}
      onOpenChange={(next) => {
        setOpen(next)
        if (next) {
          setQuery('')
          onOpen()
        }
      }}
    >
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
        <p className="px-1 text-[10px] leading-relaxed text-muted-foreground">
          Listing models may start this card's agent. Switching during a chat can increase cost.
        </p>
        <div className="flex items-center gap-1.5">
          <div className="relative flex-1">
            <Search className="pointer-events-none absolute top-1/2 left-2 size-3.5 -translate-y-1/2 text-muted-foreground" />
            <Input
              ref={inputRef}
              value={query}
              placeholder="Search modelsâ€¦"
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
              ? 'Loading modelsâ€¦'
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
              <span>Loading modelsâ€¦</span>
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
 * Project-scoped User Chat: thread management and controls surround the shared
 * assistant-ui thread renderer, while pure send/stream/paging rules stay in state.
 */
export function ProjectChatPanel() {
  const api = useApp((state) => state.api)
  const projectId = useApp((state) => state.detail?.project.id ?? null)
  const modelPrefs = useApp((state) => state.modelPrefs)
  const leadCardId = useApp(
    (state) => state.detail?.project.cards.find((card) => card.parent === null)?.id ?? null,
  )
  const leadCardModel = useApp(
    (state) => state.detail?.project.cards.find((card) => card.parent === null)?.model ?? null,
  )
  const [threads, setThreads] = useState<ProjectChatSummary[]>([])
  const [activeChat, setActiveChat] = useState<ProjectChat | null>(null)
  const [models, setModels] = useState<ModelInfo[]>([])
  const [modelsLoading, setModelsLoading] = useState(false)
  const [modelsError, setModelsError] = useState('')
  const [input, setInput] = useState('')
  const [composing, setComposing] = useState(false)
  const [loading, setLoading] = useState(false)
  const [loadingEarlier, setLoadingEarlier] = useState(false)
  const [sending, setSending] = useState(false)
  const [stopping, setStopping] = useState(false)
  const [pendingUserText, setPendingUserText] = useState<string | null>(null)
  const [stream, setStream] = useState<ProjectChatStreamView>(emptyStream)
  const [streamStartMs, setStreamStartMs] = useState<number | null>(null)
  const [streamNowMs, setStreamNowMs] = useState(() => Date.now())
  const [streamChars, setStreamChars] = useState(0)
  const [firstDeltaMs, setFirstDeltaMs] = useState<number | null>(null)
  const [messageStats, setMessageStats] = useState<Record<string, MessageStats>>({})
  const [errors, setErrors] = useState<string[]>([])
  const [failedTurn, setFailedTurn] = useState<{ text: string; messages: ProjectChatMessage[] } | null>(null)
  const [renaming, setRenaming] = useState(false)
  const [renameValue, setRenameValue] = useState('')
  const [confirmDelete, setConfirmDelete] = useState(false)
  const [savingThinking, setSavingThinking] = useState(false)
  const lastActiveThinkingRef = useRef('medium')
  const sendSeqRef = useRef(0)
  const streamCharsRef = useRef(0)
  const firstDeltaMsRef = useRef<number | null>(null)
  const modelCacheKeyRef = useRef<string | null>(null)
  const modelRequestRef = useRef(0)
  const chatThinking = activeChat?.thinking ?? null

  const showError = useCallback((caught: unknown, fallback: string) => {
    const message = caught instanceof Error && caught.message ? caught.message : fallback
    setErrors((current) => [...current.slice(-2), message])
  }, [])

  const loadThread = useCallback(async (id: string) => {
    if (!api || !projectId) return
    const full = await api.projectChat(projectId, id, MESSAGE_PAGE_SIZE)
    setActiveChat(full)
  }, [api, projectId])

  const refreshThreads = useCallback(async (selectId?: string) => {
    if (!api || !projectId) return
    setLoading(true)
    setErrors([])
    try {
      const list = await api.projectChats(projectId)
      setThreads(list)
      const target = selectId ?? list[0]?.id ?? null
      if (target) await loadThread(target)
      else setActiveChat(null)
    } catch (caught) {
      setThreads([])
      setActiveChat(null)
      showError(caught, 'Could not load chats')
    } finally {
      setLoading(false)
    }
  }, [api, projectId, loadThread, showError])

  const loadModels = useCallback(async (force = false) => {
    if (!api || !projectId || !leadCardId) return
    const key = `${projectId}\u0000${leadCardId}`
    if (!force && modelCacheKeyRef.current === key) return
    const request = ++modelRequestRef.current
    modelCacheKeyRef.current = key
    setModelsLoading(true)
    setModelsError('')
    try {
      const next = await api.models(projectId, leadCardId)
      if (modelRequestRef.current !== request) return
      setModels(next)
    } catch (caught) {
      if (modelRequestRef.current !== request) return
      setModels([])
      setModelsError(caught instanceof Error ? caught.message : 'Could not load models')
    } finally {
      if (modelRequestRef.current === request) setModelsLoading(false)
    }
  }, [api, leadCardId, projectId])

  useEffect(() => {
    void Promise.resolve().then(() => refreshThreads())
  }, [refreshThreads])
  useEffect(() => {
    modelRequestRef.current += 1
    modelCacheKeyRef.current = null
    setModels([])
    setModelsLoading(false)
    setModelsError('')
  }, [projectId, leadCardId])
  useEffect(() => {
    if (chatThinking && chatThinking !== 'off') lastActiveThinkingRef.current = chatThinking
  }, [chatThinking])
  useEffect(() => {
    if (!sending) return
    const timer = window.setInterval(() => setStreamNowMs(Date.now()), 500)
    return () => window.clearInterval(timer)
  }, [sending])

  if (!api || !projectId) return null

  const createNewChat = async () => {
    setLoading(true)
    setConfirmDelete(false)
    setRenaming(false)
    try {
      const created = await api.createProjectChat(projectId, `Chat ${threads.length + 1}`)
      setActiveChat(created)
      setThreads((current) => [toSummary(created), ...current])
      setErrors([])
    } catch (caught) { showError(caught, 'Could not create chat') }
    finally { setLoading(false) }
  }
  const selectThread = async (id: string) => {
    setLoading(true)
    setConfirmDelete(false)
    setRenaming(false)
    setFailedTurn(null)
    setStream(emptyStream())
    try { await loadThread(id); setErrors([]) }
    catch (caught) { showError(caught, 'Could not load chat') }
    finally { setLoading(false) }
  }
  const submitRename = async () => {
    if (!activeChat) return
    const title = renameValue.trim()
    if (!title || title === activeChat.title) { setRenaming(false); return }
    try {
      const updated = await api.renameProjectChat(projectId, activeChat.id, title)
      setActiveChat(updated)
      setThreads((current) => current.map((thread) =>
        thread.id === updated.id ? { ...thread, title: updated.title } : thread))
      setRenaming(false)
      setErrors([])
    } catch (caught) { showError(caught, 'Could not rename chat') }
  }
  const changeModel = async (nextModel: string | null) => {
    let target = activeChat
    const implicitThread = target === null
    if (implicitThread) setLoading(true)
    try {
      if (!target) {
        target = await api.createProjectChat(projectId, `Chat ${threads.length + 1}`)
        setActiveChat(target)
        setThreads((current) => [toSummary(target!), ...current])
      }
      const updated = await api.setProjectChatModel(projectId, target.id, nextModel)
      setActiveChat((current) => current?.id === updated.id ? updated : current)
      setThreads((current) => current.map((thread) =>
        thread.id === updated.id ? { ...thread, model: updated.model } : thread))
      if (nextModel) modelPrefs.noteUsed(nextModel)
      setErrors([])
    } catch (caught) {
      showError(caught, target ? 'Could not change model' : 'Could not create chat')
    } finally {
      if (implicitThread) setLoading(false)
    }
  }
  const deleteActive = async () => {
    if (!activeChat) return
    try {
      await api.deleteProjectChat(projectId, activeChat.id)
      const remaining = threads.filter((thread) => thread.id !== activeChat.id)
      setThreads(remaining)
      setConfirmDelete(false)
      if (remaining[0]) await loadThread(remaining[0].id)
      else setActiveChat(null)
      setErrors([])
    } catch (caught) { showError(caught, 'Could not delete chat') }
  }
  const changeThinking = async (level: string | null) => {
    if (!activeChat) return
    setSavingThinking(true)
    try {
      const updated = await api.setProjectChatThinking(projectId, activeChat.id, level)
      setActiveChat(updated)
      setThreads((current) => current.map((thread) =>
        thread.id === updated.id ? { ...thread, thinking: updated.thinking } : thread))
      setErrors([])
    } catch (caught) { showError(caught, 'Could not update thinking level') }
    finally { setSavingThinking(false) }
  }
  const loadEarlier = async () => {
    if (!activeChat || loadingEarlier) return
    setLoadingEarlier(true)
    try {
      const next = await api.projectChat(projectId, activeChat.id,
        activeChat.messages.length + MESSAGE_PAGE_SIZE)
      setActiveChat((current) => current
        ? { ...next, messages: mergeOlderMessages(current.messages, next.messages) }
        : next)
      setErrors([])
    } catch (caught) { showError(caught, 'Could not load earlier messages') }
    finally { setLoadingEarlier(false) }
  }

  const sendText = async (raw: string, retry = false) => {
    if (!api || !projectId || !canStartSend(raw, sending, composing)) return
    const text = raw.trim()
    const requestId = ++sendSeqRef.current
    streamCharsRef.current = 0
    firstDeltaMsRef.current = null
    setStreamChars(0)
    setFirstDeltaMs(null)
    setStreamStartMs(Date.now())
    setStreamNowMs(Date.now())
    setSending(true)
    setStopping(false)
    setPendingUserText(retry ? null : text)
    setStream(emptyStream())
    setFailedTurn(null)
    setErrors([])
    if (!retry) setInput('')

    let target = activeChat
    try {
      if (!target) {
        target = await api.createProjectChat(projectId,
          text.length > 28 ? `${text.slice(0, 28)}…` : text)
        if (sendSeqRef.current !== requestId) return
        setActiveChat(target)
        setThreads((current) => [toSummary(target!), ...current])
      }
      const result = await api.sendProjectChatMessageStream(projectId, target.id, text, {
        retry,
        onThinkingDelta: (delta) => {
          if (sendSeqRef.current !== requestId) return
          if (firstDeltaMsRef.current === null) firstDeltaMsRef.current = Date.now()
          const deltaAt = firstDeltaMsRef.current
          setFirstDeltaMs(deltaAt)
          streamCharsRef.current += delta.length
          setStreamChars(streamCharsRef.current)
          setStream((current) => reduceStream(current,
            { event: 'thinking_delta', text: delta }))
        },
        onTextDelta: (delta) => {
          if (sendSeqRef.current !== requestId) return
          if (firstDeltaMsRef.current === null) firstDeltaMsRef.current = Date.now()
          const deltaAt = firstDeltaMsRef.current
          setFirstDeltaMs(deltaAt)
          streamCharsRef.current += delta.length
          setStreamChars(streamCharsRef.current)
          setStream((current) => reduceStream(current,
            { event: 'text_delta', text: delta }))
        },
      })
      if (sendSeqRef.current !== requestId) return
      setStream((current) => reduceStream(current, {
        event: 'done',
        outcome: result.outcome === 'stopped' ? 'stopped' : 'completed',
      }))
      const last = result.chat.messages[result.chat.messages.length - 1]
      if (last && firstDeltaMsRef.current !== null && streamCharsRef.current > 0) {
        const elapsedMs = Math.max(250, Date.now() - firstDeltaMsRef.current)
        const rate = (streamCharsRef.current / 4) / (elapsedMs / 1000)
        setMessageStats((current) => ({ ...current,
          [messageStatsKey(last, result.chat.messages.length - 1)]: { rate, elapsedMs },
        }))
      }
      setActiveChat(result.chat)
      await useApp.getState().refreshDetail()
      const list = await api.projectChats(projectId)
      if (sendSeqRef.current === requestId) setThreads(list)
    } catch (caught) {
      if (sendSeqRef.current !== requestId) return
      const outcome = caught instanceof ApiError &&
        (caught.outcome === 'failed' || caught.outcome === 'timed_out')
        ? caught.outcome
        : undefined
      const message = caught instanceof Error && caught.message
        ? caught.message : 'Could not send message'
      const endedWithoutTerminal = /stream.*(?:ended|end)/i.test(message)
      setStream((current) => reduceStream(current, endedWithoutTerminal ? null :
        { event: 'error', error: message, outcome: outcome ?? 'failed' }))
      const saved = caught instanceof ApiError ? caught.chat : undefined
      if (saved) setActiveChat(saved)
      else if (target) {
        try { await loadThread(target.id) }
        catch (reloadError) { showError(reloadError, 'Could not reload the saved thread') }
      }
      if (caught instanceof ApiError && caught.status === 409) {
        setErrors((current) => [...current, message])
      }
      setFailedTurn({ text, messages: (saved ?? target)?.messages ?? [] })
    } finally {
      if (sendSeqRef.current === requestId) {
        setSending(false)
        setStopping(false)
        setPendingUserText(null)
      }
    }
  }

  const stopSending = async () => {
    if (!api || !projectId || !sending || stopping) return
    if (!activeChat?.id) return
    setStopping(true)
    try {
      const result = await api.abortProjectChat(projectId, activeChat.id)
      if (!result.aborted) {
        setErrors((current) => [...current.slice(-2), 'No run to stop'])
        setStopping(false)
      }
    } catch (caught) {
      setStopping(false)
      showError(caught, 'Could not stop the run')
    }
  }

  const retrySend = () => {
    if (!failedTurn) return
    void sendText(retryText(failedTurn), true)
  }
  const threadSummary = threads.find((thread) => thread.id === activeChat?.id)
  const hasEarlier = Boolean(activeChat && threadSummary &&
    activeChat.messages.length < threadSummary.message_count)
  const elapsedMs = streamStartMs === null ? 0 : Math.max(0, streamNowMs - streamStartMs)
  const speed = firstDeltaMs !== null && streamChars > 0
    ? (streamChars / 4) / Math.max(0.25, (streamNowMs - firstDeltaMs) / 1000)
    : 0
  const sendDisabled = !canStartSend(input, sending, composing)
  const sendReason = sending ? 'A message is already sending'
    : composing ? 'Message composition is in progress'
      : !input.trim() ? 'Enter a message first' : 'Send message'

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex items-center gap-1.5 border-b px-2 py-1.5">
        {renaming ? (
          <form className="flex min-w-0 flex-1 items-center gap-1" onSubmit={(event) => {
            event.preventDefault(); void submitRename()
          }}>
            <Input autoFocus value={renameValue} aria-label="Rename project chat"
              onChange={(event) => setRenameValue(event.target.value)}
              onKeyDown={(event) => { if (event.key === 'Escape') setRenaming(false) }}
              className="h-7 min-w-0 flex-1 text-xs" />
            <Button size="icon-xs" variant="ghost" type="submit" aria-label="Save chat name">
              <Check className="size-3.5" />
            </Button>
            <Button size="icon-xs" variant="ghost" type="button" aria-label="Cancel rename"
              onClick={() => setRenaming(false)}><X className="size-3.5" /></Button>
          </form>
        ) : (
          <Select value={activeChat?.id ?? ''}
            onValueChange={(value) => void selectThread(value)}
            disabled={threads.length === 0 || loading || sending}>
            <SelectTrigger className="h-7 min-w-0 flex-1 text-xs">
              <SelectValue placeholder={threads.length === 0 ? 'New chat' : 'Select chat'} />
            </SelectTrigger>
            <SelectContent>{threads.map((thread) => (
              <SelectItem key={thread.id} value={thread.id} className="text-xs">
                {thread.title} ({thread.message_count})
              </SelectItem>
            ))}</SelectContent>
          </Select>
        )}
        {!renaming && activeChat && (
          <Tooltip><TooltipTrigger asChild><Button size="icon-xs" variant="ghost"
            disabled={loading || sending} aria-label="Rename project chat" onClick={() => {
              setConfirmDelete(false); setRenameValue(activeChat.title); setRenaming(true)
            }}><Pencil className="size-3.5" /></Button></TooltipTrigger>
            <TooltipContent>Rename chat</TooltipContent></Tooltip>
        )}
        <Tooltip><TooltipTrigger asChild><Button size="icon-xs" variant="ghost"
          disabled={loading || sending} aria-label="New project chat"
          onClick={() => void createNewChat()}><MessageSquarePlus className="size-3.5" /></Button>
          </TooltipTrigger><TooltipContent>New chat</TooltipContent></Tooltip>
        {activeChat && !confirmDelete && (
          <Tooltip><TooltipTrigger asChild><Button size="icon-xs" variant="ghost"
            disabled={loading || sending} aria-label="Delete project chat"
            onClick={() => setConfirmDelete(true)}><Trash2 className="size-3.5" /></Button>
            </TooltipTrigger><TooltipContent>Delete chat</TooltipContent></Tooltip>
        )}
        {activeChat && confirmDelete && <div className="flex shrink-0 items-center gap-1">
          <Button size="xs" variant="destructive" className="h-6 px-1.5 text-[10px]"
            disabled={loading || sending} onClick={() => void deleteActive()}>Delete</Button>
          <Button size="icon-xs" variant="ghost" aria-label="Cancel delete"
            onClick={() => setConfirmDelete(false)}><X className="size-3.5" /></Button>
        </div>}
      </div>

      <div className="min-h-0 flex-1">
        <ProjectChatThread messages={activeChat?.messages ?? []} pendingUserText={pendingUserText}
          stream={stream} sending={sending} stopping={stopping} elapsedText={formatElapsed(elapsedMs)}
          speedText={speed > 0 ? formatTokensPerSec(speed) : ''} messageStats={messageStats}
          errors={errors} hasEarlier={hasEarlier} loadingEarlier={loadingEarlier}
          retryAvailable={failedTurn !== null} onEarlier={() => void loadEarlier()}
          onPrompt={(text) => void sendText(text)} onRetry={retrySend}
          onStop={() => void stopSending()} />
      </div>

      <form className="flex shrink-0 flex-col gap-1.5 border-t p-2" onSubmit={(event) => {
        event.preventDefault(); void sendText(input)
      }}>
        <Textarea value={input} onChange={(event) => setInput(event.target.value)}
          onCompositionStart={() => setComposing(true)}
          onCompositionEnd={() => setComposing(false)} onKeyDown={(event) => {
            if (event.key === 'Enter' && !event.shiftKey) {
              event.preventDefault()
              if (canStartSend(input, sending, composing)) void sendText(input)
            }
          }} placeholder="Ask about card status, errors or plans, or ask to create a worker card…"
          className="min-h-16 text-xs" />
        <div className="flex flex-wrap items-center justify-between gap-1.5">
          <div className="flex min-w-0 flex-wrap items-center gap-1.5">
            <ChatModelPicker value={activeChat?.model ?? null}
              defaultLabel={leadCardModel ? modelLabel(leadCardModel) : 'Main'} models={models} loading={modelsLoading}
              error={modelsError} disabled={!canSelectChatModel(loading, sending)}
              onOpen={() => void loadModels()}
              onRetry={() => void loadModels(true)}
              onSelect={(next) => void changeModel(next)} />
            {activeChat && <div className="flex items-center gap-1">
              <Tooltip><TooltipTrigger asChild><label className="flex cursor-pointer items-center gap-1 text-[11px] text-muted-foreground">
                <Brain className="size-3.5" /><Switch checked={chatThinking !== 'off'}
                  disabled={savingThinking || sending} aria-label="Enable thinking"
                  onCheckedChange={(checked) => {
                    void changeThinking(checked ? lastActiveThinkingRef.current : 'off')
                  }} />
              </label></TooltipTrigger><TooltipContent side="top">
                Enable / disable thinking for this chat
              </TooltipContent></Tooltip>
              <Select value={chatThinking ?? 'default'} disabled={savingThinking || sending}
                onValueChange={(value) => void changeThinking(value === 'default' ? null : value)}>
                <SelectTrigger aria-label="Thinking level" className="h-6 w-24 text-[11px]"><SelectValue /></SelectTrigger>
                <SelectContent>{THINKING_LEVELS.map((item) => (
                  <SelectItem key={item.value ?? 'default'} value={item.value ?? 'default'} className="text-xs">
                    {item.label}
                  </SelectItem>
                ))}</SelectContent>
              </Select>
            </div>}
          </div>
          <Button size="xs" type="submit" disabled={sendDisabled} aria-label={sendReason} title={sendReason}>
            <Send className="size-3" />Send
          </Button>
        </div>
      </form>
    </div>
  )
}

type MessageStats = { rate: number; elapsedMs: number }
function emptyStream(): ProjectChatStreamView {
  return { thinking: '', text: '', outcome: null, terminal: false, error: null }
}
function toSummary(chat: ProjectChat): ProjectChatSummary {
  return { id: chat.id, title: chat.title, model: chat.model, thinking: chat.thinking,
    created_ms: chat.created_ms, updated_ms: chat.updated_ms,
    message_count: chat.messages.length }
}
function messageStatsKey(message: ProjectChatMessage, index: number): string {
  return `${message.at_ms}-${index}`
}