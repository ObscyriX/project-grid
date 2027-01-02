import { describe, expect, it } from 'vitest'

import type { AgentEvent, StoredEvent } from '../api/types'
import { applyEvent, applyEvents, emptyCardView, lastUserText, streamTokensPerSec, taskEventMatchesCard, taskEventTaskId, type CardView, type ChatItem } from './events'

/** Numbers events after the view's last one, 10 ms apart. */
function fold(events: AgentEvent[], from: CardView = emptyCardView()): CardView {
  const stored: StoredEvent[] = events.map((event, i) => ({
    seq: from.seq + i + 1,
    at_ms: 1_700_000_000_000 + (from.seq + i + 1) * 10,
    event,
  }))
  return applyEvents(from, stored)
}

function deepFreeze<T>(value: T): T {
  if (value && typeof value === 'object') {
    Object.values(value).forEach(deepFreeze)
    Object.freeze(value)
  }
  return value
}

const shape = (items: ChatItem[]) =>
  items.map((item) => (item.kind === 'tool' ? `tool:${item.name}:${item.status}` : `${item.kind}:${item.text}`))

describe('emptyCardView', () => {
  it('is a stopped card with nothing in it', () => {
    expect(emptyCardView()).toEqual({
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
    })
  })
})

describe('task live event filtering', () => {
  it('matches task and question events by exact task id and ignores task events in card chat', () => {
    const taskEvent: AgentEvent = { type: 'tasks_changed', task_id: 't2', tasks: [] }
    const questionEvent: AgentEvent = { type: 'question_changed', task_id: 't2', question: {} }
    expect(taskEventTaskId(taskEvent)).toBe('t2')
    expect(taskEventMatchesCard(taskEvent, 't2')).toBe(true)
    expect(taskEventMatchesCard(taskEvent, 't1')).toBe(false)
    expect(taskEventMatchesCard(questionEvent, 't2')).toBe(true)
    const view = emptyCardView()
    expect(applyEvent(view, { seq: 99, at_ms: 1, event: taskEvent })).toBe(view)
  })
})

describe('applyEvent', () => {
  it('builds the chat of a simple run', () => {
    const view = fold([
      { type: 'state', state: 'idle' },
      { type: 'run_started' },
      { type: 'state', state: 'running' },
      { type: 'user_message', text: 'Hi' },
      { type: 'text_delta', text: 'Hel' },
      { type: 'text_delta', text: 'lo' },
      { type: 'assistant_message', text: 'Hello' },
      { type: 'usage', input_tokens: 100, output_tokens: 5, cost: 0.25 },
      { type: 'run_settled', aborted: false },
      { type: 'state', state: 'idle' },
    ])
    expect(shape(view.items)).toEqual(['user:Hi', 'assistant:Hello'])
    expect(view.items[1]).toMatchObject({ kind: 'assistant', streaming: false })
    expect(view).toMatchObject({ seq: 10, state: 'idle', running: false, input_tokens: 100, output_tokens: 5, cost: 0.25 })
    expect(view.items[0].at_ms).toBe(1_700_000_000_040)
  })

  it('shows a reply while it is being written', () => {
    const view = fold([{ type: 'run_started' }, { type: 'user_message', text: 'Hi' }, { type: 'text_delta', text: 'Hel' }, { type: 'text_delta', text: 'lo' }])
    expect(view.running).toBe(true)
    expect(view.items[1]).toMatchObject({ kind: 'assistant', text: 'Hello', streaming: true })
  })

  it('lets the finished reply replace what was streamed, keeping the item', () => {
    const streaming = fold([{ type: 'text_delta', text: 'Helo' }])
    const done = fold([{ type: 'assistant_message', text: 'Hello' }], streaming)
    expect(done.items).toHaveLength(1)
    expect(done.items[0]).toMatchObject({ kind: 'assistant', text: 'Hello', streaming: false })
    expect(done.items[0].id).toBe(streaming.items[0].id)
  })

  it('adds a finished reply that was never streamed', () => {
    const view = fold([{ type: 'user_message', text: 'Hi' }, { type: 'assistant_message', text: 'Done.' }])
    expect(shape(view.items)).toEqual(['user:Hi', 'assistant:Done.'])
  })

  it('accumulates thinking deltas and finishes thinking when reply or run ends', () => {
    const view = fold([
      { type: 'run_started' },
      { type: 'thinking_delta', text: 'First, ' },
      { type: 'thinking_delta', text: 'check files.' },
      { type: 'text_delta', text: 'Done.' },
      { type: 'assistant_message', text: 'Done.' },
      { type: 'run_settled', aborted: false },
    ])
    expect(shape(view.items)).toEqual(['thinking:First, check files.', 'assistant:Done.'])
    const thinking = view.items[0]
    expect(thinking.kind).toBe('thinking')
    if (thinking.kind === 'thinking') {
      expect(thinking.streaming).toBe(false)
    }

    const aborted = fold([
      { type: 'run_started' },
      { type: 'thinking_delta', text: 'still thinking' },
      { type: 'run_settled', aborted: true },
    ])
    expect(aborted.items[0]).toMatchObject({ kind: 'thinking', text: 'still thinking', streaming: false })

    // Separate thinking blocks around a tool call stay separate items.
    const split = fold([
      { type: 'run_started' },
      { type: 'thinking_delta', text: 'Think 1' },
      { type: 'tool_started', call_id: 'c1', name: 'bash', args: { command: 'ls' } },
      { type: 'tool_finished', call_id: 'c1', is_error: false, text: 'ok', duration_ms: 5 },
      { type: 'thinking_delta', text: 'Think 2' },
      { type: 'run_settled', aborted: false },
    ])
    expect(shape(split.items)).toEqual(['thinking:Think 1', 'tool:bash:done', 'thinking:Think 2'])

    // Normal run_settled closes any streaming assistant item so the next run starts fresh.
    const twoRuns = fold([
      { type: 'run_started' },
      { type: 'text_delta', text: 'First reply' },
      { type: 'run_settled', aborted: false },
      { type: 'run_started' },
      { type: 'text_delta', text: 'Second reply' },
      { type: 'run_settled', aborted: false },
    ])
    expect(shape(twoRuns.items)).toEqual(['assistant:First reply', 'assistant:Second reply'])
    expect(twoRuns.items[0]).toMatchObject({ streaming: false })
    expect(twoRuns.items[1]).toMatchObject({ streaming: false })
  })

  it('follows a tool call from start to finish', () => {
    const started = fold([
      { type: 'text_delta', text: 'Let me look.' },
      { type: 'assistant_message', text: 'Let me look.' },
      { type: 'tool_started', call_id: 'c1', name: 'bash', args: { command: 'ls' } },
    ])
    expect(shape(started.items)).toEqual(['assistant:Let me look.', 'tool:bash:running'])
    expect(started.items[1]).toMatchObject({ call_id: 'c1', args: { command: 'ls' }, output: '', duration_ms: null })

    const output = fold([{ type: 'tool_output', call_id: 'c1', text: 'a.txt' }], started)
    expect(output.items[1]).toMatchObject({ output: 'a.txt', status: 'running' })

    const finished = fold([{ type: 'tool_finished', call_id: 'c1', is_error: false, text: 'a.txt\nb.txt', duration_ms: 12 }], output)
    expect(finished.items[1]).toMatchObject({ output: 'a.txt\nb.txt', status: 'done', duration_ms: 12 })
    expect(finished.items[1].id).toBe(started.items[1].id)

    const after = fold([{ type: 'text_delta', text: 'Two files.' }], finished)
    expect(shape(after.items)).toEqual(['assistant:Let me look.', 'tool:bash:done', 'assistant:Two files.'])
  })

  it('marks a failed tool call and keeps earlier output when the result is empty', () => {
    const view = fold([
      { type: 'tool_started', call_id: 'c1', name: 'bash', args: {} },
      { type: 'tool_output', call_id: 'c1', text: 'partial' },
      { type: 'tool_finished', call_id: 'c1', is_error: true, text: '', duration_ms: null },
    ])
    expect(view.items[0]).toMatchObject({ status: 'error', output: 'partial' })
  })

  it('ignores tool events for a call it has not seen', () => {
    const view = fold([
      { type: 'tool_output', call_id: 'ghost', text: 'x' },
      { type: 'tool_finished', call_id: 'ghost', is_error: false, text: 'x', duration_ms: 1 },
    ])
    expect(view.items).toEqual([])
    expect(view.seq).toBe(2)
  })

  it('closes what was open when a run is aborted', () => {
    const view = fold([
      { type: 'run_started' },
      { type: 'text_delta', text: 'Half a rep' },
      { type: 'tool_started', call_id: 'c1', name: 'bash', args: {} },
      { type: 'run_settled', aborted: true },
    ])
    expect(view.running).toBe(false)
    expect(view.items[0]).toMatchObject({ kind: 'assistant', text: 'Half a rep', streaming: false })
    expect(view.items[1]).toMatchObject({ kind: 'tool', status: 'error' })
    expect(view.items[2]).toMatchObject({ kind: 'notice' })
    expect(view.items).toHaveLength(3)
  })

  it('adds no notice when a run settles normally', () => {
    const view = fold([{ type: 'run_started' }, { type: 'assistant_message', text: 'ok' }, { type: 'run_settled', aborted: false }])
    expect(shape(view.items)).toEqual(['assistant:ok'])
  })

  it('closes what was open when the agent exits', () => {
    const view = fold([{ type: 'run_started' }, { type: 'text_delta', text: 'Half' }, { type: 'exited', code: 3, detail: 'boom' }])
    expect(view.running).toBe(false)
    expect(view.items[0]).toMatchObject({ streaming: false })
  })

  it('shows notices', () => {
    const view = fold([{ type: 'notice', text: 'Retrying after: 529 overloaded' }])
    expect(shape(view.items)).toEqual(['notice:Retrying after: 529 overloaded'])
  })

  it('keeps the state and why a card failed', () => {
    const failed = fold([{ type: 'state', state: 'failed', detail: 'simulated crash' }])
    expect(failed).toMatchObject({ state: 'failed', detail: 'simulated crash' })
    expect(fold([{ type: 'state', state: 'idle' }], failed)).toMatchObject({ state: 'idle', detail: null })
  })

  it('keeps the latest plan and when it changed', () => {
    const view = fold([
      { type: 'plan', text: '- [ ] a', items: [{ text: 'a', state: 'todo' }] },
      { type: 'plan', text: '- [x] a', items: [{ text: 'a', state: 'done' }] },
    ])
    expect(view.plan).toEqual({ text: '- [x] a', items: [{ text: 'a', state: 'done' }], at_ms: 1_700_000_000_020 })
    expect(view.items).toEqual([])
  })

  it('adds up usage', () => {
    const view = fold([
      { type: 'usage', input_tokens: 100, output_tokens: 5, cost: 0.1 },
      { type: 'usage', input_tokens: 50, output_tokens: 7, cost: 0.2 },
    ])
    expect(view.input_tokens).toBe(150)
    expect(view.output_tokens).toBe(12)
    expect(view.cost).toBeCloseTo(0.3)
  })

  it('keeps one entry per assignment, updated in place', () => {
    const view = fold([
      { type: 'assignment', id: 2, lead: 'main', worker: 'b', task: 'two', status: 'sent' },
      { type: 'assignment', id: 1, lead: 'main', worker: 'a', task: 'one', status: 'sent' },
      { type: 'assignment', id: 2, lead: 'main', worker: 'b', task: 'two', status: 'reported' },
    ])
    expect(view.assignments).toEqual([
      { id: 1, lead: 'main', worker: 'a', task: 'one', status: 'sent' },
      { id: 2, lead: 'main', worker: 'b', task: 'two', status: 'reported' },
    ])
  })

  it('ignores an event it has already seen', () => {
    const view = fold([{ type: 'user_message', text: 'Hi' }, { type: 'text_delta', text: 'Hello' }])
    const again = applyEvent(view, { seq: 2, at_ms: 1, event: { type: 'text_delta', text: 'Hello' } })
    expect(again).toBe(view)
    const older = applyEvent(view, { seq: 1, at_ms: 1, event: { type: 'user_message', text: 'Hi' } })
    expect(older).toBe(view)
  })

  it('never changes the view it is given', () => {
    let view = deepFreeze(emptyCardView())
    const events: AgentEvent[] = [
      { type: 'run_started' },
      { type: 'user_message', text: 'Hi' },
      { type: 'text_delta', text: 'a' },
      { type: 'text_delta', text: 'b' },
      { type: 'tool_started', call_id: 'c1', name: 'bash', args: {} },
      { type: 'tool_output', call_id: 'c1', text: 'x' },
      { type: 'tool_finished', call_id: 'c1', is_error: false, text: 'y', duration_ms: 1 },
      { type: 'assignment', id: 1, lead: 'main', worker: 'a', task: 't', status: 'sent' },
      { type: 'assignment', id: 1, lead: 'main', worker: 'a', task: 't', status: 'reported' },
      { type: 'plan', text: '', items: [] },
      { type: 'usage', input_tokens: 1, output_tokens: 1, cost: 0 },
      { type: 'run_settled', aborted: true },
    ]
    for (const event of events) {
      view = deepFreeze(fold([event], view))
    }
    expect(view.seq).toBe(events.length)
  })

  it('gives every item its own id', () => {
    const view = fold([
      { type: 'user_message', text: 'one' },
      { type: 'assistant_message', text: 'two' },
      { type: 'tool_started', call_id: 'c1', name: 'bash', args: {} },
      { type: 'notice', text: 'three' },
      { type: 'user_message', text: 'four' },
    ])
    expect(new Set(view.items.map((i) => i.id)).size).toBe(5)
  })
})

describe('a failed model call', () => {
  const failed: AgentEvent[] = [
    { type: 'run_started' },
    { type: 'state', state: 'running' },
    { type: 'user_message', text: 'hi' },
    { type: 'model_error', text: '404 model not available to this API key' },
    { type: 'run_settled', aborted: false },
    { type: 'state', state: 'idle' },
  ]

  it('is a row of its own, and stays on the card after the run settles', () => {
    const view = fold(failed)
    expect(shape(view.items)).toEqual(['user:hi', 'error:404 model not available to this API key'])
    expect(view.items[1]).toMatchObject({ kind: 'error', id: 'error-4', at_ms: 1_700_000_000_040 })
    expect(view).toMatchObject({ state: 'idle', running: false, waiting: false, last_error: '404 model not available to this API key' })
  })

  it('is forgotten when the next run starts, but its row stays in the chat', () => {
    const view = fold([{ type: 'run_started' }, { type: 'user_message', text: 'again' }], fold(failed))
    expect(view.last_error).toBeNull()
    expect(shape(view.items)).toEqual(['user:hi', 'error:404 model not available to this API key', 'user:again'])
  })

  it('closes a reply that was half written', () => {
    const view = fold([
      { type: 'run_started' },
      { type: 'user_message', text: 'hi' },
      { type: 'text_delta', text: 'Half an ans' },
      { type: 'model_error', text: 'connection reset' },
    ])
    expect(view.items[1]).toMatchObject({ kind: 'assistant', text: 'Half an ans', streaming: false })
    expect(view.items[2]).toMatchObject({ kind: 'error', text: 'connection reset' })
  })
})

describe('waiting for the model', () => {
  it('starts with the run and remembers when', () => {
    const view = fold([{ type: 'run_started' }, { type: 'state', state: 'running' }, { type: 'user_message', text: 'hi' }])
    expect(view).toMatchObject({ running: true, waiting: true, run_started_ms: 1_700_000_000_010 })
  })

  it.each<[string, AgentEvent]>([
    ['text', { type: 'text_delta', text: 'H' }],
    ['thinking', { type: 'thinking_delta', text: 'hmm' }],
    ['a whole reply', { type: 'assistant_message', text: 'Hello' }],
    ['a tool call', { type: 'tool_started', call_id: 'c1', name: 'bash', args: {} }],
    ['a failure', { type: 'model_error', text: 'boom' }],
  ])('ends when %s arrives', (_name, event) => {
    const view = fold([{ type: 'run_started' }, { type: 'user_message', text: 'hi' }, event])
    expect(view.waiting).toBe(false)
    expect(view.running).toBe(true)
    expect(view.run_started_ms).toBe(1_700_000_000_010)
  })

  it('is not ended by a notice, so a retry still shows as waiting', () => {
    const view = fold([{ type: 'run_started' }, { type: 'user_message', text: 'hi' }, { type: 'notice', text: 'The engine is retrying in 4s (try 2 of 3): 429' }])
    expect(view.waiting).toBe(true)
  })

  it.each<[string, AgentEvent]>([
    ['the run settles', { type: 'run_settled', aborted: false }],
    ['the run is aborted', { type: 'run_settled', aborted: true }],
    ['the agent exits', { type: 'exited', code: 3, detail: 'crash' }],
  ])('ends, with the run, when %s', (_name, event) => {
    const view = fold([{ type: 'run_started' }, { type: 'user_message', text: 'hi' }, event])
    expect(view).toMatchObject({ running: false, waiting: false, run_started_ms: null })
  })

  it('starts again with a second run', () => {
    const view = fold([
      { type: 'run_started' },
      { type: 'text_delta', text: 'a' },
      { type: 'assistant_message', text: 'a' },
      { type: 'run_settled', aborted: false },
      { type: 'run_started' },
    ])
    expect(view).toMatchObject({ running: true, waiting: true, run_started_ms: 1_700_000_000_050 })
  })
})

describe('notices', () => {
  it('from the engine are warnings; an aborted run is only information', () => {
    const view = fold([
      { type: 'run_started' },
      { type: 'notice', text: 'The engine is retrying in 4s (try 2 of 3): 429' },
      { type: 'run_settled', aborted: true },
    ])
    expect(view.items).toMatchObject([
      { kind: 'notice', level: 'warning', text: 'The engine is retrying in 4s (try 2 of 3): 429' },
      { kind: 'notice', level: 'info', text: 'Run aborted' },
    ])
  })

  it('passes a notice text through unchanged', () => {
    const text = 'The engine is retrying in 4s (try 2 of 3): <message>'
    const view = fold([{ type: 'notice', text }])
    expect(view.items[0]).toMatchObject({ kind: 'notice', text })
  })
})

describe('lastUserText', () => {
  it('is the newest message sent to the card', () => {
    expect(lastUserText(emptyCardView())).toBeNull()
    const view = fold([
      { type: 'user_message', text: 'first' },
      { type: 'assistant_message', text: 'ok' },
      { type: 'user_message', text: 'second' },
      { type: 'model_error', text: 'boom' },
    ])
    expect(lastUserText(view)).toBe('second')
  })
})

describe('session_reset', () => {
  it('clears chat items and run state while keeping plan, assignments and totals', () => {
    const view = fold([
      { type: 'run_started' },
      { type: 'user_message', text: 'old task' },
      { type: 'assistant_message', text: 'old reply' },
      { type: 'usage', input_tokens: 100, output_tokens: 20, cost: 0.5 },
      { type: 'plan', text: '- [x] done', items: [{ text: 'done', state: 'done' }] },
      { type: 'assignment', id: 1, lead: 'main', worker: 'w1', task: 'work', status: 'reported' },
      { type: 'model_error', text: 'boom' },
      { type: 'session_reset' },
    ])
    expect(view.items).toEqual([])
    expect(view.running).toBe(false)
    expect(view.waiting).toBe(false)
    expect(view.run_started_ms).toBeNull()
    expect(view.last_error).toBeNull()
    expect(view.seq).toBe(8)
    expect(view.cost).toBe(0.5)
    expect(view.input_tokens).toBe(100)
    expect(view.output_tokens).toBe(20)
    expect(view.plan?.items).toEqual([{ text: 'done', state: 'done' }])
    expect(view.assignments).toHaveLength(1)
  })
})

describe('streamTokensPerSec', () => {
  it('estimates streaming tokens per second from deltas and keeps it after settling', () => {
    const base = fold([
      { type: 'run_started' },
      { type: 'thinking_delta', text: 'a'.repeat(40) },
    ])
    const grown = applyEvent(base, {
      seq: base.seq + 1,
      at_ms: (base.stream_started_ms ?? 0) + 2000,
      event: { type: 'text_delta', text: 'b'.repeat(40) },
    })
    expect(streamTokensPerSec(grown)).toBeCloseTo(10, 1)
    const settled = applyEvent(grown, {
      seq: grown.seq + 1,
      at_ms: (base.stream_started_ms ?? 0) + 3000,
      event: { type: 'run_settled', aborted: false },
    })
    expect(streamTokensPerSec(settled)).toBeCloseTo(10, 1)
  })
})
