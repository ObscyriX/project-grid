import { describe, expect, it } from 'vitest'

import type { ProjectChatMessage } from '../api/types'
import {
  EMPTY_STATE_COPY,
  QUICK_PROMPTS,
  canSelectChatModel,
  canStartSend,
  mergeOlderMessages,
  reduceStream,
  retryText,
  type ProjectChatStreamView,
} from './projectChat'

/*
 * Contract:
 * canSelectChatModel(loading:boolean, sending:boolean): boolean
 * canStartSend(draft:string, sending:boolean, composing:boolean): boolean
 * reduceStream(view:ProjectChatStreamView, record:StreamRecord|null): ProjectChatStreamView
 * StreamRecord is {event:'thinking_delta'|'text_delta'|'done'|'error', ...};
 * a null record means the network stream ended.
 * mergeOlderMessages(shown:ProjectChatMessage[], older:ProjectChatMessage[]): ProjectChatMessage[]
 * retryText(failedTurn:{text:string, messages:ProjectChatMessage[]}): string
 * EMPTY_STATE_COPY:string; QUICK_PROMPTS:readonly string[]
 */

const stream = (): ProjectChatStreamView => ({
  thinking: '',
  text: '',
  outcome: null,
  terminal: false,
  error: null,
})

describe('canSelectChatModel', () => {
  it('allows model selection without a thread and with an idle active thread', () => {
    expect(canSelectChatModel(false, false)).toBe(true)
  })

  it.each([
    [true, false],
    [false, true],
    [true, true],
  ])('blocks model selection while loading or sending (%s, %s)', (loading, sending) => {
    expect(canSelectChatModel(loading, sending)).toBe(false)
  })
})

describe('canStartSend', () => {
  it('allows normal non-empty text but blocks blanks, an active send and IME composition', () => {
    expect(canStartSend('  status?  ', false, false)).toBe(true)
    expect(canStartSend('', false, false)).toBe(false)
    expect(canStartSend('   ', false, false)).toBe(false)
    expect(canStartSend('status', true, false)).toBe(false)
    expect(canStartSend('status', false, true)).toBe(false)
  })
})

describe('reduceStream', () => {
  it('accumulates thinking and text deltas in order', () => {
    let view = reduceStream(stream(), { event: 'thinking_delta', text: 'check ' })
    view = reduceStream(view, { event: 'thinking_delta', text: 'cards' })
    view = reduceStream(view, { event: 'text_delta', text: 'All ' })
    view = reduceStream(view, { event: 'text_delta', text: 'ready.' })
    expect(view).toMatchObject({ thinking: 'check cards', text: 'All ready.', terminal: false })
  })

  it.each([
    ['completed', null],
    ['stopped', null],
  ] as const)('settles once on done with outcome %s', (outcome, error) => {
    const pending = reduceStream(stream(), { event: 'text_delta', text: 'reply' })
    const settled = reduceStream(pending, { event: 'done', outcome })
    expect(settled).toMatchObject({ text: 'reply', outcome, terminal: true, error })
    expect(reduceStream(settled, { event: 'text_delta', text: 'late' })).toEqual(settled)
  })

  it.each(['failed', 'timed_out'] as const)('settles on error with outcome %s', (outcome) => {
    const settled = reduceStream(stream(), { event: 'error', error: 'The provider failed.', outcome })
    expect(settled).toMatchObject({ outcome, terminal: true, error: 'The provider failed.' })
  })

  it('turns a stream end without a terminal event into an incomplete error, not a completed reply', () => {
    const partial = reduceStream(stream(), { event: 'text_delta', text: 'partial' })
    const ended = reduceStream(partial, null)
    expect(ended.terminal).toBe(true)
    expect(ended.outcome).toBe('failed')
    expect(ended.error).toMatch(/incomplete|end/i)
  })
})

describe('mergeOlderMessages', () => {
  const message = (at_ms: number, role: ProjectChatMessage['role'], text: string): ProjectChatMessage =>
    ({ role, text, at_ms })

  it('prepends a page, removes duplicates and keeps both page orders', () => {
    const first = message(1, 'user', 'one')
    const overlap = message(3, 'assistant', 'three')
    const shown = [overlap, message(4, 'user', 'four')]
    const older = [first, message(2, 'assistant', 'two'), overlap, first]

    expect(mergeOlderMessages(shown, older)).toEqual([
      first,
      message(2, 'assistant', 'two'),
      overlap,
      message(4, 'user', 'four'),
    ])
  })
})

describe('retryText', () => {
  it('returns the failed human text without adding that human message a second time', () => {
    const human: ProjectChatMessage = { role: 'user', text: 'show status', at_ms: 1 }
    const messages = Object.freeze([human])
    const failedTurn = { text: human.text, messages: [...messages] }

    expect(retryText(failedTurn)).toBe('show status')
    expect(failedTurn.messages).toEqual([human])
  })
})

describe('honest empty-state wording', () => {
  it('promises only snapshot reading and card creation, never an engine name or forbidden action', () => {
    const copy = `${EMPTY_STATE_COPY} ${QUICK_PROMPTS.join(' ')}`
    expect(copy).toMatch(/status/i)
    expect(copy).toMatch(/errors?/i)
    expect(copy).toMatch(/plans?/i)
    expect(copy).toMatch(/creat(?:e|ing).*card/i)
    expect(copy).not.toMatch(/\bstop\b|\breset\b|\bmedia\b|\bwait\b/i)
    expect(copy).not.toMatch(/\bpi\b|pi-coding-agent|@earendil-works/i)
  })

  it('uses the three supported quick-prompt labels from the flow', () => {
    expect(QUICK_PROMPTS).toEqual([
      'Show status of all cards',
      'Why did a card fail?',
      'List plans',
    ])
  })
})
