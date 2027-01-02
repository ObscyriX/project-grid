import type {
  ProjectChatMessage,
  ProjectChatOutcome,
} from '../api/types'

export interface ProjectChatStreamView {
  thinking: string
  text: string
  outcome: ProjectChatOutcome | null
  terminal: boolean
  error: string | null
}

export type StreamRecord =
  | { event: 'thinking_delta'; text: string }
  | { event: 'text_delta'; text: string }
  | { event: 'done'; outcome?: 'completed' | 'stopped' }
  | {
      event: 'error'
      error: string
      outcome?: 'failed' | 'timed_out'
    }

export function canSelectChatModel(loading: boolean, sending: boolean): boolean {
  return !loading && !sending
}

export function canStartSend(
  draft: string,
  sending: boolean,
  composing: boolean,
): boolean {
  return draft.trim().length > 0 && !sending && !composing
}

export function reduceStream(
  view: ProjectChatStreamView,
  record: StreamRecord | null,
): ProjectChatStreamView {
  if (view.terminal) return view
  if (record === null) {
    return {
      ...view,
      outcome: 'failed',
      terminal: true,
      error: 'The stream ended before the turn completed.',
    }
  }

  if (record.event === 'thinking_delta') {
    return typeof record.text === 'string'
      ? { ...view, thinking: view.thinking + record.text }
      : { ...view, outcome: 'failed', terminal: true, error: 'Invalid stream record.' }
  }
  if (record.event === 'text_delta') {
    return typeof record.text === 'string'
      ? { ...view, text: view.text + record.text }
      : { ...view, outcome: 'failed', terminal: true, error: 'Invalid stream record.' }
  }
  if (record.event === 'done') {
    return {
      ...view,
      outcome: record.outcome ?? 'completed',
      terminal: true,
      error: null,
    }
  }
  if (record.event === 'error') {
    return {
      ...view,
      outcome: record.outcome ?? 'failed',
      terminal: true,
      error: record.error || 'The turn failed.',
    }
  }

  return {
    ...view,
    outcome: 'failed',
    terminal: true,
    error: 'Invalid stream record.',
  }
}

function messageKey(message: ProjectChatMessage): string {
  return JSON.stringify([
    message.role,
    message.text,
    message.thinking ?? null,
    message.outcome ?? null,
    message.at_ms,
  ])
}

export function mergeOlderMessages(
  shown: ProjectChatMessage[],
  older: ProjectChatMessage[],
): ProjectChatMessage[] {
  const seen = new Set<string>()
  return [...older, ...shown].filter((message) => {
    const key = messageKey(message)
    if (seen.has(key)) return false
    seen.add(key)
    return true
  })
}

export function retryText(failedTurn: {
  text: string
  messages: ProjectChatMessage[]
}): string {
  return failedTurn.text
}

export const EMPTY_STATE_COPY =
  'You can inspect card status, errors and plans, or create a worker card.'

export const QUICK_PROMPTS = [
  'Show status of all cards',
  'Why did a card fail?',
  'List plans',
] as const
