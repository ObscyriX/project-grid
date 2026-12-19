import type { ThreadMessageLike } from '@assistant-ui/react'

import type { ChatItem } from '../state/events'

type ThreadPart = Exclude<ThreadMessageLike['content'], string>[number]
type JsonValue = string | number | boolean | null | JsonValue[] | { [key: string]: JsonValue }

const textPart = (text: string): ThreadPart => ({ type: 'text', text })

const jsonArgs = (args: unknown): { [key: string]: JsonValue } => {
  try {
    const parsed = JSON.parse(JSON.stringify(args)) as JsonValue
    if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) return parsed
    return { value: parsed }
  } catch {
    return { value: String(args) }
  }
}

/** Turns a card's chat items into the messages the assistant-ui thread draws. Pure. */
export function toThreadMessages(items: ChatItem[]): ThreadMessageLike[] {
  const messages: ThreadMessageLike[] = []
  let assistant: Extract<ChatItem, { kind: 'assistant' | 'tool' }>[] = []

  const flushAssistant = () => {
    if (assistant.length === 0) return
    const content: ThreadPart[] = assistant.map((item) => {
      if (item.kind === 'assistant') return textPart(item.text)
      const args = jsonArgs(item.args)
      return {
        type: 'tool-call',
        toolCallId: item.call_id,
        toolName: item.name,
        args,
        argsText: JSON.stringify(args),
        ...(item.status !== 'running' && { result: item.output, isError: item.status === 'error' }),
      }
    })
    const running = assistant.some(
      (item) =>
        (item.kind === 'assistant' && item.streaming) ||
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

  for (const item of items) {
    if (item.kind === 'assistant' || item.kind === 'tool') {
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
