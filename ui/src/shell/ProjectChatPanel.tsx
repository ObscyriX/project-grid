import { useCallback, useEffect, useState } from 'react'
import { Loader2, MessageSquarePlus, Send, Trash2 } from 'lucide-react'
import { toast } from 'sonner'
import { Button } from '@/components/ui/button'
import { ScrollArea } from '@/components/ui/scroll-area'
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select'
import { Textarea } from '@/components/ui/textarea'
import {
  Tooltip,
  TooltipContent,
  TooltipTrigger,
} from '@/components/ui/tooltip'

import type { ModelInfo, ProjectChat, ProjectChatSummary } from '../api/types'
import { useApp } from '../state/store'

const QUICK_PROMPTS = ['status', 'errors', 'plans', 'memory']

/**
 * VS Code-style multi-thread Project Assistant chat, saved per project under
 * `<project>/chats/<id>.json` and separate from canvas worker cards.
 */
export function ProjectChatPanel() {
  const api = useApp((state) => state.api)
  const projectId = useApp((state) => state.detail?.project.id ?? null)
  const [threads, setThreads] = useState<ProjectChatSummary[]>([])
  const [activeChat, setActiveChat] = useState<ProjectChat | null>(null)
  const [models, setModels] = useState<ModelInfo[]>([])
  const [input, setInput] = useState('')
  const [loading, setLoading] = useState(false)
  const [sending, setSending] = useState(false)
  const leadCardId = useApp(
    (state) => state.detail?.project.cards.find((c) => c.parent === null)?.id ?? null,
  )

  const refreshThreads = useCallback(
    async (selectId?: string) => {
      if (!api || !projectId) return
      setLoading(true)
      try {
        const list = await api.projectChats(projectId)
        setThreads(list)
        const target = selectId ?? (list[0]?.id ?? null)
        if (target) {
          const full = await api.projectChat(projectId, target)
          setActiveChat(full)
        } else {
          setActiveChat(null)
        }
      } catch {
        setThreads([])
        setActiveChat(null)
      } finally {
        setLoading(false)
      }
    },
    [api, projectId],
  )

  useEffect(() => {
    void refreshThreads()
  }, [refreshThreads])

  useEffect(() => {
    if (!api || !projectId || !leadCardId) return
    let alive = true
    api
      .models(projectId, leadCardId)
      .then((list) => {
        if (alive) setModels(list)
      })
      .catch(() => {
        if (alive) setModels([])
      })
    return () => {
      alive = false
    }
  }, [api, projectId, leadCardId])

  const changeModel = async (value: string) => {
    if (!activeChat) return
    const nextModel = value === '__auto__' ? null : value
    try {
      const updated = await api!.setProjectChatModel(projectId!, activeChat.id, nextModel)
      setActiveChat(updated)
      setThreads((current) =>
        current.map((t) => (t.id === updated.id ? { ...t, model: updated.model } : t)),
      )
    } catch (caught) {
      toast.error(caught instanceof Error ? caught.message : 'Could not change model')
    }
  }

  if (!api || !projectId) return null

  const createNewChat = async () => {
    setLoading(true)
    try {
      const created = await api.createProjectChat(projectId, `Chat ${threads.length + 1}`)
      setActiveChat(created)
      setThreads((current) => [
        {
          id: created.id,
          title: created.title,
          created_ms: created.created_ms,
          updated_ms: created.updated_ms,
          message_count: 0,
        },
        ...current,
      ])
    } catch (caught) {
      toast.error(caught instanceof Error ? caught.message : 'Could not create chat')
    } finally {
      setLoading(false)
    }
  }

  const selectThread = async (id: string) => {
    setLoading(true)
    try {
      const full = await api.projectChat(projectId, id)
      setActiveChat(full)
    } catch (caught) {
      toast.error(caught instanceof Error ? caught.message : 'Could not load chat')
    } finally {
      setLoading(false)
    }
  }

  const deleteActive = async () => {
    if (!activeChat) return
    try {
      await api.deleteProjectChat(projectId, activeChat.id)
      const remaining = threads.filter((t) => t.id !== activeChat.id)
      setThreads(remaining)
      if (remaining[0]) {
        const next = await api.projectChat(projectId, remaining[0].id)
        setActiveChat(next)
      } else {
        setActiveChat(null)
      }
    } catch (caught) {
      toast.error(caught instanceof Error ? caught.message : 'Could not delete chat')
    }
  }

  const sendText = async (raw: string) => {
    const text = raw.trim()
    if (!text) return
    setSending(true)
    try {
      let target = activeChat
      if (!target) {
        const title = text.length > 28 ? `${text.slice(0, 28)}…` : text
        target = await api.createProjectChat(projectId, title)
      }
      const updated = await api.sendProjectChatMessage(projectId, target.id, text)
      setActiveChat(updated)
      setInput('')
      await useApp.getState().refreshDetail()
      const list = await api.projectChats(projectId)
      setThreads(list)
    } catch (caught) {
      toast.error(caught instanceof Error ? caught.message : 'Could not send message')
    } finally {
      setSending(false)
    }
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex items-center gap-1.5 border-b px-2 py-1.5">
        <Select
          value={activeChat?.id ?? ''}
          onValueChange={(value) => void selectThread(value)}
          disabled={threads.length === 0 || loading}
        >
          <SelectTrigger className="h-7 min-w-0 flex-1 text-xs">
            <SelectValue placeholder={threads.length === 0 ? 'No chats yet' : 'Select chat'} />
          </SelectTrigger>
          <SelectContent>
            {threads.map((thread) => (
              <SelectItem key={thread.id} value={thread.id} className="text-xs">
                {thread.title} ({thread.message_count})
              </SelectItem>
            ))}
          </SelectContent>
        </Select>
        <Select
          value={activeChat?.model ?? '__auto__'}
          onValueChange={(value) => void changeModel(value)}
          disabled={!activeChat || loading || sending}
        >
          <SelectTrigger className="h-7 max-w-36 text-[11px]">
            <SelectValue placeholder="Mode" />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="__auto__" className="text-xs">
              Commands (free)
            </SelectItem>
            {models.map((m) => {
              const key = `${m.provider}/${m.id}`
              return (
                <SelectItem key={key} value={key} className="text-xs">
                  {m.name || key}
                </SelectItem>
              )
            })}
          </SelectContent>
        </Select>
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
        {activeChat && (
          <Tooltip>
            <TooltipTrigger asChild>
              <Button
                size="icon-xs"
                variant="ghost"
                disabled={loading || sending}
                aria-label="Delete project chat"
                onClick={() => void deleteActive()}
              >
                <Trash2 className="size-3.5" />
              </Button>
            </TooltipTrigger>
            <TooltipContent>Delete chat</TooltipContent>
          </Tooltip>
        )}
      </div>

      <ScrollArea className="min-h-0 flex-1 px-3 py-3">
        {!activeChat || activeChat.messages.length === 0 ? (
          <div className="space-y-3 py-4 text-xs text-muted-foreground">
            <p>
              Project-scoped assistant chat. Saved with this project and separate from canvas cards.
            </p>
            <div className="flex flex-wrap gap-1.5">
              {QUICK_PROMPTS.map((prompt) => (
                <Button
                  key={prompt}
                  size="xs"
                  variant="outline"
                  disabled={sending}
                  onClick={() => void sendText(prompt)}
                >
                  {prompt}
                </Button>
              ))}
            </div>
            <p className="text-[11px]">
              Try: <code className="font-mono">create card Helper</code>,{' '}
              <code className="font-mono">stop worker-a</code>, or{' '}
              <code className="font-mono">reset worker-a</code>.
            </p>
          </div>
        ) : (
          <div className="space-y-3">
            {activeChat.messages.map((msg, idx) => (
              <div
                key={`${msg.at_ms}-${idx}`}
                className={
                  msg.role === 'user'
                    ? 'ml-6 rounded-lg bg-primary/15 px-3 py-2 text-xs'
                    : 'mr-2 rounded-lg border bg-muted/30 px-3 py-2 text-xs'
                }
              >
                <div className="mb-1 text-[10px] font-medium uppercase tracking-wide text-muted-foreground">
                  {msg.role === 'user' ? 'You' : 'Assistant'}
                </div>
                <pre className="whitespace-pre-wrap break-words font-sans text-xs">
                  {msg.text}
                </pre>
              </div>
            ))}
          </div>
        )}
      </ScrollArea>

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
          placeholder="Ask about status, errors, plans, memory, or create/stop/reset cards…"
          className="min-h-16 text-xs"
        />
        <div className="flex items-center justify-between gap-2">
          <span className="text-[10px] text-muted-foreground">
            Saved in project · Enter to send
          </span>
          <Button size="xs" type="submit" disabled={sending || !input.trim()}>
            {sending ? <Loader2 className="size-3 animate-spin" /> : <Send className="size-3" />}
            Send
          </Button>
        </div>
      </form>
    </div>
  )
}
