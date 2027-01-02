import type { ThreadMessageLike } from '@assistant-ui/react'

import type { ChatItem } from '../state/events'

type ThreadPart = Exclude<ThreadMessageLike['content'], string>[number]
type JsonValue = string | number | boolean | null | JsonValue[] | { [key: string]: JsonValue }

const textPart = (text: string): ThreadPart => ({ type: 'text', text })
const reasoningPart = (text: string): ThreadPart => ({ type: 'reasoning', text })

const jsonArgs = (args: unknown): { [key: string]: JsonValue } => {
  try {
    const parsed = JSON.parse(JSON.stringify(args)) as JsonValue
    if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) return parsed
    return { value: parsed }
  } catch {
    return { value: String(args) }
  }
}

export interface ConvertOptions {
  showThinking?: boolean
  taskId?: string | null
}

export function filterChatItemsByTaskId(
  items: ChatItem[],
  taskId: string | null,
): ChatItem[] {
  return items.filter((item) => {
    const itemTaskId = (item as ChatItem & { task_id?: string | null }).task_id
    return taskId === null
      ? itemTaskId == null
      : itemTaskId === taskId
  })
}

/** Turns a card's chat items into the messages the assistant-ui thread draws. Pure. */
export function toThreadMessages(items: ChatItem[], options?: ConvertOptions): ThreadMessageLike[] {
  const showThinking = options?.showThinking ?? true
  const filtered = filterChatItemsByTaskId(items, options?.taskId ?? null)
  const messages: ThreadMessageLike[] = []
  let assistant: Extract<ChatItem, { kind: 'thinking' | 'assistant' | 'tool' }>[] = []

  const flushAssistant = () => {
    if (assistant.length === 0) return
    const content: ThreadPart[] = []
    for (const item of assistant) {
      if (item.kind === 'thinking') {
        if (showThinking && item.text.length > 0) {
          content.push(reasoningPart(item.text))
        }
        continue
      }
      if (item.kind === 'assistant') {
        content.push(textPart(item.text))
        continue
      }
      const args = jsonArgs(item.args)
      content.push({
        type: 'tool-call',
        toolCallId: item.call_id,
        toolName: item.name,
        args,
        argsText: JSON.stringify(args),
        ...(item.status !== 'running' && { result: item.output, isError: item.status === 'error' }),
      })
    }
    if (content.length === 0) {
      assistant = []
      return
    }
    const running = assistant.some(
      (item) =>
        ((item.kind === 'assistant' || item.kind === 'thinking') && item.streaming) ||
        (item.kind === 'tool' && item.status === 'running'),
    )
    messages.push({
      id: assistant[0].id,
      role: 'assistant',
      content,
      ...(running && { status: { type: 'running' } }),
    })
    assistant = []
  }

  for (const item of filtered) {
    if (item.kind === 'thinking' || item.kind === 'assistant' || item.kind === 'tool') {
      assistant.push(item)
      continue
    }
    flushAssistant()
    messages.push({
      id: item.id,
      role: item.kind === 'user' ? 'user' : 'system',
      content: [textPart(item.text)],
      ...(item.kind === 'notice' && {
        metadata: { custom: { kind: 'notice', level: item.level } },
      }),
      ...(item.kind === 'error' && {
        metadata: { custom: { kind: 'error' } },
      }),
    })
  }
  flushAssistant()

  return messages
}
