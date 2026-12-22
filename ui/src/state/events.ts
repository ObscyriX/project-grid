import type { AssignmentStatus, CardState, PlanItem, StoredEvent } from '../api/types'

/** One thing shown in a card's chat. `id` is unique within the card and stable across updates. */
export type ChatItem =
  | { kind: 'user'; id: string; at_ms: number; text: string }
  | { kind: 'thinking'; id: string; at_ms: number; text: string; streaming: boolean }
  | { kind: 'assistant'; id: string; at_ms: number; text: string; streaming: boolean }
  | {
      kind: 'tool'
      id: string
      at_ms: number
      call_id: string
      name: string
      args: unknown
      output: string
      status: 'running' | 'done' | 'error'
      duration_ms: number | null
    }
  | { kind: 'notice'; id: string; at_ms: number; text: string; level: 'info' | 'warning' }
  /** The model call failed. `text` is what the provider said, word for word. */
  | { kind: 'error'; id: string; at_ms: number; text: string }

export interface AssignmentView {
  id: number
  lead: string
  worker: string
  task: string
  status: AssignmentStatus
}

/** Everything the page shows for one card, built from its logged events. */
export interface CardView {
  /** The number of the last event folded in. */
  seq: number
  items: ChatItem[]
  state: CardState
  detail: string | null
  /** True from `run_started` until the run settles or the agent exits. */
  running: boolean
  /** When the run in progress started, as the server stamped it; null when no run is in progress. */
  run_started_ms: number | null
  /** True from the start of a run until the first thing arrives from the model. */
  waiting: boolean
  /** What the provider said when the model call of the last run failed; null once the next run starts. */
  last_error: string | null
  plan: { text: string; items: PlanItem[]; at_ms: number } | null
  cost: number
  input_tokens: number
  output_tokens: number
  /** Timestamp of first streamed delta in the current or last run. */
  stream_started_ms: number | null
  /** Timestamp of most recent streamed delta in the current or last run. */
  stream_last_ms: number | null
  /** Characters received across thinking_delta and text_delta in the current or last run. */
  stream_chars: number
  assignments: AssignmentView[]
}

export function emptyCardView(): CardView {
  return {
    seq: 0,
    items: [],
    state: 'stopped',
    detail: null,
    running: false,
    run_started_ms: null,
    waiting: false,
    last_error: null,
    plan: null,
    cost: 0,
    input_tokens: 0,
    output_tokens: 0,
    stream_started_ms: null,
    stream_last_ms: null,
    stream_chars: 0,
    assignments: [],
  }
}

/** Folds one event into a view. Pure: returns a new view, or the same one when the event changes nothing. */
export function applyEvent(_view: CardView, _stored: StoredEvent): CardView {
  if (_stored.seq <= _view.seq) return _view

  const seq = _stored.seq
  const event = _stored.event
  let next: CardView = {
    ..._view,
    seq,
    items: [..._view.items],
    assignments: _view.assignments.map((assignment) => ({ ...assignment })),
    plan: _view.plan
      ? { ..._view.plan, items: _view.plan.items.map((item) => ({ ...item })) }
      : null,
  }

  const closeStreamingThinking = () => {
    next.items = next.items.map((item) =>
      item.kind === 'thinking' && item.streaming ? { ...item, streaming: false } : item,
    )
  }

  switch (event.type) {
    case 'run_started':
      next = {
        ...next,
        running: true,
        run_started_ms: _stored.at_ms,
        waiting: true,
        last_error: null,
        stream_started_ms: null,
        stream_last_ms: null,
        stream_chars: 0,
      }
      break

    case 'state':
      next = {
        ...next,
        state: event.state,
        detail: event.detail === undefined || event.detail === null ? null : event.detail,
      }
      break

    case 'session_reset':
      next = {
        ...next,
        items: [],
        running: false,
        run_started_ms: null,
        waiting: false,
        last_error: null,
        stream_started_ms: null,
        stream_last_ms: null,
        stream_chars: 0,
      }
      break

    case 'usage':
      next = {
        ...next,
        input_tokens: next.input_tokens + event.input_tokens,
        output_tokens: next.output_tokens + event.output_tokens,
        cost: next.cost + event.cost,
      }
      break

    case 'user_message':
      next.items = [
        ...next.items,
        { kind: 'user', id: `user-${seq}`, at_ms: _stored.at_ms, text: event.text },
      ]
      break

    case 'text_delta': {
      next = {
        ...next,
        waiting: false,
        stream_started_ms: next.stream_started_ms ?? _stored.at_ms,
        stream_last_ms: _stored.at_ms,
        stream_chars: next.stream_chars + event.text.length,
      }
      closeStreamingThinking()
      let index = -1
      for (let i = next.items.length - 1; i >= 0; i -= 1) {
        const item = next.items[i]
        if (item.kind === 'assistant' && item.streaming) {
          index = i
          break
        }
      }
      if (index >= 0) {
        const item = next.items[index]
        if (item.kind === 'assistant') {
          next.items = next.items.map((current, i) =>
            i === index && current.kind === 'assistant'
              ? { ...item, text: item.text + event.text }
              : current,
          )
        }
      } else {
        next.items = [
          ...next.items,
          {
            kind: 'assistant',
            id: `assistant-${seq}`,
            at_ms: _stored.at_ms,
            text: event.text,
            streaming: true,
          },
        ]
      }
      break
    }

    case 'assistant_message': {
      next = { ...next, waiting: false }
      closeStreamingThinking()
      let index = -1
      for (let i = next.items.length - 1; i >= 0; i -= 1) {
        const item = next.items[i]
        if (item.kind === 'assistant' && item.streaming) {
          index = i
          break
        }
      }
      if (index >= 0) {
        next.items = next.items.map((item, i) =>
          i === index && item.kind === 'assistant'
            ? { ...item, text: event.text, streaming: false }
            : item,
        )
      } else {
        next.items = [
          ...next.items,
          {
            kind: 'assistant',
            id: `assistant-${seq}`,
            at_ms: _stored.at_ms,
            text: event.text,
            streaming: false,
          },
        ]
      }
      break
    }

    case 'tool_started':
      next = { ...next, waiting: false }
      closeStreamingThinking()
      next.items = [
        ...next.items,
        {
          kind: 'tool',
          id: `tool-${seq}`,
          at_ms: _stored.at_ms,
          call_id: event.call_id,
          name: event.name,
          args: event.args,
          output: '',
          status: 'running',
          duration_ms: null,
        },
      ]
      break

    case 'tool_output':
      next.items = next.items.map((item) =>
        item.kind === 'tool' && item.call_id === event.call_id
          ? { ...item, output: event.text }
          : item,
      )
      break

    case 'tool_finished':
      next.items = next.items.map((item) => {
        if (item.kind !== 'tool' || item.call_id !== event.call_id) return item
        return {
          ...item,
          output: event.text || item.output,
          status: event.is_error ? 'error' : 'done',
          duration_ms: event.duration_ms,
        }
      })
      break

    case 'plan':
      next = {
        ...next,
        plan: {
          text: event.text,
          items: event.items.map((item) => ({ ...item })),
          at_ms: _stored.at_ms,
        },
      }
      break

    case 'assignment': {
      const assignment = {
        id: event.id,
        lead: event.lead,
        worker: event.worker,
        task: event.task,
        status: event.status,
      }
      const index = next.assignments.findIndex((item) => item.id === event.id)
      if (index >= 0) {
        next.assignments = next.assignments.map((item, i) => (i === index ? assignment : item))
      } else {
        next.assignments = [...next.assignments, assignment]
      }
      next.assignments = [...next.assignments].sort((a, b) => a.id - b.id)
      break
    }

    case 'notice':
      next.items = [
        ...next.items,
        { kind: 'notice', id: `notice-${seq}`, at_ms: _stored.at_ms, text: event.text, level: 'warning' },
      ]
      break

    case 'model_error':
      next = { ...next, waiting: false, last_error: event.text }
      closeStreamingThinking()
      next.items = next.items.map((item) =>
        item.kind === 'assistant' && item.streaming ? { ...item, streaming: false } : item,
      )
      next.items = [
        ...next.items,
        { kind: 'error', id: `error-${seq}`, at_ms: _stored.at_ms, text: event.text },
      ]
      break

    case 'run_settled':
      next = { ...next, running: false, waiting: false, run_started_ms: null }
      closeStreamingThinking()
      if (event.aborted) {
        next.items = next.items.map((item) => {
          if (item.kind === 'assistant' && item.streaming) return { ...item, streaming: false }
          if (item.kind === 'tool' && item.status === 'running') return { ...item, status: 'error' }
          return item
        })
        next.items = [
          ...next.items,
          { kind: 'notice', id: `notice-${seq}`, at_ms: _stored.at_ms, text: 'Run aborted', level: 'info' },
        ]
      }
      break

    case 'exited':
      next = { ...next, running: false, waiting: false, run_started_ms: null }
      closeStreamingThinking()
      next.items = next.items.map((item) => {
        if (item.kind === 'assistant' && item.streaming) return { ...item, streaming: false }
        if (item.kind === 'tool' && item.status === 'running') return { ...item, status: 'error' }
        return item
      })
      break

    case 'thinking_delta': {
      next = {
        ...next,
        waiting: false,
        stream_started_ms: next.stream_started_ms ?? _stored.at_ms,
        stream_last_ms: _stored.at_ms,
        stream_chars: next.stream_chars + event.text.length,
      }
      let index = -1
      for (let i = next.items.length - 1; i >= 0; i -= 1) {
        const item = next.items[i]
        if (item.kind === 'thinking' && item.streaming) {
          index = i
          break
        }
      }
      if (index >= 0) {
        const item = next.items[index]
        if (item.kind === 'thinking') {
          next.items = next.items.map((current, i) =>
            i === index && current.kind === 'thinking'
              ? { ...item, text: item.text + event.text }
              : current,
          )
        }
      } else {
        next.items = [
          ...next.items,
          {
            kind: 'thinking',
            id: `thinking-${seq}`,
            at_ms: _stored.at_ms,
            text: event.text,
            streaming: true,
          },
        ]
      }
      break
    }
  }

  return next
}

export function applyEvents(_view: CardView, _events: StoredEvent[]): CardView {
  let view = _view
  for (const stored of _events) view = applyEvent(view, stored)
  return view
}

/** The text of the last message a human or a lead sent to the card, for a Retry button; null when there is none. */
export function lastUserText(_view: CardView): string | null {
  for (let i = _view.items.length - 1; i >= 0; i -= 1) {
    const item = _view.items[i]
    if (item.kind === 'user') return item.text
  }
  return null
}

/** Approximate streamed tokens/sec (~4 chars/token) for a card's current or last run. */
export function streamTokensPerSec(_view: CardView, _nowMs?: number): number {
  if (_view.stream_chars <= 0 || _view.stream_started_ms === null) return 0
  const endMs = _view.running && _nowMs !== undefined
    ? Math.max(_view.stream_last_ms ?? _view.stream_started_ms, _nowMs)
    : (_view.stream_last_ms ?? _view.stream_started_ms)
  const seconds = Math.max(0.25, (endMs - _view.stream_started_ms) / 1000)
  const tokens = _view.stream_chars / 4
  const rate = tokens / seconds
  return Number.isFinite(rate) && rate > 0 ? rate : 0
}
